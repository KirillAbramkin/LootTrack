<!-- LootTrack audit bundle: ЧАСТЬ 7 из 15. Не отвечай, пока не получишь все части и промт. -->


===== FILE: ui-rune/src/engine/mod.rs (2110 lines, 92454 bytes) =====
//! Движок LootTrack на Rust: цикл 4 Гц, протокол v2, команды, OCR, алерты.
//! Порт `loottrack/engine.py`, `headless.py`, `protocol.py`.

pub mod alerts;
pub mod audio;
pub mod capture;
pub mod commands;
pub mod exp;
pub mod ocr;
pub mod parser;
pub mod picker;
pub mod profiles;
pub mod sessions;
pub mod slots;
pub mod store;

use std::fs::{self, File, OpenOptions};
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Local;
use serde_json::{json, Map, Value};

use alerts::AlertBook;
use audio::{AudioSink, MciAudio};
use capture::{CaptureConfig, ChangeDetector, GameWindow, ScreenGrabber};
use commands::{is_mutation, CommandError};
use exp::ExpParser;
pub use ocr::OcrEngine;
use parser::{
    clean_character, same_character, ChatParser, Event, ItemEvent, LocationBook, SessionAccumulator,
    SessionStats, UNKNOWN_CHARACTER, UNKNOWN_LOCATION,
};
use profiles::{ProfileRegistry, BASE_PROFILE_ID};
use sessions::SessionStore;
use store::{open_database, CardBook, Database, MonsterBook, Paths, PriceBook, Settings, TypeBook};

// ---------------------------------------------------------------------------
// Логирование и трассировка
// ---------------------------------------------------------------------------

struct Logger {
    path: PathBuf,
    file: Mutex<Option<File>>,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

const LOG_MAX_BYTES: u64 = 2_000_000;
const LOG_BACKUPS: usize = 3;

pub fn setup_logging(paths: &Paths) {
    let path = paths.log_file();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = OpenOptions::new().create(true).append(true).open(&path).ok();
    let _ = LOGGER.set(Logger { path, file: Mutex::new(file) });
}

fn log_line(level: &str, target: &str, msg: &str) {
    let Some(logger) = LOGGER.get() else { return };
    let Ok(mut guard) = logger.file.lock() else { return };
    if let Some(f) = guard.as_ref() {
        if f.metadata().map(|m| m.len() >= LOG_MAX_BYTES).unwrap_or(false) {
            drop(guard);
            for i in (1..=LOG_BACKUPS).rev() {
                let from = if i == 1 {
                    logger.path.clone()
                } else {
                    PathBuf::from(format!("{}.{}", logger.path.display(), i - 1))
                };
                let to = PathBuf::from(format!("{}.{}", logger.path.display(), i));
                let _ = fs::rename(&from, &to);
            }
            let reopened = OpenOptions::new().create(true).append(true).open(&logger.path).ok();
            if let Ok(mut g) = logger.file.lock() {
                *g = reopened;
            }
            let Ok(mut g) = logger.file.lock() else { return };
            if let Some(f) = g.as_mut() {
                let line = format!("{} {:<7} {:<14} {}\n", Local::now().format("%H:%M:%S"), level, target, msg);
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
            return;
        }
    }
    if let Some(f) = guard.as_mut() {
        let line = format!("{} {:<7} {:<14} {}\n", Local::now().format("%H:%M:%S"), level, target, msg);
        let _ = f.write_all(line.as_bytes());
        let _ = f.flush();
    }
}

pub fn log_debug(target: &str, msg: &str) { log_line("DEBUG", target, msg); }
pub fn log_info(target: &str, msg: &str) { log_line("INFO", target, msg); }
pub fn log_warn(target: &str, msg: &str) { log_line("WARNING", target, msg); }
pub fn log_error(target: &str, msg: &str) { log_line("ERROR", target, msg); }

struct TraceState {
    file: Option<File>,
    frame: u64,
}

static TRACE: Mutex<TraceState> = Mutex::new(TraceState { file: None, frame: 0 });

pub fn trace_setup(enabled: bool, path: Option<&Path>) {
    if !enabled {
        return;
    }
    let Ok(mut state) = TRACE.lock() else { return };
    if state.file.is_some() {
        return;
    }
    if let Some(path) = path {
        state.file = File::create(path).ok();
    }
}

pub fn trace_enabled() -> bool {
    TRACE.lock().map(|s| s.file.is_some()).unwrap_or(false)
}

pub fn trace_write(message: &str) {
    let Ok(mut state) = TRACE.lock() else { return };
    let Some(file) = state.file.as_mut() else { return };
    let line = format!("{} {}\n", Local::now().format("%H:%M:%S%.3f"), message);
    let _ = file.write_all(line.as_bytes());
    let _ = file.flush();
}

pub fn trace_next_frame() -> u64 {
    match TRACE.lock() {
        Ok(mut state) => {
            state.frame += 1;
            state.frame
        }
        Err(_) => 0,
    }
}

pub fn trace_frame_num() -> u64 {
    TRACE.lock().map(|s| s.frame).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Протокол v2: сообщения и разбор команд
// ---------------------------------------------------------------------------

pub const PROTOCOL_VERSION: i64 = 2;

pub const DATA_COMMANDS: [&str; 37] = [
    "reset", "save", "set_settings", "reset_settings", "get_settings", "get_prices",
    "get_price_suggestions", "set_price", "delete_price", "get_aliases", "clear_aliases",
    "set_alias", "bind_price", "remove_unknown", "clear_unknown", "get_unknowns",
    "get_sessions", "get_session", "delete_session", "clear_history", "export_backup",
    "export_session", "get_analytics", "get_analytics_full", "export_analytics",
    "get_regions", "reload_regions", "check_regions", "preview_sound", "pick_regions",
    "pause", "resume",
    "get_profiles", "create_profile", "rename_profile", "delete_profile", "switch_profile",
];

fn legacy_arg_count(name: &str) -> Option<usize> {
    match name {
        "reset" | "save" | "pause" | "resume" | "clear_unknown" => Some(0),
        "remove_unknown" => Some(1),
        "bind_price" => Some(3),
        _ => None,
    }
}

fn legacy_data(name: &str, args: &[Value]) -> Value {
    if args.is_empty() {
        return json!({});
    }
    match name {
        "remove_unknown" if args.len() == 1 => json!({"name": args[0]}),
        "bind_price" if args.len() == 3 => json!({"raw": args[0], "canonical": args[1], "price": args[2]}),
        _ => json!({"args": args}),
    }
}

#[derive(Debug, Clone)]
pub struct EngineCommand {
    pub name: String,
    pub data: Value,
    pub id: Option<i64>,
}

fn id_of(raw: &Value) -> Option<i64> {
    match raw.get("id") {
        Some(Value::Number(n)) => n.as_i64(),
        _ => None,
    }
}

/// Разбор строки команды (v2 `data` или v1 `args`).
/// Возвращает Err((id, текст ошибки)) для битой команды с id.
pub fn parse_command_line(line: &str) -> Result<Option<EngineCommand>, (Option<i64>, String)> {
    let line = line.trim_start_matches('\u{feff}').trim();
    if line.is_empty() {
        return Ok(None);
    }
    let raw: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let Some(obj) = raw.as_object() else { return Ok(None) };
    if obj.get("t").and_then(Value::as_str) != Some("cmd") {
        return Ok(None);
    }
    let id = id_of(&raw);
    let invalid = |name_value: Option<&Value>| -> Result<Option<EngineCommand>, (Option<i64>, String)> {
        let shown = match name_value {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => "None".to_string(),
        };
        if id.is_some() {
            Err((id, format!("неверная команда: {}", shown)))
        } else {
            Ok(None)
        }
    };
    let Some(Value::String(name)) = obj.get("name") else {
        return invalid(obj.get("name"));
    };
    let data = obj.get("data");
    if let Some(Value::Object(map)) = data {
        if !DATA_COMMANDS.contains(&name.as_str()) {
            return invalid(obj.get("name"));
        }
        return Ok(Some(EngineCommand { name: name.clone(), data: Value::Object(map.clone()), id }));
    }
    if let Some(Value::Array(args)) = obj.get("args") {
        let Some(expected) = legacy_arg_count(name) else {
            return invalid(obj.get("name"));
        };
        if args.len() != expected {
            return invalid(obj.get("name"));
        }
        return Ok(Some(EngineCommand { name: name.clone(), data: legacy_data(name, args), id }));
    }
    if DATA_COMMANDS.contains(&name.as_str()) {
        return Ok(Some(EngineCommand { name: name.clone(), data: json!({}), id }));
    }
    invalid(obj.get("name"))
}

fn stats_message(
    snapshot: &parser::StatsSnapshot,
    window_found: bool,
    paused: bool,
    last_event: &str,
    ocr: Option<Value>,
    item_values: &std::collections::BTreeMap<String, i64>,
    exp_enabled: bool,
    exp_hud: bool,
) -> Value {
    let mut obj = match snapshot.to_dict() {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    obj.insert("t".to_string(), json!("stats"));
    obj.insert("v".to_string(), json!(PROTOCOL_VERSION));
    obj.insert("window_found".to_string(), json!(window_found));
    obj.insert("paused".to_string(), json!(paused));
    obj.insert("last_event".to_string(), json!(last_event));
    obj.insert("item_values".to_string(), json!(item_values));
    obj.insert("exp_enabled".to_string(), json!(exp_enabled));
    obj.insert("exp_hud".to_string(), json!(exp_hud));
    if let Some(ocr) = ocr {
        obj.insert("ocr".to_string(), ocr);
    }
    Value::Object(obj)
}

fn drop_message(name: &str, total: i64, threshold: i64, animation: &str, category: &str) -> Value {
    json!({
        "t": "drop", "v": PROTOCOL_VERSION, "name": name, "total": total,
        "threshold": threshold, "animation": animation, "category": category,
    })
}

fn notice_message(text: &str, level: &str) -> Value {
    json!({"t": "notice", "v": PROTOCOL_VERSION, "text": text, "level": level})
}

fn session_saved_message(filename: &str) -> Value {
    json!({"t": "session_saved", "v": PROTOCOL_VERSION, "file": filename})
}

fn window_message(found: bool, title: &str) -> Value {
    json!({"t": "window", "v": PROTOCOL_VERSION, "found": found, "title": title})
}

fn result_message(id: i64, ok: bool, data: Option<Value>, error: &str) -> Value {
    let mut obj = Map::new();
    obj.insert("t".to_string(), json!("result"));
    obj.insert("v".to_string(), json!(PROTOCOL_VERSION));
    obj.insert("id".to_string(), json!(id));
    obj.insert("ok".to_string(), json!(ok));
    if ok {
        if let Some(data) = data {
            obj.insert("data".to_string(), data);
        }
    } else {
        let text = if error.is_empty() { "неизвестная ошибка" } else { error };
        obj.insert("error".to_string(), json!(text));
    }
    Value::Object(obj)
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

pub struct Engine {
    pub paths: Paths,
    pub settings: Settings,
    pub capture: CaptureConfig,
    /// Профили серверов (реестр `profiles.json`); активный — `profiles.active`.
    pub profiles: ProfileRegistry,
    pub db: Option<Arc<Mutex<Database>>>,
    pub book: PriceBook,
    /// Текущий сегмент (локация/персонаж), который сохраняется в историю.
    pub stats: SessionStats,
    /// Накопленные прошлые сегменты логической сессии для HUD (не сбрасывается
    /// при смене локации/персонажа — только reset или выход).
    pub session: SessionAccumulator,
    pub store: SessionStore,
    pub alerts: AlertBook,
    pub audio: Box<dyn AudioSink>,
    pub ocr: Option<OcrEngine>,
    pub parser: ChatParser,
    pub exp_parser: ExpParser,
    pub locations: LocationBook,
    pub grabber: ScreenGrabber,
    pub window: GameWindow,
    pub chat_detector: ChangeDetector,
    pub loc_detector: ChangeDetector,
    pub exp_detector: ChangeDetector,
    pub char_detector: ChangeDetector,
    pub paused_flag: bool,
    pub town_paused: bool,
    pub window_found: bool,
    pub last_ocr: Option<Instant>,
    pub last_loc_scan: Option<Instant>,
    pub last_exp_ocr: Option<Instant>,
    pub exp_primed: bool,
    pub last_char_scan: Option<Instant>,
    /// Кандидат на смену ника (нужно два одинаковых чтения OCR подряд).
    pub pending_character: Option<String>,
    pub silent_streak: usize,
    pub last_save: Instant,
    pub warned_no_region: bool,
    pub warned_grab: bool,
    pub reload_pending: bool,
    pub skip_reason: String,
    pub skip_count: usize,
    pub skip_at: Option<Instant>,
    pub skip_detail: String,
    pub last_emit: Instant,
    pub emit: Box<dyn FnMut(Value) + Send>,
}

fn open_base_database(paths: &Paths) -> Option<Arc<Mutex<Database>>> {
    open_database(
        &paths.db_file(),
        Some(&paths.prices_file()),
        Some(&paths.aliases_file()),
        Some(&paths.sessions_dir()),
        Some(&paths.db_marker()),
    )
}

/// Открывает БД активного профиля; если база нового профиля не открылась —
/// возвращается к базовому профилю (данные не теряются).
fn open_active_profile_database(paths: &Paths, registry: &mut ProfileRegistry) -> Option<Arc<Mutex<Database>>> {
    let id = registry.active.clone();
    let db = if id == BASE_PROFILE_ID {
        open_base_database(paths)
    } else {
        open_database(&registry.db_path(&id), None, None, None, None)
    };
    if db.is_some() || id == BASE_PROFILE_ID {
        return db;
    }
    log_warn(
        "data.profiles",
        &format!("Не удалось открыть базу профиля {} — переключаюсь на базовый", id),
    );
    registry.active = BASE_PROFILE_ID.to_string();
    let _ = registry.save();
    open_base_database(paths)
}

/// Обработка одного чтения OCR ника: `(новый pending, ник к применению)`.
/// Мусор сбрасывает pending; совпадение с текущим ником — ничего; второй
/// одинаковый кандидат подряд подтверждает установку/смену ника.
fn character_ocr_step(
    current: &str,
    pending: Option<&str>,
    raw: &str,
) -> (Option<String>, Option<String>) {
    let Some(nick) = clean_character(raw) else {
        return (None, None);
    };
    if current != UNKNOWN_CHARACTER && same_character(current, &nick) {
        return (None, None);
    }
    match pending {
        Some(p) if same_character(p, &nick) => (None, Some(nick)),
        _ => (Some(nick), None),
    }
}

impl Engine {
    fn profile_entry_json(&self, profile: &profiles::Profile) -> Value {
        json!({
            "id": profile.id,
            "name": profile.name,
            "active": profile.id == self.profiles.active,
            "base": profile.is_base(),
        })
    }

    /// Список профилей для UI: активный, имена, флаги base/active.
    pub fn profiles_json(&self) -> Value {
        let list: Vec<Value> = self.profiles.profiles.iter().map(|p| self.profile_entry_json(p)).collect();
        let active = self.profiles.active_profile();
        json!({
            "active": active.id,
            "active_name": active.name,
            "profiles": list,
        })
    }

    /// Переоткрывает цены/синонимы, сессии и неизвестные для профиля `id`.
    fn activate_profile_storage(&mut self, id: &str) -> Result<(), String> {
        let db = if id == BASE_PROFILE_ID {
            open_base_database(&self.paths)
        } else {
            open_database(&self.profiles.db_path(id), None, None, None, None)
        };
        let Some(db) = db else {
            return Err(format!("не удалось открыть базу профиля «{}»", id));
        };
        let name = self.profiles.profile(id).map(|p| p.name.clone()).unwrap_or_default();
        let mut store = SessionStore::new(self.profiles.sessions_dir(id), Some(db.clone()));
        store.set_profile(id, &name);
        self.db = Some(db.clone());
        self.book.db = Some(db);
        self.book.load();
        self.book.clear_cache();
        self.store = store;
        let known = self.store.known_locations();
        self.locations.set_known(known);
        Ok(())
    }

    /// Создаёт профиль: реестр + новая БД с копией цен и синонимов базового профиля.
    fn create_profile_cmd(&mut self, name: &str) -> Result<Value, String> {
        let profile = self.profiles.create(name)?;
        let db_path = self.profiles.db_path(&profile.id);
        let sessions_dir = self.profiles.sessions_dir(&profile.id);
        if let Some(parent) = db_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::create_dir_all(&sessions_dir);
        let result = (|| -> Result<(usize, usize), String> {
            let mut db = Database::open(&db_path).map_err(|e| format!("не удалось создать базу профиля: {}", e))?;
            db.copy_prices_aliases_from(&self.profiles.db_path(BASE_PROFILE_ID))
        })();
        match result {
            Ok((prices, aliases)) => {
                log_info(
                    "data.profiles",
                    &format!(
                        "Создан профиль «{}» ({}): цен {}, синонимов {}",
                        profile.name, profile.id, prices, aliases
                    ),
                );
                let mut out = self.profiles_json();
                if let Some(obj) = out.as_object_mut() {
                    obj.insert("id".to_string(), json!(profile.id));
                    obj.insert("name".to_string(), json!(profile.name));
                    obj.insert("copied_prices".to_string(), json!(prices));
                    obj.insert("copied_aliases".to_string(), json!(aliases));
                }
                Ok(out)
            }
            Err(err) => {
                // Откат: убираем профиль из реестра и его папку.
                let _ = self.profiles.remove(&profile.id);
                Err(err)
            }
        }
    }

    fn rename_profile_cmd(&mut self, id: &str, name: &str) -> Result<Value, String> {
        let profile = self.profiles.rename(id, name)?;
        if id == self.profiles.active {
            self.store.set_profile(&profile.id, &profile.name);
        }
        log_info("data.profiles", &format!("Профиль {} переименован в «{}»", profile.id, profile.name));
        let mut out = self.profiles_json();
        if let Some(obj) = out.as_object_mut() {
            obj.insert("id".to_string(), json!(profile.id));
            obj.insert("name".to_string(), json!(profile.name));
        }
        Ok(out)
    }

    fn delete_profile_cmd(&mut self, id: &str) -> Result<Value, String> {
        let profile = self.profiles.remove(id)?;
        log_info("data.profiles", &format!("Профиль «{}» ({}) удалён", profile.name, profile.id));
        let mut out = self.profiles_json();
        if let Some(obj) = out.as_object_mut() {
            obj.insert("deleted".to_string(), json!(profile.id));
        }
        Ok(out)
    }

    /// Переключение профиля: автосохранение текущей сессии под старым профилем,
    /// затем новая сессия под новым (данные и парсер чата не сбрасываются).
    fn switch_profile_cmd(&mut self, id: &str) -> Result<Value, String> {
        let Some(target) = self.profiles.profile(id).cloned() else {
            return Err(format!("профиль «{}» не найден", id));
        };
        if id == self.profiles.active {
            let mut out = self.profiles_json();
            if let Some(obj) = out.as_object_mut() {
                obj.insert("switched".to_string(), json!(false));
                obj.insert("saved".to_string(), json!(false));
                obj.insert("name".to_string(), json!(target.name));
            }
            return Ok(out);
        }
        // Имя профиля в HUD не показываем (решение пользователя): никаких notice
        // с именем профиля; статус — только в ответе команды для панели.
        let prev_location = self.stats.location.clone();
        let saved = self.try_save()?;
        self.activate_profile_storage(id)?;
        self.profiles.set_active(id)?;
        self.stats.reset();
        // Другой профиль — другой сервер: логическая сессия HUD начинается заново.
        self.session.reset();
        // Локация не сбрасывается: дропы нового профиля до следующего скана
        // локации не должны попадать в «Неизвестно».
        if prev_location != UNKNOWN_LOCATION {
            self.stats.set_location(&prev_location);
        }
        self.last_loc_scan = None;
        // Персонаж на другом сервере (профиле) может быть другим: ждём OCR ника заново.
        self.char_detector.reset();
        self.last_char_scan = None;
        self.pending_character = None;
        self.last_save = Instant::now();
        log_info(
            "data.profiles",
            &format!(
                "Профиль переключён на «{}» ({}); сессия сохранена под старым профилем: {}",
                target.name, target.id, saved
            ),
        );
        let mut out = self.profiles_json();
        if let Some(obj) = out.as_object_mut() {
            obj.insert("switched".to_string(), json!(true));
            obj.insert("saved".to_string(), json!(saved));
            obj.insert("name".to_string(), json!(target.name));
        }
        Ok(out)
    }

    pub fn new(
        paths: Paths,
        audio: Box<dyn AudioSink>,
        ocr: Option<OcrEngine>,
        emit: Box<dyn FnMut(Value) + Send>,
    ) -> Result<Self, String> {
        paths.ensure_dirs();
        let mut settings = Settings::load(paths.settings_file());
        settings.ensure_file();
        let capture = CaptureConfig::load(paths.config_file());
        let mut profiles = ProfileRegistry::load(&paths.data_dir);
        profiles.ensure_file();
        let db = open_active_profile_database(&paths, &mut profiles);
        let active_id = profiles.active.clone();
        let cards_db = paths.cards_db();
        let cards = CardBook::load(&cards_db);
        let types = TypeBook::load(&cards_db);
        let mut book = PriceBook::new(
            paths.prices_file(),
            paths.aliases_file(),
            settings.get_f64("engine.fuzzy_threshold", 0.82),
            db.clone(),
            Some(cards),
            settings.get_i64("cards.sign_price", 50000),
        );
        let _ = &mut book;
        book.set_max_distance(settings.get_i64("engine.fuzzy_max_distance", 2));
        let mut store = SessionStore::new(profiles.sessions_dir(&active_id), db.clone());
        if let Some(profile) = profiles.profile(&active_id) {
            store.set_profile(&profile.id, &profile.name);
        }
        let stats = SessionStats::new(Some(types));
        let alerts = AlertBook::from_settings(&settings, paths.sounds_dir());
        let volume = settings.get_f64("alerts.volume", 0.8);
        audio.set_volume(volume);
        let parser = ChatParser::new();
        let monsters = MonsterBook::load(
            paths.monsters_db(),
            settings.get_f64("engine.fuzzy_threshold", 0.82),
        );
        let exp_parser = ExpParser::new().with_monsters(monsters);
        let mut locations = LocationBook::new(store.known_locations());
        locations.load_reference(&paths.locations_db());
        let window = GameWindow::new(&capture.window_title());
        let grabber = ScreenGrabber::new();
        let _ = &mut store;
        Ok(Self {
            paths,
            settings,
            capture,
            profiles,
            db,
            book,
            stats,
            session: SessionAccumulator::default(),
            store,
            alerts,
            audio,
            ocr,
            parser,
            exp_parser,
            locations,
            grabber,
            window,
            chat_detector: ChangeDetector::new(),
            loc_detector: ChangeDetector::new(),
            exp_detector: ChangeDetector::new(),
            char_detector: ChangeDetector::new(),
            paused_flag: false,
            town_paused: false,
            window_found: false,
            last_ocr: None,
            last_loc_scan: None,
            last_exp_ocr: None,
            exp_primed: false,
            last_char_scan: None,
            pending_character: None,
            silent_streak: 0,
            last_save: Instant::now(),
            warned_no_region: false,
            warned_grab: false,
            reload_pending: false,
            skip_reason: String::new(),
            skip_count: 0,
            skip_at: None,
            skip_detail: String::new(),
            last_emit: Instant::now(),
            emit,
        })
    }

    pub fn emit_json(&mut self, value: Value) {
        (self.emit)(value);
    }

    pub fn paused(&self) -> bool {
        self.paused_flag || self.town_paused
    }

    pub fn push_stats(&mut self) {
        let snapshot = self.session.combined_snapshot(&mut self.stats);
        let last_event = self.stats.last_event().to_string();
        let item_values = self.session.combined_item_values(&mut self.stats);
        let paused = self.town_paused || self.paused_flag;
        let ocr = self.ocr.as_ref().map(|o| o.metrics());
        let exp_enabled = self.settings.get_bool("engine.exp_enabled", true);
        // Строки опыта на HUD: только когда учёт включён и показ не скрыт
        // («Скрыть из худа»: exp_enabled=true, exp_hud=false).
        let exp_hud = exp_enabled && self.settings.get_bool("engine.exp_hud", true);
        let msg = stats_message(
            &snapshot,
            self.window_found,
            paused,
            &last_event,
            ocr,
            &item_values,
            exp_enabled,
            exp_hud,
        );
        self.emit_json(msg);
        self.last_emit = Instant::now();
    }

    pub fn notify(&mut self, text: &str, level: &str) {
        let msg = notice_message(text, level);
        self.emit_json(msg);
    }

    pub fn reload_capture_now(&mut self) {
        log_info("engine", "Перечитываю области захвата");
        let title = self.capture.window_title();
        self.window.refresh_title(&title);
        self.chat_detector.reset();
        self.loc_detector.reset();
        self.exp_detector.reset();
        self.char_detector.reset();
        self.last_ocr = None;
        self.last_loc_scan = None;
        self.last_exp_ocr = None;
        self.exp_primed = false;
        self.last_char_scan = None;
        self.pending_character = None;
        self.silent_streak = 0;
        self.warned_no_region = false;
    }

    fn trace_skip(&mut self, reason: &str, detail: &str) {
        if !trace_enabled() {
            return;
        }
        self.skip_detail = detail.to_string();
        let now = Instant::now();
        let stale = self.skip_at.map(|t| now.duration_since(t).as_secs_f64() >= 2.0).unwrap_or(true);
        if reason != self.skip_reason || stale {
            self.flush_skip_trace();
            self.skip_reason = reason.to_string();
            self.skip_at = Some(now);
        }
        self.skip_count += 1;
    }

    fn flush_skip_trace(&mut self) {
        if trace_enabled() && self.skip_count > 0 {
            let mut text = format!("нет OCR x{} подряд: {}", self.skip_count, self.skip_reason);
            if !self.skip_detail.is_empty() {
                text.push_str(&format!(" ({})", self.skip_detail));
            }
            trace_write(&text);
        }
        self.skip_count = 0;
        self.skip_reason.clear();
        self.skip_detail.clear();
    }

    fn report_window(&mut self, found: bool) {
        if found == self.window_found {
            return;
        }
        self.window_found = found;
        let msg = if found {
            window_message(true, &self.window.get_title(None))
        } else {
            window_message(false, "")
        };
        self.emit_json(msg);
    }

    fn process_chat(&mut self, image: &image::RgbImage, prime: bool) {
        let lines = match self.ocr.as_mut() {
            Some(ocr) => ocr.read_chat_lines_with_slots(image),
            None => return,
        };
        if prime {
            let texts: Vec<String> = lines.into_iter().map(|(line, _, _)| line).collect();
            let count = self.parser.prime(&texts, &mut self.book);
            let _ = count;
            return;
        }
        let events = self.parser.parse_frame_slots(&lines, &self.stats.location, &mut self.book);
        if events.is_empty() {
            return;
        }
        for event in &events {
            self.stats.apply(event);
            if let Event::Item(item) = event {
                self.fire_alert(item.clone());
            }
        }
        if let Some(ocr) = self.ocr.as_mut() {
            ocr.note_drops(events.len());
        }
        self.push_stats();
    }

    fn fire_alert(&mut self, event: ItemEvent) {
        if !event.resolved() || event.total <= 0 {
            return;
        }
        let Some(tier) = self.alerts.check(event.total) else { return };
        if tier.has_sound() {
            if let Some(path) = self.alerts.sound_path(&tier.sound) {
                self.audio.play(Some(&path));
            }
        }
        let category = self
            .stats
            .item_category(&event.name)
            .unwrap_or_else(|| "Трофей".to_string());
        let msg = drop_message(&event.name, event.total, tier.threshold, &tier.animation, &category);
        self.emit_json(msg);
    }

    /// Минимальное активное время в локации, прежде чем сменить её с сохранением
    /// отдельной сессии (защита от кратковременных ошибок OCR локации).
    const LOCATION_SPLIT_MIN_SECONDS: i64 = 10;

    /// Применяет валидную локацию из OCR и при необходимости разделяет сессию
    /// как при смене локации.
    fn apply_location(
        &mut self,
        canonical: String,
        allow_split: bool,
    ) -> Result<(bool, bool), String> {
        let prev = self.stats.location.clone();
        let excluded = self.settings.excluded_locations();
        let split = allow_split
            && prev != UNKNOWN_LOCATION
            && self.locations.canonical(&prev).is_some()
            && Self::should_split_location(&prev, &canonical, self.stats.elapsed(), &excluded);
        let mut saved = false;
        if split {
            let character = self.stats.character.clone();
            saved = match self.try_save() {
                Ok(saved) => saved,
                Err(err) => return Err(format!("Не удалось сохранить сессию: {err}")),
            };
            // Сегмент сохранён в историю; логическая сессия HUD продолжается.
            self.session.absorb(&mut self.stats);
            self.store.rotate();
            self.stats.reset();
            if character != UNKNOWN_CHARACTER {
                self.stats.set_character(&character);
            }
            self.last_save = Instant::now();
        }
        if prev == UNKNOWN_LOCATION || split {
            self.stats.confirm_location(&canonical);
        } else if prev != canonical {
            self.stats.set_location(&canonical);
        }
        if split {
            let text = if saved {
                "Локация завершена — сессия сохранена"
            } else {
                "Новая локация — начата сессия"
            };
            self.notify(text, "ok");
        }
        // Мирные локации — пауза; выход из мирной — продолжить.
        let now_excluded = excluded.contains(&store::excluded_key(&canonical));
        if now_excluded {
            if !self.town_paused {
                self.town_paused = true;
                if !self.paused_flag {
                    self.stats.pause();
                }
                self.notify(&format!("пауза: {}", canonical), "info");
            }
        } else if self.town_paused {
            self.town_paused = false;
            if !self.paused_flag {
                self.stats.resume();
            }
            self.notify("фарм продолжен", "ok");
        }
        self.push_stats();
        Ok((saved, split))
    }

    /// Нужно ли завершить текущую сессию отдельной записью при смене локации.
    /// Мирные локации и «Неизвестно» не считаются локациями фарма.
    pub(crate) fn should_split_location(
        prev: &str,
        next: &str,
        active_seconds: i64,
        excluded: &std::collections::HashSet<String>,
    ) -> bool {
        let prev = prev.trim();
        let next = next.trim();
        if prev.is_empty() || next.is_empty() || prev == next || prev == UNKNOWN_LOCATION {
            return false;
        }
        if excluded.contains(&store::excluded_key(prev)) {
            return false;
        }
        active_seconds >= Self::LOCATION_SPLIT_MIN_SECONDS
    }

    fn scan_location(&mut self, client_size: (i32, i32), origin: (i32, i32), now: Instant) {
        let (key, fallback) = if self.town_paused {
            ("engine.location_scan_fast", 3.0)
        } else {
            ("engine.location_scan_seconds", 15.0)
        };
        let interval = self.settings.get_f64(key, fallback);
        if let Some(last) = self.last_loc_scan {
            if now.duration_since(last).as_secs_f64() < interval {
                return;
            }
        }
        self.last_loc_scan = Some(now);
        let Some(region) = self.capture.resolve("location", client_size) else { return };
        let Some(image) = self
            .grabber
            .grab_region(self.window.hwnd(), &region, origin)
        else {
            return;
        };
        if !self.loc_detector.changed(&image) {
            return;
        }
        let text = match self.ocr.as_mut().and_then(|o| o.read_line(&image)) {
            Some(t) => t,
            None => return,
        };
        let Some(name) = self.locations.accept(&text) else {
            // Нераспознанный/мусорный текст локации просто игнорируем: текущая
            // локация остаётся, фарм и сохранение не останавливаются.
            if self.locations.rejected % 10 == 1 {
                log_debug("engine", &format!("Отброшено название локации: {:?}", text));
            }
            return;
        };
        // Валидное название из справочника (или fallback без справочника):
        // обычная смена локации.
        if let Err(err) = self.apply_location(name, true) {
            log_warn(
                "engine",
                &format!("Разделение локации отменено, сессия не сброшена: {err}"),
            );
            self.notify("Не удалось сохранить сессию — данные не сброшены", "warn");
        }
    }

    /// Минимальное активное время сессии, прежде чем сменить персонажа с
    /// сохранением отдельной сессии (защита от кратковременных ошибок OCR ника).
    const CHARACTER_SPLIT_MIN_SECONDS: i64 = 10;

    /// Подтверждённый OCR ник: первый ник устанавливается без разделения,
    /// смена персонажа при активной сессии ≥ 10 с сохраняет текущую сессию
    /// и начинает новую (как смена локации). Локация того же окна игры в новой
    /// сессии сохраняется, чтобы дропы не уходили в «Неизвестно».
    fn apply_character(&mut self, nick: &str, allow_split: bool) -> Result<(bool, bool), String> {
        let Some(nick) = clean_character(nick) else {
            return Ok((false, false));
        };
        let prev = self.stats.character.clone();
        if prev == nick || (prev != UNKNOWN_CHARACTER && same_character(&prev, &nick)) {
            return Ok((false, false));
        }
        if prev == UNKNOWN_CHARACTER {
            self.stats.set_character(&nick);
            self.push_stats();
            return Ok((false, false));
        }
        let split = allow_split && self.stats.elapsed() >= Self::CHARACTER_SPLIT_MIN_SECONDS;
        let mut saved = false;
        if split {
            let prev_location = self.stats.location.clone();
            saved = match self.try_save() {
                Ok(saved) => saved,
                Err(err) => return Err(format!("Не удалось сохранить сессию: {err}")),
            };
            // Сегмент сохранён; логическая сессия HUD продолжается (сессия
            // закрывается только сбросом или выходом из LootTrack).
            self.session.absorb(&mut self.stats);
            self.store.rotate();
            self.stats.reset();
            if prev_location != UNKNOWN_LOCATION {
                self.stats.set_location(&prev_location);
            }
            self.stats.set_character(&nick);
            self.loc_detector.reset();
            self.last_loc_scan = None;
            self.last_save = Instant::now();
            let text = if saved {
                "Персонаж сменён — сессия сохранена"
            } else {
                "Новый персонаж — начата сессия"
            };
            self.notify(text, "ok");
        } else {
            self.stats.set_character(&nick);
        }
        self.push_stats();
        Ok((saved, split))
    }

    /// Сбрасывает статистику сессии, сохраняя ник персонажа (свойство текущего
    /// окна игры, как при `reset` из HUD/router).
    pub(crate) fn reset_stats_keep_character(&mut self) {
        let character = self.stats.character.clone();
        self.stats.reset();
        self.session.reset();
        if character != UNKNOWN_CHARACTER {
            self.stats.set_character(&character);
        }
        self.pending_character = None;
    }

    /// OCR области «Ник персонажа»: невалидный текст игнорируется, новый ник
    /// принимается после двух одинаковых чтений подряд (защита от шума OCR).
    fn scan_character(&mut self, client_size: (i32, i32), origin: (i32, i32), now: Instant) {
        let Some(region) = self.capture.resolve("character", client_size) else {
            self.pending_character = None;
            return;
        };
        let configured = self.settings.get_f64("engine.character_scan_seconds", 15.0);
        let interval = if self.stats.character == UNKNOWN_CHARACTER || self.pending_character.is_some() {
            configured.min(2.0)
        } else {
            configured
        };
        if let Some(last) = self.last_char_scan {
            if now.duration_since(last).as_secs_f64() < interval {
                return;
            }
        }
        self.last_char_scan = Some(now);
        let Some(image) = self.grabber.grab_region(self.window.hwnd(), &region, origin) else {
            return;
        };
        let changed = self.char_detector.changed(&image);
        if !changed && self.pending_character.is_none() {
            return;
        }
        let list = self.settings.get("engine.character_nicknames");
        let nicknames = parser::character_nicknames_from_value(list.as_ref());
        let text = match self
            .ocr
            .as_mut()
            .and_then(|o| o.read_character(&image, &nicknames))
        {
            Some(t) => t,
            None => {
                if self.stats.character == UNKNOWN_CHARACTER {
                    log_debug("engine", "Отброшен OCR ника: пусто/не распознан");
                }
                return;
            }
        };
        let (next_pending, confirmed) =
            character_ocr_step(&self.stats.character, self.pending_character.as_deref(), &text);
        self.pending_character = next_pending;
        if let Some(nick) = confirmed {
            if let Err(err) = self.apply_character(&nick, true) {
                log_warn(
                    "engine",
                    &format!("Смена персонажа отменена, сессия не сброшена: {err}"),
                );
                self.notify("Не удалось сохранить сессию — данные не сброшены", "warn");
            }
        }
    }

    fn try_save(&mut self) -> Result<bool, String> {
        let snapshot = self.stats.snapshot();
        let events = self.stats.event_log.clone();
        let Some(path) = self.store.save_nonempty(&snapshot, &events)? else {
            // Пустую сессию не сохраняем: ни файла, ни записи в истории.
            return Ok(false);
        };
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        log_info("engine", &format!("Сессия сохранена: {}", name));
        let msg = session_saved_message(&name);
        self.emit_json(msg);
        Ok(true)
    }

    fn save(&mut self) -> bool {
        match self.try_save() {
            Ok(saved) => saved,
            Err(err) => {
                log_warn("engine", &format!("Не удалось сохранить сессию: {}", err));
                false
            }
        }
    }

    fn autosave(&mut self) {
        let interval = self.settings.get_f64("engine.autosave_seconds", 300.0);
        if self.last_save.elapsed().as_secs_f64() < interval {
            return;
        }
        self.last_save = Instant::now();
        self.save();
    }

    /// Один цикл опроса; возвращает (primed, дополнительная задержка).
    fn cycle(&mut self, primed: bool) -> (bool, Option<Duration>) {
        if self.reload_pending {
            self.reload_pending = false;
            self.reload_capture_now();
        }
        if !self.window.find(false) {
            self.report_window(false);
            return (primed, Some(Duration::from_secs(1)));
        }
        self.report_window(true);
        if self.window.is_minimized() {
            // Не разворачиваем игру и не читаем экран, пока она свёрнута:
            // иначе OCR может прочитать чужое окно/панель задач вместо игры.
            return (primed, Some(Duration::from_secs(1)));
        }
        let client_size = self.window.client_size();
        let origin = self.window.client_origin();
        if client_size.0 <= 0 || client_size.1 <= 0 {
            if !self.warned_grab {
                self.warned_grab = true;
                log_warn(
                    "engine",
                    &format!("Нулевой размер клиента игры: {:?}, origin {:?}", client_size, origin),
                );
            }
            return (primed, Some(Duration::from_secs(1)));
        }
        if self.town_paused {
            let now = Instant::now();
            self.scan_location(client_size, origin, now);
            self.scan_character(client_size, origin, now);
            self.autosave();
            return (primed, None);
        }
        let Some(chat_region) = self.capture.resolve("chat", client_size) else {
            if !self.warned_no_region {
                self.warned_no_region = true;
                self.notify("Область чата не задана. Меню → Настройки → Выбрать область.", "warn");
            }
            return (primed, Some(Duration::from_secs(2)));
        };
        let Some(image) = self
            .grabber
            .grab_region(self.window.hwnd(), &chat_region, origin)
        else {
            if self.grabber.occluded {
                return (primed, Some(Duration::from_millis(250)));
            }
            if self.grabber.failed {
                return (primed, Some(Duration::from_secs(1)));
            }
            if !self.warned_grab {
                self.warned_grab = true;
                log_warn(
                    "engine",
                    &format!(
                        "Захват чата вернул пустой кадр: область {:?}, клиент {:?}, origin {:?}",
                        chat_region.as_list(), client_size, origin
                    ),
                );
            }
            return (primed, None);
        };
        let now = Instant::now();
        let mut primed = primed;
        if !primed {
            self.last_ocr = Some(now);
            self.process_chat(&image, true);
            log_info("engine", "Чат синхронизирован, слежу за новыми строками");
            primed = true;
        } else {
            let elapsed = self
                .last_ocr
                .map(|t| now.duration_since(t).as_secs_f64())
                .unwrap_or(f64::MAX);
            let force_seconds = self.settings.get_f64("engine.force_ocr_seconds", 6.0);
            let gap = self.settings.get_f64("engine.ocr_min_gap", 1.0);
            let force_time = elapsed >= force_seconds;
            let settled = elapsed >= gap;
            let changed = if settled { self.chat_detector.changed(&image) } else { false };
            let silence_limit = self.settings.get_i64("engine.force_silence", 4);
            let mut force = force_time;
            let mut suppressed = false;
            if force && silence_limit > 0 && (self.silent_streak as i64) >= silence_limit {
                force = false;
                suppressed = true;
                self.trace_skip(
                    "force-OCR выключен: картинка стабильна",
                    &format!("{} циклов без изменений", self.silent_streak),
                );
            }
            if force || (settled && changed) {
                self.flush_skip_trace();
                self.last_ocr = Some(now);
                self.silent_streak = 0;
                self.process_chat(&image, false);
            } else if !settled {
                self.trace_skip(
                    "ждём паузу между чтениями",
                    &format!("прошло {:.2}с из {:.2}с", elapsed, gap),
                );
            } else {
                self.silent_streak += 1;
                if !suppressed {
                    self.trace_skip(
                        "картинка чата не изменилась",
                        &format!("{:.2}с с последнего чтения", elapsed),
                    );
                }
            }
            if force {
                self.push_stats();
            }
        }
        self.scan_location(client_size, origin, now);
        self.scan_exp(client_size, origin, now);
        self.scan_character(client_size, origin, now);
        self.autosave();
        (primed, None)
    }

    fn scan_exp(&mut self, client_size: (i32, i32), origin: (i32, i32), now: Instant) {
        if !self.settings.get_bool("engine.exp_enabled", true) {
            self.exp_primed = false;
            self.last_exp_ocr = None;
            self.exp_detector.reset();
            return;
        }
        let Some(region) = self.capture.resolve("exp", client_size) else {
            self.exp_primed = false;
            self.last_exp_ocr = None;
            return;
        };
        let gap = self.settings.get_f64("engine.ocr_min_gap", 1.0);
        if let Some(last) = self.last_exp_ocr {
            if now.duration_since(last).as_secs_f64() < gap {
                return;
            }
        }
        let Some(image) = self
            .grabber
            .grab_region(self.window.hwnd(), &region, origin)
        else {
            return;
        };
        if !self.exp_primed {
            self.last_exp_ocr = Some(now);
            self.exp_detector.changed(&image);
            let lines = match self.ocr.as_mut() {
                Some(ocr) => ocr.read_chat_lines(&image),
                None => return,
            };
            self.exp_parser.prime(&lines);
            self.exp_primed = true;
            return;
        }
        if !self.exp_detector.changed(&image) {
            return;
        }
        self.last_exp_ocr = Some(now);
        let lines = match self.ocr.as_mut() {
            Some(ocr) => ocr.read_chat_lines(&image),
            None => return,
        };
        let events = self.exp_parser.parse_frame(&lines);
        if events.is_empty() {
            return;
        }
        for event in &events {
            self.stats.apply_kill(&event.monster, event.exp);
            log_info(
                "domain.stats",
                &format!("Добыча: опыт +{} за {} ({})", event.exp, event.monster, self.stats.location),
            );
        }
        self.push_stats();
    }

    fn emit_result(&mut self, id: Option<i64>, ok: bool, data: Option<Value>, error: &str) {
        let Some(id) = id else { return };
        let msg = result_message(id, ok, data, error);
        self.emit_json(msg);
    }

    pub fn handle_command(&mut self, cmd: EngineCommand) {
        let EngineCommand { name, data, id } = cmd;
        if name == "pause" {
            self.paused_flag = true;
            self.stats.pause();
            self.emit_result(id, true, None, "");
            self.push_stats();
            return;
        }
        if name == "resume" {
            self.paused_flag = false;
            if !self.town_paused {
                self.stats.resume();
            }
            self.emit_result(id, true, None, "");
            self.push_stats();
            return;
        }
        if name == "pick_regions" {
            let result = picker::pick_regions(&mut self.capture);
            match result {
                Ok(()) => {
                    self.capture.reload();
                    self.reload_capture_now();
                    self.emit_result(id, true, Some(json!({"reloaded": true})), "");
                }
                Err(err) => {
                    log_info("engine", &format!("Выбор областей: {}", err));
                    self.emit_result(id, false, None, "выбор областей отменён");
                }
            }
            return;
        }
        if name == "save" {
            let saved = self.save();
            self.emit_result(id, true, Some(json!({"saved": saved})), "");
            return;
        }
        if name == "reset" {
            let saved = match self.try_save() {
                Ok(saved) => saved,
                Err(err) => {
                    self.emit_result(id, false, None, &format!("Не удалось сохранить сессию: {err}"));
                    return;
                }
            };
            self.store.rotate();
            // Ник персонажа — свойство текущего окна игры, при сбросе сессии он остаётся.
            self.reset_stats_keep_character();
            self.last_save = Instant::now();
            if saved {
                self.notify("Сессия сохранена, начата новая", "ok");
            } else {
                self.notify("Начата новая сессия", "ok");
            }
            self.push_stats();
            self.emit_result(id, true, Some(json!({"saved": saved, "reset": true})), "");
            return;
        }
        match self.router_apply(&name, &data) {
            Ok(payload) => {
                if is_mutation(&name) {
                    self.push_stats();
                }
                self.emit_result(id, true, Some(payload), "");
            }
            Err(CommandError(msg)) => {
                log_warn("engine", &format!("Команда {} отклонена: {}", name, msg));
                self.emit_result(id, false, None, &msg);
            }
        }
    }

    fn handle_line(&mut self, line: &[u8]) -> bool {
        let text = String::from_utf8_lossy(line);
        match parse_command_line(&text) {
            Ok(Some(cmd)) => {
                self.handle_command(cmd);
                true
            }
            Ok(None) => true,
            Err((id, msg)) => {
                if let Some(id) = id {
                    let m = result_message(id, false, None, &msg);
                    self.emit_json(m);
                }
                true
            }
        }
    }

    fn drain_commands(&mut self, rx: &Receiver<Vec<u8>>) -> bool {
        loop {
            match rx.try_recv() {
                Ok(line) => {
                    self.handle_line(&line);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return false,
            }
        }
    }

    /// Основной цикл движка (4 Гц) с немедленной обработкой команд и
    /// периодической отправкой `stats` ~1 раз в секунду (как `_pump` в Python),
    /// независимо от паузы, отсутствия окна игры и статичной картинки чата.
    pub fn run(&mut self, rx: Receiver<Vec<u8>>) {
        log_info("engine", "Движок запущен");
        self.window_found = false;
        let mut primed = false;
        let mut stats_pushed = false;
        let mut stopping = false;
        let mut next_cycle = Instant::now();
        while !stopping {
            let now = Instant::now();
            if now >= next_cycle {
                let cycle_started = now;
                if !self.drain_commands(&rx) {
                    break;
                }
                if let Some(ocr) = self.ocr.as_mut() {
                    ocr.maintain(None);
                }
                let mut extra_wait: Option<Duration> = None;
                if !self.paused_flag {
                    let (new_primed, wait) = self.cycle(primed);
                    primed = new_primed;
                    extra_wait = wait;
                    if !stats_pushed {
                        self.push_stats();
                        stats_pushed = true;
                    }
                }
                let interval = self.settings.get_f64("engine.interval", 0.25);
                let mut total_wait = interval.max(0.01);
                if let Some(extra) = extra_wait {
                    if extra.as_secs_f64() > total_wait {
                        total_wait = extra.as_secs_f64();
                    }
                }
                next_cycle = cycle_started + Duration::from_secs_f64(total_wait);
            }
            if self.last_emit.elapsed() >= Duration::from_secs(1) {
                self.push_stats();
            }
            let now = Instant::now();
            let tick_deadline = self.last_emit + Duration::from_secs(1);
            let wake = next_cycle.min(tick_deadline);
            if now < wake {
                match rx.recv_timeout(wake - now) {
                    Ok(line) => {
                        self.handle_line(&line);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        stopping = true;
                    }
                }
            }
        }
        // Команды, поставленные напоследок, всё равно должны получить ответы.
        loop {
            match rx.try_recv() {
                Ok(line) => {
                    self.handle_line(&line);
                }
                Err(_) => break,
            }
        }
        self.grabber.close();
        self.save();
        if let Some(ocr) = self.ocr.as_mut() {
            ocr.close();
        }
        self.audio.stop();
        log_info("engine", "Движок остановлен");
    }
}

/// In-process запуск движка: команды приходят строками байт, ответы/события уходят строками.
pub fn run_engine(
    project: &str,
    data_dir: Option<&str>,
    cmd_rx: Receiver<Vec<u8>>,
    out_tx: Sender<Vec<u8>>,
) -> Result<(), String> {
    let paths = Paths::new(project, data_dir);
    setup_logging(&paths);
    paths.ensure_dirs();
    let probe = Settings::load(paths.settings_file());
    if probe.get_bool("trace.ocr", true) {
        trace_setup(true, Some(&paths.trace_file()));
    }
    let lang = probe.get_str("engine.ocr_lang", "rus+eng");
    let scale = probe.get_i64("engine.ocr_scale", 2);
    let workers = probe.get("engine.ocr_workers").unwrap_or_else(|| json!("auto"));
    let ocr = match OcrEngine::new(&paths, &lang, scale, &workers) {
        Ok(o) => o,
        Err(err) => {
            log_error("engine", &format!("Tesseract не найден: {}", err));
            let notice = notice_message(&format!("OCR недоступен: {}", err), "error");
            let _ = out_tx.send(format!("{}\n", notice).into_bytes());
            return Err(err);
        }
    };
    let volume = probe.get_f64("alerts.volume", 0.8);
    let audio = MciAudio::new(volume);
    let emit_tx = out_tx.clone();
    let emit = Box::new(move |value: Value| {
        let line = serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string());
        let _ = emit_tx.send(format!("{}\n", line).into_bytes());
    });
    let mut engine = Engine::new(paths, Box::new(audio), Some(ocr), emit)?;
    log_info("headless", "Headless-движок запущен, протокол v2");
    engine.run(cmd_rx);
    let msg = notice_message("Движок остановлен", "info");
    let _ = out_tx.send(format!("{}\n", msg).into_bytes());
    Ok(())
}

/// Каталог звуков для кнопки «Открыть папку со звуками» (создаёт `sounds` рядом с exe).
pub fn sounds_dir_for_open(project: &str, data_dir: Option<&str>) -> PathBuf {
    let paths = Paths::new(project, data_dir);
    for dir in &paths.resource_dirs {
        let p = dir.join("sounds");
        if p.is_dir() {
            return p;
        }
    }
    let target = paths.exe_dir.join("sounds");
    let _ = fs::create_dir_all(&target);
    target
}

#[cfg(test)]
mod tests {
    use super::*;
    use audio::NullAudio;

    #[test]
    fn location_exit_splits_farming_sessions_only() {
        let excluded: std::collections::HashSet<String> =
            ["Столица Варлон", "Аранта", "Башня Ксеноса"]
                .into_iter()
                .map(store::excluded_key)
                .collect();
        assert!(Engine::should_split_location("Адамант", "Столица Варлон", 120, &excluded));
        assert!(Engine::should_split_location("Магдара", "Адамант", 60, &excluded));
        assert!(!Engine::should_split_location("Адамант", "Адамант", 600, &excluded));
        assert!(!Engine::should_split_location(UNKNOWN_LOCATION, "Адамант", 600, &excluded));
        assert!(!Engine::should_split_location("Адамант", "Столица Варлон", 9, &excluded));
        assert!(!Engine::should_split_location("Столица Варлон", "Адамант", 600, &excluded));
        // Если мирная локация не перечислена в исключениях, она не считается мирной.
        assert!(Engine::should_split_location("Адамант", "Столица Варлон", 600, &std::collections::HashSet::new()));
    }
    use parser::GoldEvent;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_engine_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(dir.join("sounds"));
        dir
    }

    fn cmd(name: &str, id: i64) -> EngineCommand {
        EngineCommand { name: name.to_string(), data: json!({}), id: Some(id) }
    }

    fn result_for<'a>(messages: &'a [Value], id: i64) -> &'a Value {
        messages
            .iter()
            .find(|m| m["t"] == "result" && m["id"] == id)
            .unwrap_or_else(|| panic!("нет result для id={id}: {messages:?}"))
    }

    #[test]
    fn invalid_location_is_ignored_and_does_not_block_save_or_reset() {
        let dir = temp_dir("location_ignore");
        let dir_text = dir.to_string_lossy().to_string();
        let captured: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = captured.clone();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        let mut engine = Engine::new(
            paths,
            Box::new(NullAudio::new(0.8)),
            None,
            Box::new(move |value: Value| sink.lock().unwrap().push(value)),
        )
        .unwrap();
        engine.locations.set_reference(&[
            "Лес Теней".to_string(),
            "Адамант".to_string(),
            "Столица Варлон".to_string(),
        ]);
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 500,
            time: "12:00:00".to_string(),
            location: UNKNOWN_LOCATION.to_string(),
        }));
        // Мусорный OCR-текст локации не принимается справочником и просто
        // игнорируется: текущая локация не меняется, сохранение не блокируется.
        assert!(engine.locations.accept("а ФФ Снк").is_none());
        assert_eq!(engine.stats.location, UNKNOWN_LOCATION);

        engine.handle_command(cmd("save", 1));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 1)["ok"], true);
            assert_eq!(result_for(&messages, 1)["data"]["saved"], true);
            assert!(messages.iter().any(|m| m["t"] == "session_saved"));
        }
        // Валидная локация из справочника применяется как раньше.
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        assert_eq!(engine.stats.location, "Лес Теней");
        // Команды уточнения локации удалены.
        assert!(engine.router_apply("get_locations", &json!({"raw": "Пес Теней"})).is_err());
        assert!(engine
            .router_apply("clarify_location", &json!({"location": "Лес Теней"}))
            .is_err());
        // Сброс сессии не блокируется и проходит штатно.
        engine.handle_command(cmd("reset", 2));
        let messages = captured.lock().unwrap();
        assert_eq!(result_for(&messages, 2)["ok"], true);
        assert_eq!(result_for(&messages, 2)["data"]["reset"], true);
    }

    #[test]
    fn save_and_reset_skip_empty_session() {
        let dir = temp_dir("save_empty");
        let dir_text = dir.to_string_lossy().to_string();
        let captured: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = captured.clone();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        let mut engine = Engine::new(
            paths,
            Box::new(NullAudio::new(0.8)),
            None,
            Box::new(move |value: Value| sink.lock().unwrap().push(value)),
        )
        .unwrap();

        // Пустая сессия: save отвечает saved=false, session_saved не приходит.
        engine.handle_command(cmd("save", 1));
        engine.handle_command(cmd("reset", 2));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 1)["data"]["saved"], false);
            assert_eq!(result_for(&messages, 2)["data"]["saved"], false);
            assert_eq!(result_for(&messages, 2)["data"]["reset"], true);
            assert!(messages.iter().all(|m| m["t"] != "session_saved"), "пустая не сохраняется");
            let notices: Vec<&str> = messages
                .iter()
                .filter(|m| m["t"] == "notice")
                .filter_map(|m| m["text"].as_str())
                .collect();
            assert_eq!(notices, vec!["Начата новая сессия"], "сообщение без «сохранена»");
        }
        if let Some(db) = &engine.db {
            let count: i64 = db
                .lock()
                .unwrap()
                .history(10)
                .len() as i64;
            assert_eq!(count, 0, "пустых сессий в истории нет");
        }

        // Непустая сессия: золото → save сохраняет, reset сохраняет и начинает новую.
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 100,
            time: "12:00:00".to_string(),
            location: "Пещеры".to_string(),
        }));
        captured.lock().unwrap().clear();
        engine.handle_command(cmd("save", 3));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 3)["data"]["saved"], true);
            assert!(messages.iter().any(|m| m["t"] == "session_saved"));
        }
        captured.lock().unwrap().clear();
        engine.handle_command(cmd("reset", 4));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 4)["data"]["saved"], true);
            assert_eq!(result_for(&messages, 4)["data"]["reset"], true);
            let notices: Vec<&str> = messages
                .iter()
                .filter(|m| m["t"] == "notice")
                .filter_map(|m| m["text"].as_str())
                .collect();
            assert_eq!(notices, vec!["Сессия сохранена, начата новая"]);
        }
        // После reset сессия снова пустая: повторный reset ничего не сохраняет.
        captured.lock().unwrap().clear();
        engine.handle_command(cmd("reset", 5));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 5)["data"]["saved"], false);
        }
        if let Some(db) = &engine.db {
            let history = db.lock().unwrap().history(10);
            assert_eq!(history.len(), 1, "сохранена одна непустая сессия: {history:?}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_stores_per_location_facts_and_price_changes_do_not_rewrite_them() {
        let dir = temp_dir("facts_location");
        let dir_text = dir.to_string_lossy().to_string();
        fs::write(dir.join("prices.json"), json!({"Морион": 100}).to_string()).unwrap();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        let mut engine = Engine::new(
            paths,
            Box::new(NullAudio::new(0.8)),
            None,
            Box::new(|_value: Value| {}),
        )
        .unwrap();
        engine.stats.set_location("Пещеры");
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Морион".to_string(),
            raw_name: "Морион".to_string(),
            quantity: 1,
            unit_price: Some(100),
            total: 100,
            time: "10:00:00".to_string(),
            location: "Пещеры".to_string(),
            ratio: 1.0,
        }));
        engine.stats.apply_kill("Кабан", 70);
        engine.stats.set_location("Шахты");
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Морион".to_string(),
            raw_name: "Морион".to_string(),
            quantity: 2,
            unit_price: Some(100),
            total: 200,
            time: "10:01:00".to_string(),
            location: "Шахты".to_string(),
            ratio: 1.0,
        }));
        engine.stats.apply_kill("Жук", 50);

        let snap = engine.stats.snapshot();
        let pesh = snap.location_stats.iter().find(|l| l.location == "Пещеры").unwrap();
        assert_eq!(pesh.exp, 70);
        assert_eq!(pesh.kills.get("Кабан"), Some(&1));
        let shah = snap.location_stats.iter().find(|l| l.location == "Шахты").unwrap();
        assert_eq!(shah.exp, 50);
        assert_eq!(shah.kills.get("Жук"), Some(&1));
        let payload = snap.to_dict();
        let stats = payload["location_stats"].as_array().unwrap();
        assert!(stats.iter().any(|x| {
            x["location"] == "Пещеры" && x["exp"] == 70 && x["kills"]["Кабан"] == 1
        }));

        engine.handle_command(cmd("save", 1));
        assert!(
            engine.store.analytics_sessions().is_empty(),
            "текущая сессия в аналитике не учитывается до завершения"
        );
        // Завершаем сессию: она становится исторической.
        engine.handle_command(cmd("reset", 2));
        let records = engine.store.analytics_sessions();
        assert_eq!(records.len(), 1);
        let rec = &records[0];
        assert_eq!(rec.exp, 120);
        assert_eq!(rec.kills_total, 2);
        assert_eq!(rec.items.len(), 2);
        let pesh_item = rec.items.iter().find(|i| i.location == "Пещеры").unwrap();
        assert_eq!((pesh_item.qty, pesh_item.price, pesh_item.value), (1, Some(100), 100));
        let shah_item = rec.items.iter().find(|i| i.location == "Шахты").unwrap();
        assert_eq!((shah_item.qty, shah_item.value), (2, 200));
        assert_eq!(rec.locations.len(), 2);
        let pl = rec.locations.iter().find(|l| l.location == "Пещеры").unwrap();
        assert_eq!((pl.exp, pl.kills_total), (70, 1));
        let sl = rec.locations.iter().find(|l| l.location == "Шахты").unwrap();
        assert_eq!((sl.exp, sl.kills_total), (50, 1));

        // set_price пересчитывает только текущую сессию, сохранённые факты неизменны.
        engine.handle_command(EngineCommand {
            name: "set_price".to_string(),
            data: json!({"name": "Морион", "price": 999}),
            id: Some(3),
        });
        let records2 = engine.store.analytics_sessions();
        let rec2 = &records2[0];
        assert_eq!(rec2.items.iter().map(|i| i.value).sum::<i64>(), 300);
        assert!(rec2.items.iter().all(|i| i.price == Some(100)));
        let anal = engine
            .router_apply("get_analytics", &json!({"days": 0, "location": "Пещеры"}))
            .unwrap();
        assert_eq!(anal["items"], json!([["Морион", 1, 100]]));
        assert_eq!(anal["exp"], 70);
        assert_eq!(anal["kills"], 1);
        assert_eq!(anal["monsters"], json!([["Кабан", 1]]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn character_change_splits_session_and_survives_location_and_reset() {
        let dir = temp_dir("character_split");
        let dir_text = dir.to_string_lossy().to_string();
        let captured: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = captured.clone();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        let mut engine = Engine::new(
            paths,
            Box::new(NullAudio::new(0.8)),
            None,
            Box::new(move |value: Value| sink.lock().unwrap().push(value)),
        )
        .unwrap();
        engine.locations.set_reference(&["Лес Теней".to_string(), "Пещеры".to_string()]);
        let gold = |amount: i64| Event::Gold(GoldEvent {
            amount,
            time: "12:00:00".to_string(),
            location: UNKNOWN_LOCATION.to_string(),
        });
        // Первый ник устанавливается без разделения и без сохранения.
        assert_eq!(engine.apply_character("Кирилл", true).unwrap(), (false, false));
        assert_eq!(engine.stats.character, "Кирилл");
        assert!(engine.store.analytics_sessions().is_empty());
        // Мусор, повтор и смена регистра ничего не меняют.
        assert_eq!(engine.apply_character("оооо!", true).unwrap(), (false, false));
        assert_eq!(engine.apply_character("Кирилл", true).unwrap(), (false, false));
        assert_eq!(engine.apply_character("КИРИЛЛ", true).unwrap(), (false, false));
        assert_eq!(engine.stats.character, "Кирилл");

        // Короткая сессия (< 10 с): смена ника без сохранения.
        engine.stats.apply(&gold(100));
        assert_eq!(engine.apply_character("Альт", true).unwrap(), (false, false));
        assert_eq!(engine.stats.character, "Альт");
        assert!(engine.store.analytics_sessions().is_empty());

        // Активная сессия ≥ 10 с: смена персонажа сохраняет сессию и начинает новую.
        // Локация того же окна сохраняется в новой сессии (не «Неизвестно»).
        engine.stats.set_location("Пещеры");
        engine.stats.shift_start_for_test(11.0);
        engine.stats.apply(&gold(200));
        assert_eq!(engine.apply_character("Кирилл", true).unwrap(), (true, true));
        assert_eq!(engine.stats.character, "Кирилл");
        assert_eq!(engine.stats.location, "Пещеры", "локация сохраняется при смене персонажа");
        assert_eq!(engine.stats.gold, 0);
        let loc_stats = engine.stats.snapshot().location_stats;
        assert!(
            loc_stats.iter().any(|l| l.location == "Пещеры" && l.is_current),
            "локация новой сессии в статистике: {loc_stats:?}"
        );
        let saved = engine.store.analytics_sessions();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].character, "Альт");
        assert_eq!(saved[0].gold, 300);
        assert_eq!(saved[0].location, "Пещеры");
        assert!(captured
            .lock()
            .unwrap()
            .iter()
            .any(|m| m["t"] == "notice" && m["text"] == "Персонаж сменён — сессия сохранена"));
        // Золото после split относится к сохранённой локации «Пещеры», а не к следующей.
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 50,
            time: "12:00:01".to_string(),
            location: "Пещеры".to_string(),
        }));
        engine.stats.shift_start_for_test(11.0);
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        assert_eq!(engine.stats.location, "Лес Теней");
        assert_eq!(engine.stats.character, "Кирилл");
        let saved = engine.store.analytics_sessions();
        assert_eq!(saved.len(), 2);
        let kir_pesh = saved
            .iter()
            .find(|s| s.character == "Кирилл" && s.location == "Пещеры")
            .expect("сессия Кирилла в Пещерах");
        assert_eq!(kir_pesh.gold, 50, "золото после смены персонажа осталось в Пещерах");

        // «Сброс» сессии (engine, router, удаление текущей/истории) ник не теряет.
        engine.stats.apply(&gold(10));
        engine.handle_command(cmd("reset", 7));
        assert_eq!(engine.stats.character, "Кирилл");
        assert_eq!(engine.stats.location, UNKNOWN_LOCATION);
        assert_eq!(engine.stats.gold, 0);
        engine.router_apply("reset", &json!({})).unwrap();
        assert_eq!(engine.stats.character, "Кирилл");
        let current = engine.store.current_file().to_string();
        engine.router_apply("delete_session", &json!({"file": current})).unwrap();
        assert_eq!(engine.stats.character, "Кирилл");
        engine.router_apply("clear_history", &json!({})).unwrap();
        assert_eq!(engine.stats.character, "Кирилл");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn character_ocr_step_requires_two_matching_reads() {
        // Мусор сбрасывает кандидата.
        assert_eq!(character_ocr_step(UNKNOWN_CHARACTER, Some("Кирилл"), "!!! оооо"), (None, None));
        // Первое чтение — только кандидат.
        assert_eq!(
            character_ocr_step(UNKNOWN_CHARACTER, None, "Кирилл"),
            (Some("Кирилл".to_string()), None)
        );
        // Второе такое же (без учёта регистра) — подтверждение.
        assert_eq!(
            character_ocr_step(UNKNOWN_CHARACTER, Some("Кирилл"), "КИРИЛЛ"),
            (None, Some("КИРИЛЛ".to_string()))
        );
        // Другой кандидат заменяет прежний.
        assert_eq!(
            character_ocr_step(UNKNOWN_CHARACTER, Some("Кирилл"), "Альт"),
            (Some("Альт".to_string()), None)
        );
        // Текущий ник ничего не меняет и сбрасывает pending.
        assert_eq!(character_ocr_step("Кирилл", Some("Альт"), "Кирилл"), (None, None));
        // Смена персонажа: кандидат не равен текущему, подтверждается вторым чтением.
        assert_eq!(
            character_ocr_step("Кирилл", Some("Альт"), "Альт"),
            (None, Some("Альт".to_string()))
        );
        assert_eq!(character_ocr_step("Кирилл", None, "Кирилл"), (None, None));
    }

    fn session_test_engine(
        name: &str,
    ) -> (Engine, PathBuf, Arc<Mutex<Vec<Value>>>) {
        let dir = temp_dir(name);
        let dir_text = dir.to_string_lossy().to_string();
        let captured: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = captured.clone();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        let engine = Engine::new(
            paths,
            Box::new(NullAudio::new(0.8)),
            None,
            Box::new(move |value: Value| sink.lock().unwrap().push(value)),
        )
        .unwrap();
        (engine, dir, captured)
    }

    #[test]
    fn session_accumulates_across_locations_and_resets_on_reset() {
        let (mut engine, dir, captured) = session_test_engine("session_locations");
        engine.locations.set_reference(&[
            "Лес Теней".to_string(),
            "Адамант".to_string(),
            "Столица Варлон".to_string(),
        ]);
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 300_000,
            time: "12:00:00".into(),
            location: "Лес Теней".into(),
        }));
        engine.stats.shift_start_for_test(11.0);
        engine.apply_location("Адамант".to_string(), true).unwrap();
        // Сегмент «Лес Теней» сохранён в историю/аналитику как раньше.
        let saved = engine.store.analytics_sessions();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].location, "Лес Теней");
        assert_eq!(saved[0].gold, 300_000);
        // Сегмент начат заново, а логическая сессия HUD продолжает считать.
        assert_eq!(engine.stats.location, "Адамант");
        assert_eq!(engine.stats.gold, 0);
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 200_000,
            time: "12:00:20".into(),
            location: "Адамант".into(),
        }));
        engine.stats.shift_start_for_test(11.0);
        let session = engine.session.combined_snapshot(&mut engine.stats);
        assert_eq!(session.gold_picked, 500_000);
        assert_eq!(session.total, 500_000);
        assert_eq!(session.location, "Адамант");
        assert_eq!(session.location_stats.len(), 2);
        assert!(session.per_hour > 0);
        // stats-сообщение (HUD) отдаёт сессионные счётчики в прежнем формате.
        captured.lock().unwrap().clear();
        engine.push_stats();
        {
            let messages = captured.lock().unwrap();
            let msg = messages.iter().rev().find(|m| m["t"] == "stats").expect("stats");
            assert_eq!(msg["total"], 500_000);
            assert_eq!(msg["gold_picked"], 500_000);
            assert_eq!(msg["location"], "Адамант");
            assert_eq!(msg["location_stats"].as_array().unwrap().len(), 2);
        }
        // Смена персонажа тоже не закрывает логическую сессию.
        engine.apply_character("Кирилл", false).unwrap();
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 50_000,
            time: "12:00:30".into(),
            location: "Адамант".into(),
        }));
        assert_eq!(
            engine.session.combined_snapshot(&mut engine.stats).gold_picked,
            550_000
        );
        // Ручной сброс закрывает сессию: сегмент и накопленное — в ноль.
        engine.handle_command(cmd("reset", 1));
        assert_eq!(engine.stats.gold, 0);
        let after = engine.session.combined_snapshot(&mut engine.stats);
        assert_eq!(after.total, 0);
        assert!(after.location_stats.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_unknowns_survive_location_change_and_bind_price() {
        let (mut engine, dir, _captured) = session_test_engine("session_unknowns");
        engine.locations.set_reference(&["Лес Теней".to_string(), "Адамант".to_string()]);
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Хвост".into(),
            raw_name: "Хвост".into(),
            quantity: 2,
            unit_price: None,
            total: 0,
            time: "12:00:00".into(),
            location: "Лес Теней".into(),
            ratio: 0.0,
        }));
        engine.stats.shift_start_for_test(11.0);
        engine.apply_location("Адамант".to_string(), true).unwrap();
        // Неизвестный из прошлой локации виден в текущей сессии.
        let unknowns = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(unknowns["current"], json!([["Хвост", 2]]));
        // Привязка цены превращает его в известный и добавляет стоимость в сессию.
        let bound = engine
            .router_apply("bind_price", &json!({"raw": "Хвост", "canonical": "Хвост", "price": 100}))
            .unwrap();
        assert_eq!(bound["qty"], 2);
        let unknowns = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(unknowns["current"], json!([]));
        let session = engine.session.combined_snapshot(&mut engine.stats);
        assert_eq!(session.items_value, 200);
        assert_eq!(session.items.get("Хвост"), Some(&2));
        assert_eq!(engine.stats.items_value, 0, "текущий сегмент не затронут");
        // Новый неизвестный в следующей локации: смена локации сохраняет оба.
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Коготь".into(),
            raw_name: "Коготь".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "12:00:20".into(),
            location: "Адамант".into(),
            ratio: 0.0,
        }));
        engine.stats.shift_start_for_test(11.0);
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        let unknowns = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(unknowns["current"], json!([["Коготь", 1]]));
        let removed = engine
            .router_apply("remove_unknown", &json!({"name": "Коготь"}))
            .unwrap();
        assert_eq!(removed["removed"], 1);
        let session = engine.session.combined_snapshot(&mut engine.stats);
        assert_eq!(session.items_value, 200, "привязанный ранее предмет остался");
        assert!(session.unknown.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_pauses_in_town_and_keeps_manual_pause() {
        let (mut engine, dir, _captured) = session_test_engine("session_pause");
        engine.locations.set_reference(&["Лес Теней".to_string(), "Столица Варлон".to_string()]);
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 100,
            time: "12:00:00".into(),
            location: "Лес Теней".into(),
        }));
        engine.stats.shift_start_for_test(20.0);
        // Ручная пауза.
        engine.handle_command(cmd("pause", 1));
        assert!(engine.paused_flag);
        // Вход в мирную: сегмент сохраняется, сессия продолжается на паузе.
        engine.apply_location("Столица Варлон".to_string(), true).unwrap();
        assert!(engine.town_paused);
        assert!(engine.stats.is_paused());
        assert_eq!(
            engine.session.combined_snapshot(&mut engine.stats).elapsed_seconds,
            20,
            "время сессии до паузы"
        );
        // Выход из мирной не снимает ручную паузу.
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        assert!(!engine.town_paused);
        assert!(engine.stats.is_paused(), "ручная пауза сохраняется");
        assert_eq!(
            engine.session.combined_snapshot(&mut engine.stats).elapsed_seconds,
            20
        );
        engine.handle_command(cmd("resume", 2));
        assert!(!engine.paused_flag);
        assert!(!engine.stats.is_paused());
        // Без ручной паузы: мирная ставит на паузу, выход — снимает; сессия та же.
        engine.stats.shift_start_for_test(15.0);
        engine.apply_location("Столица Варлон".to_string(), true).unwrap();
        assert!(engine.town_paused);
        assert!(engine.stats.is_paused());
        engine.apply_location("Лес Теней".to_string(), true).unwrap();
        assert!(!engine.town_paused);
        assert!(!engine.stats.is_paused());
        let session = engine.session.combined_snapshot(&mut engine.stats);
        assert_eq!(session.gold_picked, 100, "счётчик сессии не сбросился");
        assert_eq!(session.elapsed_seconds, 35);
        let forest = session
            .location_stats
            .iter()
            .find(|l| l.location == "Лес Теней")
            .expect("локация сессии");
        assert!(forest.is_current);
        assert_eq!(forest.seconds, 35, "20 с до города + 15 с после возврата");
        assert_eq!(forest.gold, 100);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/engine/mod.rs =====


===== FILE: ui-rune/src/engine/ocr.rs (1775 lines, 74906 bytes) =====
//! Постоянный OCR через FFI `libtesseract-5.dll` + предобработка кадров
//! (порт `ocr/engine.py`, `ocr/preprocess.py`).

use std::collections::VecDeque;
use std::ffi::{c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::{GrayImage, RgbImage};
use regex::Regex;
use serde_json::Value;

use super::parser::{clean_character, match_character_dictionary, same_character};
use super::store::Paths;

pub const MAX_OCR_WORKERS: usize = 5;
const CHAT_PSM: u32 = 6;
const LINE_PSM: u32 = 7;
const AUTO_SLOW_MS: i64 = 100;
const AUTO_DROP_WINDOW_S: f64 = 5.0;
const AUTO_DROP_THRESHOLD: usize = 3;
const AUTO_COOLDOWN_S: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkersSetting {
    Auto,
    Fixed(usize),
}

impl WorkersSetting {
    pub fn fixed_workers(&self) -> usize {
        match self {
            WorkersSetting::Auto => 1,
            WorkersSetting::Fixed(n) => *n,
        }
    }

    pub fn is_auto(&self) -> bool {
        matches!(self, WorkersSetting::Auto)
    }
}

pub fn normalize_workers(value: Option<&Value>) -> WorkersSetting {
    let original = value.cloned().unwrap_or(Value::Null);
    let mut candidate: Option<i64> = None;
    let mut auto = false;
    match &original {
        Value::String(s) => {
            let text = s.trim().to_lowercase();
            if text == "auto" {
                auto = true;
            } else if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
                candidate = text.parse::<i64>().ok();
            }
        }
        Value::Bool(_) => {}
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                candidate = Some(i);
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 {
                    candidate = Some(f as i64);
                }
            }
        }
        _ => {}
    }
    if auto {
        return WorkersSetting::Auto;
    }
    if let Some(n) = candidate {
        if (1..=MAX_OCR_WORKERS as i64).contains(&n) {
            return WorkersSetting::Fixed(n as usize);
        }
    }
    super::log_warn(
        "ocr",
        &format!(
            "engine.ocr_workers={}: ожидается 'auto' или 1..{}; использую 'auto'",
            original, MAX_OCR_WORKERS
        ),
    );
    WorkersSetting::Auto
}

pub fn select_workers(
    setting: WorkersSetting,
    current: usize,
    bands: usize,
    last_chat_ms: i64,
    drops_in_window: usize,
) -> (usize, String) {
    let WorkersSetting::Auto = setting else {
        return (setting.fixed_workers(), String::new());
    };
    let desired = bands.clamp(1, MAX_OCR_WORKERS);
    if desired > 1 && last_chat_ms > AUTO_SLOW_MS {
        return (desired, format!("медленно {} мс", last_chat_ms));
    }
    if desired > 1 && drops_in_window >= AUTO_DROP_THRESHOLD {
        return (desired, format!("дропы {}/{} с", drops_in_window, AUTO_DROP_WINDOW_S as i64));
    }
    (current, String::new())
}

// ---------------------------------------------------------------------------
// Результат OCR с координатами строк (hOCR bbox)
// ---------------------------------------------------------------------------

/// Прямоугольник строки OCR в координатах изображения, переданного Tesseract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OcrLineBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl OcrLineBox {
    /// Переводит bbox из координат предобработанной картинки (масштаб `scale`,
    /// полоса начинается со строки `band_y0`) в координаты исходного кадра.
    pub fn to_source(&self, scale: i64, band_y0: i32) -> OcrLineBox {
        let s = scale.max(1) as i32;
        OcrLineBox {
            x0: self.x0 / s,
            y0: (self.y0 + band_y0) / s,
            x1: self.x1 / s,
            y1: (self.y1 + band_y0) / s,
        }
    }
}

/// Результат распознавания одного изображения (строки/полосы).
#[derive(Debug, Clone, Default)]
pub struct OcrChunk {
    pub text: String,
    /// bbox строк hOCR в порядке вывода (координаты переданного изображения).
    pub boxes: Vec<OcrLineBox>,
    /// Средняя уверенность распознавания Tesseract (0..=100, -1 если недоступна).
    pub confidence: i32,
}

/// Результат распознавания кадра чата: строки и их bbox в исходном кадре.
#[derive(Debug, Clone, Default)]
pub struct ChatRecognition {
    pub text: String,
    pub lines: Vec<(String, Option<OcrLineBox>)>,
}

/// Строка похожа на «Получен предмет: …» (в таких строках бывают иконки слотов).
pub fn is_item_line(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("получен") && lower.contains("предмет")
}

/// Разбирает hOCR-вывод Tesseract: `bbox` у каждого `<span class='ocr_line' …>`.
/// Возвращает прямоугольники в порядке документа (сверху вниз, слева направо).
pub fn parse_hocr_lines(hocr: &str) -> Vec<OcrLineBox> {
    let mut out = Vec::new();
    let bytes = hocr.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = hocr[from..].find("ocr_line") {
        let start = from + rel + "ocr_line".len();
        from = start;
        // Ищем title="bbox x0 y0 x1 y1" в пределах ближайшего тега.
        let rest = &hocr[start..];
        let tag_end = rest.find('>').map(|i| start + i).unwrap_or(bytes.len());
        let window = &hocr[start..tag_end.min(start + 400)];
        let Some(bb) = window.find("bbox ") else { continue };
        let nums: Vec<i32> = window[bb + 5..]
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<i32>().ok())
            .take(4)
            .collect();
        if nums.len() == 4 && nums[2] > nums[0] && nums[3] > nums[1] {
            out.push(OcrLineBox { x0: nums[0], y0: nums[1], x1: nums[2], y1: nums[3] });
        }
    }
    // Порядок документа hOCR совпадает с порядком строк UTF8-текста Tesseract —
    // не пересортировываем bbox, чтобы строки и координаты не разъехались.
    out
}

// ---------------------------------------------------------------------------
// FFI libtesseract (Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod ffi {
    use std::ffi::{c_char, c_int, c_void};
    use std::path::Path;
    use std::sync::Arc;

    unsafe extern "system" {
        fn LoadLibraryExW(lpLibFileName: *const u16, hFile: *mut c_void, dwFlags: u32) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        fn FreeLibrary(hLibModule: *mut c_void) -> c_int;
        fn GetShortPathNameW(lpszLongPath: *const u16, lpszShortPath: *mut u16, cchBuffer: u32) -> u32;
    }

    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;

    pub type FnCreate = unsafe extern "system" fn() -> *mut c_void;
    pub type FnInit = unsafe extern "system" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
    pub type FnSetPageSegMode = unsafe extern "system" fn(*mut c_void, c_int);
    pub type FnSetImage = unsafe extern "system" fn(*mut c_void, *const u8, c_int, c_int, c_int, c_int);
    pub type FnGetUtf8Text = unsafe extern "system" fn(*mut c_void) -> *const c_char;
    pub type FnGetHocrText = unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char;
    pub type FnMeanTextConf = unsafe extern "system" fn(*mut c_void) -> c_int;
    pub type FnDeleteText = unsafe extern "system" fn(*const c_char);
    pub type FnEnd = unsafe extern "system" fn(*mut c_void);
    pub type FnDelete = unsafe extern "system" fn(*mut c_void);

    pub struct TessLib {
        handle: usize,
        pub create: FnCreate,
        pub init: FnInit,
        pub set_page_seg_mode: FnSetPageSegMode,
        pub set_image: FnSetImage,
        pub get_utf8_text: FnGetUtf8Text,
        pub get_hocr_text: FnGetHocrText,
        pub mean_text_conf: FnMeanTextConf,
        pub delete_text: FnDeleteText,
        pub end: FnEnd,
        pub delete: FnDelete,
    }

    unsafe impl Send for TessLib {}
    unsafe impl Sync for TessLib {}

    impl Drop for TessLib {
        fn drop(&mut self) {
            unsafe {
                if self.handle != 0 {
                    FreeLibrary(self.handle as *mut c_void);
                    self.handle = 0;
                }
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn short_path(path: &Path) -> String {
        let s = path.to_string_lossy().to_string();
        let w = wide(&s);
        let mut buf: Vec<u16> = vec![0; 1024];
        let n = unsafe { GetShortPathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n > 0 && (n as usize) < buf.len() {
            return String::from_utf16_lossy(&buf[..n as usize]);
        }
        s
    }

    impl TessLib {
        pub fn load(dll_path: &Path) -> Result<Arc<TessLib>, String> {
            let w = wide(&dll_path.to_string_lossy());
            let handle = unsafe {
                LoadLibraryExW(
                    w.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
                )
            };
            if handle.is_null() {
                return Err(format!("не удалось загрузить {}", dll_path.display()));
            }
            let resolve = |name: &str| -> Result<*mut c_void, String> {
                let c = format!("{}\0", name);
                let p = unsafe { GetProcAddress(handle, c.as_ptr() as *const u8) };
                if p.is_null() {
                    Err(format!("в {} нет символа {}", dll_path.display(), name))
                } else {
                    Ok(p)
                }
            };
            let result = (|| -> Result<TessLib, String> {
                Ok(TessLib {
                    handle: handle as usize,
                    create: unsafe { std::mem::transmute(resolve("TessBaseAPICreate")?) },
                    init: unsafe { std::mem::transmute(resolve("TessBaseAPIInit3")?) },
                    set_page_seg_mode: unsafe { std::mem::transmute(resolve("TessBaseAPISetPageSegMode")?) },
                    set_image: unsafe { std::mem::transmute(resolve("TessBaseAPISetImage")?) },
                    get_utf8_text: unsafe { std::mem::transmute(resolve("TessBaseAPIGetUTF8Text")?) },
                    get_hocr_text: unsafe { std::mem::transmute(resolve("TessBaseAPIGetHOCRText")?) },
                    mean_text_conf: unsafe { std::mem::transmute(resolve("TessBaseAPIMeanTextConf")?) },
                    delete_text: unsafe { std::mem::transmute(resolve("TessDeleteText")?) },
                    end: unsafe { std::mem::transmute(resolve("TessBaseAPIEnd")?) },
                    delete: unsafe { std::mem::transmute(resolve("TessBaseAPIDelete")?) },
                })
            })();
            match result {
                Ok(lib) => Ok(Arc::new(lib)),
                Err(err) => {
                    unsafe { FreeLibrary(handle) };
                    Err(err)
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod ffi {
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::Arc;

    pub struct TessLib;
    impl TessLib {
        pub fn load(_dll_path: &Path) -> Result<Arc<TessLib>, String> {
            Err("libtesseract FFI поддерживается только на Windows".to_string())
        }
    }
    pub fn short_path(path: &Path) -> String {
        path.to_string_lossy().to_string()
    }
    #[allow(dead_code)]
    fn _touch(_: *mut c_void) {}
}

#[cfg(windows)]
struct TessApi {
    lib: Arc<ffi::TessLib>,
    api: *mut c_void,
}

#[cfg(windows)]
unsafe impl Send for TessApi {}

#[cfg(windows)]
impl TessApi {
    fn new(lib: Arc<ffi::TessLib>, tessdata: &[u8], lang: &[u8]) -> Result<Self, String> {
        let api = unsafe { (lib.create)() };
        if api.is_null() {
            return Err("TessBaseAPICreate вернул NULL".to_string());
        }
        let data = CString::new(tessdata.to_vec()).map_err(|_| "tessdata path contains NUL".to_string())?;
        let lang_c = CString::new(lang.to_vec()).map_err(|_| "lang contains NUL".to_string())?;
        let rc = unsafe { (lib.init)(api, data.as_ptr(), lang_c.as_ptr()) };
        if rc != 0 {
            unsafe { (lib.delete)(api) };
            return Err(format!("TessBaseAPIInit3 вернул {}", rc));
        }
        Ok(Self { lib, api })
    }

    fn recognize_gray(&self, image: &GrayImage, psm: u32) -> Result<OcrChunk, String> {
        let (w, h) = (image.width() as c_int, image.height() as c_int);
        let raw = image.as_raw();
        unsafe {
            (self.lib.set_page_seg_mode)(self.api, psm as c_int);
            (self.lib.set_image)(self.api, raw.as_ptr(), w, h, 1, w);
            let ptr = (self.lib.get_utf8_text)(self.api);
            if ptr.is_null() {
                return Ok(OcrChunk::default());
            }
            let text = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            (self.lib.delete_text)(ptr);
            let confidence = (self.lib.mean_text_conf)(self.api);
            // hOCR — только ради bbox строк (для поиска иконок слотов).
            let hptr = (self.lib.get_hocr_text)(self.api, 0);
            let mut boxes = Vec::new();
            if !hptr.is_null() {
                let hocr = CStr::from_ptr(hptr).to_string_lossy();
                boxes = parse_hocr_lines(&hocr);
                (self.lib.delete_text)(hptr);
            }
            Ok(OcrChunk { text, boxes, confidence })
        }
    }
}

#[cfg(windows)]
impl Drop for TessApi {
    fn drop(&mut self) {
        unsafe {
            (self.lib.end)(self.api);
            (self.lib.delete)(self.api);
        }
    }
}

// ---------------------------------------------------------------------------
// Предобработка (ocr/preprocess.py) и полосы (split_bands)
// ---------------------------------------------------------------------------

/// RGB → L как в Pillow (`L = (r*19595 + g*38470 + b*7471 + 0x8000) >> 16`).
fn rgb_to_gray(rgb: &RgbImage) -> Vec<u8> {
    let raw = rgb.as_raw();
    let mut out = Vec::with_capacity((rgb.width() * rgb.height()) as usize);
    for px in raw.chunks_exact(3) {
        let r = px[0] as u32;
        let g = px[1] as u32;
        let b = px[2] as u32;
        let l = ((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8;
        out.push(l);
    }
    out
}

fn lanczos_filter(x: f64) -> f64 {
    fn sinc(mut x: f64) -> f64 {
        if x == 0.0 {
            return 1.0;
        }
        x *= std::f64::consts::PI;
        x.sin() / x
    }
    if (-3.0..3.0).contains(&x) {
        sinc(x) * sinc(x / 3.0)
    } else {
        0.0
    }
}

struct ResampleCoeffs {
    bounds: Vec<(i32, i32)>,
    kk: Vec<i32>,
    ksize: usize,
}

const RESAMPLE_PRECISION_BITS: u32 = 22;

/// Точный порт Pillow ImagingResample (LANCZOS, 8bpc): коэффициенты и два прохода.
fn precompute_coeffs(in_size: i32, out_size: i32) -> ResampleCoeffs {
    let scale = in_size as f64 / out_size as f64;
    let filterscale = if scale < 1.0 { 1.0 } else { scale };
    let support = 3.0 * filterscale;
    let ksize = (support.ceil() as usize) * 2 + 1;
    let mut bounds: Vec<(i32, i32)> = Vec::with_capacity(out_size as usize);
    let mut kk_f: Vec<f64> = vec![0.0; out_size as usize * ksize];
    let ss = 1.0 / filterscale;
    for xx in 0..out_size {
        let center = (xx as f64 + 0.5) * scale;
        let mut xmin = (center - support + 0.5) as i32;
        if xmin < 0 {
            xmin = 0;
        }
        let mut xmax = (center + support + 0.5) as i32;
        if xmax > in_size {
            xmax = in_size;
        }
        let count = (xmax - xmin) as usize;
        let base = xx as usize * ksize;
        let mut ww = 0.0f64;
        for x in 0..count {
            let w = lanczos_filter((x as f64 + xmin as f64 - center + 0.5) * ss);
            kk_f[base + x] = w;
            ww += w;
        }
        if ww != 0.0 {
            for x in 0..count {
                kk_f[base + x] /= ww;
            }
        }
        bounds.push((xmin, count as i32));
    }
    let mut kk: Vec<i32> = vec![0; kk_f.len()];
    let one = (1i64 << RESAMPLE_PRECISION_BITS) as f64;
    for (i, &w) in kk_f.iter().enumerate() {
        let v = w * one;
        kk[i] = if w < 0.0 { (v - 0.5) as i32 } else { (v + 0.5) as i32 };
    }
    ResampleCoeffs { bounds, kk, ksize }
}

#[inline]
fn clip8_resample(v: i64) -> u8 {
    (v >> RESAMPLE_PRECISION_BITS).clamp(0, 255) as u8
}

fn resize_rgb(image: &RgbImage, scale: i64) -> RgbImage {
    if scale == 1 {
        return image.clone();
    }
    let in_w = image.width() as i32;
    let in_h = image.height() as i32;
    let out_w = (in_w * scale as i32).max(1);
    let out_h = (in_h * scale as i32).max(1);
    let hc = precompute_coeffs(in_w, out_w);
    let vc = precompute_coeffs(in_h, out_h);
    let src = image.as_raw();
    let ybox_first = vc.bounds[0].0;
    let (last_ymin, last_count) = vc.bounds[(out_h - 1) as usize];
    let ybox_last = last_ymin + last_count;
    let temp_h = (ybox_last - ybox_first).max(0) as usize;
    let out_w_usize = out_w as usize;
    let mut temp: Vec<u8> = vec![0; out_w_usize * temp_h * 3];
    let half = 1i64 << (RESAMPLE_PRECISION_BITS - 1);
    let in_w_usize = in_w as usize;
    for row in 0..temp_h {
        let src_y = ybox_first as usize + row;
        for xx in 0..out_w_usize {
            let (xmin, count) = hc.bounds[xx];
            let count = count as usize;
            let kbase = xx * hc.ksize;
            let dst = (row * out_w_usize + xx) * 3;
            for ch in 0..3 {
                let mut ss = half;
                for i in 0..count {
                    let px = src[(src_y * in_w_usize + (xmin as usize + i)) * 3 + ch] as i64;
                    ss += px * hc.kk[kbase + i] as i64;
                }
                temp[dst + ch] = clip8_resample(ss);
            }
        }
    }
    let mut out: Vec<u8> = vec![0; out_w_usize * out_h as usize * 3];
    for yy in 0..out_h as usize {
        let (ymin, count) = vc.bounds[yy];
        let ymin = (ymin - ybox_first) as usize;
        let count = count as usize;
        let kbase = yy * vc.ksize;
        for xx in 0..out_w_usize {
            let dst = (yy * out_w_usize + xx) * 3;
            for ch in 0..3 {
                let mut ss = half;
                for i in 0..count {
                    let px = temp[((ymin + i) * out_w_usize + xx) * 3 + ch] as i64;
                    ss += px * vc.kk[kbase + i] as i64;
                }
                out[dst + ch] = clip8_resample(ss);
            }
        }
    }
    RgbImage::from_raw(out_w as u32, out_h as u32, out).unwrap_or_else(|| image.clone())
}

fn mean_u8(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    let sum: u64 = data.iter().map(|v| *v as u64).sum();
    sum as f64 / data.len() as f64
}

/// ImageEnhance.Contrast для L-изображения: blend(mean, image, factor).
fn contrast_enhance(data: &[u8], factor: f64) -> Vec<u8> {
    let m = mean_u8(data);
    let mean = (m + 0.5).floor() as u8;
    data.iter()
        .map(|&b| {
            let v = mean as f64 + factor * (b as f64 - mean as f64);
            let r = (v + 0.5).floor();
            r.clamp(0.0, 255.0) as u8
        })
        .collect()
}

/// ImageFilter.SMOOTH: ядро 3×3 [1,1,1;1,5,1;1,1,1]/13 с повтором краёв.
fn smooth_3x3(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum: u32 = 0;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    let weight = if dx == 0 && dy == 0 { 5 } else { 1 };
                    sum += weight * data[yy * w + xx] as u32;
                }
            }
            out[y * w + x] = ((sum + 6) / 13) as u8;
        }
    }
    out
}

/// ImageEnhance.Sharpness(2.0): blend(SMOOTH(image), image, 2.0).
fn sharpen_2(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let smooth = smooth_3x3(data, w, h);
    data.iter()
        .zip(smooth.iter())
        .map(|(&b, &a)| {
            let v = a as f64 + 2.0 * (b as f64 - a as f64);
            (v + 0.5).floor().clamp(0.0, 255.0) as u8
        })
        .collect()
}

fn binarize(data: &[u8], mean_orig: f64) -> Vec<u8> {
    let threshold = if mean_orig < 100.0 { 118 } else { 128 };
    data.iter().map(|&v| if v > threshold { 255 } else { 0 }).collect()
}

fn pipeline_rgb_gray(image: &RgbImage, scale: i64) -> (Vec<u8>, f64) {
    let resized = resize_rgb(image, scale);
    let gray = rgb_to_gray(&resized);
    let m = mean_u8(&gray);
    (gray, m)
}

pub fn preprocess_for_chat(image: &RgbImage, scale: i64) -> GrayImage {
    let scale = scale.max(1);
    let (gray, mean) = pipeline_rgb_gray(image, scale);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 3.0 } else { 2.0 };
    let enhanced = contrast_enhance(&inverted, factor);
    let (w, h) = (image.width() as usize * scale as usize, image.height() as usize * scale as usize);
    let sharp = sharpen_2(&enhanced, w, h);
    let bin = binarize(&sharp, mean);
    GrayImage::from_raw(w as u32, h as u32, bin).unwrap_or_else(|| GrayImage::new(w as u32, h as u32))
}

pub fn preprocess_for_location(image: &RgbImage, scale: i64) -> GrayImage {
    let scale = scale.max(1);
    let (gray, mean) = pipeline_rgb_gray(image, scale);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 3.5 } else { 2.5 };
    let enhanced = contrast_enhance(&inverted, factor);
    let (w, h) = (image.width() as usize * scale as usize, image.height() as usize * scale as usize);
    let bin = binarize(&enhanced, mean);
    GrayImage::from_raw(w as u32, h as u32, bin).unwrap_or_else(|| GrayImage::new(w as u32, h as u32))
}

/// Похоже ли распознанное на название локации: без `_` (Tesseract часто
/// приклеивает подчёркивания/мусор, когда в кадр попала панель кнопок).
fn location_text_clean(text: &str) -> bool {
    !text.is_empty() && !text.contains('_')
}

/// Оценка кандидата локации: уверенность Tesseract + бонус за чистый текст.
fn location_score(text: &str, confidence: i32) -> i32 {
    confidence.clamp(0, 100) + if location_text_clean(text) { 50 } else { 0 }
}

/// Вертикальные полосы тёмного текста на светлом фоне (результат
/// `preprocess_for_location`): диапазоны `[y0, y1)` подряд идущих строк, где
/// есть тёмные пиксели; полосы ниже `min_height` отбрасываются.
fn text_bands(gray: &GrayImage, min_height: u32) -> Vec<(u32, u32)> {
    let (w, h) = (gray.width(), gray.height());
    let raw = gray.as_raw();
    let mut bands = Vec::new();
    let mut start: Option<u32> = None;
    for y in 0..h {
        let row = (0..w).any(|x| raw[(y * w + x) as usize] < 128);
        match (row, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                if y - s >= min_height {
                    bands.push((s, y));
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        if h - s >= min_height {
            bands.push((s, h));
        }
    }
    bands
}

/// Кандидаты для повторного OCR локации: кропы исходной картинки по отдельным
/// текстовым полосам (название локации, панель кнопок/иконок под ним),
/// с запасом 2 px и без захвата соседних полос. Вся область целиком уже
/// пробовалась первым проходом и сюда не попадает.
fn location_band_crops(image: &RgbImage, prep: &GrayImage, scale: u32) -> Vec<(u32, u32)> {
    let scale = scale.max(1);
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 || prep.width() == 0 || prep.height() == 0 {
        return Vec::new();
    }
    let bands = text_bands(prep, (2 * scale).max(4));
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (i, &(p0, p1)) in bands.iter().enumerate() {
        // Полоса, занимающая всю высоту, — это вся область: её уже пробовали.
        if p0 <= scale / 2 && prep.height().saturating_sub(p1) <= scale / 2 {
            continue;
        }
        let mut top = (p0 / scale).saturating_sub(2);
        let mut bottom = ((p1 + scale - 1) / scale + 2).min(h);
        if i > 0 {
            top = top.max((bands[i - 1].1 + scale - 1) / scale);
        }
        if i + 1 < bands.len() {
            bottom = bottom.min(bands[i + 1].0 / scale);
        }
        if bottom <= top || bottom - top < 4 || (top == 0 && bottom == h) {
            continue;
        }
        if !out.contains(&(top, bottom)) {
            out.push((top, bottom));
        }
    }
    out.truncate(3);
    out
}

/// Порог Оцу по гистограмме яркости (0..=255).
fn otsu_threshold(data: &[u8]) -> u8 {
    if data.is_empty() {
        return 128;
    }
    let mut hist = [0u32; 256];
    for &v in data {
        hist[v as usize] += 1;
    }
    let total = data.len() as f64;
    let sum_all: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &count)| i as f64 * count as f64)
        .sum();
    let mut sum_b = 0.0;
    let mut w_b = 0.0;
    let mut best_t = 128usize;
    let mut best_var = -1.0;
    for (t, &count) in hist.iter().enumerate() {
        w_b += count as f64;
        if w_b <= 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f <= 0.0 {
            break;
        }
        sum_b += t as f64 * count as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let var = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if var > best_var {
            best_var = var;
            best_t = t;
        }
    }
    best_t as u8
}

/// Связные компоненты «светлых» пикселей (яркость > threshold): bbox и площадь.
fn bright_components(gray: &[u8], w: usize, h: usize, threshold: u8) -> Vec<(usize, usize, usize, usize, usize)> {
    let mut seen = vec![false; w * h];
    let mut comps = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if seen[start] || gray[start] <= threshold {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut x0, mut y0, mut x1, mut y1, mut area) = (w, h, 0usize, 0usize, 0usize);
        while let Some(idx) = stack.pop() {
            let x = idx % w;
            let y = idx / w;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            area += 1;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let ni = ny as usize * w + nx as usize;
                    if !seen[ni] && gray[ni] > threshold {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        comps.push((x0, y0, x1, y1, area));
    }
    comps
}

/// Обрезает область ника до текста: убирает рамку/линию снизу и шум по краям,
/// чтобы Tesseract не читал `_Гаубиа___` из рамки и фона.
fn crop_character_text(image: &RgbImage) -> RgbImage {
    let w = image.width() as usize;
    let h = image.height() as usize;
    if w == 0 || h == 0 {
        return image.clone();
    }
    let gray = rgb_to_gray(image);
    let thr = otsu_threshold(&gray);
    let comps = bright_components(&gray, w, h, thr);
    let mut bbox: Option<(usize, usize, usize, usize)> = None;
    for (x0, y0, x1, y1, area) in comps {
        let cw = x1 - x0 + 1;
        let chh = y1 - y0 + 1;
        if area < 3 || chh < 3 {
            continue;
        }
        if cw * chh > w * h * 3 / 4 {
            continue;
        }
        // Горизонтальная линия рамки/подчёркивание.
        if chh <= 3 && cw >= (w / 2).max(8) {
            continue;
        }
        if cw >= w * 3 / 4 && chh <= 5 {
            continue;
        }
        if cw > chh * 6 {
            continue;
        }
        let touches_lr = x0 == 0 || x1 + 1 == w;
        if touches_lr && chh <= (h / 4).max(3) {
            continue;
        }
        if y1 + 1 == h && chh <= (h / 4).max(3) {
            continue;
        }
        match &mut bbox {
            Some(b) => {
                b.0 = b.0.min(x0);
                b.1 = b.1.min(y0);
                b.2 = b.2.max(x1);
                b.3 = b.3.max(y1);
            }
            None => bbox = Some((x0, y0, x1, y1)),
        }
    }
    let Some((x0, y0, x1, y1)) = bbox else {
        return image.clone();
    };
    let margin = 2usize.max(h / 16);
    let left = x0.saturating_sub(margin);
    let top = y0.saturating_sub(margin);
    let right = (x1 + 1 + margin).min(w);
    let bottom = (y1 + 1 + margin).min(h);
    if right <= left || bottom <= top {
        return image.clone();
    }
    image::imageops::crop_imm(image, left as u32, top as u32, (right - left) as u32, (bottom - top) as u32).to_image()
}

/// Увеличивает вырезку ника до высоты ~72 px (масштаб 3–6x, LANCZOS).
fn upscale_character(cropped: &RgbImage) -> RgbImage {
    let h = cropped.height().max(1) as i64;
    let scale = ((72 + h - 1) / h).clamp(3, 6);
    resize_rgb(cropped, scale)
}

fn pad_gray(data: Vec<u8>, w: u32, h: u32, pad: u32, fill: u8) -> GrayImage {
    let mut out = GrayImage::from_pixel(w + pad * 2, h + pad * 2, image::Luma([fill]));
    for y in 0..h {
        for x in 0..w {
            out.put_pixel(x + pad, y + pad, image::Luma([data[(y * w + x) as usize]]));
        }
    }
    out
}

/// Вариант 1: обрезка текста + Otsu-бинаризация (тёмный текст на белом).
pub fn preprocess_for_character_binary(image: &RgbImage) -> GrayImage {
    let up = upscale_character(&crop_character_text(image));
    let (w, h) = (up.width(), up.height());
    let gray = rgb_to_gray(&up);
    let mean = mean_u8(&gray);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 2.8 } else { 3.2 };
    let enhanced = contrast_enhance(&inverted, factor);
    let t = otsu_threshold(&enhanced).clamp(30, 225);
    let bin: Vec<u8> = enhanced.iter().map(|&v| if v > t { 255 } else { 0 }).collect();
    pad_gray(bin, w, h, 12, 255)
}

/// Вариант 2: обрезка текста + серый контраст без жёсткой бинаризации
/// (Tesseract LSTM лучше читает антиалиасинг букв вроде «ц»).
pub fn preprocess_for_character_gray(image: &RgbImage) -> GrayImage {
    let up = upscale_character(&crop_character_text(image));
    let (w, h) = (up.width(), up.height());
    let gray = rgb_to_gray(&up);
    let mean = mean_u8(&gray);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 2.2 } else { 2.6 };
    let enhanced = contrast_enhance(&inverted, factor);
    pad_gray(enhanced, w, h, 12, 255)
}

/// Вариант 3 (запасной): исходная область без обрезки, масштаб ≥3x, Otsu.
pub fn preprocess_for_character_fallback(image: &RgbImage, scale: i64) -> GrayImage {
    let scale = scale.max(3);
    let (gray, mean) = pipeline_rgb_gray(image, scale);
    let (w, h) = (image.width() as u32 * scale as u32, image.height() as u32 * scale as u32);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 3.0 } else { 3.5 };
    let enhanced = contrast_enhance(&inverted, factor);
    let t = otsu_threshold(&enhanced).clamp(30, 225);
    let bin: Vec<u8> = enhanced.iter().map(|&v| if v > t { 255 } else { 0 }).collect();
    pad_gray(bin, w, h, 12, 255)
}

pub fn split_bands(image: &GrayImage, parts: usize) -> Vec<(usize, usize)> {
    let w = image.width() as usize;
    let h = image.height() as usize;
    if w == 0 || h == 0 {
        return vec![(0, h)];
    }
    let parts = parts.max(1).min((h / 60).max(1));
    if parts <= 1 {
        return vec![(0, h)];
    }
    let raw = image.as_raw();
    // point(v<128 -> 255 else 0), затем resize((1,h), BOX): среднее по строке.
    let mut prof: Vec<u8> = Vec::with_capacity(h);
    for y in 0..h {
        let row = &raw[y * w..(y + 1) * w];
        let dark = row.iter().filter(|&&v| v < 128).count();
        let value = ((dark as u64 * 255 + (w as u64) / 2) / w as u64) as u8;
        prof.push(value);
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (y, &value) in prof.iter().enumerate() {
        let low = value <= 12;
        if low && start.is_none() {
            start = Some(y);
        } else if !low {
            if let Some(s) = start {
                if y >= s + 6 {
                    runs.push((s, y - 1));
                }
            }
            start = None;
        }
    }
    if let Some(s) = start {
        if h >= s + 6 {
            runs.push((s, h - 1));
        }
    }
    let mut cuts: Vec<usize> = vec![0];
    for i in 1..parts {
        let target = h as f64 * i as f64 / parts as f64;
        let mut near: Vec<(f64, usize)> = Vec::new();
        for &(a, b) in &runs {
            let center = (a + b) / 2;
            let dist = (center as f64 - target).abs();
            if a > cuts[cuts.len() - 1] + 4 && dist <= h as f64 / (parts as f64 * 2.0) {
                near.push((dist, center));
            }
        }
        if let Some((_, center)) = near.into_iter().min_by(|x, y| x.0.partial_cmp(&y.0).unwrap().then(x.1.cmp(&y.1))) {
            cuts.push(center);
        }
    }
    cuts.push(h);
    if cuts.len() <= 2 {
        return vec![(0, h)];
    }
    (0..cuts.len() - 1).map(|i| (cuts[i], cuts[i + 1])).collect()
}

// ---------------------------------------------------------------------------
// Пул воркеров Tesseract
// ---------------------------------------------------------------------------

#[cfg(windows)]
struct Job {
    image: GrayImage,
    psm: u32,
    resp: Sender<Result<OcrChunk, String>>,
}

#[cfg(windows)]
struct Worker {
    tx: Sender<Job>,
    handle: Option<JoinHandle<()>>,
}

#[cfg(windows)]
struct OcrPool {
    lib: Arc<ffi::TessLib>,
    tessdata: Vec<u8>,
    lang: Vec<u8>,
    workers: Vec<Worker>,
    next: usize,
}

#[cfg(windows)]
impl OcrPool {
    fn spawn_worker(lib: Arc<ffi::TessLib>, tessdata: Vec<u8>, lang: Vec<u8>) -> Worker {
        let (tx, rx) = mpsc::channel::<Job>();
        let handle = std::thread::Builder::new()
            .name("ocr-worker".to_string())
            .spawn(move || {
                let api = TessApi::new(lib, &tessdata, &lang);
                match api {
                    Ok(api) => {
                        while let Ok(job) = rx.recv() {
                            let res = api.recognize_gray(&job.image, job.psm);
                            let _ = job.resp.send(res);
                        }
                    }
                    Err(err) => {
                        while let Ok(job) = rx.recv() {
                            let _ = job.resp.send(Err(err.clone()));
                        }
                    }
                }
            })
            .ok();
        Worker { tx, handle }
    }

    fn new(lib: Arc<ffi::TessLib>, tessdata: Vec<u8>, lang: Vec<u8>, initial: usize) -> Result<Self, String> {
        let mut pool = Self { lib, tessdata, lang, workers: Vec::new(), next: 0 };
        pool.resize(initial.max(1), true)?;
        Ok(pool)
    }

    fn workers_count(&self) -> usize {
        self.workers.len()
    }

    /// resize(..., warmup): при старте (warmup=true) сразу проверяем воркеров
    /// распознаванием пустого кадра; при auto-росте (warmup=false) новые
    /// воркеры инициализируются в своих потоках, не блокируя цикл движка.
    fn resize(&mut self, target: usize, warmup: bool) -> Result<(), String> {
        let target = target.clamp(1, MAX_OCR_WORKERS);
        if target > self.workers.len() {
            let start = self.workers.len();
            for _ in start..target {
                self.workers.push(Self::spawn_worker(self.lib.clone(), self.tessdata.clone(), self.lang.clone()));
            }
            if warmup {
                let blank = GrayImage::from_pixel(8, 8, image::Luma([255]));
                for idx in start..target {
                    self.recognize_on(idx, &blank, CHAT_PSM)?;
                }
            }
        } else if target < self.workers.len() {
            let removed: Vec<Worker> = self.workers.drain(target..).collect();
            for mut w in removed {
                drop(w.tx);
                if let Some(handle) = w.handle.take() {
                    let _ = handle.join();
                }
            }
            if self.next >= self.workers.len() {
                self.next = 0;
            }
        }
        Ok(())
    }

    fn recognize_on(&mut self, idx: usize, image: &GrayImage, psm: u32) -> Result<OcrChunk, String> {
        let (tx, rx) = mpsc::channel();
        let worker = self.workers.get(idx).ok_or_else(|| "нет OCR-воркера".to_string())?;
        worker
            .tx
            .send(Job { image: image.clone(), psm, resp: tx })
            .map_err(|_| "OCR-воркер остановлен".to_string())?;
        rx.recv().map_err(|_| "OCR-воркер не ответил".to_string())?
    }

    fn pick_worker(&mut self) -> usize {
        let idx = self.next % self.workers.len().max(1);
        self.next = (idx + 1) % self.workers.len().max(1);
        idx
    }

    fn recognize_line(&mut self, image: &GrayImage, psm: u32) -> Result<OcrChunk, String> {
        let idx = self.pick_worker();
        self.recognize_on(idx, image, psm)
    }

    /// Распознаёт кадр чата (по полосам) и возвращает строки с bbox,
    /// переведёнными в координаты исходного кадра (`scale` — масштаб предобработки).
    fn recognize_chat(&mut self, image: &GrayImage, scale: i64) -> Result<ChatRecognition, String> {
        let workers = self.workers.len().max(1);
        let bands = split_bands(image, workers);
        let mut chunks: Vec<(OcrChunk, i32)> = Vec::new();
        if bands.len() <= 1 {
            let chunk = self.recognize_line(image, CHAT_PSM)?;
            chunks.push((chunk, 0));
        } else {
            let mut receivers = Vec::new();
            for (i, (y0, y1)) in bands.iter().enumerate() {
                let band = image::imageops::crop_imm(image, 0, *y0 as u32, image.width(), (*y1 - *y0) as u32).to_image();
                let worker_idx = (self.next + i) % self.workers.len();
                let (tx, rx) = mpsc::channel();
                self.workers[worker_idx]
                    .tx
                    .send(Job { image: band, psm: CHAT_PSM, resp: tx })
                    .map_err(|_| "OCR-воркер остановлен".to_string())?;
                receivers.push((rx, *y0 as i32));
            }
            self.next = (self.next + bands.len()) % self.workers.len();
            for (rx, y0) in receivers {
                let chunk = rx.recv().map_err(|_| "OCR-воркер не ответил".to_string())??;
                chunks.push((chunk, y0));
            }
        }
        let mut text_chunks: Vec<String> = Vec::new();
        let mut lines: Vec<(String, Option<OcrLineBox>)> = Vec::new();
        for (chunk, band_y0) in chunks {
            let trimmed = chunk.text.trim_matches(|c: char| matches!(c, '\u{0c}' | '\r' | '\n' | ' '));
            if trimmed.is_empty() {
                continue;
            }
            let text_lines: Vec<&str> = trimmed
                .split('\n')
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            if text_lines.is_empty() {
                continue;
            }
            // bbox валидны только если Tesseract вернул столько же строк hOCR,
            // сколько непустых строк текста; иначе слоты не определяем.
            let aligned = chunk.boxes.len() == text_lines.len();
            let boxes: Vec<OcrLineBox> = chunk.boxes.iter().map(|b| b.to_source(scale, band_y0)).collect();
            for (i, line) in text_lines.iter().enumerate() {
                lines.push((line.to_string(), if aligned { boxes.get(i).copied() } else { None }));
            }
            text_chunks.push(text_lines.join("\n"));
        }
        Ok(ChatRecognition { text: text_chunks.join("\n"), lines })
    }
}

// ---------------------------------------------------------------------------
// OCREngine
// ---------------------------------------------------------------------------

fn re_clean() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\w\s\-]").unwrap())
}

fn re_spaces() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

pub struct OcrEngine {
    pub lang: String,
    pub scale: i64,
    pub workers_setting: WorkersSetting,
    #[cfg(windows)]
    pool: OcrePoolHolder,
    pub runs: u64,
    pub failures: u64,
    pub last_ms: i64,
    last_success: Option<Instant>,
    last_chat_ms: i64,
    last_boost: Option<Instant>,
    drop_times: VecDeque<Instant>,
    pub tessdata_dir: PathBuf,
}

#[cfg(windows)]
struct OcrePoolHolder {
    pool: OcrPool,
}

#[cfg(windows)]
impl OcrEngine {
    pub fn new(paths: &Paths, lang: &str, scale: i64, workers: &Value) -> Result<Self, String> {
        let setting = normalize_workers(Some(workers));
        let (tess_dir, tessdata) = find_tesseract(paths)?;
        let started = Instant::now();
        let dll = tess_dir.join("libtesseract-5.dll");
        let lib = ffi::TessLib::load(&dll)?;
        let short = ffi::short_path(&tessdata);
        let tessdata_bytes = short.into_bytes();
        let lang_bytes = lang.as_bytes().to_vec();
        let initial = setting.fixed_workers();
        let pool = OcrPool::new(lib, tessdata_bytes, lang_bytes, initial)?;
        let mode = if setting.is_auto() { "auto".to_string() } else { format!("fixed {}", initial) };
        super::log_info(
            "ocr",
            &format!(
                "OCR: libtesseract ({}), язык {}, масштаб {}x, работников {} ({}), запуск {} мс",
                tess_dir.display(), lang, scale, initial, mode, started.elapsed().as_millis()
            ),
        );
        Ok(Self {
            lang: lang.to_string(),
            scale,
            workers_setting: setting,
            pool: OcrePoolHolder { pool },
            runs: 0,
            failures: 0,
            last_ms: 0,
            last_success: None,
            last_chat_ms: 0,
            last_boost: None,
            drop_times: VecDeque::new(),
            tessdata_dir: tessdata,
        })
    }

    pub fn current_workers(&self) -> usize {
        self.pool.pool.workers_count()
    }

    pub fn close(&mut self) {
        let empty: Vec<Worker> = self.pool.pool.workers.drain(..).collect();
        for mut w in empty {
            drop(w.tx);
            if let Some(handle) = w.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn recent_drops(&mut self, now: Instant) -> usize {
        let cutoff = now.checked_sub(Duration::from_secs_f64(AUTO_DROP_WINDOW_S));
        while let Some(front) = self.drop_times.front() {
            if cutoff.map(|c| *front < c).unwrap_or(false) {
                self.drop_times.pop_front();
            } else {
                break;
            }
        }
        self.drop_times.len()
    }

    pub fn note_drops(&mut self, count: usize) {
        if !self.workers_setting.is_auto() || count == 0 {
            return;
        }
        let now = Instant::now();
        for _ in 0..count.min(64) {
            self.drop_times.push_back(now);
        }
        let _ = self.recent_drops(now);
    }

    fn apply_auto_workers(&mut self, bands: usize, now: Instant) {
        if !self.workers_setting.is_auto() {
            return;
        }
        let current = self.current_workers();
        let drops = self.recent_drops(now);
        let (target, reason) = select_workers(self.workers_setting, current, bands, self.last_chat_ms, drops);
        if reason.is_empty() {
            return;
        }
        if target != current {
            super::log_info("ocr", &format!("OCR: работников {} -> {} ({})", current, target, reason));
            if let Err(err) = self.pool.pool.resize(target, false) {
                super::log_warn("ocr", &format!("OCR: не удалось изменить число работников: {}", err));
            }
        }
        self.last_boost = Some(now);
    }

    pub fn maintain(&mut self, now: Option<Instant>) {
        if !self.workers_setting.is_auto() {
            return;
        }
        let workers = self.current_workers();
        if workers <= 1 {
            return;
        }
        let now = now.unwrap_or_else(Instant::now);
        let Some(boost) = self.last_boost else { return };
        if now.saturating_duration_since(boost).as_secs_f64() >= AUTO_COOLDOWN_S {
            super::log_info(
                "ocr",
                &format!(
                    "OCR: работников {} -> 1 (без повышающих сигналов {} с)",
                    workers, now.saturating_duration_since(boost).as_secs()
                ),
            );
            let _ = self.pool.pool.resize(1, false);
            self.last_boost = None;
        }
    }

    fn recognize_chat_prepared(&mut self, image: &GrayImage) -> Result<ChatRecognition, String> {
        self.pool.pool.recognize_chat(image, self.scale)
    }

    fn recognize_line_prepared(&mut self, image: &GrayImage) -> Result<OcrChunk, String> {
        self.pool.pool.recognize_line(image, LINE_PSM)
    }

    /// Распознаёт строки чата (фильтр > 5 символов) и сохраняет их bbox в
    /// координатах исходного кадра (для определения слотов).
    fn read_chat_lines_raw(&mut self, image: &RgbImage) -> Vec<(String, Option<OcrLineBox>)> {
        let started = Instant::now();
        let now = Instant::now();
        let prep = preprocess_for_chat(image, self.scale);
        if self.workers_setting.is_auto() {
            let bands = split_bands(&prep, MAX_OCR_WORKERS).len();
            self.apply_auto_workers(bands, now);
        }
        let mut recognized: Vec<(String, Option<OcrLineBox>)> = Vec::new();
        match self.recognize_chat_prepared(&prep) {
            Ok(rec) => {
                self.runs += 1;
                self.last_success = Some(Instant::now());
                recognized = rec.lines;
            }
            Err(err) => {
                self.failures += 1;
                super::log_warn("ocr", &format!("Ошибка OCR: {}", err));
            }
        }
        self.last_ms = started.elapsed().as_millis() as i64;
        self.last_chat_ms = self.last_ms;
        let index = super::trace_next_frame();
        if super::trace_enabled() {
            super::trace_write(&format!(
                "OCR#{} мс={} сырых строк={}",
                index,
                self.last_ms,
                recognized.len()
            ));
        }
        let mut lines = Vec::new();
        for (line, rect) in recognized {
            if line.chars().count() > 5 {
                lines.push((line.clone(), rect));
                if super::trace_enabled() {
                    super::trace_write(&format!("  + \"{}\"", line));
                }
            } else if super::trace_enabled() {
                super::trace_write(&format!("  ! отброшено (<6 символов): \"{}\"", line));
            }
        }
        if super::trace_enabled() {
            super::trace_write(&format!("  итого строк для парсера: {}", lines.len()));
        }
        lines
    }

    /// Строки чата без определения слотов (опыт/локации и совместимость).
    pub fn read_chat_lines(&mut self, image: &RgbImage) -> Vec<String> {
        self.read_chat_lines_raw(image).into_iter().map(|(line, _)| line).collect()
    }

    /// Строки чата с определением слотов: `(строка, слоты 0..3, неуверенно)`.
    /// Иконки ищутся только в строках «Получен предмет» с известным bbox.
    pub fn read_chat_lines_with_slots(&mut self, image: &RgbImage) -> Vec<(String, i64, bool)> {
        let raw = self.read_chat_lines_raw(image);
        raw.into_iter()
            .map(|(line, rect)| {
                if is_item_line(&line) {
                    if let Some(rect) = rect {
                        let m = super::slots::detect_slot_icons(image, (rect.x0, rect.y0, rect.x1, rect.y1));
                        return (line, m.count, m.uncertain);
                    }
                }
                (line, 0, false)
            })
            .collect()
    }

    pub fn read_line(&mut self, image: &RgbImage) -> Option<String> {
        let started = Instant::now();
        let prep = preprocess_for_location(image, 3);
        let first = self.recognize_location_line(&prep);
        if let Some((text, _)) = &first {
            if location_text_clean(text) {
                self.last_ms = started.elapsed().as_millis() as i64;
                return Some(text.clone());
            }
        }
        // Если в область попала нижняя панель (кнопки/иконки под названием),
        // Tesseract PSM 7 на всей картинке может вернуть пусто или мусор с `_`.
        // Пробуем отдельные текстовые полосы и берём лучший результат.
        let mut best: Option<(String, i32)> = None;
        for (y0, y1) in location_band_crops(image, &prep, 3) {
            let crop = image::imageops::crop_imm(image, 0, y0, image.width(), y1 - y0).to_image();
            let band_prep = preprocess_for_location(&crop, 3);
            if let Some((text, conf)) = self.recognize_location_line(&band_prep) {
                let score = location_score(&text, conf);
                if best.as_ref().map_or(true, |(_, bs)| score > *bs) {
                    best = Some((text, score));
                }
            }
        }
        self.last_ms = started.elapsed().as_millis() as i64;
        match (first, best) {
            (Some((ft, fc)), Some((bt, bs))) => {
                if location_score(&ft, fc) >= bs { Some(ft) } else { Some(bt) }
            }
            (Some((ft, _)), None) => Some(ft),
            (None, Some((bt, _))) => Some(bt),
            (None, None) => None,
        }
    }

    fn recognize_location_line(&mut self, prep: &GrayImage) -> Option<(String, i32)> {
        match self.recognize_line_prepared(prep) {
            Ok(t) => {
                self.runs += 1;
                self.last_success = Some(Instant::now());
                let cleaned = re_clean().replace_all(&t.text, "");
                let cleaned = re_spaces().replace_all(&cleaned, " ").trim().to_string();
                if cleaned.is_empty() { None } else { Some((cleaned, t.confidence)) }
            }
            Err(err) => {
                self.failures += 1;
                super::log_warn("ocr", &format!("Ошибка OCR: {}", err));
                None
            }
        }
    }

    /// OCR ника персонажа: три варианта предобработки (обрезка текста + Otsu,
    /// обрезка + серый контраст, запасной без обрезки), оценка уверенности
    /// Tesseract и сопоставление со справочником ников `engine.character_nicknames`.
    pub fn read_character(&mut self, image: &RgbImage, nicknames: &[String]) -> Option<String> {
        let started = Instant::now();
        let variants = [
            preprocess_for_character_binary(image),
            preprocess_for_character_gray(image),
            preprocess_for_character_fallback(image, self.scale),
        ];
        let mut candidates: Vec<(String, i32)> = Vec::new();
        for (idx, prep) in variants.iter().enumerate() {
            if idx == 2 && !candidates.is_empty() {
                break;
            }
            let chunk = match self.recognize_line_prepared(prep) {
                Ok(chunk) => {
                    self.runs += 1;
                    self.last_success = Some(Instant::now());
                    chunk
                }
                Err(err) => {
                    self.failures += 1;
                    super::log_warn("ocr", &format!("Ошибка OCR: {}", err));
                    continue;
                }
            };
            let raw = chunk.text.trim();
            let Some(cleaned) = clean_character(raw) else {
                continue;
            };
            let conf = chunk.confidence.clamp(0, 100);
            if let Some((dict_nick, similarity)) = match_character_dictionary(&cleaned, nicknames) {
                let score = 1000 + (similarity * 100.0) as i32 + conf / 2;
                if similarity >= 0.999 {
                    self.last_ms = started.elapsed().as_millis() as i64;
                    return Some(dict_nick);
                }
                candidates.push((dict_nick, score));
            } else {
                let alnum = cleaned.chars().filter(|c| c.is_alphanumeric()).count() as i32;
                candidates.push((cleaned.clone(), conf + alnum * 2));
                // Два варианта подряд дали один и тот же ник — он стабилен.
                if idx >= 1 && candidates.iter().filter(|(n, _)| same_character(n, &cleaned)).count() >= 2 {
                    self.last_ms = started.elapsed().as_millis() as i64;
                    return Some(cleaned);
                }
            }
        }
        self.last_ms = started.elapsed().as_millis() as i64;
        candidates.into_iter().max_by_key(|(_, score)| *score).map(|(nick, _)| nick)
    }

    pub fn lag_seconds(&self) -> i64 {
        match self.last_success {
            None => 0,
            Some(ts) => ts.elapsed().as_secs() as i64,
        }
    }

    pub fn metrics(&self) -> Value {
        serde_json::json!({
            "runs": self.runs,
            "failures": self.failures,
            "last_ms": self.last_ms,
            "lag": self.lag_seconds(),
        })
    }
}

#[cfg(windows)]
fn find_tesseract(paths: &Paths) -> Result<(PathBuf, PathBuf), String> {
    let mut candidates: Vec<PathBuf> = paths.resource_dirs.iter().map(|d| d.join("Tesseract-OCR")).collect();
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join("Tesseract-OCR"));
    }
    if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(pf86).join("Tesseract-OCR"));
    }
    for dir in &candidates {
        if dir.join("libtesseract-5.dll").is_file() && dir.join("tessdata").is_dir() {
            return Ok((dir.clone(), dir.join("tessdata")));
        }
    }
    Err(format!(
        "Tesseract не найден. Положите папку Tesseract-OCR (libtesseract-5.dll + tessdata) рядом с программой (искали: {})",
        candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; ")
    ))
}

#[cfg(not(windows))]
impl OcrEngine {
    pub fn new(_paths: &Paths, _lang: &str, _scale: i64, _workers: &Value) -> Result<Self, String> {
        Err("OCR поддерживается только на Windows".to_string())
    }
    pub fn current_workers(&self) -> usize { 1 }
    pub fn close(&mut self) {}
    pub fn note_drops(&mut self, _count: usize) {}
    pub fn maintain(&mut self, _now: Option<Instant>) {}
    pub fn read_chat_lines(&mut self, _image: &RgbImage) -> Vec<String> { Vec::new() }
    pub fn read_chat_lines_with_slots(&mut self, _image: &RgbImage) -> Vec<(String, i64, bool)> { Vec::new() }
    pub fn read_line(&mut self, _image: &RgbImage) -> Option<String> { None }
    pub fn read_character(&mut self, _image: &RgbImage, _nicknames: &[String]) -> Option<String> { None }
    pub fn lag_seconds(&self) -> i64 { 0 }
    pub fn metrics(&self) -> Value { serde_json::json!({"runs":0,"failures":0,"last_ms":0,"lag":0}) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_normalize() {
        assert_eq!(normalize_workers(Some(&serde_json::json!("auto"))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!(" 3 "))), WorkersSetting::Fixed(3));
        assert_eq!(normalize_workers(Some(&serde_json::json!(2.0))), WorkersSetting::Fixed(2));
        assert_eq!(normalize_workers(Some(&serde_json::json!(0))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!(true))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!(6))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!("abc"))), WorkersSetting::Auto);
    }

    #[test]
    fn workers_select() {
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 3, 150, 0), (3, "медленно 150 мс".to_string()));
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 1, 150, 5), (1, String::new()));
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 5, 50, 3), (5, "дропы 3/5 с".to_string()));
        assert_eq!(select_workers(WorkersSetting::Fixed(2), 1, 5, 200, 9), (2, String::new()));
    }

    #[test]
    fn hocr_lines_parse_bboxes_in_order() {
        let hocr = r#"<div class='ocr_page' title='image "x.png"; bbox 0 0 700 300'>
<span class='ocr_carea' id='block_1_1' title="bbox 0 0 700 300">
 <p class='ocr_par' id='par_1_1' title="bbox 0 0 700 300">
  <span class='ocr_line' id='line_1_1' title="bbox 5 10 400 24; baseline 0.01 -4; x_size 18">
   <span class='ocrx_word' id='word_1_1' title='bbox 5 10 60 24'>22:06:42</span>
  </span>
  <span class='ocr_line' id='line_1_2' title="bbox 5 32 520 46; baseline 0.0 -4">
   <span class='ocrx_word' id='word_1_2' title='bbox 5 32 60 46'>22:06:43</span>
  </span>
 </p>
</span>
</div>"#;
        let boxes = parse_hocr_lines(hocr);
        assert_eq!(
            boxes,
            vec![
                OcrLineBox { x0: 5, y0: 10, x1: 400, y1: 24 },
                OcrLineBox { x0: 5, y0: 32, x1: 520, y1: 46 },
            ]
        );
        assert!(parse_hocr_lines("").is_empty());
        assert!(parse_hocr_lines("<span class='ocr_line' title='bbox 1 2'>").is_empty());
        // Порядок документа сохраняется (не пересортировывается по y): bbox идут
        // параллельно строкам UTF8-текста Tesseract.
        let reversed = r#"<span class='ocr_line' title="bbox 0 50 100 64"></span>
<span class='ocr_line' title="bbox 0 10 100 24"></span>"#;
        let order = parse_hocr_lines(reversed);
        assert_eq!(order.len(), 2);
        assert_eq!(order[0].y0, 50);
        assert_eq!(order[1].y0, 10);
        // Координаты предобработки (scale=2, полоса с y=100) → исходный кадр.
        assert_eq!(
            OcrLineBox { x0: 10, y0: 20, x1: 400, y1: 60 }.to_source(2, 100),
            OcrLineBox { x0: 5, y0: 60, x1: 200, y1: 80 }
        );
    }

    #[test]
    fn item_line_detection() {
        assert!(is_item_line("22:06:42 Получен предмет: Боевой велингский термоблокатор"));
        assert!(is_item_line("получен предмет: Белая глина"));
        assert!(!is_item_line("22:06:30 Пещерный Гнусмас погибает."));
        assert!(!is_item_line("22:06:40 Торговец продал: Зеленая трава"));
        assert!(!is_item_line("22:06:42 Получено опыта: 14."));
    }

    #[test]
    fn text_bands_split_location_and_bottom_panel() {
        // 10×30: строка названия в строках 6..12 и панель кнопок в 20..30.
        let mut raw = vec![255u8; 10 * 30];
        for y in 6..12 {
            for x in 2..8 {
                raw[y * 10 + x] = 0;
            }
        }
        for y in 20..30 {
            for x in 0..10 {
                raw[y * 10 + x] = 0;
            }
        }
        let prep = GrayImage::from_raw(10, 30, raw).unwrap();
        assert_eq!(text_bands(&prep, 4), vec![(6, 12), (20, 30)]);
        // Мелкий шум высотой меньше порога отбрасывается.
        assert!(text_bands(&prep, 13).iter().all(|&(y0, y1)| y1 - y0 >= 13));
        let image = RgbImage::new(10, 10);
        // Полоса названия: 2..4 ± запас 2 → 0..6; панель: 4..10.
        assert_eq!(location_band_crops(&image, &prep, 3), vec![(0, 6), (4, 10)]);
        // Сплошная полоса на всю высоту — это вся область, кандидатов нет.
        let full = GrayImage::from_raw(10, 30, vec![0u8; 300]).unwrap();
        assert!(location_band_crops(&image, &full, 3).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn reads_location_with_bottom_panel() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dist = manifest.parent().unwrap().join("dist").join("LootTrackPortable");
        if !dist.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
            eprintln!("пропуск: нет Tesseract в {}", dist.display());
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "loottrack_ocr_location_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let paths = Paths::new(&dist.to_string_lossy(), Some(&tmp.to_string_lossy()));
        let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &serde_json::json!("1"))
            .expect("OCR с Tesseract из dist");
        let base = image::open(manifest.join("tests/fixtures/engine/ocr_location.png"))
            .unwrap()
            .to_rgb8();
        let (w, h) = (base.width(), base.height());
        // Под названием — панель кнопок/иконок, как в Royal Quest: из-за неё
        // PSM 7 на всей области возвращает пусто (проверка OCR показывала
        // «локация: пусто», хотя область выделена правильно).
        let extra = 12u32;
        let mut img = RgbImage::from_pixel(w, h + extra, image::Rgb([26, 26, 26]));
        image::imageops::overlay(&mut img, &base, 0, 0);
        for x in (0..w).step_by(28) {
            for xx in x..(x + 20).min(w) {
                for yy in h + 3..h + 9 {
                    img.put_pixel(xx, yy, image::Rgb([200, 200, 200]));
                }
            }
        }
        assert_eq!(ocr.read_line(&img).as_deref(), Some("Пещеры голбинов"));
        assert_eq!(ocr.failures, 0);
        ocr.close();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Сквозная проверка распознавания ника через реальный Tesseract на
    /// синтетических фикстурах (шрифт/фон/линия рамки как у плашки ника).
    #[cfg(windows)]
    #[test]
    fn reads_character_with_real_tesseract() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dist = manifest.parent().unwrap().join("dist").join("LootTrackPortable");
        if !dist.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
            eprintln!("пропуск: нет Tesseract в {}", dist.display());
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "loottrack_ocr_nick_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let paths = Paths::new(&dist.to_string_lossy(), Some(&tmp.to_string_lossy()));
        let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &serde_json::json!("1"))
            .expect("OCR с Tesseract из dist");
        let fixture = |name: &str| {
            let path = manifest.join("tests/fixtures/character").join(name);
            image::open(&path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display())).to_rgb8()
        };
        let gaubica = fixture("nick_gaubica.png");
        let old = ocr.read_line(&gaubica);
        let new = ocr.read_character(&gaubica, &[]);
        eprintln!("гаубица: read_line={old:?}, read_character(без справочника)={new:?}");
        let dict = vec![
            "Гаубица".to_string(),
            "ActiveBaby".to_string(),
            "xX_Dark-777_Xx".to_string(),
        ];
        assert_eq!(ocr.read_character(&gaubica, &dict).as_deref(), Some("Гаубица"));
        let specials = fixture("nick_specials.png");
        eprintln!("specials: read_character={:?}", ocr.read_character(&specials, &dict));
        assert_eq!(ocr.read_character(&specials, &dict).as_deref(), Some("xX_Dark-777_Xx"));
        let latin = fixture("nick_latin.png");
        eprintln!("latin: read_character={:?}", ocr.read_character(&latin, &dict));
        assert_eq!(ocr.read_character(&latin, &dict).as_deref(), Some("ActiveBaby"));
        assert!(new.is_some(), "без справочника ник тоже должен читаться");
        ocr.close();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Сквозная проверка на реальных скриншотах пользователя через Tesseract:
    /// hOCR bbox строк + поиск иконок слотов. Пропускается, если рядом нет
    /// собранного Tesseract (dist/LootTrackPortable/Tesseract-OCR).
    #[cfg(windows)]
    #[test]
    fn reads_chat_slots_with_real_tesseract() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dist = manifest.parent().unwrap().join("dist").join("LootTrackPortable");
        if !dist.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
            eprintln!("пропуск: нет Tesseract в {}", dist.display());
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "loottrack_ocr_slots_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let paths = Paths::new(&dist.to_string_lossy(), Some(&tmp.to_string_lossy()));
        let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &serde_json::json!("1"))
            .expect("OCR с Tesseract из dist");
        let fixture = |name: &str| {
            let path = manifest.join("tests/fixtures/slots").join(name);
            image::open(&path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display())).to_rgb8()
        };
        // 1) Полный кадр чата: одна слотовая строка — 1 слот (Боевой велингский термоблокатор).
        let lines1 = ocr.read_chat_lines_with_slots(&fixture("slots_chat_096dc818.png"));
        let slot_lines: Vec<(&str, i64)> = lines1
            .iter()
            .filter(|(_, s, _)| *s > 0)
            .map(|(l, s, _)| (l.as_str(), *s))
            .collect();
        eprintln!("096dc818 строк={} слоты={:?}", lines1.len(), slot_lines);
        assert_eq!(slot_lines.len(), 1, "ровно одна слотовая строка: {:?}", slot_lines);
        assert_eq!(slot_lines[0].1, 1);
        assert!(slot_lines[0].0.to_lowercase().contains("предмет"));
        assert!(lines1.iter().all(|(_, _, unc)| !unc), "нет неуверенных совпадений");
        assert!(lines1.iter().filter(|(l, _, _)| l.to_lowercase().contains("термоблокатор")).all(|(_, s, _)| *s == 1),
            "иконка именно у термоблокатора: {lines1:?}");
        // 2) Фрагмент чата: 3 слота (Видящий истину), 1 слот (Силовая пластина), 0 (Мерцающий мох).
        let lines2 = ocr.read_chat_lines_with_slots(&fixture("slots_chat_4eac5cfc.png"));
        let slot_lines2: Vec<(&str, i64)> = lines2
            .iter()
            .filter(|(_, s, _)| *s > 0)
            .map(|(l, s, _)| (l.as_str(), *s))
            .collect();
        eprintln!("4eac5cfc строк={} слоты={:?}", lines2.len(), slot_lines2);
        let mut counts: Vec<i64> = slot_lines2.iter().map(|(_, s)| *s).collect();
        counts.sort();
        assert_eq!(counts, vec![1, 3], "строки: {:?}", lines2);
        assert!(lines2.iter().all(|(_, _, unc)| !unc), "нет неуверенных: {:?}", lines2);
        let vidyashiy = lines2.iter().find(|(l, _, _)| l.to_lowercase().contains("видящий"));
        assert!(vidyashiy.map(|(_, s, _)| *s) == Some(3), "Видящий истину — 3 слота: {:?}", lines2);
        let plastina = lines2.iter().find(|(l, _, _)| l.to_lowercase().contains("пластина"));
        assert!(plastina.map(|(_, s, _)| *s) == Some(1), "Силовая пластина — 1 слот: {:?}", lines2);
        let moh = lines2.iter().find(|(l, _, _)| l.to_lowercase().contains("мох"));
        assert!(moh.map(|(_, s, _)| *s) == Some(0), "Мерцающий мох — 0 слотов: {:?}", lines2);
        ocr.close();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
===== END FILE: ui-rune/src/engine/ocr.rs =====
