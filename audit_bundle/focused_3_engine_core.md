# Аудит репозитория LootTrack (desktop HUD-оверлей для игры)

Ты — Principal Software Architect, Senior Performance Engineer и Product/UI-инженер. Проведи комплексный аудит предоставленного репозитория десктопного приложения с игровым оверлеем (HUD) и окном настроек. Не придирайся к мелочам форматирования. Смотри в корень: производительность, надёжность логики, качество интерфейса и вектор развития продукта.

### Контекст проекта
- **Стек:** Rust (edition 2024), UI-фреймворк Rune (github.com/anomalyco/rune, рендер через wgpu/winit), встроенный в тот же процесс Rust-движок: Win32 API (windows-sys/windows), OCR через FFI `libtesseract-5.dll` (Tesseract 5, rus+eng), SQLite через `rusqlite` (bundled), `serde_json`, `regex`, `image`, `png`, `zip`. Упаковка portable-сборки — `packaging/build_portable.py`. В репозитории также лежит Python 3.11+ legacy-движок `loottrack/` (эталон для parity-тестов, в релиз не входит) и тесты на Rust и Python.
- **Суть приложения:** Приложение работает параллельно с игрой (Royal Quest), отображает прозрачный оверлей (HUD) поверх экрана и имеет окно настроек (панель 1160×780: «Текущая сессия», «Аналитика», «Неизвестные», «Цены», «Сессии», «Зал славы», «Настройки», «Инфо»). Важны минимальный расход CPU/RAM, отсутствие фризов и просадок FPS в игре.
- **Ветка:** `ui-redesign` (форк LootTrack v1.0.5 с новым UI: сайдбар, тёмная палитра, 6 вкладок настроек, сегментные табы).

### Проведи аудит по 4 направлениям:

#### 1. Оптимизация и ресурсы (CPU, RAM, GPU, FPS игры)
- Есть ли лишние аллокации памяти в горячих циклах (захват экрана, распознавание, рендер кадра)?
- Правильно ли разнесены потоки: не блокирует ли тяжёлая логика (I/O, распознавание, вычисления) поток отрисовки UI или главный цикл?
- Нет ли утечек памяти, дескрипторов ОС (GDI/DirectX/хендлов окон) или лишних перерисовок интерфейса, когда данные не изменились?
- Как текущая реализация влияет на фреймтайм и тиринг в игре (композитинг окна, прозрачность, VSync)?

#### 2. Логика работы, баги и «костыли»
- Найди слабые места в архитектуре: где логика завязана на «магические числа», жёсткие тайминги (`sleep`), глобальное состояние или хрупкие обходные пути (костыли).
- Проверь краевые случаи (edge cases): сворачивание/разворачивание игры, смена разрешения, потеря фокуса, переключение между кликабельным и click-through режимами HUD, некорректные данные на входе.
- Есть ли гонки данных (race conditions) или проблемы при синхронизации настроек между окном конфигурации и активным оверлеем?

#### 3. Улучшение UI/UX (HUD и окно настроек)
- Оцени текущую реализацию обоих интерфейсов (HUD + Settings UI) с точки зрения читаемости, отзывчивости и удобства для игрока.
- Предложи конкретные улучшения дизайна и UX: как сделать HUD информативным, но не перегруженным (анимации, визуальная иерархия, контрастность поверх динамичной игры), а окно настроек — современным и интуитивным.
- Подскажи, какие библиотеки, шейдеры или паттерны вёрстки лучше использовать в моём стеке, чтобы интерфейс выглядел дорого и плавно, не нагружая систему.

#### 4. Куда двигаться дальше (Архитектура и Roadmap развития)
- Какие полезные фичи логично добавить в этот продукт дальше, чтобы повысить его ценность для пользователя?
- Предложи целевую архитектуру для масштабирования (модульность, система плагинов/конфигов, телеметрия/логирование, автообновления).
- Распиши пошаговый план реализации: какие инструменты, крейты/библиотеки и архитектурные паттерны выбрать, чтобы внедрить эти улучшения максимально чисто и быстро.

### Формат ответа
1. **Вердикт по коду и оптимизации** (список проблем с указанием файла/функции, критичности и готовым примером исправления).
2. **План прокачки UI/UX** (конкретные идеи + как их технически реализовать в текущем стеке).
3. **Архитектурный Roadmap** (Топ-5 шагов развития проекта: что делать в первую очередь, какие инструменты взять и как перестроить модули).

### Код репозитория
Дерево файлов и исходный код приведены в этом тексте ниже: каждый файл размечен заголовком `===== FILE: путь (N строк, B байт) =====` и закрывается `===== END FILE: путь =====`. Бинарные ассеты (Tesseract-OCR/, sounds/, скриншоты, SQLite-базы, PNG-иконки) не включены — анализируй код, конфиги и JSON-эффекты. При ссылках указывай путь файла и имя функции/структуры.


<!-- Фокус 3a: ядро движка — главный цикл, захват экрана, OCR, звук, пороги, опыт. Включённые файлы: ui-rune/src/engine/mod.rs, ui-rune/src/engine/capture.rs, ui-rune/src/engine/ocr.rs, ui-rune/src/engine/audio.rs, ui-rune/src/engine/alerts.rs, ui-rune/src/engine/exp.rs -->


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


===== FILE: ui-rune/src/engine/exp.rs (540 lines, 21958 bytes) =====
//! Разбор лога боя: убийства монстров и опыт (порт `loottrack/domain/exp.py`).
//!
//! Строки выглядят так:
//! `20:39:28 Луговая Жужа погибает. Получено опыта: 14.`
//! `15:04:58 Мерцающая Жужа погибает.` (убийство без опыта, например на
//! максимальном уровне — опыт 0, убийство +1).
//! Имя монстра произвольное; повторы между кадрами отсекаются по времени и
//! номеру строки внутри секунды, как в `ChatParser`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

use chrono::{Local, Timelike};
use regex::Regex;

use super::store::MonsterBook;

const MIN_NAME_LEN: usize = 2;
const MIN_NAME_LETTERS: usize = 2;
const MAX_SEEN: usize = 2000;
const HISTORY_GRACE: i64 = 5;

struct ReSet {
    kill: Regex,
    kill_only: Regex,
    spaces: Regex,
    leading_time: Regex,
}

fn res() -> &'static ReSet {
    static RE: OnceLock<ReSet> = OnceLock::new();
    RE.get_or_init(|| ReSet {
        kill: Regex::new(
            r"(?i)(?:(\d{1,2}:\d{2}:\d{2})\s*)?(.+?)\s+погибает[^\w]*Получено\s*опыта\s*[:\-]?\s*([0-9][0-9\s]*)",
        )
        .unwrap(),
        // Убийство без строки опыта: после «погибает» только знаки/пробелы до конца.
        kill_only: Regex::new(
            r"(?i)(?:(\d{1,2}:\d{2}:\d{2})\s*)?(.+?)\s+погибает[^\w]*$",
        )
        .unwrap(),
        spaces: Regex::new(r"\s+").unwrap(),
        leading_time: Regex::new(r"^[0-9OoЗзIl|]{1,2}[:.][0-9OoЗзIl]{2}(?:[:.][0-9OoЗзIl]{2})?\s+").unwrap(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct KillEvent {
    pub monster: String,
    pub exp: i64,
    pub time: String,
}

fn is_name_junk(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '"' | '\'' | '`' | '«' | '»' | '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')' | '[' | ']'
                | '{' | '}' | '-' | '–' | '—'
        )
}

fn clean_name(value: &str) -> String {
    let collapsed = res().spaces.replace_all(value, " ").trim().to_string();
    let stripped = collapsed.trim_matches(is_name_junk).to_string();
    let no_time = res().leading_time.replace(&stripped, "").to_string();
    let stripped = no_time.trim_matches(is_name_junk);
    res().spaces.replace_all(stripped, " ").trim().to_string()
}

fn valid_name(name: &str) -> bool {
    let chars = name.chars().count();
    let letters = name.chars().filter(|c| c.is_alphabetic()).count();
    chars >= MIN_NAME_LEN && letters >= MIN_NAME_LETTERS
}

fn valid_time(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 3 || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
        return false;
    }
    let (h, m, s) = match (parts[0].parse::<u32>(), parts[1].parse::<u32>(), parts[2].parse::<u32>()) {
        (Ok(h), Ok(m), Ok(s)) => (h, m, s),
        _ => return false,
    };
    h <= 23 && m <= 59 && s <= 59
}

fn seconds(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h = parts[0].parse::<i64>().ok()?;
    let m = parts[1].parse::<i64>().ok()?;
    let s = parts[2].parse::<i64>().ok()?;
    if h > 23 || m > 59 || s > 59 {
        return None;
    }
    Some(h * 3600 + m * 60 + s)
}

pub struct ExpParser {
    seen: HashSet<String>,
    seen_order: VecDeque<String>,
    last_time: String,
    newest: String,
    accepted_at: HashMap<String, i64>,
    monsters: Option<MonsterBook>,
    pub dropped: usize,
    pub duplicates: usize,
    /// Фиксированное «текущее время» для тестов (часы, минуты, секунды).
    pub clock_override: Option<(u32, u32, u32)>,
}

impl Default for ExpParser {
    fn default() -> Self {
        Self::new()
    }
}

impl ExpParser {
    pub fn new() -> Self {
        Self {
            seen: HashSet::new(),
            seen_order: VecDeque::new(),
            last_time: String::new(),
            newest: String::new(),
            accepted_at: HashMap::new(),
            monsters: None,
            dropped: 0,
            duplicates: 0,
            clock_override: None,
        }
    }

    /// Подключает справочник имён монстров для канонизации (по умолчанию его нет).
    pub fn with_monsters(mut self, monsters: MonsterBook) -> Self {
        self.monsters = Some(monsters);
        self
    }

    pub fn set_monster_threshold(&mut self, threshold: f64) {
        if let Some(book) = self.monsters.as_mut() {
            book.set_threshold(threshold);
        }
    }

    pub fn monster_book(&self) -> Option<&MonsterBook> {
        self.monsters.as_ref()
    }

    pub fn reset(&mut self) {
        self.seen.clear();
        self.seen_order.clear();
        self.last_time.clear();
        self.newest.clear();
        self.accepted_at.clear();
        self.dropped = 0;
        self.duplicates = 0;
    }

    /// Помечает строки текущего лога как уже обработанные, не начисляя опыт.
    pub fn prime(&mut self, lines: &[String]) -> usize {
        let mut frame: HashMap<String, i64> = HashMap::new();
        let mut count = 0usize;
        for line in lines {
            if self.parse_line(line, &mut frame).is_some() {
                count += 1;
            }
        }
        super::log_info("domain.exp", &format!("Пропущено строк лога опыта: {}", count));
        count
    }

    pub fn parse_frame(&mut self, lines: &[String]) -> Vec<KillEvent> {
        let mut frame: HashMap<String, i64> = HashMap::new();
        let mut events = Vec::new();
        for line in lines {
            if let Some(event) = self.parse_line(line, &mut frame) {
                events.push(event);
            }
        }
        events
    }

    fn parse_line(&mut self, line: &str, frame: &mut HashMap<String, i64>) -> Option<KillEvent> {
        let (raw_time, monster, exp) = if let Some(caps) = res().kill.captures(line) {
            let raw_time = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let monster = clean_name(caps.get(2).map(|m| m.as_str()).unwrap_or(""));
            if !valid_name(&monster) {
                self.dropped += 1;
                return None;
            }
            let exp_raw = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let digits: String = exp_raw.chars().filter(|c| c.is_ascii_digit()).collect();
            let exp = digits.parse::<i64>().ok()?;
            if exp <= 0 {
                self.dropped += 1;
                return None;
            }
            (raw_time, monster, exp)
        } else if let Some(caps) = res().kill_only.captures(line) {
            // Убийство без опыта (максимальный уровень): опыт 0, убийство +1.
            let raw_time = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let monster = clean_name(caps.get(2).map(|m| m.as_str()).unwrap_or(""));
            if !valid_name(&monster) {
                self.dropped += 1;
                return None;
            }
            (raw_time, monster, 0)
        } else {
            return None;
        };
        // Канонизация имени по справочнику монстров — до ключа дедупа и события.
        let monster = match self.monsters.as_mut() {
            Some(book) => book.resolve(&monster),
            None => monster,
        };
        let time_str = self.keep_time(raw_time);
        let key = format!("kill|{}|{}", monster.to_lowercase(), exp);
        if !self.take(&time_str, &key, frame) {
            return None;
        }
        Some(KillEvent { monster, exp, time: time_str })
    }

    fn keep_time(&mut self, time_str: &str) -> String {
        let mut value = time_str.to_string();
        if !value.is_empty() && !valid_time(&value) {
            value.clear();
        }
        if !value.is_empty() {
            self.last_time = value.clone();
        } else if !self.last_time.is_empty() {
            value = self.last_time.clone();
        }
        value
    }

    fn too_old(time_str: &str, newest: &str) -> bool {
        let (Some(line), Some(last)) = (seconds(time_str), seconds(newest)) else {
            return true;
        };
        let mut delta = last - line;
        if delta < -12 * 3600 {
            delta += 24 * 3600;
        }
        delta > HISTORY_GRACE
    }

    fn near_now(&self, time_str: &str) -> bool {
        let Some(value) = seconds(time_str) else { return false };
        let (h, m, s) = match self.clock_override {
            Some((h, m, s)) => (h, m, s),
            None => {
                let now = Local::now();
                (now.hour(), now.minute(), now.second())
            }
        };
        let current = h as i64 * 3600 + m as i64 * 60 + s as i64;
        let delta = (current - value).abs();
        delta.min(24 * 3600 - delta) <= 2 * 3600
    }

    fn future_noise(&self, time_str: &str, newest: &str) -> bool {
        if newest.is_empty() || time_str.is_empty() {
            return false;
        }
        if seconds(time_str).unwrap_or(0) <= seconds(newest).unwrap_or(0) {
            return false;
        }
        self.near_now(newest) && !self.near_now(time_str)
    }

    fn clock_rescue(&self, time_str: &str, newest: &str) -> bool {
        self.near_now(time_str) && !self.near_now(newest)
    }

    fn is_wrap(&self, time_str: &str) -> bool {
        let new_hour = time_str.split(':').next().and_then(|s| s.parse::<i64>().ok());
        let old_hour = self.newest.split(':').next().and_then(|s| s.parse::<i64>().ok());
        match (new_hour, old_hour) {
            (Some(new_h), Some(old_h)) => old_h >= 22 && new_h <= 2,
            _ => false,
        }
    }

    fn register(&mut self, key: &str) -> bool {
        if self.seen.contains(key) {
            return false;
        }
        self.seen.insert(key.to_string());
        self.seen_order.push_back(key.to_string());
        if self.seen_order.len() > MAX_SEEN {
            if let Some(old) = self.seen_order.pop_front() {
                self.seen.remove(&old);
            }
        }
        true
    }

    fn take(&mut self, time_str: &str, key: &str, frame: &mut HashMap<String, i64>) -> bool {
        if time_str.is_empty() {
            if !self.register(key) {
                self.duplicates += 1;
                return false;
            }
            return true;
        }
        let newest = self.newest.clone();
        if self.future_noise(time_str, &newest) {
            return false;
        }
        if !newest.is_empty() && time_str < newest.as_str() && !self.is_wrap(time_str) {
            if Self::too_old(time_str, &newest) {
                if !self.clock_rescue(time_str, &newest) {
                    return false;
                }
                self.newest.clear();
                self.accepted_at.clear();
            }
        }
        if self.newest.is_empty() || time_str > self.newest.as_str() || self.is_wrap(time_str) {
            self.newest = time_str.to_string();
            self.accepted_at.clear();
        }
        let row = frame.get(time_str).copied().unwrap_or(0) + 1;
        frame.insert(time_str.to_string(), row);
        let already = self.accepted_at.get(time_str).copied().unwrap_or(0);
        if row <= already {
            self.duplicates += 1;
            return false;
        }
        self.accepted_at.insert(time_str.to_string(), already + 1);
        if !self.register(&format!("{}|{}", time_str, already + 1)) {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_monster_and_exp() {
        let mut parser = ExpParser::new();
        let events = parser.parse_frame(&lines(&[
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:50 Жук Носорог погибает. Получено опыта: 105.",
            "мусор без строки",
        ]));
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].monster, "Луговая Жужа");
        assert_eq!(events[0].exp, 14);
        assert_eq!(events[0].time, "20:39:28");
        assert_eq!(events[1].monster, "Жук Носорог");
        assert_eq!(events[1].exp, 105);
    }

    #[test]
    fn deduplicates_repeated_frames_and_primes() {
        let mut parser = ExpParser::new();
        let frame = lines(&[
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70.",
        ]);
        assert_eq!(parser.prime(&frame), 2);
        assert!(parser.parse_frame(&frame).is_empty());
        let next = lines(&[
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70.",
            "20:39:34 Кабан погибает. Получено опыта: 124.",
        ]);
        let events = parser.parse_frame(&next);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].exp, 124);
    }

    #[test]
    fn skips_old_history_and_handles_spaces() {
        let mut parser = ExpParser::new();
        // Фиксируем «текущее» время рядом со строками: иначе near_now зависит от
        // системных часов и тест падает, когда 20:30 попадает в окно 2 часов, а 20:39 — нет.
        parser.clock_override = Some((20, 39, 10));
        let events = parser.parse_frame(&lines(&[
            "20:39:00 Кабан погибает. Получено опыта: 70.",
            "20:39:05 Жук Носорог погибает. Получено опыта: 1 234.",
            "20:30:00 Старый моб погибает. Получено опыта: 5.",
        ]));
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].exp, 1234);
    }

    #[test]
    fn two_kills_in_one_second() {
        let mut parser = ExpParser::new();
        let events = parser.parse_frame(&lines(&[
            "20:39:56 Желудь погибает. Получено опыта: 70.",
            "20:39:56 Желудь погибает. Получено опыта: 70.",
        ]));
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn kill_without_exp_counts_as_kill_with_zero_exp() {
        let mut parser = ExpParser::new();
        let events = parser.parse_frame(&lines(&[
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает.",
            "15:05:01 Мерцающая Жужа погибает.",
            "15:05:02 Кабан погибает. Получено опыта: 70.",
            "15:05:03 Жук погибает. Получено опыта: 0.",
            "15:05:04 ... погибает.",
            "15:05:05 Я погибает.",
        ]));
        assert_eq!(events.len(), 4, "опытная строка не должна задваиваться: {:?}", events);
        assert_eq!(events[0], KillEvent { monster: "Мерцающая Жужа".into(), exp: 0, time: "15:04:58".into() });
        assert_eq!(events[1].exp, 0);
        assert_eq!(events[2].exp, 0);
        assert_eq!(events[3], KillEvent { monster: "Кабан".into(), exp: 70, time: "15:05:02".into() });
        assert_eq!(parser.dropped, 3, "опыт 0, пустое имя и имя из 1 буквы отбрасываются");
    }

    #[test]
    fn kill_only_prime_and_dedupe() {
        let mut parser = ExpParser::new();
        let frame = lines(&[
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает.",
        ]);
        assert_eq!(parser.prime(&frame), 2);
        assert!(parser.parse_frame(&frame).is_empty());
        let next = lines(&[
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает.",
            "15:05:02 Жук погибает.",
        ]);
        let events = parser.parse_frame(&next);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0], KillEvent { monster: "Жук".into(), exp: 0, time: "15:05:02".into() });
    }

    #[test]
    fn kill_only_without_time_deduplicates_by_name_and_exp() {
        let mut parser = ExpParser::new();
        let events = parser.parse_frame(&lines(&[
            "Мерцающая Жужа погибает.",
            "Мерцающая Жужа погибает.",
            "Жук погибает.",
        ]));
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].monster, "Мерцающая Жужа");
        assert_eq!(events[0].exp, 0);
        assert_eq!(events[0].time, "");
        assert_eq!(events[1].monster, "Жук");
        assert_eq!(parser.duplicates, 1);
    }

    fn test_book(threshold: f64) -> MonsterBook {
        let names: Vec<String> = [
            "Кабан",
            "Жук",
            "Жук Носорог",
            "Луговая Жужа",
            "Мерцающая Жужа",
            "Зомби Воин",
            "Зомби воин",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        MonsterBook::from_names(&names, threshold)
    }

    #[test]
    fn canonicalizes_monster_names_with_book() {
        let mut parser = ExpParser::new().with_monsters(test_book(0.82));
        let events = parser.parse_frame(&lines(&[
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
            "20:39:30 Кабан ООО погибает.",
            "20:39:31 Неизвестный моб погибает. Получено опыта: 5.",
            "20:39:32 Зомби воин погибает. Получено опыта: 7.",
        ]));
        let monsters: Vec<&str> = events.iter().map(|e| e.monster.as_str()).collect();
        assert_eq!(
            monsters,
            vec!["Луговая Жужа", "Жук Носорог", "Кабан", "Неизвестный моб", "Зомби Воин"]
        );
        assert_eq!(events[2].exp, 0, "kill-only сохраняет опыт 0");
        assert_eq!(events[3].exp, 5);
    }

    #[test]
    fn canonical_dedupe_without_time_kill_only_and_prime() {
        let mut parser = ExpParser::new().with_monsters(test_book(0.82));
        let events = parser.parse_frame(&lines(&[
            "Кабан погибает.",
            "Кабан ООО погибает.",
            "Луковая Жужа погибает.",
            "Луговая Жужа погибает.",
        ]));
        assert_eq!(events.len(), 2, "OCR-варианты одного имени без времени — дубль: {:?}", events);
        assert_eq!(events[0], KillEvent { monster: "Кабан".into(), exp: 0, time: "".into() });
        assert_eq!(events[1], KillEvent { monster: "Луговая Жужа".into(), exp: 0, time: "".into() });
        assert_eq!(parser.duplicates, 2);

        let mut primed = ExpParser::new().with_monsters(test_book(0.82));
        assert_eq!(primed.prime(&lines(&["20:39:28 Луковая Жужа погибает. Получено опыта: 14."])), 1);
        let events = primed.parse_frame(&lines(&[
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
        ]));
        assert_eq!(events.len(), 1, "prime запомнил канонический ключ");
        assert_eq!(events[0].monster, "Жук Носорог");
        assert_eq!(events[0].exp, 105);
    }

    #[test]
    fn set_monster_threshold_affects_parser() {
        let mut parser = ExpParser::new().with_monsters(test_book(0.95));
        let events = parser.parse_frame(&lines(&[
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
        ]));
        assert_eq!(events[0].monster, "Луковая Жужа", "порог 0.95 не пропускает опечатку");
        parser.set_monster_threshold(0.82);
        assert_eq!(parser.monster_book().unwrap().threshold, 0.82);
        let events = parser.parse_frame(&lines(&[
            "20:39:29 Луковая Жужа погибает. Получено опыта: 14.",
        ]));
        assert_eq!(events[0].monster, "Луговая Жужа");
    }
}
===== END FILE: ui-rune/src/engine/exp.rs =====
