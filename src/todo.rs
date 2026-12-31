use chrono::{DateTime, Datelike, Local};

use crate::parser::{Day, Item, Kind, Repeat};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmRow {
    pub id: String,
    pub text: String,
    pub detail: String,
}

/// Baris daftar alarm aktif: `HH.MM`, `HH.MM · Everyday`, `HH.MM · Fri`; urut `due_at` terdekat.
pub fn alarm_rows(items: &[Item]) -> Vec<AlarmRow> {
    let mut open: Vec<&Item> = items
        .iter()
        .filter(|i| i.kind == Kind::Alarm && !i.done)
        .collect();
    open.sort_by_key(|i| i.due_at);
    open.into_iter()
        .map(|i| {
            let time = i
                .due_at
                .map(|d| d.format("%H.%M").to_string())
                .unwrap_or_default();
            let detail = match i.repeat {
                Repeat::None => time.to_string(),
                Repeat::Daily => format!("{time} · Everyday"),
                Repeat::Weekly => {
                    let day = i
                        .repeat_at
                        .map(|a| Day::from_weekday(a.weekday()).short())
                        .unwrap_or("?");
                    format!("{time} · {day}")
                }
                Repeat::Custom => time.to_string(),
            };
            AlarmRow {
                id: i.id.clone(),
                text: i.text.clone(),
                detail,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub text: String,
    pub due: String,
    pub overdue: bool,
}

/// Baris daftar to-do untuk UI: `kind = todo`, belum selesai, urut deadline terdekat.
pub fn rows(items: &[Item], now: DateTime<Local>) -> Vec<Row> {
    let mut open: Vec<&Item> = items
        .iter()
        .filter(|i| i.kind == Kind::Todo && !i.done)
        .collect();
    open.sort_by_key(|i| (i.due_at.is_none(), i.due_at));
    open.into_iter()
        .map(|i| Row {
            id: i.id.clone(),
            text: i.text.clone(),
            due: i
                .due_at
                .map(|d| d.format("%d/%m %H.%M").to_string())
                .unwrap_or_else(|| "—".to_string()),
            overdue: i.due_at.is_some_and(|d| d < now),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{Kind, Repeat};
    use chrono::TimeZone;

    fn at(d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, d, h, mi, 0)
            .single()
            .unwrap()
    }

    fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).single().unwrap()
    }

    fn item(id: &str, kind: Kind, text: &str, due_at: DateTime<Local>, done: bool) -> Item {
        Item {
            id: id.into(),
            kind,
            text: text.into(),
            title: None,
            due_at: Some(due_at),
            done,
            repeat: Repeat::None,
            repeat_at: None,
            created_at: None,
        }
    }

    #[test]
    fn empty_list_gives_empty_rows() {
        assert!(rows(&[], at(30, 10, 0)).is_empty());
        assert!(alarm_rows(&[]).is_empty());
    }

    #[test]
    fn alarm_rows_list_active_alarms_sorted_with_repeat_labels() {
        let now = at(30, 10, 0);
        let once = item("b", Kind::Alarm, "rapat", at(30, 11, 5), false);
        let mut daily = item("c", Kind::Alarm, "obat", at(31, 7, 30), false);
        daily.repeat = Repeat::Daily;
        daily.repeat_at = Some(at(30, 7, 30));
        let mut weekly = item("a", Kind::Alarm, "jumat", dt(2027, 1, 1, 7, 30), false);
        weekly.repeat = Repeat::Weekly;
        weekly.repeat_at = Some(dt(2027, 1, 1, 7, 30));
        let done = item("d", Kind::Alarm, "selesai", at(30, 9, 0), true);
        let todo = item("e", Kind::Todo, "tugas", at(30, 9, 0), false);
        let rows = alarm_rows(&[
            once,
            daily,
            weekly,
            done,
            todo,
            item("x", Kind::Todo, "x", now, false),
        ]);
        let got: Vec<(String, String)> = rows.into_iter().map(|r| (r.text, r.detail)).collect();
        assert_eq!(
            got,
            vec![
                ("rapat".to_string(), "11.05".to_string()),
                ("obat".to_string(), "07.30 · Everyday".to_string()),
                ("jumat".to_string(), "07.30 · Fri".to_string()),
            ]
        );
    }

    #[test]
    fn only_open_todos_are_listed() {
        let now = at(30, 10, 0);
        let items = vec![
            item("a", Kind::Todo, "tugas", at(30, 23, 59), false),
            item("b", Kind::Todo, "selesai", at(30, 11, 0), true),
            item("c", Kind::Alarm, "alarm", at(30, 11, 0), false),
        ];
        let ids: Vec<String> = rows(&items, now).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec!["a"]);
    }

    #[test]
    fn sorted_by_nearest_deadline_with_stable_ties() {
        let now = at(30, 10, 0);
        let items = vec![
            item("tie-1", Kind::Todo, "satu", at(31, 9, 0), false),
            item("late", Kind::Todo, "telat", at(30, 23, 59), false),
            item("tie-2", Kind::Todo, "dua", at(31, 9, 0), false),
            item("past", Kind::Todo, "lewat", at(30, 9, 0), false),
        ];
        let ids: Vec<String> = rows(&items, now).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec!["past", "late", "tie-1", "tie-2"]);
    }

    #[test]
    fn todo_without_deadline_sorts_last_and_is_never_overdue() {
        let now = at(30, 10, 0);
        let mut no_due_1 = item("nd-1", Kind::Todo, "tanpa", at(30, 1, 0), false);
        no_due_1.due_at = None;
        let mut no_due_2 = item("nd-2", Kind::Todo, "tanpa 2", at(30, 1, 0), false);
        no_due_2.due_at = None;
        let items = vec![
            no_due_1,
            item("late", Kind::Todo, "telat", at(30, 23, 0), false),
            no_due_2,
            item("past", Kind::Todo, "lewat", at(30, 9, 0), false),
        ];
        let list = rows(&items, now);
        let ids: Vec<&str> = list.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["past", "late", "nd-1", "nd-2"]);
        assert_eq!(list[2].due, "—");
        assert!(!list[2].overdue);
        assert!(!list[3].overdue);
    }

    #[test]
    fn row_shows_text_and_formatted_deadline() {
        let now = at(30, 10, 0);
        let items = vec![item(
            "a",
            Kind::Todo,
            "tugas 📚 basdat",
            at(30, 23, 59),
            false,
        )];
        let list = rows(&items, now);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].text, "tugas 📚 basdat");
        assert_eq!(list[0].due, "30/12 23.59");
        assert!(!list[0].overdue);
    }

    #[test]
    fn overdue_flag_marks_past_deadline_only() {
        let now = at(30, 10, 0);
        let items = vec![
            item("past", Kind::Todo, "lewat", at(30, 9, 59), false),
            item("now", Kind::Todo, "tepat", now, false),
            item("future", Kind::Todo, "nanti", at(30, 10, 1), false),
        ];
        let flags: Vec<(String, bool)> = rows(&items, now)
            .into_iter()
            .map(|r| (r.id, r.overdue))
            .collect();
        assert_eq!(
            flags,
            vec![
                ("past".to_string(), true),
                ("now".to_string(), false),
                ("future".to_string(), false)
            ]
        );
    }
}
