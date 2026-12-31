use crate::store::Edge;

pub const WINDOW_W: f32 = 640.0;
pub const WINDOW_H: f32 = 460.0;
pub const ROW_H: f32 = 36.0;
pub const PAGE_SIZE: usize = 5;

/// Jumlah halaman daftar; daftar kosong tetap 1 halaman.
pub fn page_count(len: usize) -> usize {
    len.div_ceil(PAGE_SIZE).max(1)
}

pub fn clamp_page(page: usize, len: usize) -> usize {
    page.min(page_count(len) - 1)
}

/// Potongan item untuk satu halaman (maks `PAGE_SIZE`).
pub fn page_slice<T>(items: &[T], page: usize) -> &[T] {
    let start = clamp_page(page, items.len()) * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(items.len());
    items.get(start..end).unwrap_or(&[])
}
pub const COLLAPSED_LONG: f32 = 220.0;
pub const COLLAPSED_SHORT: f32 = 32.0;
pub const SMALL_W: f32 = 120.0;
pub const SMALL_H: f32 = 32.0;

/// Mode konten yang sedang tampil di kartu melebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Todo,
    Alarm,
    Clipboard,
    Notes,
}

impl Mode {
    pub fn from_id(id: i32) -> Mode {
        match id {
            1 => Mode::Alarm,
            2 => Mode::Clipboard,
            3 => Mode::Notes,
            _ => Mode::Todo,
        }
    }

    pub fn id(self) -> i32 {
        match self {
            Mode::Todo => 0,
            Mode::Alarm => 1,
            Mode::Clipboard => 2,
            Mode::Notes => 3,
        }
    }
}

// Sisakan 14 px per sisi untuk shoulder cekung notch (12 px) agar tidak terpotong jendela.
pub const MAX_W: f32 = 612.0;
pub const FORM_W: f32 = 580.0;
pub const ALERT_W: f32 = 580.0;
pub const ALERT_H: f32 = 140.0;
pub const DETAIL_W: f32 = 540.0;
pub const DETAIL_H: f32 = 188.0;
pub const DETAIL_H_NOTES: f32 = 238.0;
pub const CONFIRM_W: f32 = 420.0;
pub const CONFIRM_H: f32 = 148.0;

/// Layar yang sedang menutupi form (menentukan ukuran kartu yang menyusut mengikuti isi).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Detail,
    Confirm,
    Alert,
}

pub struct Counts {
    pub todo: usize,
    pub alarm: usize,
    pub temp: usize,
    pub note: usize,
}

/// Lebar kartu Clipboard mengikuti teks terpanjang (perkiraan 8 px/char font 15).
/// Ruang 64 px untuk panah kiri/kanan selalu disisihkan walau daftar ≤ 5 item.
pub fn clipboard_width(temps: &[String]) -> f32 {
    let longest = temps.iter().map(|t| t.chars().count()).max().unwrap_or(0);
    let need = 40.0 + 64.0 + 24.0 + longest as f32 * 8.0;
    // Minimal selebar form agar baris 4 chip mode + Clock + gear tetap muat.
    need.clamp(FORM_W, MAX_W)
}

/// Ukuran kartu melebar; konstanta y harus sama dengan `ui/island.slint`.
pub fn card_size(
    mode: Mode,
    extra_row: bool,
    counts: &Counts,
    temps: &[String],
    overlay: Overlay,
) -> (f32, f32) {
    match overlay {
        Overlay::Alert => return (ALERT_W, ALERT_H),
        Overlay::Confirm => return (CONFIRM_W, CONFIRM_H),
        Overlay::Detail => {
            let h = if mode == Mode::Notes {
                DETAIL_H_NOTES
            } else {
                DETAIL_H
            };
            return (DETAIL_W, h);
        }
        Overlay::None => {}
    }
    let rows = match mode {
        Mode::Todo => counts.todo,
        Mode::Alarm => counts.alarm,
        Mode::Clipboard => counts.temp,
        Mode::Notes => counts.note,
    };
    let list_h = if rows == 0 {
        ROW_H
    } else {
        rows.min(PAGE_SIZE) as f32 * ROW_H
    };
    let base = match mode {
        Mode::Todo => 176.0,
        Mode::Alarm if extra_row => 252.0,
        Mode::Alarm => 210.0,
        Mode::Clipboard => 132.0,
        Mode::Notes => 202.0,
    };
    let width = match mode {
        Mode::Clipboard => clipboard_width(temps),
        Mode::Todo | Mode::Alarm | Mode::Notes => FORM_W,
    };
    (width, base + list_h)
}

/// Ukuran pil ringkas horizontal di semua tepi: memanjang saat jam atau event aktif, kecil saat kosong.
pub fn collapsed_size(wide: bool) -> (f32, f32) {
    if wide {
        (COLLAPSED_LONG, COLLAPSED_SHORT)
    } else {
        (SMALL_W, SMALL_H)
    }
}

/// Persegi (x, y, w, h) di dalam jendela logis 460×320, menempel ke tepi aktif.
pub fn card_rect(edge: Edge, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let x = match edge {
        Edge::Left => 0.0,
        Edge::Right => WINDOW_W - w,
        Edge::Top | Edge::Bottom => (WINDOW_W - w) / 2.0,
    };
    let y = match edge {
        Edge::Top => 0.0,
        Edge::Bottom => WINDOW_H - h,
        Edge::Left | Edge::Right => (WINDOW_H - h) / 2.0,
    };
    (x, y, w, h)
}

/// Posisi kiri-atas jendela logis di layar; offset diukur dari tengah sepanjang tepi.
pub fn window_origin(edge: Edge, offset: f32, screen_w: f32, screen_h: f32) -> (f32, f32) {
    match edge {
        Edge::Top => ((screen_w - WINDOW_W) / 2.0 + offset, 0.0),
        Edge::Bottom => ((screen_w - WINDOW_W) / 2.0 + offset, screen_h - WINDOW_H),
        Edge::Left => (0.0, (screen_h - WINDOW_H) / 2.0 + offset),
        Edge::Right => (screen_w - WINDOW_W, (screen_h - WINDOW_H) / 2.0 + offset),
    }
}

/// Tepi terdekat dari titik tengah pil (koordinat layar logis).
pub fn snap_edge(cx: f32, cy: f32, screen_w: f32, screen_h: f32) -> Edge {
    let candidates = [
        (Edge::Top, cy),
        (Edge::Bottom, screen_h - cy),
        (Edge::Left, cx),
        (Edge::Right, screen_w - cx),
    ];
    candidates
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|c| c.0)
        .unwrap_or(Edge::Top)
}

/// Offset dari tengah sepanjang tepi, di-clamp agar kartu (extent sepanjang tepi) tetap di layar.
pub fn clamp_offset(offset: f32, edge: Edge, extent: f32, screen_w: f32, screen_h: f32) -> i32 {
    let along = match edge {
        Edge::Top | Edge::Bottom => screen_w,
        Edge::Left | Edge::Right => screen_h,
    };
    let max = ((along - extent) / 2.0).max(0.0);
    offset.clamp(-max, max).round() as i32
}

/// Offset akhir saat drop: auto-center (0) bila berada di sepertiga tengah tepi, lalu di-clamp.
pub fn snap_offset(edge: Edge, cx: f32, cy: f32, extent: f32, screen_w: f32, screen_h: f32) -> i32 {
    let (along, from_center) = match edge {
        Edge::Top | Edge::Bottom => (screen_w, cx - screen_w / 2.0),
        Edge::Left | Edge::Right => (screen_h, cy - screen_h / 2.0),
    };
    let offset = if from_center.abs() <= along / 6.0 {
        0.0
    } else {
        from_center
    };
    clamp_offset(offset, edge, extent, screen_w, screen_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(todo: usize, alarm: usize, temp: usize) -> Counts {
        Counts {
            todo,
            alarm,
            temp,
            note: 0,
        }
    }

    #[test]
    fn mode_id_roundtrip() {
        for m in [Mode::Todo, Mode::Alarm, Mode::Clipboard, Mode::Notes] {
            assert_eq!(Mode::from_id(m.id()), m);
        }
        assert_eq!(Mode::from_id(99), Mode::Todo);
    }

    #[test]
    fn clipboard_width_follows_longest_text_with_limits() {
        assert_eq!(clipboard_width(&[]), FORM_W);
        let short = vec!["halo".to_string(), "dunia".to_string()];
        assert_eq!(clipboard_width(&short), FORM_W);
        // 128 px padding (termasuk ruang panah 64 px) + 57 char * 8 px = 584 px.
        let medium = vec!["a".repeat(57)];
        let w = clipboard_width(&medium);
        assert!(w > FORM_W && w < MAX_W, "w={w}");
        let long = vec!["a".repeat(200)];
        assert_eq!(clipboard_width(&long), MAX_W);
    }

    #[test]
    fn todo_height_follows_visible_rows_capped_at_five() {
        let (w, h0) = card_size(Mode::Todo, false, &counts(0, 0, 0), &[], Overlay::None);
        assert_eq!((w, h0), (FORM_W, 176.0 + ROW_H));
        let (_, h1) = card_size(Mode::Todo, false, &counts(1, 0, 0), &[], Overlay::None);
        assert_eq!(h1, 176.0 + ROW_H);
        let (_, h3) = card_size(Mode::Todo, false, &counts(3, 0, 0), &[], Overlay::None);
        assert_eq!(h3, 176.0 + 3.0 * ROW_H);
        let (_, h5) = card_size(Mode::Todo, false, &counts(5, 0, 0), &[], Overlay::None);
        assert_eq!(h5, 176.0 + 5.0 * ROW_H);
        let (_, h9) = card_size(Mode::Todo, false, &counts(9, 0, 0), &[], Overlay::None);
        assert_eq!(h9, 176.0 + 5.0 * ROW_H);
    }

    #[test]
    fn alarm_height_grows_with_extra_row_and_rows_and_fits_window() {
        let (w, h) = card_size(Mode::Alarm, false, &counts(0, 0, 0), &[], Overlay::None);
        assert_eq!((w, h), (FORM_W, 210.0 + ROW_H));
        let (_, h) = card_size(Mode::Alarm, true, &counts(0, 0, 0), &[], Overlay::None);
        assert_eq!(h, 252.0 + ROW_H);
        let (_, h) = card_size(Mode::Alarm, true, &counts(0, 3, 0), &[], Overlay::None);
        assert_eq!(h, 252.0 + 3.0 * ROW_H);
        let (_, h) = card_size(Mode::Alarm, true, &counts(0, 9, 0), &[], Overlay::None);
        assert_eq!(h, 252.0 + 5.0 * ROW_H);
        assert!(h <= WINDOW_H);
        let (_, h) = card_size(Mode::Todo, false, &counts(9, 0, 0), &[], Overlay::None);
        assert!(h <= WINDOW_H);
    }

    #[test]
    fn pagination_splits_five_per_page_and_clamps() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(1), 1);
        assert_eq!(page_count(5), 1);
        assert_eq!(page_count(6), 2);
        assert_eq!(page_count(10), 2);
        assert_eq!(page_count(11), 3);
        assert_eq!(clamp_page(5, 10), 1);
        assert_eq!(clamp_page(5, 6), 1);
        assert_eq!(clamp_page(2, 5), 0);
        let items: Vec<usize> = (0..11).collect();
        assert_eq!(page_slice(&items, 0), &[0, 1, 2, 3, 4]);
        assert_eq!(page_slice(&items, 1), &[5, 6, 7, 8, 9]);
        assert_eq!(page_slice(&items, 2), &[10]);
        assert_eq!(page_slice(&items, 99), &[10]);
        assert_eq!(page_slice::<usize>(&[], 0), &[] as &[usize]);
        let six: Vec<usize> = (0..6).collect();
        assert_eq!(page_slice(&six, 1), &[5]);
    }

    #[test]
    fn clipboard_card_is_narrower_than_form_and_follows_rows() {
        let short = vec!["satu".to_string(), "dua".to_string()];
        let (w, h) = card_size(
            Mode::Clipboard,
            false,
            &counts(0, 0, 2),
            &short,
            Overlay::None,
        );
        assert_eq!(w, FORM_W);
        assert_eq!(h, 132.0 + 2.0 * ROW_H);
        let (_, h) = card_size(Mode::Clipboard, false, &counts(0, 0, 0), &[], Overlay::None);
        assert_eq!(h, 132.0 + ROW_H);
    }

    #[test]
    fn collapsed_shape_keeps_same_height_with_or_without_clock_or_event() {
        assert_eq!(collapsed_size(false), (120.0, 32.0));
        assert_eq!(collapsed_size(true), (220.0, 32.0));
        let (w, h) = collapsed_size(true);
        assert_eq!(card_rect(Edge::Top, w, h), (210.0, 0.0, 220.0, 32.0));
        let y = (WINDOW_H - 32.0) / 2.0;
        assert_eq!(
            card_rect(Edge::Bottom, w, h),
            (210.0, WINDOW_H - 32.0, 220.0, 32.0)
        );
        assert_eq!(card_rect(Edge::Left, w, h), (0.0, y, 220.0, 32.0));
        assert_eq!(card_rect(Edge::Right, w, h), (420.0, y, 220.0, 32.0));
        let (w, h) = collapsed_size(false);
        assert_eq!(card_rect(Edge::Left, w, h), (0.0, y, 120.0, 32.0));
        assert_eq!(card_rect(Edge::Right, w, h), (520.0, y, 120.0, 32.0));
    }

    #[test]
    fn expanded_card_anchors_to_edge_and_centers_along_it() {
        assert_eq!(
            card_rect(Edge::Top, 360.0, 192.0),
            (140.0, 0.0, 360.0, 192.0)
        );
        assert_eq!(
            card_rect(Edge::Bottom, 360.0, 192.0),
            (140.0, WINDOW_H - 192.0, 360.0, 192.0)
        );
        let y = (WINDOW_H - 250.0) / 2.0;
        assert_eq!(card_rect(Edge::Left, 420.0, 250.0), (0.0, y, 420.0, 250.0));
        assert_eq!(
            card_rect(Edge::Right, 420.0, 250.0),
            (220.0, y, 420.0, 250.0)
        );
    }

    #[test]
    fn window_origin_follows_edge_and_offset() {
        assert_eq!(window_origin(Edge::Top, 0.0, 1920.0, 1080.0), (640.0, 0.0));
        assert_eq!(
            window_origin(Edge::Bottom, 100.0, 1920.0, 1080.0),
            (740.0, 1080.0 - WINDOW_H)
        );
        assert_eq!(
            window_origin(Edge::Left, 0.0, 1920.0, 1080.0),
            (0.0, (1080.0 - WINDOW_H) / 2.0)
        );
        assert_eq!(
            window_origin(Edge::Right, -50.0, 1920.0, 1080.0),
            (1920.0 - WINDOW_W, (1080.0 - WINDOW_H) / 2.0 - 50.0)
        );
    }

    #[test]
    fn snap_edge_picks_nearest_screen_edge() {
        assert_eq!(snap_edge(960.0, 10.0, 1920.0, 1080.0), Edge::Top);
        assert_eq!(snap_edge(960.0, 1070.0, 1920.0, 1080.0), Edge::Bottom);
        assert_eq!(snap_edge(5.0, 540.0, 1920.0, 1080.0), Edge::Left);
        assert_eq!(snap_edge(1915.0, 540.0, 1920.0, 1080.0), Edge::Right);
    }

    #[test]
    fn clamp_offset_keeps_card_on_screen() {
        assert_eq!(clamp_offset(2000.0, Edge::Top, 420.0, 1920.0, 1080.0), 750);
        assert_eq!(
            clamp_offset(-2000.0, Edge::Bottom, 360.0, 1920.0, 1080.0),
            -780
        );
        assert_eq!(clamp_offset(900.0, Edge::Left, 250.0, 1920.0, 1080.0), 415);
        assert_eq!(
            clamp_offset(-900.0, Edge::Right, 250.0, 1920.0, 1080.0),
            -415
        );
        assert_eq!(clamp_offset(12.4, Edge::Top, 220.0, 1920.0, 1080.0), 12);
    }

    #[test]
    fn snap_offset_auto_centers_inside_middle_third() {
        assert_eq!(
            snap_offset(Edge::Top, 960.0, 10.0, 220.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Top, 1280.0, 10.0, 220.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Top, 640.0, 10.0, 220.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Bottom, 1290.0, 10.0, 220.0, 1920.0, 1080.0),
            330
        );
        assert_eq!(
            snap_offset(Edge::Left, 5.0, 540.0, 220.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Right, 5.0, 100.0, 220.0, 1920.0, 1080.0),
            -430
        );
        assert_eq!(
            snap_offset(Edge::Right, 5.0, 720.0, 220.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Top, 0.0, 10.0, 420.0, 1920.0, 1080.0),
            -750
        );
    }

    #[test]
    fn min_card_width_fits_chip_row_with_padding() {
        let (w, _) = card_size(Mode::Clipboard, false, &counts(0, 0, 0), &[], Overlay::None);
        // 5 chip mode + gear (540 px) + padding 20 px kiri-kanan.
        assert!(w >= 540.0 + 40.0);
    }

    #[test]
    fn notes_card_is_form_width_and_grows_with_rows() {
        let note = |n| Counts {
            todo: 0,
            alarm: 0,
            temp: 0,
            note: n,
        };
        let (w, h) = card_size(Mode::Notes, false, &note(0), &[], Overlay::None);
        assert_eq!((w, h), (FORM_W, 202.0 + ROW_H));
        let (_, h10) = card_size(Mode::Notes, false, &note(10), &[], Overlay::None);
        assert_eq!(h10, 202.0 + 5.0 * ROW_H);
        assert!(h10 <= WINDOW_H);
    }

    #[test]
    fn alerting_uses_fixed_alert_size() {
        let (w, h) = card_size(
            Mode::Clipboard,
            true,
            &counts(5, 5, 5),
            &["a".repeat(200)],
            Overlay::Alert,
        );
        assert_eq!((w, h), (ALERT_W, ALERT_H));
    }

    #[test]
    fn detail_and_confirm_shrink_card_to_fit_content() {
        let rows = counts(3, 3, 3);
        let (w, h) = card_size(Mode::Alarm, true, &rows, &[], Overlay::Detail);
        assert_eq!((w, h), (DETAIL_W, DETAIL_H));
        assert!(w < FORM_W);
        assert!(h < 252.0 + ROW_H);
        let (w, h) = card_size(Mode::Notes, false, &rows, &[], Overlay::Detail);
        assert_eq!((w, h), (DETAIL_W, DETAIL_H_NOTES));
        let (w, h) = card_size(Mode::Alarm, true, &rows, &[], Overlay::Confirm);
        assert_eq!((w, h), (CONFIRM_W, CONFIRM_H));
        assert!(w < DETAIL_W && h < DETAIL_H);
    }
}
