use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, NaiveTime, TimeZone, Weekday,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Alarm,
    Todo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    None,
    Daily,
    Weekly,
}

impl Repeat {
    pub fn is_none(&self) -> bool {
        matches!(self, Repeat::None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Day {
    pub const ALL: [Day; 7] = [
        Day::Mon,
        Day::Tue,
        Day::Wed,
        Day::Thu,
        Day::Fri,
        Day::Sat,
        Day::Sun,
    ];

    pub fn from_index(i: usize) -> Day {
        Day::ALL[i % 7]
    }

    pub fn from_weekday(w: Weekday) -> Day {
        match w {
            Weekday::Mon => Day::Mon,
            Weekday::Tue => Day::Tue,
            Weekday::Wed => Day::Wed,
            Weekday::Thu => Day::Thu,
            Weekday::Fri => Day::Fri,
            Weekday::Sat => Day::Sat,
            Weekday::Sun => Day::Sun,
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Day::Mon => "Sen",
            Day::Tue => "Sel",
            Day::Wed => "Rab",
            Day::Thu => "Kam",
            Day::Fri => "Jum",
            Day::Sat => "Sab",
            Day::Sun => "Min",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub text: String,
    pub due_at: DateTime<Local>,
    pub done: bool,
    #[serde(default, skip_serializing_if = "Repeat::is_none")]
    pub repeat: Repeat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_at: Option<DateTime<Local>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldError {
    NameEmpty,
    DeadlineFormat,
    DeadlineInvalid,
    TimeFormat,
    TimeNeedsClock,
}

/// Item to-do baru dari kolom nama + deadline `DD/MM HH:MM`.
pub fn parse_todo(name: &str, deadline: &str, now: DateTime<Local>) -> Result<Item, FieldError> {
    let text = name.trim();
    if text.is_empty() {
        return Err(FieldError::NameEmpty);
    }
    let s = deadline.trim();
    let (date, time) = s
        .split_once(char::is_whitespace)
        .ok_or(FieldError::DeadlineFormat)?;
    let (dd, mo) = two_digits(date.trim(), '/').ok_or(FieldError::DeadlineFormat)?;
    let (hh, mi) = two_digits(time.trim(), ':').ok_or(FieldError::DeadlineFormat)?;
    if hh > 23 || mi > 59 || !(1..=12).contains(&mo) || !(1..=31).contains(&dd) {
        return Err(FieldError::DeadlineInvalid);
    }
    let year = now.year();
    let this_year = local_dt(year, mo, dd, hh, mi).ok_or(FieldError::DeadlineInvalid)?;
    let due_at = if this_year >= now {
        this_year
    } else {
        local_dt(year + 1, mo, dd, hh, mi).ok_or(FieldError::DeadlineInvalid)?
    };
    Ok(Item {
        id: String::new(),
        kind: Kind::Todo,
        text: text.to_string(),
        due_at,
        done: false,
        repeat: Repeat::None,
        repeat_at: None,
    })
}

/// Item alarm baru dari kolom nama + jam (`HH:MM` atau `25m`/`2j`) + ulangi.
pub fn parse_alarm(
    name: &str,
    time: &str,
    repeat: Repeat,
    day: Day,
    now: DateTime<Local>,
) -> Result<Item, FieldError> {
    let text = name.trim();
    if text.is_empty() {
        return Err(FieldError::NameEmpty);
    }
    let s = time.trim();
    let due_at = if s.contains(':') {
        let (hh, mi) = two_digits(s, ':').ok_or(FieldError::TimeFormat)?;
        if hh > 23 || mi > 59 {
            return Err(FieldError::TimeFormat);
        }
        clock_due(hh, mi, repeat, day, now)
    } else {
        let due = duration_due(s, now).ok_or(FieldError::TimeFormat)?;
        if repeat != Repeat::None {
            return Err(FieldError::TimeNeedsClock);
        }
        due
    };
    let repeat_at = if repeat == Repeat::None {
        None
    } else {
        Some(due_at)
    };
    Ok(Item {
        id: String::new(),
        kind: Kind::Alarm,
        text: text.to_string(),
        due_at,
        done: false,
        repeat,
        repeat_at,
    })
}

fn duration_due(s: &str, now: DateTime<Local>) -> Option<DateTime<Local>> {
    if s.len() < 2 {
        return None;
    }
    let (num, unit) = s.split_at(s.len() - 1);
    if !matches!(unit, "m" | "j") || num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = num.parse::<i64>().ok().filter(|n| *n > 0)?;
    let minutes = if unit == "m" {
        Some(n)
    } else {
        n.checked_mul(60)
    };
    minutes
        .and_then(Duration::try_minutes)
        .and_then(|d| now.checked_add_signed(d))
}

fn clock_due(hh: u32, mi: u32, repeat: Repeat, day: Day, now: DateTime<Local>) -> DateTime<Local> {
    let today = now.date_naive();
    match repeat {
        Repeat::Weekly => {
            for k in 0..=7 {
                let Some(date) = today.checked_add_signed(Duration::days(k)) else {
                    break;
                };
                if Day::from_weekday(date.weekday()) == day {
                    if let Some(dt) = local_at(date, hh, mi) {
                        if dt >= now {
                            return dt;
                        }
                    }
                }
            }
            now + Duration::days(7)
        }
        _ => {
            if let Some(dt) = local_at(today, hh, mi) {
                if dt >= now {
                    return dt;
                }
            }
            today
                .checked_add_signed(Duration::days(1))
                .and_then(|d| local_at(d, hh, mi))
                .unwrap_or(now)
        }
    }
}

fn local_at(date: NaiveDate, hh: u32, mi: u32) -> Option<DateTime<Local>> {
    let time = NaiveTime::from_hms_opt(hh, mi, 0)?;
    match Local.from_local_datetime(&date.and_time(time)) {
        LocalResult::Single(dt) => Some(dt),
        LocalResult::Ambiguous(a, _) => Some(a),
        LocalResult::None => None,
    }
}

fn two_digits(part: &str, sep: char) -> Option<(u32, u32)> {
    let (a, b) = part.split_once(sep)?;
    let digits = |x: &str| x.len() == 2 && x.bytes().all(|c| c.is_ascii_digit());
    if !digits(a) || !digits(b) {
        return None;
    }
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn local_dt(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Option<DateTime<Local>> {
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    match Local.from_local_datetime(&date.and_time(time)) {
        LocalResult::Single(dt) => Some(dt),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Weekday};

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).single().unwrap()
    }

    fn now() -> DateTime<Local> {
        at(2026, 12, 30, 10, 0)
    }

    fn todo(name: &str, deadline: &str, n: DateTime<Local>) -> Result<Item, FieldError> {
        parse_todo(name, deadline, n)
    }

    fn alarm(
        name: &str,
        time: &str,
        repeat: Repeat,
        day: Day,
        n: DateTime<Local>,
    ) -> Result<Item, FieldError> {
        parse_alarm(name, time, repeat, day, n)
    }

    #[test]
    fn todo_builds_item_from_name_and_deadline() {
        let item = todo("tugas basdat", "30/12 23:59", now()).unwrap();
        assert_eq!(item.kind, Kind::Todo);
        assert_eq!(item.text, "tugas basdat");
        assert_eq!(item.due_at, at(2026, 12, 30, 23, 59));
        assert!(!item.done);
        assert!(item.id.is_empty());
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);
    }

    #[test]
    fn todo_trims_outer_and_keeps_inner_spaces() {
        let item = todo("  tugas   basdat  ", "  30/12   23:59 ", now()).unwrap();
        assert_eq!(item.text, "tugas   basdat");
        assert_eq!(item.due_at, at(2026, 12, 30, 23, 59));
    }

    #[test]
    fn todo_past_deadline_goes_to_next_year() {
        let item = todo("tugas", "29/12 23:59", now()).unwrap();
        assert_eq!(item.due_at, at(2027, 12, 29, 23, 59));
        let item = todo("tugas", "30/12 09:00", now()).unwrap();
        assert_eq!(item.due_at, at(2027, 12, 30, 9, 0));
    }

    #[test]
    fn todo_empty_name_is_error() {
        assert_eq!(todo("", "30/12 23:59", now()), Err(FieldError::NameEmpty));
        assert_eq!(
            todo("   ", "30/12 23:59", now()),
            Err(FieldError::NameEmpty)
        );
    }

    #[test]
    fn todo_bad_deadline_shape_is_format_error() {
        for s in [
            "",
            "abc",
            "30/12",
            "30/12 23.59",
            "3/12 23:59",
            "30/12 9:59",
            "23:59",
            "30/12 23:59 extra",
            "30-12 23:59",
        ] {
            assert_eq!(
                todo("tugas", s, now()),
                Err(FieldError::DeadlineFormat),
                "input: {s}"
            );
        }
    }

    #[test]
    fn todo_impossible_deadline_is_invalid_date() {
        for s in [
            "31/02 10:00",
            "30/13 10:00",
            "00/01 10:00",
            "01/01 24:00",
            "01/01 10:60",
            "29/02 10:00",
        ] {
            assert_eq!(
                todo("tugas", s, now()),
                Err(FieldError::DeadlineInvalid),
                "input: {s}"
            );
        }
    }

    #[test]
    fn todo_passed_feb_29_in_leap_year_is_invalid_next_year() {
        let leap = at(2028, 3, 1, 10, 0);
        assert_eq!(
            todo("tugas", "29/02 09:00", leap),
            Err(FieldError::DeadlineInvalid)
        );
    }

    #[test]
    fn alarm_duration_sets_due_from_now() {
        let item = alarm("cek absen", "25m", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.kind, Kind::Alarm);
        assert_eq!(item.text, "cek absen");
        assert_eq!(item.due_at, now() + chrono::Duration::minutes(25));
        assert!(!item.done);
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);

        let item = alarm("rapat", "2j", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at, now() + chrono::Duration::hours(2));
    }

    #[test]
    fn alarm_duration_accepts_outer_spaces() {
        let item = alarm("  cek   absen ", "  25m  ", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.text, "cek   absen");
        assert_eq!(item.due_at, now() + chrono::Duration::minutes(25));
    }

    #[test]
    fn alarm_duration_bad_shape_is_time_format() {
        for s in [
            "",
            "0m",
            "-5m",
            "m",
            "25M",
            "25J",
            "25d",
            "25 m",
            "m cek",
            "0730",
            "99999999999999999999j",
            "1000000000000j",
        ] {
            assert_eq!(
                alarm("cek", s, Repeat::None, Day::Wed, now()),
                Err(FieldError::TimeFormat),
                "input: {s}"
            );
        }
    }

    #[test]
    fn alarm_empty_name_is_error() {
        assert_eq!(
            alarm("", "25m", Repeat::None, Day::Wed, now()),
            Err(FieldError::NameEmpty)
        );
        assert_eq!(
            alarm("  ", "07:30", Repeat::Daily, Day::Wed, now()),
            Err(FieldError::NameEmpty)
        );
    }

    #[test]
    fn alarm_clock_today_when_not_passed_yet() {
        let item = alarm(
            "rapat",
            "07:30",
            Repeat::None,
            Day::Wed,
            at(2026, 12, 30, 6, 0),
        )
        .unwrap();
        assert_eq!(item.due_at, at(2026, 12, 30, 7, 30));
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);
    }

    #[test]
    fn alarm_clock_tomorrow_when_passed_or_equal_now() {
        let item = alarm("rapat", "07:30", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at, at(2026, 12, 31, 7, 30));
        let item = alarm("rapat", "10:00", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at, at(2026, 12, 30, 10, 0));
    }

    #[test]
    fn alarm_clock_bad_shape_or_range_is_time_format() {
        for s in [
            "24:00",
            "07:60",
            "7:30",
            "07:3",
            "ab:cd",
            "07.30",
            "07:30 extra",
            "-1:00",
        ] {
            assert_eq!(
                alarm("rapat", s, Repeat::None, Day::Wed, now()),
                Err(FieldError::TimeFormat),
                "input: {s}"
            );
        }
    }

    #[test]
    fn alarm_daily_needs_clock_and_sets_anchor() {
        let item = alarm("obat", "07:30", Repeat::Daily, Day::Wed, now()).unwrap();
        assert_eq!(item.repeat, Repeat::Daily);
        assert_eq!(item.due_at, at(2026, 12, 31, 7, 30));
        assert_eq!(item.repeat_at, Some(at(2026, 12, 31, 7, 30)));
        assert!(!item.done);

        let early = at(2026, 12, 30, 6, 0);
        let item = alarm("obat", "07:30", Repeat::Daily, Day::Wed, early).unwrap();
        assert_eq!(item.due_at, at(2026, 12, 30, 7, 30));
        assert_eq!(item.repeat_at, Some(at(2026, 12, 30, 7, 30)));
    }

    #[test]
    fn alarm_daily_or_weekly_rejects_duration() {
        assert_eq!(
            alarm("obat", "25m", Repeat::Daily, Day::Wed, now()),
            Err(FieldError::TimeNeedsClock)
        );
        assert_eq!(
            alarm("obat", "2j", Repeat::Weekly, Day::Fri, now()),
            Err(FieldError::TimeNeedsClock)
        );
    }

    #[test]
    fn alarm_weekly_uses_marked_day() {
        let item = alarm("jumat", "07:30", Repeat::Weekly, Day::Fri, now()).unwrap();
        assert_eq!(item.repeat, Repeat::Weekly);
        assert_eq!(item.due_at, at(2027, 1, 1, 7, 30));
        assert_eq!(item.due_at.weekday(), Weekday::Fri);
        assert_eq!(item.repeat_at, Some(item.due_at));

        let early = at(2026, 12, 30, 6, 0);
        let item = alarm("rabu", "07:30", Repeat::Weekly, Day::Wed, early).unwrap();
        assert_eq!(item.due_at, at(2026, 12, 30, 7, 30));
    }

    #[test]
    fn alarm_weekly_same_day_passed_goes_to_next_week() {
        let item = alarm("rabu", "07:30", Repeat::Weekly, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at, at(2027, 1, 6, 7, 30));
        assert_eq!(item.due_at.weekday(), Weekday::Wed);
    }

    #[test]
    fn day_labels_and_index() {
        assert_eq!(Day::from_index(0).short(), "Sen");
        assert_eq!(Day::from_index(6).short(), "Min");
        assert_eq!(Day::from_index(7).short(), "Sen");
    }
}
