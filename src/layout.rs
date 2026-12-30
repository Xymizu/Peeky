use crate::store::Edge;

pub const WINDOW_W: f32 = 460.0;
pub const WINDOW_H: f32 = 320.0;
pub const COLLAPSED_LONG: f32 = 220.0;
pub const COLLAPSED_SHORT: f32 = 44.0;

/// Mode konten yang sedang tampil di kartu melebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Todo,
    Alarm,
    Clipboard,
}

impl Mode {
    pub fn from_id(id: i32) -> Mode {
        match id {
            1 => Mode::Alarm,
            2 => Mode::Clipboard,
            _ => Mode::Todo,
        }
    }

    pub fn id(self) -> i32 {
        match self {
            Mode::Todo => 0,
            Mode::Alarm => 1,
            Mode::Clipboard => 2,
        }
    }
}

pub const MIN_W: f32 = 400.0;
pub const MAX_W: f32 = 460.0;
pub const FORM_W: f32 = 420.0;
pub const ALERT_W: f32 = 420.0;
pub const ALERT_H: f32 = 140.0;

pub struct Counts {
    pub todo: usize,
    pub alarm: usize,
    pub temp: usize,
}

/// Lebar kartu Clipboard mengikuti teks terpanjang (perkiraan 6.8 px/char font 13).
pub fn clipboard_width(temps: &[String]) -> f32 {
    let longest = temps.iter().map(|t| t.chars().count()).max().unwrap_or(0);
    let need = 40.0 + 20.0 + longest as f32 * 6.8;
    need.clamp(MIN_W, MAX_W)
}

/// Ukuran kartu melebar; konstanta y harus sama dengan `ui/island.slint`.
pub fn card_size(
    mode: Mode,
    weekly: bool,
    counts: &Counts,
    temps: &[String],
    alerting: bool,
) -> (f32, f32) {
    if alerting {
        return (ALERT_W, ALERT_H);
    }
    let rows = match mode {
        Mode::Todo => counts.todo,
        Mode::Alarm => counts.alarm,
        Mode::Clipboard => counts.temp,
    };
    let list_h = if rows == 0 {
        30.0
    } else {
        rows.min(3) as f32 * 30.0
    };
    let base = match mode {
        Mode::Todo => 162.0,
        Mode::Alarm if weekly => 220.0,
        Mode::Alarm => 190.0,
        Mode::Clipboard => 126.0,
    };
    let width = match mode {
        Mode::Clipboard => clipboard_width(temps),
        Mode::Todo | Mode::Alarm => FORM_W,
    };
    (width, base + list_h)
}

/// Ukuran pil ringkas: horizontal di tepi atas/bawah, vertikal di kiri/kanan.
pub fn collapsed_size(edge: Edge) -> (f32, f32) {
    match edge {
        Edge::Top | Edge::Bottom => (COLLAPSED_LONG, COLLAPSED_SHORT),
        Edge::Left | Edge::Right => (COLLAPSED_SHORT, COLLAPSED_LONG),
    }
}

/// Persegi kartu (x, y, w, h) di dalam jendela logis 460×320.
pub fn card_rect(edge: Edge, expanded: bool, card_w: f32, card_h: f32) -> (f32, f32, f32, f32) {
    let (w, h) = if expanded {
        (card_w, card_h)
    } else {
        collapsed_size(edge)
    };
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
        Counts { todo, alarm, temp }
    }

    #[test]
    fn mode_id_roundtrip() {
        for m in [Mode::Todo, Mode::Alarm, Mode::Clipboard] {
            assert_eq!(Mode::from_id(m.id()), m);
        }
        assert_eq!(Mode::from_id(99), Mode::Todo);
    }

    #[test]
    fn clipboard_width_follows_longest_text_with_limits() {
        assert_eq!(clipboard_width(&[]), MIN_W);
        let short = vec!["halo".to_string(), "dunia".to_string()];
        assert_eq!(clipboard_width(&short), MIN_W);
        let medium = vec!["a".repeat(55)];
        let w = clipboard_width(&medium);
        assert!(w > MIN_W && w < MAX_W, "w={w}");
        let long = vec!["a".repeat(200)];
        assert_eq!(clipboard_width(&long), MAX_W);
    }

    #[test]
    fn todo_height_follows_visible_rows_capped_at_three() {
        let (w, h0) = card_size(Mode::Todo, false, &counts(0, 0, 0), &[], false);
        assert_eq!((w, h0), (FORM_W, 162.0 + 30.0));
        let (_, h1) = card_size(Mode::Todo, false, &counts(1, 0, 0), &[], false);
        assert_eq!(h1, 162.0 + 30.0);
        let (_, h3) = card_size(Mode::Todo, false, &counts(3, 0, 0), &[], false);
        assert_eq!(h3, 162.0 + 90.0);
        let (_, h9) = card_size(Mode::Todo, false, &counts(9, 0, 0), &[], false);
        assert_eq!(h9, 162.0 + 90.0);
    }

    #[test]
    fn alarm_height_grows_with_weekly_and_rows() {
        let (w, h) = card_size(Mode::Alarm, false, &counts(0, 0, 0), &[], false);
        assert_eq!((w, h), (FORM_W, 190.0 + 30.0));
        let (_, h) = card_size(Mode::Alarm, true, &counts(0, 0, 0), &[], false);
        assert_eq!(h, 220.0 + 30.0);
        let (_, h) = card_size(Mode::Alarm, true, &counts(0, 3, 0), &[], false);
        assert_eq!(h, 220.0 + 90.0);
    }

    #[test]
    fn clipboard_card_is_narrower_than_form_and_follows_rows() {
        let short = vec!["satu".to_string(), "dua".to_string()];
        let (w, h) = card_size(Mode::Clipboard, false, &counts(0, 0, 2), &short, false);
        assert_eq!(w, MIN_W);
        assert!(w < FORM_W);
        assert_eq!(h, 126.0 + 60.0);
        let (_, h) = card_size(Mode::Clipboard, false, &counts(0, 0, 0), &[], false);
        assert_eq!(h, 126.0 + 30.0);
    }

    #[test]
    fn collapsed_shape_is_horizontal_on_top_bottom_vertical_on_sides() {
        assert_eq!(collapsed_size(Edge::Top), (220.0, 44.0));
        assert_eq!(collapsed_size(Edge::Bottom), (220.0, 44.0));
        assert_eq!(collapsed_size(Edge::Left), (44.0, 220.0));
        assert_eq!(collapsed_size(Edge::Right), (44.0, 220.0));
        assert_eq!(
            card_rect(Edge::Top, false, 420.0, 192.0),
            (120.0, 0.0, 220.0, 44.0)
        );
        assert_eq!(
            card_rect(Edge::Bottom, false, 420.0, 192.0),
            (120.0, 276.0, 220.0, 44.0)
        );
        assert_eq!(
            card_rect(Edge::Left, false, 420.0, 192.0),
            (0.0, 50.0, 44.0, 220.0)
        );
        assert_eq!(
            card_rect(Edge::Right, false, 420.0, 192.0),
            (416.0, 50.0, 44.0, 220.0)
        );
    }

    #[test]
    fn expanded_card_anchors_to_edge_and_centers_along_it() {
        assert_eq!(
            card_rect(Edge::Top, true, 360.0, 192.0),
            (50.0, 0.0, 360.0, 192.0)
        );
        assert_eq!(
            card_rect(Edge::Bottom, true, 360.0, 192.0),
            (50.0, 128.0, 360.0, 192.0)
        );
        assert_eq!(
            card_rect(Edge::Left, true, 420.0, 250.0),
            (0.0, 35.0, 420.0, 250.0)
        );
        assert_eq!(
            card_rect(Edge::Right, true, 420.0, 250.0),
            (40.0, 35.0, 420.0, 250.0)
        );
    }

    #[test]
    fn window_origin_follows_edge_and_offset() {
        assert_eq!(window_origin(Edge::Top, 0.0, 1920.0, 1080.0), (730.0, 0.0));
        assert_eq!(
            window_origin(Edge::Bottom, 100.0, 1920.0, 1080.0),
            (830.0, 760.0)
        );
        assert_eq!(window_origin(Edge::Left, 0.0, 1920.0, 1080.0), (0.0, 380.0));
        assert_eq!(
            window_origin(Edge::Right, -50.0, 1920.0, 1080.0),
            (1460.0, 330.0)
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
        let (w, _) = card_size(Mode::Clipboard, false, &counts(0, 0, 0), &[], false);
        // 3 chip 92 px + tombol Jam 56 px + 3 celah 8 px + padding 20 px kiri-kanan.
        assert!(w >= 3.0 * 92.0 + 3.0 * 8.0 + 56.0 + 40.0);
        assert!(w < FORM_W);
    }

    #[test]
    fn alerting_uses_fixed_alert_size() {
        let (w, h) = card_size(
            Mode::Clipboard,
            true,
            &counts(5, 5, 5),
            &["a".repeat(200)],
            true,
        );
        assert_eq!((w, h), (ALERT_W, ALERT_H));
    }
}
