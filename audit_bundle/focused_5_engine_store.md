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


<!-- Фокус 3c: хранилище SQLite (store.rs) и команды (commands.rs). Включённые файлы: ui-rune/src/engine/store.rs, ui-rune/src/engine/commands.rs -->


===== FILE: ui-rune/src/engine/store.rs (5573 lines, 256246 bytes) =====
//! Хранилище движка: пути, JSON-настройки, SQLite (`loottrack.db`, `cards.db`),
//! книга цен/алиасов (порт `paths.py`, `jsonio.py`, `config.py`, `data/db.py`,
//! `data/prices.py`, `data/cards.py`, `data/types.py`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{Local, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::parser::{normalize, trigrams, Match, SequenceMatcher};

// ---------------------------------------------------------------------------
// Пути приложения
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub project_dir: PathBuf,
    pub exe_dir: PathBuf,
    pub resource_dirs: Vec<PathBuf>,
}

impl Paths {
    pub fn new(project: &str, data_dir: Option<&str>) -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let project_dir = PathBuf::from(project);
        let data = data_dir.map(PathBuf::from).unwrap_or_else(|| project_dir.clone());
        let mut resource_dirs: Vec<PathBuf> = Vec::new();
        for dir in [&data, &exe_dir, &project_dir] {
            if !resource_dirs.iter().any(|d| d == dir) {
                resource_dirs.push(dir.clone());
            }
        }
        Self { data_dir: data, project_dir, exe_dir, resource_dirs }
    }

    pub fn settings_file(&self) -> PathBuf { self.data_dir.join("settings.json") }
    pub fn config_file(&self) -> PathBuf { self.data_dir.join("config.json") }
    pub fn prices_file(&self) -> PathBuf { self.data_dir.join("prices.json") }
    pub fn aliases_file(&self) -> PathBuf { self.data_dir.join("aliases.json") }
    pub fn sessions_dir(&self) -> PathBuf { self.data_dir.join("sessions") }
    pub fn db_file(&self) -> PathBuf { self.data_dir.join("loottrack.db") }
    pub fn db_marker(&self) -> PathBuf { self.data_dir.join("loottrack.db.migrated") }
    pub fn cards_db(&self) -> PathBuf {
        for dir in &self.resource_dirs {
            let p = dir.join("cards.db");
            if p.is_file() {
                return p;
            }
        }
        self.data_dir.join("cards.db")
    }
    pub fn monsters_db(&self) -> PathBuf {
        for dir in &self.resource_dirs {
            let p = dir.join("monsters.db");
            if p.is_file() {
                return p;
            }
        }
        self.data_dir.join("monsters.db")
    }
    pub fn locations_db(&self) -> PathBuf {
        for dir in &self.resource_dirs {
            let p = dir.join("locations.db");
            if p.is_file() {
                return p;
            }
        }
        self.data_dir.join("locations.db")
    }
    pub fn log_file(&self) -> PathBuf { self.data_dir.join("loottrack.log") }
    pub fn trace_file(&self) -> PathBuf { self.data_dir.join("trace.log") }
    pub fn first_existing_dir(&self, name: &str) -> PathBuf {
        for dir in &self.resource_dirs {
            let p = dir.join(name);
            if p.is_dir() {
                return p;
            }
        }
        self.data_dir.join(name)
    }
    pub fn sounds_dir(&self) -> PathBuf { self.first_existing_dir("sounds") }
    pub fn tesseract_dir(&self) -> PathBuf { self.first_existing_dir("Tesseract-OCR") }
    pub fn ensure_dirs(&self) {
        let _ = fs::create_dir_all(self.sessions_dir());
    }
}

// ---------------------------------------------------------------------------
// JSON (jsonio.py)
// ---------------------------------------------------------------------------

/// Чтение JSON с терпимостью к BOM; повреждённый файл переименовывается в `.broken`.
pub fn read_json(path: &Path, default: Value) -> Value {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return default,
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    match serde_json::from_slice::<Value>(bytes) {
        Ok(v) => v,
        Err(err) => {
            super::log_warn("jsonio", &format!("Не удалось прочитать {}: {}", path.display(), err));
            let mut os = path.as_os_str().to_os_string();
            os.push(".broken");
            let broken = PathBuf::from(os);
            let _ = fs::rename(path, &broken);
            default
        }
    }
}

pub fn read_json_opt(path: &Path) -> Option<Value> {
    let v = read_json(path, Value::Null);
    if v.is_null() { None } else { Some(v) }
}

pub fn serialize_pretty(data: &Value) -> String {
    serde_json::to_string_pretty(data).unwrap_or_else(|_| "{}".to_string())
}

pub fn write_json(path: &Path, data: &Value) -> bool {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let text = serialize_pretty(data);
    write_text_atomic(path, &text)
}

pub fn write_text_atomic(path: &Path, text: &str) -> bool {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".to_string());
    let tmp = parent.join(format!("{}.{}.tmp", name, std::process::id()));
    let ok = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.flush()?;
        drop(f);
        fs::rename(&tmp, path)?;
        Ok(())
    })()
    .is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
        super::log_error("jsonio", &format!("Не удалось записать {}", path.display()));
    }
    ok
}

/// JSON-объект с сохранением порядка ключей (prices.json/aliases.json).
pub fn write_json_ordered(path: &Path, pairs: &[(String, Value)], indent: bool) -> bool {
    let mut out = String::from("{");
    let n = pairs.len();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if indent {
            out.push('\n');
            out.push_str("  ");
        } else if i > 0 {
            out.push(' ');
        }
        out.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".to_string()));
        out.push_str(if indent { ": " } else { ": " });
        out.push_str(&serde_json::to_string(v).unwrap_or_else(|_| "null".to_string()));
        if i + 1 < n {
            out.push(',');
        }
    }
    if indent && n > 0 {
        out.push('\n');
    }
    out.push('}');
    write_text_atomic(path, &out)
}

/// Минимальный ZIP (метод STORED) без внешних зависимостей: достаточно для
/// резервных копий (Windows Explorer и Python zipfile читают такой архив).
pub fn write_zip_stored(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                if crc & 1 != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut push16 = |buf: &mut Vec<u8>, v: u16| buf.extend_from_slice(&v.to_le_bytes());
    let mut push32 = |buf: &mut Vec<u8>, v: u32| buf.extend_from_slice(&v.to_le_bytes());
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let offset = out.len() as u32;
        // Local file header
        push32(&mut out, 0x0403_4b50);
        push16(&mut out, 20);
        push16(&mut out, 0x0800); // UTF-8 имена
        push16(&mut out, 0); // stored
        push16(&mut out, 0); // time
        push16(&mut out, 0x0021); // date 1980-01-01
        push32(&mut out, crc);
        push32(&mut out, data.len() as u32);
        push32(&mut out, data.len() as u32);
        push16(&mut out, name_bytes.len() as u16);
        push16(&mut out, 0);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        // Central directory entry
        push32(&mut central, 0x0201_4b50);
        push16(&mut central, 20);
        push16(&mut central, 20);
        push16(&mut central, 0x0800);
        push16(&mut central, 0);
        push16(&mut central, 0);
        push16(&mut central, 0x0021);
        push32(&mut central, crc);
        push32(&mut central, data.len() as u32);
        push32(&mut central, data.len() as u32);
        push16(&mut central, name_bytes.len() as u16);
        push16(&mut central, 0);
        push16(&mut central, 0);
        push16(&mut central, 0);
        push16(&mut central, 0);
        push32(&mut central, 0);
        push32(&mut central, offset);
        central.extend_from_slice(name_bytes);
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    // End of central directory
    push32(&mut out, 0x0605_4b50);
    push16(&mut out, 0);
    push16(&mut out, 0);
    push16(&mut out, entries.len() as u16);
    push16(&mut out, entries.len() as u16);
    push32(&mut out, central_size);
    push32(&mut out, central_offset);
    push16(&mut out, 0);
    fs::write(path, out).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Settings (config.py)
// ---------------------------------------------------------------------------

pub fn default_tiers() -> Vec<Value> {
    let mk = |threshold: i64, animation: &str| {
        json!({"threshold": threshold, "sound": "game.mp3", "animation": animation})
    };
    vec![
        mk(5000, "none"),
        mk(10000, "none"),
        mk(30000, "coins"),
        mk(100000, "fireworks"),
        mk(1000000, "cards"),
    ]
}

/// Старый короткий список мирных локаций по умолчанию (как в Python-эталоне).
/// Хранится в `default_settings()` для совместимости parity; если пользователь
/// не сохранял свой список (`engine.excluded_customized != true`), движок
/// действенно использует `DEFAULT_EXCLUDED_LOCATIONS`.
pub const LEGACY_DEFAULT_EXCLUDED_LOCATIONS: &[&str] = &["Столица Варлон", "Аранта", "Башня Ксеноса"];

/// Мирные локации по умолчанию (без монстров): столицы, все «Призыв», «Малая»,
/// «Квестовая», «Квестовая,Ивент» и PvP-арены без фарма.
pub const DEFAULT_EXCLUDED_LOCATIONS: &[&str] = &[
    // Столица
    "Аранта",
    "Столица Варлон",
    // Призыв
    "Арена замка Алнор",
    "Арена замка Вальден",
    "Арена замка Гордон",
    "Арена замка Жоке",
    "Арена замка Икар",
    "Арена замка Иф",
    "Арена замка Литан",
    "Арена замка Морглес",
    "Арена замка Фрок",
    "Арена замка Эйдон",
    "Таинственный остров",
    // Призыв,Ивент
    "Вершина Исфьелля",
    // Малая
    "Академия Магии",
    "Академия Магии (Аранта)",
    "Академия Точности",
    "Академия Точности (Аранта)",
    "Академия силы",
    "Башня Ксеноса",
    "Башня Теллура",
    "Больница имени Лакоты",
    "Гостиница \"Коталон\"",
    "Дворец Далавара",
    "Зал замка Алнор",
    "Зал замка Вальден",
    "Зал замка Гордон",
    "Зал замка Жоке",
    "Зал замка Икар",
    "Зал замка Иф",
    "Зал замка Литан",
    "Зал замка Морглес",
    "Зал замка Фрок",
    "Зал замка Эйдон",
    "Комната номер 103",
    "Королевский дворец",
    "Мельница",
    "НАФИК",
    "Подвал мельницы",
    "Подвал с элениумным очистителем",
    "Подсобка",
    "Покои Кардинала",
    "Проход в покои Кардинала",
    "Собор Елены Всеслышащей",
    "Таверна",
    "Таверна \"Сломанный меч\"",
    "Тайная Канцелярия (Аранта)",
    "Тайная канцелярия",
    "Трактир \"Минога\"",
    "Тронный зал",
    "Тюрьма \"Полярный морок\"",
    "Тюрьма велинга",
    "Фабрика Ганменов",
    "Храм даров Ауры",
    "Центральная Алхимическая Лаборатория",
    "Экспедиционный Корпус",
    // Квестовая
    "Безразмерный сундук",
    "Внутренняя комната мельницы",
    "Волчье логово",
    "Деревня Морток",
    "Деревня гоблинов",
    "Деревня шамана",
    "Жуже-хранилище",
    "Застенки Инквизитора",
    "Инкубатор",
    "Испытание воинов",
    "Испытание воров",
    "Испытание лучников",
    "Испытание магов",
    "Кваник (квест)",
    "Королевский дворец (квест)",
    "Лаборатория Дорфа",
    "Материализатор желаний",
    "Мир снов",
    "Неудачный сон Керки",
    "Огород Коннора Барра",
    "Плато вечных льдов",
    "Подземелье Локера",
    "Подземный огород",
    "Подозрительная пещера",
    "Подпольный завод",
    "Ритуальный Мир снов Аквы",
    "Скверна 1",
    "Скверна 2",
    "Скверна 3",
    "Скверна 4",
    "Скверна 5",
    "Скверна 6",
    "Склад алхимических отходов",
    "Сумрачная пещера. Усмирение восстания",
    "Тайная пещера магов",
    "Тайный проход из покоев канцлера",
    "Тюрьма Тайной Канцелярии",
    "Тёмная башня",
    "Убежище Бронни",
    "Центральная алхимическая лаборатория",
    "Эндинополис (квест)",
    // Квестовая,Ивент
    "Безумный пикник",
    "Деструкт-о-мания",
    "Запутанный сад",
    "Зеркальные миры",
    "Испорченное время",
    "Лабиринт Минотавра",
    "Охота на лягушек",
    // PvP без фарма
    "Арена",
    "Поле боя",
];

pub fn default_settings() -> Value {
    json!({
        "hud": {
            "x": 100,
            "y": 100,
            "opacity": 0.92,
            "compact": false,
            "font_size": 11,
            "scale": 1.0,
            "theme": "glass"
        },
        "engine": {
            "interval": 0.25,
            "ocr_lang": "rus+eng",
            "ocr_workers": "auto",
            "autosave_seconds": 300,
            "location_scan_seconds": 15,
            "location_scan_fast": 3.0,
            "force_ocr_seconds": 6.0,
            "ocr_min_gap": 1.0,
            "force_silence": 4,
            "fuzzy_threshold": 0.82,
            "fuzzy_max_distance": 2,
            "ocr_scale": 2,
            "exp_enabled": true,
            "exp_hud": true,
            "excluded_locations": LEGACY_DEFAULT_EXCLUDED_LOCATIONS
        },
        "trace": { "ocr": true },
        "alerts": { "enabled": true, "volume": 0.8, "tiers": [] },
        "fx": { "threshold": 0, "duration_seconds": 2.2, "intensity": 1.0, "monitor": 0 },
        "wizard": { "done": false },
        "cards": { "sign_price": 50000 }
    })
}

fn deep_merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => deep_merge(existing, v),
                    _ => { b.insert(k.clone(), v.clone()); }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

pub struct Settings {
    pub path: PathBuf,
    data: Value,
    dirty: bool,
}

impl Settings {
    pub fn load(path: PathBuf) -> Self {
        let mut data = default_settings();
        let raw = read_json(&path, json!({}));
        if raw.is_object() {
            deep_merge(&mut data, &raw);
        }
        let mut s = Self { path, data, dirty: false };
        let tiers_empty = s
            .get("alerts.tiers")
            .and_then(|v| v.as_array().map(|a| a.is_empty()))
            .unwrap_or(true);
        if tiers_empty {
            if let Some(alerts) = s.data.get_mut("alerts").and_then(Value::as_object_mut) {
                alerts.insert("tiers".to_string(), Value::Array(default_tiers()));
            }
            s.dirty = true;
            s.flush();
        }
        s
    }

    pub fn get(&self, dotted: &str) -> Option<Value> {
        let mut node = &self.data;
        for part in dotted.split('.') {
            node = node.as_object()?.get(part)?;
        }
        if node.is_null() { None } else { Some(node.clone()) }
    }

    pub fn get_or(&self, dotted: &str, default: Value) -> Value {
        self.get(dotted).unwrap_or(default)
    }

    pub fn get_f64(&self, dotted: &str, default: f64) -> f64 {
        self.get(dotted).and_then(|v| v.as_f64()).unwrap_or(default)
    }

    pub fn get_i64(&self, dotted: &str, default: i64) -> i64 {
        self.get(dotted).and_then(value_as_int).unwrap_or(default)
    }

    pub fn get_bool(&self, dotted: &str, default: bool) -> bool {
        self.get(dotted).and_then(|v| v.as_bool()).unwrap_or(default)
    }

    pub fn get_str(&self, dotted: &str, default: &str) -> String {
        self.get(dotted).and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_else(|| default.to_string())
    }

    pub fn set(&mut self, dotted: &str, value: Value, save: bool) {
        let parts: Vec<&str> = dotted.split('.').collect();
        let mut node = &mut self.data;
        for (i, part) in parts.iter().enumerate() {
            if i + 1 == parts.len() {
                if let Some(obj) = node.as_object_mut() {
                    obj.insert((*part).to_string(), value);
                }
                break;
            }
            if !node.get(*part).map(|v| v.is_object()).unwrap_or(false) {
                if let Some(obj) = node.as_object_mut() {
                    obj.insert((*part).to_string(), json!({}));
                }
            }
            node = node.get_mut(*part).unwrap();
        }
        self.dirty = true;
        if save { self.flush(); }
    }

    pub fn patch(&mut self, values: &Value, save: bool) {
        deep_merge(&mut self.data, values);
        self.dirty = true;
        if save { self.flush(); }
    }

    pub fn flush(&mut self) -> bool {
        if !self.dirty { return false; }
        if write_json(&self.path, &self.data) {
            self.dirty = false;
            true
        } else {
            false
        }
    }

    pub fn ensure_file(&mut self) -> bool {
        if self.path.exists() { return false; }
        self.dirty = true;
        self.flush();
        self.path.exists()
    }

    pub fn reset(&mut self) {
        self.data = default_settings();
        if let Some(alerts) = self.data.get_mut("alerts").and_then(Value::as_object_mut) {
            alerts.insert("tiers".to_string(), Value::Array(default_tiers()));
        }
        self.dirty = true;
        self.flush();
    }

    pub fn data(&self) -> Value {
        self.data.clone()
    }

    pub fn excluded_locations(&self) -> HashSet<String> {
        let configured: Vec<String> = self
            .get("engine.excluded_locations")
            .and_then(|v| v.as_array().cloned())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        // Пока пользователь не сохранял свой список (нет флага
        // `engine.excluded_customized`), старый дефолтный набор из трёх локаций
        // раскрывается в расширенный список мирных локаций. Сохранённый
        // пользователем список (даже совпавший со старым дефолтом) не трогаем.
        let customized = self.get_bool("engine.excluded_customized", false);
        let legacy_keys: HashSet<String> = LEGACY_DEFAULT_EXCLUDED_LOCATIONS
            .iter()
            .map(|s| excluded_key(s))
            .collect();
        let configured_keys: HashSet<String> = configured.iter().map(|s| excluded_key(s)).collect();
        let is_legacy_default = configured.len() == LEGACY_DEFAULT_EXCLUDED_LOCATIONS.len()
            && configured_keys == legacy_keys;
        let effective: Vec<String> = if !customized && is_legacy_default {
            DEFAULT_EXCLUDED_LOCATIONS.iter().map(|s| s.to_string()).collect()
        } else {
            configured
        };
        effective
            .iter()
            .map(|s| excluded_key(s))
            .filter(|s| !s.is_empty())
            .collect()
    }
}

/// Нормализованный ключ названия локации для списка мирных: как в `LocationBook`
/// (регистр, ё→е, латинские двойники, пунктуация/пробелы) и без приставки
/// «Столица » (на случай старого написания «Варлон» без приставки).
pub fn excluded_key(name: &str) -> String {
    let loose = crate::engine::parser::loose_location_key(name);
    let stripped = loose.strip_prefix("столица ").unwrap_or(&loose);
    stripped.trim().to_string()
}

pub fn value_as_int(v: Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        Value::Bool(b) => Some(if b { 1 } else { 0 }),
        _ => None,
    }
}

pub fn as_int(v: Option<&Value>) -> i64 {
    v.and_then(|x| value_as_int(x.clone())).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Слотовые предметы: отображаемые имена и ключи цен
// ---------------------------------------------------------------------------

/// Максимальное число слотов (оружие 0–3; экипировка 0–1).
pub const MAX_SLOTS: i64 = 3;

/// Склонение «слот»: 1 слот, 2 слота, 3 слота.
pub fn slot_word(slots: i64) -> &'static str {
    if slots == 1 {
        "слот"
    } else {
        "слота"
    }
}

/// Отображаемое имя предмета с учётом слотов: `base` при 0, иначе
/// `base (N слот/слота)`. Слотовые варианты — отдельные предметы.
pub fn slot_key(base: &str, slots: i64) -> String {
    let slots = slots.clamp(0, MAX_SLOTS);
    if slots <= 0 {
        base.to_string()
    } else {
        format!("{} ({} {})", base, slots, slot_word(slots))
    }
}

/// Разбирает отображаемое имя на `(базовое имя, слоты)`; без суффикса — `(имя, 0)`.
pub fn parse_slot_key(name: &str) -> (String, i64) {
    let trimmed = name.trim();
    for slots in 1..=MAX_SLOTS {
        let suffix = format!(" ({} {})", slots, slot_word(slots));
        if let Some(base) = trimmed.strip_suffix(&suffix) {
            return (base.trim_end().to_string(), slots);
        }
    }
    (trimmed.to_string(), 0)
}

// ---------------------------------------------------------------------------
// SQLite (data/db.py)
// ---------------------------------------------------------------------------

/// Версия схемы SQLite (v2 — нормализованные факты сессий; v3 — цены со слотами;
/// v4 — колонка character у сессий).
pub const SCHEMA_VERSION: &str = "4";
const SCHEMA_VERSION_V3: &str = "3";
const SCHEMA_VERSION_V2: &str = "2";
const SCHEMA_VERSION_V1: &str = "1";
const MAX_EVENT_LOG: usize = 800;
const LOCATION_SEP: char = '\u{1f}';

/// Схема v3. `IF NOT EXISTS` позволяет применять её к свежей БД и к уже
/// мигрированной; v1 → v2 → v3 мигрирует `Database::open` с бэкапами.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS prices (
    name TEXT NOT NULL,
    slots INTEGER NOT NULL DEFAULT 0,
    price INTEGER NOT NULL,
    PRIMARY KEY (name, slots)
);
CREATE TABLE IF NOT EXISTS aliases (
    raw TEXT PRIMARY KEY,
    target TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file TEXT UNIQUE NOT NULL,
    date TEXT,
    duration INTEGER NOT NULL DEFAULT 0,
    gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    per_hour INTEGER NOT NULL DEFAULT 0,
    items_count INTEGER NOT NULL DEFAULT 0,
    unknown_items INTEGER NOT NULL DEFAULT 0,
    location TEXT,
    character TEXT,
    saved_at TEXT,
    payload TEXT,
    exp INTEGER NOT NULL DEFAULT 0,
    exp_per_hour INTEGER NOT NULL DEFAULT 0,
    kills_total INTEGER NOT NULL DEFAULT 0,
    unknown_count INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_sessions_date ON sessions(date);
CREATE TABLE IF NOT EXISTS session_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    qty INTEGER NOT NULL DEFAULT 0,
    price INTEGER,
    value INTEGER NOT NULL DEFAULT 0,
    location TEXT,
    time TEXT
);
CREATE INDEX IF NOT EXISTS idx_items_session ON session_items(session_id);
CREATE INDEX IF NOT EXISTS idx_items_name ON session_items(name);
CREATE TABLE IF NOT EXISTS session_unknowns (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    qty INTEGER NOT NULL DEFAULT 0,
    location TEXT
);
CREATE INDEX IF NOT EXISTS idx_unknowns_session ON session_unknowns(session_id);
CREATE INDEX IF NOT EXISTS idx_unknowns_name ON session_unknowns(name);
CREATE TABLE IF NOT EXISTS session_kills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    monster TEXT NOT NULL,
    qty INTEGER NOT NULL DEFAULT 0,
    location TEXT
);
CREATE INDEX IF NOT EXISTS idx_kills_session ON session_kills(session_id);
CREATE TABLE IF NOT EXISTS session_locations (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    location TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0,
    gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    exp INTEGER NOT NULL DEFAULT 0,
    kills_total INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (session_id, location)
);
CREATE INDEX IF NOT EXISTS idx_locations_session ON session_locations(session_id);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

pub fn now_iso_seconds() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn now_history_date() -> String {
    Local::now().format("%Y-%m-%d %H:%M").to_string()
}

pub fn parse_saved_at_date(saved_at: &str) -> Option<String> {
    let text = saved_at.trim();
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(text, fmt) {
            return Some(dt.format("%Y-%m-%d %H:%M").to_string());
        }
    }
    None
}

fn entry_date(payload: &Value, fallback: &str) -> String {
    let saved_at = payload.get("saved_at").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if !saved_at.is_empty() {
        if let Some(date) = parse_saved_at_date(&saved_at) {
            return date;
        }
    }
    let fallback = fallback.trim();
    if !fallback.is_empty() {
        return fallback.to_string();
    }
    now_history_date()
}

fn payload_locations(payload: &Value) -> Vec<(String, i64, i64, i64, i64)> {
    let mut rows: Vec<(String, i64, i64, i64, i64)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(stats) = payload.get("location_stats").and_then(Value::as_array) {
        for stat in stats {
            let name = stat.get("location").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if name.is_empty() || seen.contains(&name) {
                continue;
            }
            seen.insert(name.clone());
            rows.push((
                name,
                as_int(stat.get("seconds")),
                as_int(stat.get("gold")),
                as_int(stat.get("items_value")),
                as_int(stat.get("total")),
            ));
        }
    }
    if rows.is_empty() {
        let name = payload
            .get("location")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Неизвестно".to_string());
        rows.push((
            name,
            as_int(payload.get("elapsed_seconds")),
            as_int(payload.get("gold_picked")),
            as_int(payload.get("items_value")),
            as_int(payload.get("total")),
        ));
    }
    rows
}

// ---------------------------------------------------------------------------
// Нормализованные факты сессии (схема v2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ItemFact {
    pub name: String,
    pub qty: i64,
    /// Цена за штуку на момент получения; `None` — неизвестна (старая сессия без журнала).
    pub price: Option<i64>,
    pub value: i64,
    pub location: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnknownFact {
    pub name: String,
    pub qty: i64,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KillFact {
    pub monster: String,
    pub qty: i64,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LocationFact {
    pub location: String,
    pub seconds: i64,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub exp: i64,
    pub kills_total: i64,
}

#[derive(Debug, Clone, Default)]
pub struct SessionFacts {
    pub items: Vec<ItemFact>,
    pub unknowns: Vec<UnknownFact>,
    pub kills: Vec<KillFact>,
    pub locations: Vec<LocationFact>,
}

/// Сессия с нормализованными фактами для аналитики (без JSON payload).
#[derive(Debug, Clone, Default)]
pub struct SessionRecord {
    pub file: String,
    pub date: String,
    pub duration: i64,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub per_hour: i64,
    pub items_count: i64,
    pub unknown_items: i64,
    pub unknown_count: i64,
    pub exp: i64,
    pub exp_per_hour: i64,
    pub kills_total: i64,
    pub location: String,
    /// Ник персонажа сессии («Неизвестно» для старых сессий без ника).
    pub character: String,
    pub items: Vec<ItemFact>,
    pub kills: Vec<KillFact>,
    pub locations: Vec<LocationFact>,
}

/// Строка истории неизвестных по сохранённым сессиям.
#[derive(Debug, Clone, PartialEq)]
pub struct UnknownHistoryRow {
    pub name: String,
    pub qty: i64,
    pub last_date: String,
    pub sessions: i64,
}

fn payload_primary_location(payload: &Value) -> String {
    payload
        .get("location")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Неизвестно")
        .to_string()
}

fn value_as_opt_int(v: Option<&Value>) -> Option<i64> {
    match v {
        None | Some(Value::Null) => None,
        Some(x) => value_as_int(x.clone()),
    }
}

fn event_location(ev: &Value, primary: &str) -> String {
    ev.get("location")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(primary)
        .to_string()
}

/// Строит нормализованные факты из payload сессии (v1 или новый формат).
pub fn facts_from_payload(payload: &Value) -> SessionFacts {
    let mut facts = SessionFacts::default();
    let primary = payload_primary_location(payload);
    let events: Vec<&Value> = payload
        .get("event_log")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().collect())
        .unwrap_or_default();

    // Предметы: журнал (если он есть) или словарь items старой сессии.
    if !events.is_empty() {
        for ev in &events {
            if ev.get("type").and_then(Value::as_str) != Some("item") {
                continue;
            }
            let name = ev.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            facts.items.push(ItemFact {
                name,
                qty: as_int(ev.get("quantity")),
                price: value_as_opt_int(ev.get("price")),
                value: as_int(ev.get("total")),
                location: event_location(ev, &primary),
                time: ev.get("time").and_then(Value::as_str).unwrap_or("").to_string(),
            });
        }
    } else if let Some(items) = payload.get("items").and_then(Value::as_object) {
        for (name, qty_v) in items {
            let name = name.trim().to_string();
            let qty = value_as_int(qty_v.clone()).unwrap_or(0);
            if name.is_empty() || qty <= 0 {
                continue;
            }
            facts.items.push(ItemFact {
                name,
                qty,
                price: None,
                value: 0,
                location: primary.clone(),
                time: String::new(),
            });
        }
    }

    // Неизвестные: из итогового словаря unknown; локация — из совпадающего события.
    if let Some(unknown) = payload.get("unknown").and_then(Value::as_object) {
        for (name, qty_v) in unknown {
            let name = name.trim().to_string();
            let qty = value_as_int(qty_v.clone()).unwrap_or(0);
            if name.is_empty() || qty <= 0 {
                continue;
            }
            let location = events
                .iter()
                .find_map(|ev| {
                    if ev.get("type").and_then(Value::as_str) == Some("item_unknown")
                        && ev.get("name").and_then(Value::as_str) == Some(name.as_str())
                    {
                        Some(event_location(ev, &primary))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| primary.clone());
            facts.unknowns.push(UnknownFact { name, qty, location });
        }
    }

    // Локации: из location_stats (или fallback-строки payload_locations).
    let stats: Vec<&Value> = payload
        .get("location_stats")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().collect())
        .unwrap_or_default();
    let has_per_loc_exp = stats.iter().any(|s| s.get("exp").is_some());
    let has_per_loc_kills = stats.iter().any(|s| s.get("kills").and_then(Value::as_object).is_some());
    let mut loc_rows: Vec<LocationFact> = Vec::new();
    for stat in &stats {
        let name = stat
            .get("location")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Неизвестно")
            .to_string();
        if loc_rows.iter().any(|row| row.location == name) {
            continue;
        }
        let kills_map = stat.get("kills").and_then(Value::as_object);
        let kills_total = kills_map
            .map(|m| m.values().map(|v| value_as_int(v.clone()).unwrap_or(0).max(0)).sum::<i64>())
            .unwrap_or(0);
        loc_rows.push(LocationFact {
            location: name,
            seconds: as_int(stat.get("seconds")),
            gold: as_int(stat.get("gold")),
            items_value: as_int(stat.get("items_value")),
            total: as_int(stat.get("total")),
            exp: if has_per_loc_exp { as_int(stat.get("exp")) } else { 0 },
            kills_total: if has_per_loc_kills { kills_total } else { 0 },
        });
    }
    if loc_rows.is_empty() {
        for (location, seconds, gold, items_value, total) in payload_locations(payload) {
            loc_rows.push(LocationFact {
                location,
                seconds,
                gold,
                items_value,
                total,
                exp: 0,
                kills_total: 0,
            });
        }
    }

    // Убийства по локациям (новый формат) + остаток на основную локацию.
    let mut kill_totals: HashMap<String, i64> = HashMap::new();
    if let Some(kills_map) = payload.get("kills").and_then(Value::as_object) {
        for (monster, qty_v) in kills_map {
            let monster = monster.trim().to_string();
            let qty = value_as_int(qty_v.clone()).unwrap_or(0);
            if !monster.is_empty() && qty > 0 {
                kill_totals.insert(monster, qty);
            }
        }
    }
    let mut assigned: HashMap<String, i64> = HashMap::new();
    for stat in &stats {
        let Some(map) = stat.get("kills").and_then(Value::as_object) else { continue };
        let loc = stat
            .get("location")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Неизвестно")
            .to_string();
        for (monster, qty_v) in map {
            let monster = monster.trim().to_string();
            let qty = value_as_int(qty_v.clone()).unwrap_or(0);
            if monster.is_empty() || qty <= 0 {
                continue;
            }
            facts.kills.push(KillFact { monster: monster.clone(), qty, location: loc.clone() });
            *assigned.entry(monster).or_insert(0) += qty;
        }
    }
    let session_kills_total: i64 = kill_totals.values().sum();
    for (monster, qty) in &kill_totals {
        let rest = *qty - assigned.get(monster).copied().unwrap_or(0);
        if rest > 0 {
            facts.kills.push(KillFact { monster: monster.clone(), qty: rest, location: primary.clone() });
            *assigned.entry(monster.clone()).or_insert(0) += rest;
            if has_per_loc_kills {
                let idx = loc_rows.iter().position(|row| row.location == primary).unwrap_or_else(|| {
                    loc_rows.push(LocationFact {
                        location: primary.clone(),
                        seconds: 0,
                        gold: 0,
                        items_value: 0,
                        total: 0,
                        exp: 0,
                        kills_total: 0,
                    });
                    loc_rows.len() - 1
                });
                loc_rows[idx].kills_total += rest;
            }
        }
    }

    // Опыт: если в location_stats нет полной разбивки (старый формат или часть
    // убийств до определения локации) — остаток на основную локацию.
    let session_exp = as_int(payload.get("exp")).max(0);
    let assigned_exp: i64 = loc_rows.iter().map(|row| row.exp.max(0)).sum();
    if session_exp > assigned_exp {
        let extra = session_exp - assigned_exp;
        let idx = loc_rows.iter().position(|row| row.location == primary).unwrap_or_else(|| {
            loc_rows.push(LocationFact {
                location: primary.clone(),
                seconds: 0,
                gold: 0,
                items_value: 0,
                total: 0,
                exp: 0,
                kills_total: 0,
            });
            loc_rows.len() - 1
        });
        loc_rows[idx].exp += extra;
    }
    if !has_per_loc_kills && session_kills_total > 0 {
        let idx = loc_rows.iter().position(|row| row.location == primary).unwrap_or_else(|| {
            loc_rows.push(LocationFact {
                location: primary.clone(),
                seconds: 0,
                gold: 0,
                items_value: 0,
                total: 0,
                exp: 0,
                kills_total: 0,
            });
            loc_rows.len() - 1
        });
        loc_rows[idx].kills_total += session_kills_total;
    }
    facts.locations = loc_rows;
    facts
}

/// Пустая сессия: нет золота, стоимости трофеев, предметов, неизвестных,
/// опыта, убийств и значимых событий журнала.
pub fn payload_is_empty(payload: &Value) -> bool {
    let Some(obj) = payload.as_object() else { return true };
    for key in [
        "gold_picked",
        "items_value",
        "total",
        "items_count",
        "unknown_items",
        "unknown_count",
        "exp",
    ] {
        if as_int(obj.get(key)) > 0 {
            return false;
        }
    }
    for key in ["items", "unknown", "kills"] {
        if let Some(map) = obj.get(key).and_then(Value::as_object) {
            if map.values().any(|v| value_as_int(v.clone()).unwrap_or(0) > 0) {
                return false;
            }
        }
    }
    if let Some(events) = obj.get("event_log").and_then(Value::as_array) {
        for ev in events {
            let kind = ev.get("type").and_then(Value::as_str).unwrap_or("");
            let qty = as_int(ev.get("quantity"));
            let amount = as_int(ev.get("amount"));
            let total = as_int(ev.get("total"));
            let positive = match kind {
                "gold" => amount > 0,
                "item" | "item_unknown" => qty > 0 || total > 0,
                "" => qty > 0 || amount > 0 || total > 0,
                _ => false,
            };
            if positive {
                return false;
            }
        }
    }
    true
}

/// Пустая ли запись истории: сводные колонки имеют приоритет (старая запись
/// с ненулевыми колонками не скрывается из-за payload-заглушки), затем payload.
pub fn session_entry_is_empty(entry: &Value, payload: Option<&Value>) -> bool {
    let cols_empty = ["gold_picked", "items_value", "total", "items_count", "unknown_items"]
        .iter()
        .all(|key| as_int(entry.get(*key)) <= 0);
    if !cols_empty {
        return false;
    }
    match payload {
        Some(value) if value.as_object().is_some_and(|obj| !obj.is_empty()) => payload_is_empty(value),
        _ => true,
    }
}

fn payload_from_raw(raw: Option<String>) -> Option<Value> {
    let text = raw?;
    let v: Value = serde_json::from_str(&text).ok()?;
    if v.is_object() { Some(v) } else { None }
}

fn normalize_character(character: Option<String>) -> String {
    character
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "Неизвестно")
        .unwrap_or_else(|| "Неизвестно".to_string())
}

fn entry_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let file: String = row.get(0)?;
    let date: Option<String> = row.get(1)?;
    let duration: i64 = row.get(2)?;
    let gold: i64 = row.get(3)?;
    let items_value: i64 = row.get(4)?;
    let total: i64 = row.get(5)?;
    let per_hour: i64 = row.get(6)?;
    let items_count: i64 = row.get(7)?;
    let unknown_items: i64 = row.get(8)?;
    let location: Option<String> = row.get(9)?;
    let loc: Option<String> = row.get(10)?;
    let character: Option<String> = row.get(12)?;
    let character = normalize_character(character);
    let location = location.filter(|s| !s.is_empty()).unwrap_or_else(|| "Неизвестно".to_string());
    let mut locations: Vec<String> = loc
        .unwrap_or_default()
        .split(LOCATION_SEP)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    if locations.is_empty() {
        locations.push(location.clone());
    }
    let mut entry = json!({
        "file": file,
        "date": date.unwrap_or_default(),
        "duration_seconds": duration,
        "gold_picked": gold,
        "items_value": items_value,
        "total": total,
        "per_hour": per_hour,
        "items_count": items_count,
        "unknown_items": unknown_items,
        "location": location,
        "locations": locations,
    });
    // Ключ `character` — только для известного ника: старые сессии и
    // парити-фикстуры истории сохраняют прежний формат записи.
    if character != "Неизвестно" {
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("character".to_string(), json!(character));
        }
    }
    Ok(entry)
}

const HISTORY_SELECT: &str = "SELECT s.file, s.date, s.duration, s.gold, s.items_value, s.total, \
    s.per_hour, s.items_count, s.unknown_items, s.location, \
    (SELECT group_concat(l.location, '\u{1f}') FROM session_locations l WHERE l.session_id = s.id) AS loc, \
    s.payload, s.character \
    FROM sessions s";

// ---------------------------------------------------------------------------
// Проверка/миграция схемы, бэкап и запись фактов
// ---------------------------------------------------------------------------

const V1_REQUIRED: [(&str, &[&str]); 6] = [
    ("prices", &["name", "price"]),
    ("aliases", &["raw", "target"]),
    (
        "sessions",
        &[
            "id", "file", "date", "duration", "gold", "items_value", "total", "per_hour",
            "items_count", "unknown_items", "location", "saved_at", "payload",
        ],
    ),
    ("session_items", &["session_id", "name", "qty", "value"]),
    ("session_locations", &["session_id", "location", "seconds", "gold", "items_value", "total"]),
    ("meta", &["key", "value"]),
];

const V2_REQUIRED: [(&str, &[&str]); 8] = [
    ("prices", &["name", "price"]),
    ("aliases", &["raw", "target"]),
    (
        "sessions",
        &[
            "id", "file", "date", "duration", "gold", "items_value", "total", "per_hour",
            "items_count", "unknown_items", "location", "saved_at", "payload", "exp",
            "exp_per_hour", "kills_total", "unknown_count",
        ],
    ),
    ("session_items", &["id", "session_id", "name", "qty", "price", "value", "location", "time"]),
    ("session_unknowns", &["id", "session_id", "name", "qty", "location"]),
    ("session_kills", &["id", "session_id", "monster", "qty", "location"]),
    (
        "session_locations",
        &["session_id", "location", "seconds", "gold", "items_value", "total", "exp", "kills_total"],
    ),
    ("meta", &["key", "value"]),
];

const V3_REQUIRED: [(&str, &[&str]); 8] = [
    ("prices", &["name", "slots", "price"]),
    ("aliases", &["raw", "target"]),
    (
        "sessions",
        &[
            "id", "file", "date", "duration", "gold", "items_value", "total", "per_hour",
            "items_count", "unknown_items", "location", "saved_at", "payload", "exp",
            "exp_per_hour", "kills_total", "unknown_count",
        ],
    ),
    ("session_items", &["id", "session_id", "name", "qty", "price", "value", "location", "time"]),
    ("session_unknowns", &["id", "session_id", "name", "qty", "location"]),
    ("session_kills", &["id", "session_id", "monster", "qty", "location"]),
    (
        "session_locations",
        &["session_id", "location", "seconds", "gold", "items_value", "total", "exp", "kills_total"],
    ),
    ("meta", &["key", "value"]),
];

const V4_REQUIRED: [(&str, &[&str]); 8] = [
    ("prices", &["name", "slots", "price"]),
    ("aliases", &["raw", "target"]),
    (
        "sessions",
        &[
            "id", "file", "date", "duration", "gold", "items_value", "total", "per_hour",
            "items_count", "unknown_items", "location", "character", "saved_at", "payload", "exp",
            "exp_per_hour", "kills_total", "unknown_count",
        ],
    ),
    ("session_items", &["id", "session_id", "name", "qty", "price", "value", "location", "time"]),
    ("session_unknowns", &["id", "session_id", "name", "qty", "location"]),
    ("session_kills", &["id", "session_id", "monster", "qty", "location"]),
    (
        "session_locations",
        &["session_id", "location", "seconds", "gold", "items_value", "total", "exp", "kills_total"],
    ),
    ("meta", &["key", "value"]),
];

fn existing_tables(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    let mut tables = Vec::new();
    for row in rows {
        tables.push(row.map_err(|e| e.to_string())?);
    }
    Ok(tables)
}

fn table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({})", table))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1)).map_err(|e| e.to_string())?;
    let mut cols = Vec::new();
    for row in rows {
        cols.push(row.map_err(|e| e.to_string())?);
    }
    Ok(cols)
}

fn validate_schema(
    conn: &Connection,
    tables: &[String],
    required: &[(&str, &[&str])],
    label: &str,
) -> Result<(), String> {
    for (table, cols) in required {
        if !tables.iter().any(|t| t == table) {
            return Err(format!("несовместимая схема loottrack.db ({}): нет таблицы {}", label, table));
        }
        let existing = table_columns(conn, table)?;
        for req in *cols {
            if !existing.iter().any(|c| c == req) {
                return Err(format!(
                    "несовместимая схема loottrack.db ({}): в таблице {} нет колонки {}",
                    label, table, req
                ));
            }
        }
    }
    Ok(())
}

fn validate_v1_schema(conn: &Connection, tables: &[String]) -> Result<(), String> {
    validate_schema(conn, tables, &V1_REQUIRED, "v1")
}

fn validate_v2_schema(conn: &Connection, tables: &[String]) -> Result<(), String> {
    validate_schema(conn, tables, &V2_REQUIRED, "v2")
}

fn validate_v3_schema(conn: &Connection, tables: &[String]) -> Result<(), String> {
    validate_schema(conn, tables, &V3_REQUIRED, "v3")
}

fn validate_v4_schema(conn: &Connection, tables: &[String]) -> Result<(), String> {
    validate_schema(conn, tables, &V4_REQUIRED, "v4")
}

fn payload_kills_total(payload: &Value) -> i64 {
    payload
        .get("kills")
        .and_then(Value::as_object)
        .map(|m| m.values().map(|v| value_as_int(v.clone()).unwrap_or(0).max(0)).sum())
        .unwrap_or(0)
}

fn payload_unknown_count(payload: &Value) -> i64 {
    payload
        .get("unknown")
        .and_then(Value::as_object)
        .map(|m| m.values().map(|v| value_as_int(v.clone()).unwrap_or(0).max(0)).sum())
        .unwrap_or_else(|| as_int(payload.get("unknown_count")).max(0))
}

/// Дополняет старый payload недостающими полями из сводных колонок строки.
fn hydrate_payload(mut payload: Value, entry: &Value) -> Value {
    if !payload.is_object() {
        payload = json!({});
    }
    let obj = payload.as_object_mut().unwrap();
    for key in ["items", "unknown"] {
        if !obj.get(key).map(Value::is_object).unwrap_or(false) {
            obj.insert(key.to_string(), json!({}));
        }
    }
    if !obj.get("event_log").map(Value::is_array).unwrap_or(false) {
        obj.insert("event_log".to_string(), json!([]));
    }
    for (key, column) in [
        ("elapsed_seconds", "duration_seconds"),
        ("gold_picked", "gold_picked"),
        ("items_value", "items_value"),
        ("total", "total"),
        ("per_hour", "per_hour"),
        ("items_count", "items_count"),
        ("unknown_items", "unknown_items"),
        ("location", "location"),
    ] {
        let missing = match obj.get(key) {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => s.is_empty(),
            _ => false,
        };
        if missing {
            if let Some(v) = entry.get(column) {
                if !v.is_null() {
                    obj.insert(key.to_string(), v.clone());
                }
            }
        }
    }
    payload
}

fn backup_db_file(conn: &Connection, path: &Path, tag: &str) -> Result<PathBuf, String> {
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let base_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "loottrack.db".to_string());
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let mut backup = parent.join(format!("{}.{}-backup-{}.bak", base_name, tag, stamp));
    let mut index = 1;
    while backup.exists() {
        backup = parent.join(format!("{}.{}-backup-{}_{}.bak", base_name, tag, stamp, index));
        index += 1;
    }
    let backup_str = backup.to_string_lossy().to_string();
    if let Err(err) = conn.execute("VACUUM INTO ?1", params![backup_str]) {
        let _ = fs::remove_file(&backup);
        return Err(format!("не удалось создать бэкап БД перед миграцией: {}", err));
    }
    if !backup.is_file() {
        return Err("бэкап БД перед миграцией не создан".to_string());
    }
    Ok(backup)
}

fn insert_facts(tx: &rusqlite::Transaction<'_>, session_id: i64, facts: &SessionFacts) -> rusqlite::Result<()> {
    {
        let mut stmt = tx.prepare(
            "INSERT INTO session_items(session_id, name, qty, price, value, location, time) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for item in &facts.items {
            stmt.execute(params![
                session_id,
                item.name,
                item.qty,
                item.price,
                item.value,
                item.location,
                item.time
            ])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO session_unknowns(session_id, name, qty, location) VALUES(?1, ?2, ?3, ?4)",
        )?;
        for unknown in &facts.unknowns {
            stmt.execute(params![session_id, unknown.name, unknown.qty, unknown.location])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO session_kills(session_id, monster, qty, location) VALUES(?1, ?2, ?3, ?4)",
        )?;
        for kill in &facts.kills {
            stmt.execute(params![session_id, kill.monster, kill.qty, kill.location])?;
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO session_locations(session_id, location, seconds, gold, items_value, total, exp, kills_total) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for loc in &facts.locations {
            stmt.execute(params![
                session_id,
                loc.location,
                loc.seconds,
                loc.gold,
                loc.items_value,
                loc.total,
                loc.exp,
                loc.kills_total
            ])?;
        }
    }
    Ok(())
}

fn migrate_v1_to_v2(conn: &mut Connection, backup: &Path) -> Result<(), String> {
    type Row = (i64, String, Option<String>, i64, i64, i64, i64, i64, i64, i64, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Row> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, location, saved_at, payload FROM sessions ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, Option<String>>(12)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in mapped {
            out.push(row.map_err(|e| e.to_string())?);
        }
        out
    };
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for stmt in [
        "ALTER TABLE sessions ADD COLUMN exp INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE sessions ADD COLUMN exp_per_hour INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE sessions ADD COLUMN kills_total INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE sessions ADD COLUMN unknown_count INTEGER NOT NULL DEFAULT 0",
    ] {
        tx.execute_batch(stmt).map_err(|e| format!("миграция v1→v2: {}", e))?;
    }
    tx.execute_batch(
        "DROP TABLE session_items; DROP TABLE session_locations; \
         DROP TABLE IF EXISTS session_unknowns; DROP TABLE IF EXISTS session_kills;",
    )
    .map_err(|e| e.to_string())?;
    tx.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    for (id, file, date, duration, gold, items_value, total, per_hour, items_count, unknown_items, location, _saved_at, payload) in rows {
        let entry = json!({
            "file": file,
            "date": date.clone().unwrap_or_default(),
            "duration_seconds": duration,
            "gold_picked": gold,
            "items_value": items_value,
            "total": total,
            "per_hour": per_hour,
            "items_count": items_count,
            "unknown_items": unknown_items,
            "location": location.clone().unwrap_or_else(|| "Неизвестно".to_string()),
        });
        let raw_payload = payload
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let hydrated = hydrate_payload(raw_payload, &entry);
        let facts = facts_from_payload(&hydrated);
        let exp = as_int(hydrated.get("exp")).max(0);
        let exp_per_hour = as_int(hydrated.get("exp_per_hour"));
        let kills_total = payload_kills_total(&hydrated);
        let unknown_count = payload_unknown_count(&hydrated);
        tx.execute(
            "UPDATE sessions SET exp=?1, exp_per_hour=?2, kills_total=?3, unknown_count=?4 WHERE id=?5",
            params![exp, exp_per_hour, kills_total, unknown_count, id],
        )
        .map_err(|e| e.to_string())?;
        insert_facts(&tx, id, &facts).map_err(|e| e.to_string())?;
    }
    let backup_name = backup
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    tx.execute(
        "INSERT INTO meta(key, value) VALUES('schema_version', '2') \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO meta(key, value) VALUES('v1_backup', ?1) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![backup_name],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// v2 → v3: цены со слотами `(name, slots, price)`, PK `(name, slots)`.
/// Существующие цены получают `slots = 0`; сессии и факты не меняются.
fn migrate_v2_to_v3(conn: &mut Connection, backup: &Path) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(
        "CREATE TABLE prices_v3 ( \
             name TEXT NOT NULL, \
             slots INTEGER NOT NULL DEFAULT 0, \
             price INTEGER NOT NULL, \
             PRIMARY KEY (name, slots) \
         ); \
         INSERT INTO prices_v3(name, slots, price) SELECT name, 0, price FROM prices; \
         DROP TABLE prices; \
         ALTER TABLE prices_v3 RENAME TO prices;",
    )
    .map_err(|e| format!("миграция v2→v3: {}", e))?;
    let backup_name = backup
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    tx.execute(
        "INSERT INTO meta(key, value) VALUES('schema_version', '3') \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO meta(key, value) VALUES('v2_backup', ?1) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![backup_name],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// v3 → v4: колонка `character` у сессий (ник персонажа; старые сессии — пусто).
fn migrate_v3_to_v4(conn: &mut Connection, backup: &Path) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "ALTER TABLE sessions ADD COLUMN character TEXT NOT NULL DEFAULT ''",
        [],
    )
    .map_err(|e| format!("миграция v3→v4: {}", e))?;
    let backup_name = backup
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    tx.execute(
        "INSERT INTO meta(key, value) VALUES('schema_version', '4') \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO meta(key, value) VALUES('v3_backup', ?1) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![backup_name],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

pub struct Database {
    pub path: PathBuf,
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
        // Проверка совместимости существующей схемы ДО любых изменений файла:
        // несовместимая БД → ошибка, файл не трогаем.
        let tables = existing_tables(&conn)?;
        let mut need_v1_migration = false;
        let mut need_v2_migration = false;
        let mut need_v3_migration = false;
        if !tables.is_empty() {
            let has_meta = tables.iter().any(|t| t == "meta");
            if !has_meta {
                return Err("несовместимая схема loottrack.db: нет служебной таблицы meta".to_string());
            }
            let version: Option<String> = conn
                .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0))
                .optional()
                .map_err(|e| e.to_string())?;
            match version.as_deref() {
                Some(v) if v == SCHEMA_VERSION => validate_v4_schema(&conn, &tables)?,
                Some(SCHEMA_VERSION_V3) => {
                    validate_v3_schema(&conn, &tables)?;
                    need_v3_migration = true;
                }
                Some(SCHEMA_VERSION_V2) => {
                    validate_v2_schema(&conn, &tables)?;
                    need_v2_migration = true;
                    need_v3_migration = true;
                }
                Some(SCHEMA_VERSION_V1) | None => {
                    validate_v1_schema(&conn, &tables)?;
                    need_v1_migration = true;
                    need_v2_migration = true;
                    need_v3_migration = true;
                }
                Some(other) => {
                    return Err(format!(
                        "несовместимая версия схемы loottrack.db: {} (ожидается {})",
                        other, SCHEMA_VERSION
                    ));
                }
            }
        }
        if need_v1_migration {
            let backup = backup_db_file(&conn, path, "v1")?;
            migrate_v1_to_v2(&mut conn, &backup)?;
            super::log_info(
                "data.db",
                &format!("Миграция БД v1 → v2 выполнена; бэкап: {}", backup.display()),
            );
            need_v2_migration = true;
        }
        if need_v2_migration {
            let backup = backup_db_file(&conn, path, "v2")?;
            migrate_v2_to_v3(&mut conn, &backup)?;
            super::log_info(
                "data.db",
                &format!("Миграция БД v2 → v3 (цены со слотами) выполнена; бэкап: {}", backup.display()),
            );
            need_v3_migration = true;
        }
        if need_v3_migration {
            let backup = backup_db_file(&conn, path, "v3")?;
            migrate_v3_to_v4(&mut conn, &backup)?;
            super::log_info(
                "data.db",
                &format!("Миграция БД v3 → v4 (ник персонажа) выполнена; бэкап: {}", backup.display()),
            );
        }
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")
            .map_err(|e| e.to_string())?;
        conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO meta(key, value) VALUES('schema_version', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SCHEMA_VERSION],
        )
        .map_err(|e| e.to_string())?;
        super::log_info("data.db", &format!("База данных: {}", path.display()));
        Ok(Self { path: path.to_path_buf(), conn })
    }

    pub fn checkpoint(&self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
    }

    /// Есть ли уже сессия с таким именем файла (защита от перезаписи при rotate).
    pub fn session_exists(&self, file: &str) -> bool {
        self.conn
            .query_row("SELECT 1 FROM sessions WHERE file = ?1", params![file], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    fn meta_get(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
    }

    /// Одноразовый перенос цен из `prices.json` в SQLite (главный источник).
    /// Недостающие цены добавляются всегда; отличающиеся перезаписывают БД,
    /// только если `prices.json` новее исходного файла БД (не затираем более
    /// новые правки). Повторно не запускается (`meta.prices_json_imported=1`).
    /// Возвращает (добавлено, обновлено, пропущено устаревших).
    pub fn import_prices_json(
        &mut self,
        prices_file: &Path,
        db_mtime: Option<std::time::SystemTime>,
    ) -> Result<(usize, usize, usize), String> {
        if self.meta_get("prices_json_imported").as_deref() == Some("1") {
            return Ok((0, 0, 0));
        }
        if !prices_file.is_file() {
            return Ok((0, 0, 0));
        }
        let raw = read_json_strict(prices_file, json!({}))?;
        let json_mtime = fs::metadata(prices_file).ok().and_then(|m| m.modified().ok());
        let json_newer = match (json_mtime, db_mtime) {
            (Some(json), Some(db)) => json > db,
            (Some(_), None) => true,
            _ => false,
        };
        let mut existing: HashMap<String, i64> = self.load_prices().into_iter().collect();
        let mut added = 0usize;
        let mut updated = 0usize;
        let mut skipped = 0usize;
        if let Some(obj) = raw.as_object() {
            for (name, value) in obj {
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                let val = if let Some(inner) = value.as_object() {
                    inner.get("price").cloned().unwrap_or(json!(0))
                } else {
                    value.clone()
                };
                let Some(price) = value_as_int(val) else { continue };
                match existing.get(name).copied() {
                    None => {
                        self.set_price(name, price).map_err(|e| e.to_string())?;
                        existing.insert(name.to_string(), price);
                        added += 1;
                    }
                    Some(current) if current != price => {
                        if json_newer {
                            self.set_price(name, price).map_err(|e| e.to_string())?;
                            existing.insert(name.to_string(), price);
                            updated += 1;
                        } else {
                            skipped += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        self.conn
            .execute(
                "INSERT INTO meta(key, value) VALUES('prices_json_imported', '1') \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO meta(key, value) VALUES('prices_json_imported_at', ?1) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![now_iso_seconds()],
            )
            .map_err(|e| e.to_string())?;
        super::log_info(
            "data.db",
            &format!(
                "Импорт prices.json в БД: добавлено {}, обновлено {}, пропущено устаревших {} (json новее БД: {})",
                added, updated, skipped, json_newer
            ),
        );
        Ok((added, updated, skipped))
    }

    pub fn load_prices(&self) -> Vec<(String, i64)> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT name, slots, price FROM prices") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            }) {
                for (name, slots, price) in rows.flatten() {
                    out.push((slot_key(&name, slots), price));
                }
            }
        }
        out
    }

    /// Полный список цен (отображаемые имена, в т.ч. с суффиксом слотов).
    pub fn replace_prices(&mut self, prices: &[(String, i64)]) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM prices", [])?;
        {
            let mut stmt = tx.prepare("INSERT INTO prices(name, slots, price) VALUES(?1, ?2, ?3)")?;
            for (name, price) in prices {
                let (base, slots) = parse_slot_key(name);
                stmt.execute(params![base, slots.clamp(0, 3), price])?;
            }
        }
        tx.commit()
    }

    /// Сохраняет цену по отображаемому имени (`Имя` или `Имя (2 слота)`).
    pub fn set_price(&mut self, name: &str, price: i64) -> rusqlite::Result<()> {
        let (base, slots) = parse_slot_key(name);
        self.conn.execute(
            "INSERT INTO prices(name, slots, price) VALUES(?1, ?2, ?3) \
             ON CONFLICT(name, slots) DO UPDATE SET price = excluded.price",
            params![base, slots.clamp(0, 3), price],
        )?;
        Ok(())
    }

    pub fn delete_price(&mut self, name: &str) -> rusqlite::Result<()> {
        let (base, slots) = parse_slot_key(name);
        self.conn.execute(
            "DELETE FROM prices WHERE name = ?1 AND slots = ?2",
            params![base, slots.clamp(0, 3)],
        )?;
        Ok(())
    }

    /// Копирует цены и синонимы из другой БД (базового профиля) в текущую.
    /// Используется при создании нового профиля сервера. Возвращает
    /// (цен, синонимов). Если исходной БД нет — (0, 0).
    pub fn copy_prices_aliases_from(&mut self, src_db: &Path) -> Result<(usize, usize), String> {
        if !src_db.is_file() {
            return Ok((0, 0));
        }
        let src = src_db.to_string_lossy().to_string();
        self.conn
            .execute("ATTACH DATABASE ?1 AS prof_src", params![src])
            .map_err(|e| format!("не удалось открыть базу базового профиля: {}", e))?;
        let result = (|| -> Result<(usize, usize), String> {
            let cols: Vec<String> = {
                let mut stmt = self
                    .conn
                    .prepare("PRAGMA prof_src.table_info(prices)")
                    .map_err(|e| e.to_string())?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(1)).map_err(|e| e.to_string())?;
                rows.flatten().collect()
            };
            let has_slots = cols.iter().any(|c| c == "slots");
            let prices_sql = if has_slots {
                "INSERT OR REPLACE INTO main.prices(name, slots, price) \
                 SELECT name, COALESCE(slots, 0), price FROM prof_src.prices"
            } else {
                "INSERT OR REPLACE INTO main.prices(name, slots, price) \
                 SELECT name, 0, price FROM prof_src.prices"
            };
            let n_prices = self.conn.execute(prices_sql, []).map_err(|e| e.to_string())?;
            let n_aliases = self
                .conn
                .execute(
                    "INSERT OR REPLACE INTO main.aliases(raw, target) SELECT raw, target FROM prof_src.aliases",
                    [],
                )
                .map_err(|e| e.to_string())?;
            Ok((n_prices, n_aliases))
        })();
        let _ = self.conn.execute("DETACH DATABASE prof_src", []);
        result
    }

    pub fn load_aliases(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT raw, target FROM aliases") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                for row in rows.flatten() {
                    out.push(row);
                }
            }
        }
        out
    }

    pub fn set_alias(&mut self, raw: &str, target: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO aliases(raw, target) VALUES(?1, ?2) \
             ON CONFLICT(raw) DO UPDATE SET target = excluded.target",
            params![raw, target],
        )?;
        Ok(())
    }

    pub fn delete_alias(&mut self, raw: &str) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM aliases WHERE raw = ?1", params![raw])?;
        Ok(())
    }

    pub fn clear_aliases(&mut self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM aliases", [])?;
        Ok(())
    }

    pub fn save_session(&mut self, file_name: &str, payload: &Value) -> Result<(), String> {
        let facts = facts_from_payload(payload);
        self.save_session_facts(file_name, payload, &facts)
    }

    /// Сохраняет сессию и её нормализованные факты (v2) одной транзакцией.
    pub fn save_session_facts(
        &mut self,
        file_name: &str,
        payload: &Value,
        facts: &SessionFacts,
    ) -> Result<(), String> {
        let valid_name = Path::new(file_name).file_name().map(|s| s.to_string_lossy().to_string()) == Some(file_name.to_string())
            && file_name.starts_with("session_")
            && file_name.ends_with(".json");
        if !valid_name {
            return Err(format!("недопустимое имя сессии: {}", file_name));
        }
        if payload_is_empty(payload) {
            // Пустую сессию не пишем в БД и не показываем в истории/аналитике.
            // Если строка с таким file уже есть (сессия была непустой), её не
            // перезаписываем и не удаляем: пустой снимок её не затирает.
            return Ok(());
        }
        let mut payload = payload.clone();
        let obj = payload.as_object_mut().ok_or_else(|| "payload не объект".to_string())?;
        let saved_at = obj
            .get("saved_at")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(now_iso_seconds);
        obj.insert("saved_at".to_string(), json!(saved_at));
        let mut events = obj.get("event_log").and_then(Value::as_array).cloned().unwrap_or_default();
        if events.len() > MAX_EVENT_LOG {
            events = events[events.len() - MAX_EVENT_LOG..].to_vec();
        }
        obj.insert("event_log".to_string(), Value::Array(events));
        let date = entry_date(&payload, "");
        let duration = as_int(payload.get("elapsed_seconds"));
        let gold = as_int(payload.get("gold_picked"));
        let items_value = as_int(payload.get("items_value"));
        let total = as_int(payload.get("total"));
        let per_hour = as_int(payload.get("per_hour"));
        let items_count = as_int(payload.get("items_count"));
        let unknown_items = if payload.get("unknown_items").is_some() {
            as_int(payload.get("unknown_items"))
        } else {
            payload.get("unknown").and_then(Value::as_object).map(|m| m.len() as i64).unwrap_or(0)
        };
        let location = payload
            .get("location")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Неизвестно")
            .to_string();
        let character = payload
            .get("character")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "Неизвестно")
            .unwrap_or("")
            .to_string();
        let exp = as_int(payload.get("exp")).max(0);
        let exp_per_hour = as_int(payload.get("exp_per_hour"));
        let kills_total = payload_kills_total(&payload);
        let unknown_count = payload_unknown_count(&payload);
        let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let existing: Option<i64> = tx
            .query_row("SELECT id FROM sessions WHERE file = ?1", params![file_name], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        let session_id = if let Some(id) = existing {
            tx.execute(
                "UPDATE sessions SET date=?1, duration=?2, gold=?3, items_value=?4, total=?5, per_hour=?6, \
                 items_count=?7, unknown_items=?8, location=?9, character=?10, saved_at=?11, payload=?12, \
                 exp=?13, exp_per_hour=?14, kills_total=?15, unknown_count=?16 WHERE id=?17",
                params![
                    date, duration, gold, items_value, total, per_hour, items_count, unknown_items,
                    location, character, saved_at, payload_json, exp, exp_per_hour, kills_total,
                    unknown_count, id
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM session_items WHERE session_id = ?1", params![id]).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM session_unknowns WHERE session_id = ?1", params![id]).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM session_kills WHERE session_id = ?1", params![id]).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM session_locations WHERE session_id = ?1", params![id]).map_err(|e| e.to_string())?;
            id
        } else {
            tx.execute(
                "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, location, character, saved_at, payload, exp, exp_per_hour, kills_total, unknown_count) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    file_name, date, duration, gold, items_value, total, per_hour, items_count,
                    unknown_items, location, character, saved_at, payload_json, exp, exp_per_hour,
                    kills_total, unknown_count
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        };
        insert_facts(&tx, session_id, facts).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn history(&self, limit: i64) -> Vec<Value> {
        let limit = limit.clamp(1, 10_000) as usize;
        let sql = format!("{} ORDER BY s.date DESC, s.id DESC", HISTORY_SELECT);
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(&sql) {
            if let Ok(mut rows) = stmt.query([]) {
                loop {
                    let row = match rows.next() {
                        Ok(Some(row)) => row,
                        _ => break,
                    };
                    let entry = match entry_from_row(row) {
                        Ok(entry) => entry,
                        Err(_) => continue,
                    };
                    let payload = payload_from_raw(row.get::<_, Option<String>>(11).ok().flatten());
                    if session_entry_is_empty(&entry, payload.as_ref()) {
                        continue;
                    }
                    out.push(entry);
                    if out.len() >= limit {
                        break;
                    }
                }
            }
        }
        out
    }

    pub fn best(&self) -> Option<Value> {
        let sql = format!("{} ORDER BY s.per_hour DESC, s.id DESC", HISTORY_SELECT);
        let mut stmt = self.conn.prepare(&sql).ok()?;
        let mut rows = stmt.query([]).ok()?;
        loop {
            let row = match rows.next() {
                Ok(Some(row)) => row,
                _ => return None,
            };
            let entry = match entry_from_row(row) {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let payload = payload_from_raw(row.get::<_, Option<String>>(11).ok().flatten());
            if session_entry_is_empty(&entry, payload.as_ref()) {
                continue;
            }
            return Some(entry);
        }
    }

    pub fn analytics_rows(&self, limit: i64) -> Vec<(Value, Option<Value>)> {
        let limit = limit.clamp(1, 10_000) as usize;
        let sql = format!("{} ORDER BY s.date DESC, s.id DESC", HISTORY_SELECT);
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(&sql) {
            if let Ok(mut rows) = stmt.query([]) {
                loop {
                    let row = match rows.next() {
                        Ok(Some(row)) => row,
                        _ => break,
                    };
                    let entry = match entry_from_row(row) {
                        Ok(entry) => entry,
                        Err(_) => continue,
                    };
                    let payload = payload_from_raw(row.get::<_, Option<String>>(11).ok().flatten());
                    if session_entry_is_empty(&entry, payload.as_ref()) {
                        continue;
                    }
                    out.push((entry, payload));
                    if out.len() >= limit {
                        break;
                    }
                }
            }
        }
        out
    }

    /// Все непустые сессии с фактами v2 (для аналитики; без лимита 500).
    /// `exclude_file` — текущая сессия (даже автосохранённая) в аналитику не входит.
    pub fn analytics_sessions(&self) -> Vec<SessionRecord> {
        self.analytics_sessions_excluding(None)
    }

    pub fn analytics_sessions_excluding(&self, exclude_file: Option<&str>) -> Vec<SessionRecord> {
        let mut sessions: Vec<SessionRecord> = Vec::new();
        let mut index: HashMap<i64, usize> = HashMap::new();
        {
            let mut stmt = match self.conn.prepare(
                "SELECT id, file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, location, payload, exp, exp_per_hour, kills_total, unknown_count, character \
                 FROM sessions WHERE (?1 IS NULL OR file != ?1) ORDER BY date DESC, id DESC",
            ) {
                Ok(stmt) => stmt,
                Err(_) => return sessions,
            };
            let mapped = match stmt.query_map(params![exclude_file], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, i64>(12)?,
                    row.get::<_, i64>(13)?,
                    row.get::<_, i64>(14)?,
                    row.get::<_, i64>(15)?,
                    row.get::<_, Option<String>>(16)?,
                ))
            }) {
                Ok(rows) => rows,
                Err(_) => return sessions,
            };
            for row in mapped.flatten() {
                let (
                    id, file, date, duration, gold, items_value, total, per_hour, items_count,
                    unknown_items, location, raw_payload, exp, exp_per_hour, kills_total,
                    unknown_count, character_raw,
                ) = row;
                let payload = payload_from_raw(raw_payload);
                let location_text = location
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Неизвестно".to_string());
                let character_text = normalize_character(character_raw);
                let entry = json!({
                    "file": file,
                    "date": date.clone().unwrap_or_default(),
                    "duration_seconds": duration,
                    "gold_picked": gold,
                    "items_value": items_value,
                    "total": total,
                    "per_hour": per_hour,
                    "items_count": items_count,
                    "unknown_items": unknown_items,
                    "location": location_text.clone(),
                    "character": character_text.clone(),
                });
                if session_entry_is_empty(&entry, payload.as_ref()) {
                    continue;
                }
                index.insert(id, sessions.len());
                sessions.push(SessionRecord {
                    file,
                    date: date.unwrap_or_default(),
                    duration,
                    gold,
                    items_value,
                    total,
                    per_hour,
                    items_count,
                    unknown_items,
                    unknown_count,
                    exp,
                    exp_per_hour,
                    kills_total,
                    location: location_text,
                    character: character_text,
                    items: Vec::new(),
                    kills: Vec::new(),
                    locations: Vec::new(),
                });
            }
        }
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT session_id, name, qty, price, value, location, time \
             FROM session_items ORDER BY session_id, id",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            }) {
                for row in rows.flatten() {
                    if let Some(&i) = index.get(&row.0) {
                        sessions[i].items.push(ItemFact {
                            name: row.1,
                            qty: row.2,
                            price: row.3,
                            value: row.4,
                            location: row.5.unwrap_or_default(),
                            time: row.6.unwrap_or_default(),
                        });
                    }
                }
            }
        }
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT session_id, monster, qty, location FROM session_kills ORDER BY session_id, id",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            }) {
                for row in rows.flatten() {
                    if let Some(&i) = index.get(&row.0) {
                        sessions[i].kills.push(KillFact {
                            monster: row.1,
                            qty: row.2,
                            location: row.3.unwrap_or_default(),
                        });
                    }
                }
            }
        }
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT session_id, location, seconds, gold, items_value, total, exp, kills_total \
             FROM session_locations ORDER BY session_id",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            }) {
                for row in rows.flatten() {
                    if let Some(&i) = index.get(&row.0) {
                        sessions[i].locations.push(LocationFact {
                            location: row.1,
                            seconds: row.2,
                            gold: row.3,
                            items_value: row.4,
                            total: row.5,
                            exp: row.6,
                            kills_total: row.7,
                        });
                    }
                }
            }
        }
        sessions
    }

    /// История неизвестных по сохранённым сессиям (v2). `exclude_file` —
    /// файл текущей сессии: он может быть уже записан автосохранением, но в
    /// историю не входит, пока сессия не завершена/не переключена.
    pub fn unknown_history(&self, exclude_file: Option<&str>) -> Vec<UnknownHistoryRow> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT u.name, SUM(u.qty) AS qty, MAX(s.date) AS last_date, COUNT(DISTINCT s.id) AS sessions \
             FROM session_unknowns u JOIN sessions s ON s.id = u.session_id \
             WHERE (?1 IS NULL OR s.file != ?1) \
             GROUP BY u.name ORDER BY qty DESC, last_date DESC, u.name ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![exclude_file], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            }) {
                for row in rows.flatten() {
                    out.push(UnknownHistoryRow {
                        name: row.0,
                        qty: row.1,
                        last_date: row.2.unwrap_or_default(),
                        sessions: row.3,
                    });
                }
            }
        }
        out
    }

    /// Полная очистка неизвестных: история (`session_unknowns`) и упоминания
    /// неизвестных в сохранённых сессиях (payload.unknown, события item_unknown,
    /// unknown_items/unknown_count; `items_count` пересчитывается по известным
    /// предметам, чтобы сессии только из неизвестных не оставались «нулевыми»).
    /// Возвращает число удалённых фактов истории.
    pub fn clear_unknown_history(&mut self) -> rusqlite::Result<i64> {
        let tx = self.conn.transaction()?;
        let removed: i64 = tx
            .query_row("SELECT count(*) FROM session_unknowns", [], |r| r.get(0))
            .unwrap_or(0);
        tx.execute("DELETE FROM session_unknowns", [])?;
        type Row = (i64, Option<String>, i64, i64, i64);
        let rows: Vec<Row> = {
            let mut stmt = tx.prepare(
                "SELECT id, payload, items_count, unknown_items, unknown_count FROM sessions",
            )?;
            let mapped = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in mapped {
                out.push(row?);
            }
            out
        };
        for (id, raw, items_count_col, unknown_items_col, unknown_count_col) in rows {
            let mut handled_payload = false;
            if let Some(raw) = raw {
                if let Ok(mut payload) = serde_json::from_str::<Value>(&raw) {
                    if let Some(obj) = payload.as_object_mut() {
                        handled_payload = true;
                        let has_unknown_map = obj
                            .get("unknown")
                            .and_then(Value::as_object)
                            .map(|m| !m.is_empty())
                            .unwrap_or(false);
                        let has_unknown_events = obj
                            .get("event_log")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter().any(|e| {
                                    e.get("type").and_then(Value::as_str) == Some("item_unknown")
                                })
                            })
                            .unwrap_or(false);
                        let payload_nonzero = obj
                            .get("unknown_count")
                            .map(|v| as_int(Some(v)) != 0)
                            .unwrap_or(false)
                            || obj
                                .get("unknown_items")
                                .map(|v| as_int(Some(v)) != 0)
                                .unwrap_or(false);
                        let cols_nonzero = unknown_items_col != 0 || unknown_count_col != 0;
                        if !(has_unknown_map || has_unknown_events || payload_nonzero || cols_nonzero) {
                            continue;
                        }
                        // Количество известных предметов: сумма из items (если есть),
                        // иначе items_count минус неизвестные.
                        let unknown_from_map: i64 = obj
                            .get("unknown")
                            .and_then(Value::as_object)
                            .map(|m| m.values().map(|v| as_int(Some(v)).max(0)).sum())
                            .unwrap_or(0);
                        let old_unknown_qty = if unknown_from_map > 0 {
                            unknown_from_map
                        } else {
                            unknown_count_col.max(0)
                        };
                        let known_qty: i64 = match obj.get("items").and_then(Value::as_object) {
                            Some(items) => items.values().map(|v| as_int(Some(v)).max(0)).sum(),
                            None => (items_count_col - old_unknown_qty).max(0),
                        };
                        obj.insert("unknown".to_string(), json!({}));
                        obj.insert("unknown_items".to_string(), json!(0));
                        obj.insert("unknown_count".to_string(), json!(0));
                        obj.insert("items_count".to_string(), json!(known_qty));
                        if let Some(events) = obj.get_mut("event_log").and_then(Value::as_array_mut) {
                            events.retain(|e| {
                                e.get("type").and_then(Value::as_str) != Some("item_unknown")
                            });
                        }
                        let text = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
                        tx.execute(
                            "UPDATE sessions SET payload = ?1, items_count = ?2, unknown_items = 0, unknown_count = 0 WHERE id = ?3",
                            params![text, known_qty, id],
                        )?;
                    }
                }
            }
            if !handled_payload && (unknown_items_col != 0 || unknown_count_col != 0) {
                tx.execute(
                    "UPDATE sessions SET items_count = MAX(items_count - unknown_count, 0), unknown_items = 0, unknown_count = 0 WHERE id = ?1",
                    params![id],
                )?;
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn load_session(&self, file_name: &str) -> Option<Value> {
        if Path::new(file_name).file_name().map(|s| s.to_string_lossy().to_string()) != Some(file_name.to_string()) {
            return None;
        }
        if !file_name.starts_with("session_") || !file_name.ends_with(".json") {
            return None;
        }
        let raw: Option<String> = self
            .conn
            .query_row("SELECT payload FROM sessions WHERE file = ?1", params![file_name], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        let text = raw?;
        let v: Value = serde_json::from_str(&text).ok()?;
        if v.is_object() { Some(v) } else { None }
    }

    pub fn delete_session(&mut self, file_name: &str) -> bool {
        if Path::new(file_name).file_name().map(|s| s.to_string_lossy().to_string()) != Some(file_name.to_string()) {
            return false;
        }
        if !file_name.starts_with("session_") || !file_name.ends_with(".json") {
            return false;
        }
        self.conn
            .execute("DELETE FROM sessions WHERE file = ?1", params![file_name])
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    pub fn clear_history(&mut self) -> i64 {
        self.conn.execute("DELETE FROM sessions", []).map(|n| n as i64).unwrap_or(0)
    }

    pub fn known_locations(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT location FROM session_locations UNION SELECT location FROM sessions",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, Option<String>>(0)) {
                for loc in rows.flatten().flatten() {
                    if !loc.is_empty() && loc != "Неизвестно" {
                        out.insert(loc);
                    }
                }
            }
        }
        out
    }

    /// Все известные ники персонажей из сохранённых сессий (без «Неизвестно»).
    pub fn known_characters(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT DISTINCT character FROM sessions WHERE character IS NOT NULL AND character != ''",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, Option<String>>(0)) {
                for name in rows.flatten().flatten() {
                    let name = name.trim().to_string();
                    if !name.is_empty() && name != "Неизвестно" {
                        out.insert(name);
                    }
                }
            }
        }
        out
    }

    pub fn migrate_json(
        &mut self,
        prices_file: &Path,
        aliases_file: &Path,
        sessions_dir: &Path,
        marker: Option<&Path>,
    ) -> Result<bool, String> {
        if self.meta_get("migrated_json").as_deref() == Some("1") {
            return Ok(false);
        }
        let raw_prices = read_json_tolerant(prices_file, json!({}));
        let mut prices: Vec<(String, i64)> = Vec::new();
        if let Some(obj) = raw_prices.as_object() {
            for (k, v) in obj {
                let val = if let Some(inner) = v.as_object() {
                    inner.get("price").cloned().unwrap_or(json!(0))
                } else {
                    v.clone()
                };
                if let Some(price) = value_as_int(val) {
                    prices.push((k.clone(), price));
                }
            }
        }
        let raw_aliases = read_json_tolerant(aliases_file, json!({}));
        let mut aliases: Vec<(String, String)> = Vec::new();
        if let Some(obj) = raw_aliases.as_object() {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() {
                        aliases.push((k.clone(), s.to_string()));
                    }
                }
            }
        }
        let history = read_json_strict(&sessions_dir.join("history.json"), json!([]))?;
        let mut entries: HashMap<String, Value> = HashMap::new();
        let mut names: Vec<String> = Vec::new();
        if let Some(arr) = history.as_array() {
            for entry in arr {
                if let Some(file) = entry.get("file").and_then(Value::as_str) {
                    if !file.is_empty() && !entries.contains_key(file) {
                        entries.insert(file.to_string(), entry.clone());
                        names.push(file.to_string());
                    }
                }
            }
        }
        let mut payloads: HashMap<String, Value> = HashMap::new();
        let mut session_files: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = fs::read_dir(sessions_dir) {
            for e in rd.flatten() {
                let p = e.path();
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if name.starts_with("session_") && name.ends_with(".json") {
                    session_files.push(p);
                }
            }
        }
        session_files.sort();
        for path in session_files {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let payload = read_json_strict(&path, Value::Null)?;
            if payload.is_object() {
                payloads.insert(name, payload);
            } else if !payload.is_null() {
                return Err(format!("{}: ожидался объект сессии", name));
            }
        }
        for name in payloads.keys() {
            if !entries.contains_key(name) {
                names.push(name.clone());
            }
        }
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        for (name, price) in &prices {
            tx.execute(
                "INSERT OR REPLACE INTO prices(name, slots, price) VALUES(?1, 0, ?2)",
                params![name, price],
            )
            .map_err(|e| e.to_string())?;
        }
        for (raw, target) in &aliases {
            tx.execute("INSERT OR REPLACE INTO aliases(raw, target) VALUES(?1, ?2)", params![raw, target])
                .map_err(|e| e.to_string())?;
        }
        let mut count = 0usize;
        for name in &names {
            let exists: Option<i64> = tx
                .query_row("SELECT 1 FROM sessions WHERE file = ?1", params![name], |r| r.get(0))
                .optional()
                .map_err(|e| e.to_string())?;
            if exists.is_some() {
                continue;
            }
            let entry = entries.get(name).cloned().unwrap_or_else(|| json!({}));
            let mut payload = payloads.get(name).cloned().unwrap_or_else(|| json!({}));
            if !payload.is_object() {
                payload = json!({});
            }
            {
                let obj = payload.as_object_mut().unwrap();
                let saved_at = obj.get("saved_at").and_then(Value::as_str).unwrap_or("").to_string();
                if saved_at.is_empty() {
                    obj.insert("saved_at".to_string(), entry.get("date").cloned().unwrap_or(json!("")));
                }
                for key in ["items", "unknown"] {
                    if !obj.get(key).map(|v| v.is_object()).unwrap_or(false) {
                        obj.insert(key.to_string(), json!({}));
                    }
                }
                if !obj.get("event_log").map(|v| v.is_array()).unwrap_or(false) {
                    obj.insert("event_log".to_string(), json!([]));
                }
                for (key, column) in [
                    ("elapsed_seconds", "duration_seconds"),
                    ("gold_picked", "gold_picked"),
                    ("items_value", "items_value"),
                    ("total", "total"),
                    ("per_hour", "per_hour"),
                    ("items_count", "items_count"),
                    ("unknown_items", "unknown_items"),
                    ("location", "location"),
                    ("character", "character"),
                ] {
                    let missing = match obj.get(key) {
                        None | Some(Value::Null) => true,
                        Some(Value::String(s)) => s.is_empty(),
                        _ => false,
                    };
                    if missing {
                        if let Some(v) = entry.get(column) {
                            if !v.is_null() {
                                obj.insert(key.to_string(), v.clone());
                            }
                        }
                    }
                }
            }
            let date = entry_date(&payload, entry.get("date").and_then(Value::as_str).unwrap_or(""));
            let location = payload.get("location").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("Неизвестно").to_string();
            let character = payload
                .get("character")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "Неизвестно")
                .unwrap_or("")
                .to_string();
            let saved_at = payload.get("saved_at").and_then(Value::as_str).map(|s| s.to_string()).filter(|s| !s.is_empty())
                .or_else(|| entry.get("date").and_then(Value::as_str).map(|s| s.to_string()))
                .unwrap_or_default();
            let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
            let exp = as_int(payload.get("exp")).max(0);
            let exp_per_hour = as_int(payload.get("exp_per_hour"));
            let kills_total = payload_kills_total(&payload);
            let unknown_count = payload_unknown_count(&payload);
            tx.execute(
                "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, location, character, saved_at, payload, exp, exp_per_hour, kills_total, unknown_count) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    name, date, as_int(payload.get("elapsed_seconds")), as_int(payload.get("gold_picked")),
                    as_int(payload.get("items_value")), as_int(payload.get("total")), as_int(payload.get("per_hour")),
                    as_int(payload.get("items_count")), as_int(payload.get("unknown_items")), location, character,
                    saved_at, payload_json, exp, exp_per_hour, kills_total, unknown_count
                ],
            ).map_err(|e| e.to_string())?;
            let session_id = tx.last_insert_rowid();
            let facts = facts_from_payload(&payload);
            insert_facts(&tx, session_id, &facts).map_err(|e| e.to_string())?;
            count += 1;
        }
        tx.execute(
            "INSERT INTO meta(key, value) VALUES('migrated_json', '1') \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [],
        ).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        if let Some(marker) = marker {
            let _ = fs::write(marker, now_iso_seconds());
        }
        super::log_info(
            "data.db",
            &format!("Миграция JSON → SQLite: цен {}, синонимов {}, сессий {}", prices.len(), aliases.len(), count),
        );
        Ok(true)
    }

    pub fn backup_zip(
        &mut self,
        base_dir: &Path,
        sessions_dir: Option<&Path>,
        extra_files: &[PathBuf],
    ) -> Option<PathBuf> {
        let _ = fs::create_dir_all(base_dir);
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let mut target = base_dir.join(format!("loottrack-backup-{}.zip", stamp));
        let mut index = 1;
        while target.exists() {
            target = base_dir.join(format!("loottrack-backup-{}_{}.zip", stamp, index));
            index += 1;
        }
        let tmp_dir = std::env::temp_dir().join(format!("loottrack-backup-tmp-{}-{}", std::process::id(), stamp));
        let _ = fs::create_dir_all(&tmp_dir);
        let snapshot = tmp_dir.join("loottrack.db");
        let result = (|| -> Result<(), String> {
            let snap_str = snapshot.to_string_lossy().to_string();
            let _ = fs::remove_file(&snapshot);
            self.conn
                .execute("VACUUM INTO ?1", params![snap_str])
                .map_err(|e| format!("vacuum: {}", e))?;
            let payloads: Vec<(String, Option<String>)> = {
                let mut stmt = self.conn.prepare("SELECT file, payload FROM sessions ORDER BY id").map_err(|e| e.to_string())?;
                let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))
                    .map_err(|e| e.to_string())?;
                rows.flatten().collect()
            };
            let history_rows: Vec<Value> = {
                let sql = format!("{} ORDER BY s.date ASC, s.id ASC", HISTORY_SELECT);
                let mut stmt = self.conn.prepare(&sql).map_err(|e| e.to_string())?;
                let rows = stmt.query_map([], entry_from_row).map_err(|e| e.to_string())?;
                rows.flatten().collect()
            };
            let price_rows: Vec<(String, i64)> = self.load_prices();
            let alias_rows: Vec<(String, String)> = self.load_aliases();
            let mut sorted_prices = price_rows;
            sorted_prices.sort_by(|a, b| b.1.cmp(&a.1));
            let prices_pairs: Vec<(String, Value)> = sorted_prices.iter().map(|(n, p)| (n.clone(), json!(p))).collect();
            let aliases_pairs: Vec<(String, Value)> = alias_rows.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            let mut prices_json = String::from("{");
            for (i, (k, v)) in prices_pairs.iter().enumerate() {
                if i > 0 { prices_json.push_str(", "); }
                prices_json.push_str(&serde_json::to_string(k).unwrap());
                prices_json.push_str(": ");
                prices_json.push_str(&serde_json::to_string(v).unwrap());
            }
            prices_json.push('}');
            let mut aliases_json = String::from("{");
            for (i, (k, v)) in aliases_pairs.iter().enumerate() {
                if i > 0 { aliases_json.push_str(", "); }
                aliases_json.push_str(&serde_json::to_string(k).unwrap());
                aliases_json.push_str(": ");
                aliases_json.push_str(&serde_json::to_string(v).unwrap());
            }
            aliases_json.push('}');

            let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
            entries.push(("loottrack.db".to_string(), fs::read(&snapshot).map_err(|e| e.to_string())?));
            for path in extra_files {
                if path.is_file() {
                    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    if name == "prices.json" || name == "aliases.json" { continue; }
                    entries.push((name, fs::read(path).map_err(|e| e.to_string())?));
                }
            }
            entries.push(("prices.json".to_string(), prices_json.into_bytes()));
            entries.push(("aliases.json".to_string(), aliases_json.into_bytes()));
            let mut written: HashSet<String> = HashSet::new();
            for (name, raw) in payloads {
                if let Some(raw) = raw {
                    if !raw.is_empty() && written.insert(name.clone()) {
                        entries.push((format!("sessions/{}", name), raw.into_bytes()));
                    }
                }
            }
            let history_json = serde_json::to_string(&history_rows).unwrap_or_else(|_| "[]".to_string());
            entries.push(("sessions/history.json".to_string(), history_json.into_bytes()));
            written.insert("history.json".to_string());
            if let Some(dir) = sessions_dir {
                if dir.is_dir() {
                    if let Ok(rd) = fs::read_dir(dir) {
                        let mut names: Vec<String> = rd.flatten()
                            .filter_map(|e| e.file_name().to_string_lossy().to_string().into())
                            .filter(|n| n.ends_with(".json"))
                            .collect();
                        names.sort();
                        for name in names {
                            if written.contains(&name) { continue; }
                            let p = dir.join(&name);
                            if p.is_file() {
                                entries.push((format!("sessions/{}", name), fs::read(&p).map_err(|e| e.to_string())?));
                            }
                        }
                    }
                }
            }
            write_zip_stored(&target, &entries)?;
            Ok(())
        })();
        let _ = fs::remove_dir_all(&tmp_dir);
        if let Err(err) = result {
            super::log_warn("data.db", &format!("Не удалось создать резервную копию: {}", err));
            let _ = fs::remove_file(&target);
            return None;
        }
        Some(target)
    }
}

/// Терпимое чтение JSON при первичной миграции: битый `prices.json`/`aliases.json`
/// не должен блокировать открытие SQLite (warning + пустой словарь).
fn read_json_tolerant(path: &Path, default: Value) -> Value {
    match fs::read(path) {
        Ok(bytes) => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            match serde_json::from_slice::<Value>(bytes) {
                Ok(v) => v,
                Err(err) => {
                    super::log_warn(
                        "data.db",
                        &format!(
                            "Не удалось прочитать {} при миграции: {} — используется пустой словарь",
                            path.display(),
                            err
                        ),
                    );
                    default
                }
            }
        }
        Err(_) => default,
    }
}

fn read_json_strict(path: &Path, default: Value) -> Result<Value, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            serde_json::from_slice::<Value>(bytes).map_err(|e| format!("{}: {}", path.display(), e))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(default),
        Err(e) => Err(format!("{}: {}", path.display(), e)),
    }
}

pub fn open_database(
    path: &Path,
    prices_file: Option<&Path>,
    aliases_file: Option<&Path>,
    sessions_dir: Option<&Path>,
    marker: Option<&Path>,
) -> Option<Arc<Mutex<Database>>> {
    let db_mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    let mut db = match Database::open(path) {
        Ok(db) => db,
        Err(err) => {
            super::log_warn("data.db", &format!("Не удалось открыть базу {}: {}", path.display(), err));
            return None;
        }
    };
    if let (Some(pf), Some(af), Some(sd)) = (prices_file, aliases_file, sessions_dir) {
        if let Err(err) = db.migrate_json(pf, af, sd, marker) {
            super::log_warn("data.db", &format!("Миграция JSON не удалась: {}", err));
            return None;
        }
    }
    if let Some(pf) = prices_file {
        if let Err(err) = db.import_prices_json(pf, db_mtime) {
            super::log_warn("data.db", &format!("Импорт цен из prices.json не удался: {}", err));
        }
    }
    Some(Arc::new(Mutex::new(db)))
}

// ---------------------------------------------------------------------------
// CardBook и TypeBook (cards.db)
// ---------------------------------------------------------------------------

pub struct CardBook {
    pub cards: Vec<(String, i64)>,
    index: HashMap<String, usize>,
}

impl CardBook {
    pub fn load(path: &Path) -> Self {
        let mut book = Self { cards: Vec::new(), index: HashMap::new() };
        if !path.exists() {
            return book;
        }
        let conn = match Connection::open(path) {
            Ok(c) => c,
            Err(err) => {
                super::log_warn("data.cards", &format!("Не удалось открыть карты {}: {}", path.display(), err));
                return book;
            }
        };
        let mut stmt = match conn.prepare("SELECT name, signs FROM cards") {
            Ok(s) => s,
            Err(err) => {
                super::log_warn("data.cards", &format!("Не удалось прочитать карты {}: {}", path.display(), err));
                return book;
            }
        };
        let rows = stmt.query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<i64>>(1)?)));
        if let Ok(rows) = rows {
            for (name, signs) in rows.flatten() {
                let name = name.unwrap_or_default().trim().to_string();
                let count = signs.unwrap_or(0);
                let key = normalize(&name);
                if !name.is_empty() && !key.is_empty() {
                    if !book.index.contains_key(&key) {
                        book.index.insert(key, book.cards.len());
                        book.cards.push((name, count));
                    }
                }
            }
        }
        super::log_info("data.cards", &format!("Карт в базе: {}", book.cards.len()));
        book
    }

    pub fn lookup(&self, raw_name: &str) -> Option<(String, i64)> {
        let key = normalize(raw_name);
        let idx = *self.index.get(&key)?;
        Some(self.cards[idx].clone())
    }

    pub fn search(&self, query: &str) -> Vec<(String, i64)> {
        let key = normalize(query);
        let mut items: Vec<(String, i64)> = self
            .cards
            .iter()
            .filter(|(name, _)| key.is_empty() || normalize(name).contains(&key))
            .cloned()
            .collect();
        items.sort_by(|a, b| b.1.cmp(&a.1));
        items
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

pub struct TypeBook {
    pub types: HashMap<String, String>,
    index: HashMap<String, String>,
}

const RESOURCE_SUBTYPES: [&str; 2] = [
    "предметы для ремесла",
    "предметы для улучшения и крафта",
];

pub fn item_category(kind: &str, subtype: &str, _name: &str) -> String {
    if kind == "Трофей" && RESOURCE_SUBTYPES.contains(&subtype.trim().to_lowercase().as_str()) {
        return "Ресурс".to_string();
    }
    kind.to_string()
}

impl TypeBook {
    pub fn load(path: &Path) -> Self {
        let mut book = Self { types: HashMap::new(), index: HashMap::new() };
        if !path.exists() {
            return book;
        }
        let conn = match Connection::open(path) {
            Ok(c) => c,
            Err(err) => {
                super::log_warn("data.types", &format!("Не удалось прочитать типы {}: {}", path.display(), err));
                return book;
            }
        };
        let mut stmt = match conn.prepare("SELECT name, type, subtype FROM item_types") {
            Ok(s) => s,
            Err(err) => {
                super::log_warn("data.types", &format!("Не удалось прочитать типы {}: {}", path.display(), err));
                return book;
            }
        };
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        });
        if let Ok(rows) = rows {
            for (name, kind, subtype) in rows.flatten() {
                let name = name.unwrap_or_default().trim().to_string();
                let kind = kind.unwrap_or_default().trim().to_string();
                let key = normalize(&name);
                if !name.is_empty() && !key.is_empty() && !kind.is_empty() {
                    let category = item_category(&kind, &subtype.unwrap_or_default(), &name);
                    book.types.insert(name, category.clone());
                    book.index.insert(key, category);
                }
            }
        }
        super::log_info("data.types", &format!("Типов предметов: {}", book.types.len()));
        book
    }

    pub fn lookup(&self, raw_name: &str) -> Option<String> {
        if raw_name.is_empty() {
            return None;
        }
        self.index.get(&normalize(raw_name)).cloned()
    }
}

// ---------------------------------------------------------------------------
// PriceBook (data/prices.py)
// ---------------------------------------------------------------------------

const MIN_FUZZY_LEN: usize = 4;
const LENGTH_FLOOR: f64 = 0.5;
const NOISE_MAX_CHARS: usize = 8;
const NOISE_MIN_COVERAGE: f64 = 0.97;
const NOISE_MAX_WORD: usize = 3;
const TRIGRAM_MIN_CONTAINMENT: f64 = 0.35;

fn is_noise_suffix(matcher: &mut SequenceMatcher, first: &str, second: &str) -> bool {
    let len1 = first.chars().count();
    let len2 = second.chars().count();
    let delta = len1.abs_diff(len2);
    if delta > NOISE_MAX_CHARS {
        return false;
    }
    let (shorter, longer) = if len1 <= len2 { (first, second) } else { (second, first) };
    if !longer.starts_with(shorter) {
        return false;
    }
    let tail = &longer[shorter.len()..];
    let word_re = regex::Regex::new(r"[^\W\d_]").unwrap();
    for word in tail.split_whitespace() {
        if word_re.find_iter(word).count() > NOISE_MAX_WORD {
            return false;
        }
    }
    let matched: usize = matcher.matching_blocks().iter().map(|b| b.2).sum();
    let letters = word_re.find_iter(shorter).count();
    matched as f64 >= letters as f64 * NOISE_MIN_COVERAGE
}

/// Расстояние Левенштейна по символам (вставка/удаление/замена) с отсечением
/// по `max`: `None`, если расстояние больше `max`.
/// (Используется в нечётком поиске и подсказках похожих предметов.)
fn levenshtein_within(first: &str, second: &str, max: usize) -> Option<usize> {
    let a: Vec<char> = first.chars().collect();
    let b: Vec<char> = second.chars().collect();
    let (la, lb) = (a.len(), b.len());
    if la.abs_diff(lb) > max {
        return None;
    }
    if a == b {
        return Some(0);
    }
    let mut prev: Vec<usize> = (0..=lb).collect();
    let mut cur = vec![0usize; lb + 1];
    for i in 1..=la {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=lb {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(cur[j]);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let distance = prev[lb];
    if distance <= max { Some(distance) } else { None }
}

pub struct PriceBook {
    pub threshold: f64,
    /// Допуск Левенштейна для OCR-ошибок в нормализованном имени (0–2).
    pub max_distance: usize,
    pub db: Option<Arc<Mutex<Database>>>,
    pub cards: Option<CardBook>,
    pub sign_price: i64,
    pub prices_path: PathBuf,
    pub aliases_path: PathBuf,
    prices_order: Vec<String>,
    prices_map: HashMap<String, i64>,
    pub aliases: HashMap<String, String>,
    index: HashMap<String, String>,
    norm_keys: Vec<(String, String, HashSet<String>)>,
    cache: HashMap<String, Match>,
}

impl PriceBook {
    pub fn new(
        path: PathBuf,
        aliases_path: PathBuf,
        threshold: f64,
        db: Option<Arc<Mutex<Database>>>,
        cards: Option<CardBook>,
        sign_price: i64,
    ) -> Self {
        let mut book = Self {
            threshold,
            max_distance: 2,
            db,
            cards,
            sign_price,
            prices_path: path,
            aliases_path,
            prices_order: Vec::new(),
            prices_map: HashMap::new(),
            aliases: HashMap::new(),
            index: HashMap::new(),
            norm_keys: Vec::new(),
            cache: HashMap::new(),
        };
        book.load();
        super::log_info(
            "data.prices",
            &format!("Предметов в базе: {}, синонимов: {}", book.prices_map.len(), book.aliases.len()),
        );
        book
    }

    pub fn load(&mut self) {
        self.prices_order.clear();
        self.prices_map.clear();
        self.aliases.clear();
        if let Some(db) = &self.db {
            {
                let guard = db.lock().unwrap();
                for (name, price) in guard.load_prices() {
                    self.prices_order.push(name.clone());
                    self.prices_map.insert(name, price);
                }
                for (raw, target) in guard.load_aliases() {
                    self.aliases.insert(raw, target);
                }
            }
            self.rebuild_index();
            return;
        }
        let raw = read_json(&self.prices_path, json!({}));
        if let Some(obj) = raw.as_object() {
            for (key, value) in obj {
                let val = if let Some(inner) = value.as_object() {
                    inner.get("price").cloned().unwrap_or(json!(0))
                } else {
                    value.clone()
                };
                if let Some(price) = value_as_int(val) {
                    if !self.prices_map.contains_key(key) {
                        self.prices_order.push(key.clone());
                    }
                    self.prices_map.insert(key.clone(), price);
                }
            }
        }
        let aliases = read_json(&self.aliases_path, json!({}));
        if let Some(obj) = aliases.as_object() {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    self.aliases.insert(k.clone(), s.to_string());
                }
            }
        }
        self.rebuild_index();
    }

    fn rebuild_index(&mut self) {
        self.index.clear();
        self.norm_keys.clear();
        for name in &self.prices_order {
            // Индекс — по базовым именам (без суффикса слотов): слотовые
            // варианты «X (2 слота)» ищутся по базовому имени «X».
            let base = parse_slot_key(name).0;
            let key = normalize(&base);
            if !key.is_empty() && !self.index.contains_key(&key) {
                self.index.insert(key.clone(), base.clone());
                self.norm_keys.push((key.clone(), base, trigrams(&key)));
            }
        }
        self.cache.clear();
    }

    pub fn prices(&self) -> Vec<(String, i64)> {
        self.prices_order
            .iter()
            .map(|n| (n.clone(), self.prices_map.get(n).copied().unwrap_or(0)))
            .collect()
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    /// Настраиваемый допуск Левенштейна (0 — выключить, 1–2 правки).
    pub fn set_max_distance(&mut self, value: i64) {
        let clamped = value.clamp(0, 2) as usize;
        if self.max_distance != clamped {
            self.max_distance = clamped;
            self.cache.clear();
        }
    }

    pub fn len(&self) -> usize {
        let Some(cards) = &self.cards else { return self.prices_map.len() };
        let extra = cards
            .cards
            .iter()
            .filter(|(name, _)| !self.prices_map.contains_key(name) && self.card_price(name).is_some())
            .count();
        self.prices_map.len() + extra
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn card_price(&self, raw_name: &str) -> Option<Match> {
        let cards = self.cards.as_ref()?;
        let (canonical, signs) = cards.lookup(raw_name)?;
        if signs <= 0 {
            return None;
        }
        let explicit = self.prices_map.get(&canonical).copied().unwrap_or(0);
        let computed = signs * self.sign_price.max(0);
        let price = computed.max(explicit);
        if price <= 0 {
            return None;
        }
        Some(Match::new(canonical, Some(price), 1.0, "card"))
    }

    /// Цена по имени: для отображаемого имени со слотами — цена этого варианта
    /// или (если её нет) цена без слотов; для обычного имени — цена без слотов.
    pub fn price_of(&self, name: &str) -> Option<i64> {
        let (base, slots) = parse_slot_key(name);
        if slots > 0 {
            if let Some(price) = self.prices_map.get(&slot_key(&base, slots)) {
                return Some(*price);
            }
        } else if let Some(card) = self.card_price(&base) {
            return card.price;
        }
        if let Some(canonical) = self.index.get(&normalize(&base)) {
            if let Some(price) = self.prices_map.get(canonical) {
                return Some(*price);
            }
        }
        if slots > 0 || !base.eq(name.trim()) {
            if let Some(card) = self.card_price(&base) {
                return card.price;
            }
        }
        None
    }

    /// Цена для базового имени и числа слотов (цена слота или fallback на 0).
    fn slot_price(&self, base: &str, slots: i64) -> Option<i64> {
        if slots > 0 {
            if let Some(price) = self.prices_map.get(&slot_key(base, slots)) {
                return Some(*price);
            }
        }
        self.prices_map.get(base).copied()
    }

    /// Применяет к найденному базовому совпадению число слотов: имя варианта —
    /// `slot_key(base, slots)`, цена — цена слота или (fallback) цена без слотов.
    fn apply_slots(&self, m: Match, slots: i64) -> Match {
        if slots <= 0 {
            return m;
        }
        let (base, _) = parse_slot_key(&m.canonical);
        let display = slot_key(&base, slots);
        let price = self.prices_map.get(&display).copied().or(m.price);
        Match::new(display, price, m.ratio, &m.source)
    }

    /// Поиск по базовому имени (или карте); `resolve(raw)` = `resolve_slots(raw, 0)`.
    pub fn resolve(&mut self, raw_name: &str) -> Match {
        let key = normalize(raw_name);
        if key.is_empty() {
            return Match::new(raw_name, None, 0.0, "empty");
        }
        if let Some(card) = self.card_price(raw_name) {
            return card;
        }
        if let Some(alias) = self.aliases.get(&key) {
            let alias = alias.clone();
            let price = self.prices_map.get(&alias).copied();
            // Цена может быть только у слотового варианта — базовое совпадение
            // всё равно возвращаем, чтобы `resolve_slots` нашёл цену слота.
            let known = price.is_some()
                || self.prices_map.keys().any(|k| parse_slot_key(k).0 == alias);
            if known {
                return Match::new(alias, price, 1.0, "alias");
            }
        }
        if let Some(canonical) = self.index.get(&key) {
            let price = self.prices_map.get(canonical).copied();
            return Match::new(canonical.clone(), price, 1.0, "exact");
        }
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        let m = self.fuzzy(raw_name, &key);
        self.cache.insert(key, m.clone());
        m
    }

    /// Поиск с учётом слотов: слотовый вариант получает отдельное имя
    /// `Имя (N слота)` и цену слота (или fallback — цену без слотов).
    pub fn resolve_slots(&mut self, raw_name: &str, slots: i64) -> Match {
        let slots = slots.clamp(0, MAX_SLOTS);
        let m = self.resolve(raw_name);
        self.apply_slots(m, slots)
    }

    fn fuzzy(&self, raw_name: &str, key: &str) -> Match {
        if key.chars().count() < MIN_FUZZY_LEN {
            return Match::new(raw_name, None, 0.0, "short");
        }
        let mut best_name: Option<String> = None;
        let mut best_ratio = 0.0f64;
        let mut best_score = 0.0f64;
        let mut matcher = SequenceMatcher::new("", key);
        let qtri = trigrams(key);
        for (cand_key, candidate, cand_tri) in &self.norm_keys {
            let common = qtri.intersection(cand_tri).count();
            if (common as f64) < TRIGRAM_MIN_CONTAINMENT * cand_tri.len() as f64 {
                continue;
            }
            matcher.set_seq1(cand_key);
            if matcher.real_quick_ratio() < LENGTH_FLOOR {
                continue;
            }
            let ratio = matcher.ratio();
            let score = if ratio >= self.threshold {
                ratio
            } else if is_noise_suffix(&mut matcher, cand_key, key) {
                self.threshold
            } else {
                continue;
            };
            if score > best_score {
                best_score = score;
                best_ratio = ratio;
                best_name = Some(candidate.clone());
                if best_score >= 0.97 {
                    break;
                }
            }
        }
        if let Some(name) = best_name {
            let price = self.prices_map.get(&name).copied();
            return Match::new(name, price, (best_ratio * 1000.0).round() / 1000.0, "fuzzy");
        }
        // Левенштейн: OCR-ошибки в 1–2 буквах нормализованного имени (длина ≥ 4).
        // Латиницу не трогаем: её сначала пробует транслитерация в ChatParser.
        if self.max_distance > 0 && !key.chars().any(|c| c.is_ascii_alphabetic()) {
            let mut best: Option<(usize, f64, String)> = None;
            for (cand_key, candidate, _) in &self.norm_keys {
                // Короткие имена из БД (3 символа) нечётким Левенштейном не матчим.
                if cand_key.chars().count() < MIN_FUZZY_LEN {
                    continue;
                }
                let Some(distance) = levenshtein_within(key, cand_key, self.max_distance) else {
                    continue;
                };
                if distance == 0 {
                    continue;
                }
                matcher.set_seq1(cand_key);
                let ratio = matcher.ratio();
                let better = match &best {
                    None => true,
                    Some((best_d, best_r, best_name)) => {
                        distance < *best_d
                            || (distance == *best_d
                                && (ratio > *best_r + 1e-12
                                    || ((ratio - *best_r).abs() < 1e-12 && candidate < best_name)))
                    }
                };
                if better {
                    best = Some((distance, ratio, candidate.clone()));
                }
            }
            if let Some((_, ratio, name)) = best {
                let price = self.prices_map.get(&name).copied();
                return Match::new(name, price, (ratio * 1000.0).round() / 1000.0, "fuzzy");
            }
        }
        Match::new(raw_name, None, 0.0, "none")
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<(String, i64)> {
        let key = normalize(query);
        let mut card_names: HashSet<String> = HashSet::new();
        let mut items: Vec<(String, i64)> = Vec::new();
        if let Some(cards) = &self.cards {
            for (name, signs) in cards.search(query) {
                if signs <= 0 {
                    continue;
                }
                if let Some(card) = self.card_price(&name) {
                    card_names.insert(name.clone());
                    items.push((name, card.price.unwrap_or(0)));
                }
            }
        }
        // Все варианты цен, включая слотовые «Имя (N слота)»; поиск идёт по
        // нормализованному отображаемому имени (подстрока).
        for name in &self.prices_order {
            if card_names.contains(name) {
                continue;
            }
            let cand_key = normalize(name);
            if key.is_empty() || cand_key.contains(&key) {
                if let Some(price) = self.prices_map.get(name) {
                    items.push((name.clone(), *price));
                }
            }
        }
        items.sort_by(|a, b| b.1.cmp(&a.1));
        items.truncate(limit);
        items
    }

    /// Похожие предметы из базы цен для подсказок при привязке неизвестных.
    /// Вхождение подстроки (от 3 символов) приоритетнее, затем Левенштейн ≤ 3;
    /// сортировка: класс совпадения, расстояние, similarity↓, цена↓, имя↑.
    /// `suggest` возвращает базовые имена с ценой без слотов.
    pub fn suggest(&self, query: &str, limit: usize) -> Vec<(String, i64)> {
        self.suggest_slots(query, 0, limit)
    }

    /// Подсказки для слотового варианта: базовые имена, цена — цена слота или
    /// (fallback) цена без слотов.
    pub fn suggest_slots(&self, query: &str, slots: i64, limit: usize) -> Vec<(String, i64)> {
        let slots = slots.clamp(0, MAX_SLOTS);
        let key = normalize(query);
        if key.is_empty() || limit == 0 {
            return Vec::new();
        }
        // Кандидаты — базовые имена (по одному на предмет); цена с учётом слотов.
        let mut candidates: Vec<(String, i64)> = Vec::new();
        for name in &self.prices_order {
            let base = parse_slot_key(name).0;
            if base.is_empty() || candidates.iter().any(|(n, _)| n == &base) {
                continue;
            }
            let price = self.slot_price(&base, slots).unwrap_or(0);
            candidates.push((base, price));
        }
        if let Some(cards) = &self.cards {
            for (name, _signs) in &cards.cards {
                // Для карт — та же эффективная цена, что в resolve/search
                // (max явной цены и signs × sign_price), даже если имя уже в prices_map.
                if let Some(effective) = self.card_price(name).and_then(|card| card.price) {
                    if let Some(existing) = candidates.iter_mut().find(|(n, _)| n == name) {
                        existing.1 = effective;
                    } else {
                        candidates.push((name.clone(), effective));
                    }
                }
            }
        }
        let qlen = key.chars().count();
        let mut matcher = SequenceMatcher::new("", &key);
        // (класс, расстояние, similarity, цена, имя)
        let mut scored: Vec<(u8, usize, f64, i64, String)> = Vec::new();
        for (name, price) in candidates {
            let cand_key = normalize(&name);
            if cand_key.is_empty() {
                continue;
            }
            let cand_len = cand_key.chars().count();
            let class = if cand_key == key {
                0u8
            } else if qlen >= 3
                && (cand_key.contains(&key) || (cand_len >= 3 && key.contains(&cand_key)))
            {
                1u8
            } else if qlen >= 3 {
                2u8
            } else {
                continue;
            };
            let distance = if class < 2 {
                0
            } else {
                match levenshtein_within(&key, &cand_key, 3) {
                    Some(d) => d,
                    None => continue,
                }
            };
            matcher.set_seq1(&cand_key);
            let ratio = matcher.ratio();
            scored.push((class, distance, ratio, price, name));
        }
        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
                .then(b.3.cmp(&a.3))
                .then(a.4.cmp(&b.4))
        });
        scored.into_iter().take(limit).map(|s| (s.4, s.3)).collect()
    }

    /// Добавляет или обновляет цену. `name` — базовое имя или отображаемое имя
    /// со слотами (`Имя (2 слота)`); для слотового варианта хранится отдельная
    /// цена `(имя, слоты)`.
    pub fn add(&mut self, name: &str, price: i64) -> Match {
        let name = name.trim();
        let (base_in, slots) = parse_slot_key(name);
        let slots = slots.clamp(0, MAX_SLOTS);
        let card = self.cards.as_ref().and_then(|c| c.lookup(&base_in));
        let base = match &card {
            Some((canonical, _)) => canonical.clone(),
            None => self.index.get(&normalize(&base_in)).cloned().unwrap_or_else(|| base_in.clone()),
        };
        if slots == 0 {
            if let Some((_, signs)) = &card {
                if *signs <= 0 {
                    return Match::new(base, Some(0), 0.0, "card");
                }
                if price <= 0 {
                    if let Some(effective) = self.card_price(&base_in) {
                        return effective;
                    }
                    return Match::new(base, Some(0), 0.0, "card");
                }
            }
        }
        let display = slot_key(&base, slots);
        if !self.prices_map.contains_key(&display) {
            self.prices_order.push(display.clone());
        }
        self.prices_map.insert(display.clone(), price);
        let norm = normalize(&base);
        if !norm.is_empty() && !self.index.contains_key(&norm) {
            self.index.insert(norm.clone(), base.clone());
            self.norm_keys.push((norm.clone(), base.clone(), trigrams(&norm)));
        }
        self.cache.clear();
        self.save_prices();
        if slots == 0 && card.is_some() {
            if let Some(effective) = self.card_price(&base_in) {
                return effective;
            }
        }
        Match::new(display, Some(price), 1.0, "added")
    }

    /// Удаляет цену по отображаемому имени (`Имя` или `Имя (2 слота)`).
    pub fn delete(&mut self, name: &str) -> bool {
        let (base_in, slots) = parse_slot_key(name);
        let slots = slots.clamp(0, MAX_SLOTS);
        let card = if slots == 0 { self.cards.as_ref().and_then(|c| c.lookup(&base_in)) } else { None };
        let base = match &card {
            Some((canonical, _)) => canonical.clone(),
            None => self.index.get(&normalize(&base_in)).cloned().unwrap_or_else(|| base_in.clone()),
        };
        let display = slot_key(&base, slots);
        if !self.prices_map.contains_key(&display) {
            return false;
        }
        self.prices_map.remove(&display);
        self.prices_order.retain(|n| n != &display);
        self.rebuild_index();
        self.save_prices();
        true
    }

    pub fn add_alias(&mut self, wrong_name: &str, canonical: &str) {
        // Синоним хранится по базовому написанию (без суффикса слотов): слоты
        // определяются по иконке и применяются при поиске цены.
        let (wrong_base, _) = parse_slot_key(wrong_name);
        let key = normalize(&wrong_base);
        let (canonical_base, _) = parse_slot_key(canonical);
        let norm_canonical = normalize(&canonical_base);
        let target = self.index.get(&norm_canonical).cloned().unwrap_or(canonical_base);
        let target_known = self.prices_map.contains_key(&target)
            || self.prices_map.keys().any(|k| parse_slot_key(k).0 == target);
        if key.is_empty() || !target_known {
            return;
        }
        self.aliases.insert(key.clone(), target.clone());
        self.cache.remove(&key);
        if let Some(db) = &self.db {
            if let Err(err) = db.lock().unwrap().set_alias(&key, &target) {
                super::log_warn("data.prices", &format!("Не удалось сохранить синоним: {}", err));
            }
        } else {
            let pairs: Vec<(String, Value)> = self.aliases.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            write_json_ordered(&self.aliases_path, &pairs, true);
        }
        super::log_info("data.prices", &format!("Синоним: {} → {}", wrong_name, target));
    }

    pub fn remove_alias(&mut self, wrong_name: &str) {
        let (wrong_base, _) = parse_slot_key(wrong_name);
        let key = normalize(&wrong_base);
        if self.aliases.remove(&key).is_some() {
            self.cache.remove(&key);
            if let Some(db) = &self.db {
                if let Err(err) = db.lock().unwrap().delete_alias(&key) {
                    super::log_warn("data.prices", &format!("Не удалось удалить синоним: {}", err));
                }
            } else {
                let pairs: Vec<(String, Value)> = self.aliases.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                write_json_ordered(&self.aliases_path, &pairs, true);
            }
        }
    }

    pub fn clear_aliases(&mut self) -> usize {
        let n = self.aliases.len();
        self.aliases.clear();
        self.cache.clear();
        if let Some(db) = &self.db {
            if let Err(err) = db.lock().unwrap().clear_aliases() {
                super::log_warn("data.prices", &format!("Не удалось очистить синонимы: {}", err));
            }
        } else {
            write_json_ordered(&self.aliases_path, &[], true);
        }
        n
    }

    pub fn save_prices(&mut self) {
        if let Some(db) = &self.db {
            let pairs = self.prices();
            if let Err(err) = db.lock().unwrap().replace_prices(&pairs) {
                super::log_warn("data.prices", &format!("Не удалось сохранить цены в БД: {}", err));
            }
            return;
        }
        let mut pairs = self.prices();
        pairs.sort_by(|a, b| b.1.cmp(&a.1));
        let ordered: Vec<(String, Value)> = pairs.into_iter().map(|(k, v)| (k, json!(v))).collect();
        write_json_ordered(&self.prices_path, &ordered, true);
    }
}

// ---------------------------------------------------------------------------
// MonsterBook (data/monsters.py)
// ---------------------------------------------------------------------------

/// «Шумный хвост» для имён монстров: в отличие от `is_noise_suffix` для цен,
/// покрытие считается от полной длины короткого имени (как в Python
/// `_is_noise_suffix`), а не только от числа букв.
fn is_noise_suffix_monster(matcher: &mut SequenceMatcher, first: &str, second: &str) -> bool {
    let len1 = first.chars().count();
    let len2 = second.chars().count();
    let delta = len1.abs_diff(len2);
    if delta > NOISE_MAX_CHARS {
        return false;
    }
    let (shorter, longer) = if len1 <= len2 { (first, second) } else { (second, first) };
    if !longer.starts_with(shorter) {
        return false;
    }
    let tail = &longer[shorter.len()..];
    let word_re = regex::Regex::new(r"[^\W\d_]").unwrap();
    for word in tail.split_whitespace() {
        if word_re.find_iter(word).count() > NOISE_MAX_WORD {
            return false;
        }
    }
    let matched: usize = matcher.matching_blocks().iter().map(|b| b.2).sum();
    matched as f64 >= shorter.chars().count() as f64 * NOISE_MIN_COVERAGE
}

/// Справочник имён монстров (только имена, без `xp`/`level`) с точным и
/// нечётким поиском; кэш хранит и положительные, и отрицательные результаты.
pub struct MonsterBook {
    pub path: PathBuf,
    pub threshold: f64,
    names: Vec<String>,
    index: HashMap<String, String>,
    norm_keys: Vec<(String, String, HashSet<String>)>,
    cache: HashMap<String, Option<String>>,
}

impl MonsterBook {
    /// Загружает справочник из SQLite; при отсутствии/повреждении БД книга
    /// остаётся пустой (имена из лога идут как есть), в лог пишется warning.
    pub fn load(path: PathBuf, threshold: f64) -> Self {
        let mut book = Self::empty(path, threshold);
        match Self::read_names(&book.path) {
            Ok(names) => book.build(names),
            Err(err) => {
                super::log_warn(
                    "data.monsters",
                    &format!("Не удалось прочитать справочник монстров {}: {}", book.path.display(), err),
                );
            }
        }
        super::log_info("data.monsters", &format!("Монстров в справочнике: {}", book.names.len()));
        book
    }

    /// Книга из готового списка имён (unit-тесты и parity-фикстуры).
    pub fn from_names(names: &[String], threshold: f64) -> Self {
        let mut book = Self::empty(PathBuf::new(), threshold);
        book.build(names.to_vec());
        book
    }

    fn empty(path: PathBuf, threshold: f64) -> Self {
        Self {
            path,
            threshold,
            names: Vec::new(),
            index: HashMap::new(),
            norm_keys: Vec::new(),
            cache: HashMap::new(),
        }
    }

    fn read_names(path: &Path) -> Result<Vec<String>, String> {
        if !path.is_file() {
            return Err("файл не найден".to_string());
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare("SELECT name FROM monsters").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, Option<String>>(0))
            .map_err(|e| e.to_string())?;
        let mut set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for row in rows {
            if let Some(name) = row.map_err(|e| e.to_string())? {
                let name = name.trim().to_string();
                if !name.is_empty() {
                    set.insert(name);
                }
            }
        }
        Ok(set.into_iter().collect())
    }

    fn build(&mut self, names: Vec<String>) {
        let set: std::collections::BTreeSet<String> = names
            .into_iter()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        self.names = set.into_iter().collect();
        self.index.clear();
        self.norm_keys.clear();
        for name in &self.names {
            let key = normalize(name);
            if !key.is_empty() && !self.index.contains_key(&key) {
                self.index.insert(key.clone(), name.clone());
                self.norm_keys.push((key.clone(), name.clone(), trigrams(&key)));
            }
        }
        self.cache.clear();
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn set_threshold(&mut self, threshold: f64) {
        if threshold != self.threshold {
            self.threshold = threshold;
            self.cache.clear();
        }
    }

    /// Каноническое имя из справочника или сырое имя, если совпадения нет.
    pub fn resolve(&mut self, raw_name: &str) -> String {
        let key = normalize(raw_name);
        if key.is_empty() || self.norm_keys.is_empty() {
            return raw_name.to_string();
        }
        if let Some(canonical) = self.index.get(&key) {
            return canonical.clone();
        }
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone().unwrap_or_else(|| raw_name.to_string());
        }
        let found = self.fuzzy(&key);
        self.cache.insert(key, found.clone());
        found.unwrap_or_else(|| raw_name.to_string())
    }

    fn fuzzy(&self, key: &str) -> Option<String> {
        if key.chars().count() < MIN_FUZZY_LEN {
            return None;
        }
        let mut best_name: Option<String> = None;
        let mut best_score = 0.0f64;
        let mut matcher = SequenceMatcher::new("", key);
        let qtri = trigrams(key);
        for (cand_key, candidate, cand_tri) in &self.norm_keys {
            let common = qtri.intersection(cand_tri).count();
            if (common as f64) < TRIGRAM_MIN_CONTAINMENT * cand_tri.len() as f64 {
                continue;
            }
            matcher.set_seq1(cand_key);
            if matcher.real_quick_ratio() < LENGTH_FLOOR {
                continue;
            }
            let ratio = matcher.ratio();
            let score = if ratio >= self.threshold {
                ratio
            } else if is_noise_suffix_monster(&mut matcher, cand_key, key) {
                self.threshold
            } else {
                continue;
            };
            // Строгое сравнение: при равенстве остаётся первый по алфавиту.
            if score > best_score {
                best_score = score;
                best_name = Some(candidate.clone());
            }
        }
        best_name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("loottrack_store_test_{}_{}_{}.db", name, std::process::id(), nanos))
    }

    #[test]
    fn incompatible_schema_is_rejected_without_changes() {
        let path = temp_db("incompat");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE sessions (id INTEGER PRIMARY KEY, file TEXT);").unwrap();
        }
        let res = Database::open(&path);
        assert!(res.is_err(), "несовместимая схема должна отклоняться");
        let conn = Connection::open(&path).unwrap();
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(tables, vec!["sessions".to_string()], "файл БД не должен меняться");
        let cols: Vec<String> = conn
            .prepare("PRAGMA table_info(sessions)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(cols, vec!["id".to_string(), "file".to_string()]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn wrong_schema_version_is_rejected() {
        let path = temp_db("version");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn.execute("INSERT INTO meta(key, value) VALUES('schema_version', '99')", []).unwrap();
        }
        assert!(Database::open(&path).is_err());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn fresh_and_reopened_db_ok() {
        let path = temp_db("ok");
        let db = Database::open(&path).unwrap();
        assert_eq!(db.load_prices().len(), 0);
        drop(db);
        let db2 = Database::open(&path).unwrap();
        assert_eq!(db2.load_prices().len(), 0);
        drop(db2);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn payload_is_empty_detects_empty_and_filled_sessions() {
        let empty = json!({
            "gold_picked": 0,
            "items_value": 0,
            "total": 0,
            "per_hour": 0,
            "items_count": 0,
            "unique_items": 0,
            "unknown_items": 0,
            "unknown_count": 0,
            "elapsed_seconds": 120,
            "items": {},
            "unknown": {},
            "categories": {},
            "location": "Неизвестно",
            "location_stats": [],
            "exp": 0,
            "exp_per_hour": 0,
            "kills": {},
            "event_log": [],
            "saved_at": "2026-12-22T10:00:00"
        });
        assert!(payload_is_empty(&empty));
        assert!(payload_is_empty(&json!({})));
        assert!(payload_is_empty(&json!(null)));
        // Нулевые количества в словарях и событиях не делают сессию непустой.
        let mut zeros = empty.clone();
        zeros["items"] = json!({"Морион": 0});
        zeros["unknown"] = json!({"Шкура": 0});
        zeros["kills"] = json!({"Кабан": 0});
        zeros["event_log"] = json!([{"type": "item", "quantity": 0, "total": 0}, {"type": "gold", "amount": 0}]);
        assert!(payload_is_empty(&zeros));

        for (key, value) in [
            ("gold_picked", json!(1)),
            ("items_value", json!(5)),
            ("total", json!(5)),
            ("exp", json!(10)),
            ("items", json!({"Морион": 1})),
            ("unknown", json!({"Шкура": 2})),
            ("kills", json!({"Кабан": 1})),
            (
                "event_log",
                json!([{"type": "item_unknown", "name": "Шкура", "quantity": 1, "total": 0}]),
            ),
            ("event_log", json!([{"type": "gold", "amount": 100}])),
        ] {
            let mut filled = empty.clone();
            filled[key] = value;
            assert!(!payload_is_empty(&filled), "непустая сессия по ключу {key}");
        }
    }

    #[test]
    fn empty_sessions_are_not_saved_and_hidden_in_history() {
        let path = temp_db("empty_sessions");
        let mut db = Database::open(&path).unwrap();
        let empty = json!({
            "gold_picked": 0, "items_value": 0, "total": 0, "per_hour": 0,
            "items_count": 0, "unknown_items": 0, "unknown_count": 0,
            "elapsed_seconds": 300, "items": {}, "unknown": {}, "kills": {},
            "exp": 0, "event_log": [], "location": "Неизвестно"
        });
        db.save_session("session_empty.json", &empty).unwrap();
        let count: i64 = db.conn.query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0, "пустая сессия не должна попадать в БД");

        // Старая пустая строка в БД (до фильтрации) не показывается в истории и аналитике.
        db.conn
            .execute(
                "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, location, saved_at, payload) \
                 VALUES('session_legacy_empty.json', '2026-01-01 00:00', 100, 0, 0, 0, 0, 0, 0, 'Неизвестно', '', ?1)",
                params![serde_json::to_string(&empty).unwrap()],
            )
            .unwrap();

        for (file, date, gold) in [
            ("session_20261201_100000.json", "2026-12-01 10:00", 100),
            ("session_20261202_100000.json", "2026-12-02 10:00", 200),
        ] {
            let payload = json!({
                "gold_picked": gold, "items_value": 0, "total": gold, "per_hour": gold * 10,
                "items_count": 0, "unknown_items": 0, "unknown_count": 0,
                "elapsed_seconds": 60, "items": {}, "unknown": {}, "kills": {},
                "exp": 0, "event_log": [], "saved_at": date.replace(' ', "T"), "location": "Пещеры"
            });
            db.save_session(file, &payload).unwrap();
        }
        let all: i64 = db.conn.query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap();
        assert_eq!(all, 3, "две непустые и одна старая пустая строка");
        let hist = db.history(10);
        assert_eq!(hist.len(), 2, "история без пустых: {hist:?}");
        assert_eq!(hist[0]["file"], "session_20261202_100000.json");
        assert_eq!(db.history(1).len(), 1, "limit набирается после фильтра");
        let best = db.best().expect("есть лучшая непустая сессия");
        assert_eq!(best["file"], "session_20261202_100000.json");
        let rows = db.analytics_rows(10);
        assert_eq!(rows.len(), 2, "аналитика без пустых");
        assert!(rows.iter().all(|(entry, _)| entry["file"] != "session_legacy_empty.json"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn legacy_nonzero_columns_survive_placeholder_payload_and_empty_resave_keeps_row() {
        let path = temp_db("legacy_keep");
        let mut db = Database::open(&path).unwrap();
        let placeholder = json!({
            "gold_picked": 0, "items_value": 0, "total": 0, "items": {}, "unknown": {},
            "event_log": [], "saved_at": "", "location": "Пещеры"
        });
        // Старая запись: сводные колонки ненулевые, payload — заглушка с нулями.
        db.conn
            .execute(
                "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, location, saved_at, payload) \
                 VALUES('session_legacy_keep.json', '2026-01-01 10:00', 60, 500, 0, 500, 30000, 0, 0, 'Пещеры', '', ?1)",
                params![serde_json::to_string(&placeholder).unwrap()],
            )
            .unwrap();
        let hist = db.history(10);
        assert_eq!(hist.len(), 1, "ненулевые колонки не скрываются заглушкой: {hist:?}");
        assert_eq!(hist[0]["gold_picked"], 500);
        assert!(db.analytics_rows(10).iter().any(|(e, _)| e["file"] == "session_legacy_keep.json"));

        // Повторное сохранение пустого снимка в тот же file не затирает непустую строку.
        db.save_session("session_legacy_keep.json", &placeholder).unwrap();
        let hist = db.history(10);
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0]["gold_picked"], 500, "пустой снимок не перезаписал сессию");
        let _ = fs::remove_file(&path);
    }

    const V1_TEST_SCHEMA: &str = "
CREATE TABLE prices (name TEXT PRIMARY KEY, price INTEGER NOT NULL);
CREATE TABLE aliases (raw TEXT PRIMARY KEY, target TEXT NOT NULL);
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file TEXT UNIQUE NOT NULL,
    date TEXT,
    duration INTEGER NOT NULL DEFAULT 0,
    gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    per_hour INTEGER NOT NULL DEFAULT 0,
    items_count INTEGER NOT NULL DEFAULT 0,
    unknown_items INTEGER NOT NULL DEFAULT 0,
    location TEXT,
    saved_at TEXT,
    payload TEXT
);
CREATE INDEX idx_sessions_date ON sessions(date);
CREATE TABLE session_items (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    qty INTEGER NOT NULL DEFAULT 0,
    value INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (session_id, name)
);
CREATE INDEX idx_items_session ON session_items(session_id);
CREATE TABLE session_locations (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    location TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0,
    gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (session_id, location)
);
CREATE INDEX idx_locations_session ON session_locations(session_id);
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO meta(key, value) VALUES('schema_version', '1');
";

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_store_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn insert_v1_session(conn: &Connection, file: &str, date: &str, payload: &Value) {
        conn.execute(
            "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, items_count, \
             unknown_items, location, saved_at, payload) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                file,
                date,
                as_int(payload.get("elapsed_seconds")),
                as_int(payload.get("gold_picked")),
                as_int(payload.get("items_value")),
                as_int(payload.get("total")),
                as_int(payload.get("per_hour")),
                as_int(payload.get("items_count")),
                as_int(payload.get("unknown_items")),
                payload.get("location").and_then(Value::as_str).unwrap_or("Неизвестно"),
                payload.get("saved_at").and_then(Value::as_str).unwrap_or(date),
                serde_json::to_string(payload).unwrap(),
            ],
        )
        .unwrap();
    }

    fn backup_files(dir: &Path) -> Vec<PathBuf> {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().map(|n| n.to_string_lossy().contains(".v1-backup-")).unwrap_or(false))
            .collect()
    }

    #[test]
    fn v1_migration_creates_backup_and_normalized_facts() {
        let dir = temp_dir("migr_v1");
        let db_path = dir.join("loottrack.db");
        let payload_a = json!({
            "saved_at": "2026-12-01T10:00:00",
            "elapsed_seconds": 300, "gold_picked": 100, "items_value": 250, "total": 350,
            "per_hour": 4200, "items_count": 3, "unique_items": 2, "unknown_items": 1,
            "unknown_count": 1, "location": "Пещеры",
            "items": {"Морион": 2, "Клык орка": 1},
            "unknown": {"Шкура": 1},
            "location_stats": [
                {"location": "Пещеры", "seconds": 240, "gold": 100, "items_value": 200, "total": 300, "per_hour": 4500},
                {"location": "Шахты", "seconds": 60, "gold": 0, "items_value": 50, "total": 50, "per_hour": 3000}
            ],
            "exp": 70, "exp_per_hour": 840, "kills": {"Кабан": 1},
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100, "time": "10:00:01", "location": "Пещеры"},
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100, "time": "10:01:00", "location": "Шахты"},
                {"type": "item", "name": "Клык орка", "quantity": 1, "price": 50, "total": 50, "time": "10:02:00", "location": "Шахты"},
                {"type": "item_unknown", "name": "Шкура", "quantity": 1, "price": null, "total": 0, "time": "10:03:00", "location": "Шахты"},
                {"type": "gold", "amount": 100, "time": "10:04:00", "location": "Пещеры"}
            ]
        });
        let payload_b = json!({
            "saved_at": "2026-12-02T10:00:00",
            "elapsed_seconds": 60, "gold_picked": 500, "items_value": 0, "total": 500,
            "per_hour": 30000, "items_count": 3, "unique_items": 1, "unknown_items": 0,
            "unknown_count": 0, "location": "Шахты",
            "items": {"Морион": 3}, "unknown": {}, "exp": 0, "kills": {}, "event_log": []
        });
        let payload_c = json!({
            "saved_at": "2026-12-03T10:00:00",
            "elapsed_seconds": 10, "gold_picked": 0, "items_value": 0, "total": 0,
            "per_hour": 0, "items_count": 0, "unknown_items": 0, "unknown_count": 0,
            "location": "Неизвестно", "items": {}, "unknown": {}, "exp": 0, "kills": {}, "event_log": []
        });
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(V1_TEST_SCHEMA).unwrap();
            conn.execute("INSERT INTO prices(name, price) VALUES('Морион', 100)", []).unwrap();
            insert_v1_session(&conn, "session_a.json", "2026-12-01 10:00", &payload_a);
            insert_v1_session(&conn, "session_b.json", "2026-12-02 10:00", &payload_b);
            insert_v1_session(&conn, "session_c.json", "2026-12-03 10:00", &payload_c);
        }

        let mut db = Database::open(&db_path).expect("миграция v1→v2");
        let backups = backup_files(&dir);
        assert_eq!(backups.len(), 1, "автобэкап: {backups:?}");
        {
            let bconn = Connection::open(&backups[0]).unwrap();
            let ver: String = bconn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ver, "1", "бэкап — исходная v1");
            let count: i64 = bconn.query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap();
            assert_eq!(count, 3);
        }
        assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        assert!(db.meta_get("v1_backup").is_some());
        let count = |sql: &str| -> i64 { db.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM session_items"), 4);
        assert_eq!(count("SELECT count(*) FROM session_unknowns"), 1);
        assert_eq!(count("SELECT count(*) FROM session_kills"), 1);
        assert_eq!(count("SELECT count(*) FROM session_locations"), 4);
        assert_eq!(db.history(10).len(), 2, "пустая сессия C отфильтрована");
        let hist = db.unknown_history(None);
        assert_eq!(
            hist,
            vec![UnknownHistoryRow {
                name: "Шкура".to_string(),
                qty: 1,
                last_date: "2026-12-01 10:00".to_string(),
                sessions: 1
            }]
        );

        let sessions = db.analytics_sessions();
        assert_eq!(sessions.len(), 2);
        let a = sessions.iter().find(|s| s.file == "session_a.json").expect("A");
        assert_eq!(a.exp, 70);
        assert_eq!(a.exp_per_hour, 840);
        assert_eq!(a.kills_total, 1);
        assert_eq!(a.unknown_count, 1);
        assert_eq!(a.items.len(), 3);
        assert_eq!(a.items[0].name, "Морион");
        assert_eq!(a.items[0].price, Some(100));
        assert_eq!(a.items[0].value, 100);
        assert_eq!(a.items[0].location, "Пещеры");
        assert_eq!(a.items[0].time, "10:00:01");
        let m_total: i64 = a.items.iter().map(|i| i.value).sum();
        assert_eq!(m_total, 250);
        assert_eq!(a.kills, vec![KillFact { monster: "Кабан".to_string(), qty: 1, location: "Пещеры".to_string() }]);
        let pesh = a.locations.iter().find(|l| l.location == "Пещеры").unwrap();
        assert_eq!((pesh.exp, pesh.kills_total), (70, 1));
        let shah = a.locations.iter().find(|l| l.location == "Шахты").unwrap();
        assert_eq!((shah.exp, shah.kills_total, shah.seconds, shah.total), (0, 0, 60, 50));

        let b = sessions.iter().find(|s| s.file == "session_b.json").expect("B");
        assert_eq!(b.items.len(), 1);
        assert_eq!(b.items[0].price, None, "старая сессия без журнала: цена неизвестна");
        assert_eq!(b.items[0].value, 0);
        assert_eq!(b.items[0].location, "Шахты");
        assert_eq!(b.locations[0].location, "Шахты");

        // Цены сохранённых фактов не пересчитываются при изменении прайса.
        db.set_price("Морион", 9999).unwrap();
        let after = db.analytics_sessions();
        let a2 = after.iter().find(|s| s.file == "session_a.json").unwrap();
        assert_eq!(a2.items.iter().map(|i| i.value).sum::<i64>(), 250);
        assert_eq!(a2.items[0].price, Some(100));
        drop(db);

        // Повторное открытие v2 не запускает миграцию заново.
        let db2 = Database::open(&db_path).unwrap();
        assert_eq!(backup_files(&dir).len(), 1);
        assert_eq!(db2.analytics_sessions().len(), 2);
        drop(db2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v1_incompatible_or_corrupt_db_is_rejected_without_changes() {
        let dir = temp_dir("migr_bad");
        let db_path = dir.join("loottrack.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(V1_TEST_SCHEMA).unwrap();
            conn.execute_batch("ALTER TABLE sessions DROP COLUMN payload;").unwrap();
        }
        let before = fs::read(&db_path).unwrap();
        assert!(Database::open(&db_path).is_err(), "v1 без колонки payload отклоняется");
        assert_eq!(fs::read(&db_path).unwrap(), before, "файл не изменён");
        assert!(backup_files(&dir).is_empty(), "бэкап не создаётся при отказе");

        let bad_path = dir.join("corrupt.db");
        fs::write(&bad_path, b"not a sqlite database").unwrap();
        let before_bad = fs::read(&bad_path).unwrap();
        assert!(Database::open(&bad_path).is_err());
        assert_eq!(fs::read(&bad_path).unwrap(), before_bad);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_prices_json_respects_newer_db_and_runs_once() {
        let dir = temp_dir("prices_import");
        let db_path = dir.join("loottrack.db");
        let prices_path = dir.join("prices.json");
        // 1) prices.json старее БД: отличающаяся цена не затирает БД, недостающая добавляется.
        fs::write(&prices_path, json!({"Морион": 12000, "Клык орка": 100, "Новый": 50}).to_string()).unwrap();
        {
            let mut db = Database::open(&db_path).unwrap();
            db.set_price("Морион", 9900).unwrap();
            db.set_price("Клык орка", 100).unwrap();
            let newer_db = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
            let (added, updated, skipped) = db.import_prices_json(&prices_path, Some(newer_db)).unwrap();
            assert_eq!((added, updated, skipped), (1, 0, 1));
            let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
            assert_eq!(map.get("Морион"), Some(&9900), "свежая цена БД не затёрта");
            assert_eq!(map.get("Новый"), Some(&50));
            assert_eq!(db.meta_get("prices_json_imported").as_deref(), Some("1"));
            // Повторно (даже если файл изменился) импорт не запускается.
            fs::write(&prices_path, json!({"Морион": 1, "Ещё": 2}).to_string()).unwrap();
            let (a2, u2, s2) = db.import_prices_json(&prices_path, None).unwrap();
            assert_eq!((a2, u2, s2), (0, 0, 0));
            let map2: HashMap<String, i64> = db.load_prices().into_iter().collect();
            assert_eq!(map2.get("Морион"), Some(&9900));
        }
        // 2) prices.json новее исходной БД: отличающаяся цена переносится как пользовательская.
        let dir2 = temp_dir("prices_import_new");
        let db_path2 = dir2.join("loottrack.db");
        let prices_path2 = dir2.join("prices.json");
        fs::write(&prices_path2, json!({"Морион": 12000}).to_string()).unwrap();
        {
            let mut db = Database::open(&db_path2).unwrap();
            db.set_price("Морион", 9900).unwrap();
            let old_db = Some(std::time::SystemTime::UNIX_EPOCH);
            let (added, updated, skipped) = db.import_prices_json(&prices_path2, old_db).unwrap();
            assert_eq!((added, updated, skipped), (0, 1, 0));
            let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
            assert_eq!(map.get("Морион"), Some(&12000));
        }
        // 3) нет prices.json — метка не ставится, позже файл импортируется.
        let dir3 = temp_dir("prices_import_missing");
        let db_path3 = dir3.join("loottrack.db");
        let prices_path3 = dir3.join("prices.json");
        {
            let mut db = Database::open(&db_path3).unwrap();
            assert_eq!(db.import_prices_json(&prices_path3, None).unwrap(), (0, 0, 0));
            assert!(db.meta_get("prices_json_imported").is_none());
            fs::write(&prices_path3, json!({"Новый": 7}).to_string()).unwrap();
            assert_eq!(db.import_prices_json(&prices_path3, None).unwrap(), (1, 0, 0));
            assert_eq!(db.meta_get("prices_json_imported").as_deref(), Some("1"));
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
        let _ = fs::remove_dir_all(&dir3);

        // 4) Битый prices.json: ошибка импорта, метка не ставится, БД не меняется.
        let dir4 = temp_dir("prices_import_broken");
        let db_path4 = dir4.join("loottrack.db");
        let prices_path4 = dir4.join("prices.json");
        fs::write(&prices_path4, "{broken").unwrap();
        {
            let mut db = Database::open(&db_path4).unwrap();
            db.set_price("Морион", 9900).unwrap();
            assert!(db.import_prices_json(&prices_path4, None).is_err());
            assert!(db.meta_get("prices_json_imported").is_none());
            let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
            assert_eq!(map.get("Морион"), Some(&9900));
        }
        // Битый prices.json не мешает первичной миграции JSON → SQLite и открытию БД.
        let dir5 = temp_dir("prices_import_broken_fresh");
        let db_path5 = dir5.join("loottrack.db");
        let prices_path5 = dir5.join("prices.json");
        let aliases_path5 = dir5.join("aliases.json");
        let sessions_dir5 = dir5.join("sessions");
        fs::create_dir_all(&sessions_dir5).unwrap();
        fs::write(&prices_path5, "{broken").unwrap();
        fs::write(&aliases_path5, "{broken").unwrap();
        fs::write(sessions_dir5.join("history.json"), "[]").unwrap();
        let shared = open_database(
            &db_path5,
            Some(&prices_path5),
            Some(&aliases_path5),
            Some(&sessions_dir5),
            None,
        )
        .expect("битый prices.json не блокирует открытие БД");
        let db = shared.lock().unwrap();
        assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        assert_eq!(db.meta_get("migrated_json").as_deref(), Some("1"));
        assert!(db.load_prices().is_empty());
        assert!(db.meta_get("prices_json_imported").is_none(), "битый файл не помечается импортированным");
        drop(db);
        let _ = fs::remove_dir_all(&dir4);
        let _ = fs::remove_dir_all(&dir5);
    }

    #[test]
    fn facts_from_payload_new_format_distributes_exp_and_kills_by_location() {
        let payload = json!({
            "location": "Пещеры",
            "items_value": 300, "total": 400, "gold_picked": 100,
            "items": {"Морион": 3}, "unknown": {"Шкура": 1},
            "exp": 200, "kills": {"Кабан": 2, "Жук": 1},
            "location_stats": [
                {"location": "Пещеры", "seconds": 100, "gold": 100, "items_value": 200, "total": 300,
                 "exp": 150, "kills": {"Кабан": 2}},
                {"location": "Шахты", "seconds": 50, "gold": 0, "items_value": 100, "total": 100,
                 "exp": 50, "kills": {"Жук": 1}}
            ],
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 2, "price": 100, "total": 200, "location": "Пещеры", "time": "10:00:00"},
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100, "location": "Шахты", "time": "10:01:00"},
                {"type": "item_unknown", "name": "Шкура", "quantity": 1, "location": "Шахты", "time": "10:02:00"}
            ]
        });
        let facts = facts_from_payload(&payload);
        assert_eq!(facts.items.len(), 2);
        assert_eq!(facts.items[0].location, "Пещеры");
        assert_eq!(facts.items[1].location, "Шахты");
        assert_eq!(facts.unknowns, vec![UnknownFact { name: "Шкура".into(), qty: 1, location: "Шахты".into() }]);
        assert_eq!(
            facts.kills,
            vec![
                KillFact { monster: "Кабан".into(), qty: 2, location: "Пещеры".into() },
                KillFact { monster: "Жук".into(), qty: 1, location: "Шахты".into() }
            ]
        );
        let pesh = facts.locations.iter().find(|l| l.location == "Пещеры").unwrap();
        assert_eq!((pesh.exp, pesh.kills_total), (150, 2));
        let shah = facts.locations.iter().find(|l| l.location == "Шахты").unwrap();
        assert_eq!((shah.exp, shah.kills_total), (50, 1));
        // Старый формат без per-loc exp/kills: всё на основную локацию.
        let old = json!({
            "location": "Пещеры", "exp": 70, "kills": {"Кабан": 1},
            "location_stats": [{"location": "Пещеры", "seconds": 10, "gold": 0, "items_value": 0, "total": 0},
                               {"location": "Шахты", "seconds": 10, "gold": 0, "items_value": 0, "total": 0}],
            "event_log": [{"type": "gold", "amount": 1, "location": "Шахты"}]
        });
        let old_facts = facts_from_payload(&old);
        let pesh = old_facts.locations.iter().find(|l| l.location == "Пещеры").unwrap();
        assert_eq!((pesh.exp, pesh.kills_total), (70, 1));
        let shah = old_facts.locations.iter().find(|l| l.location == "Шахты").unwrap();
        assert_eq!((shah.exp, shah.kills_total), (0, 0));
        assert_eq!(old_facts.kills, vec![KillFact { monster: "Кабан".into(), qty: 1, location: "Пещеры".into() }]);
    }

    fn text_price_book(prices: Value) -> (PriceBook, PathBuf, PathBuf) {
        let dir = temp_dir("price_book");
        let prices_path = dir.join("prices.json");
        let aliases_path = dir.join("aliases.json");
        fs::write(&prices_path, prices.to_string()).unwrap();
        fs::write(&aliases_path, "{}").unwrap();
        let book = PriceBook::new(prices_path.clone(), aliases_path.clone(), 0.99, None, None, 50000);
        (book, prices_path, aliases_path)
    }

    #[test]
    fn levenshtein_fuzzy_recognizes_ocr_errors_and_respects_threshold() {
        let (mut book, prices_path, aliases_path) = text_price_book(json!({
            "Морион": 9900, "Ключ Каменный": 1500, "Осколок хрустальной реки": 900
        }));
        assert_eq!(book.max_distance, 2);
        // 1 правка: замена, удаление, вставка.
        let m = book.resolve("Мориан");
        assert_eq!((m.canonical.as_str(), m.price, m.source.as_str()), ("Морион", Some(9900), "fuzzy"));
        let m = book.resolve("Мрион");
        assert_eq!((m.canonical.as_str(), m.price), ("Морион", Some(9900)));
        let m = book.resolve("Моррион");
        assert_eq!((m.canonical.as_str(), m.price), ("Морион", Some(9900)));
        // 2 правки (пропущены буквы) — при выключенном SequenceMatcher-пороге 0.99.
        let m = book.resolve("Ключ Кмнный");
        assert_eq!((m.canonical.as_str(), m.price, m.source.as_str()), ("Ключ Каменный", Some(1500), "fuzzy"));
        // 3+ правок — не распознаём.
        let m = book.resolve("Ключ Кмнныйь");
        assert_eq!(m.source, "none");
        assert_eq!(m.price, None);

        // Порог настраиваемый: 1 правка ловится, 2 — нет; 0 — выключено.
        book.set_max_distance(1);
        assert_eq!(book.resolve("Ключ Кмнный").source, "none");
        assert_eq!(book.resolve("Ключ Каменый").canonical, "Ключ Каменный");
        assert_eq!(book.resolve("Мориан").canonical, "Морион");
        book.set_max_distance(0);
        assert_eq!(book.resolve("Мориан").source, "none");
        book.set_max_distance(2);
        assert_eq!(book.resolve("Ключ Кмнный").canonical, "Ключ Каменный");
        // Кэш: повторный запрос того же ключа даёт тот же результат.
        assert_eq!(book.resolve("Ключ Кмнный").canonical, "Ключ Каменный");
        let _ = fs::remove_dir_all(prices_path.parent().unwrap());
        let _ = aliases_path;
        // Короткие (<4) — как раньше, без Левенштейна; короткие кандидаты (3 буквы)
        // тоже не матчим нечётко, даже если вход ≥ 4 символов.
        let (mut short_book, sp, _ap) = text_price_book(json!({"Лен": 10, "Мёд": 5, "Морион": 9900}));
        assert_eq!(short_book.resolve("Лн").source, "short");
        assert_eq!(short_book.resolve("Лана").source, "none", "не матчим короткого кандидата «Лен»");
        assert_eq!(short_book.resolve("Мода").source, "none", "не матчим короткого кандидата «Мёд»");
        let _ = fs::remove_dir_all(sp.parent().unwrap());
    }

    #[test]
    fn price_book_suggest_ranks_substring_exact_and_levenshtein() {
        let (book, prices_path, _aliases) = text_price_book(json!({
            "Морион": 9900,
            "Клык орка": 202,
            "Зеркальный осколок": 500,
            "Зеркальный оскопок": 450,
            "Осколок хрустальной реки": 900,
            "Клык": 900,
            "Северный мох": 101,
            "Зеленый мох": 60
        }));
        let names = |v: Vec<(String, i64)>| v.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        // Точное совпадение первым, затем вхождения подстроки.
        let got = names(book.suggest("Морион", 3));
        assert_eq!(got[0], "Морион");
        let got = names(book.suggest("Осколок", 5));
        assert_eq!(got[0], "Зеркальный осколок", "вхождение «осколок» в начале имени");
        assert!(got.contains(&"Зеркальный оскопок".to_string()) || got.len() <= 2);
        // Опечатка в 1 букву: похожий предмет из БД выше остальных.
        let got = names(book.suggest("Зеркальный осколок", 5));
        assert_eq!(got[0], "Зеркальный осколок");
        let got = names(book.suggest("Зеркальный оскопок", 2));
        assert!(got.contains(&"Зеркальный оскопок".to_string()));
        assert!(got.contains(&"Зеркальный осколок".to_string()));
        // Подстрока из 2 символов не считается совпадением; пустой запрос — пусто.
        assert!(book.suggest("", 5).is_empty());
        assert!(book.suggest("   ", 5).is_empty());
        let got = names(book.suggest("мох", 5));
        assert_eq!(got.iter().filter(|n| n.contains("мох")).count(), 2);
        // Обратное вхождение: запрос содержит короткое имя из базы («Клык волка» → «Клык»).
        let got = names(book.suggest("Клык волка", 5));
        assert!(got.contains(&"Клык".to_string()), "обратное вхождение подстроки: {got:?}");
        assert!(got.contains(&"Клык орка".to_string()), "{got:?}");
        // Далёкий запрос — пусто; limit соблюдается.
        assert!(book.suggest("абракадабра", 5).is_empty());
        assert_eq!(book.suggest("о", 5).len(), 0);
        let _ = fs::remove_dir_all(prices_path.parent().unwrap());
    }

    #[test]
    fn price_book_suggest_uses_effective_card_price() {
        let dir = temp_dir("suggest_cards");
        let prices_path = dir.join("prices.json");
        let aliases_path = dir.join("aliases.json");
        let cards_path = dir.join("cards.db");
        fs::write(
            &prices_path,
            json!({"Карта: Лёд": 1000, "Карта: Огонь": 200000}).to_string(),
        )
        .unwrap();
        fs::write(&aliases_path, "{}").unwrap();
        {
            let conn = Connection::open(&cards_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE cards (name TEXT PRIMARY KEY, signs INTEGER NOT NULL DEFAULT 0);",
            )
            .unwrap();
            conn.execute("INSERT INTO cards(name, signs) VALUES('Карта: Лёд', 2)", []).unwrap();
            conn.execute("INSERT INTO cards(name, signs) VALUES('Карта: Огонь', 2)", []).unwrap();
        }
        let cards = CardBook::load(&cards_path);
        let book = PriceBook::new(prices_path, aliases_path, 0.82, None, Some(cards), 50_000);
        assert_eq!(book.price_of("Карта: Лёд"), Some(100_000));
        assert_eq!(
            book.suggest("Карта: Лёд", 1),
            vec![("Карта: Лёд".to_string(), 100_000)],
            "явная цена ниже расчётной — подсказка показывает расчётную"
        );
        assert_eq!(
            book.suggest("Карта: Огонь", 1),
            vec![("Карта: Огонь".to_string(), 200_000)],
            "явная цена выше расчётной — остаётся явная"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_real_root_database_copy() {
        let root_db = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("loottrack.db");
        if !root_db.is_file() {
            eprintln!("пропуск: нет {}", root_db.display());
            return;
        }
        {
            let conn = Connection::open(&root_db).unwrap();
            let version: Option<String> = conn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0))
                .optional()
                .unwrap();
            if version.as_deref() != Some("1") {
                eprintln!("пропуск: {} уже не v1 ({:?})", root_db.display(), version);
                return;
            }
        }
        let dir = temp_dir("real_copy");
        let copy_path = dir.join("loottrack.db");
        fs::copy(&root_db, &copy_path).unwrap();
        let (orig_sessions, orig_non_empty, orig_locations, orig_items_value, orig_events_items_value, orig_unknown_rows, orig_items);
        {
            let orig = Connection::open(&copy_path).unwrap();
            orig_sessions = orig.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_, i64>(0)).unwrap();
            orig_items = orig.query_row("SELECT count(*) FROM session_items", [], |r| r.get::<_, i64>(0)).unwrap();
            orig_locations = orig.query_row("SELECT count(*) FROM session_locations", [], |r| r.get::<_, i64>(0)).unwrap();
            orig_items_value = orig.query_row("SELECT COALESCE(SUM(items_value), 0) FROM sessions", [], |r| r.get::<_, i64>(0)).unwrap();
            let mut ev_items_value = 0i64;
            let mut unknown_rows = 0i64;
            let mut non_empty = 0i64;
            let mut stmt = orig.prepare("SELECT payload FROM sessions").unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, Option<String>>(0)).unwrap();
            for raw in rows.flatten() {
                let Some(payload) = raw.and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
                if payload.is_object() && !payload_is_empty(&payload) {
                    non_empty += 1;
                }
                let events = payload.get("event_log").and_then(Value::as_array).cloned().unwrap_or_default();
                if !events.is_empty() {
                    ev_items_value += as_int(payload.get("items_value"));
                }
                unknown_rows += payload.get("unknown").and_then(Value::as_object).map(|m| m.len() as i64).unwrap_or(0);
            }
            orig_events_items_value = ev_items_value;
            orig_unknown_rows = unknown_rows;
            orig_non_empty = non_empty;
        }
        let db = Database::open(&copy_path).expect("миграция реальной копии");
        let backups = backup_files(&dir);
        assert_eq!(backups.len(), 1, "автобэкап реальной копии");
        let sessions = db.analytics_sessions();
        assert!(sessions.len() < orig_sessions as usize, "пустые сессии отфильтрованы");
        assert_eq!(sessions.len(), orig_non_empty as usize, "непустых сессий столько же, сколько по правилу фильтра");
        let items_sum: i64 = sessions.iter().flat_map(|s| s.items.iter()).map(|i| i.value).sum();
        assert_eq!(items_sum, orig_events_items_value, "суммы предметов сохранены (items_value)");
        assert!(items_sum <= orig_items_value);
        let new_items: i64 = db.conn.query_row("SELECT count(*) FROM session_items", [], |r| r.get(0)).unwrap();
        assert!(new_items > 0);
        let new_locations: i64 = db.conn.query_row("SELECT count(*) FROM session_locations", [], |r| r.get(0)).unwrap();
        assert_eq!(new_locations, orig_locations, "строки локаций перенесены 1:1");
        let new_unknowns: i64 = db.conn.query_row("SELECT count(*) FROM session_unknowns", [], |r| r.get(0)).unwrap();
        assert_eq!(new_unknowns, orig_unknown_rows);
        let total_events: i64 = sessions.iter().map(|s| s.items.len() as i64).sum();
        assert!(total_events > 0);
        let hist = db.unknown_history(None);
        if new_unknowns > 0 {
            assert!(!hist.is_empty());
            assert!(hist.iter().all(|r| r.qty > 0 && !r.last_date.is_empty()));
        }
        eprintln!(
            "ROOT COPY: old_sessions={orig_sessions} old_items={orig_items} old_locations={orig_locations} old_items_value={orig_items_value} -> nonempty={} items={new_items} unknowns={new_unknowns} locations={new_locations} items_sum={items_sum} events_items_value={orig_events_items_value} unknown_history_rows={} backup={}",
            sessions.len(),
            hist.len(),
            backups[0].file_name().unwrap().to_string_lossy()
        );
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_json_creates_v2_facts_and_prices() {
        let dir = temp_dir("migrate_json_v2");
        let db_path = dir.join("loottrack.db");
        let prices_path = dir.join("prices.json");
        let aliases_path = dir.join("aliases.json");
        let sessions_dir = dir.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();
        fs::write(&prices_path, json!({"Морион": 100, "Клык орка": 202}).to_string()).unwrap();
        fs::write(&aliases_path, "{}").unwrap();
        let payload = json!({
            "saved_at": "2026-12-05T10:00:00", "elapsed_seconds": 120, "gold_picked": 50,
            "items_value": 100, "total": 150, "per_hour": 4500, "items_count": 1,
            "unique_items": 1, "unknown_items": 1, "unknown_count": 2, "location": "Пещеры",
            "items": {"Морион": 1}, "unknown": {"Шкура": 2}, "exp": 30, "kills": {"Кабан": 1},
            "location_stats": [{"location": "Пещеры", "seconds": 120, "gold": 50, "items_value": 100, "total": 150}],
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100, "location": "Пещеры", "time": "10:00:01"},
                {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:02"}
            ]
        });
        fs::write(sessions_dir.join("session_20261205_100000.json"), payload.to_string()).unwrap();
        let history = json!([{
            "file": "session_20261205_100000.json", "date": "2026-12-05 10:00",
            "duration_seconds": 120, "gold_picked": 50, "items_value": 100, "total": 150,
            "per_hour": 4500, "items_count": 1, "unknown_items": 1, "location": "Пещеры",
            "locations": ["Пещеры"]
        }]);
        fs::write(sessions_dir.join("history.json"), history.to_string()).unwrap();
        let shared = open_database(&db_path, Some(&prices_path), Some(&aliases_path), Some(&sessions_dir), None)
            .expect("open_database с миграцией JSON");
        let db = shared.lock().unwrap();
        assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        assert_eq!(db.meta_get("migrated_json").as_deref(), Some("1"));
        let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
        assert_eq!(map.get("Морион"), Some(&100));
        let records = db.analytics_sessions();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].items.len(), 1);
        assert_eq!(records[0].items[0].price, Some(100));
        assert_eq!(records[0].items[0].value, 100);
        assert_eq!(records[0].unknown_count, 2);
        assert_eq!(records[0].exp, 30);
        assert_eq!(records[0].kills_total, 1);
        assert_eq!(db.unknown_history(None).len(), 1);
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn migrate_desktop_db_copy_manual() {
        let src = match std::env::var("LOOTTRACK_REAL_DB") {
            Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => {
                eprintln!("LOOTTRACK_REAL_DB не задан — пропуск");
                return;
            }
        };
        assert!(src.is_file(), "нет файла {}", src.display());
        let dir = temp_dir("desktop_copy");
        let copy = dir.join("loottrack.db");
        fs::copy(&src, &copy).unwrap();
        for suffix in ["-wal", "-shm"] {
            let extra = PathBuf::from(format!("{}{}", src.display(), suffix));
            if extra.is_file() {
                let _ = fs::copy(&extra, dir.join(format!("loottrack.db{}", suffix)));
            }
        }
        let src_mtime = fs::metadata(&src).ok().and_then(|m| m.modified().ok());
        let prices_src = src.parent().unwrap().join("prices.json");
        let prices_copy = dir.join("prices.json");
        if prices_src.is_file() {
            fs::copy(&prices_src, &prices_copy).unwrap();
        }
        let (old_version, old_sessions, old_empty, old_items, old_locations, old_prices);
        {
            let conn = Connection::open(&copy).unwrap();
            old_version = conn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get::<_, String>(0))
                .unwrap_or_default();
            old_sessions = conn.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_, i64>(0)).unwrap();
            old_items = conn.query_row("SELECT count(*) FROM session_items", [], |r| r.get::<_, i64>(0)).unwrap();
            old_locations = conn.query_row("SELECT count(*) FROM session_locations", [], |r| r.get::<_, i64>(0)).unwrap();
            old_prices = conn.query_row("SELECT count(*) FROM prices", [], |r| r.get::<_, i64>(0)).unwrap();
            let mut stmt = conn.prepare("SELECT payload FROM sessions").unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, Option<String>>(0)).unwrap();
            let mut empty = 0i64;
            for raw in rows.flatten() {
                let payload = raw.and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(json!({}));
                if !payload.is_object() || payload_is_empty(&payload) {
                    empty += 1;
                }
            }
            old_empty = empty;
        }
        let mut db = Database::open(&copy).expect("миграция копии Desktop-БД");
        let backups = backup_files(&dir);
        assert_eq!(backups.len(), 1);
        let backup = &backups[0];
        let (b_ver, b_sessions): (String, i64) = {
            let bconn = Connection::open(backup).unwrap();
            (
                bconn.query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0)).unwrap(),
                bconn.query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap(),
            )
        };
        let price_import = if prices_copy.is_file() {
            Some(db.import_prices_json(&prices_copy, src_mtime).unwrap())
        } else {
            None
        };
        let records = db.analytics_sessions();
        let items: i64 = db.conn.query_row("SELECT count(*) FROM session_items", [], |r| r.get(0)).unwrap();
        let unknowns: i64 = db.conn.query_row("SELECT count(*) FROM session_unknowns", [], |r| r.get(0)).unwrap();
        let kills: i64 = db.conn.query_row("SELECT count(*) FROM session_kills", [], |r| r.get(0)).unwrap();
        let locations: i64 = db.conn.query_row("SELECT count(*) FROM session_locations", [], |r| r.get(0)).unwrap();
        let prices: i64 = db.conn.query_row("SELECT count(*) FROM prices", [], |r| r.get(0)).unwrap();
        let items_sum: i64 = records.iter().flat_map(|s| s.items.iter()).map(|i| i.value).sum();
        let hist = db.unknown_history(None);
        println!(
            "DESKTOP COPY: old_version={old_version} old_sessions={old_sessions} old_empty={old_empty} old_items={old_items} old_locations={old_locations} old_prices={old_prices}"
        );
        println!(
            "MIGRATED: version={} backup={} backup_version={b_ver} backup_sessions={b_sessions} sessions_nonempty={} items={items} unknowns={unknowns} kills={kills} locations={locations} prices={prices} items_sum={items_sum} mode={}",
            db.meta_get("schema_version").unwrap_or_default(),
            backup.file_name().unwrap().to_string_lossy(),
            records.len(),
            db.meta_get("migrated_json").unwrap_or_default(),
        );
        println!("PRICES IMPORT: {:?}", price_import);
        println!(
            "UNKNOWN HISTORY: rows={} top={:?}",
            hist.len(),
            hist.iter().take(3).map(|r| (r.name.clone(), r.qty, r.last_date.clone(), r.sessions)).collect::<Vec<_>>()
        );
        assert_eq!(old_version, "1");
        assert_eq!(b_ver, "1");
        assert_eq!(b_sessions, old_sessions);
        assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        assert_eq!(records.len() as i64, old_sessions - old_empty);
        assert_eq!(locations, old_locations, "локации перенесены 1:1");
        assert_eq!(prices, old_prices, "количество цен не изменилось");
        if let Some((added, updated, skipped)) = price_import {
            assert_eq!((added, updated), (0, 0), "устаревший prices.json не меняет свежую БД");
            println!("PRICES IMPORT: skipped_stale={skipped}");
        }
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stored_zip_has_valid_signatures() {
        let path = temp_db("zip").with_extension("zip");
        let entries = vec![
            ("a.txt".to_string(), b"hello".to_vec()),
            ("dir/b.bin".to_string(), vec![1u8, 2, 3, 4]),
        ];
        write_zip_stored(&path, &entries).unwrap();
        let data = fs::read(&path).unwrap();
        assert_eq!(&data[..4], b"PK\x03\x04");
        assert!(data.windows(4).any(|w| w == b"PK\x01\x02"));
        assert!(data.windows(4).any(|w| w == b"PK\x05\x06"));
        assert!(data.windows(5).any(|w| w == b"hello"));
        let _ = fs::remove_file(&path);
    }

    fn monster_names() -> Vec<String> {
        [
            "Гог",
            "Жук",
            "Жук Носорог",
            "Огр",
            "Орк",
            "Уж",
            "Кабан",
            "Кабан (спутник)",
            "Луговая Жужа",
            "Мерцающая Жужа",
            "Зомби Воин",
            "Зомби воин",
            "Огненный Гролинг",
            "Огненный гролинг",
            "Чёрный Скарабей",
            "Чёрный скарабей",
            "Ядовитый Таракан (спутник)",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    }

    fn make_monsters_db(path: &Path, names: &[String]) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE monsters (name TEXT PRIMARY KEY);
             CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);",
        )
        .unwrap();
        for name in names {
            conn.execute("INSERT INTO monsters(name) VALUES (?1)", params![name]).unwrap();
        }
        conn.execute(
            "INSERT INTO meta(key, value) VALUES ('monsters_total', ?1)",
            params![names.len().to_string()],
        )
        .unwrap();
    }

    #[test]
    fn monster_book_resolves_exact_fuzzy_and_collisions() {
        let path = temp_db("monsters").with_extension("sqlite");
        let names = monster_names();
        make_monsters_db(&path, &names);
        let mut book = MonsterBook::load(path.clone(), 0.82);
        assert_eq!(book.len(), names.len());
        assert_eq!(book.resolve("Кабан"), "Кабан");
        assert_eq!(book.resolve("кабан"), "Кабан");
        assert_eq!(book.resolve("Луговая Жужа."), "Луговая Жужа");
        assert_eq!(book.resolve("Луковая Жужа"), "Луговая Жужа");
        assert_eq!(book.resolve("Жук Насорог"), "Жук Носорог");
        assert_eq!(book.resolve("Жук-Носорог"), "Жук Носорог");
        assert_eq!(book.resolve("Кабан ООО"), "Кабан");
        assert_eq!(book.resolve("Кабан ааа"), "Кабан");
        assert_eq!(book.resolve("Ядовитый Таракан спутник"), "Ядовитый Таракан (спутник)");
        assert_eq!(book.resolve("Зомби воин"), "Зомби Воин");
        assert_eq!(book.resolve("Огненный гролинг"), "Огненный Гролинг");
        assert_eq!(book.resolve("Чёрный скарабей"), "Чёрный Скарабей");
        assert_eq!(book.resolve("Черный Скарабей"), "Чёрный Скарабей");
        assert_eq!(book.resolve("Уж"), "Уж");
        assert_eq!(book.resolve("Ужь"), "Ужь");
        assert_eq!(book.resolve("Жук"), "Жук");
        assert_eq!(book.resolve("Жуи"), "Жуи");
        assert_eq!(book.resolve("Неизвестный моб"), "Неизвестный моб");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn monster_book_threshold_change_clears_cache() {
        let mut book = MonsterBook::from_names(&monster_names(), 0.95);
        assert_eq!(book.resolve("Луковая Жужа"), "Луковая Жужа");
        book.set_threshold(0.82);
        assert_eq!(book.resolve("Луковая Жужа"), "Луговая Жужа");
        book.set_threshold(0.95);
        assert_eq!(book.resolve("Луковая Жужа"), "Луковая Жужа");
        assert_eq!(book.resolve("кабан"), "Кабан", "точные совпадения не зависят от порога");
    }

    #[test]
    fn monster_book_missing_or_broken_db_falls_back_to_raw() {
        let missing = temp_db("missing_monsters");
        let mut book = MonsterBook::load(missing.clone(), 0.82);
        assert!(book.is_empty());
        assert_eq!(book.resolve("Луковая Жужа"), "Луковая Жужа");
        let broken = temp_db("broken_monsters");
        fs::write(&broken, b"not a sqlite database").unwrap();
        let mut book = MonsterBook::load(broken.clone(), 0.82);
        assert!(book.is_empty());
        assert_eq!(book.resolve("Кабан"), "Кабан");
        let _ = fs::remove_file(&missing);
        let _ = fs::remove_file(&broken);
    }

    #[test]
    fn monster_book_loads_project_db_with_778_names() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("monsters.db");
        let mut book = MonsterBook::load(path, 0.82);
        assert_eq!(book.len(), 778);
        assert_eq!(book.resolve("Луковая Жужа"), "Луговая Жужа");
        assert_eq!(book.resolve("Зомби воин"), "Зомби Воин");
        assert_eq!(book.resolve("Чёрный скарабей"), "Чёрный Скарабей");
        assert_eq!(book.resolve("Жук Носорог"), "Жук Носорог");
    }

    #[test]
    fn default_excluded_locations_cover_peaceful_categories() {
        let names: Vec<String> = DEFAULT_EXCLUDED_LOCATIONS.iter().map(|s| s.to_lowercase()).collect();
        let exact: std::collections::BTreeSet<&str> = DEFAULT_EXCLUDED_LOCATIONS.iter().copied().collect();
        assert_eq!(DEFAULT_EXCLUDED_LOCATIONS.len(), 106);
        assert_eq!(exact.len(), 106, "дубликаты в списке мирных локаций");
        // Регистронезависимых ключей 105: в справочнике есть пара названий,
        // различающихся только регистром («Центральная Алхимическая Лаборатория»).
        let unique_keys: std::collections::BTreeSet<String> =
            DEFAULT_EXCLUDED_LOCATIONS.iter().map(|s| excluded_key(s)).collect();
        assert_eq!(unique_keys.len(), 105);
        for required in [
            "Аранта", "Столица Варлон", "Поле боя", "Арена", "Таинственный остров",
            "Вершина Исфьелля", "Арена замка Алнор", "Академия Магии", "Башня Ксеноса",
            "Кваник (квест)", "Безумный пикник",
        ] {
            assert!(names.contains(&required.to_lowercase()), "нет мирной локации {required}");
        }
        for farm in ["Адамант", "Пещеры Загров", "Туманган", "Мёртвый город", "Заброшенные шахты. -3-й этаж"] {
            assert!(!names.contains(&farm.to_lowercase()), "локация фарма не должна быть мирной: {farm}");
        }
        // Все имена списка есть в справочнике locations.db.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("locations.db");
        let conn = Connection::open(path).unwrap();
        let mut stmt = conn.prepare("SELECT name FROM locations").unwrap();
        let known: std::collections::BTreeSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .flatten()
            .map(|s| s.to_lowercase())
            .collect();
        for name in DEFAULT_EXCLUDED_LOCATIONS {
            assert!(known.contains(&name.to_lowercase()), "нет в locations.db: {name}");
        }
    }

    #[test]
    fn excluded_key_matches_capital_prefix_and_ocr_variants() {
        assert_eq!(excluded_key("Столица Варлон"), excluded_key("Варлон"));
        assert_eq!(excluded_key("Столица Варлон"), "варлон");
        assert_eq!(excluded_key("Мёртвый город"), excluded_key("Мертвый город"));
        assert_eq!(excluded_key("Поле боя"), "поле боя");
        assert_eq!(excluded_key("  Арена  "), "арена");
        assert_ne!(excluded_key("Адамант"), excluded_key("Варлон"));
    }

    fn temp_settings_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_settings_{}_{}_{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_excluded_effective_list_is_expanded_until_customized() {
        // Файла настроек нет: данные хранят старый дефолт (parity), а действующий
        // список мирных локаций — расширенный (106).
        let dir = temp_settings_dir("default");
        let path = dir.join("settings.json");
        let default = Settings::load(path.clone());
        assert_eq!(
            default.get("engine.excluded_locations").unwrap(),
            json!(["Столица Варлон", "Аранта", "Башня Ксеноса"])
        );
        assert!(!default.get_bool("engine.excluded_customized", false));
        let effective = default.excluded_locations();
        assert_eq!(effective.len(), 105, "уникальных нормализованных ключей");
        assert!(effective.contains("варлон"));
        assert!(effective.contains("поле боя"));
        assert!(effective.contains("арена замка алнор"));
        assert!(effective.contains("башня ксеноса"));
        assert!(!effective.contains("адамант"));
        // Файл settings.json при загрузке не содержит расширенного списка:
        // в данных остаётся старый дефолт (для совместимости с parity).
        let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            saved["engine"]["excluded_locations"].as_array().unwrap().len(),
            3
        );

        // Старый settings.json с явным списком из 3 локаций (как у пользователя)
        // без флага customized тоже даёт расширенный действующий список.
        fs::write(
            &path,
            json!({"engine": {"excluded_locations": ["Столица Варлон", "Аранта", "Башня Ксеноса"]}}).to_string(),
        )
        .unwrap();
        let legacy = Settings::load(path.clone());
        assert_eq!(legacy.excluded_locations().len(), 105);

        // Пользователь сохранил свой список (флаг customized): действует ровно он.
        fs::write(
            &path,
            json!({"engine": {"excluded_locations": ["Варлон"], "excluded_customized": true}}).to_string(),
        )
        .unwrap();
        let custom = Settings::load(path.clone());
        assert_eq!(custom.excluded_locations(), ["варлон".to_string()].into_iter().collect());

        // Даже список, совпавший со старым дефолтом, при customized=true не раскрывается.
        fs::write(
            &path,
            json!({"engine": {"excluded_locations": ["Столица Варлон", "Аранта", "Башня Ксеноса"], "excluded_customized": true}}).to_string(),
        )
        .unwrap();
        let explicit = Settings::load(path);
        let explicit_keys = explicit.excluded_locations();
        assert_eq!(explicit_keys.len(), 3);
        assert!(explicit_keys.contains("варлон"));
        assert!(!explicit_keys.contains("поле боя"));
        let _ = fs::remove_dir_all(&dir);
    }

    const V2_TEST_SCHEMA: &str = "
CREATE TABLE prices (name TEXT PRIMARY KEY, price INTEGER NOT NULL);
CREATE TABLE aliases (raw TEXT PRIMARY KEY, target TEXT NOT NULL);
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT, file TEXT UNIQUE NOT NULL, date TEXT,
    duration INTEGER NOT NULL DEFAULT 0, gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL DEFAULT 0,
    per_hour INTEGER NOT NULL DEFAULT 0, items_count INTEGER NOT NULL DEFAULT 0,
    unknown_items INTEGER NOT NULL DEFAULT 0, location TEXT, saved_at TEXT, payload TEXT,
    exp INTEGER NOT NULL DEFAULT 0, exp_per_hour INTEGER NOT NULL DEFAULT 0,
    kills_total INTEGER NOT NULL DEFAULT 0, unknown_count INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE session_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL, qty INTEGER NOT NULL DEFAULT 0, price INTEGER,
    value INTEGER NOT NULL DEFAULT 0, location TEXT, time TEXT
);
CREATE TABLE session_unknowns (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL, qty INTEGER NOT NULL DEFAULT 0, location TEXT
);
CREATE TABLE session_kills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    monster TEXT NOT NULL, qty INTEGER NOT NULL DEFAULT 0, location TEXT
);
CREATE TABLE session_locations (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    location TEXT NOT NULL, seconds INTEGER NOT NULL DEFAULT 0, gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL DEFAULT 0,
    exp INTEGER NOT NULL DEFAULT 0, kills_total INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (session_id, location)
);
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO meta(key, value) VALUES('schema_version', '2');
";

    #[test]
    fn slot_key_helpers_roundtrip() {
        assert_eq!(slot_key("Меч", 0), "Меч");
        assert_eq!(slot_key("Меч", 1), "Меч (1 слот)");
        assert_eq!(slot_key("Меч", 2), "Меч (2 слота)");
        assert_eq!(slot_key("Меч", 3), "Меч (3 слота)");
        assert_eq!(slot_key("Меч", 9), "Меч (3 слота)");
        assert_eq!(parse_slot_key("Меч"), ("Меч".to_string(), 0));
        for n in 1..=3 {
            assert_eq!(parse_slot_key(&slot_key("Видящий истину", n)), ("Видящий истину".to_string(), n));
        }
        // Название со скобками, но без суффикса слотов не трогаем.
        assert_eq!(parse_slot_key("Ключ (Каменный)"), ("Ключ (Каменный)".to_string(), 0));
    }

    #[test]
    fn v2_migration_adds_slots_to_prices_with_backup() {
        let dir = temp_dir("v2_to_v3");
        let path = dir.join("loottrack.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(V2_TEST_SCHEMA).unwrap();
            conn.execute("INSERT INTO prices(name, price) VALUES('Морион', 100)", []).unwrap();
            conn.execute("INSERT INTO prices(name, price) VALUES('Клык орка', 50)", []).unwrap();
            conn.execute("INSERT INTO aliases(raw, target) VALUES('марион', 'Морион')", []).unwrap();
        }
        let mut db = Database::open(&path).expect("миграция v2→v3");
        let all: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().contains(".bak"))
                    .unwrap_or(false)
            })
            .collect();
        let v2_backups: Vec<&PathBuf> = all
            .iter()
            .filter(|p| p.file_name().map(|n| n.to_string_lossy().contains(".v2-backup-")).unwrap_or(false))
            .collect();
        assert_eq!(v2_backups.len(), 1, "бэкап v2 перед миграцией: {all:?}");
        {
            let bconn = Connection::open(v2_backups[0]).unwrap();
            let ver: String = bconn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ver, "2", "бэкап — исходная v2");
            let prices: i64 = bconn.query_row("SELECT count(*) FROM prices", [], |r| r.get(0)).unwrap();
            assert_eq!(prices, 2);
        }
        assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        assert!(db.meta_get("v2_backup").is_some());
        let cols = table_columns(&db.conn, "prices").unwrap();
        assert_eq!(cols, vec!["name", "slots", "price"]);
        let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
        assert_eq!(map.get("Морион"), Some(&100));
        assert_eq!(map.get("Клык орка"), Some(&50));
        assert_eq!(db.load_aliases(), vec![("марион".to_string(), "Морион".to_string())]);
        // Слотовая цена сохраняется рядом с базовой и не затирает её.
        db.set_price("Морион (2 слота)", 250).unwrap();
        let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
        assert_eq!(map.get("Морион"), Some(&100));
        assert_eq!(map.get("Морион (2 слота)"), Some(&250));
        db.delete_price("Морион (2 слота)").unwrap();
        let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
        assert_eq!(map.get("Морион"), Some(&100));
        assert!(!map.contains_key("Морион (2 слота)"));
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Ручная проверка миграции v2→v3 на копии реальной базы пользователя:
    /// `LOOTTRACK_REAL_DB=<путь к loottrack.db> cargo test --lib migrates_real_v2_db_copy -- --nocapture`.
    #[test]
    fn migrates_real_v2_db_copy() {
        let src = match std::env::var("LOOTTRACK_REAL_DB") {
            Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => {
                eprintln!("LOOTTRACK_REAL_DB не задан — пропуск");
                return;
            }
        };
        if !src.is_file() {
            eprintln!("нет файла {} — пропуск", src.display());
            return;
        }
        let dir = temp_dir("real_v2_copy");
        let copy = dir.join("loottrack.db");
        fs::copy(&src, &copy).unwrap();
        for suffix in ["-wal", "-shm"] {
            let extra = PathBuf::from(format!("{}{}", src.display(), suffix));
            if extra.is_file() {
                let _ = fs::copy(&extra, dir.join(format!("loottrack.db{}", suffix)));
            }
        }
        let (old_ver, old_prices, old_aliases, old_sessions, old_items, old_unknowns);
        {
            let conn = Connection::open(&copy).unwrap();
            old_ver = conn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get::<_, String>(0))
                .unwrap_or_default();
            old_prices = conn.query_row("SELECT count(*) FROM prices", [], |r| r.get::<_, i64>(0)).unwrap();
            old_aliases = conn.query_row("SELECT count(*) FROM aliases", [], |r| r.get::<_, i64>(0)).unwrap();
            old_sessions = conn.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_, i64>(0)).unwrap();
            old_items = conn.query_row("SELECT count(*) FROM session_items", [], |r| r.get::<_, i64>(0)).unwrap();
            old_unknowns = conn.query_row("SELECT count(*) FROM session_unknowns", [], |r| r.get::<_, i64>(0)).unwrap();
        }
        let mut db = Database::open(&copy).expect("миграция копии реальной БД");
        let backups: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().map(|n| n.to_string_lossy().contains(".v2-backup-")).unwrap_or(false))
            .collect();
        assert_eq!(backups.len(), 1, "бэкап v2: {backups:?}");
        let (b_ver, b_prices, b_sessions): (String, i64, i64) = {
            let b = Connection::open(&backups[0]).unwrap();
            (
                b.query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0)).unwrap(),
                b.query_row("SELECT count(*) FROM prices", [], |r| r.get(0)).unwrap(),
                b.query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap(),
            )
        };
        let new_prices = db.conn.query_row("SELECT count(*) FROM prices", [], |r| r.get::<_, i64>(0)).unwrap();
        let new_aliases = db.conn.query_row("SELECT count(*) FROM aliases", [], |r| r.get::<_, i64>(0)).unwrap();
        let new_sessions = db.conn.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_, i64>(0)).unwrap();
        let new_items = db.conn.query_row("SELECT count(*) FROM session_items", [], |r| r.get::<_, i64>(0)).unwrap();
        let new_unknowns = db.conn.query_row("SELECT count(*) FROM session_unknowns", [], |r| r.get::<_, i64>(0)).unwrap();
        let slot_rows: i64 = db.conn.query_row("SELECT count(*) FROM prices WHERE slots != 0", [], |r| r.get(0)).unwrap();
        eprintln!(
            "REAL V2 COPY: old_ver={old_ver} prices {old_prices}->{new_prices} aliases {old_aliases}->{new_aliases} sessions {old_sessions}->{new_sessions} items {old_items}->{new_items} unknowns {old_unknowns}->{new_unknowns} slot_rows={slot_rows} backup_ver={b_ver} backup_prices={b_prices} backup_sessions={b_sessions}"
        );
        if old_ver == "2" {
            assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
            assert_eq!(b_ver, "2");
            assert_eq!(b_prices, old_prices);
            assert_eq!(b_sessions, old_sessions);
        } else {
            assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        }
        assert_eq!(new_prices, old_prices, "все цены сохранены (slots=0)");
        assert_eq!(new_aliases, old_aliases);
        assert_eq!(new_sessions, old_sessions);
        assert_eq!(new_items, old_items);
        assert_eq!(new_unknowns, old_unknowns);
        assert_eq!(slot_rows, 0);
        // Слотовая цена добавляется рядом и не затирает базовую.
        let first_price: Option<(String, i64)> = db.load_prices().into_iter().next();
        if let Some((name, price)) = first_price {
            db.set_price(&slot_key(&name, 2), price + 1).unwrap();
            let map: HashMap<String, i64> = db.load_prices().into_iter().collect();
            assert_eq!(map.get(&name), Some(&price));
            assert_eq!(map.get(&slot_key(&name, 2)), Some(&(price + 1)));
        }
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_prices_aliases_copies_slot_rows_from_base() {
        let dir = temp_dir("copy_prices");
        let src_path = dir.join("loottrack.db");
        let dst_path = dir.join("profile").join("loottrack.db");
        fs::create_dir_all(dst_path.parent().unwrap()).unwrap();
        {
            let mut src = Database::open(&src_path).unwrap();
            src.set_price("Видящий истину", 1000).unwrap();
            src.set_price("Видящий истину (2 слота)", 2500).unwrap();
            src.set_alias("видищий истину", "Видящий истину").unwrap();
        }
        let mut dst = Database::open(&dst_path).unwrap();
        let (prices, aliases) = dst.copy_prices_aliases_from(&src_path).unwrap();
        assert_eq!((prices, aliases), (2, 1));
        let map: HashMap<String, i64> = dst.load_prices().into_iter().collect();
        assert_eq!(map.get("Видящий истину"), Some(&1000));
        assert_eq!(map.get("Видящий истину (2 слота)"), Some(&2500));
        assert_eq!(dst.load_aliases(), vec![("видищий истину".to_string(), "Видящий истину".to_string())]);
        // Нет исходной БД — пустая копия без ошибки.
        let (p, a) = dst.copy_prices_aliases_from(&dir.join("nope.db")).unwrap();
        assert_eq!((p, a), (0, 0));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn price_book_slots_prices_fallback_search_add_delete_suggest() {
        let dir = temp_dir("book_slots");
        let db_path = dir.join("loottrack.db");
        let db = Arc::new(Mutex::new(Database::open(&db_path).unwrap()));
        {
            let mut g = db.lock().unwrap();
            g.set_price("Видящий истину", 1000).unwrap();
            g.set_price("Видящий истину (2 слота)", 2500).unwrap();
            g.set_price("Силовая пластина", 300).unwrap();
            g.set_alias("видищий истину", "Видящий истину").unwrap();
        }
        let mut book = PriceBook::new(
            dir.join("prices.json"),
            dir.join("aliases.json"),
            0.82,
            Some(db.clone()),
            None,
            50000,
        );
        // Без слотов — как раньше.
        let m = book.resolve_slots("Видящий истину", 0);
        assert_eq!((m.canonical.as_str(), m.price), ("Видящий истину", Some(1000)));
        // Точная цена слота.
        let m = book.resolve_slots("Видящий истину", 2);
        assert_eq!((m.canonical.as_str(), m.price), ("Видящий истину (2 слота)", Some(2500)));
        // Нет цены для 1 слота — fallback на цену без слотов, имя — отдельный вариант.
        let m = book.resolve_slots("Видящий истину", 1);
        assert_eq!((m.canonical.as_str(), m.price), ("Видящий истину (1 слот)", Some(1000)));
        // Синоним + слоты: канон — базовое имя, цена слота/fallback.
        let m = book.resolve_slots("видищий истину", 3);
        assert_eq!((m.canonical.as_str(), m.price), ("Видящий истину (3 слота)", Some(1000)));
        // Неизвестное имя со слотами — не найдено, но имя варианта с суффиксом.
        let m = book.resolve_slots("Неведомый меч", 2);
        assert_eq!(m.canonical, "Неведомый меч (2 слота)");
        assert!(m.price.is_none());
        // price_of понимает слотовые имена и fallback.
        assert_eq!(book.price_of("Видящий истину"), Some(1000));
        assert_eq!(book.price_of("Видящий истину (2 слота)"), Some(2500));
        assert_eq!(book.price_of("Видящий истину (3 слота)"), Some(1000));
        assert_eq!(book.price_of("Силовая пластина (1 слот)"), Some(300));
        // Поиск показывает отдельные слотовые строки.
        let found: Vec<(String, i64)> = book.search("видящий", 10);
        assert_eq!(
            found,
            vec![
                ("Видящий истину (2 слота)".to_string(), 2500),
                ("Видящий истину".to_string(), 1000),
            ]
        );
        // Подсказки — базовые имена, цена с учётом слотов.
        assert_eq!(book.suggest_slots("Видящий", 2, 5), vec![("Видящий истину".to_string(), 2500)]);
        assert_eq!(book.suggest_slots("Видящий", 1, 5), vec![("Видящий истину".to_string(), 1000)]);
        // Добавление и удаление слотовой цены.
        let added = book.add("Видящий истину (3 слота)", 4000);
        assert_eq!((added.canonical.as_str(), added.price), ("Видящий истину (3 слота)", Some(4000)));
        assert_eq!(book.price_of("Видящий истину (3 слота)"), Some(4000));
        assert_eq!(book.resolve_slots("Видящий истину", 3).price, Some(4000));
        assert!(book.delete("Видящий истину (3 слота)"));
        assert_eq!(book.price_of("Видящий истину (3 слота)"), Some(1000));
        assert!(book.delete("Видящий истину"));
        assert_eq!(book.price_of("Видящий истину"), None);
        // Цена слота осталась доступной даже без цены без слотов.
        assert_eq!(book.price_of("Видящий истину (2 слота)"), Some(2500));
        let m = book.resolve_slots("Видящий истину", 2);
        assert_eq!(m.price, Some(2500));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_unknown_history_cleans_payload_items_count_and_legacy_rows() {
        let dir = temp_dir("clear_unknown_history_db");
        let db_path = dir.join("loottrack.db");
        let mut db = Database::open(&db_path).unwrap();
        // 1) Сессия только с неизвестными (после очистки должна стать пустой).
        db.save_session(
            "session_20261201_100000.json",
            &json!({
                "saved_at": "2026-12-01T10:00:00", "elapsed_seconds": 60,
                "gold_picked": 0, "items_value": 0, "total": 0, "per_hour": 0,
                "items_count": 2, "unknown_items": 1, "unknown_count": 2,
                "location": "Пещеры", "items": {}, "unknown": {"Шкура": 2},
                "event_log": [
                    {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:01"}
                ]
            }),
        )
        .unwrap();
        // 2) Сессия с известным предметом и неизвестным.
        db.save_session(
            "session_20261202_100000.json",
            &json!({
                "saved_at": "2026-12-02T10:00:00", "elapsed_seconds": 60,
                "gold_picked": 50, "items_value": 100, "total": 150, "per_hour": 9000,
                "items_count": 3, "unknown_items": 1, "unknown_count": 2,
                "location": "Пещеры", "items": {"Морион": 1}, "unknown": {"Шкура": 2},
                "event_log": [
                    {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100, "location": "Пещеры", "time": "10:00:01"},
                    {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:02"}
                ]
            }),
        )
        .unwrap();
        // 3) Legacy-строка с битым payload и ненулевыми колонками неизвестных.
        db.conn
            .execute(
                "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, items_count, \
                 unknown_items, unknown_count, location, payload) \
                 VALUES('session_legacy.json', '2026-11-01 10:00', 10, 0, 0, 0, 0, 4, 1, 2, 'Пещеры', 'not-json')",
                [],
            )
            .unwrap();
        let hist_before = db.unknown_history(None);
        assert_eq!(hist_before.len(), 1, "одно имя «Шкура» из двух сессий");
        assert_eq!(hist_before[0].qty, 4);
        assert_eq!(hist_before[0].sessions, 2);
        let removed = db.clear_unknown_history().unwrap();
        assert_eq!(removed, 2, "2 строки session_unknowns");
        assert!(db.unknown_history(None).is_empty());
        // Сессия только с неизвестными стала пустой: не видна в истории/аналитике
        // (legacy-строка с битым payload остаётся как есть, но без неизвестных).
        let hist = db.history(10);
        let files: Vec<String> = hist
            .iter()
            .filter_map(|e| e.get("file").and_then(Value::as_str).map(str::to_string))
            .collect();
        assert_eq!(files.len(), 2, "история: {files:?}");
        assert!(files.contains(&"session_20261202_100000.json".to_string()));
        assert!(files.contains(&"session_legacy.json".to_string()));
        assert!(!files.contains(&"session_20261201_100000.json".to_string()));
        assert!(db.analytics_sessions().iter().all(|s| s.file != "session_20261201_100000.json"));
        // Сессия с известным предметом: items_count = 1 (только известные).
        let p2 = db.load_session("session_20261202_100000.json").expect("сессия 2");
        assert_eq!(p2["unknown"], json!({}));
        assert_eq!(p2["unknown_items"], json!(0));
        assert_eq!(p2["unknown_count"], json!(0));
        assert_eq!(p2["items_count"], json!(1));
        let events = p2["event_log"].as_array().cloned().unwrap_or_default();
        assert_eq!(events.len(), 1, "осталось только событие item: {events:?}");
        assert_eq!(events[0]["type"], json!("item"));
        // Legacy-строка: колонки обнулены, items_count уменьшен на unknown_count.
        let (ic, ui, uc): (i64, i64, i64) = db
            .conn
            .query_row(
                "SELECT items_count, unknown_items, unknown_count FROM sessions WHERE file = 'session_legacy.json'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((ic, ui, uc), (2, 0, 0));
        // Повторная очистка безопасна.
        assert_eq!(db.clear_unknown_history().unwrap(), 0);
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v3_migration_adds_character_column_with_backup_and_character_is_stored() {
        let dir = temp_dir("v3_to_v4");
        let path = dir.join("loottrack.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            conn.execute_batch(V2_TEST_SCHEMA).unwrap();
            conn.execute("INSERT INTO prices(name, price) VALUES('Морион', 100)", []).unwrap();
            migrate_v2_to_v3(&mut conn, &dir.join("dummy.bak")).unwrap();
            let payload = json!({
                "saved_at": "2026-12-01T10:00:00", "elapsed_seconds": 60, "gold_picked": 100,
                "items_value": 0, "total": 100, "per_hour": 6000, "items_count": 0,
                "unknown_items": 0, "location": "Пещеры", "items": {}, "unknown": {},
                "event_log": []
            });
            conn.execute(
                "INSERT INTO sessions(file, date, duration, gold, items_value, total, per_hour, \
                 items_count, unknown_items, location, saved_at, payload, exp, exp_per_hour, \
                 kills_total, unknown_count) VALUES('session_old.json', '2026-12-01 10:00', 60, \
                 100, 0, 100, 6000, 0, 0, 'Пещеры', '2026-12-01T10:00:00', ?1, 0, 0, 0, 0)",
                params![payload.to_string()],
            )
            .unwrap();
            let ver: String = conn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ver, "3");
        }
        let mut db = Database::open(&path).expect("миграция v3→v4");
        let v3_backups: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().contains(".v3-backup-"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(v3_backups.len(), 1, "бэкап v3 перед миграцией");
        {
            let bconn = Connection::open(&v3_backups[0]).unwrap();
            let ver: String = bconn
                .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ver, "3", "бэкап — исходная v3");
        }
        assert_eq!(db.meta_get("schema_version").as_deref(), Some("4"));
        assert!(db.meta_get("v3_backup").is_some());
        assert!(table_columns(&db.conn, "sessions").unwrap().iter().any(|c| c == "character"));
        let old = db.analytics_sessions();
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].gold, 100);
        assert_eq!(old[0].character, "Неизвестно");
        assert!(db.known_characters().is_empty());

        // Сохранение сессии с ником: колонка, история и список персонажей.
        let payload = json!({
            "saved_at": "2026-12-02T10:00:00", "elapsed_seconds": 60, "gold_picked": 200,
            "items_value": 0, "total": 200, "per_hour": 12000, "items_count": 0,
            "unknown_items": 0, "location": "Шахты", "character": "Кирилл",
            "items": {}, "unknown": {}, "event_log": []
        });
        db.save_session_facts("session_nick.json", &payload, &SessionFacts::default()).unwrap();
        let recs = db.analytics_sessions();
        let nick = recs.iter().find(|r| r.file == "session_nick.json").expect("сессия с ником");
        assert_eq!(nick.character, "Кирилл");
        assert_eq!(db.known_characters().into_iter().collect::<Vec<_>>(), vec!["Кирилл".to_string()]);
        let hist = db.history(10);
        let entry = hist.iter().find(|e| e["file"] == "session_nick.json").expect("история");
        assert_eq!(entry["character"], json!("Кирилл"));
        // «Неизвестно» не хранится как ник и не попадает в known_characters.
        let mut payload2 = payload.clone();
        payload2["character"] = json!("Неизвестно");
        db.save_session_facts("session_nick.json", &payload2, &SessionFacts::default()).unwrap();
        let recs = db.analytics_sessions();
        let nick = recs.iter().find(|r| r.file == "session_nick.json").unwrap();
        assert_eq!(nick.character, "Неизвестно");
        assert!(db.known_characters().is_empty());
        let hist = db.history(10);
        let entry = hist.iter().find(|e| e["file"] == "session_nick.json").unwrap();
        assert!(entry.get("character").is_none(), "«Неизвестно» не пишется в запись истории");
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/engine/store.rs =====


===== FILE: ui-rune/src/engine/commands.rs (3053 lines, 143711 bytes) =====
//! Команды v2 (порт `loottrack/commands.py`) — выполняются в потоке движка.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Duration, Local, NaiveDateTime};
use serde_json::{json, Map, Value};

use super::alerts::{ANIMATIONS, NO_SOUND};
use super::capture::{GameWindow, Region};
use super::store::{parse_slot_key, slot_key, MAX_SLOTS};
use super::Engine;

#[derive(Debug, Clone)]
pub struct CommandError(pub String);

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn err<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

pub const MUTATIONS: [&str; 16] = [
    "reset",
    "delete_session",
    "clear_history",
    "set_settings",
    "reset_settings",
    "set_price",
    "delete_price",
    "clear_aliases",
    "set_alias",
    "bind_price",
    "remove_unknown",
    "clear_unknown",
    "create_profile",
    "rename_profile",
    "delete_profile",
    "switch_profile",
];

pub fn is_mutation(name: &str) -> bool {
    MUTATIONS.contains(&name)
}

/// Необязательный параметр `slots` (0..3): `None` — ключа нет (не задан),
/// `Some(0)` — явный выбор «без слотов» (важно для неизвестного с суффиксом).
fn cmd_slots(data: &Value) -> Result<Option<i64>, CommandError> {
    match data.get("slots") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let slots = cmd_as_int(Some(v), "slots")?;
            if !(0..=MAX_SLOTS).contains(&slots) {
                return err(format!("slots: ожидается число от 0 до {}", MAX_SLOTS));
            }
            Ok(Some(slots))
        }
    }
}

/// Python `int(value)` с отказом для bool и ошибкой «{field}: нужно целое число».
pub fn cmd_as_int(value: Option<&Value>, field: &str) -> Result<i64, CommandError> {
    let Some(v) = value else {
        return err(format!("{}: нужно целое число", field));
    };
    match v {
        Value::Bool(_) => err(format!("{}: нужно целое число", field)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if let Some(f) = n.as_f64() {
                Ok(f as i64)
            } else {
                err(format!("{}: нужно целое число", field))
            }
        }
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .map_err(|_| CommandError(format!("{}: нужно целое число", field))),
        _ => err(format!("{}: нужно целое число", field)),
    }
}

pub fn cmd_as_text(value: Option<&Value>, field: &str) -> Result<String, CommandError> {
    match value {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_string()),
        _ => err(format!("{}: нужна непустая строка", field)),
    }
}

fn py_str(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "True" } else { "False" }.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
    }
}

fn data_obj(data: &Value) -> Result<&Map<String, Value>, CommandError> {
    data.as_object().ok_or_else(|| CommandError("данные команды должны быть словарём".to_string()))
}

/// Необязательный флаг `today`: период «Сегодня» — календарный день с 00:00.
fn analytics_today(data: &Value) -> Result<bool, CommandError> {
    match data.get("today") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        _ => err("today: ожидается true или false"),
    }
}

/// Отсечка периода аналитики: `today` — с 00:00 сегодняшнего локального дня;
/// иначе `days > 0` — последние `days` суток от текущего момента; 0 — всё.
fn analytics_cutoff(days: i64, today: bool) -> Option<NaiveDateTime> {
    if today {
        let now = Local::now().naive_local();
        return Some(now.date().and_hms_opt(0, 0, 0).unwrap_or(now));
    }
    if days > 0 {
        Some(Local::now().naive_local() - Duration::days(days))
    } else {
        None
    }
}

/// Общие параметры аналитики (`days`, `group`, `location`, `character`, `today`)
/// с той же валидацией, что у `get_analytics`.
fn parse_analytics_params(data: &Value) -> Result<(i64, String, String, String, bool), CommandError> {
    let _ = data_obj(data)?;
    let days_val = data.get("days").cloned().unwrap_or(json!(0));
    let days = cmd_as_int(Some(&days_val), "days")?.clamp(0, 3650);
    let group = py_str(data.get("group")).trim().to_lowercase();
    if !matches!(group.as_str(), "" | "day" | "week" | "month" | "year") {
        return err("group: ожидается day, week, month или year");
    }
    let only_location = py_str(data.get("location")).trim().to_string();
    let only_character = py_str(data.get("character")).trim().to_string();
    let today = analytics_today(data)?;
    Ok((days, group, only_location, only_character, today))
}

#[derive(Debug, Clone, Default)]
struct BucketReport {
    label: String,
    sessions: i64,
    total: i64,
    gold: i64,
    items_value: i64,
    seconds: i64,
    per_hour: i64,
}

#[derive(Debug, Clone, Default)]
struct SessionReportRow {
    file: String,
    date: String,
    location: String,
    character: String,
    duration_seconds: i64,
    gold_picked: i64,
    items_value: i64,
    total: i64,
    per_hour: i64,
    exp: i64,
    kills_total: i64,
}

#[derive(Debug, Clone, Default)]
struct ItemReportRow {
    name: String,
    qty: i64,
    value: i64,
}

#[derive(Debug, Clone, Default)]
struct MonsterReportRow {
    name: String,
    qty: i64,
}

#[derive(Debug, Clone, Default)]
struct LocationReportRow {
    location: String,
    seconds: i64,
    gold: i64,
    items_value: i64,
    total: i64,
    per_hour: i64,
    exp: i64,
    kills_total: i64,
}

#[derive(Debug, Clone, Default)]
struct CharacterReportRow {
    character: String,
    sessions: i64,
    seconds: i64,
    gold: i64,
    items_value: i64,
    total: i64,
    per_hour: i64,
    exp: i64,
    kills_total: i64,
}

/// Полный расчёт для окна «Аналитика и история» (без top-50 и без лимита 500).
#[derive(Debug, Clone, Default)]
struct FullReport {
    days: i64,
    group: String,
    location: String,
    character: String,
    sessions_count: i64,
    total: i64,
    gold: i64,
    items_value: i64,
    seconds: i64,
    per_hour: i64,
    gold_per_hour: i64,
    exp: i64,
    exp_per_hour: i64,
    kills: i64,
    items_qty: i64,
    unique_items: i64,
    items_facts_value: i64,
    buckets: Vec<BucketReport>,
    sessions: Vec<SessionReportRow>,
    items: Vec<ItemReportRow>,
    monsters: Vec<MonsterReportRow>,
    locations: Vec<LocationReportRow>,
    location_options: Vec<String>,
    characters: Vec<CharacterReportRow>,
    character_options: Vec<String>,
}

fn full_report_json(r: &FullReport) -> Value {
    let buckets: Vec<Value> = r
        .buckets
        .iter()
        .map(|b| {
            json!({
                "label": b.label, "sessions": b.sessions, "total": b.total, "gold": b.gold,
                "items_value": b.items_value, "seconds": b.seconds, "per_hour": b.per_hour,
            })
        })
        .collect();
    let sessions: Vec<Value> = r
        .sessions
        .iter()
        .map(|s| {
            json!({
                "file": s.file, "date": s.date, "location": s.location, "character": s.character,
                "duration_seconds": s.duration_seconds, "gold_picked": s.gold_picked,
                "items_value": s.items_value, "total": s.total, "per_hour": s.per_hour,
                "exp": s.exp, "kills_total": s.kills_total,
            })
        })
        .collect();
    let items: Vec<Value> = r
        .items
        .iter()
        .map(|i| json!({"name": i.name, "qty": i.qty, "value": i.value}))
        .collect();
    let monsters: Vec<Value> = r
        .monsters
        .iter()
        .map(|m| json!({"name": m.name, "qty": m.qty}))
        .collect();
    let locations: Vec<Value> = r
        .locations
        .iter()
        .map(|l| {
            json!({
                "location": l.location, "seconds": l.seconds, "gold": l.gold,
                "items_value": l.items_value, "total": l.total, "per_hour": l.per_hour,
                "exp": l.exp, "kills_total": l.kills_total,
            })
        })
        .collect();
    let characters: Vec<Value> = r
        .characters
        .iter()
        .map(|c| {
            json!({
                "character": c.character, "sessions": c.sessions, "seconds": c.seconds,
                "gold": c.gold, "items_value": c.items_value, "total": c.total,
                "per_hour": c.per_hour, "exp": c.exp, "kills_total": c.kills_total,
            })
        })
        .collect();
    json!({
        "days": r.days,
        "group": r.group,
        "location": r.location,
        "character": r.character,
        "overview": {
            "sessions": r.sessions_count,
            "total": r.total,
            "gold": r.gold,
            "items_value": r.items_value,
            "items_qty": r.items_qty,
            "unique_items": r.unique_items,
            "seconds": r.seconds,
            "per_hour": r.per_hour,
            "gold_per_hour": r.gold_per_hour,
            "exp": r.exp,
            "exp_per_hour": r.exp_per_hour,
            "kills": r.kills,
        },
        "buckets": buckets,
        "sessions": sessions,
        "items": items,
        "items_totals": {"qty": r.items_qty, "value": r.items_facts_value, "unique": r.unique_items},
        "monsters": monsters,
        "kills_total": r.kills,
        "locations": locations,
        "location_options": r.location_options,
        "characters": characters,
        "character_options": r.character_options,
    })
}

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

struct TableData {
    headers: Vec<&'static str>,
    rows: Vec<Vec<String>>,
    json_rows: Vec<Value>,
}

fn table_data(report: &FullReport, table: &str) -> Result<TableData, CommandError> {
    match table {
        "overview" => {
            let metrics = [
                ("sessions", report.sessions_count),
                ("total", report.total),
                ("gold", report.gold),
                ("items_value", report.items_value),
                ("items_qty", report.items_qty),
                ("unique_items", report.unique_items),
                ("seconds", report.seconds),
                ("per_hour", report.per_hour),
                ("gold_per_hour", report.gold_per_hour),
                ("exp", report.exp),
                ("exp_per_hour", report.exp_per_hour),
                ("kills", report.kills),
            ];
            Ok(TableData {
                headers: vec!["metric", "value"],
                rows: metrics.iter().map(|(m, v)| vec![m.to_string(), v.to_string()]).collect(),
                json_rows: metrics.iter().map(|(m, v)| json!({"metric": m, "value": v})).collect(),
            })
        }
        "sessions" => Ok(TableData {
            headers: vec![
                "date", "location", "character", "duration_seconds", "gold_picked", "items_value",
                "total", "per_hour", "exp", "kills_total",
            ],
            rows: report
                .sessions
                .iter()
                .map(|s| {
                    vec![
                        s.date.clone(),
                        s.location.clone(),
                        s.character.clone(),
                        s.duration_seconds.to_string(),
                        s.gold_picked.to_string(),
                        s.items_value.to_string(),
                        s.total.to_string(),
                        s.per_hour.to_string(),
                        s.exp.to_string(),
                        s.kills_total.to_string(),
                    ]
                })
                .collect(),
            json_rows: report
                .sessions
                .iter()
                .map(|s| {
                    json!({
                        "date": s.date, "location": s.location, "character": s.character,
                        "duration_seconds": s.duration_seconds, "gold_picked": s.gold_picked,
                        "items_value": s.items_value, "total": s.total, "per_hour": s.per_hour,
                        "exp": s.exp, "kills_total": s.kills_total,
                    })
                })
                .collect(),
        }),
        "items" => Ok(TableData {
            headers: vec!["name", "qty", "value"],
            rows: report
                .items
                .iter()
                .map(|i| vec![i.name.clone(), i.qty.to_string(), i.value.to_string()])
                .collect(),
            json_rows: report
                .items
                .iter()
                .map(|i| json!({"name": i.name, "qty": i.qty, "value": i.value}))
                .collect(),
        }),
        "monsters" => Ok(TableData {
            headers: vec!["name", "qty"],
            rows: report
                .monsters
                .iter()
                .map(|m| vec![m.name.clone(), m.qty.to_string()])
                .collect(),
            json_rows: report
                .monsters
                .iter()
                .map(|m| json!({"name": m.name, "qty": m.qty}))
                .collect(),
        }),
        "locations" => Ok(TableData {
            headers: vec![
                "location", "seconds", "gold", "items_value", "total", "per_hour", "exp",
                "kills_total",
            ],
            rows: report
                .locations
                .iter()
                .map(|l| {
                    vec![
                        l.location.clone(),
                        l.seconds.to_string(),
                        l.gold.to_string(),
                        l.items_value.to_string(),
                        l.total.to_string(),
                        l.per_hour.to_string(),
                        l.exp.to_string(),
                        l.kills_total.to_string(),
                    ]
                })
                .collect(),
            json_rows: report
                .locations
                .iter()
                .map(|l| {
                    json!({
                        "location": l.location, "seconds": l.seconds, "gold": l.gold,
                        "items_value": l.items_value, "total": l.total, "per_hour": l.per_hour,
                        "exp": l.exp, "kills_total": l.kills_total,
                    })
                })
                .collect(),
        }),
        "characters" => Ok(TableData {
            headers: vec![
                "character", "sessions", "seconds", "gold", "items_value", "total", "per_hour",
                "exp", "kills_total",
            ],
            rows: report
                .characters
                .iter()
                .map(|c| {
                    vec![
                        c.character.clone(),
                        c.sessions.to_string(),
                        c.seconds.to_string(),
                        c.gold.to_string(),
                        c.items_value.to_string(),
                        c.total.to_string(),
                        c.per_hour.to_string(),
                        c.exp.to_string(),
                        c.kills_total.to_string(),
                    ]
                })
                .collect(),
            json_rows: report
                .characters
                .iter()
                .map(|c| {
                    json!({
                        "character": c.character, "sessions": c.sessions, "seconds": c.seconds,
                        "gold": c.gold, "items_value": c.items_value, "total": c.total,
                        "per_hour": c.per_hour, "exp": c.exp, "kills_total": c.kills_total,
                    })
                })
                .collect(),
        }),
        _ => err("table: ожидается sessions, items, monsters, locations, characters или overview"),
    }
}

fn csv_text(table: &TableData) -> String {
    let mut out = String::from('\u{feff}');
    out.push_str(&table.headers.iter().map(|h| csv_escape(h)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    for row in &table.rows {
        out.push_str(&row.iter().map(|c| csv_escape(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

impl Engine {
    /// Применяет команду роутера (без `pause`/`resume`/`pick_regions`/`save`/`reset`-движка).
    pub fn router_apply(&mut self, name: &str, data: &Value) -> Result<Value, CommandError> {
        let cmd = format!("_cmd_{}", name);
        let _ = &cmd;
        match name {
            "get_settings" => Ok(self.cmd_get_settings()),
            "set_settings" => self.cmd_set_settings(data),
            "reset_settings" => Ok(self.cmd_reset_settings()),
            "get_prices" => self.cmd_get_prices(data),
            "get_price_suggestions" => self.cmd_get_price_suggestions(data),
            "set_price" => self.cmd_set_price(data),
            "delete_price" => self.cmd_delete_price(data),
            "get_aliases" => Ok(self.cmd_get_aliases()),
            "clear_aliases" => Ok(self.cmd_clear_aliases()),
            "set_alias" => self.cmd_set_alias(data),
            "bind_price" => self.cmd_bind_price(data),
            "remove_unknown" => self.cmd_remove_unknown(data),
            "clear_unknown" => self.cmd_clear_unknown(data),
            "get_unknowns" => self.cmd_get_unknowns(data),
            "reset" => {
                // Ник персонажа — свойство текущего окна игры, при сбросе остаётся.
                self.reset_stats_keep_character();
                Ok(json!({}))
            }
            "get_sessions" => self.cmd_get_sessions(data),
            "get_session" => self.cmd_get_session(data),
            "delete_session" => self.cmd_delete_session(data),
            "clear_history" => Ok(self.cmd_clear_history()),
            "export_backup" => self.cmd_export_backup(),
            "export_session" => self.cmd_export_session(data),
            "get_analytics" => self.cmd_get_analytics(data),
            "get_analytics_full" => self.cmd_get_analytics_full(data),
            "export_analytics" => self.cmd_export_analytics(data),
            "get_regions" => Ok(self.cmd_get_regions()),
            "reload_regions" => {
                self.capture.reload();
                self.reload_capture_now();
                Ok(json!({}))
            }
            "check_regions" => self.cmd_check_regions(),
            "preview_sound" => self.cmd_preview_sound(data),
            "get_profiles" => Ok(self.profiles_json()),
            "create_profile" => self.cmd_create_profile(data),
            "rename_profile" => self.cmd_rename_profile(data),
            "delete_profile" => self.cmd_delete_profile(data),
            "switch_profile" => self.cmd_switch_profile(data),
            _ => err(format!("неизвестная команда: {}", name)),
        }
    }

    fn cmd_get_settings(&self) -> Value {
        json!({
            "settings": self.settings.data(),
            "sounds": self.alerts.available_sounds(),
            "animations": ANIMATIONS,
            "no_sound": NO_SOUND,
        })
    }

    fn cmd_set_settings(&mut self, data: &Value) -> Result<Value, CommandError> {
        let values = data.get("values");
        let values = match values {
            Some(Value::Object(obj)) if !obj.is_empty() => Value::Object(obj.clone()),
            _ => return err("values: нужен непустой словарь настроек"),
        };
        self.settings.patch(&values, true);
        if let Some(engine) = values.get("engine").and_then(Value::as_object) {
            if engine.contains_key("excluded_locations") {
                // Пользователь сохранил свой список мирных локаций: фиксируем это,
                // чтобы список, совпавший со старым дефолтом, не раскрывался снова.
                self.settings.set("engine.excluded_customized", json!(true), true);
            }
            if engine.contains_key("fuzzy_threshold") {
                let threshold = self.settings.get_f64("engine.fuzzy_threshold", 0.82);
                self.book.threshold = threshold;
                self.book.clear_cache();
                self.exp_parser.set_monster_threshold(threshold);
            }
            if engine.contains_key("fuzzy_max_distance") {
                let distance = self.settings.get_i64("engine.fuzzy_max_distance", 2);
                self.book.set_max_distance(distance);
            }
        }
        if let Some(alerts) = values.get("alerts").and_then(Value::as_object) {
            if alerts.contains_key("volume") {
                let volume = self.settings.get_f64("alerts.volume", 0.8);
                self.audio.set_volume(volume);
            }
        }
        if let Some(cards) = values.get("cards").and_then(Value::as_object) {
            if cards.contains_key("sign_price") {
                self.book.sign_price = self.settings.get_i64("cards.sign_price", 50000);
                self.stats.reprice(&mut self.book);
                self.session.reprice(&mut self.book, &self.stats);
            }
        }
        self.alerts.reload(&self.settings);
        Ok(json!({"settings": self.settings.data()}))
    }

    fn cmd_reset_settings(&mut self) -> Value {
        self.settings.reset();
        self.capture.reset();
        self.reload_capture_now();
        let threshold = self.settings.get_f64("engine.fuzzy_threshold", 0.82);
        self.book.threshold = threshold;
        self.book.set_max_distance(self.settings.get_i64("engine.fuzzy_max_distance", 2));
        self.book.clear_cache();
        self.exp_parser.set_monster_threshold(threshold);
        let volume = self.settings.get_f64("alerts.volume", 0.8);
        self.audio.set_volume(volume);
        self.book.sign_price = self.settings.get_i64("cards.sign_price", 50000);
        self.stats.reprice(&mut self.book);
        self.session.reprice(&mut self.book, &self.stats);
        self.alerts.reload(&self.settings);
        json!({"settings": self.settings.data()})
    }

    fn cmd_get_prices(&self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let query = py_str(data.get("query"));
        let limit_val = data.get("limit").cloned().unwrap_or(json!(500));
        let limit = cmd_as_int(Some(&limit_val), "limit")?.clamp(1, 1000) as usize;
        let items = self.book.search(&query, limit);
        let arr: Vec<Value> = items.iter().map(|(name, price)| json!([name, price])).collect();
        Ok(json!({"items": arr, "total": self.book.len(), "shown": items.len()}))
    }

    fn cmd_get_price_suggestions(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let name = cmd_as_text(data.get("name"), "name")?;
        let limit_val = data.get("limit").cloned().unwrap_or(json!(5));
        let limit = cmd_as_int(Some(&limit_val), "limit")?.clamp(1, 10) as usize;
        // Слоты: явный параметр `slots` (в т.ч. 0) или суффикс имени («Имя (2 слота)»).
        let (base, name_slots) = parse_slot_key(&name);
        let slots_param = cmd_slots(data)?;
        let slots = slots_param.unwrap_or(name_slots);
        // Подсказки — базовые имена; цена — цена слота или fallback на цену без слотов.
        let items = self.book.suggest_slots(&base, slots, limit);
        let arr: Vec<Value> = items.iter().map(|(name, price)| json!([name, price])).collect();
        Ok(json!({"items": arr}))
    }

    fn cmd_set_price(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let name = cmd_as_text(data.get("name"), "name")?;
        let price = cmd_as_int(data.get("price"), "price")?;
        if price < 0 {
            return err("price: цена не может быть отрицательной");
        }
        let (base, name_slots) = parse_slot_key(&name);
        let slots_param = cmd_slots(data)?;
        let slots = slots_param.unwrap_or(name_slots);
        let display = slot_key(&base, slots);
        let m = self.book.add(&display, price);
        self.stats.reprice(&mut self.book);
        self.session.reprice(&mut self.book, &self.stats);
        // Ответ без слотов — прежний формат (parity с Python-эталоном);
        // "slots" добавляется только для слотовых цен.
        let mut out = json!({"name": m.canonical, "price": m.price});
        let out_slots = parse_slot_key(&m.canonical).1;
        if out_slots > 0 {
            if let Some(obj) = out.as_object_mut() {
                obj.insert("slots".to_string(), json!(out_slots));
            }
        }
        Ok(out)
    }

    fn cmd_delete_price(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let name = cmd_as_text(data.get("name"), "name")?;
        // Имя может быть с суффиксом слотов («Имя (2 слота)»).
        let (base, name_slots) = parse_slot_key(&name);
        let slots_param = cmd_slots(data)?;
        let slots = slots_param.unwrap_or(name_slots);
        let display = slot_key(&base, slots);
        if !self.book.delete(&display) {
            return err(format!("«{}» нет в базе цен", display));
        }
        self.stats.reprice(&mut self.book);
        self.session.reprice(&mut self.book, &self.stats);
        Ok(json!({"deleted": display}))
    }

    fn cmd_get_aliases(&self) -> Value {
        let mut map = Map::new();
        for (k, v) in &self.book.aliases {
            map.insert(k.clone(), json!(v));
        }
        json!({"aliases": map})
    }

    fn cmd_clear_aliases(&mut self) -> Value {
        let n = self.book.clear_aliases();
        json!({"cleared": n})
    }

    fn cmd_set_alias(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let raw = cmd_as_text(data.get("raw"), "raw")?;
        let target = cmd_as_text(data.get("target"), "target")?;
        // Слоты: явный параметр `slots` (ручной выбор в UI, в т.ч. 0 — «без
        // слотов») → суффикс цели → суффикс неизвестного («Имя (2 слота)»).
        let (_, raw_slots) = parse_slot_key(&raw);
        let (target_base, target_slots) = parse_slot_key(&target);
        let slots_param = cmd_slots(data)?;
        let slots = slots_param.unwrap_or(if target_slots > 0 { target_slots } else { raw_slots });
        let price = self
            .book
            .price_of(&slot_key(&target_base, slots))
            .or_else(|| self.book.price_of(&target_base))
            .unwrap_or(0);
        self.book.add_alias(&raw, &target_base);
        let qty = if price != 0 {
            let display = slot_key(&target_base, slots);
            let category = self
                .stats
                .item_category(&display)
                .unwrap_or_else(|| "Трофей".to_string());
            let seg = self.stats.bind_price_explicit(&raw, &target_base, slots, price);
            let acc = self.session.bind_price(&raw, &display, price, &category);
            seg + acc
        } else {
            self.stats.remove_unknown(&raw) + self.session.remove_unknown(&raw)
        };
        Ok(json!({"target": target_base, "price": price, "qty": qty}))
    }

    fn cmd_bind_price(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let raw = cmd_as_text(data.get("raw"), "raw")?;
        let canonical = cmd_as_text(data.get("canonical"), "canonical")?;
        let price = cmd_as_int(data.get("price"), "price")?;
        if price <= 0 {
            return err("price: цена должна быть больше нуля");
        }
        // Слоты: явный параметр `slots` (ручной выбор в UI, в т.ч. 0 — «без
        // слотов») → суффикс цели → суффикс неизвестного («Имя (2 слота)»).
        let (_, raw_slots) = parse_slot_key(&raw);
        let (can_base, can_slots) = parse_slot_key(&canonical);
        let slots_param = cmd_slots(data)?;
        let slots = slots_param.unwrap_or(if can_slots > 0 { can_slots } else { raw_slots });
        let display = slot_key(&can_base, slots);
        let category = self
            .stats
            .item_category(&display)
            .unwrap_or_else(|| "Трофей".to_string());
        let seg = self.stats.bind_price_explicit(&raw, &can_base, slots, price);
        let acc = self.session.bind_price(&raw, &display, price, &category);
        Ok(json!({"qty": seg + acc}))
    }

    fn cmd_create_profile(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let name = cmd_as_text(data.get("name"), "name")?;
        self.create_profile_cmd(&name).map_err(CommandError)
    }

    fn cmd_rename_profile(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let id = cmd_as_text(data.get("id"), "id")?;
        let name = cmd_as_text(data.get("name"), "name")?;
        self.rename_profile_cmd(&id, &name).map_err(CommandError)
    }

    fn cmd_delete_profile(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let id = cmd_as_text(data.get("id"), "id")?;
        self.delete_profile_cmd(&id).map_err(CommandError)
    }

    fn cmd_switch_profile(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let id = cmd_as_text(data.get("id"), "id")?;
        self.switch_profile_cmd(&id).map_err(CommandError)
    }

    /// `clear_unknown`: без флага `history` — только текущая сессия (как в
    /// Python-эталоне, parity); с `history: true` — ещё история и упоминания
    /// неизвестных в сохранённых сессиях.
    fn cmd_clear_unknown(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let with_history = data.get("history").and_then(Value::as_bool).unwrap_or(false);
        if with_history {
            // Полная очистка: неизвестные текущей сессии + события item_unknown
            // в её журнале + история и упоминания в сохранённых сессиях.
            let cleared = self.stats.clear_unknown_with_log() + self.session.clear_unknown();
            let history_cleared = self.store.clear_unknown_history().map_err(CommandError)?;
            Ok(json!({"cleared": cleared, "history_cleared": history_cleared}))
        } else {
            Ok(json!({"cleared": self.stats.clear_unknown() + self.session.clear_unknown()}))
        }
    }

    fn cmd_remove_unknown(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let name = cmd_as_text(data.get("name"), "name")?;
        Ok(json!({"removed": self.stats.remove_unknown(&name) + self.session.remove_unknown(&name)}))
    }

    fn cmd_get_unknowns(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let snapshot = self.session.combined_snapshot(&mut self.stats);
        let mut current: Vec<(String, i64)> = snapshot
            .unknown
            .into_iter()
            .filter(|(name, qty)| !name.is_empty() && *qty > 0)
            .collect();
        current.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let current_json: Vec<Value> = current
            .into_iter()
            .map(|(name, qty)| json!([name, qty]))
            .collect();
        let history: Vec<Value> = self
            .store
            .unknown_history()
            .into_iter()
            .map(|row| {
                json!({
                    "name": row.name,
                    "qty": row.qty,
                    "last_date": row.last_date,
                    "sessions": row.sessions,
                })
            })
            .collect();
        Ok(json!({"current": current_json, "history": history}))
    }

    fn cmd_get_sessions(&self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let limit_val = data.get("limit").cloned().unwrap_or(json!(200));
        let limit = cmd_as_int(Some(&limit_val), "limit")?.clamp(1, 500);
        let history = self.store.history(limit);
        let best = self.store.best().unwrap_or(Value::Null);
        Ok(json!({"history": history, "best": best}))
    }

    fn cmd_get_session(&self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let file = cmd_as_text(data.get("file"), "file")?;
        match self.store.load_session(&file) {
            Some(session) => Ok(json!({"session": session})),
            None => err(format!("сессия «{}» не найдена", file)),
        }
    }

    fn cmd_delete_session(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let file = cmd_as_text(data.get("file"), "file")?;
        super::log_info("commands", &format!("Удаление сессии: {}", file));
        let is_current = file == self.store.current_file();
        if is_current {
            self.store.rotate();
        }
        let deleted = self.store.delete_session(&file);
        if is_current {
            // Ник персонажа — свойство текущего окна игры, при сбросе остаётся.
            self.reset_stats_keep_character();
        }
        Ok(json!({"deleted": deleted, "file": file, "reset": is_current}))
    }

    fn cmd_clear_history(&mut self) -> Value {
        let removed = self.store.clear_history(true);
        self.reset_stats_keep_character();
        self.store.rotate();
        json!({"removed": removed})
    }

    fn cmd_export_backup(&mut self) -> Result<Value, CommandError> {
        match self.store.backup() {
            Some(path) => Ok(json!({"path": path.to_string_lossy().to_string()})),
            None => err("не удалось создать резервную копию"),
        }
    }

    fn cmd_export_session(&self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let file = cmd_as_text(data.get("file"), "file")?;
        match self.store.export_session(&file, None) {
            Some(path) => Ok(json!({"path": path.to_string_lossy().to_string()})),
            None => err(format!("сессия «{}» не найдена", file)),
        }
    }

    fn cmd_get_regions(&self) -> Value {
        let chat = self.capture.chat().map(|r| r.as_list()).unwrap_or(Value::Null);
        let location = self.capture.location().map(|r| r.as_list()).unwrap_or(Value::Null);
        let exp = self.capture.exp().map(|r| r.as_list()).unwrap_or(Value::Null);
        let character = self.capture.character().map(|r| r.as_list());
        let (cw, ch) = self.capture.calibrated_size();
        let mut out = json!({
            "window_title": self.capture.window_title(),
            "client_size": [cw, ch],
            "chat": chat,
            "location": location,
            "exp": exp,
        });
        // Ключ `character` добавляется только когда область ника задана:
        // старые конфиги/парити-фикстуры без него видят прежний ответ.
        if let (Some(obj), Some(character)) = (out.as_object_mut(), character) {
            obj.insert("character".to_string(), character);
        }
        out
    }

    fn cmd_check_regions(&mut self) -> Result<Value, CommandError> {
        let title = self.capture.window_title();
        let mut window = GameWindow::new(&title);
        if !window.find(true) {
            return err("окно игры не найдено");
        }
        window.restore();
        let hwnd = window.hwnd();
        let size = window.client_size();
        let origin = window.client_origin();
        let chat = self.capture.resolve("chat", size);
        let loc = self.capture.resolve("location", size);
        let exp = self.capture.resolve("exp", size);
        let character = self.capture.resolve("character", size);
        if self.ocr.is_none() {
            return err("OCR недоступен");
        }
        let mut chat_lines: Vec<String> = Vec::new();
        let mut exp_lines: Vec<String> = Vec::new();
        let mut location = String::new();
        let mut character_text = String::new();
        if let Some(chat_region) = chat {
            if let Some(image) = self.grabber.grab_region(hwnd, &chat_region, origin) {
                if let Some(ocr) = self.ocr.as_mut() {
                    chat_lines = ocr.read_chat_lines(&image);
                    chat_lines.truncate(4);
                }
            }
        }
        if let Some(loc_region) = loc {
            if let Some(image) = self.grabber.grab_region(hwnd, &loc_region, origin) {
                if let Some(ocr) = self.ocr.as_mut() {
                    location = ocr.read_line(&image).unwrap_or_default();
                }
            }
        }
        if let Some(exp_region) = exp {
            if let Some(image) = self.grabber.grab_region(hwnd, &exp_region, origin) {
                if let Some(ocr) = self.ocr.as_mut() {
                    exp_lines = ocr.read_chat_lines(&image);
                    exp_lines.truncate(4);
                }
            }
        }
        if let Some(char_region) = character {
            if let Some(image) = self.grabber.grab_region(hwnd, &char_region, origin) {
                let nicknames = super::parser::character_nicknames_from_value(
                    self.settings.get("engine.character_nicknames").as_ref(),
                );
                if let Some(ocr) = self.ocr.as_mut() {
                    character_text = ocr.read_character(&image, &nicknames).unwrap_or_default();
                }
            }
        }
        Ok(json!({
            "chat": chat_lines,
            "location": location,
            "exp": exp_lines,
            "character": character_text,
            "chat_region": chat.map(|r: Region| r.as_list()).unwrap_or(Value::Null),
            "location_region": loc.map(|r: Region| r.as_list()).unwrap_or(Value::Null),
            "exp_region": exp.map(|r: Region| r.as_list()).unwrap_or(Value::Null),
            "character_region": character.map(|r: Region| r.as_list()).unwrap_or(Value::Null),
            "client_size": [size.0, size.1],
        }))
    }

    fn cmd_preview_sound(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let name = py_str(data.get("name"));
        let path = self.alerts.sound_path(&name);
        if path.is_none() && !name.is_empty() && name != NO_SOUND {
            return err(format!("звук «{}» не найден", name));
        }
        self.audio.play_preview(path.as_deref());
        Ok(json!({}))
    }

    fn cmd_get_analytics(&mut self, data: &Value) -> Result<Value, CommandError> {
        let _ = data_obj(data)?;
        let days_val = data.get("days").cloned().unwrap_or(json!(0));
        let days = cmd_as_int(Some(&days_val), "days")?.clamp(0, 3650);
        let group = py_str(data.get("group")).trim().to_lowercase();
        if !matches!(group.as_str(), "" | "day" | "week" | "month" | "year") {
            return err("group: ожидается day, week, month или year");
        }
        let only_location = py_str(data.get("location")).trim().to_string();
        let only_character = py_str(data.get("character")).trim().to_string();
        let today = analytics_today(data)?;
        let excluded: HashSet<String> = self.settings.excluded_locations();
        let cutoff: Option<NaiveDateTime> = analytics_cutoff(days, today);

        let mut sessions: i64 = 0;
        let mut total: i64 = 0;
        let mut gold: i64 = 0;
        let mut items_value: i64 = 0;
        let mut seconds: i64 = 0;
        let mut locations: Vec<(String, [i64; 4])> = Vec::new(); // seconds, total, gold, items_value
        let mut item_order: Vec<String> = Vec::new();
        let mut item_qty: HashMap<String, i64> = HashMap::new();
        let mut item_values: HashMap<String, i64> = HashMap::new();
        let mut exp_total: i64 = 0;
        let mut kills_total: i64 = 0;
        let mut monster_qty: HashMap<String, i64> = HashMap::new();
        let mut buckets: std::collections::BTreeMap<String, [i64; 5]> = std::collections::BTreeMap::new(); // sessions,total,gold,items_value,seconds

        fn loc_add(locations: &mut Vec<(String, [i64; 4])>, name: &str, seconds: i64, total: i64, gold: i64, items_value: i64) {
            if let Some((_, b)) = locations.iter_mut().find(|(n, _)| n == name) {
                b[0] += seconds;
                b[1] += total;
                b[2] += gold;
                b[3] += items_value;
            } else {
                locations.push((name.to_string(), [seconds, total, gold, items_value]));
            }
        }

        let rows = self.store.analytics_sessions();
        for rec in rows {
            let stamp = NaiveDateTime::parse_from_str(&rec.date, "%Y-%m-%d %H:%M").ok();
            if let Some(cut) = cutoff {
                if stamp.map(|s| s < cut).unwrap_or(true) {
                    continue;
                }
            }
            if !only_character.is_empty() && rec.character != only_character {
                continue;
            }
            let mut session_gold = rec.gold;
            let mut session_items = rec.items_value;
            let mut session_total = rec.total;
            let mut session_seconds = rec.duration;
            let mut session_exp = rec.exp.max(0);
            if !only_location.is_empty() {
                let Some(loc) = rec.locations.iter().find(|l| l.location == only_location) else {
                    continue;
                };
                if loc.total == 0 && loc.seconds == 0 {
                    continue;
                }
                session_gold = loc.gold;
                session_items = loc.items_value;
                session_total = loc.total;
                session_seconds = loc.seconds;
                session_exp = loc.exp.max(0);
            }
            sessions += 1;
            total += session_total;
            gold += session_gold;
            items_value += session_items;
            seconds += session_seconds;
            exp_total += session_exp;
            for kill in &rec.kills {
                if kill.monster.is_empty() || kill.qty <= 0 {
                    continue;
                }
                if !only_location.is_empty() && kill.location != only_location {
                    continue;
                }
                *monster_qty.entry(kill.monster.clone()).or_insert(0) += kill.qty;
                kills_total += kill.qty;
            }
            let key = match stamp {
                None => "без даты".to_string(),
                Some(s) => match group.as_str() {
                    "day" => s.format("%Y-%m-%d").to_string(),
                    "week" => {
                        let iso = s.iso_week();
                        format!("{}-W{:02}", iso.year(), iso.week())
                    }
                    "year" => s.format("%Y").to_string(),
                    _ => s.format("%Y-%m").to_string(),
                },
            };
            let b = buckets.entry(key).or_insert([0; 5]);
            b[0] += 1;
            b[1] += session_total;
            b[2] += session_gold;
            b[3] += session_items;
            b[4] += session_seconds;
            for loc in &rec.locations {
                let name = if loc.location.trim().is_empty() { "Неизвестно" } else { loc.location.as_str() };
                if excluded.contains(&super::store::excluded_key(name)) {
                    continue;
                }
                if !only_location.is_empty() && name != only_location {
                    continue;
                }
                loc_add(&mut locations, name, loc.seconds, loc.total, loc.gold, loc.items_value);
            }
            for item in &rec.items {
                if item.name.is_empty() {
                    continue;
                }
                if !only_location.is_empty() && item.location != only_location {
                    continue;
                }
                if !item_qty.contains_key(&item.name) {
                    item_order.push(item.name.clone());
                }
                *item_qty.entry(item.name.clone()).or_insert(0) += item.qty;
                *item_values.entry(item.name.clone()).or_insert(0) += item.value;
            }
        }

        let mut location_rows: Vec<Value> = locations
            .iter()
            .map(|(name, b)| {
                let (secs, tot, g, iv) = (b[0], b[1], b[2], b[3]);
                json!({
                    "location": name,
                    "seconds": secs,
                    "total": tot,
                    "gold": g,
                    "items_value": iv,
                    "per_hour": if secs != 0 { (tot as f64 / secs as f64 * 3600.0) as i64 } else { 0 },
                })
            })
            .collect();
        location_rows.sort_by(|a, b| {
            let ta = a.get("total").and_then(Value::as_i64).unwrap_or(0);
            let tb = b.get("total").and_then(Value::as_i64).unwrap_or(0);
            tb.cmp(&ta)
        });
        location_rows.truncate(50);

        let mut item_rows: Vec<[Value; 3]> = item_order
            .iter()
            .map(|name| {
                [
                    json!(name),
                    json!(item_qty.get(name).copied().unwrap_or(0)),
                    json!(item_values.get(name).copied().unwrap_or(0)),
                ]
            })
            .collect();
        item_rows.sort_by(|a, b| {
            let va = a[2].as_i64().unwrap_or(0);
            let vb = b[2].as_i64().unwrap_or(0);
            vb.cmp(&va)
        });
        let item_rows_json: Vec<Value> = item_rows.into_iter().take(50).map(|r| Value::Array(r.to_vec())).collect();

        let mut bucket_rows: Vec<Value> = buckets
            .iter()
            .map(|(label, b)| {
                let (ss, tot, g, iv, secs) = (b[0], b[1], b[2], b[3], b[4]);
                json!({
                    "label": label,
                    "sessions": ss,
                    "total": tot,
                    "gold": g,
                    "items_value": iv,
                    "seconds": secs,
                    "per_hour": if secs != 0 { (tot as f64 / secs as f64 * 3600.0) as i64 } else { 0 },
                })
            })
            .collect();
        if bucket_rows.len() > 60 {
            bucket_rows = bucket_rows[bucket_rows.len() - 60..].to_vec();
        }

        let mut monster_rows: Vec<(String, i64)> = monster_qty.into_iter().collect();
        monster_rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let monster_rows_json: Vec<Value> = monster_rows
            .into_iter()
            .take(50)
            .map(|(name, qty)| json!([name, qty]))
            .collect();

        Ok(json!({
            "days": days,
            "group": group,
            "location": only_location,
            "sessions": sessions,
            "total": total,
            "gold": gold,
            "items_value": items_value,
            "seconds": seconds,
            "per_hour": if seconds != 0 { (total as f64 / seconds as f64 * 3600.0) as i64 } else { 0 },
            "gold_per_hour": if seconds != 0 { (gold as f64 / seconds as f64 * 3600.0) as i64 } else { 0 },
            "exp": exp_total,
            "exp_per_hour": if seconds != 0 { (exp_total as f64 / seconds as f64 * 3600.0) as i64 } else { 0 },
            "kills": kills_total,
            "locations": location_rows,
            "items": item_rows_json,
            "monsters": monster_rows_json,
            "buckets": bucket_rows,
        }))
    }

    /// Полный расчёт по сохранённым сессиям (без текущей, без лимита 500 и top-50).
    /// `cap` ограничивает строки таблиц для UI (`Some(2000)`); экспорт передаёт `None`.
    fn compute_full_report(
        &self,
        days: i64,
        group: &str,
        only_location: &str,
        only_character: &str,
        today: bool,
        cap: Option<usize>,
    ) -> FullReport {
        let excluded: HashSet<String> = self.settings.excluded_locations();
        let cutoff: Option<NaiveDateTime> = analytics_cutoff(days, today);
        let mut report = FullReport {
            days,
            group: group.to_string(),
            location: only_location.to_string(),
            character: only_character.to_string(),
            ..Default::default()
        };
        let mut item_order: Vec<String> = Vec::new();
        let mut item_qty: HashMap<String, i64> = HashMap::new();
        let mut item_values: HashMap<String, i64> = HashMap::new();
        let mut monster_qty: HashMap<String, i64> = HashMap::new();
        // (локация, [seconds, total, gold, items_value, exp, kills_total])
        let mut locations: Vec<(String, [i64; 6])> = Vec::new();
        // (персонаж, [sessions, seconds, total, gold, items_value, exp, kills_total])
        let mut characters: Vec<(String, [i64; 7])> = Vec::new();
        // sessions, total, gold, items_value, seconds
        let mut buckets: std::collections::BTreeMap<String, [i64; 5]> = std::collections::BTreeMap::new();

        fn loc_add(
            locations: &mut Vec<(String, [i64; 6])>,
            name: &str,
            seconds: i64,
            total: i64,
            gold: i64,
            items_value: i64,
            exp: i64,
            kills: i64,
        ) {
            if let Some((_, b)) = locations.iter_mut().find(|(n, _)| n == name) {
                b[0] += seconds;
                b[1] += total;
                b[2] += gold;
                b[3] += items_value;
                b[4] += exp;
                b[5] += kills;
            } else {
                locations.push((name.to_string(), [seconds, total, gold, items_value, exp, kills]));
            }
        }

        for rec in self.store.analytics_sessions() {
            let stamp = NaiveDateTime::parse_from_str(&rec.date, "%Y-%m-%d %H:%M").ok();
            if let Some(cut) = cutoff {
                if stamp.map(|s| s < cut).unwrap_or(true) {
                    continue;
                }
            }
            if !only_character.is_empty() && rec.character != only_character {
                continue;
            }
            let mut session_gold = rec.gold;
            let mut session_items = rec.items_value;
            let mut session_total = rec.total;
            let mut session_seconds = rec.duration;
            let mut session_exp = rec.exp.max(0);
            if !only_location.is_empty() {
                let Some(loc) = rec.locations.iter().find(|l| l.location == only_location) else {
                    continue;
                };
                if loc.total == 0 && loc.seconds == 0 {
                    continue;
                }
                session_gold = loc.gold;
                session_items = loc.items_value;
                session_total = loc.total;
                session_seconds = loc.seconds;
                session_exp = loc.exp.max(0);
            }
            report.sessions_count += 1;
            report.total += session_total;
            report.gold += session_gold;
            report.items_value += session_items;
            report.seconds += session_seconds;
            report.exp += session_exp;
            report.sessions.push(SessionReportRow {
                file: rec.file.clone(),
                date: rec.date.clone(),
                location: rec.location.clone(),
                character: rec.character.clone(),
                duration_seconds: rec.duration,
                gold_picked: rec.gold,
                items_value: rec.items_value,
                total: rec.total,
                per_hour: rec.per_hour,
                exp: rec.exp,
                kills_total: rec.kills_total,
            });
            let mut session_kills = 0i64;
            for kill in &rec.kills {
                if kill.monster.is_empty() || kill.qty <= 0 {
                    continue;
                }
                if !only_location.is_empty() && kill.location != only_location {
                    continue;
                }
                *monster_qty.entry(kill.monster.clone()).or_insert(0) += kill.qty;
                report.kills += kill.qty;
                session_kills += kill.qty;
            }
            let ch_name = if rec.character.trim().is_empty() {
                "Неизвестно"
            } else {
                rec.character.as_str()
            };
            let ch_idx = match characters.iter().position(|(n, _)| n == ch_name) {
                Some(i) => i,
                None => {
                    characters.push((ch_name.to_string(), [0; 7]));
                    characters.len() - 1
                }
            };
            let c = &mut characters[ch_idx].1;
            c[0] += 1;
            c[1] += session_seconds;
            c[2] += session_total;
            c[3] += session_gold;
            c[4] += session_items;
            c[5] += session_exp;
            c[6] += session_kills;
            let key = match stamp {
                None => "без даты".to_string(),
                Some(s) => match group {
                    "day" => s.format("%Y-%m-%d").to_string(),
                    "week" => {
                        let iso = s.iso_week();
                        format!("{}-W{:02}", iso.year(), iso.week())
                    }
                    "year" => s.format("%Y").to_string(),
                    _ => s.format("%Y-%m").to_string(),
                },
            };
            let b = buckets.entry(key).or_insert([0; 5]);
            b[0] += 1;
            b[1] += session_total;
            b[2] += session_gold;
            b[3] += session_items;
            b[4] += session_seconds;
            for loc in &rec.locations {
                let name = if loc.location.trim().is_empty() { "Неизвестно" } else { loc.location.as_str() };
                if excluded.contains(&super::store::excluded_key(name)) {
                    continue;
                }
                if !only_location.is_empty() && name != only_location {
                    continue;
                }
                loc_add(
                    &mut locations,
                    name,
                    loc.seconds,
                    loc.total,
                    loc.gold,
                    loc.items_value,
                    loc.exp.max(0),
                    loc.kills_total,
                );
            }
            for item in &rec.items {
                if item.name.is_empty() {
                    continue;
                }
                if !only_location.is_empty() && item.location != only_location {
                    continue;
                }
                if !item_qty.contains_key(&item.name) {
                    item_order.push(item.name.clone());
                }
                *item_qty.entry(item.name.clone()).or_insert(0) += item.qty;
                *item_values.entry(item.name.clone()).or_insert(0) += item.value;
            }
        }
        if let Some(cap) = cap {
            if report.sessions.len() > cap {
                report.sessions.truncate(cap);
            }
        }
        report.per_hour = if report.seconds != 0 {
            (report.total as f64 / report.seconds as f64 * 3600.0) as i64
        } else {
            0
        };
        report.gold_per_hour = if report.seconds != 0 {
            (report.gold as f64 / report.seconds as f64 * 3600.0) as i64
        } else {
            0
        };
        report.exp_per_hour = if report.seconds != 0 {
            (report.exp as f64 / report.seconds as f64 * 3600.0) as i64
        } else {
            0
        };
        report.items_qty = item_qty.values().sum();
        report.unique_items = item_qty.len() as i64;
        report.items_facts_value = item_values.values().sum();
        let mut items: Vec<ItemReportRow> = item_order
            .iter()
            .map(|name| ItemReportRow {
                name: name.clone(),
                qty: item_qty.get(name).copied().unwrap_or(0),
                value: item_values.get(name).copied().unwrap_or(0),
            })
            .collect();
        items.sort_by(|a, b| b.value.cmp(&a.value));
        if let Some(cap) = cap {
            if items.len() > cap {
                items.truncate(cap);
            }
        }
        report.items = items;
        let mut monsters: Vec<MonsterReportRow> = monster_qty
            .into_iter()
            .map(|(name, qty)| MonsterReportRow { name, qty })
            .collect();
        monsters.sort_by(|a, b| b.qty.cmp(&a.qty).then(a.name.cmp(&b.name)));
        if let Some(cap) = cap {
            if monsters.len() > cap {
                monsters.truncate(cap);
            }
        }
        report.monsters = monsters;
        let mut loc_rows: Vec<LocationReportRow> = locations
            .into_iter()
            .map(|(location, b)| {
                let (seconds, total, gold, items_value, exp, kills_total) =
                    (b[0], b[1], b[2], b[3], b[4], b[5]);
                LocationReportRow {
                    location,
                    seconds,
                    gold,
                    items_value,
                    total,
                    per_hour: if seconds != 0 { (total as f64 / seconds as f64 * 3600.0) as i64 } else { 0 },
                    exp,
                    kills_total,
                }
            })
            .collect();
        loc_rows.sort_by(|a, b| b.total.cmp(&a.total));
        if let Some(cap) = cap {
            if loc_rows.len() > cap {
                loc_rows.truncate(cap);
            }
        }
        report.locations = loc_rows;
        report.buckets = buckets
            .into_iter()
            .map(|(label, b)| BucketReport {
                label,
                sessions: b[0],
                total: b[1],
                gold: b[2],
                items_value: b[3],
                seconds: b[4],
                per_hour: if b[4] != 0 { (b[1] as f64 / b[4] as f64 * 3600.0) as i64 } else { 0 },
            })
            .collect();
        if report.buckets.len() > 60 {
            report.buckets = report.buckets[report.buckets.len() - 60..].to_vec();
        }
        let mut opts: Vec<String> = self
            .store
            .known_locations()
            .into_iter()
            .filter(|l| !excluded.contains(&super::store::excluded_key(l)))
            .collect();
        opts.sort();
        report.location_options = opts;
        let mut ch_rows: Vec<CharacterReportRow> = characters
            .into_iter()
            .map(|(character, b)| {
                let (sessions, seconds, total, gold, items_value, exp, kills_total) =
                    (b[0], b[1], b[2], b[3], b[4], b[5], b[6]);
                CharacterReportRow {
                    character,
                    sessions,
                    seconds,
                    gold,
                    items_value,
                    total,
                    per_hour: if seconds != 0 { (total as f64 / seconds as f64 * 3600.0) as i64 } else { 0 },
                    exp,
                    kills_total,
                }
            })
            .collect();
        ch_rows.sort_by(|a, b| b.total.cmp(&a.total).then(a.character.cmp(&b.character)));
        if let Some(cap) = cap {
            if ch_rows.len() > cap {
                ch_rows.truncate(cap);
            }
        }
        report.characters = ch_rows;
        let mut ch_opts: Vec<String> = self.store.known_characters().into_iter().collect();
        ch_opts.sort_by_key(|s| s.to_lowercase());
        report.character_options = ch_opts;
        report
    }

    fn cmd_get_analytics_full(&mut self, data: &Value) -> Result<Value, CommandError> {
        let (days, group, only_location, only_character, today) = parse_analytics_params(data)?;
        let report =
            self.compute_full_report(days, &group, &only_location, &only_character, today, Some(2000));
        Ok(full_report_json(&report))
    }

    fn cmd_export_analytics(&mut self, data: &Value) -> Result<Value, CommandError> {
        let (days, group, only_location, only_character, today) = parse_analytics_params(data)?;
        let table = py_str(data.get("table")).trim().to_lowercase();
        if !matches!(
            table.as_str(),
            "sessions" | "items" | "monsters" | "locations" | "characters" | "overview"
        ) {
            return err("table: ожидается sessions, items, monsters, locations, characters или overview");
        }
        let format = py_str(data.get("format")).trim().to_lowercase();
        if !matches!(format.as_str(), "csv" | "json") {
            return err("format: ожидается csv или json");
        }
        let report =
            self.compute_full_report(days, &group, &only_location, &only_character, today, None);
        let td = table_data(&report, &table)?;
        let text = if format == "csv" {
            csv_text(&td)
        } else {
            serde_json::to_string_pretty(&json!({
                "table": table,
                "days": report.days,
                "group": report.group,
                "location": report.location,
                "character": report.character,
                "rows": td.json_rows,
            }))
            .unwrap_or_else(|_| "{}".to_string())
        };
        let dir = self.paths.data_dir.clone();
        std::fs::create_dir_all(&dir)
            .map_err(|e| CommandError(format!("не удалось создать каталог {}: {}", dir.display(), e)))?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let ext = if format == "csv" { "csv" } else { "json" };
        let mut path = dir.join(format!("analytics_{}_{}.{}", table, stamp, ext));
        let mut index = 1;
        while path.exists() {
            path = dir.join(format!("analytics_{}_{}_{}.{}", table, stamp, index, ext));
            index += 1;
        }
        std::fs::write(&path, text.as_bytes())
            .map_err(|e| CommandError(format!("не удалось записать {}: {}", path.display(), e)))?;
        Ok(json!({"path": path.to_string_lossy()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::audio::NullAudio;
    use crate::engine::parser::{Event, GoldEvent, ItemEvent};
    use crate::engine::store::Paths;
    use crate::engine::{Engine, EngineCommand};

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_commands_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        dir
    }

    fn engine_in(dir: &std::path::Path) -> Engine {
        let dir_text = dir.to_string_lossy().to_string();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        Engine::new(paths, Box::new(NullAudio::new(0.8)), None, Box::new(|_v: Value| {})).unwrap()
    }

    #[test]
    fn analytics_without_event_log_does_not_reprice_items() {
        let dir = temp_dir("analytics_no_log");
        let dir_text = dir.to_string_lossy().to_string();
        std::fs::write(dir.join("prices.json"), json!({"Морион": 9900}).to_string()).unwrap();
        let paths = Paths::new(&dir_text, Some(&dir_text));
        let mut engine = Engine::new(
            paths,
            Box::new(NullAudio::new(0.8)),
            None,
            Box::new(|_v: Value| {}),
        )
        .unwrap();
        assert_eq!(engine.book.price_of("Морион"), Some(9900));
        let db = engine.db.as_ref().expect("SQLite-база во временном каталоге");
        db.lock()
            .unwrap()
            .save_session(
                "session_20260101_100000.json",
                &json!({
                    "saved_at": "2026-01-01T10:00:00",
                    "elapsed_seconds": 60,
                    "gold_picked": 0,
                    "items_value": 0,
                    "total": 0,
                    "per_hour": 0,
                    "items_count": 2,
                    "unknown_items": 0,
                    "location": "Пещеры",
                    "items": {"Морион": 2},
                    "unknown": {},
                    "event_log": []
                }),
            )
            .unwrap();
        let result = engine
            .router_apply("get_analytics", &json!({"days": 0, "group": ""}))
            .unwrap();
        assert_eq!(result["sessions"], 1);
        assert_eq!(
            result["items"],
            json!([["Морион", 2, 0]]),
            "старая сессия без журнала: количество есть, вклад 0, текущий прайс не подставляется"
        );
        assert_eq!(result["items_value"], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_location_filter_covers_items_monsters_exp_and_prices_frozen() {
        let dir = temp_dir("analytics_location");
        std::fs::write(dir.join("prices.json"), json!({"Морион": 100}).to_string()).unwrap();
        let mut engine = engine_in(&dir);
        let payload = json!({
            "saved_at": "2026-12-20T10:00:00",
            "elapsed_seconds": 3600, "gold_picked": 1000, "items_value": 300, "total": 1300,
            "per_hour": 1300, "items_count": 3, "unknown_items": 0, "unknown_count": 0,
            "location": "Пещеры",
            "items": {"Морион": 3}, "unknown": {},
            "exp": 200, "exp_per_hour": 200,
            "kills": {"Кабан": 2, "Жук": 1},
            "location_stats": [
                {"location": "Пещеры", "seconds": 1800, "gold": 1000, "items_value": 200, "total": 1200,
                 "exp": 150, "kills": {"Кабан": 2}},
                {"location": "Шахты", "seconds": 1800, "gold": 0, "items_value": 100, "total": 100,
                 "exp": 50, "kills": {"Жук": 1}}
            ],
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 2, "price": 100, "total": 200, "location": "Пещеры", "time": "10:00:01"},
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100, "location": "Шахты", "time": "10:10:00"},
                {"type": "gold", "amount": 1000, "location": "Пещеры", "time": "10:20:00"}
            ]
        });
        engine
            .db
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .save_session("session_20261220_100000.json", &payload)
            .unwrap();

        let all = engine
            .router_apply("get_analytics", &json!({"days": 0, "group": "", "location": ""}))
            .unwrap();
        assert_eq!(all["sessions"], 1);
        assert_eq!(all["total"], 1300, "1000 золота + 300 трофеев");
        assert_eq!(all["gold"], 1000);
        assert_eq!(all["items_value"], 300);
        assert_eq!(all["seconds"], 3600);
        assert_eq!(all["per_hour"], 1300);
        assert_eq!(all["gold_per_hour"], 1000);
        assert_eq!(all["exp"], 200);
        assert_eq!(all["kills"], 3);
        assert_eq!(all["monsters"], json!([["Кабан", 2], ["Жук", 1]]));
        assert_eq!(all["items"], json!([["Морион", 3, 300]]));
        assert_eq!(all["locations"].as_array().unwrap().len(), 2);
        assert_eq!(all["locations"][0]["location"], "Пещеры");
        assert_eq!(all["locations"][0]["total"], 1200);
        assert_eq!(all["locations"][1]["location"], "Шахты");

        let pesh = engine
            .router_apply("get_analytics", &json!({"days": 0, "location": "Пещеры"}))
            .unwrap();
        assert_eq!(pesh["sessions"], 1);
        assert_eq!(pesh["total"], 1200);
        assert_eq!(pesh["gold"], 1000);
        assert_eq!(pesh["items_value"], 200);
        assert_eq!(pesh["seconds"], 1800);
        assert_eq!(pesh["exp"], 150);
        assert_eq!(pesh["kills"], 2);
        assert_eq!(pesh["monsters"], json!([["Кабан", 2]]));
        assert_eq!(pesh["items"], json!([["Морион", 2, 200]]), "фильтр локации покрывает трофеи");
        assert_eq!(pesh["locations"], json!([{
            "location": "Пещеры", "seconds": 1800, "total": 1200, "gold": 1000,
            "items_value": 200, "per_hour": 2400
        }]));

        // Отдельная локация внутри сессии: items_value=100, учитывается по своей строке.
        let shah = engine
            .router_apply("get_analytics", &json!({"days": 0, "location": "Шахты"}))
            .unwrap();
        assert_eq!(shah["sessions"], 1);
        assert_eq!(shah["total"], 100);
        assert_eq!(shah["items_value"], 100);
        assert_eq!(shah["seconds"], 1800);
        assert_eq!(shah["exp"], 50);
        assert_eq!(shah["kills"], 1);
        assert_eq!(shah["monsters"], json!([["Жук", 1]]));
        assert_eq!(shah["items"], json!([["Морион", 1, 100]]));

        let other = engine
            .router_apply("get_analytics", &json!({"days": 0, "location": "Другая"}))
            .unwrap();
        assert_eq!(other["sessions"], 0);
        assert_eq!(other["items"], json!([]));
        assert_eq!(other["monsters"], json!([]));

        // Изменение прайса не пересчитывает сохранённые факты сессии.
        engine.book.add("Морион", 777);
        let again = engine
            .router_apply("get_analytics", &json!({"days": 0, "location": "Пещеры"}))
            .unwrap();
        assert_eq!(again["items"], json!([["Морион", 2, 200]]));
        let records = engine.db.as_ref().unwrap().lock().unwrap().analytics_sessions();
        let pesh_items: i64 = records[0]
            .items
            .iter()
            .filter(|i| i.location == "Пещеры")
            .map(|i| i.value)
            .sum();
        assert_eq!(pesh_items, 200);
        assert!(records[0].items.iter().all(|i| i.price == Some(100)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_reads_all_sessions_without_500_cap() {
        let dir = temp_dir("analytics_505");
        let mut engine = engine_in(&dir);
        {
            let db = engine.db.as_ref().unwrap();
            let mut guard = db.lock().unwrap();
            for i in 0..505 {
                let day = 1 + (i % 28);
                let saved_at = format!("2026-11-{:02}T{:02}:00:00", day, i % 24);
                guard
                    .save_session(
                        &format!("session_202611{:02}_{:06}.json", day, i),
                        &json!({
                            "saved_at": saved_at, "elapsed_seconds": 60, "gold_picked": 1,
                            "items_value": 0, "total": 1, "per_hour": 60, "items_count": 0,
                            "unknown_items": 0, "unknown_count": 0, "location": "Пещеры",
                            "items": {}, "unknown": {}, "kills": {}, "exp": 0, "event_log": []
                        }),
                    )
                    .unwrap();
            }
        }
        let res = engine.router_apply("get_analytics", &json!({"days": 0})).unwrap();
        assert_eq!(res["sessions"], 505, "лимит 500 сессий больше не действует");
        assert_eq!(res["total"], 505);
        assert_eq!(res["gold"], 505);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_uses_full_facts_when_event_log_is_truncated_to_800() {
        let dir = temp_dir("analytics_events");
        let mut engine = engine_in(&dir);
        for _ in 0..900 {
            engine.stats.apply(&Event::Item(ItemEvent {
                name: "Морион".to_string(),
                raw_name: "Морион".to_string(),
                quantity: 1,
                unit_price: Some(10),
                total: 10,
                time: "10:00:00".to_string(),
                location: "Пещеры".to_string(),
                ratio: 1.0,
            }));
        }
        engine.handle_command(EngineCommand {
            name: "save".to_string(),
            data: json!({}),
            id: Some(1),
        });
        assert!(
            engine.store.analytics_sessions().is_empty(),
            "текущая автосохранённая сессия не в аналитике"
        );
        let payload = engine
            .db
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .load_session(&engine.store.current_file().to_string())
            .unwrap();
        assert_eq!(
            payload["event_log"].as_array().unwrap().len(),
            800,
            "payload по-прежнему обрезает журнал до 800"
        );
        // Завершаем сессию: она становится исторической и попадает в аналитику с полными фактами.
        engine.handle_command(EngineCommand {
            name: "reset".to_string(),
            data: json!({}),
            id: Some(2),
        });
        let res = engine.router_apply("get_analytics", &json!({"days": 0})).unwrap();
        assert_eq!(res["sessions"], 1);
        assert_eq!(res["items_value"], 9000);
        assert_eq!(res["items"], json!([["Морион", 900, 9000]]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn get_unknowns_shows_current_above_history() {
        let dir = temp_dir("get_unknowns");
        let mut engine = engine_in(&dir);
        {
            let db = engine.db.as_ref().unwrap();
            let mut guard = db.lock().unwrap();
            guard
                .save_session(
                    "session_20261201_100000.json",
                    &json!({
                        "saved_at": "2026-12-01T10:00:00", "elapsed_seconds": 60,
                        "gold_picked": 10, "items_value": 0, "total": 10, "per_hour": 600,
                        "items_count": 3, "unknown_items": 2, "unknown_count": 3,
                        "location": "Пещеры", "items": {}, "unknown": {"Шкура": 2, "Кость": 1},
                        "event_log": [
                            {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:01"},
                            {"type": "item_unknown", "name": "Кость", "quantity": 1, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:02"}
                        ]
                    }),
                )
                .unwrap();
            guard
                .save_session(
                    "session_20261210_100000.json",
                    &json!({
                        "saved_at": "2026-12-10T10:00:00", "elapsed_seconds": 60,
                        "gold_picked": 20, "items_value": 0, "total": 20, "per_hour": 1200,
                        "items_count": 3, "unknown_items": 1, "unknown_count": 3,
                        "location": "Шахты", "items": {}, "unknown": {"Шкура": 3},
                        "event_log": [
                            {"type": "item_unknown", "name": "Шкура", "quantity": 3, "price": null, "total": 0, "location": "Шахты", "time": "10:00:01"}
                        ]
                    }),
                )
                .unwrap();
        }
        // Текущая сессия: 4 Кости и 2 Шкуры (в сохранённую историю не попадают).
        for (name, qty) in [("Кость", 4), ("Шкура", 2)] {
            engine.stats.apply(&Event::Item(ItemEvent {
                name: name.to_string(),
                raw_name: name.to_string(),
                quantity: qty,
                unit_price: None,
                total: 0,
                time: "12:00:00".to_string(),
                location: "Пещеры".to_string(),
                ratio: 0.0,
            }));
        }
        // Текущая сессия сохраняется автосохранением/`save`, но в историю не входит.
        engine.handle_command(EngineCommand {
            name: "save".to_string(),
            data: json!({}),
            id: Some(1),
        });
        let res = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(res["current"], json!([["Кость", 4], ["Шкура", 2]]));
        assert_eq!(
            res["history"],
            json!([
                {"name": "Шкура", "qty": 5, "last_date": "2026-12-10 10:00", "sessions": 2},
                {"name": "Кость", "qty": 1, "last_date": "2026-12-01 10:00", "sessions": 1}
            ]),
            "текущая сессия не попадает в историю даже после сохранения"
        );
        let saved_file = engine.store.current_file().to_string();
        let stored = engine.db.as_ref().unwrap().lock().unwrap().load_session(&saved_file);
        assert!(stored.is_some(), "текущая сессия действительно записана в БД");
        // Мутация текущей сессии + повторное сохранение не меняют историю.
        engine
            .router_apply("remove_unknown", &json!({"name": "Кость"}))
            .unwrap();
        engine.handle_command(EngineCommand {
            name: "save".to_string(),
            data: json!({}),
            id: Some(2),
        });
        let res2 = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(res2["current"], json!([["Шкура", 2]]));
        assert_eq!(res2["history"], res["history"], "история сохранённых сессий не изменилась");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_unknown_with_history_clears_current_history_and_saved_sessions() {
        let dir = temp_dir("clear_unknown_history");
        let mut engine = engine_in(&dir);
        {
            let db = engine.db.as_ref().unwrap();
            let mut guard = db.lock().unwrap();
            guard
                .save_session(
                    "session_20261201_100000.json",
                    &json!({
                        "saved_at": "2026-12-01T10:00:00", "elapsed_seconds": 60,
                        "gold_picked": 10, "items_value": 0, "total": 10, "per_hour": 600,
                        "items_count": 3, "unknown_items": 2, "unknown_count": 3,
                        "location": "Пещеры", "items": {}, "unknown": {"Шкура": 2, "Кость": 1},
                        "event_log": [
                            {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:01"},
                            {"type": "item_unknown", "name": "Кость", "quantity": 1, "price": null, "total": 0, "location": "Пещеры", "time": "10:00:02"}
                        ]
                    }),
                )
                .unwrap();
        }
        let unknown_event = |name: &str, qty: i64| {
            Event::Item(ItemEvent {
                name: name.to_string(),
                raw_name: name.to_string(),
                quantity: qty,
                unit_price: None,
                total: 0,
                time: "12:00:00".to_string(),
                location: "Пещеры".to_string(),
                ratio: 0.0,
            })
        };
        engine.stats.apply(&unknown_event("Шкура", 2));
        engine.stats.apply(&unknown_event("Кость", 1));
        // Без флага history: чистится только текущая сессия, история остаётся (parity).
        let res = engine.router_apply("clear_unknown", &json!({})).unwrap();
        assert_eq!(res, json!({"cleared": 3}));
        let after = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(after["current"], json!([]));
        assert_eq!(
            after["history"],
            json!([
                {"name": "Шкура", "qty": 2, "last_date": "2026-12-01 10:00", "sessions": 1},
                {"name": "Кость", "qty": 1, "last_date": "2026-12-01 10:00", "sessions": 1}
            ]),
            "без history история неизвестных не трогается"
        );
        // С флагом history: чистится и текущая сессия, и история, и сохранённые сессии.
        engine.stats.apply(&unknown_event("Шкура", 4));
        let res = engine.router_apply("clear_unknown", &json!({"history": true})).unwrap();
        assert_eq!(res["cleared"], json!(4));
        assert_eq!(res["history_cleared"], json!(2), "2 строки session_unknowns");
        let after = engine.router_apply("get_unknowns", &json!({})).unwrap();
        assert_eq!(after["current"], json!([]));
        assert_eq!(after["history"], json!([]));
        let stored = engine
            .db
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .load_session("session_20261201_100000.json")
            .expect("сессия на месте");
        assert_eq!(stored["unknown"], json!({}), "payload.unknown очищен");
        assert_eq!(stored["unknown_items"], json!(0));
        assert_eq!(stored["unknown_count"], json!(0));
        assert_eq!(stored["items_count"], json!(0), "items_count пересчитан по известным предметам");
        let events = stored["event_log"].as_array().cloned().unwrap_or_default();
        assert!(
            events.iter().all(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown")),
            "события item_unknown удалены: {events:?}"
        );
        // Журнал текущей сессии тоже очищен от item_unknown — после сохранения
        // упоминания неизвестных не возвращаются.
        assert!(
            engine
                .stats
                .event_log
                .iter()
                .all(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown")),
            "в event_log текущей сессии не осталось item_unknown"
        );
        let current_file = engine.store.current_file().to_string();
        engine.handle_command(EngineCommand {
            name: "save".to_string(),
            data: json!({}),
            id: Some(7),
        });
        assert!(
            engine
                .db
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .load_session(&current_file)
                .is_none(),
            "сессия только с неизвестными после очистки считается пустой и не сохраняется"
        );
        // Повторная очистка безопасна.
        let res = engine.router_apply("clear_unknown", &json!({"history": true})).unwrap();
        assert_eq!(res, json!({"cleared": 0, "history_cleared": 0}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_location_with_zero_total_and_seconds_is_skipped() {
        let dir = temp_dir("analytics_zero_loc");
        let mut engine = engine_in(&dir);
        engine
            .db
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .save_session(
                "session_20261221_100000.json",
                &json!({
                    "saved_at": "2026-12-21T10:00:00", "elapsed_seconds": 60,
                    "gold_picked": 10, "items_value": 0, "total": 10, "per_hour": 600,
                    "items_count": 0, "unknown_items": 0, "unknown_count": 0,
                    "location": "Пещеры", "items": {}, "unknown": {},
                    "exp": 5, "exp_per_hour": 300, "kills": {"Волк": 1},
                    "location_stats": [
                        {"location": "Пещеры", "seconds": 60, "gold": 10, "items_value": 0, "total": 10},
                        {"location": "Лес", "seconds": 0, "gold": 0, "items_value": 0, "total": 0,
                         "exp": 5, "kills": {"Волк": 1}}
                    ],
                    "event_log": [{"type": "gold", "amount": 10, "location": "Пещеры", "time": "10:00:00"}]
                }),
            )
            .unwrap();
        let all = engine.router_apply("get_analytics", &json!({"days": 0})).unwrap();
        assert_eq!(all["sessions"], 1);
        assert_eq!(all["exp"], 5);
        assert_eq!(all["kills"], 1);
        let les = engine
            .router_apply("get_analytics", &json!({"days": 0, "location": "Лес"}))
            .unwrap();
        assert_eq!(les["sessions"], 0, "строка локации с total==0 && seconds==0 пропускается");
        assert_eq!(les["exp"], 0);
        assert_eq!(les["kills"], 0);
        assert_eq!(les["items"], json!([]));
        assert_eq!(les["monsters"], json!([]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fuzzy_max_distance_setting_controls_book_and_cache() {
        let dir = temp_dir("fuzzy_setting");
        std::fs::write(
            dir.join("prices.json"),
            json!({"Морион": 9900, "Ключ Каменный": 1500}).to_string(),
        )
        .unwrap();
        std::fs::write(dir.join("settings.json"), json!({"engine": {"fuzzy_threshold": 0.99}}).to_string()).unwrap();
        let mut engine = engine_in(&dir);
        assert_eq!(engine.book.max_distance, 2);
        assert_eq!(engine.book.resolve("Ключ Кмнный").canonical, "Ключ Каменный");

        engine
            .router_apply("set_settings", &json!({"values": {"engine": {"fuzzy_max_distance": 1}}}))
            .unwrap();
        assert_eq!(engine.book.max_distance, 1);
        assert_eq!(engine.book.resolve("Ключ Кмнный").source, "none", "кэш очищен, 2 правки не ловятся");
        assert_eq!(engine.book.resolve("Ключ Каменый").canonical, "Ключ Каменный");

        engine
            .router_apply("set_settings", &json!({"values": {"engine": {"fuzzy_max_distance": 0}}}))
            .unwrap();
        assert_eq!(engine.book.resolve("Ключ Каменый").source, "none");

        engine.router_apply("reset_settings", &json!({})).unwrap();
        assert_eq!(engine.book.max_distance, 2);
        assert_eq!(engine.book.threshold, 0.82);
        assert_eq!(engine.book.resolve("Ключ Кмнный").canonical, "Ключ Каменный");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_settings_restores_factory_capture_config() {
        let dir = temp_dir("reset_factory");
        std::fs::write(
            dir.join("settings.json"),
            json!({"wizard": {"done": true}}).to_string(),
        )
        .unwrap();
        std::fs::write(
            dir.join("prices.json"),
            json!({"Морион": 9900}).to_string(),
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        std::fs::write(dir.join("sessions").join("seed.json"), json!({"total": 123}).to_string())
            .unwrap();
        std::fs::write(
            dir.join("config.json"),
            json!({
                "game": {"window_title": "Другая игра", "client_size": [1920, 1080]},
                "regions": {"chat": {"rect": [0, 0, 10, 10], "client_size": [1920, 1080]}}
            })
            .to_string(),
        )
        .unwrap();
        let mut engine = engine_in(&dir);
        assert_eq!(engine.capture.as_json()["game"]["window_title"], "Другая игра");
        assert!(engine.settings.get_bool("wizard.done", false));

        engine.router_apply("reset_settings", &json!({})).unwrap();
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!(cfg["game"]["window_title"], "Royal Quest");
        assert!(cfg["regions"]["chat"].is_null());
        assert!(!engine.settings.get_bool("wizard.done", true), "мастер первого запуска возвращён");
        // Заводские настройки не трогают цены, сессии и БД.
        assert_eq!(engine.book.price_of("Морион"), Some(9900));
        assert!(dir.join("sessions").join("seed.json").is_file());
        assert!(dir.join("loottrack.db").is_file());
        // После сброса снова действует расширенный список мирных локаций.
        assert!(engine.settings.excluded_locations().contains("поле боя"));
        assert!(engine.settings.excluded_locations().contains("варлон"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_settings_excluded_locations_marks_customized() {
        let dir = temp_dir("excluded_customized");
        let mut engine = engine_in(&dir);
        // По умолчанию действует расширенный список мирных локаций.
        let defaults = engine.settings.excluded_locations();
        assert!(defaults.contains("поле боя"));
        assert!(defaults.contains("варлон"));
        assert!(defaults.contains("арена замка алнор"));
        assert!(!defaults.contains("адамант"));

        // Явно сохранённый список (даже совпавший со старым дефолтом из трёх
        // локаций) фиксируется флагом excluded_customized и не раскрывается.
        engine
            .router_apply(
                "set_settings",
                &json!({"values": {"engine": {"excluded_locations": ["Столица Варлон", "Аранта", "Башня Ксеноса"]}}}),
            )
            .unwrap();
        assert!(engine.settings.get_bool("engine.excluded_customized", false));
        let custom = engine.settings.excluded_locations();
        assert_eq!(custom.len(), 3);
        assert!(custom.contains("варлон"));
        assert!(!custom.contains("поле боя"));

        // Сброс к заводским снимает флаг и возвращает расширенный набор.
        engine.router_apply("reset_settings", &json!({})).unwrap();
        assert!(!engine.settings.get_bool("engine.excluded_customized", false));
        assert!(engine.settings.excluded_locations().contains("поле боя"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn get_price_suggestions_command_returns_similar_items() {
        let dir = temp_dir("suggestions");
        std::fs::write(
            dir.join("prices.json"),
            json!({"Морион": 9900, "Клык орка": 202, "Клык": 900, "Зеркальный осколок": 500, "Лен": 10})
                .to_string(),
        )
        .unwrap();
        let mut engine = engine_in(&dir);
        let res = engine
            .router_apply("get_price_suggestions", &json!({"name": "Зеркальный оскопок"}))
            .unwrap();
        let items = res["items"].as_array().unwrap();
        assert!(
            items.iter().any(|it| it[0] == "Зеркальный осколок" && it[1] == 500),
            "подсказка по OCR-ошибке: {items:?}"
        );
        let res = engine
            .router_apply("get_price_suggestions", &json!({"name": "Клык волка"}))
            .unwrap();
        let items = res["items"].as_array().unwrap();
        assert!(
            items.iter().any(|it| it[0] == "Клык" && it[1] == 900),
            "обратное вхождение подстроки («Клык волка» → «Клык»): {items:?}"
        );
        assert!(items.iter().any(|it| it[0] == "Клык орка"), "{items:?}");
        let res = engine
            .router_apply("get_price_suggestions", &json!({"name": "Морион", "limit": 1}))
            .unwrap();
        assert_eq!(res["items"], json!([["Морион", 9900]]));
        let res = engine
            .router_apply("get_price_suggestions", &json!({"name": "абракадабра"}))
            .unwrap();
        assert_eq!(res["items"], json!([]));
        let res = engine
            .router_apply("get_price_suggestions", &json!({"name": "Морион", "limit": 0}))
            .unwrap();
        assert_eq!(res["items"].as_array().unwrap().len(), 1, "limit снизу ограничен 1");
        let err = engine
            .router_apply("get_price_suggestions", &json!({"name": "  "}))
            .unwrap_err();
        assert!(err.0.contains("name"), "{err}");
        let err = engine
            .router_apply("get_price_suggestions", &json!({"name": "Морион", "limit": "abc"}))
            .unwrap_err();
        assert!(err.0.contains("limit"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_full_excludes_current_session_and_returns_all_tables() {
        let dir = temp_dir("analytics_full");
        let mut engine = engine_in(&dir);
        let hist_payload = json!({
            "saved_at": "2026-12-20T10:00:00", "elapsed_seconds": 1800, "gold_picked": 1000,
            "items_value": 200, "total": 1200, "per_hour": 2400, "items_count": 2,
            "unknown_items": 0, "unknown_count": 0, "location": "Пещеры",
            "items": {"Морион": 2}, "unknown": {}, "exp": 70, "exp_per_hour": 140,
            "kills": {"Кабан": 1},
            "location_stats": [{"location": "Пещеры", "seconds": 1800, "gold": 1000, "items_value": 200, "total": 1200}],
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 2, "price": 100, "total": 200, "location": "Пещеры", "time": "10:00:01"}
            ]
        });
        engine
            .db
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .save_session("session_20261220_100000.json", &hist_payload)
            .unwrap();
        // Текущая сессия: Шахты, золото 500, Клык орка 50.
        engine.stats.set_location("Шахты");
        engine.stats.apply(&Event::Gold(GoldEvent {
            amount: 500,
            time: "11:00:00".to_string(),
            location: "Шахты".to_string(),
        }));
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Клык орка".to_string(),
            raw_name: "Клык орка".to_string(),
            quantity: 1,
            unit_price: Some(50),
            total: 50,
            time: "11:00:01".to_string(),
            location: "Шахты".to_string(),
            ratio: 1.0,
        }));
        engine.handle_command(EngineCommand {
            name: "save".to_string(),
            data: json!({}),
            id: Some(1),
        });
        let current = engine.store.current_file().to_string();
        assert!(
            engine.db.as_ref().unwrap().lock().unwrap().load_session(&current).is_some(),
            "текущая сессия записана автосохранением"
        );
        let before = engine.router_apply("get_analytics_full", &json!({"days": 0})).unwrap();
        assert_eq!(before["overview"]["sessions"], 1, "текущая сессия не входит в аналитику");
        assert_eq!(before["overview"]["total"], 1200);
        assert_eq!(before["overview"]["items_qty"], 2);
        assert_eq!(before["overview"]["unique_items"], 1);
        assert_eq!(before["items"], json!([{"name": "Морион", "qty": 2, "value": 200}]));
        assert_eq!(before["items_totals"], json!({"qty": 2, "value": 200, "unique": 1}));
        assert_eq!(before["monsters"], json!([{"name": "Кабан", "qty": 1}]));
        assert_eq!(before["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(before["sessions"][0]["file"], "session_20261220_100000.json");
        assert_eq!(before["locations"][0]["location"], "Пещеры");
        assert!(before["location_options"].as_array().unwrap().iter().any(|v| v == "Пещеры"));
        // Встроенная аналитика панели тоже исключает текущую сессию.
        let legacy = engine.router_apply("get_analytics", &json!({"days": 0})).unwrap();
        assert_eq!(legacy["sessions"], 1);
        assert_eq!(legacy["total"], 1200);
        // Ошибки валидации общие с get_analytics.
        assert!(engine
            .router_apply("get_analytics_full", &json!({"group": "hour"}))
            .unwrap_err()
            .0
            .contains("group"));
        assert!(engine
            .router_apply("get_analytics_full", &json!({"days": "abc"}))
            .unwrap_err()
            .0
            .contains("days"));

        // Завершаем текущую сессию — она становится исторической.
        engine.handle_command(EngineCommand {
            name: "reset".to_string(),
            data: json!({}),
            id: Some(2),
        });
        let after = engine.router_apply("get_analytics_full", &json!({"days": 0})).unwrap();
        assert_eq!(after["overview"]["sessions"], 2);
        assert_eq!(after["overview"]["total"], 1750);
        assert_eq!(after["overview"]["gold"], 1500);
        assert_eq!(after["overview"]["items_value"], 250);
        assert_eq!(after["overview"]["items_qty"], 3);
        assert_eq!(after["overview"]["unique_items"], 2);
        assert_eq!(after["overview"]["exp"], 70);
        assert_eq!(after["overview"]["kills"], 1);
        assert_eq!(
            after["items"],
            json!([{"name": "Морион", "qty": 2, "value": 200}, {"name": "Клык орка", "qty": 1, "value": 50}])
        );
        assert_eq!(after["items_totals"], json!({"qty": 3, "value": 250, "unique": 2}));
        let sessions = after["sessions"].as_array().unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[1]["file"], "session_20261220_100000.json");
        assert_eq!(sessions[0]["location"], "Шахты");
        assert!(!after["buckets"].as_array().unwrap().is_empty());

        // Фильтр локации: только Пещеры (историческая сессия), без текущей с Шахтами.
        let pesh = engine
            .router_apply("get_analytics_full", &json!({"days": 0, "location": "Пещеры"}))
            .unwrap();
        assert_eq!(pesh["overview"]["sessions"], 1);
        assert_eq!(pesh["overview"]["total"], 1200);
        assert_eq!(pesh["overview"]["exp"], 70);
        assert_eq!(pesh["items"], json!([{"name": "Морион", "qty": 2, "value": 200}]));
        assert_eq!(pesh["monsters"], json!([{"name": "Кабан", "qty": 1}]));
        let shah = engine
            .router_apply("get_analytics_full", &json!({"days": 0, "location": "Шахты"}))
            .unwrap();
        assert_eq!(shah["overview"]["sessions"], 1);
        assert_eq!(shah["items"], json!([{"name": "Клык орка", "qty": 1, "value": 50}]));
        assert_eq!(shah["monsters"], json!([]));
        assert!(shah["location_options"].as_array().unwrap().iter().any(|v| v == "Пещеры"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_full_filters_full_tables_cap_and_excluded_locations() {
        let dir = temp_dir("analytics_full_tables");
        let mut engine = engine_in(&dir);
        let now = Local::now();
        let recent_saved = (now - Duration::days(2)).format("%Y-%m-%dT%H:%M:%S").to_string();
        let old_saved = (now - Duration::days(100)).format("%Y-%m-%dT%H:%M:%S").to_string();
        let mut items = Map::new();
        let mut events = Vec::new();
        let mut kills = Map::new();
        for i in 0..60 {
            let name = format!("Трофей {:02}", i);
            items.insert(name.clone(), json!(1));
            events.push(json!({
                "type": "item", "name": name, "quantity": 1, "price": 10, "total": 10,
                "location": "Пещеры", "time": "10:00:00"
            }));
            kills.insert(format!("Монстр {:02}", i), json!(1));
        }
        let recent = json!({
            "saved_at": recent_saved, "elapsed_seconds": 600, "gold_picked": 100,
            "items_value": 600, "total": 700, "per_hour": 4200, "items_count": 120,
            "unknown_items": 0, "unknown_count": 0, "location": "Пещеры",
            "items": items, "unknown": {}, "event_log": events, "exp": 600, "kills": kills,
            "location_stats": [{"location": "Пещеры", "seconds": 600, "gold": 100, "items_value": 600, "total": 700}]
        });
        let old = json!({
            "saved_at": old_saved, "elapsed_seconds": 60, "gold_picked": 50,
            "items_value": 0, "total": 50, "per_hour": 3000, "items_count": 0,
            "unknown_items": 0, "unknown_count": 0, "location": "Старая",
            "items": {}, "unknown": {}, "event_log": [], "kills": {},
            "location_stats": [{"location": "Старая", "seconds": 60, "gold": 50, "items_value": 0, "total": 50}]
        });
        {
            let db = engine.db.as_ref().unwrap();
            let mut guard = db.lock().unwrap();
            guard.save_session("session_20200101_100000.json", &old).unwrap();
            guard.save_session("session_20261220_100000.json", &recent).unwrap();
        }
        // Встроенная аналитика по-прежнему отдаёт только топ-50.
        let legacy = engine.router_apply("get_analytics", &json!({"days": 0})).unwrap();
        assert_eq!(legacy["items"].as_array().unwrap().len(), 50);
        assert_eq!(legacy["monsters"].as_array().unwrap().len(), 50);
        // Полные таблицы без top-50.
        let full = engine.router_apply("get_analytics_full", &json!({"days": 0})).unwrap();
        assert_eq!(full["overview"]["sessions"], 2);
        assert_eq!(full["overview"]["total"], 750);
        assert_eq!(full["overview"]["items_qty"], 60);
        assert_eq!(full["overview"]["unique_items"], 60);
        assert_eq!(full["items"].as_array().unwrap().len(), 60);
        assert_eq!(full["monsters"].as_array().unwrap().len(), 60);
        assert_eq!(full["items_totals"], json!({"qty": 60, "value": 600, "unique": 60}));
        assert_eq!(full["sessions"].as_array().unwrap().len(), 2);
        // Фильтр по дням: свежая сессия входит, старая (100 дней) — нет.
        let month = engine.router_apply("get_analytics_full", &json!({"days": 30})).unwrap();
        assert_eq!(month["overview"]["sessions"], 1);
        assert_eq!(month["overview"]["total"], 700);
        assert_eq!(month["items"].as_array().unwrap().len(), 60);
        assert_eq!(month["monsters"].as_array().unwrap().len(), 60);
        let day = engine.router_apply("get_analytics_full", &json!({"days": 1})).unwrap();
        assert_eq!(day["overview"]["sessions"], 0);
        // Лимит (cap) применяется к таблицам, итоги остаются полными; sessions — самые свежие.
        let capped = engine.compute_full_report(0, "", "", "", false, Some(1));
        assert_eq!(capped.sessions.len(), 1);
        assert_eq!(capped.sessions[0].location, "Пещеры");
        assert_eq!(capped.sessions_count, 2);
        assert_eq!(capped.items.len(), 1);
        assert_eq!(capped.monsters.len(), 1);
        assert_eq!(capped.locations.len(), 1);
        assert_eq!(capped.items_qty, 60);
        assert_eq!(capped.unique_items, 60);
        assert_eq!(capped.total, 750);
        // excluded_locations: «Пещеры» скрывается из таблицы локаций и списка опций.
        engine
            .router_apply("set_settings", &json!({"values": {"engine": {"excluded_locations": ["Пещеры"]}}}))
            .unwrap();
        let excluded = engine.router_apply("get_analytics_full", &json!({"days": 0})).unwrap();
        let loc_names: Vec<&str> = excluded["locations"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| l["location"].as_str())
            .collect();
        assert!(!loc_names.contains(&"Пещеры"), "{loc_names:?}");
        assert!(loc_names.contains(&"Старая"));
        let opts: Vec<&str> = excluded["location_options"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(!opts.contains(&"Пещеры"), "{opts:?}");
        assert!(opts.contains(&"Старая"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_today_period_filters_calendar_day() {
        let dir = temp_dir("analytics_today");
        let mut engine = engine_in(&dir);
        let now = Local::now().naive_local();
        let today_moment = now.date().and_hms_opt(0, 0, 10).unwrap();
        let yesterday_moment = (now.date() - Duration::days(1)).and_hms_opt(23, 59, 50).unwrap();
        let mk = |saved: NaiveDateTime, gold: i64, loc: &str| {
            json!({
                "saved_at": saved.format("%Y-%m-%dT%H:%M:%S").to_string(),
                "elapsed_seconds": 60, "gold_picked": gold, "items_value": 0, "total": gold,
                "per_hour": gold * 60, "items_count": 0, "unknown_items": 0, "unknown_count": 0,
                "location": loc, "items": {}, "unknown": {}, "event_log": [],
                "location_stats": [{"location": loc, "seconds": 60, "gold": gold, "items_value": 0, "total": gold}]
            })
        };
        {
            let db = engine.db.as_ref().unwrap();
            let mut guard = db.lock().unwrap();
            guard.save_session("session_20261227_235950.json", &mk(yesterday_moment, 200, "Старая")).unwrap();
            guard.save_session("session_20261228_000010.json", &mk(today_moment, 100, "Сегодня")).unwrap();
        }
        // «Сегодня» (today: true) — только календарный день с 00:00 (вчерашние 23:59:50 не входят).
        let today = engine
            .router_apply("get_analytics_full", &json!({"days": 0, "today": true}))
            .unwrap();
        assert_eq!(today["overview"]["sessions"], 1);
        assert_eq!(today["overview"]["total"], 100);
        assert_eq!(today["sessions"][0]["location"], json!("Сегодня"));
        // Без флага today — все сессии (как раньше).
        let all = engine.router_apply("get_analytics_full", &json!({"days": 0})).unwrap();
        assert_eq!(all["overview"]["sessions"], 2);
        assert_eq!(all["overview"]["total"], 300);
        // «24 часа» (days: 1) включает сегодняшнюю сессию.
        let day = engine.router_apply("get_analytics_full", &json!({"days": 1})).unwrap();
        let day_locs: Vec<&str> = day["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| s["location"].as_str())
            .collect();
        assert!(day_locs.contains(&"Сегодня"), "{day_locs:?}");
        // Старая get_analytics тоже понимает today.
        let legacy = engine.router_apply("get_analytics", &json!({"days": 0, "today": true})).unwrap();
        assert_eq!(legacy["sessions"], 1);
        assert_eq!(legacy["gold"], 100);
        // Экспорт с today: true — только сегодняшняя сессия.
        let res = engine
            .router_apply("export_analytics", &json!({"table": "sessions", "format": "json", "today": true}))
            .unwrap();
        let path = std::path::PathBuf::from(res["path"].as_str().unwrap());
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["rows"].as_array().unwrap().len(), 1);
        assert_eq!(doc["rows"][0]["location"], json!("Сегодня"));
        // Неверный тип today — ошибка с понятным текстом.
        let bad = engine.router_apply("get_analytics_full", &json!({"today": "yes"})).unwrap_err();
        assert!(bad.0.contains("today"), "{bad}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_analytics_csv_json_escaping_and_unique_names() {
        let dir = temp_dir("export_analytics");
        let mut engine = engine_in(&dir);
        let tricky = "Пещеры, \"восток\"\r\nряд 2";
        let payload = json!({
            "saved_at": "2026-12-20T10:00:00", "elapsed_seconds": 60, "gold_picked": 100,
            "items_value": 50, "total": 150, "per_hour": 9000, "items_count": 1,
            "unknown_items": 0, "unknown_count": 0, "location": tricky,
            "items": {"Клык, \"особый\"": 1}, "unknown": {}, "exp": 10, "kills": {"Кабан": 1},
            "location_stats": [{"location": tricky, "seconds": 60, "gold": 100, "items_value": 50, "total": 150}],
            "event_log": [
                {"type": "item", "name": "Клык, \"особый\"", "quantity": 1, "price": 50, "total": 50, "location": tricky, "time": "10:00:00"}
            ]
        });
        engine
            .db
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .save_session("session_20261220_100000.json", &payload)
            .unwrap();
        // CSV items: BOM, CRLF, экранирование кавычек/запятых.
        let res = engine
            .router_apply("export_analytics", &json!({"table": "items", "format": "csv"}))
            .unwrap();
        let path = std::path::PathBuf::from(res["path"].as_str().unwrap());
        assert!(path.is_file(), "файл экспорта создан: {}", path.display());
        assert!(path.starts_with(&dir));
        assert!(path.file_name().unwrap().to_string_lossy().starts_with("analytics_items_"));
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "UTF-8 BOM для Excel");
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert!(text.starts_with("name,qty,value\r\n"), "{text}");
        assert!(text.contains("\"Клык, \"\"особый\"\"\",1,50\r\n"), "{text}");
        // Повторный экспорт в ту же секунду получает уникальное имя.
        let res2 = engine
            .router_apply("export_analytics", &json!({"table": "items", "format": "csv"}))
            .unwrap();
        let path2 = std::path::PathBuf::from(res2["path"].as_str().unwrap());
        assert!(path2.is_file());
        assert_ne!(path, path2, "имена файлов экспорта уникальны");
        // JSON locations: экранирование и структура.
        let resj = engine
            .router_apply("export_analytics", &json!({"table": "locations", "format": "json"}))
            .unwrap();
        let pathj = std::path::PathBuf::from(resj["path"].as_str().unwrap());
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&pathj).unwrap()).unwrap();
        assert_eq!(doc["table"], "locations");
        assert_eq!(doc["days"], 0);
        assert_eq!(doc["location"], "");
        assert_eq!(doc["rows"][0]["location"], tricky);
        assert_eq!(doc["rows"][0]["total"], 150);
        // JSON — pretty-вывод (отступы и переводы строк).
        let raw_json = std::fs::read_to_string(&pathj).unwrap();
        assert!(raw_json.starts_with("{\n  \""), "pretty JSON: {raw_json:.40}");
        assert!(raw_json.contains("\n  \"rows\": [\n"), "pretty rows");
        // CSV locations: перевод строки и \r внутри поля — в кавычках, заголовок на месте.
        let resl = engine
            .router_apply("export_analytics", &json!({"table": "locations", "format": "csv"}))
            .unwrap();
        let pathl = std::path::PathBuf::from(resl["path"].as_str().unwrap());
        let textl = std::fs::read_to_string(&pathl).unwrap();
        assert!(
            textl.contains("location,seconds,gold,items_value,total,per_hour,exp,kills_total\r\n"),
            "{textl}"
        );
        assert!(
            textl.contains("\"Пещеры, \"\"восток\"\"\r\nряд 2\",60,100,50,150,"),
            "перевод строки в поле экранируется кавычками: {textl:?}"
        );
        // Overview CSV: metric,value и строки метрик.
        let resoc = engine
            .router_apply("export_analytics", &json!({"table": "overview", "format": "csv"}))
            .unwrap();
        let pathoc = std::path::PathBuf::from(resoc["path"].as_str().unwrap());
        let textoc = std::fs::read_to_string(&pathoc).unwrap();
        assert!(textoc.starts_with("\u{feff}metric,value\r\nsessions,1\r\ntotal,150\r\n"), "{textoc}");
        assert!(textoc.contains("items_qty,1\r\n"));
        // Monsters CSV: заголовок и строка.
        let resmc = engine
            .router_apply("export_analytics", &json!({"table": "monsters", "format": "csv"}))
            .unwrap();
        let pathmc = std::path::PathBuf::from(resmc["path"].as_str().unwrap());
        let textmc = std::fs::read_to_string(&pathmc).unwrap();
        assert!(textmc.starts_with("\u{feff}name,qty\r\nКабан,1\r\n"), "{textmc}");
        // Overview JSON: metric/value.
        let reso = engine
            .router_apply("export_analytics", &json!({"table": "overview", "format": "json"}))
            .unwrap();
        let patho = std::path::PathBuf::from(reso["path"].as_str().unwrap());
        let doco: Value = serde_json::from_str(&std::fs::read_to_string(&patho).unwrap()).unwrap();
        let rows = doco["rows"].as_array().unwrap();
        assert!(rows.iter().any(|r| r["metric"] == "sessions" && r["value"] == 1));
        assert!(rows.iter().any(|r| r["metric"] == "total" && r["value"] == 150));
        assert!(rows.iter().any(|r| r["metric"] == "items_qty" && r["value"] == 1));
        // CSV sessions: заголовок колонок.
        let ress = engine
            .router_apply("export_analytics", &json!({"table": "sessions", "format": "csv"}))
            .unwrap();
        let paths = std::path::PathBuf::from(ress["path"].as_str().unwrap());
        let texts = std::fs::read_to_string(&paths).unwrap();
        assert!(texts.starts_with('\u{feff}'), "BOM");
        assert!(
            texts.contains("date,location,character,duration_seconds,gold_picked,items_value,total,per_hour,exp,kills_total\r\n"),
            "{texts}"
        );
        // Monsters JSON.
        let resm = engine
            .router_apply("export_analytics", &json!({"table": "monsters", "format": "json"}))
            .unwrap();
        let pathm = std::path::PathBuf::from(resm["path"].as_str().unwrap());
        let docm: Value = serde_json::from_str(&std::fs::read_to_string(&pathm).unwrap()).unwrap();
        assert_eq!(docm["rows"], json!([{"name": "Кабан", "qty": 1}]));
        // Ошибки.
        let e1 = engine
            .router_apply("export_analytics", &json!({"table": "bad", "format": "csv"}))
            .unwrap_err();
        assert!(e1.0.starts_with("table: ожидается"), "{e1}");
        let e2 = engine
            .router_apply("export_analytics", &json!({"table": "items", "format": "xml"}))
            .unwrap_err();
        assert!(e2.0.starts_with("format: ожидается"), "{e2}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slot_price_commands_validate_and_resolve() {
        let dir = temp_dir("slots_cmds");
        let mut engine = engine_in(&dir);
        // Обычная цена — прежний формат ответа (без "slots").
        let res = engine.router_apply("set_price", &json!({"name": "Видящий истину", "price": 1000})).unwrap();
        assert_eq!(res, json!({"name": "Видящий истину", "price": 1000}));
        // Цена слота — отдельная строка «Имя (N слота)».
        let res = engine
            .router_apply("set_price", &json!({"name": "Видящий истину", "price": 2500, "slots": 2}))
            .unwrap();
        assert_eq!(res, json!({"name": "Видящий истину (2 слота)", "price": 2500, "slots": 2}));
        assert!(engine.router_apply("set_price", &json!({"name": "X", "price": 1, "slots": 4})).is_err());
        assert!(engine.router_apply("set_price", &json!({"name": "X", "price": 1, "slots": "abc"})).is_err());
        let list = engine.router_apply("get_prices", &json!({"query": "видящий", "limit": 50})).unwrap();
        assert_eq!(
            list["items"],
            json!([["Видящий истину (2 слота)", 2500], ["Видящий истину", 1000]])
        );
        // Слоты из суффикса имени.
        let res = engine
            .router_apply("set_price", &json!({"name": "Видящий истину (1 слот)", "price": 1500}))
            .unwrap();
        assert_eq!(res["name"], json!("Видящий истину (1 слот)"));
        // Подсказки: базовое имя, цена слота или fallback.
        let s2 = engine.router_apply("get_price_suggestions", &json!({"name": "Видящий", "slots": 2})).unwrap();
        assert_eq!(s2["items"], json!([["Видящий истину", 2500]]));
        let s3 = engine.router_apply("get_price_suggestions", &json!({"name": "Видящий", "slots": 3})).unwrap();
        assert_eq!(s3["items"], json!([["Видящий истину", 1000]]));
        let s_suffix = engine
            .router_apply("get_price_suggestions", &json!({"name": "Видящий истину (2 слота)"}))
            .unwrap();
        assert_eq!(s_suffix["items"], json!([["Видящий истину", 2500]]));
        // Удаление слотового варианта не трогает цену без слотов.
        let del = engine
            .router_apply("delete_price", &json!({"name": "Видящий истину (2 слота)"}))
            .unwrap();
        assert_eq!(del["deleted"], json!("Видящий истину (2 слота)"));
        assert_eq!(engine.book.price_of("Видящий истину (2 слота)"), Some(1000));
        assert!(engine.router_apply("delete_price", &json!({"name": "Видящий истину (2 слота)"})).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bind_price_command_keeps_slots_of_unknown() {
        let dir = temp_dir("bind_slots");
        let mut engine = engine_in(&dir);
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Новый клинок (2 слота)".into(),
            raw_name: "Новый клинок".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:00".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply(
                "bind_price",
                &json!({"raw": "Новый клинок (2 слота)", "canonical": "Новый клинок", "price": 5000}),
            )
            .unwrap();
        assert_eq!(res["qty"], json!(1));
        let snap = engine.stats.snapshot();
        assert_eq!(snap.items.get("Новый клинок (2 слота)"), Some(&1));
        assert!(snap.unknown.is_empty());

        // Ручной выбор слотов (1) перебивает суффикс неизвестного (2 слота).
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Цель (2 слота)".into(),
            raw_name: "Цель".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:01:00".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply(
                "bind_price",
                &json!({"raw": "Цель (2 слота)", "canonical": "Цель", "price": 700, "slots": 1}),
            )
            .unwrap();
        assert_eq!(res["qty"], json!(1));
        let snap = engine.stats.snapshot();
        assert_eq!(snap.items.get("Цель (1 слот)"), Some(&1));
        assert!(!snap.items.contains_key("Цель (2 слота)"));

        // Явный выбор «Без слотов» (slots: 0) перебивает суффикс неизвестного.
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Щит (2 слота)".into(),
            raw_name: "Щит".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:01:10".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply("bind_price", &json!({"raw": "Щит (2 слота)", "canonical": "Щит", "price": 300, "slots": 0}))
            .unwrap();
        assert_eq!(res["qty"], json!(1));
        let snap = engine.stats.snapshot();
        assert_eq!(snap.items.get("Щит"), Some(&1));
        assert!(!snap.items.contains_key("Щит (2 слота)"));

        // Без параметра slots сохраняется суффикс неизвестного.
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Клинок (2 слота)".into(),
            raw_name: "Клинок".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:01:20".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply("bind_price", &json!({"raw": "Клинок (2 слота)", "canonical": "Клинок", "price": 400}))
            .unwrap();
        assert_eq!(res["qty"], json!(1));
        assert_eq!(engine.stats.snapshot().items.get("Клинок (2 слота)"), Some(&1));

        // Без slots суффикс цели важнее суффикса неизвестного.
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Меч (2 слота)".into(),
            raw_name: "Меч".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:01:30".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        engine
            .router_apply("bind_price", &json!({"raw": "Меч (2 слота)", "canonical": "Меч (3 слота)", "price": 500}))
            .unwrap();
        assert_eq!(engine.stats.snapshot().items.get("Меч (3 слота)"), Some(&1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_alias_command_uses_manual_slots() {
        let dir = temp_dir("alias_slots");
        let mut engine = engine_in(&dir);
        engine.router_apply("set_price", &json!({"name": "Видящий истину", "price": 1000})).unwrap();
        engine
            .router_apply("set_price", &json!({"name": "Видящий истину", "price": 1500, "slots": 1}))
            .unwrap();
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Видищий истину".into(),
            raw_name: "Видищий истину".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:00".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply(
                "set_alias",
                &json!({"raw": "Видищий истину", "target": "Видящий истину", "slots": 1}),
            )
            .unwrap();
        assert_eq!(res["price"], json!(1500));
        assert_eq!(res["qty"], json!(1));
        let snap = engine.stats.snapshot();
        assert_eq!(snap.items.get("Видящий истину (1 слот)"), Some(&1));
        assert!(snap.unknown.is_empty());
        assert_eq!(engine.book.resolve_slots("Видищий истину", 1).price, Some(1500));

        // Явный выбор «Без слотов» (slots: 0) для неизвестного с суффиксом.
        engine.router_apply("set_price", &json!({"name": "Силовая пластина", "price": 300})).unwrap();
        engine
            .router_apply("set_price", &json!({"name": "Силовая пластина", "price": 450, "slots": 2}))
            .unwrap();
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Силовая пластина (2 слота)".into(),
            raw_name: "Силовая пластина".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:05".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply(
                "set_alias",
                &json!({"raw": "Силовая пластина (2 слота)", "target": "Силовая пластина", "slots": 0}),
            )
            .unwrap();
        assert_eq!(res["price"], json!(300));
        assert_eq!(res["qty"], json!(1));
        let snap = engine.stats.snapshot();
        assert_eq!(snap.items.get("Силовая пластина"), Some(&1));
        assert!(!snap.items.contains_key("Силовая пластина (2 слота)"));
        // Без slots — сохраняется суффикс неизвестного (цена 2 слотов = 450).
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Силовая пластина (2 слота)".into(),
            raw_name: "Силовая пластина".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:06".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let res = engine
            .router_apply("set_alias", &json!({"raw": "Силовая пластина (2 слота)", "target": "Силовая пластина"}))
            .unwrap();
        assert_eq!(res["price"], json!(450));
        assert_eq!(engine.stats.snapshot().items.get("Силовая пластина (2 слота)"), Some(&1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profiles_create_copy_switch_autosave_rename_delete() {
        let dir = temp_dir("profiles_e2e");
        std::fs::write(dir.join("prices.json"), json!({"Морион": 9900, "Клык орка": 50}).to_string()).unwrap();
        let mut engine = engine_in(&dir);
        assert_eq!(
            engine.router_apply("get_profiles", &json!({})).unwrap()["active_name"],
            json!("Феникс")
        );
        // Сессия в базовом профиле.
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Морион".into(),
            raw_name: "Морион".into(),
            quantity: 2,
            unit_price: Some(9900),
            total: 19800,
            time: "10:00:00".into(),
            location: "Пещеры".into(),
            ratio: 1.0,
        }));
        // Новый профиль: цены/синонимы копируются из базового, активный не меняется.
        let created = engine.router_apply("create_profile", &json!({"name": "Gelius"})).unwrap();
        let gel_id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["copied_prices"], json!(2));
        assert_eq!(engine.book.price_of("Морион"), Some(9900));
        assert_eq!(engine.profiles.active, "base");
        assert!(engine.router_apply("create_profile", &json!({"name": "gelius"})).is_err());
        // Переключение: автосохранение под базовым, новая сессия под Gelius.
        engine.stats.set_location("Пещеры");
        let sw = engine.router_apply("switch_profile", &json!({"id": gel_id})).unwrap();
        assert_eq!(sw["switched"], json!(true));
        assert_eq!(sw["saved"], json!(true));
        assert_eq!(engine.profiles.active, gel_id);
        assert_eq!(engine.stats.snapshot().total, 0);
        assert_eq!(engine.stats.location, "Пещеры", "локация не теряется при переключении профиля");
        {
            let base_db = crate::engine::store::Database::open(&dir.join("loottrack.db")).unwrap();
            let hist = base_db.history(10);
            assert_eq!(hist.len(), 1);
            let payload = base_db.load_session(hist[0]["file"].as_str().unwrap()).unwrap();
            assert_eq!(payload["profile"], json!("Феникс"));
            assert_eq!(payload["profile_id"], json!("base"));
        }
        // Цена в Gelius не влияет на базовый профиль.
        engine.router_apply("set_price", &json!({"name": "Морион", "price": 12000})).unwrap();
        assert_eq!(engine.book.price_of("Морион"), Some(12000));
        // Сессия Gelius с дропом → переключение обратно сохраняет её под Gelius.
        engine.stats.apply(&Event::Item(ItemEvent {
            name: "Морион".into(),
            raw_name: "Морион".into(),
            quantity: 1,
            unit_price: Some(12000),
            total: 12000,
            time: "11:00:00".into(),
            location: "Пещеры".into(),
            ratio: 1.0,
        }));
        let sw = engine.router_apply("switch_profile", &json!({"id": "base"})).unwrap();
        assert_eq!(sw["saved"], json!(true));
        assert_eq!(engine.book.price_of("Морион"), Some(9900));
        {
            let base_db = crate::engine::store::Database::open(&dir.join("loottrack.db")).unwrap();
            assert_eq!(base_db.history(10).len(), 1, "в базовом профиле только его сессия");
            let gel_db = crate::engine::store::Database::open(&engine.profiles.db_path(&gel_id)).unwrap();
            let hist = gel_db.history(10);
            assert_eq!(hist.len(), 1);
            let payload = gel_db.load_session(hist[0]["file"].as_str().unwrap()).unwrap();
            assert_eq!(payload["profile"], json!("Gelius"));
        }
        // Переименование базового профиля.
        let rn = engine.router_apply("rename_profile", &json!({"id": "base", "name": "Феникс 2"})).unwrap();
        assert_eq!(rn["active_name"], json!("Феникс 2"));
        // Удаление: базовый и активный нельзя; неактивный — можно, папка удаляется.
        assert!(engine.router_apply("delete_profile", &json!({"id": "base"})).is_err());
        engine.router_apply("switch_profile", &json!({"id": gel_id})).unwrap();
        assert!(engine.router_apply("delete_profile", &json!({"id": gel_id})).is_err());
        engine.router_apply("switch_profile", &json!({"id": "base"})).unwrap();
        let del = engine.router_apply("delete_profile", &json!({"id": gel_id})).unwrap();
        assert_eq!(del["deleted"], json!(gel_id));
        let names: Vec<String> = del["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, vec!["Феникс 2"]);
        assert!(!dir.join("profiles").join(&gel_id).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analytics_full_characters_filter_and_export() {
        let dir = temp_dir("analytics_chars");
        let mut engine = engine_in(&dir);
        let saved = |char: Option<&str>, file: &str, date: &str, gold: i64, seconds: i64, location: &str| {
            let mut p = json!({
                "saved_at": date, "elapsed_seconds": seconds, "gold_picked": gold,
                "items_value": 0, "total": gold, "per_hour": gold * 3600 / seconds.max(1),
                "items_count": 0, "unknown_items": 0, "unknown_count": 0, "location": location,
                "items": {}, "unknown": {}, "event_log": [],
                "location_stats": [{"location": location, "seconds": seconds, "gold": gold,
                    "items_value": 0, "total": gold}]
            });
            if let Some(c) = char {
                p["character"] = json!(c);
            }
            engine.db.as_ref().unwrap().lock().unwrap().save_session(file, &p).unwrap();
        };
        saved(Some("Кирилл"), "session_20261201_100000.json", "2026-12-01T10:00:00", 100, 60, "Пещеры");
        saved(Some("Кирилл"), "session_20261202_100000.json", "2026-12-02T10:00:00", 200, 120, "Пещеры");
        saved(Some("Альт"), "session_20261203_100000.json", "2026-12-03T10:00:00", 1000, 600, "Шахты");
        saved(None, "session_20261204_100000.json", "2026-12-04T10:00:00", 50, 30, "Шахты");

        let full = engine.router_apply("get_analytics_full", &json!({"days": 0})).unwrap();
        assert_eq!(full["character"], json!(""));
        assert_eq!(full["overview"]["sessions"], 4);
        assert_eq!(full["overview"]["total"], 1350);
        let chars = full["characters"].as_array().unwrap();
        assert_eq!(chars.len(), 3, "по персонажу на строку: {chars:?}");
        assert_eq!(chars[0]["character"], "Альт");
        assert_eq!(chars[0]["sessions"], 1);
        assert_eq!(chars[0]["total"], 1000);
        assert_eq!(chars[1]["character"], "Кирилл");
        assert_eq!(chars[1]["sessions"], 2);
        assert_eq!(chars[1]["total"], 300);
        assert_eq!(chars[1]["seconds"], 180);
        // «Неизвестно» в списке опций не попадает.
        assert_eq!(full["character_options"], json!(["Альт", "Кирилл"]));
        assert!(full["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["character"] == "Кирилл"));

        // Фильтр по персонажу: только его сессии и его строка в таблице.
        let kir = engine
            .router_apply("get_analytics_full", &json!({"days": 0, "character": "Кирилл"}))
            .unwrap();
        assert_eq!(kir["character"], "Кирилл");
        assert_eq!(kir["overview"]["sessions"], 2);
        assert_eq!(kir["overview"]["total"], 300);
        let chars = kir["characters"].as_array().unwrap();
        assert_eq!(chars.len(), 1);
        assert_eq!(chars[0]["character"], "Кирилл");
        assert_eq!(kir["character_options"], json!(["Альт", "Кирилл"]));
        let unknown = engine
            .router_apply("get_analytics_full", &json!({"days": 0, "character": "Неизвестно"}))
            .unwrap();
        assert_eq!(unknown["overview"]["sessions"], 1);
        assert_eq!(unknown["characters"][0]["character"], "Неизвестно");
        let none = engine
            .router_apply("get_analytics_full", &json!({"days": 0, "character": "НетТакого"}))
            .unwrap();
        assert_eq!(none["overview"]["sessions"], 0);

        // Легаси get_analytics поддерживает фильтр, но не меняет формат ответа.
        let legacy = engine
            .router_apply("get_analytics", &json!({"days": 0, "character": "Альт"}))
            .unwrap();
        assert_eq!(legacy["sessions"], 1);
        assert_eq!(legacy["total"], 1000);
        assert!(legacy.get("character").is_none());

        // Экспорт таблицы персонажей (CSV и JSON).
        let csv = engine
            .router_apply("export_analytics", &json!({"table": "characters", "format": "csv", "character": "Кирилл"}))
            .unwrap();
        let csv_text = std::fs::read_to_string(csv["path"].as_str().unwrap()).unwrap();
        assert!(
            csv_text.starts_with("\u{feff}character,sessions,seconds,gold,items_value,total,per_hour,exp,kills_total\r\n"),
            "{csv_text}"
        );
        assert!(csv_text.contains("\r\nКирилл,2,180,300,0,300,"), "{csv_text}");
        let js = engine
            .router_apply("export_analytics", &json!({"table": "characters", "format": "json"}))
            .unwrap();
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(js["path"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(doc["table"], "characters");
        assert_eq!(doc["rows"].as_array().unwrap().len(), 3);
        assert_eq!(doc["rows"][0]["character"], "Альт");

        // get_regions: ключ character только при заданной области ника.
        assert!(engine.router_apply("get_regions", &json!({})).unwrap().get("character").is_none());
        let region = crate::engine::capture::Region::new(10, 20, 210, 50);
        assert!(engine.capture.set_regions(
            Some(Region::new(1, 2, 300, 200)),
            Some(Region::new(4, 5, 160, 40)),
            None,
            Some(region),
            (1920, 1080),
        ));
        let regions = engine.router_apply("get_regions", &json!({})).unwrap();
        assert_eq!(regions["character"], json!([10, 20, 210, 50]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/engine/commands.rs =====
