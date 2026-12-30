mod hover;
mod layout;
mod parser;
mod platform;
mod scheduler;
mod sound;
mod store;
mod temp;
mod todo;

slint::include_modules!();

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local};
use hover::Hover;
use layout::Mode;
use parser::{Day, FieldError, Item, Repeat};
use sound::AlarmSound;
use store::{Data, Edge, Settings};

struct App {
    hover: Hover,
    items: Vec<Item>,
    settings: Settings,
    active: Option<usize>,
    path: Option<PathBuf>,
    sound: Option<AlarmSound>,
    temps: Vec<String>,
    mode: Mode,
    repeat: Repeat,
    day: usize,
    confirm: Option<String>,
    clock_on: bool,
    todo_rows: Vec<todo::Row>,
    alarm_rows: Vec<todo::AlarmRow>,
}

fn show_message(ui: &IslandWindow, text: &str, good: bool) {
    ui.set_error_text(text.into());
    ui.set_error_good(good);
    ui.set_show_error(true);
}

fn data_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("island-pc").join("data.json"))
}

fn persist(app: &App) {
    let Some(path) = &app.path else { return };
    let data = Data {
        items: app.items.clone(),
        settings: app.settings.clone(),
    };
    let _ = store::save(path, &data);
}

fn sync_todos(ui: &IslandWindow, app: &mut App) {
    let rows = todo::rows(&app.items, Local::now());
    // Hanya set model saat isi berubah: renderer software menggambar ulang tiap properti berubah.
    if rows == app.todo_rows {
        return;
    }
    let model: Vec<TodoRow> = rows
        .iter()
        .map(|r| TodoRow {
            id: r.id.as_str().into(),
            text: r.text.as_str().into(),
            due: r.due.as_str().into(),
            overdue: r.overdue,
        })
        .collect();
    app.todo_rows = rows;
    ui.set_todos(slint::ModelRc::new(slint::VecModel::from(model)));
}

fn sync_alarms(ui: &IslandWindow, app: &mut App) {
    let rows = todo::alarm_rows(&app.items);
    if rows == app.alarm_rows {
        return;
    }
    let model: Vec<AlarmRow> = rows
        .iter()
        .map(|r| AlarmRow {
            id: r.id.as_str().into(),
            text: r.text.as_str().into(),
            detail: r.detail.as_str().into(),
        })
        .collect();
    app.alarm_rows = rows;
    ui.set_alarms(slint::ModelRc::new(slint::VecModel::from(model)));
}

fn sync_temps(ui: &IslandWindow, app: &App) {
    let rows: Vec<TempRow> = app
        .temps
        .iter()
        .map(|t| TempRow {
            text: t.as_str().into(),
        })
        .collect();
    ui.set_temps(slint::ModelRc::new(slint::VecModel::from(rows)));
}

fn sync_all(ui: &IslandWindow, app: &mut App) {
    sync_todos(ui, app);
    sync_alarms(ui, app);
    sync_temps(ui, app);
}

/// Hitung ukuran kartu melebar dari mode + jumlah baris, lalu teruskan ke UI & hit-test.
fn update_layout(ui: &IslandWindow, app: &App) {
    let counts = layout::Counts {
        todo: todo::rows(&app.items, Local::now()).len(),
        alarm: todo::alarm_rows(&app.items).len(),
        temp: app.temps.len(),
    };
    let (w, h) = layout::card_size(
        app.mode,
        app.repeat == Repeat::Weekly,
        &counts,
        &app.temps,
        app.active.is_some(),
    );
    ui.set_card_w(w);
    ui.set_card_h(h);
    let expanded = ui.get_expanded() || app.active.is_some();
    platform::update_shape(ui.window(), app.settings.edge, expanded, w, h);
}

fn edge_id(edge: Edge) -> i32 {
    match edge {
        Edge::Top => 0,
        Edge::Bottom => 1,
        Edge::Left => 2,
        Edge::Right => 3,
    }
}

fn clear_fields(ui: &IslandWindow) {
    ui.set_query("".into());
    ui.set_todo_name("".into());
    ui.set_todo_deadline("".into());
    ui.set_alarm_name("".into());
    ui.set_alarm_time("".into());
    ui.set_show_error(false);
}

fn close_island(ui: &IslandWindow, app: &mut App) {
    app.hover.collapse();
    app.confirm = None;
    app.mode = Mode::Todo;
    app.repeat = Repeat::None;
    ui.set_confirming(false);
    ui.set_mode_id(Mode::Todo.id());
    ui.set_repeat_id(0);
    clear_fields(ui);
    ui.set_expanded(false);
    platform::set_expanded(false);
}

/// Tampilkan alarm jatuh tempo berikutnya bila belum ada yang aktif.
fn check_alerts(ui: &IslandWindow, app: &mut App) {
    if app.active.is_some() {
        return;
    }
    let now = Local::now();
    let due = scheduler::due(&app.items, now);
    let Some(id) = due.first().map(|i| i.id.clone()) else {
        return;
    };
    let Some(idx) = app.items.iter().position(|i| i.id == id) else {
        return;
    };
    let item = &app.items[idx];
    let text = format!(
        "Jam {}, kerjakan: {}",
        item.due_at.format("%H.%M"),
        item.text
    );
    app.active = Some(idx);
    app.confirm = None;
    ui.set_confirming(false);
    app.hover.set_locked(true);
    app.sound = AlarmSound::start();
    ui.set_alert_text(text.into());
    ui.set_alerting(true);
    ui.set_expanded(true);
    platform::set_expanded(true);
    update_layout(ui, app);
}

/// Tutup alert aktif, lalu lanjut ke alarm berikutnya atau kembali ringkas.
fn finish_alert(ui: &IslandWindow, app: &mut App) {
    app.active = None;
    app.sound = None;
    ui.set_alerting(false);
    check_alerts(ui, app);
    if app.active.is_none() {
        close_island(ui, app);
    }
    update_layout(ui, app);
}

fn todo_error(e: FieldError) -> &'static str {
    match e {
        FieldError::NameEmpty => "Nama tugas tidak boleh kosong",
        FieldError::DeadlineFormat => "Contoh: 30/12 23:59",
        FieldError::DeadlineInvalid => "Tanggal tidak valid",
        FieldError::TimeFormat => "Contoh jam: 07:30 atau 25m",
        FieldError::TimeNeedsClock => "Pakai jam HH:MM untuk berulang",
    }
}

fn alarm_error(e: FieldError) -> &'static str {
    match e {
        FieldError::NameEmpty => "Nama alarm tidak boleh kosong",
        FieldError::TimeFormat => "Contoh jam: 07:30 atau 25m",
        FieldError::TimeNeedsClock => "Pakai jam HH:MM untuk berulang",
        other => todo_error(other),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    // Renderer software: RAM diam ~25 MB (femtovg ~135 MB); guardrail PRD < 60 MB.
    let _ = slint::BackendSelector::new()
        .renderer_name("software".into())
        .select();
    let ui = IslandWindow::new()?;
    let path = data_path();
    let data = path
        .as_ref()
        .and_then(|p| store::load(p).ok())
        .unwrap_or_default();
    let state = Rc::new(RefCell::new(App {
        hover: Hover::default(),
        items: data.items,
        settings: data.settings,
        active: None,
        path,
        sound: None,
        temps: Vec::new(),
        mode: Mode::Todo,
        repeat: Repeat::None,
        day: Local::now().weekday().num_days_from_monday() as usize,
        confirm: None,
        clock_on: false,
        todo_rows: Vec::new(),
        alarm_rows: Vec::new(),
    }));

    let weak = ui.as_weak();
    let tick_state = state.clone();
    ui.on_tick(move || {
        if let Some(ui) = weak.upgrade() {
            let mut app = tick_state.borrow_mut();
            check_alerts(&ui, &mut app);
            sync_todos(&ui, &mut app);
            sync_alarms(&ui, &mut app);
        }
    });

    let locked = state.clone();
    ui.on_input_focus(move |focused| {
        let mut app = locked.borrow_mut();
        if app.active.is_none() {
            app.hover.set_locked(focused);
        }
    });

    let weak = ui.as_weak();
    let submit_state = state.clone();
    ui.on_submit_todo(move || {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        let mut app = submit_state.borrow_mut();
        let name = ui.get_todo_name();
        let deadline = ui.get_todo_deadline();
        let now = Local::now();
        match parser::parse_todo(&name, &deadline, now) {
            Ok(mut item) => {
                item.id = scheduler::new_id(now);
                app.items.push(item);
                persist(&app);
                ui.set_todo_name("".into());
                ui.set_todo_deadline("".into());
                ui.set_show_error(false);
                sync_todos(&ui, &mut app);
                update_layout(&ui, &app);
                true
            }
            Err(e) => {
                show_message(&ui, todo_error(e), false);
                false
            }
        }
    });

    let weak = ui.as_weak();
    let alarm_state = state.clone();
    ui.on_submit_alarm(move || {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        let mut app = alarm_state.borrow_mut();
        let name = ui.get_alarm_name();
        let time = ui.get_alarm_time();
        let repeat = app.repeat;
        let day = Day::from_index(app.day);
        let now = Local::now();
        match parser::parse_alarm(&name, &time, repeat, day, now) {
            Ok(mut item) => {
                item.id = scheduler::new_id(now);
                app.items.push(item);
                persist(&app);
                ui.set_alarm_name("".into());
                ui.set_alarm_time("".into());
                ui.set_show_error(false);
                sync_alarms(&ui, &mut app);
                update_layout(&ui, &app);
                true
            }
            Err(e) => {
                show_message(&ui, alarm_error(e), false);
                false
            }
        }
    });

    let weak = ui.as_weak();
    let temp_state = state.clone();
    ui.on_submit_temp(move || {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        let mut app = temp_state.borrow_mut();
        if temp::add(&mut app.temps, &ui.get_query()) {
            sync_temps(&ui, &app);
            ui.set_query("".into());
            ui.set_show_error(false);
            update_layout(&ui, &app);
            true
        } else {
            show_message(&ui, "Teks tidak boleh kosong", false);
            false
        }
    });

    let weak = ui.as_weak();
    let mode_state = state.clone();
    ui.on_select_mode(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = mode_state.borrow_mut();
        app.mode = Mode::from_id(id);
        app.confirm = None;
        ui.set_confirming(false);
        ui.set_mode_id(app.mode.id());
        clear_fields(&ui);
        sync_all(&ui, &mut app);
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let repeat_state = state.clone();
    ui.on_set_repeat(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = repeat_state.borrow_mut();
        let was_weekly = app.repeat == Repeat::Weekly;
        app.repeat = match id {
            1 => Repeat::Daily,
            2 => Repeat::Weekly,
            _ => Repeat::None,
        };
        if app.repeat == Repeat::Weekly && !was_weekly {
            app.day = Local::now().weekday().num_days_from_monday() as usize;
            ui.set_day_idx(app.day as i32);
        }
        ui.set_repeat_id(id);
        ui.set_show_error(false);
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let clock_state = state.clone();
    ui.on_toggle_clock(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = clock_state.borrow_mut();
        app.clock_on = !app.clock_on;
        ui.set_clock_on(app.clock_on);
        if !app.clock_on {
            ui.set_clock_text("".into());
            ui.set_clock_text_v("".into());
        }
    });

    let weak = ui.as_weak();
    let day_state = state.clone();
    ui.on_pick_day(move |idx| {
        let Some(ui) = weak.upgrade() else { return };
        if !(0..7).contains(&idx) {
            return;
        }
        day_state.borrow_mut().day = idx as usize;
        ui.set_day_idx(idx);
    });

    let weak = ui.as_weak();
    let alarm_click_state = state.clone();
    ui.on_alarm_clicked(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = alarm_click_state.borrow_mut();
        let Some(item) = app.items.iter().find(|i| i.id == id.as_str()) else {
            return;
        };
        let (item_id, item_text) = (item.id.clone(), item.text.clone());
        app.confirm = Some(item_id);
        ui.set_confirm_text(format!("Hapus alarm \"{}\"?", item_text).into());
        ui.set_confirming(true);
        ui.set_show_error(false);
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let confirm_state = state.clone();
    ui.on_confirm_delete(move |yes| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = confirm_state.borrow_mut();
        let pending = app.confirm.take();
        ui.set_confirming(false);
        if yes {
            if let Some(id) = pending {
                app.items.retain(|i| i.id != id);
                persist(&app);
                sync_alarms(&ui, &mut app);
                update_layout(&ui, &app);
            }
        }
    });

    let weak = ui.as_weak();
    let todo_state = state.clone();
    ui.on_todo_done(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = todo_state.borrow_mut();
        let Some(item) = app.items.iter_mut().find(|i| i.id == id.as_str()) else {
            return;
        };
        scheduler::complete(item, Local::now());
        persist(&app);
        sync_todos(&ui, &mut app);
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let copy_state = state.clone();
    ui.on_copy_temp(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(text) = copy_state.borrow().temps.get(index).cloned() else {
            return;
        };
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
            Ok(()) => show_message(&ui, "Tersalin", true),
            Err(_) => show_message(&ui, "Gagal menyalin", false),
        }
    });

    let weak = ui.as_weak();
    let dismiss_state = state.clone();
    ui.on_dismiss(move || {
        if let Some(ui) = weak.upgrade() {
            close_island(&ui, &mut dismiss_state.borrow_mut());
        }
    });

    let weak = ui.as_weak();
    ui.on_typed(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_show_error(false);
        }
    });

    let weak = ui.as_weak();
    let done_state = state.clone();
    ui.on_alert_done(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = done_state.borrow_mut();
        let Some(idx) = app.active else { return };
        scheduler::complete(&mut app.items[idx], Local::now());
        persist(&app);
        sync_alarms(&ui, &mut app);
        sync_todos(&ui, &mut app);
        finish_alert(&ui, &mut app);
    });

    let weak = ui.as_weak();
    let snooze_state = state.clone();
    ui.on_alert_snooze(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = snooze_state.borrow_mut();
        let Some(idx) = app.active else { return };
        scheduler::snooze(&mut app.items[idx], Local::now());
        persist(&app);
        sync_alarms(&ui, &mut app);
        finish_alert(&ui, &mut app);
    });

    let (initial_edge, initial_offset) = {
        let app = state.borrow();
        (app.settings.edge, app.settings.offset)
    };
    ui.set_mode_id(Mode::Todo.id());
    ui.set_repeat_id(0);
    ui.set_day_idx(Local::now().weekday().num_days_from_monday() as i32);
    ui.set_edge_id(edge_id(initial_edge));
    ui.set_clock_on(false);
    ui.set_error_good(false);
    sync_all(&ui, &mut state.borrow_mut());
    update_layout(&ui, &state.borrow());
    ui.show()?;
    platform::install_click_through(ui.window());
    platform::place_window(ui.window(), initial_edge, initial_offset);
    check_alerts(&ui, &mut state.borrow_mut());

    let weak = ui.as_weak();
    let hover_timer = slint::Timer::default();
    hover_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(30),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            platform::install_click_through(ui.window());
            let mut app = state.borrow_mut();
            if app.clock_on && !app.hover.expanded {
                let now = Local::now();
                ui.set_clock_text(now.format("%H:%M:%S%.3f").to_string().into());
                ui.set_clock_text_v(now.format("%H:%M\n%S%.3f").to_string().into());
            }
            if platform::is_dragging() {
                return;
            }
            if platform::take_close_request()
                && app.active.is_none()
                && (app.hover.expanded || ui.get_expanded())
            {
                close_island(&ui, &mut app);
                update_layout(&ui, &app);
            }
            if let Some((edge, offset)) = platform::take_drag_result() {
                app.settings.edge = edge;
                app.settings.offset = offset;
                ui.set_edge_id(edge_id(edge));
                persist(&app);
                app.hover.collapse();
                ui.set_expanded(false);
                platform::set_expanded(false);
                update_layout(&ui, &app);
            }
            let inside = platform::cursor_in_pill(ui.window(), app.hover.expanded);
            platform::set_passthrough(ui.window(), !inside);
            if app.hover.update(inside, Instant::now()) {
                if app.hover.expanded && app.active.is_none() {
                    app.mode = Mode::Todo;
                    app.repeat = Repeat::None;
                    app.confirm = None;
                    app.day = Local::now().weekday().num_days_from_monday() as usize;
                    ui.set_mode_id(Mode::Todo.id());
                    ui.set_repeat_id(0);
                    ui.set_day_idx(app.day as i32);
                    ui.set_confirming(false);
                    clear_fields(&ui);
                    sync_all(&ui, &mut app);
                }
                ui.set_expanded(app.hover.expanded);
                platform::set_expanded(app.hover.expanded);
                update_layout(&ui, &app);
            }
        },
    );

    ui.run()
}
