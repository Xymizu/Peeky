use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::parser::{Item, Kind, Repeat};

pub const SNOOZE_MINUTES: i64 = 5;
pub const ALARM_LEAD_MINUTES: i64 = 10;
pub const TODO_FIRST_LEAD_MINUTES: i64 = 60;
pub const TODO_FIRST_SHOW_MINUTES: i64 = 5;
pub const TODO_SECOND_LEAD_MINUTES: i64 = 10;

/// Alarm belum selesai yang sudah jatuh tempo, urut `due_at` terlama dulu.
pub fn due(items: &[Item], now: DateTime<Local>) -> Vec<&Item> {
    let mut out: Vec<&Item> = items
        .iter()
        .filter(|i| i.kind == Kind::Alarm && !i.done && i.due_at.is_some_and(|d| d <= now))
        .collect();
    out.sort_by_key(|i| i.due_at);
    out
}

/// Item `!done` yang sedang masuk jendela pengingat dini di pil ringkas.
///
/// Alarm: 10 menit sebelum `due_at`. To-do: 60–55 menit sebelum deadline, lalu 10 menit
/// sebelum deadline sampai deadline tiba. Yang `due_at`-nya terdekat menang; seri memakai
/// urutan daftar.
pub fn near(items: &[Item], now: DateTime<Local>) -> Option<&Item> {
    items
        .iter()
        .filter(|i| !i.done && i.due_at.is_some_and(|d| in_near_window(i.kind, d, now)))
        .min_by_key(|i| i.due_at)
}

fn in_near_window(kind: Kind, due_at: DateTime<Local>, now: DateTime<Local>) -> bool {
    if now >= due_at {
        return false;
    }
    let before = due_at - now;
    match kind {
        Kind::Alarm => before <= Duration::minutes(ALARM_LEAD_MINUTES),
        Kind::Todo => {
            (before > Duration::minutes(TODO_FIRST_LEAD_MINUTES - TODO_FIRST_SHOW_MINUTES)
                && before <= Duration::minutes(TODO_FIRST_LEAD_MINUTES))
                || before <= Duration::minutes(TODO_SECOND_LEAD_MINUTES)
        }
        Kind::Note => false,
    }
}

/// Tunda: jadwalkan ulang dari waktu tombol diklik.
pub fn snooze(item: &mut Item, now: DateTime<Local>) {
    item.due_at = Some(now + Duration::minutes(SNOOZE_MINUTES));
}

/// Selesai: alarm sekali/todo ditandai selesai; alarm berulang maju ke kemunculan berikutnya setelah `now`.
pub fn complete(item: &mut Item, now: DateTime<Local>) {
    if item.kind == Kind::Alarm && item.repeat != Repeat::None {
        if let Some(anchor) = item.repeat_at {
            item.due_at = Some(next_occurrence(item.repeat, anchor, now));
            return;
        }
    }
    item.done = true;
}

fn next_occurrence(
    repeat: Repeat,
    anchor: DateTime<Local>,
    now: DateTime<Local>,
) -> DateTime<Local> {
    let time = anchor.time();
    let today = now.date_naive();
    let weekly = repeat == Repeat::Weekly;
    let max_days = if weekly { 7 } else { 2 };
    for k in 0..=max_days {
        let Some(date) = today.checked_add_signed(Duration::days(k)) else {
            continue;
        };
        if weekly && date.weekday() != anchor.weekday() {
            continue;
        }
        if let Some(dt) = local_at(date, time) {
            if dt > now {
                return dt;
            }
        }
    }
    anchor + Duration::days(if weekly { 7 } else { 1 })
}

fn local_at(date: chrono::NaiveDate, time: NaiveTime) -> Option<DateTime<Local>> {
    Local.from_local_datetime(&date.and_time(time)).earliest()
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Id unik dalam proses: waktu + nomor urut.
pub fn new_id(now: DateTime<Local>) -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{n}", now.timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Repeat;
    use chrono::TimeZone;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, mi, s).single().unwrap()
    }

    fn alarm(id: &str, text: &str, due_at: DateTime<Local>, done: bool) -> Item {
        Item {
            id: id.into(),
            kind: Kind::Alarm,
            text: text.into(),
            title: None,
            due_at: Some(due_at),
            done,
            repeat: Repeat::None,
            repeat_at: None,
            created_at: None,
        }
    }

    fn todo(id: &str, due_at: DateTime<Local>) -> Item {
        todo_named(id, due_at, false)
    }

    fn todo_named(id: &str, due_at: DateTime<Local>, done: bool) -> Item {
        Item {
            id: id.into(),
            kind: Kind::Todo,
            text: "tugas".into(),
            title: None,
            due_at: Some(due_at),
            done,
            repeat: Repeat::None,
            repeat_at: None,
            created_at: None,
        }
    }

    fn recurring(repeat: Repeat, anchor: DateTime<Local>) -> Item {
        let mut item = alarm("r", "obat", anchor, false);
        item.repeat = repeat;
        item.repeat_at = Some(anchor);
        item
    }

    #[test]
    fn empty_list_gives_empty() {
        assert!(due(&[], at(2026, 12, 30, 10, 0, 0)).is_empty());
    }

    #[test]
    fn filters_done_todo_and_future() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let items = vec![
            alarm("a", "lewat", at(2026, 12, 30, 9, 59, 0), false),
            alarm("b", "selesai", at(2026, 12, 30, 9, 0, 0), true),
            todo("c", at(2026, 12, 30, 9, 0, 0)),
            alarm("d", "nanti", at(2026, 12, 30, 10, 1, 0), false),
        ];
        let ids: Vec<&str> = due(&items, now).iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["a"]);
    }

    #[test]
    fn due_at_equal_now_is_included() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let items = vec![alarm("a", "tepat", now, false)];
        assert_eq!(due(&items, now).len(), 1);
    }

    #[test]
    fn oldest_due_first_and_ties_keep_order() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let same = at(2026, 12, 30, 9, 0, 0);
        let items = vec![
            alarm("tie-1", "satu", same, false),
            alarm("late", "telat", at(2026, 12, 30, 8, 0, 0), false),
            alarm("tie-2", "dua", same, false),
            alarm("newer", "baru", at(2026, 12, 30, 9, 30, 0), false),
        ];
        let ids: Vec<&str> = due(&items, now).iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["late", "tie-1", "tie-2", "newer"]);
    }

    #[test]
    fn snooze_sets_now_plus_five_minutes_keeps_done_false() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let mut item = alarm("a", "x", at(2026, 12, 30, 9, 55, 0), false);
        snooze(&mut item, now);
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 10, 5, 0));
        assert!(!item.done);
        assert!(due(&[item], now).is_empty());
    }

    #[test]
    fn complete_marks_once_alarm_and_todo_done() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let mut item = alarm("a", "x", at(2026, 12, 30, 9, 0, 0), false);
        complete(&mut item, now);
        assert!(item.done);
        let mut item = todo("t", at(2026, 12, 30, 9, 0, 0));
        complete(&mut item, now);
        assert!(item.done);
    }

    #[test]
    fn complete_daily_advances_to_next_day_same_time() {
        let anchor = at(2026, 12, 29, 7, 30, 0);
        let mut item = recurring(Repeat::Daily, anchor);
        item.due_at = Some(at(2026, 12, 30, 7, 30, 0));
        complete(&mut item, at(2026, 12, 30, 9, 0, 0));
        assert!(!item.done);
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 7, 30, 0));
        assert_eq!(item.repeat_at, Some(anchor));
    }

    #[test]
    fn complete_daily_before_todays_time_uses_today_after_now() {
        let anchor = at(2026, 12, 29, 7, 30, 0);
        let mut item = recurring(Repeat::Daily, anchor);
        complete(&mut item, at(2026, 12, 30, 6, 0, 0));
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 7, 30, 0));
    }

    #[test]
    fn complete_recurring_exactly_at_time_skips_to_next() {
        let anchor = at(2026, 12, 29, 7, 30, 0);
        let mut item = recurring(Repeat::Daily, anchor);
        complete(&mut item, at(2026, 12, 30, 7, 30, 0));
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 7, 30, 0));
    }

    #[test]
    fn complete_weekly_advances_seven_days_same_weekday_time() {
        let anchor = at(2026, 12, 23, 7, 30, 0);
        let mut item = recurring(Repeat::Weekly, anchor);
        complete(&mut item, at(2026, 12, 30, 9, 0, 0));
        assert!(!item.done);
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 6, 7, 30, 0));
        assert_eq!(
            item.due_at.unwrap().weekday(),
            chrono::Weekday::Wed,
            "should stay Wednesday"
        );
        assert_eq!(item.repeat_at, Some(anchor));
    }

    #[test]
    fn complete_weekly_on_marked_day_passed_goes_next_week() {
        let anchor = at(2026, 12, 30, 7, 30, 0);
        let mut item = recurring(Repeat::Weekly, anchor);
        complete(&mut item, at(2026, 12, 30, 9, 0, 0));
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 6, 7, 30, 0));
    }

    #[test]
    fn snoozed_recurring_returns_to_regular_schedule_after_done() {
        let anchor = at(2026, 12, 29, 7, 30, 0);
        let mut item = recurring(Repeat::Daily, anchor);
        snooze(&mut item, at(2026, 12, 30, 7, 30, 0));
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 7, 35, 0));
        assert_eq!(item.repeat_at, Some(anchor));
        complete(&mut item, at(2026, 12, 30, 7, 35, 0));
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 7, 30, 0));
    }

    #[test]
    fn weekly_snooze_across_midnight_keeps_marked_day() {
        let anchor = at(2026, 12, 30, 23, 57, 0);
        let mut item = recurring(Repeat::Weekly, anchor);
        snooze(&mut item, anchor);
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 0, 2, 0));
        complete(&mut item, at(2026, 12, 31, 0, 2, 0));
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 6, 23, 57, 0));
        assert_eq!(item.due_at.unwrap().weekday(), chrono::Weekday::Wed);
    }

    #[test]
    fn missed_daily_alarm_jumps_to_next_after_now() {
        let anchor = at(2026, 12, 25, 7, 30, 0);
        let mut item = recurring(Repeat::Daily, anchor);
        item.due_at = Some(at(2026, 12, 27, 7, 30, 0));
        complete(&mut item, at(2026, 12, 30, 9, 0, 0));
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 7, 30, 0));
    }

    #[test]
    fn recurring_without_anchor_is_treated_as_once() {
        let mut item = alarm("r", "rusak", at(2026, 12, 30, 9, 0, 0), false);
        item.repeat = Repeat::Daily;
        complete(&mut item, at(2026, 12, 30, 10, 0, 0));
        assert!(item.done);
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 9, 0, 0));
    }

    #[test]
    fn near_is_empty_without_items() {
        assert!(near(&[], at(2026, 12, 30, 10, 0, 0)).is_none());
    }

    #[test]
    fn near_skips_todo_without_deadline() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let mut item = todo("t", now);
        item.due_at = None;
        assert!(near(&[item], now).is_none());
    }

    #[test]
    fn alarm_is_near_from_ten_minutes_before_until_due() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let check = |due_at| {
            let item = alarm("a", "x", due_at, false);
            near(&[item], now).is_some()
        };
        assert!(!check(at(2026, 12, 30, 10, 10, 1)));
        assert!(check(at(2026, 12, 30, 10, 10, 0)));
        assert!(check(at(2026, 12, 30, 10, 0, 1)));
        assert!(!check(at(2026, 12, 30, 10, 0, 0)));
        assert!(!check(at(2026, 12, 30, 9, 59, 0)));
    }

    #[test]
    fn todo_is_near_one_hour_then_five_minute_gap_then_ten_minutes() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let check = |due_at| {
            let item = todo("t", due_at);
            near(&[item], now).is_some()
        };
        assert!(!check(at(2026, 12, 30, 11, 0, 1)));
        assert!(check(at(2026, 12, 30, 11, 0, 0)));
        assert!(check(at(2026, 12, 30, 10, 55, 1)));
        assert!(!check(at(2026, 12, 30, 10, 55, 0)));
        assert!(!check(at(2026, 12, 30, 10, 10, 1)));
        assert!(check(at(2026, 12, 30, 10, 10, 0)));
        assert!(check(at(2026, 12, 30, 10, 0, 1)));
        assert!(!check(at(2026, 12, 30, 10, 0, 0)));
        assert!(!check(at(2026, 12, 30, 9, 59, 0)));
    }

    #[test]
    fn near_skips_done_and_picks_earliest_due() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let items = vec![
            alarm("done", "selesai", at(2026, 12, 30, 10, 1, 0), true),
            todo_named("done-todo", at(2026, 12, 30, 10, 2, 0), true),
            alarm("late", "lebih dekat", at(2026, 12, 30, 10, 5, 0), false),
            todo("far", at(2026, 12, 30, 10, 30, 0)),
            alarm("mid", "tengah", at(2026, 12, 30, 10, 8, 0), false),
        ];
        let picked = near(&items, now).map(|i| i.id.as_str());
        assert_eq!(picked, Some("late"));
    }

    #[test]
    fn near_tie_keeps_list_order() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let due = at(2026, 12, 30, 10, 5, 0);
        let items = vec![
            todo_named("first-todo", due, false),
            alarm("second-alarm", "x", due, false),
        ];
        assert_eq!(near(&items, now).map(|i| i.id.as_str()), Some("first-todo"));
    }

    #[test]
    fn snoozed_alarm_is_near_again() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let mut item = alarm("a", "x", at(2026, 12, 30, 9, 55, 0), false);
        snooze(&mut item, now);
        assert_eq!(near(&[item], now).map(|i| i.id.as_str()), Some("a"));
    }

    #[test]
    fn new_id_is_non_empty_and_unique() {
        let now = at(2026, 12, 30, 10, 0, 0);
        let a = new_id(now);
        let b = new_id(now);
        assert!(!a.is_empty());
        assert_ne!(a, b);
    }
}
