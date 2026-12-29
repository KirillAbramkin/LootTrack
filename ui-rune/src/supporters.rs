//! Зал славы: ники игроков, поддержавших LootTrack.
//!
//! Список лежит в `supporters.json` (рядом с exe / в data-dir / в корне проекта),
//! хронологический, без топа/сумм/дат; пополняется вручную без пересборки exe.
//! Форматы: массив строк `["Ник"]` или массив объектов `[{"name":"Ник","note":"за тестирование"}]`
//! (также `nick` и обёртка `{"supporters":[...]}`); `note` — необязательная подпись
//! в «Зале славы» (в надписях «Спасибо, <ник>!» показывается только ник).
//! Файла нет или список пуст — вкладка «Зал славы» доступна, но показывает
//! заглушку «Здесь могли быть ВЫ», а надписи «Спасибо, <ник>!» не показываются.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

static ENTRIES: OnceLock<Vec<(String, String)>> = OnceLock::new();
static LIST: OnceLock<Vec<String>> = OnceLock::new();
static NOTES: OnceLock<HashMap<String, String>> = OnceLock::new();
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_data_dir(path: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(path.to_path_buf());
    }
}

fn add_entry(out: &mut Vec<(String, String)>, name: &str, note: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let note = note.trim();
    if let Some(pos) = out.iter().position(|(n, _)| n == name) {
        if !note.is_empty() {
            out[pos].1 = note.to_string();
        }
        return;
    }
    out.push((name.to_string(), note.to_string()));
}

/// Разбирает JSON: массив строк/объектов или `{"supporters": [...]}` → `(ник, заметка)`.
fn parse_supporters(raw: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let items: &[Value] = match raw {
        Value::Array(a) => a.as_slice(),
        Value::Object(o) => o
            .get("supporters")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        _ => &[],
    };
    for item in items {
        match item {
            Value::String(s) => add_entry(&mut out, s, ""),
            Value::Object(o) => {
                let name = o
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| o.get("nick").and_then(Value::as_str));
                let note = o.get("note").and_then(Value::as_str).unwrap_or("");
                if let Some(s) = name {
                    add_entry(&mut out, s, note);
                }
            }
            _ => {}
        }
    }
    out
}

/// Читает список из конкретного файла; ошибки/пустой файл → пустой список.
pub(crate) fn load_from(path: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    match serde_json::from_slice::<Value>(bytes) {
        Ok(raw) => parse_supporters(&raw),
        Err(err) => {
            crate::engine::log_warn(
                "supporters",
                &format!("битый JSON {}: {err}", path.display()),
            );
            Vec::new()
        }
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(dir) = guard.as_ref() {
            out.push(dir.join("supporters.json"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("supporters.json"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("supporters.json"));
        out.push(cwd.join("..").join("supporters.json"));
    }
    out
}

fn load() -> Vec<(String, String)> {
    for path in candidate_paths() {
        if path.is_file() {
            return load_from(&path);
        }
    }
    Vec::new()
}

fn ensure() {
    let entries = ENTRIES.get_or_init(load);
    let _ = LIST.get_or_init(|| entries.iter().map(|(name, _)| name.clone()).collect());
    let _ = NOTES.get_or_init(|| {
        entries
            .iter()
            .filter(|(_, note)| !note.is_empty())
            .map(|(name, note)| (name.clone(), note.clone()))
            .collect()
    });
}

/// Список ников (хронологический). Кэшируется на время работы приложения.
pub fn list() -> &'static [String] {
    ensure();
    LIST.get().map(Vec::as_slice).unwrap_or(&[])
}

/// Необязательная заметка к нику (например, «за тестирование»); пусто — заметки нет.
pub fn note_for(name: &str) -> &'static str {
    ensure();
    NOTES
        .get()
        .and_then(|notes| notes.get(name.trim()))
        .map(String::as_str)
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_supporters_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_array_object_and_dedup_with_order() {
        let raw: Value = serde_json::from_str(r#"[" Гаубица ", "ActiveBaby", "", "Гаубица", "Murder"]"#).unwrap();
        assert_eq!(
            parse_supporters(&raw),
            vec![
                ("Гаубица".to_string(), String::new()),
                ("ActiveBaby".to_string(), String::new()),
                ("Murder".to_string(), String::new())
            ]
        );
        let raw: Value = serde_json::from_str(r#"{"supporters":[{"name":"Разлом"},{"nick":"WitherBlade"},"Гаубица"]}"#).unwrap();
        assert_eq!(
            parse_supporters(&raw),
            vec![
                ("Разлом".to_string(), String::new()),
                ("WitherBlade".to_string(), String::new()),
                ("Гаубица".to_string(), String::new())
            ]
        );
        // Заметка (`note`): сохраняется/уточняется; в надписях «Спасибо» используется только ник.
        let raw: Value = serde_json::from_str(
            r#"[{"name":"ГубкаБот","note":"за тестирование"},{"name":"ГубкаБот"},{"nick":"Альт","note":"  друг  "}]"#,
        )
        .unwrap();
        assert_eq!(
            parse_supporters(&raw),
            vec![
                ("ГубкаБот".to_string(), "за тестирование".to_string()),
                ("Альт".to_string(), "друг".to_string())
            ]
        );
        assert!(parse_supporters(&serde_json::json!([])).is_empty());
        assert!(parse_supporters(&serde_json::json!({"supporters": []})).is_empty());
        assert!(parse_supporters(&serde_json::json!({"other": ["x"]})).is_empty());
        assert!(parse_supporters(&serde_json::json!(42)).is_empty());
    }

    #[test]
    fn load_from_reads_bom_and_skips_broken_or_missing() {
        let dir = temp_dir("load");
        let path = dir.join("supporters.json");
        std::fs::write(&path, "\u{feff}[\"Гаубица\", \"ActiveBaby\", \"Murder\", \"Разлом\", \"WitherBlade\"]").unwrap();
        assert_eq!(
            load_from(&path),
            vec![
                ("Гаубица".to_string(), String::new()),
                ("ActiveBaby".to_string(), String::new()),
                ("Murder".to_string(), String::new()),
                ("Разлом".to_string(), String::new()),
                ("WitherBlade".to_string(), String::new())
            ]
        );
        let noted = dir.join("noted.json");
        std::fs::write(&noted, r#"[{"name":"ГубкаБот","note":"за тестирование"}]"#).unwrap();
        assert_eq!(
            load_from(&noted),
            vec![("ГубкаБот".to_string(), "за тестирование".to_string())]
        );
        let bad = dir.join("bad.json");
        std::fs::write(&bad, b"{not json").unwrap();
        assert!(load_from(&bad).is_empty());
        assert!(load_from(&dir.join("missing.json")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repo_example_has_first_supporter_with_note() {
        // Первый реальный сторонник: ГубкаБот — за тестирование.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("supporters.json");
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let arr = raw.as_array().expect("supporters.json — массив");
        assert_eq!(arr.len(), 1, "{raw}");
        assert_eq!(arr[0]["name"], "ГубкаБот");
        assert_eq!(arr[0]["note"], "за тестирование");
        assert_eq!(
            load_from(&path),
            vec![("ГубкаБот".to_string(), "за тестирование".to_string())]
        );
    }
}
