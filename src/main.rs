#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod hover;
mod layout;
mod notes;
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

use chrono::{DateTime, Datelike, Local};
use hover::Hover;
use layout::Mode;
use parser::{Day, FieldError, Item, Kind, Repeat};
use sound::AlarmSound;
use store::{Data, Edge, Settings};

#[derive(PartialEq, Eq)]
struct EventView {
    kind: i32,
    text: String,
    time: String,
}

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
    detail: Option<String>,
    confirm: Option<String>,
    clock_on: bool,
    form_open: bool,
    todo_rows: Vec<todo::Row>,
    alarm_rows: Vec<todo::AlarmRow>,
    note_rows: Vec<notes::Row>,
    event: Option<EventView>,
}

fn kind_id(kind: Kind) -> i32 {
    match kind {
        Kind::Todo | Kind::Note => 0,
        Kind::Alarm => 1,
    }
}

fn show_message(ui: &IslandWindow, text: &str, good: bool) {
    ui.set_error_text(text.into());
    ui.set_error_good(good);
    ui.set_show_error(true);
}

fn data_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("peeky").join("data.json"))
}

/// Lokasi data lama sebelum rename; dibaca sekali bila data baru belum ada.
fn legacy_data_path() -> Option<PathBuf> {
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

fn sync_notes(ui: &IslandWindow, app: &mut App) {
    let rows = notes::rows(&app.items);
    if rows == app.note_rows {
        return;
    }
    let model: Vec<NoteRow> = rows
        .iter()
        .map(|r| NoteRow {
            id: r.id.as_str().into(),
            text: r.text.as_str().into(),
        })
        .collect();
    app.note_rows = rows;
    ui.set_notes(slint::ModelRc::new(slint::VecModel::from(model)));
}

fn sync_all(ui: &IslandWindow, app: &mut App) {
    sync_todos(ui, app);
    sync_alarms(ui, app);
    sync_temps(ui, app);
    sync_notes(ui, app);
}

/// Perbarui pengingat dekat waktu di pil ringkas; hanya set properti saat isinya berubah.
fn sync_event(ui: &IslandWindow, app: &mut App) {
    let now: DateTime<Local> = Local::now();
    let next = scheduler::near(&app.items, now).map(|i| EventView {
        kind: kind_id(i.kind),
        text: i.text.clone(),
        time: i
            .due_at
            .map(|d| d.format("%H.%M").to_string())
            .unwrap_or_default(),
    });
    if next == app.event {
        return;
    }
    let on = next.is_some();
    app.event = next;
    ui.set_event_on(on);
    if let Some(e) = &app.event {
        ui.set_event_kind(e.kind);
        ui.set_event_text(e.text.as_str().into());
        ui.set_event_time(e.time.as_str().into());
    } else {
        ui.set_event_text("".into());
        ui.set_event_time("".into());
    }
    update_layout(ui, app);
}

/// Hitung ukuran kartu melebar dari mode + jumlah baris + layar yang menutupi form,
/// lalu teruskan ke UI & hit-test.
fn update_layout(ui: &IslandWindow, app: &App) {
    let counts = layout::Counts {
        todo: todo::rows(&app.items, Local::now()).len(),
        alarm: todo::alarm_rows(&app.items).len(),
        temp: app.temps.len(),
        note: notes::rows(&app.items).len(),
    };
    let overlay = if app.active.is_some() {
        layout::Overlay::Alert
    } else if app.confirm.is_some() {
        layout::Overlay::Confirm
    } else if app.detail.is_some() {
        layout::Overlay::Detail
    } else {
        layout::Overlay::None
    };
    let (w, h) = layout::card_size(
        app.mode,
        app.repeat != Repeat::Daily,
        app.form_open,
        &counts,
        overlay,
    );
    ui.set_card_w(w);
    ui.set_card_h(h);
    let expanded = ui.get_expanded() || app.active.is_some();
    platform::update_shape(ui.window(), app.settings.edge, expanded, w, h);
}

/// Isi kolom detail item: to-do `DD/MM HH.MM`; alarm sekali tanggal+jam, berulang jam saja.
fn detail_when(item: &Item) -> String {
    match (item.kind, item.due_at) {
        (Kind::Todo, Some(d)) => d.format("%d/%m %H.%M").to_string(),
        (Kind::Todo, None) => String::new(),
        (Kind::Alarm, Some(d)) if item.repeat == Repeat::None => {
            d.format("%d/%m %H.%M").to_string()
        }
        (Kind::Alarm, Some(d)) => d.format("%H.%M").to_string(),
        _ => String::new(),
    }
}

fn open_detail(ui: &IslandWindow, app: &mut App, id: &str) {
    let Some(item) = app.items.iter().find(|i| i.id == id) else {
        return;
    };
    let (kind, text, when) = (item.kind, item.text.clone(), detail_when(item));
    app.detail = Some(id.to_string());
    app.confirm = None;
    app.repeat = item.repeat;
    let repeat_id = match item.repeat {
        Repeat::Daily => 1,
        Repeat::Weekly => 2,
        _ => 0,
    };
    ui.set_confirming(false);
    ui.set_detail_kind(if kind == Kind::Note { 2 } else { kind_id(kind) });
    ui.set_repeat_id(repeat_id);
    ui.set_show_error(false);
    ui.set_note_text(if kind == Kind::Note {
        text.as_str().into()
    } else {
        "".into()
    });
    ui.set_note_title(if kind == Kind::Note {
        item.title.clone().unwrap_or_default().into()
    } else {
        "".into()
    });
    if kind == Kind::Todo {
        ui.set_todo_name(text.as_str().into());
        ui.set_todo_deadline(when.as_str().into());
        ui.set_alarm_time("".into());
    } else if kind == Kind::Alarm {
        ui.set_alarm_name(text.as_str().into());
        ui.set_alarm_time(when.as_str().into());
        ui.set_todo_deadline("".into());
    }
    ui.set_detail_on(true);
    update_layout(ui, app);
}

fn close_detail(ui: &IslandWindow, app: &mut App) {
    app.detail = None;
    app.repeat = Repeat::None;
    ui.set_detail_on(false);
    ui.set_repeat_id(0);
    ui.set_show_error(false);
    ui.set_todo_name("".into());
    ui.set_todo_deadline("".into());
    ui.set_alarm_name("".into());
    ui.set_alarm_time("".into());
    ui.set_note_text("".into());
    ui.set_note_title("".into());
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
    ui.set_alarm_date("".into());
    ui.set_note_text("".into());
    ui.set_note_title("".into());
    ui.set_show_error(false);
}

fn close_island(ui: &IslandWindow, app: &mut App) {
    app.hover.collapse();
    app.detail = None;
    app.confirm = None;
    ui.set_detail_on(false);
    app.mode = Mode::Todo;
    app.repeat = Repeat::None;
    app.form_open = false;
    ui.set_form_open(false);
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
    let when = item
        .due_at
        .map(|d| d.format("%H.%M").to_string())
        .unwrap_or_default();
    let name = item.text.clone();
    app.active = Some(idx);
    app.confirm = None;
    ui.set_confirming(false);
    app.hover.set_locked(true);
    app.sound = AlarmSound::start();
    ui.set_alert_time(when.into());
    ui.set_alert_name(name.into());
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
        sync_event(ui, app);
    }
    update_layout(ui, app);
}

fn todo_error(e: FieldError) -> &'static str {
    match e {
        FieldError::NameEmpty => "Task name cannot be empty",
        FieldError::NoteEmpty => "Note cannot be empty",
        FieldError::DeadlineFormat => "Example: 30 12 17.00",
        FieldError::DeadlineInvalid => "Invalid date",
        FieldError::TimeFormat => "Example time: 17.00 or 25m",
        FieldError::TimeNeedsClock => "Use HH:MM for this option",
        FieldError::DateFormat => "Example date: 30 12",
        FieldError::DateInvalid => "Invalid date",
    }
}

fn alarm_error(e: FieldError) -> &'static str {
    match e {
        FieldError::NameEmpty => "Alarm name cannot be empty",
        FieldError::TimeFormat => "Example time: 17.00 or 25m",
        FieldError::TimeNeedsClock => "Use HH:MM for this option",
        other => todo_error(other),
    }
}

fn hex_color(hex: &str) -> slint::Color {
    let Some(h) = store::normalize_hex(hex) else {
        return slint::Color::from_rgb_u8(0, 0, 0);
    };
    let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    slint::Color::from_rgb_u8(ch(1), ch(3), ch(5))
}

/// Teks di atas aksen: hitam untuk aksen terang (default DESIGN.md), putih untuk aksen gelap.
fn on_accent(accent: slint::Color) -> slint::Color {
    let v = accent.to_argb_u8();
    let lin = |x: u8| {
        let s = x as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(v.red) + 0.7152 * lin(v.green) + 0.0722 * lin(v.blue);
    let black = (l + 0.05) / 0.05;
    let white = 1.05 / (l + 0.05);
    if black >= white {
        slint::Color::from_rgb_u8(0, 0, 0)
    } else {
        slint::Color::from_rgb_u8(255, 255, 255)
    }
}

fn sanitize_settings(s: &mut Settings) {
    let d = Settings::default();
    s.accent = store::normalize_hex(&s.accent).unwrap_or(d.accent);
    s.glow_color = store::normalize_hex(&s.glow_color).unwrap_or(d.glow_color);
    s.glow = store::nearest_glow(s.glow);
}

fn apply_colors(ui: &IslandWindow, settings: &Settings) {
    let accent = hex_color(&settings.accent);
    let theme = ui.global::<Theme>();
    theme.set_accent(accent);
    theme.set_on_accent(on_accent(accent));
    theme.set_glow(accent.with_alpha(0.85));
}

fn main() -> Result<(), slint::PlatformError> {
    // Renderer software: RAM diam ~25 MB (femtovg ~135 MB); guardrail PRD < 60 MB.
    let _ = slint::BackendSelector::new()
        .renderer_name("software".into())
        .select();
    let ui = IslandWindow::new()?;
    let path = data_path();
    let mut data = path
        .as_ref()
        .filter(|p| p.exists())
        .and_then(|p| store::load(p).ok())
        .or_else(|| legacy_data_path().and_then(|p| store::load(&p).ok()))
        .unwrap_or_default();
    sanitize_settings(&mut data.settings);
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
        detail: None,
        confirm: None,
        clock_on: false,
        form_open: false,
        todo_rows: Vec::new(),
        alarm_rows: Vec::new(),
        note_rows: Vec::new(),
        event: None,
    }));

    let weak = ui.as_weak();
    let tick_state = state.clone();
    ui.on_tick(move || {
        if let Some(ui) = weak.upgrade() {
            let mut app = tick_state.borrow_mut();
            check_alerts(&ui, &mut app);
            sync_todos(&ui, &mut app);
            sync_alarms(&ui, &mut app);
            sync_event(&ui, &mut app);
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
                app.form_open = false;
                ui.set_form_open(false);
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
        let date = ui.get_alarm_date();
        let now = Local::now();
        match parser::parse_alarm(&name, &time, repeat, day, date.as_str(), now) {
            Ok(mut item) => {
                item.id = scheduler::new_id(now);
                app.items.push(item);
                persist(&app);
                ui.set_alarm_name("".into());
                ui.set_alarm_time("".into());
                ui.set_alarm_date("".into());
                ui.set_show_error(false);
                app.form_open = false;
                ui.set_form_open(false);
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
    let note_state = state.clone();
    ui.on_submit_note(move || {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        let mut app = note_state.borrow_mut();
        let now = Local::now();
        match parser::parse_note(&ui.get_note_title(), &ui.get_note_text(), now) {
            Ok(mut item) => {
                item.id = scheduler::new_id(now);
                app.items.push(item);
                persist(&app);
                ui.set_note_title("".into());
                ui.set_note_text("".into());
                ui.set_show_error(false);
                app.form_open = false;
                ui.set_form_open(false);
                sync_notes(&ui, &mut app);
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
            app.form_open = false;
            ui.set_form_open(false);
            update_layout(&ui, &app);
            true
        } else {
            show_message(&ui, "Text cannot be empty", false);
            false
        }
    });

    let weak = ui.as_weak();
    let mode_state = state.clone();
    ui.on_select_mode(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = mode_state.borrow_mut();
        app.mode = Mode::from_id(id);
        app.detail = None;
        app.confirm = None;
        app.form_open = false;
        ui.set_form_open(false);
        ui.set_detail_on(false);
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
            3 => Repeat::Custom,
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
    let form_state = state.clone();
    ui.on_toggle_form(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = form_state.borrow_mut();
        if app.detail.is_some() || app.confirm.is_some() {
            return;
        }
        app.form_open = !app.form_open;
        ui.set_form_open(app.form_open);
        ui.set_show_error(false);
        update_layout(&ui, &app);
    });

    ui.on_preview_todo(move |text| {
        let now = Local::now();
        parser::parse_todo("x", &text, now)
            .ok()
            .and_then(|i| i.due_at)
            .map(|d| parser::preview_due(d, now).into())
            .unwrap_or_default()
    });

    let weak = ui.as_weak();
    ui.on_preview_alarm(move |text| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        let repeat = match ui.get_repeat_id() {
            1 => Repeat::Daily,
            2 => Repeat::Weekly,
            3 => Repeat::Custom,
            _ => Repeat::None,
        };
        let day = Day::from_index(ui.get_day_idx().rem_euclid(7) as usize);
        let date = ui.get_alarm_date();
        let now = Local::now();
        parser::parse_alarm("x", &text, repeat, day, &date, now)
            .ok()
            .and_then(|i| i.due_at)
            .map(|d| parser::preview_due(d, now).into())
            .unwrap_or_default()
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
    let row_state = state.clone();
    ui.on_item_clicked(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = row_state.borrow_mut();
        open_detail(&ui, &mut app, id.as_str());
    });

    let weak = ui.as_weak();
    let detail_edit_state = state.clone();
    ui.on_detail_edited(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = detail_edit_state.borrow_mut();
        let Some(id) = app.detail.clone() else { return };
        let Some(idx) = app.items.iter().position(|i| i.id == id) else {
            return;
        };
        let now = Local::now();
        let item = &app.items[idx];
        let result = match item.kind {
            Kind::Todo => {
                parser::edit_todo(item, &ui.get_todo_name(), &ui.get_todo_deadline(), now)
            }
            Kind::Alarm => {
                parser::edit_alarm(item, &ui.get_alarm_name(), &ui.get_alarm_time(), now)
            }
            Kind::Note => parser::edit_note(item, &ui.get_note_title(), &ui.get_note_text(), now),
        };
        match result {
            Ok(updated) => {
                if updated != app.items[idx] {
                    let kind = updated.kind;
                    app.items[idx] = updated;
                    persist(&app);
                    sync_todos(&ui, &mut app);
                    sync_alarms(&ui, &mut app);
                    if kind == Kind::Note {
                        sync_notes(&ui, &mut app);
                    }
                    sync_event(&ui, &mut app);
                }
                if ui.get_show_error() {
                    ui.set_show_error(false);
                }
            }
            Err(e) => {
                let msg = if app.items[idx].kind == Kind::Todo {
                    todo_error(e)
                } else {
                    alarm_error(e)
                };
                show_message(&ui, msg, false);
            }
        }
    });

    let weak = ui.as_weak();
    let detail_done_state = state.clone();
    ui.on_detail_done(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = detail_done_state.borrow_mut();
        let Some(id) = app.detail.clone() else { return };
        close_detail(&ui, &mut app);
        if let Some(idx) = app.items.iter().position(|i| i.id == id) {
            if app.items[idx].kind != Kind::Note {
                scheduler::complete(&mut app.items[idx], Local::now());
                persist(&app);
                sync_todos(&ui, &mut app);
                sync_alarms(&ui, &mut app);
                sync_event(&ui, &mut app);
            } else {
                sync_notes(&ui, &mut app);
            }
        }
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let detail_delete_state = state.clone();
    ui.on_detail_delete(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = detail_delete_state.borrow_mut();
        let Some(id) = app.detail.clone() else { return };
        let Some(item) = app.items.iter().find(|i| i.id == id) else {
            return;
        };
        let (kind, text) = (item.kind, item.text.clone());
        let label = match kind {
            Kind::Todo => "todo",
            Kind::Alarm => "alarm",
            Kind::Note => "note",
        };
        let name = item.title.clone().unwrap_or(text);
        app.confirm = Some(id);
        ui.set_confirm_text(format!("Delete {label} \"{name}\"?").into());
        ui.set_confirming(true);
        ui.set_show_error(false);
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let detail_cancel_state = state.clone();
    ui.on_detail_cancel(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut app = detail_cancel_state.borrow_mut();
        close_detail(&ui, &mut app);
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
                if app.detail.as_deref() == Some(id.as_str()) {
                    close_detail(&ui, &mut app);
                }
                sync_todos(&ui, &mut app);
                sync_alarms(&ui, &mut app);
                sync_notes(&ui, &mut app);
                sync_event(&ui, &mut app);
            }
        }
        update_layout(&ui, &app);
    });

    let weak = ui.as_weak();
    let copy_state = state.clone();
    ui.on_copy_temp(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let text = copy_state.borrow().temps.get(index).cloned();
        let Some(text) = text else {
            return;
        };
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
            Ok(()) => show_message(&ui, "Copied", true),
            Err(_) => show_message(&ui, "Failed to copy", false),
        }
    });

    let weak = ui.as_weak();
    let dismiss_state = state.clone();
    ui.on_dismiss(move || {
        if let Some(ui) = weak.upgrade() {
            let mut app = dismiss_state.borrow_mut();
            if app.active.is_some() {
                return;
            }
            close_island(&ui, &mut app);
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
    ui.set_form_open(false);
    ui.set_error_good(false);
    ui.global::<Theme>()
        .set_motion(platform::animations_enabled());
    {
        let app = state.borrow();
        apply_colors(&ui, &app.settings);
        ui.set_glow(app.settings.glow as i32);
        platform::update_tray_settings(
            app.settings.glow,
            &app.settings.accent,
            app.clock_on,
            app.settings.hidden,
        );
    }
    sync_all(&ui, &mut state.borrow_mut());
    update_layout(&ui, &state.borrow());
    ui.show()?;
    platform::install_click_through(ui.window());
    platform::place_window(ui.window(), initial_edge, initial_offset);
    check_alerts(&ui, &mut state.borrow_mut());
    sync_event(&ui, &mut state.borrow_mut());
    {
        let app = state.borrow();
        platform::set_visible(ui.window(), !app.settings.hidden || app.active.is_some());
    }

    let weak = ui.as_weak();
    let hover_timer = slint::Timer::default();
    hover_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(30),
        move || {
            if platform::take_quit_request() {
                let _ = slint::quit_event_loop();
                return;
            }
            let Some(ui) = weak.upgrade() else { return };
            platform::install_click_through(ui.window());
            let mut app = state.borrow_mut();
            if let Some(change) = platform::take_setting_change() {
                let mut save = false;
                match change {
                    platform::SettingChange::Glow(v) => {
                        app.settings.glow = v;
                        ui.set_glow(v as i32);
                        save = true;
                    }
                    platform::SettingChange::Accent(i) => {
                        if let Some((_, hex)) = store::ACCENT_PRESETS.get(i) {
                            app.settings.accent = (*hex).into();
                            save = true;
                        }
                    }
                    platform::SettingChange::Clock(on) => {
                        app.clock_on = on;
                        ui.set_clock_on(on);
                        if !on {
                            ui.set_clock_text("".into());
                            ui.set_clock_short("".into());
                        }
                    }
                    platform::SettingChange::Hidden(hidden) => {
                        app.settings.hidden = hidden;
                        save = true;
                    }
                }
                apply_colors(&ui, &app.settings);
                platform::update_tray_settings(
                    app.settings.glow,
                    &app.settings.accent,
                    app.clock_on,
                    app.settings.hidden,
                );
                if save {
                    persist(&app);
                }
                update_layout(&ui, &app);
            }
            if app.clock_on && !app.hover.expanded {
                let now = Local::now();
                let full = now.format("%H:%M:%S").to_string();
                if ui.get_clock_text() != full {
                    ui.set_clock_text(full.into());
                    ui.set_clock_short(now.format("%H:%M").to_string().into());
                }
            }
            let hidden = app.settings.hidden && app.active.is_none();
            platform::set_visible(ui.window(), !hidden);
            if hidden {
                if app.hover.expanded
                    || ui.get_expanded()
                    || app.detail.is_some()
                    || app.confirm.is_some()
                {
                    close_island(&ui, &mut app);
                    update_layout(&ui, &app);
                }
                platform::set_passthrough(ui.window(), true);
                return;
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
            let cursor_inside = platform::cursor_in_pill(ui.window(), app.hover.expanded);
            platform::set_passthrough(ui.window(), !cursor_inside);
            // Detail/konfirmasi mengecilkan kartu; jangan sampai keburu menutup karena kursor
            // berada di luar kartu yang lebih kecil.
            let inside = cursor_inside || app.detail.is_some() || app.confirm.is_some();
            if app.hover.update(inside, Instant::now()) {
                if app.hover.expanded && app.active.is_none() {
                    app.mode = Mode::Todo;
                    app.repeat = Repeat::None;
                    app.form_open = false;
                    app.detail = None;
                    app.confirm = None;
                    app.day = Local::now().weekday().num_days_from_monday() as usize;
                    ui.set_mode_id(Mode::Todo.id());
                    ui.set_repeat_id(0);
                    ui.set_day_idx(app.day as i32);
                    ui.set_form_open(false);
                    ui.set_detail_on(false);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_accent_uses_black_on_light_accent_and_white_on_dark() {
        let black = slint::Color::from_rgb_u8(0, 0, 0).to_argb_u8();
        let white = slint::Color::from_rgb_u8(255, 255, 255).to_argb_u8();
        assert_eq!(on_accent(hex_color("#8b7cff")).to_argb_u8(), black);
        assert_eq!(on_accent(hex_color("#2563eb")).to_argb_u8(), white);
    }
}
