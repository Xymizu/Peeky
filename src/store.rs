use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::parser::Item;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Pill,
    Notch,
    Square,
    Circle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shape: Shape,
    pub edge: Edge,
    pub offset: i32,
    pub autostart: bool,
    pub glow: u8,
    pub accent: String,
    pub glow_color: String,
    pub hidden: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shape: Shape::Pill,
            edge: Edge::Top,
            offset: 0,
            autostart: false,
            glow: 6,
            accent: "#8b7cff".into(),
            glow_color: "#60a5fa".into(),
            hidden: false,
        }
    }
}

/// Pilihan warna aksen di submenu tray.
pub const ACCENT_PRESETS: &[(&str, &str)] = &[
    ("Violet", "#8b7cff"),
    ("Blue", "#2563eb"),
    ("Green", "#16a34a"),
    ("Red", "#dc2626"),
    ("Amber", "#d97706"),
];

/// Pilihan warna glow lama (dipertahankan agar data lama tetap valid).
#[allow(dead_code)]
pub const GLOW_PRESETS: &[(&str, &str)] = &[
    ("Blue", "#60a5fa"),
    ("White", "#e5e7eb"),
    ("Cyan", "#22d3ee"),
    ("Violet", "#a78bfa"),
    ("Green", "#4ade80"),
];

/// Ukuran glow yang tersedia di submenu tray.
pub const GLOW_STEPS: &[u8] = &[0, 3, 6, 9];

/// Snapping ukuran glow lama/non-preset ke preset terdekat.
pub fn nearest_glow(v: u8) -> u8 {
    *GLOW_STEPS
        .iter()
        .min_by_key(|s| (**s as i32 - v as i32).abs())
        .unwrap_or(&6)
}

/// Normalisasi warna hex `#RRGGBB` (tanpa `#` boleh, huruf kecil).
pub fn normalize_hex(s: &str) -> Option<String> {
    let t = s.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", t.to_ascii_lowercase()))
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Data {
    pub items: Vec<Item>,
    pub settings: Settings,
}

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Encode(serde_json::Error),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "gagal akses file: {e}"),
            StoreError::Encode(e) => write!(f, "gagal encode data: {e}"),
        }
    }
}

impl std::error::Error for StoreError {}

pub fn load(path: &Path) -> Result<Data, StoreError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Data::default()),
        Err(e) => return Err(StoreError::Io(e)),
    };
    match serde_json::from_slice::<Data>(&bytes) {
        Ok(data) => Ok(data),
        Err(_) => {
            backup_corrupt(path, &bytes)?;
            Ok(Data::default())
        }
    }
}

pub fn save(path: &Path, data: &Data) -> Result<(), StoreError> {
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(StoreError::Io)?;
    }
    let json = serde_json::to_vec_pretty(data).map_err(StoreError::Encode)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);

    let write_result = (|| -> io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&json)?;
        file.sync_all()
    })();
    let result = write_result.and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(StoreError::Io)
}

fn backup_corrupt(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for n in 1u32.. {
        let mut name = path.as_os_str().to_owned();
        if n == 1 {
            name.push(format!(".rusak-{secs}"));
        } else {
            name.push(format!(".rusak-{secs}-{n}"));
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(PathBuf::from(name))
        {
            Ok(mut file) => {
                file.write_all(bytes).map_err(StoreError::Io)?;
                file.sync_all().map_err(StoreError::Io)?;
                return Ok(());
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(StoreError::Io(e)),
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{Kind, Repeat};
    use chrono::{DateTime, Local, TimeZone, Utc};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "peeky-test-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).single().unwrap()
    }

    fn backups(dir: &Path) -> Vec<PathBuf> {
        let mut names: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().contains(".rusak-"))
            .collect();
        names.sort();
        names
    }

    fn sample() -> Data {
        Data {
            items: vec![
                Item {
                    id: "id-1".into(),
                    kind: Kind::Alarm,
                    text: "cek absen".into(),
                    title: None,
                    due_at: Some(at(2026, 12, 30, 10, 25)),
                    done: false,
                    repeat: Repeat::Daily,
                    repeat_at: Some(at(2026, 12, 30, 10, 25)),
                    created_at: None,
                },
                Item {
                    id: "id-2".into(),
                    kind: Kind::Todo,
                    text: "tugas 📚\nbaris dua".into(),
                    title: None,
                    due_at: Some(at(2026, 12, 30, 23, 59)),
                    done: true,
                    repeat: Repeat::None,
                    repeat_at: None,
                    created_at: None,
                },
            ],
            settings: Settings {
                shape: Shape::Notch,
                edge: Edge::Bottom,
                offset: 12,
                autostart: true,
                glow: 8,
                accent: "#db2777".into(),
                glow_color: "#f472b6".into(),
                hidden: true,
            },
        }
    }

    #[test]
    fn roundtrip_preserves_items_and_settings() {
        let dir = TempDir::new("roundtrip");
        let path = dir.path().join("data.json");
        let data = sample();
        save(&path, &data).unwrap();
        assert_eq!(load(&path).unwrap(), data);
    }

    #[test]
    fn save_creates_parent_dirs_and_no_tmp_left() {
        let dir = TempDir::new("parent");
        let path = dir.path().join("nested").join("deeper").join("data.json");
        save(&path, &Data::default()).unwrap();
        assert!(path.exists());
        assert!(!dir.path().join("nested/deeper/data.json.tmp").exists());
    }

    #[test]
    fn save_overwrites_previous_data() {
        let dir = TempDir::new("overwrite");
        let path = dir.path().join("data.json");
        let first = sample();
        let mut second = sample();
        second.items.truncate(1);
        second.settings.offset = 40;
        save(&path, &first).unwrap();
        save(&path, &second).unwrap();
        assert_eq!(load(&path).unwrap(), second);
        assert!(!dir.path().join("data.json.tmp").exists());
    }

    #[test]
    fn load_missing_path_returns_default() {
        let dir = TempDir::new("missing");
        let path = dir.path().join("data.json");
        assert_eq!(load(&path).unwrap(), Data::default());
        assert!(!path.exists());
    }

    #[test]
    fn missing_and_partial_settings_use_defaults() {
        let dir = TempDir::new("defaults");
        let path = dir.path().join("data.json");
        fs::write(
            &path,
            r#"{"settings":{"shape":"notch","autostart":true},"unknown":1}"#,
        )
        .unwrap();
        let data = load(&path).unwrap();
        assert!(data.items.is_empty());
        assert_eq!(
            data.settings,
            Settings {
                shape: Shape::Notch,
                edge: Edge::Top,
                offset: 0,
                autostart: true,
                glow: 6,
                accent: "#8b7cff".into(),
                glow_color: "#60a5fa".into(),
                hidden: false,
            }
        );
    }

    #[test]
    fn presets_cover_defaults_and_snap_glow_steps() {
        let d = Settings::default();
        assert_eq!(d.accent, "#8b7cff");
        assert_eq!(ACCENT_PRESETS[0], ("Violet", "#8b7cff"));
        assert!(ACCENT_PRESETS.iter().any(|(_, h)| *h == d.accent));
        assert!(GLOW_PRESETS.iter().any(|(_, h)| *h == d.glow_color));
        assert!(GLOW_STEPS.contains(&d.glow));
        assert!(!d.hidden);
        assert_eq!(nearest_glow(4), 3);
        assert_eq!(nearest_glow(5), 6);
        assert_eq!(nearest_glow(12), 9);
    }

    #[test]
    fn normalize_hex_accepts_rrggbb_with_or_without_hash() {
        assert_eq!(normalize_hex("#60A5FA").as_deref(), Some("#60a5fa"));
        assert_eq!(normalize_hex(" 60a5fa ").as_deref(), Some("#60a5fa"));
        for bad in ["", "#", "#60a5f", "#60a5faa", "zzzzzz", "#60a5fg", "blue"] {
            assert_eq!(normalize_hex(bad), None, "input: {bad}");
        }
    }

    #[test]
    fn corrupted_json_is_backed_up_and_default_returned() {
        let dir = TempDir::new("corrupt");
        let path = dir.path().join("data.json");
        let broken = b"{not json";
        fs::write(&path, broken).unwrap();
        assert_eq!(load(&path).unwrap(), Data::default());
        let backups = backups(dir.path());
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), broken);
        assert_eq!(fs::read(&path).unwrap(), broken);
    }

    #[test]
    fn second_corrupt_load_keeps_first_backup() {
        let dir = TempDir::new("corrupt2");
        let path = dir.path().join("data.json");
        fs::write(&path, b"first").unwrap();
        load(&path).unwrap();
        fs::write(&path, b"second").unwrap();
        load(&path).unwrap();
        let backups = backups(dir.path());
        assert_eq!(backups.len(), 2);
        let mut contents: Vec<Vec<u8>> = backups.iter().map(|p| fs::read(p).unwrap()).collect();
        contents.sort();
        assert_eq!(contents, vec![b"first".to_vec(), b"second".to_vec()]);
    }

    #[test]
    fn empty_file_is_corrupt() {
        let dir = TempDir::new("empty");
        let path = dir.path().join("data.json");
        fs::write(&path, b"").unwrap();
        assert_eq!(load(&path).unwrap(), Data::default());
        let backups = backups(dir.path());
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), b"");
    }

    #[test]
    fn non_utf8_file_is_corrupt() {
        let dir = TempDir::new("bytes");
        let path = dir.path().join("data.json");
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(load(&path).unwrap(), Data::default());
        let backups = backups(dir.path());
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), [0xff, 0xfe, 0x00]);
    }

    #[test]
    fn due_at_with_other_offset_keeps_instant() {
        let dir = TempDir::new("offset");
        let path = dir.path().join("data.json");
        fs::write(
            &path,
            r#"{"items":[{"id":"x","kind":"alarm","text":"a","due_at":"2026-12-30T16:00:00+00:00","done":false}]}"#,
        )
        .unwrap();
        let data = load(&path).unwrap();
        let expected = DateTime::parse_from_rfc3339("2026-12-30T16:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(data.items[0].due_at.unwrap().with_timezone(&Utc), expected);
    }

    #[test]
    fn saved_json_has_expected_shape() {
        let dir = TempDir::new("shape");
        let path = dir.path().join("data.json");
        save(&path, &sample()).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains(r#""kind": "alarm""#));
        assert!(raw.contains(r#""kind": "todo""#));
        assert!(raw.contains(r#""shape": "notch""#));
        assert!(raw.contains(r#""edge": "bottom""#));
        assert!(raw.contains(r#""due_at": "2026-12-30T10:25:00"#));
        assert!(raw.contains(r#""repeat": "daily""#));
        assert!(raw.contains(r#""repeat_at": "2026-12-30T10:25:00"#));
    }

    #[test]
    fn old_data_without_repeat_loads_as_once() {
        let dir = TempDir::new("oldrepeat");
        let path = dir.path().join("data.json");
        fs::write(
            &path,
            r#"{"items":[{"id":"x","kind":"alarm","text":"lama","due_at":"2026-12-30T10:25:00+07:00","done":false}]}"#,
        )
        .unwrap();
        let data = load(&path).unwrap();
        assert_eq!(data.items.len(), 1);
        assert_eq!(data.items[0].repeat, Repeat::None);
        assert_eq!(data.items[0].repeat_at, None);
    }

    #[test]
    fn note_roundtrip_and_old_note_without_created_at_loads() {
        let dir = TempDir::new("note");
        let path = dir.path().join("data.json");
        let created = at(2026, 12, 30, 11, 0);
        let save_data = Data {
            items: vec![Item {
                id: "n-1".into(),
                kind: Kind::Note,
                text: "baris satu\nbaris dua".into(),
                title: Some("Judul".into()),
                due_at: Some(created),
                done: false,
                repeat: Repeat::None,
                repeat_at: None,
                created_at: Some(created),
            }],
            settings: Settings::default(),
        };
        save(&path, &save_data).unwrap();
        assert_eq!(load(&path).unwrap(), save_data);
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains(r#""kind": "note""#));
        assert!(raw.contains(r#""created_at""#));
        assert!(!raw.contains("repeat"));

        fs::write(
            &path,
            r#"{"items":[{"id":"n-2","kind":"note","text":"lama","due_at":"2026-12-30T10:25:00+07:00","done":false}]}"#,
        )
        .unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].created_at, None);
        assert_eq!(loaded.items[0].title, None);
        assert_eq!(loaded.items[0].kind, Kind::Note);
    }

    #[test]
    fn once_item_omits_repeat_fields() {
        let dir = TempDir::new("oncerepeat");
        let path = dir.path().join("data.json");
        let mut data = sample();
        data.items[0].repeat = Repeat::None;
        data.items[0].repeat_at = None;
        save(&path, &data).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("repeat"));
    }

    #[test]
    fn load_io_error_returns_err() {
        let dir = TempDir::new("iodir");
        let path = dir.path().join("data.json");
        fs::create_dir(&path).unwrap();
        assert!(matches!(load(&path), Err(StoreError::Io(_))));
    }

    #[cfg(windows)]
    #[test]
    #[allow(clippy::permissions_set_readonly_false)]
    fn save_failure_keeps_existing_file() {
        let dir = TempDir::new("readonly");
        let path = dir.path().join("data.json");
        let original = sample();
        save(&path, &original).unwrap();
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms.clone()).unwrap();

        let mut newer = original.clone();
        newer.settings.offset = 99;
        assert!(save(&path, &newer).is_err());

        perms.set_readonly(false);
        fs::set_permissions(&path, perms).unwrap();
        assert_eq!(load(&path).unwrap(), original);
        assert!(!dir.path().join("data.json.tmp").exists());
    }
}
