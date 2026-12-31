use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, NaiveTime, TimeZone, Weekday,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Alarm,
    Todo,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    None,
    Daily,
    Weekly,
    /// Sekali pada tanggal `DD/MM`; disimpan sebagai `None` + `due_at` tanggal itu.
    #[serde(skip)]
    Custom,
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
            Day::Mon => "Mon",
            Day::Tue => "Tue",
            Day::Wed => "Wed",
            Day::Thu => "Thu",
            Day::Fri => "Fri",
            Day::Sat => "Sat",
            Day::Sun => "Sun",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<DateTime<Local>>,
    pub done: bool,
    #[serde(default, skip_serializing_if = "Repeat::is_none")]
    pub repeat: Repeat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_at: Option<DateTime<Local>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Local>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldError {
    NameEmpty,
    NoteEmpty,
    DeadlineFormat,
    DeadlineInvalid,
    TimeFormat,
    TimeNeedsClock,
    DateFormat,
    DateInvalid,
}

/// Item to-do baru dari kolom nama + deadline opsional.
/// Deadline: `30 12 17.00` / `30/12 17:00` (tanggal+jam), `17:00` (jam, lewat → besok),
/// `30m`/`2j` (durasi dari sekarang), atau kosong = tanpa deadline.
pub fn parse_todo(name: &str, deadline: &str, now: DateTime<Local>) -> Result<Item, FieldError> {
    let text = name.trim();
    if text.is_empty() {
        return Err(FieldError::NameEmpty);
    }
    let due_at = parse_todo_deadline(deadline.trim(), now)?;
    Ok(Item {
        id: String::new(),
        kind: Kind::Todo,
        text: text.to_string(),
        title: None,
        due_at,
        done: false,
        repeat: Repeat::None,
        repeat_at: None,
        created_at: None,
    })
}

fn parse_todo_deadline(
    s: &str,
    now: DateTime<Local>,
) -> Result<Option<DateTime<Local>>, FieldError> {
    if s.is_empty() {
        return Ok(None);
    }
    if let Some((dd, mo, hh, mi)) = parse_date_time(s) {
        if !valid_due(dd, mo, hh, mi) {
            return Err(FieldError::DeadlineInvalid);
        }
        return rolled_due(mo, dd, hh, mi, now)
            .map(Some)
            .ok_or(FieldError::DeadlineInvalid);
    }
    if s.contains(':') || s.contains('.') {
        let (hh, mi) = parse_time(s).ok_or(FieldError::DeadlineFormat)?;
        if hh > 23 || mi > 59 {
            return Err(FieldError::DeadlineInvalid);
        }
        let today = now.date_naive();
        if let Some(dt) = local_at(today, hh, mi) {
            if dt >= now {
                return Ok(Some(dt));
            }
        }
        let next = today
            .checked_add_signed(Duration::days(1))
            .and_then(|d| local_at(d, hh, mi))
            .ok_or(FieldError::DeadlineInvalid)?;
        return Ok(Some(next));
    }
    if let Some(due) = duration_due(s, now) {
        return Ok(Some(due));
    }
    Err(FieldError::DeadlineFormat)
}

/// Item catatan bebas dengan judul opsional dan isi multi-baris.
/// `due_at` diisi waktu dibuat agar bentuk item seragam.
pub fn parse_note(title: &str, body: &str, now: DateTime<Local>) -> Result<Item, FieldError> {
    let title = title.trim();
    let body = body.trim();
    if title.is_empty() && body.is_empty() {
        return Err(FieldError::NoteEmpty);
    }
    Ok(Item {
        id: String::new(),
        kind: Kind::Note,
        text: body.to_string(),
        title: (!title.is_empty()).then(|| title.to_string()),
        due_at: Some(now),
        done: false,
        repeat: Repeat::None,
        repeat_at: None,
        created_at: Some(now),
    })
}

/// Item catatan yang diedit dari layar detail: id, waktu dibuat, dan urutan dipertahankan.
pub fn edit_note(
    existing: &Item,
    title: &str,
    body: &str,
    now: DateTime<Local>,
) -> Result<Item, FieldError> {
    let mut item = parse_note(title, body, now)?;
    item.id = existing.id.clone();
    item.due_at = existing.due_at;
    item.created_at = existing.created_at;
    item.done = existing.done;
    Ok(item)
}

/// Item to-do yang diedit dari layar detail: id & status selesai dipertahankan.
pub fn edit_todo(
    existing: &Item,
    name: &str,
    deadline: &str,
    now: DateTime<Local>,
) -> Result<Item, FieldError> {
    let mut item = parse_todo(name, deadline, now)?;
    item.id = existing.id.clone();
    item.done = existing.done;
    Ok(item)
}

/// Item alarm yang diedit dari layar detail: judul + waktu/tanggal, id & ulangi dipertahankan.
/// Alarm sekali memakai `DD/MM HH:MM`; Everyday/Weekly cukup `HH:MM`.
pub fn edit_alarm(
    existing: &Item,
    name: &str,
    when: &str,
    now: DateTime<Local>,
) -> Result<Item, FieldError> {
    let text = name.trim();
    if text.is_empty() {
        return Err(FieldError::NameEmpty);
    }
    match existing.repeat {
        Repeat::None => {
            let (dd, mo, hh, mi) = parse_date_time(when).ok_or(FieldError::DeadlineFormat)?;
            if !valid_due(dd, mo, hh, mi) {
                return Err(FieldError::DeadlineInvalid);
            }
            let due_at = rolled_due(mo, dd, hh, mi, now).ok_or(FieldError::DeadlineInvalid)?;
            Ok(Item {
                id: existing.id.clone(),
                kind: Kind::Alarm,
                text: text.to_string(),
                title: None,
                due_at: Some(due_at),
                done: existing.done,
                repeat: Repeat::None,
                repeat_at: None,
                created_at: existing.created_at,
            })
        }
        repeat @ (Repeat::Daily | Repeat::Weekly) => {
            let day = existing
                .repeat_at
                .map(|a| Day::from_weekday(a.weekday()))
                .unwrap_or_else(|| Day::from_weekday(now.weekday()));
            let mut item = parse_alarm(name, when, repeat, day, "", now)?;
            item.id = existing.id.clone();
            item.done = existing.done;
            Ok(item)
        }
        Repeat::Custom => unreachable!("custom disimpan sebagai none"),
    }
}

/// Item alarm baru dari kolom nama + jam (`HH:MM` atau `25m`/`2j`) + ulangi.
/// `date` (`DD/MM`) hanya dipakai untuk `Repeat::Custom`.
pub fn parse_alarm(
    name: &str,
    time: &str,
    repeat: Repeat,
    day: Day,
    date: &str,
    now: DateTime<Local>,
) -> Result<Item, FieldError> {
    let text = name.trim();
    if text.is_empty() {
        return Err(FieldError::NameEmpty);
    }
    let s = time.trim();
    let due_at = if s.contains(':') || s.contains('.') {
        let (hh, mi) = parse_time(s).ok_or(FieldError::TimeFormat)?;
        if hh > 23 || mi > 59 {
            return Err(FieldError::TimeFormat);
        }
        if repeat == Repeat::Custom {
            custom_due(hh, mi, date, now)?
        } else {
            clock_due(hh, mi, repeat, day, now)
        }
    } else {
        let due = duration_due(s, now).ok_or(FieldError::TimeFormat)?;
        if repeat != Repeat::None {
            return Err(FieldError::TimeNeedsClock);
        }
        due
    };
    let stored = if repeat == Repeat::Custom {
        Repeat::None
    } else {
        repeat
    };
    let repeat_at = if stored == Repeat::None {
        None
    } else {
        Some(due_at)
    };
    Ok(Item {
        id: String::new(),
        kind: Kind::Alarm,
        text: text.to_string(),
        title: None,
        due_at: Some(due_at),
        done: false,
        repeat: stored,
        repeat_at,
        created_at: None,
    })
}

/// Label preview waktu di bawah input: `Today, 17.00`, `Tomorrow, 17.00`, atau `30/12, 17.00`.
pub fn preview_due(due: DateTime<Local>, now: DateTime<Local>) -> String {
    let days = (due.date_naive() - now.date_naive()).num_days();
    let label = match days {
        0 => "Today".to_string(),
        1 => "Tomorrow".to_string(),
        _ => due.format("%d/%m").to_string(),
    };
    format!("{label}, {}", due.format("%H.%M"))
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
        Repeat::Daily => {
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
        // Once memakai hari yang dipilih; Weekly mengulang di hari itu.
        Repeat::None | Repeat::Weekly => {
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
        Repeat::Custom => unreachable!("custom dihitung oleh custom_due"),
    }
}

fn custom_due(
    hh: u32,
    mi: u32,
    date: &str,
    now: DateTime<Local>,
) -> Result<DateTime<Local>, FieldError> {
    let (dd, mo) = parse_date(date).ok_or(FieldError::DateFormat)?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&dd) {
        return Err(FieldError::DateInvalid);
    }
    rolled_due(mo, dd, hh, mi, now).ok_or(FieldError::DateInvalid)
}

fn local_at(date: NaiveDate, hh: u32, mi: u32) -> Option<DateTime<Local>> {
    let time = NaiveTime::from_hms_opt(hh, mi, 0)?;
    match Local.from_local_datetime(&date.and_time(time)) {
        LocalResult::Single(dt) => Some(dt),
        LocalResult::Ambiguous(a, _) => Some(a),
        LocalResult::None => None,
    }
}

fn parse_two_digits(s: &str) -> Option<u32> {
    if s.len() == 2 && s.bytes().all(|c| c.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

fn parse_time(s: &str) -> Option<(u32, u32)> {
    let sep = if s.contains(':') {
        ':'
    } else if s.contains('.') {
        '.'
    } else {
        return None;
    };
    let (a, b) = s.split_once(sep)?;
    Some((parse_two_digits(a)?, parse_two_digits(b)?))
}

/// `30 12` atau `30/12`.
fn parse_date(s: &str) -> Option<(u32, u32)> {
    let normalized = s.trim().replace('/', " ");
    let mut it = normalized.split_whitespace();
    let dd = parse_two_digits(it.next()?)?;
    let mo = parse_two_digits(it.next()?)?;
    if it.next().is_some() {
        return None;
    }
    Some((dd, mo))
}

/// `30 12 17.00`, `30/12 17.00`, `30/12 17:00`, `30 12 17:00`.
fn parse_date_time(s: &str) -> Option<(u32, u32, u32, u32)> {
    let normalized = s.trim().replace('/', " ");
    let mut it = normalized.split_whitespace();
    let dd = parse_two_digits(it.next()?)?;
    let mo = parse_two_digits(it.next()?)?;
    let (hh, mi) = parse_time(it.next()?)?;
    if it.next().is_some() {
        return None;
    }
    Some((dd, mo, hh, mi))
}

fn valid_due(dd: u32, mo: u32, hh: u32, mi: u32) -> bool {
    (1..=12).contains(&mo) && (1..=31).contains(&dd) && hh <= 23 && mi <= 59
}

/// Tanggal/jam yang sudah lewat tahun ini dianggap tahun depan.
fn rolled_due(mo: u32, dd: u32, hh: u32, mi: u32, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let year = now.year();
    let this_year = local_dt(year, mo, dd, hh, mi)?;
    if this_year >= now {
        Some(this_year)
    } else {
        local_dt(year + 1, mo, dd, hh, mi)
    }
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

    #[test]
    fn preview_due_labels_today_tomorrow_and_date() {
        let now = at(2026, 12, 30, 10, 0);
        assert_eq!(preview_due(at(2026, 12, 30, 17, 0), now), "Today, 17.00");
        assert_eq!(preview_due(at(2026, 12, 31, 9, 5), now), "Tomorrow, 09.05");
        assert_eq!(preview_due(at(2027, 1, 2, 7, 30), now), "02/01, 07.30");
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
        parse_alarm(name, time, repeat, day, "", n)
    }

    fn alarm_custom(
        name: &str,
        time: &str,
        date: &str,
        n: DateTime<Local>,
    ) -> Result<Item, FieldError> {
        parse_alarm(name, time, Repeat::Custom, Day::Wed, date, n)
    }

    #[test]
    fn todo_builds_item_from_name_and_deadline() {
        let item = todo("tugas basdat", "30/12 23:59", now()).unwrap();
        assert_eq!(item.kind, Kind::Todo);
        assert_eq!(item.text, "tugas basdat");
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 23, 59));
        assert!(!item.done);
        assert!(item.id.is_empty());
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);
    }

    #[test]
    fn todo_accepts_space_date_and_dot_time() {
        let item = todo("tugas", "30 12 17.00", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 17, 0));
        let item = todo("tugas", "30/12 17.00", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 17, 0));
        let item = todo("tugas", "30 12 17:00", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 17, 0));
    }

    #[test]
    fn todo_trims_outer_and_keeps_inner_spaces() {
        let item = todo("  tugas   basdat  ", "  30/12   23:59 ", now()).unwrap();
        assert_eq!(item.text, "tugas   basdat");
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 23, 59));
    }

    #[test]
    fn todo_past_deadline_goes_to_next_year() {
        let item = todo("tugas", "29/12 23:59", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 12, 29, 23, 59));
        let item = todo("tugas", "30/12 09:00", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 12, 30, 9, 0));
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
            "abc",
            "30/12",
            "30 12",
            "30 12 23",
            "3/12 23:59",
            "30/12 9:59",
            "30/12 23:59 extra",
            "30-12 23:59",
            "0m",
            "25x",
        ] {
            assert_eq!(
                todo("tugas", s, now()),
                Err(FieldError::DeadlineFormat),
                "input: {s}"
            );
        }
    }

    #[test]
    fn todo_empty_deadline_has_no_due() {
        let item = todo("tugas", "", now()).unwrap();
        assert_eq!(item.due_at, None);
        let item = todo("tugas", "   ", now()).unwrap();
        assert_eq!(item.due_at, None);
    }

    #[test]
    fn todo_time_only_uses_today_or_tomorrow() {
        let item = todo("tugas", "17:00", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 17, 0));
        let item = todo("tugas", "10:00", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 10, 0));
        let item = todo("tugas", "09:59", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 9, 59));
        let item = todo("tugas", "23.59", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 23, 59));
        assert_eq!(
            todo("tugas", "24:00", now()),
            Err(FieldError::DeadlineInvalid)
        );
    }

    #[test]
    fn todo_duration_is_from_now() {
        let item = todo("tugas", "30m", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), now() + chrono::Duration::minutes(30));
        let item = todo("tugas", "2j", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), now() + chrono::Duration::hours(2));
        let item = todo("tugas", " 25m ", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), now() + chrono::Duration::minutes(25));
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
        assert_eq!(item.due_at.unwrap(), now() + chrono::Duration::minutes(25));
        assert!(!item.done);
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);

        let item = alarm("rapat", "2j", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), now() + chrono::Duration::hours(2));
    }

    #[test]
    fn alarm_duration_accepts_outer_spaces() {
        let item = alarm("  cek   absen ", "  25m  ", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.text, "cek   absen");
        assert_eq!(item.due_at.unwrap(), now() + chrono::Duration::minutes(25));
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
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 7, 30));
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);
    }

    #[test]
    fn alarm_clock_passed_or_equal_now_uses_selected_day() {
        // Sekali memakai hari pilihan: Rabu jam lewat → Rabu depan, bukan besok.
        let item = alarm("rapat", "07:30", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 6, 7, 30));
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);
        let item = alarm("rapat", "10:00", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 10, 0));
        // Hari lain: Jumat terdekat.
        let item = alarm("rapat", "07:30", Repeat::None, Day::Fri, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 1, 7, 30));
        assert_eq!(item.due_at.unwrap().weekday(), Weekday::Fri);
    }

    #[test]
    fn alarm_everyday_today_or_tomorrow_ignores_selected_day() {
        let item = alarm("obat", "11:00", Repeat::Daily, Day::Fri, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 11, 0));
        let item = alarm("obat", "07:30", Repeat::Daily, Day::Fri, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 7, 30));
    }

    #[test]
    fn alarm_custom_single_date_once() {
        let item = alarm_custom("wisuda", "08:00", "31/12", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 8, 0));
        assert_eq!(item.repeat, Repeat::None);
        assert_eq!(item.repeat_at, None);
        assert!(!item.done);

        let item = alarm_custom("wisuda", "08:00", " 30/12 ", at(2026, 12, 30, 7, 0)).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 8, 0));
    }

    #[test]
    fn alarm_custom_passed_date_goes_next_year() {
        let item = alarm_custom("wisuda", "08:00", "29/12", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 12, 29, 8, 0));
        let item = alarm_custom("wisuda", "09:00", "30/12", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 12, 30, 9, 0));
    }

    #[test]
    fn alarm_custom_bad_date_errors() {
        for s in ["", "abc", "30/12/2026", "3/12", "30/12 extra", "30-12"] {
            assert_eq!(
                alarm_custom("wisuda", "08:00", s, now()),
                Err(FieldError::DateFormat),
                "input: {s}"
            );
        }
        for s in ["31/02", "30/13", "00/01", "29/02"] {
            assert_eq!(
                alarm_custom("wisuda", "08:00", s, now()),
                Err(FieldError::DateInvalid),
                "input: {s}"
            );
        }
    }

    #[test]
    fn alarm_accepts_dot_time_and_space_custom_date() {
        let item = alarm("rapat", "17.00", Repeat::None, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 17, 0));
        let item = alarm_custom("wisuda", "08.00", "31 12", now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 8, 0));
    }

    #[test]
    fn alarm_custom_rejects_duration() {
        assert_eq!(
            alarm_custom("wisuda", "25m", "31/12", now()),
            Err(FieldError::TimeNeedsClock)
        );
        assert_eq!(
            alarm_custom("wisuda", "07;30", "31/12", now()),
            Err(FieldError::TimeFormat)
        );
    }

    #[test]
    fn alarm_clock_bad_shape_or_range_is_time_format() {
        for s in [
            "24:00",
            "07:60",
            "7:30",
            "07:3",
            "ab:cd",
            "07;30",
            "07.30.00",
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
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 31, 7, 30));
        assert_eq!(item.repeat_at, Some(at(2026, 12, 31, 7, 30)));
        assert!(!item.done);

        let early = at(2026, 12, 30, 6, 0);
        let item = alarm("obat", "07:30", Repeat::Daily, Day::Wed, early).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 7, 30));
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
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 1, 7, 30));
        assert_eq!(item.due_at.unwrap().weekday(), Weekday::Fri);
        assert_eq!(item.repeat_at, Some(item.due_at.unwrap()));

        let early = at(2026, 12, 30, 6, 0);
        let item = alarm("rabu", "07:30", Repeat::Weekly, Day::Wed, early).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2026, 12, 30, 7, 30));
    }

    #[test]
    fn alarm_weekly_same_day_passed_goes_to_next_week() {
        let item = alarm("rabu", "07:30", Repeat::Weekly, Day::Wed, now()).unwrap();
        assert_eq!(item.due_at.unwrap(), at(2027, 1, 6, 7, 30));
        assert_eq!(item.due_at.unwrap().weekday(), Weekday::Wed);
    }

    #[test]
    fn day_labels_and_index() {
        assert_eq!(Day::from_index(0).short(), "Mon");
        assert_eq!(Day::from_index(6).short(), "Sun");
        assert_eq!(Day::from_index(7).short(), "Mon");
    }

    #[test]
    fn note_builds_item_and_trims_text() {
        let item = parse_note("", "  belajar   bab 3  ", now()).unwrap();
        assert_eq!(item.kind, Kind::Note);
        assert_eq!(item.text, "belajar   bab 3");
        assert_eq!(item.title, None);
        assert_eq!(item.created_at, Some(now()));
        assert_eq!(item.due_at, Some(now()));
        assert!(!item.done);
        assert!(item.id.is_empty());
    }

    #[test]
    fn note_keeps_title_and_multiline_body() {
        let body = "baris satu\nbaris dua\n".repeat(20);
        let item = parse_note("  Judul  ", &body, now()).unwrap();
        assert_eq!(item.title.as_deref(), Some("Judul"));
        assert_eq!(item.text, body.trim());
        let title_only = parse_note("Judul saja", "", now()).unwrap();
        assert_eq!(title_only.title.as_deref(), Some("Judul saja"));
        assert_eq!(title_only.text, "");
    }

    #[test]
    fn note_empty_is_error() {
        assert_eq!(parse_note("", "", now()), Err(FieldError::NoteEmpty));
        assert_eq!(parse_note("   ", "  ", now()), Err(FieldError::NoteEmpty));
    }

    #[test]
    fn edit_note_keeps_id_created_at_and_due_at() {
        let mut existing = parse_note("lama", "isi lama", now()).unwrap();
        existing.id = "id-n".into();
        let later = now() + Duration::hours(1);
        let edited = edit_note(&existing, "baru", "isi baru\nbaris 2", later).unwrap();
        assert_eq!(edited.id, "id-n");
        assert_eq!(edited.title.as_deref(), Some("baru"));
        assert_eq!(edited.text, "isi baru\nbaris 2");
        assert_eq!(edited.created_at, Some(now()));
        assert_eq!(edited.due_at, Some(now()));
        assert_eq!(
            edit_note(&existing, "", "  ", later),
            Err(FieldError::NoteEmpty)
        );
    }

    #[test]
    fn edit_todo_keeps_id_and_done_flag() {
        let mut existing = todo("lama", "30/12 23:59", now()).unwrap();
        existing.id = "id-1".into();
        let edited = edit_todo(&existing, "baru", "31 12 17.00", now()).unwrap();
        assert_eq!(edited.id, "id-1");
        assert_eq!(edited.text, "baru");
        assert_eq!(edited.due_at.unwrap(), at(2026, 12, 31, 17, 0));
        assert_eq!(edited.kind, Kind::Todo);
        assert_eq!(
            edit_todo(&existing, "", "31 12 17.00", now()),
            Err(FieldError::NameEmpty)
        );
        assert_eq!(
            edit_todo(&existing, "baru", "31 12", now()),
            Err(FieldError::DeadlineFormat)
        );
    }

    #[test]
    fn edit_once_alarm_accepts_date_and_time_and_keeps_id() {
        let mut existing = alarm("lama", "17.00", Repeat::None, Day::Wed, now()).unwrap();
        existing.id = "id-2".into();
        let edited = edit_alarm(&existing, "baru", "31 12 18.30", now()).unwrap();
        assert_eq!(edited.id, "id-2");
        assert_eq!(edited.text, "baru");
        assert_eq!(edited.due_at.unwrap(), at(2026, 12, 31, 18, 30));
        assert_eq!(edited.repeat, Repeat::None);
        assert!(!edited.done);
    }

    #[test]
    fn edit_recurring_alarm_accepts_time_and_keeps_schedule() {
        let mut daily = alarm("obat", "07.30", Repeat::Daily, Day::Wed, now()).unwrap();
        daily.id = "id-3".into();
        daily.done = false;
        let edited = edit_alarm(&daily, "obat baru", "08.15", now()).unwrap();
        assert_eq!(edited.id, "id-3");
        assert_eq!(edited.text, "obat baru");
        assert_eq!(edited.due_at.unwrap(), at(2026, 12, 31, 8, 15));
        assert_eq!(edited.repeat, Repeat::Daily);
        assert_eq!(edited.repeat_at, Some(at(2026, 12, 31, 8, 15)));

        let mut weekly = alarm("jumat", "07.30", Repeat::Weekly, Day::Fri, now()).unwrap();
        weekly.id = "id-4".into();
        let edited = edit_alarm(&weekly, "jumat", "08.15", now()).unwrap();
        assert_eq!(edited.due_at.unwrap().weekday(), Weekday::Fri);
        assert_eq!(edited.due_at.unwrap().format("%H:%M").to_string(), "08:15");
        assert_eq!(edited.repeat, Repeat::Weekly);
        assert_eq!(
            edit_alarm(&weekly, "jumat", "25m", now()),
            Err(FieldError::TimeNeedsClock)
        );
    }
}
