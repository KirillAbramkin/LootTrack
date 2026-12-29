//! Зал славы: ники игроков, поддержавших LootTrack.
//!
//! Список лежит в `supporters.json` (рядом с exe / в data-dir / в корне проекта),
//! хронологический, без топа/сумм/дат; пополняется вручную без пересборки exe.
//! Файла нет или список пуст — вкладка «Зал славы» доступна, но показывает
//! заглушку «Здесь могли быть ВЫ», а надписи «Спасибо, <ник>!» не показываются.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

static LIST: OnceLock<Vec<String>> = OnceLock::new();
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_data_dir(path: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(path.to_path_buf());
    }
}

fn add_name(out: &mut Vec<String>, name: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    if !out.iter().any(|x| x == name) {
        out.push(name.to_string());
    }
}

/// Разбирает JSON: массив строк, `{"supporters": [...]}` или `{"supporters":[{"name": ...}]}`.
fn parse_supporters(raw: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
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
            Value::String(s) => add_name(&mut out, s),
            Value::Object(o) => {
                let name = o
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| o.get("nick").and_then(Value::as_str));
                if let Some(s) = name {
                    add_name(&mut out, s);
                }
            }
            _ => {}
        }
    }
    out
}

/// Читает список из конкретного файла; ошибки/пустой файл → пустой список.
pub(crate) fn load_from(path: &Path) -> Vec<String> {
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

fn load() -> Vec<String> {
    for path in candidate_paths() {
        if path.is_file() {
            return load_from(&path);
        }
    }
    Vec::new()
}

/// Список ников (хронологический). Кэшируется на время работы приложения.
pub fn list() -> &'static [String] {
    LIST.get_or_init(load).as_slice()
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
        assert_eq!(parse_supporters(&raw), vec!["Гаубица", "ActiveBaby", "Murder"]);
        let raw: Value = serde_json::from_str(r#"{"supporters":[{"name":"Разлом"},{"nick":"WitherBlade"},"Гаубица"]}"#).unwrap();
        assert_eq!(parse_supporters(&raw), vec!["Разлом", "WitherBlade", "Гаубица"]);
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
            vec!["Гаубица", "ActiveBaby", "Murder", "Разлом", "WitherBlade"]
        );
        let bad = dir.join("bad.json");
        std::fs::write(&bad, b"{not json").unwrap();
        assert!(load_from(&bad).is_empty());
        assert!(load_from(&dir.join("missing.json")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repo_example_is_empty_placeholder() {
        // Тестовые ники убраны: в репозитории supporters.json — пустой массив,
        // в «Зале славы» пока заглушка «Здесь могли быть ВЫ».
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("supporters.json");
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(raw.as_array().is_some_and(|a| a.is_empty()), "supporters.json должен быть пустым массивом: {raw}");
        assert!(load_from(&path).is_empty());
    }
}
