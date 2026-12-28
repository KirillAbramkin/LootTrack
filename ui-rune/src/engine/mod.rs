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
use parser::{ChatParser, Event, ItemEvent, LocationBook, SessionStats, UNKNOWN_LOCATION};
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

pub const DATA_COMMANDS: [&str; 39] = [
    "reset", "save", "set_settings", "reset_settings", "get_settings", "get_prices",
    "get_price_suggestions", "set_price", "delete_price", "get_aliases", "clear_aliases",
    "set_alias", "bind_price", "remove_unknown", "clear_unknown", "get_unknowns",
    "get_sessions", "get_session", "delete_session", "clear_history", "export_backup",
    "export_session", "get_analytics", "get_analytics_full", "export_analytics",
    "get_regions", "reload_regions", "check_regions", "preview_sound", "pick_regions",
    "pause", "resume",
    "get_profiles", "create_profile", "rename_profile", "delete_profile", "switch_profile",
    "get_locations", "clarify_location",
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
    location_pending: bool,
    location_raw: &str,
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
    obj.insert("location_pending".to_string(), json!(location_pending));
    obj.insert("location_raw".to_string(), json!(location_raw));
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
    pub stats: SessionStats,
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
    pub paused_flag: bool,
    pub town_paused: bool,
    pub window_found: bool,
    pub last_ocr: Option<Instant>,
    pub last_loc_scan: Option<Instant>,
    /// Локация не подтверждена по справочнику: сохранение сессии заблокировано
    /// до выбора правильной локации пользователем (или валидного OCR).
    pub location_pending: bool,
    /// Сырой текст OCR последней нераспознанной локации (для подсказки в UI).
    pub location_raw: String,
    pub last_exp_ocr: Option<Instant>,
    pub exp_primed: bool,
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
        if self.location_save_blocked() {
            return Err("локация не подтверждена — уточните локацию перед сменой профиля".to_string());
        }
        let prev_location = self.stats.location.clone();
        let saved = self.try_save()?;
        self.activate_profile_storage(id)?;
        self.profiles.set_active(id)?;
        self.stats.reset();
        // Пустая сессия не блокирует переключение; старое ожидание локации
        // сбрасываем, чтобы баннер не висел в новом профиле.
        self.location_pending = false;
        self.location_raw.clear();
        // Локация не сбрасывается: дропы нового профиля до следующего скана
        // локации не должны попадать в «Неизвестно».
        if prev_location != UNKNOWN_LOCATION {
            self.stats.set_location(&prev_location);
        }
        self.last_loc_scan = None;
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
            paused_flag: false,
            town_paused: false,
            window_found: false,
            last_ocr: None,
            last_loc_scan: None,
            location_pending: false,
            location_raw: String::new(),
            last_exp_ocr: None,
            exp_primed: false,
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
        let snapshot = self.stats.snapshot();
        // Если в сессии уже есть данные, а локация ещё не подтверждена
        // (например, OCR не успел её прочитать) — включаем ожидание уточнения,
        // чтобы UI показал предупреждение и не дал сохранить сессию без локации.
        if self.locations.has_reference()
            && self.stats.location == UNKNOWN_LOCATION
            && !self.location_pending
            && !store::payload_is_empty(&snapshot.to_dict())
        {
            self.location_pending = true;
            self.location_raw.clear();
            log_warn(
                "engine",
                "Локация не подтверждена (в сессии есть данные) — сохранение ждёт подтверждения",
            );
        }
        let last_event = self.stats.last_event().to_string();
        let item_values = self.stats.item_values();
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
            self.location_pending,
            &self.location_raw,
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
        self.last_ocr = None;
        self.last_loc_scan = None;
        self.last_exp_ocr = None;
        self.exp_primed = false;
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

    /// Сессия с данными не может сохраняться, пока локация не подтверждена по
    /// справочнику (pending или «Неизвестно»/не из списка). Пустая сессия не
    /// блокирует reset/save (сохранять нечего).
    pub(crate) fn location_save_blocked(&mut self) -> bool {
        if !self.locations.has_reference() {
            return false;
        }
        let loc_ok = self.locations.canonical(&self.stats.location).is_some();
        if !self.location_pending && loc_ok {
            return false;
        }
        !store::payload_is_empty(&self.stats.snapshot().to_dict())
    }

    /// Запоминает нераспознанную локацию (сырой текст OCR) и переводит движок в
    /// режим ожидания подтверждения; сохранение сессии блокируется.
    fn mark_location_unresolved(&mut self, text: &str) {
        if !self.locations.has_reference() {
            return;
        }
        let cleaned: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let raw: String = cleaned.chars().take(80).collect();
        let changed = !self.location_pending || self.location_raw != raw;
        self.location_pending = true;
        self.location_raw = raw;
        if changed {
            let shown = if self.location_raw.is_empty() {
                "текст не распознан".to_string()
            } else {
                format!("«{}»", self.location_raw)
            };
            log_warn(
                "engine",
                &format!(
                    "Локация не распознана по справочнику: {} — сохранение сессии ждёт подтверждения",
                    shown
                ),
            );
            self.push_stats();
        }
    }

    /// Применяет подтверждённую локацию (из OCR или выбора пользователя),
    /// снимает pending и при необходимости разделяет сессию как при смене локации.
    fn apply_confirmed_location(
        &mut self,
        canonical: String,
        allow_split: bool,
    ) -> Result<(bool, bool), String> {
        let was_pending = self.location_pending;
        let prev = self.stats.location.clone();
        let excluded = self.settings.excluded_locations();
        let split = allow_split
            && prev != UNKNOWN_LOCATION
            && self.locations.canonical(&prev).is_some()
            && Self::should_split_location(&prev, &canonical, self.stats.elapsed(), &excluded);
        let mut saved = false;
        if split {
            // Сначала проверяем, что сохранение разрешено (pending уже снят
            // вызывающим) и не потеряем данные при ошибке записи.
            saved = match self.try_save() {
                Ok(saved) => saved,
                Err(err) => return Err(format!("Не удалось сохранить сессию: {err}")),
            };
            self.store.rotate();
            self.stats.reset();
            self.last_save = Instant::now();
        }
        let changed = if prev == UNKNOWN_LOCATION || split {
            self.stats.confirm_location(&canonical)
        } else if prev != canonical {
            self.stats.set_location(&canonical)
        } else {
            false
        };
        if split {
            let text = if was_pending {
                if saved {
                    "Локация подтверждена — сессия сохранена, начата новая"
                } else {
                    "Локация подтверждена — начата новая сессия"
                }
            } else if saved {
                "Локация завершена — сессия сохранена"
            } else {
                "Новая локация — начата сессия"
            };
            self.notify(text, "ok");
        } else if changed && was_pending {
            self.notify(&format!("Локация подтверждена: {}", canonical), "ok");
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
        self.location_pending = false;
        self.location_raw.clear();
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
            if self.locations.rejected % 10 == 1 {
                log_debug("engine", &format!("Отброшено название локации: {:?}", text));
            }
            self.mark_location_unresolved(&text);
            return;
        };
        // Валидное название из справочника (или fallback без справочника):
        // обычная смена локации; если до этого ждали подтверждения — снимаем pending.
        if let Err(err) = self.apply_confirmed_location(name, true) {
            log_warn(
                "engine",
                &format!("Разделение локации отменено, сессия не сброшена: {err}"),
            );
            self.notify("Не удалось сохранить сессию — данные не сброшены", "warn");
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
        if self.location_save_blocked() {
            log_warn(
                "engine",
                "Сохранение отложено: локация не подтверждена по справочнику",
            );
            return false;
        }
        match self.try_save() {
            Ok(saved) => saved,
            Err(err) => {
                log_warn("engine", &format!("Не удалось сохранить сессию: {}", err));
                false
            }
        }
    }

    fn autosave(&mut self) {
        if self.location_save_blocked() {
            return;
        }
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
            if self.location_save_blocked() {
                self.emit_result(
                    id,
                    false,
                    None,
                    "локация не подтверждена — уточните локацию в панели",
                );
                return;
            }
            let saved = self.save();
            self.emit_result(id, true, Some(json!({"saved": saved})), "");
            return;
        }
        if name == "reset" {
            if self.location_save_blocked() {
                self.emit_result(
                    id,
                    false,
                    None,
                    "локация не подтверждена — уточните локацию перед сбросом сессии",
                );
                return;
            }
            let saved = match self.try_save() {
                Ok(saved) => saved,
                Err(err) => {
                    self.emit_result(id, false, None, &format!("Не удалось сохранить сессию: {err}"));
                    return;
                }
            };
            self.store.rotate();
            self.stats.reset();
            self.location_pending = false;
            self.location_raw.clear();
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
    fn unconfirmed_location_blocks_save_and_clarify_unlocks() {
        let dir = temp_dir("location_clarify");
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
        engine.mark_location_unresolved("Пес Теней");
        assert!(engine.location_pending);
        assert_eq!(engine.location_raw, "Пес Теней");
        assert_eq!(engine.stats.location, UNKNOWN_LOCATION);
        assert!(engine.location_save_blocked());

        // Пока локация не подтверждена — save/reset отклоняются, сессия не теряется.
        engine.handle_command(cmd("save", 1));
        engine.handle_command(cmd("reset", 2));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 1)["ok"], false);
            assert!(result_for(&messages, 1)["error"]
                .as_str()
                .unwrap_or("")
                .contains("локация не подтверждена"));
            assert_eq!(result_for(&messages, 2)["ok"], false);
            assert!(messages.iter().all(|m| m["t"] != "session_saved"));
        }
        assert_eq!(engine.stats.total(), 500, "reset не сбросил сессию");

        // Справочник и подсказки для модалки уточнения.
        let listed = engine
            .router_apply("get_locations", &json!({"raw": "Пес Теней"}))
            .unwrap();
        assert!(listed["locations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "Лес Теней"));
        assert_eq!(listed["suggestions"][0], "Лес Теней");
        // Неверное имя отклоняется, ожидание сохраняется.
        assert!(engine
            .router_apply("clarify_location", &json!({"location": "а ФФ Снк"}))
            .is_err());
        assert!(engine.location_pending);
        // Подтверждение канонической локации снимает блокировку.
        let clarified = engine
            .router_apply("clarify_location", &json!({"location": "лес теней"}))
            .unwrap();
        assert_eq!(clarified["location"], "Лес Теней");
        assert_eq!(clarified["pending"], false);
        assert!(!engine.location_pending);
        assert_eq!(engine.stats.location, "Лес Теней");
        assert!(!engine.location_save_blocked());

        // Теперь сохранение проходит, локация в истории каноническая.
        engine.handle_command(cmd("save", 3));
        {
            let messages = captured.lock().unwrap();
            assert_eq!(result_for(&messages, 3)["ok"], true);
            assert_eq!(result_for(&messages, 3)["data"]["saved"], true);
            assert!(messages.iter().any(|m| m["t"] == "session_saved"));
        }
        let rows = engine.store.history(10);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["location"], "Лес Теней");

        // Валидный OCR тоже снимает ожидание (apply_confirmed_location).
        engine.store.clear_history(true);
        engine.stats.reset();
        engine.mark_location_unresolved("???");
        assert!(engine.location_pending);
        engine
            .apply_confirmed_location("Адамант".to_string(), true)
            .unwrap();
        assert!(!engine.location_pending);
        assert_eq!(engine.stats.location, "Адамант");
        assert!(engine.location_raw.is_empty());

        // Пустая сессия не блокирует reset (сохранять нечего).
        engine.stats.reset();
        engine.location_pending = true;
        engine.handle_command(cmd("reset", 4));
        let messages = captured.lock().unwrap();
        assert_eq!(result_for(&messages, 4)["ok"], true);
        assert_eq!(result_for(&messages, 4)["data"]["reset"], true);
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
}
