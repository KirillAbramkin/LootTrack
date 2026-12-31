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
    /// Количество предмета в дропе (для «Название ×N» в карточке).
    pub quantity: i64,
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
    /// Показывать ли карточку уведомления о дропе (`fx.card_enabled`).
    pub card_enabled: bool,
    /// Показывать ли цену в карточке (`fx.card_show_price`).
    pub card_show_price: bool,
    /// Режим «только карточка»: окно FX размером с карточку, без полноэкранных частиц.
    pub card_only: bool,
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
            card_enabled: true,
            card_show_price: true,
            card_only: false,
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

    /// Включает/выключает карточку уведомления о дропе (`fx.card_enabled`).
    pub fn set_card_enabled(&mut self, enabled: bool) {
        self.card_enabled = enabled;
    }

    /// Показывать ли цену в карточке (`fx.card_show_price`).
    pub fn set_card_show_price(&mut self, show: bool) {
        self.card_show_price = show;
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
        self.trigger_full(name, total, 1, kind, category, thanks)
    }

    /// Полный запуск с количеством предмета (`×N` в карточке). `kind = "none"`/пусто —
    /// бёрст без полноэкранных частиц (только карточка/плашки).
    pub fn trigger_full(
        &mut self,
        name: &str,
        total: i64,
        quantity: i64,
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
            quantity: quantity.max(1),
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
    if s.fx.card_only {
        let mut root = col().key("fx-root").w_full().h_full();
        if let Some(card) = drop_card_local(latest, &s.fx) {
            root.push_child(card);
        }
        return root;
    }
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
const BANNER_W: f32 = 460.0;
const BANNER_H: f32 = 72.0;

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

/// `kind` без полноэкранных частиц (`none`/пусто) — режим «только карточка».
pub fn kind_has_no_effects(kind: &str) -> bool {
    let k = kind.trim();
    k.is_empty() || k.eq_ignore_ascii_case("none")
}

/// Прямоугольник окна FX в координатах монитора `(x, y, w, h)`:
/// в режиме «только карточка» — размер/позиция карточки (по `banner_layout`),
/// в обычном режиме — весь монитор.
pub fn fx_window_rect(
    card_only: bool,
    mon_w: f32,
    mon_h: f32,
    scale: f32,
    offset_x: f32,
    offset_y: f32,
) -> (i32, i32, u32, u32) {
    let mw = mon_w.max(1.0);
    let mh = mon_h.max(1.0);
    if !card_only {
        return (0, 0, mw.round() as u32, mh.round() as u32);
    }
    let mut fx = FxState::default();
    fx.set_card_transform(scale, offset_x, offset_y);
    let l = banner_layout(mw, mh, &fx);
    (
        l.x.round() as i32,
        l.y.round() as i32,
        l.w.ceil().max(1.0) as u32,
        l.h.ceil().max(1.0) as u32,
    )
}

/// Подпись количества в карточке дропа: «×N» (всегда, даже для 1).
pub fn drop_qty_label(quantity: i64) -> String {
    format!("×{}", quantity.max(1))
}

/// Подпись цены в карточке дропа: «19 800 зол.».
pub fn drop_price_label(total: i64) -> String {
    format!("{} зол.", crate::hud::money(total))
}

/// Содержимое компактной карточки дропа: `[сундук-мимик] [иконка] [название ×N]`,
/// под названием — цена (если включена настройкой `fx.card_show_price`).
fn drop_card_body(latest: &FxBurst, fx: &FxState, scale: f32, alpha: f32) -> El {
    let icon = banner_icon(latest.category.as_deref(), &latest.effects);
    let item_px = crate::item_icons::icon_for(&latest.name);
    let px = item_px.unwrap_or_else(|| banner_pixels(icon));
    let (iw, ih) = px.size();
    let ratio = iw as f32 / ih.max(1) as f32;
    let (bw, bh) = if ratio >= 1.0 { (34.0, 34.0 / ratio) } else { (34.0 * ratio, 34.0) };

    let panel = Color { r: 0.006, g: 0.008, b: 0.014, a: 0.92 };
    let gold_top = Color { r: 0.72, g: 0.50, b: 0.15, a: 0.85 };
    let gold_bottom = Color { r: 0.33, g: 0.23, b: 0.06, a: 0.85 };
    let name_color = Color { r: 0.88, g: 0.84, b: 0.70, a: 1.0 };
    let gold_text = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 1.0 };
    let price_color = Color { r: 0.46, g: 0.40, b: 0.24, a: 1.0 };

    let mut info = col()
        .key("drop-info")
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .justify_center()
        .child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(
                    text(latest.name.clone())
                        .key("drop-name")
                        .font(TextStyle::new(19.0, 700.0))
                        .color(name_color)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(
                    text(drop_qty_label(latest.quantity))
                        .key("drop-qty")
                        .font(TextStyle::new(19.0, 700.0))
                        .color(gold_text),
                ),
        );
    if fx.card_show_price {
        info = info.child(
            text(drop_price_label(latest.total))
                .key("drop-price")
                .font(TextStyle::new(12.0, 600.0))
                .color(price_color),
        );
    }
    row()
        .key("fx-drop-card")
        .w(BANNER_W)
        .h(BANNER_H)
        .padding(10.0)
        .gap(10.0)
        .items_center()
        .radius(12.0)
        .fill(panel)
        .border_gradient(1.0, gold_top, gold_bottom)
        .scale(scale)
        .opacity(alpha)
        .child(
            el()
                .key("drop-mimic")
                .w(44.0)
                .h(44.0)
                .pixels(crate::assets::royal_logo()),
        )
        .child(el().key("drop-icon").w(bw).h(bh).pixels(px))
        .child(info)
}

/// Карточка дропа в полноэкранном окне FX (верхняя часть экрана, центр свободен).
fn drop_card(latest: &FxBurst, w: f32, h: f32, fx: &FxState) -> Option<El> {
    if !fx.card_enabled {
        return None;
    }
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
    // Центр layout-бокса BANNER_W×BANNER_H ставим в `cy`; `.scale(scale)` сохраняет центр.
    let y_top = cy - BANNER_H / 2.0;
    let alpha = ((1.0 - p) * 2.4).clamp(0.0, 1.0);
    let card = drop_card_body(latest, fx, scale, alpha);
    Some(
        col().key("fx-banner")
            .absolute(cx - w / 2.0, y_top)
            .w_full()
            .items_center()
            .child(card),
    )
}

/// Карточка в режиме «только карточка»: окно FX уже размером с карточку,
/// рисуем её в локальных координатах окна (без полноэкранных координат).
fn drop_card_local(latest: &FxBurst, fx: &FxState) -> Option<El> {
    if !fx.card_enabled {
        return None;
    }
    let active_ms = latest.active_ms.max(1);
    let elapsed_ms = latest.started.elapsed().as_millis() as u64;
    let p = (elapsed_ms as f32 / active_ms as f32).clamp(0.0, 1.0);
    if p >= 1.0 {
        return None;
    }
    let alpha = ((1.0 - p) * 2.4).clamp(0.0, 1.0);
    let scale = fx.card_scale;
    let card = drop_card_body(latest, fx, scale, alpha);
    // `.scale(scale)` масштабирует вокруг центра бокса: сдвигаем бокс так, чтобы
    // видимая карточка ровно занимала окно BANNER_W*scale × BANNER_H*scale.
    let ox = BANNER_W * (scale - 1.0) / 2.0;
    let oy = BANNER_H * (scale - 1.0) / 2.0;
    Some(el().key("fx-banner").absolute(ox, oy).child(card))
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
        assert_eq!((base.w, base.h), (BANNER_W, BANNER_H));
        assert_eq!((base.w, base.h), (460.0, 72.0));
        assert_eq!(base.x, (1920.0 - 460.0) / 2.0);
        assert_eq!(base.y, 108.0);
        // Масштаб 50% — видимая карточка 230×36, центрируется по X.
        fx.set_card_transform(0.5, 0.0, 0.0);
        let small = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!((small.w, small.h), (230.0, 36.0));
        assert_eq!(small.x, (1920.0 - 230.0) / 2.0);
        // Смещение сдвигает карточку, но не выпускает за экран.
        fx.set_card_transform(1.0, 200.0, -40.0);
        let moved = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!(moved.x, (1920.0 - 460.0) / 2.0 + 200.0);
        assert_eq!(moved.y, 108.0 - 40.0);
        fx.set_card_transform(1.0, -5000.0, 5000.0);
        let clamped = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!(clamped.x, 8.0);
        assert_eq!(clamped.y, 1080.0 - 72.0 - 8.0);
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
            let half_h = BANNER_H / 2.0 * scale;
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
        let half_h = BANNER_H / 2.0 * scale;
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
        assert_eq!(layout.w, 230.0);
        assert!((fo.1 - (layout.y + 36.0)).abs() < 1e-3);
        // Рендер с origin и без него не падает и не пуст (smoke).
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "coin_fountain")
            .expect("встроенный coin_fountain");
        let with_origin = effect_elements(&eff, 400, 1920.0, 1080.0, 3, 1.0, 1.0, "b0", Some(fo));
        let centered = effect_elements(&eff, 400, 1920.0, 1080.0, 3, 1.0, 1.0, "b0", None);
        assert!(!with_origin.is_empty() && !centered.is_empty());
    }

    #[test]
    fn drop_quantity_and_card_toggles() {
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        assert!(fx.trigger_full("Морион", 19_800, 3, "cards", Some("Трофей"), &[]));
        assert_eq!(fx.bursts.last().unwrap().quantity, 3);
        assert_eq!(drop_qty_label(3), "×3");
        assert_eq!(drop_qty_label(0), "×1");
        assert_eq!(drop_price_label(19_800), "19 800 зол.");
        let card = drop_card(fx.bursts.last().unwrap(), 1920.0, 1080.0, &fx).expect("карточка");
        assert_eq!(card.key_ref(), Some("fx-banner"));
        let body = drop_card_body(fx.bursts.last().unwrap(), &fx, 1.0, 1.0);
        assert_eq!(body.key_ref(), Some("fx-drop-card"));
        // Выключенная карточка не рисуется (ни в полном, ни в карточном режиме).
        fx.set_card_enabled(false);
        assert!(drop_card(fx.bursts.last().unwrap(), 1920.0, 1080.0, &fx).is_none());
        assert!(drop_card_local(fx.bursts.last().unwrap(), &fx).is_none());
        fx.set_card_enabled(true);
        assert!(drop_card_local(fx.bursts.last().unwrap(), &fx).is_some());
        // Только карточка: kind none/пусто — без полноэкранных эффектов.
        assert!(kind_has_no_effects("none") && kind_has_no_effects(" ") && !kind_has_no_effects("cards"));
        assert!(fx.trigger_full("Жареная крыса", 200, 8, "none", None, &[]));
        let b = fx.bursts.last().unwrap();
        assert!(b.effects.is_empty());
        assert_eq!(b.quantity, 8);
        // Цена опциональна.
        fx.set_card_show_price(false);
        assert!(!fx.card_show_price);
    }

    #[test]
    fn fx_window_rect_card_only_uses_card_size() {
        let (x, y, w, h) = fx_window_rect(false, 1920.0, 1080.0, 1.0, 0.0, 0.0);
        assert_eq!((x, y, w, h), (0, 0, 1920, 1080));
        let (x, y, w, h) = fx_window_rect(true, 1920.0, 1080.0, 1.0, 0.0, 0.0);
        assert_eq!((x, y, w, h), (730, 108, 460, 72));
        let (x, y, w, h) = fx_window_rect(true, 1920.0, 1080.0, 0.5, 0.0, 0.0);
        assert_eq!((x, y, w, h), (845, 108, 230, 36));
        // Смещение учитывается и не выпускает окно за монитор.
        let (x, _, w, _) = fx_window_rect(true, 1920.0, 1080.0, 1.0, -5000.0, 0.0);
        assert_eq!((x, w), (8, 460));
    }
}
