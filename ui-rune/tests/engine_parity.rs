//! Parity-тесты движка против golden-фикстур Python-эталона.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use regex::Regex;
use serde_json::{json, Map, Value};

use loottrack_ui::engine::alerts::{AlertBook, ANIMATIONS, NO_SOUND};
use loottrack_ui::engine::audio::NullAudio;
use loottrack_ui::engine::commands::CommandError;
use loottrack_ui::engine::exp::ExpParser;
use loottrack_ui::engine::ocr::{
    normalize_workers, preprocess_for_chat, select_workers, split_bands, OcrEngine, WorkersSetting,
};
use loottrack_ui::engine::parser::{
    ChatParser, Event, GoldEvent, ItemEvent, SessionStats,
};
use loottrack_ui::engine::store::{CardBook, MonsterBook, Paths, PriceBook, Settings};
use loottrack_ui::engine::Engine;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("engine")
}

fn project_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn load_fixture(name: &str) -> Value {
    let path = fixtures_dir().join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("нет фикстуры {}: {}", path.display(), e));
    serde_json::from_str(&text).expect("битый JSON фикстуры")
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("loottrack_parity_{}_{}_{}_{}", tag, std::process::id(), nanos, n));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if std::env::var_os("KEEP_PARITY_TMP").is_some() {
            eprintln!("KEEP_PARITY_TMP: {}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn normalize_value(v: &Value, tmp: &str) -> Value {
    match v {
        Value::String(s) => {
            let mut text = s.replace(tmp, "<TMP>");
            let re = Regex::new(r"loottrack-backup-\d{8}-\d{6}(_\d+)?\.zip").unwrap();
            text = re.replace_all(&text, "loottrack-backup-<STAMP>.zip").to_string();
            Value::String(text)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(|x| normalize_value(x, tmp)).collect()),
        Value::Object(obj) => {
            let mut out = Map::new();
            for (k, x) in obj {
                out.insert(k.clone(), normalize_value(x, tmp));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn make_cards_db(path: &Path, cards: &[Value]) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS cards (name TEXT PRIMARY KEY, signs INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS item_types (name TEXT PRIMARY KEY, type TEXT, subtype TEXT);",
    )
    .unwrap();
    for c in cards {
        let name = c[0].as_str().unwrap();
        let signs = c[1].as_i64().unwrap_or(0);
        conn.execute("INSERT OR REPLACE INTO cards(name, signs) VALUES(?1, ?2)", rusqlite::params![name, signs]).unwrap();
    }
}

fn make_monsters_db(path: &Path, names: &[String]) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS monsters (name TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);",
    )
    .unwrap();
    for name in names {
        conn.execute("INSERT OR REPLACE INTO monsters(name) VALUES(?1)", rusqlite::params![name]).unwrap();
    }
    conn.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES('monsters_total', ?1)",
        rusqlite::params![names.len().to_string()],
    )
    .unwrap();
}

fn parser_event_value(ev: &Event) -> Value {
    match ev {
        Event::Item(e) => json!({
            "kind": "item",
            "name": e.name,
            "raw_name": e.raw_name,
            "quantity": e.quantity,
            "price": e.unit_price,
            "total": e.total,
            "time": e.time,
            "location": e.location,
            "ratio": round3(e.ratio),
        }),
        Event::Gold(e) => json!({
            "kind": "gold", "amount": e.amount, "time": e.time, "location": e.location,
        }),
    }
}

// ---------------------------------------------------------------------------
// 1. Парсер
// ---------------------------------------------------------------------------

#[test]
fn parity_parser_cases() {
    let fixture = load_fixture("parser_cases.json");
    let cases = fixture["cases"].as_array().unwrap();
    let mut failures: Vec<String> = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let dir = TempDir::new("parser");
        let setup = &case["setup"];
        fs::write(dir.0.join("prices.json"), serde_json::to_string(&setup["prices"]).unwrap()).unwrap();
        fs::write(dir.0.join("aliases.json"), serde_json::to_string(&setup["aliases"]).unwrap()).unwrap();
        let cards = setup["cards"].as_array().cloned().unwrap_or_default();
        let card_book = if cards.is_empty() {
            None
        } else {
            make_cards_db(&dir.0.join("cards.db"), &cards);
            Some(CardBook::load(&dir.0.join("cards.db")))
        };
        let mut book = PriceBook::new(
            dir.0.join("prices.json"),
            dir.0.join("aliases.json"),
            setup["threshold"].as_f64().unwrap_or(0.82),
            None,
            card_book,
            setup["sign_price"].as_i64().unwrap_or(50000),
        );
        let mut parser = ChatParser::new();
        let clock = case["clock"].as_str().unwrap_or("2026-01-01T12:35:00");
        let time_part = clock.split('T').nth(1).unwrap_or("12:35:00");
        let parts: Vec<u32> = time_part.split(':').map(|p| p.parse().unwrap_or(0)).collect();
        parser.clock_override = Some((parts[0], parts[1], parts[2]));

        let steps = case["steps"].as_array().unwrap();
        let expected = case["expected"].as_array().unwrap();
        for (step, exp) in steps.iter().zip(expected.iter()) {
            let op = step["op"].as_str().unwrap();
            match op {
                "parse_frame" => {
                    let lines: Vec<String> = step["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                    let location = step["location"].as_str().unwrap_or("Локация");
                    let events = parser.parse_frame(&lines, location, &mut book);
                    let actual: Vec<Value> = events.iter().map(parser_event_value).collect();
                    let expected_events = exp["events"].as_array().cloned().unwrap_or_default();
                    if actual != expected_events {
                        failures.push(format!(
                            "[{}] events mismatch\n  actual:   {}\n  expected: {}",
                            name,
                            serde_json::to_string(&actual).unwrap(),
                            serde_json::to_string(&expected_events).unwrap()
                        ));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "prime" => {
                    let lines: Vec<String> = step["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                    let n = parser.prime(&lines, &mut book);
                    if n != exp["count"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime count {} != {}", name, n, exp["count"]));
                    }
                }
                "reset" => {
                    parser.reset();
                }
                other => panic!("неизвестный шаг {}", other),
            }
        }
    }
    assert!(failures.is_empty(), "parser parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 1b. Парсер опыта/убийств
// ---------------------------------------------------------------------------

#[test]
fn parity_exp_cases() {
    let fixture = load_fixture("exp_cases.json");
    let cases = fixture["cases"].as_array().unwrap();
    let mut failures: Vec<String> = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut parser = ExpParser::new();
        let clock = case["clock"].as_str().unwrap_or("12:00:00");
        let parts: Vec<u32> = clock.split(':').map(|p| p.parse().unwrap_or(0)).collect();
        parser.clock_override = Some((parts[0], parts[1], parts[2]));
        let steps = case["steps"].as_array().unwrap();
        let expected = case["expected"].as_array().unwrap();
        for (step, exp) in steps.iter().zip(expected.iter()) {
            match step["op"].as_str().unwrap() {
                "parse_frame" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let events = parser.parse_frame(&lines);
                    let actual: Vec<Value> = events
                        .iter()
                        .map(|e| json!({"monster": e.monster, "exp": e.exp, "time": e.time}))
                        .collect();
                    let expected_events = exp["events"].as_array().cloned().unwrap_or_default();
                    if actual != expected_events {
                        failures.push(format!(
                            "[{}] events mismatch\n  actual:   {}\n  expected: {}",
                            name,
                            serde_json::to_string(&actual).unwrap(),
                            serde_json::to_string(&expected_events).unwrap()
                        ));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "prime" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let n = parser.prime(&lines);
                    if n != exp["count"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime count {} != {}", name, n, exp["count"]));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "reset" => parser.reset(),
                other => panic!("неизвестный шаг {}", other),
            }
        }
    }
    assert!(failures.is_empty(), "exp parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 1c. Справочник имён монстров (monsters.db)
// ---------------------------------------------------------------------------

#[test]
fn parity_monster_cases() {
    let fixture = load_fixture("monster_cases.json");
    let names: Vec<String> = fixture["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let threshold = fixture["threshold"].as_f64().unwrap_or(0.82);
    let dir = TempDir::new("monsters");
    let db_path = dir.0.join("monsters.db");
    make_monsters_db(&db_path, &names);
    let mut book = MonsterBook::load(db_path.clone(), threshold);
    let mut failures: Vec<String> = Vec::new();
    for case in fixture["resolves"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let actual = book.resolve(q);
        let expected = case["expected"].as_str().unwrap();
        if actual != expected {
            failures.push(format!("[resolve] {:?}: {:?} != {:?}", q, actual, expected));
        }
    }
    for case in fixture["threshold_cases"].as_array().unwrap() {
        let th = case["threshold"].as_f64().unwrap();
        book.set_threshold(th);
        for item in case["resolves"].as_array().unwrap() {
            let q = item["query"].as_str().unwrap();
            let actual = book.resolve(q);
            let expected = item["expected"].as_str().unwrap();
            if actual != expected {
                failures.push(format!("[resolve @{}] {:?}: {:?} != {:?}", th, q, actual, expected));
            }
        }
    }
    for case in fixture["parser_cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let th = case["threshold"].as_f64().unwrap_or(0.82);
        let mut parser = ExpParser::new().with_monsters(MonsterBook::load(db_path.clone(), th));
        let clock = case["clock"].as_str().unwrap_or("20:40:00");
        let parts: Vec<u32> = clock.split(':').map(|p| p.parse().unwrap_or(0)).collect();
        parser.clock_override = Some((parts[0], parts[1], parts[2]));
        let steps = case["steps"].as_array().unwrap();
        let expected = case["expected"].as_array().unwrap();
        for (step, exp) in steps.iter().zip(expected.iter()) {
            match step["op"].as_str().unwrap() {
                "parse_frame" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let events = parser.parse_frame(&lines);
                    let actual: Vec<Value> = events
                        .iter()
                        .map(|e| json!({"monster": e.monster, "exp": e.exp, "time": e.time}))
                        .collect();
                    let expected_events = exp["events"].as_array().cloned().unwrap_or_default();
                    if actual != expected_events {
                        failures.push(format!(
                            "[{}] events mismatch\n  actual:   {}\n  expected: {}",
                            name,
                            serde_json::to_string(&actual).unwrap(),
                            serde_json::to_string(&expected_events).unwrap()
                        ));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "prime" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let n = parser.prime(&lines);
                    if n != exp["count"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime count {} != {}", name, n, exp["count"]));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "reset" => parser.reset(),
                "set_threshold" => {
                    let t = step["threshold"].as_f64().unwrap();
                    parser.set_monster_threshold(t);
                    if let Some(exp_th) = exp["threshold"].as_f64() {
                        let actual_th = parser.monster_book().map(|b| b.threshold).unwrap_or(0.0);
                        if actual_th != exp_th {
                            failures.push(format!("[{}] threshold {} != {}", name, actual_th, exp_th));
                        }
                    }
                }
                other => panic!("неизвестный шаг {}", other),
            }
        }
    }
    assert!(failures.is_empty(), "monster parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 2. Цены/алиасы/карты
// ---------------------------------------------------------------------------

#[test]
fn parity_prices_cases() {
    let fixture = load_fixture("prices_cases.json");
    let dir = TempDir::new("prices");
    let cards = fixture["cards"].as_array().cloned().unwrap_or_default();
    make_cards_db(&dir.0.join("cards.db"), &cards);
    let card_book = CardBook::load(&dir.0.join("cards.db"));
    fs::write(dir.0.join("prices.json"), serde_json::to_string(&fixture["prices"]).unwrap()).unwrap();
    fs::write(dir.0.join("aliases.json"), "{}").unwrap();
    let mut book = PriceBook::new(
        dir.0.join("prices.json"),
        dir.0.join("aliases.json"),
        fixture["threshold"].as_f64().unwrap_or(0.82),
        None,
        Some(card_book),
        fixture["sign_price"].as_i64().unwrap_or(50000),
    );
    let mut failures: Vec<String> = Vec::new();
    for case in fixture["resolves"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let m = book.resolve(q);
        let actual = json!({
            "canonical": m.canonical,
            "price": m.price,
            "ratio": round3(m.ratio),
            "source": m.source,
            "found": m.found(),
        });
        let expected = json!({
            "canonical": case["canonical"],
            "price": case["price"],
            "ratio": round3(case["ratio"].as_f64().unwrap_or(0.0)),
            "source": case["source"],
            "found": case["found"],
        });
        if actual != expected {
            failures.push(format!("resolve {:?}: actual {} expected {}", q, actual, expected));
        }
    }
    for case in fixture["price_of"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let actual = json!(book.price_of(q));
        if actual != case["price"] {
            failures.push(format!("price_of {:?}: {} != {}", q, actual, case["price"]));
        }
    }
    for case in fixture["searches"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let actual: Vec<Value> = book.search(q, 1000).into_iter().map(|(n, p)| json!([n, p])).collect();
        let expected = case["items"].as_array().cloned().unwrap_or_default();
        if actual != expected {
            failures.push(format!("search {:?}: actual {} expected {}", q, serde_json::to_string(&actual).unwrap(), serde_json::to_string(&expected).unwrap()));
        }
    }
    assert!(failures.is_empty(), "prices parity failures:\n{}", failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 3. Алерты и звуки
// ---------------------------------------------------------------------------

#[test]
fn parity_alerts_cases() {
    let fixture = load_fixture("alerts_cases.json");
    let dir = TempDir::new("alerts");
    let sounds = dir.0.join("sounds");
    fs::create_dir_all(sounds.join("sub")).unwrap();
    for name in ["game.mp3", "win.wav", "note.ogg", "readme.txt"] {
        fs::write(sounds.join(name), b"x").unwrap();
    }
    let settings_path = dir.0.join("settings.json");
    fs::write(&settings_path, json!({"alerts": {"tiers": fixture["tiers_raw"]}}).to_string()).unwrap();
    let mut settings = Settings::load(settings_path);
    let mut alerts = AlertBook::from_settings(&settings, sounds.clone());
    assert_eq!(json!(alerts.available_sounds()), fixture["available_sounds"]);
    for case in fixture["checks"].as_array().unwrap() {
        let total = case["total"].as_i64().unwrap();
        let tier = alerts.check(total);
        let actual = match tier {
            None => Value::Null,
            Some(t) => json!({"threshold": t.threshold, "sound": t.sound, "animation": t.animation,
                              "has_sound": t.has_sound(), "has_animation": t.has_animation()}),
        };
        assert_eq!(actual, case["tier"], "check({})", total);
    }
    settings.set("alerts.enabled", json!(false), false);
    alerts.reload(&settings);
    for case in fixture["checks_disabled"].as_array().unwrap() {
        let total = case["total"].as_i64().unwrap();
        let tier = alerts.check(total);
        let actual = match tier { None => Value::Null, Some(t) => json!(t.threshold) };
        assert_eq!(actual, case["tier"], "disabled check({})", total);
    }
    settings.set("alerts.enabled", json!(true), false);
    alerts.reload(&settings);
    for case in fixture["sound_paths"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let actual = alerts.sound_path(name).map(|p| p.file_name().unwrap().to_string_lossy().to_string());
        assert_eq!(json!(actual), case["file"], "sound_path({:?})", name);
    }
    assert_eq!(json!(ANIMATIONS), fixture["animations"]);
    assert_eq!(NO_SOUND, fixture["no_sound"].as_str().unwrap());
}

// ---------------------------------------------------------------------------
// 4. OCR: политика воркеров, полосы, golden-кадры
// ---------------------------------------------------------------------------

#[test]
fn parity_ocr_workers_and_bands() {
    let fixture = load_fixture("ocr_expected.json");
    for case in fixture["workers"]["normalize"].as_array().unwrap() {
        let input = &case["input"];
        let got = normalize_workers(Some(input));
        let expected = if case["expected"].as_str() == Some("auto") {
            WorkersSetting::Auto
        } else {
            WorkersSetting::Fixed(case["expected"].as_i64().unwrap() as usize)
        };
        assert_eq!(got, expected, "normalize({})", input);
    }
    for case in fixture["workers"]["select"].as_array().unwrap() {
        let setting = match &case["setting"] {
            Value::String(s) if s == "auto" => WorkersSetting::Auto,
            other => WorkersSetting::Fixed(other.as_i64().unwrap() as usize),
        };
        let (target, reason) = select_workers(
            setting,
            case["current"].as_u64().unwrap() as usize,
            case["bands"].as_u64().unwrap() as usize,
            case["last_chat_ms"].as_i64().unwrap(),
            case["drops"].as_u64().unwrap() as usize,
        );
        let expected = case["expected"].as_array().unwrap();
        assert_eq!(json!([target, reason]), json!(expected), "select {:?}", case);
    }
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    let prep = preprocess_for_chat(&chat, 2);
    let expected_size = fixture["chat_preprocessed_size"].as_array().unwrap();
    assert_eq!(prep.width(), expected_size[0].as_u64().unwrap() as u32);
    assert_eq!(prep.height(), expected_size[1].as_u64().unwrap() as u32);
    for case in fixture["split_bands"].as_array().unwrap() {
        let parts = case["parts"].as_u64().unwrap() as usize;
        let got: Vec<Value> = split_bands(&prep, parts).into_iter().map(|(a, b)| json!([a, b])).collect();
        assert_eq!(json!(got), case["expected"], "bands parts={}", parts);
    }
}

#[test]
fn portable_tesseract_ocr_works() {
    let portable = project_root().join("dist").join("LootTrackPortable");
    if !portable.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
        eprintln!("dist/LootTrackPortable ещё не собран — тест пропущен");
        return;
    }
    let dir = TempDir::new("port_ocr");
    let paths = Paths::new(&portable.to_string_lossy(), Some(&dir.0.to_string_lossy()));
    assert!(paths.tesseract_dir().starts_with(&portable), "должна использоваться папка Portable");
    let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &json!(1))
        .expect("OCR из минимального Tesseract-OCR Portable должен запуститься");
    let fixture = load_fixture("ocr_expected.json");
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    let loc = image::open(fixtures_dir().join("ocr_location.png")).unwrap().to_rgb8();
    assert_eq!(json!(ocr.read_chat_lines(&chat).expect("chat OCR")), fixture["chat_expected"]);
    assert_eq!(json!(ocr.read_line(&loc)), fixture["location_expected"]);
    assert_eq!(ocr.failures, 0);
    ocr.close();
}

#[test]
#[ignore]
fn ocr_golden_latency_bench() {
    let fixture = load_fixture("ocr_expected.json");
    let dir = TempDir::new("ocr_bench");
    let project = project_root();
    let paths = Paths::new(&project.to_string_lossy(), Some(&dir.0.to_string_lossy()));
    let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &json!("auto")).expect("OCR должен запуститься");
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    // прогрев + авто-рост числа воркеров (первый кадр > 100 мс → до числа полос)
    for _ in 0..4 {
        let _ = ocr.read_chat_lines(&chat);
    }
    let mut times: Vec<i64> = Vec::new();
    for _ in 0..15 {
        let _ = ocr.read_chat_lines(&chat);
        times.push(ocr.last_ms);
    }
    times.sort();
    let p50 = times[times.len() / 2];
    let p95 = times[(times.len() * 95) / 100];
    eprintln!("OCR golden chat: setting=auto workers={} runs={} p50={} ms p95={} ms min={} max={} all={:?}",
        ocr.current_workers(), ocr.runs, p50, p95, times[0], times[times.len() - 1], times);
    assert_eq!(json!(ocr.read_chat_lines(&chat).expect("chat OCR")), fixture["chat_expected"]);
    assert!(p50 <= 100, "OCR p50 {} мс > 100 мс", p50);
    ocr.close();
}

#[test]
fn parity_ocr_golden_frames() {
    let fixture = load_fixture("ocr_expected.json");
    let dir = TempDir::new("ocr");
    let project = project_root();
    let paths = Paths::new(&project.to_string_lossy(), Some(&dir.0.to_string_lossy()));
    let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &json!(1)).expect("OCR должен запуститься на репозиторном Tesseract-OCR");
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    let loc = image::open(fixtures_dir().join("ocr_location.png")).unwrap().to_rgb8();
    let chat_lines = ocr.read_chat_lines(&chat).expect("chat OCR");
    assert_eq!(json!(chat_lines), fixture["chat_expected"], "chat OCR");
    let loc_line = ocr.read_line(&loc);
    assert_eq!(json!(loc_line), fixture["location_expected"], "location OCR");
    assert_eq!(ocr.failures, 0);
    assert_eq!(ocr.runs, 2);
    ocr.close();
}

// ---------------------------------------------------------------------------
// 5. Команды v2, настройки, сессии, аналитика
// ---------------------------------------------------------------------------

#[test]
fn parity_commands_sessions_analytics() {
    let fixture = load_fixture("commands_cases.json");
    let data_files = &fixture["data_files"];
    let dir = TempDir::new("commands");
    let tmp_str = dir.0.to_string_lossy().to_string();
    fs::create_dir_all(dir.0.join("sessions")).unwrap();
    fs::create_dir_all(dir.0.join("sounds")).unwrap();
    for name in data_files["sounds"].as_array().unwrap() {
        fs::write(dir.0.join("sounds").join(name.as_str().unwrap()), b"x").unwrap();
    }
    fs::write(dir.0.join("settings.json"), serde_json::to_string_pretty(&data_files["settings"]).unwrap()).unwrap();
    fs::write(dir.0.join("config.json"), serde_json::to_string_pretty(&data_files["config"]).unwrap()).unwrap();
    fs::write(dir.0.join("prices.json"), serde_json::to_string(&data_files["prices"]).unwrap()).unwrap();
    fs::write(dir.0.join("aliases.json"), "{}").unwrap();
    make_cards_db(&dir.0.join("cards.db"), data_files["cards"].as_array().unwrap());

    let audio = NullAudio::new(0.8);
    let audio_state = audio.clone();
    let paths = Paths::new(&tmp_str, Some(&tmp_str));
    let mut engine = Engine::new(
        paths,
        Box::new(audio),
        None,
        Box::new(|_v: Value| {}),
    )
    .expect("Engine::new");

    // Seed sessions in DB (как в генераторе фикстуры).
    if let Some(db) = &engine.db {
        let mut guard = db.lock().unwrap();
        for seed in data_files["seed_sessions"].as_array().unwrap() {
            let file = seed["file"].as_str().unwrap();
            let payload = &seed["payload"];
            guard.save_session(file, payload).expect("seed session");
        }
    }

    // Начальные события статистики.
    for ev in data_files["initial_events"].as_array().unwrap() {
        let kind = ev["kind"].as_str().unwrap();
        match kind {
            "gold" => engine.stats.apply(&Event::Gold(GoldEvent {
                amount: ev["amount"].as_i64().unwrap(),
                time: ev["time"].as_str().unwrap().to_string(),
                location: ev["location"].as_str().unwrap().to_string(),
            })),
            "item" | "item_unknown" => {
                let resolved = kind == "item";
                engine.stats.apply(&Event::Item(ItemEvent {
                    name: ev["name"].as_str().unwrap().to_string(),
                    raw_name: ev["name"].as_str().unwrap().to_string(),
                    quantity: ev["quantity"].as_i64().unwrap(),
                    unit_price: if resolved { ev["price"].as_i64() } else { None },
                    total: ev["total"].as_i64().unwrap_or(0),
                    time: ev["time"].as_str().unwrap().to_string(),
                    location: ev["location"].as_str().unwrap().to_string(),
                    ratio: if resolved { 1.0 } else { 0.0 },
                }));
            }
            other => panic!("неизвестный kind {}", other),
        }
    }

    let mut failures: Vec<String> = Vec::new();
    for (idx, step) in fixture["steps"].as_array().unwrap().iter().enumerate() {
        let op = step["op"].as_str().unwrap();
        if op == "stats" {
            let snap = engine.stats.snapshot().to_dict();
            let keep = ["gold_picked", "items_value", "total", "items_count", "unique_items",
                        "unknown_items", "unknown_count", "items", "unknown", "categories", "location"];
            let mut actual = Map::new();
            for k in keep {
                actual.insert(k.to_string(), snap.get(k).cloned().unwrap_or(Value::Null));
            }
            let actual = Value::Object(actual);
            let expected = step["expected"].clone();
            if actual != expected {
                failures.push(format!("step {} stats mismatch\n actual:   {}\n expected: {}", idx, actual, expected));
            }
            continue;
        }
        let name = step["name"].as_str().unwrap();
        let data = match &step["data"] {
            Value::Null => json!({}),
            other => other.clone(),
        };
        let result: Result<Value, CommandError> = engine.router_apply(name, &data);
        match result {
            Ok(payload) => {
                if step["ok"].as_bool() != Some(true) {
                    failures.push(format!("step {} {}: unexpected ok, expected error {:?}", idx, name, step["error"]));
                    continue;
                }
                let actual = normalize_value(&payload, &tmp_str);
                let expected = step["expected"].clone();
                if actual != expected {
                    failures.push(format!(
                        "step {} {} result mismatch\n actual:   {}\n expected: {}",
                        idx, name, serde_json::to_string(&actual).unwrap(), serde_json::to_string(&expected).unwrap()
                    ));
                }
            }
            Err(err) => {
                if step["ok"].as_bool() != Some(false) {
                    failures.push(format!("step {} {}: unexpected error {:?}, expected ok {}", idx, name, err.0, step["expected"]));
                } else if err.0 != step["error"].as_str().unwrap_or("") {
                    failures.push(format!("step {} {} error mismatch: {:?} != {:?}", idx, name, err.0, step["error"]));
                }
            }
        }
    }

    // Дополнительные проверки (extra).
    let extra = &fixture["extra"];
    let played: Vec<Value> = audio_state.played.lock().unwrap().iter().map(|p| json!(p)).collect();
    if json!(played) != extra["audio_played"] {
        failures.push(format!("audio_played: {} != {}", json!(played), extra["audio_played"]));
    }
    let volume = *audio_state.volume.lock().unwrap();
    if (volume - extra["audio_volume"].as_f64().unwrap()).abs() > 1e-9 {
        failures.push(format!("audio_volume: {} != {}", volume, extra["audio_volume"]));
    }
    let mut session_files: Vec<String> = fs::read_dir(dir.0.join("sessions"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    session_files.sort();
    if json!(session_files) != extra["sessions_dir_files"] {
        failures.push(format!("sessions_dir_files: {} != {}", json!(session_files), extra["sessions_dir_files"]));
    }
    let backup_exists = fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("loottrack-backup-") && e.file_name().to_string_lossy().ends_with(".zip"));
    if backup_exists != extra["backup_exists"].as_bool().unwrap_or(false) {
        failures.push(format!("backup_exists: {} != {}", backup_exists, extra["backup_exists"]));
    }
    let price_after = json!(engine.book.price_of("Морион"));
    if price_after != extra["price_after_reset"] {
        failures.push(format!("price_after_reset: {} != {}", price_after, extra["price_after_reset"]));
    }
    assert!(failures.is_empty(), "commands parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn inprocess_engine_protocol_smoke() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("proto");
    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data = dir.0.to_string_lossy().to_string();
    let data2 = data.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    for line in [
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"get_settings\",\"id\":1}\n",
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"pause\",\"id\":2}\n",
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"get_regions\",\"id\":3}\n",
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"pause\",\"id\":4}\n",
    ] {
        cmd_tx.send(line.as_bytes().to_vec()).unwrap();
    }
    let mut results: std::collections::HashMap<i64, Value> = std::collections::HashMap::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(results.contains_key(&1)
        && results.contains_key(&2)
        && results.contains_key(&3)
        && results.contains_key(&4))
        && Instant::now() < deadline
    {
        match out_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("result") {
                        if let Some(id) = v.get("id").and_then(Value::as_i64) {
                            results.insert(id, v);
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let r1 = results.get(&1).expect("get_settings result");
    assert_eq!(r1["ok"], true);
    assert_eq!(r1["data"]["settings"]["engine"]["ocr_workers"], "auto");
    assert_eq!(r1["data"]["settings"]["engine"]["exp_hud"], true);
    assert_eq!(r1["data"]["no_sound"], "Без звука");
    let r3 = results.get(&3).expect("get_regions result");
    assert_eq!(r3["data"]["window_title"], "Royal Quest");
    assert_eq!(results.get(&2).expect("pause result")["ok"], true);
    assert_eq!(results.get(&4).expect("pause 2 result")["ok"], true);

    // Сброс на паузе: пустая сессия не сохраняется, новая сессия остаётся на паузе.
    cmd_tx
        .send("{\"t\":\"cmd\",\"v\":2,\"name\":\"reset\",\"id\":5}\n".as_bytes().to_vec())
        .unwrap();
    let mut got_reset = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !got_reset && Instant::now() < deadline {
        if let Ok(bytes) = out_rx.recv_timeout(Duration::from_millis(200)) {
            let text = String::from_utf8_lossy(&bytes);
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if v.get("t").and_then(Value::as_str) == Some("result") && v["id"] == 5 {
                    assert_eq!(v["ok"], true);
                    assert_eq!(v["data"]["reset"], true);
                    assert_eq!(v["data"]["saved"], false, "пустая сессия не сохраняется");
                    got_reset = true;
                }
                if v.get("t").and_then(Value::as_str) == Some("stats") {
                    assert_eq!(v["paused"], true);
                    assert_eq!(v["elapsed_seconds"], 0);
                    assert_eq!(v["per_hour"], 0);
                }
            }
        }
    }
    assert!(got_reset, "reset result не пришёл");
    drop(cmd_tx);
    let res = join.join().expect("движок не упал");
    assert!(res.is_ok(), "run_engine: {:?}", res);
    // Финальное сохранение пустой сессии: в режиме SQLite строк в sessions нет.
    let conn = rusqlite::Connection::open(dir.0.join("loottrack.db")).unwrap();
    let count: i64 = conn
        .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "пустая сессия не должна сохраняться в loottrack.db");
}

#[test]
fn engine_emits_stats_every_second_when_idle_and_paused() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("tick");
    fs::write(
        dir.0.join("config.json"),
        json!({"game": {"window_title": "NoSuchGameWindowZZZ", "client_size": [1280, 720]},
               "regions": {"chat": null, "location": null}}).to_string(),
    )
    .unwrap();
    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data = dir.0.to_string_lossy().to_string();
    let data2 = data.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });

    let collect = |out_rx: &mpsc::Receiver<Vec<u8>>, duration: Duration| -> Vec<Value> {
        let mut stats = Vec::new();
        let deadline = Instant::now() + duration;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match out_rx.recv_timeout(deadline - now) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        if v.get("t").and_then(Value::as_str) == Some("stats") {
                            stats.push(v);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        stats
    };

    // ~3 секунды в простое без окна игры: stats должен приходить ~1 раз в секунду.
    let idle = collect(&out_rx, Duration::from_millis(3200));
    assert!(idle.len() >= 2, "ожидалось ≥2 stats за 3.2 с, пришло {}: {:?}", idle.len(),
            idle.iter().map(|s| s["elapsed_seconds"].clone()).collect::<Vec<_>>());
    assert_eq!(idle.last().unwrap()["window_found"], false);

    // На паузе stats продолжает приходить; сброс на паузе → elapsed=0, per_hour=0.
    cmd_tx.send(b"{\"t\":\"cmd\",\"v\":2,\"name\":\"pause\",\"id\":1}\n".to_vec()).unwrap();
    cmd_tx.send(b"{\"t\":\"cmd\",\"v\":2,\"name\":\"reset\",\"id\":2}\n".to_vec()).unwrap();
    let paused = collect(&out_rx, Duration::from_millis(2600));
    assert!(paused.len() >= 2, "на паузе stats не приходил регулярно: {}", paused.len());
    let last = paused.last().unwrap();
    assert_eq!(last["paused"], true);
    assert_eq!(last["elapsed_seconds"], 0);
    assert_eq!(last["per_hour"], 0);
    drop(cmd_tx);
    let res = join.join().unwrap();
    assert!(res.is_ok(), "run_engine: {:?}", res);
}

#[test]
fn stats_time_location_and_json_fallback_store() {
    use loottrack_ui::engine::sessions::SessionStore;

    let mut stats = SessionStats::new(None);
    assert!(stats.set_location("Пещеры"));
    stats.apply(&Event::Gold(GoldEvent { amount: 3600, time: "12:00:00".to_string(), location: "Пещеры".to_string() }));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let token = stats.snapshot();
    assert!(token.elapsed_seconds >= 1, "elapsed не растёт: {}", token.elapsed_seconds);
    assert!(token.per_hour >= 3600, "per_hour: {}", token.per_hour);
    // Пауза останавливает elapsed и per_hour.
    stats.pause();
    let e1 = stats.elapsed();
    let per_hour_at_pause = stats.per_hour();
    std::thread::sleep(std::time::Duration::from_millis(250));
    assert_eq!(stats.elapsed(), e1, "elapsed должен стоять на паузе");
    assert_eq!(stats.per_hour(), per_hour_at_pause, "per_hour должен стоять на паузе");
    stats.resume();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(stats.set_location("Шахты"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    let summary = stats.location_summary();
    assert_eq!(summary.len(), 2, "две локации в сводке: {:?}", summary.iter().map(|s| &s.location).collect::<Vec<_>>());
    let caves = summary.iter().find(|s| s.location == "Пещеры").unwrap();
    let mines = summary.iter().find(|s| s.location == "Шахты").unwrap();
    assert_eq!(caves.gold, 3600);
    assert_eq!(caves.total, 3600);
    assert!(!caves.is_current && mines.is_current);
    assert!(caves.seconds >= 1);
    assert!(summary.windows(2).all(|w| w[0].per_hour >= w[1].per_hour), "сводка должна быть отсортирована по per_hour");

    // JSON-фолбэк SessionStore (без SQLite): файлы, история, экспорт, удаление, бэкап.
    let dir = TempDir::new("json_store");
    let mut store = SessionStore::new(dir.0.join("sessions"), None);
    let path = store.save(&stats.snapshot(), &stats.event_log).expect("save json");
    assert!(path.is_file());
    let hist = store.history(10);
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0]["gold_picked"], 3600);
    assert!(store.best().is_some());
    let name = store.current_file().to_string();
    let loaded = store.load_session(&name).expect("load_session json");
    assert_eq!(loaded["gold_picked"], 3600);
    assert_eq!(store.analytics_rows(10).len(), 1);
    let dest = dir.0.join("exported.json");
    assert!(store.export_session(&name, Some(dest.clone())).is_some());
    assert!(dest.is_file());
    assert!(store.delete_session(&name));
    assert!(!path.exists());
    assert!(store.history(10).is_empty());
    // Новое сохранение и clear_history удаляют файлы, backup создаёт zip.
    store.save(&stats.snapshot(), &stats.event_log).unwrap();
    assert!(store.clear_history(true) >= 1);
    let zip = store.backup().expect("backup zip");
    let bytes = fs::read(&zip).unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
}

/// Живой e2e-прогон движка с настоящим захватом окна: синтетическое окно
/// «Royal Quest» (Tkinter) рисует чат и локацию, затем добавляет новую строку
/// лута; движок через GDI BitBlt + libtesseract распознаёт её, парсит,
/// начисляет предмет, срабатывает алерт и приходит `drop`. Запускать вручную:
/// `cargo test --test engine_parity live_capture_ocr_drop -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_capture_ocr_drop() {
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("live_fake_game");
    let tmp = dir.0.to_string_lossy().to_string();
    fs::write(dir.0.join("prices.json"), json!({"Морион": 9900}).to_string()).unwrap();
    fs::write(
        dir.0.join("config.json"),
        json!({
            "game": {"window_title": "Royal Quest", "client_size": [760, 260]},
            "regions": {
                "chat": {"rect": [0, 0, 760, 180], "client_size": [760, 260]},
                "location": {"rect": [0, 185, 360, 220], "client_size": [760, 260]}
            }
        }).to_string(),
    )
    .unwrap();
    let script = dir.0.join("fake_game.py");
    fs::write(
        &script,
        r##"
import tkinter as tk
root = tk.Tk()
root.title("Royal Quest")
root.overrideredirect(True)
root.geometry("760x260+1250+200")
root.attributes("-topmost", True)
root.configure(bg="#181c18")
c = tk.Canvas(root, width=760, height=260, bg="#181c18", highlightthickness=0)
c.pack(fill="both", expand=True)
c.create_text(10, 10, anchor="nw", text="12:34:56 Получен предмет: Морион (1 шт.)", fill="#e8e8e8", font=("Arial", 15))
c.create_text(10, 200, anchor="nw", text="Пещеры голбинов", fill="#ebebeb", font=("Arial", 18))
def add_line():
    c.create_text(10, 45, anchor="nw", text="12:35:10 Получен предмет: Морион (1 шт.)", fill="#e8e8e8", font=("Arial", 15))
root.after(2500, add_line)
root.after(12000, root.destroy)
root.mainloop()
"##,
    )
    .unwrap();
    let python = project_root().join(".venv").join("Scripts").join("python.exe");
    let mut child = Command::new(&python).arg(&script).spawn().expect("запуск python fake_game.py");
    std::thread::sleep(Duration::from_millis(900));

    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data2 = tmp.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    let mut stats: Vec<Value> = Vec::new();
    let mut drop_msg: Option<Value> = None;
    let mut location = String::new();
    let deadline = Instant::now() + Duration::from_secs(9);
    loop {
        let done = drop_msg.is_some() && stats.iter().any(|s| s["items_value"] == 9900);
        if done || Instant::now() >= deadline {
            break;
        }
        match out_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    match v.get("t").and_then(Value::as_str) {
                        Some("stats") => {
                            if v["location"].as_str().map(|s| !s.is_empty() && s != "Неизвестно").unwrap_or(false) {
                                location = v["location"].as_str().unwrap_or("").to_string();
                            }
                            stats.push(v);
                        }
                        Some("drop") => drop_msg = Some(v),
                        _ => {}
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(cmd_tx);
    let _ = join.join();
    let _ = child.kill();
    let _ = child.wait();
    eprintln!("live location: {:?}", location);
    eprintln!("live stats count: {}", stats.len());
    if let Some(last) = stats.last() {
        eprintln!("live last stats: items_value={} total={} items={} window_found={}",
            last["items_value"], last["total"], last["items"], last["window_found"]);
    }
    eprintln!("live drop: {:?}", drop_msg);
    assert!(stats.iter().any(|s| s["window_found"] == true), "окно игры не найдено движком");
    assert!(!location.is_empty() && location != "Неизвестно", "локация не распознана/не принята");
    assert!(location.starts_with("Пеш") && location.ends_with("бинов"), "локация: {:?}", location);
    let drop_msg = drop_msg.expect("drop message не пришёл");
    assert_eq!(drop_msg["name"], "Морион");
    assert_eq!(drop_msg["total"], 9900);
    assert_eq!(drop_msg["threshold"], 5000);
    let last = stats.last().expect("нет stats");
    assert_eq!(last["items_value"], 9900);
    assert_eq!(last["items"]["Морион"], 1);
}

/// Живой e2e-прогон области опыта: синтетическое окно рисует синий лог боя,
/// движок через GDI BitBlt + libtesseract распознаёт строки, парсер опыта
/// начисляет опыт/убийства (старые строки prime не засчитывает, строка без
/// «Получено опыта» считается убийством с опытом 0). Запускать вручную:
/// `cargo test --test engine_parity live_capture_ocr_exp -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_capture_ocr_exp() {
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("live_fake_exp");
    let tmp = dir.0.to_string_lossy().to_string();
    fs::write(dir.0.join("prices.json"), "{}").unwrap();
    fs::write(
        dir.0.join("config.json"),
        json!({
            "game": {"window_title": "LootTrackExpE2E", "client_size": [760, 260]},
            "regions": {
                "chat": {"rect": [0, 0, 760, 100], "client_size": [760, 260]},
                "location": {"rect": [0, 105, 360, 140], "client_size": [760, 260]},
                "exp": {"rect": [0, 150, 760, 250], "client_size": [760, 260]}
            }
        })
        .to_string(),
    )
    .unwrap();
    let script = dir.0.join("fake_exp_game.py");
    fs::write(
        &script,
        r##"
import tkinter as tk
root = tk.Tk()
root.title("LootTrackExpE2E")
root.overrideredirect(True)
root.geometry("760x260+20+20")
root.attributes("-topmost", True)
root.configure(bg="#101418")
c = tk.Canvas(root, width=760, height=260, bg="#101418", highlightthickness=0)
c.pack(fill="both", expand=True)
c.create_text(10, 10, anchor="nw", text="12:34:56 Вы вошли в игру.", fill="#e8e8e8", font=("Arial", 15))
c.create_text(10, 112, anchor="nw", text="Пещеры голбинов", fill="#ebebeb", font=("Arial", 18))
c.create_text(10, 153, anchor="nw", text="20:39:00 Старый моб погибает. Получено опыта: 5.", fill="#8fc4ff", font=("Arial", 14))
def add_lines():
    c.create_text(10, 177, anchor="nw", text="20:39:10 Кабан погибает. Получено опыта: 70.", fill="#8fc4ff", font=("Arial", 14))
    c.create_text(10, 201, anchor="nw", text="20:39:12 Луговая Жужа погибает. Получено опыта: 14.", fill="#8fc4ff", font=("Arial", 14))
    c.create_text(10, 225, anchor="nw", text="20:39:14 Мерцающая Жужа погибает.", fill="#8fc4ff", font=("Arial", 14))
root.after(3000, add_lines)
root.after(14000, root.destroy)
root.mainloop()
"##,
    )
    .unwrap();
    let python = project_root().join(".venv").join("Scripts").join("python.exe");
    let mut child = Command::new(&python).arg(&script).spawn().expect("запуск python fake_exp_game.py");
    std::thread::sleep(Duration::from_millis(900));

    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data2 = tmp.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    let kills_total = |s: &Value| -> i64 {
        s["kills"]
            .as_object()
            .map(|o| o.values().filter_map(Value::as_i64).sum())
            .unwrap_or(0)
    };
    let mut stats: Vec<Value> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        if stats.iter().any(|s| s["exp"] == 84 && kills_total(s) >= 3) || Instant::now() >= deadline {
            break;
        }
        match out_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("stats") {
                        stats.push(v);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(cmd_tx);
    let _ = join.join();
    let _ = child.kill();
    let _ = child.wait();
    if let Some(last) = stats.last() {
        eprintln!(
            "live exp last stats: exp={} exp_per_hour={} kills={} exp_enabled={} exp_hud={} window_found={} location={}",
            last["exp"], last["exp_per_hour"], last["kills"], last["exp_enabled"], last["exp_hud"], last["window_found"], last["location"]
        );
    }
    assert!(stats.iter().any(|s| s["window_found"] == true), "окно игры не найдено движком");
    let last = stats.last().expect("нет stats");
    assert_eq!(last["exp"], 84, "опыт должен быть 70+14 (история prime и kill-only не дают опыт)");
    assert_eq!(last["exp_enabled"], true);
    assert_eq!(last["exp_hud"], true);
    let kills = last["kills"].as_object().expect("kills объект");
    assert_eq!(kills.len(), 3, "три убийства (включая строку без опыта): {:?}", kills);
    assert_eq!(kills.values().filter_map(Value::as_i64).sum::<i64>(), 3);
}

/// Живой e2e picker'а областей: синтетическое окно «игры», команда pick_regions,
/// выделение чата и локации, Enter на шаге опыта (пропуск). Проверяет, что
/// подсказка на первом шаге есть и не скрывается при движении мыши (только при
/// mousedown), плашка не перекрывает правый верхний угол, а выделение — только
/// рамка без белой заливки. Запускать вручную:
/// `cargo test --test engine_parity live_picker_flow -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_picker_flow() {
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("live_picker");
    let tmp = dir.0.to_string_lossy().to_string();
    fs::write(dir.0.join("prices.json"), "{}").unwrap();
    fs::write(
        dir.0.join("config.json"),
        json!({
            "game": {"window_title": "LootTrackPickerE2E", "client_size": [800, 400]},
            "regions": {}
        })
        .to_string(),
    )
    .unwrap();
    let script = dir.0.join("fake_picker_game.py");
    fs::write(
        &script,
        r##"
import tkinter as tk
root = tk.Tk()
root.title("LootTrackPickerE2E")
root.overrideredirect(True)
root.geometry("800x400+30+30")
root.attributes("-topmost", True)
c = tk.Canvas(root, width=800, height=400, bg="#101418", highlightthickness=0)
c.pack(fill="both", expand=True)
# «локация» в правом верхнем углу — плашка подсказки не должна её перекрывать
c.create_rectangle(680, 5, 790, 25, fill="#406080", outline="")
# «чат» внизу справа: только фон, чтобы проверить отсутствие белой заливки
c.create_rectangle(400, 250, 780, 380, fill="#101418", outline="")
root.after(20000, root.destroy)
root.mainloop()
"##,
    )
    .unwrap();
    let python = project_root().join(".venv").join("Scripts").join("python.exe");
    let mut child = Command::new(&python).arg(&script).spawn().expect("запуск python fake_picker_game.py");
    std::thread::sleep(Duration::from_millis(900));

    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data2 = tmp.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    let mut found = false;
    let deadline = Instant::now() + Duration::from_secs(8);
    while !found && Instant::now() < deadline {
        if let Ok(bytes) = out_rx.recv_timeout(Duration::from_millis(250)) {
            let text = String::from_utf8_lossy(&bytes);
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if v.get("t").and_then(Value::as_str) == Some("stats") && v["window_found"] == true {
                    found = true;
                }
            }
        }
    }
    assert!(found, "окно игры не найдено движком");
    cmd_tx
        .send("{\"t\":\"cmd\",\"v\":2,\"name\":\"pick_regions\",\"id\":10}\n".as_bytes().to_vec())
        .unwrap();

    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
            fn SendMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let class = wide("LootTrackRegionPicker");
        let title = wide("LootTrack — выбор областей");
        let mut hwnd: *mut c_void = std::ptr::null_mut();
        let deadline = Instant::now() + Duration::from_secs(8);
        while hwnd.is_null() && Instant::now() < deadline {
            hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!hwnd.is_null(), "окно picker'а не появилось");
        let mut game = loottrack_ui::engine::capture::GameWindow::new("LootTrackPickerE2E");
        assert!(game.find(true), "тестовое окно игры не найдено");
        let (ox, oy) = game.client_origin();
        std::thread::sleep(Duration::from_millis(400));
        let shots = std::env::var("LOOTTRACK_PICKER_SHOTS").map(PathBuf::from).unwrap_or_else(|_| dir.0.join("shots"));
        fs::create_dir_all(&shots).unwrap();
        let mut grabber = loottrack_ui::engine::capture::ScreenGrabber::new();
        let mut snap = |name: &str| {
            let img = grabber.grab(ox, oy, 800, 400).expect("снимок picker'а");
            img.save(shots.join(name)).expect("сохранить скриншот");
            img
        };
        let bright_count = |img: &image::RgbImage| {
            img.enumerate_pixels()
                .filter(|(x, y, p)| *x > 100 && *x < 700 && *y >= 8 && *y < 44 && p.0.iter().all(|&v| v > 150))
                .count()
        };
        // Шаг 1: подсказка есть, локация в правом верхнем углу не перекрыта.
        let s1 = snap("picker_step1.png");
        let bright = bright_count(&s1);
        assert!(bright > 20, "на первом шаге нет подсказки (светлых пикселей: {})", bright);
        let loc_px = s1.get_pixel(730, 15).0;
        assert!(loc_px[2] > 90 && loc_px[0] < 90, "правый верхний угол перекрыт плашкой: {:?}", loc_px);
        let close_px = s1.get_pixel(762, 23).0;
        assert!(
            close_px[0] > 180 && close_px[1] < 130 && close_px[2] < 130,
            "кнопка закрытия × не нарисована в правом верхнем углу: {:?}",
            close_px
        );

        let lparam = |x: i32, y: i32| -> isize { ((y as isize) << 16) | ((x as isize) & 0xFFFF) };
        let drag = |x1: i32, y1: i32, x2: i32, y2: i32| {
            unsafe {
                SendMessageW(hwnd, 0x0201, 1, lparam(x1, y1));
                SendMessageW(hwnd, 0x0200, 1, lparam(x2, y2));
                SendMessageW(hwnd, 0x0202, 0, lparam(x2, y2));
            }
            std::thread::sleep(Duration::from_millis(350));
        };
        // Движение мыши без нажатия после паузы >0.8 с не должно скрывать подсказку
        // первого шага (баг из отзыва: подсказка пропадала при начале выделения).
        std::thread::sleep(Duration::from_millis(900));
        unsafe {
            SendMessageW(hwnd, 0x0200, 0, lparam(300, 150));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s1m = snap("picker_step1_after_move.png");
        let bright_moved = bright_count(&s1m);
        assert!(
            bright_moved > 20,
            "подсказка шага 1 скрылась при движении мыши (светлых пикселей: {})",
            bright_moved
        );

        // Шаг 2: выделяем чат (400..780, 250..380) — только рамка, без белой заливки.
        drag(400, 250, 780, 380);
        let s2 = snap("picker_step2_chat.png");
        let mut non_bg = 0;
        for y in 254..376 {
            for x in 404..776 {
                let p = s2.get_pixel(x, y).0;
                if p[0] > 40 || p[1] > 40 || p[2] > 40 {
                    non_bg += 1;
                }
            }
        }
        let total = (776 - 404) * (376 - 254);
        assert!(non_bg * 10 < total, "внутри выделения чата заливка/мусор: {}/{} пикселей", non_bg, total);
        let edge_ok = (-3..=3).any(|dx| {
            let p = s2.get_pixel((400 + dx) as u32, 300).0;
            p[0] > 150 && p[1] > 120
        });
        assert!(edge_ok, "золотая рамка чата не найдена у x=400");
        assert!(bright_count(&s2) > 20, "на втором шаге нет подсказки");
        // На шаге 2 подсказка тоже остаётся при движении мыши без кнопки.
        std::thread::sleep(Duration::from_millis(900));
        unsafe {
            SendMessageW(hwnd, 0x0200, 0, lparam(300, 150));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s2m = snap("picker_step2_after_move.png");
        let bright_moved2 = bright_count(&s2m);
        assert!(
            bright_moved2 > 20,
            "подсказка шага 2 скрылась при движении мыши (светлых пикселей: {})",
            bright_moved2
        );

        // Шаг 3: начинаем выделять локацию (680..790, 5..25); mousedown скрывает подсказку.
        unsafe {
            SendMessageW(hwnd, 0x0201, 1, lparam(680, 5));
            SendMessageW(hwnd, 0x0200, 1, lparam(790, 25));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s2h = snap("picker_step2_hidden.png");
        let bright_hidden = bright_count(&s2h);
        assert_eq!(bright_hidden, 0, "плашка не скрылась при mousedown (пикселей текста: {})", bright_hidden);
        unsafe {
            SendMessageW(hwnd, 0x0202, 0, lparam(790, 25));
        }
        std::thread::sleep(Duration::from_millis(350));
        let _s3 = snap("picker_step3_location.png");

        // Enter на шаге опыта — пропустить и сохранить.
        unsafe {
            SendMessageW(hwnd, 0x0100, 0x0D, 0);
        }
    }

    let mut result: Option<Value> = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    while result.is_none() && Instant::now() < deadline {
        match out_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("result") && v.get("id").and_then(Value::as_i64) == Some(10) {
                        result = Some(v);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let result = result.expect("нет результата pick_regions");
    assert_eq!(result["ok"], true, "pick_regions: {:?}", result);
    let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.0.join("config.json")).unwrap()).unwrap();
    let chat = cfg["regions"]["chat"]["rect"].as_array().expect("chat rect");
    let location = cfg["regions"]["location"]["rect"].as_array().expect("location rect");
    eprintln!("live picker saved: chat={:?} location={:?} exp={}", chat, location, cfg["regions"]["exp"]);
    assert_eq!(chat.iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>(), vec![400, 250, 780, 380]);
    assert_eq!(location.iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>(), vec![680, 5, 790, 25]);
    assert!(
        cfg["regions"].get("exp").map_or(true, Value::is_null),
        "exp должен отсутствовать/быть null: {}",
        cfg["regions"]["exp"]
    );

    // Повторный pick_regions: закрываем крестиком «×» в правом верхнем углу —
    // выбор отменяется, config.json не меняется.
    cmd_tx
        .send("{\"t\":\"cmd\",\"v\":2,\"name\":\"pick_regions\",\"id\":11}\n".as_bytes().to_vec())
        .unwrap();
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
            fn SendMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let class = wide("LootTrackRegionPicker");
        let title = wide("LootTrack — выбор областей");
        let mut hwnd: *mut c_void = std::ptr::null_mut();
        let deadline = Instant::now() + Duration::from_secs(8);
        while hwnd.is_null() && Instant::now() < deadline {
            hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!hwnd.is_null(), "окно picker'а не появилось повторно");
        std::thread::sleep(Duration::from_millis(400));
        let mut game = loottrack_ui::engine::capture::GameWindow::new("LootTrackPickerE2E");
        assert!(game.find(true), "тестовое окно игры не найдено");
        let (ox, oy) = game.client_origin();
        let shots = std::env::var("LOOTTRACK_PICKER_SHOTS").map(PathBuf::from).unwrap_or_else(|_| dir.0.join("shots"));
        fs::create_dir_all(&shots).unwrap();
        let mut grabber = loottrack_ui::engine::capture::ScreenGrabber::new();
        let img = grabber.grab(ox, oy, 800, 400).expect("снимок picker'а");
        img.save(shots.join("picker_close_button.png")).expect("сохранить скриншот");
        let border = img.get_pixel(762, 23).0;
        assert!(
            border[0] > 180 && border[1] < 130 && border[2] < 130,
            "кнопка × не нарисована: {:?}",
            border
        );
        let lparam = |x: i32, y: i32| -> isize { ((y as isize) << 16) | ((x as isize) & 0xFFFF) };
        unsafe {
            SendMessageW(hwnd, 0x0201, 1, lparam(777, 23));
        }
    }
    let mut cancel_result: Option<Value> = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    while cancel_result.is_none() && Instant::now() < deadline {
        match out_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("result") && v.get("id").and_then(Value::as_i64) == Some(11) {
                        cancel_result = Some(v);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(cmd_tx);
    let _ = join.join();
    let _ = child.kill();
    let _ = child.wait();
    let cancel_result = cancel_result.expect("нет результата pick_regions (отмена крестиком)");
    eprintln!("live picker cancel by ×: {:?}", cancel_result);
    assert_eq!(cancel_result["ok"], false, "клик по × должен отменять выбор: {:?}", cancel_result);
    assert!(
        cancel_result["error"].as_str().unwrap_or("").contains("отменён"),
        "неожиданная ошибка отмены: {:?}",
        cancel_result
    );
    let cfg2: Value = serde_json::from_str(&fs::read_to_string(dir.0.join("config.json")).unwrap()).unwrap();
    assert_eq!(cfg2["regions"]["chat"]["rect"], cfg["regions"]["chat"]["rect"]);
    assert_eq!(cfg2["regions"]["location"]["rect"], cfg["regions"]["location"]["rect"]);
    assert!(cfg2["regions"].get("exp").map_or(true, Value::is_null));
}

#[test]
fn engine_reset_while_paused_keeps_timer_zero() {
    // Новая сессия на паузе: elapsed=0 и per_hour=0 до resume.
    let dir = TempDir::new("pause_reset");
    let tmp_str = dir.0.to_string_lossy().to_string();
    fs::create_dir_all(dir.0.join("sounds")).unwrap();
    let paths = Paths::new(&tmp_str, Some(&tmp_str));
    let mut engine = Engine::new(paths, Box::new(NullAudio::new(0.8)), None, Box::new(|_v: Value| {})).unwrap();
    engine.handle_command(loottrack_ui::engine::EngineCommand { name: "pause".to_string(), data: json!({}), id: None });
    std::thread::sleep(std::time::Duration::from_millis(60));
    engine.handle_command(loottrack_ui::engine::EngineCommand { name: "reset".to_string(), data: json!({}), id: None });
    std::thread::sleep(std::time::Duration::from_millis(60));
    let snap = engine.stats.snapshot();
    assert_eq!(snap.elapsed_seconds, 0);
    assert_eq!(snap.per_hour, 0);
    engine.handle_command(loottrack_ui::engine::EngineCommand { name: "resume".to_string(), data: json!({}), id: None });
    let _ = engine.stats.snapshot();
    let _ = &mut BTreeMap::<String, i64>::new();
}

#[test]
fn engine_settings_sync_monster_threshold() {
    let dir = TempDir::new("monster_threshold");
    let tmp_str = dir.0.to_string_lossy().to_string();
    fs::create_dir_all(dir.0.join("sounds")).unwrap();
    make_monsters_db(
        &dir.0.join("monsters.db"),
        &["Кабан".to_string(), "Луговая Жужа".to_string()],
    );
    let paths = Paths::new(&tmp_str, Some(&tmp_str));
    let mut engine = Engine::new(paths, Box::new(NullAudio::new(0.8)), None, Box::new(|_v: Value| {})).unwrap();
    assert_eq!(engine.exp_parser.monster_book().unwrap().threshold, 0.82);
    assert_eq!(engine.exp_parser.monster_book().unwrap().len(), 2);
    engine.handle_command(loottrack_ui::engine::EngineCommand {
        name: "set_settings".to_string(),
        data: json!({"values": {"engine": {"fuzzy_threshold": 0.95}}}),
        id: None,
    });
    assert_eq!(engine.exp_parser.monster_book().unwrap().threshold, 0.95);
    engine.handle_command(loottrack_ui::engine::EngineCommand {
        name: "reset_settings".to_string(),
        data: json!({}),
        id: None,
    });
    assert_eq!(engine.exp_parser.monster_book().unwrap().threshold, 0.82);
    assert_eq!(engine.exp_parser.monster_book().unwrap().len(), 2);
}
