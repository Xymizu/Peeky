use std::sync::atomic::Ordering;

use slint::{PhysicalPosition, Window};

use crate::layout;
use crate::store::{self, Edge};

/// Tepi aktif (0 atas, 1 bawah, 2 kiri, 3 kanan) untuk hit-test & deteksi kursor.
fn edge_from_id(id: i32) -> Edge {
    match id {
        1 => Edge::Bottom,
        2 => Edge::Left,
        3 => Edge::Right,
        _ => Edge::Top,
    }
}

fn edge_id(edge: Edge) -> i32 {
    match edge {
        Edge::Top => 0,
        Edge::Bottom => 1,
        Edge::Left => 2,
        Edge::Right => 3,
    }
}

/// Jendela selalu logis 640×460; kartu di dalamnya menempel ke tepi aktif.
pub fn place_window(window: &Window, edge: Edge, offset: i32) {
    SCALE.store(window.scale_factor().to_bits(), Ordering::Relaxed);
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
        };

        let scale = window.scale_factor();
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f32 / scale;
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) } as f32 / scale;
        let (x, y) = layout::window_origin(edge, offset as f32, sw, sh);
        window.set_position(PhysicalPosition::new(
            (x * scale).round() as i32,
            (y * scale).round() as i32,
        ));
    }
    #[cfg(not(windows))]
    let _ = (window, edge, offset);
}

/// Apakah kursor sedang di atas pil/kartu aktual (koordinat fisik).
pub fn cursor_in_pill(window: &Window, expanded: bool) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

        let scale = window.scale_factor();
        let (x, y, w, h) = current_rect(expanded);
        let hwnd = HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let pos = if !hwnd.is_null() && unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
            (rc.left, rc.top)
        } else {
            let p = window.position();
            (p.x, p.y)
        };
        let left = pos.0 as f32 + x * scale;
        let top = pos.1 as f32 + y * scale;
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        (pt.x as f32) >= left
            && (pt.x as f32) < left + w * scale
            && (pt.y as f32) >= top
            && (pt.y as f32) < top + h * scale
    }
    #[cfg(not(windows))]
    {
        let _ = (window, expanded);
        false
    }
}

/// Ukuran kartu melebar aktual (logis); dipakai hit-test dan deteksi kursor.
pub fn update_shape(window: &Window, edge: Edge, expanded: bool, w: f32, h: f32) {
    CARD_W.store(w.to_bits(), Ordering::Relaxed);
    CARD_H.store(h.to_bits(), Ordering::Relaxed);
    EDGE_STATE.store(edge_id(edge), Ordering::Relaxed);
    EXPANDED_STATE.store(expanded, Ordering::Relaxed);
    SCALE.store(window.scale_factor().to_bits(), Ordering::Relaxed);
}

/// Animasi UI Windows aktif? False berarti pengguna memilih reduced motion.
pub fn animations_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
        };

        let mut enabled: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && enabled != 0
    }
    #[cfg(not(windows))]
    {
        true
    }
}

pub fn set_expanded(expanded: bool) {
    EXPANDED_STATE.store(expanded, Ordering::Relaxed);
}

/// Tampilkan/sembunyikan jendela island tanpa mengaktifkannya; ikon tray tetap hidup.
pub fn set_visible(window: &Window, visible: bool) {
    if SHOWN.swap(visible, Ordering::Relaxed) == visible {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};

        let _ = window;
        let hwnd = HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
        if hwnd.is_null() {
            return;
        }
        unsafe {
            ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Toggle `WS_EX_TRANSPARENT`: kursor di luar bentuk → klik tembus ke jendela lain.
/// Tanpa window region, jadi seluruh jendela tetap repaint dan tidak ada sisa area putih
/// saat aplikasi fullscreen di belakangnya di-minimize.
pub fn set_passthrough(window: &Window, passthrough: bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_TRANSPARENT,
        };

        let _ = window;
        let hwnd = HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
        if hwnd.is_null() {
            return;
        }
        if PASSTHROUGH.load(Ordering::Relaxed) == passthrough {
            return;
        }
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let new_style = if passthrough {
            style | WS_EX_TRANSPARENT as isize
        } else {
            style & !(WS_EX_TRANSPARENT as isize)
        };
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
            // Style baru langsung berlaku untuk hit-test klik berikutnya.
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        PASSTHROUGH.store(passthrough, Ordering::Relaxed);
    }
    #[cfg(not(windows))]
    let _ = (window, passthrough);
}

pub fn is_dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

pub fn take_drag_result() -> Option<(Edge, i32)> {
    PENDING_DRAG.lock().ok().and_then(|mut p| p.take())
}

/// Minta island menutup karena jendela kehilangan aktivasi/fokus (klik di luar).
pub fn take_close_request() -> bool {
    PENDING_CLOSE.swap(false, Ordering::Relaxed)
}

/// Subclass WndProc: hit-test bentuk aktual, tahan-drag pil ringkas, sinyal klik di luar.
pub fn install_click_through(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow,
            GWLP_WNDPROC, GWL_EXSTYLE, LWA_ALPHA, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW,
            WS_EX_LAYERED, WS_EX_TOOLWINDOW,
        };

        if INSTALLED.load(Ordering::Relaxed) {
            return;
        }
        let wh = window.window_handle();
        let Ok(raw) = wh.window_handle() else { return };
        let RawWindowHandle::Win32(win) = raw.as_raw() else {
            return;
        };
        let hwnd = win.hwnd.get() as _;
        let old = unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_WNDPROC,
                island_wnd_proc as *const () as usize as isize,
            )
        };
        if old != 0 {
            OLD_PROC.store(old, Ordering::Relaxed);
            HWND.store(hwnd as isize, Ordering::Relaxed);
            INSTALLED.store(true, Ordering::Relaxed);
            // WS_EX_TRANSPARENT baru membuat klik tembus lintas-proses bila jendela layered.
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let ex = (ex | WS_EX_LAYERED as isize | WS_EX_TOOLWINDOW as isize)
                    & !(WS_EX_APPWINDOW as isize);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                // Ex-style toolwindow baru melepas tombol taskbar setelah jendela disembunyikan lagi.
                ShowWindow(hwnd, SW_HIDE);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                add_tray_icon(hwnd);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
fn card_size() -> (f32, f32) {
    (
        f32::from_bits(CARD_W.load(Ordering::Relaxed)),
        f32::from_bits(CARD_H.load(Ordering::Relaxed)),
    )
}

#[cfg(windows)]
fn current_rect(expanded: bool) -> (f32, f32, f32, f32) {
    let edge = edge_from_id(EDGE_STATE.load(Ordering::Relaxed));
    let (w, h) = if expanded {
        card_size()
    } else {
        layout::collapsed_size(edge)
    };
    layout::card_rect(edge, w, h)
}

#[cfg(windows)]
fn stored_scale() -> f32 {
    let s = f32::from_bits(SCALE.load(Ordering::Relaxed));
    if s > 0.0 {
        s
    } else {
        1.0
    }
}

const TRAY_MSG: u32 = 0x8000 + 1; // WM_APP + 1

#[cfg(windows)]
unsafe fn add_tray_icon(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{LoadIconW, IDI_APPLICATION};

    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY_MSG,
        hIcon: LoadIconW(std::ptr::null_mut(), IDI_APPLICATION),
        ..Default::default()
    };
    for (slot, unit) in nid
        .szTip
        .iter_mut()
        .zip("Peeky - right-click for menu".encode_utf16())
    {
        *slot = unit;
    }
    Shell_NotifyIconW(NIM_ADD, &nid);
}

#[cfg(windows)]
unsafe fn remove_tray_icon(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};

    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
unsafe fn append_item(
    menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    label: &str,
    checked: bool,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{AppendMenuW, MF_CHECKED, MF_STRING};

    let text = wide(label);
    let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
    AppendMenuW(menu, flags, id, text.as_ptr());
}

#[cfg(windows)]
unsafe fn append_submenu(
    menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
    label: &str,
    sub: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{AppendMenuW, MF_POPUP};

    let text = wide(label);
    AppendMenuW(menu, MF_POPUP, sub as usize, text.as_ptr());
}

#[cfg(windows)]
unsafe fn show_tray_menu(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
        TrackPopupMenu, MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, WM_NULL,
    };

    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let glow_menu = CreatePopupMenu();
    if !glow_menu.is_null() {
        let current = CURRENT_GLOW.load(Ordering::Relaxed);
        for (i, step) in store::GLOW_STEPS.iter().enumerate() {
            let label = if *step == 0 {
                "Off".to_string()
            } else {
                format!("{step} px")
            };
            append_item(glow_menu, 10 + i, &label, current == *step);
        }
        append_submenu(menu, "Glow", glow_menu);
    }
    let accent_menu = CreatePopupMenu();
    if !accent_menu.is_null() {
        let current = CURRENT_ACCENT.load(Ordering::Relaxed);
        for (i, (name, _)) in store::ACCENT_PRESETS.iter().enumerate() {
            append_item(accent_menu, 20 + i, name, current == i);
        }
        append_submenu(menu, "Accent", accent_menu);
    }
    let clock = wide("Clock");
    AppendMenuW(
        menu,
        MF_STRING
            | if CURRENT_CLOCK.load(Ordering::Relaxed) {
                MF_CHECKED
            } else {
                0
            },
        40,
        clock.as_ptr(),
    );
    let notch = wide(if CURRENT_HIDDEN.load(Ordering::Relaxed) {
        "Show notch"
    } else {
        "Hide notch"
    });
    AppendMenuW(menu, MF_STRING, 41, notch.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    let quit = wide("Quit Peeky");
    AppendMenuW(menu, MF_STRING, 1, quit.as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    // Wajib foreground agar menu langsung tertutup saat klik di luar (kebiasaan tray Windows).
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    let cmd = cmd as usize;
    let change = if cmd == 1 {
        // PostQuitMessage tidak menghentikan event loop Slint; timer utama yang keluar.
        QUIT_REQUESTED.store(true, Ordering::Relaxed);
        None
    } else if (10..10 + store::GLOW_STEPS.len()).contains(&cmd) {
        Some(SettingChange::Glow(store::GLOW_STEPS[cmd - 10]))
    } else if (20..20 + store::ACCENT_PRESETS.len()).contains(&cmd) {
        Some(SettingChange::Accent(cmd - 20))
    } else if cmd == 40 {
        Some(SettingChange::Clock(!CURRENT_CLOCK.load(Ordering::Relaxed)))
    } else if cmd == 41 {
        Some(SettingChange::Hidden(
            !CURRENT_HIDDEN.load(Ordering::Relaxed),
        ))
    } else {
        None
    };
    if let Some(change) = change {
        if let Ok(mut pending) = PENDING_SETTING.lock() {
            *pending = Some(change);
        }
    }
}

/// Perubahan pengaturan yang dipilih dari menu tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingChange {
    Glow(u8),
    Accent(usize),
    Clock(bool),
    Hidden(bool),
}

pub fn take_setting_change() -> Option<SettingChange> {
    PENDING_SETTING.lock().ok().and_then(|mut p| p.take())
}

/// Sinkronkan centang menu tray dengan pengaturan aktif.
pub fn update_tray_settings(glow: u8, accent: &str, clock_on: bool, hidden: bool) {
    CURRENT_GLOW.store(store::nearest_glow(glow), Ordering::Relaxed);
    CURRENT_ACCENT.store(
        store::ACCENT_PRESETS
            .iter()
            .position(|(_, h)| *h == accent)
            .unwrap_or(usize::MAX),
        Ordering::Relaxed,
    );
    CURRENT_CLOCK.store(clock_on, Ordering::Relaxed);
    CURRENT_HIDDEN.store(hidden, Ordering::Relaxed);
}

pub fn take_quit_request() -> bool {
    QUIT_REQUESTED.swap(false, Ordering::Relaxed)
}

static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static EDGE_STATE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static EXPANDED_STATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CARD_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(420.0f32.to_bits());
static CARD_H: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(192.0f32.to_bits());
static SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1.0f32.to_bits());
static OLD_PROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DRAGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PASSTHROUGH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PENDING_CLOSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static QUIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CURRENT_GLOW: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(6);
static CURRENT_ACCENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CURRENT_CLOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CURRENT_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static PENDING_SETTING: std::sync::Mutex<Option<SettingChange>> = std::sync::Mutex::new(None);
static DRAG: std::sync::Mutex<Option<DragState>> = std::sync::Mutex::new(None);
static PENDING_DRAG: std::sync::Mutex<Option<(Edge, i32)>> = std::sync::Mutex::new(None);

#[derive(Clone, Copy)]
struct DragState {
    start_cursor: (i32, i32),
    start_window: (i32, i32),
    moved: bool,
}

#[cfg(windows)]
unsafe extern "system" fn island_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GetCursorPos, GetWindowRect, SetWindowPos, HTCLIENT,
        HTTRANSPARENT, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WM_ACTIVATE, WM_CAPTURECHANGED,
        WM_DESTROY, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST,
        WM_RBUTTONUP, WNDPROC,
    };

    if msg == TRAY_MSG && (lparam & 0xFFFF) as u32 == WM_RBUTTONUP {
        show_tray_menu(hwnd);
        return 0;
    }
    if msg == WM_DESTROY {
        remove_tray_icon(hwnd);
    }

    if msg == WM_NCHITTEST {
        let mut pt = POINT {
            x: (lparam & 0xFFFF) as u16 as i16 as i32,
            y: ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32,
        };
        ScreenToClient(hwnd, &mut pt);
        let scale = stored_scale();
        let (x, y, w, h) = current_rect(EXPANDED_STATE.load(Ordering::Relaxed));
        let left = x * scale;
        let top = y * scale;
        let px = pt.x as f32;
        let py = pt.y as f32;
        return if px >= left && px <= left + w * scale && py >= top && py <= top + h * scale {
            HTCLIENT as isize
        } else {
            HTTRANSPARENT as isize
        };
    }

    if msg == WM_ACTIVATE && (wparam & 0xFFFF) == 0 {
        PENDING_CLOSE.store(true, Ordering::Relaxed);
    }
    if msg == WM_KILLFOCUS {
        PENDING_CLOSE.store(true, Ordering::Relaxed);
    }

    if msg == WM_LBUTTONDOWN && !EXPANDED_STATE.load(Ordering::Relaxed) {
        let mut cursor = POINT { x: 0, y: 0 };
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        GetCursorPos(&mut cursor);
        GetWindowRect(hwnd, &mut rc);
        if let Ok(mut drag) = DRAG.lock() {
            *drag = Some(DragState {
                start_cursor: (cursor.x, cursor.y),
                start_window: (rc.left, rc.top),
                moved: false,
            });
        }
        DRAGGING.store(true, Ordering::Relaxed);
        SetCapture(hwnd);
        return 0;
    }

    if msg == WM_MOUSEMOVE && DRAGGING.load(Ordering::Relaxed) {
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        if let Ok(mut guard) = DRAG.lock() {
            if let Some(drag) = guard.as_mut() {
                let dx = cursor.x - drag.start_cursor.0;
                let dy = cursor.y - drag.start_cursor.1;
                if dx.abs() > 4 || dy.abs() > 4 {
                    drag.moved = true;
                }
                if drag.moved {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        drag.start_window.0 + dx,
                        drag.start_window.1 + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
        return 0;
    }

    if msg == WM_LBUTTONUP && DRAGGING.load(Ordering::Relaxed) {
        DRAGGING.store(false, Ordering::Relaxed);
        let drag = DRAG.lock().ok().and_then(|mut d| d.take());
        ReleaseCapture();
        if let Some(drag) = drag {
            if drag.moved {
                finish_drag(hwnd, drag);
            }
        }
        return 0;
    }

    if msg == WM_CAPTURECHANGED && DRAGGING.load(Ordering::Relaxed) {
        DRAGGING.store(false, Ordering::Relaxed);
        if let Ok(mut drag) = DRAG.lock() {
            *drag = None;
        }
        return 0;
    }

    let old = OLD_PROC.load(Ordering::Relaxed);
    if old == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let old_proc: WNDPROC = std::mem::transmute(old);
    CallWindowProcW(old_proc, hwnd, msg, wparam, lparam)
}

/// Lepas drag: tempel ke tepi terdekat (auto-center di sepertiga tengah), simpan posisi baru.
#[cfg(windows)]
unsafe fn finish_drag(hwnd: windows_sys::Win32::Foundation::HWND, drag: DragState) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER,
    };

    let mut cursor = POINT { x: 0, y: 0 };
    GetCursorPos(&mut cursor);
    let win_x = (drag.start_window.0 + cursor.x - drag.start_cursor.0) as f32;
    let win_y = (drag.start_window.1 + cursor.y - drag.start_cursor.1) as f32;
    let scale = stored_scale();
    let current_edge = edge_from_id(EDGE_STATE.load(Ordering::Relaxed));
    let (cw, ch) = layout::collapsed_size(current_edge);
    let (rx, ry, rw, rh) = layout::card_rect(current_edge, cw, ch);
    let cx = (win_x + (rx + rw / 2.0) * scale) / scale;
    let cy = (win_y + (ry + rh / 2.0) * scale) / scale;
    let sw = GetSystemMetrics(SM_CXSCREEN) as f32 / scale;
    let sh = GetSystemMetrics(SM_CYSCREEN) as f32 / scale;
    let edge = layout::snap_edge(cx, cy, sw, sh);
    let (ew, eh) = layout::collapsed_size(edge);
    let extent = match edge {
        Edge::Top | Edge::Bottom => ew,
        Edge::Left | Edge::Right => eh,
    };
    let offset = layout::snap_offset(edge, cx, cy, extent, sw, sh);
    let (ox, oy) = layout::window_origin(edge, offset as f32, sw, sh);
    SetWindowPos(
        hwnd,
        std::ptr::null_mut(),
        (ox * scale).round() as i32,
        (oy * scale).round() as i32,
        0,
        0,
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
    EDGE_STATE.store(edge_id(edge), Ordering::Relaxed);
    if let Ok(mut pending) = PENDING_DRAG.lock() {
        *pending = Some((edge, offset));
    }
}
