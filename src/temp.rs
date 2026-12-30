/// Teks sementara hanya di memori: terima teks bersih atau tolak yang kosong.
pub fn accept(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// Tambah teks ke depan daftar (terbaru di atas). False bila kosong.
pub fn add(items: &mut Vec<String>, input: &str) -> bool {
    match accept(input) {
        Some(text) => {
            items.insert(0, text);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_trims_outer_and_keeps_inner_spaces() {
        assert_eq!(accept("  halo   dunia  "), Some("halo   dunia".to_string()));
    }

    #[test]
    fn accept_rejects_empty_and_blank() {
        assert_eq!(accept(""), None);
        assert_eq!(accept("   \t "), None);
    }

    #[test]
    fn accept_keeps_unicode_and_long_text() {
        let long = format!("📚 {}", "x".repeat(300));
        assert_eq!(accept(&long), Some(long.clone()));
    }

    #[test]
    fn add_puts_newest_first_and_allows_duplicates() {
        let mut items = Vec::new();
        assert!(add(&mut items, "satu"));
        assert!(add(&mut items, "dua"));
        assert!(add(&mut items, "dua"));
        assert_eq!(items, vec!["dua", "dua", "satu"]);
    }

    #[test]
    fn add_rejects_blank_without_changing_list() {
        let mut items = vec!["lama".to_string()];
        assert!(!add(&mut items, "   "));
        assert_eq!(items, vec!["lama"]);
    }
}
