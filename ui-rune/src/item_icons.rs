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
