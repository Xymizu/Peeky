use crate::store::Edge;

pub const WINDOW_W: f32 = 640.0;
pub const WINDOW_H: f32 = 460.0;
pub const ROW_H: f32 = 36.0;

pub const CARD_W: f32 = 420.0;
pub const CARD_MAX_H: f32 = 360.0;
pub const PAD: f32 = 16.0;
pub const TOP_BAR_H: f32 = 32.0;
pub const GAP: f32 = 12.0;
pub const EMPTY_H: f32 = 36.0;

pub const COMPACT_W: f32 = 200.0;
pub const COMPACT_H: f32 = 32.0;
pub const COMPACT_SIDE_W: f32 = 32.0;
pub const COMPACT_SIDE_H: f32 = 120.0;

/// Tinggi form di `ui/island.slint` (termasuk baris preview dan error).
pub const FORM_TODO_H: f32 = 110.0;
pub const FORM_ALARM_H: f32 = 150.0;
pub const FORM_ALARM_EXTRA_H: f32 = 190.0;
pub const FORM_CLIP_H: f32 = 52.0;
pub const FORM_NOTES_H: f32 = 124.0;
pub const DETAIL_H: f32 = 184.0;
pub const DETAIL_H_NOTES: f32 = 228.0;
pub const CONFIRM_H: f32 = 120.0;
pub const ALERT_H: f32 = 120.0;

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

/// Ukuran kartu melebar; konstanta y harus sama dengan `ui/island.slint`.
pub fn card_size(
    mode: Mode,
    extra_row: bool,
    form_open: bool,
    counts: &Counts,
    overlay: Overlay,
) -> (f32, f32) {
    match overlay {
        Overlay::Alert => return (CARD_W, ALERT_H),
        Overlay::Confirm => return (CARD_W, CONFIRM_H),
        Overlay::Detail => {
            let h = if mode == Mode::Notes {
                DETAIL_H_NOTES
            } else {
                DETAIL_H
            };
            return (CARD_W, h);
        }
        Overlay::None => {}
    }
    let form_h = if form_open {
        match mode {
            Mode::Todo => FORM_TODO_H,
            Mode::Alarm if extra_row => FORM_ALARM_EXTRA_H,
            Mode::Alarm => FORM_ALARM_H,
            Mode::Clipboard => FORM_CLIP_H,
            Mode::Notes => FORM_NOTES_H,
        }
    } else {
        0.0
    };
    let base = PAD + TOP_BAR_H + GAP + form_h + if form_open { GAP } else { 0.0 } + PAD;
    let rows = match mode {
        Mode::Todo => counts.todo,
        Mode::Alarm => counts.alarm,
        Mode::Clipboard => counts.temp,
        Mode::Notes => counts.note,
    };
    let list_h = if rows == 0 {
        EMPTY_H
    } else {
        rows as f32 * ROW_H
    };
    (CARD_W, (base + list_h).min(CARD_MAX_H))
}

/// Ukuran pil ringkas: 200×32 di tepi atas/bawah, 32×120 di tepi kiri/kanan.
pub fn collapsed_size(edge: Edge) -> (f32, f32) {
    match edge {
        Edge::Left | Edge::Right => (COMPACT_SIDE_W, COMPACT_SIDE_H),
        Edge::Top | Edge::Bottom => (COMPACT_W, COMPACT_H),
    }
}

/// Persegi (x, y, w, h) di dalam jendela logis, menempel ke tepi aktif.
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

    fn counts(todo: usize, alarm: usize, temp: usize, note: usize) -> Counts {
        Counts {
            todo,
            alarm,
            temp,
            note,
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
    fn open_card_is_420_wide_and_height_follows_rows() {
        let empty = counts(0, 0, 0, 0);
        let (w, h) = card_size(Mode::Todo, false, false, &empty, Overlay::None);
        assert_eq!((w, h), (CARD_W, PAD + TOP_BAR_H + GAP + EMPTY_H + PAD));
        let (_, h3) = card_size(Mode::Todo, false, false, &counts(3, 0, 0, 0), Overlay::None);
        assert_eq!(h3, PAD + TOP_BAR_H + GAP + 3.0 * ROW_H + PAD);
        let (_, h7) = card_size(Mode::Todo, false, false, &counts(7, 0, 0, 0), Overlay::None);
        assert!(h7 <= CARD_MAX_H);
        let (_, h20) = card_size(
            Mode::Todo,
            false,
            false,
            &counts(20, 0, 0, 0),
            Overlay::None,
        );
        assert_eq!(h20, CARD_MAX_H);
    }

    #[test]
    fn form_open_adds_its_height_and_alarm_extra_row() {
        let rows = counts(2, 2, 2, 2);
        let (_, closed) = card_size(Mode::Todo, false, false, &rows, Overlay::None);
        let (_, open) = card_size(Mode::Todo, false, true, &rows, Overlay::None);
        assert_eq!(open - closed, FORM_TODO_H + GAP);
        let (_, daily) = card_size(Mode::Alarm, false, true, &rows, Overlay::None);
        let (_, extra) = card_size(Mode::Alarm, true, true, &rows, Overlay::None);
        assert_eq!(extra - daily, FORM_ALARM_EXTRA_H - FORM_ALARM_H);
        let (_, clip) = card_size(Mode::Clipboard, false, true, &rows, Overlay::None);
        assert_eq!(
            clip,
            PAD + TOP_BAR_H + GAP + FORM_CLIP_H + GAP + 2.0 * ROW_H + PAD
        );
        let (_, notes) = card_size(Mode::Notes, false, true, &rows, Overlay::None);
        assert_eq!(
            notes,
            PAD + TOP_BAR_H + GAP + FORM_NOTES_H + GAP + 2.0 * ROW_H + PAD
        );
    }

    #[test]
    fn long_lists_stay_within_max_height_for_every_mode() {
        let many = counts(20, 20, 20, 20);
        for mode in [Mode::Todo, Mode::Alarm, Mode::Clipboard, Mode::Notes] {
            for form_open in [false, true] {
                let (w, h) = card_size(mode, true, form_open, &many, Overlay::None);
                assert_eq!(w, CARD_W);
                assert!(h <= CARD_MAX_H, "mode={mode:?} form={form_open} h={h}");
            }
        }
    }

    #[test]
    fn collapsed_pill_is_200x32_horizontally_and_32x120_vertically() {
        assert_eq!(collapsed_size(Edge::Top), (200.0, 32.0));
        assert_eq!(collapsed_size(Edge::Bottom), (200.0, 32.0));
        assert_eq!(collapsed_size(Edge::Left), (32.0, 120.0));
        assert_eq!(collapsed_size(Edge::Right), (32.0, 120.0));
        assert_eq!(
            card_rect(Edge::Top, 200.0, 32.0),
            ((WINDOW_W - 200.0) / 2.0, 0.0, 200.0, 32.0)
        );
        assert_eq!(
            card_rect(Edge::Bottom, 200.0, 32.0),
            ((WINDOW_W - 200.0) / 2.0, WINDOW_H - 32.0, 200.0, 32.0)
        );
        let y = (WINDOW_H - 120.0) / 2.0;
        assert_eq!(card_rect(Edge::Left, 32.0, 120.0), (0.0, y, 32.0, 120.0));
        assert_eq!(
            card_rect(Edge::Right, 32.0, 120.0),
            (WINDOW_W - 32.0, y, 32.0, 120.0)
        );
    }

    #[test]
    fn expanded_card_anchors_to_edge_and_centers_along_it() {
        let x = (WINDOW_W - 420.0) / 2.0;
        assert_eq!(card_rect(Edge::Top, 420.0, 192.0), (x, 0.0, 420.0, 192.0));
        assert_eq!(
            card_rect(Edge::Bottom, 420.0, 192.0),
            (x, WINDOW_H - 192.0, 420.0, 192.0)
        );
        let y = (WINDOW_H - 250.0) / 2.0;
        assert_eq!(card_rect(Edge::Left, 420.0, 250.0), (0.0, y, 420.0, 250.0));
        assert_eq!(
            card_rect(Edge::Right, 420.0, 250.0),
            (WINDOW_W - 420.0, y, 420.0, 250.0)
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
        assert_eq!(clamp_offset(12.4, Edge::Top, 200.0, 1920.0, 1080.0), 12);
    }

    #[test]
    fn snap_offset_auto_centers_inside_middle_third() {
        assert_eq!(
            snap_offset(Edge::Top, 960.0, 10.0, 200.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Top, 1280.0, 10.0, 200.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Top, 640.0, 10.0, 200.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Bottom, 1290.0, 10.0, 200.0, 1920.0, 1080.0),
            330
        );
        assert_eq!(
            snap_offset(Edge::Left, 5.0, 540.0, 200.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Right, 5.0, 100.0, 200.0, 1920.0, 1080.0),
            -440
        );
        assert_eq!(
            snap_offset(Edge::Right, 5.0, 720.0, 200.0, 1920.0, 1080.0),
            0
        );
        assert_eq!(
            snap_offset(Edge::Top, 0.0, 10.0, 420.0, 1920.0, 1080.0),
            -750
        );
    }

    #[test]
    fn overlay_cards_use_420_width() {
        let rows = counts(3, 3, 3, 3);
        let (w, h) = card_size(Mode::Alarm, true, true, &rows, Overlay::Detail);
        assert_eq!((w, h), (CARD_W, DETAIL_H));
        let (w, h) = card_size(Mode::Notes, false, true, &rows, Overlay::Detail);
        assert_eq!((w, h), (CARD_W, DETAIL_H_NOTES));
        let (w, h) = card_size(Mode::Alarm, true, true, &rows, Overlay::Confirm);
        assert_eq!((w, h), (CARD_W, CONFIRM_H));
        let (w, h) = card_size(Mode::Clipboard, true, true, &rows, Overlay::Alert);
        assert_eq!((w, h), (CARD_W, ALERT_H));
    }
}
