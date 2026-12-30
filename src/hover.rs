use std::time::{Duration, Instant};

pub const HOVER_DELAY: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Hover {
    since: Option<Instant>,
    locked: bool,
    pub expanded: bool,
}

impl Hover {
    /// Input sedang fokus: island tetap terbuka walau kursor keluar.
    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
    }

    /// Tutup paksa (Enter/Esc): lepas kunci dan reset jeda hover.
    pub fn collapse(&mut self) {
        self.locked = false;
        self.expanded = false;
        self.since = None;
    }

    /// `inside` = kursor ada di area pil. Return true bila state berubah.
    pub fn update(&mut self, inside: bool, now: Instant) -> bool {
        if self.locked {
            self.since = None;
            if self.expanded {
                return false;
            }
            self.expanded = true;
            return true;
        }
        if inside {
            if !self.expanded {
                let since = *self.since.get_or_insert(now);
                if now.duration_since(since) >= HOVER_DELAY {
                    self.expanded = true;
                    self.since = None;
                    return true;
                }
            }
        } else {
            self.since = None;
            if self.expanded {
                self.expanded = false;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_after_delay() {
        let mut h = Hover::default();
        let t = Instant::now();
        assert!(!h.update(true, t));
        assert!(!h.update(true, t + Duration::from_millis(199)));
        assert!(h.update(true, t + HOVER_DELAY));
        assert!(h.expanded);
    }

    #[test]
    fn quick_pass_does_not_expand() {
        let mut h = Hover::default();
        let t = Instant::now();
        assert!(!h.update(true, t));
        assert!(!h.update(false, t + Duration::from_millis(100)));
        assert!(!h.update(true, t + Duration::from_millis(150)));
        assert!(!h.update(true, t + Duration::from_millis(300)));
        assert!(!h.expanded);
        assert!(h.update(true, t + Duration::from_millis(350)));
        assert!(h.expanded);
    }

    #[test]
    fn leaving_collapses() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.update(true, t);
        h.update(true, t + HOVER_DELAY);
        assert!(h.expanded);
        assert!(h.update(false, t + HOVER_DELAY + Duration::from_millis(10)));
        assert!(!h.expanded);
    }

    #[test]
    fn stays_expanded_while_inside() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.update(true, t);
        h.update(true, t + HOVER_DELAY);
        assert!(!h.update(true, t + Duration::from_secs(5)));
        assert!(h.expanded);
    }

    #[test]
    fn lock_keeps_expanded_when_outside() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.update(true, t);
        h.update(true, t + HOVER_DELAY);
        h.set_locked(true);
        assert!(!h.update(false, t + Duration::from_secs(5)));
        assert!(h.expanded);
    }

    #[test]
    fn lock_expands_when_collapsed() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.set_locked(true);
        assert!(h.update(false, t));
        assert!(h.expanded);
    }

    #[test]
    fn unlock_collapses_when_outside() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.update(true, t);
        h.update(true, t + HOVER_DELAY);
        h.set_locked(true);
        h.update(false, t + Duration::from_secs(1));
        h.set_locked(false);
        assert!(h.update(false, t + Duration::from_secs(2)));
        assert!(!h.expanded);
    }

    #[test]
    fn collapse_resets_lock_and_delay() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.update(true, t);
        h.update(true, t + HOVER_DELAY);
        h.set_locked(true);
        h.collapse();
        assert!(!h.expanded);
        assert!(!h.update(false, t + Duration::from_secs(1)));
        assert!(!h.update(true, t + Duration::from_secs(2)));
        assert!(!h.expanded);
        assert!(h.update(true, t + Duration::from_secs(2) + HOVER_DELAY));
        assert!(h.expanded);
    }
}
