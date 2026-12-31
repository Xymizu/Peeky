use crate::parser::{Item, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub text: String,
}

/// Baris daftar notes: terbaru di atas; waktu sama mempertahankan yang terakhir dibuat di atas.
pub fn rows(items: &[Item]) -> Vec<Row> {
    let mut notes: Vec<&Item> = items
        .iter()
        .rev()
        .filter(|i| i.kind == Kind::Note)
        .collect();
    notes.sort_by_key(|i| std::cmp::Reverse(i.created_at.or(i.due_at)));
    notes
        .into_iter()
        .map(|i| Row {
            id: i.id.clone(),
            text: i
                .title
                .clone()
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| i.text.lines().next().unwrap_or("").to_string()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Repeat;
    use chrono::{DateTime, Local, TimeZone};

    fn at(h: u32, mi: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 30, h, mi, 0)
            .single()
            .unwrap()
    }

    fn item(id: &str, kind: Kind, text: &str, created: Option<DateTime<Local>>) -> Item {
        Item {
            id: id.into(),
            kind,
            text: text.into(),
            title: None,
            due_at: Some(at(0, 0)),
            done: false,
            repeat: Repeat::None,
            repeat_at: None,
            created_at: created,
        }
    }

    #[test]
    fn rows_only_notes_newest_first() {
        let items = vec![
            item("t", Kind::Todo, "tugas", None),
            item("a", Kind::Note, "lama", Some(at(9, 0))),
            item("b", Kind::Note, "baru", Some(at(10, 0))),
            item("c", Kind::Alarm, "alarm", Some(at(11, 0))),
        ];
        let rows = rows(&items);
        assert_eq!(
            rows,
            vec![
                Row {
                    id: "b".into(),
                    text: "baru".into()
                },
                Row {
                    id: "a".into(),
                    text: "lama".into()
                },
            ]
        );
    }

    #[test]
    fn rows_same_timestamp_puts_last_created_on_top() {
        let items = vec![
            item("a", Kind::Note, "pertama", Some(at(10, 0))),
            item("b", Kind::Note, "kedua", Some(at(10, 0))),
        ];
        let ids: Vec<String> = rows(&items).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec!["b".to_string(), "a".to_string()]);
    }

    #[test]
    fn rows_missing_created_at_fall_back_to_due_at() {
        let mut old = item("a", Kind::Note, "manual", None);
        old.due_at = Some(at(8, 0));
        let items = vec![old, item("b", Kind::Note, "baru", Some(at(9, 0)))];
        let ids: Vec<String> = rows(&items).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec!["b".to_string(), "a".to_string()]);
    }

    #[test]
    fn rows_use_title_and_fall_back_to_first_body_line() {
        let mut with_title = item("a", Kind::Note, "isi panjang\nbaris dua", Some(at(9, 0)));
        with_title.title = Some("Judul".into());
        let long = item("b", Kind::Note, "baris satu\nbaris dua", Some(at(10, 0)));
        let rows = rows(&[with_title, long]);
        assert_eq!(rows[0].text, "baris satu");
        assert_eq!(rows[1].text, "Judul");
    }

    #[test]
    fn rows_handle_hundred_notes() {
        let mut items = Vec::new();
        for n in 0..100u32 {
            let created = at(0, 0) + chrono::Duration::minutes(n as i64);
            items.push(item(
                &format!("n{n}"),
                Kind::Note,
                &format!("note {n}"),
                Some(created),
            ));
        }
        let rows = rows(&items);
        assert_eq!(rows.len(), 100);
        assert_eq!(rows[0].id, "n99");
        assert_eq!(rows[99].id, "n0");
        let page = crate::layout::page_slice(&rows, 1);
        assert_eq!(page.len(), 5);
        assert_eq!(page[0].id, "n94");
    }
}
