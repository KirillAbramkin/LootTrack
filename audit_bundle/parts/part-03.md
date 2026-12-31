<!-- LootTrack audit bundle: ЧАСТЬ 3 из 15. Не отвечай, пока не получишь все части и промт. -->


===== FILE: ui-rune/src/assets.rs (342 lines, 14076 bytes) =====
//! Встроенные игровые иконки: золото и карта (RGBA из build.rs).

use std::sync::LazyLock;

use rune::Pixels;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

static GOLD: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::GOLD_W,
        generated::GOLD_H,
        generated::GOLD_RGBA.to_vec(),
    )
});

static CARD: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::CARD_W,
        generated::CARD_H,
        generated::CARD_RGBA.to_vec(),
    )
});

static TROPHY: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::TROPHY_W,
        generated::TROPHY_H,
        generated::TROPHY_RGBA.to_vec(),
    )
});

/// Корона «Зала славы» (88×73, прозрачный фон) — перед никами поддержавших.
static HALL_CROWN: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::HALL_CROWN_W,
        generated::HALL_CROWN_H,
        generated::HALL_CROWN_RGBA.to_vec(),
    )
});

static ITEMS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::ITEMS_W,
        generated::ITEMS_H,
        generated::ITEMS_RGBA.to_vec(),
    )
});

static EXP: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::EXP_W,
        generated::EXP_H,
        generated::EXP_RGBA.to_vec(),
    )
});

static GEAR: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::GEAR_W,
        generated::GEAR_H,
        generated::GEAR_RGBA.to_vec(),
    )
});

static CONSUMABLE: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::CONSUMABLE_W,
        generated::CONSUMABLE_H,
        generated::CONSUMABLE_RGBA.to_vec(),
    )
});

static RESOURCE: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::RESOURCE_W,
        generated::RESOURCE_H,
        generated::RESOURCE_RGBA.to_vec(),
    )
});

static UNKNOWN: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::UNKNOWN_W,
        generated::UNKNOWN_H,
        generated::UNKNOWN_RGBA.to_vec(),
    )
});

static SETTINGS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::SETTINGS_W,
        generated::SETTINGS_H,
        generated::SETTINGS_RGBA.to_vec(),
    )
});

static PRICES: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::PRICES_W,
        generated::PRICES_H,
        generated::PRICES_RGBA.to_vec(),
    )
});

static RESET: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::RESET_W,
        generated::RESET_H,
        generated::RESET_RGBA.to_vec(),
    )
});

static ANALYTICS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::ANALYTICS_W,
        generated::ANALYTICS_H,
        generated::ANALYTICS_RGBA.to_vec(),
    )
});

macro_rules! embedded_asset {
    ($static_name:ident, $fn_name:ident, $w:ident, $h:ident, $rgba:ident) => {
        static $static_name: LazyLock<Pixels> = LazyLock::new(|| {
            Pixels::from_rgba(generated::$w, generated::$h, generated::$rgba.to_vec())
        });

        pub fn $fn_name() -> &'static Pixels {
            &$static_name
        }
    };
}

embedded_asset!(PLAY_BTN, play_btn, PLAY_BTN_W, PLAY_BTN_H, PLAY_BTN_RGBA);
embedded_asset!(PAUSE_BTN, pause_btn, PAUSE_BTN_W, PAUSE_BTN_H, PAUSE_BTN_RGBA);
embedded_asset!(TIME, time, TIME_W, TIME_H, TIME_RGBA);
embedded_asset!(ROYAL_FRAME_VERTICAL, royal_frame_vertical, ROYAL_FRAME_VERTICAL_W, ROYAL_FRAME_VERTICAL_H, ROYAL_FRAME_VERTICAL_RGBA);
embedded_asset!(ROYAL_FRAME_COMPACT_VERTICAL, royal_frame_compact_vertical, ROYAL_FRAME_COMPACT_VERTICAL_W, ROYAL_FRAME_COMPACT_VERTICAL_H, ROYAL_FRAME_COMPACT_VERTICAL_RGBA);
embedded_asset!(ROYAL_HEADER_BAR, royal_header_bar, ROYAL_HEADER_BAR_W, ROYAL_HEADER_BAR_H, ROYAL_HEADER_BAR_RGBA);
embedded_asset!(ROYAL_HEADER_MINI, royal_header_mini, ROYAL_HEADER_MINI_W, ROYAL_HEADER_MINI_H, ROYAL_HEADER_MINI_RGBA);
embedded_asset!(ROYAL_TABLE_VERTICAL, royal_table_vertical, ROYAL_TABLE_VERTICAL_W, ROYAL_TABLE_VERTICAL_H, ROYAL_TABLE_VERTICAL_RGBA);
embedded_asset!(ROYAL_TABLE_COMPACT_VERTICAL, royal_table_compact_vertical, ROYAL_TABLE_COMPACT_VERTICAL_W, ROYAL_TABLE_COMPACT_VERTICAL_H, ROYAL_TABLE_COMPACT_VERTICAL_RGBA);
embedded_asset!(ROYAL_DIVIDER_COMPACT, royal_divider_compact, ROYAL_DIVIDER_COMPACT_W, ROYAL_DIVIDER_COMPACT_H, ROYAL_DIVIDER_COMPACT_RGBA);
embedded_asset!(ROYAL_LOGO, royal_logo, ROYAL_LOGO_W, ROYAL_LOGO_H, ROYAL_LOGO_RGBA);
embedded_asset!(ROYAL_SLOT20, royal_slot20, ROYAL_SLOT20_W, ROYAL_SLOT20_H, ROYAL_SLOT20_RGBA);
embedded_asset!(ROYAL_SLOT22, royal_slot22, ROYAL_SLOT22_W, ROYAL_SLOT22_H, ROYAL_SLOT22_RGBA);
embedded_asset!(ROYAL_SLOT24, royal_slot24, ROYAL_SLOT24_W, ROYAL_SLOT24_H, ROYAL_SLOT24_RGBA);
embedded_asset!(ROYAL_SLOT26, royal_slot26, ROYAL_SLOT26_W, ROYAL_SLOT26_H, ROYAL_SLOT26_RGBA);
embedded_asset!(ROYAL_SLOT28, royal_slot28, ROYAL_SLOT28_W, ROYAL_SLOT28_H, ROYAL_SLOT28_RGBA);
embedded_asset!(ROYAL_SLOT32, royal_slot32, ROYAL_SLOT32_W, ROYAL_SLOT32_H, ROYAL_SLOT32_RGBA);
embedded_asset!(ROYAL_BTN_PAUSE_RED_LG, royal_btn_pause_red_lg, ROYAL_BTN_PAUSE_RED_LG_W, ROYAL_BTN_PAUSE_RED_LG_H, ROYAL_BTN_PAUSE_RED_LG_RGBA);
embedded_asset!(ROYAL_BTN_PLAY_GREEN_LG, royal_btn_play_green_lg, ROYAL_BTN_PLAY_GREEN_LG_W, ROYAL_BTN_PLAY_GREEN_LG_H, ROYAL_BTN_PLAY_GREEN_LG_RGBA);
embedded_asset!(ROYAL_BTN_PAUSE_RED_SM, royal_btn_pause_red_sm, ROYAL_BTN_PAUSE_RED_SM_W, ROYAL_BTN_PAUSE_RED_SM_H, ROYAL_BTN_PAUSE_RED_SM_RGBA);
embedded_asset!(ROYAL_BTN_PLAY_GREEN_SM, royal_btn_play_green_sm, ROYAL_BTN_PLAY_GREEN_SM_W, ROYAL_BTN_PLAY_GREEN_SM_H, ROYAL_BTN_PLAY_GREEN_SM_RGBA);
embedded_asset!(ROYAL_RIBBON_PAUSE, royal_ribbon_pause, ROYAL_RIBBON_PAUSE_W, ROYAL_RIBBON_PAUSE_H, ROYAL_RIBBON_PAUSE_RGBA);
embedded_asset!(ROYAL_RIBBON_PAUSE_SMALL, royal_ribbon_pause_small, ROYAL_RIBBON_PAUSE_SMALL_W, ROYAL_RIBBON_PAUSE_SMALL_H, ROYAL_RIBBON_PAUSE_SMALL_RGBA);
embedded_asset!(ROYAL_ICON_COLLAPSE, royal_icon_collapse, ROYAL_ICON_COLLAPSE_W, ROYAL_ICON_COLLAPSE_H, ROYAL_ICON_COLLAPSE_RGBA);
embedded_asset!(ROYAL_ICON_COLLAPSE_DOWN, royal_icon_collapse_down, ROYAL_ICON_COLLAPSE_DOWN_W, ROYAL_ICON_COLLAPSE_DOWN_H, ROYAL_ICON_COLLAPSE_DOWN_RGBA);
embedded_asset!(ROYAL_ICON_PIN, royal_icon_pin, ROYAL_ICON_PIN_W, ROYAL_ICON_PIN_H, ROYAL_ICON_PIN_RGBA);
embedded_asset!(ROYAL_ICON_PIN_OPEN, royal_icon_pin_open, ROYAL_ICON_PIN_OPEN_W, ROYAL_ICON_PIN_OPEN_H, ROYAL_ICON_PIN_OPEN_RGBA);
embedded_asset!(ROYAL_ICON_CLOSE, royal_icon_close, ROYAL_ICON_CLOSE_W, ROYAL_ICON_CLOSE_H, ROYAL_ICON_CLOSE_RGBA);

/// Растягивает середину базовой картинки, не трогая верхние `top` и нижние
/// `bottom` строк: так получаются фоны HUD высотой с опытом (640 / 510) из
/// базовых 570 / 446 без хранения отдельных PNG в exe.
fn stretch_middle(base: &Pixels, new_h: u32, top: u32, bottom: u32) -> Pixels {
    let (w, h) = base.size();
    let (_, _, rgba) = base.to_rgba().expect("базовая картинка HUD должна быть RGBA");
    assert!(new_h > h && top + bottom < h, "некорректные размеры растяжения");
    let extra = new_h - h;
    let mid_h = h - top - bottom;
    let row = (w * 4) as usize;
    let mut out = vec![0u8; (w * new_h * 4) as usize];
    let top_bytes = top as usize * row;
    out[..top_bytes].copy_from_slice(&rgba[..top_bytes]);
    let mid = image::RgbaImage::from_raw(w, mid_h, rgba[top_bytes..top_bytes + mid_h as usize * row].to_vec())
        .expect("середина базовой картинки");
    let stretched = image::imageops::resize(&mid, w, mid_h + extra, image::imageops::FilterType::Lanczos3);
    let mid_bytes = (mid_h + extra) as usize * row;
    out[top_bytes..top_bytes + mid_bytes].copy_from_slice(stretched.as_raw());
    let bottom_src = rgba.len() - bottom as usize * row;
    out[top_bytes + mid_bytes..].copy_from_slice(&rgba[bottom_src..]);
    Pixels::from_rgba(w, new_h, out)
}

/// Таблица Royal на 11 строк (320×422): верх + 9 строк (0..331), две полосы
/// строки 25..59, нижнее поле с рамкой (331..354).
fn royal_table_exp_rgba(base: &Pixels) -> Pixels {
    let (w, h) = base.size();
    let (_, _, rgba) = base.to_rgba().expect("таблица Royal должна быть RGBA");
    assert_eq!((w, h), (320, 354), "ожидается royal/table_vertical.png 320×354");
    let row = (w * 4) as usize;
    let mut out = Vec::with_capacity(422 * row);
    out.extend_from_slice(&rgba[..331 * row]);
    let band = &rgba[25 * row..59 * row];
    out.extend_from_slice(band);
    out.extend_from_slice(band);
    out.extend_from_slice(&rgba[331 * row..]);
    Pixels::from_rgba(w, 422, out)
}

static ROYAL_FRAME_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| stretch_middle(royal_frame_vertical(), 640, 70, 70));
static ROYAL_FRAME_COMPACT_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| stretch_middle(royal_frame_compact_vertical(), 510, 34, 34));
static ROYAL_TABLE_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| royal_table_exp_rgba(royal_table_vertical()));

/// Фоны HUD с опытом: генерируются из базовых картинок при первом обращении.
pub fn royal_frame_vertical_exp() -> &'static Pixels {
    &ROYAL_FRAME_VERTICAL_EXP
}

pub fn royal_frame_compact_vertical_exp() -> &'static Pixels {
    &ROYAL_FRAME_COMPACT_VERTICAL_EXP
}

pub fn royal_table_vertical_exp() -> &'static Pixels {
    &ROYAL_TABLE_VERTICAL_EXP
}

pub fn gold() -> &'static Pixels {
    &GOLD
}

pub fn card() -> &'static Pixels {
    &CARD
}

pub fn trophy() -> &'static Pixels {
    &TROPHY
}

pub fn hall_crown() -> &'static Pixels {
    &HALL_CROWN
}

pub fn items() -> &'static Pixels {
    &ITEMS
}

pub fn exp() -> &'static Pixels {
    &EXP
}

pub fn gear() -> &'static Pixels {
    &GEAR
}

pub fn consumable() -> &'static Pixels {
    &CONSUMABLE
}

pub fn resource() -> &'static Pixels {
    &RESOURCE
}

pub fn unknown() -> &'static Pixels {
    &UNKNOWN
}

pub fn settings() -> &'static Pixels {
    &SETTINGS
}

pub fn prices() -> &'static Pixels {
    &PRICES
}

pub fn reset() -> &'static Pixels {
    &RESET
}

/// Иконка раздела «Аналитика и история» в HUD (маг с посохом).
pub fn analytics() -> &'static Pixels {
    &ANALYTICS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(p: &Pixels) -> (u32, u32, Vec<u8>) {
        p.to_rgba().expect("RGBA")
    }

    #[test]
    fn exp_backgrounds_are_generated_from_base_assets() {
        assert_eq!(royal_frame_vertical_exp().size(), (360, 640));
        assert_eq!(royal_frame_compact_vertical_exp().size(), (88, 510));
        assert_eq!(royal_table_vertical_exp().size(), (320, 422));

        // Верх и низ фонов совпадают с базовой картинкой, середина растянута.
        for (base, exp, top, bottom) in [
            (royal_frame_vertical(), royal_frame_vertical_exp(), 70u32, 70u32),
            (royal_frame_compact_vertical(), royal_frame_compact_vertical_exp(), 34, 34),
        ] {
            let (bw, bh, b) = rgba(base);
            let (ew, eh, e) = rgba(exp);
            assert_eq!(bw, ew);
            assert!(eh > bh);
            let brow = (bw * 4) as usize;
            let erow = (ew * 4) as usize;
            assert_eq!(&b[..top as usize * brow], &e[..top as usize * erow]);
            assert_eq!(
                &b[(bh - bottom) as usize * brow..],
                &e[(eh - bottom) as usize * erow..]
            );
            // Середина сгенерирована и не совпадает с исходной по высоте.
            assert!(e[top as usize * erow..(eh - bottom) as usize * erow]
                .iter()
                .any(|&v| v != 0));
        }

        // Таблица Royal: верх 0..331, две полосы 25..59, низ 331..354.
        let (_, _, b) = rgba(royal_table_vertical());
        let (tw, th, t) = rgba(royal_table_vertical_exp());
        assert_eq!((tw, th), (320, 422));
        let row = (tw * 4) as usize;
        assert_eq!(&t[..331 * row], &b[..331 * row]);
        assert_eq!(&t[331 * row..365 * row], &b[25 * row..59 * row]);
        assert_eq!(&t[365 * row..399 * row], &b[25 * row..59 * row]);
        assert_eq!(&t[399 * row..], &b[331 * row..]);
    }

    #[test]
    fn hall_crown_has_transparent_corners_and_opaque_center() {
        let (w, h, data) = rgba(hall_crown());
        assert_eq!((w, h), (88, 73));
        let alpha = |x: u32, y: u32| data[((y * w + x) * 4 + 3) as usize];
        // Углы и края прозрачные (фон вырезан), в центре есть непрозрачные пиксели.
        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
            assert_eq!(alpha(x, y), 0, "угол ({x},{y}) должен быть прозрачным");
        }
        let opaque = (0..w).flat_map(|x| (0..h).map(move |y| (x, y))).filter(|&(x, y)| alpha(x, y) > 200).count();
        let transparent = (0..w).flat_map(|x| (0..h).map(move |y| (x, y))).filter(|&(x, y)| alpha(x, y) < 16).count();
        assert!(opaque > 1500, "непрозрачных пикселей короны мало: {opaque}");
        assert!(transparent > 2500, "фон короны вырезан не полностью: {transparent}");
    }
}
===== END FILE: ui-rune/src/assets.rs =====


===== FILE: ui-rune/src/item_icons.rs (270 lines, 11236 bytes) =====
//! Иконки предметов для карточки дропа: `item_icons.db` (SQLite-таблица `icons`:
//! `key`, `name`, `data` — PNG 64×64) рядом с exe / в `--data-dir` / в корне проекта.
//! Поиск по нормализованному названию (регистр, `ё→е`, пунктуация, суффикс слотов);
//! если иконки нет — `fx.rs` подставляет стандартную иконку типа предмета.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OpenFlags};
use rune::Pixels;

use crate::engine::store::parse_slot_key;

/// Ограничение числа закэшированных ключей (положительных и отрицательных),
/// чтобы HashMap не рос бесконечно на уникальных названиях дропов.
const MAX_CACHE: usize = 4096;

struct Store {
    /// Соединение открывается один раз на процесс: заменённую `item_icons.db`
    /// приложение подхватит только после перезапуска (менять при закрытом exe).
    conn: Option<Connection>,
    /// `Box::leak` для положительных иконок — не больше числа строк БД (≤ 2121).
    cache: HashMap<String, Option<&'static Pixels>>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static OVERRIDE_DB: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Каталог данных (`--data-dir`): там тоже ищем `item_icons.db`.
pub fn set_data_dir(dir: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(dir.to_path_buf());
    }
}

/// Нормализованный ключ названия предмета: без суффикса слотов, нижний регистр,
/// `ё→е`, пунктуация → пробел, пробелы схлопнуты. Должен совпадать с ключами в `item_icons.db`.
pub fn normalize_key(name: &str) -> String {
    let base = parse_slot_key(name.trim()).0;
    let mut out = String::new();
    let mut last_space = true;
    for ch in base.chars() {
        let c = match ch {
            'ё' | 'Ё' => 'е',
            _ => ch,
        };
        if c.is_alphanumeric() || c == '_' {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = OVERRIDE_DB.lock() {
        if let Some(path) = guard.as_ref() {
            out.push(path.clone());
        }
    }
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(dir) = guard.as_ref() {
            out.push(dir.join("item_icons.db"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("item_icons.db"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("item_icons.db"));
        out.push(cwd.join("..").join("item_icons.db"));
    }
    out
}

fn open_db() -> Option<Connection> {
    for path in candidate_paths() {
        if path.is_file() {
            if let Ok(conn) = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
                return Some(conn);
            }
        }
    }
    None
}

/// Иконка предмета по названию (PNG → RGBA → `Pixels`). Кэшируется на процесс;
/// `None` — иконки для предмета нет (будет стандартная иконка категории).
pub fn icon_for(name: &str) -> Option<&'static Pixels> {
    let key = normalize_key(name);
    if key.is_empty() {
        return None;
    }
    let mut guard = STORE.lock().ok()?;
    if guard.is_none() {
        *guard = Some(Store { conn: open_db(), cache: HashMap::new() });
    }
    let store = guard.as_mut()?;
    if let Some(cached) = store.cache.get(&key) {
        return *cached;
    }
    let mut pixels: Option<&'static Pixels> = None;
    if let Some(conn) = store.conn.as_ref() {
        if let Ok(mut stmt) = conn.prepare("SELECT data FROM icons WHERE key = ?1 LIMIT 1") {
            if let Ok(data) = stmt.query_row(params![key], |r| r.get::<_, Vec<u8>>(0)) {
                if let Some((w, h, rgba)) = decode_png(&data) {
                    let leaked: &'static Pixels = Box::leak(Box::new(Pixels::from_rgba(w, h, rgba)));
                    pixels = Some(leaked);
                }
            }
        }
    }
    if store.cache.len() < MAX_CACHE {
        store.cache.insert(key, pixels);
    }
    pixels
}

/// Декодирует PNG в RGBA8 (8 бит на канал; RGB/RGBA/Gray/GrayAlpha/индексированные).
fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_item_icons_{}_{}_{}",
            tag,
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

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[
                255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 255, 0,
            ])
            .unwrap();
        }
        out
    }

    fn reset_test_store() {
        if let Ok(mut guard) = STORE.lock() {
            *guard = None;
        }
        if let Ok(mut guard) = OVERRIDE_DB.lock() {
            *guard = None;
        }
    }

    fn encode_png(color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 1);
            enc.set_color(color);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(data).unwrap();
        }
        out
    }

    #[test]
    fn normalize_key_strips_case_punctuation_and_slot_suffix() {
        assert_eq!(normalize_key("Морион"), "морион");
        assert_eq!(normalize_key("  Морион (2 слота) "), "морион");
        assert_eq!(normalize_key("Ёлка"), "елка");
        assert_eq!(normalize_key("\"Запредельные шалости\": Элитный доступ"), "запредельные шалости элитный доступ");
        assert_eq!(normalize_key("Клык орка (1 слот)"), "клык орка");
        assert_eq!(normalize_key("   "), "");
    }

    #[test]
    fn decode_png_reads_rgba_pixels() {
        let (w, h, rgba) = decode_png(&tiny_png()).expect("PNG");
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgba.len(), 16);
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[4..8], &[0, 255, 0, 128]);
        assert!(decode_png(b"not a png").is_none());
        // RGB → RGBA (альфа 255).
        let (w, h, rgb) = decode_png(&encode_png(png::ColorType::Rgb, &[10, 20, 30, 40, 50, 60])).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgb, vec![10, 20, 30, 255, 40, 50, 60, 255]);
        // Grayscale → RGBA.
        let (_, _, gray) = decode_png(&encode_png(png::ColorType::Grayscale, &[7, 200])).unwrap();
        assert_eq!(gray, vec![7, 7, 7, 255, 200, 200, 200, 255]);
        // Grayscale+Alpha → RGBA.
        let (_, _, ga) = decode_png(&encode_png(png::ColorType::GrayscaleAlpha, &[50, 128, 90, 200])).unwrap();
        assert_eq!(ga, vec![50, 50, 50, 128, 90, 90, 90, 200]);
    }

    #[test]
    fn icon_lookup_from_db_and_fallback() {
        let dir = temp_dir("lookup");
        let db = dir.join("item_icons.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE icons (key TEXT PRIMARY KEY, name TEXT NOT NULL, data BLOB NOT NULL);
                 CREATE INDEX idx_icons_name ON icons(name);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO icons(key, name, data) VALUES (?1, ?2, ?3)",
                params!["морион", "Морион", tiny_png()],
            )
            .unwrap();
            // Битый blob в БД не должен ронять поиск — для него fallback (None).
            conn.execute(
                "INSERT INTO icons(key, name, data) VALUES (?1, ?2, ?3)",
                params!["битый", "Битый", b"not a png".to_vec()],
            )
            .unwrap();
        }
        reset_test_store();
        if let Ok(mut guard) = OVERRIDE_DB.lock() {
            *guard = Some(db.clone());
        }
        let found = icon_for("Морион").expect("иконка Мориона");
        assert_eq!(found.size(), (2, 2));
        // Слот-суффикс и регистр не мешают поиску.
        assert!(icon_for("морион (2 слота)").is_some());
        assert!(icon_for("Неизвестный предмет").is_none());
        assert!(icon_for("Битый").is_none(), "битый PNG → fallback без паники");
        assert!(icon_for("").is_none());
        reset_test_store();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/item_icons.rs =====


===== FILE: ui-rune/src/royal.rs (733 lines, 23462 bytes) =====
//! Тема HUD «Royal Quest» (вариант C): окно-таблица на пергаменте,
//! тёмно-синяя стальная рамка, глянцевые кнопки «Пауза»/«Продолжить»,
//! плитки меню и компактные полосы.
//!
//! Режимы:
//! - вертикальный обычный 360×570;
//! - вертикальный компакт 88×446.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, Tx, col, el, row, text};

use crate::assets;
use crate::hud::{self, State};
use crate::panel::Section;
use crate::theme;
use crate::theme::{R_BROWN, R_BTN_TEXT, R_CREAM};

/// Ключи категорий для settings.json (hud.hidden_categories).
pub const CATEGORY_KEYS: [&str; 6] = ["gold", "trophy", "resource", "gear", "consumable", "card"];

fn t(s: impl Into<String>, st: TextStyle, c: Color) -> El {
    text(s.into()).font(st).color(c)
}

fn slot_bg(size: f32) -> &'static rune::Pixels {
    if size <= 20.0 {
        assets::royal_slot20()
    } else if size <= 22.0 {
        assets::royal_slot22()
    } else if size <= 24.0 {
        assets::royal_slot24()
    } else if size <= 26.0 {
        assets::royal_slot26()
    } else if size <= 28.0 {
        assets::royal_slot28()
    } else {
        assets::royal_slot32()
    }
}

/// Квадратная кнопка-плитка: фон slotN.png + цветная PNG-иконка.
fn ctrl_btn(
    key: &str,
    label: &str,
    icon: &'static rune::Pixels,
    box_sz: f32,
    icon_sz: f32,
) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(box_sz)
        .h(box_sz)
        .items_center()
        .justify_center()
        .pixels(slot_bg(box_sz))
        .child(el().w(icon_sz).h(icon_sz).pixels(icon));
    hud::with_tip(base, label)
}

fn collapse_btn(s: &State, sz: f32, isz: f32) -> El {
    let label = if s.collapsed { "Развернуть" } else { "Свернуть" };
    let icon = if s.collapsed {
        assets::royal_icon_collapse_down()
    } else {
        assets::royal_icon_collapse()
    };
    ctrl_btn("hud-collapse", label, icon, sz, isz).on_press(|s: &mut State| hud::toggle_collapse(s))
}

fn pin_btn(s: &State, sz: f32, isz: f32) -> El {
    let label = if s.pinned { "Открепить" } else { "Закрепить" };
    let icon = if s.pinned {
        assets::royal_icon_pin()
    } else {
        assets::royal_icon_pin_open()
    };
    ctrl_btn("hud-pin", label, icon, sz, isz).on_press(|s: &mut State| {
        s.pinned = !s.pinned;
        crate::save_hud_ui(s.pinned, s.collapsed);
    })
}

fn close_btn(sz: f32, isz: f32) -> El {
    ctrl_btn("hud-close", "Закрыть LootTrack", assets::royal_icon_close(), sz, isz)
        .on_press(|s: &mut State, tx: &mut Tx| hud::request_quit(s, tx))
}

/// Кнопка «О программе» в стиле квадратной плитки slotN.png (развёрнутый Royal).
fn info_btn(sz: f32, isz: f32) -> El {
    let base = row()
        .key("hud-info")
        .label("О программе")
        .role("button")
        .focusable(true)
        .w(sz)
        .h(sz)
        .items_center()
        .justify_center()
        .pixels(slot_bg(sz))
        .child(hud::info_glyph(isz, R_CREAM));
    hud::with_tip(base, "О программе").on_press(|_: &mut State| crate::open_info_window())
}

/// Маленькая «i» в полосе royal_header_mini компактного Royal (14×14).
fn info_mini_btn() -> El {
    let base = row()
        .key("hud-info")
        .label("О программе")
        .role("button")
        .focusable(true)
        .w(14.0)
        .h(14.0)
        .radius(7.0)
        .items_center()
        .justify_center()
        .hover(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 })
        .child(hud::info_glyph(11.0, R_CREAM));
    hud::with_tip(base, "О программе").on_press(|_: &mut State| crate::open_info_window())
}

/// Глянцевая кнопка «Пауза» (красная) / «Продолжить»-«Играть» (зелёная).
/// variant: 0 = lg 172×34, 1 = sm 76×28 (компакт вертикальный).
fn pause_btn(s: &State, variant: u8) -> El {
    let paused = s.stats.paused;
    let (w, h, tex, label, style, glyph_sz, gap) = match variant {
        0 => (
            172.0,
            34.0,
            if paused {
                assets::royal_btn_play_green_lg()
            } else {
                assets::royal_btn_pause_red_lg()
            },
            if paused { "Продолжить" } else { "Пауза" },
            theme::royal_btn(),
            12.0,
            4.5,
        ),
        _ => (
            76.0,
            28.0,
            if paused {
                assets::royal_btn_play_green_sm()
            } else {
                assets::royal_btn_pause_red_sm()
            },
            if paused { "Играть" } else { "Пауза" },
            theme::royal_btn_sm(),
            9.0,
            3.5,
        ),
    };
    let glyph = if paused {
        hud::play_glyph(glyph_sz, R_BTN_TEXT)
    } else {
        hud::pause_glyph(glyph_sz, R_BTN_TEXT)
    };
    let base = row()
        .key("hud-pause")
        .label(label)
        .role("button")
        .focusable(true)
        .w(w)
        .h(h)
        .items_center()
        .justify_center()
        .pixels(tex)
        .child(
            row()
                .items_center()
                .gap(gap)
                .child(glyph)
                .child(t(el2(label), style, R_BTN_TEXT)),
        );
    hud::with_tip(base, label).on_press(|_: &mut State| crate::toggle_pause())
}

/// В Rune `text` принимает String/&str напрямую; хелпер для явного владения.
fn el2(s: &str) -> String {
    s.to_string()
}

fn menu_tile(
    key: &str,
    label: &str,
    icon: &'static rune::Pixels,
    tile: f32,
    isz: f32,
) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(tile)
        .h(tile)
        .items_center()
        .justify_center()
        .pixels(slot_bg(tile))
        .child(el().w(isz).h(isz).pixels(icon));
    hud::with_tip(base, label)
}

fn menu_unknown(tile: f32, isz: f32) -> El {
    menu_tile("hud-unknown", "Открыть неизвестные", assets::unknown(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Unknown);
            crate::open_panel();
        },
    )
}

fn menu_prices(tile: f32, isz: f32) -> El {
    menu_tile("hud-prices", "Открыть цены", assets::prices(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Prices);
            crate::open_panel();
        },
    )
}

fn reset_btn(sz: f32, isz: f32) -> El {
    ctrl_btn("hud-reset", "Сбросить сессию", assets::reset(), sz, isz).on_press(|s: &mut State| {
        s.confirm_reset = true;
    })
}

fn menu_reset(tile: f32, isz: f32) -> El {
    menu_tile("hud-reset", "Сбросить сессию", assets::reset(), tile, isz).on_press(
        |s: &mut State| {
            s.confirm_reset = true;
        },
    )
}

fn menu_settings(tile: f32, isz: f32) -> El {
    menu_tile("hud-settings", "Открыть настройки", assets::settings(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Settings);
            crate::open_panel();
        },
    )
}

fn menu_items(tile: f32, isz: f32) -> El {
    menu_tile("hud-items", "Открыть предметы", assets::items(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::open_current(s);
        },
    )
}

fn menu_analytics(tile: f32, isz: f32) -> El {
    menu_tile("hud-analytics", "Аналитика и история", assets::analytics(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::open_analytics(s);
        },
    )
}

fn menu_row(tile: f32, isz: f32) -> El {
    row()
        .key("royal-menu")
        .w_full()
        .h(tile)
        .items_center()
        .justify_center()
        .gap(5.0)
        .child(menu_unknown(tile, isz))
        .child(menu_prices(tile, isz))
        .child(menu_reset(tile, isz))
        .child(menu_settings(tile, isz))
        .child(menu_items(tile, isz))
        .child(menu_analytics(tile, isz))
}

struct RRow {
    key: &'static str,
    name: &'static str,
    value: String,
    icon: Option<&'static rune::Pixels>,
    cat: Option<usize>,
}

fn summary_rows(s: &State) -> Vec<RRow> {
    let mut rows = vec![
        RRow {
            key: "total",
            name: "ВСЕГО",
            value: hud::money_short(s.stats.total),
            icon: Some(assets::gold()),
            cat: None,
        },
        RRow {
            key: "rate",
            name: "В ЧАС",
            value: format!("{}/ч", hud::money_short(s.stats.rate)),
            icon: Some(assets::gold()),
            cat: None,
        },
    ];
    if s.exp_hud {
        rows.push(RRow {
            key: "exp",
            name: "ОПЫТ",
            value: hud::money_short(s.stats.exp),
            icon: Some(assets::exp()),
            cat: None,
        });
        rows.push(RRow {
            key: "exp_rate",
            name: "ОПЫТ В ЧАС",
            value: format!("{}/ч", hud::money_short(s.stats.exp_rate)),
            icon: Some(assets::exp()),
            cat: None,
        });
    }
    rows.push(RRow {
        key: "time",
        name: "ВРЕМЯ",
        value: hud::duration(s.stats.elapsed),
        icon: Some(assets::time()),
        cat: None,
    });
    rows
}

fn category_rows(s: &State) -> [RRow; 6] {
    let (gold, trophies, resources, gear, consumables, cards, _rate) = hud::stat_values(s);
    [
        RRow { key: "gold", name: "ЗОЛОТОМ", value: hud::money_short(gold), icon: Some(assets::gold()), cat: Some(0) },
        RRow { key: "trophy", name: "ТРОФЕЯМИ", value: hud::money_short(trophies), icon: Some(assets::trophy()), cat: Some(1) },
        RRow { key: "resource", name: "РЕСУРСАМИ", value: hud::money_short(resources), icon: Some(assets::resource()), cat: Some(2) },
        RRow { key: "gear", name: "ЭКИПИРОВКОЙ", value: hud::money_short(gear), icon: Some(assets::gear()), cat: Some(3) },
        RRow { key: "consumable", name: "РАСХОДНИКАМИ", value: hud::money_short(consumables), icon: Some(assets::consumable()), cat: Some(4) },
        RRow { key: "card", name: "КАРТАМИ", value: hud::money_short(cards), icon: Some(assets::card()), cat: Some(5) },
    ]
}

fn v_divider() -> El {
    el()
        .w(1.0)
        .h(32.0)
        .fill(Color { r: 0.470, g: 0.321, b: 0.157, a: 0.42 })
}

fn table_row_normal(_s: &State, i: usize, r: &RRow) -> El {
    row()
        .key(format!("royal-row-{i}"))
        .w_full()
        .h(34.0)
        .items_center()
        .child(
            row()
                .w(124.0)
                .h(34.0)
                .items_center()
                .pl(12.0)
                .child(t(r.name, theme::royal_name(), R_BROWN)),
        )
        .child(v_divider())
        .child(
            row()
                .w(43.0)
                .h(34.0)
                .items_center()
                .justify_center()
                .child(match r.icon {
                    Some(icon) => el().w(26.0).h(26.0).pixels(icon),
                    None => el().w(26.0).h(26.0),
                }),
        )
        .child(v_divider())
        .child(
            row()
                .grow(1.0)
                .h(34.0)
                .items_center()
                .justify_end()
                .pr(14.0)
                .child(t(r.value.clone(), theme::royal_value(), R_BROWN)),
        )
}

fn table_vertical(s: &State) -> El {
    let mut table = col()
        .key("royal-table")
        .w(320.0)
        .h(if s.exp_hud { 422.0 } else { 354.0 })
        .pixels(if s.exp_hud {
            assets::royal_table_vertical_exp()
        } else {
            assets::royal_table_vertical()
        })
        .pt(24.0)
        .pb(24.0)
        .px(12.0);
    let sums = summary_rows(s);
    let mut row_index = 0usize;
    for r in &sums {
        table = table.child(table_row_normal(s, row_index, r));
        row_index += 1;
    }
    for r in category_rows(s).iter() {
        table = table.child(table_row_normal(s, row_index, r));
        row_index += 1;
    }
    table
}

fn ribbon_pause_normal() -> El {
    row()
        .key("royal-pause-ribbon")
        .w(176.0)
        .h(32.0)
        .pixels(assets::royal_ribbon_pause())
        .items_center()
        .justify_center()
        .child(t("ПАУЗА", theme::royal_ribbon(), R_BTN_TEXT))
        .absolute(92.0, 78.0)
}

fn ribbon_pause_small() -> El {
    row()
        .key("royal-pause-ribbon-sm")
        .w(64.0)
        .h(16.0)
        .pixels(assets::royal_ribbon_pause_small())
        .items_center()
        .justify_center()
        .child(t("ПАУЗА", theme::royal_ribbon_small(), R_BTN_TEXT))
        .absolute(12.0, 21.0)
}

fn header_normal(_s: &State) -> El {
    row()
        .key("header")
        .w_full()
        .h(38.0)
        .pixels(assets::royal_header_bar())
        .items_center()
        .px(5.0)
        .child(el().w(48.0).h(38.0))
        .child(
            row()
                .grow(1.0)
                .items_center()
                .justify_center()
                .child(t("LOOTTRACK", theme::royal_header(), R_CREAM)),
        )
        .child(
            row()
                .w(48.0)
                .h(38.0)
                .items_center()
                .justify_end()
                .child(close_btn(24.0, 16.0)),
        )
}

fn toolbar_normal(s: &State) -> El {
    row()
        .key("royal-toolbar")
        .w_full()
        .h(22.0)
        .items_center()
        .justify_end()
        .pr(8.0)
        .gap(3.0)
        .child(info_btn(22.0, 14.0))
        .child(collapse_btn(s, 22.0, 15.0))
        .child(pin_btn(s, 22.0, 15.0))
}

// ===================== вертикальный обычный =====================
fn v_normal(s: &State) -> El {
    let mut root = col()
        .key("royal-v")
        .w_full()
        .h_full()
        .pixels(if s.exp_hud {
            assets::royal_frame_vertical_exp()
        } else {
            assets::royal_frame_vertical()
        })
        .px(16.0)
        .pt(11.0)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(header_normal(s))
        .child(el().h(4.0))
        .child(toolbar_normal(s))
        .child(el().h(9.0))
        .child(row().w_full().justify_center().child(table_vertical(s)));
    root = root
        .child(el().h(12.0))
        .child(menu_row(32.0, 20.0))
        .child(el().h(8.0))
        .child(row().w_full().justify_center().child(pause_btn(s, 0)))
        .child(el().grow(1.0));
    if s.stats.paused {
        root.push_child(ribbon_pause_normal());
    }
    root
}

// ===================== вертикальный компакт =====================
fn compact_row(
    icon: Option<&'static rune::Pixels>,
    value: String,
    icon_sz: f32,
    h: f32,
    style: TextStyle,
    fill: Option<Color>,
) -> El {
    let row_el = row()
        .w_full()
        .h(h)
        .items_center()
        .pl(3.0)
        .pr(3.0);
    let row_el = match icon {
        Some(icon) => row_el.child(el().w(icon_sz).h(icon_sz).pixels(icon)),
        None => row_el.child(el().w(icon_sz).h(icon_sz)),
    };
    let row_el = row_el
        .child(el().grow(1.0))
        .child(t(value, style, R_CREAM));
    if let Some(c) = fill {
        row_el.fill(c)
    } else {
        row_el
    }
}

/// Вертикальный компакт 88×446: без пергамента, крупные
/// иконки/значения на тёмной подложке рамки.
fn v_compact(s: &State) -> El {
    let mut root = col()
        .key("royal-vc")
        .w_full()
        .h_full()
        .pixels(if s.exp_hud {
            assets::royal_frame_compact_vertical_exp()
        } else {
            assets::royal_frame_compact_vertical()
        })
        .items_center()
        .px(4.0)
        .pt(6.0)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(
            row()
                .w(76.0)
                .h(18.0)
                .pixels(assets::royal_header_mini())
                .items_center()
                // Слева такой же спейсер, как кнопка «i» справа, чтобы надпись
                // LOOTTRACK осталась по центру полосы.
                .child(el().w(14.0).h(14.0))
                .child(
                    row()
                        .grow(1.0)
                        .items_center()
                        .justify_center()
                        .child(t("LOOTTRACK", theme::royal_tiny_center(), R_CREAM)),
                )
                .child(info_mini_btn()),
        )
        .child(el().h(4.0));
    let sums = summary_rows(s);
    let main_fill = Color { r: 1.0, g: 0.86, b: 0.58, a: 0.08 };
    let main_count = if s.exp_hud { 4 } else { 2 };
    for r in sums.iter().take(main_count) {
        root = root.child(compact_row(
            r.icon,
            r.value.clone(),
            26.0,
            32.0,
            theme::royal_value_cv_main(),
            Some(main_fill),
        ));
    }
    root = root.child(row().w(80.0).h(10.0).pixels(assets::royal_divider_compact()));
    let mut rest: Vec<(String, &'static rune::Pixels)> = vec![(
        hud::duration_compact(s.stats.elapsed),
        assets::time(),
    )];
    for r in category_rows(s) {
        rest.push((r.value, r.icon.unwrap_or_else(assets::gold)));
    }
    for (i, (value, icon)) in rest.into_iter().enumerate() {
        let fill = if i % 2 == 1 {
            Some(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.035 })
        } else {
            None
        };
        root = root.child(compact_row(
            Some(icon),
            value,
            26.0,
            30.0,
            theme::royal_value_cv(),
            fill,
        ));
    }
    root = root
        .child(el().h(8.0))
        .child(el().w(76.0).h(1.0).fill(Color { r: 0.80, g: 0.64, b: 0.36, a: 0.45 }))
        .child(el().h(8.0))
        .child(
            col()
                .w(80.0)
                .gap(3.0)
                .items_center()
                .child(
                    row()
                        .gap(4.0)
                        .child(
                            ctrl_btn(
                                "hud-analytics",
                                "Аналитика и история",
                                assets::analytics(),
                                24.0,
                                16.0,
                            )
                            .on_press(|s: &mut State| {
                                crate::panel::open_analytics(s);
                            }),
                        )
                        .child(
                            ctrl_btn(
                                "hud-items",
                                "Открыть предметы",
                                assets::items(),
                                24.0,
                                16.0,
                            )
                            .on_press(|s: &mut State| {
                                crate::panel::open_current(s);
                            }),
                        )
                        .child(collapse_btn(s, 24.0, 16.0)),
                )
                .child(
                    row()
                        .gap(4.0)
                        .child(pin_btn(s, 24.0, 16.0))
                        .child(reset_btn(24.0, 16.0))
                        .child(close_btn(24.0, 16.0)),
                ),
        )
        .child(el().h(14.0))
        .child(row().w_full().justify_center().child(pause_btn(s, 1)))
        .child(el().grow(1.0));
    if s.stats.paused {
        root.push_child(ribbon_pause_small());
    }
    root
}

/// Логотип рисуется в отдельном прозрачном окне 128×128 поверх всего;
/// его центр выставляется в левый верхний угол HUD (см. logo_loop).
pub fn logo_window_view(s: &State, _cx: &mut Cx<State>) -> El {
    let base = crate::logo_draw_size();
    let k = if s.scale > 0.0 { s.scale } else { 1.0 };
    let sz = (base * k).clamp(0.0, 128.0);
    if sz <= 0.0 {
        return el().key("logo-win").w_full().h_full().padding(0.0);
    }
    row()
        .key("logo-win")
        .w_full()
        .h_full()
        .padding(0.0)
        .items_center()
        .justify_center()
        .child(el().w(sz).h(sz).pixels(assets::royal_logo()))
}

pub(crate) fn view(s: &State) -> El {
    let (mut root, logo_sz) = if s.collapsed {
        (v_compact(s), 40.0)
    } else {
        (v_normal(s), 72.0)
    };
    crate::set_logo_state(true, logo_sz);
    if s.confirm_reset {
        root.push_child(hud::reset_dialog(s.theme, s.collapsed));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_rows_include_exp_only_when_hud_visible() {
        let on = State { exp_hud: true, ..State::default() };
        let keys: Vec<&str> = summary_rows(&on).iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["total", "rate", "exp", "exp_rate", "time"]);
        let off = State { exp_hud: false, ..State::default() };
        let keys: Vec<&str> = summary_rows(&off).iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["total", "rate", "time"]);
    }

    #[test]
    fn info_buttons_build_with_expected_keys() {
        assert_eq!(info_btn(22.0, 14.0).key_ref(), Some("hud-info"));
        assert_eq!(info_mini_btn().key_ref(), Some("hud-info"));
    }

    #[test]
    fn category_rows_use_instrumental_case() {
        let s = State::default();
        let names: Vec<&str> = category_rows(&s).iter().map(|r| r.name).collect();
        assert_eq!(
            names,
            vec!["ЗОЛОТОМ", "ТРОФЕЯМИ", "РЕСУРСАМИ", "ЭКИПИРОВКОЙ", "РАСХОДНИКАМИ", "КАРТАМИ"]
        );
    }
}
===== END FILE: ui-rune/src/royal.rs =====


===== FILE: ui-rune/src/analytics_window.rs (1897 lines, 83282 bytes) =====
//! Аналитика «Аналитика и история», встроенная во вкладку единого окна панели.
//!
//! Читает только сохранённые сессии через команды `get_analytics_full` и
//! `export_analytics`. Подвкладки: Обзор, Сессии, Трофеи, Монстры, Локации;
//! сортировка таблиц клиентская, экспорт CSV/JSON — на стороне движка.
//! В таблице «Сессии» можно удалить сохранённую сессию (с подтверждением).

use rune::tok::TextStyle;
use rune::{Color, El, ScrollSpec, TextEdit, col, el, row, text};
use serde_json::{Value, json};

use crate::hud::{self, State};

// Палитра встроенной аналитики в стиле OpenCode: нейтральные поверхности,
// белый акцент, без «стеклянных» градиентов.
const CARD: Color = Color { r: 0.0080, g: 0.0110, b: 0.0176, a: 1.0 };
const CARD_HI: Color = Color { r: 0.0130, g: 0.0185, b: 0.0319, a: 1.0 };
const TEXT: Color = Color { r: 0.8388, g: 0.8714, b: 0.9387, a: 1.0 };
const DIM: Color = Color { r: 0.3140, g: 0.3613, b: 0.4508, a: 1.0 };
const GOLD: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 1.0 };
const DANGER: Color = Color { r: 0.8550, g: 0.1470, b: 0.1221, a: 1.0 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };
const TRACK: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };

const TITLE: TextStyle = TextStyle::new(22.0, 700.0);
const SECTION: TextStyle = TextStyle::new(11.0, 700.0);
const BODY: TextStyle = TextStyle::new(13.5, 400.0);
const BTN: TextStyle = TextStyle::new(12.5, 600.0);

/// Строка таблицы сессий во вкладке «Аналитика».
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionTableRow {
    pub file: String,
    pub date: String,
    pub location: String,
    pub character: String,
    pub duration_seconds: i64,
    pub gold_picked: i64,
    pub items_value: i64,
    pub total: i64,
    pub per_hour: i64,
    pub exp: i64,
    pub kills_total: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemTableRow {
    pub name: String,
    pub qty: i64,
    pub value: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonsterTableRow {
    pub name: String,
    pub qty: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LocationTableRow {
    pub location: String,
    pub seconds: i64,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub per_hour: i64,
    pub exp: i64,
    pub kills_total: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharacterTableRow {
    pub character: String,
    pub sessions: i64,
    pub seconds: i64,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub per_hour: i64,
    pub exp: i64,
    pub kills_total: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BucketRow {
    pub label: String,
    pub sessions: i64,
    pub total: i64,
    pub gold: i64,
    pub items_value: i64,
    pub seconds: i64,
    pub per_hour: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kpi {
    pub sessions: i64,
    pub total: i64,
    pub gold: i64,
    pub items_value: i64,
    pub items_qty: i64,
    pub unique_items: i64,
    pub seconds: i64,
    pub per_hour: i64,
    pub gold_per_hour: i64,
    pub exp: i64,
    pub exp_per_hour: i64,
    pub kills: i64,
}

/// Полный ответ `get_analytics_full`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FullAnalytics {
    pub days: i64,
    pub group: String,
    pub location: String,
    pub character: String,
    pub kpi: Kpi,
    pub buckets: Vec<BucketRow>,
    pub sessions: Vec<SessionTableRow>,
    pub items: Vec<ItemTableRow>,
    pub monsters: Vec<MonsterTableRow>,
    pub kills_total: i64,
    pub locations: Vec<LocationTableRow>,
    pub location_options: Vec<String>,
    pub characters: Vec<CharacterTableRow>,
    pub character_options: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnalyticsTab {
    #[default]
    Overview,
    Sessions,
    Trophies,
    Monsters,
    Locations,
    Characters,
}

impl AnalyticsTab {
    pub const ALL: [AnalyticsTab; 6] = [
        AnalyticsTab::Overview,
        AnalyticsTab::Sessions,
        AnalyticsTab::Trophies,
        AnalyticsTab::Monsters,
        AnalyticsTab::Locations,
        AnalyticsTab::Characters,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AnalyticsTab::Overview => "Обзор",
            AnalyticsTab::Sessions => "Сессии",
            AnalyticsTab::Trophies => "Трофеи",
            AnalyticsTab::Monsters => "Монстры",
            AnalyticsTab::Locations => "Локации",
            AnalyticsTab::Characters => "Персонажи",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            AnalyticsTab::Overview => "overview",
            AnalyticsTab::Sessions => "sessions",
            AnalyticsTab::Trophies => "trophies",
            AnalyticsTab::Monsters => "monsters",
            AnalyticsTab::Locations => "locations",
            AnalyticsTab::Characters => "characters",
        }
    }

    /// Имя таблицы для `export_analytics`.
    pub fn export_table(self) -> &'static str {
        match self {
            AnalyticsTab::Overview => "overview",
            AnalyticsTab::Sessions => "sessions",
            AnalyticsTab::Trophies => "items",
            AnalyticsTab::Monsters => "monsters",
            AnalyticsTab::Locations => "locations",
            AnalyticsTab::Characters => "characters",
        }
    }

    /// Сортировка по умолчанию для вкладки.
    pub fn default_sort(self) -> (SortKey, bool) {
        match self {
            AnalyticsTab::Overview => (SortKey::Date, false),
            AnalyticsTab::Sessions => (SortKey::Date, false),
            AnalyticsTab::Trophies => (SortKey::Value, false),
            AnalyticsTab::Monsters => (SortKey::Qty, false),
            AnalyticsTab::Locations => (SortKey::Total, false),
            AnalyticsTab::Characters => (SortKey::Total, false),
        }
    }
}

/// Ключи сортировки таблиц (набор общий, каждая таблица использует свои).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Date,
    Name,
    Location,
    Character,
    Duration,
    Gold,
    Items,
    Total,
    PerHour,
    Exp,
    Kills,
    Qty,
    Value,
}

/// Направление по умолчанию для нового ключа: имена — по возрастанию, числа — по убыванию.
pub fn default_asc(key: SortKey) -> bool {
    matches!(key, SortKey::Name | SortKey::Location | SortKey::Character)
}

/// Состояние окна (хранится в общем `hud::State`).
pub struct AnalyticsWindowState {
    pub tab: AnalyticsTab,
    /// Период «Сегодня» — календарный день с 00:00 (флаг `today` в запросах).
    pub today: bool,
    /// Период в сутках (1 = «24 часа», 7/30/90/365; пусто/0 = «Всё»).
    pub days: TextEdit,
    pub location: TextEdit,
    pub character: TextEdit,
    pub group: String,
    pub location_pick: bool,
    pub location_options: Vec<String>,
    pub character_pick: bool,
    pub character_options: Vec<String>,
    pub data: Option<FullAnalytics>,
    pub pending: Vec<(i64, String)>,
    pub status: String,
    pub error: String,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    pub export_status: String,
}

impl Default for AnalyticsWindowState {
    fn default() -> Self {
        Self {
            tab: AnalyticsTab::Overview,
            today: false,
            days: TextEdit::default(),
            location: TextEdit::default(),
            character: TextEdit::default(),
            group: "month".to_string(),
            location_pick: false,
            location_options: Vec::new(),
            character_pick: false,
            character_options: Vec::new(),
            data: None,
            pending: Vec::new(),
            status: String::new(),
            error: String::new(),
            sort_key: SortKey::Date,
            sort_asc: false,
            export_status: String::new(),
        }
    }
}

fn num(v: &str) -> i64 {
    let digits: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

fn as_i64(v: Option<&Value>) -> i64 {
    v.and_then(Value::as_i64).unwrap_or(0)
}

fn str_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

/// Разбор ответа `get_analytics_full` (устойчив к отсутствующим полям).
pub fn parse_full_analytics(data: &Value) -> Option<FullAnalytics> {
    let obj = data.as_object()?;
    let ov = obj.get("overview").and_then(Value::as_object);
    let ov_i = |key: &str| as_i64(ov.and_then(|o| o.get(key)));
    let kpi = Kpi {
        sessions: ov_i("sessions"),
        total: ov_i("total"),
        gold: ov_i("gold"),
        items_value: ov_i("items_value"),
        items_qty: ov_i("items_qty"),
        unique_items: ov_i("unique_items"),
        seconds: ov_i("seconds"),
        per_hour: ov_i("per_hour"),
        gold_per_hour: ov_i("gold_per_hour"),
        exp: ov_i("exp"),
        exp_per_hour: ov_i("exp_per_hour"),
        kills: ov_i("kills"),
    };
    let buckets = obj
        .get("buckets")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let o = r.as_object()?;
                    Some(BucketRow {
                        label: str_of(o.get("label")),
                        sessions: as_i64(o.get("sessions")),
                        total: as_i64(o.get("total")),
                        gold: as_i64(o.get("gold")),
                        items_value: as_i64(o.get("items_value")),
                        seconds: as_i64(o.get("seconds")),
                        per_hour: as_i64(o.get("per_hour")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let sessions = obj
        .get("sessions")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let o = r.as_object()?;
                    Some(SessionTableRow {
                        file: str_of(o.get("file")),
                        date: str_of(o.get("date")),
                        location: str_of(o.get("location")),
                        character: str_of(o.get("character")),
                        duration_seconds: as_i64(o.get("duration_seconds")),
                        gold_picked: as_i64(o.get("gold_picked")),
                        items_value: as_i64(o.get("items_value")),
                        total: as_i64(o.get("total")),
                        per_hour: as_i64(o.get("per_hour")),
                        exp: as_i64(o.get("exp")),
                        kills_total: as_i64(o.get("kills_total")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let items = obj
        .get("items")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let o = r.as_object()?;
                    Some(ItemTableRow {
                        name: str_of(o.get("name")),
                        qty: as_i64(o.get("qty")),
                        value: as_i64(o.get("value")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let monsters = obj
        .get("monsters")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let o = r.as_object()?;
                    Some(MonsterTableRow {
                        name: str_of(o.get("name")),
                        qty: as_i64(o.get("qty")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let locations = obj
        .get("locations")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let o = r.as_object()?;
                    Some(LocationTableRow {
                        location: str_of(o.get("location")),
                        seconds: as_i64(o.get("seconds")),
                        gold: as_i64(o.get("gold")),
                        items_value: as_i64(o.get("items_value")),
                        total: as_i64(o.get("total")),
                        per_hour: as_i64(o.get("per_hour")),
                        exp: as_i64(o.get("exp")),
                        kills_total: as_i64(o.get("kills_total")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let characters = obj
        .get("characters")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let o = r.as_object()?;
                    Some(CharacterTableRow {
                        character: str_of(o.get("character")),
                        sessions: as_i64(o.get("sessions")),
                        seconds: as_i64(o.get("seconds")),
                        gold: as_i64(o.get("gold")),
                        items_value: as_i64(o.get("items_value")),
                        total: as_i64(o.get("total")),
                        per_hour: as_i64(o.get("per_hour")),
                        exp: as_i64(o.get("exp")),
                        kills_total: as_i64(o.get("kills_total")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let string_options = |key: &str| {
        obj.get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<String>>()
            })
            .unwrap_or_default()
    };
    let location_options = string_options("location_options");
    let character_options = string_options("character_options");
    Some(FullAnalytics {
        days: as_i64(obj.get("days")),
        group: str_of(obj.get("group")),
        location: str_of(obj.get("location")),
        character: str_of(obj.get("character")),
        kpi,
        buckets,
        sessions,
        items,
        monsters,
        kills_total: as_i64(obj.get("kills_total")),
        locations,
        location_options,
        characters,
        character_options,
    })
}

fn dir_ord(ord: std::cmp::Ordering, asc: bool) -> std::cmp::Ordering {
    if asc { ord } else { ord.reverse() }
}

/// Сортировка таблицы сессий.
pub fn sort_sessions(rows: &[SessionTableRow], key: SortKey, asc: bool) -> Vec<SessionTableRow> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| {
        let ord = match key {
            SortKey::Location => a.location.to_lowercase().cmp(&b.location.to_lowercase()),
            SortKey::Character => a.character.to_lowercase().cmp(&b.character.to_lowercase()),
            SortKey::Duration => a.duration_seconds.cmp(&b.duration_seconds),
            SortKey::Gold => a.gold_picked.cmp(&b.gold_picked),
            SortKey::Items => a.items_value.cmp(&b.items_value),
            SortKey::Total => a.total.cmp(&b.total),
            SortKey::PerHour => a.per_hour.cmp(&b.per_hour),
            SortKey::Exp => a.exp.cmp(&b.exp),
            SortKey::Kills => a.kills_total.cmp(&b.kills_total),
            _ => a.date.cmp(&b.date),
        };
        dir_ord(ord, asc)
            .then_with(|| a.date.cmp(&b.date))
            .then_with(|| a.file.cmp(&b.file))
    });
    out
}

/// Сортировка таблицы трофеев.
pub fn sort_items(rows: &[ItemTableRow], key: SortKey, asc: bool) -> Vec<ItemTableRow> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| {
        let ord = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Qty => a.qty.cmp(&b.qty),
            _ => a.value.cmp(&b.value),
        };
        dir_ord(ord, asc)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// Сортировка таблицы монстров.
pub fn sort_monsters(rows: &[MonsterTableRow], key: SortKey, asc: bool) -> Vec<MonsterTableRow> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| {
        let ord = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            _ => a.qty.cmp(&b.qty),
        };
        dir_ord(ord, asc)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// Сортировка таблицы локаций.
pub fn sort_locations(rows: &[LocationTableRow], key: SortKey, asc: bool) -> Vec<LocationTableRow> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| {
        let ord = match key {
            SortKey::Location => a.location.to_lowercase().cmp(&b.location.to_lowercase()),
            SortKey::Duration => a.seconds.cmp(&b.seconds),
            SortKey::Gold => a.gold.cmp(&b.gold),
            SortKey::Items => a.items_value.cmp(&b.items_value),
            SortKey::PerHour => a.per_hour.cmp(&b.per_hour),
            SortKey::Exp => a.exp.cmp(&b.exp),
            SortKey::Kills => a.kills_total.cmp(&b.kills_total),
            _ => a.total.cmp(&b.total),
        };
        dir_ord(ord, asc)
            .then_with(|| a.location.to_lowercase().cmp(&b.location.to_lowercase()))
    });
    out
}

/// Сортировка таблицы персонажей.
pub fn sort_characters(rows: &[CharacterTableRow], key: SortKey, asc: bool) -> Vec<CharacterTableRow> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| {
        let ord = match key {
            SortKey::Character => a.character.to_lowercase().cmp(&b.character.to_lowercase()),
            SortKey::Qty => a.sessions.cmp(&b.sessions),
            SortKey::Duration => a.seconds.cmp(&b.seconds),
            SortKey::Gold => a.gold.cmp(&b.gold),
            SortKey::Items => a.items_value.cmp(&b.items_value),
            SortKey::PerHour => a.per_hour.cmp(&b.per_hour),
            SortKey::Exp => a.exp.cmp(&b.exp),
            SortKey::Kills => a.kills_total.cmp(&b.kills_total),
            _ => a.total.cmp(&b.total),
        };
        dir_ord(ord, asc).then_with(|| a.character.to_lowercase().cmp(&b.character.to_lowercase()))
    });
    out
}

fn query_params(w: &AnalyticsWindowState) -> Value {
    let group = if w.group.is_empty() { "month".to_string() } else { w.group.clone() };
    json!({
        "days": num(&w.days.text),
        "group": group,
        "location": w.location.text.trim(),
        "character": w.character.text.trim(),
        "today": w.today,
    })
}

/// Запрос полных данных для окна.
pub fn request_refresh(s: &mut State) {
    let data = query_params(&s.analytics_win);
    if let Some(id) = crate::send_cmd("get_analytics_full", Some(data)) {
        s.analytics_win.pending.push((id, "get_analytics_full".to_string()));
        s.analytics_win.error.clear();
    } else {
        s.analytics_win.error = "движок не запущен".to_string();
    }
}

/// Запрос экспорта текущей вкладки (`"csv"` или `"json"`).
pub fn request_export(s: &mut State, format: &str) {
    let mut data = query_params(&s.analytics_win);
    if let Some(obj) = data.as_object_mut() {
        obj.insert("table".to_string(), json!(s.analytics_win.tab.export_table()));
        obj.insert("format".to_string(), json!(format));
    }
    s.analytics_win.export_status.clear();
    if let Some(id) = crate::send_cmd("export_analytics", Some(data)) {
        s.analytics_win.pending.push((id, "export_analytics".to_string()));
        s.analytics_win.error.clear();
    } else {
        s.analytics_win.error = "движок не запущен".to_string();
    }
}

/// Обработка `result`, относящегося к окну аналитики. Возвращает true, если id наш.
pub fn apply_result(s: &mut State, id: i64, ok: bool, data: &Value, error: &str) -> bool {
    let Some(pos) = s.analytics_win.pending.iter().position(|(pid, _)| *pid == id) else {
        return false;
    };
    let cmd = s.analytics_win.pending.remove(pos).1;
    if !ok {
        let text = if error.is_empty() { "неизвестная ошибка" } else { error };
        s.analytics_win.error = format!("{cmd}: {text}");
        return true;
    }
    s.analytics_win.error.clear();
    match cmd.as_str() {
        "get_analytics_full" => match parse_full_analytics(data) {
            Some(parsed) => {
                s.analytics_win.location_options = parsed.location_options.clone();
                s.analytics_win.character_options = parsed.character_options.clone();
                s.analytics_win.data = Some(parsed);
            }
            None => {
                s.analytics_win.error = "get_analytics_full: некорректный ответ".to_string();
            }
        },
        "export_analytics" => {
            let path = data.get("path").and_then(Value::as_str).unwrap_or("");
            s.analytics_win.export_status = if path.is_empty() {
                "экспортировано".to_string()
            } else {
                format!("экспортировано: {path}")
            };
        }
        _ => {}
    }
    true
}

fn section_title(title: &str) -> El {
    text(title.to_string()).font(SECTION).color(DIM)
}

fn empty_state(message: &str) -> El {
    col()
        .w_full()
        .padding(16.0)
        .items_center()
        .child(text(message.to_string()).font(BODY).color(DIM))
}

fn panel_card(key: &str, title: &str, children: Vec<El>) -> El {
    let mut card = col()
        .key(key)
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .radius(10.0)
        .fill(CARD)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
        .child(section_title(title));
    for child in children {
        card.push_child(child);
    }
    card
}

fn btn(key: &str, label: &str, color: Color) -> El {
    let accent = color == GOLD;
    let (fill, hover, border) = if accent {
        (Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 0.14 }, Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 0.14 }, Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 0.42 })
    } else {
        (CARD, CARD_HI, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 })
    };
    el()
        .key(key)
        .label(label)
        .help(label)
        .role("button")
        .focusable(true)
        .h(34.0)
        .padding(11.0)
        .radius(9.0)
        .fill(fill)
        .border_gradient(1.0, border, border)
        .hover_fill(hover)
        .items_center()
        .child(text(label.to_string()).font(BTN).color(color))
}

fn small_btn(key: &str, label: &str, color: Color) -> El {
    btn(key, label, color).h(30.0).padding(9.0).radius(8.0)
}

/// Кнопка фиксированной ширины с обрезкой длинной подписи и полной подсказкой
/// (кнопка локации и ячейки сетки пикера).
fn trunc_btn(key: &str, label: &str, width: f32, color: Color) -> El {
    row()
        .key(key)
        .label(label)
        .help(label)
        .role("button")
        .focusable(true)
        .w(width)
        .h(32.0)
        .padding(10.0)
        .items_center()
        .radius(9.0)
        .fill(CARD)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
        .hover(BTN_HOVER)
        .child(
            text(label.to_string())
                .font(BTN)
                .color(color)
                .truncate()
                .help(label.to_string()),
        )
}

/// Кнопка-заголовок сортируемой колонки: активная подсвечена GOLD и показывает стрелку.
fn sort_header(
    tab: &str,
    key: SortKey,
    label: &str,
    width: Option<f32>,
    state: &AnalyticsWindowState,
) -> El {
    let active = state.sort_key == key;
    let arrow = if active {
        if state.sort_asc { " ↑" } else { " ↓" }
    } else {
        ""
    };
    let text_label = format!("{label}{arrow}");
    let color = if active { GOLD } else { DIM };
    let mut base = el()
        .key(format!("sort-{tab}-{:?}", key).to_lowercase())
        .label(text_label.clone())
        .help(format!("Сортировать по колонке «{label}»"))
        .role("button")
        .focusable(true)
        .h(24.0)
        .padding(4.0)
        .radius(6.0)
        .hover(BTN_HOVER)
        .child(
            text(text_label)
                .font(SECTION)
                .color(color)
                .grow(1.0)
                .truncate()
                .help(label.to_string()),
        );
    base = match width {
        Some(w) => base.w(w),
        None => base.grow(1.0),
    };
    base.on_press(move |s: &mut State| {
        let st = &mut s.analytics_win;
        if st.sort_key == key {
            st.sort_asc = !st.sort_asc;
        } else {
            st.sort_key = key;
            st.sort_asc = default_asc(key);
        }
    })
}

fn cell_num(value: String, width: f32, color: Color) -> El {
    text(value)
        .font(SECTION)
        .color(color)
        .w(width)
        .justify_end()
}

fn cell_name(value: String, color: Color) -> El {
    let full = value.clone();
    text(value)
        .font(BODY)
        .color(color)
        .grow(1.0)
        .truncate()
        .help(full)
}

fn kpi_card(key: &str, label: &str, value: String, color: Color) -> El {
    col()
        .key(key)
        .grow(1.0)
        .gap(2.0)
        .padding(8.0)
        .radius(8.0)
        .fill(CARD)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
        .child(text(label.to_string()).font(SECTION).color(DIM))
        .child(text(value).font(BODY).color(color).truncate().help(label.to_string()))
}

fn overview_view(w: &AnalyticsWindowState) -> El {
    let Some(d) = &w.data else {
        return panel_card("aw-overview", "ОБЗОР", vec![empty_state("Нет данных — нажмите «Обновить»")]);
    };
    let k = &d.kpi;
    let mut out = col().key("aw-overview").w_full().gap(8.0);
    if k.sessions == 0 && d.buckets.is_empty() && d.sessions.is_empty() {
        out.push_child(panel_card(
            "aw-overview-empty",
            "ОБЗОР",
            vec![empty_state("За выбранный период нет сохранённых сессий")],
        ));
        return out;
    }
    out.push_child(
        row()
            .key("aw-kpi-1")
            .w_full()
            .gap(6.0)
            .child(kpi_card("kpi-sessions", "СЕССИИ", k.sessions.to_string(), TEXT))
            .child(kpi_card("kpi-total", "ВСЕГО", hud::money(k.total), GOLD))
            .child(kpi_card("kpi-gold", "ЗОЛОТО", hud::money(k.gold), GOLD))
            .child(kpi_card("kpi-items-value", "ТРОФЕИ", hud::money(k.items_value), TEXT)),
    );
    out.push_child(
        row()
            .key("aw-kpi-2")
            .w_full()
            .gap(6.0)
            .child(kpi_card("kpi-items-qty", "ТРОФЕЕВ, ШТ", k.items_qty.to_string(), TEXT))
            .child(kpi_card("kpi-unique-items", "ВИДОВ", k.unique_items.to_string(), TEXT))
            .child(kpi_card("kpi-per-hour", "В ЧАС", hud::money(k.per_hour), GOLD))
            .child(kpi_card("kpi-gold-per-hour", "ЗОЛОТО/ЧАС", hud::money(k.gold_per_hour), TEXT)),
    );
    out.push_child(
        row()
            .key("aw-kpi-3")
            .w_full()
            .gap(6.0)
            .child(kpi_card("kpi-exp", "ОПЫТ", hud::money(k.exp), TEXT))
            .child(kpi_card("kpi-exp-per-hour", "ОПЫТ/ЧАС", hud::money(k.exp_per_hour), TEXT))
            .child(kpi_card("kpi-kills", "УБИТО", hud::money(k.kills), TEXT))
            .child(kpi_card("kpi-seconds", "ВРЕМЯ", hud::duration(k.seconds), TEXT)),
    );
    if d.buckets.is_empty() {
        out.push_child(panel_card(
            "aw-buckets",
            "ПО ПЕРИОДАМ",
            vec![empty_state("За выбранный период нет данных для графика")],
        ));
    } else {
        let max_total = d.buckets.iter().map(|b| b.total).max().unwrap_or(1).max(1);
        let bar_max = 900.0f32;
        let mut card = panel_card("aw-buckets", "ПО ПЕРИОДАМ", vec![]);
        for b in &d.buckets {
            let width = bar_max * (b.total as f32 / max_total as f32).clamp(0.0, 1.0);
            card.push_child(
                col()
                    .key(format!("bucket-{}", b.label))
                    .w_full()
                    .gap(2.0)
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .child(text(b.label.clone()).font(SECTION).color(TEXT))
                            .child(el().grow(1.0))
                            .child(text(hud::money(b.total)).font(SECTION).color(GOLD))
                            .child(
                                text(format!(" ({} · {})", hud::money(b.gold), hud::duration(b.seconds)))
                                    .font(SECTION)
                                    .color(DIM),
                            ),
                    )
                    .child(
                        el()
                            .w_full()
                            .h(6.0)
                            .radius(3.0)
                            .fill(TRACK)
                            .child(el().h(6.0).w(width).radius(3.0).fill(GOLD)),
                    ),
            );
        }
        out.push_child(card);
    }
    let mut loc_rows: Vec<El> = Vec::new();
    for (i, loc) in sort_locations(&d.locations, SortKey::Total, false).iter().take(5).enumerate() {
        loc_rows.push(
            row()
                .key(format!("top-loc-{i}"))
                .w_full()
                .gap(8.0)
                .items_center()
                .child(cell_name(loc.location.clone(), TEXT))
                .child(cell_num(hud::money(loc.total), 110.0, GOLD))
                .child(cell_num(hud::duration(loc.seconds), 90.0, DIM)),
        );
    }
    if loc_rows.is_empty() {
        loc_rows.push(empty_state("Нет данных по локациям"));
    }
    out.push_child(panel_card("aw-top-locations", "ТОП-5 ЛОКАЦИЙ", loc_rows));
    let mut char_rows: Vec<El> = Vec::new();
    for (i, ch) in sort_characters(&d.characters, SortKey::Total, false).iter().take(5).enumerate() {
        char_rows.push(
            row()
                .key(format!("top-char-{i}"))
                .w_full()
                .gap(8.0)
                .items_center()
                .child(cell_name(ch.character.clone(), TEXT))
                .child(cell_num(hud::money(ch.total), 110.0, GOLD))
                .child(cell_num(hud::duration(ch.seconds), 90.0, DIM)),
        );
    }
    if char_rows.is_empty() {
        char_rows.push(empty_state("Нет данных по персонажам"));
    }
    out.push_child(panel_card("aw-top-characters", "ТОП-5 ПЕРСОНАЖЕЙ", char_rows));
    let mut item_rows: Vec<El> = Vec::new();
    for (i, item) in sort_items(&d.items, SortKey::Value, false).iter().take(5).enumerate() {
        item_rows.push(
            row()
                .key(format!("top-item-{i}"))
                .w_full()
                .gap(8.0)
                .items_center()
                .child(cell_name(item.name.clone(), TEXT))
                .child(cell_num(format!("×{}", item.qty), 72.0, TEXT))
                .child(cell_num(hud::money(item.value), 120.0, GOLD)),
        );
    }
    if item_rows.is_empty() {
        item_rows.push(empty_state("Нет данных по трофеям"));
    }
    out.push_child(panel_card("aw-top-items", "ТОП-5 ТРОФЕЕВ", item_rows));
    let mut monster_rows: Vec<El> = Vec::new();
    for (i, monster) in sort_monsters(&d.monsters, SortKey::Qty, false).iter().take(5).enumerate() {
        monster_rows.push(
            row()
                .key(format!("top-monster-{i}"))
                .w_full()
                .gap(8.0)
                .items_center()
                .child(cell_name(monster.name.clone(), TEXT))
                .child(cell_num(format!("×{}", monster.qty), 80.0, GOLD)),
        );
    }
    if monster_rows.is_empty() {
        monster_rows.push(empty_state("Нет данных по монстрам"));
    }
    out.push_child(panel_card("aw-top-monsters", "ТОП-5 МОНСТРОВ", monster_rows));
    out
}

fn sessions_view(s: &State) -> El {
    let w = &s.analytics_win;
    let Some(d) = &w.data else {
        return panel_card("aw-sessions", "СЕССИИ", vec![empty_state("Нет данных — нажмите «Обновить»")]);
    };
    if d.sessions.is_empty() {
        return panel_card(
            "aw-sessions",
            "СЕССИИ",
            vec![empty_state("Сохранённых сессий за выбранный период нет")],
        );
    }
    let rows = sort_sessions(&d.sessions, w.sort_key, w.sort_asc);
    let mut list = col().key("aw-sessions-list").w_full().gap(2.0);
    list.push_child(
        row()
            .key("aw-sessions-header")
            .w_full()
            .gap(6.0)
            .padding(4.0)
            .items_center()
            .child(sort_header("sessions", SortKey::Date, "Дата", Some(108.0), w))
            .child(sort_header("sessions", SortKey::Character, "Персонаж", Some(104.0), w))
            .child(sort_header("sessions", SortKey::Location, "Локация", None, w))
            .child(sort_header("sessions", SortKey::Duration, "Время", Some(64.0), w))
            .child(sort_header("sessions", SortKey::Gold, "Золото", Some(78.0), w))
            .child(sort_header("sessions", SortKey::Items, "Трофеи", Some(78.0), w))
            .child(sort_header("sessions", SortKey::Total, "Итог", Some(88.0), w))
            .child(sort_header("sessions", SortKey::PerHour, "В час", Some(78.0), w))
            .child(text("Действия").font(SECTION).color(DIM).w(110.0).justify_end()),
    );
    for row_data in &rows {
        let file_del = row_data.file.clone();
        let date_q = row_data.date.clone();
        let loc_q = row_data.location.clone();
        list.push_child(
            row()
                .key(format!("session-row-{}", row_data.file))
                .w_full()
                .gap(6.0)
                .padding(4.0)
                .items_center()
                .child(text(row_data.date.clone()).font(SECTION).color(TEXT).w(108.0))
                .child(
                    text(row_data.character.clone())
                        .font(SECTION)
                        .color(TEXT)
                        .w(104.0)
                        .truncate()
                        .help(row_data.character.clone()),
                )
                .child(cell_name(row_data.location.clone(), TEXT))
                .child(cell_num(hud::duration(row_data.duration_seconds), 64.0, TEXT))
                .child(cell_num(hud::money(row_data.gold_picked), 78.0, GOLD))
                .child(cell_num(hud::money(row_data.items_value), 78.0, TEXT))
                .child(cell_num(hud::money(row_data.total), 88.0, GOLD))
                .child(cell_num(hud::money(row_data.per_hour), 78.0, TEXT))
                .child(
                    row()
                        .w(110.0)
                        .items_center()
                        .justify_end()
                        .child(
                            small_btn(&format!("aw-session-del-{}", row_data.file), "Удалить", DANGER)
                                .help("Удалить сессию из истории и аналитики (с подтверждением)")
                                .on_press(move |s: &mut State| {
                                    s.panel.confirm = Some(crate::panel::Confirm {
                                        question: format!(
                                            "Удалить сессию {date_q} ({loc_q})? Она исчезнет из истории и аналитики."
                                        ),
                                        action: crate::panel::ConfirmAction::DeleteSession(file_del.clone()),
                                    });
                                }),
                        ),
                ),
        );
    }
    panel_card(
        "aw-sessions",
        &format!("СЕССИИ · {}", rows.len()),
        vec![list],
    )
}

fn items_view(w: &AnalyticsWindowState) -> El {
    let Some(d) = &w.data else {
        return panel_card("aw-trophies", "ТРОФЕИ", vec![empty_state("Нет данных — нажмите «Обновить»")]);
    };
    let summary = text(format!(
        "{} · {} шт · стоимость {}",
        plural(d.kpi.unique_items, "вид", "вида", "видов"),
        d.kpi.items_qty,
        hud::money(d.kpi.items_value)
    ))
    .font(BODY)
    .color(TEXT)
    .key("aw-trophies-summary");
    if d.items.is_empty() {
        return panel_card("aw-trophies", "ТРОФЕИ", vec![summary, empty_state("За выбранный период нет трофеев")]);
    }
    let rows = sort_items(&d.items, w.sort_key, w.sort_asc);
    let mut list = col().key("aw-items-list").w_full().gap(2.0);
    list.push_child(
        row()
            .key("aw-items-header")
            .w_full()
            .gap(6.0)
            .padding(4.0)
            .items_center()
            .child(sort_header("items", SortKey::Name, "Трофей", None, w))
            .child(sort_header("items", SortKey::Qty, "Кол-во", Some(96.0), w))
            .child(sort_header("items", SortKey::Value, "Стоимость", Some(140.0), w)),
    );
    for item in &rows {
        list.push_child(
            row()
                .key(format!("item-row-{}", item.name))
                .w_full()
                .gap(6.0)
                .padding(4.0)
                .items_center()
                .child(cell_name(item.name.clone(), TEXT))
                .child(cell_num(item.qty.to_string(), 96.0, TEXT))
                .child(cell_num(hud::money(item.value), 140.0, GOLD)),
        );
    }
    panel_card("aw-trophies", &format!("ТРОФЕИ · {}", rows.len()), vec![summary, list])
}

fn monsters_view(w: &AnalyticsWindowState) -> El {
    let Some(d) = &w.data else {
        return panel_card("aw-monsters", "МОНСТРЫ", vec![empty_state("Нет данных — нажмите «Обновить»")]);
    };
    let summary = text(format!(
        "Убито всего: {}",
        plural(d.kpi.kills.max(d.kills_total), "монстр", "монстра", "монстров")
    ))
    .font(BODY)
    .color(TEXT)
    .key("aw-monsters-summary");
    if d.monsters.is_empty() {
        return panel_card("aw-monsters", "МОНСТРЫ", vec![summary, empty_state("За выбранный период нет убийств")]);
    }
    let rows = sort_monsters(&d.monsters, w.sort_key, w.sort_asc);
    let mut list = col().key("aw-monsters-list").w_full().gap(2.0);
    list.push_child(
        row()
            .key("aw-monsters-header")
            .w_full()
            .gap(6.0)
            .padding(4.0)
            .items_center()
            .child(sort_header("monsters", SortKey::Name, "Монстр", None, w))
            .child(sort_header("monsters", SortKey::Qty, "Убито", Some(100.0), w)),
    );
    for monster in &rows {
        list.push_child(
            row()
                .key(format!("monster-row-{}", monster.name))
                .w_full()
                .gap(6.0)
                .padding(4.0)
                .items_center()
                .child(cell_name(monster.name.clone(), TEXT))
                .child(cell_num(monster.qty.to_string(), 100.0, GOLD)),
        );
    }
    panel_card("aw-monsters", &format!("МОНСТРЫ · {}", rows.len()), vec![summary, list])
}

fn locations_view(w: &AnalyticsWindowState) -> El {
    let Some(d) = &w.data else {
        return panel_card("aw-locations", "ЛОКАЦИИ", vec![empty_state("Нет данных — нажмите «Обновить»")]);
    };
    if d.locations.is_empty() {
        return panel_card(
            "aw-locations",
            "ЛОКАЦИИ",
            vec![empty_state("За выбранный период нет данных по локациям")],
        );
    }
    let rows = sort_locations(&d.locations, w.sort_key, w.sort_asc);
    let mut list = col().key("aw-locations-list").w_full().gap(2.0);
    list.push_child(
        row()
            .key("aw-locations-header")
            .w_full()
            .gap(6.0)
            .padding(4.0)
            .items_center()
            .child(sort_header("locations", SortKey::Location, "Локация", None, w))
            .child(sort_header("locations", SortKey::Duration, "Время", Some(70.0), w))
            .child(sort_header("locations", SortKey::Gold, "Золото", Some(84.0), w))
            .child(sort_header("locations", SortKey::Items, "Трофеи", Some(84.0), w))
            .child(sort_header("locations", SortKey::Total, "Итог", Some(92.0), w))
            .child(sort_header("locations", SortKey::PerHour, "В час", Some(84.0), w))
            .child(sort_header("locations", SortKey::Exp, "Опыт", Some(78.0), w))
            .child(sort_header("locations", SortKey::Kills, "Убито", Some(70.0), w)),
    );
    for loc in &rows {
        list.push_child(
            row()
                .key(format!("loc-row-{}", loc.location))
                .w_full()
                .gap(6.0)
                .padding(4.0)
                .items_center()
                .child(cell_name(loc.location.clone(), TEXT))
                .child(cell_num(hud::duration(loc.seconds), 70.0, TEXT))
                .child(cell_num(hud::money(loc.gold), 84.0, GOLD))
                .child(cell_num(hud::money(loc.items_value), 84.0, TEXT))
                .child(cell_num(hud::money(loc.total), 92.0, GOLD))
                .child(cell_num(hud::money(loc.per_hour), 84.0, TEXT))
                .child(cell_num(hud::money(loc.exp), 78.0, TEXT))
                .child(cell_num(loc.kills_total.to_string(), 70.0, TEXT)),
        );
    }
    panel_card("aw-locations", &format!("ЛОКАЦИИ · {}", rows.len()), vec![list])
}

fn characters_view(w: &AnalyticsWindowState) -> El {
    let Some(d) = &w.data else {
        return panel_card("aw-characters", "ПЕРСОНАЖИ", vec![empty_state("Нет данных — нажмите «Обновить»")]);
    };
    if d.characters.is_empty() {
        return panel_card(
            "aw-characters",
            "ПЕРСОНАЖИ",
            vec![empty_state("За выбранный период нет данных по персонажам")],
        );
    }
    let rows = sort_characters(&d.characters, w.sort_key, w.sort_asc);
    let mut list = col().key("aw-characters-list").w_full().gap(2.0);
    list.push_child(
        row()
            .key("aw-characters-header")
            .w_full()
            .gap(6.0)
            .padding(4.0)
            .items_center()
            .child(sort_header("characters", SortKey::Character, "Персонаж", None, w))
            .child(sort_header("characters", SortKey::Qty, "Сессий", Some(60.0), w))
            .child(sort_header("characters", SortKey::Duration, "Время", Some(70.0), w))
            .child(sort_header("characters", SortKey::Gold, "Золото", Some(84.0), w))
            .child(sort_header("characters", SortKey::Items, "Трофеи", Some(84.0), w))
            .child(sort_header("characters", SortKey::Total, "Итог", Some(92.0), w))
            .child(sort_header("characters", SortKey::PerHour, "В час", Some(84.0), w))
            .child(sort_header("characters", SortKey::Exp, "Опыт", Some(78.0), w))
            .child(sort_header("characters", SortKey::Kills, "Убито", Some(64.0), w)),
    );
    for ch in &rows {
        list.push_child(
            row()
                .key(format!("char-row-{}", ch.character))
                .w_full()
                .gap(6.0)
                .padding(4.0)
                .items_center()
                .child(cell_name(ch.character.clone(), TEXT))
                .child(cell_num(ch.sessions.to_string(), 60.0, TEXT))
                .child(cell_num(hud::duration(ch.seconds), 70.0, TEXT))
                .child(cell_num(hud::money(ch.gold), 84.0, GOLD))
                .child(cell_num(hud::money(ch.items_value), 84.0, TEXT))
                .child(cell_num(hud::money(ch.total), 92.0, GOLD))
                .child(cell_num(hud::money(ch.per_hour), 84.0, TEXT))
                .child(cell_num(hud::money(ch.exp), 78.0, TEXT))
                .child(cell_num(ch.kills_total.to_string(), 64.0, TEXT)),
        );
    }
    panel_card("aw-characters", &format!("ПЕРСОНАЖИ · {}", rows.len()), vec![list])
}

fn plural(n: i64, one: &'static str, few: &'static str, many: &'static str) -> String {
    let n = n.abs();
    let tail = n % 100;
    let form = if (11..=14).contains(&tail) {
        many
    } else {
        match n % 10 {
            1 => one,
            2..=4 => few,
            _ => many,
        }
    };
    format!("{n} {form}")
}

/// Встроенная аналитика внутри единого окна панели (вкладка «Аналитика»):
/// бывшее содержимое отдельного окна «Аналитика и история» без оконной рамки,
/// заголовка-перетаскивания и кнопки закрытия.
pub fn embedded_view(s: &State) -> El {
    let w = &s.analytics_win;
    let status_color = if !w.error.is_empty() {
        DANGER
    } else {
        DIM
    };
    let status_text = if !w.error.is_empty() {
        w.error.clone()
    } else if !w.export_status.is_empty() {
        w.export_status.clone()
    } else {
        w.status.clone()
    };

    let mut root = col().key("analytics-section").w_full().gap(8.0);

    let mut header = row()
        .key("aw-header")
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text("АНАЛИТИКА И ИСТОРИЯ").font(TITLE).color(GOLD))
        .child(el().grow(1.0));
    if !status_text.is_empty() {
        let full = status_text.clone();
        header.push_child(
            text(status_text)
                .font(SECTION)
                .color(status_color)
                .w(360.0)
                .truncate()
                .help(full),
        );
    }
    header.push_child(
        btn("aw-refresh", "Обновить", DIM)
            .help("Перечитать аналитику сохранённых сессий")
            .on_press(|s: &mut State| request_refresh(s)),
    );
    root.push_child(header);

    let mut tabs = row().key("aw-tabs").w_full().gap(6.0);
    for tab in AnalyticsTab::ALL {
        let active = w.tab == tab;
        tabs.push_child(
            btn(&format!("aw-tab-{}", tab.key()), tab.label(), if active { GOLD } else { DIM })
                .help(format!("Открыть вкладку «{}»", tab.label()))
                .on_press(move |s: &mut State| {
                    if s.analytics_win.tab != tab {
                        s.analytics_win.tab = tab;
                        let (key, asc) = tab.default_sort();
                        s.analytics_win.sort_key = key;
                        s.analytics_win.sort_asc = asc;
                    }
                    s.analytics_win.location_pick = false;
                    s.analytics_win.character_pick = false;
                }),
        );
    }
    root.push_child(tabs);

    let days_text = num(&w.days.text);
    let mut filters = row().key("aw-filters").w_full().gap(6.0).items_center();
    filters.push_child(section_title("ПЕРИОД:"));
    // «Сегодня» — календарный день с 00:00 (отдельный флаг today).
    filters.push_child(
        small_btn("aw-period-today", "Сегодня", if w.today { GOLD } else { DIM })
            .help("Период: Сегодня (календарный день с 00:00)")
            .on_press(|s: &mut State| {
                s.analytics_win.today = true;
                request_refresh(s);
            }),
    );
    for (label, days, key) in [
        ("24 часа", 1i64, "aw-period-1"),
        ("7 дн", 7i64, "aw-period-7"),
        ("30 дн", 30, "aw-period-30"),
        ("90 дн", 90, "aw-period-90"),
        ("Год", 365, "aw-period-365"),
        ("Всё", 0, "aw-period-all"),
    ] {
        let active = !w.today
            && if days == 0 {
                w.days.text.trim().is_empty() || days_text == 0
            } else {
                days_text == days
            };
        let label_owned = label.to_string();
        filters.push_child(
            small_btn(key, label, if active { GOLD } else { DIM })
                .help(format!("Период: {label_owned}"))
                .on_press(move |s: &mut State| {
                    s.analytics_win.today = false;
                    s.analytics_win.days.text = if days == 0 { String::new() } else { days.to_string() };
                    request_refresh(s);
                }),
        );
    }
    filters.push_child(section_title("ГРУППА:"));
    let group_now = if w.group.is_empty() { "month" } else { w.group.as_str() };
    for (label, group, key) in [
        ("День", "day", "aw-group-day"),
        ("Неделя", "week", "aw-group-week"),
        ("Месяц", "month", "aw-group-month"),
        ("Год", "year", "aw-group-year"),
    ] {
        let active = group_now == group;
        let group_owned = group.to_string();
        filters.push_child(
            small_btn(key, label, if active { GOLD } else { DIM })
                .help(format!("Группировка графика: {}", label.to_lowercase()))
                .on_press(move |s: &mut State| {
                    s.analytics_win.group = group_owned.clone();
                    request_refresh(s);
                }),
        );
    }
    filters.push_child(el().grow(1.0));
    let loc_label = {
        let cur = w.location.text.trim();
        if cur.is_empty() {
            "Локация: все".to_string()
        } else {
            format!("Локация: {cur}")
        }
    };
    filters.push_child(
        trunc_btn("aw-location", &loc_label, 170.0, DIM)
            .help(format!("Фильтр по локации: {loc_label}. Нажмите, чтобы выбрать другую"))
            .on_press(|s: &mut State| {
                s.analytics_win.location_pick = !s.analytics_win.location_pick;
                s.analytics_win.character_pick = false;
            }),
    );
    let ch_label = {
        let cur = w.character.text.trim();
        if cur.is_empty() {
            "Персонаж: все".to_string()
        } else {
            format!("Персонаж: {cur}")
        }
    };
    filters.push_child(
        trunc_btn("aw-character", &ch_label, 160.0, DIM)
            .help(format!("Фильтр по персонажу: {ch_label}. Нажмите, чтобы выбрать другого"))
            .on_press(|s: &mut State| {
                s.analytics_win.character_pick = !s.analytics_win.character_pick;
                s.analytics_win.location_pick = false;
            }),
    );
    filters.push_child(
        small_btn("aw-export-csv", "CSV", DIM)
            .help("Экспортировать текущую вкладку в CSV (в каталог данных)")
            .on_press(|s: &mut State| request_export(s, "csv")),
    );
    filters.push_child(
        small_btn("aw-export-json", "JSON", DIM)
            .help("Экспортировать текущую вкладку в JSON (в каталог данных)")
            .on_press(|s: &mut State| request_export(s, "json")),
    );
    root.push_child(filters);

    if w.location_pick {
        let mut picker = col()
            .key("aw-location-picker")
            .w_full()
            .gap(4.0)
            .padding(10.0)
            .radius(8.0)
            .fill(CARD)
            .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
            .child(text(format!(
                "ФИЛЬТР ПО ЛОКАЦИИ · {} {}",
                plural(w.location_options.len() as i64, "локация", "локации", "локаций"),
                if w.location_options.is_empty() { "в истории".to_string() } else { String::new() }
            ))
            .font(SECTION)
            .color(DIM));
        // Скроллируемая сетка по 4 кнопки: длинные названия обрезаются с подсказкой.
        let mut grid = col().key("aw-location-grid").w_full().gap(4.0).max_h(170.0)
            .scroll(ScrollSpec { stick_bottom: false });
        let mut line = row().w_full().gap(6.0).items_center();
        let mut in_line = 0usize;
        line.push_child(
            trunc_btn(
                "aw-loc-all",
                "Все локации",
                220.0,
                if w.location.text.trim().is_empty() { GOLD } else { DIM },
            )
            .on_press(|s: &mut State| {
                s.analytics_win.location.text.clear();
                s.analytics_win.location_pick = false;
                request_refresh(s);
            }),
        );
        in_line += 1;
        for name in &w.location_options {
            if in_line == 4 {
                grid.push_child(line);
                line = row().w_full().gap(6.0).items_center();
                in_line = 0;
            }
            let pick = name.clone();
            let active = w.location.text.trim() == name;
            line.push_child(
                trunc_btn(
                    &format!("aw-loc-{name}"),
                    name,
                    220.0,
                    if active { GOLD } else { DIM },
                )
                .on_press(move |s: &mut State| {
                    s.analytics_win.location.text = pick.clone();
                    s.analytics_win.location_pick = false;
                    request_refresh(s);
                }),
            );
            in_line += 1;
        }
        if in_line > 0 {
            grid.push_child(line);
        }
        picker.push_child(grid);
        root.push_child(picker);
    }

    if w.character_pick {
        let mut picker = col()
            .key("aw-character-picker")
            .w_full()
            .gap(4.0)
            .padding(10.0)
            .radius(8.0)
            .fill(CARD)
            .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
            .child(text(format!(
                "ФИЛЬТР ПО ПЕРСОНАЖУ · {} {}",
                plural(w.character_options.len() as i64, "персонаж", "персонажа", "персонажей"),
                if w.character_options.is_empty() { "в истории".to_string() } else { String::new() }
            ))
            .font(SECTION)
            .color(DIM));
        let mut grid = col().key("aw-character-grid").w_full().gap(4.0).max_h(170.0)
            .scroll(ScrollSpec { stick_bottom: false });
        let mut line = row().w_full().gap(6.0).items_center();
        let mut in_line = 0usize;
        line.push_child(
            trunc_btn(
                "aw-char-all",
                "Все персонажи",
                220.0,
                if w.character.text.trim().is_empty() { GOLD } else { DIM },
            )
            .on_press(|s: &mut State| {
                s.analytics_win.character.text.clear();
                s.analytics_win.character_pick = false;
                request_refresh(s);
            }),
        );
        in_line += 1;
        for name in &w.character_options {
            if in_line == 4 {
                grid.push_child(line);
                line = row().w_full().gap(6.0).items_center();
                in_line = 0;
            }
            let pick = name.clone();
            let active = w.character.text.trim() == name;
            line.push_child(
                trunc_btn(
                    &format!("aw-char-{name}"),
                    name,
                    220.0,
                    if active { GOLD } else { DIM },
                )
                .on_press(move |s: &mut State| {
                    s.analytics_win.character.text = pick.clone();
                    s.analytics_win.character_pick = false;
                    request_refresh(s);
                }),
            );
            in_line += 1;
        }
        if in_line > 0 {
            grid.push_child(line);
        }
        picker.push_child(grid);
        root.push_child(picker);
    }

    let content = match w.tab {
        AnalyticsTab::Overview => overview_view(w),
        AnalyticsTab::Sessions => sessions_view(s),
        AnalyticsTab::Trophies => items_view(w),
        AnalyticsTab::Monsters => monsters_view(w),
        AnalyticsTab::Locations => locations_view(w),
        AnalyticsTab::Characters => characters_view(w),
    };
    let mut body = col().key("aw-body").w_full().gap(8.0);
    body.push_child(content);
    root.push_child(body);
    root
}

/// Демо-данные для headless-сцен окна (только тесты/скриншоты).
pub fn demo_data() -> Value {
    json!({
        "days": 0, "group": "month", "location": "", "character": "",
        "overview": {
            "sessions": 3, "total": 4_100_000, "gold": 1_500_000, "items_value": 2_600_000,
            "items_qty": 142, "unique_items": 23, "seconds": 10_800, "per_hour": 1_366_666,
            "gold_per_hour": 500_000, "exp": 148_000, "exp_per_hour": 49_333, "kills": 117
        },
        "buckets": [
            {"label": "2026-10", "sessions": 1, "total": 1_200_000, "gold": 400_000, "items_value": 800_000, "seconds": 3_600, "per_hour": 1_200_000},
            {"label": "2026-11", "sessions": 1, "total": 1_800_000, "gold": 600_000, "items_value": 1_200_000, "seconds": 4_200, "per_hour": 1_542_857},
            {"label": "2026-12", "sessions": 1, "total": 1_100_000, "gold": 500_000, "items_value": 600_000, "seconds": 3_000, "per_hour": 1_320_000}
        ],
        "sessions": [
            {"file": "session_20261212_010000.json", "date": "2026-12-12 01:00", "location": "Пещеры голбинов", "character": "Кирилл", "duration_seconds": 870, "gold_picked": 428_166, "items_value": 856_334, "total": 1_284_500, "per_hour": 184_500, "exp": 12_345, "kills_total": 17},
            {"file": "session_20261110_204500.json", "date": "2026-11-10 20:45", "location": "Шахты Аранты", "character": "Кирилл", "duration_seconds": 1_800, "gold_picked": 210_000, "items_value": 430_000, "total": 640_000, "per_hour": 128_000, "exp": 21_000, "kills_total": 40},
            {"file": "session_20261009_150000.json", "date": "2026-10-09 15:00", "location": "Адамант", "character": "Альт", "duration_seconds": 7_200, "gold_picked": 105_000, "items_value": 0, "total": 105_000, "per_hour": 52_500, "exp": 5_000, "kills_total": 9}
        ],
        "items": [
            {"name": "Морион", "qty": 40, "value": 396_000},
            {"name": "Клык орка", "qty": 22, "value": 33_000},
            {"name": "Ключ Каменный", "qty": 12, "value": 18_000},
            {"name": "Зеркальный осколок", "qty": 7, "value": 3_500},
            {"name": "Зеленый мох", "qty": 61, "value": 3_660}
        ],
        "monsters": [
            {"name": "Кабан", "qty": 48},
            {"name": "Луговая Жужа", "qty": 31},
            {"name": "Жук Носорог", "qty": 17},
            {"name": "Огненный гролинг", "qty": 12},
            {"name": "Чёрный скарабей", "qty": 9}
        ],
        "kills_total": 117,
        "locations": [
            {"location": "Пещеры голбинов", "seconds": 4_200, "gold": 900_000, "items_value": 1_600_000, "total": 2_500_000, "per_hour": 2_142_857, "exp": 80_000, "kills_total": 60},
            {"location": "Шахты Аранты", "seconds": 3_600, "gold": 400_000, "items_value": 900_000, "total": 1_300_000, "per_hour": 1_300_000, "exp": 48_000, "kills_total": 42},
            {"location": "Адамант", "seconds": 3_000, "gold": 200_000, "items_value": 100_000, "total": 300_000, "per_hour": 360_000, "exp": 20_000, "kills_total": 15}
        ],
        "location_options": ["Адамант", "Пещеры голбинов", "Шахты Аранты"],
        "characters": [
            {"character": "Кирилл", "sessions": 2, "seconds": 2_670, "gold": 638_166, "items_value": 1_286_334, "total": 1_924_500, "per_hour": 2_595_056, "exp": 33_345, "kills_total": 57},
            {"character": "Альт", "sessions": 1, "seconds": 7_200, "gold": 105_000, "items_value": 0, "total": 105_000, "per_hour": 52_500, "exp": 5_000, "kills_total": 9}
        ],
        "character_options": ["Альт", "Кирилл"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FullAnalytics {
        parse_full_analytics(&demo_data()).expect("demo data")
    }

    #[test]
    fn parse_full_analytics_reads_all_sections() {
        let d = sample();
        assert_eq!(d.kpi.sessions, 3);
        assert_eq!(d.kpi.items_qty, 142);
        assert_eq!(d.kpi.unique_items, 23);
        assert_eq!(d.buckets.len(), 3);
        assert_eq!(d.sessions.len(), 3);
        assert_eq!(d.items.len(), 5);
        assert_eq!(d.monsters.len(), 5);
        assert_eq!(d.locations.len(), 3);
        assert_eq!(d.kills_total, 117);
        assert_eq!(d.location_options.len(), 3);
        assert_eq!(d.characters.len(), 2);
        assert_eq!(d.character_options.len(), 2);
        assert_eq!(d.character_options[0], "Альт");
        assert_eq!(d.characters[0].character, "Кирилл");
        assert_eq!(d.characters[0].sessions, 2);
        assert_eq!(d.sessions[0].location, "Пещеры голбинов");
        assert_eq!(d.sessions[0].character, "Кирилл");
        // Пустой/неполный ответ не роняет разбор.
        let empty = parse_full_analytics(&json!({})).expect("object");
        assert_eq!(empty.kpi.sessions, 0);
        assert!(empty.sessions.is_empty());
        assert!(parse_full_analytics(&json!(null)).is_none());
        assert!(parse_full_analytics(&json!({"overview": {"sessions": 2}})).unwrap().kpi.sessions == 2);
    }

    #[test]
    fn table_sorts_respect_keys_directions_and_ties() {
        use std::cmp::Ordering;
        fn check<T: Clone + std::fmt::Debug>(
            rows: &[T],
            sorted: &[T],
            cmp: impl Fn(&T, &T) -> Ordering,
            asc: bool,
            what: &str,
        ) {
            assert_eq!(sorted.len(), rows.len(), "{what}");
            for w in sorted.windows(2) {
                let ord = cmp(&w[0], &w[1]);
                let ok = if asc { ord != Ordering::Greater } else { ord != Ordering::Less };
                assert!(ok, "{what}: {w:?}");
            }
        }
        let sessions = vec![
            SessionTableRow { file: "a".into(), date: "2026-12-02 10:00".into(), location: "Шахты".into(), character: "Кирилл".into(), duration_seconds: 30, gold_picked: 300, items_value: 30, total: 330, per_hour: 39_600, exp: 15, kills_total: 3 },
            SessionTableRow { file: "b".into(), date: "2026-12-01 10:00".into(), location: "Адамант".into(), character: "Альт".into(), duration_seconds: 60, gold_picked: 100, items_value: 50, total: 150, per_hour: 9_000, exp: 30, kills_total: 1 },
            SessionTableRow { file: "c".into(), date: "2026-12-03 10:00".into(), location: "Пещеры".into(), character: "Борис".into(), duration_seconds: 20, gold_picked: 300, items_value: 10, total: 310, per_hour: 55_800, exp: 5, kills_total: 2 },
            SessionTableRow { file: "d".into(), date: "2026-12-04 10:00".into(), location: "Пещеры".into(), character: "Кирилл".into(), duration_seconds: 20, gold_picked: 100, items_value: 50, total: 150, per_hour: 27_000, exp: 30, kills_total: 5 },
        ];
        let session_keys: [(SortKey, fn(&SessionTableRow, &SessionTableRow) -> Ordering); 10] = [
            (SortKey::Date, |a, b| a.date.cmp(&b.date)),
            (SortKey::Location, |a, b| a.location.to_lowercase().cmp(&b.location.to_lowercase())),
            (SortKey::Character, |a, b| a.character.to_lowercase().cmp(&b.character.to_lowercase())),
            (SortKey::Duration, |a, b| a.duration_seconds.cmp(&b.duration_seconds)),
            (SortKey::Gold, |a, b| a.gold_picked.cmp(&b.gold_picked)),
            (SortKey::Items, |a, b| a.items_value.cmp(&b.items_value)),
            (SortKey::Total, |a, b| a.total.cmp(&b.total)),
            (SortKey::PerHour, |a, b| a.per_hour.cmp(&b.per_hour)),
            (SortKey::Exp, |a, b| a.exp.cmp(&b.exp)),
            (SortKey::Kills, |a, b| a.kills_total.cmp(&b.kills_total)),
        ];
        for (key, cmp) in session_keys {
            for asc in [true, false] {
                let sorted = sort_sessions(&sessions, key, asc);
                check(&sessions, &sorted, &cmp, asc, &format!("sessions {key:?} asc={asc}"));
            }
        }
        let files = |v: Vec<SessionTableRow>| v.into_iter().map(|r| r.file).collect::<Vec<_>>();
        assert_eq!(files(sort_sessions(&sessions, SortKey::Date, true)), vec!["b", "a", "c", "d"]);
        assert_eq!(files(sort_sessions(&sessions, SortKey::Date, false)), vec!["d", "c", "a", "b"]);
        // Равные total (b и d) — тайбрейк по дате.
        assert_eq!(files(sort_sessions(&sessions, SortKey::Total, false))[2..], ["b", "d"]);
        assert_eq!(files(sort_sessions(&sessions, SortKey::Location, true))[1..3], ["c", "d"]);

        let items = vec![
            ItemTableRow { name: "Морион".into(), qty: 2, value: 500 },
            ItemTableRow { name: "Агат".into(), qty: 5, value: 100 },
            ItemTableRow { name: "Клык".into(), qty: 5, value: 200 },
            ItemTableRow { name: "Болт".into(), qty: 1, value: 200 },
        ];
        let item_keys: [(SortKey, fn(&ItemTableRow, &ItemTableRow) -> Ordering); 3] = [
            (SortKey::Name, |a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            (SortKey::Qty, |a, b| a.qty.cmp(&b.qty)),
            (SortKey::Value, |a, b| a.value.cmp(&b.value)),
        ];
        for (key, cmp) in item_keys {
            for asc in [true, false] {
                let sorted = sort_items(&items, key, asc);
                check(&items, &sorted, &cmp, asc, &format!("items {key:?} asc={asc}"));
                if key == SortKey::Qty {
                    let names: Vec<&str> = sorted.iter().filter(|i| i.qty == 5).map(|i| i.name.as_str()).collect();
                    assert_eq!(names, vec!["Агат", "Клык"], "тайбрейк по имени при равном qty");
                }
                if key == SortKey::Value {
                    let names: Vec<&str> = sorted.iter().filter(|i| i.value == 200).map(|i| i.name.as_str()).collect();
                    assert_eq!(names, vec!["Болт", "Клык"], "тайбрейк по имени при равной стоимости");
                }
            }
        }
        let sorted_items_desc = sort_items(&items, SortKey::Name, false);
        assert_eq!(
            sorted_items_desc.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            vec!["Морион", "Клык", "Болт", "Агат"]
        );

        let monsters = vec![
            MonsterTableRow { name: "Кабан".into(), qty: 3 },
            MonsterTableRow { name: "Волк".into(), qty: 3 },
            MonsterTableRow { name: "Жук".into(), qty: 1 },
        ];
        for asc in [true, false] {
            let by_name = sort_monsters(&monsters, SortKey::Name, asc);
            check(&monsters, &by_name, |a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()), asc, "monsters name");
            let by_qty = sort_monsters(&monsters, SortKey::Qty, asc);
            check(&monsters, &by_qty, |a, b| a.qty.cmp(&b.qty), asc, "monsters qty");
            if !asc {
                let top2: Vec<&str> = by_qty.iter().take(2).map(|m| m.name.as_str()).collect();
                assert_eq!(top2, vec!["Волк", "Кабан"], "тайбрейк по имени при равном qty");
            }
        }

        let locations = vec![
            LocationTableRow { location: "Шахты".into(), seconds: 30, gold: 300, items_value: 30, total: 330, per_hour: 39_600, exp: 15, kills_total: 3 },
            LocationTableRow { location: "Адамант".into(), seconds: 60, gold: 100, items_value: 50, total: 150, per_hour: 9_000, exp: 30, kills_total: 1 },
            LocationTableRow { location: "Пещеры".into(), seconds: 20, gold: 300, items_value: 10, total: 310, per_hour: 55_800, exp: 5, kills_total: 2 },
            LocationTableRow { location: "Лес".into(), seconds: 20, gold: 100, items_value: 50, total: 150, per_hour: 27_000, exp: 30, kills_total: 5 },
        ];
        let loc_keys: [(SortKey, fn(&LocationTableRow, &LocationTableRow) -> Ordering); 8] = [
            (SortKey::Location, |a, b| a.location.to_lowercase().cmp(&b.location.to_lowercase())),
            (SortKey::Duration, |a, b| a.seconds.cmp(&b.seconds)),
            (SortKey::Gold, |a, b| a.gold.cmp(&b.gold)),
            (SortKey::Items, |a, b| a.items_value.cmp(&b.items_value)),
            (SortKey::Total, |a, b| a.total.cmp(&b.total)),
            (SortKey::PerHour, |a, b| a.per_hour.cmp(&b.per_hour)),
            (SortKey::Exp, |a, b| a.exp.cmp(&b.exp)),
            (SortKey::Kills, |a, b| a.kills_total.cmp(&b.kills_total)),
        ];
        for (key, cmp) in loc_keys {
            for asc in [true, false] {
                let sorted = sort_locations(&locations, key, asc);
                check(&locations, &sorted, &cmp, asc, &format!("locations {key:?} asc={asc}"));
            }
        }
        let loc_names = |v: Vec<LocationTableRow>| v.into_iter().map(|r| r.location).collect::<Vec<_>>();
        assert_eq!(loc_names(sort_locations(&locations, SortKey::Total, false)), vec!["Шахты", "Пещеры", "Адамант", "Лес"]);
        assert_eq!(loc_names(sort_locations(&locations, SortKey::Total, true))[..2], ["Адамант", "Лес"]);
        assert_eq!(loc_names(sort_locations(&locations, SortKey::Location, true)), vec!["Адамант", "Лес", "Пещеры", "Шахты"]);
        assert_eq!(default_asc(SortKey::Name), true);
        assert_eq!(default_asc(SortKey::Location), true);
        assert_eq!(default_asc(SortKey::Character), true);
        assert_eq!(default_asc(SortKey::Total), false);

        let characters = vec![
            CharacterTableRow { character: "Кирилл".into(), sessions: 2, seconds: 300, gold: 400, items_value: 100, total: 500, per_hour: 6000, exp: 50, kills_total: 7 },
            CharacterTableRow { character: "Альт".into(), sessions: 5, seconds: 100, gold: 900, items_value: 0, total: 900, per_hour: 32400, exp: 10, kills_total: 2 },
            CharacterTableRow { character: "Борис".into(), sessions: 1, seconds: 200, gold: 400, items_value: 100, total: 500, per_hour: 9000, exp: 80, kills_total: 4 },
        ];
        let char_keys: [(SortKey, fn(&CharacterTableRow, &CharacterTableRow) -> Ordering); 9] = [
            (SortKey::Character, |a, b| a.character.to_lowercase().cmp(&b.character.to_lowercase())),
            (SortKey::Qty, |a, b| a.sessions.cmp(&b.sessions)),
            (SortKey::Duration, |a, b| a.seconds.cmp(&b.seconds)),
            (SortKey::Gold, |a, b| a.gold.cmp(&b.gold)),
            (SortKey::Items, |a, b| a.items_value.cmp(&b.items_value)),
            (SortKey::Total, |a, b| a.total.cmp(&b.total)),
            (SortKey::PerHour, |a, b| a.per_hour.cmp(&b.per_hour)),
            (SortKey::Exp, |a, b| a.exp.cmp(&b.exp)),
            (SortKey::Kills, |a, b| a.kills_total.cmp(&b.kills_total)),
        ];
        for (key, cmp) in char_keys {
            for asc in [true, false] {
                let sorted = sort_characters(&characters, key, asc);
                check(&characters, &sorted, &cmp, asc, &format!("characters {key:?} asc={asc}"));
            }
        }
        let char_names = |v: Vec<CharacterTableRow>| v.into_iter().map(|r| r.character).collect::<Vec<_>>();
        assert_eq!(char_names(sort_characters(&characters, SortKey::Total, false)), vec!["Альт", "Борис", "Кирилл"]);
        assert_eq!(char_names(sort_characters(&characters, SortKey::Character, true)), vec!["Альт", "Борис", "Кирилл"]);
    }

    #[test]
    fn window_requests_and_result_routing() {
        let mut s = State::default();
        s.analytics_win.days.text = "30".to_string();
        s.analytics_win.group = "week".to_string();
        s.analytics_win.location.text = "Пещеры".to_string();
        // Без движка запросы дают понятную ошибку.
        request_refresh(&mut s);
        assert_eq!(s.analytics_win.error, "движок не запущен");
        request_export(&mut s, "csv");
        assert_eq!(s.analytics_win.error, "движок не запущен");
        assert!(s.analytics_win.export_status.is_empty());

        // Чужой id игнорируется.
        let mut foreign = State::default();
        assert!(!apply_result(&mut foreign, 777, true, &demo_data(), ""));
        assert!(foreign.analytics_win.data.is_none());

        // Свой id get_analytics_full заполняет данные и опции локаций.
        s.analytics_win.pending.push((10, "get_analytics_full".to_string()));
        assert!(apply_result(&mut s, 10, true, &demo_data(), ""));
        let data = s.analytics_win.data.as_ref().expect("data");
        assert_eq!(data.kpi.sessions, 3);
        assert_eq!(s.analytics_win.location_options.len(), 3);
        assert_eq!(s.analytics_win.character_options, vec!["Альт", "Кирилл"]);
        assert!(s.analytics_win.pending.is_empty());

        // Ошибка запроса.
        s.analytics_win.pending.push((11, "get_analytics_full".to_string()));
        assert!(apply_result(&mut s, 11, false, &json!(null), "нет базы"));
        assert_eq!(s.analytics_win.error, "get_analytics_full: нет базы");

        // Экспорт: путь в статусе.
        s.analytics_win.pending.push((12, "export_analytics".to_string()));
        assert!(apply_result(&mut s, 12, true, &json!({"path": "C:\\data\\analytics_items.csv"}), ""));
        assert_eq!(s.analytics_win.export_status, "экспортировано: C:\\data\\analytics_items.csv");
        assert_eq!(s.analytics_win.error, "");
        // Невалидный ответ get_analytics_full даёт понятную ошибку и не портит данные.
        s.analytics_win.pending.push((13, "get_analytics_full".to_string()));
        assert!(apply_result(&mut s, 13, true, &json!(null), ""));
        assert_eq!(s.analytics_win.error, "get_analytics_full: некорректный ответ");
        assert!(s.analytics_win.data.is_some());
        // export_table для всех вкладок.
        assert_eq!(AnalyticsTab::Overview.export_table(), "overview");
        assert_eq!(AnalyticsTab::Sessions.export_table(), "sessions");
        assert_eq!(AnalyticsTab::Trophies.export_table(), "items");
        assert_eq!(AnalyticsTab::Monsters.export_table(), "monsters");
        assert_eq!(AnalyticsTab::Locations.export_table(), "locations");
        assert_eq!(AnalyticsTab::Characters.export_table(), "characters");
        assert_eq!(AnalyticsTab::Characters.label(), "Персонажи");
    }

    #[test]
    fn periods_today_and_last_24_hours_query_params() {
        // «24 часа» ставит days = 1 и today = false (последние 24 часа).
        let mut w = AnalyticsWindowState::default();
        w.days.text = "1".to_string();
        let params = query_params(&w);
        assert_eq!(params["days"], json!(1));
        assert_eq!(params["today"], json!(false));
        assert_eq!(params["group"], json!("month"));
        assert_eq!(params["character"], json!(""));
        let mut w_ch = AnalyticsWindowState::default();
        w_ch.character.text = "Кирилл".to_string();
        assert_eq!(query_params(&w_ch)["character"], json!("Кирилл"));
        // «Сегодня» — календарный день с 00:00 (флаг today = true).
        let mut w2 = AnalyticsWindowState::default();
        w2.today = true;
        w2.days.text = "1".to_string();
        let params2 = query_params(&w2);
        assert_eq!(params2["today"], json!(true));
        // Экспорт использует те же параметры (today уходит в export_analytics).
        let mut s = State::default();
        s.analytics_win.today = true;
        s.analytics_win.data = Some(sample());
        s.analytics_win.tab = AnalyticsTab::Overview;
        assert_eq!(embedded_view(&s).key_ref(), Some("analytics-section"));
        s.analytics_win.today = false;
        s.analytics_win.days.text = "1".to_string();
        assert_eq!(embedded_view(&s).key_ref(), Some("analytics-section"));
    }

    #[test]
    fn embedded_view_builds_all_tabs_with_data_and_empty() {
        let mut s = State::default();
        for tab in AnalyticsTab::ALL {
            s.analytics_win.tab = tab;
            assert_eq!(embedded_view(&s).key_ref(), Some("analytics-section"));
        }
        s.analytics_win.data = Some(sample());
        s.analytics_win.location_options = s.analytics_win.data.as_ref().unwrap().location_options.clone();
        s.analytics_win.character_options = s.analytics_win.data.as_ref().unwrap().character_options.clone();
        s.analytics_win.location_pick = true;
        s.analytics_win.character_pick = true;
        for tab in AnalyticsTab::ALL {
            s.analytics_win.tab = tab;
            let (key, asc) = tab.default_sort();
            s.analytics_win.sort_key = key;
            s.analytics_win.sort_asc = asc;
            let root = embedded_view(&s);
            assert_eq!(root.key_ref(), Some("analytics-section"));
        }
        // Пикер с большим числом длинных локаций и выбранной длинной подписью строится.
        s.analytics_win.tab = AnalyticsTab::Locations;
        s.analytics_win.location_pick = true;
        s.analytics_win.location_options = (0..60)
            .map(|i| format!("Очень длинное название локации {:02}", i))
            .collect();
        s.analytics_win.location.text = "Очень длинное название локации 01".to_string();
        assert_eq!(embedded_view(&s).key_ref(), Some("analytics-section"));
        // Пустые таблицы (данные без строк) тоже рисуются.
        let mut empty = sample();
        empty.sessions.clear();
        empty.items.clear();
        empty.monsters.clear();
        empty.locations.clear();
        empty.characters.clear();
        empty.buckets.clear();
        empty.kpi = Kpi::default();
        s.analytics_win.data = Some(empty);
        for tab in AnalyticsTab::ALL {
            s.analytics_win.tab = tab;
            assert_eq!(embedded_view(&s).key_ref(), Some("analytics-section"));
        }
    }
}
===== END FILE: ui-rune/src/analytics_window.rs =====


===== FILE: ui-rune/src/info.rs (310 lines, 13711 bytes) =====
//! Окно «О программе» и общий текст для карточки «О ПРОГРАММЕ» в разделе «Инфо».
//!
//! Текст один для HUD-окна и панели: `message_content()`. Кнопка «i» на HUD
//! открывает отдельное окно `info::view` (см. `crate::open_info_window`),
//! раздел панели «Инфо» (пункт навигации рядом с «Настройками») встраивает тот же
//! `message_content()`.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, ScrollSpec, Tx, col, el, row, text};

use crate::hud::State;

/// Размер окна «О программе» (логические px при масштабе 100%).
pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 640.0;
/// Заголовок окна (по нему окно центрируется и масштабируется в main.rs).
pub const WINDOW_TITLE: &str = "LootTrack — о программе";

/// Ссылка на репозиторий LootTrack (открывается кнопкой «Открыть GitHub»).
pub const GITHUB_URL: &str = "https://github.com/KirillAbramkin/LootTrack";

pub const TITLE_TEXT: &str = "LootTrack — от игрока для игроков";
pub const GREETING: &str =
    "Привет! Я в Royal Quest с 2012 года — и все эти годы мечтал о трекере, который считает фарм за меня. Не дождался — сделал сам. Один, по вечерам после работы. Бывает, засиживаюсь до ночи: не могу остановиться.";
pub const FREE: &str =
    "LootTrack бесплатный и останется таким: без рекламы, подписок и платных функций. Я делаю его не ради денег — просто хотел, чтобы такой инструмент был у каждого.";
pub const THANKS_INTRO: &str =
    "Если он экономит тебе время, ты можешь сказать мне «спасибо» письмом с чем-нибудь ценным на игровую почту:";
pub const SERVER_PHOENIX: &str = "• Сервер Феникс — Гаубица";
pub const SERVER_HELIOS: &str = "• Сервер Гелиос — ActiveBaby";
pub const AFTER_THANKS: &str =
    "Даже мелочь — уже поддержка. Это совершенно не обязательно: платных функций нет и не будет, трекер одинаково работает у всех. Признаюсь: пока таких писем не было ни одного. Первое я запомню навсегда.";
pub const SUPPORT_INTRO: &str = "Поддержать можно и бесплатно, за пару секунд:";
pub const SUPPORT_STAR: &str =
    "• поставь звезду на GitHub — так о трекере узнает больше игроков;";
pub const SUPPORT_FEEDBACK: &str =
    "• напиши, чего не хватает или что сломалось, — в issues на GitHub или письмом на игровую почту (ники выше); это напрямую влияет на следующие обновления;";
pub const SUPPORT_FRIENDS: &str = "• расскажи о LootTrack друзьям и согильдийцам.";
pub const FAREWELL: &str = "Спасибо, что пользуешься LootTrack. Удачного фарма!";

// Палитра в стиле панели (OpenCode): тёмный плоский фон, нейтральные карточки.
const BG: Color = Color { r: 0.0044, g: 0.0052, b: 0.0070, a: 1.0 };
const CARD: Color = Color { r: 0.0080, g: 0.0110, b: 0.0176, a: 1.0 };
const CARD_HI: Color = Color { r: 0.0130, g: 0.0185, b: 0.0319, a: 1.0 };
const TEXT: Color = Color { r: 0.8388, g: 0.8714, b: 0.9387, a: 1.0 };
const BODY_COLOR: Color = Color { r: 0.48, g: 0.52, b: 0.60, a: 1.0 };
const DIM: Color = Color { r: 0.3140, g: 0.3613, b: 0.4508, a: 1.0 };
const ACCENT: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 1.0 };
const SERVER_COLOR: Color = Color { r: 0.90, g: 0.66, b: 0.20, a: 1.0 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };

const TITLE_FONT: TextStyle = TextStyle::new(19.0, 700.0);
const SECTION_FONT: TextStyle = TextStyle::new(12.0, 600.0);
const BODY: TextStyle = TextStyle::new(14.0, 400.0);
const SERVER_FONT: TextStyle = TextStyle::new(14.5, 600.0);
const FINAL_FONT: TextStyle = TextStyle::new(15.0, 600.0);
const BTN_FONT: TextStyle = TextStyle::new(13.0, 600.0);

fn para(content: &str) -> El {
    text(content.to_string())
        .font(BODY)
        .color(BODY_COLOR)
        .w_full()
        .wrap()
        .selectable(true)
}

fn btn(key: &str, label: &str, color: Color) -> El {
    el()
        .key(key)
        .label(label)
        .help(label)
        .role("button")
        .focusable(true)
        .h(34.0)
        .padding(11.0)
        .radius(9.0)
        .fill(CARD)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.07 })
        .hover_fill(CARD_HI)
        .items_center()
        .child(text(label.to_string()).font(BTN_FONT).color(color))
}

/// Строка версии в шапке окна «О программе».
pub fn version_line() -> String {
    format!("Версия {}", crate::update::APP_VERSION)
}

/// Общий текст «О программе»: используется в окне и в карточке настроек.
pub fn message_content() -> El {
    col()
        .key("about-content")
        .w_full()
        .max_w(860.0)
        .gap(10.0)
        .child(
            text(TITLE_TEXT)
                .key("about-title")
                .font(TITLE_FONT)
                .color(ACCENT)
                .w_full()
                .wrap(),
        )
        .child(para(GREETING))
        .child(para(FREE))
        .child(para(THANKS_INTRO))
        .child(
            col()
                .key("about-servers")
                .w_full()
                .gap(4.0)
                .padding(12.0)
                .radius(10.0)
                .fill(CARD)
                .border_gradient(
                    1.0,
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
                )
                .child(
                    text(SERVER_PHOENIX)
                        .key("about-server-phoenix")
                        .font(SERVER_FONT)
                        .color(SERVER_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SERVER_HELIOS)
                        .key("about-server-helios")
                        .font(SERVER_FONT)
                        .color(SERVER_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        )
        .child(para(AFTER_THANKS))
        .child(para(SUPPORT_INTRO))
        .child(
            col()
                .key("about-support")
                .w_full()
                .gap(4.0)
                .child(
                    text(SUPPORT_STAR)
                        .key("about-support-star")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SUPPORT_FEEDBACK)
                        .key("about-support-feedback")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SUPPORT_FRIENDS)
                        .key("about-support-friends")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        )
        .child(
            col()
                .key("about-github")
                .w_full()
                .gap(6.0)
                .child(
                    text(GITHUB_URL)
                        .key("about-github-url")
                        .font(BODY)
                        .color(ACCENT)
                        .w_full()
                        .wrap_anywhere()
                        .selectable(true),
                )
                .child(
                    btn("about-github-open", "Открыть GitHub", ACCENT)
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            let _ = tx.open_url(GITHUB_URL);
                        }),
                ),
        )
        .child(
            text(FAREWELL)
                .key("about-farewell")
                .font(FINAL_FONT)
                .color(TEXT)
                .w_full()
                .wrap(),
        )
}

/// Содержимое окна «О программе» (без масштабирования — для тестов и сцены).
fn window_view() -> El {
    let mut body = col()
        .key("info-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        // Текст длинный: на маленьком экране/масштабе 150% окно прокручивается.
        .scroll(ScrollSpec { stick_bottom: false });
    body.push_child(message_content());
    col()
        .key("info-root")
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(12.0)
        .radius(14.0)
        .fill(BG)
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
        )
        .on_drag(|_: &mut State, d: &mut rune::Drag, _: &mut Tx| crate::drag_info(*d))
        .child(
            row()
                .key("info-header")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text("LOOTTRACK").font(TITLE_FONT).color(ACCENT))
                .child(text("О программе").font(SECTION_FONT).color(DIM))
                .child(el().grow(1.0))
                .child(
                    text(version_line())
                        .font(SECTION_FONT)
                        .color(DIM),
                )
                .child(
                    btn("info-close", "×", DIM)
                        .help("Закрыть окно «О программе»")
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            tx.close_window();
                        }),
                ),
        )
        .child(body)
}

/// View отдельного окна «О программе».
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.scale);
    window_view()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_text_has_servers_github_stars_and_no_telegram() {
        assert_eq!(WINDOW_TITLE, "LootTrack — о программе");
        assert_eq!((WIDTH, HEIGHT), (560.0, 640.0));
        let all = [
            TITLE_TEXT,
            GREETING,
            FREE,
            THANKS_INTRO,
            SERVER_PHOENIX,
            SERVER_HELIOS,
            AFTER_THANKS,
            SUPPORT_INTRO,
            SUPPORT_STAR,
            SUPPORT_FEEDBACK,
            SUPPORT_FRIENDS,
            GITHUB_URL,
            FAREWELL,
        ]
        .join("\n");
        assert_eq!(TITLE_TEXT, "LootTrack — от игрока для игроков");
        assert!(GREETING.contains("в Royal Quest с 2012 года"));
        assert!(GREETING.contains("Не дождался — сделал сам"));
        assert!(FREE.contains("без рекламы, подписок и платных функций"));
        assert!(AFTER_THANKS.contains("Первое я запомню навсегда"));
        assert!(SUPPORT_INTRO.contains("Поддержать можно и бесплатно"));
        assert!(SUPPORT_STAR.contains("звезду на GitHub"));
        assert!(SUPPORT_FEEDBACK.contains("в issues на GitHub"));
        assert!(SUPPORT_FRIENDS.contains("согильдийцам"));
        assert!(SERVER_PHOENIX.starts_with("• Сервер Феникс — Гаубица"));
        assert!(SERVER_HELIOS.starts_with("• Сервер Гелиос — ActiveBaby"));
        assert!(all.contains("https://github.com/KirillAbramkin/LootTrack"));
        assert!(!all.contains("Неваляшка"));
        assert!(!all.contains("соклановц"));
        assert!(!all.contains("Telegram"));
        assert!(!all.contains("@abram_kv"));
    }

    #[test]
    fn about_content_and_window_view_build() {
        assert_eq!(version_line(), "Версия 1.0.5");
        assert_eq!(message_content().key_ref(), Some("about-content"));
        assert_eq!(window_view().key_ref(), Some("info-root"));
    }
}
===== END FILE: ui-rune/src/info.rs =====
