<!-- LootTrack audit bundle: ЧАСТЬ 5 из 15. Не отвечай, пока не получишь все части и промт. -->


===== FILE: ui-rune/src/supporters.rs (247 lines, 10064 bytes) =====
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
===== END FILE: ui-rune/src/supporters.rs =====


===== FILE: ui-rune/src/fx.rs (2652 lines, 114239 bytes) =====
//! Полноэкранный эффект дорогого дропа: data-driven слои из `effects/*.json`.
//!
//! Формат и формулы совпадают с офлайн-студией `tools/fx-studio/` (renderer.js):
//! один и тот же детерминированный RNG (`hash32`/`rnd`), одинаковые параметры слоёв
//! (`rings`, `cards`, `coins`, `sparks`, `fireworks`, `meteors`, `lightning`,
//! `confetti`, `stars`, `fountain`, `loot`, `vortex`, `flash`). Встроенные эффекты зашиты в exe (`include_str!`),
//! внешние `effects/*.json` рядом с exe / в `data_dir` / `effects` их дополняют или
//! заменяют по `id`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rune::tok::{Family, TextStyle};
use rune::{Color, Cx, El, Pixels, col, el, row, text};
use serde_json::{Map, Value as Json};

pub const EXPENSIVE: i64 = 100_000;
pub const DURATION_MS: u64 = 2_200;

/// Свободный круг в центре для падающих карт/монет (чтобы не закрывать персонажа).
const SAFE_RADIUS: f32 = 300.0;

static SCREEN: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((1920.0, 1080.0));

pub fn set_screen(width: u32, height: u32) {
    if let Ok(mut guard) = SCREEN.lock() {
        *guard = (width.max(1) as f32, height.max(1) as f32);
    }
}

fn screen() -> (f32, f32) {
    SCREEN.lock().map(|guard| *guard).unwrap_or((1920.0, 1080.0))
}

const GOLD: Rgb = Rgb { r: 0.949, g: 0.788, b: 0.329 };

/// Цвет в долях 0..1 (парсится из `#rrggbb` / `#rgb` в JSON).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

// =====================================================================================
// Каталог эффектов
// =====================================================================================

#[derive(Clone, Debug)]
pub struct Effect {
    pub id: String,
    pub name: String,
    pub duration_ms: u64,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub kind: LayerKind,
    pub delay_ms: u64,
    pub seed: u32,
}

#[derive(Clone, Debug)]
pub enum LayerKind {
    Rings {
        count: usize,
        start_radius: f32,
        end_radius: f32,
        width: f32,
        color: Rgb,
        alpha: f32,
        glow: f32,
        stagger: f32,
    },
    Cards {
        count: usize,
        speed_min: f32,
        speed_max: f32,
        size: f32,
        alpha: f32,
        fade: f32,
        safe_radius: f32,
        sway_px: f32,
        sway_cycles: f32,
        tilt_deg: f32,
    },
    Coins {
        count: usize,
        speed_min: f32,
        speed_max: f32,
        size_min: f32,
        size_max: f32,
        alpha: f32,
        fade: f32,
        safe_radius: f32,
        spin_cycles: f32,
        sway_px: f32,
        sway_cycles: f32,
        tilt_deg: f32,
    },
    Sparks {
        count: usize,
        origin_x: f32,
        origin_y: f32,
        start_radius: f32,
        angle_min: f32,
        angle_max: f32,
        speed_min: f32,
        speed_max: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
        trail_length: f32,
        color: Rgb,
        alpha: f32,
        life_ms: f32,
        spawn_ms: f32,
    },
    Fireworks {
        bursts: usize,
        particles: usize,
        burst_delay_ms: f32,
        colors: Vec<Rgb>,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
        speed_min: f32,
        speed_max: f32,
        inner_ratio: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
        trail_length: f32,
        flash_size: f32,
        alpha: f32,
        life_ms: f32,
    },
    Meteors {
        count: usize,
        side_spawn: bool,
        /// Летят из левого верхнего угла в правый нижний (диагональ экрана).
        diagonal: bool,
        angle_deg: f32,
        speed_min: f32,
        speed_max: f32,
        length: f32,
        thickness: f32,
        color: Rgb,
        alpha: f32,
        spawn_ms: f32,
        life_ms: f32,
    },
    Lightning {
        bolts: usize,
        waves: usize,
        interval_ms: f32,
        spawn_ms: f32,
        life_ms: f32,
        x_min: f32,
        x_max: f32,
        y_top: f32,
        y_bottom: f32,
        segments: usize,
        jitter: f32,
        branches: usize,
        thickness: f32,
        color: Rgb,
        alpha: f32,
    },
    Confetti {
        count: usize,
        colors: Vec<Rgb>,
        size_min: f32,
        size_max: f32,
        speed_min: f32,
        speed_max: f32,
        sway_px: f32,
        sway_cycles: f32,
        spin_cycles: f32,
        alpha: f32,
        fade: f32,
        ratio: f32,
        safe_radius: f32,
    },
    Stars {
        count: usize,
        colors: Vec<Rgb>,
        size_min: f32,
        size_max: f32,
        spawn_ms: f32,
        life_ms: f32,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
        center_radius: f32,
        five_point_ratio: f32,
        alpha: f32,
    },
    Fountain {
        count: usize,
        start_radius: f32,
        angle_min: f32,
        angle_max: f32,
        speed_min: f32,
        speed_max: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
        spin_speed: f32,
        glow: f32,
        alpha: f32,
        spawn_ms: f32,
        life_ms: f32,
    },
    Loot {
        count: usize,
        speed_min: f32,
        speed_max: f32,
        size_min: f32,
        size_max: f32,
        sway_px: f32,
        sway_cycles: f32,
        tilt_deg: f32,
        alpha: f32,
        fade: f32,
        safe_radius: f32,
    },
    Vortex {
        count: usize,
        radius_start: f32,
        radius_end: f32,
        turns: f32,
        wobble_px: f32,
        size_min: f32,
        size_max: f32,
        spin_cycles: f32,
        clockwise: bool,
        alpha: f32,
        fade: f32,
    },
    Flash {
        color: Rgb,
        alpha: f32,
        fade_p: f32,
    },
}

const EMBEDDED: &[(&str, &str)] = &[
    ("rings", include_str!("../../effects/rings.json")),
    ("cards", include_str!("../../effects/cards.json")),
    ("coins", include_str!("../../effects/coins.json")),
    ("sparks", include_str!("../../effects/sparks.json")),
    ("fireworks", include_str!("../../effects/fireworks.json")),
    ("meteors", include_str!("../../effects/meteors.json")),
    ("lightning", include_str!("../../effects/lightning.json")),
    ("confetti", include_str!("../../effects/confetti.json")),
    ("stars", include_str!("../../effects/stars.json")),
    ("coin_fountain", include_str!("../../effects/coin_fountain.json")),
    ("loot_rain", include_str!("../../effects/loot_rain.json")),
    ("card_vortex", include_str!("../../effects/card_vortex.json")),
    ("flash", include_str!("../../effects/flash.json")),
];

struct Catalog {
    effects: Vec<Effect>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();
/// Явный каталог данных (`--data-dir`): его `effects/` тоже сканируется.
static DATA_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

pub fn set_data_dir(path: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(path.to_path_buf());
    }
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(load_catalog)
}

fn sanitize_id(v: &str) -> String {
    let mut out = String::new();
    let mut last_us = false;
    for ch in v.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
            last_us = false;
        } else if !last_us {
            out.push('_');
            last_us = true;
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() { "custom".to_string() } else { out }
}

fn effects_dirs() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(dir) = guard.as_ref() {
            candidates.push(dir.join("effects"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("effects"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("effects"));
        candidates.push(cwd.join("..").join("effects"));
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in candidates {
        if !dir.is_dir() {
            continue;
        }
        let canon = std::fs::canonicalize(&dir).unwrap_or(dir);
        if !out.contains(&canon) {
            out.push(canon);
        }
    }
    out
}

fn upsert_effect(list: &mut Vec<Effect>, eff: Effect) {
    if let Some(slot) = list.iter_mut().find(|e| e.id == eff.id) {
        *slot = eff;
    } else {
        list.push(eff);
    }
}

fn load_catalog() -> Catalog {
    let mut effects: Vec<Effect> = Vec::new();
    for (id, text) in EMBEDDED {
        if let Ok(raw) = serde_json::from_str::<Json>(text) {
            if let Some(eff) = parse_effect(&raw, id, id) {
                upsert_effect(&mut effects, eff);
            }
        }
    }
    for dir in effects_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
            })
            .collect();
        files.sort();
        for path in files {
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(err) => {
                    crate::engine::log_warn(
                        "effects",
                        &format!("не удалось прочитать {}: {err}", path.display()),
                    );
                    continue;
                }
            };
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            let raw = match serde_json::from_slice::<Json>(bytes) {
                Ok(raw) => raw,
                Err(err) => {
                    crate::engine::log_warn(
                        "effects",
                        &format!("битый JSON эффекта {}: {err}", path.display()),
                    );
                    continue;
                }
            };
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("custom");
            match parse_effect(&raw, stem, stem) {
                Some(eff) => upsert_effect(&mut effects, eff),
                None => crate::engine::log_warn(
                    "effects",
                    &format!("не удалось разобрать эффект {}", path.display()),
                ),
            }
        }
    }
    Catalog { effects }
}

/// Список эффектов для настроек: (id, название).
pub fn catalog_info() -> Vec<(String, String)> {
    catalog()
        .effects
        .iter()
        .map(|e| (e.id.clone(), e.name.clone()))
        .collect()
}

fn canonical_alias(id: &str) -> &str {
    match id {
        // легаси-значение старой панели
        "cards2" => "rings",
        other => other,
    }
}

/// Разбирает строку `kind` (id через запятую; `none`/пусто — ничего).
/// Легаси-алиасы канонизируются, дубликаты убираются.
pub fn split_ids(kind: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in kind.split(',') {
        let id = raw.trim().to_ascii_lowercase();
        if id.is_empty() || id == "none" {
            continue;
        }
        let id = canonical_alias(&id).to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Собирает строку `kind` из списка id (`none`, если пусто).
pub fn join_ids(ids: &[String]) -> String {
    let mut clean: Vec<String> = Vec::new();
    for id in ids {
        let id = id.trim().to_ascii_lowercase();
        if !id.is_empty() && id != "none" && !clean.contains(&id) {
            clean.push(id);
        }
    }
    if clean.is_empty() {
        "none".to_string()
    } else {
        clean.join(",")
    }
}

pub fn has_id(kind: &str, id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    split_ids(kind).iter().any(|x| x == &id)
}

/// Переключает галочку эффекта `id` в строке `kind`.
pub fn toggle_id(kind: &str, id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    let mut ids = split_ids(kind);
    if let Some(pos) = ids.iter().position(|x| x == &id) {
        ids.remove(pos);
    } else {
        ids.push(id);
    }
    join_ids(&ids)
}

/// Подпись для UI: «карты + монеты» (или «нет»).
pub fn label_for_ids(kind: &str) -> String {
    let ids = split_ids(kind);
    if ids.is_empty() {
        return "нет".to_string();
    }
    let cat = catalog();
    let mut names: Vec<String> = Vec::new();
    for id in ids {
        if let Some(eff) = cat.effects.iter().find(|e| e.id == id) {
            names.push(eff.name.to_lowercase());
        }
    }
    if names.is_empty() {
        "нет".to_string()
    } else {
        names.join(" + ")
    }
}

/// Резолвит `kind` в список эффектов каталога. Неизвестные id пропускаются;
/// если не разрешилось ничего — прежний fallback «кольца».
pub fn resolve_kind(kind: &str) -> Vec<Effect> {
    let ids = split_ids(kind);
    if ids.is_empty() {
        return Vec::new();
    }
    let cat = catalog();
    let mut out: Vec<Effect> = Vec::new();
    for id in ids {
        if let Some(eff) = cat.effects.iter().find(|e| e.id == id) {
            if !out.iter().any(|e| e.id == eff.id) {
                out.push(eff.clone());
            }
        }
    }
    if out.is_empty() {
        if let Some(rings) = cat.effects.iter().find(|e| e.id == "rings") {
            out.push(rings.clone());
        }
    }
    out
}

// ---- парсинг JSON ----------------------------------------------------------------

fn fnum(o: &Map<String, Json>, key: &str, def: f32) -> f32 {
    match o.get(key) {
        Some(Json::Number(n)) => n.as_f64().map(|f| f as f32).unwrap_or(def),
        Some(Json::String(s)) => s.trim().replace(',', ".").parse::<f32>().unwrap_or(def),
        _ => def,
    }
}

fn fclamp(o: &Map<String, Json>, key: &str, def: f32, min: f32, max: f32) -> f32 {
    let v = fnum(o, key, def);
    if v.is_finite() { v.clamp(min, max) } else { def }
}

fn iclamp(o: &Map<String, Json>, key: &str, def: usize, min: usize, max: usize) -> usize {
    let v = fclamp(o, key, def as f32, min as f32, max as f32).round();
    (v as usize).clamp(min, max)
}

fn parse_hex_str(raw: &str) -> Option<Rgb> {
    let s = raw.trim().trim_start_matches('#');
    let full = if s.len() == 3 {
        let mut out = String::with_capacity(6);
        for ch in s.chars() {
            out.push(ch);
            out.push(ch);
        }
        out
    } else if s.len() == 6 {
        s.to_string()
    } else {
        return None;
    };
    if !full.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&full[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&full[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&full[4..6], 16).ok()? as f32 / 255.0;
    Some(Rgb { r, g, b })
}

fn color_of(o: &Map<String, Json>, key: &str, def: Rgb) -> Rgb {
    o.get(key)
        .and_then(Json::as_str)
        .and_then(parse_hex_str)
        .unwrap_or(def)
}

fn palette_of(o: &Map<String, Json>, key: &str, def: &[Rgb]) -> Vec<Rgb> {
    let mut out: Vec<Rgb> = Vec::new();
    match o.get(key) {
        Some(Json::Array(arr)) => {
            for item in arr {
                if let Some(c) = item.as_str().and_then(parse_hex_str) {
                    out.push(c);
                }
            }
        }
        Some(Json::String(s)) => {
            for part in s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                if let Some(c) = parse_hex_str(part) {
                    out.push(c);
                }
            }
        }
        _ => {}
    }
    if out.is_empty() {
        def.to_vec()
    } else {
        out
    }
}

fn bool_of(o: &Map<String, Json>, key: &str, def: bool) -> bool {
    match o.get(key) {
        Some(Json::Bool(b)) => *b,
        _ => def,
    }
}

fn parse_layer(v: &Json) -> Option<Layer> {
    let o = v.as_object()?;
    let ty = o.get("type")?.as_str()?;
    let delay_ms = fclamp(o, "delay_ms", 0.0, 0.0, 5000.0).round() as u64;
    let seed = fclamp(o, "seed", 0.0, 0.0, 4_294_967_295.0).round() as u32;
    let kind = match ty {
        "rings" => LayerKind::Rings {
            count: iclamp(o, "count", 3, 1, 12),
            start_radius: fclamp(o, "start_radius", 90.0, 0.0, 900.0),
            end_radius: fclamp(o, "end_radius", 700.0, 10.0, 2200.0),
            width: fclamp(o, "width", 2.5, 1.0, 20.0),
            color: color_of(o, "color", GOLD),
            alpha: fclamp(o, "alpha", 0.5, 0.05, 1.0),
            glow: fclamp(o, "glow", 0.4, 0.0, 1.0),
            stagger: fclamp(o, "stagger", 0.08, 0.0, 0.5),
        },
        "cards" => LayerKind::Cards {
            count: iclamp(o, "count", 16, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.75, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.4, 0.1, 4.0),
            size: fclamp(o, "size", 64.0, 16.0, 200.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.55, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", SAFE_RADIUS, 0.0, 800.0),
            sway_px: fclamp(o, "sway_px", 18.0, 0.0, 120.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.2, 0.0, 5.0),
            tilt_deg: fclamp(o, "tilt_deg", 7.0, 0.0, 45.0),
        },
        "coins" => LayerKind::Coins {
            count: iclamp(o, "count", 20, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.7, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.4, 0.1, 4.0),
            size_min: fclamp(o, "size_min", 20.0, 4.0, 120.0),
            size_max: fclamp(o, "size_max", 32.0, 4.0, 120.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.5, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", SAFE_RADIUS, 0.0, 800.0),
            spin_cycles: fclamp(o, "spin_cycles", 1.6, 0.0, 6.0),
            sway_px: fclamp(o, "sway_px", 14.0, 0.0, 120.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.1, 0.0, 5.0),
            tilt_deg: fclamp(o, "tilt_deg", 8.0, 0.0, 45.0),
        },
        "sparks" => LayerKind::Sparks {
            count: iclamp(o, "count", 56, 1, 400),
            origin_x: fclamp(o, "origin_x", 0.5, 0.0, 1.0),
            origin_y: fclamp(o, "origin_y", 0.5, 0.0, 1.0),
            start_radius: fclamp(o, "start_radius", 140.0, 0.0, 900.0),
            angle_min: fclamp(o, "angle_min", 0.0, -360.0, 360.0),
            angle_max: fclamp(o, "angle_max", 360.0, -360.0, 720.0),
            speed_min: fclamp(o, "speed_min", 480.0, 0.0, 4000.0),
            speed_max: fclamp(o, "speed_max", 1080.0, 0.0, 4000.0),
            gravity: fclamp(o, "gravity", 560.0, -3000.0, 4000.0),
            size_min: fclamp(o, "size_min", 4.0, 1.0, 40.0),
            size_max: fclamp(o, "size_max", 9.0, 1.0, 60.0),
            trail_length: fclamp(o, "trail_length", 72.0, 0.0, 300.0),
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.812, b: 0.4 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            life_ms: fclamp(o, "life_ms", 950.0, 50.0, 5000.0),
            spawn_ms: fclamp(o, "spawn_ms", 140.0, 0.0, 5000.0),
        },
        "fireworks" => LayerKind::Fireworks {
            bursts: iclamp(o, "bursts", 4, 1, 16),
            particles: iclamp(o, "particles", 24, 1, 160),
            burst_delay_ms: fclamp(o, "burst_delay_ms", 300.0, 20.0, 2000.0),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 1.0, g: 0.82, b: 0.4 },
                    Rgb { r: 1.0, g: 0.365, b: 0.365 },
                    Rgb { r: 0.357, g: 0.784, b: 0.961 },
                    Rgb { r: 0.388, g: 0.839, b: 0.545 },
                    Rgb { r: 0.78, g: 0.573, b: 1.0 },
                ],
            ),
            x_min: fclamp(o, "x_min", 0.18, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.82, 0.0, 1.0),
            y_min: fclamp(o, "y_min", 0.14, 0.0, 1.0),
            y_max: fclamp(o, "y_max", 0.46, 0.0, 1.0),
            speed_min: fclamp(o, "speed_min", 260.0, 0.0, 2000.0),
            speed_max: fclamp(o, "speed_max", 700.0, 0.0, 2000.0),
            inner_ratio: fclamp(o, "inner_ratio", 0.55, 0.2, 1.0),
            gravity: fclamp(o, "gravity", 320.0, -1000.0, 3000.0),
            size_min: fclamp(o, "size_min", 4.0, 1.0, 40.0),
            size_max: fclamp(o, "size_max", 9.0, 1.0, 60.0),
            trail_length: fclamp(o, "trail_length", 42.0, 0.0, 200.0),
            flash_size: fclamp(o, "flash_size", 200.0, 20.0, 600.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            life_ms: fclamp(o, "life_ms", 1300.0, 100.0, 5000.0),
        },
        "meteors" => LayerKind::Meteors {
            count: iclamp(o, "count", 10, 1, 100),
            side_spawn: bool_of(o, "side_spawn", true),
            diagonal: bool_of(o, "diagonal", false),
            angle_deg: fclamp(o, "angle_deg", 32.0, -80.0, 80.0),
            speed_min: fclamp(o, "speed_min", 950.0, 50.0, 5000.0),
            speed_max: fclamp(o, "speed_max", 1500.0, 50.0, 5000.0),
            length: fclamp(o, "length", 240.0, 0.0, 800.0),
            thickness: fclamp(o, "thickness", 8.0, 1.0, 40.0),
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.851, b: 0.627 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            spawn_ms: fclamp(o, "spawn_ms", 700.0, 0.0, 5000.0),
            life_ms: fclamp(o, "life_ms", 1400.0, 100.0, 5000.0),
        },
        "lightning" => LayerKind::Lightning {
            bolts: iclamp(o, "bolts", 2, 1, 8),
            waves: iclamp(o, "waves", 2, 1, 8),
            interval_ms: fclamp(o, "interval_ms", 500.0, 50.0, 2000.0),
            spawn_ms: fclamp(o, "spawn_ms", 250.0, 0.0, 1000.0),
            life_ms: fclamp(o, "life_ms", 280.0, 40.0, 1500.0),
            x_min: fclamp(o, "x_min", 0.12, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.88, 0.0, 1.0),
            y_top: fclamp(o, "y_top", 0.02, 0.0, 1.0),
            y_bottom: fclamp(o, "y_bottom", 0.66, 0.0, 1.0),
            segments: iclamp(o, "segments", 12, 3, 40),
            jitter: fclamp(o, "jitter", 90.0, 0.0, 400.0),
            branches: iclamp(o, "branches", 2, 0, 4),
            thickness: fclamp(o, "thickness", 5.0, 1.0, 30.0),
            color: color_of(o, "color", Rgb { r: 0.749, g: 0.902, b: 1.0 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
        },
        "confetti" => LayerKind::Confetti {
            count: iclamp(o, "count", 60, 1, 400),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 0.949, g: 0.788, b: 0.329 },
                    Rgb { r: 0.910, g: 0.365, b: 0.290 },
                    Rgb { r: 0.357, g: 0.784, b: 0.961 },
                    Rgb { r: 0.388, g: 0.839, b: 0.545 },
                    Rgb { r: 0.725, g: 0.549, b: 1.0 },
                    Rgb { r: 1.0, g: 0.953, b: 0.839 },
                ],
            ),
            size_min: fclamp(o, "size_min", 10.0, 2.0, 60.0),
            size_max: fclamp(o, "size_max", 22.0, 2.0, 80.0),
            speed_min: fclamp(o, "speed_min", 0.55, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.05, 0.1, 4.0),
            sway_px: fclamp(o, "sway_px", 52.0, 0.0, 300.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.8, 0.0, 10.0),
            spin_cycles: fclamp(o, "spin_cycles", 2.4, 0.0, 8.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.45, 0.0, 1.0),
            ratio: fclamp(o, "ratio", 0.6, 0.1, 3.0),
            safe_radius: fclamp(o, "safe_radius", 250.0, 0.0, 800.0),
        },
        "stars" => LayerKind::Stars {
            count: iclamp(o, "count", 32, 1, 300),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 1.0, g: 0.965, b: 0.863 },
                    Rgb { r: 1.0, g: 0.878, b: 0.541 },
                    Rgb { r: 1.0, g: 0.82, b: 0.4 },
                    Rgb { r: 0.749, g: 0.902, b: 1.0 },
                    Rgb { r: 0.851, g: 0.769, b: 1.0 },
                ],
            ),
            size_min: fclamp(o, "size_min", 12.0, 2.0, 80.0),
            size_max: fclamp(o, "size_max", 28.0, 2.0, 120.0),
            spawn_ms: fclamp(o, "spawn_ms", 900.0, 0.0, 5000.0),
            life_ms: fclamp(o, "life_ms", 850.0, 50.0, 5000.0),
            x_min: fclamp(o, "x_min", 0.05, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.95, 0.0, 1.0),
            y_min: fclamp(o, "y_min", 0.08, 0.0, 1.0),
            y_max: fclamp(o, "y_max", 0.86, 0.0, 1.0),
            center_radius: fclamp(o, "center_radius", 230.0, 0.0, 800.0),
            five_point_ratio: fclamp(o, "five_point_ratio", 0.35, 0.0, 1.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
        },
        "fountain" => LayerKind::Fountain {
            count: iclamp(o, "count", 34, 1, 200),
            start_radius: fclamp(o, "start_radius", 90.0, 0.0, 600.0),
            angle_min: fclamp(o, "angle_min", 195.0, -360.0, 360.0),
            angle_max: fclamp(o, "angle_max", 345.0, -360.0, 720.0),
            speed_min: fclamp(o, "speed_min", 620.0, 0.0, 3000.0),
            speed_max: fclamp(o, "speed_max", 1150.0, 0.0, 3000.0),
            gravity: fclamp(o, "gravity", 1400.0, -3000.0, 4000.0),
            size_min: fclamp(o, "size_min", 30.0, 8.0, 160.0),
            size_max: fclamp(o, "size_max", 54.0, 8.0, 160.0),
            spin_speed: fclamp(o, "spin_speed", 5.0, 0.0, 20.0),
            glow: fclamp(o, "glow", 0.55, 0.0, 1.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            spawn_ms: fclamp(o, "spawn_ms", 220.0, 0.0, 3000.0),
            life_ms: fclamp(o, "life_ms", 1200.0, 100.0, 5000.0),
        },
        "loot" => LayerKind::Loot {
            count: iclamp(o, "count", 26, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.5, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 0.95, 0.1, 4.0),
            size_min: fclamp(o, "size_min", 42.0, 16.0, 160.0),
            size_max: fclamp(o, "size_max", 68.0, 16.0, 160.0),
            sway_px: fclamp(o, "sway_px", 24.0, 0.0, 120.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.1, 0.0, 5.0),
            tilt_deg: fclamp(o, "tilt_deg", 14.0, 0.0, 45.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.5, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", 260.0, 0.0, 800.0),
        },
        "vortex" => LayerKind::Vortex {
            count: iclamp(o, "count", 18, 1, 120),
            radius_start: fclamp(o, "radius_start", 150.0, 0.0, 900.0),
            radius_end: fclamp(o, "radius_end", 430.0, 10.0, 1600.0),
            turns: fclamp(o, "turns", 1.35, 0.0, 6.0),
            wobble_px: fclamp(o, "wobble_px", 24.0, 0.0, 200.0),
            size_min: fclamp(o, "size_min", 44.0, 16.0, 200.0),
            size_max: fclamp(o, "size_max", 64.0, 16.0, 200.0),
            spin_cycles: fclamp(o, "spin_cycles", 0.9, 0.0, 6.0),
            clockwise: bool_of(o, "clockwise", true),
            alpha: fclamp(o, "alpha", 0.92, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.25, 0.0, 1.0),
        },
        "flash" => LayerKind::Flash {
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.949, b: 0.8 }),
            alpha: fclamp(o, "alpha", 0.28, 0.02, 1.0),
            fade_p: fclamp(o, "fade_p", 0.4, 0.05, 1.0),
        },
        _ => return None,
    };
    Some(Layer { kind, delay_ms, seed })
}

fn parse_effect(raw: &Json, fallback_id: &str, fallback_name: &str) -> Option<Effect> {
    let o = raw.as_object()?;
    let id_raw = o.get("id").and_then(Json::as_str).unwrap_or(fallback_id);
    let id = sanitize_id(id_raw);
    let name = o
        .get("name")
        .and_then(Json::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_string());
    let duration_ms = fclamp(o, "duration_ms", 2200.0, 300.0, 10000.0).round() as u64;
    let layers: Vec<Layer> = o
        .get("layers")
        .and_then(Json::as_array)
        .map(|arr| arr.iter().filter_map(parse_layer).collect())
        .unwrap_or_default();
    Some(Effect { id, name, duration_ms, layers })
}

// =====================================================================================
// Детерминированный RNG и математика (совпадает с renderer.js)
// =====================================================================================

fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

fn rnd(seed: u32, n: u32) -> f32 {
    (hash32(seed.wrapping_add(n.wrapping_mul(0x9e3779b9))) >> 8) as f32 / 16_777_216.0
}

fn layer_seed(base: u32, effect_index: usize, layer_index: usize, layer_seed_value: u32) -> u32 {
    let mix = ((effect_index as u32)
        .wrapping_mul(131)
        .wrapping_add((layer_index as u32).wrapping_mul(17))
        .wrapping_add(1))
    .wrapping_mul(0x85ebca6b);
    hash32(base ^ mix ^ layer_seed_value)
}

fn effect_seed(base: u32, effect_index: usize) -> u32 {
    base ^ (effect_index as u32).wrapping_mul(0x9e3779b1)
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

fn rgba(c: Rgb, a: f32) -> Color {
    Color { r: c.r, g: c.g, b: c.b, a: a.clamp(0.0, 1.0) }
}

fn share_count(count: usize, share: f32, min: usize) -> usize {
    ((count as f32 * share).round() as usize).max(min)
}

fn lighten(c: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb { r: c.r + (1.0 - c.r) * t, g: c.g + (1.0 - c.g) * t, b: c.b + (1.0 - c.b) * t }
}

fn palette_color(palette: &[Rgb], r: f32) -> Rgb {
    if palette.is_empty() {
        return GOLD;
    }
    let idx = ((r * palette.len() as f32).floor() as isize).rem_euclid(palette.len() as isize) as usize;
    palette[idx]
}

// ---- процедурные спрайты (белые маски, цвет через pixels_tint) --------------------

fn make_pixels(w: usize, h: usize, f: impl Fn(f32, f32) -> f32) -> Pixels {
    let mut data = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let a = f(u, v).clamp(0.0, 1.0);
            data[(y * w + x) * 4 + 3] = (a * 255.0).round() as u8;
        }
    }
    Pixels::from_rgba(w as u32, h as u32, data)
}

static SPR_GLOW: OnceLock<Pixels> = OnceLock::new();
fn spr_glow() -> &'static Pixels {
    SPR_GLOW.get_or_init(|| {
        make_pixels(48, 48, |u, v| {
            let x = u * 2.0 - 1.0;
            let y = v * 2.0 - 1.0;
            let r = (x * x + y * y).sqrt();
            (1.0 - r).max(0.0).powf(2.2)
        })
    })
}

static SPR_STAR4: OnceLock<Pixels> = OnceLock::new();
fn spr_star4() -> &'static Pixels {
    SPR_STAR4.get_or_init(|| {
        make_pixels(64, 64, |u, v| {
            let x = u * 2.0 - 1.0;
            let y = v * 2.0 - 1.0;
            let r2 = x * x + y * y;
            let core = (-r2 / 0.02).exp();
            let rx = (1.0 - x.abs()).max(0.0).powf(2.0) * (1.0 - y.abs() * 12.0).max(0.0).powf(1.3);
            let ry = (1.0 - y.abs()).max(0.0).powf(2.0) * (1.0 - x.abs() * 12.0).max(0.0).powf(1.3);
            core * 0.95 + 0.9 * rx.max(ry)
        })
    })
}

fn star5_poly() -> [(f32, f32); 10] {
    let mut p = [(0.0f32, 0.0f32); 10];
    for (i, slot) in p.iter_mut().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { 0.82 } else { 0.82 * 0.42 };
        *slot = (a.cos() * r, a.sin() * r);
    }
    p
}

fn point_in_star5(px: f32, py: f32, poly: &[(f32, f32); 10]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

static SPR_STAR5: OnceLock<Pixels> = OnceLock::new();
fn spr_star5() -> &'static Pixels {
    SPR_STAR5.get_or_init(|| {
        let poly = star5_poly();
        make_pixels(64, 64, |u, v| {
            let mut cov = 0.0f32;
            for sy in 0..3 {
                for sx in 0..3 {
                    let x = (((u * 64.0 - 0.5) + (sx as f32 + 0.5) / 3.0) / 64.0) * 2.0 - 1.0;
                    let y = (((v * 64.0 - 0.5) + (sy as f32 + 0.5) / 3.0) / 64.0) * 2.0 - 1.0;
                    if point_in_star5(x, y, &poly) {
                        cov += 1.0 / 9.0;
                    }
                }
            }
            let x = u * 2.0 - 1.0;
            let y = v * 2.0 - 1.0;
            let r = (x * x + y * y).sqrt();
            let halo = (1.0 - r).max(0.0).powf(2.2) * 0.36;
            (cov + halo).min(1.0)
        })
    })
}

static SPR_PAPER: OnceLock<Pixels> = OnceLock::new();
fn spr_paper() -> &'static Pixels {
    SPR_PAPER.get_or_init(|| {
        make_pixels(32, 24, |u, v| {
            let px = u * 32.0;
            let py = v * 24.0;
            let (cx, cy, rr) = (16.0f32, 12.0f32, 4.0f32);
            let qx = (px - cx).abs() - (cx - rr);
            let qy = (py - cy).abs() - (cy - rr);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rr;
            (0.5 - d).clamp(0.0, 1.0)
        })
    })
}

static SPR_TAIL: OnceLock<Pixels> = OnceLock::new();
fn spr_tail() -> &'static Pixels {
    SPR_TAIL.get_or_init(|| {
        make_pixels(128, 24, |u, v| {
            let vy = v * 2.0 - 1.0;
            let half = 0.16 + 0.84 * u;
            let q = (vy.abs() / half).min(1.0);
            u.powf(2.0) * (1.0 - q).powf(1.5)
        })
    })
}

fn sprite(key: String, x: f32, y: f32, w: f32, h: f32, tex: &'static Pixels, c: Rgb, alpha: f32) -> El {
    el().key(key)
        .absolute(x, y)
        .w(w.max(0.5))
        .h(h.max(0.5))
        .pixels(tex)
        .pixels_tint(rgba(c, alpha))
}

fn glow_el(key: String, x: f32, y: f32, r: f32, c: Rgb, alpha: f32) -> El {
    sprite(key, x - r, y - r, r * 2.0, r * 2.0, spr_glow(), c, alpha)
}

fn push_ring(out: &mut Vec<El>, key: String, diameter: f32, width: f32, c: Rgb, alpha: f32, glow: f32) {
    // Все окружности кольца — в одном контейнере-наложении (`el()` + absolute(0,0)),
    // иначе `col()` складывал бы их вертикальной стопкой (баг «колец по вертикали»).
    let ring = |k: &str, w: f32, col_rgb: Rgb, a: f32| {
        el().key(k.to_string())
            .absolute(0.0, 0.0)
            .w(diameter)
            .h(diameter)
            .radius(diameter / 2.0)
            .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
            .border_sides([w; 4], rgba(col_rgb, a.clamp(0.0, 1.0)))
    };
    let mut stack = el().w(diameter).h(diameter);
    if glow > 0.0 {
        stack = stack.child(ring("glow", (width * 4.4).max(0.5), c, alpha * glow * 0.85));
    }
    stack = stack
        .child(ring("line", width, c, alpha))
        .child(ring("inner", (width * 0.38).max(0.7), lighten(c, 0.65), alpha * 0.75));
    out.push(
        col().key(key).absolute(0.0, 0.0).w_full().h_full().items_center().justify_center().child(stack),
    );
}

fn paper_el(key: String, cx: f32, cy: f32, w: f32, h: f32, angle: f32, sx: f32, c: Rgb, alpha: f32) -> El {
    let dw = (w * sx).max(1.0);
    el().key(key)
        .absolute(cx - dw / 2.0, cy - h / 2.0)
        .w(dw)
        .h(h.max(0.5))
        .pixels(spr_paper())
        .pixels_tint(rgba(c, alpha))
        .rotate(angle)
}

fn push_bolt_segment(out: &mut Vec<El>, key: String, x1: f32, y1: f32, x2: f32, y2: f32, thick: f32, c: Rgb, alpha: f32) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 || alpha <= 0.004 {
        return;
    }
    let angle = dy.atan2(dx);
    let mx = (x1 + x2) / 2.0;
    let my = (y1 + y2) / 2.0;
    let glow_h = thick * 3.8;
    out.push(
        el().key(format!("{key}-g"))
            .absolute(mx - len / 2.0, my - glow_h / 2.0)
            .w(len)
            .h(glow_h)
            .radius(glow_h / 2.0)
            .fill(rgba(c, alpha * 0.22))
            .rotate(angle),
    );
    out.push(
        el().key(format!("{key}-w"))
            .absolute(mx - len / 2.0, my - thick * 0.9)
            .w(len)
            .h(thick * 1.8)
            .radius(thick * 0.9)
            .fill(rgba(c, alpha * 0.65))
            .rotate(angle),
    );
    out.push(
        el().key(format!("{key}-c"))
            .absolute(mx - len / 2.0, my - thick / 2.0)
            .w(len)
            .h(thick.max(0.8))
            .radius(thick / 2.0)
            .fill(rgba(lighten(c, 0.78), alpha))
            .rotate(angle),
    );
}

fn sprite_star4(key: String, x: f32, y: f32, size: f32, c: Rgb, alpha: f32) -> El {
    sprite(key, x - size / 2.0, y - size / 2.0, size, size, spr_star4(), c, alpha)
}

fn sprite_star5(key: String, x: f32, y: f32, size: f32, c: Rgb, alpha: f32) -> El {
    sprite(key, x - size * 1.12 / 2.0, y - size * 1.12 / 2.0, size * 1.12, size * 1.12, spr_star5(), c, alpha)
}

// =====================================================================================
// Состояние эффекта
// =====================================================================================

/// Один активный burst (может включать несколько эффектов сразу).
#[derive(Clone)]
pub struct FxBurst {
    pub started: Instant,
    pub active_ms: u64,
    pub name: String,
    pub total: i64,
    pub seed: u64,
    pub intensity: f32,
    pub effects: Vec<Effect>,
    /// Категория предмета из движка (Карта/Трофей/Экипировка/…); None — неизвестна.
    pub category: Option<String>,
    /// Ники поддержавших для плашек «Спасибо, <ник>!» (до 3, если включено).
    pub thanks: Vec<String>,
}

impl FxBurst {
    pub(crate) fn progress(&self) -> Option<f32> {
        let elapsed = self.started.elapsed().as_secs_f32();
        let p = elapsed / (self.active_ms as f32 / 1000.0);
        if p >= 1.0 { None } else { Some(p.clamp(0.0, 1.0)) }
    }
}

/// Лимит одновременных burst'ов: при потоке дропов старые вытесняются, чтобы
/// не росло число элементов в кадре.
pub const MAX_BURSTS: usize = 4;

pub struct FxState {
    pub started: Option<Instant>,
    pub name: String,
    pub total: i64,
    pub frame: u64,
    pub screen: (f32, f32),
    /// Базовая длительность эффекта из настроек, мс.
    pub duration_ms: u64,
    /// Фактическая длительность текущего burst, мс.
    pub active_ms: u64,
    /// Глобальный порог показа эффекта.
    pub threshold: i64,
    /// Интенсивность (0.5..2.0).
    pub intensity: f32,
    /// Случайный сид текущего burst.
    pub seed: u64,
    /// Строка kind текущего burst (id через запятую).
    pub kind: String,
    /// Показывать ли плашку «Спасибо, <ник>!» при ценном дропе.
    pub thanks_enabled: bool,
    /// Масштаб карточки дропа (0.5..1.5, настройка «Масштаб уведомления, %»).
    pub card_scale: f32,
    /// Смещение карточки дропа от центра/верха, px.
    pub card_offset_x: f32,
    pub card_offset_y: f32,
    /// Активные вспышки.
    pub bursts: Vec<FxBurst>,
}

impl Default for FxState {
    fn default() -> Self {
        Self {
            started: None,
            name: String::new(),
            total: 0,
            frame: 0,
            screen: (1920.0, 1080.0),
            duration_ms: DURATION_MS,
            active_ms: DURATION_MS,
            threshold: 0,
            intensity: 1.0,
            seed: 0x9E3779B97F4A7C15,
            kind: String::new(),
            thanks_enabled: true,
            card_scale: 1.0,
            card_offset_x: 0.0,
            card_offset_y: 0.0,
            bursts: Vec::new(),
        }
    }
}

impl FxState {
    /// Применяет настройки из settings.json: порог, длительность, интенсивность.
    pub fn configure(&mut self, threshold: i64, duration_seconds: f32, intensity: f32) {
        self.threshold = threshold.max(0);
        self.duration_ms = ((duration_seconds.max(0.5)) * 1000.0).round() as u64;
        self.active_ms = self.duration_ms;
        self.intensity = intensity.clamp(0.5, 2.0);
    }

    /// Включает/выключает плашки «Спасибо, <ник>!» (настройка `supporters.thanks`).
    pub fn set_thanks_enabled(&mut self, enabled: bool) {
        self.thanks_enabled = enabled;
    }

    /// Масштаб (0.5..1.5) и смещение (px) карточки дропа (настройки `fx.card_scale`,
    /// `fx.card_offset_x`, `fx.card_offset_y`).
    pub fn set_card_transform(&mut self, scale: f32, offset_x: f32, offset_y: f32) {
        self.card_scale = if scale.is_finite() { scale.clamp(0.5, 1.5) } else { 1.0 };
        self.card_offset_x = if offset_x.is_finite() { offset_x.clamp(-2000.0, 2000.0) } else { 0.0 };
        self.card_offset_y = if offset_y.is_finite() { offset_y.clamp(-2000.0, 2000.0) } else { 0.0 };
    }

    /// Запускает эффект(ы) по строке `kind` (id через запятую); `false` — сумма ниже порога.
    /// Новый дроп добавляется к текущим, а не сбрасывает их.
    pub fn trigger(&mut self, name: &str, total: i64, kind: &str) -> bool {
        self.trigger_with_category(name, total, kind, None)
    }

    /// Как `trigger`, но с категорией предмета из движка (иконка типа в карточке дропа).
    pub fn trigger_with_category(&mut self, name: &str, total: i64, kind: &str, category: Option<&str>) -> bool {
        self.trigger_with_category_thanks(name, total, kind, category, &[])
    }

    /// Полный запуск: категория предмета + ники для плашек «Спасибо, <ник>!».
    pub fn trigger_with_category_thanks(
        &mut self,
        name: &str,
        total: i64,
        kind: &str,
        category: Option<&str>,
        thanks: &[String],
    ) -> bool {
        if total < self.threshold {
            return false;
        }
        let now = Instant::now();
        self.bursts
            .retain(|b| b.started.elapsed() < Duration::from_millis(b.active_ms));
        let effects = resolve_kind(kind);
        let effect_max = effects.iter().map(|e| e.duration_ms).max().unwrap_or(0);
        let thanks_vec: Vec<String> = thanks
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(3)
            .collect();
        // Окно оверлея не короче 2.6 с, пока показываются надписи «Спасибо, <ник>!».
        let thanks_min = if thanks_vec.is_empty() { 0 } else { THANKS_MS };
        let base = self.duration_ms.max(effect_max).max(thanks_min);
        let active_ms = if total >= EXPENSIVE { base + 2000 } else { base };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15)
            ^ (total as u64).wrapping_mul(0xBF58476D1CE4E5B9)
            ^ self.bursts.len() as u64;
        let kind = kind.to_ascii_lowercase();
        self.bursts.push(FxBurst {
            started: now,
            active_ms,
            name: name.to_string(),
            total,
            seed,
            intensity: self.intensity,
            effects,
            category: category
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            thanks: thanks_vec,
        });
        if self.bursts.len() > MAX_BURSTS {
            let drop_n = self.bursts.len() - MAX_BURSTS;
            self.bursts.drain(0..drop_n);
        }
        self.started = Some(now);
        self.name = name.to_string();
        self.total = total;
        self.kind = kind;
        self.frame = 0;
        self.seed = seed;
        self.active_ms = active_ms;
        true
    }

    /// Предпросмотр не зависит от пользовательского порога.
    pub fn trigger_preview(&mut self, name: &str, total: i64, kind: &str) -> u64 {
        let threshold = self.threshold;
        self.threshold = 0;
        let fired = self.trigger(name, total, kind);
        self.threshold = threshold;
        if fired { self.active_ms } else { 0 }
    }

    /// Очищает состояние после завершения эпизода анимации.
    pub fn clear(&mut self) {
        self.bursts.clear();
        self.started = None;
        self.frame = 0;
    }
}

// =====================================================================================
// Отрисовка (elements)
// =====================================================================================

/// Элементы одного эффекта на момент `elapsed_ms`.
/// `share` — доля частиц при нескольких одновременных дропах, `intensity` — настройка
/// «Интенсивность, %» (0.5..2.0), масштабирует количество частиц слоёв.
#[allow(clippy::too_many_arguments)]
fn effect_elements(
    eff: &Effect,
    elapsed_ms: u64,
    w: f32,
    h: f32,
    eff_seed: u32,
    share: f32,
    intensity: f32,
    prefix: &str,
    origin: Option<(f32, f32)>,
) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    let dur = eff.duration_ms.max(1);
    if elapsed_ms >= dur {
        return out;
    }
    let density = (share * intensity.clamp(0.5, 2.0)).max(0.05);
    for (li, layer) in eff.layers.iter().enumerate() {
        if layer.delay_ms >= dur {
            continue;
        }
        let delay = layer.delay_ms;
        if elapsed_ms < delay {
            continue;
        }
        let local = elapsed_ms - delay;
        let span = (dur - delay).max(1);
        let p = (local as f32 / span as f32).clamp(0.0, 1.0);
        let seed = layer_seed(eff_seed, 0, li, layer.seed);
        let lpref = format!("{prefix}l{li}");
        draw_layer_ms(&mut out, &layer.kind, local, p, w, h, seed, &lpref, density, origin);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_layer_ms(
    out: &mut Vec<El>,
    kind: &LayerKind,
    local_ms: u64,
    p: f32,
    w: f32,
    h: f32,
    seed: u32,
    prefix: &str,
    share: f32,
    origin: Option<(f32, f32)>,
) {
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    match kind {
        LayerKind::Rings { count, start_radius, end_radius, width, color, alpha, glow, stagger } => {
            for i in 0..*count {
                let off = i as f32 * *stagger;
                let denom = (1.0 - off).max(0.15);
                let t = ((p - off) / denom).clamp(0.0, 1.0);
                let radius = start_radius + (end_radius - start_radius) * ease_out_cubic(t);
                let a = alpha * (1.0 - t);
                if radius <= 0.5 || a <= 0.004 {
                    continue;
                }
                let diameter = (radius * 2.0).max(1.0);
                push_ring(out, format!("fx-{prefix}-ring-{i}"), diameter, *width, *color, a, *glow);
            }
        }
        LayerKind::Cards { count, speed_min, speed_max, size, alpha, fade, safe_radius, sway_px, sway_cycles, tilt_deg } => {
            let n = share_count(*count, share, 4);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let r6 = rnd(seed, iu * 6 + 6);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 26.0) + theta.sin() * sway_px;
                let y = -size * 2.5 + phase * (h + size * 5.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + size / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let a = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if a <= 0.004 {
                    continue;
                }
                let angle = (theta + 0.9 + r6 * 1.4).sin() * tilt_deg.to_radians();
                out.push(
                    el().key(format!("fx-{prefix}-card-{i}"))
                        .absolute(x, y)
                        .w(*size)
                        .h(*size)
                        .radius((size * 0.1).clamp(2.0, 10.0))
                        .pixels(crate::assets::card())
                        .opacity(a)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Coins { count, speed_min, speed_max, size_min, size_max, alpha, fade, safe_radius, spin_cycles, sway_px, sway_cycles, tilt_deg } => {
            let n = share_count(*count, share, 5);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let size = size_min + r3 * (size_max - size_min);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 20.0) + theta.sin() * sway_px;
                let y = -80.0 + phase * (h + 160.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + size / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let a = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if a <= 0.004 {
                    continue;
                }
                let spin = (p * spin_cycles + r6) * tau;
                let sx = 0.28 + 0.72 * spin.cos().abs();
                let angle = (theta + 0.4).sin() * tilt_deg.to_radians();
                let dw = (size * sx).max(1.0);
                let cx = x + size / 2.0;
                out.push(
                    el().key(format!("fx-{prefix}-coin-{i}"))
                        .absolute(cx - dw / 2.0, y)
                        .w(dw)
                        .h(size)
                        .pixels(crate::assets::gold())
                        .opacity(a)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Sparks { count, origin_x, origin_y, start_radius, angle_min, angle_max, speed_min, speed_max, gravity, size_min, size_max, trail_length, color, alpha, life_ms, spawn_ms } => {
            let n = share_count(*count, share, 1);
            let ox = origin_x * w;
            let oy = origin_y * h;
            let hot = lighten(*color, 0.55);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let ang = (angle_min + r2 * (angle_max - angle_min)).to_radians();
                let v = speed_min + r3 * (speed_max - speed_min);
                let dist = start_radius + v * sec;
                let x = ox + ang.cos() * dist;
                let y = oy + ang.sin() * dist + 0.5 * gravity * sec * sec;
                let vx = ang.cos() * v;
                let vy = ang.sin() * v + gravity * sec;
                let sp = (vx * vx + vy * vy).sqrt().max(1.0);
                let size = size_min + r4 * (size_max - size_min);
                let fade = (1.0 - dt / life_ms).clamp(0.0, 1.0);
                let twinkle = 0.78 + 0.22 * (dt * 0.05 + r5 * tau).sin();
                let a = (fade * alpha * twinkle).clamp(0.0, 1.0);
                if a <= 0.004 {
                    continue;
                }
                let trail = trail_length * (0.4 + 0.6 * fade);
                if trail > 1.0 {
                    for q in 1..=2 {
                        let f = (q as f32 / 2.0) * trail;
                        let ta = a * (0.44 - 0.17 * q as f32);
                        if ta > 0.004 {
                            let tr = size * (1.7 - 0.45 * q as f32);
                            out.push(glow_el(
                                format!("fx-{prefix}-spark-{i}-t{q}"),
                                x - vx / sp * f,
                                y - vy / sp * f,
                                tr,
                                *color,
                                ta,
                            ));
                        }
                    }
                }
                out.push(glow_el(format!("fx-{prefix}-spark-{i}"), x, y, size * 2.2, hot, a));
            }
        }
        LayerKind::Fireworks { bursts, particles, burst_delay_ms, colors, x_min, x_max, y_min, y_max, speed_min, speed_max, inner_ratio, gravity, size_min, size_max, trail_length, flash_size, alpha, life_ms } => {
            let per = share_count(*particles, share, 1);
            for b in 0..*bursts {
                let start = b as f32 * burst_delay_ms;
                let age = local_ms as f32 - start;
                if age < 0.0 || age >= *life_ms {
                    continue;
                }
                let bu = b as u32;
                let base = bu * 7919;
                let cx = (x_min + rnd(seed, base + 1) * (x_max - x_min)) * w;
                let cy = (y_min + rnd(seed, base + 2) * (y_max - y_min)) * h;
                let color = palette_color(colors, rnd(seed, base + 3));
                let hot = lighten(color, 0.35);
                let flash_p = (age / 220.0).clamp(0.0, 1.0);
                if flash_p < 1.0 {
                    let fa = (alpha * (1.0 - flash_p) * (1.0 - flash_p) * 0.85).clamp(0.0, 1.0);
                    if fa > 0.004 {
                        out.push(glow_el(
                            format!("fx-{prefix}-fw-flash-{b}"),
                            cx,
                            cy,
                            flash_size * (0.7 + 0.3 * (1.0 - flash_p)),
                            hot,
                            fa,
                        ));
                    }
                }
                let sec = age / 1000.0;
                let life_fade = (1.0 - age / life_ms).clamp(0.0, 1.0);
                for k in 0..per {
                    let ib = bu * 100_003 + (k as u32) * 5 + 11;
                    let r1 = rnd(seed, ib);
                    let r2 = rnd(seed, ib + 1);
                    let r3 = rnd(seed, ib + 2);
                    let r4 = rnd(seed, ib + 3);
                    let r5 = rnd(seed, ib + 4);
                    let ang = r1 * tau;
                    let mut v = speed_min + r2 * (speed_max - speed_min);
                    if k % 5 < 2 {
                        v *= inner_ratio;
                    }
                    let x = cx + ang.cos() * v * sec;
                    let y = cy + ang.sin() * v * sec + 0.5 * gravity * sec * sec;
                    let vx = ang.cos() * v;
                    let vy = ang.sin() * v + gravity * sec;
                    let sp = (vx * vx + vy * vy).sqrt().max(1.0);
                    let size = size_min + r3 * (size_max - size_min);
                    let twinkle = 0.62 + 0.38 * (age * 0.035 + r4 * tau).sin();
                    let a = (life_fade * alpha * twinkle).clamp(0.0, 1.0);
                    if a <= 0.004 {
                        continue;
                    }
                    let trail = trail_length * (0.4 + 0.6 * life_fade);
                    if trail > 1.0 {
                        let ta = (a * 0.45 * (0.7 + 0.3 * r5)).clamp(0.0, 1.0);
                        if ta > 0.004 {
                            out.push(glow_el(
                                format!("fx-{prefix}-fw-{b}-{k}-t"),
                                x - vx / sp * trail,
                                y - vy / sp * trail,
                                size * 1.5,
                                color,
                                ta,
                            ));
                        }
                    }
                    out.push(glow_el(format!("fx-{prefix}-fw-{b}-{k}"), x, y, size * 2.1, hot, a));
                }
            }
        }
        LayerKind::Meteors { count, side_spawn, diagonal, angle_deg, speed_min, speed_max, length, thickness, color, alpha, spawn_ms, life_ms } => {
            let n = share_count(*count, share, 1);
            let a = angle_deg.to_radians();
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let r7 = rnd(seed, iu * 7 + 7);
                let (dx, dy, x0, y0) = if *diagonal {
                    // Метеорный поток из левого верхнего угла в правый нижний:
                    // направление на правый нижний угол с лёгким разбросом.
                    // r2 общий с разбросом скорости (как в renderer.js) — паритет со студией.
                    let (ddx, ddy) = meteor_diagonal_dir(w, h, r2);
                    let x0 = -length * 0.35 + r3 * w * 0.24;
                    let y0 = -length * 0.35 + r4 * h * 0.16;
                    (ddx, ddy, x0, y0)
                } else {
                    let sign = if *side_spawn { if i % 2 == 0 { 1.0 } else { -1.0 } } else { 1.0 };
                    let ang = if *side_spawn { a * sign } else { a };
                    let (dx, dy) = (ang.sin(), ang.cos());
                    let x0 = if *side_spawn {
                        if sign > 0.0 { -0.08 + r3 * 0.44 } else { 0.64 + r3 * 0.44 }
                    } else {
                        -0.15 + r3 * 1.3
                    } * w;
                    let y0 = -30.0 - r4 * length * 0.5;
                    (dx, dy, x0, y0)
                };
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let v = speed_min + r2 * (speed_max - speed_min);
                let x = x0 + dx * v * sec;
                let y = y0 + dy * v * sec;
                if x < -length || x > w + length || y > h + length {
                    continue;
                }
                let life_fade = (1.0 - dt / life_ms).clamp(0.0, 1.0);
                let tail_len = length * (0.75 + 0.25 * r5);
                let head = thickness * (0.85 + 0.35 * r6);
                let al = (life_fade * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                if tail_len > 0.5 {
                    let mx = x - dx * tail_len / 2.0;
                    let my = y - dy * tail_len / 2.0;
                    let th = (head * 2.6).max(0.5);
                    out.push(
                        el().key(format!("fx-{prefix}-meteor-{i}-tail"))
                            .absolute(mx - tail_len / 2.0, my - th / 2.0)
                            .w(tail_len)
                            .h(th)
                            .pixels(spr_tail())
                            .pixels_tint(rgba(*color, (al * 0.92).clamp(0.0, 1.0)))
                            .rotate(dy.atan2(dx)),
                    );
                }
                let dust_a = (al * 0.55).clamp(0.0, 1.0);
                if dust_a > 0.004 {
                    let dl = tail_len * 0.42;
                    let px = x - dx * dl + (r7 - 0.5) * head * 1.5;
                    let py = y - dy * dl;
                    out.push(glow_el(format!("fx-{prefix}-meteor-{i}-dust"), px, py, head * 0.75, *color, dust_a));
                }
                let ga = (al * 0.9).clamp(0.0, 1.0);
                if ga > 0.004 {
                    out.push(glow_el(format!("fx-{prefix}-meteor-{i}-glow"), x, y, head * 3.3, *color, ga));
                }
                out.push(glow_el(format!("fx-{prefix}-meteor-{i}-core"), x, y, head * 1.25, lighten(*color, 0.78), al));
            }
        }
        LayerKind::Lightning { bolts, waves, interval_ms, spawn_ms, life_ms, x_min, x_max, y_top, y_bottom, segments, jitter, branches, thickness, color, alpha } => {
            let n = (*segments).max(3);
            for wi in 0..*waves {
                let wave_start = wi as f32 * interval_ms;
                for bi in 0..*bolts {
                    let idx = (wi as u32) * 1000 + (bi as u32) * 37;
                    let r1 = rnd(seed, idx + 1);
                    let r2 = rnd(seed, idx + 2);
                    let r3 = rnd(seed, idx + 3);
                    let start = wave_start + r1 * spawn_ms;
                    let dt = local_ms as f32 - start;
                    if dt < 0.0 || dt >= *life_ms {
                        continue;
                    }
                    let phase = dt / life_ms;
                    let flicker = if phase < 0.18 {
                        1.0
                    } else if phase < 0.36 {
                        0.35
                    } else if phase < 0.58 {
                        0.95
                    } else {
                        ((1.0 - phase) / 0.42).clamp(0.0, 1.0)
                    };
                    let al = (flicker * alpha).clamp(0.0, 1.0);
                    if al <= 0.004 {
                        continue;
                    }
                    let base_x = (x_min + r2 * (x_max - x_min)) * w;
                    let y0 = y_top * h;
                    let y1 = y_bottom * h;
                    let slant = (r3 - 0.5) * w * 0.07;
                    let mut verts: Vec<(f32, f32)> = Vec::with_capacity(n + 1);
                    for k in 0..=n {
                        let fr = k as f32 / n as f32;
                        let env = (pi * fr).sin().max(0.0).powf(0.7);
                        let jx = (rnd(seed, idx * 53 + (k as u32) * 3 + 5) - 0.5) * 2.0 * jitter * env;
                        let jy = (rnd(seed, idx * 53 + (k as u32) * 3 + 6) - 0.5) * jitter * 0.3 * env;
                        verts.push((base_x + slant * fr + jx, y0 + (y1 - y0) * fr + jy));
                    }
                    for k in 0..n {
                        let (ax, ay) = verts[k];
                        let (bx, by) = verts[k + 1];
                        push_bolt_segment(out, format!("fx-{prefix}-bolt-{wi}-{bi}-{k}"), ax, ay, bx, by, *thickness, *color, al);
                    }
                    let brs = *branches;
                    for br in 0..brs {
                        let bru = br as u32;
                        let rb1 = rnd(seed, idx * 97 + bru * 29 + 7);
                        let rb2 = rnd(seed, idx * 97 + bru * 29 + 8);
                        let rb3 = rnd(seed, idx * 97 + bru * 29 + 9);
                        let k0 = (2 + (rb1 * ((n as f32 - 4.0).max(1.0))).floor() as usize).min(n - 1);
                        let (mut bx, mut by) = verts[k0];
                        let sign = if rb2 < 0.5 { -1.0 } else { 1.0 };
                        let bseg = 4usize;
                        let step_y = ((y1 - y0) / n as f32) * 0.72;
                        for q in 1..=bseg {
                            let qu = q as u32;
                            let nx = bx + sign * (8.0 + rb3 * 10.0)
                                + (rnd(seed, idx * 131 + bru * 17 + qu * 3 + 1) - 0.5) * jitter * 0.55;
                            let ny = by + step_y
                                + (rnd(seed, idx * 131 + bru * 17 + qu * 3 + 2) - 0.5) * step_y * 0.4;
                            let th = thickness * 0.5 * (1.0 - (q as f32 / bseg as f32) * 0.35);
                            let ba = al * 0.75 * (1.0 - (q as f32 / (bseg as f32 + 1.0)) * 0.45);
                            push_bolt_segment(out, format!("fx-{prefix}-br-{wi}-{bi}-{br}-{q}"), bx, by, nx, ny, th, *color, ba);
                            bx = nx;
                            by = ny;
                        }
                    }
                    if flicker > 0.5 {
                        let (tx, ty) = verts[n];
                        let ga = (al * 0.35).clamp(0.0, 1.0);
                        if ga > 0.004 {
                            out.push(glow_el(format!("fx-{prefix}-bolt-{wi}-{bi}-tipg"), tx, ty, thickness * 10.0, *color, ga));
                        }
                        let ca = (al * 0.7).clamp(0.0, 1.0);
                        if ca > 0.004 {
                            out.push(glow_el(format!("fx-{prefix}-bolt-{wi}-{bi}-tip"), tx, ty, thickness * 3.5, lighten(*color, 0.8), ca));
                        }
                    }
                }
            }
        }
        LayerKind::Confetti { count, colors, size_min, size_max, speed_min, speed_max, sway_px, sway_cycles, spin_cycles, alpha, fade, ratio, safe_radius } => {
            let n = share_count(*count, share, 2);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let r7 = rnd(seed, iu * 7 + 7);
                let size = size_min + r3 * (size_max - size_min);
                let ph = (size * ratio).max(2.0);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 20.0) + theta.sin() * sway_px;
                let y = -40.0 + phase * (h + 80.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + ph / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let spin = (p * spin_cycles + r6) * tau;
                let sx = 0.22 + 0.78 * (spin * 2.0).cos().abs();
                let angle = spin * 0.35 + (theta + 1.1).sin() * 0.55;
                let color = palette_color(colors, r7);
                let al = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                out.push(paper_el(format!("fx-{prefix}-conf-{i}"), x + size / 2.0, y + ph / 2.0, size, ph, angle, sx, color, al));
            }
        }
        LayerKind::Stars { count, colors, size_min, size_max, spawn_ms, life_ms, x_min, x_max, y_min, y_max, center_radius, five_point_ratio, alpha } => {
            let n = share_count(*count, share, 1);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let r6 = rnd(seed, iu * 6 + 6);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let lp = dt / life_ms;
                let x = (x_min + r2 * (x_max - x_min)) * w;
                let y = (y_min + r3 * (y_max - y_min)) * h;
                if *center_radius > 0.0 && (x - w / 2.0).hypot(y - h / 2.0) < *center_radius {
                    continue;
                }
                let env = (pi * lp).sin();
                let size = (size_min + r4 * (size_max - size_min)) * env.max(0.0).powf(0.75);
                if size < 1.0 {
                    continue;
                }
                let al = (env.max(0.0).powf(0.8) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                let color = palette_color(colors, r5);
                if r6 < *five_point_ratio {
                    out.push(sprite_star5(format!("fx-{prefix}-star5-{i}"), x, y, size, color, al));
                } else {
                    out.push(sprite_star4(format!("fx-{prefix}-star4-{i}"), x, y, size, color, al));
                }
            }
        }
        LayerKind::Fountain { count, start_radius, angle_min, angle_max, speed_min, speed_max, gravity, size_min, size_max, spin_speed, glow, alpha, spawn_ms, life_ms } => {
            let n = share_count(*count, share, 1);
            // Фонтан начинается из области карточки дропа (её центр по X и нижний край),
            // если она есть; иначе — из центра экрана (предпросмотр без карточки).
            let (ox, oy) = origin.unwrap_or((w / 2.0, h / 2.0));
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let r6 = rnd(seed, iu * 6 + 6);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let ang = (angle_min + r2 * (angle_max - angle_min)).to_radians();
                let v = speed_min + r3 * (speed_max - speed_min);
                let sx0 = ox + ang.cos() * start_radius;
                let sy0 = oy + ang.sin() * start_radius;
                let x = sx0 + ang.cos() * v * sec;
                let y = sy0 + ang.sin() * v * sec + 0.5 * gravity * sec * sec;
                let size = size_min + r4 * (size_max - size_min);
                let dir = if r6 < 0.5 { -1.0 } else { 1.0 };
                let spin = (r5 - 0.5) * tau + spin_speed * sec * dir;
                let lp = dt / life_ms;
                let edge = ((1.0 - lp) / 0.25).clamp(0.0, 1.0);
                let al = (edge * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                if *glow > 0.0 {
                    let ga = (al * glow * 0.65).clamp(0.0, 1.0);
                    if ga > 0.004 {
                        out.push(glow_el(
                            format!("fx-{prefix}-fount-{i}-g"),
                            x,
                            y,
                            size * 0.95,
                            Rgb { r: 1.0, g: 0.82, b: 0.4 },
                            ga,
                        ));
                    }
                }
                let cw = size;
                let ch = size * 0.96;
                out.push(
                    el().key(format!("fx-{prefix}-fount-{i}"))
                        .absolute(x - cw / 2.0, y - ch / 2.0)
                        .w(cw)
                        .h(ch)
                        .pixels(crate::assets::gold())
                        .opacity(al)
                        .rotate(spin),
                );
            }
        }
        LayerKind::Loot { count, speed_min, speed_max, size_min, size_max, sway_px, sway_cycles, tilt_deg, alpha, fade, safe_radius } => {
            let icons: [&'static Pixels; 5] = [
                crate::assets::trophy(),
                crate::assets::gear(),
                crate::assets::consumable(),
                crate::assets::resource(),
                crate::assets::items(),
            ];
            let n = share_count(*count, share, 1);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let r7 = rnd(seed, iu * 7 + 7);
                let size = size_min + r3 * (size_max - size_min);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 26.0) + theta.sin() * sway_px;
                let y = -size * 2.0 + phase * (h + size * 4.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + size / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let al = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                let angle = (theta + 0.9 + r6 * 1.4).sin() * tilt_deg.to_radians();
                let idx = (((r7 * 5.0).floor() as isize).rem_euclid(5)) as usize;
                out.push(
                    el().key(format!("fx-{prefix}-loot-{i}"))
                        .absolute(x, y)
                        .w(size)
                        .h(size)
                        .pixels(icons[idx])
                        .opacity(al)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Vortex { count, radius_start, radius_end, turns, wobble_px, size_min, size_max, spin_cycles, clockwise, alpha, fade } => {
            let n = share_count(*count, share, 1);
            let dir = if *clockwise { 1.0 } else { -1.0 };
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let theta = r1 * tau + dir * p * turns * tau;
                let radius = radius_start
                    + (radius_end - radius_start) * ease_out_cubic(p)
                    + (p * 2.0 * tau + r2 * tau).sin() * wobble_px;
                let x = w / 2.0 + theta.cos() * radius;
                let y = h / 2.0 + theta.sin() * radius;
                let size = size_min + r3 * (size_max - size_min);
                let al = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                let self_dir = if r5 < 0.5 { -1.0 } else { 1.0 };
                let angle = theta + std::f32::consts::FRAC_PI_2 + (r4 - 0.5) * 0.9 + p * spin_cycles * tau * self_dir;
                out.push(
                    el().key(format!("fx-{prefix}-vortex-{i}"))
                        .absolute(x - size / 2.0, y - size / 2.0)
                        .w(size)
                        .h(size)
                        .pixels(crate::assets::card())
                        .opacity(al)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Flash { color, alpha, fade_p } => {
            let u = (p / fade_p.max(0.0001)).clamp(0.0, 1.0);
            let a = alpha * (1.0 - u) * (1.0 - u);
            if a <= 0.004 {
                return;
            }
            out.push(
                el().key(format!("fx-{prefix}-flash"))
                    .absolute(0.0, 0.0)
                    .w(w)
                    .h(h)
                    .fill(rgba(*color, a)),
            );
        }
    }
}

/// Полное окно эффекта (оверлей): все активные burst'ы + баннер последнего дропа.
pub fn view(s: &crate::hud::State, _: &mut Cx<crate::hud::State>) -> El {
    let active: Vec<&FxBurst> = s
        .fx
        .bursts
        .iter()
        .filter(|b| b.started.elapsed() < Duration::from_millis(b.active_ms))
        .collect();
    let Some(latest) = active.last().copied() else {
        return el().key("fx-empty").w_full().h_full();
    };
    let burst_n = active.len();
    // При потоке дропов делим частицы между вспышками, чтобы кадр не рос.
    let share = match burst_n {
        0 | 1 => 1.0,
        2 => 0.75,
        _ => 0.5,
    };
    let (w, h) = screen();
    // Источник фонтана монет — карточка дропа (центр по X, нижний край), с учётом
    // её масштаба и смещения из настроек.
    let layout = banner_layout(w, h, &s.fx);
    let fountain_origin = Some(fountain_origin(&layout));
    let mut root = col().key("fx-root").w_full().h_full();
    for (bi, burst) in active.iter().enumerate() {
        let elapsed = burst.started.elapsed().as_millis() as u64;
        let base_seed = burst.seed as u32;
        for (ei, eff) in burst.effects.iter().enumerate() {
            let eff_seed = effect_seed(base_seed, ei);
            let prefix = format!("b{bi}e{ei}");
            for el in effect_elements(eff, elapsed, w, h, eff_seed, share, burst.intensity, &prefix, fountain_origin) {
                root.push_child(el);
            }
        }
    }
    if let Some(card) = drop_card(latest, w, h, &s.fx) {
        root.push_child(card);
    }
    if s.fx.thanks_enabled {
        for (bi, burst) in active.iter().enumerate() {
            let elapsed = burst.started.elapsed().as_millis() as u64;
            for (slot, nick) in burst.thanks.iter().enumerate() {
                if let Some(t) = thanks_text(bi, slot, nick, elapsed, w, h) {
                    root.push_child(t);
                }
            }
        }
    }
    root
}

const THANKS_MS: u64 = 2_600;
const THANKS_SHOW_MS: u64 = 1_700;
const THANKS_STAGGER_MS: u64 = 260;
/// Позиции «Спасибо, <ник>!» по краям (доли экрана): правый верх, левый верх-середина, правый низ.
const THANKS_ANCHORS: [(f32, f32); 3] = [(0.86, 0.20), (0.14, 0.42), (0.88, 0.66)];
const THANKS_MAX_ALPHA: f32 = 0.62;

/// Надпись «Спасибо, <ник>!» без фона и панели: полупрозрачный текст красивым шрифтом
/// на периферии экрана, лёгкий подъём вверх, плавное появление/затухание.
fn thanks_text(idx: usize, slot: usize, nick: &str, elapsed_ms: u64, w: f32, h: f32) -> Option<El> {
    if elapsed_ms >= THANKS_MS || nick.trim().is_empty() || slot >= 3 {
        return None;
    }
    let start = slot as u64 * THANKS_STAGGER_MS;
    if elapsed_ms < start {
        return None;
    }
    let local = elapsed_ms - start;
    if local >= THANKS_SHOW_MS {
        return None;
    }
    let t_in = (local as f32 / 250.0).clamp(0.0, 1.0);
    let e = ease_out_cubic(t_in);
    let out = ((THANKS_SHOW_MS - local) as f32 / 500.0).clamp(0.0, 1.0);
    let alpha = e.min(out) * THANKS_MAX_ALPHA;
    if alpha <= 0.004 {
        return None;
    }
    let drift = -(local as f32 / THANKS_SHOW_MS as f32) * 10.0;
    let (ax, ay) = THANKS_ANCHORS[slot % 3];
    let bw = 360.0f32;
    let bh = 44.0f32;
    let x = (w * ax - bw / 2.0).clamp(8.0, (w - bw - 8.0).max(8.0));
    let y = (h * ay - bh / 2.0 + drift).clamp(8.0, (h - bh - 8.0).max(8.0));
    let inner = row()
        .w(bw)
        .h(bh)
        .items_center()
        .justify_center()
        .gap(8.0)
        .child(el().w(16.0).h(16.0).pixels(spr_star4()).pixels_tint(Color { r: 0.949, g: 0.788, b: 0.329, a: 0.9 }))
        .child(
            text(format!("Спасибо, {nick}!"))
                .font(TextStyle::new(23.0, 700.0).family(Family::Named(BANNER_SERIF)))
                .color(Color { r: 1.0, g: 0.953, b: 0.84, a: 1.0 })
                .truncate(),
        );
    Some(col().key(format!("fx-thanks-{idx}-{slot}")).absolute(x, y).opacity(alpha).child(inner))
}

/// Иконка слева в карточке дропа (по эффектам текущего дропа).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BannerIcon {
    Card,
    Gold,
    Trophy,
    Gear,
    Consumable,
    Resource,
    Bag,
}

/// Иконка типа предмета: приоритет — категория из движка (реальный тип предмета),
/// иначе (предпросмотр/старые сообщения) — по выбранным эффектам дропа.
pub(crate) fn banner_icon(category: Option<&str>, effects: &[Effect]) -> BannerIcon {
    if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty()) {
        return match cat {
            "Карта" | "Карты" => BannerIcon::Card,
            "Трофей" | "Трофеи" => BannerIcon::Trophy,
            "Экипировка" | "Оружие" => BannerIcon::Gear,
            "Расходник" | "Расходники" => BannerIcon::Consumable,
            "Ресурс" | "Ресурсы" => BannerIcon::Resource,
            _ => BannerIcon::Bag,
        };
    }
    for eff in effects {
        match eff.id.as_str() {
            "cards" | "card_vortex" => return BannerIcon::Card,
            "coins" | "coin_fountain" => return BannerIcon::Gold,
            "loot_rain" => return BannerIcon::Bag,
            _ => {}
        }
    }
    for eff in effects {
        for layer in &eff.layers {
            match layer.kind {
                LayerKind::Cards { .. } | LayerKind::Vortex { .. } => return BannerIcon::Card,
                LayerKind::Coins { .. } | LayerKind::Fountain { .. } => return BannerIcon::Gold,
                LayerKind::Loot { .. } => return BannerIcon::Bag,
                _ => {}
            }
        }
    }
    BannerIcon::Trophy
}

fn banner_pixels(icon: BannerIcon) -> &'static Pixels {
    match icon {
        BannerIcon::Card => crate::assets::card(),
        BannerIcon::Gold => crate::assets::gold(),
        BannerIcon::Trophy => crate::assets::trophy(),
        BannerIcon::Gear => crate::assets::gear(),
        BannerIcon::Consumable => crate::assets::consumable(),
        BannerIcon::Resource => crate::assets::resource(),
        BannerIcon::Bag => crate::assets::items(),
    }
}

const BANNER_SERIF: &str = "Palatino Linotype, Georgia, Times New Roman, serif";
const BANNER_W: f32 = 700.0;
const BANNER_H: f32 = 120.0;

/// Геометрия карточки дропа на экране w×h с учётом масштаба и смещения из настроек
/// (без анимации входа): левый верх, ширина и высота видимой карточки.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BannerLayout {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn banner_layout(w: f32, h: f32, fx: &FxState) -> BannerLayout {
    let bw = (BANNER_W * fx.card_scale).max(1.0);
    let bh = (BANNER_H * fx.card_scale).max(1.0);
    let x = ((w - bw) / 2.0 + fx.card_offset_x).clamp(8.0, (w - bw - 8.0).max(8.0));
    let y = (h * 0.10).max(44.0) + fx.card_offset_y;
    let y = y.clamp(8.0, (h - bh - 8.0).max(8.0));
    BannerLayout { x, y, w: bw, h: bh }
}

/// Направление диагонального метеора из левого верхнего угла в правый нижний
/// (с небольшим случайным разбросом угла ±7°).
fn meteor_diagonal_dir(w: f32, h: f32, r: f32) -> (f32, f32) {
    let len = (w * w + h * h).sqrt().max(1.0);
    let (ux, uy) = (w / len, h / len);
    let jitter = (r - 0.5) * 0.24;
    let (sj, cj) = jitter.sin_cos();
    (ux * cj - uy * sj, ux * sj + uy * cj)
}

/// Точка старта фонтана монет — центр X и нижний край видимой карточки дропа
/// (`banner_layout` уже учитывает масштаб/смещение и зажим в экран).
fn fountain_origin(layout: &BannerLayout) -> (f32, f32) {
    (layout.x + layout.w / 2.0, layout.y + layout.h)
}

/// Центр `(cx, cy)` и итоговый масштаб видимой карточки на момент входа `e` (0..1).
/// Rune `.scale()` масштабирует вокруг центра layout-бокса (700×120), поэтому центр
/// ставим в центр `layout` — иначе при масштабе ≠100% карточка съезжает по Y
/// относительно `banner_layout`, зажима в экран и точки старта фонтана.
/// `(1-e)*30` — подъезд сверху, как в студии (`FX.banner`).
fn card_geometry(layout: &BannerLayout, e: f32, user_scale: f32) -> (f32, f32, f32) {
    let e = e.clamp(0.0, 1.0);
    let scale = user_scale * (0.92 + 0.08 * e);
    let cx = layout.x + layout.w / 2.0;
    let cy = layout.y + layout.h / 2.0 - (1.0 - e) * 30.0;
    (cx, cy, scale)
}

/// Карточка дропа в стиле Royal Quest (верхняя часть экрана, центр свободен).
fn drop_card(latest: &FxBurst, w: f32, h: f32, fx: &FxState) -> Option<El> {
    let active_ms = latest.active_ms.max(1);
    let elapsed_ms = latest.started.elapsed().as_millis() as u64;
    let p = (elapsed_ms as f32 / active_ms as f32).clamp(0.0, 1.0);
    if p >= 1.0 {
        return None;
    }
    let t_in = (elapsed_ms as f32 / 220.0).clamp(0.0, 1.0);
    let e = ease_out_cubic(t_in);
    let layout = banner_layout(w, h, fx);
    let (cx, cy, scale) = card_geometry(&layout, e, fx.card_scale);
    // Центр layout-бокса 700×120 ставим в `cy`; `.scale(scale)` сохраняет центр,
    // поэтому видимый бокс совпадает с [layout.y, layout.y + layout.h].
    let y_top = cy - BANNER_H / 2.0;
    let alpha = ((1.0 - p) * 2.4).clamp(0.0, 1.0);
    let icon = banner_icon(latest.category.as_deref(), &latest.effects);
    let accent = match icon {
        BannerIcon::Gold => Rgb { r: 1.0, g: 0.82, b: 0.4 },
        BannerIcon::Card => Rgb { r: 0.663, g: 0.863, b: 1.0 },
        BannerIcon::Gear => Rgb { r: 0.65, g: 0.78, b: 0.95 },
        BannerIcon::Consumable => Rgb { r: 0.95, g: 0.48, b: 0.42 },
        BannerIcon::Resource => Rgb { r: 0.62, g: 0.86, b: 0.55 },
        _ => GOLD,
    };
    let pulse = 0.55 + 0.45 * ((elapsed_ms as f32) * 0.008).sin();
    // Иконка предмета из item_icons.db, если она есть; иначе — стандартная иконка типа.
    let item_px = crate::item_icons::icon_for(&latest.name);
    let px = item_px.unwrap_or_else(|| banner_pixels(icon));
    let (iw, ih) = px.size();
    let ratio = iw as f32 / ih.max(1) as f32;
    let (bw, bh) = if ratio >= 1.0 { (62.0, 62.0 / ratio) } else { (62.0 * ratio, 62.0) };

    let gold_top = Color { r: 0.957, g: 0.839, b: 0.518, a: 1.0 };
    let gold_bottom = Color { r: 0.525, g: 0.376, b: 0.122, a: 1.0 };
    let panel = Color { r: 0.084, g: 0.092, b: 0.122, a: 0.95 };
    let glow_r = 80.0f32;
    let glow_a = (0.55 * pulse * 0.75).clamp(0.0, 1.0);

    let slot = col()
        .key("drop-slot")
        .w(88.0)
        .h(88.0)
        .items_center()
        .justify_center()
        .child(
            el().absolute(-(glow_r - 44.0), -(glow_r - 44.0))
                .w(glow_r * 2.0)
                .h(glow_r * 2.0)
                .pixels(spr_glow())
                .pixels_tint(rgba(accent, glow_a)),
        )
        .child(
            col()
                .key("drop-slot-frame")
                .w(88.0)
                .h(88.0)
                .items_center()
                .justify_center()
                .radius(12.0)
                .fill(Color { r: 0.06, g: 0.07, b: 0.10, a: 0.96 })
                .border_gradient(2.0, gold_top, gold_bottom)
                .child(el().key("drop-icon").w(bw).h(bh).pixels(px)),
        );

    let info = col()
        .key("drop-info")
        .grow(1.0)
        .gap(3.0)
        .justify_center()
        .child(
            text("ДОРОГОЙ ДРОП")
                .font(TextStyle::new(15.0, 700.0).family(Family::Named(BANNER_SERIF)).tracking(2.4))
                .color(rgba(GOLD, 1.0)),
        )
        .child(el().w(544.0).h(1.0).fill(rgba(GOLD, 0.32)))
        .child(
            text(latest.name.clone())
                .font(TextStyle::new(34.0, 700.0).family(Family::Named(BANNER_SERIF)))
                .color(Color { r: 1.0, g: 0.965, b: 0.863, a: 1.0 })
                .truncate(),
        );

    let inner_line = Color { r: 1.0, g: 0.922, b: 0.667, a: 0.18 };
    let content = row()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .child(slot)
        .child(info);
    let card = col()
        .key("fx-drop-card")
        .w(700.0)
        .h(120.0)
        .radius(14.0)
        .fill(panel)
        .border_gradient(2.5, gold_top, gold_bottom)
        .scale(scale)
        .opacity(alpha)
        .child(
            el().key("drop-inner-line")
                .absolute(6.0, 6.0)
                .w(688.0)
                .h(108.0)
                .radius(10.0)
                .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
                .border_gradient(1.0, inner_line, inner_line),
        )
        .child(content);

    Some(
        col().key("fx-banner")
            .absolute(cx - w / 2.0, y_top)
            .w_full()
            .items_center()
            .child(card),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_blocks_cheap_drops() {
        let mut fx = FxState::default();
        fx.configure(1000, 2.2, 1.0);
        assert!(!fx.trigger("дешёвый", 500, "cards"));
        assert!(fx.started.is_none());
        assert!(fx.trigger("дорогой", 1000, "cards"));
        assert!(fx.started.is_some());
    }

    #[test]
    fn rapid_drops_keep_bursts_and_cap_them() {
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        for i in 0..10 {
            assert!(fx.trigger(&format!("дроп-{i}"), 1000, "cards"));
        }
        assert_eq!(fx.bursts.len(), MAX_BURSTS);
        assert_eq!(fx.name, "дроп-9");
        assert_eq!(fx.total, 1000);
        assert_eq!(fx.active_ms, 2200);
        assert_eq!(fx.bursts.last().map(|b| b.name.as_str()), Some("дроп-9"));
        for b in &fx.bursts {
            assert_eq!(b.active_ms, 2200);
        }
    }

    #[test]
    fn cheap_drop_does_not_create_burst() {
        let mut fx = FxState::default();
        fx.configure(100, 2.2, 1.0);
        assert!(!fx.trigger("дешёвый", 50, "cards"));
        assert!(fx.bursts.is_empty());
        assert!(fx.started.is_none());
    }

    #[test]
    fn duration_grows_for_expensive_drop() {
        let mut fx = FxState::default();
        fx.configure(0, 3.0, 1.0);
        fx.trigger("обычный", 1000, "cards");
        assert_eq!(fx.active_ms, 3000);
        fx.trigger("дорогой", EXPENSIVE, "cards");
        assert_eq!(fx.active_ms, 5000);
    }

    fn embedded_effects() -> Vec<Effect> {
        EMBEDDED
            .iter()
            .filter_map(|(id, text)| {
                let raw: Json = serde_json::from_str(text).ok()?;
                parse_effect(&raw, id, id)
            })
            .collect()
    }

    #[test]
    fn intensity_scales_real_particle_counts() {
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "cards")
            .expect("встроенный cards");
        let count = |intensity: f32| -> usize {
            [100u64, 300, 500, 700, 900, 1100, 1300, 1500, 1700, 1900]
                .iter()
                .map(|&t| effect_elements(&eff, t, 1920.0, 1080.0, 12345, 1.0, intensity, "b0", None).len())
                .sum()
        };
        let low = count(0.5);
        let mid = count(1.0);
        let high = count(2.0);
        assert!(low > 0, "при 50% частицы должны быть");
        assert!(low < mid, "50% ({low}) < 100% ({mid})");
        assert!(mid < high, "100% ({mid}) < 200% ({high})");
        assert_eq!(count(0.0), low, "интенсивность ограничена снизу 0.5");
        assert_eq!(count(9.0), high, "интенсивность ограничена сверху 2.0");
    }

    #[test]
    fn embedded_catalog_has_all_effect_types() {
        let effects = embedded_effects();
        for id in [
            "rings", "cards", "coins", "sparks", "fireworks", "meteors", "lightning",
            "confetti", "stars", "coin_fountain", "loot_rain", "card_vortex", "flash",
        ] {
            assert!(effects.iter().any(|e| e.id == id), "нет встроенного эффекта {id}");
            assert!(catalog_info().iter().any(|(x, _)| x == id), "нет эффекта {id} в каталоге");
        }
        for eff in &effects {
            assert!(!eff.layers.is_empty(), "у {} нет слоёв", eff.id);
            assert!((300..=10000).contains(&eff.duration_ms), "длительность {}", eff.id);
            // Длительности встроенных эффектов не длиннее DURATION_MS, чтобы не менять
            // базовое поведение active_ms (2200 мс).
            assert!(eff.duration_ms <= DURATION_MS, "{} длиннее базовой", eff.id);
        }
    }

    #[test]
    fn ids_split_join_toggle_and_labels() {
        assert_eq!(join_ids(&[]), "none");
        assert_eq!(join_ids(&["Cards".into(), "coins".into(), "cards".into()]), "cards,coins");
        assert_eq!(split_ids("cards, coins, none"), vec!["cards".to_string(), "coins".to_string()]);
        assert_eq!(split_ids("cards2, rings, rings"), vec!["rings".to_string()]);
        assert!(has_id("cards,coins", "coins"));
        assert!(!has_id("cards,coins", "rings"));
        assert!(has_id("cards2", "rings"));
        assert_eq!(toggle_id("cards2", "rings"), "none");
        assert_eq!(toggle_id("cards2", "coins"), "rings,coins");
        assert_eq!(toggle_id("cards,coins", "coins"), "cards");
        assert_eq!(toggle_id("cards", "coins"), "cards,coins");
        assert_eq!(toggle_id("cards", "cards"), "none");
        assert_eq!(label_for_ids("none"), "нет");
        assert_eq!(label_for_ids("cards,coins"), "карты + монеты");
        assert_eq!(label_for_ids("cards2"), "кольца");
        assert_eq!(label_for_ids("unknown"), "нет");
    }

    #[test]
    fn resolve_kind_supports_multiple_and_falls_back_to_rings() {
        let both = resolve_kind("cards,coins");
        assert_eq!(both.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["cards", "coins"]);
        let dedup = resolve_kind("cards,cards");
        assert_eq!(dedup.len(), 1);
        let fallback = resolve_kind("unknown_id");
        assert_eq!(fallback.first().map(|e| e.id.as_str()), Some("rings"));
        let legacy = resolve_kind("cards2");
        assert_eq!(legacy.first().map(|e| e.id.as_str()), Some("rings"));
        assert!(resolve_kind("none").is_empty());
        assert!(resolve_kind("").is_empty());
    }

    #[test]
    fn trigger_resolves_combined_kind_and_keeps_effect_duration() {
        let mut fx = FxState::default();
        fx.configure(0, 1.0, 1.0);
        assert!(fx.trigger("комбо", 1000, "cards, coins"));
        let burst = fx.bursts.last().unwrap();
        assert_eq!(burst.effects.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["cards", "coins"]);
        // Длительность эффекта (2200) больше настроенной (1000) — берём максимум.
        assert_eq!(burst.active_ms, 2200);
    }

    #[test]
    fn every_embedded_effect_builds_elements_at_multiple_times() {
        for eff in &embedded_effects() {
            let mut total = 0usize;
            for t in [0u64, 60, 150, 300, 450, 600, 800, 1100, 1500, eff.duration_ms.saturating_sub(50)] {
                let els = effect_elements(eff, t, 1920.0, 1080.0, 12345, 1.0, 1.0, "b0", None);
                total += els.len();
            }
            assert!(total > 0, "эффект {} не рисует ни одного элемента", eff.id);
        }
    }

    #[test]
    fn multi_effect_elements_are_deterministic_for_same_seed() {
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "sparks")
            .expect("встроенный sparks");
        let a = effect_elements(&eff, 300, 1920.0, 1080.0, 777, 1.0, 1.0, "x", None);
        let b = effect_elements(&eff, 300, 1920.0, 1080.0, 777, 1.0, 1.0, "x", None);
        assert_eq!(a.len(), b.len());
        assert!(!a.is_empty());
    }

    #[test]
    fn banner_icon_maps_category_and_effect_themes() {
        // Категория из движка имеет приоритет: иконка типа предмета.
        assert_eq!(banner_icon(Some("Карта"), &[]), BannerIcon::Card);
        assert_eq!(banner_icon(Some("Трофей"), &[]), BannerIcon::Trophy);
        assert_eq!(banner_icon(Some("Экипировка"), &[]), BannerIcon::Gear);
        assert_eq!(banner_icon(Some("Оружие"), &[]), BannerIcon::Gear);
        assert_eq!(banner_icon(Some("Расходник"), &[]), BannerIcon::Consumable);
        assert_eq!(banner_icon(Some("Ресурс"), &[]), BannerIcon::Resource);
        assert_eq!(banner_icon(Some("Неизвестно"), &[]), BannerIcon::Bag);
        assert_eq!(banner_icon(Some("Экипировка"), &resolve_kind("cards")), BannerIcon::Gear);
        // Без категории (предпросмотр/старые сообщения) — по эффектам дропа.
        assert_eq!(banner_icon(None, &resolve_kind("cards")), BannerIcon::Card);
        assert_eq!(banner_icon(None, &resolve_kind("card_vortex")), BannerIcon::Card);
        assert_eq!(banner_icon(None, &resolve_kind("coins")), BannerIcon::Gold);
        assert_eq!(banner_icon(None, &resolve_kind("coin_fountain")), BannerIcon::Gold);
        assert_eq!(banner_icon(None, &resolve_kind("loot_rain")), BannerIcon::Bag);
        assert_eq!(banner_icon(None, &resolve_kind("rings")), BannerIcon::Trophy);
        assert_eq!(banner_icon(None, &resolve_kind("cards,coins")), BannerIcon::Card);
        assert_eq!(banner_icon(None, &resolve_kind("coins,cards")), BannerIcon::Gold);
        // Карточка хранит категорию burst'а и строится для активного дропа.
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        assert!(fx.trigger_with_category("Клинок", 1000, "cards", Some("Экипировка")));
        let burst = fx.bursts.last().unwrap().clone();
        assert_eq!(burst.category.as_deref(), Some("Экипировка"));
        assert_eq!(banner_icon(burst.category.as_deref(), &burst.effects), BannerIcon::Gear);
        assert!(drop_card(&burst, 1920.0, 1080.0, &FxState::default()).is_some());
    }

    #[test]
    fn thanks_texts_and_burst_nicknames() {
        assert!(thanks_text(0, 0, "Murder", 0, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 0, "Murder", 20, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 0, "Murder", 500, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 0, "Murder", THANKS_SHOW_MS - 30, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 0, "Murder", THANKS_SHOW_MS, 1920.0, 1080.0).is_none());
        // Вторая надпись появляется с задержкой 260 мс в другом месте.
        assert!(thanks_text(0, 1, "Разлом", 100, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 1, "Разлом", 300, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 2, "WitherBlade", 600, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 3, "Лишний", 600, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 0, "   ", 500, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 0, "Murder", 500, 200.0, 150.0).is_some());
        // Сразу три ника в разных местах за один дроп.
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        let nicks = vec!["Разлом".to_string(), "Murder".to_string(), "WitherBlade".to_string()];
        assert!(fx.trigger_with_category_thanks("Клинок", 1000, "cards", Some("Экипировка"), &nicks));
        let burst = fx.bursts.last().unwrap();
        assert_eq!(burst.thanks, nicks);
        assert_eq!(burst.category.as_deref(), Some("Экипировка"));
        assert!(burst.active_ms >= THANKS_MS, "окно оверлея должно быть не короче 2.6 с");
        assert!(fx.trigger("Карта", 1000, "cards"));
        assert!(fx.bursts.last().unwrap().thanks.is_empty());
        fx.set_thanks_enabled(false);
        assert!(!fx.thanks_enabled);
    }

    #[test]
    fn layer_with_delay_past_duration_is_skipped() {
        let raw: Json = serde_json::from_str(
            r#"{"id":"late","name":"Поздний","duration_ms":1000,
                "layers":[{"type":"flash","delay_ms":1000,"alpha":1.0},
                          {"type":"stars","delay_ms":500,"count":1,"spawn_ms":0,"life_ms":1000,
                           "size_min":10,"size_max":10,"x_min":0.5,"x_max":0.5,"y_min":0.5,"y_max":0.5,
                           "center_radius":0}]}"#,
        )
        .unwrap();
        let eff = parse_effect(&raw, "late", "late").unwrap();
        assert!(effect_elements(&eff, 0, 1920.0, 1080.0, 1, 1.0, 1.0, "p", None).is_empty());
        // Слой stars (delay 500) виден после 500 (один спрайт звезды); flash с
        // delay == duration не рисуется никогда (в т.ч. на 999 мс).
        let at_600 = effect_elements(&eff, 600, 1920.0, 1080.0, 1, 1.0, 1.0, "p", None);
        assert_eq!(at_600.len(), 1);
        let at_999 = effect_elements(&eff, 999, 1920.0, 1080.0, 1, 1.0, 1.0, "p", None);
        assert_eq!(at_999.len(), 1);
    }

    #[test]
    fn meteor_diagonal_points_from_top_left_to_bottom_right() {
        for r in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (dx, dy) = meteor_diagonal_dir(1920.0, 1080.0, r);
            assert!(dx > 0.2 && dy > 0.1, "вправо-вниз: dx={dx}, dy={dy}");
            assert!((dx * dx + dy * dy - 1.0).abs() < 1e-4, "единичный вектор");
        }
        // Без разброса — точно на правый нижний угол (вектор коллинеарен (w, h)).
        let (dx, dy) = meteor_diagonal_dir(1600.0, 900.0, 0.5);
        let norm = (dx * dx + dy * dy).sqrt();
        assert!((dx / norm * 900.0 - dy / norm * 1600.0).abs() < 1e-3);
    }

    #[test]
    fn banner_layout_applies_scale_offset_and_clamps_to_screen() {
        let mut fx = FxState::default();
        let base = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!((base.w, base.h), (700.0, 120.0));
        assert_eq!(base.x, (1920.0 - 700.0) / 2.0);
        assert_eq!(base.y, 108.0);
        // Масштаб 50% — видимая карточка 350×60, центрируется по X.
        fx.set_card_transform(0.5, 0.0, 0.0);
        let small = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!((small.w, small.h), (350.0, 60.0));
        assert_eq!(small.x, (1920.0 - 350.0) / 2.0);
        // Смещение сдвигает карточку, но не выпускает за экран.
        fx.set_card_transform(1.0, 200.0, -40.0);
        let moved = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!(moved.x, (1920.0 - 700.0) / 2.0 + 200.0);
        assert_eq!(moved.y, 108.0 - 40.0);
        fx.set_card_transform(1.0, -5000.0, 5000.0);
        let clamped = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!(clamped.x, 8.0);
        assert_eq!(clamped.y, 1080.0 - 120.0 - 8.0);
        // Экстремальные значения настроек ограничиваются.
        fx.set_card_transform(9.0, f32::NAN, -100000.0);
        assert_eq!(fx.card_scale, 1.5);
        assert_eq!(fx.card_offset_x, 0.0);
        assert_eq!(fx.card_offset_y, -2000.0);

        // Видимый бокс карточки (`.scale()` в Rune масштабирует вокруг центра layout-бокса):
        // центр из card_geometry даёт [layout.y, layout.y + layout.h] при 50/100/150%,
        // нижний край совпадает с точкой старта фонтана.
        for us in [0.5, 1.0, 1.5] {
            let mut fx = FxState::default();
            fx.set_card_transform(us, 0.0, 0.0);
            let layout = banner_layout(1920.0, 1080.0, &fx);
            let (cx, cy, scale) = card_geometry(&layout, 1.0, us);
            let half_h = 60.0 * scale;
            assert!((cx - (layout.x + layout.w / 2.0)).abs() < 1e-3);
            assert!((cy - half_h - layout.y).abs() < 1e-3, "верх видимой = layout.y при {us}");
            assert!((cy + half_h - (layout.y + layout.h)).abs() < 1e-3, "низ видимой = layout.y+h при {us}");
            let fo = fountain_origin(&layout);
            assert!((fo.0 - cx).abs() < 1e-3);
            assert!((fo.1 - (cy + half_h)).abs() < 1e-3, "фонтан из нижнего края видимой карточки");
        }
        // Вход: при e=0 центр выше на 30 px и масштаб 92% от пользовательского.
        let layout = banner_layout(1920.0, 1080.0, &FxState::default());
        let (_, cy0, sc0) = card_geometry(&layout, 0.0, 1.0);
        let (_, cy1, sc1) = card_geometry(&layout, 1.0, 1.0);
        assert!((cy1 - cy0 - 30.0).abs() < 1e-3);
        assert!((sc0 - 0.92).abs() < 1e-4 && (sc1 - 1.0).abs() < 1e-4);
        // При экстремальном смещении и масштабе 50% видимый бокс остаётся в пределах экрана.
        let mut fx = FxState::default();
        fx.set_card_transform(0.5, 0.0, 5000.0);
        let layout = banner_layout(1920.0, 1080.0, &fx);
        let (_, cy, scale) = card_geometry(&layout, 1.0, 0.5);
        let half_h = 60.0 * scale;
        assert!(cy - half_h >= 8.0 - 1e-3, "верх в экране");
        assert!(cy + half_h <= 1080.0 - 8.0 + 1e-3, "низ в экране");
    }

    #[test]
    fn rings_render_elements() {
        // Smoke-тест: рендер колец не пуст (структуру наложения проверяет push_ring).
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "rings")
            .expect("встроенный rings");
        let els = effect_elements(&eff, 300, 1920.0, 1080.0, 7, 1.0, 1.0, "b0", None);
        assert!(!els.is_empty(), "кольца должны рисоваться");
        let keys: Vec<String> = els.iter().filter_map(|e| e.key_ref().map(str::to_string)).collect();
        assert!(keys.iter().any(|k| k.contains("ring-0")), "{keys:?}");
    }

    #[test]
    fn fountain_origin_is_banner_bottom_center_and_renders() {
        let mut fx = FxState::default();
        fx.set_card_transform(0.5, 100.0, 20.0);
        let layout = banner_layout(1920.0, 1080.0, &fx);
        // Точка старта фонтана = центр X и нижний край карточки (с учётом масштаба/смещения).
        let fo = fountain_origin(&layout);
        assert_eq!(fo, (layout.x + layout.w / 2.0, layout.y + layout.h));
        assert_eq!(layout.w, 350.0);
        assert!((fo.1 - (layout.y + 60.0)).abs() < 1e-3);
        // Рендер с origin и без него не падает и не пуст (smoke).
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "coin_fountain")
            .expect("встроенный coin_fountain");
        let with_origin = effect_elements(&eff, 400, 1920.0, 1080.0, 3, 1.0, 1.0, "b0", Some(fo));
        let centered = effect_elements(&eff, 400, 1920.0, 1080.0, 3, 1.0, 1.0, "b0", None);
        assert!(!with_origin.is_empty() && !centered.is_empty());
    }
}
===== END FILE: ui-rune/src/fx.rs =====


===== FILE: ui-rune/src/update.rs (1275 lines, 53405 bytes) =====
//! Автообновление LootTrack через GitHub Releases.
//!
//! Проверка `releases/latest` (WinHTTP), сравнение версий, скачивание портативного
//! zip с проверкой SHA-256, распаковка в staging и запуск временного updater-процесса
//! (копии текущего exe с `--apply-update`), который после выхода приложения заменяет
//! программные файлы, не трогая пользовательские данные, и запускает новый exe.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::hud::State;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/KirillAbramkin/LootTrack/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/KirillAbramkin/LootTrack/releases/latest";
pub const ASSET_NAME: &str = "LootTrack-portable.zip";

const AUTO_CHECK_DELAY: Duration = Duration::from_secs(8);
const AUTO_CHECK_PERIOD: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Нормализованная версия без `v` (например, `1.2.0`).
    pub version: String,
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub asset_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading { downloaded: u64, total: u64 },
    Installing,
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    pub release: Option<ReleaseInfo>,
    pub error: String,
    /// Открыта модалка «Доступно обновление».
    pub prompt_open: bool,
    /// Версия, про которую уже автоматически предлагали обновление в этом запуске.
    pub prompted_version: Option<String>,
    /// Версия, отложенная кнопкой «Позже» (до следующего запуска).
    pub dismissed_version: Option<String>,
}

impl UpdateState {
    pub fn version(&self) -> &str {
        APP_VERSION
    }
}

// ---------------------------------------------------------------------------
// Версии
// ---------------------------------------------------------------------------

fn version_tuple(text: &str) -> Option<[u64; 3]> {
    let clean = text.trim().trim_start_matches(['v', 'V']);
    let numeric = clean.split(['-', '+']).next()?;
    let mut parts = numeric.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some([major, minor, patch])
}

/// `latest` новее `current` (сравнение числовых частей semver).
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (version_tuple(latest), version_tuple(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Разбор ответа GitHub Releases
// ---------------------------------------------------------------------------

pub fn parse_release_json(value: &Value) -> Result<ReleaseInfo, String> {
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("в ответе GitHub нет tag_name")?
        .trim()
        .to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if version_tuple(&version).is_none() {
        return Err(format!("непонятный тег версии: {tag}"));
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&tag)
        .to_string();
    let notes = value
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let html_url = value
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();
    let assets = value
        .get("assets")
        .and_then(Value::as_array)
        .ok_or("в релизе нет списка assets")?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some(ASSET_NAME))
        .ok_or_else(|| format!("в релизе нет ассета {ASSET_NAME}"))?;
    let asset_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or("у ассета нет browser_download_url")?
        .to_string();
    if !asset_url.starts_with("https://") {
        return Err("ссылка на ассет должна быть https".to_string());
    }
    let asset_size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
    let asset_sha256 = asset
        .get("digest")
        .and_then(Value::as_str)
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64);
    Ok(ReleaseInfo {
        version,
        tag,
        name,
        notes,
        html_url,
        asset_url,
        asset_size,
        asset_sha256,
    })
}

pub fn check_for_update(current: &str) -> Result<Option<ReleaseInfo>, String> {
    let ua = format!("LootTrack/{current}");
    let headers = format!(
        "Accept: application/vnd.github+json\r\nUser-Agent: {ua}\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
    );
    let mut body = Vec::new();
    http::get(RELEASES_API_URL, &ua, &headers, |chunk| {
        body.extend_from_slice(chunk);
        Ok(())
    })?;
    let value: Value = serde_json::from_slice(&body)
        .map_err(|e| format!("некорректный ответ GitHub: {e}"))?;
    let release = parse_release_json(&value)?;
    if is_newer_version(&release.version, current) {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// SHA-256 (чистый Rust; без внешних зависимостей)
// ---------------------------------------------------------------------------

pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

// ---------------------------------------------------------------------------
// Сеть: WinHTTP (только Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[allow(unsafe_code)]
mod http {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn parse_https(url: &str) -> Result<(String, u16, String), String> {
        let rest = url
            .strip_prefix("https://")
            .ok_or("поддерживаются только https-ссылки")?;
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (
                h,
                p.parse::<u16>().map_err(|_| "неверный порт в ссылке")?,
            ),
            None => (hostport, INTERNET_DEFAULT_HTTPS_PORT),
        };
        if host.is_empty() {
            return Err("пустой хост в ссылке".to_string());
        }
        Ok((host.to_string(), port, path.to_string()))
    }

    /// Выполняет HTTPS GET и передаёт тело по частям в `on_chunk`.
    #[allow(unsafe_code)]
    pub fn get(
        url: &str,
        user_agent: &str,
        headers: &str,
        mut on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        let (host, port, path) = parse_https(url)?;
        let agent_w = wide(user_agent);
        let host_w = wide(&host);
        let path_w = wide(&path);
        let verb_w = wide("GET");
        let headers_w = wide(headers);
        unsafe {
            let session = WinHttpOpen(
                agent_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            );
            if session.is_null() {
                return Err("не удалось инициализировать WinHTTP".to_string());
            }
            let result = (|| -> Result<(), String> {
                WinHttpSetTimeouts(session, 5000, 10000, 15000, 30000);
                let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
                if connect.is_null() {
                    return Err("не удалось подключиться к серверу".to_string());
                }
                let res = (|| -> Result<(), String> {
                    let request = WinHttpOpenRequest(
                        connect,
                        verb_w.as_ptr(),
                        path_w.as_ptr(),
                        ptr::null(),
                        ptr::null(),
                        ptr::null(),
                        WINHTTP_FLAG_SECURE,
                    );
                    if request.is_null() {
                        return Err("не удалось создать HTTP-запрос".to_string());
                    }
                    let res = (|| -> Result<(), String> {
                        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
                        let _ = WinHttpSetOption(
                            request,
                            WINHTTP_OPTION_REDIRECT_POLICY,
                            &policy as *const u32 as *const c_void,
                            std::mem::size_of::<u32>() as u32,
                        );
                        let ok = if headers.is_empty() {
                            WinHttpSendRequest(
                                request,
                                ptr::null(),
                                0,
                                ptr::null(),
                                0,
                                0,
                                0,
                            )
                        } else {
                            WinHttpSendRequest(
                                request,
                                headers_w.as_ptr(),
                                headers_w.len().saturating_sub(1) as u32,
                                ptr::null(),
                                0,
                                0,
                                0,
                            )
                        };
                        if ok == 0 {
                            return Err("не удалось отправить HTTP-запрос".to_string());
                        }
                        if WinHttpReceiveResponse(request, ptr::null_mut()) == 0 {
                            return Err("сервер не ответил".to_string());
                        }
                        let mut status: u32 = 0;
                        let mut len = std::mem::size_of::<u32>() as u32;
                        let got = WinHttpQueryHeaders(
                            request,
                            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                            ptr::null(),
                            &mut status as *mut u32 as *mut c_void,
                            &mut len,
                            ptr::null_mut(),
                        );
                        if got == 0 {
                            return Err("не удалось узнать статус ответа".to_string());
                        }
                        match status {
                            200 => {}
                            404 => {
                                return Err(
                                    "не найдено (404): возможно, репозиторий ещё приватный или релиз отсутствует"
                                        .to_string(),
                                )
                            }
                            other => return Err(format!("HTTP {other}")),
                        }
                        let mut buf = vec![0u8; 64 * 1024];
                        loop {
                            let mut read: u32 = 0;
                            if WinHttpReadData(
                                request,
                                buf.as_mut_ptr() as *mut c_void,
                                buf.len() as u32,
                                &mut read,
                            ) == 0
                            {
                                return Err("ошибка чтения ответа".to_string());
                            }
                            if read == 0 {
                                break;
                            }
                            on_chunk(&buf[..read as usize])?;
                        }
                        Ok(())
                    })();
                    WinHttpCloseHandle(request);
                    res
                })();
                WinHttpCloseHandle(connect);
                res
            })();
            WinHttpCloseHandle(session);
            result
        }
    }
}

#[cfg(not(windows))]
mod http {
    pub fn get(
        _url: &str,
        _user_agent: &str,
        _headers: &str,
        _on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        Err("обновления поддерживаются только в Windows".to_string())
    }
}

// ---------------------------------------------------------------------------
// Скачивание, распаковка, установка
// ---------------------------------------------------------------------------

pub fn download_asset(
    url: &str,
    dest: &Path,
    expected_size: u64,
    expected_sha256: &str,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("не удалось создать папку загрузки: {e}"))?;
    }
    let mut file = File::create(dest).map_err(|e| format!("не удалось создать файл: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_report = Instant::now();
    on_progress(0, expected_size);
    let ua = format!("LootTrack/{APP_VERSION}");
    let download_result = http::get(url, &ua, "", |chunk| {
        downloaded += chunk.len() as u64;
        if expected_size > 0 && downloaded > expected_size {
            return Err(format!(
                "файл больше ожидаемого размера ({downloaded} > {expected_size} Б) — загрузка прервана"
            ));
        }
        file.write_all(chunk)
            .map_err(|e| format!("ошибка записи файла: {e}"))?;
        hasher.update(chunk);
        if last_report.elapsed() >= Duration::from_millis(200) {
            last_report = Instant::now();
            on_progress(downloaded, expected_size);
        }
        Ok(())
    });
    if let Err(err) = download_result {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err(err);
    }
    if let Err(err) = file.flush() {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err(format!("ошибка записи файла: {err}"));
    }
    drop(file);
    on_progress(downloaded, expected_size);
    if expected_size > 0 && downloaded != expected_size {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "размер загруженного файла {downloaded} Б не совпадает с ожидаемым {expected_size} Б"
        ));
    }
    let actual = hasher.finalize_hex();
    if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "контрольная сумма не совпадает (ожидалось {expected_sha256}, получено {actual})"
        ));
    }
    Ok(())
}

pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<usize, String> {
    fs::create_dir_all(dest).map_err(|e| format!("не удалось создать папку распаковки: {e}"))?;
    let file = File::open(zip_path).map_err(|e| format!("не удалось открыть архив: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("некорректный zip-архив: {e}"))?;
    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("ошибка чтения архива: {e}"))?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("недопустимый путь в архиве: {}", entry.name()));
        };
        let out = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("не удалось создать папку: {e}"))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("не удалось создать папку: {e}"))?;
        }
        let mut f = File::create(&out).map_err(|e| format!("не удалось создать файл: {e}"))?;
        std::io::copy(&mut entry, &mut f).map_err(|e| format!("ошибка распаковки: {e}"))?;
        count += 1;
    }
    Ok(count)
}

/// Копирует программные файлы из staging в целевую папку; существующие файлы
/// `sounds/*` не перезаписываются (пользовательские звуки сохраняются).
pub fn apply_staging_files(staging: &Path, target: &Path) -> Result<usize, String> {
    if !staging.is_dir() {
        return Err("папка обновления не найдена".to_string());
    }
    let mut count = 0usize;
    copy_tree(staging, target, staging, &mut count)?;
    Ok(count)
}

fn copy_tree(src: &Path, dst: &Path, root: &Path, count: &mut usize) -> Result<(), String> {
    let entries = fs::read_dir(src).map_err(|e| format!("не удалось прочитать {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_path_buf();
        let out = dst.join(&rel);
        if path.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("не удалось создать {}: {e}", out.display()))?;
            copy_tree(&path, dst, root, count)?;
            continue;
        }
        let rel_text = rel.to_string_lossy().replace('\\', "/").to_lowercase();
        if rel_text.starts_with("sounds/") && out.exists() {
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("не удалось создать {}: {e}", parent.display()))?;
        }
        let mut last_err = None;
        for _ in 0..20 {
            match fs::copy(&path, &out) {
                Ok(_) => {
                    last_err = None;
                    break;
                }
                Err(err) => {
                    last_err = Some(err);
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
        }
        if let Some(err) = last_err {
            return Err(format!("не удалось скопировать {}: {err}", rel.display()));
        }
        *count += 1;
    }
    Ok(())
}

/// Ожидание выхода процесса по PID (Windows); по таймауту продолжает работу.
#[cfg(windows)]
#[allow(unsafe_code)]
fn wait_for_pid(pid: u32, timeout_ms: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return Ok(());
        }
        let result = WaitForSingleObject(handle, timeout_ms);
        CloseHandle(handle);
        if result == WAIT_OBJECT_0 {
            Ok(())
        } else if result == WAIT_TIMEOUT {
            Err(format!(
                "процесс {pid} не завершился за {} с",
                timeout_ms / 1000
            ))
        } else {
            Err(format!("ожидание процесса {pid} завершилось кодом {result}"))
        }
    }
}

#[cfg(not(windows))]
fn wait_for_pid(_pid: u32, _timeout_ms: u32) -> Result<(), String> {
    Ok(())
}

fn append_update_log(target: &Path, message: &str) {
    let path = target.join("update.log");
    let line = format!("[{}] {message}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Запускает временную копию текущего exe в режиме `--apply-update`.
pub fn spawn_updater(staging: &Path, target: &Path) -> Result<(), String> {
    let temp_dir = std::env::temp_dir().join("LootTrackUpdate");
    fs::create_dir_all(&temp_dir).map_err(|e| format!("не удалось создать временную папку: {e}"))?;
    let updater = temp_dir.join("LootTrackUpdater.exe");
    let current = std::env::current_exe().map_err(|e| format!("не удалось найти exe: {e}"))?;
    fs::copy(&current, &updater).map_err(|e| format!("не удалось подготовить updater: {e}"))?;
    let mut command = Command::new(&updater);
    command
        .arg("--apply-update")
        .arg("--wait-pid")
        .arg(std::process::id().to_string())
        .arg("--staging")
        .arg(staging)
        .arg("--target")
        .arg(target)
        .current_dir(&temp_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
        .spawn()
        .map_err(|e| format!("не удалось запустить updater: {e}"))?;
    Ok(())
}

/// Пытается запустить `LootTrack.exe` из целевой папки (возврат приложения
/// при ошибке обновления) и пишет результат в `update.log`.
fn try_start_target(target: &Path) -> bool {
    let exe = target.join("LootTrack.exe");
    if !exe.is_file() {
        append_update_log(
            target,
            "В целевой папке нет LootTrack.exe — запуск невозможен",
        );
        return false;
    }
    match Command::new(&exe).current_dir(target).spawn() {
        Ok(child) => {
            append_update_log(target, &format!("Запущен LootTrack.exe (pid {})", child.id()));
            true
        }
        Err(err) => {
            append_update_log(target, &format!("Не удалось запустить LootTrack.exe: {err}"));
            false
        }
    }
}

/// Режим updater-процесса: дождаться выхода старого приложения, скопировать
/// обновлённые файлы, запустить новый exe. Вызывается из `main()` до всего.
pub fn run_apply_update(args: &[String]) -> i32 {
    let target = arg_value(args, "--target")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let staging = arg_value(args, "--staging")
        .map(PathBuf::from)
        .unwrap_or_default();
    let wait_pid = arg_value(args, "--wait-pid").and_then(|s| s.parse::<u32>().ok());
    append_update_log(
        &target,
        &format!(
            "Запуск обновления: до обновления {APP_VERSION}, pid={wait_pid:?}, staging={}, target={}",
            staging.display(),
            target.display()
        ),
    );
    if let Some(pid) = wait_pid {
        if let Err(err) = wait_for_pid(pid, 60_000) {
            append_update_log(&target, &format!("Ожидание процесса: {err}"));
            try_start_target(&target);
            return 1;
        }
    }
    if !staging.join("LootTrack.exe").is_file() {
        let msg = "в папке обновления нет LootTrack.exe";
        append_update_log(&target, &format!("Ошибка: {msg}"));
        try_start_target(&target);
        return 1;
    }
    if !staging.join("Tesseract-OCR").is_dir() {
        let msg = "в папке обновления нет Tesseract-OCR";
        append_update_log(&target, &format!("Ошибка: {msg}"));
        try_start_target(&target);
        return 1;
    }
    match apply_staging_files(&staging, &target) {
        Ok(count) => append_update_log(&target, &format!("Скопировано файлов: {count}")),
        Err(err) => {
            append_update_log(&target, &format!("Ошибка копирования: {err}"));
            try_start_target(&target);
            return 1;
        }
    }
    let exe = target.join("LootTrack.exe");
    match Command::new(&exe).current_dir(&target).spawn() {
        Ok(child) => {
            append_update_log(&target, &format!("Запущен новый LootTrack.exe (pid {})", child.id()));
            // Убираем staging и zip; сам updater-файл удалится при следующем запуске.
            if let Some(parent) = staging.parent() {
                let _ = fs::remove_dir_all(&staging);
                let _ = fs::remove_file(parent.join("LootTrack-portable.zip"));
            }
            0
        }
        Err(err) => {
            append_update_log(
                &target,
                &format!("Не удалось запустить новый LootTrack.exe: {err}"),
            );
            try_start_target(&target);
            1
        }
    }
}

/// Удаляет старые временные файлы обновления при обычном запуске (игнорируя занятые).
pub fn cleanup_temp() {
    let temp_dir = std::env::temp_dir().join("LootTrackUpdate");
    let _ = fs::remove_dir_all(&temp_dir);
}

// ---------------------------------------------------------------------------
// Фоновые проверки/установка (UI-поток обновляется через AppHandle::update)
// ---------------------------------------------------------------------------

static CHECK_BUSY: AtomicBool = AtomicBool::new(false);
static INSTALL_BUSY: AtomicBool = AtomicBool::new(false);

/// Применяет результат проверки к состоянию; возвращает true, если нужно открыть панель.
pub fn apply_check_result(
    update: &mut UpdateState,
    result: Result<Option<ReleaseInfo>, String>,
    manual: bool,
) -> bool {
    match result {
        Ok(Some(release)) => {
            let version = release.version.clone();
            update.release = Some(release);
            update.phase = UpdatePhase::Available;
            update.error.clear();
            if manual {
                update.prompt_open = true;
                update.prompted_version = Some(version);
                true
            } else if update.dismissed_version.as_deref() != Some(version.as_str())
                && update.prompted_version.as_deref() != Some(version.as_str())
            {
                update.prompted_version = Some(version);
                update.prompt_open = true;
                true
            } else {
                false
            }
        }
        Ok(None) => {
            update.release = None;
            update.prompt_open = false;
            update.error.clear();
            update.phase = UpdatePhase::UpToDate;
            manual
        }
        Err(err) => {
            if manual {
                update.error = err;
                update.phase = UpdatePhase::Error;
                true
            } else {
                // Автопроверка не беспокоит ошибками (например, репозиторий ещё приватный).
                if update.release.is_none() && matches!(update.phase, UpdatePhase::Checking) {
                    update.phase = UpdatePhase::Idle;
                }
                false
            }
        }
    }
}

/// Запускает фоновую проверку обновлений: через 8 секунд после старта и затем
/// каждые 6 часов. Ошибки автоматической проверки не показываются.
pub fn spawn_periodic(handle: crate::AppHandle<State>) {
    std::thread::spawn(move || {
        std::thread::sleep(AUTO_CHECK_DELAY);
        loop {
            if !CHECK_BUSY.swap(true, Ordering::SeqCst) {
                let result = check_for_update(APP_VERSION);
                let h = handle.clone();
                h.update(move |s: &mut State, _| {
                    let open = apply_check_result(&mut s.update, result, false);
                    if open {
                        crate::open_panel();
                    }
                });
                CHECK_BUSY.store(false, Ordering::SeqCst);
            }
            std::thread::sleep(AUTO_CHECK_PERIOD);
        }
    });
}

/// Ручная проверка обновлений (кнопка в настройках / пункт трея).
pub fn manual_check(s: &mut State) {
    s.panel.section = crate::panel::Section::Settings;
    s.panel.settings_tab = crate::panel::SettingsTab::General;
    if CHECK_BUSY.swap(true, Ordering::SeqCst) {
        // Уже идёт проверка — показываем статус и открываем карточку обновлений.
        s.update.phase = UpdatePhase::Checking;
        s.update.error.clear();
        crate::open_panel();
        return;
    }
    let handle = crate::HANDLE
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned());
    s.update.phase = UpdatePhase::Checking;
    s.update.error.clear();
    let Some(handle) = handle else {
        s.update.phase = UpdatePhase::Error;
        s.update.error = "проверка доступна только в запущенном приложении".to_string();
        CHECK_BUSY.store(false, Ordering::SeqCst);
        return;
    };
    crate::open_panel();
    std::thread::spawn(move || {
        let result = check_for_update(APP_VERSION);
        handle.update(move |s: &mut State, _| {
            let open = apply_check_result(&mut s.update, result, true);
            if open {
                crate::open_panel();
            }
        });
        CHECK_BUSY.store(false, Ordering::SeqCst);
    });
}

/// Запускает скачивание/распаковку/подготовку обновления в фоне.
pub fn start_install(s: &mut State) {
    let Some(release) = s.update.release.clone() else {
        s.update.phase = UpdatePhase::Error;
        s.update.error = "нет данных об обновлении — проверьте обновления ещё раз".to_string();
        return;
    };
    if INSTALL_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = crate::HANDLE
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned());
    let Some(handle) = handle else {
        INSTALL_BUSY.store(false, Ordering::SeqCst);
        s.update.phase = UpdatePhase::Error;
        s.update.error = "установка доступна только в запущенном приложении".to_string();
        return;
    };
    s.update.phase = UpdatePhase::Downloading {
        downloaded: 0,
        total: release.asset_size,
    };
    s.update.error.clear();
    std::thread::spawn(move || {
        match install_release(&release, &handle) {
            Ok(()) => {
                handle.update(|s: &mut State, tx: &mut crate::Tx| {
                    s.update.phase = UpdatePhase::Installing;
                    s.update.error.clear();
                    crate::snapshot_positions();
                    tx.quit();
                });
            }
            Err(err) => {
                handle.update(move |s: &mut State, _| {
                    s.update.phase = UpdatePhase::Error;
                    s.update.error = err;
                    s.update.prompt_open = true;
                });
                INSTALL_BUSY.store(false, Ordering::SeqCst);
            }
        }
    });
}

fn install_release(release: &ReleaseInfo, handle: &crate::AppHandle<State>) -> Result<(), String> {
    let Some(expected_sha) = release.asset_sha256.clone() else {
        return Err("в релизе не указана SHA-256 ассета — обновление отменено".to_string());
    };
    let temp_dir = std::env::temp_dir().join("LootTrackUpdate");
    let work = temp_dir.join("work");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("не удалось создать временную папку: {e}"))?;
    let zip_path = work.join(ASSET_NAME);
    let mut last_report = Instant::now();
    download_asset(
        &release.asset_url,
        &zip_path,
        release.asset_size,
        &expected_sha,
        |downloaded, total| {
            if last_report.elapsed() >= Duration::from_millis(200) || downloaded == total {
                last_report = Instant::now();
                let h = handle.clone();
                h.update(move |s: &mut State, _| {
                    if matches!(s.update.phase, UpdatePhase::Downloading { .. }) {
                        s.update.phase = UpdatePhase::Downloading { downloaded, total };
                    }
                });
            }
        },
    )?;
    let staging = work.join("staging");
    extract_zip(&zip_path, &staging)?;
    if !staging.join("LootTrack.exe").is_file() {
        return Err("в архиве обновления нет LootTrack.exe".to_string());
    }
    if !staging.join("Tesseract-OCR").is_dir() {
        return Err("в архиве обновления нет Tesseract-OCR".to_string());
    }
    let current = std::env::current_exe().map_err(|e| format!("не удалось найти exe: {e}"))?;
    let target = current
        .parent()
        .ok_or("не удалось определить папку приложения")?
        .to_path_buf();
    spawn_updater(&staging, &target)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Тесты
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn version_comparison_handles_v_prefix_and_numbers() {
        assert!(is_newer_version("1.2.0", "1.0.0"));
        assert!(is_newer_version("v1.10.0", "v1.2.0"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("2.0", "1.9.9"));
        assert!(!is_newer_version("не версия", "1.0.0"));
    }

    #[test]
    fn release_json_parses_asset_notes_and_digest() {
        let digest = "a".repeat(64);
        let value = json!({
            "tag_name": "v1.2.0",
            "name": "LootTrack 1.2.0",
            "body": "Что нового:\n- обновления по воздуху",
            "html_url": "https://github.com/KirillAbramkin/LootTrack/releases/tag/v1.2.0",
            "assets": [
                {"name": "other.zip", "browser_download_url": "https://example.com/other.zip", "size": 1},
                {
                    "name": "LootTrack-portable.zip",
                    "browser_download_url": "https://github.com/KirillAbramkin/LootTrack/releases/download/v1.2.0/LootTrack-portable.zip",
                    "size": 41729387u64,
                    "digest": format!("sha256:{digest}")
                }
            ]
        });
        let release = parse_release_json(&value).unwrap();
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.tag, "v1.2.0");
        assert_eq!(release.name, "LootTrack 1.2.0");
        assert!(release.notes.contains("обновления по воздуху"));
        assert_eq!(release.asset_size, 41_729_387);
        assert_eq!(release.asset_sha256.as_deref(), Some(digest.as_str()));
        // Нет ассета — ошибка.
        assert!(parse_release_json(&json!({"tag_name": "v1.2.0", "assets": []})).is_err());
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Длинный ввод с несколькими блоками.
        let long = vec![b'a'; 1000];
        let mut h = Sha256::new();
        h.update(&long[..10]);
        h.update(&long[10..]);
        assert_eq!(
            h.finalize_hex(),
            sha256_hex(&long)
        );
        assert_eq!(
            sha256_hex(&long),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn extract_zip_and_apply_staging_preserve_user_data_and_sounds() {
        let base = std::env::temp_dir().join(format!(
            "loottrack_update_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let zip_path = base.join("test.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("LootTrack.exe", opts).unwrap();
            zw.write_all(b"new-exe").unwrap();
            zw.start_file("locations.db", opts).unwrap();
            zw.write_all(b"new-db").unwrap();
            zw.start_file("sounds/game.mp3", opts).unwrap();
            zw.write_all(b"new-sound").unwrap();
            zw.start_file("sounds/new.mp3", opts).unwrap();
            zw.write_all(b"new-sound-2").unwrap();
            zw.finish().unwrap();
        }
        let staging = base.join("staging");
        let extracted = extract_zip(&zip_path, &staging).unwrap();
        assert_eq!(extracted, 4);
        assert!(staging.join("LootTrack.exe").is_file());

        let target = base.join("target");
        fs::create_dir_all(target.join("sounds")).unwrap();
        fs::write(target.join("LootTrack.exe"), b"old-exe").unwrap();
        fs::write(target.join("loottrack.db"), b"user-db").unwrap();
        fs::write(target.join("settings.json"), b"user-settings").unwrap();
        fs::write(target.join("sounds").join("game.mp3"), b"user-sound").unwrap();
        let copied = apply_staging_files(&staging, &target).unwrap();
        assert_eq!(copied, 3);
        assert_eq!(fs::read(target.join("LootTrack.exe")).unwrap(), b"new-exe");
        assert_eq!(fs::read(target.join("locations.db")).unwrap(), b"new-db");
        // Пользовательские данные не тронуты, звук не перезаписан, новый звук добавлен.
        assert_eq!(fs::read(target.join("loottrack.db")).unwrap(), b"user-db");
        assert_eq!(fs::read(target.join("settings.json")).unwrap(), b"user-settings");
        assert_eq!(
            fs::read(target.join("sounds").join("game.mp3")).unwrap(),
            b"user-sound"
        );
        assert_eq!(
            fs::read(target.join("sounds").join("new.mp3")).unwrap(),
            b"new-sound-2"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn extract_zip_rejects_parent_and_absolute_paths() {
        let base = std::env::temp_dir().join(format!(
            "loottrack_update_traversal_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let dest = base.join("dest");
        // ZipWriter::start_file не пропускает "../" в имени — проверяем через
        // ручную минимальную запись с таким именем в central directory.
        // Проще: проверяем, что enclosed_name защищает и для безопасного имени
        // с точкой-точкой внутри (не выходящего наружу), а также что
        // экстрактор не создаёт файл вне dest.
        let safe_zip = base.join("safe.zip");
        {
            let file = File::create(&safe_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("LootTrack.exe", opts).unwrap();
            zw.write_all(b"exe").unwrap();
            zw.finish().unwrap();
        }
        assert_eq!(extract_zip(&safe_zip, &dest).unwrap(), 1);
        assert!(dest.join("LootTrack.exe").is_file());
        // Архив с "../" в имени: extract_zip должен отказаться и не писать наружу.
        let raw_zip = base.join("evil.zip");
        {
            let file = File::create(&raw_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../evil.txt", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        let evil_dest = base.join("evil_dest");
        let err = extract_zip(&raw_zip, &evil_dest).unwrap_err();
        assert!(err.contains("недопустимый путь"), "{err}");
        assert!(!base.join("evil.txt").exists(), "файл не должен выйти из dest");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore]
    fn live_check_github_api_returns_update_or_clear_error() {
        match check_for_update(APP_VERSION) {
            Ok(Some(rel)) => assert!(!rel.version.is_empty()),
            Ok(None) => {}
            Err(err) => assert!(
                err.contains("404") || err.contains("приватный") || err.contains("WinHTTP") || err.contains("HTTP"),
                "неожиданная ошибка сети: {err}"
            ),
        }
    }

    #[test]
    fn update_state_transitions_prompt_once_and_manual_reopens() {
        let release = ReleaseInfo {
            version: "1.2.0".to_string(),
            tag: "v1.2.0".to_string(),
            name: "LootTrack 1.2.0".to_string(),
            notes: "- изменения".to_string(),
            html_url: "https://example.com".to_string(),
            asset_url: "https://example.com/LootTrack-portable.zip".to_string(),
            asset_size: 100,
            asset_sha256: Some("0".repeat(64)),
        };
        let mut state = UpdateState::default();
        assert!(apply_check_result(&mut state, Ok(Some(release.clone())), false));
        assert_eq!(state.phase, UpdatePhase::Available);
        assert!(state.prompt_open);
        // Повторная авто-проверка не открывает модалку снова.
        let mut state2 = state.clone();
        state2.prompt_open = false;
        assert!(!apply_check_result(&mut state2, Ok(Some(release.clone())), false));
        assert!(!state2.prompt_open);
        // «Позже» + повторная авто-проверка не беспокоят, ручная — открывает.
        state2.dismissed_version = Some("1.2.0".to_string());
        assert!(!apply_check_result(&mut state2, Ok(Some(release.clone())), false));
        assert!(apply_check_result(&mut state2, Ok(Some(release)), true));
        assert!(state2.prompt_open);
        // Нет обновления.
        assert!(apply_check_result(&mut state2, Ok(None), true));
        assert_eq!(state2.phase, UpdatePhase::UpToDate);
        // Ошибка авто — без показа (Idle), ручная — Error с текстом.
        let mut state3 = UpdateState {
            phase: UpdatePhase::Checking,
            ..UpdateState::default()
        };
        assert!(!apply_check_result(&mut state3, Err("сеть недоступна".into()), false));
        assert_eq!(state3.phase, UpdatePhase::Idle);
        assert!(state3.error.is_empty());
        let mut state4 = UpdateState::default();
        assert!(apply_check_result(&mut state4, Err("сеть недоступна".into()), true));
        assert_eq!(state4.phase, UpdatePhase::Error);
        assert_eq!(state4.error, "сеть недоступна");
    }
}
===== END FILE: ui-rune/src/update.rs =====


===== FILE: ui-rune/src/engine/alerts.rs (143 lines, 4818 bytes) =====
//! Пороги алертов: загрузка из настроек, поиск звуков (порт `alerts/tiers.py`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::store::{value_as_int, Settings};

pub const NO_SOUND: &str = "Без звука";
pub const ANIMATIONS: [&str; 7] = ["none", "sparks", "coins", "fireworks", "meteors", "lightning", "cards"];
pub const SOUND_FORMATS: [&str; 3] = [".mp3", ".wav", ".ogg"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertTier {
    pub threshold: i64,
    pub sound: String,
    pub animation: String,
}

impl AlertTier {
    pub fn has_sound(&self) -> bool {
        !self.sound.is_empty() && self.sound != NO_SOUND
    }

    pub fn has_animation(&self) -> bool {
        !self.animation.is_empty() && self.animation != "none"
    }
}

fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub struct AlertBook {
    pub tiers: Vec<AlertTier>,
    pub enabled: bool,
    pub sounds_dir: PathBuf,
}

impl AlertBook {
    pub fn from_settings(settings: &Settings, sounds_dir: PathBuf) -> Self {
        let mut book = Self { tiers: Vec::new(), enabled: true, sounds_dir };
        book.reload(settings);
        book
    }

    pub fn reload(&mut self, settings: &Settings) {
        let raw = settings.get("alerts.tiers").and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let mut tiers: Vec<AlertTier> = Vec::new();
        for entry in &raw {
            let Some(obj) = entry.as_object() else { continue };
            let threshold = match obj.get("threshold") {
                Some(v) => match value_as_int(v.clone()) {
                    Some(t) => t,
                    None => continue,
                },
                None => 0,
            };
            if threshold <= 0 {
                continue;
            }
            let sound = match obj.get("sound") {
                None | Some(Value::Null) => NO_SOUND.to_string(),
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            };
            let animation = match obj.get("animation") {
                None | Some(Value::Null) => "none".to_string(),
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            };
            tiers.push(AlertTier { threshold, sound, animation });
        }
        tiers.sort_by(|a, b| b.threshold.cmp(&a.threshold));
        self.tiers = tiers;
        self.enabled = truthy(settings.get("alerts.enabled").as_ref(), true);
        super::log_info("alerts.tiers", &format!("Порогов алертов: {}", self.tiers.len()));
    }

    pub fn check(&self, total: i64) -> Option<AlertTier> {
        if !self.enabled || total <= 0 {
            return None;
        }
        for tier in &self.tiers {
            if total >= tier.threshold {
                return Some(tier.clone());
            }
        }
        None
    }

    pub fn available_sounds(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.sounds_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if SOUND_FORMATS.iter().any(|ext| lower.ends_with(ext)) {
                    names.push(name);
                }
            }
        }
        names.sort();
        names
    }

    pub fn sound_path(&self, filename: &str) -> Option<PathBuf> {
        if filename.is_empty() || filename == NO_SOUND {
            return None;
        }
        let exact = self.sounds_dir.join(filename);
        if exact.is_file() {
            return Some(exact);
        }
        let stem = file_stem(filename);
        for ext in SOUND_FORMATS {
            let candidate = self.sounds_dir.join(format!("{}{}", stem, ext));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}

fn file_stem(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    match base.rfind('.') {
        Some(idx) if idx > 0 => base[..idx].to_string(),
        _ => base,
    }
}
===== END FILE: ui-rune/src/engine/alerts.rs =====


===== FILE: ui-rune/src/engine/audio.rs (417 lines, 14589 bytes) =====
//! Звук: фоновый поток + MCI (winmm) для mp3/wav.
//!
//! Звуки пороговых алертов играют **параллельно** (без очереди): каждый звук
//! открывается под своим alias и сразу запускается; одновременно до
//! `MAX_PARALLEL_SOUNDS` игровых голосов, при переполнении останавливается самый
//! старый. Предпросмотр в настройках идёт отдельным каналом: новый предпросмотр
//! сразу обрывает предыдущий предпросмотр (игровые звуки не трогает).
//! Визуальные уведомления/анимации дропов остаются в FIFO-очереди в `hud.rs`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Максимум одновременно звучащих игровых звуков (при переполнении
/// останавливается самый старый игровой голос).
pub const MAX_PARALLEL_SOUNDS: usize = 8;

pub trait AudioSink: Send {
    fn play(&self, path: Option<&Path>);
    /// Предпросмотр в настройках: обрывает предыдущий предпросмотр и запускает
    /// новый сразу; `None` — остановить предпросмотр.
    fn play_preview(&self, path: Option<&Path>);
    fn set_volume(&self, volume: f64);
    fn stop(&self);
}

/// Заглушка для тестов/команд без звука.
#[derive(Clone)]
pub struct NullAudio {
    pub volume: Arc<Mutex<f64>>,
    pub played: Arc<Mutex<Vec<Option<String>>>>,
    pub previewed: Arc<Mutex<Vec<Option<String>>>>,
}

impl NullAudio {
    pub fn new(volume: f64) -> Self {
        Self {
            volume: Arc::new(Mutex::new(volume)),
            played: Arc::new(Mutex::new(Vec::new())),
            previewed: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn name(path: Option<&Path>) -> Option<String> {
        path.map(|p| {
            p.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string_lossy().to_string())
        })
    }
}

impl AudioSink for NullAudio {
    fn play(&self, path: Option<&Path>) {
        self.played.lock().unwrap().push(Self::name(path));
    }

    fn play_preview(&self, path: Option<&Path>) {
        // Предпросмотр — тоже реально запущенный звук: для parity-фикстуры
        // (общий журнал `played`, как в Python-движке) дублируем имя и туда.
        let name = Self::name(path);
        self.previewed.lock().unwrap().push(name.clone());
        self.played.lock().unwrap().push(name);
    }

    fn set_volume(&self, volume: f64) {
        *self.volume.lock().unwrap() = volume;
    }

    fn stop(&self) {}
}

enum AudioCmd {
    Play(PathBuf),
    Preview(Option<PathBuf>),
    Stop,
    Quit,
}

pub struct MciAudio {
    tx: Mutex<Sender<AudioCmd>>,
    volume: Arc<Mutex<f64>>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl MciAudio {
    pub fn new(volume: f64) -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let vol = Arc::new(Mutex::new(volume.clamp(0.0, 1.0)));
        let vol2 = vol.clone();
        let join = std::thread::Builder::new()
            .name("audio".to_string())
            .spawn(move || {
                worker(rx, vol2);
            })
            .ok();
        Self {
            tx: Mutex::new(tx),
            volume: vol,
            join: Mutex::new(join),
        }
    }
}

impl AudioSink for MciAudio {
    fn play(&self, path: Option<&Path>) {
        let Some(path) = path else { return };
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Play(path.to_path_buf()));
        }
    }

    fn play_preview(&self, path: Option<&Path>) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Preview(path.map(|p| p.to_path_buf())));
        }
    }

    fn set_volume(&self, volume: f64) {
        if let Ok(mut v) = self.volume.lock() {
            *v = volume.clamp(0.0, 1.0);
        }
    }

    fn stop(&self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Stop);
        }
    }
}

impl Drop for MciAudio {
    fn drop(&mut self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Quit);
        }
        if let Ok(mut join) = self.join.lock() {
            if let Some(handle) = join.take() {
                let _ = handle.join();
            }
        }
    }
}

/// Один одновременно звучащий голос MCI.
struct Voice {
    alias: String,
    preview: bool,
    deadline: Option<Instant>,
    started: Instant,
}

/// Результат запуска файла: не запустился (битый/неподдерживаемый) или играет.
enum SoundStart {
    Failed,
    Playing(Option<u64>),
}

fn close_voices(voices: &mut Vec<Voice>, preview_only: bool) {
    if preview_only {
        let mut i = 0;
        while i < voices.len() {
            if voices[i].preview {
                mci_close(&voices[i].alias);
                voices.remove(i);
            } else {
                i += 1;
            }
        }
    } else {
        for voice in voices.iter() {
            mci_close(&voice.alias);
        }
        voices.clear();
    }
}

fn worker(rx: mpsc::Receiver<AudioCmd>, volume: Arc<Mutex<f64>>) {
    let mut voices: Vec<Voice> = Vec::new();
    let mut next_alias: u64 = 0;
    loop {
        // Закрываем доигравшие голоса (по длительности или статусу MCI).
        let mut i = 0;
        while i < voices.len() {
            if sound_finished(voices[i].deadline, voices[i].started, &voices[i].alias) {
                mci_close(&voices[i].alias);
                voices.remove(i);
            } else {
                i += 1;
            }
        }
        let timeout = if voices.is_empty() {
            Duration::from_secs(60)
        } else {
            Duration::from_millis(40)
        };
        match rx.recv_timeout(timeout) {
            Ok(AudioCmd::Play(path)) => {
                // Ограничиваем только игровые голоса: при переполнении
                // останавливаем самый старый игровой звук.
                while voices.iter().filter(|v| !v.preview).count() >= MAX_PARALLEL_SOUNDS {
                    let Some(pos) = voices.iter().position(|v| !v.preview) else {
                        break;
                    };
                    mci_close(&voices[pos].alias);
                    voices.remove(pos);
                }
                let vol = *volume.lock().unwrap();
                next_alias += 1;
                let alias = format!("lt_snd_{next_alias}");
                if let Some(voice) = start_voice(&path, vol, &alias, false) {
                    voices.push(voice);
                }
            }
            Ok(AudioCmd::Preview(path)) => {
                // Предпросмотр: обрываем предыдущий предпросмотр и запускаем новый.
                close_voices(&mut voices, true);
                if let Some(path) = path {
                    let vol = *volume.lock().unwrap();
                    next_alias += 1;
                    let alias = format!("lt_snd_{next_alias}");
                    if let Some(voice) = start_voice(&path, vol, &alias, true) {
                        voices.push(voice);
                    }
                }
            }
            Ok(AudioCmd::Stop) => {
                close_voices(&mut voices, false);
            }
            Ok(AudioCmd::Quit) => {
                close_voices(&mut voices, false);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                close_voices(&mut voices, false);
                break;
            }
        }
    }
}

fn start_voice(path: &Path, volume: f64, alias: &str, preview: bool) -> Option<Voice> {
    let started = Instant::now();
    match play_file(path, volume, alias) {
        SoundStart::Failed => None,
        SoundStart::Playing(len_ms) => {
            let deadline = len_ms.map(|ms| started + Duration::from_millis(ms.max(1)));
            Some(Voice {
                alias: alias.to_string(),
                preview,
                deadline,
                started,
            })
        }
    }
}

/// Голос доиграл? Если длительность известна — по таймеру; иначе опрашиваем MCI.
fn sound_finished(deadline: Option<Instant>, started: Instant, alias: &str) -> bool {
    if let Some(deadline) = deadline {
        return Instant::now() >= deadline;
    }
    #[cfg(not(windows))]
    {
        let _ = (started, alias);
        true
    }
    #[cfg(windows)]
    {
        let elapsed = started.elapsed();
        // Страховка от зависшего статуса: не ждём дольше двух минут.
        if elapsed > Duration::from_secs(120) {
            return true;
        }
        let mode = mci_mode(alias);
        if mode.is_empty() {
            // MCI не отдал статус — не держим голос дольше 5 секунд.
            return elapsed > Duration::from_secs(5);
        }
        elapsed > Duration::from_millis(150) && mode.starts_with("stopped")
    }
}

#[cfg(windows)]
fn mci_send(command: &str) -> u32 {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
}

#[cfg(windows)]
fn mci_query(command: &str) -> String {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 128];
    let code = unsafe {
        mciSendStringW(
            wide.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null_mut(),
        )
    };
    if code != 0 {
        return String::new();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

#[cfg(windows)]
fn mci_length_ms(alias: &str) -> Option<u64> {
    mci_query(&format!("status {alias} length"))
        .parse::<u64>()
        .ok()
        .filter(|&ms| ms > 0)
}

#[cfg(windows)]
fn mci_mode(alias: &str) -> String {
    mci_query(&format!("status {alias} mode")).to_lowercase()
}

#[cfg(windows)]
fn mci_close(alias: &str) {
    let _ = mci_send(&format!("close {alias}"));
}

#[cfg(not(windows))]
fn mci_close(_alias: &str) {}

#[cfg(windows)]
fn play_file(path: &Path, volume: f64, alias: &str) -> SoundStart {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = if ext == "wav" { "waveaudio" } else { "mpegvideo" };
    let path_text = path.to_string_lossy().to_string();
    let open = format!("open \"{}\" type {} alias {}", path_text, kind, alias);
    if mci_send(&open) != 0 {
        // Некоторые форматы MCI открывает без явного типа.
        let open_auto = format!("open \"{}\" alias {}", path_text, alias);
        if mci_send(&open_auto) != 0 {
            super::log_warn(
                "alerts.audio",
                &format!("MCI: не удалось открыть {}", path_text),
            );
            return SoundStart::Failed;
        }
    }
    let vol = (volume.clamp(0.0, 1.0) * 1000.0).round() as i64;
    let _ = mci_send(&format!("setaudio {} volume to {}", alias, vol));
    if mci_send(&format!("play {}", alias)) != 0 {
        super::log_warn(
            "alerts.audio",
            &format!("MCI: не удалось воспроизвести {}", path_text),
        );
        mci_close(alias);
        return SoundStart::Failed;
    }
    SoundStart::Playing(mci_length_ms(alias))
}

#[cfg(not(windows))]
fn play_file(path: &Path, _volume: f64, _alias: &str) -> SoundStart {
    super::log_warn(
        "alerts.audio",
        &format!("Воспроизведение недоступно: {}", path.display()),
    );
    SoundStart::Playing(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_parallel_sounds_is_eight() {
        assert_eq!(MAX_PARALLEL_SOUNDS, 8);
    }

    #[test]
    fn null_audio_tracks_play_and_preview() {
        let audio = NullAudio::new(0.8);
        audio.play(Some(Path::new("a.mp3")));
        audio.play_preview(Some(Path::new("b.mp3")));
        audio.play_preview(Some(Path::new("c.mp3")));
        audio.play_preview(None);
        audio.play(Some(Path::new("d.mp3")));
        // `played` — общий журнал запущенных звуков (parity-фикстура),
        // `previewed` — только канал предпросмотра.
        assert_eq!(
            *audio.played.lock().unwrap(),
            vec![
                Some("a.mp3".to_string()),
                Some("b.mp3".to_string()),
                Some("c.mp3".to_string()),
                None,
                Some("d.mp3".to_string())
            ]
        );
        assert_eq!(
            *audio.previewed.lock().unwrap(),
            vec![
                Some("b.mp3".to_string()),
                Some("c.mp3".to_string()),
                None
            ]
        );
        audio.set_volume(0.5);
        assert!((*audio.volume.lock().unwrap() - 0.5).abs() < 1e-9);
    }
}
===== END FILE: ui-rune/src/engine/audio.rs =====


===== FILE: ui-rune/src/engine/capture.rs (989 lines, 34795 bytes) =====
//! Захват экрана и окна игры (порт `capture/config.py`, `capture/window.py`,
//! `capture/grabber.py`).

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use image::{GrayImage, RgbImage};
use serde_json::{json, Value};

use super::store::{read_json, value_as_int, write_json, Paths};

// ---------------------------------------------------------------------------
// Region и CaptureConfig (config.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Region {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn width(&self) -> i32 { self.right - self.left }
    pub fn height(&self) -> i32 { self.bottom - self.top }

    pub fn is_valid(&self) -> bool {
        self.width() > 8 && self.height() > 8
    }

    pub fn as_list(&self) -> Value {
        json!([self.left, self.top, self.right, self.bottom])
    }

    pub fn scaled(&self, base_w: i32, base_h: i32, new_w: i32, new_h: i32) -> Region {
        if base_w <= 0 || base_h <= 0 || (base_w == new_w && base_h == new_h) {
            return *self;
        }
        let kx = new_w as f64 / base_w as f64;
        let ky = new_h as f64 / base_h as f64;
        Region {
            left: (self.left as f64 * kx) as i32,
            top: (self.top as f64 * ky) as i32,
            right: (self.right as f64 * kx) as i32,
            bottom: (self.bottom as f64 * ky) as i32,
        }
    }

    pub fn from_value(value: &Value) -> Option<Region> {
        let arr = value.as_array()?;
        if arr.len() != 4 {
            return None;
        }
        let mut nums = [0i32; 4];
        for (i, v) in arr.iter().enumerate() {
            nums[i] = value_as_int(v.clone())? as i32;
        }
        let region = Region::new(nums[0], nums[1], nums[2], nums[3]);
        if region.is_valid() { Some(region) } else { None }
    }
}

pub fn default_capture_config() -> Value {
    json!({
        "game": {"window_title": "Royal Quest", "client_size": [0, 0]},
        "regions": {"chat": null, "location": null, "exp": null, "character": null}
    })
}

fn parse_region(value: Option<&Value>) -> Option<Region> {
    let value = value?;
    match value {
        Value::Object(obj) => Region::from_value(obj.get("rect")?),
        other => Region::from_value(other),
    }
}

pub struct CaptureConfig {
    pub path: PathBuf,
    data: Value,
}

impl CaptureConfig {
    pub fn load(path: PathBuf) -> Self {
        let raw = read_json(&path, Value::Null);
        let mut cfg = Self { path, data: default_capture_config() };
        if raw.is_object() {
            cfg.migrate(raw);
        } else {
            cfg.migrate(default_capture_config());
        }
        if !cfg.has_chat() {
            super::log_warn("capture.config", "Область чата не задана. Меню → Настройки → Выбрать области.");
        }
        cfg
    }

    fn migrate(&mut self, raw: Value) {
        let mut base = default_capture_config();
        if let Some(game) = raw.get("game").and_then(Value::as_object) {
            if let Some(base_game) = base.get_mut("game").and_then(Value::as_object_mut) {
                for (k, v) in game {
                    base_game.insert(k.clone(), v.clone());
                }
            }
        }
        let client_size = base
            .get("game")
            .and_then(|g| g.get("client_size"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let cs_ints: Vec<i64> = [0usize, 1]
            .iter()
            .map(|&i| client_size.get(i).and_then(|v| value_as_int(v.clone())).unwrap_or(0))
            .collect();
        if let Some(game) = base.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("client_size".to_string(), json!([cs_ints[0], cs_ints[1]]));
            let title_ok = game.get("window_title").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false);
            if !title_ok {
                game.insert("window_title".to_string(), json!("Royal Quest"));
            }
        }
        let mut regions = serde_json::Map::new();
        for name in ["chat", "location", "exp", "character"] {
            let region = parse_region(raw.get("regions").and_then(|r| r.get(name)));
            regions.insert(
                name.to_string(),
                match region {
                    Some(r) => json!({"rect": r.as_list(), "client_size": [cs_ints[0], cs_ints[1]]}),
                    None => Value::Null,
                },
            );
        }
        base["regions"] = Value::Object(regions);
        self.data = base;
    }

    pub fn window_title(&self) -> String {
        self.data
            .get("game")
            .and_then(|g| g.get("window_title"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("Royal Quest")
            .to_string()
    }

    pub fn set_window_title(&mut self, value: &str) {
        if let Some(game) = self.data.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("window_title".to_string(), json!(value));
        }
    }

    pub fn calibrated_size(&self) -> (i32, i32) {
        let size = self.data.get("game").and_then(|g| g.get("client_size")).and_then(Value::as_array);
        match size {
            Some(arr) => {
                let w = arr.first().and_then(|v| value_as_int(v.clone())).unwrap_or(0) as i32;
                let h = arr.get(1).and_then(|v| value_as_int(v.clone())).unwrap_or(0) as i32;
                (w, h)
            }
            None => (0, 0),
        }
    }

    pub fn region(&self, name: &str) -> Option<Region> {
        parse_region(self.data.get("regions").and_then(|r| r.get(name)))
    }

    pub fn chat(&self) -> Option<Region> { self.region("chat") }
    pub fn location(&self) -> Option<Region> { self.region("location") }
    pub fn exp(&self) -> Option<Region> { self.region("exp") }
    pub fn character(&self) -> Option<Region> { self.region("character") }
    pub fn has_chat(&self) -> bool { self.chat().is_some() }

    pub fn resolve(&self, name: &str, client_size: (i32, i32)) -> Option<Region> {
        let region = self.region(name)?;
        let base = self.calibrated_size();
        if base.0 <= 0 || base.1 <= 0 {
            return Some(region);
        }
        Some(region.scaled(base.0, base.1, client_size.0, client_size.1))
    }

    pub fn set_region(&mut self, name: &str, region: Option<Region>, client_size: (i32, i32)) -> bool {
        let value = match region {
            Some(r) => json!({"rect": r.as_list(), "client_size": [client_size.0, client_size.1]}),
            None => Value::Null,
        };
        if let Some(regions) = self.data.get_mut("regions").and_then(Value::as_object_mut) {
            regions.insert(name.to_string(), value);
        }
        if let Some(game) = self.data.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("client_size".to_string(), json!([client_size.0, client_size.1]));
        }
        let written = write_json(&self.path, &self.data);
        super::log_info(
            "capture.config",
            &format!(
                "Область '{}': {} (окно {}x{}){}",
                name,
                region.map(|r| format!("{:?}", r.as_list())).unwrap_or_else(|| "не задана".to_string()),
                client_size.0,
                client_size.1,
                if written { "" } else { " — НЕ УДАЛОСЬ ЗАПИСАТЬ config.json" }
            ),
        );
        written
    }

    /// Записывает области одним сохранением config.json (без частичного состояния).
    pub fn set_regions(
        &mut self,
        chat: Option<Region>,
        location: Option<Region>,
        exp: Option<Region>,
        character: Option<Region>,
        client_size: (i32, i32),
    ) -> bool {
        let make = |region: Option<Region>| match region {
            Some(r) => json!({"rect": r.as_list(), "client_size": [client_size.0, client_size.1]}),
            None => Value::Null,
        };
        if let Some(regions) = self.data.get_mut("regions").and_then(Value::as_object_mut) {
            regions.insert("chat".to_string(), make(chat));
            regions.insert("location".to_string(), make(location));
            regions.insert("exp".to_string(), make(exp));
            regions.insert("character".to_string(), make(character));
        }
        if let Some(game) = self.data.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("client_size".to_string(), json!([client_size.0, client_size.1]));
        }
        let written = write_json(&self.path, &self.data);
        super::log_info(
            "capture.config",
            &format!(
                "Области: chat={:?}, location={:?}, exp={:?}, character={:?} (окно {}x{}){}",
                chat.map(|r| r.as_list()),
                location.map(|r| r.as_list()),
                exp.map(|r| r.as_list()),
                character.map(|r| r.as_list()),
                client_size.0,
                client_size.1,
                if written { "" } else { " — НЕ УДАЛОСЬ ЗАПИСАТЬ config.json" }
            ),
        );
        written
    }

    pub fn reload(&mut self) {
        let raw = read_json(&self.path, Value::Null);
        if raw.is_object() {
            self.migrate(raw);
        } else {
            self.migrate(default_capture_config());
        }
    }

    /// Сброс областей захвата и заголовка окна к заводским значениям (config.json).
    pub fn reset(&mut self) {
        self.data = default_capture_config();
        self.save();
    }

    pub fn save(&self) {
        write_json(&self.path, &self.data);
    }

    pub fn as_json(&self) -> Value {
        self.data.clone()
    }
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self { path: PathBuf::new(), data: default_capture_config() }
    }
}

#[allow(dead_code)]
pub fn default_capture_path(paths: &Paths) -> PathBuf {
    let _ = fs::create_dir_all(&paths.data_dir);
    paths.config_file()
}

// ---------------------------------------------------------------------------
// GameWindow (capture/window.py)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn EnumWindows(lpEnumFunc: Option<unsafe extern "system" fn(Hwnd, isize) -> i32>, lParam: isize) -> i32;
        pub fn IsWindow(hWnd: Hwnd) -> i32;
        pub fn IsWindowVisible(hWnd: Hwnd) -> i32;
        pub fn IsIconic(hWnd: Hwnd) -> i32;
        pub fn GetWindowTextW(hWnd: Hwnd, lpString: *mut u16, nMaxCount: i32) -> i32;
        pub fn GetWindowTextLengthW(hWnd: Hwnd) -> i32;
        pub fn GetClientRect(hWnd: Hwnd, lpRect: *mut crate::engine::capture::RECT) -> i32;
        pub fn ClientToScreen(hWnd: Hwnd, lpPoint: *mut crate::engine::capture::POINT) -> i32;
        pub fn ShowWindow(hWnd: Hwnd, nCmdShow: i32) -> i32;
        pub fn WindowFromPoint(point: crate::engine::capture::POINT) -> Hwnd;
        pub fn GetAncestor(hWnd: Hwnd, gaFlags: u32) -> Hwnd;
    }
}

/// `GetAncestor(GA_ROOT)`: корневое окно для дочерних окон игры.
#[cfg(windows)]
const GA_ROOT: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[cfg(windows)]
pub struct GameWindow {
    pub title: String,
    hwnd: Option<*mut std::ffi::c_void>,
    last_search: Option<Instant>,
}

#[cfg(not(windows))]
pub struct GameWindow {
    pub title: String,
}

#[cfg(windows)]
impl GameWindow {
    pub fn new(title: &str) -> Self {
        Self { title: title.to_string(), hwnd: None, last_search: None }
    }

    pub fn refresh_title(&mut self, title: &str) {
        self.title = title.to_string();
        self.hwnd = None;
    }

    pub fn find(&mut self, force: bool) -> bool {
        if !force {
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    if win::IsWindow(hwnd) != 0 && win::IsWindowVisible(hwnd) != 0 {
                        return true;
                    }
                }
            }
            if let Some(last) = self.last_search {
                if last.elapsed() < Duration::from_secs_f32(3.0) {
                    return false;
                }
            }
        }
        self.last_search = Some(Instant::now());
        let found = self.search();
        if let Some(hwnd) = found {
            if self.hwnd != Some(hwnd) {
                super::log_info("capture.window", &format!("Окно игры найдено: {}", self.get_title(Some(hwnd))));
            }
            self.hwnd = Some(hwnd);
            return true;
        }
        if self.hwnd.is_some() {
            super::log_warn("capture.window", "Окно игры потеряно");
        }
        self.hwnd = None;
        false
    }

    /// Выбор окна среди кандидатов: точное совпадение заголовка важнее
    /// частичного, иначе — первый из подходящих (не любое чужое окно).
    pub fn pick_window_candidate(needle: &str, candidates: &[(usize, String)]) -> Option<usize> {
        let needle = needle.to_lowercase();
        let matching: Vec<&(usize, String)> = candidates
            .iter()
            .filter(|(_, title)| title.to_lowercase().contains(&needle))
            .collect();
        if matching.is_empty() {
            return None;
        }
        for (hwnd, title) in &matching {
            if title.to_lowercase() == needle {
                return Some(*hwnd);
            }
        }
        Some(matching[0].0)
    }

    fn search(&self) -> Option<*mut std::ffi::c_void> {
        let mut found: Vec<(usize, String)> = Vec::new();
        let found_ptr = &mut found as *mut Vec<(usize, String)>;
        unsafe extern "system" fn cb(hwnd: *mut std::ffi::c_void, lparam: isize) -> i32 {
            let list = unsafe { &mut *(lparam as *mut Vec<(usize, String)>) };
            unsafe {
                if win::IsWindowVisible(hwnd) == 0 {
                    return 1;
                }
                let len = win::GetWindowTextLengthW(hwnd);
                if len <= 0 {
                    return 1;
                }
                let mut buf: Vec<u16> = vec![0; (len + 1) as usize];
                let n = win::GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
                let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                list.push((hwnd as usize, title));
            }
            1
        }
        unsafe {
            win::EnumWindows(Some(cb), found_ptr as isize);
        }
        let matching_count = found
            .iter()
            .filter(|(_, title)| title.to_lowercase().contains(&self.title.to_lowercase()))
            .count();
        if matching_count > 1 {
            let titles: Vec<&str> = found
                .iter()
                .filter(|(_, title)| title.to_lowercase().contains(&self.title.to_lowercase()))
                .map(|(_, title)| title.as_str())
                .collect();
            super::log_debug("capture.window", &format!("Кандидаты окна {:?}: {:?}", self.title, titles));
        }
        Self::pick_window_candidate(&self.title, &found).map(|h| h as *mut std::ffi::c_void)
    }

    pub fn get_title(&self, hwnd: Option<*mut std::ffi::c_void>) -> String {
        let Some(hwnd) = hwnd.or(self.hwnd) else { return String::new() };
        unsafe {
            let len = win::GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf: Vec<u16> = vec![0; (len + 1) as usize];
            let n = win::GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    pub fn client_size(&self) -> (i32, i32) {
        let Some(hwnd) = self.hwnd else { return (0, 0) };
        let mut rect = RECT::default();
        unsafe {
            if win::GetClientRect(hwnd, &mut rect) == 0 {
                return (0, 0);
            }
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    pub fn client_origin(&self) -> (i32, i32) {
        let Some(hwnd) = self.hwnd else { return (0, 0) };
        let mut pt = POINT::default();
        unsafe {
            win::ClientToScreen(hwnd, &mut pt);
        }
        (pt.x, pt.y)
    }

    /// Сырой HWND окна игры (для проверки принадлежности области захвата).
    pub fn hwnd(&self) -> Option<*mut std::ffi::c_void> {
        self.hwnd
    }

    pub fn is_minimized(&self) -> bool {
        match self.hwnd {
            Some(hwnd) => unsafe { win::IsIconic(hwnd) != 0 },
            None => false,
        }
    }

    pub fn restore(&self) -> bool {
        let Some(hwnd) = self.hwnd else { return false };
        unsafe {
            if win::IsIconic(hwnd) == 0 {
                return true;
            }
            if win::ShowWindow(hwnd, 9) == 0 {
                // SW_RESTORE = 9; возвращаемое значение 0 означает «было свёрнуто» — не ошибка
            }
        }
        true
    }
}

#[cfg(not(windows))]
impl GameWindow {
    pub fn new(title: &str) -> Self { Self { title: title.to_string() } }
    pub fn refresh_title(&mut self, title: &str) { self.title = title.to_string(); }
    pub fn find(&mut self, _force: bool) -> bool { false }
    pub fn get_title(&self, _hwnd: Option<()>) -> String { String::new() }
    pub fn client_size(&self) -> (i32, i32) { (0, 0) }
    pub fn client_origin(&self) -> (i32, i32) { (0, 0) }
    pub fn hwnd(&self) -> Option<*mut std::ffi::c_void> { None }
    pub fn is_minimized(&self) -> bool { false }
    pub fn restore(&self) -> bool { false }
}

// ---------------------------------------------------------------------------
// ScreenGrabber (capture/grabber.py) — GDI BitBlt в 32-битный DIB
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub struct ScreenGrabber {
    screen_dc: *mut std::ffi::c_void,
    mem_dc: *mut std::ffi::c_void,
    bitmap: *mut std::ffi::c_void,
    old_obj: *mut std::ffi::c_void,
    bits: *mut u8,
    size: (i32, i32),
    pub failed: bool,
    /// Последний захват пропущен, потому что область перекрыта/окно свёрнуто.
    pub occluded: bool,
}

/// Точки 3×3 внутри прямоугольника (включительно по правому/нижнему краю)
/// для проверки, что вся область принадлежит окну игры.
pub fn region_sample_points(x: i32, y: i32, width: i32, height: i32) -> [(i32, i32); 9] {
    let w = width.max(1);
    let h = height.max(1);
    let xs = [x, x + (w - 1) / 2, x + w - 1];
    let ys = [y, y + (h - 1) / 2, y + h - 1];
    let mut out = [(0, 0); 9];
    let mut i = 0;
    for yy in ys {
        for xx in xs {
            out[i] = (xx, yy);
            i += 1;
        }
    }
    out
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hWnd: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn ReleaseDC(hWnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void) -> i32;
    fn GetSystemMetrics(nIndex: i32) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn DeleteDC(hdc: *mut std::ffi::c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut std::ffi::c_void,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppvBits: *mut *mut u8,
        hSection: *mut std::ffi::c_void,
        offset: u32,
    ) -> *mut std::ffi::c_void;
    fn SelectObject(hdc: *mut std::ffi::c_void, h: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn DeleteObject(ho: *mut std::ffi::c_void) -> i32;
    fn BitBlt(
        hdc: *mut std::ffi::c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: *mut std::ffi::c_void,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
}

#[cfg(windows)]
impl ScreenGrabber {
    pub fn new() -> Self {
        Self {
            screen_dc: std::ptr::null_mut(),
            mem_dc: std::ptr::null_mut(),
            bitmap: std::ptr::null_mut(),
            old_obj: std::ptr::null_mut(),
            bits: std::ptr::null_mut(),
            size: (0, 0),
            failed: false,
            occluded: false,
        }
    }

    fn point_belongs_to_window(hwnd: *mut std::ffi::c_void, x: i32, y: i32) -> bool {
        unsafe {
            let hit = win::WindowFromPoint(POINT { x, y });
            if hit.is_null() {
                return false;
            }
            let root = win::GetAncestor(hit, GA_ROOT);
            let root = if root.is_null() { hit } else { root };
            root == hwnd
        }
    }

    /// Область захвата целиком видна и принадлежит окну игры (не свёрнута,
    /// не перекрыта панелью задач/другим окном/нашей панелью или HUD).
    fn window_region_available(
        hwnd: *mut std::ffi::c_void,
        sx: i32,
        sy: i32,
        width: i32,
        height: i32,
    ) -> bool {
        if width <= 0 || height <= 0 {
            return false;
        }
        unsafe {
            if win::IsWindow(hwnd) == 0
                || win::IsWindowVisible(hwnd) == 0
                || win::IsIconic(hwnd) != 0
            {
                return false;
            }
        }
        for (px, py) in region_sample_points(sx, sy, width, height) {
            if !Self::point_belongs_to_window(hwnd, px, py) {
                return false;
            }
        }
        true
    }

    pub fn virtual_screen() -> (i32, i32, i32, i32) {
        unsafe {
            (
                GetSystemMetrics(76),
                GetSystemMetrics(77),
                GetSystemMetrics(78),
                GetSystemMetrics(79),
            )
        }
    }

    fn ensure_dc(&mut self) -> bool {
        if !self.mem_dc.is_null() && !self.screen_dc.is_null() {
            return true;
        }
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                self.failed = true;
                return false;
            }
            let mem = CreateCompatibleDC(screen);
            if mem.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen);
                self.failed = true;
                return false;
            }
            self.screen_dc = screen;
            self.mem_dc = mem;
        }
        true
    }

    fn drop_bitmap(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() && !self.old_obj.is_null() {
                SelectObject(self.mem_dc, self.old_obj);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
        self.bitmap = std::ptr::null_mut();
        self.old_obj = std::ptr::null_mut();
        self.bits = std::ptr::null_mut();
        self.size = (0, 0);
    }

    fn ensure_bitmap(&mut self, width: i32, height: i32) -> bool {
        self.drop_bitmap();
        let bmi = BitmapInfo {
            header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: width,
                bi_height: -height,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0, // BI_RGB
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            colors: [0],
        };
        unsafe {
            let mut bits: *mut u8 = std::ptr::null_mut();
            let bmp = CreateDIBSection(self.screen_dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return false;
            }
            let old = SelectObject(self.mem_dc, bmp);
            self.bitmap = bmp;
            self.old_obj = old;
            self.bits = bits;
            self.size = (width, height);
        }
        true
    }

    pub fn grab(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<RgbImage> {
        if width <= 0 || height <= 0 {
            return None;
        }
        if !self.ensure_dc() {
            return None;
        }
        if self.size != (width, height) && !self.ensure_bitmap(width, height) {
            return None;
        }
        let (vs_x, vs_y, vs_w, vs_h) = Self::virtual_screen();
        let vx1 = x.max(vs_x);
        let vy1 = y.max(vs_y);
        let vx2 = (x + width).min(vs_x + vs_w);
        let vy2 = (y + height).min(vs_y + vs_h);
        if vx2 <= vx1 || vy2 <= vy1 {
            return None;
        }
        let vis_w = vx2 - vx1;
        let vis_h = vy2 - vy1;
        let partial = (vis_w, vis_h) != (width, height);
        unsafe {
            if partial {
                std::ptr::write_bytes(self.bits, 0, (width * height * 4) as usize);
            }
            let ok = BitBlt(self.mem_dc, vx1 - x, vy1 - y, vis_w, vis_h, self.screen_dc, vx1, vy1, 0x00CC0020);
            if ok == 0 {
                self.close();
                self.failed = true;
                return None;
            }
            let count = (width * height) as usize;
            let mut rgb = Vec::with_capacity(count * 3);
            let src = std::slice::from_raw_parts(self.bits, count * 4);
            for i in 0..count {
                let b = src[i * 4];
                let g = src[i * 4 + 1];
                let r = src[i * 4 + 2];
                rgb.push(r);
                rgb.push(g);
                rgb.push(b);
            }
            self.failed = false;
            RgbImage::from_raw(width as u32, height as u32, rgb)
        }
    }

    pub fn grab_region(
        &mut self,
        hwnd: Option<*mut std::ffi::c_void>,
        region: &Region,
        origin: (i32, i32),
    ) -> Option<RgbImage> {
        let sx = origin.0 + region.left;
        let sy = origin.1 + region.top;
        if let Some(hwnd) = hwnd {
            if !Self::window_region_available(hwnd, sx, sy, region.width(), region.height()) {
                self.occluded = true;
                return None;
            }
        }
        self.occluded = false;
        self.grab(sx, sy, region.width(), region.height())
    }

    pub fn close(&mut self) {
        self.drop_bitmap();
        unsafe {
            if !self.mem_dc.is_null() {
                DeleteDC(self.mem_dc);
            }
            if !self.screen_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), self.screen_dc);
            }
        }
        self.mem_dc = std::ptr::null_mut();
        self.screen_dc = std::ptr::null_mut();
    }
}

#[cfg(windows)]
impl Drop for ScreenGrabber {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(not(windows))]
pub struct ScreenGrabber {
    pub failed: bool,
    pub occluded: bool,
}

#[cfg(not(windows))]
impl ScreenGrabber {
    pub fn new() -> Self { Self { failed: false, occluded: false } }
    pub fn virtual_screen() -> (i32, i32, i32, i32) { (0, 0, 1920, 1080) }
    pub fn grab(&mut self, _x: i32, _y: i32, _width: i32, _height: i32) -> Option<RgbImage> { None }
    pub fn grab_region(
        &mut self,
        _hwnd: Option<*mut std::ffi::c_void>,
        _region: &Region,
        _origin: (i32, i32),
    ) -> Option<RgbImage> { None }
    pub fn close(&mut self) {}
}

// ---------------------------------------------------------------------------
// ChangeDetector (capture/grabber.py)
// ---------------------------------------------------------------------------

pub struct ChangeDetector {
    size: (u32, u32),
    prev: Option<GrayImage>,
}

impl ChangeDetector {
    pub fn new() -> Self {
        Self { size: (32, 32), prev: None }
    }

    pub fn changed(&mut self, image: &RgbImage) -> bool {
        let gray = image::DynamicImage::ImageRgb8(image.clone()).to_luma8();
        let thumb = image::imageops::resize(&gray, self.size.0, self.size.1, image::imageops::FilterType::Triangle);
        match &self.prev {
            None => {
                self.prev = Some(thumb);
                true
            }
            Some(prev) => {
                let same = prev.as_raw() == thumb.as_raw();
                if !same {
                    self.prev = Some(thumb);
                }
                !same
            }
        }
    }

    pub fn reset(&mut self) {
        self.prev = None;
    }
}

impl Default for ChangeDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn window_candidate_prefers_exact_and_ignores_unrelated() {
        let titles = vec![
            (1usize, "Program Manager".to_string()),
            (2usize, "Royal Quest Launcher".to_string()),
            (3usize, "Royal Quest".to_string()),
        ];
        assert_eq!(GameWindow::pick_window_candidate("Royal Quest", &titles), Some(3));
        let partial = vec![
            (1usize, "Program Manager".to_string()),
            (2usize, "Royal Quest Launcher".to_string()),
        ];
        assert_eq!(GameWindow::pick_window_candidate("Royal Quest", &partial), Some(2));
        let none = vec![(1usize, "Program Manager".to_string()), (2usize, "Блокнот".to_string())];
        assert_eq!(GameWindow::pick_window_candidate("Royal Quest", &none), None);
        assert_eq!(GameWindow::pick_window_candidate("royal quest", &titles), Some(3));
    }

    #[test]
    fn sample_points_cover_corners_edges_and_center() {
        let pts = region_sample_points(10, 20, 20, 10);
        assert_eq!(pts.len(), 9);
        assert_eq!(pts[0], (10, 20));
        assert_eq!(pts[1], (19, 20));
        assert_eq!(pts[2], (29, 20));
        assert_eq!(pts[3], (10, 24));
        assert_eq!(pts[4], (19, 24));
        assert_eq!(pts[5], (29, 24));
        assert_eq!(pts[6], (10, 29));
        assert_eq!(pts[8], (29, 29));
        let single = region_sample_points(5, 5, 1, 1);
        assert!(single.iter().all(|p| *p == (5, 5)));
    }

    fn temp_config(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_capture_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir.join("config.json")
    }

    #[test]
    fn migrates_legacy_config_and_saves_character_region() {
        let path = temp_config("legacy");
        // Старый конфиг без character: три области сохраняются, character → null.
        fs::write(
            &path,
            r#"{"game":{"window_title":"Royal Quest","client_size":[1920,1080]},
                "regions":{"chat":[1,2,300,200],"location":[4,5,160,40],"exp":[6,7,400,200]}}"#,
        )
        .unwrap();
        let mut cfg = CaptureConfig::load(path.clone());
        assert_eq!(cfg.chat(), Some(Region::new(1, 2, 300, 200)));
        assert_eq!(cfg.location(), Some(Region::new(4, 5, 160, 40)));
        assert_eq!(cfg.exp(), Some(Region::new(6, 7, 400, 200)));
        assert!(cfg.character().is_none());
        assert!(cfg.set_regions(
            cfg.chat(),
            cfg.location(),
            cfg.exp(),
            Some(Region::new(10, 20, 210, 50)),
            (1920, 1080),
        ));
        let cfg2 = CaptureConfig::load(path.clone());
        assert_eq!(cfg2.character(), Some(Region::new(10, 20, 210, 50)));
        assert_eq!(cfg2.chat(), Some(Region::new(1, 2, 300, 200)));
        let raw = read_json(&path, Value::Null);
        assert_eq!(raw["regions"]["character"]["rect"], json!([10, 20, 210, 50]));
        // Без character в новой записи область сбрасывается в null.
        let mut cfg3 = cfg2;
        assert!(cfg3.set_regions(cfg3.chat(), cfg3.location(), cfg3.exp(), None, (1920, 1080)));
        let raw3 = read_json(&path, Value::Null);
        assert!(raw3["regions"]["character"].is_null());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
===== END FILE: ui-rune/src/engine/capture.rs =====
