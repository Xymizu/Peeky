use std::sync::atomic::Ordering;

use slint::{PhysicalPosition, Window};

use crate::layout;
use crate::store::Edge;

/// Tepi aktif (0 atas, 1 bawah, 2 kiri, 3 kanan) untuk hit-test & region.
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

/// Jendela selalu logis 460×320; kartu di dalamnya menempel ke tepi aktif.
pub fn place_window(window: &Window, edge: Edge, offset: i32) {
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
        let (cw, ch) = card_size();
        let (x, y, w, h) = layout::card_rect(
            edge_from_id(EDGE_STATE.load(Ordering::Relaxed)),
            expanded,
            cw,
            ch,
        );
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

/// Ukuran kartu melebar aktual (logis); dipakai hit-test, region, dan deteksi kursor.
pub fn update_shape(window: &Window, edge: Edge, expanded: bool, w: f32, h: f32) {
    CARD_W.store(w.to_bits(), Ordering::Relaxed);
    CARD_H.store(h.to_bits(), Ordering::Relaxed);
    EDGE_STATE.store(edge_id(edge), Ordering::Relaxed);
    EXPANDED_STATE.store(expanded, Ordering::Relaxed);
    #[cfg(windows)]
    {
        let _ = window;
        let was_expanded = REGION_KEY
            .lock()
            .ok()
            .and_then(|k| *k)
            .map(|k| k.1)
            .unwrap_or(false);
        // Tunda pengecilan region agar animasi tutup 200 ms tidak terpotong.
        if !expanded && was_expanded {
            if let Ok(mut d) = SHRINK_DEADLINE.lock() {
                if d.is_none() {
                    *d = Some(std::time::Instant::now() + std::time::Duration::from_millis(230));
                }
            }
            return;
        }
        if let Ok(mut d) = SHRINK_DEADLINE.lock() {
            *d = None;
        }
        let hwnd = HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
        if !hwnd.is_null() {
            apply_region_for(hwnd);
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Dipanggil timer 30 ms: terapkan pengecilan region yang tertunda setelah animasi tutup.
pub fn tick_region() {
    #[cfg(windows)]
    {
        let due = match SHRINK_DEADLINE.lock() {
            Ok(mut d) => match *d {
                Some(t) if std::time::Instant::now() >= t => {
                    *d = None;
                    true
                }
                _ => false,
            },
            Err(_) => false,
        };
        if due {
            let hwnd = HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
            if !hwnd.is_null() {
                apply_region_for(hwnd);
            }
        }
    }
}

pub fn set_expanded(expanded: bool) {
    EXPANDED_STATE.store(expanded, Ordering::Relaxed);
}

pub fn is_dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

pub fn take_drag_result() -> Option<(Edge, i32)> {
    PENDING_DRAG.lock().ok().and_then(|mut p| p.take())
}

/// Subclass WndProc: region = bentuk aktual (klik di luar bentuk tembus lintas-proses),
/// tahan-drag pada pil ringkas untuk memindahkan island ke tepi terdekat.
pub fn install_click_through(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowLongPtrW, GWLP_WNDPROC};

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
            apply_region_for(hwnd);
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
fn window_scale(hwnd: windows_sys::Win32::Foundation::HWND) -> f32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    let mut rc = windows_sys::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetClientRect(hwnd, &mut rc) };
    let w = (rc.right - rc.left) as f32;
    if w > 0.0 {
        w / layout::WINDOW_W
    } else {
        1.0
    }
}

#[cfg(windows)]
static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static EDGE_STATE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static EXPANDED_STATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CARD_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(420.0f32.to_bits());
static CARD_H: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(192.0f32.to_bits());
#[cfg(windows)]
static OLD_PROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DRAGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
static REGION_KEY: std::sync::Mutex<Option<(i32, bool, u32, u32)>> = std::sync::Mutex::new(None);
static SHRINK_DEADLINE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static DRAG: std::sync::Mutex<Option<DragState>> = std::sync::Mutex::new(None);
static PENDING_DRAG: std::sync::Mutex<Option<(Edge, i32)>> = std::sync::Mutex::new(None);

#[cfg(windows)]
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
        HTTRANSPARENT, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WM_CAPTURECHANGED, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WNDPROC,
    };

    if msg == WM_NCHITTEST {
        let mut pt = POINT {
            x: (lparam & 0xFFFF) as u16 as i16 as i32,
            y: ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32,
        };
        ScreenToClient(hwnd, &mut pt);
        let scale = window_scale(hwnd);
        let (cw, ch) = card_size();
        let (x, y, w, h) = layout::card_rect(
            edge_from_id(EDGE_STATE.load(Ordering::Relaxed)),
            EXPANDED_STATE.load(Ordering::Relaxed),
            cw,
            ch,
        );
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

/// Lepas drag: tempel ke tepi terdekat, simpan posisi baru, laporkan ke loop utama.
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
    let scale = window_scale(hwnd);
    let (rx, ry, rw, rh) = layout::card_rect(
        edge_from_id(EDGE_STATE.load(Ordering::Relaxed)),
        false,
        0.0,
        0.0,
    );
    let cx = (win_x + (rx + rw / 2.0) * scale) / scale;
    let cy = (win_y + (ry + rh / 2.0) * scale) / scale;
    let sw = GetSystemMetrics(SM_CXSCREEN) as f32 / scale;
    let sh = GetSystemMetrics(SM_CYSCREEN) as f32 / scale;
    let edge = layout::snap_edge(cx, cy, sw, sh);
    let along = match edge {
        Edge::Top | Edge::Bottom => cx - sw / 2.0,
        Edge::Left | Edge::Right => cy - sh / 2.0,
    };
    let offset = layout::clamp_offset(along, edge, layout::COLLAPSED_LONG, sw, sh);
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
    apply_region_for(hwnd);
}

/// Batasi area jendela ke bentuk aktual; klik di luar region langsung ke jendela lain.
#[cfg(windows)]
fn apply_region_for(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn};

    let edge = EDGE_STATE.load(Ordering::Relaxed);
    let expanded = EXPANDED_STATE.load(Ordering::Relaxed);
    let cw = CARD_W.load(Ordering::Relaxed);
    let ch = CARD_H.load(Ordering::Relaxed);
    let key = (edge, expanded, cw, ch);
    if let Ok(mut last) = REGION_KEY.lock() {
        if *last == Some(key) {
            return;
        }
        *last = Some(key);
    }
    let scale = window_scale(hwnd);
    let (x, y, w, h) = layout::card_rect(
        edge_from_id(edge),
        expanded,
        f32::from_bits(cw),
        f32::from_bits(ch),
    );
    let x1 = (x * scale).floor() as i32;
    let y1 = (y * scale).floor() as i32;
    let x2 = ((x + w) * scale).ceil() as i32;
    let y2 = ((y + h) * scale).ceil() as i32;
    let rgn = unsafe { CreateRectRgn(x1, y1, x2, y2) };
    if rgn.is_null() {
        return;
    }
    if unsafe { SetWindowRgn(hwnd, rgn, 1) } == 0 {
        unsafe { DeleteObject(rgn) };
    }
}
