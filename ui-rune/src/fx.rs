//! Полноэкранный эффект дорогого дропа: data-driven слои из `effects/*.json`.
//!
//! Формат и формулы совпадают с офлайн-студией `tools/fx-studio/` (renderer.js):
//! один и тот же детерминированный RNG (`hash32`/`rnd`), одинаковые параметры слоёв
//! (`rings`, `cards`, `coins`, `sparks`, `fireworks`, `meteors`, `lightning`,
//! `confetti`, `stars`, `flash`). Встроенные эффекты зашиты в exe (`include_str!`),
//! внешние `effects/*.json` рядом с exe / в `data_dir` / `effects` их дополняют или
//! заменяют по `id`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rune::tok::TextStyle;
use rune::{Color, Cx, El, col, el, text};
use serde_json::{Map, Value as Json};

pub const EXPENSIVE: i64 = 100_000;
pub const DURATION_MS: u64 = 2_200;

/// Свободный круг в центре для падающих карт/монет (чтобы не закрывать персонажа).
const SAFE_RADIUS: f32 = 300.0;
const TAU: f32 = std::f32::consts::TAU;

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
const TEXT: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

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
    },
    Sparks {
        count: usize,
        origin_x: f32,
        origin_y: f32,
        angle_min: f32,
        angle_max: f32,
        speed_min: f32,
        speed_max: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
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
        gravity: f32,
        size_min: f32,
        size_max: f32,
        alpha: f32,
        life_ms: f32,
    },
    Meteors {
        count: usize,
        angle_deg: f32,
        speed_min: f32,
        speed_max: f32,
        length: f32,
        thickness: f32,
        color: Rgb,
        alpha: f32,
        spawn_ms: f32,
        life_ms: f32,
        trail_dots: usize,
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
        alpha: f32,
        fade: f32,
        ratio: f32,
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
        alpha: f32,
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
            width: fclamp(o, "width", 2.0, 1.0, 20.0),
            color: color_of(o, "color", GOLD),
            alpha: fclamp(o, "alpha", 0.45, 0.05, 1.0),
            stagger: fclamp(o, "stagger", 0.08, 0.0, 0.5),
        },
        "cards" => LayerKind::Cards {
            count: iclamp(o, "count", 18, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.75, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.4, 0.1, 4.0),
            size: fclamp(o, "size", 64.0, 16.0, 200.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.55, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", SAFE_RADIUS, 0.0, 800.0),
        },
        "coins" => LayerKind::Coins {
            count: iclamp(o, "count", 24, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.7, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.4, 0.1, 4.0),
            size_min: fclamp(o, "size_min", 18.0, 4.0, 120.0),
            size_max: fclamp(o, "size_max", 30.0, 4.0, 120.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.5, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", SAFE_RADIUS, 0.0, 800.0),
        },
        "sparks" => LayerKind::Sparks {
            count: iclamp(o, "count", 64, 1, 400),
            origin_x: fclamp(o, "origin_x", 0.5, 0.0, 1.0),
            origin_y: fclamp(o, "origin_y", 0.5, 0.0, 1.0),
            angle_min: fclamp(o, "angle_min", 0.0, -360.0, 360.0),
            angle_max: fclamp(o, "angle_max", 360.0, -360.0, 720.0),
            speed_min: fclamp(o, "speed_min", 300.0, 0.0, 4000.0),
            speed_max: fclamp(o, "speed_max", 1000.0, 0.0, 4000.0),
            gravity: fclamp(o, "gravity", 800.0, -3000.0, 4000.0),
            size_min: fclamp(o, "size_min", 3.0, 1.0, 40.0),
            size_max: fclamp(o, "size_max", 8.0, 1.0, 60.0),
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.847, b: 0.4 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            life_ms: fclamp(o, "life_ms", 1000.0, 50.0, 5000.0),
            spawn_ms: fclamp(o, "spawn_ms", 120.0, 0.0, 5000.0),
        },
        "fireworks" => LayerKind::Fireworks {
            bursts: iclamp(o, "bursts", 4, 1, 16),
            particles: iclamp(o, "particles", 30, 1, 160),
            burst_delay_ms: fclamp(o, "burst_delay_ms", 300.0, 20.0, 2000.0),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 1.0, g: 0.847, b: 0.4 },
                    Rgb { r: 1.0, g: 0.42, b: 0.42 },
                    Rgb { r: 0.4, g: 0.8, b: 1.0 },
                    Rgb { r: 0.533, g: 0.878, b: 0.541 },
                ],
            ),
            x_min: fclamp(o, "x_min", 0.2, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.8, 0.0, 1.0),
            y_min: fclamp(o, "y_min", 0.16, 0.0, 1.0),
            y_max: fclamp(o, "y_max", 0.48, 0.0, 1.0),
            speed_min: fclamp(o, "speed_min", 220.0, 0.0, 2000.0),
            speed_max: fclamp(o, "speed_max", 620.0, 0.0, 2000.0),
            gravity: fclamp(o, "gravity", 320.0, -1000.0, 3000.0),
            size_min: fclamp(o, "size_min", 3.0, 1.0, 40.0),
            size_max: fclamp(o, "size_max", 7.0, 1.0, 60.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            life_ms: fclamp(o, "life_ms", 1300.0, 100.0, 5000.0),
        },
        "meteors" => LayerKind::Meteors {
            count: iclamp(o, "count", 14, 1, 100),
            angle_deg: fclamp(o, "angle_deg", 32.0, -80.0, 80.0),
            speed_min: fclamp(o, "speed_min", 950.0, 50.0, 5000.0),
            speed_max: fclamp(o, "speed_max", 1500.0, 50.0, 5000.0),
            length: fclamp(o, "length", 180.0, 0.0, 800.0),
            thickness: fclamp(o, "thickness", 6.0, 1.0, 30.0),
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.847, b: 0.541 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            spawn_ms: fclamp(o, "spawn_ms", 700.0, 0.0, 5000.0),
            life_ms: fclamp(o, "life_ms", 1500.0, 100.0, 5000.0),
            trail_dots: iclamp(o, "trail_dots", 6, 2, 16),
        },
        "lightning" => LayerKind::Lightning {
            bolts: iclamp(o, "bolts", 2, 1, 8),
            waves: iclamp(o, "waves", 2, 1, 8),
            interval_ms: fclamp(o, "interval_ms", 500.0, 50.0, 2000.0),
            spawn_ms: fclamp(o, "spawn_ms", 250.0, 0.0, 1000.0),
            life_ms: fclamp(o, "life_ms", 240.0, 40.0, 1500.0),
            x_min: fclamp(o, "x_min", 0.15, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.85, 0.0, 1.0),
            y_top: fclamp(o, "y_top", 0.03, 0.0, 1.0),
            y_bottom: fclamp(o, "y_bottom", 0.72, 0.0, 1.0),
            segments: iclamp(o, "segments", 12, 3, 40),
            jitter: fclamp(o, "jitter", 90.0, 0.0, 400.0),
            thickness: fclamp(o, "thickness", 6.0, 1.0, 30.0),
            color: color_of(o, "color", Rgb { r: 0.839, g: 0.925, b: 1.0 }),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
        },
        "confetti" => LayerKind::Confetti {
            count: iclamp(o, "count", 80, 1, 400),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 0.949, g: 0.788, b: 0.329 },
                    Rgb { r: 1.0, g: 0.42, b: 0.42 },
                    Rgb { r: 0.4, g: 0.8, b: 1.0 },
                    Rgb { r: 0.533, g: 0.878, b: 0.541 },
                    Rgb { r: 1.0, g: 0.624, b: 0.953 },
                    Rgb { r: 1.0, g: 1.0, b: 1.0 },
                ],
            ),
            size_min: fclamp(o, "size_min", 7.0, 2.0, 60.0),
            size_max: fclamp(o, "size_max", 16.0, 2.0, 80.0),
            speed_min: fclamp(o, "speed_min", 0.55, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.1, 0.1, 4.0),
            sway_px: fclamp(o, "sway_px", 40.0, 0.0, 300.0),
            sway_cycles: fclamp(o, "sway_cycles", 2.0, 0.0, 10.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.5, 0.0, 1.0),
            ratio: fclamp(o, "ratio", 0.55, 0.1, 3.0),
        },
        "stars" => LayerKind::Stars {
            count: iclamp(o, "count", 42, 1, 300),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 1.0, g: 1.0, b: 1.0 },
                    Rgb { r: 1.0, g: 0.914, b: 0.659 },
                    Rgb { r: 0.949, g: 0.788, b: 0.329 },
                    Rgb { r: 0.812, g: 0.91, b: 1.0 },
                ],
            ),
            size_min: fclamp(o, "size_min", 5.0, 2.0, 60.0),
            size_max: fclamp(o, "size_max", 14.0, 2.0, 100.0),
            spawn_ms: fclamp(o, "spawn_ms", 900.0, 0.0, 5000.0),
            life_ms: fclamp(o, "life_ms", 800.0, 50.0, 5000.0),
            x_min: fclamp(o, "x_min", 0.05, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.95, 0.0, 1.0),
            y_min: fclamp(o, "y_min", 0.08, 0.0, 1.0),
            y_max: fclamp(o, "y_max", 0.85, 0.0, 1.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
        },
        "flash" => LayerKind::Flash {
            color: color_of(o, "color", Rgb { r: 1.0, g: 1.0, b: 1.0 }),
            alpha: fclamp(o, "alpha", 0.35, 0.02, 1.0),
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

fn dot(key: String, x: f32, y: f32, radius: f32, c: Rgb, alpha: f32) -> El {
    let a = alpha.clamp(0.0, 1.0);
    let r = radius.max(0.3);
    el()
        .key(key)
        .absolute(x - r, y - r)
        .w(r * 2.0)
        .h(r * 2.0)
        .radius(r)
        .fill(rgba(c, a))
}

fn rect(key: String, x: f32, y: f32, w: f32, h: f32, radius: f32, c: Rgb, alpha: f32) -> El {
    let a = alpha.clamp(0.0, 1.0);
    el()
        .key(key)
        .absolute(x, y)
        .w(w.max(0.5))
        .h(h.max(0.5))
        .radius(radius.max(0.0))
        .fill(rgba(c, a))
}

fn palette_color(palette: &[Rgb], r: f32) -> Rgb {
    if palette.is_empty() {
        return GOLD;
    }
    let idx = ((r * palette.len() as f32).floor() as isize).rem_euclid(palette.len() as isize) as usize;
    palette[idx]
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

    /// Запускает эффект(ы) по строке `kind` (id через запятую); `false` — сумма ниже порога.
    /// Новый дроп добавляется к текущим, а не сбрасывает их.
    pub fn trigger(&mut self, name: &str, total: i64, kind: &str) -> bool {
        if total < self.threshold {
            return false;
        }
        let now = Instant::now();
        self.bursts
            .retain(|b| b.started.elapsed() < Duration::from_millis(b.active_ms));
        let effects = resolve_kind(kind);
        let effect_max = effects.iter().map(|e| e.duration_ms).max().unwrap_or(0);
        let base = self.duration_ms.max(effect_max);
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
        draw_layer_ms(&mut out, &layer.kind, local, p, w, h, seed, &lpref, density);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_layer_ms(out: &mut Vec<El>, kind: &LayerKind, local_ms: u64, p: f32, w: f32, h: f32, seed: u32, prefix: &str, share: f32) {
    match kind {
        LayerKind::Rings { count, start_radius, end_radius, width, color, alpha, stagger } => {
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
                out.push(
                    col()
                        .key(format!("fx-{prefix}-ring-{i}"))
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .items_center()
                        .justify_center()
                        .child(
                            el()
                                .w(diameter)
                                .h(diameter)
                                .radius(diameter / 2.0)
                                .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
                                .border_sides([*width; 4], rgba(*color, a)),
                        ),
                );
            }
        }
        LayerKind::Cards { count, speed_min, speed_max, size, alpha, fade, safe_radius } => {
            let n = share_count(*count, share, 4);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 4 + 1);
                let r2 = rnd(seed, iu * 4 + 2);
                let r3 = rnd(seed, iu * 4 + 3);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r3);
                let x = 10.0 + r1 * (w - size - 26.0);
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
                out.push(
                    el()
                        .key(format!("fx-{prefix}-card-{i}"))
                        .absolute(x, y)
                        .w(*size)
                        .h(*size)
                        .radius((size * 0.1).clamp(2.0, 10.0))
                        .pixels(crate::assets::card())
                        .opacity(a),
                );
            }
        }
        LayerKind::Coins { count, speed_min, speed_max, size_min, size_max, alpha, fade, safe_radius } => {
            let n = share_count(*count, share, 5);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 5 + 1);
                let r2 = rnd(seed, iu * 5 + 2);
                let r3 = rnd(seed, iu * 5 + 3);
                let r4 = rnd(seed, iu * 5 + 4);
                let size = size_min + r3 * (size_max - size_min);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let x = 10.0 + r1 * (w - size - 20.0);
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
                out.push(
                    el()
                        .key(format!("fx-{prefix}-coin-{i}"))
                        .absolute(x, y)
                        .w(size)
                        .h(size)
                        .pixels(crate::assets::gold())
                        .opacity(a),
                );
            }
        }
        LayerKind::Sparks {
            count,
            origin_x,
            origin_y,
            angle_min,
            angle_max,
            speed_min,
            speed_max,
            gravity,
            size_min,
            size_max,
            color,
            alpha,
            life_ms,
            spawn_ms,
        } => {
            let n = share_count(*count, share, 1);
            let ox = origin_x * w;
            let oy = origin_y * h;
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let ang = (angle_min + r2 * (angle_max - angle_min)).to_radians();
                let v = speed_min + r3 * (speed_max - speed_min);
                let x = ox + ang.cos() * v * sec;
                let y = oy + ang.sin() * v * sec + 0.5 * gravity * sec * sec;
                let size = size_min + r4 * (size_max - size_min);
                let a = ((1.0 - dt / life_ms) * alpha).clamp(0.0, 1.0);
                out.push(dot(format!("fx-{prefix}-spark-{i}"), x, y, size / 2.0, *color, a));
            }
        }
        LayerKind::Fireworks {
            bursts,
            particles,
            burst_delay_ms,
            colors,
            x_min,
            x_max,
            y_min,
            y_max,
            speed_min,
            speed_max,
            gravity,
            size_min,
            size_max,
            alpha,
            life_ms,
        } => {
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
                let sec = age / 1000.0;
                for k in 0..per {
                    let ib = bu * 100_003 + (k as u32) * 5 + 11;
                    let r1 = rnd(seed, ib);
                    let r2 = rnd(seed, ib + 1);
                    let r3 = rnd(seed, ib + 2);
                    let r4 = rnd(seed, ib + 3);
                    let ang = r1 * TAU;
                    let v = speed_min + r2 * (speed_max - speed_min);
                    let x = cx + ang.cos() * v * sec;
                    let y = cy + ang.sin() * v * sec + 0.5 * gravity * sec * sec;
                    let size = size_min + r3 * (size_max - size_min);
                    let a = ((1.0 - age / life_ms) * alpha).clamp(0.0, 1.0) * (0.75 + 0.25 * r4);
                    out.push(dot(format!("fx-{prefix}-fw-{b}-{k}"), x, y, size / 2.0, color, a));
                }
            }
        }
        LayerKind::Meteors {
            count,
            angle_deg,
            speed_min,
            speed_max,
            length,
            thickness,
            color,
            alpha,
            spawn_ms,
            life_ms,
            trail_dots,
        } => {
            let n = share_count(*count, share, 1);
            let a = angle_deg.to_radians();
            let (dx, dy) = (a.sin(), a.cos());
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r5 = rnd(seed, iu * 6 + 5);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let v = speed_min + r2 * (speed_max - speed_min);
                let x0 = r3 * (w + 0.6 * w) - 0.3 * w;
                let y0 = -length - 20.0;
                let x = x0 + dx * v * sec;
                let y = y0 + dy * v * sec;
                if x < -length || x > w + length || y > h + length {
                    continue;
                }
                let dots = (*trail_dots).max(2);
                let life_a = (1.0 - dt / life_ms).clamp(0.0, 1.0);
                for q in 0..dots {
                    let f = q as f32 / (dots - 1) as f32;
                    let px = x - dx * f * length;
                    let py = y - dy * f * length;
                    let size = thickness * (1.0 - 0.65 * f);
                    let al = (life_a * (1.0 - 0.75 * f) * alpha).clamp(0.0, 1.0) * (0.7 + 0.3 * r5);
                    out.push(dot(format!("fx-{prefix}-meteor-{i}-{q}"), px, py, size / 2.0, *color, al));
                }
            }
        }
        LayerKind::Lightning {
            bolts,
            waves,
            interval_ms,
            spawn_ms,
            life_ms,
            x_min,
            x_max,
            y_top,
            y_bottom,
            segments,
            jitter,
            thickness,
            color,
            alpha,
        } => {
            let n = (*segments).max(3);
            for wi in 0..*waves {
                let wave_start = wi as f32 * interval_ms;
                for bi in 0..*bolts {
                    let idx = (wi as u32) * 1000 + (bi as u32) * 37;
                    let r1 = rnd(seed, idx + 1);
                    let r2 = rnd(seed, idx + 2);
                    let start = wave_start + r1 * spawn_ms;
                    let dt = local_ms as f32 - start;
                    if dt < 0.0 || dt >= *life_ms {
                        continue;
                    }
                    let phase = dt / life_ms;
                    let base_x = (x_min + r2 * (x_max - x_min)) * w;
                    let y0 = y_top * h;
                    let y1 = y_bottom * h;
                    let mut verts: Vec<(f32, f32)> = Vec::with_capacity(n + 1);
                    for k in 0..=n {
                        let fr = k as f32 / n as f32;
                        let env = (std::f32::consts::PI * fr).sin();
                        let j = (rnd(seed, idx * 53 + (k as u32) * 3 + 5) - 0.5) * 2.0 * jitter * env;
                        verts.push((base_x + j, y0 + (y1 - y0) * fr));
                    }
                    let a = ((1.0 - phase) * alpha).clamp(0.0, 1.0);
                    for k in 0..n {
                        let (ax, ay) = verts[k];
                        let (bx, by) = verts[k + 1];
                        for sub in 0..3 {
                            let f = sub as f32 / 3.0;
                            let x = ax + (bx - ax) * f;
                            let y = ay + (by - ay) * f;
                            let frac = ((k as f32 + f) / n as f32).clamp(0.0, 1.0);
                            let beat = (std::f32::consts::PI * frac).sin();
                            let radius = (thickness / 2.0) * (0.55 + 0.45 * beat);
                            out.push(dot(
                                format!("fx-{prefix}-bolt-{wi}-{bi}-{k}-{sub}"),
                                x,
                                y,
                                radius,
                                *color,
                                a,
                            ));
                        }
                    }
                }
            }
        }
        LayerKind::Confetti {
            count,
            colors,
            size_min,
            size_max,
            speed_min,
            speed_max,
            sway_px,
            sway_cycles,
            alpha,
            fade,
            ratio,
        } => {
            let n = share_count(*count, share, 2);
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
                let sway = ((p * sway_cycles + r5) * TAU).sin() * sway_px;
                let x = 10.0 + r1 * (w - size - 20.0) + sway;
                let y = -30.0 + phase * (h + 60.0);
                let sw = size;
                let sh = (size * ratio).max(2.0);
                let color = palette_color(colors, r6);
                let a = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                out.push(rect(format!("fx-{prefix}-conf-{i}"), x, y, sw, sh, (sw / 4.0).min(2.0), color, a));
            }
        }
        LayerKind::Stars {
            count,
            colors,
            size_min,
            size_max,
            spawn_ms,
            life_ms,
            x_min,
            x_max,
            y_min,
            y_max,
            alpha,
        } => {
            let n = share_count(*count, share, 1);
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
                let local = dt / life_ms;
                let x = (x_min + r2 * (x_max - x_min)) * w;
                let y = (y_min + r3 * (y_max - y_min)) * h;
                let full = size_min + r4 * (size_max - size_min);
                let scale = (std::f32::consts::PI * local).sin();
                let arm = full * scale;
                if arm < 0.5 {
                    continue;
                }
                let th = (full * 0.22).max(1.5);
                let color = palette_color(colors, r5);
                let a = (scale * alpha).clamp(0.0, 1.0);
                out.push(rect(format!("fx-{prefix}-star-{i}-h"), x - arm, y - th / 2.0, arm * 2.0, th, th / 2.0, color, a));
                out.push(rect(format!("fx-{prefix}-star-{i}-v"), x - th / 2.0, y - arm, th, arm * 2.0, th / 2.0, color, a));
            }
        }
        LayerKind::Flash { color, alpha, fade_p } => {
            let u = (p / fade_p.max(0.0001)).clamp(0.0, 1.0);
            let a = alpha * (1.0 - u) * (1.0 - u);
            if a <= 0.004 {
                return;
            }
            out.push(
                el()
                    .key(format!("fx-{prefix}-flash"))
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
    let mut root = col().key("fx-root").w_full().h_full();
    for (bi, burst) in active.iter().enumerate() {
        let elapsed = burst.started.elapsed().as_millis() as u64;
        let base_seed = burst.seed as u32;
        for (ei, eff) in burst.effects.iter().enumerate() {
            let eff_seed = effect_seed(base_seed, ei);
            let prefix = format!("b{bi}e{ei}");
            for el in effect_elements(eff, elapsed, w, h, eff_seed, share, burst.intensity, &prefix) {
                root.push_child(el);
            }
        }
    }
    let p = latest.progress().unwrap_or(0.0);
    let fade = (1.0 - p).powf(1.6);
    let card_alpha = (fade * 2.2).min(1.0);
    let banner_size = 46.0 + ease_out_cubic((p * 3.0).min(1.0)) * 18.0;
    let (_, screen_h) = screen();
    root.push_child(
        col()
            .key("fx-banner")
            .absolute(0.0, (screen_h * 0.18).max(32.0))
            .w_full()
            .items_center()
            .gap(6.0)
            .child(
                text("ДОРОГОЙ ДРОП")
                    .font(TextStyle::new(13.0, 700.0).tracking(1.6))
                    .color(Color { r: GOLD.r, g: GOLD.g, b: GOLD.b, a: card_alpha }),
            )
            .child(
                text(format!("+{}", money(latest.total)))
                    .font(TextStyle::new(banner_size, 800.0).features("'tnum' 1"))
                    .color(Color { r: TEXT.r, g: TEXT.g, b: TEXT.b, a: card_alpha }),
            )
            .child(
                text(latest.name.clone())
                    .font(TextStyle::new(20.0, 600.0))
                    .color(Color { r: TEXT.r, g: TEXT.g, b: TEXT.b, a: card_alpha }),
            )
            .child(
                col()
                    .key("fx-plate")
                    .w(520.0)
                    .h(2.0)
                    .radius(1.0)
                    .fill(Color { r: GOLD.r, g: GOLD.g, b: GOLD.b, a: card_alpha * 0.7 }),
            ),
    );
    root
}

fn money(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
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
                .map(|&t| effect_elements(&eff, t, 1920.0, 1080.0, 12345, 1.0, intensity, "b0").len())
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
        for id in ["rings", "cards", "coins", "sparks", "fireworks", "meteors", "lightning", "confetti", "stars", "flash"] {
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
            for t in [0u64, 150, 600, 1100, eff.duration_ms.saturating_sub(50)] {
                let els = effect_elements(eff, t, 1920.0, 1080.0, 12345, 1.0, 1.0, "b0");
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
        let a = effect_elements(&eff, 300, 1920.0, 1080.0, 777, 1.0, 1.0, "x");
        let b = effect_elements(&eff, 300, 1920.0, 1080.0, 777, 1.0, 1.0, "x");
        assert_eq!(a.len(), b.len());
        assert!(!a.is_empty());
    }

    #[test]
    fn layer_with_delay_past_duration_is_skipped() {
        let raw: Json = serde_json::from_str(
            r#"{"id":"late","name":"Поздний","duration_ms":1000,
                "layers":[{"type":"flash","delay_ms":1000,"alpha":1.0},
                          {"type":"stars","delay_ms":500,"count":1,"spawn_ms":0,"life_ms":1000,
                           "size_min":10,"size_max":10,"x_min":0.5,"x_max":0.5,"y_min":0.5,"y_max":0.5}]}"#,
        )
        .unwrap();
        let eff = parse_effect(&raw, "late", "late").unwrap();
        assert!(effect_elements(&eff, 0, 1920.0, 1080.0, 1, 1.0, 1.0, "p").is_empty());
        // Слой stars (delay 500) виден после 500 (две полоски креста); flash с
        // delay == duration не рисуется никогда (в т.ч. на 999 мс).
        let at_600 = effect_elements(&eff, 600, 1920.0, 1080.0, 1, 1.0, 1.0, "p");
        assert_eq!(at_600.len(), 2);
        let at_999 = effect_elements(&eff, 999, 1920.0, 1080.0, 1, 1.0, 1.0, "p");
        assert_eq!(at_999.len(), 2);
    }
}
