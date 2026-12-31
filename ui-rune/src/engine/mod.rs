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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Local;
use serde_json::{json, Map, Value};

use alerts::AlertBook;
use audio::{AudioSink, MciAudio};
use capture::{CaptureConfig, ChangeDetector, GameWindow, Region, ScreenGrabber};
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

struct LogFile {
    file: Option<File>,
    size: u64,
}

struct Logger {
    path: PathBuf,
    inner: Mutex<LogFile>,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

const LOG_MAX_BYTES: u64 = 2_000_000;
const LOG_BACKUPS: usize = 3;
/// Лимит trace.log (ротация как у основного лога); трассировка — только dev/тесты.
const TRACE_MAX_BYTES: u64 = 2_000_000;
/// Минимальный интервал проверки чата при активном чате (новые строки идут).
const CHAT_ACTIVE_GAP_SECONDS: f64 = 0.35;

fn rotate_with_backups(path: &Path, backups: usize) {
    for i in (1..=backups).rev() {
        let from = if i == 1 {
            path.to_path_buf()
        } else {
            PathBuf::from(format!("{}.{}", path.display(), i - 1))
        };
        let to = PathBuf::from(format!("{}.{}", path.display(), i));
        let _ = fs::rename(&from, &to);
    }
}

pub fn setup_logging(paths: &Paths) {
    let path = paths.log_file();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = OpenOptions::new().create(true).append(true).open(&path).ok();
    let size = file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
    let _ = LOGGER.set(Logger { path, inner: Mutex::new(LogFile { file, size }) });
}

/// Пора ли ротировать файл: текущий размер + новая строка превышают лимит.
fn needs_rotation(size: u64, add: u64, max: u64) -> bool {
    size.saturating_add(add) > max
}

/// Пора ли читать чат: прошёл интервал (активный или обычный) либо наступил force-OCR.
fn chat_due(elapsed_secs: f64, force_seconds: f64, gap_secs: f64) -> bool {
    elapsed_secs >= force_seconds || elapsed_secs >= gap_secs
}

fn log_line(level: &str, target: &str, msg: &str) {
    let Some(logger) = LOGGER.get() else { return };
    let Ok(mut guard) = logger.inner.lock() else { return };
    let line = format!("{} {:<7} {:<14} {}\n", Local::now().format("%Y-%m-%d %H:%M:%S"), level, target, msg);
    if needs_rotation(guard.size, line.len() as u64, LOG_MAX_BYTES) {
        guard.file = None;
        rotate_with_backups(&logger.path, LOG_BACKUPS);
        guard.file = OpenOptions::new().create(true).append(true).open(&logger.path).ok();
        guard.size = guard.file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
    }
    let mut written = false;
    if let Some(f) = guard.file.as_mut() {
        written = f.write_all(line.as_bytes()).is_ok();
        let _ = f.flush();
    }
    if written {
        guard.size = guard.size.saturating_add(line.len() as u64);
    }
}

pub fn log_debug(target: &str, msg: &str) { log_line("DEBUG", target, msg); }
pub fn log_info(target: &str, msg: &str) { log_line("INFO", target, msg); }
pub fn log_warn(target: &str, msg: &str) { log_line("WARNING", target, msg); }
pub fn log_error(target: &str, msg: &str) { log_line("ERROR", target, msg); }

struct TraceState {
    file: Option<File>,
    path: Option<PathBuf>,
    frame: u64,
    size: u64,
}

static TRACE: Mutex<TraceState> = Mutex::new(TraceState { file: None, path: None, frame: 0, size: 0 });
/// Быстрый lock-free признак «трассировка включена» (без мьютекса в горячем цикле).
static TRACE_ON: AtomicBool = AtomicBool::new(false);

pub fn trace_setup(enabled: bool, path: Option<&Path>) {
    if !enabled {
        TRACE_ON.store(false, Ordering::Relaxed);
        return;
    }
    let Ok(mut state) = TRACE.lock() else { return };
    if state.file.is_some() {
        TRACE_ON.store(true, Ordering::Relaxed);
        return;
    }
    if let Some(path) = path {
        state.file = File::create(path).ok();
        state.path = state.file.as_ref().map(|_| path.to_path_buf());
        state.size = 0;
        TRACE_ON.store(state.file.is_some(), Ordering::Relaxed);
    }
}

pub fn trace_enabled() -> bool {
    TRACE_ON.load(Ordering::Relaxed)
}

pub fn trace_write(message: &str) {
    if !trace_enabled() {
        return;
    }
    let Ok(mut state) = TRACE.lock() else { return };
    let line = format!("{} {}\n", Local::now().format("%H:%M:%S%.3f"), message);
    if needs_rotation(state.size, line.len() as u64, TRACE_MAX_BYTES) {
        if let Some(path) = state.path.clone() {
            state.file = None;
            rotate_with_backups(&path, LOG_BACKUPS);
            state.file = OpenOptions::new().create(true).append(true).open(&path).ok();
            state.size = state.file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
        }
    }
    let mut written = false;
    if let Some(file) = state.file.as_mut() {
        written = file.write_all(line.as_bytes()).is_ok();
        let _ = file.flush();
    }
    if written {
        state.size = state.size.saturating_add(line.len() as u64);
    }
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

/// Нужно ли читать опыт из общего снимка чата: учёт опыта включён и область
/// опыта совпадает с областью чата (режим «вместе с лутом» или равные прямоугольники).
fn exp_shares_chat(
    exp_enabled: bool,
    exp_same_as_chat: bool,
    chat: Option<Region>,
    exp: Option<Region>,
) -> bool {
    if !exp_enabled {
        return false;
    }
    match (chat, exp) {
        (Some(c), Some(e)) => exp_same_as_chat || c == e,
        _ => false,
    }
}

fn stats_message(
    snapshot: &parser::StatsSnapshot,
    window_found: bool,
    paused: bool,
    town_paused: bool,
    manual_paused: bool,
    last_event: &str,
    ocr: Option<Value>,
    item_values: &std::collections::BTreeMap<String, i64>,
    unknown_monsters: &std::collections::BTreeMap<String, i64>,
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
    obj.insert("town_paused".to_string(), json!(town_paused));
    obj.insert("manual_paused".to_string(), json!(manual_paused));
    obj.insert("last_event".to_string(), json!(last_event));
    obj.insert("item_values".to_string(), json!(item_values));
    // Неопознанные монстры (не найдены в справочнике) — показываются в «Неизвестных».
    let unknown_monsters: Vec<Value> = unknown_monsters
        .iter()
        .map(|(name, qty)| json!([name, qty]))
        .collect();
    obj.insert("unknown_monsters".to_string(), json!(unknown_monsters));
    obj.insert("exp_enabled".to_string(), json!(exp_enabled));
    obj.insert("exp_hud".to_string(), json!(exp_hud));
    if let Some(ocr) = ocr {
        obj.insert("ocr".to_string(), ocr);
    }
    Value::Object(obj)
}

fn drop_message(name: &str, total: i64, quantity: i64, threshold: i64, animation: &str, category: &str) -> Value {
    json!({
        "t": "drop", "v": PROTOCOL_VERSION, "name": name, "total": total, "quantity": quantity,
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
    /// Неопознанные монстры текущей сессии (сырое OCR-имя → сколько раз
    /// пропущено в аналитике): показываются в «Неизвестных» для подтверждения.
    pub unknown_monsters: std::collections::BTreeMap<String, i64>,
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
    pub chat_primed: bool,
    pub chat_active_until: Option<Instant>,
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

/// Открывает БД активного профиля; если база профиля не открылась (например,
/// временно заблокирована) — работает на базовой БД только в рамках этого запуска.
/// Реестр (`profiles.json`) и выбранный профиль НЕ меняются: после устранения
/// причины и перезапуска приложение снова откроет нужный профиль.
/// Возвращает `(db, Some(идентификатор проблемного профиля))` для notice в UI.
fn open_active_profile_database(
    paths: &Paths,
    registry: &ProfileRegistry,
) -> (Option<Arc<Mutex<Database>>>, Option<String>) {
    let id = registry.active.clone();
    let db = if id == BASE_PROFILE_ID {
        open_base_database(paths)
    } else {
        open_database(&registry.db_path(&id), None, None, None, None)
    };
    if db.is_some() || id == BASE_PROFILE_ID {
        return (db, None);
    }
    log_warn(
        "data.profiles",
        &format!("Не удалось открыть базу профиля {} — временно работаю на базовой (профиль не изменён)", id),
    );
    (open_base_database(paths), Some(id))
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
        let prev_active = self.profiles.active.clone();
        let saved = self.try_save()?;
        self.activate_profile_storage(id)?;
        if let Err(err) = self.profiles.set_active(id) {
            // Откат: возвращаем и реестр, и открытую БД/цены/сессии к прежнему профилю.
            self.profiles.active = prev_active.clone();
            let _ = self.activate_profile_storage(&prev_active);
            return Err(err);
        }
        self.stats.reset();
        // Другой профиль — другой сервер: логическая сессия HUD начинается заново.
        self.session.reset();
        self.unknown_monsters.clear();
        self.exp_parser.take_unknown_monsters();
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
        self.parser.reset();
        self.chat_primed = false;
        self.chat_active_until = None;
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
        let (db, profile_fallback) = open_active_profile_database(&paths, &profiles);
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
        let mut engine = Self {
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
            unknown_monsters: std::collections::BTreeMap::new(),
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
            chat_primed: false,
            chat_active_until: None,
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
        };
        if profile_fallback.is_some() {
            engine.notify(
                "Не удалось открыть базу профиля (файл занят или повреждён). Временно используется базовая база; активный профиль не изменён — перезапустите LootTrack после устранения причины.",
                "error",
            );
        }
        Ok(engine)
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
            self.town_paused,
            self.paused_flag,
            &last_event,
            ocr,
            &item_values,
            &self.unknown_monsters,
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
        self.parser.reset();
        self.chat_primed = false;
        self.chat_active_until = None;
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

    /// Опыт читается из того же снимка, что и чат (один захват и один OCR на двоих):
    /// включён учёт опыта и область опыта совпадает с областью чата (флаг или равные Region).
    fn exp_shares_chat(&self, client_size: (i32, i32)) -> bool {
        exp_shares_chat(
            self.settings.get_bool("engine.exp_enabled", true),
            self.capture.exp_same_as_chat(),
            self.capture.resolve("chat", client_size),
            self.capture.resolve("exp", client_size),
        )
    }

    /// Применяет строки (после OCR) к парсеру опыта: `prime` — только запомнить
    /// старые строки; иначе — убийства/опыт и неопознанные монстры.
    fn process_exp_lines(&mut self, texts: &[String], prime: bool) {
        if prime {
            self.exp_parser.prime(texts);
            self.exp_primed = true;
            return;
        }
        let events = self.exp_parser.parse_frame(texts);
        let unknown = self.exp_parser.take_unknown_monsters();
        if !unknown.is_empty() {
            for (name, qty) in unknown {
                log_info(
                    "domain.exp",
                    &format!("Неизвестный монстр пропущен (нет в справочнике): {} x{}", name, qty),
                );
                *self.unknown_monsters.entry(name).or_insert(0) += qty;
            }
            self.push_stats();
        }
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

    /// Обрабатывает кадр чата; `false` — OCR не удался (кадр не считается прочитанным).
    /// При `exp_shared` те же строки (один проход OCR) разбираются и парсером опыта.
    fn process_chat(&mut self, image: &image::RgbImage, prime: bool, exp_shared: bool) -> bool {
        let lines = match self.ocr.as_mut() {
            Some(ocr) => match ocr.read_chat_lines_with_slots(image) {
                Ok(lines) => lines,
                Err(_) => {
                    self.chat_detector.reset();
                    return false;
                }
            },
            None => return false,
        };
        if prime {
            let texts: Vec<String> = lines.into_iter().map(|(line, _, _)| line).collect();
            let count = self.parser.prime(&texts, &mut self.book);
            let _ = count;
            if exp_shared {
                self.exp_parser.prime(&texts);
                self.exp_primed = true;
                self.last_exp_ocr = Some(Instant::now());
            }
            return true;
        }
        let events = self.parser.parse_frame_slots(&lines, &self.stats.location, &mut self.book);
        if !events.is_empty() {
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
        if exp_shared {
            let texts: Vec<String> = lines.into_iter().map(|(line, _, _)| line).collect();
            if !self.exp_primed {
                // Учёт опыта включили уже после прогрева чата — сначала запоминаем
                // старые строки, чтобы не засчитать их как новые убийства.
                self.process_exp_lines(&texts, true);
            } else {
                self.process_exp_lines(&texts, false);
            }
        }
        true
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
        let msg = drop_message(&event.name, event.total, event.quantity, tier.threshold, &tier.animation, &category);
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
        self.unknown_monsters.clear();
        self.exp_parser.take_unknown_monsters();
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

    /// Пересинхронизация чата/опыта после паузы, смены областей или профиля:
    /// строки, накопившиеся за это время, не должны засчитываться как новый дроп.
    fn resync_after_pause(&mut self) {
        self.parser.reset();
        self.chat_detector.reset();
        self.exp_detector.reset();
        self.chat_primed = false;
        self.chat_active_until = None;
        self.last_ocr = None;
        self.exp_primed = false;
        self.last_exp_ocr = None;
    }

    /// Один цикл опроса; возвращает дополнительную задержку до следующего цикла.
    fn cycle(&mut self) -> Option<Duration> {
        if self.reload_pending {
            self.reload_pending = false;
            self.reload_capture_now();
        }
        if !self.window.find(false) {
            self.report_window(false);
            return Some(Duration::from_secs(1));
        }
        self.report_window(true);
        if self.window.is_minimized() {
            // Не разворачиваем игру и не читаем экран, пока она свёрнута:
            // иначе OCR может прочитать чужое окно/панель задач вместо игры.
            return Some(Duration::from_secs(1));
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
            return Some(Duration::from_secs(1));
        }
        if self.town_paused {
            let now = Instant::now();
            self.scan_location(client_size, origin, now);
            self.scan_character(client_size, origin, now);
            self.autosave();
            return None;
        }
        let now = Instant::now();
        let force_seconds = self.settings.get_f64("engine.force_ocr_seconds", 6.0);
        let gap = self.settings.get_f64("engine.ocr_min_gap", 1.0).max(0.05);
        let silence_limit = self.settings.get_i64("engine.force_silence", 4);
        let mut chat_wait: Option<Duration> = None;
        let chat_region = self.capture.resolve("chat", client_size);
        // Один снимок/OCR на чат и опыт, если опыт идёт в том же чате.
        let exp_shared = self.exp_shares_chat(client_size);
        if chat_region.is_none() {
            if !self.warned_no_region {
                self.warned_no_region = true;
                self.notify("Область чата не задана. Меню → Настройки → Выбрать область.", "warn");
            }
        } else {
            let elapsed = self.last_ocr.map(|t| now.duration_since(t).as_secs_f64()).unwrap_or(f64::MAX);
            let active = self.chat_active_until.map(|t| now < t).unwrap_or(false);
            let due_gap = if active { CHAT_ACTIVE_GAP_SECONDS } else { gap };
            if !self.chat_primed || chat_due(elapsed, force_seconds, due_gap) {
                let region = chat_region.expect("chat_region checked");
                match self.grabber.grab_region(self.window.hwnd(), &region, origin) {
                    Some(image) => {
                        let now = Instant::now();
                        if !self.chat_primed {
                            self.last_ocr = Some(now);
                            if self.process_chat(&image, true, exp_shared) {
                                log_info("engine", "Чат синхронизирован, слежу за новыми строками");
                                self.chat_primed = true;
                            } else {
                                self.chat_detector.reset();
                            }
                        } else {
                            let elapsed = self.last_ocr.map(|t| now.duration_since(t).as_secs_f64()).unwrap_or(f64::MAX);
                            let active = self.chat_active_until.map(|t| now < t).unwrap_or(false);
                            let due_gap = if active { CHAT_ACTIVE_GAP_SECONDS } else { gap };
                            let force_time = elapsed >= force_seconds;
                            let settled = elapsed >= due_gap;
                            let changed = if settled { self.chat_detector.changed(&image) } else { false };
                            let mut force = force_time;
                            let mut suppressed = false;
                            if force && silence_limit > 0 && (self.silent_streak as i64) >= silence_limit {
                                force = false;
                                suppressed = true;
                                self.trace_skip(
                                    "force-OCR выключен: картинка стабильна",
                                    &format!("{} принудительных чтений без изменений", self.silent_streak),
                                );
                            }
                            if force || (settled && changed) {
                                self.flush_skip_trace();
                                self.last_ocr = Some(now);
                                if changed {
                                    self.silent_streak = 0;
                                    // На активном чате (идут новые строки) читаем чаще, чтобы пачка
                                    // из 10–20 строк не успела уйти выше окна чата.
                                    self.chat_active_until = Some(now + Duration::from_secs(5));
                                } else {
                                    self.silent_streak = self.silent_streak.saturating_add(1);
                                }
                                if !self.process_chat(&image, false, exp_shared) {
                                    self.chat_detector.reset();
                                }
                            } else if !settled {
                                self.trace_skip(
                                    "ждём паузу между чтениями",
                                    &format!("прошло {:.2}с из {:.2}с", elapsed, due_gap),
                                );
                            } else if !suppressed {
                                self.trace_skip(
                                    "картинка чата не изменилась",
                                    &format!("{:.2}с с последнего чтения", elapsed),
                                );
                            }
                            if force {
                                self.push_stats();
                            }
                        }
                    }
                    None => {
                        if self.grabber.occluded {
                            chat_wait = Some(Duration::from_millis(250));
                        } else if self.grabber.failed {
                            chat_wait = Some(Duration::from_secs(1));
                        } else if !self.warned_grab {
                            self.warned_grab = true;
                            log_warn(
                                "engine",
                                &format!(
                                    "Захват чата вернул пустой кадр: область {:?}, клиент {:?}, origin {:?}",
                                    region.as_list(), client_size, origin
                                ),
                            );
                        }
                    }
                }
            }
        }
        self.scan_location(client_size, origin, now);
        self.scan_exp(client_size, origin, now);
        self.scan_character(client_size, origin, now);
        self.autosave();
        chat_wait
    }

    fn scan_exp(&mut self, client_size: (i32, i32), origin: (i32, i32), now: Instant) {
        if !self.settings.get_bool("engine.exp_enabled", true) {
            self.exp_primed = false;
            self.last_exp_ocr = None;
            self.exp_detector.reset();
            return;
        }
        // Опыт в общем чате: отдельный захват и OCR не нужны — строки уже
        // обработаны в process_chat из того же снимка.
        if self.exp_shares_chat(client_size) {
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
        // Время последнего снимка опыта обновляем сразу после захвата, а не только
        // при изменении картинки: иначе статичная область снималась бы каждый цикл.
        self.last_exp_ocr = Some(now);
        if !self.exp_primed {
            self.exp_detector.changed(&image);
            let lines = match self.ocr.as_mut() {
                Some(ocr) => match ocr.read_chat_lines(&image) {
                    Ok(lines) => lines,
                    Err(_) => {
                        self.exp_detector.reset();
                        return;
                    }
                },
                None => return,
            };
            self.process_exp_lines(&lines, true);
            return;
        }
        if !self.exp_detector.changed(&image) {
            return;
        }
        let lines = match self.ocr.as_mut() {
            Some(ocr) => match ocr.read_chat_lines(&image) {
                Ok(lines) => lines,
                Err(_) => {
                    self.exp_detector.reset();
                    return;
                }
            },
            None => return,
        };
        self.process_exp_lines(&lines, false);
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
            let was_paused = self.paused_flag;
            self.paused_flag = false;
            if !self.town_paused {
                self.stats.resume();
            }
            if was_paused {
                self.resync_after_pause();
            }
            self.emit_result(id, true, None, "");
            self.push_stats();
            return;
        }
        if name == "toggle_pause" {
            if self.paused_flag {
                self.paused_flag = false;
                if !self.town_paused {
                    self.stats.resume();
                }
                self.resync_after_pause();
            } else {
                self.paused_flag = true;
                self.stats.pause();
            }
            self.emit_result(id, true, None, "");
            self.push_stats();
            return;
        }
        if name == "pick_regions" {
            // Режим опыта: true — 3 области (опыт = чат), false — 4 области (как раньше).
            let exp_same_as_chat = data
                .get("exp_same_as_chat")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let result = picker::pick_regions(&mut self.capture, exp_same_as_chat);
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
                    let wait = self.cycle();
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
    // Трассировка OCR — только для тестов/диагностики разработчика; по умолчанию выключена.
    let trace_env = std::env::var("LOOTTRACK_TRACE_OCR").ok().as_deref() == Some("1");
    if trace_env || probe.get_bool("trace.ocr", false) {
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

    #[test]
    fn exp_shared_chat_scheduler_uses_one_grab_for_chat_and_exp() {
        let chat = Region::new(0, 0, 100, 50);
        let exp = Region::new(0, 60, 100, 100);
        // «Опыт вместе с лутом»: один снимок/OCR на чат и опыт.
        assert!(exp_shares_chat(true, true, Some(chat), Some(chat)));
        // Равные прямоугольники считаются общим чатом и без флага.
        assert!(exp_shares_chat(true, false, Some(chat), Some(chat)));
        // Отдельный чат опыта: два захвата.
        assert!(!exp_shares_chat(true, false, Some(chat), Some(exp)));
        // Опыт выключен или область опыта пропущена: только чат.
        assert!(!exp_shares_chat(false, true, Some(chat), Some(chat)));
        assert!(!exp_shares_chat(true, false, Some(chat), None));
        assert!(!exp_shares_chat(true, true, None, None));
    }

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

    #[test]
    fn log_rotation_threshold_uses_size_counter() {
        assert!(!needs_rotation(0, 10, 100));
        assert!(!needs_rotation(90, 10, 100));
        assert!(needs_rotation(91, 10, 100));
        assert!(needs_rotation(u64::MAX, 1, 100));
    }

    #[test]
    fn chat_due_respects_gap_and_force() {
        assert!(!chat_due(0.2, 6.0, 1.0));
        assert!(chat_due(1.0, 6.0, 1.0));
        assert!(chat_due(0.35, 6.0, 0.35), "активный чат читается чаще");
        assert!(chat_due(6.0, 6.0, 1.0), "force-OCR срабатывает по времени");
    }

    #[test]
    fn failed_profile_db_falls_back_locally_without_saving_registry() {
        let dir = temp_dir("profile_fallback");
        let dir_text = dir.to_string_lossy().to_string();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        paths.ensure_dirs();
        let mut registry = ProfileRegistry::load(&paths.data_dir);
        registry.ensure_file();
        let profile = registry.create("Боевой").expect("профиль создан");
        registry.active = profile.id.clone();
        registry.save();
        let before = std::fs::read(registry.file()).expect("profiles.json читается");
        // Делаем путь БД каталогом — SQLite не сможет открыть файл.
        std::fs::create_dir_all(registry.db_path(&profile.id)).expect("каталог-заглушка");
        let (db, failed) = open_active_profile_database(&paths, &registry);
        assert!(db.is_some(), "должна открыться базовая БД");
        assert_eq!(failed.as_deref(), Some(profile.id.as_str()));
        assert_eq!(registry.active, profile.id, "выбранный профиль не меняется");
        let after = std::fs::read(registry.file()).expect("profiles.json читается");
        assert_eq!(before, after, "profiles.json не перезаписывается при fallback");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
