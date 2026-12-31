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


<!-- Фокус 2: окно настроек (panel.rs, 6 вкладок), аналитика (analytics_window.rs), тема. Включённые файлы: ui-rune/src/panel.rs, ui-rune/src/analytics_window.rs, ui-rune/src/theme.rs, ui-rune/src/royal.rs -->


===== FILE: ui-rune/src/panel.rs (7110 lines, 315324 bytes) =====
//! Панель LootTrack: единое окно со всеми разделами (неизвестные трофеи,
//! цены, история сессий, текущая сессия, аналитика, настройки). Все правки
//! уходят движку командами v2 с `id`; ответы `result` возвращаются в
//! [`PanelState::apply_result`] и обновляют списки. Данные неизвестных и
//! текущей сессии берутся из снимка `stats` — движок сам присылает новый
//! снимок после любой мутации.

use std::collections::{BTreeMap, BTreeSet};

use rune::tok::TextStyle;
use rune::{Color, Cx, El, ScrollSpec, TextEdit, Tx, col, el, row, text, text_input};
use serde_json::{Value, json};

use crate::hud;
use crate::theme::Theme;

/// Единый размер окна панели для всех вкладок (включая «Текущую сессию» и
/// встроенную «Аналитику» — бывший размер окна аналитики 1160×780).
pub const WIDTH: f32 = 1160.0;
pub const HEIGHT: f32 = 780.0;

// Палитра нового UI (значения — линейный sRGB, как требует Rune Color):
// фон #0E1014, сайдбар #12151B, карточки #161B24, золото #F2C85C.
const BG: Color = Color { r: 0.0044, g: 0.0052, b: 0.0070, a: 1.0 };
const SIDEBAR: Color = Color { r: 0.0060, g: 0.0075, b: 0.0110, a: 1.0 };
const CARD: Color = Color { r: 0.0080, g: 0.0110, b: 0.0176, a: 1.0 };
const CARD_HI: Color = Color { r: 0.0130, g: 0.0185, b: 0.0319, a: 1.0 };
const INPUT: Color = Color { r: 0.0037, g: 0.0048, b: 0.0070, a: 1.0 };
const BORDER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.07 };
const BORDER_STRONG: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 };
const TEXT: Color = Color { r: 0.8388, g: 0.8714, b: 0.9387, a: 1.0 };
const DIM: Color = Color { r: 0.3140, g: 0.3613, b: 0.4508, a: 1.0 };
const FAINT: Color = Color { r: 0.1470, g: 0.1812, b: 0.2462, a: 1.0 };
const GOLD: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 1.0 };
const GOLD_HOVER: Color = Color { r: 1.0, g: 0.6867, b: 0.1845, a: 1.0 };
const GOLD_SOFT: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 0.14 };
const GOLD_BORDER: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 0.42 };
const GOLD_DARK: Color = Color { r: 0.0075, g: 0.0065, b: 0.0037, a: 1.0 };
const OK: Color = Color { r: 0.1070, g: 0.6308, b: 0.2705, a: 1.0 };
const OK_SOFT: Color = Color { r: 0.1070, g: 0.6308, b: 0.2705, a: 0.14 };
const OK_BORDER: Color = Color { r: 0.1070, g: 0.6308, b: 0.2705, a: 0.5 };
const DANGER: Color = Color { r: 0.8550, g: 0.1470, b: 0.1221, a: 1.0 };
const DANGER_SOFT: Color = Color { r: 0.8550, g: 0.1470, b: 0.1221, a: 0.14 };
const WARN: Color = Color { r: 0.7454, g: 0.3712, b: 0.0423, a: 1.0 };
const WARN_SOFT: Color = Color { r: 0.7454, g: 0.3712, b: 0.0423, a: 0.14 };
const BLUE: Color = Color { r: 0.1878, g: 0.4072, b: 0.9560, a: 1.0 };
const BLUE_SOFT: Color = Color { r: 0.1878, g: 0.4072, b: 0.9560, a: 0.14 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };

const TITLE: TextStyle = TextStyle::new(22.0, 700.0);
const SECTION: TextStyle = TextStyle::new(11.0, 700.0);
const BODY: TextStyle = TextStyle::new(13.5, 400.0);
const BTN: TextStyle = TextStyle::new(12.5, 600.0);
const SMALL: TextStyle = TextStyle::new(12.0, 400.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Unknown,
    Prices,
    History,
    /// Текущая сессия (или сохранённая, открытая кнопкой «Просмотр»).
    Session,
    Analytics,
    /// «Зал славы» — ники поддержавших (при пустом списке — заглушка «Здесь могли быть ВЫ»).
    HallOfFame,
    Settings,
    /// «Инфо» — «О программе» (тот же текст, что в окне info), отдельный раздел навигации.
    Info,
}

impl Default for Section {
    fn default() -> Self {
        Section::Unknown
    }
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::Unknown,
        Section::Prices,
        Section::History,
        Section::Session,
        Section::Analytics,
        Section::Settings,
        Section::Info,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Unknown => "Неизвестные",
            Section::Prices => "Цены",
            Section::History => "Сессии",
            Section::Session => "Текущая сессия",
            Section::Analytics => "Аналитика",
            Section::HallOfFame => "Зал славы",
            Section::Settings => "Настройки",
            Section::Info => "Инфо",
        }
    }
}

/// Вкладка раздела «Настройки» (новый UI: категории вместо «Основные/Расширенные»).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Capture,
    Alerts,
    Trophies,
    Profiles,
    Service,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 6] = [
        SettingsTab::General,
        SettingsTab::Capture,
        SettingsTab::Alerts,
        SettingsTab::Trophies,
        SettingsTab::Profiles,
        SettingsTab::Service,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SettingsTab::General => "general",
            SettingsTab::Capture => "capture",
            SettingsTab::Alerts => "alerts",
            SettingsTab::Trophies => "trophies",
            SettingsTab::Profiles => "profiles",
            SettingsTab::Service => "service",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::General => "Общее",
            SettingsTab::Capture => "Захват и OCR",
            SettingsTab::Alerts => "Оповещения",
            SettingsTab::Trophies => "Трофеи и цены",
            SettingsTab::Profiles => "Профили",
            SettingsTab::Service => "Сервис",
        }
    }
}

/// Строка списка профилей серверов (`get_profiles`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileRow {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub base: bool,
}

/// Подтверждение перед необратимым действием.
#[derive(Clone, PartialEq)]
pub enum ConfirmAction {
    ClearUnknown,
    ClearAliases,
    ResetSettings,
    DeletePrice(String),
    DeleteSession(String),
    ClearHistory,
    RemoveUnknown(String),
    /// Удалить профиль сервера: (id, имя) — для текста подтверждения.
    DeleteProfile(String, String),
}

/// Сортировка списка цен в разделе «Трофеи и цены».
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PriceSort {
    /// Порядок движка (по цене ↓).
    #[default]
    Default,
    PriceDesc,
    PriceAsc,
    NameAsc,
}

pub struct Confirm {
    pub question: String,
    pub action: ConfirmAction,
}

/// Строка истории неизвестных по сохранённым сессиям (`get_unknowns`).
#[derive(Debug, Clone, PartialEq)]
pub struct UnknownHistoryRow {
    pub name: String,
    pub qty: i64,
    pub last_date: String,
    pub sessions: i64,
}

pub struct SessionRow {
    pub file: String,
    pub date: String,
    pub total: i64,
    /// Разбираются для деталей сессии и колонок таблицы.
    #[allow(dead_code)]
    pub gold: i64,
    #[allow(dead_code)]
    pub items_value: i64,
    pub per_hour: i64,
    pub seconds: i64,
    pub location: String,
    pub character: String,
}

/// Строка таблицы предметов в окне сессии.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionItem {
    pub name: String,
    pub qty: i64,
    /// Цена за штуку; None — цены нет (неизвестный предмет/старый журнал).
    pub price: Option<i64>,
    /// Суммарная стоимость позиции; None — цены нет.
    pub total: Option<i64>,
}

/// Данные модального окна «Текущая сессия» / «Сохранённая сессия».
#[derive(Debug, Clone, PartialEq)]
pub struct SessionDetail {
    pub title: String,
    /// true — живая текущая сессия (обновляется из `stats`).
    pub current: bool,
    pub location: String,
    /// Ник персонажа («неизвестно»/пусто для старых сессий без ника).
    pub character: String,
    pub seconds: i64,
    pub total: i64,
    pub gold: i64,
    pub items_value: i64,
    pub items: Vec<SessionItem>,
    pub unknown: Vec<(String, i64)>,
    /// Опыт и опыт в час; None — в старой сохранённой сессии полей нет.
    pub exp: Option<i64>,
    pub exp_per_hour: Option<i64>,
    /// Убитые монстры (имя → количество), по убыванию количества; None — нет данных.
    pub kills: Option<Vec<(String, i64)>>,
}

impl SessionDetail {
    /// Сборка таблицы из снимка `stats` текущей сессии.
    pub fn from_stats(stats: &crate::protocol::Stats) -> Self {
        let values: BTreeMap<&str, i64> = stats
            .item_values_map
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect();
        let mut items: Vec<SessionItem> = stats
            .items_map
            .iter()
            .filter(|(_, qty)| *qty > 0)
            .map(|(name, qty)| {
                let total = values.get(name.as_str()).copied();
                let price = match total {
                    Some(value) if *qty > 0 => Some(value / *qty),
                    _ => None,
                };
                SessionItem {
                    name: name.clone(),
                    qty: *qty,
                    price,
                    total,
                }
            })
            .collect();
        sort_session_items(&mut items);
        let mut unknown: Vec<(String, i64)> = stats
            .unknown_map
            .iter()
            .filter(|(_, qty)| *qty > 0)
            .map(|(name, qty)| (name.clone(), *qty))
            .collect();
        unknown.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut kills: Vec<(String, i64)> = stats
            .kills
            .iter()
            .filter(|(_, qty)| *qty > 0)
            .map(|(name, qty)| (name.clone(), *qty))
            .collect();
        kills.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        SessionDetail {
            title: "Текущая сессия".to_string(),
            current: true,
            location: stats.location.clone(),
            character: stats.character.clone(),
            seconds: stats.elapsed,
            total: stats.total,
            gold: stats.gold,
            items_value: stats.items_value,
            items,
            unknown,
            exp: Some(stats.exp),
            exp_per_hour: Some(stats.exp_rate),
            kills: Some(kills),
        }
    }
}

fn sort_session_items(items: &mut [SessionItem]) {
    items.sort_by(|a, b| {
        b.total
            .unwrap_or(0)
            .cmp(&a.total.unwrap_or(0))
            .then(b.qty.cmp(&a.qty))
            .then(a.name.cmp(&b.name))
    });
}

fn saved_session_title(session: &Value) -> String {
    let date = session
        .get("saved_at")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.len() >= 16)
        .map(|s| s.chars().take(16).collect::<String>().replace('T', " "));
    match date {
        Some(date) => format!("Сохранённая сессия · {date}"),
        None => "Сохранённая сессия".to_string(),
    }
}

/// Разбор сохранённой сессии (`get_session`) в таблицу предметов и цен.
/// Количество берётся из `items`/`unknown`, суммы — из `event_log` (тип
/// `item`); старые сессии без журнала показывают позиции без цены.
pub fn session_detail_from_payload(session: &Value) -> Option<SessionDetail> {
    let obj = session.as_object()?;
    let int = |key: &str| obj.get(key).and_then(Value::as_i64).unwrap_or(0);
    let mut known: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut unknown_events: BTreeMap<String, i64> = BTreeMap::new();
    if let Some(events) = obj.get("event_log").and_then(Value::as_array) {
        for event in events {
            let Some(kind) = event.get("type").and_then(Value::as_str) else { continue };
            let Some(name) = event.get("name").and_then(Value::as_str) else { continue };
            if name.is_empty() {
                continue;
            }
            let qty = event.get("quantity").and_then(Value::as_i64).unwrap_or(0);
            match kind {
                "item" => {
                    let total = event.get("total").and_then(Value::as_i64).unwrap_or(0);
                    let entry = known.entry(name.to_string()).or_insert((0, 0));
                    entry.0 += qty;
                    entry.1 += total;
                }
                "item_unknown" => {
                    *unknown_events.entry(name.to_string()).or_insert(0) += qty;
                }
                _ => {}
            }
        }
    }
    let mut items: Vec<SessionItem> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    if let Some(counts) = obj.get("items").and_then(Value::as_object) {
        for (name, qty_value) in counts {
            let qty = qty_value.as_i64().unwrap_or(0);
            if name.is_empty() || qty <= 0 {
                continue;
            }
            seen.push(name.clone());
            let (ev_qty, ev_total) = known.get(name).copied().unwrap_or((0, 0));
            let price = if ev_qty > 0 { Some(ev_total / ev_qty) } else { None };
            let total = if ev_qty > 0 { Some(ev_total) } else { None };
            items.push(SessionItem {
                name: name.clone(),
                qty,
                price,
                total,
            });
        }
    }
    // Если журнал содержит предмет, которого почему-то нет в `items` — не теряем.
    for (name, (ev_qty, ev_total)) in &known {
        if seen.contains(name) || *ev_qty <= 0 {
            continue;
        }
        items.push(SessionItem {
            name: name.clone(),
            qty: *ev_qty,
            price: Some(ev_total / ev_qty),
            total: Some(*ev_total),
        });
    }
    sort_session_items(&mut items);
    let mut unknown: Vec<(String, i64)> = Vec::new();
    let mut seen_unknown: Vec<String> = Vec::new();
    if let Some(counts) = obj.get("unknown").and_then(Value::as_object) {
        for (name, qty_value) in counts {
            let qty = qty_value.as_i64().unwrap_or(0);
            if name.is_empty() || qty <= 0 {
                continue;
            }
            seen_unknown.push(name.clone());
            unknown.push((name.clone(), qty));
        }
    }
    for (name, qty) in &unknown_events {
        if *qty > 0 && !seen_unknown.contains(name) {
            unknown.push((name.clone(), *qty));
        }
    }
    unknown.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let location = obj
        .get("location")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("неизвестно")
        .to_string();
    let character = obj
        .get("character")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "Неизвестно")
        .unwrap_or("")
        .to_string();
    let seconds = int("elapsed_seconds");
    let exp = obj.get("exp").and_then(Value::as_i64);
    let exp_per_hour = obj.get("exp_per_hour").and_then(Value::as_i64).or_else(|| {
        exp.map(|value| if seconds > 1 { (value as f64 / seconds as f64 * 3600.0) as i64 } else { 0 })
    });
    let kills = obj.get("kills").and_then(Value::as_object).map(|map| {
        let mut rows: Vec<(String, i64)> = map
            .iter()
            .filter_map(|(name, qty)| {
                let qty = qty.as_i64().unwrap_or(0);
                if name.is_empty() || qty <= 0 {
                    None
                } else {
                    Some((name.clone(), qty))
                }
            })
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        rows
    });
    Some(SessionDetail {
        title: saved_session_title(session),
        current: false,
        location,
        character,
        seconds,
        total: int("total"),
        gold: int("gold_picked"),
        items_value: int("items_value"),
        items,
        unknown,
        exp,
        exp_per_hour,
        kills,
    })
}

#[derive(Default)]
pub struct PanelState {
    pub section: Section,
    pub settings_tab: SettingsTab,
    pub status: String,
    pub error: String,
    /// id команд, ожидающих ответа `result` (имя нужно для разбора ответа).
    pub pending: Vec<(i64, String)>,
    pub confirm: Option<Confirm>,

    // Профили серверов.
    pub profiles: Vec<ProfileRow>,
    pub profiles_active: String,
    pub profiles_active_name: String,
    /// Открыта отдельная менюшка «Профили серверов» (модальное окно в настройках).
    pub profiles_open: bool,
    pub profile_new_name: TextEdit,
    /// Переименование профиля: (id, новое имя) или None.
    pub profile_rename: Option<(String, TextEdit)>,

    // Неизвестные.
    pub sel_unknown: Option<String>,
    pub unknown_target: TextEdit,
    pub unknown_price: TextEdit,
    /// Слоты выбранного неизвестного (0–3) для привязки цены.
    pub unknown_slots: i64,
    /// История неизвестных по сохранённым сессиям (`get_unknowns`).
    pub unknown_history: Vec<UnknownHistoryRow>,
    /// Похожие предметы из базы цен (`get_price_suggestions`) для выбранного неизвестного.
    pub unknown_suggestions: Vec<(String, i64)>,
    // Цены.
    pub price_query: TextEdit,
    pub price_name: TextEdit,
    pub price_value: TextEdit,
    /// Слоты в форме цены (0 — без слотов, 1–3 — вариант «Имя (N слота)»).
    pub price_slots: i64,
    /// Форма «Добавить или обновить цену» раскрыта.
    pub price_form_open: bool,
    pub price_rows: Vec<(String, i64)>,
    /// Сколько всего цен в базе и сколько показано в текущем ответе (`get_prices`).
    pub price_total: i64,
    pub price_shown: i64,
    pub price_sort: PriceSort,
    pub alias_rows: Vec<(String, String)>,
    // История и текущая сессия.
    pub session_rows: Vec<SessionRow>,
    /// Сессия на вкладке «Текущая сессия»: живая (current = true, обновляется
    /// на каждом снимке `stats`) или сохранённая (открыта «Просмотром»).
    pub session_view: Option<SessionDetail>,
    /// Нужно перечитать встроенную аналитику после успешной мутации
    /// (`delete_session`, `clear_history`, смена профиля) — обрабатывает `hud.rs`.
    pub analytics_stale: bool,
    // Настройки.
    pub cfg_interval: TextEdit,
    pub cfg_autosave: TextEdit,
    pub cfg_force_ocr: TextEdit,
    pub cfg_loc_scan: TextEdit,
    pub cfg_fuzzy: TextEdit,
    /// Допуск Левенштейна `engine.fuzzy_max_distance` (0–2).
    pub cfg_fuzzy_distance: TextEdit,
    pub cfg_ocr_lang: TextEdit,
    pub cfg_ocr_workers: TextEdit,
    /// Справочник ников персонажей для OCR (`engine.character_nicknames`) — каждая строка списка.
    pub character_nicknames: Vec<String>,
    /// Поле ввода нового ника в справочнике (Enter или «Добавить»).
    pub cfg_character_nicknames: TextEdit,
    /// Редактируемый ник в справочнике: (индекс, поле ввода).
    pub character_nick_edit: Option<(usize, TextEdit)>,
    /// Отмеченные мирные локации (имена в нижнем регистре).
    pub excluded_set: BTreeSet<String>,
    /// Поиск по названию в списке мирных локаций.
    pub excluded_filter: TextEdit,
    /// Список мирных локаций развёрнут в настройках.
    pub excluded_open: bool,
    pub cfg_card_sign_price: TextEdit,
    pub cfg_volume: TextEdit,
    /// Горячие клавиши (settings.hotkeys.pause/toggle/panel; по умолчанию F9/F10/F11).
    pub cfg_pause_key: TextEdit,
    pub cfg_toggle_key: TextEdit,
    pub cfg_panel_key: TextEdit,
    pub cfg_fx_threshold: TextEdit,
    pub cfg_fx_duration: TextEdit,
    pub cfg_fx_intensity: TextEdit,
    /// Масштаб карточки дропа, % (50–150) и смещение от центра/верха, px.
    pub cfg_fx_card_scale: TextEdit,
    pub cfg_fx_card_x: TextEdit,
    pub cfg_fx_card_y: TextEdit,
    /// Показывать ники поддержки при ценном дропе (`supporters.thanks`, по умолчанию да).
    pub cfg_supporters_thanks: bool,
    pub fx_monitor: usize,
    pub fx_monitors: Vec<String>,
    pub alert_tiers: Vec<(i64, String, String)>,
    pub sounds: Vec<String>,
    pub new_threshold: TextEdit,
    pub new_sound: TextEdit,
    pub new_animation: String,
    /// Открытый модальный выбор: "sound" или "animation".
    pub picker: Option<String>,
    pub picker_filter: TextEdit,
    /// Индекс редактируемого порога (None — добавление нового).
    pub tier_edit: Option<usize>,
    pub regions_text: String,
    pub regions_check: String,
    /// Заданы ли области захвата (для мастера первого запуска и плашки в настройках).
    pub has_chat: bool,
    pub has_location: bool,
    pub has_exp: bool,
    pub has_character: bool,
    /// «Окно · размер» из `get_regions` (подпись в мастере первого запуска).
    pub window_label: String,
    /// Результат последней проверки OCR по областям (мастер, шаг 3).
    pub check_done: bool,
    pub check_chat: String,
    pub check_location: String,
    pub check_exp: String,
    pub check_character: String,
    pub sound_preview: TextEdit,
    /// Учёт опыта/убийств (`engine.exp_enabled`); по умолчанию включён.
    pub cfg_exp_enabled: bool,
    /// Показ строк опыта на HUD (`engine.exp_hud`); при выключенном учёте false.
    pub cfg_exp_hud: bool,
    /// Шаг мастера первого запуска; 0 — выключен.
    pub wizard_step: u8,
    pub wizard_done: bool,
}

fn num(v: &str) -> i64 {
    let digits: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

fn float_num(v: &str) -> f64 {
    v.trim().parse().unwrap_or(0.0)
}

/// Форма слова для числа: 1 сессия, 2 сессии, 5 сессий.
fn plural_form(n: i64, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let n = n.abs();
    let tail = n % 100;
    if (11..=14).contains(&tail) {
        many
    } else {
        match n % 10 {
            1 => one,
            2..=4 => few,
            _ => many,
        }
    }
}

/// Число с правильной формой слова: «1 сессия», «2 сессии», «5 сессий».
fn plural(n: i64, one: &'static str, few: &'static str, many: &'static str) -> String {
    format!("{n} {}", plural_form(n, one, few, many))
}

/// Допуск Левенштейна из поля настроек: 0–2; пусто/нечисло/вне диапазона → 2.
fn fuzzy_distance_value(text: &str) -> i64 {
    match text.trim().parse::<i64>() {
        Ok(n) if (0..=2).contains(&n) => n,
        _ => 2,
    }
}

/// Список мирных локаций: через запятую, без пустых и повторов.
/// Нормализует поле «Экземпляры OCR» в значение settings.json: `"auto"`
/// (для пустого/некорректного/auto) или целое 1..5.
fn ocr_workers_value(text: &str) -> Value {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return json!("auto");
    }
    match trimmed.parse::<i64>() {
        Ok(n) if (1..=5).contains(&n) => json!(n),
        _ => json!("auto"),
    }
}

/// Пути, где может лежать `locations.db`: каталог данных/проекта, каталог exe,
/// текущий каталог и два родительских (для dev-запуска из `ui-rune`).
fn locations_db_candidates() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(guard) = crate::PATHS.lock() {
        if let Some((project, data)) = guard.as_ref() {
            out.push(std::path::Path::new(data).join("locations.db"));
            out.push(std::path::Path::new(project).join("locations.db"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("locations.db"));
        }
    }
    out.push(std::path::PathBuf::from("locations.db"));
    out.push(std::path::PathBuf::from("..").join("locations.db"));
    out.push(std::path::PathBuf::from("..").join("..").join("locations.db"));
    out
}

/// Справочник локаций из `locations.db` для списка «Мирные локации»:
/// группы «тип → названия» в удобном порядке. Кэшируется на процесс.
pub(crate) fn locations_catalog() -> &'static Vec<(String, Vec<String>)> {
    static CACHE: std::sync::OnceLock<Vec<(String, Vec<String>)>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        const ORDER: [&str; 10] = [
            "Столица",
            "Призыв",
            "Призыв,Ивент",
            "Малая",
            "Квестовая",
            "Квестовая,Ивент",
            "Ивент",
            "Обычная",
            "Подземелье",
            "PvP",
        ];
        for path in locations_db_candidates() {
            let Ok(conn) = rusqlite::Connection::open_with_flags(
                &path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            ) else {
                continue;
            };
            let Ok(mut stmt) = conn.prepare("SELECT name, types FROM locations ORDER BY name") else {
                continue;
            };
            let Ok(rows) = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            }) else {
                continue;
            };
            let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for row in rows.flatten() {
                groups.entry(row.1).or_default().push(row.0);
            }
            if groups.is_empty() {
                continue;
            }
            let mut ordered: Vec<(String, Vec<String>)> = Vec::new();
            for title in ORDER {
                if let Some(names) = groups.remove(title) {
                    ordered.push((title.to_string(), names));
                }
            }
            for (title, names) in groups {
                ordered.push((title, names));
            }
            return ordered;
        }
        Vec::new()
    })
}

/// Мирные локации для `set_settings`: имена из справочника в исходном регистре,
/// затем отмеченные имена, которых нет в справочнике (например, свой список).
fn excluded_locations_value(p: &PanelState) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (_, names) in locations_catalog() {
        for name in names {
            let key = name.to_lowercase();
            if p.excluded_set.contains(&key) && seen.insert(key) {
                out.push(name.clone());
            }
        }
    }
    for name in &p.excluded_set {
        if seen.insert(name.clone()) {
            out.push(name.clone());
        }
    }
    out
}

fn toggle_excluded(p: &mut PanelState, name: &str) {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        return;
    }
    if !p.excluded_set.remove(&key) {
        p.excluded_set.insert(key);
    }
}

fn location_check_row(group: &str, name: &str, checked: bool) -> El {
    let toggle = name.to_string();
    row()
        .key(format!("excluded-{}-{}", group.to_lowercase(), name.to_lowercase()))
        .label(name)
        .help(name)
        .role("checkbox")
        .checked(checked)
        .focusable(true)
        .w_full()
        .h(34.0)
        .items_center()
        .gap(8.0)
        .padding(7.0)
        .radius(8.0)
        .hover(BTN_HOVER)
        .on_press(move |s: &mut State| toggle_excluded(&mut s.panel, &toggle))
        .child(
            el()
                .w(18.0)
                .h(18.0)
                .radius(4.0)
                .fill(if checked { GOLD } else { Color { r: 0.0, g: 0.0, b: 0.0, a: 0.15 } })
                .border_gradient(
                    1.0,
                    if checked { GOLD } else { DIM },
                    if checked { GOLD } else { DIM },
                )
                .padding(if checked { 4.0 } else { 0.0 })
                .child(if checked {
                    el().w_full().h_full().radius(2.0).fill(BG)
                } else {
                    el()
                }),
        )
        .child(
            text(name.to_string())
                .font(BODY)
                .color(if checked { TEXT } else { DIM }),
        )
}

/// Карточка «Мирные локации»: все локации справочника с галочками (отмечено = мирная).
fn excluded_card(s: &State) -> El {
    let p = &s.panel;
    let catalog = locations_catalog();
    let total: usize = catalog.iter().map(|(_, names)| names.len()).sum();
    if total == 0 {
        return settings_card(
            "card-excluded",
            "МИРНЫЕ ЛОКАЦИИ",
            vec![text(
                "Справочник locations.db не найден рядом с приложением — список мирных локаций недоступен.",
            )
            .font(SECTION)
            .color(DIM)],
        );
    }
    let checked_total = catalog
        .iter()
        .flat_map(|(_, names)| names.iter())
        .filter(|name| p.excluded_set.contains(&name.to_lowercase()))
        .count();
    let filter = p.excluded_filter.text.trim().to_lowercase();
    let mut children: Vec<El> = Vec::new();
    children.push(
        text(format!(
            "Отмечено {checked_total} из {total}. Галочки применяются кнопкой «Сохранить настройки»."
        ))
        .font(SECTION)
        .color(DIM),
    );
    children.push(
        text("В мирных локациях чат не читается, время сессии стоит, и они не становятся локацией сохранённой сессии.")
            .font(SECTION)
            .color(DIM),
    );
    children.push(
        row()
            .key("excluded-toolbar")
            .w_full()
            .gap(8.0)
            .items_center()
            .child(
                small_btn(
                    "excluded-toggle",
                    if p.excluded_open { "Свернуть список" } else { "Настроить список" },
                    GOLD,
                )
                .help("Показать или скрыть список всех локаций с галочками «мирная»")
                .on_press(|s: &mut State| s.panel.excluded_open = !s.panel.excluded_open),
            )
            .child(text("Поиск:").font(SECTION).color(DIM))
            .child(
                field("excluded-filter-input", &p.excluded_filter, 280.0)
                    .on_edit(|s: &mut State| &mut s.panel.excluded_filter),
            )
            .child(el().grow(1.0))
            .child(
                small_btn("excluded-clear", "Снять все", DIM)
                    .help("Снять все галочки")
                    .on_press(|s: &mut State| s.panel.excluded_set.clear()),
            )
            .child(
                small_btn("excluded-recommended", "Рекомендуемые", GOLD)
                    .help("Отметить мирные локации по умолчанию: столицы, «Призыв», «Малая», «Квестовая», PvP-арены")
                    .on_press(|s: &mut State| {
                        s.panel.excluded_set =
                            loottrack_ui::engine::store::DEFAULT_EXCLUDED_LOCATIONS
                                .iter()
                                .map(|name| name.to_lowercase())
                                .collect();
                    }),
            ),
    );
    if !p.excluded_open && filter.is_empty() {
        return settings_card("card-excluded", "МИРНЫЕ ЛОКАЦИИ", children);
    }
    let mut shown = 0usize;
    let mut groups_el = col().key("excluded-groups").w_full().gap(16.0);
    for (title, names) in catalog {
        let visible: Vec<&String> = names
            .iter()
            .filter(|name| filter.is_empty() || name.to_lowercase().contains(&filter))
            .collect();
        if visible.is_empty() {
            continue;
        }
        shown += visible.len();
        let checked_in_group = visible
            .iter()
            .filter(|name| p.excluded_set.contains(&name.to_lowercase()))
            .count();
        let mut left = col().grow(1.0).gap(2.0);
        let mut right = col().grow(1.0).gap(2.0);
        for (i, name) in visible.iter().enumerate() {
            let item =
                location_check_row(title, name, p.excluded_set.contains(&name.to_lowercase()));
            if i % 2 == 0 {
                left = left.child(item);
            } else {
                right = right.child(item);
            }
        }
        groups_el = groups_el.child(
            col()
                .key(format!("excluded-group-{}", title))
                .w_full()
                .gap(2.0)
                .child(
                    row()
                        .key(format!("excluded-group-title-{}", title))
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(text(title.to_uppercase()).font(SECTION).color(GOLD))
                        .child(
                            text(format!("{checked_in_group} из {}", visible.len()))
                                .font(SECTION)
                                .color(DIM),
                        ),
                )
                .child(row().w_full().gap(16.0).child(left).child(right)),
        );
    }
    if shown == 0 {
        children.push(
            text(format!(
                "По запросу «{}» локаций не найдено.",
                p.excluded_filter.text.trim()
            ))
            .font(SECTION)
            .color(DIM),
        );
    } else {
        children.push(groups_el);
    }
    settings_card("card-excluded", "МИРНЫЕ ЛОКАЦИИ", children)
}

/// Отправка команды движку; id запоминается для разбора ответа.
pub fn request(s: &mut crate::hud::State, name: &str, data: Option<Value>) {
    match crate::send_cmd(name, data) {
        Some(id) => s.panel.pending.push((id, name.to_string())),
        None => s.panel.error = "движок не запущен".to_string(),
    }
}

/// «Открыть предметы» (кнопка HUD): открывает панель на вкладке «Текущая
/// сессия» по последнему снимку `stats` (обновляется на каждом `stats`).
pub fn open_current(s: &mut crate::hud::State) {
    s.panel.section = Section::Session;
    s.panel.error.clear();
    s.panel.status.clear();
    s.panel.confirm = None;
    s.panel.profiles_open = false;
    s.panel.profile_rename = None;
    s.panel.session_view = Some(SessionDetail::from_stats(&s.stats));
    crate::open_panel();
}

/// «Аналитика и история» (HUD/трей): открывает панель на вкладке «Аналитика»
/// и запрашивает свежие данные (окно аналитики встроено в панель).
pub fn open_analytics(s: &mut crate::hud::State) {
    s.panel.section = Section::Analytics;
    s.panel.error.clear();
    s.panel.status.clear();
    s.panel.confirm = None;
    s.panel.profiles_open = false;
    s.panel.profile_rename = None;
    s.panel.session_view = None;
    crate::analytics_window::request_refresh(s);
    crate::open_panel();
}

/// Переключение раздела: заодно запрашиваем свежие данные, если они нужны.
pub fn select(s: &mut crate::hud::State, section: Section) {
    s.panel.section = section;
    s.panel.error.clear();
    s.panel.status.clear();
    s.panel.confirm = None;
    s.panel.session_view = None;
    // Модалка профилей и форма переименования не должны висеть поверх другого раздела.
    s.panel.profiles_open = false;
    s.panel.profile_rename = None;
    if section == Section::Settings {
        s.panel.settings_tab = SettingsTab::General;
    }
    match section {
        Section::Prices => {
            let query = s.panel.price_query.text.clone();
            // Вся база: в ней уже сотни трофеев, поиск сузит список.
            request(s, "get_prices", Some(json!({ "query": query, "limit": 2000 })));
        }
        Section::History => {
            request(s, "get_sessions", None);
        }
        Section::Session => {
            // Вкладка «Текущая сессия» показывает живую сессию из снимка stats.
            s.panel.session_view = Some(SessionDetail::from_stats(&s.stats));
        }
        Section::Analytics => {
            // Встроенная аналитика: те же данные, что раньше грузило окно.
            crate::analytics_window::request_refresh(s);
        }
        Section::HallOfFame => {}
        Section::Info => {}
        Section::Settings => {
            request(s, "get_settings", None);
            request(s, "get_regions", None);
            request(s, "get_profiles", None);
        }
        Section::Unknown => {
            request(s, "get_unknowns", None);
        }
    }
}

/// Разбор ответа `get_prices`: (строки, всего в базе, показано).
fn parse_price_response(data: &Value) -> (Vec<(String, i64)>, i64, i64) {
    let rows = data
        .get("items")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let row = row.as_array()?;
                    let name = row.first()?.as_str()?;
                    let price = row.get(1).and_then(Value::as_i64).unwrap_or(0);
                    Some((name.to_string(), price))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let shown = data
        .get("shown")
        .and_then(Value::as_i64)
        .unwrap_or(rows.len() as i64);
    let total = data
        .get("total")
        .and_then(Value::as_i64)
        .unwrap_or(shown)
        .max(shown);
    (rows, total, shown)
}

/// Разбор ответа `get_price_suggestions`.
fn parse_price_suggestions(data: &Value) -> Vec<(String, i64)> {
    data.get("items")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let row = row.as_array()?;
                    let name = row.first()?.as_str()?;
                    if name.is_empty() {
                        return None;
                    }
                    let price = row.get(1).and_then(Value::as_i64).unwrap_or(0);
                    Some((name.to_string(), price))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Сортировка списка цен для отображения (не меняет данные движка).
fn sort_price_rows(rows: &[(String, i64)], sort: PriceSort) -> Vec<(String, i64)> {
    let mut out = rows.to_vec();
    match sort {
        PriceSort::Default => {}
        PriceSort::PriceDesc => out.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(a.0.to_lowercase().cmp(&b.0.to_lowercase()))
                .then(a.0.cmp(&b.0))
        }),
        PriceSort::PriceAsc => out.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then(a.0.to_lowercase().cmp(&b.0.to_lowercase()))
                .then(a.0.cmp(&b.0))
        }),
        PriceSort::NameAsc => out.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then(b.1.cmp(&a.1))
                .then(a.0.cmp(&b.0))
        }),
    }
    out
}

fn parse_session_rows(data: &Value) -> Vec<SessionRow> {
    data.get("history")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|entry| {
                    let obj = entry.as_object()?;
                    let field = |key: &str| obj.get(key).and_then(Value::as_i64).unwrap_or(0);
                    let str_field = |key: &str| {
                        obj.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
                    };
                    Some(SessionRow {
                        file: str_field("file"),
                        date: str_field("date"),
                        total: field("total"),
                        gold: field("gold_picked"),
                        items_value: field("items_value"),
                        per_hour: field("per_hour"),
                        seconds: field("duration_seconds"),
                        location: str_field("location"),
                        character: str_field("character"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_unknown_history(data: &Value) -> Vec<UnknownHistoryRow> {
    data.get("history")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let name = row.get("name").and_then(Value::as_str)?;
                    if name.is_empty() {
                        return None;
                    }
                    Some(UnknownHistoryRow {
                        name: name.to_string(),
                        qty: row.get("qty").and_then(Value::as_i64).unwrap_or(0),
                        last_date: row
                            .get("last_date")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        sessions: row.get("sessions").and_then(Value::as_i64).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Заполняет поля настроек из вложенного словаря `settings`.
fn apply_settings_fields(p: &mut PanelState, settings: &Value) {
    let engine = settings.get("engine");
    let field = |key: &str| {
        engine
            .and_then(|e| e.get(key))
            .and_then(Value::as_f64)
            .map(|v| v.to_string())
            .unwrap_or_default()
    };
    p.cfg_interval.text = field("interval");
    p.cfg_autosave.text = field("autosave_seconds");
    p.cfg_force_ocr.text = field("force_ocr_seconds");
    p.cfg_loc_scan.text = field("location_scan_seconds");
    p.cfg_fuzzy.text = field("fuzzy_threshold");
    p.cfg_fuzzy_distance.text = engine
        .and_then(|e| e.get("fuzzy_max_distance"))
        .and_then(Value::as_i64)
        .map(|v| v.to_string())
        .unwrap_or_else(|| "2".to_string());
    p.cfg_ocr_lang.text = engine
        .and_then(|e| e.get("ocr_lang"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    p.cfg_ocr_workers.text = match engine.and_then(|e| e.get("ocr_workers")) {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Number(value)) => value.to_string(),
        _ => "auto".to_string(),
    };
    let mut nicks: Vec<String> = Vec::new();
    if let Some(items) = engine
        .and_then(|e| e.get("character_nicknames"))
        .and_then(Value::as_array)
    {
        for item in items.iter().filter_map(Value::as_str) {
            let Some(nick) = loottrack_ui::engine::parser::clean_character(item) else {
                continue;
            };
            if !nicks.iter().any(|existing| {
                loottrack_ui::engine::parser::same_character(existing, &nick)
            }) {
                nicks.push(nick);
            }
            if nicks.len() >= CHARACTER_NICKNAMES_LIMIT {
                break;
            }
        }
    }
    p.character_nicknames = nicks;
    p.cfg_character_nicknames.text.clear();
    p.character_nick_edit = None;
    let raw_excluded: BTreeSet<String> = engine
        .and_then(|e| e.get("excluded_locations"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|name| name.trim().to_lowercase())
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    // Пока список не сохранён пользователем (нет `engine.excluded_customized`),
    // старый дефолт из трёх локаций показываем как расширенный набор мирных.
    let customized = engine
        .and_then(|e| e.get("excluded_customized"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let legacy_keys: BTreeSet<String> =
        loottrack_ui::engine::store::LEGACY_DEFAULT_EXCLUDED_LOCATIONS
            .iter()
            .map(|name| loottrack_ui::engine::store::excluded_key(name))
            .collect();
    let is_legacy_default = raw_excluded.len() == legacy_keys.len()
        && raw_excluded
            .iter()
            .all(|name| legacy_keys.contains(&loottrack_ui::engine::store::excluded_key(name)));
    p.excluded_set = if !customized && is_legacy_default {
        loottrack_ui::engine::store::DEFAULT_EXCLUDED_LOCATIONS
            .iter()
            .map(|name| name.to_lowercase())
            .collect()
    } else {
        raw_excluded
    };
    p.cfg_card_sign_price.text = hud::money(
        settings
            .get("cards")
            .and_then(|c| c.get("sign_price"))
            .and_then(Value::as_i64)
            .unwrap_or(50_000),
    );
    let volume = settings
        .get("alerts")
        .and_then(|a| a.get("volume"))
        .and_then(Value::as_f64)
        .unwrap_or(0.8);
    p.cfg_volume.text = format!("{:.0}", volume * 100.0);
    let hk = crate::hotkeys::Hotkeys::from_settings(settings);
    p.cfg_pause_key.text = crate::hotkeys::display_hotkey(&hk.pause);
    p.cfg_toggle_key.text = crate::hotkeys::display_hotkey(&hk.toggle);
    p.cfg_panel_key.text = crate::hotkeys::display_hotkey(&hk.panel);
    let fx = settings.get("fx");
    let fx_num = |key: &str, default: f64| {
        fx.and_then(|value| value.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(default)
    };
    p.cfg_fx_threshold.text = hud::money(fx_num("threshold", 0.0) as i64);
    p.cfg_fx_duration.text = format!("{:.1}", fx_num("duration_seconds", 2.2));
    p.cfg_fx_intensity.text = format!("{:.0}", fx_num("intensity", 1.0) * 100.0);
    p.cfg_fx_card_scale.text = format!("{:.0}", fx_num("card_scale", 1.0) * 100.0);
    p.cfg_fx_card_x.text = format!("{:.0}", fx_num("card_offset_x", 0.0));
    p.cfg_fx_card_y.text = format!("{:.0}", fx_num("card_offset_y", 0.0));
    p.cfg_supporters_thanks = settings
        .get("supporters")
        .and_then(|v| v.get("thanks"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    p.fx_monitor = fx
        .and_then(|value| value.get("monitor"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let exp_enabled = engine
        .and_then(|e| e.get("exp_enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let exp_hud = engine
        .and_then(|e| e.get("exp_hud"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    p.cfg_exp_enabled = exp_enabled;
    p.cfg_exp_hud = exp_enabled && exp_hud;
    p.fx_monitors = crate::monitor_labels();
    p.wizard_done = settings
        .get("wizard")
        .and_then(|value| value.get("done"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    p.alert_tiers = settings
        .get("alerts")
        .and_then(|a| a.get("tiers"))
        .and_then(Value::as_array)
        .map(|tiers| {
            tiers
                .iter()
                .map(|tier| {
                    (
                        tier.get("threshold").and_then(Value::as_i64).unwrap_or(0),
                        tier.get("sound").and_then(Value::as_str).unwrap_or_default().to_string(),
                        tier.get("animation").and_then(Value::as_str).unwrap_or("none").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
}

/// Пора ли автоматически открыть мастер первого запуска (нет чата/локации, мастер ещё не пройден).
fn should_auto_start_wizard(has_chat: bool, has_location: bool, wizard_done: bool, wizard_step: u8) -> bool {
    (!has_chat || !has_location) && !wizard_done && wizard_step == 0
}

fn apply_regions(p: &mut PanelState, data: &Value) {
    let title = data.get("window_title").and_then(Value::as_str).unwrap_or_default();
    let size = data
        .get("client_size")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|v| v.as_i64().unwrap_or(0).to_string())
                .collect::<Vec<_>>()
                .join("×")
        })
        .unwrap_or_default();
    let rect = |key: &str| {
        data.get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|v| v.as_i64().unwrap_or(0).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "не задана".to_string())
    };
    p.regions_text = format!(
        "окно: {title}\nразмер: {size}\nчат: {}\nлокация: {}\nопыт: {}\nник: {}",
        rect("chat"),
        rect("location"),
        rect("exp"),
        rect("character")
    );
    let has = |key: &str| data.get(key).map(|value| !value.is_null()).unwrap_or(false);
    p.has_chat = has("chat");
    p.has_location = has("location");
    p.has_exp = has("exp");
    p.has_character = has("character");
    p.window_label = if title.trim().is_empty() {
        String::new()
    } else if size.is_empty() || size == "0×0" {
        title.trim().to_string()
    } else {
        format!("{} · {size}", title.trim())
    };
    // Области обновились — прошлая проверка OCR устарела.
    p.check_done = false;
    p.regions_check.clear();
    p.check_chat.clear();
    p.check_location.clear();
    p.check_exp.clear();
    p.check_character.clear();
    if should_auto_start_wizard(p.has_chat, p.has_location, p.wizard_done, p.wizard_step) {
        // Областей нет — ведём пользователя по шагам, но не блокируем игру.
        p.wizard_step = 1;
        p.settings_tab = SettingsTab::General;
        p.section = Section::Settings;
        crate::open_panel();
    }
}

impl PanelState {
    /// Разбор ответа `result`: ошибка в строку статуса, данные — в списки раздела.
    pub fn apply_result(&mut self, id: i64, ok: bool, data: &Value, error: &str) {
        let cmd = self
            .pending
            .iter()
            .position(|(pid, _)| *pid == id)
            .map(|i| self.pending.remove(i).1)
            .unwrap_or_else(|| "команда".to_string());
        if !ok {
            self.status.clear();
            self.error = format!("{}: {error}", display_cmd(&cmd));
            return;
        }
        self.error.clear();
        let prev_status = self.status.clone();
        self.status = match cmd.as_str() {
            "set_price" => "цена сохранена".to_string(),
            "delete_price" => "цена удалена".to_string(),
            "get_prices_after_set" => "цена сохранена".to_string(),
            "get_prices_after_delete" => "цена удалена".to_string(),
            "bind_price" => "цена привязана".to_string(),
            "set_alias" => "синоним сохранён".to_string(),
            "clear_aliases" => "синонимы очищены".to_string(),
            "remove_unknown" => "трофей убран из неизвестных".to_string(),
            "clear_unknown" => "неизвестные очищены".to_string(),
            // Фоновое перечитывание истории после «Очистить всё» не затирает
            // статус «неизвестные и история очищены».
            "get_unknowns_after_clear" => prev_status,
            "set_settings" => "настройки сохранены".to_string(),
            "reset_settings" => "настройки сброшены".to_string(),
            "create_profile" => "профиль создан".to_string(),
            "rename_profile" => "профиль переименован".to_string(),
            "delete_profile" => "профиль удалён".to_string(),
            _ => String::new(),
        };
        match cmd.as_str() {
            "get_profiles" => self.apply_profiles_response(data),
            "create_profile" => {
                self.apply_profiles_response(data);
                self.profile_new_name.text.clear();
                if let Some(id) = data.get("id").and_then(Value::as_str) {
                    let name = data.get("name").and_then(Value::as_str).unwrap_or("");
                    let copied = data.get("copied_prices").and_then(Value::as_i64).unwrap_or(0);
                    self.status = format!("профиль «{name}» создан: скопировано цен {copied} ({id})");
                }
            }
            "rename_profile" => {
                self.apply_profiles_response(data);
                self.profile_rename = None;
            }
            "delete_profile" => {
                self.apply_profiles_response(data);
                // Возвращаемся в меню профилей с обновлённым списком, только если
                // пользователь всё ещё в «Настройках» (не ушёл в другой раздел).
                self.profiles_open = self.section == Section::Settings;
            }
            "switch_profile" => {
                self.apply_profiles_response(data);
                let switched = data.get("switched").and_then(Value::as_bool).unwrap_or(false);
                let saved = data.get("saved").and_then(Value::as_bool).unwrap_or(false);
                let name = data.get("name").and_then(Value::as_str).unwrap_or("");
                self.status = if !switched {
                    format!("профиль «{name}» уже активен")
                } else if saved {
                    format!("профиль «{name}»: сессия сохранена под старым, начата новая")
                } else {
                    format!("профиль «{name}»: начата новая сессия")
                };
                // Цены/неизвестные/аналитика теперь другие — текущие списки
                // перечитываются при следующем открытии раздела.
                self.price_rows.clear();
                self.price_total = 0;
                self.price_shown = 0;
                self.alias_rows.clear();
                self.unknown_history.clear();
                self.unknown_suggestions.clear();
                self.sel_unknown = None;
                self.unknown_target.text.clear();
                self.unknown_price.text.clear();
                self.unknown_slots = 0;
                self.session_rows.clear();
                if self.session_view.as_ref().is_some_and(|v| !v.current) {
                    self.session_view = None;
                }
                // Встроенная аналитика должна перечитаться под новый профиль.
                self.analytics_stale = true;
            }
            "clear_unknown" => {
                // Выбранный неизвестный и форма привязки больше не актуальны.
                self.sel_unknown = None;
                self.unknown_suggestions.clear();
                self.unknown_target.text.clear();
                self.unknown_price.text.clear();
                self.unknown_slots = 0;
                if data.get("history_cleared").is_some() {
                    self.unknown_history.clear();
                    self.status = "неизвестные и история очищены".to_string();
                }
                // Перечитываем историю неизвестных из движка (и после полной очистки тоже);
                // отдельное имя pending сохраняет статус после ответа.
                self.queue_follow_up("get_unknowns", "get_unknowns_after_clear", None);
            }
            "get_unknowns" | "get_unknowns_after_clear" => {
                self.unknown_history = parse_unknown_history(data)
            }
            "get_price_suggestions" => self.unknown_suggestions = parse_price_suggestions(data),
            "get_prices" | "get_prices_after_set" | "get_prices_after_delete" => {
                let (rows, total, shown) = parse_price_response(data);
                self.price_rows = rows;
                self.price_total = total;
                self.price_shown = shown;
            }
            "get_aliases" => {
                self.alias_rows = data
                    .get("aliases")
                    .and_then(Value::as_object)
                    .map(|obj| {
                        obj.iter()
                            .map(|(k, v)| {
                                (k.clone(), v.as_str().unwrap_or_default().to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "get_sessions" => self.session_rows = parse_session_rows(data),
            "get_session" => {
                self.session_view = data.get("session").and_then(session_detail_from_payload);
                // «Просмотр» открывает сохранённую сессию во вкладке «Текущая сессия».
                self.section = Section::Session;
                self.error.clear();
                self.status.clear();
                self.confirm = None;
            }
            "get_settings" => {
                if let Some(sounds) = data.get("sounds").and_then(Value::as_array) {
                    self.sounds = sounds
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                }
                if let Some(settings) = data.get("settings") {
                    apply_settings_fields(self, settings);
                }
            }
            "get_regions" => apply_regions(self, data),
            "pick_regions" => {
                // Picker сохранил области: сразу подтягиваем их в мастер.
                request_state(self, "get_regions");
            }
            "set_price" => {
                if let Some(name) = data.get("name").and_then(Value::as_str) {
                    let price = data.get("price").and_then(Value::as_i64).unwrap_or(0);
                    if !self.price_query.text.trim().is_empty() {
                        // Активный поиск: не вставляем строку вручную (она может не
                        // соответствовать запросу) — перечитываем список и счётчики.
                        self.queue_follow_up(
                            "get_prices",
                            "get_prices_after_set",
                            Some(json!({ "query": self.price_query.text, "limit": 2000 })),
                        );
                    } else {
                        let existed = self
                            .price_rows
                            .iter()
                            .any(|(existing, _)| existing.eq_ignore_ascii_case(name));
                        if let Some(row) = self
                            .price_rows
                            .iter_mut()
                            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
                        {
                            row.1 = price;
                        } else {
                            self.price_rows.insert(0, (name.to_string(), price));
                        }
                        if existed {
                            if self.price_total == 0 && self.price_shown > 0 {
                                self.price_total = self.price_shown;
                            }
                        } else {
                            self.price_total = self.price_total.max(0) + 1;
                            self.price_shown = self.price_rows.len() as i64;
                        }
                    }
                }
            }
            "delete_price" => {
                if let Some(name) = data.get("deleted").and_then(Value::as_str) {
                    let before = self.price_rows.len();
                    self.price_rows.retain(|(existing, _)| existing != name);
                    if self.price_rows.len() < before {
                        self.price_shown = self.price_rows.len() as i64;
                        self.price_total = (self.price_total - 1).max(0);
                    }
                    // Сверяем список и счётчики с движком после успешного удаления.
                    self.queue_follow_up(
                        "get_prices",
                        "get_prices_after_delete",
                        Some(json!({ "query": self.price_query.text, "limit": 2000 })),
                    );
                }
            }
            "delete_session" => {
                if data.get("deleted").and_then(Value::as_bool).unwrap_or(false) {
                    // Список сессий обновляем только после успешного удаления.
                    self.queue_follow_up("get_sessions", "get_sessions", None);
                    if self.session_view.as_ref().is_some_and(|v| !v.current) {
                        self.session_view = None;
                    }
                    // Удалённая сессия должна исчезнуть и из встроенной аналитики.
                    self.analytics_stale = true;
                }
            }
            "clear_history" => {
                self.queue_follow_up("get_sessions", "get_sessions", None);
                if self.session_view.as_ref().is_some_and(|v| !v.current) {
                    self.session_view = None;
                }
                self.analytics_stale = true;
            }
            "export_session" => {
                let path = data.get("path").and_then(Value::as_str).unwrap_or("");
                self.status = if path.is_empty() {
                    "сессия экспортирована".to_string()
                } else {
                    format!("сессия экспортирована: {path}")
                };
            }
            "check_regions" => {
                let chat = data
                    .get("chat")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" | ")
                    })
                    .unwrap_or_default();
                let location = data
                    .get("location")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let exp = data
                    .get("exp")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" | ")
                    })
                    .unwrap_or_default();
                let character = data
                    .get("character")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                self.regions_check = format!(
                    "чат: {}\nлокация: {}\nопыт: {}\nник: {}",
                    if chat.is_empty() { "пусто" } else { &chat },
                    if location.is_empty() { "пусто" } else { &location },
                    if exp.is_empty() { "пусто" } else { &exp },
                    if character.is_empty() { "пусто" } else { &character }
                );
                self.check_done = true;
                self.check_chat = chat;
                self.check_location = location;
                self.check_exp = exp;
                self.check_character = character;
            }
            "set_settings" | "reset_settings" => {
                if let Some(settings) = data.get("settings") {
                    apply_settings_fields(self, settings);
                }
                let threshold = num(&self.cfg_fx_threshold.text);
                let duration = float_num(&self.cfg_fx_duration.text) as f32;
                let intensity = (float_num(&self.cfg_fx_intensity.text) / 100.0) as f32;
                let card_scale = (float_num(&self.cfg_fx_card_scale.text) / 100.0).clamp(0.5, 1.5) as f32;
                let card_x = float_num(&self.cfg_fx_card_x.text).round().clamp(-2000.0, 2000.0) as f32;
                let card_y = float_num(&self.cfg_fx_card_y.text).round().clamp(-2000.0, 2000.0) as f32;
                crate::apply_fx_settings(
                    threshold,
                    duration,
                    intensity,
                    self.fx_monitor,
                    self.cfg_supporters_thanks,
                    card_scale,
                    card_x,
                    card_y,
                );
                if !self.wizard_done && self.wizard_step == 0 {
                    request_state(self, "get_regions");
                }
            }
            _ => {}
        }
    }

    /// Разбор ответа команд профилей (`get_profiles`/`create_profile`/…).
    fn apply_profiles_response(&mut self, data: &Value) {
        if let Some(arr) = data.get("profiles").and_then(Value::as_array) {
            self.profiles = arr
                .iter()
                .filter_map(|p| {
                    let id = p.get("id").and_then(Value::as_str)?.to_string();
                    let name = p.get("name").and_then(Value::as_str)?.to_string();
                    Some(ProfileRow {
                        id,
                        name,
                        active: p.get("active").and_then(Value::as_bool).unwrap_or(false),
                        base: p.get("base").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect();
        }
        if let Some(active) = data.get("active").and_then(Value::as_str) {
            self.profiles_active = active.to_string();
        }
        if let Some(name) = data.get("active_name").and_then(Value::as_str) {
            self.profiles_active_name = name.to_string();
        }
    }

    /// Кнопка подтверждения модалки.
    pub fn confirm_pressed(&mut self) {
        apply_confirm_state(self);
    }

    /// Отложенная команда после успешной мутации (с именем для статуса).
    /// Без движка молча пропускается: ошибка мутации/статус не затираются.
    fn queue_follow_up(&mut self, cmd: &str, pending_name: &str, data: Option<Value>) {
        if let Some(id) = crate::send_cmd(cmd, data) {
            self.pending.push((id, pending_name.to_string()));
        }
    }
}

/// Настоящее имя команды для текста ошибки: служебные отложенные запросы
/// `get_prices_after_*` — это та же команда `get_prices`.
fn display_cmd(cmd: &str) -> &str {
    match cmd {
        "get_prices_after_set" | "get_prices_after_delete" => "get_prices",
        "get_unknowns_after_clear" => "get_unknowns",
        other => other,
    }
}

/// Команда и данные, которые отправляет подтверждение модалки.
fn confirm_action_request(action: &ConfirmAction) -> (&'static str, Option<Value>) {
    match action {
        ConfirmAction::ClearUnknown => ("clear_unknown", Some(json!({ "history": true }))),
        ConfirmAction::ClearAliases => ("clear_aliases", None),
        ConfirmAction::ResetSettings => ("reset_settings", None),
        ConfirmAction::DeletePrice(name) => ("delete_price", Some(json!({ "name": name }))),
        ConfirmAction::DeleteSession(file) => ("delete_session", Some(json!({ "file": file }))),
        ConfirmAction::ClearHistory => ("clear_history", None),
        ConfirmAction::RemoveUnknown(name) => ("remove_unknown", Some(json!({ "name": name }))),
        ConfirmAction::DeleteProfile(id, _name) => ("delete_profile", Some(json!({ "id": id }))),
    }
}

fn apply_confirm_state(p: &mut PanelState) {
    let Some(action) = p.confirm.take().map(|c| c.action) else { return };
    let (name, data) = confirm_action_request(&action);
    // Обновление списков уходит только после успешного result мутации.
    request_state_data(p, name, data);
}

fn request_state(p: &mut PanelState, name: &str) {
    request_state_data(p, name, None);
}

fn request_state_data(p: &mut PanelState, name: &str, data: Option<Value>) {
    if let Some(id) = crate::send_cmd(name, data) {
        p.pending.push((id, name.to_string()));
    } else {
        p.error = "движок не запущен".to_string();
    }
}

/// Переключает тему HUD из настроек: сохраняет её, пересчитывает размер окна
/// HUD (у Glass и Royal Quest разная высота компактного окна: 402/466 и 446/510)
/// и отправляет тему движку.
fn apply_hud_theme(s: &mut State, theme: Theme) {
    s.theme = theme;
    crate::save_hud_theme(theme.name());
    crate::set_hud_size(s.theme, s.collapsed, s.scale, s.exp_hud);
}

fn btn(key: &str, label: &str, color: Color) -> El {
    let accent = color == GOLD;
    let (fill, hover, border) = if accent {
        (GOLD_SOFT, GOLD_SOFT, GOLD_BORDER)
    } else {
        (CARD, CARD_HI, BORDER_STRONG)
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
        .border_gradient(1.0, border, if accent { GOLD_BORDER } else { BORDER })
        .hover_fill(hover)
        .items_center()
        .child(text(label).font(BTN).color(color))
}

fn field(key: &str, edit: &TextEdit, width: f32) -> El {
    text_input(edit, BODY)
        .key(key)
        .single_line()
        .w(width)
        .h(36.0)
        .fill(INPUT)
        .radius(8.0)
        .padding(9.0)
        .border_gradient(1.0, BORDER, BORDER)
}

type State = crate::hud::State;

fn section_title(title: &str) -> El {
    text(title.to_string()).font(SECTION).color(FAINT)
}

fn empty_state(message: &str) -> El {
    col()
        .w_full()
        .padding(18.0)
        .items_center()
        .child(text(message.to_string()).font(BODY).color(DIM))
}

fn panel_card(key: &str, title: &str, children: Vec<El>) -> El {
    let mut card = col()
        .key(key)
        .w_full()
        .gap(12.0)
        .padding(18.0)
        .radius(14.0)
        .fill(CARD)
        .border_gradient(1.0, BORDER, BORDER)
        .child(section_title(title));
    for child in children {
        card.push_child(child);
    }
    card
}

/// Шапка таблицы: `None` — колонка растягивается, `Some(w)` — фиксированная ширина.
fn table_header(key: &str, cells: Vec<(&str, Option<f32>)>) -> El {
    let mut header = row().key(key).w_full().gap(8.0).padding(8.0);
    for (label, width) in cells {
        let cell = text(label.to_string()).font(SECTION).color(FAINT);
        header.push_child(match width {
            Some(w) => cell.w(w).justify_end(),
            None => cell.grow(1.0),
        });
    }
    header
}

fn small_btn(key: &str, label: &str, color: Color) -> El {
    btn(key, label, color).h(30.0).padding(9.0).radius(8.0)
}

/// Выбор неизвестного трофея: цель по умолчанию и запрос подсказок похожих
/// предметов из базы цен.
fn set_price_slots(s: &mut State, n: i64) {
    s.panel.price_slots = n.clamp(0, 3);
}

fn set_unknown_slots(s: &mut State, n: i64) {
    s.panel.unknown_slots = n.clamp(0, 3);
    if let Some(sel) = s.panel.sel_unknown.clone() {
        let (base, _) = crate::engine::store::parse_slot_key(&sel);
        let slots = s.panel.unknown_slots;
        request(s, "get_price_suggestions", Some(json!({ "name": base, "slots": slots })));
    }
}

/// Ряд выбора слотов (0 — без слотов, 1–3) для форм «Цены» и «Неизвестные».
fn slot_selector_row(key_prefix: &str, title: &str, current: i64, on_pick: fn(&mut State, i64)) -> El {
    let mut r = row()
        .key(format!("{key_prefix}-row"))
        .w_full()
        .gap(6.0)
        .items_center()
        .child(section_title(title));
    for n in 0..=3i64 {
        let label = match n {
            0 => "Без слотов",
            1 => "1 слот",
            2 => "2 слота",
            _ => "3 слота",
        };
        let key = format!("{key_prefix}-{n}");
        r = r.child(
            btn(&key, label, if current == n { GOLD } else { DIM })
                .help("Слоты предмета: 0 — без слотов, 1–3 — отдельный вариант «Имя (N слота)»")
                .on_press(move |s: &mut State| on_pick(s, n)),
        );
    }
    r
}

fn pick_unknown(s: &mut State, name: &str) {
    // Неизвестный со слотами приходит как «Имя (N слота)»: цель — базовое имя,
    // слоты подставляются в форму привязки (их можно поменять вручную).
    let (base, slots) = crate::engine::store::parse_slot_key(name);
    s.panel.sel_unknown = Some(name.to_string());
    s.panel.unknown_slots = slots;
    if s.panel.unknown_target.text.trim().is_empty() {
        s.panel.unknown_target.text = base.clone();
    }
    s.panel.unknown_suggestions.clear();
    request(s, "get_price_suggestions", Some(json!({ "name": base, "slots": slots })));
}

fn unknown_view(s: &State) -> El {
    let p = &s.panel;
    let mut root = col().key("unknown-section").gap(16.0);

    // Master-detail: слева список неизвестных текущей сессии, справа — привязка.
    let mut left = col().key("unknown-current").grow(1.0).gap(10.0);
    left = left
        .child(section_title("ТЕКУЩАЯ СЕССИЯ"))
        .child(
            text(format!(
                "Не опознано: {} шт · {}",
                s.stats.unknown_count,
                plural(s.stats.unknown_names, "наименование", "наименования", "наименований")
            ))
            .font(BODY)
            .color(TEXT)
            .key("unknown-current-count"),
        );
    if s.stats.unknown_map.is_empty() {
        left = left.child(empty_state("Текущих неизвестных нет — все трофеи распознаны"));
    }
    for (name, qty) in &s.stats.unknown_map {
        let name_pick = name.clone();
        let name_del = name.clone();
        let name_question = name.clone();
        left = left.child(
            row()
                .key(format!("unknown-row-{name}"))
                .w_full()
                .gap(10.0)
                .padding(8.0)
                .items_center()
                .radius(8.0)
                .fill(CARD)
                .child(text(format!("{name} ×{qty}")).font(BODY).color(TEXT).grow(1.0))
                .child(
                    small_btn(&format!("unknown-pick-{name}"), "Выбрать", GOLD)
                        .help("Открыть быструю привязку и подсказки похожих предметов")
                        .on_press(move |s: &mut State| pick_unknown(s, &name_pick)),
                )
                .child(
                    small_btn(&format!("unknown-del-{name}"), "Убрать", DANGER)
                        .help("Убрать трофей из неизвестных текущей сессии (с подтверждением)")
                        .on_press(move |s: &mut State| {
                            s.panel.confirm = Some(Confirm {
                                question: format!(
                                    "Убрать «{name_question}» из неизвестных текущей сессии?"
                                ),
                                action: ConfirmAction::RemoveUnknown(name_del.clone()),
                            });
                        }),
                ),
        );
    }
    left = left.child(
        row().w_full().gap(10.0).child(
            btn("unknown-clear", "Очистить все", DANGER)
                .help("Очистить все неизвестные: текущую сессию, историю и упоминания в сохранённых сессиях (с подтверждением)")
                .on_press(|s: &mut State| {
                    s.panel.confirm = Some(Confirm {
                        question: "Очистить все неизвестные — текущую сессию и историю неизвестных? Упоминания в сохранённых сессиях тоже будут убраны.".to_string(),
                        action: ConfirmAction::ClearUnknown,
                    });
                }),
        ),
    );

    let mut right = col().key("unknown-detail").w(400.0).gap(10.0);
    if let Some(sel) = p.sel_unknown.clone() {
        let mut bind = col()
            .key("unknown-bind")
            .w_full()
            .gap(10.0)
            .padding(14.0)
            .radius(12.0)
            .fill(CARD)
            .border_gradient(
                1.0,
                Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
                Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            )
            .child(text(format!("Выбрано: {sel}")).font(BODY).color(GOLD))
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(section_title("Цель"))
                    .child(
                        field("unknown-target", &p.unknown_target, 280.0)
                            .on_edit(|s: &mut State| &mut s.panel.unknown_target),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(section_title("Цена"))
                    .child(field("unknown-price", &p.unknown_price, 160.0).on_edit(|s: &mut State| {
                        hud::format_money_input(&mut s.panel.unknown_price);
                        &mut s.panel.unknown_price
                    })),
            )
            .child(slot_selector_row("unknown-slot", "СЛОТЫ", p.unknown_slots, set_unknown_slots))
            .child(
                row()
                    .gap(10.0)
                    .child(
                        btn("unknown-bind-price", "Привязать цену", OK)
                            .help("Назначить цену и превратить трофей в опознанный")
                            .on_press({
                                let sel = sel.clone();
                                move |s: &mut State| {
                                    let target = s.panel.unknown_target.text.trim();
                                    // Пустая цель = привязать цену к самому трофею.
                                    let canonical = if target.is_empty() {
                                        sel.clone()
                                    } else {
                                        target.to_string()
                                    };
                                    request(
                                        s,
                                        "bind_price",
                                        Some(json!({
                                            "raw": sel.clone(),
                                            "canonical": canonical,
                                            "price": num(&s.panel.unknown_price.text),
                                            "slots": s.panel.unknown_slots,
                                        })),
                                    );
                                }
                            }),
                    )
                    .child(
                        btn("unknown-alias", "Синоним в базу", OK)
                            .help("Запомнить написание как синоним существующего предмета")
                            .on_press({
                                let sel = sel.clone();
                                move |s: &mut State| {
                                    request(
                                        s,
                                        "set_alias",
                                        Some(json!({
                                            "raw": sel,
                                            "target": s.panel.unknown_target.text.trim(),
                                            "slots": s.panel.unknown_slots,
                                        })),
                                    )
                                }
                            }),
                    )
                    .child(
                        btn("unknown-unpick", "Снять выбор", DIM).on_press(|s: &mut State| {
                            s.panel.sel_unknown = None;
                            s.panel.unknown_slots = 0;
                            s.panel.unknown_suggestions.clear();
                        }),
                    ),
            );
        bind = bind.child(section_title("ПОХОЖИЕ В БАЗЕ ЦЕН"));
        if p.unknown_suggestions.is_empty() {
            bind = bind.child(
                text("Похожих предметов не найдено — введите цель вручную")
                    .font(SECTION)
                    .color(DIM),
            );
        } else {
            let mut list = col().key("unknown-suggestions").gap(6.0).w_full();
            for (i, (name, price)) in p.unknown_suggestions.iter().enumerate() {
                let name_click = name.clone();
                let price_click = *price;
                list.push_child(
                    btn(
                        &format!("unknown-suggest-{i}"),
                        &format!("{name} — {}", hud::money(*price)),
                        TEXT,
                    )
                    .help("Подставить имя и цену в форму привязки")
                    .on_press(move |s: &mut State| {
                        s.panel.unknown_target.text = name_click.clone();
                        if price_click > 0 {
                            s.panel.unknown_price.text = hud::money(price_click);
                        }
                    }),
                );
            }
            bind = bind.child(list);
        }
        right = right.child(bind);
    } else {
        right = right.child(panel_card(
            "unknown-hint",
            "ПРИВЯЗКА",
            vec![
                text("Выберите предмет слева или из истории ниже —")
                    .font(SECTION)
                    .color(DIM),
                text("здесь появятся поля «Цель», «Цена» и кнопки")
                    .font(SECTION)
                    .color(DIM),
                text("привязки, а также похожие предметы из базы цен.")
                    .font(SECTION)
                    .color(DIM),
            ],
        ));
    }
    root = root.child(
        row()
            .key("unknown-workspace")
            .w_full()
            .gap(16.0)
            .child(left)
            .child(right),
    );

    // Исторические неизвестные по сохранённым сессиям — ниже текущих.
    let history_qty: i64 = p.unknown_history.iter().map(|row| row.qty).sum();
    let mut card = panel_card(
        "unknown-history-card",
        "ИСТОРИЯ НЕИЗВЕСТНЫХ",
        vec![
            text(format!(
                "{} · {} шт",
                plural(
                    p.unknown_history.len() as i64,
                    "наименование",
                    "наименования",
                    "наименований"
                ),
                history_qty
            ))
            .font(SECTION)
            .color(DIM)
            .key("unknown-history-title"),
        ],
    );
    if p.unknown_history.is_empty() {
        card.push_child(empty_state("Сохранённых неизвестных пока нет"));
    }
    for row_data in &p.unknown_history {
        let name = row_data.name.clone();
        let name_pick = row_data.name.clone();
        let last = if row_data.last_date.is_empty() {
            "—".to_string()
        } else {
            row_data.last_date.clone()
        };
        card.push_child(
            row()
                .key(format!("unknown-history-{name}"))
                .w_full()
                .gap(8.0)
                .padding(8.0)
                .items_center()
                .child(text(format!("{name} ×{}", row_data.qty)).font(BODY).color(TEXT))
                .child(
                    text(format!(
                        "{} · последняя: {last}",
                        plural(row_data.sessions, "сессия", "сессии", "сессий")
                    ))
                    .font(SECTION)
                    .color(DIM),
                )
                .child(el().grow(1.0))
                .child(
                    small_btn(&format!("unknown-history-pick-{name}"), "Выбрать", DIM)
                        .help("Выбрать для быстрой привязки")
                        .on_press(move |s: &mut State| pick_unknown(s, &name_pick)),
                ),
        );
    }
    root.push_child(card);
    root
}

fn prices_view(s: &State) -> El {
    let p = &s.panel;
    let rows = sort_price_rows(&p.price_rows, p.price_sort);
    let query = p.price_query.text.trim().to_string();
    let shown = p.price_shown.max(rows.len() as i64).max(0);
    let total = p.price_total.max(shown);
    let count_text = if total == 0 && query.is_empty() {
        "База цен пуста".to_string()
    } else if query.is_empty() {
        format!("Найдено: {shown} из {total}")
    } else {
        format!("Найдено: {shown} из {total} по запросу «{query}»")
    };
    let mut root = col().key("prices-section").gap(8.0);
    root.push_child(panel_card(
        "prices-search-card",
        "ПОИСК ПО ТРОФЕЯМ",
        vec![
            row()
                .key("prices-search")
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    field("price-query", &p.price_query, 460.0).on_edit(|s: &mut State| {
                        // Поиск на лету: фильтруем по мере ввода.
                        let query = s.panel.price_query.text.clone();
                        request(
                            s,
                            "get_prices",
                            Some(json!({ "query": query, "limit": 2000 })),
                        );
                        &mut s.panel.price_query
                    }),
                )
                .child(
                    btn("price-search", "Найти", DIM)
                        .help("Найти трофеи по части названия")
                        .on_press(|s: &mut State| {
                            request(
                                s,
                                "get_prices",
                                Some(json!({ "query": s.panel.price_query.text, "limit": 2000 })),
                            )
                        }),
                )
                .child(
                    btn("price-search-clear", "Сбросить", DIM)
                        .help("Очистить поиск и показать все цены")
                        .on_press(|s: &mut State| {
                            s.panel.price_query.text.clear();
                            request(
                                s,
                                "get_prices",
                                Some(json!({ "query": "", "limit": 2000 })),
                            );
                        }),
                )
                .child(
                    btn("price-refresh", "Обновить", DIM)
                        .help("Перечитать базу цен из движка с учётом текущего поиска")
                        .on_press(|s: &mut State| {
                            request(
                                s,
                                "get_prices",
                                Some(json!({ "query": s.panel.price_query.text, "limit": 2000 })),
                            )
                        }),
                ),
            text(count_text)
                .font(SECTION)
                .color(DIM)
                .key("prices-count"),
        ],
    ));
    let sort_btn = |key: &str, label: &str, sort: PriceSort, hint: &str| {
        let active = p.price_sort == sort;
        btn(key, label, if active { GOLD } else { DIM })
            .help(hint)
            .on_press(move |s: &mut State| {
                s.panel.price_sort = sort;
            })
    };
    root.push_child(
        row()
            .key("prices-sort")
            .w_full()
            .gap(6.0)
            .items_center()
            .child(section_title("СОРТИРОВКА:"))
            .child(sort_btn(
                "price-sort-default",
                "Как в движке",
                PriceSort::Default,
                "Порядок движка: цена по убыванию",
            ))
            .child(sort_btn(
                "price-sort-price-desc",
                "Цена ↓",
                PriceSort::PriceDesc,
                "Сначала дорогие трофеи",
            ))
            .child(sort_btn(
                "price-sort-price-asc",
                "Цена ↑",
                PriceSort::PriceAsc,
                "Сначала дешёвые трофеи",
            ))
            .child(sort_btn(
                "price-sort-name",
                "А–Я",
                PriceSort::NameAsc,
                "По названию по алфавиту",
            )),
    );
    root.push_child(
        row()
            .key("prices-add-toggle-row")
            .w_full()
            .gap(10.0)
            .items_center()
            .child(
                btn(
                    "price-add-toggle",
                    if p.price_form_open { "Скрыть форму цены" } else { "Добавить или изменить цену" },
                    if p.price_form_open { DIM } else { GOLD },
                )
                .help("Показать или скрыть форму добавления и редактирования цены")
                .on_press(|s: &mut State| s.panel.price_form_open = !s.panel.price_form_open),
            )
            .child(
                text(if p.price_form_open {
                    "заполните поля и нажмите «Сохранить цену»"
                } else {
                    "новое имя добавит трофей, существующее — обновит цену"
                })
                .font(SECTION)
                .color(DIM),
            ),
    );
    if p.price_form_open {
        root.push_child(panel_card(
            "price-add",
            "ДОБАВИТЬ ИЛИ ОБНОВИТЬ ЦЕНУ",
            vec![
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(section_title("ТРОФЕЙ"))
                    .child(field("price-name", &p.price_name, 340.0).on_edit(|s: &mut State| &mut s.panel.price_name))
                    .child(section_title("ЦЕНА"))
                    .child(field("price-value", &p.price_value, 170.0).on_edit(|s: &mut State| {
                        hud::format_money_input(&mut s.panel.price_value);
                        &mut s.panel.price_value
                    })),
                slot_selector_row("price-slot", "СЛОТЫ", p.price_slots, set_price_slots),
                row()
                    .gap(10.0)
                    .child(
                        btn("price-add-btn", "Сохранить цену", OK)
                            .help("Добавить новый трофей или обновить существующую цену")
                            .on_press(|s: &mut State| {
                                request(
                                    s,
                                    "set_price",
                                    Some(json!({
                                        "name": s.panel.price_name.text.trim(),
                                        "price": num(&s.panel.price_value.text),
                                        "slots": s.panel.price_slots,
                                    })),
                                );
                            }),
                    )
                    .child(
                        btn("price-clear-form", "Очистить поля", DIM).on_press(|s: &mut State| {
                            s.panel.price_name.text.clear();
                            s.panel.price_value.text.clear();
                            s.panel.price_slots = 0;
                        }),
                    ),
                text("новое имя добавит трофей, существующее — обновит цену; для слотовых вещей выбирай слоты 1–3 и базовое имя (без суффикса)")
                    .font(SECTION)
                    .color(DIM),
                text("если для слотовой вещи нет отдельной цены, берётся цена без слотов")
                    .font(SECTION)
                    .color(DIM),
            ],
        ));
    }
    if rows.is_empty() {
        root.push_child(empty_state(if query.is_empty() {
            "База цен пуста — добавьте первый трофей в форме выше"
        } else {
            "Ничего не найдено — измените запрос или нажмите «Сбросить»"
        }));
    } else {
        let mut list = col().key("prices-list").w_full().gap(2.0);
        for (name, price) in &rows {
            let name_del = name.clone();
            let name_edit = name.clone();
            let price_edit = *price;
            list.push_child(
                row()
                    .key(format!("price-row-{name}"))
                    .w_full()
                    .gap(8.0)
                    .padding(8.0)
                    .items_center()
                    .child(
                        text(name.clone())
                            .font(BODY)
                            .color(TEXT)
                            .grow(1.0)
                            .truncate()
                            .help(name.clone()),
                    )
                    .child(text(hud::money(*price)).font(BODY).color(GOLD))
                    .child(
                        small_btn(&format!("price-edit-{name}"), "Изменить", GOLD)
                            .help("Подставить имя и цену в форму редактирования")
                            .on_press(move |s: &mut State| {
                                // Слотовый вариант «Имя (N слота)»: в форму — базовое имя и слоты.
                                let (base, slots) = crate::engine::store::parse_slot_key(&name_edit);
                                s.panel.price_name.text = base;
                                s.panel.price_slots = slots;
                                s.panel.price_value.text = hud::money(price_edit);
                                s.panel.price_form_open = true;
                                s.panel.status = format!("редактирование: {name_edit}");
                            }),
                    )
                    .child(
                        small_btn(&format!("price-del-{name}"), "Удалить", DANGER)
                            .help("Удалить цену (с подтверждением)")
                            .on_press(move |s: &mut State| {
                                s.panel.confirm = Some(Confirm {
                                    question: format!("Удалить цену «{name_del}» из базы?"),
                                    action: ConfirmAction::DeletePrice(name_del.clone()),
                                });
                            }),
                    ),
            );
        }
        root.push_child(panel_card(
            "prices-list-card",
            &format!(
                "ТРОФЕИ И ЦЕНЫ · {}",
                plural(rows.len() as i64, "позиция", "позиции", "позиций")
            ),
            vec![list],
        ));
    }
    let mut aliases_children = vec![row()
        .gap(8.0)
        .child(
            btn("aliases-show", "Показать синонимы", DIM)
                .help("Загрузить список синонимов")
                .on_press(|s: &mut State| request(s, "get_aliases", None)),
        )
        .child(
            btn("aliases-clear", "Очистить синонимы", DANGER)
                .help("Удалить все синонимы (с подтверждением)")
                .on_press(|s: &mut State| {
                    s.panel.confirm = Some(Confirm {
                        question: "Удалить все записи синонимов?".to_string(),
                        action: ConfirmAction::ClearAliases,
                    });
                }),
        )];
    if p.alias_rows.is_empty() {
        aliases_children.push(text("синонимы не загружены или отсутствуют").font(SECTION).color(DIM));
    } else {
        let mut alias_list = col().key("aliases-list").w_full().gap(2.0);
        for (raw, target) in &p.alias_rows {
            alias_list.push_child(
                text(format!("{raw} → {target}"))
                    .font(SECTION)
                    .color(DIM)
                    .key(format!("alias-{raw}")),
            );
        }
        aliases_children.push(alias_list);
    }
    root.push_child(panel_card("prices-aliases-card", "СИНОНИМЫ", aliases_children));
    root
}

fn history_view(s: &State) -> El {
    let p = &s.panel;
    let mut root = col().key("history-section").gap(8.0);
    root.push_child(
        row()
            .key("history-top")
            .w_full()
            .gap(8.0)
            .items_center()
            .child(section_title(&format!(
                "СОХРАНЁННЫЕ СЕССИИ: {}",
                p.session_rows.len()
            )))
            .child(el().grow(1.0))
            .child(
                btn("history-clear", "Очистить всё", DANGER)
                    .help("Удалить все сохранённые сессии и историю (с подтверждением)")
                    .on_press(|s: &mut State| {
                        s.panel.confirm = Some(Confirm {
                            question: "Удалить все сохранённые сессии и историю?".to_string(),
                            action: ConfirmAction::ClearHistory,
                        });
                    }),
            ),
    );
    if p.session_rows.is_empty() {
        root.push_child(empty_state(
            "Сохранённых сессий пока нет — завершите сессию и нажмите «Сбросить» в HUD",
        ));
        return root;
    }
    root.push_child(table_header(
        "history-header",
        vec![
            ("Дата", Some(124.0)),
            ("Персонаж", Some(104.0)),
            ("Локация", None),
            ("Время", Some(64.0)),
            ("Золото", Some(78.0)),
            ("Трофеи", Some(78.0)),
            ("Итог", Some(88.0)),
            ("В час", Some(78.0)),
            ("", Some(262.0)),
        ],
    ));
    for row_data in &p.session_rows {
        let file_view = row_data.file.clone();
        let file_export = row_data.file.clone();
        let file_del = row_data.file.clone();
        let date_q = row_data.date.clone();
        let loc_q = row_data.location.clone();
        root.push_child(
            row()
                .key(format!("history-row-{}", row_data.file))
                .w_full()
                .gap(6.0)
                .padding(8.0)
                .items_center()
                .child(text(row_data.date.clone()).font(SECTION).color(TEXT).w(124.0))
                .child(
                    text(row_data.character.clone())
                        .font(SECTION)
                        .color(TEXT)
                        .w(104.0)
                        .truncate()
                        .help(row_data.character.clone()),
                )
                .child(
                    text(row_data.location.clone())
                        .font(BODY)
                        .color(TEXT)
                        .grow(1.0)
                        .truncate()
                        .help(row_data.location.clone()),
                )
                .child(
                    text(hud::duration(row_data.seconds))
                        .font(SECTION)
                        .color(TEXT)
                        .w(64.0)
                        .justify_end(),
                )
                .child(
                    text(hud::money(row_data.gold))
                        .font(SECTION)
                        .color(GOLD)
                        .w(78.0)
                        .justify_end(),
                )
                .child(
                    text(hud::money(row_data.items_value))
                        .font(SECTION)
                        .color(TEXT)
                        .w(78.0)
                        .justify_end(),
                )
                .child(
                    text(hud::money(row_data.total))
                        .font(SECTION)
                        .color(GOLD)
                        .w(88.0)
                        .justify_end(),
                )
                .child(
                    text(hud::money(row_data.per_hour))
                        .font(SECTION)
                        .color(TEXT)
                        .w(78.0)
                        .justify_end(),
                )
                .child(
                    row()
                        .w(262.0)
                        .gap(4.0)
                        .items_center()
                        .child(
                            small_btn(&format!("history-open-{}", row_data.file), "Просмотр", DIM)
                                .help("Открыть сессию во вкладке «Текущая сессия»")
                                .on_press(move |s: &mut State| {
                                    request(
                                        s,
                                        "get_session",
                                        Some(json!({ "file": file_view.clone() })),
                                    );
                                }),
                        )
                        .child(
                            small_btn(&format!("history-export-{}", row_data.file), "Экспорт", DIM)
                                .help("Сохранить копию сессии в JSON рядом с базой")
                                .on_press(move |s: &mut State| {
                                    request(
                                        s,
                                        "export_session",
                                        Some(json!({ "file": file_export.clone() })),
                                    );
                                }),
                        )
                        .child(
                            small_btn(&format!("history-del-{}", row_data.file), "Удалить", DANGER)
                                .help("Удалить сессию (с подтверждением)")
                                .on_press(move |s: &mut State| {
                                    s.panel.confirm = Some(Confirm {
                                        question: format!("Удалить сессию {date_q} ({loc_q})?"),
                                        action: ConfirmAction::DeleteSession(file_del.clone()),
                                    });
                                }),
                        ),
                ),
        );
    }
    root
}

fn threshold_field(edit: &TextEdit, width: f32) -> El {
    field("tier-threshold", edit, width).on_edit(|s: &mut State| {
        hud::format_money_input(&mut s.panel.new_threshold);
        &mut s.panel.new_threshold
    })
}

fn settings_card(key: &str, title: &str, rows: Vec<El>) -> El {
    panel_card(key, title, rows)
}

fn format_mb(bytes: u64) -> String {
    format!("{:.1} МБ", bytes as f64 / (1024.0 * 1024.0))
}

fn update_progress_text(downloaded: u64, total: u64) -> String {
    let pct = if total > 0 {
        (downloaded.saturating_mul(100) / total).min(100)
    } else {
        0
    };
    format!(
        "Загрузка обновления… {} / {} ({}%)",
        format_mb(downloaded),
        if total > 0 { format_mb(total) } else { "?".to_string() },
        pct
    )
}

/// Карточка «ОБНОВЛЕНИЯ» в разделе «Инфо»: версия, проверка, заметки и установка.
fn update_card(s: &State) -> El {
    let u = &s.update;
    let mut children: Vec<El> = Vec::new();
    children.push(
        row()
            .key("update-version-row")
            .w_full()
            .items_center()
            .gap(8.0)
            .child(
                text(format!("Версия приложения: {}", u.version()))
                    .key("update-current-version")
                    .font(BODY)
                    .color(TEXT),
            )
            .child(el().grow(1.0))
            .child(
                btn("update-check", "Проверить обновления", GOLD)
                    .help("Проверить новую версию на GitHub Releases")
                    .on_press(|s: &mut State| crate::update::manual_check(s)),
            ),
    );
    let (status, color) = match &u.phase {
        crate::update::UpdatePhase::Idle => (
            "Обновления ещё не проверялись.".to_string(),
            DIM,
        ),
        crate::update::UpdatePhase::Checking => ("Проверка обновлений…".to_string(), DIM),
        crate::update::UpdatePhase::UpToDate => (
            format!("Установлена последняя версия ({}).", u.version()),
            OK,
        ),
        crate::update::UpdatePhase::Available => {
            let version = u
                .release
                .as_ref()
                .map(|r| r.version.clone())
                .unwrap_or_default();
            (format!("Доступна новая версия {version}."), GOLD)
        }
        crate::update::UpdatePhase::Downloading { downloaded, total } => {
            (update_progress_text(*downloaded, *total), GOLD)
        }
        crate::update::UpdatePhase::Installing => (
            "Установка… приложение закроется и перезапустится.".to_string(),
            GOLD,
        ),
        crate::update::UpdatePhase::Error => ("Ошибка обновления.".to_string(), DANGER),
    };
    children.push(
        text(status)
            .key("update-status")
            .font(SECTION)
            .color(color)
            .w_full()
            .wrap(),
    );
    if !u.error.is_empty() {
        children.push(
            text(u.error.clone())
                .key("update-error")
                .font(SECTION)
                .color(DANGER)
                .w_full()
                .wrap(),
        );
    }
    if let Some(rel) = &u.release {
        children.push(
            row()
                .key("update-release-row")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(format!(
                        "Доступна версия {} (сейчас {})",
                        rel.version,
                        u.version()
                    ))
                    .font(BODY)
                    .color(GOLD),
                )
                .child(el().grow(1.0))
                .child(
                    btn("update-open-github", "Открыть на GitHub", DIM)
                        .help("Открыть страницу релиза на GitHub")
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            let _ = tx.open_url(crate::update::RELEASES_PAGE_URL);
                        }),
                ),
        );
        if !rel.notes.trim().is_empty() {
            let mut notes_scroll = col()
                .key("update-notes-scroll")
                .w_full()
                .max_h(220.0)
                .scroll(ScrollSpec { stick_bottom: false });
            notes_scroll.push_child(
                text(rel.notes.trim().to_string())
                    .font(SECTION)
                    .color(TEXT)
                    .w_full()
                    .wrap()
                    .selectable(true),
            );
            children.push(
                col()
                    .key("update-notes")
                    .w_full()
                    .gap(6.0)
                    .padding(10.0)
                    .radius(8.0)
                    .fill(CARD)
                    .border_gradient(
                        1.0,
                        Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
                        Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
                    )
                    .child(
                        text(format!("Что нового в {}:", rel.version))
                            .font(SECTION)
                            .color(DIM),
                    )
                    .child(notes_scroll),
            );
        }
        match &u.phase {
            crate::update::UpdatePhase::Downloading { .. }
            | crate::update::UpdatePhase::Installing => {}
            _ => {
                children.push(
                    row()
                        .key("update-actions")
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(
                            btn("update-install", "Скачать и установить", OK)
                                .help("Скачать обновление, проверить SHA-256, установить и перезапустить")
                                .on_press(|s: &mut State| crate::update::start_install(s)),
                        ),
                );
            }
        }
    }
    settings_card("card-update", "ОБНОВЛЕНИЯ", children)
}

/// Модалка «Доступно обновление» с заметками и кнопками установки.
fn update_modal(s: &State) -> El {
    let u = &s.update;
    let Some(rel) = &u.release else {
        return el().key("update-empty");
    };
    let notes = if rel.notes.trim().is_empty() {
        "Список изменений не указан.".to_string()
    } else {
        rel.notes.trim().to_string()
    };
    let mut notes_scroll = col()
        .key("update-modal-notes")
        .w_full()
        .max_h(300.0)
        .scroll(ScrollSpec { stick_bottom: false });
    notes_scroll.push_child(
        text(notes)
            .font(SECTION)
            .color(TEXT)
            .w_full()
            .wrap()
            .selectable(true),
    );
    let mut card = col()
        .key("update-card")
        .w(680.0)
        .max_h(650.0)
        .gap(8.0)
        .padding(14.0)
        .radius(10.0)
        .fill(CARD_HI)
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
        )
        .child(
            row()
                .w_full()
                .items_center()
                .child(text("ДОСТУПНО ОБНОВЛЕНИЕ").font(TITLE).color(OK)),
        )
        .child(
            text(format!(
                "{} (версия {}, у вас {})",
                rel.name,
                rel.version,
                u.version()
            ))
            .font(BODY)
            .color(TEXT)
            .w_full()
            .wrap(),
        )
        .child(
            col()
                .key("update-modal-notes-box")
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(CARD)
                .border_gradient(
                    1.0,
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
                )
                .child(notes_scroll),
        );
    match &u.phase {
        crate::update::UpdatePhase::Checking => {
            card = card.child(
                text("Проверка обновлений…")
                    .font(BODY)
                    .color(GOLD)
                    .w_full()
                    .wrap(),
            );
        }
        crate::update::UpdatePhase::Downloading { downloaded, total } => {
            card = card.child(
                text(update_progress_text(*downloaded, *total))
                    .font(BODY)
                    .color(GOLD)
                    .w_full()
                    .wrap(),
            );
        }
        crate::update::UpdatePhase::Installing => {
            card = card.child(
                text("Установка… приложение закроется и перезапустится.")
                    .font(BODY)
                    .color(GOLD)
                    .w_full()
                    .wrap(),
            );
        }
        crate::update::UpdatePhase::Error => {
            if !u.error.is_empty() {
                card = card.child(
                    text(u.error.clone())
                        .font(SECTION)
                        .color(DANGER)
                        .w_full()
                        .wrap(),
                );
            }
        }
        _ => {}
    }
    let mut footer = row().key("update-modal-actions").w_full().gap(8.0).items_center();
    match &u.phase {
        crate::update::UpdatePhase::Available | crate::update::UpdatePhase::Error => {
            footer = footer
                .child(
                    btn("update-install", "Обновить", OK)
                        .help("Скачать, проверить SHA-256 и установить")
                        .on_press(|s: &mut State| crate::update::start_install(s)),
                )
                .child(btn("update-later", "Позже", DIM).on_press(|s: &mut State| {
                    let ver = s.update.release.as_ref().map(|r| r.version.clone());
                    s.update.prompt_open = false;
                    if let Some(v) = ver {
                        s.update.dismissed_version = Some(v);
                    }
                }))
                .child(
                    btn("update-open-github", "Открыть на GitHub", DIM).on_press(
                        |_: &mut State, tx: &mut Tx| {
                            let _ = tx.open_url(crate::update::RELEASES_PAGE_URL);
                        },
                    ),
                );
        }
        _ => {
            footer = footer.child(el().grow(1.0));
        }
    }
    card = card.child(footer);
    col()
        .key("update-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })
        .child(card)
}

/// Карточка «О ПРОГРАММЕ» в разделе «Инфо»: тот же текст, что в окне info.
fn about_card() -> El {
    panel_card("card-about", "О ПРОГРАММЕ", vec![crate::info::message_content()])
}

/// Раздел «Инфо» (пункт навигации рядом с «Настройками»): версия/обновления и «О ПРОГРАММЕ».
fn info_section_view(s: &State) -> El {
    col()
        .key("info-section")
        .w_full()
        .gap(12.0)
        .child(update_card(s))
        .child(about_card())
}

/// Карточка «ГОРЯЧИЕ КЛАВИШИ» в «Основных»: три поля и сброс на F9/F10/F11.
fn hotkeys_card(p: &PanelState) -> El {
    settings_card(
        "card-hotkeys",
        "ГОРЯЧИЕ КЛАВИШИ",
        vec![
            setting_line(
                "Пауза",
                "cfg-pause-key",
                &p.cfg_pause_key,
                150.0,
                "например F9 или ctrl+alt+p",
            ),
            setting_line(
                "Показать/скрыть HUD",
                "cfg-toggle-key",
                &p.cfg_toggle_key,
                150.0,
                "например F10 или ctrl+shift+h",
            ),
            setting_line(
                "Панель",
                "cfg-panel-key",
                &p.cfg_panel_key,
                150.0,
                "например F11 или ctrl+alt+p",
            ),
            row().gap(8.0).items_center().child(
                btn("hotkeys-reset", "Сбросить на F9/F10/F11", DIM)
                    .help("Вернуть горячие клавиши по умолчанию (F9/F10/F11)")
                    .on_press(|s: &mut State| {
                        s.panel.cfg_pause_key.text = crate::hotkeys::DEFAULT_PAUSE.to_string();
                        s.panel.cfg_toggle_key.text = crate::hotkeys::DEFAULT_TOGGLE.to_string();
                        s.panel.cfg_panel_key.text = crate::hotkeys::DEFAULT_PANEL.to_string();
                    }),
            ),
            text("F1–F24 можно без модификаторов; для букв и цифр нужен Ctrl, Alt или Win (одного Shift недостаточно). Комбинации не должны повторяться. Изменения применяются после «Сохранить настройки» — без перезапуска.")
                .font(SECTION)
                .color(DIM),
        ],
    )
}

fn setting_line(label: &str, key: &str, edit: &TextEdit, width: f32, hint: &str) -> El {
    let key_name = key.to_string();
    col()
        .key(key)
        .w_full()
        .gap(2.0)
        .child(
            row()
                .w_full()
                .items_center()
                .child(text(label).font(BODY).color(TEXT))
                .child(el().grow(1.0))
                .child(
                    field(&format!("{key}-input"), edit, width).on_edit(move |s: &mut State| {
                        match key_name.as_str() {
                            "cfg-fx-threshold" => &mut s.panel.cfg_fx_threshold,
                            "cfg-fx-duration" => &mut s.panel.cfg_fx_duration,
                            "cfg-fx-intensity" => &mut s.panel.cfg_fx_intensity,
                            "cfg-fx-card-scale" => &mut s.panel.cfg_fx_card_scale,
                            "cfg-fx-card-x" => &mut s.panel.cfg_fx_card_x,
                            "cfg-fx-card-y" => &mut s.panel.cfg_fx_card_y,
                            "cfg-interval" => &mut s.panel.cfg_interval,
                            "cfg-force-ocr" => &mut s.panel.cfg_force_ocr,
                            "cfg-loc-scan" => &mut s.panel.cfg_loc_scan,
                            "cfg-ocr-lang" => &mut s.panel.cfg_ocr_lang,
                            "cfg-ocr-workers" => &mut s.panel.cfg_ocr_workers,
                            "cfg-autosave" => &mut s.panel.cfg_autosave,
                            "cfg-fuzzy" => &mut s.panel.cfg_fuzzy,
                            "cfg-fuzzy-distance" => &mut s.panel.cfg_fuzzy_distance,
                            "cfg-volume" => &mut s.panel.cfg_volume,
                            "cfg-pause-key" => &mut s.panel.cfg_pause_key,
                            "cfg-toggle-key" => &mut s.panel.cfg_toggle_key,
                            "cfg-panel-key" => &mut s.panel.cfg_panel_key,
                            other => unreachable!("unknown setting field: {other}"),
                        }
                    }),
                ),
        )
        .child(text(hint).font(SECTION).color(DIM))
}

fn send_tiers(s: &mut State, tiers: &[(i64, String, String)]) {
    let rows: Vec<Value> = tiers
        .iter()
        .map(|(threshold, sound, animation)| {
            json!({ "threshold": threshold, "sound": sound, "animation": animation })
        })
        .collect();
    request(
        s,
        "set_settings",
        Some(json!({ "values": { "alerts": { "tiers": rows } } })),
    );
}

fn anim_label(kind: &str) -> String {
    crate::fx::label_for_ids(kind)
}

fn preview_fx(s: &mut State, kind: &str) {
    let kind = if kind.is_empty() || kind == "none" { "rings" } else { kind };
    let duration = s.fx.trigger_preview("Предпросмотр", 1_600_000, kind);
    if duration > 0 {
        crate::show_fx(duration);
    }
}

/// Блоки прокручиваемого списка окна сессии (порядок важен и проверяется тестом).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionBlock {
    Unknown,
    ItemsHeader,
    Items,
    Kills,
}

/// Порядок блоков окна сессии: неизвестные выше опознанных трофеев.
fn session_block_order(detail: &SessionDetail, exp_enabled: bool) -> Vec<SessionBlock> {
    let mut blocks = Vec::new();
    if !detail.unknown.is_empty() {
        blocks.push(SessionBlock::Unknown);
    }
    blocks.push(SessionBlock::ItemsHeader);
    blocks.push(SessionBlock::Items);
    if exp_enabled && detail.kills.as_ref().is_some_and(|kills| !kills.is_empty()) {
        blocks.push(SessionBlock::Kills);
    }
    blocks
}

/// Подпись трофеев в итогах сессии: «Трофеи: 1 трофей · 100»,
/// «Трофеи: 2 трофея · 200», «Трофеи: 5 трофеев · 500».
fn trophies_summary(detail: &SessionDetail) -> String {
    let qty: i64 = detail.items.iter().map(|item| item.qty).sum();
    format!(
        "Трофеи: {} · {}",
        plural(qty, "трофей", "трофея", "трофеев"),
        hud::money(detail.items_value)
    )
}

/// Вкладка «Текущая сессия»: живая сессия (обновляется на каждом `stats`) или
/// сохранённая, открытая кнопкой «Просмотр» в «Сессиях». Всё внутри единого
/// окна панели, без модального окна поверх.
fn session_tab_view(s: &State) -> El {
    let live;
    let detail = match s.panel.session_view.as_ref() {
        Some(v) => v,
        None => {
            live = SessionDetail::from_stats(&s.stats);
            &live
        }
    };
    let dash = || "—".to_string();
    let money_or_dash = |value: Option<i64>| value.map(hud::money).unwrap_or_else(dash);
    let mut list = col().key("session-items").w_full().gap(2.0);
    for block in session_block_order(detail, s.stats.exp_enabled) {
        match block {
            SessionBlock::Unknown => {
                let unknown_qty: i64 = detail.unknown.iter().map(|(_, qty)| *qty).sum();
                list.push_child(
                    row()
                        .key("session-unknown-title")
                        .w_full()
                        .padding(8.0)
                        .child(
                            text(format!("Не опознано: {unknown_qty} шт"))
                                .font(SECTION)
                                .color(GOLD),
                        ),
                );
                for (i, (name, qty)) in detail.unknown.iter().enumerate() {
                    list.push_child(
                        row()
                            .key(format!("session-unknown-{i}"))
                            .w_full()
                            .gap(8.0)
                            .padding(8.0)
                            .items_center()
                            .child(text(name.clone()).font(BODY).color(TEXT).grow(1.0))
                            .child(
                                text(qty.to_string())
                                    .font(BODY)
                                    .color(TEXT)
                                    .w(64.0)
                                    .justify_end(),
                            )
                            .child(text("—").font(BODY).color(DIM).w(110.0).justify_end())
                            .child(text("—").font(BODY).color(DIM).w(120.0).justify_end()),
                    );
                }
            }
            SessionBlock::ItemsHeader => {
                list.push_child(
                    row()
                        .key("session-items-header")
                        .w_full()
                        .gap(8.0)
                        .padding(8.0)
                        .child(text("Предмет").font(SECTION).color(DIM).grow(1.0))
                        .child(text("Кол-во").font(SECTION).color(DIM).w(64.0).justify_end())
                        .child(text("Цена").font(SECTION).color(DIM).w(110.0).justify_end())
                        .child(text("Сумма").font(SECTION).color(DIM).w(120.0).justify_end()),
                );
            }
            SessionBlock::Items => {
                if detail.items.is_empty() && detail.unknown.is_empty() {
                    list.push_child(
                        text("Пока нет предметов").font(BODY).color(DIM).padding(6.0),
                    );
                }
                for (i, item) in detail.items.iter().enumerate() {
                    let price = money_or_dash(item.price);
                    let total = money_or_dash(item.total);
                    list.push_child(
                        row()
                            .key(format!("session-item-{i}"))
                            .w_full()
                            .gap(8.0)
                            .padding(8.0)
                            .items_center()
                            .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
                            .child(text(item.name.clone()).font(BODY).color(TEXT).grow(1.0))
                            .child(
                                text(item.qty.to_string())
                                    .font(BODY)
                                    .color(TEXT)
                                    .w(64.0)
                                    .justify_end(),
                            )
                            .child(
                                text(price)
                                    .font(BODY)
                                    .color(if item.price.is_some() { TEXT } else { DIM })
                                    .w(110.0)
                                    .justify_end(),
                            )
                            .child(
                                text(total)
                                    .font(BODY)
                                    .color(if item.total.is_some() { GOLD } else { DIM })
                                    .w(120.0)
                                    .justify_end(),
                            ),
                    );
                }
            }
            SessionBlock::Kills => {
                if let Some(kills) = &detail.kills {
                    list.push_child(
                        row()
                            .key("session-kills-title")
                            .w_full()
                            .padding(8.0)
                            .child(text("Убитые монстры").font(SECTION).color(GOLD)),
                    );
                    for (i, (name, qty)) in kills.iter().enumerate() {
                        list.push_child(
                            row()
                                .key(format!("session-kill-{i}"))
                                .w_full()
                                .gap(8.0)
                                .padding(8.0)
                                .items_center()
                                .child(text(name.clone()).font(BODY).color(TEXT).grow(1.0))
                                .child(
                                    text(format!("×{qty}"))
                                        .font(BODY)
                                        .color(TEXT)
                                        .w(64.0)
                                        .justify_end(),
                                ),
                        );
                    }
                }
            }
        }
    }
    let location = if detail.location.trim().is_empty() {
        "неизвестно"
    } else {
        detail.location.trim()
    };
    let character = detail.character.trim();
    let character = if character.is_empty() || character == "Неизвестно" {
        "неизвестно"
    } else {
        character
    };
    let subtitle = format!(
        "Персонаж: {character} · Локация: {location} · Время: {}",
        hud::duration(detail.seconds)
    );
    let total = format!("Итого: {}", hud::money(detail.total));
    let gold = format!("Золото: {}", hud::money(detail.gold));
    let items_value = trophies_summary(detail);
    let opt_money = |value: Option<i64>| value.map(hud::money).unwrap_or_else(|| "—".to_string());
    let kills_total: Option<i64> = detail
        .kills
        .as_ref()
        .map(|rows| rows.iter().map(|(_, qty)| *qty).sum::<i64>());
    let exp_total = format!("Опыт: {}", opt_money(detail.exp));
    let exp_rate = format!("Опыт в час: {}", opt_money(detail.exp_per_hour));
    let kills_text = format!("Убито монстров: {}", opt_money(kills_total));

    let mut head = row()
        .key("session-title-row")
        .w_full()
        .items_center()
        .gap(8.0)
        .child(
            text(if detail.current {
                "Обновляется автоматически по мере фарма".to_string()
            } else {
                detail.title.clone()
            })
            .font(BODY)
            .color(TEXT)
            .grow(1.0),
        );
    if !detail.current {
        head = head.child(
            btn("session-live-btn", "Текущая сессия", GOLD)
                .help("Вернуться к текущей (живой) сессии")
                .on_press(|s: &mut State| {
                    s.panel.session_view = Some(SessionDetail::from_stats(&s.stats));
                }),
        );
    }
    let mut summary = vec![head, text(subtitle).font(SECTION).color(DIM)];
    summary.push(
        row()
            .key("session-totals")
            .w_full()
            .gap(16.0)
            .items_center()
            .child(text(total).font(BODY).color(GOLD))
            .child(text(gold).font(BODY).color(TEXT))
            .child(text(items_value).font(BODY).color(TEXT)),
    );
    if s.stats.exp_enabled {
        summary.push(
            row()
                .key("session-exp-totals")
                .w_full()
                .gap(16.0)
                .items_center()
                .child(text(exp_total).font(BODY).color(TEXT))
                .child(text(exp_rate).font(BODY).color(TEXT))
                .child(text(kills_text).font(BODY).color(TEXT)),
        );
    }
    let mut root = col().key("session-section").w_full().gap(8.0);
    root.push_child(panel_card(
        "session-summary",
        if detail.current { "ТЕКУЩАЯ СЕССИЯ" } else { "СОХРАНЁННАЯ СЕССИЯ" },
        summary,
    ));
    root.push_child(panel_card(
        "session-items-card",
        "ПРЕДМЕТЫ И МОНСТРЫ",
        vec![list],
    ));
    root
}

/// Доступ к вкладке сессии для unit-тестов (проверка сборки view без Cx).
#[cfg(test)]
pub(crate) fn session_tab_for_test(s: &crate::hud::State) -> El {
    session_tab_view(s)
}

fn picker_modal(s: &State) -> El {
    let p = &s.panel;
    let kind = p.picker.clone().unwrap_or_default();
    let query = p.picker_filter.text.trim().to_lowercase();
    let mut list = col()
        .key("picker-list")
        .w_full()
        .gap(4.0)
        .max_h(320.0)
        .scroll(ScrollSpec { stick_bottom: false });
    if kind == "sound" {
        for name in p
            .sounds
            .iter()
            .filter(|name| query.is_empty() || name.to_lowercase().contains(&query))
            .take(200)
        {
            let pick = name.clone();
            let play = name.clone();
            list.push_child(
                row()
                    .key(format!("pick-sound-{name}"))
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(text(name.clone()).font(SECTION).color(TEXT))
                    .child(el().grow(1.0))
                    .child(
                        btn(&format!("pick-sound-play-{name}"), "▶", OK).on_press(move |s: &mut State| {
                            request(s, "preview_sound", Some(json!({ "name": play.clone() })));
                        }),
                    )
                    .child(
                        btn(&format!("pick-sound-take-{name}"), "Выбрать", GOLD).on_press(move |s: &mut State| {
                            s.panel.new_sound.text = pick.clone();
                            s.panel.picker = None;
                            request(s, "preview_sound", Some(json!({ "name": pick.clone() })));
                        }),
                    ),
            );
        }
    } else {
        // Галочки: можно отметить несколько эффектов — при срабатывании порога
        // все выбранные запустятся одновременно.
        for (id, name) in crate::fx::catalog_info() {
            if !query.is_empty()
                && !name.to_lowercase().contains(&query)
                && !id.to_lowercase().contains(&query)
            {
                continue;
            }
            let selected = crate::fx::has_id(&p.new_animation, &id);
            let toggle_id = id.clone();
            let preview_id = id.clone();
            list.push_child(
                row()
                    .key(format!("pick-anim-{id}"))
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(
                        btn(
                            &format!("pick-anim-toggle-{id}"),
                            if selected { "☑" } else { "☐" },
                            if selected { OK } else { DIM },
                        )
                        .help("Отметить эффект (можно несколько — сработают вместе)")
                        .on_press(move |s: &mut State| {
                            s.panel.new_animation = crate::fx::toggle_id(&s.panel.new_animation, &toggle_id);
                        }),
                    )
                    .child(text(name).font(BODY).color(if selected { TEXT } else { DIM }))
                    .child(el().grow(1.0))
                    .child(
                        btn(&format!("pick-anim-play-{id}"), "▶", OK)
                            .help("Посмотреть эффект")
                            .on_press(move |s: &mut State| {
                                preview_fx(s, &preview_id);
                            }),
                    ),
            );
        }
    }
    let title = if kind == "sound" {
        "Выбор звука"
    } else {
        "Выбор анимации (можно несколько)"
    };
    let mut card = col()
        .key("picker-card")
        .w(480.0)
        .max_h(470.0)
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(CARD_HI)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 })
        .child(
            row()
                .w_full()
                .items_center()
                .child(text(title).font(BODY).color(TEXT))
                .child(el().grow(1.0))
                .child(
                    btn("picker-close", "×", DIM).on_press(|s: &mut State| {
                        s.panel.picker = None;
                    }),
                ),
        )
        .child(
            field("picker-search", &p.picker_filter, 440.0).on_edit(|s: &mut State| &mut s.panel.picker_filter),
        );
    if kind != "sound" {
        card = card.child(
            text("Отметь галочками одну или несколько анимаций — при срабатывании порога они запустятся одновременно.")
                .font(SECTION)
                .color(DIM),
        );
    }
    card = card.child(list);
    if kind != "sound" {
        card = card.child(
            row().w_full().items_center().child(el().grow(1.0)).child(
                btn("picker-done", "Готово", OK).on_press(|s: &mut State| {
                    s.panel.picker = None;
                }),
            ),
        );
    }
    col()
        .key("picker-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })
        .child(card)
}

fn finish_wizard(s: &mut State) {
    s.panel.wizard_step = 0;
    s.panel.wizard_done = true;
    request(
        s,
        "set_settings",
        Some(json!({ "values": { "wizard": { "done": true } } })),
    );
}

fn apply_scale(s: &mut State, scale: f32) {
    let scale = crate::hud::clamp_scale(scale);
    s.scale = scale;
    crate::save_hud_scale(scale);
    crate::set_hud_size(s.theme, s.collapsed, scale, s.exp_hud);
    crate::set_panel_scale(scale);
}

fn change_scale(s: &mut State, delta: f32) {
    apply_scale(s, s.scale + delta);
}

/// Строка области на шаге 2 мастера: название, пояснение, обязательность и статус.
fn wizard_area_row(
    key: &str,
    title: &str,
    hint: &str,
    badge: &str,
    has: bool,
    required: bool,
) -> El {
    let status_color = if has { OK } else if required { WARN } else { DIM };
    row()
        .key(key)
        .w_full()
        .items_center()
        .gap(10.0)
        .padding(10.0)
        .radius(8.0)
        .fill(CARD_HI)
        .child(text(title.to_string()).font(SECTION).color(TEXT).w(150.0))
        .child(text(hint.to_string()).font(SECTION).color(DIM))
        .child(el().grow(1.0))
        .child(text(badge.to_string()).font(SECTION).color(DIM))
        .child(
            text(if has { "задана" } else if required { "не задана" } else { "не задана" })
                .font(SECTION)
                .color(status_color),
        )
}

/// Строка результата OCR на шаге 3 мастера.
fn wizard_check_row(key: &str, title: &str, has_region: bool, check_done: bool, value: &str) -> El {
    let (status, color) = if !has_region {
        ("область не задана".to_string(), DIM)
    } else if !check_done {
        ("не проверено".to_string(), DIM)
    } else if value.trim().is_empty() {
        ("пусто — проверь область".to_string(), WARN)
    } else {
        (format!("распознано: {}", value.trim()), OK)
    };
    row()
        .key(key)
        .w_full()
        .items_center()
        .gap(10.0)
        .padding(10.0)
        .radius(8.0)
        .fill(CARD_HI)
        .child(text(title.to_string()).font(SECTION).color(TEXT).w(120.0))
        .child(text(status).font(SECTION).color(color).grow(1.0).wrap())
}

fn wizard_skip_button(key: &str) -> El {
    btn(key, "Пропустить пока", DIM).on_press(|s: &mut State| {
        finish_wizard(s);
        s.panel.status = "настройка пропущена".to_string();
    })
}

/// Экран мастера первого запуска (вместо навигации и карточек настроек):
/// шаг 1 — проверка окна, шаг 2 — области, шаг 3 — проверка OCR, шаг 4 — готово.
fn wizard_screen(s: &State) -> El {
    let p = &s.panel;
    let step = p.wizard_step.clamp(1, 4);
    let title = match step {
        1 => "ПЕРВЫЙ ЗАПУСК · ШАГ 1 ИЗ 3",
        2 => "ПЕРВЫЙ ЗАПУСК · ШАГ 2 ИЗ 3",
        3 => "ПЕРВЫЙ ЗАПУСК · ШАГ 3 ИЗ 3",
        _ => "ПЕРВЫЙ ЗАПУСК · ГОТОВО",
    };
    let mut rows: Vec<El> = Vec::new();
    match step {
        1 => {
            let found = s.stats.window_found;
            rows.push(text("Настроим LootTrack за минуту").font(TITLE).color(TEXT));
            rows.push(
                text("Понадобится только выделить области на экране Royal Quest. Игра должна быть в оконном или безрамочном режиме.")
                    .font(BODY)
                    .color(DIM)
                    .wrap(),
            );
            let status = if found {
                "Окно Royal Quest найдено"
            } else {
                "Окно игры не найдено — запусти игру в оконном режиме"
            };
            rows.push(
                row()
                    .key("wizard-window-status")
                    .w_full()
                    .items_center()
                    .gap(10.0)
                    .padding(10.0)
                    .radius(8.0)
                    .fill(CARD_HI)
                    .child(text(status).font(BODY).color(if found { OK } else { DANGER })),
            );
            if found && !p.window_label.is_empty() {
                rows.push(text(format!("Окно: {}", p.window_label)).font(SECTION).color(DIM));
            } else if !found {
                rows.push(
                    text("Запусти Royal Quest в оконном или безрамочном режиме (не эксклюзивный fullscreen) и нажми «Проверить ещё раз».")
                        .font(SECTION)
                        .color(DIM)
                        .wrap(),
                );
            }
            let mut actions = row().w_full().gap(10.0).items_center();
            actions = actions.child(
                btn("wizard-check-window", "Проверить ещё раз", DIM).on_press(|s: &mut State| {
                    s.panel.status = "проверяю окно…".to_string();
                    request(s, "get_regions", None);
                }),
            );
            if found {
                actions = actions.child(
                    btn("wizard-start", "Начать настройку", GOLD).on_press(|s: &mut State| {
                        s.panel.error.clear();
                        s.panel.status.clear();
                        s.panel.wizard_step = 2;
                    }),
                );
            }
            rows.push(actions);
            rows.push(
                text("Без областей LootTrack не сможет считать добычу — их можно задать позже в «Настройки → Основные → Области захвата».")
                    .font(SECTION)
                    .color(DIM)
                    .wrap(),
            );
            rows.push(row().child(wizard_skip_button("wizard-skip-1")));
        }
        2 => {
            rows.push(text("Выдели области на экране игры").font(TITLE).color(TEXT));
            rows.push(
                text("Нажми «Выделить области» — экран игры замрёт, и нужно обвести 4 области по порядку.")
                    .font(BODY)
                    .color(DIM)
                    .wrap(),
            );
            rows.push(wizard_area_row(
                "wizard-area-chat",
                "1. Чат",
                "строки добычи в игровом чате",
                "обязательно",
                p.has_chat,
                true,
            ));
            rows.push(wizard_area_row(
                "wizard-area-location",
                "2. Локация",
                "название локации на экране",
                "обязательно",
                p.has_location,
                true,
            ));
            rows.push(wizard_area_row(
                "wizard-area-exp",
                "3. Опыт",
                "строки получения опыта",
                "можно пропустить (Enter)",
                p.has_exp,
                false,
            ));
            rows.push(wizard_area_row(
                "wizard-area-character",
                "4. Ник персонажа",
                "ник в интерфейсе",
                "можно пропустить (Enter)",
                p.has_character,
                false,
            ));
            rows.push(
                text("Обводи только сами строки с текстом. HUD и панель не должны попадать в область.")
                    .font(SECTION)
                    .color(DIM)
                    .wrap(),
            );
            let ready = p.has_chat && p.has_location;
            let mut actions = row().w_full().gap(10.0).items_center();
            actions = actions.child(
                btn("wizard-pick", "Выделить области", GOLD).on_press(|s: &mut State| {
                    s.panel.status = "открываю окно выбора…".to_string();
                    request(s, "pick_regions", None);
                }),
            );
            if ready {
                actions = actions.child(
                    btn("wizard-next-2", "Дальше", OK).on_press(|s: &mut State| {
                        s.panel.wizard_step = 3;
                        request(s, "check_regions", None);
                    }),
                );
            }
            actions = actions.child(
                btn("wizard-back-2", "Назад", DIM).on_press(|s: &mut State| {
                    s.panel.wizard_step = 1;
                }),
            );
            rows.push(actions);
            if ready {
                rows.push(
                    text("Чат и локация заданы — можно переходить к проверке OCR.")
                        .font(SECTION)
                        .color(OK)
                        .wrap(),
                );
            } else {
                rows.push(
                    text("Чат и локация обязательны — выдели их, чтобы продолжить (опыт и ник можно пропустить).")
                        .font(SECTION)
                        .color(WARN)
                        .wrap(),
                );
            }
            rows.push(row().child(wizard_skip_button("wizard-skip-2")));
        }
        3 => {
            rows.push(text("Проверяем, что LootTrack видит игру").font(TITLE).color(TEXT));
            rows.push(
                text("Нажми «Проверить OCR» — покажем, что распознаётся в каждой области.")
                    .font(BODY)
                    .color(DIM)
                    .wrap(),
            );
            rows.push(wizard_check_row(
                "wizard-check-chat",
                "Чат",
                p.has_chat,
                p.check_done,
                &p.check_chat,
            ));
            rows.push(wizard_check_row(
                "wizard-check-location",
                "Локация",
                p.has_location,
                p.check_done,
                &p.check_location,
            ));
            rows.push(wizard_check_row(
                "wizard-check-exp",
                "Опыт",
                p.has_exp,
                p.check_done,
                &p.check_exp,
            ));
            rows.push(wizard_check_row(
                "wizard-check-character",
                "Ник",
                p.has_character,
                p.check_done,
                &p.check_character,
            ));
            if p.check_done {
                rows.push(
                    text("Если обязательные области пустые — выдели их заново и обведи только строки игры.")
                        .font(SECTION)
                        .color(DIM)
                        .wrap(),
                );
            } else {
                rows.push(
                    text("Окно Royal Quest должно быть видно на экране — проверка читает его области.")
                        .font(SECTION)
                        .color(DIM)
                        .wrap(),
                );
            }
            let ready = p.has_chat && p.has_location;
            let mut actions = row().w_full().gap(10.0).items_center();
            actions = actions.child(
                btn("wizard-check-ocr", "Проверить OCR", GOLD).on_press(|s: &mut State| {
                    s.panel.status = "проверяю OCR…".to_string();
                    request(s, "check_regions", None);
                }),
            );
            if ready {
                actions = actions.child(
                    btn("wizard-repick-3", "Выделить заново", DIM).on_press(|s: &mut State| {
                        s.panel.wizard_step = 2;
                        s.panel.check_done = false;
                        s.panel.status = "открываю окно выбора…".to_string();
                        request(s, "pick_regions", None);
                    }),
                );
                actions = actions.child(
                    btn("wizard-done", "Готово", OK).on_press(|s: &mut State| {
                        s.panel.status.clear();
                        s.panel.wizard_step = 4;
                    }),
                );
            } else {
                actions = actions.child(
                    btn("wizard-back-3", "К областям", DIM).on_press(|s: &mut State| {
                        s.panel.wizard_step = 2;
                    }),
                );
            }
            rows.push(actions);
            if !ready {
                rows.push(
                    text("Чат и локация обязательны — выдели их заново, чтобы завершить настройку.")
                        .font(SECTION)
                        .color(WARN)
                        .wrap(),
                );
            }
            rows.push(row().child(wizard_skip_button("wizard-skip-3")));
        }
        _ => {
            rows.push(text("Готово! LootTrack уже считает добычу").font(TITLE).color(TEXT));
            rows.push(
                text("HUD можно перетащить; тему, масштаб и горячие клавиши можно поменять в Настройках. Чтобы изменить области — «Настройки → Основные → Области захвата».")
                    .font(BODY)
                    .color(DIM)
                    .wrap(),
            );
            rows.push(
                text(format!(
                    "Чат: {} · Локация: {} · Опыт: {} · Ник: {}",
                    if p.has_chat { "есть" } else { "нет" },
                    if p.has_location { "есть" } else { "нет" },
                    if p.has_exp { "есть" } else { "нет" },
                    if p.has_character { "есть" } else { "нет" }
                ))
                .font(SECTION)
                .color(DIM)
                .wrap(),
            );
            rows.push(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(
                        btn("wizard-open-settings", "Открыть настройки", DIM).on_press(
                            |s: &mut State| {
                                finish_wizard(s);
                                s.panel.section = Section::Settings;
                                s.panel.settings_tab = SettingsTab::General;
                                s.panel.status = "настройка завершена".to_string();
                            },
                        ),
                    )
                    .child(
                        btn("wizard-close", "Закрыть", OK).on_press(|s: &mut State, tx: &mut Tx| {
                            finish_wizard(s);
                            tx.close_window();
                        }),
                    ),
            );
        }
    }
    col()
        .key("wizard-screen")
        .w_full()
        .gap(12.0)
        .child(panel_card(&format!("wizard-step-{step}"), title, rows))
}

/// Значения `set_settings` из формы настроек: уходят все поля независимо от
/// выбранной вкладки («Основные»/«Расширенные»).
const CHARACTER_NICKNAMES_LIMIT: usize = 100;

/// Один ник из поля ввода: без пробелов, запятых и точек с запятой; остальное
/// проверяет `clean_character` (2–24 символа, буквы/цифры/спецсимволы, без мусора).
fn nickname_from_input(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_whitespace() || c == ',' || c == ';')
    {
        return None;
    }
    loottrack_ui::engine::parser::clean_character(text)
}

#[cfg(test)]
fn test_nick_edit(text: &str) -> TextEdit {
    let mut edit = TextEdit::default();
    edit.text = text.to_string();
    edit
}

/// Добавляет ник из поля ввода в справочник (Enter или «Добавить»).
fn add_character_nick(s: &mut crate::hud::State) {
    let raw = s.panel.cfg_character_nicknames.text.clone();
    let Some(nick) = nickname_from_input(&raw) else {
        s.panel.error = "ник: 2–24 символа, буквы/цифры/спецсимволы, без пробелов и запятых".to_string();
        s.panel.status.clear();
        return;
    };
    if s.panel
        .character_nicknames
        .iter()
        .any(|x| loottrack_ui::engine::parser::same_character(x, &nick))
    {
        s.panel.error = "такой ник уже есть в справочнике".to_string();
        s.panel.status.clear();
        return;
    }
    if s.panel.character_nicknames.len() >= CHARACTER_NICKNAMES_LIMIT {
        s.panel.error = "в справочнике уже 100 ников".to_string();
        s.panel.status.clear();
        return;
    }
    s.panel.character_nicknames.push(nick);
    s.panel.cfg_character_nicknames.text.clear();
    s.panel.error.clear();
    s.panel.status = "ник добавлен — нажми «Сохранить настройки»".to_string();
}

/// Сохраняет изменение выбранного ника в справочнике (Enter или «Сохранить»).
fn save_character_nick_edit(s: &mut crate::hud::State) {
    let Some((idx, edit)) = s.panel.character_nick_edit.as_ref() else {
        return;
    };
    let idx = *idx;
    let raw = edit.text.clone();
    let Some(nick) = nickname_from_input(&raw) else {
        s.panel.error = "ник: 2–24 символа, буквы/цифры/спецсимволы, без пробелов и запятых".to_string();
        s.panel.status.clear();
        return;
    };
    if s.panel
        .character_nicknames
        .iter()
        .enumerate()
        .any(|(j, x)| j != idx && loottrack_ui::engine::parser::same_character(x, &nick))
    {
        s.panel.error = "такой ник уже есть в справочнике".to_string();
        s.panel.status.clear();
        return;
    }
    if let Some(slot) = s.panel.character_nicknames.get_mut(idx) {
        *slot = nick;
        s.panel.character_nick_edit = None;
        s.panel.error.clear();
        s.panel.status = "ник изменён — нажми «Сохранить настройки»".to_string();
    }
}

/// Удаляет ник из справочника по индексу.
fn remove_character_nick(s: &mut crate::hud::State, idx: usize) {
    if idx < s.panel.character_nicknames.len() {
        s.panel.character_nicknames.remove(idx);
        s.panel.character_nick_edit = None;
        s.panel.error.clear();
        s.panel.status = "ник удалён — нажми «Сохранить настройки»".to_string();
    }
}

fn settings_save_values(p: &PanelState) -> Value {
    let threshold = num(&p.cfg_fx_threshold.text);
    let duration = float_num(&p.cfg_fx_duration.text).clamp(0.5, 10.0);
    let intensity = (float_num(&p.cfg_fx_intensity.text) / 100.0).clamp(0.5, 2.0);
    let card_scale = (float_num(&p.cfg_fx_card_scale.text) / 100.0).clamp(0.5, 1.5);
    let card_x = float_num(&p.cfg_fx_card_x.text).round().clamp(-2000.0, 2000.0) as i64;
    let card_y = float_num(&p.cfg_fx_card_y.text).round().clamp(-2000.0, 2000.0) as i64;
    // Кнопка «Сохранить настройки» валидирует поля заранее; сюда попадают
    // нормализованные значения (при прямом вызове с пустыми полями — дефолты).
    let hk = crate::hotkeys::validate(
        &p.cfg_pause_key.text,
        &p.cfg_toggle_key.text,
        &p.cfg_panel_key.text,
    )
    .unwrap_or_default();
    json!({
        "values": {
            "hotkeys": {
                "pause": hk.pause,
                "toggle": hk.toggle,
                "panel": hk.panel,
            },
            "engine": {
                "interval": float_num(&p.cfg_interval.text),
                "autosave_seconds": num(&p.cfg_autosave.text),
                "force_ocr_seconds": float_num(&p.cfg_force_ocr.text),
                "location_scan_seconds": num(&p.cfg_loc_scan.text),
                "fuzzy_threshold": float_num(&p.cfg_fuzzy.text),
                "fuzzy_max_distance": fuzzy_distance_value(&p.cfg_fuzzy_distance.text),
                "ocr_lang": p.cfg_ocr_lang.text.trim().to_string(),
                "ocr_workers": ocr_workers_value(&p.cfg_ocr_workers.text),
                "character_nicknames": p.character_nicknames.clone(),
                "excluded_locations": excluded_locations_value(p),
                "exp_enabled": p.cfg_exp_enabled,
                "exp_hud": p.cfg_exp_hud,
            },
            "alerts": {
                "volume": (float_num(&p.cfg_volume.text) / 100.0).clamp(0.0, 1.0),
            },
            "fx": {
                "threshold": threshold,
                "duration_seconds": duration,
                "intensity": intensity,
                "monitor": p.fx_monitor,
                "card_scale": card_scale,
                "card_offset_x": card_x,
                "card_offset_y": card_y,
            },
            "supporters": {
                "thanks": p.cfg_supporters_thanks,
            },
            "cards": {
                "sign_price": num(&p.cfg_card_sign_price.text),
            }
        }
    })
}

/// Карточка «Профили серверов» в «Настройках → Основные».
fn profiles_card(s: &State) -> El {
    let p = &s.panel;
    let active = if p.profiles_active_name.is_empty() {
        "—".to_string()
    } else {
        p.profiles_active_name.clone()
    };
    settings_card(
        "card-profiles",
        "ПРОФИЛИ СЕРВЕРОВ",
        vec![
            text(format!("Активный профиль: {active}"))
                .font(BODY)
                .color(TEXT)
                .key("profiles-active-name"),
            text("У каждого сервера свои цены, синонимы, неизвестные, сессии и аналитика. Новый профиль получает копию цен и синонимов базового профиля.")
                .font(SECTION)
                .color(DIM),
            row().gap(8.0).child(
                btn("profiles-open", "Управление профилями", GOLD)
                    .help("Открыть меню профилей: переключение, создание, переименование, удаление")
                    .on_press(|s: &mut State| {
                        s.panel.profiles_open = true;
                        s.panel.profile_rename = None;
                        s.panel.profile_new_name.text.clear();
                        request(s, "get_profiles", None);
                    }),
            ),
        ],
    )
}

/// Отдельная менюшка «Профили серверов» (модальное окно в настройках).
fn profiles_modal(s: &State) -> El {
    let p = &s.panel;
    let mut list = col()
        .key("profiles-list")
        .w_full()
        .gap(4.0)
        .max_h(260.0)
        .scroll(ScrollSpec { stick_bottom: false });
    if p.profiles.is_empty() {
        list.push_child(empty_state("Профили не загружены"));
    }
    for pr in &p.profiles {
        let id_switch = pr.id.clone();
        let id_rename = pr.id.clone();
        let name_rename = pr.name.clone();
        let id_del = pr.id.clone();
        let name_del = pr.name.clone();
        let mut row_el = row()
            .key(format!("profile-row-{}", pr.id))
            .w_full()
            .gap(8.0)
            .padding(8.0)
            .items_center()
            .radius(8.0)
            .fill(CARD)
            .child(
                text(pr.name.clone())
                    .font(BODY)
                    .color(if pr.active { GOLD } else { TEXT })
                    .grow(1.0)
                    .truncate()
                    .help(pr.name.clone()),
            );
        if pr.active {
            row_el = row_el.child(text("активный").font(SECTION).color(OK).key(format!("profile-active-{}", pr.id)));
        }
        if pr.base {
            row_el = row_el.child(text("базовый").font(SECTION).color(DIM).key(format!("profile-base-{}", pr.id)));
        }
        let renaming = p
            .profile_rename
            .as_ref()
            .map(|(rid, _)| rid == &pr.id)
            .unwrap_or(false);
        if renaming {
            let edit = &p.profile_rename.as_ref().unwrap().1;
            row_el = row_el
                .child(
                    field(&format!("profile-rename-input-{}", pr.id), edit, 220.0)
                        .on_edit(|s: &mut State| &mut s.panel.profile_rename.as_mut().unwrap().1),
                )
                .child(
                    btn(&format!("profile-rename-save-{}", pr.id), "Сохранить", OK)
                        .help("Сохранить новое имя профиля")
                        .on_press(move |s: &mut State| {
                            let name = s
                                .panel
                                .profile_rename
                                .as_ref()
                                .map(|(_, e)| e.text.trim().to_string())
                                .unwrap_or_default();
                            request(s, "rename_profile", Some(json!({ "id": id_rename.clone(), "name": name })));
                        }),
                )
                .child(
                    btn(&format!("profile-rename-cancel-{}", pr.id), "Отмена", DIM).on_press(|s: &mut State| {
                        s.panel.profile_rename = None;
                    }),
                );
        } else {
            if !pr.active {
                row_el = row_el.child(
                    btn(&format!("profile-switch-{}", pr.id), "Переключить", GOLD)
                        .help("Сделать профиль активным: текущая сессия сохранится под старым, начнётся новая")
                        .on_press(move |s: &mut State| {
                            request(s, "switch_profile", Some(json!({ "id": id_switch.clone() })));
                        }),
                );
            }
            row_el = row_el.child(
                btn(&format!("profile-rename-{}", pr.id), "Переименовать", DIM)
                    .help("Изменить имя профиля")
                    .on_press(move |s: &mut State| {
                        let mut edit = TextEdit::default();
                        edit.text = name_rename.clone();
                        s.panel.profile_rename = Some((id_rename.clone(), edit));
                    }),
            );
            if !pr.base && !pr.active {
                row_el = row_el.child(
                    btn(&format!("profile-delete-{}", pr.id), "Удалить", DANGER)
                        .help("Удалить профиль вместе с его ценами, синонимами и сессиями (с подтверждением)")
                        .on_press(move |s: &mut State| {
                            s.panel.profiles_open = false;
                            s.panel.profile_rename = None;
                            s.panel.confirm = Some(Confirm {
                                question: format!(
                                    "Удалить профиль «{name_del}»? Все его цены, синонимы и сессии будут удалены безвозвратно."
                                ),
                                action: ConfirmAction::DeleteProfile(id_del.clone(), name_del.clone()),
                            });
                        }),
                );
            }
        }
        list.push_child(row_el);
    }
    let mut card = col()
        .key("profiles-card")
        .w(660.0)
        .max_h(540.0)
        .gap(10.0)
        .padding(14.0)
        .radius(10.0)
        .fill(CARD_HI)
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
        )
        .child(
            row()
                .w_full()
                .items_center()
                .child(text("ПРОФИЛИ СЕРВЕРОВ").font(BODY).color(TEXT))
                .child(el().grow(1.0))
                .child(
                    btn("profiles-close", "×", DIM).on_press(|s: &mut State| {
                        s.panel.profiles_open = false;
                        s.panel.profile_rename = None;
                    }),
                ),
        )
        .child(
            text("Цены, синонимы, неизвестные, сессии и аналитика у каждого профиля свои. При переключении текущая сессия сохраняется под старым профилем и начинается новая.")
                .font(SECTION)
                .color(DIM),
        )
        .child(list)
        .child(
            row()
                .key("profile-create-row")
                .w_full()
                .gap(8.0)
                .items_center()
                .child(field("profile-new-name", &p.profile_new_name, 320.0).on_edit(|s: &mut State| &mut s.panel.profile_new_name))
                .child(
                    btn("profile-create", "Создать профиль", OK)
                        .help("Новый профиль получит копию цен и синонимов базового профиля")
                        .on_press(|s: &mut State| {
                            let name = s.panel.profile_new_name.text.trim().to_string();
                            request(s, "create_profile", Some(json!({ "name": name })));
                        }),
                ),
        );
    if !p.error.is_empty() {
        card = card.child(text(p.error.clone()).font(SECTION).color(DANGER).key("profiles-error"));
    } else if !p.status.is_empty() {
        card = card.child(text(p.status.clone()).font(SECTION).color(DIM).key("profiles-status"));
    }
    col()
        .key("profiles-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })
        .child(card)
}

/// «Зал славы»: ники поддержавших (хронологически, без топа/сумм/дат) с иконкой короны.
/// Пока список пуст — заглушка «Здесь могли быть ВЫ» (ники добавляются в `supporters.json`).
fn hall_of_fame_view() -> El {
    let list = crate::supporters::list();
    let mut root = col().key("fame-section").w_full().gap(12.0);
    if list.is_empty() {
        root.push_child(panel_card(
            "fame-card",
            "ЗАЛ СЛАВЫ",
            vec![row()
                .key("fame-placeholder")
                .w_full()
                .items_center()
                .gap(10.0)
                .padding(8.0)
                .radius(8.0)
                .fill(CARD_HI)
                .child(el().w(29.0).h(24.0).pixels(crate::assets::hall_crown()))
                .child(text("Здесь могли быть ВЫ").font(BODY).color(TEXT))],
        ));
        return root;
    }
    let mut rows: Vec<El> = Vec::new();
    for (i, nick) in list.iter().enumerate() {
        let mut row_el = row()
            .key(format!("fame-row-{i}"))
            .w_full()
            .items_center()
            .gap(10.0)
            .padding(8.0)
            .radius(8.0)
            .fill(CARD_HI)
            .child(el().w(29.0).h(24.0).pixels(crate::assets::hall_crown()))
            .child(text(nick.clone()).font(SECTION).color(TEXT));
        let note = crate::supporters::note_for(nick);
        if !note.is_empty() {
            row_el = row_el.child(text(format!("— {}", note)).font(SECTION).color(DIM));
        }
        rows.push(row_el);
    }
    let mut list_col = col()
        .key("fame-list")
        .w_full()
        .gap(6.0)
        .max_h(420.0)
        .scroll(ScrollSpec { stick_bottom: false });
    for r in rows {
        list_col.push_child(r);
    }
    root.push_child(panel_card(
        "fame-card",
        &format!("ЗАЛ СЛАВЫ · {}", list.len()),
        vec![
            text("Эти игроки поддержали LootTrack — спасибо им!")
                .font(BODY)
                .color(DIM),
            list_col,
        ],
    ));
    root
}

/// Карточка «Справочник ников (OCR)» в «Настройках → Основные»: список ников
/// (добавление по одному через Enter/«Добавить», изменение и удаление строк).
fn character_nicknames_card(p: &PanelState) -> El {
    let mut list = col()
        .key("character-nicks-list")
        .w_full()
        .gap(6.0)
        .max_h(240.0)
        .scroll(ScrollSpec { stick_bottom: false });
    if p.character_nicknames.is_empty() {
        list.push_child(empty_state("Список пуст — добавь ник персонажа."));
    }
    for (i, nick) in p.character_nicknames.iter().enumerate() {
        let editing = p
            .character_nick_edit
            .as_ref()
            .is_some_and(|(idx, _)| *idx == i);
        let mut row_el = row()
            .key(format!("character-nick-row-{i}"))
            .w_full()
            .gap(8.0)
            .padding(8.0)
            .items_center()
            .radius(8.0)
            .fill(CARD);
        if editing {
            let edit = &p.character_nick_edit.as_ref().unwrap().1;
            row_el = row_el
                .child(
                    field(&format!("character-nick-edit-input-{i}"), edit, 320.0)
                        .on_edit(|s: &mut State| &mut s.panel.character_nick_edit.as_mut().unwrap().1)
                        .on_submit(|s: &mut State, _| save_character_nick_edit(s)),
                )
                .child(
                    btn(&format!("character-nick-save-{i}"), "Сохранить", OK)
                        .help("Сохранить изменённый ник")
                        .on_press(|s: &mut State| save_character_nick_edit(s)),
                )
                .child(
                    btn(&format!("character-nick-cancel-{i}"), "Отмена", DIM).on_press(|s: &mut State| {
                        s.panel.character_nick_edit = None;
                        s.panel.error.clear();
                    }),
                );
        } else {
            let nick_for_edit = nick.clone();
            row_el = row_el
                .child(
                    text(nick.clone())
                        .key(format!("character-nick-name-{i}"))
                        .font(BODY)
                        .color(TEXT)
                        .grow(1.0)
                        .truncate()
                        .help(nick.clone()),
                )
                .child(
                    btn(&format!("character-nick-edit-{i}"), "Изменить", DIM)
                        .help("Изменить ник в справочнике")
                        .on_press(move |s: &mut State| {
                            let mut edit = TextEdit::default();
                            edit.text = nick_for_edit.clone();
                            s.panel.character_nick_edit = Some((i, edit));
                            s.panel.error.clear();
                        }),
                )
                .child(
                    btn(&format!("character-nick-delete-{i}"), "Удалить", DANGER)
                        .help("Удалить ник из справочника")
                        .on_press(move |s: &mut State| remove_character_nick(s, i)),
                );
        }
        list.push_child(row_el);
    }
    let add_row = row()
        .key("character-nick-add-row")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            field("cfg-character-nicknames-input", &p.cfg_character_nicknames, 420.0)
                .on_edit(|s: &mut State| &mut s.panel.cfg_character_nicknames)
                .on_submit(|s: &mut State, _| add_character_nick(s)),
        )
        .child(
            btn("character-nickname-add", "Добавить", GOLD)
                .help("Добавить ник в справочник (или нажми Enter в поле)")
                .on_press(|s: &mut State| add_character_nick(s)),
        );
    settings_card(
        "card-character-nicknames",
        "СПРАВОЧНИК НИКОВ (OCR)",
        vec![
            text("Ники твоих персонажей — по одному: введи ник и нажми Enter или «Добавить». OCR подбирает ближайший ник из списка и исправляет опечатки (кириллица/латиница, цифры, спецсимволы).")
                .font(SECTION)
                .color(DIM)
                .wrap(),
            list,
            add_row,
            text("Ник — 2–24 символа, без пробелов, запятых и точек с запятой. После изменений нажми «Сохранить настройки».")
                .font(SECTION)
                .color(DIM)
                .wrap(),
        ],
    )
}

fn settings_view(s: &State) -> El {
    let p = &s.panel;
    let mut tier_rows: Vec<El> = Vec::new();
    for (index, (threshold, sound, animation)) in p.alert_tiers.iter().enumerate() {
        let play_name = sound.clone();
        let animation_preview = animation.clone();
        let edit_threshold = *threshold;
        let edit_sound = sound.clone();
        let edit_animation = animation.clone();
        tier_rows.push(
            row()
                .key(format!("tier-{index}"))
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text(hud::money(*threshold)).font(BODY).color(TEXT))
                .child(el().grow(1.0))
                .child(text(sound.clone()).font(SECTION).color(DIM))
                .child(text(anim_label(animation)).font(SECTION).color(GOLD))
                .child(
                    btn(&format!("tier-fx-{index}"), "▶ FX", DIM)
                        .help("Показать выбранный эффект")
                        .on_press(move |s: &mut State| {
                            preview_fx(s, &animation_preview);
                        }),
                )
                .child(
                    btn(&format!("tier-edit-{index}"), "Изменить", GOLD)
                        .help("Подставить порог, звук и анимацию в форму")
                        .on_press(move |s: &mut State| {
                            s.panel.tier_edit = Some(index);
                            s.panel.new_threshold.text = hud::money(edit_threshold);
                            s.panel.new_sound.text = edit_sound.clone();
                            s.panel.new_animation = edit_animation.clone();
                            s.panel.status = format!("редактирование порога {}", hud::money(edit_threshold));
                        }),
                )
                .child(
                    btn(&format!("tier-play-{index}"), "▶", OK)
                        .help("Прослушать звук")
                        .on_press(move |s: &mut State| {
                            request(s, "preview_sound", Some(json!({ "name": play_name.clone() })));
                        }),
                )
                .child(
                    btn(&format!("tier-del-{index}"), "Удалить", DANGER)
                        .help("Удалить порог")
                        .on_press(move |s: &mut State| {
                            let mut tiers = s.panel.alert_tiers.clone();
                            if index < tiers.len() {
                                tiers.remove(index);
                            }
                            s.panel.tier_edit = None;
                            send_tiers(s, &tiers);
                        }),
                ),
        );
    }
    let sounds_hint = if p.sounds.is_empty() {
        "звуки не загружены".to_string()
    } else {
        format!("доступные звуки: {}", p.sounds.iter().take(8).cloned().collect::<Vec<_>>().join(", "))
    };
    let mut tier_card_rows = tier_rows;
    tier_card_rows.push(
        row()
            .key("tier-add")
            .w_full()
            .gap(6.0)
            .items_center()
            .child(text("Порог").font(SECTION).color(DIM))
            .child(threshold_field(&p.new_threshold, 80.0))
            .child(field("tier-sound", &p.new_sound, 150.0).on_edit(|s: &mut State| &mut s.panel.new_sound))
            .child(
                btn("tier-pick", "Выбрать звук", GOLD).on_press(|s: &mut State| {
                    s.panel.picker = Some("sound".to_string());
                    s.panel.picker_filter.text.clear();
                }),
            )
            .child(
                btn("tier-anim-pick", "Выбрать анимацию", GOLD).on_press(|s: &mut State| {
                    s.panel.picker = Some("animation".to_string());
                    s.panel.picker_filter.text.clear();
                }),
            )
            .child(text(anim_label(&p.new_animation)).font(SECTION).color(DIM))
            .child(
                btn("tier-add-btn", if p.tier_edit.is_some() { "Сохранить" } else { "Добавить" }, OK).on_press(|s: &mut State| {
                    let threshold = num(&s.panel.new_threshold.text);
                    let sound = s.panel.new_sound.text.trim().to_string();
                    let animation = if s.panel.new_animation.is_empty() {
                        "none".to_string()
                    } else {
                        s.panel.new_animation.clone()
                    };
                    if threshold <= 0 {
                        s.panel.error = "порог должен быть больше нуля".to_string();
                        return;
                    }
                    let mut tiers = s.panel.alert_tiers.clone();
                    match s.panel.tier_edit {
                        Some(index) if index < tiers.len() => {
                            tiers[index] = (threshold, sound, animation);
                        }
                        _ => tiers.push((threshold, sound, animation)),
                    }
                    tiers.sort_by_key(|(t, _, _)| std::cmp::Reverse(*t));
                    s.panel.tier_edit = None;
                    send_tiers(s, &tiers);
                }),
            )
            .child(
                btn("tier-clear", "Очистить", DIM).on_press(|s: &mut State| {
                    s.panel.tier_edit = None;
                    s.panel.new_threshold.text.clear();
                    s.panel.new_sound.text.clear();
                    s.panel.new_animation.clear();
                }),
            ),
    );
    tier_card_rows.push(
        text("порог — сумма в голде, звук — файл из sounds, анимация — один или несколько эффектов (галочки, срабатывают одновременно)")
            .font(SECTION)
            .color(DIM),
    );
    tier_card_rows.push(
        row()
            .gap(8.0)
            .child(
                btn("tiers-save", "Сохранить пороги", OK)
                    .help("Применить список порогов сразу")
                    .on_press(|s: &mut State| {
                        let tiers = s.panel.alert_tiers.clone();
                        send_tiers(s, &tiers);
                    }),
            )
            .child(
                btn("tier-preview", "Прослушать", DIM).on_press(|s: &mut State| {
                    request(
                        s,
                        "preview_sound",
                        Some(json!({ "name": s.panel.new_sound.text.trim() })),
                    )
                }),
            ),
    );
    tier_card_rows.push(text(sounds_hint).font(SECTION).color(DIM));

    let mut fx_rows: Vec<El> = vec![
        setting_line(
            "Порог эффекта",
            "cfg-fx-threshold",
            &p.cfg_fx_threshold,
            110.0,
            "0 — показывать все дропы с выбранной анимацией",
        ),
        setting_line(
            "Длительность, с",
            "cfg-fx-duration",
            &p.cfg_fx_duration,
            90.0,
            "обычный дроп; дорогой — на 2 с дольше",
        ),
        setting_line(
            "Интенсивность, %",
            "cfg-fx-intensity",
            &p.cfg_fx_intensity,
            90.0,
            "50–200%: множитель количества частиц эффектов (карты, монеты, искры и т.д.)",
        ),
        setting_line(
            "Масштаб уведомления, %",
            "cfg-fx-card-scale",
            &p.cfg_fx_card_scale,
            90.0,
            "50–150%: размер карточки дропа (100% — базовый 700×120)",
        ),
        setting_line(
            "Сдвиг уведомления по X, px",
            "cfg-fx-card-x",
            &p.cfg_fx_card_x,
            90.0,
            "смещение карточки от центра: минус — влево, плюс — вправо",
        ),
        setting_line(
            "Сдвиг уведомления по Y, px",
            "cfg-fx-card-y",
            &p.cfg_fx_card_y,
            90.0,
            "смещение карточки от верха: минус — выше, плюс — ниже",
        ),
    ];
    if p.fx_monitors.len() > 1 {
        let mut monitor_row = row()
            .key("fx-monitors")
            .w_full()
            .items_center()
            .gap(6.0)
            .child(text("Монитор").font(SECTION).color(DIM));
        for (index, label) in p.fx_monitors.iter().enumerate() {
            let active = p.fx_monitor == index;
            monitor_row = monitor_row.child(
                btn(
                    &format!("fx-monitor-{index}"),
                    label.as_str(),
                    if active { GOLD } else { DIM },
                )
                .on_press(move |s: &mut State| {
                    s.panel.fx_monitor = index;
                    crate::apply_fx_monitor(index);
                    request(
                        s,
                        "set_settings",
                        Some(json!({ "values": { "fx": { "monitor": index } } })),
                    );
                }),
            );
        }
        fx_rows.push(monitor_row);
    } else {
        fx_rows.push(text("Монитор: основной (других нет)").font(SECTION).color(DIM));
    }
    let thanks_on = p.cfg_supporters_thanks;
    fx_rows.push(
        row()
            .key("fx-supporters-thanks")
            .w_full()
            .items_center()
            .gap(8.0)
            .child(
                btn(
                    "supporters-thanks-toggle",
                    if thanks_on { "☑" } else { "☐" },
                    if thanks_on { GOLD } else { DIM },
                )
                .help("Показывать ники поддержки при ценном дропе")
                .on_press(|s: &mut State| {
                    s.panel.cfg_supporters_thanks = !s.panel.cfg_supporters_thanks;
                }),
            )
            .child(
                text("Показывать ники поддержки при ценном дропе")
                    .font(SECTION)
                    .color(if thanks_on { TEXT } else { DIM }),
            )
            .child(
                text("(плашка «Спасибо, <ник>!» на краю экрана, без звука)")
                    .font(SECTION)
                    .color(DIM),
            ),
    );
    let fx_card = settings_card("card-fx", "ЭФФЕКТ ДРОПА", fx_rows);

    let scale_percent = (s.scale * 100.0).round() as i32;
    let scale_row = row()
        .key("scale-row")
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text("Масштаб интерфейса").font(SECTION).color(DIM))
        .child(
            btn("scale-minus", "−10%", GOLD)
                .help("Уменьшить масштаб HUD и панели")
                .on_press(|s: &mut State| change_scale(s, -0.1)),
        )
        .child(
            text(format!("{scale_percent}%"))
                .key("scale-value")
                .font(BODY)
                .color(TEXT),
        )
        .child(
            btn("scale-plus", "+10%", GOLD)
                .help("Увеличить масштаб HUD и панели")
                .on_press(|s: &mut State| change_scale(s, 0.1)),
        )
        .child(
            btn("scale-100", "100%", DIM)
                .help("Вернуть масштаб 100%")
                .on_press(|s: &mut State| apply_scale(s, 1.0)),
        );
    let scale_card = settings_card(
        "card-interface",
        "ИНТЕРФЕЙС",
        vec![
            scale_row,
            text("Масштаб 50–150% с шагом 10%; действует на HUD и панель (все вкладки)")
                .font(SECTION)
                .color(DIM),
        ],
    );
    let theme_card = settings_card(
        "card-theme",
        "ОФОРМЛЕНИЕ HUD",
        vec![
            row()
                .key("theme-row")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text("Тема").font(SECTION).color(DIM))
                .child(
                    btn(
                        "theme-glass",
                        "Glass",
                        if s.theme == Theme::Glass { GOLD } else { DIM },
                    )
                    .help("Glass — полупрозрачный HUD (по умолчанию)")
                    .on_press(|s: &mut State| apply_hud_theme(s, Theme::Glass)),
                )
                .child(
                    btn(
                        "theme-royal",
                        "Royal Quest",
                        if s.theme == Theme::Royal { GOLD } else { DIM },
                    )
                    .help("Пергаментная таблица, глянцевые кнопки, стальная рамка")
                    .on_press(|s: &mut State| apply_hud_theme(s, Theme::Royal)),
                ),
            text("Glass — полупрозрачный HUD (по умолчанию).")
                .font(SECTION)
                .color(DIM),
            text("Royal Quest — пергаментная таблица, крупные иконки, красная «Пауза» и зелёная «Продолжить»")
                .font(SECTION)
                .color(DIM),
        ],
    );

    let exp_card = settings_card(
        "card-engine",
        "ОПЫТ И УБИЙСТВА",
        vec![
            row()
                .key("engine-exp-row")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    btn(
                        "engine-exp-toggle",
                        "Опыт: вкл",
                        if p.cfg_exp_enabled && p.cfg_exp_hud { GOLD } else { DIM },
                    )
                    .help("Считывать опыт и убийства и показывать строки опыта на HUD")
                    .on_press(|s: &mut State| {
                        s.panel.cfg_exp_enabled = true;
                        s.panel.cfg_exp_hud = true;
                        request(
                            s,
                            "set_settings",
                            Some(json!({ "values": { "engine": {
                                "exp_enabled": true, "exp_hud": true
                            } } })),
                        );
                    }),
                )
                .child(
                    btn(
                        "engine-exp-hud-toggle",
                        "Скрыть из худа",
                        if p.cfg_exp_enabled && !p.cfg_exp_hud { GOLD } else { DIM },
                    )
                    .help("Считывать опыт и убийства и сохранять в историю сессии, но не показывать на HUD")
                    .on_press(|s: &mut State| {
                        s.panel.cfg_exp_enabled = true;
                        s.panel.cfg_exp_hud = false;
                        request(
                            s,
                            "set_settings",
                            Some(json!({ "values": { "engine": {
                                "exp_enabled": true, "exp_hud": false
                            } } })),
                        );
                    }),
                )
                .child(
                    btn(
                        "engine-exp-off",
                        "Полностью выключить",
                        if !p.cfg_exp_enabled { GOLD } else { DIM },
                    )
                    .help("Не читать и не считать опыт и убийства; HUD без строк опыта")
                    .on_press(|s: &mut State| {
                        s.panel.cfg_exp_enabled = false;
                        s.panel.cfg_exp_hud = false;
                        request(
                            s,
                            "set_settings",
                            Some(json!({ "values": { "engine": {
                                "exp_enabled": false, "exp_hud": false
                            } } })),
                        );
                    }),
                ),
            text("вкл — считать и показывать на HUD · скрыть — считать и сохранять в историю без строк на HUD · выкл — не читать и не считать")
                .font(SECTION)
                .color(DIM),
        ],
    );

    let regions_card = settings_card(
        "regions-card",
        "ОБЛАСТИ ЗАХВАТА",
        vec![
            if p.regions_text.is_empty() {
                text("данные не запрошены").font(SECTION).color(DIM)
            } else {
                text(p.regions_text.clone()).font(SECTION).color(TEXT)
            },
            row()
                .gap(8.0)
                .child(
                    btn("regions-pick", "Выбрать области", GOLD)
                        .help("Выделить чат, локацию, опыт и ник персонажа (опыт и ник можно пропустить)")
                        .on_press(|s: &mut State| {
                            s.panel.status = "открываю окно выбора…".to_string();
                            request(s, "pick_regions", None);
                        }),
                )
                .child(
                    btn("regions-check", "Проверить OCR", DIM)
                        .help("Прочитать области и показать, что видит OCR")
                        .on_press(|s: &mut State| request(s, "check_regions", None)),
                ),
            if p.regions_check.is_empty() {
                text("").h(0.0)
            } else {
                text(p.regions_check.clone()).font(SECTION).color(TEXT)
            },
        ],
    );

    let cards_card = settings_card(
        "card-cards",
        "КАРТЫ",
        vec![
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text("Цена знака").font(BODY).color(TEXT))
                .child(el().grow(1.0))
                .child(
                    field("card-sign-price", &p.cfg_card_sign_price, 130.0).on_edit(|s: &mut State| {
                        hud::format_money_input(&mut s.panel.cfg_card_sign_price);
                        &mut s.panel.cfg_card_sign_price
                    }),
                )
                .child(
                    btn("card-sign-save", "Сохранить", OK)
                        .help("Сохранить цену знака для расчёта стоимости карт")
                        .on_press(|s: &mut State| {
                            request(
                                s,
                                "set_settings",
                                Some(json!({
                                    "values": {
                                        "cards": {
                                            "sign_price": num(&s.panel.cfg_card_sign_price.text),
                                        }
                                    }
                                })),
                            );
                        }),
                ),
            text("цена карты = знаки × цена знака; цена карты в списке выше расчётной — используется она")
                .font(SECTION)
                .color(DIM),
        ],
    );

    let sound_card = settings_card(
        "card-sound",
        "ЗВУК ОПОВЕЩЕНИЯ",
        vec![
            setting_line("Громкость, %", "cfg-volume", &p.cfg_volume, 90.0, "0–100; применяется к звукам порогов"),
            text("имя файла из папки sounds").font(SECTION).color(DIM),
            row()
                .gap(8.0)
                .child(field("sound-preview", &p.sound_preview, 240.0).on_edit(|s: &mut State| &mut s.panel.sound_preview))
                .child(
                    btn("sound-play", "Прослушать", DIM)
                        .help("Проиграть указанный звук")
                        .on_press(|s: &mut State| {
                            request(s, "preview_sound", Some(json!({ "name": s.panel.sound_preview.text.trim() })))
                        }),
                ),
            row().gap(8.0).child(
                btn("sound-open-dir", "Открыть папку со звуками", DIM)
                    .help("Открыть папку sounds рядом с программой (можно добавлять свои mp3 и wav)")
                    .on_press(|_: &mut State| crate::open_sounds_dir()),
            ),
        ],
    );

    let ocr_card = settings_card(
        "card-engine-ocr",
        "ОБРАБОТКА ЧАТА И OCR",
        vec![
            setting_line("Интервал, с", "cfg-interval", &p.cfg_interval, 90.0, "как часто движок смотрит чат"),
            setting_line("Принудительный OCR, с", "cfg-force-ocr", &p.cfg_force_ocr, 90.0, "страховка, если картинка долго не меняется"),
            setting_line("Скан локаций, с", "cfg-loc-scan", &p.cfg_loc_scan, 90.0, "как часто перечитывать название локации"),
            setting_line("Языки OCR", "cfg-ocr-lang", &p.cfg_ocr_lang, 140.0, "например rus+eng"),
            setting_line(
                "Экземпляры OCR",
                "cfg-ocr-workers",
                &p.cfg_ocr_workers,
                90.0,
                "auto — 1, до 5 при нагрузке; или 1..5",
            ),
            text(if s.stats.paused {
                "OCR: пауза".to_string()
            } else if s.stats.ocr_lag >= 10 {
                format!("OCR отстаёт: {} с", s.stats.ocr_lag)
            } else {
                "OCR: в норме".to_string()
            })
            .font(SECTION)
            .color(if s.stats.ocr_lag >= 10 && !s.stats.paused { WARN } else { DIM }),
        ],
    );

    let session_card = settings_card(
        "card-session",
        "СЕССИИ И ПОИСК",
        vec![
            setting_line("Автосохранение, с", "cfg-autosave", &p.cfg_autosave, 90.0, "как часто сохранять текущую сессию"),
            setting_line("Порог нечёткого поиска", "cfg-fuzzy", &p.cfg_fuzzy, 90.0, "0.82 — баланс точности и совпадений"),
            setting_line(
                "Допуск опечаток (0–2 буквы)",
                "cfg-fuzzy-distance",
                &p.cfg_fuzzy_distance,
                90.0,
                "Левенштейн по имени: 0 — выкл, 1–2 правки (по умолчанию 2)",
            ),
        ],
    );

    let service_card = settings_card(
        "card-service",
        "СЕРВИС",
        vec![row()
            .gap(8.0)
            .child(
                btn("open-data", "Открыть папку данных", DIM)
                    .help("Настройки, база loottrack.db, сессии и логи")
                    .on_press(|_: &mut State| crate::open_data_dir()),
            )
            .child(
                btn("open-log", "Открыть лог", DIM)
                    .help("loottrack.log — диагностика")
                    .on_press(|_: &mut State| crate::open_log_file()),
            )
            .child(
                btn("open-trace", "Открыть trace", DIM)
                    .help("trace.log — трассировка OCR")
                    .on_press(|_: &mut State| crate::open_trace_file()),
            )],
    );

    let mut tabs = row()
        .key("settings-tabs")
        .gap(4.0)
        .padding(4.0)
        .radius(10.0)
        .fill(INPUT)
        .border_gradient(1.0, BORDER, BORDER)
        .items_center();
    for tab in SettingsTab::ALL {
        let active = p.settings_tab == tab;
        let hint = match tab {
            SettingsTab::General => "Общее: интерфейс, тема HUD, опыт и убийства, горячие клавиши",
            SettingsTab::Capture => "Захват и OCR: области, справочник ников, обработка чата и OCR",
            SettingsTab::Alerts => "Оповещения: пороги, звук, эффект дропа",
            SettingsTab::Trophies => "Трофеи и цены: карты, мирные локации",
            SettingsTab::Profiles => "Профили серверов",
            SettingsTab::Service => "Сервис: сессии и поиск, папка данных, сброс",
        };
        let mut tab_btn = el()
            .key(format!("settings-tab-{}", tab.key()))
            .label(tab.label())
            .help(hint)
            .role("button")
            .focusable(true)
            .h(30.0)
            .padding(10.0)
            .radius(7.0)
            .fill(if active { CARD_HI } else { INPUT })
            .hover_fill(if active { CARD_HI } else { CARD })
            .items_center()
            .child(text(tab.label()).font(BTN).color(if active { GOLD } else { DIM }));
        if active {
            tab_btn = tab_btn.border_gradient(1.0, GOLD_BORDER, GOLD_BORDER);
        }
        tabs.push_child(tab_btn.on_press(move |s: &mut State| {
            s.panel.settings_tab = tab;
        }));
    }

    let mut root = col().key("settings-section").w_full().gap(12.0);
    if p.wizard_step == 0 && !p.regions_text.is_empty() && (!p.has_chat || !p.has_location) {
        root.push_child(
            row()
                .key("regions-missing-banner")
                .w_full()
                .items_center()
                .gap(10.0)
                .padding(12.0)
                .radius(8.0)
                .fill(WARN_SOFT)
                .border_gradient(1.0, WARN, WARN)
                .child(
                    text("Области не заданы — без чата и локации подсчёт не работает.")
                        .font(SECTION)
                        .color(WARN),
                )
                .child(el().grow(1.0))
                .child(
                    btn("regions-start-wizard", "Настроить", GOLD).on_press(|s: &mut State| {
                        s.panel.wizard_step = 1;
                        s.panel.check_done = false;
                        s.panel.error.clear();
                        s.panel.status.clear();
                    }),
                ),
        );
    }
    root.push_child(tabs);
    root.push_child(
        row()
            .key("settings-actions")
            .w_full()
            .gap(10.0)
            .items_center()
            .child(
                btn("settings-save", "Сохранить настройки", BG)
                    .help("Отправить движку все изменения настроек (с любой вкладки)")
                    .h(42.0)
                    .padding(14.0)
                    .fill(GOLD)
                    .border_gradient(1.0, GOLD, GOLD)
                    .on_press(|s: &mut State| {
                        let hk = match crate::hotkeys::validate(
                            &s.panel.cfg_pause_key.text,
                            &s.panel.cfg_toggle_key.text,
                            &s.panel.cfg_panel_key.text,
                        ) {
                            Ok(hk) => hk,
                            Err(err) => {
                                s.panel.error = format!("горячие клавиши: {err}");
                                s.panel.status.clear();
                                return;
                            }
                        };
                        s.panel.cfg_pause_key.text = crate::hotkeys::display_hotkey(&hk.pause);
                        s.panel.cfg_toggle_key.text = crate::hotkeys::display_hotkey(&hk.toggle);
                        s.panel.cfg_panel_key.text = crate::hotkeys::display_hotkey(&hk.panel);
                        let threshold = num(&s.panel.cfg_fx_threshold.text);
                        let duration = float_num(&s.panel.cfg_fx_duration.text).clamp(0.5, 10.0);
                        let intensity = (float_num(&s.panel.cfg_fx_intensity.text) / 100.0).clamp(0.5, 2.0);
                        let monitor = s.panel.fx_monitor;
                        let payload = settings_save_values(&s.panel);
                        let thanks = s.panel.cfg_supporters_thanks;
                        let card_scale = (float_num(&s.panel.cfg_fx_card_scale.text) / 100.0).clamp(0.5, 1.5);
                        let card_x = float_num(&s.panel.cfg_fx_card_x.text).round().clamp(-2000.0, 2000.0);
                        let card_y = float_num(&s.panel.cfg_fx_card_y.text).round().clamp(-2000.0, 2000.0);
                        request(s, "set_settings", Some(payload));
                        crate::apply_fx_settings(
                            threshold,
                            duration as f32,
                            intensity as f32,
                            monitor,
                            thanks,
                            card_scale as f32,
                            card_x as f32,
                            card_y as f32,
                        );
                    }),
            )
            .child(
                text("Изменения применяются целиком — со всех вкладок")
                    .font(SMALL)
                    .color(FAINT),
            ),
    );
    let factory_reset_card = panel_card(
        "card-factory-reset",
        "СБРОС",
        vec![
            text("Настройки и области захвата вернутся к заводским, снова откроется мастер первого запуска. База цен, сессии и аналитика сохранятся.")
                .font(SECTION)
                .color(DIM),
            row().gap(10.0).child(
                btn("settings-reset", "Заводские настройки", DANGER)
                    .help("Сбросить настройки и области захвата к заводским (с подтверждением)")
                    .on_press(|s: &mut State| {
                        s.panel.confirm = Some(Confirm {
                            question: "Сбросить настройки и области захвата до заводских? База цен, сессии и аналитика сохранятся.".to_string(),
                            action: ConfirmAction::ResetSettings,
                        });
                    }),
            ),
        ],
    );
    match p.settings_tab {
        SettingsTab::General => {
            root.push_child(scale_card);
            root.push_child(theme_card);
            root.push_child(exp_card);
            root.push_child(hotkeys_card(p));
        }
        SettingsTab::Capture => {
            root.push_child(regions_card);
            root.push_child(character_nicknames_card(p));
            root.push_child(ocr_card);
        }
        SettingsTab::Alerts => {
            root.push_child(settings_card("card-tiers", "СРАБАТЫВАНИЯ (ПОРОГ · ЗВУК)", tier_card_rows));
            root.push_child(sound_card);
            root.push_child(fx_card);
        }
        SettingsTab::Trophies => {
            root.push_child(cards_card);
            root.push_child(excluded_card(s));
        }
        SettingsTab::Profiles => {
            root.push_child(profiles_card(s));
        }
        SettingsTab::Service => {
            root.push_child(session_card);
            root.push_child(service_card);
            root.push_child(factory_reset_card);
        }
    }
    root
}

/// Баннер «Доступно обновление» (скрыт, когда открыта модалка или идёт установка).
fn update_banner(s: &State) -> Option<El> {
    let rel = s.update.release.as_ref()?;
    let busy = matches!(
        s.update.phase,
        crate::update::UpdatePhase::Downloading { .. } | crate::update::UpdatePhase::Installing
    );
    if s.update.prompt_open || busy {
        return None;
    }
    let mut banner = row()
        .key("update-banner")
        .w_full()
        .gap(10.0)
        .items_center()
        .padding(10.0)
        .radius(8.0)
        .fill(OK_SOFT)
        .border_gradient(1.0, OK_BORDER, OK_SOFT)
        .child(
            text(format!(
                "Доступно обновление {} (сейчас {})",
                rel.version,
                s.update.version()
            ))
            .font(SECTION)
            .color(OK)
            .grow(1.0)
            .truncate(),
        )
        .child(
            btn("update-banner-open", "Подробнее", GOLD).on_press(|s: &mut State| {
                s.update.prompt_open = true;
            }),
        );
    if matches!(
        s.update.phase,
        crate::update::UpdatePhase::Available | crate::update::UpdatePhase::Error
    ) {
        banner = banner.child(
            btn("update-banner-install", "Обновить", OK)
                .on_press(|s: &mut State| crate::update::start_install(s)),
        );
    }
    Some(banner)
}

/// Разделы навигации: «Зал славы» всегда перед «Настройками» (при пустом
/// списке поддержавших там заглушка «Здесь могли быть ВЫ»).
fn nav_sections() -> Vec<Section> {
    let mut sections: Vec<Section> = Section::ALL.to_vec();
    let pos = sections
        .iter()
        .position(|x| *x == Section::Settings)
        .unwrap_or(sections.len());
    sections.insert(pos, Section::HallOfFame);
    sections
}

/// Группы разделов в боковом меню нового UI.
fn nav_groups() -> Vec<(&'static str, Vec<Section>)> {
    vec![
        ("ФАРМ", vec![Section::Session, Section::History, Section::Analytics]),
        ("ТРОФЕИ", vec![Section::Unknown, Section::Prices, Section::HallOfFame]),
        ("ПРОЧЕЕ", vec![Section::Settings, Section::Info]),
    ]
}

fn section_subtitle(section: Section) -> &'static str {
    match section {
        Section::Unknown => "Предметы без цены — привязка и синонимы",
        Section::Prices => "База цен на трофеи и карты",
        Section::History => "Сохранённые сегменты по локациям",
        Section::Session => "Текущая сессия: все локации с запуска",
        Section::Analytics => "Динамика по дням, локациям и монстрам",
        Section::HallOfFame => "Те, кто поддержал проект",
        Section::Settings => "Интерфейс, захват, оповещения и сервис",
        Section::Info => "О программе и обновления",
    }
}

fn nav_item(section: Section, active: Section) -> El {
    let is_active = section == active;
    let mut r = row()
        .key(format!("nav-{}", section.label()))
        .label(section.label())
        .help(format!("Открыть раздел «{}»", section.label()))
        .role("button")
        .focusable(true)
        .w_full()
        .h(34.0)
        .gap(10.0)
        .padding(10.0)
        .radius(9.0)
        .items_center()
        .fill(if is_active { GOLD_SOFT } else { SIDEBAR })
        .hover_fill(if is_active { GOLD_SOFT } else { CARD })
        .child(
            row()
                .w(6.0)
                .h(6.0)
                .radius(3.0)
                .fill(if is_active { GOLD } else { FAINT }),
        )
        .child(
            text(section.label())
                .font(BTN)
                .color(if is_active { TEXT } else { DIM }),
        );
    if is_active {
        r = r.border_gradient(1.0, GOLD_BORDER, GOLD_BORDER);
    }
    r.on_press(move |s: &mut State| select(s, section))
}

/// Боковое меню: бренд, группы разделов, подпись внизу.
fn panel_sidebar(s: &State, wizard_active: bool) -> El {
    let p = &s.panel;
    let mut sb = col()
        .key("panel-sidebar")
        .w(220.0)
        .h_full()
        .gap(8.0)
        .padding(14.0)
        .fill(SIDEBAR);
    sb = sb.child(
        row()
            .w_full()
            .gap(10.0)
            .items_center()
            .padding(4.0)
            .child(
                row()
                    .w(34.0)
                    .h(34.0)
                    .radius(10.0)
                    .fill(GOLD)
                    .items_center()
                    .justify_center()
                    .child(text("L").font(TITLE).color(GOLD_DARK)),
            )
            .child(
                col()
                    .gap(1.0)
                    .child(text("LOOTTRACK").font(BTN).color(TEXT))
                    .child(text("НОВЫЙ UI").font(SECTION).color(GOLD)),
            ),
    );
    sb = sb.child(row().w_full().h(1.0).fill(BORDER));
    if !wizard_active {
        for (title, sections) in nav_groups() {
            let mut group = col()
                .w_full()
                .gap(4.0)
                .child(text(title).font(SECTION).color(FAINT).padding(4.0).w_full());
            for section in sections {
                group = group.child(nav_item(section, p.section));
            }
            sb = sb.child(group);
        }
    }
    sb = sb.child(el().grow(1.0));
    sb = sb.child(row().w_full().h(1.0).fill(BORDER));
    sb = sb.child(
        text(if wizard_active { "мастер настройки" } else { "LootTrack · ветка ui-redesign" })
            .font(SMALL)
            .color(FAINT),
    );
    sb
}

/// Полное окно панели: боковое меню, шапка раздела, статус, контент, модалки.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.scale);
    let p = &s.panel;
    let status_color = if p.error.is_empty() { DIM } else { DANGER };
    let status_text = if p.error.is_empty() { p.status.clone() } else { p.error.clone() };
    let wizard_active = p.wizard_step > 0 && !p.wizard_done;

    let mut header = row()
        .key("panel-header")
        .w_full()
        .h(72.0)
        .padding(20.0)
        .items_center()
        .gap(12.0);
    if wizard_active {
        header = header
            .child(text("LOOTTRACK").font(TITLE).color(GOLD))
            .child(text("первый запуск").font(SMALL).color(DIM));
    } else {
        header = header.child(
            col()
                .gap(2.0)
                .child(text(p.section.label()).font(TITLE).color(TEXT))
                .child(text(section_subtitle(p.section)).font(SMALL).color(DIM)),
        );
    }
    header = header.child(el().grow(1.0));
    if !status_text.is_empty() {
        header = header.child(text(status_text).font(SMALL).color(status_color));
    }
    header = header.child(
        btn("panel-close", "×", DIM)
            .help("Закрыть панель")
            .on_press(|_: &mut State, tx: &mut Tx| {
                tx.close_window();
            }),
    );

    let content = if wizard_active {
        wizard_screen(s)
    } else {
        match p.section {
            Section::Unknown => unknown_view(s),
            Section::Prices => prices_view(s),
            Section::History => history_view(s),
            Section::Session => session_tab_view(s),
            Section::Analytics => crate::analytics_window::embedded_view(s),
            Section::HallOfFame => hall_of_fame_view(),
            Section::Settings => settings_view(s),
            Section::Info => info_section_view(s),
        }
    };
    // Содержимое разделов бывает длинным (500+ цен, история): прокручиваем,
    // чтобы окно не растягивалось под список.
    let mut body = col()
        .key("panel-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(20.0)
        .gap(12.0)
        .scroll(ScrollSpec { stick_bottom: false });
    if !wizard_active {
        if let Some(banner) = update_banner(s) {
            body.push_child(banner);
        }
    }
    body.push_child(content);

    let content_col = col()
        .key("panel-content")
        .w_full()
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .child(header)
        .child(row().w_full().h(1.0).fill(BORDER))
        .child(body);

    let mut root = row()
        .key("panel-root")
        .w_full()
        .h_full()
        .radius(14.0)
        .fill(BG)
        .border_gradient(1.0, BORDER, BORDER)
        .on_drag(|_: &mut State, d: &mut rune::Drag, _: &mut Tx| crate::drag_panel(*d));
    if !wizard_active {
        root = root
            .child(panel_sidebar(s, false))
            .child(row().w(1.0).h_full().fill(BORDER));
    }
    root = root.child(content_col);
    // Подтверждение — фиксированное внизу, а не в прокручиваемом списке.
    if let Some(confirm) = &p.confirm {
        root.push_child(
            col()
                .key("confirm-card")
                .gap(8.0)
                .padding(12.0)
                .radius(10.0)
                .fill(CARD_HI)
                .border_gradient(1.0, BORDER_STRONG, BORDER)
                .child(text(confirm.question.clone()).font(BODY).color(TEXT))
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            btn("confirm-yes", "Да", OK).on_press(|s: &mut State| {
                                s.panel.confirm_pressed();
                            }),
                        )
                        .child(
                            btn("confirm-no", "Отмена", DIM).on_press(|s: &mut State| {
                                s.panel.confirm = None;
                            }),
                        ),
                ),
        );
    }
    if p.picker.is_some() {
        root.push_child(picker_modal(s));
    }
    if p.profiles_open {
        root.push_child(profiles_modal(s));
    }
    if s.update.prompt_open && s.update.release.is_some() {
        root.push_child(update_modal(s));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State::default()
    }

    #[test]
    fn apply_result_errors_and_success() {
        let mut s = state();
        s.panel.pending.push((5, "get_prices".to_string()));
        s.panel.apply_result(5, false, &json!(null), "нет базы");
        assert_eq!(s.panel.error, "get_prices: нет базы");
        assert!(s.panel.status.is_empty());

        s.panel.pending.push((6, "get_prices".to_string()));
        s.panel.apply_result(6, true, &json!({"items": [["Морион", 9900]]}), "");
        assert_eq!(s.panel.price_rows, vec![("Морион".to_string(), 9900)]);
        assert!(s.panel.status.is_empty(), "после get_* статус пустой: {:?}", s.panel.status);
        assert!(s.panel.pending.is_empty());
    }

    #[test]
    fn apply_result_unknown_id_is_tolerated() {
        let mut s = state();
        s.panel.apply_result(99, true, &json!({}), "");
        assert!(s.panel.status.is_empty());
    }

    #[test]
    fn apply_result_mutations_set_short_status() {
        let cases = [
            ("set_price", "цена сохранена"),
            ("delete_price", "цена удалена"),
            ("bind_price", "цена привязана"),
            ("set_alias", "синоним сохранён"),
            ("clear_aliases", "синонимы очищены"),
            ("remove_unknown", "трофей убран из неизвестных"),
            ("clear_unknown", "неизвестные очищены"),
            ("set_settings", "настройки сохранены"),
            ("reset_settings", "настройки сброшены"),
        ];
        for (cmd, expected) in cases {
            let mut s = state();
            s.panel.wizard_done = true;
            s.panel.status = "старое".to_string();
            s.panel.pending.push((1, cmd.to_string()));
            s.panel.apply_result(1, true, &json!({}), "");
            assert_eq!(s.panel.status, expected, "{cmd}");
            assert!(s.panel.error.is_empty(), "{cmd}: {:?}", s.panel.error);
        }
        // Ошибка мутации: статус очищается, текст ошибки с именем команды.
        let mut s = state();
        s.panel.pending.push((2, "set_price".to_string()));
        s.panel.apply_result(2, false, &json!(null), "нет цены");
        assert!(s.panel.status.is_empty());
        assert_eq!(s.panel.error, "set_price: нет цены");
    }

    #[test]
    fn select_clears_status() {
        let mut s = state();
        s.panel.status = "цена сохранена".to_string();
        select(&mut s, Section::Unknown);
        assert!(s.panel.status.is_empty());
    }

    #[test]
    fn plural_forms_for_sessions_and_trophies() {
        assert_eq!(plural(1, "сессия", "сессии", "сессий"), "1 сессия");
        assert_eq!(plural(2, "сессия", "сессии", "сессий"), "2 сессии");
        assert_eq!(plural(5, "сессия", "сессии", "сессий"), "5 сессий");
        assert_eq!(plural(11, "сессия", "сессии", "сессий"), "11 сессий");
        assert_eq!(plural(21, "сессия", "сессии", "сессий"), "21 сессия");
        assert_eq!(plural(0, "вид", "вида", "видов"), "0 видов");
        assert_eq!(plural(1, "вид", "вида", "видов"), "1 вид");
        assert_eq!(plural(3, "вид", "вида", "видов"), "3 вида");
        assert_eq!(plural(1, "трофей", "трофея", "трофеев"), "1 трофей");
        assert_eq!(plural(2, "трофей", "трофея", "трофеев"), "2 трофея");
        assert_eq!(plural(5, "трофей", "трофея", "трофеев"), "5 трофеев");
        assert_eq!(plural(11, "трофей", "трофея", "трофеев"), "11 трофеев");
        assert_eq!(plural(12, "трофей", "трофея", "трофеев"), "12 трофеев");
        assert_eq!(plural(21, "трофей", "трофея", "трофеев"), "21 трофей");
        assert_eq!(plural(22, "трофей", "трофея", "трофеев"), "22 трофея");
        assert_eq!(
            plural(1, "наименование", "наименования", "наименований"),
            "1 наименование"
        );
        assert_eq!(
            plural(4, "наименование", "наименования", "наименований"),
            "4 наименования"
        );
    }

    #[test]
    fn session_blocks_put_unknown_above_items() {
        let detail = SessionDetail {
            title: "Текущая сессия".to_string(),
            current: true,
            location: "Пещеры".to_string(),
            character: "Кирилл".to_string(),
            seconds: 10,
            total: 100,
            gold: 0,
            items_value: 100,
            items: vec![SessionItem {
                name: "Морион".into(),
                qty: 1,
                price: Some(100),
                total: Some(100),
            }],
            unknown: vec![("Шкура".to_string(), 2)],
            exp: None,
            exp_per_hour: None,
            kills: Some(vec![("Кабан".to_string(), 1)]),
        };
        assert_eq!(
            session_block_order(&detail, true),
            vec![
                SessionBlock::Unknown,
                SessionBlock::ItemsHeader,
                SessionBlock::Items,
                SessionBlock::Kills
            ]
        );
        // Без опыта/убийств и без неизвестных — только таблица трофеев.
        let mut plain = detail.clone();
        plain.unknown.clear();
        plain.kills = None;
        assert_eq!(
            session_block_order(&plain, true),
            vec![SessionBlock::ItemsHeader, SessionBlock::Items]
        );
        // При выключенном учёте убийства скрыты.
        assert_eq!(
            session_block_order(&detail, false),
            vec![
                SessionBlock::Unknown,
                SessionBlock::ItemsHeader,
                SessionBlock::Items
            ]
        );
    }

    #[test]
    fn session_trophies_summary_uses_money_and_forms() {
        let mut detail = SessionDetail {
            title: "Текущая сессия".to_string(),
            current: true,
            location: "Пещеры".to_string(),
            character: "Кирилл".to_string(),
            seconds: 10,
            total: 1234,
            gold: 0,
            items_value: 1234,
            items: vec![SessionItem {
                name: "Морион".into(),
                qty: 1,
                price: Some(1234),
                total: Some(1234),
            }],
            unknown: vec![],
            exp: None,
            exp_per_hour: None,
            kills: None,
        };
        assert_eq!(trophies_summary(&detail), "Трофеи: 1 трофей · 1 234");
        detail.items.push(SessionItem {
            name: "Клык".into(),
            qty: 1,
            price: Some(0),
            total: Some(0),
        });
        assert_eq!(trophies_summary(&detail), "Трофеи: 2 трофея · 1 234");
        detail.items.push(SessionItem {
            name: "Шкура".into(),
            qty: 3,
            price: Some(0),
            total: Some(0),
        });
        assert_eq!(trophies_summary(&detail), "Трофеи: 5 трофеев · 1 234");
        detail.items.push(SessionItem {
            name: "Кость".into(),
            qty: 16,
            price: Some(0),
            total: Some(0),
        });
        assert_eq!(trophies_summary(&detail), "Трофеи: 21 трофей · 1 234");
    }

    #[test]
    fn apply_result_sessions_and_analytics() {
        let mut s = state();
        s.panel.pending.push((1, "get_sessions".to_string()));
        s.panel.apply_result(
            1,
            true,
            &json!({"history": [{"file": "a.json", "date": "2026-12-12 10:00", "total": 5000,
                "gold_picked": 4000, "items_value": 1000, "duration_seconds": 600,
                "location": "Пещеры"}]}),
            "",
        );
        assert_eq!(s.panel.session_rows.len(), 1);
        assert_eq!(s.panel.session_rows[0].total, 5000);

        // «Просмотр» открывает сохранённую сессию во вкладке «Текущая сессия».
        s.panel.section = Section::History;
        s.panel.pending.push((2, "get_session".to_string()));
        s.panel.apply_result(
            2,
            true,
            &json!({"session": {
                "saved_at": "2026-12-12T10:00:00", "location": "Пещеры",
                "elapsed_seconds": 600, "total": 5000, "gold_picked": 4000,
                "items_value": 1000, "items": {"Морион": 2}, "unknown": {},
                "event_log": [{"type": "item", "name": "Морион", "quantity": 2, "total": 19800}]
            }}),
            "",
        );
        assert_eq!(s.panel.section, Section::Session);
        let saved = s.panel.session_view.as_ref().expect("сохранённая сессия");
        assert!(!saved.current);
        assert_eq!(saved.location, "Пещеры");
        assert_eq!(saved.total, 5000);

        // Удаление сессии помечает встроенную аналитику устаревшей и убирает
        // сохранённую сессию из вкладки «Текущая сессия».
        s.panel.pending.push((3, "delete_session".to_string()));
        s.panel.apply_result(3, true, &json!({"deleted": true, "file": "a.json", "reset": false}), "");
        assert!(s.panel.analytics_stale);
        assert!(s.panel.session_view.is_none());
    }

    #[test]
    fn clear_unknown_history_response_and_session_navigation() {
        let mut s = state();
        s.panel.unknown_history = vec![UnknownHistoryRow {
            name: "Шкура".to_string(),
            qty: 2,
            last_date: "2026-12-01 10:00".to_string(),
            sessions: 1,
        }];
        s.panel.unknown_suggestions = vec![("Шкура".to_string(), 100)];
        s.panel.sel_unknown = Some("Шкура".to_string());
        s.panel.unknown_slots = 2;
        s.panel.pending.push((1, "clear_unknown".to_string()));
        s.panel.apply_result(1, true, &json!({"cleared": 3, "history_cleared": 2}), "");
        assert!(s.panel.unknown_history.is_empty());
        assert!(s.panel.unknown_suggestions.is_empty());
        assert!(s.panel.sel_unknown.is_none(), "выбранный неизвестный сброшен");
        assert_eq!(s.panel.unknown_slots, 0);
        assert_eq!(s.panel.status, "неизвестные и история очищены");
        // Ответ фонового get_unknowns_after_clear не затирает статус.
        s.panel.pending.push((10, "get_unknowns_after_clear".to_string()));
        s.panel.apply_result(10, true, &json!({"current": [], "history": []}), "");
        assert_eq!(s.panel.status, "неизвестные и история очищены");
        assert!(s.panel.unknown_history.is_empty());
        // Без флага history — прежний статус, история не трогается локально.
        s.panel.unknown_history = vec![UnknownHistoryRow {
            name: "Шкура".to_string(),
            qty: 2,
            last_date: "2026-12-01 10:00".to_string(),
            sessions: 1,
        }];
        s.panel.pending.push((2, "clear_unknown".to_string()));
        s.panel.apply_result(2, true, &json!({"cleared": 1}), "");
        assert_eq!(s.panel.status, "неизвестные очищены");
        assert_eq!(s.panel.unknown_history.len(), 1);

        // «Текущая сессия»: переключение на вкладку заполняет живую сессию,
        // «Аналитика» — запрашивает get_analytics_full.
        select(&mut s, Section::Session);
        assert_eq!(s.panel.section, Section::Session);
        let live = s.panel.session_view.as_ref().expect("живая сессия");
        assert!(live.current);
        select(&mut s, Section::Analytics);
        assert_eq!(s.panel.section, Section::Analytics);
        assert!(s.panel.session_view.is_none());
        // Движка нет — request_refresh пишет ошибку в состояние аналитики.
        assert_eq!(s.analytics_win.error, "движок не запущен");
    }

    #[test]
    fn ocr_workers_field_parse_and_load() {
        assert_eq!(ocr_workers_value("auto"), json!("auto"));
        assert_eq!(ocr_workers_value(" AUTO "), json!("auto"));
        assert_eq!(ocr_workers_value(""), json!("auto"));
        assert_eq!(ocr_workers_value("0"), json!("auto"));
        assert_eq!(ocr_workers_value("6"), json!("auto"));
        assert_eq!(ocr_workers_value("abc"), json!("auto"));
        assert_eq!(ocr_workers_value("1"), json!(1));
        assert_eq!(ocr_workers_value("5"), json!(5));

        let mut p = PanelState::default();
        apply_settings_fields(
            &mut p,
            &json!({"engine": {"ocr_workers": "auto", "ocr_lang": "rus+eng"}}),
        );
        assert_eq!(p.cfg_ocr_workers.text, "auto");
        apply_settings_fields(&mut p, &json!({"engine": {"ocr_workers": 3}}));
        assert_eq!(p.cfg_ocr_workers.text, "3");
        apply_settings_fields(&mut p, &json!({"engine": {}}));
        assert_eq!(p.cfg_ocr_workers.text, "auto");
    }

    #[test]
    fn switching_hud_theme_resizes_hud_for_theme() {
        let mut s = state();
        s.collapsed = true;
        s.theme = Theme::Royal;
        apply_hud_theme(&mut s, Theme::Glass);
        assert_eq!(s.theme, Theme::Glass);
        assert_eq!(s.theme.name(), "glass");
        apply_hud_theme(&mut s, Theme::Royal);
        assert_eq!(s.theme, Theme::Royal);
        assert_eq!(s.theme.name(), "royal");
        // Компактные размеры тем различаются: Glass 402, Royal Quest 446 (фон 88×446).
        assert_eq!(crate::hud::compact_size(Theme::Glass, false).1, 402.0);
        assert_eq!(crate::hud::compact_size(Theme::Royal, false).1, 446.0);
    }

    #[test]
    fn excluded_locations_toggle_and_serialize_canonical() {
        let mut p = PanelState::default();
        toggle_excluded(&mut p, "Столица Варлон");
        toggle_excluded(&mut p, "столица варлон");
        assert!(p.excluded_set.is_empty());
        toggle_excluded(&mut p, "столица варлон");
        toggle_excluded(&mut p, "Пещеры Междуречья");
        toggle_excluded(&mut p, "Мой город");
        let value = excluded_locations_value(&p);
        assert!(value.contains(&"Столица Варлон".to_string()), "{value:?}");
        assert!(value.contains(&"Пещеры Междуречья".to_string()), "{value:?}");
        assert!(value.contains(&"мой город".to_string()), "{value:?}");
        assert!(!value.contains(&"столица варлон".to_string()));

        // Справочник читается из locations.db: 223 локации, группы в удобном порядке.
        let catalog = locations_catalog();
        let total: usize = catalog.iter().map(|(_, names)| names.len()).sum();
        assert_eq!(total, 223, "локаций в справочнике");
        assert_eq!(catalog.first().map(|(title, _)| title.as_str()), Some("Столица"));

        // «Рекомендуемые» отмечают 106 мирных локаций (105 уникальных ключей из-за
        // пары названий, различающихся только регистром).
        p.excluded_set = loottrack_ui::engine::store::DEFAULT_EXCLUDED_LOCATIONS
            .iter()
            .map(|name| name.to_lowercase())
            .collect();
        let recommended = excluded_locations_value(&p);
        assert_eq!(recommended.len(), 105);
        assert!(recommended.contains(&"Столица Варлон".to_string()));
        assert!(recommended.contains(&"Поле боя".to_string()));
        assert!(recommended.contains(&"Арена".to_string()));
        assert!(recommended.contains(&"Арена замка Алнор".to_string()));
        assert!(!recommended.contains(&"Адамант".to_string()));

        // Старый дефолт из трёх локаций без флага customized показывается как
        // расширенный список рекомендованных мирных локаций.
        apply_settings_fields(
            &mut p,
            &json!({"engine": {"excluded_locations": ["Столица Варлон", "Аранта", "Башня Ксеноса"]}}),
        );
        assert!(p.excluded_set.contains("поле боя"));
        assert!(p.excluded_set.contains("столица варлон"));
        assert!(!p.excluded_set.contains("адамант"));
        // С флагом customized действует ровно сохранённый список.
        apply_settings_fields(
            &mut p,
            &json!({"engine": {"excluded_locations": ["Столица Варлон", "Аранта", "Башня Ксеноса"], "excluded_customized": true}}),
        );
        assert_eq!(p.excluded_set.len(), 3);
        assert!(!p.excluded_set.contains("поле боя"));

        // apply_settings_fields читает сохранённый список в excluded_set (нижний регистр).
        apply_settings_fields(&mut p, &json!({"engine": {"excluded_locations": ["Аранта", " Варлон "]}}));
        assert!(p.excluded_set.contains("аранта"));
        assert!(p.excluded_set.contains("варлон"));
        assert!(!p.excluded_set.contains("столица варлон"));
    }

    #[test]
    fn select_sends_fetches_when_engine_absent() {
        let mut s = state();
        // Движок не запущен: ошибка вместо тишины, раздел переключается.
        select(&mut s, Section::Prices);
        assert_eq!(s.panel.section, Section::Prices);
        assert_eq!(s.panel.error, "движок не запущен");
    }

    #[test]
    fn session_detail_from_payload_builds_items_prices_and_unknown() {
        let payload = json!({
            "saved_at": "2026-12-12T13:54:05",
            "location": "Пещеры",
            "elapsed_seconds": 222,
            "total": 32974,
            "gold_picked": 16040,
            "items_value": 16934,
            "items": {"Клык": 2, "Морион": 3, "Без журнала": 1},
            "unknown": {"Шкура": 1, "Клык волка": 2},
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 3, "total": 29700},
                {"type": "item", "name": "Клык", "quantity": 2, "total": 300},
                {"type": "item", "name": "Только в журнале", "quantity": 1, "total": 50},
                {"type": "item_unknown", "name": "Шкура", "quantity": 1, "total": 0},
                {"type": "item_unknown", "name": "Кость", "quantity": 2, "total": 0},
                {"type": "gold", "amount": 500}
            ]
        });
        let detail = session_detail_from_payload(&payload).expect("session");
        assert_eq!(detail.title, "Сохранённая сессия · 2026-12-12 13:54");
        assert!(!detail.current);
        assert_eq!(detail.location, "Пещеры");
        assert_eq!(detail.seconds, 222);
        assert_eq!(detail.total, 32974);
        assert_eq!(detail.gold, 16040);
        assert_eq!(detail.items_value, 16934);
        let names: Vec<&str> = detail.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Морион", "Клык", "Только в журнале", "Без журнала"]
        );
        assert_eq!(
            detail.items[0],
            SessionItem {
                name: "Морион".into(),
                qty: 3,
                price: Some(9900),
                total: Some(29700),
            }
        );
        assert_eq!(
            detail.items[1],
            SessionItem {
                name: "Клык".into(),
                qty: 2,
                price: Some(150),
                total: Some(300),
            }
        );
        assert_eq!(
            detail.items[2],
            SessionItem {
                name: "Только в журнале".into(),
                qty: 1,
                price: Some(50),
                total: Some(50),
            }
        );
        assert_eq!(
            detail.items[3],
            SessionItem {
                name: "Без журнала".into(),
                qty: 1,
                price: None,
                total: None,
            }
        );
        assert_eq!(
            detail.unknown,
            vec![
                ("Клык волка".to_string(), 2),
                ("Кость".to_string(), 2),
                ("Шкура".to_string(), 1),
            ]
        );
    }

    #[test]
    fn session_detail_without_event_log_shows_positions_without_price() {
        let payload = json!({
            "location": "Старая локация",
            "elapsed_seconds": 30,
            "total": 500,
            "gold_picked": 500,
            "items_value": 0,
            "items": {"Морион": 2},
            "unknown": {"Клык": 1}
        });
        let detail = session_detail_from_payload(&payload).expect("session");
        assert_eq!(detail.title, "Сохранённая сессия");
        assert_eq!(detail.location, "Старая локация");
        assert_eq!(
            detail.items,
            vec![SessionItem {
                name: "Морион".into(),
                qty: 2,
                price: None,
                total: None,
            }]
        );
        assert_eq!(detail.unknown, vec![("Клык".to_string(), 1)]);
        assert!(session_detail_from_payload(&json!(null)).is_none());
    }

    #[test]
    fn session_detail_uses_items_count_and_log_total_on_mismatch() {
        let payload = json!({
            "location": "Пещеры",
            "items": {"Морион": 10},
            "event_log": [{"type": "item", "name": "Морион", "quantity": 3, "total": 3000}]
        });
        let detail = session_detail_from_payload(&payload).expect("session");
        assert_eq!(
            detail.items,
            vec![SessionItem {
                name: "Морион".into(),
                qty: 10,
                price: Some(1000),
                total: Some(3000),
            }]
        );

        // Совсем без локации — нейтральная подпись.
        let bare = session_detail_from_payload(&json!({"items": {}})).expect("session");
        assert_eq!(bare.location, "неизвестно");
        assert!(bare.items.is_empty());
    }

    #[test]
    fn current_session_detail_from_stats() {
        let stats = crate::protocol::Stats {
            total: 40000,
            gold: 10000,
            items_value: 30000,
            elapsed: 90,
            location: "Пещеры".to_string(),
            items_map: vec![
                ("Морион".to_string(), 3),
                ("Клык".to_string(), 2),
                ("Без цены".to_string(), 1),
            ],
            item_values_map: vec![("Морион".to_string(), 29700), ("Клык".to_string(), 300)],
            unknown_map: vec![("Шкура".to_string(), 1), ("Клык волка".to_string(), 2)],
            ..Default::default()
        };
        let detail = SessionDetail::from_stats(&stats);
        assert!(detail.current);
        assert_eq!(detail.title, "Текущая сессия");
        assert_eq!(detail.location, "Пещеры");
        assert_eq!(detail.seconds, 90);
        assert_eq!(detail.total, 40000);
        assert_eq!(detail.gold, 10000);
        assert_eq!(detail.items_value, 30000);
        let names: Vec<&str> = detail.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Морион", "Клык", "Без цены"]);
        assert_eq!(detail.items[0].price, Some(9900));
        assert_eq!(detail.items[0].total, Some(29700));
        assert_eq!(detail.items[1].price, Some(150));
        assert_eq!(detail.items[1].total, Some(300));
        assert_eq!(detail.items[2].price, None);
        assert_eq!(detail.items[2].total, None);
        assert_eq!(
            detail.unknown,
            vec![("Клык волка".to_string(), 2), ("Шкура".to_string(), 1)]
        );

        // Старый движок без item_values: позиции есть, цены — прочерк.
        let old = crate::protocol::Stats {
            items_map: vec![("Морион".to_string(), 2)],
            ..Default::default()
        };
        let detail = SessionDetail::from_stats(&old);
        assert_eq!(
            detail.items,
            vec![SessionItem {
                name: "Морион".into(),
                qty: 2,
                price: None,
                total: None,
            }]
        );
    }

    #[test]
    fn apply_result_get_session_opens_saved_session_view() {
        let mut s = state();
        s.panel.pending.push((7, "get_session".to_string()));
        s.panel.apply_result(
            7,
            true,
            &json!({"session": {
                "saved_at": "2026-12-12T13:54:05",
                "location": "Пещеры",
                "elapsed_seconds": 60,
                "total": 9900,
                "gold_picked": 0,
                "items_value": 9900,
                "items": {"Морион": 1},
                "event_log": [{"type": "item", "name": "Морион", "quantity": 1, "total": 9900}]
            }}),
            "",
        );
        let view = s.panel.session_view.as_ref().expect("session_view");
        assert!(!view.current);
        assert_eq!(view.title, "Сохранённая сессия · 2026-12-12 13:54");
        assert_eq!(view.items[0].price, Some(9900));

        // Переключение раздела закрывает окно сессии.
        select(&mut s, Section::Unknown);
        assert!(s.panel.session_view.is_none());
    }

    #[test]
    fn session_detail_parses_exp_and_kills() {
        let payload = json!({
            "location": "Пещеры",
            "elapsed_seconds": 60,
            "exp": 1234,
            "exp_per_hour": 74040,
            "kills": {"Кабан": 2, "Жук Носорог": 1},
            "items": {}
        });
        let detail = session_detail_from_payload(&payload).expect("session");
        assert_eq!(detail.exp, Some(1234));
        assert_eq!(detail.exp_per_hour, Some(74040));
        assert_eq!(
            detail.kills,
            Some(vec![("Кабан".to_string(), 2), ("Жук Носорог".to_string(), 1)])
        );

        // Старая сессия без полей опыта/убийств: прочерки, а не нули.
        let old = session_detail_from_payload(&json!({"items": {}, "elapsed_seconds": 60}))
            .expect("old session");
        assert_eq!(old.exp, None);
        assert_eq!(old.exp_per_hour, None);
        assert_eq!(old.kills, None);

        // Если exp есть, а exp_per_hour нет — считаем по времени сессии.
        let partial = session_detail_from_payload(
            &json!({"items": {}, "elapsed_seconds": 10, "exp": 100}),
        )
        .expect("partial");
        assert_eq!(partial.exp_per_hour, Some(36000));
    }

    #[test]
    fn current_session_detail_includes_exp_and_kills() {
        let stats = crate::protocol::Stats {
            total: 100,
            elapsed: 10,
            location: "Пещеры".to_string(),
            exp: 500,
            exp_rate: 300,
            kills: vec![("Кабан".to_string(), 2), ("Жук Носорог".to_string(), 1)],
            ..Default::default()
        };
        let detail = SessionDetail::from_stats(&stats);
        assert_eq!(detail.exp, Some(500));
        assert_eq!(detail.exp_per_hour, Some(300));
        assert_eq!(
            detail.kills,
            Some(vec![("Кабан".to_string(), 2), ("Жук Носорог".to_string(), 1)])
        );
    }

    #[test]
    fn panel_navigation_sections_and_open_helpers() {
        // Разделы единого окна: «Текущая сессия» и «Аналитика» — обычные вкладки.
        let labels: Vec<&str> = Section::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(
            labels,
            vec!["Неизвестные", "Цены", "Сессии", "Текущая сессия", "Аналитика", "Настройки", "Инфо"]
        );
        let mut s = state();
        s.panel.section = Section::Unknown;
        s.panel.profiles_open = true;
        s.panel.confirm = Some(Confirm {
            question: "?".to_string(),
            action: ConfirmAction::ClearUnknown,
        });
        s.panel.session_view = Some(SessionDetail::from_stats(&s.stats));
        crate::panel::open_current(&mut s);
        assert_eq!(s.panel.section, Section::Session);
        assert!(!s.panel.profiles_open);
        assert!(s.panel.confirm.is_none());
        assert!(s.panel.session_view.as_ref().is_some_and(|v| v.current));
        crate::panel::open_analytics(&mut s);
        assert_eq!(s.panel.section, Section::Analytics);
        assert!(s.panel.session_view.is_none());
        // Вкладка «Текущая сессия» строится и без сохранённой сессии (живая из stats).
        s.panel.section = Section::Session;
        s.panel.session_view = None;
        let _ = session_tab_for_test(&s);
        s.panel.section = Section::Analytics;
        let _ = crate::analytics_window::embedded_view(&s);
    }

    #[test]
    fn exp_settings_parse_three_modes() {
        let mut p = PanelState::default();
        // По умолчанию: опыт включён и показывается на HUD.
        apply_settings_fields(&mut p, &json!({"engine": {}}));
        assert!(p.cfg_exp_enabled);
        assert!(p.cfg_exp_hud);
        // Старый конфиг без exp_hud: exp_enabled=false — полное выключение.
        apply_settings_fields(&mut p, &json!({"engine": {"exp_enabled": false}}));
        assert!(!p.cfg_exp_enabled);
        assert!(!p.cfg_exp_hud);
        // «Скрыть из худа»: считаем и сохраняем, но строки на HUD скрыты.
        apply_settings_fields(&mut p, &json!({"engine": {"exp_enabled": true, "exp_hud": false}}));
        assert!(p.cfg_exp_enabled);
        assert!(!p.cfg_exp_hud);
        // Несогласованное состояние: при выключенном учёте HUD без опыта.
        apply_settings_fields(&mut p, &json!({"engine": {"exp_enabled": false, "exp_hud": true}}));
        assert!(!p.cfg_exp_enabled);
        assert!(!p.cfg_exp_hud);
        // Полное включение.
        apply_settings_fields(&mut p, &json!({"engine": {"exp_enabled": true, "exp_hud": true}}));
        assert!(p.cfg_exp_enabled);
        assert!(p.cfg_exp_hud);
    }

    #[test]
    fn fuzzy_distance_setting_parses_and_defaults_to_two() {
        assert_eq!(fuzzy_distance_value("2"), 2);
        assert_eq!(fuzzy_distance_value(" 1 "), 1);
        assert_eq!(fuzzy_distance_value("0"), 0);
        assert_eq!(fuzzy_distance_value(""), 2);
        assert_eq!(fuzzy_distance_value("auto"), 2);
        assert_eq!(fuzzy_distance_value("3"), 2);
        assert_eq!(fuzzy_distance_value("-1"), 2);

        let mut p = PanelState::default();
        apply_settings_fields(&mut p, &json!({"engine": {}}));
        assert_eq!(p.cfg_fuzzy_distance.text, "2");
        apply_settings_fields(&mut p, &json!({"engine": {"fuzzy_max_distance": 1}}));
        assert_eq!(p.cfg_fuzzy_distance.text, "1");
        apply_settings_fields(&mut p, &json!({"engine": {"fuzzy_max_distance": 0}}));
        assert_eq!(p.cfg_fuzzy_distance.text, "0");
    }

    #[test]
    fn parse_unknown_history_and_apply_result() {
        let mut s = state();
        assert!(s.panel.unknown_history.is_empty());
        s.panel.pending.push((11, "get_unknowns".to_string()));
        s.panel.apply_result(
            11,
            true,
            &json!({
                "current": [["Кость", 4], ["Шкура", 2]],
                "history": [
                    {"name": "Шкура", "qty": 5, "last_date": "2026-12-10 10:00", "sessions": 2},
                    {"name": "Кость", "qty": 1, "last_date": "2026-12-01 10:00", "sessions": 1}
                ]
            }),
            "",
        );
        assert!(s.panel.status.is_empty());
        assert_eq!(
            s.panel.unknown_history,
            vec![
                UnknownHistoryRow {
                    name: "Шкура".to_string(),
                    qty: 5,
                    last_date: "2026-12-10 10:00".to_string(),
                    sessions: 2
                },
                UnknownHistoryRow {
                    name: "Кость".to_string(),
                    qty: 1,
                    last_date: "2026-12-01 10:00".to_string(),
                    sessions: 1
                }
            ]
        );
        // Битая форма не роняет разбор.
        assert!(parse_unknown_history(&json!({"history": "bad"})).is_empty());
        assert!(parse_unknown_history(&json!({})).is_empty());
        let _ = unknown_view(&s);
    }

    #[test]
    fn unknown_view_renders_history_below_current() {
        let mut s = state();
        s.panel.section = Section::Unknown;
        select(&mut s, Section::Unknown);
        // Без движка запрос get_unknowns даёт ошибку, а не тишину.
        assert_eq!(s.panel.error, "движок не запущен");
        s.panel.error.clear();
        s.stats.unknown_count = 2;
        s.stats.unknown_names = 1;
        s.stats.unknown_map = vec![("Шкура".to_string(), 2)];
        s.panel.unknown_history = vec![UnknownHistoryRow {
            name: "Шкура".to_string(),
            qty: 5,
            last_date: "2026-12-10 10:00".to_string(),
            sessions: 2,
        }];
        let view = unknown_view(&s);
        assert_eq!(view.key_ref(), Some("unknown-section"));
        let empty = unknown_view(&state());
        assert_eq!(empty.key_ref(), Some("unknown-section"));
    }

    #[test]
    fn price_sort_orders_rows_by_mode() {
        let rows = vec![
            ("Морион".to_string(), 9_900),
            ("Клык орка".to_string(), 1_500),
            ("Зеленый мох".to_string(), 60),
            ("Ключ Каменный".to_string(), 9_900),
            ("Агат".to_string(), 100),
        ];
        let names = |v: Vec<(String, i64)>| v.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!(sort_price_rows(&rows, PriceSort::Default), rows);
        assert_eq!(
            names(sort_price_rows(&rows, PriceSort::PriceDesc)),
            vec!["Ключ Каменный", "Морион", "Клык орка", "Агат", "Зеленый мох"]
        );
        assert_eq!(
            names(sort_price_rows(&rows, PriceSort::PriceAsc)),
            vec!["Зеленый мох", "Агат", "Клык орка", "Ключ Каменный", "Морион"]
        );
        assert_eq!(
            names(sort_price_rows(&rows, PriceSort::NameAsc)),
            vec!["Агат", "Зеленый мох", "Клык орка", "Ключ Каменный", "Морион"]
        );
    }

    #[test]
    fn prices_result_counters_and_statuses() {
        let mut s = state();
        s.panel.pending.push((1, "get_prices".to_string()));
        s.panel.apply_result(
            1,
            true,
            &json!({"items": [["Морион", 9900], ["Клык орка", 1500]], "total": 1837, "shown": 2}),
            "",
        );
        assert_eq!(s.panel.price_rows.len(), 2);
        assert_eq!(s.panel.price_total, 1837);
        assert_eq!(s.panel.price_shown, 2);
        // Старый движок без total/shown: считаем по числу строк.
        s.panel.pending.push((2, "get_prices".to_string()));
        s.panel.apply_result(2, true, &json!({"items": [["Морион", 9900]]}), "");
        assert_eq!(s.panel.price_total, 1);
        assert_eq!(s.panel.price_shown, 1);
        // Новая цена увеличивает счётчик, существующая — нет; удаление уменьшает.
        s.panel.pending.push((3, "set_price".to_string()));
        s.panel.apply_result(3, true, &json!({"name": "Агат", "price": 100}), "");
        assert_eq!(s.panel.price_total, 2);
        assert_eq!(s.panel.price_rows.len(), 2);
        s.panel.pending.push((4, "set_price".to_string()));
        s.panel.apply_result(4, true, &json!({"name": "Агат", "price": 200}), "");
        assert_eq!(s.panel.price_total, 2);
        s.panel.pending.push((5, "delete_price".to_string()));
        s.panel.apply_result(5, true, &json!({"deleted": "Агат"}), "");
        assert_eq!(s.panel.price_shown, 1);
        assert_eq!(s.panel.price_total, 1);
        // Экспорт сессии показывает путь в статусе.
        s.panel.pending.push((6, "export_session".to_string()));
        s.panel.apply_result(6, true, &json!({"path": "C:\\data\\sessions\\session_x_export.json"}), "");
        assert_eq!(s.panel.status, "сессия экспортирована: C:\\data\\sessions\\session_x_export.json");
    }

    #[test]
    fn active_search_mutations_refresh_and_errors_are_not_masked() {
        let mut s = state();
        s.panel.price_query.text = "мор".to_string();
        s.panel.price_rows = vec![("Морион".to_string(), 9_900)];
        s.panel.price_total = 1;
        s.panel.price_shown = 1;
        // set_price при активном поиске не вставляет строку локально и сохраняет статус.
        s.panel.pending.push((1, "set_price".to_string()));
        s.panel.apply_result(1, true, &json!({"name": "Клык орка", "price": 1500}), "");
        assert_eq!(s.panel.status, "цена сохранена");
        assert_eq!(s.panel.price_rows, vec![("Морион".to_string(), 9_900)]);
        assert_eq!(s.panel.price_total, 1);
        assert_eq!(s.panel.price_shown, 1);
        // Отложенный get_prices_after_set обновляет список и оставляет статус.
        s.panel.pending.push((2, "get_prices_after_set".to_string()));
        s.panel.apply_result(
            2,
            true,
            &json!({"items": [["Морион", 9_900], ["Морион-элита", 99_000]], "total": 2, "shown": 2}),
            "",
        );
        assert_eq!(s.panel.status, "цена сохранена");
        assert_eq!(s.panel.price_rows.len(), 2);
        assert_eq!(s.panel.price_total, 2);
        assert_eq!(s.panel.price_shown, 2);
        // delete_price: локальное удаление и счётчики, статус сохраняется после refresh.
        s.panel.pending.push((3, "delete_price".to_string()));
        s.panel.apply_result(3, true, &json!({"deleted": "Морион"}), "");
        assert_eq!(s.panel.status, "цена удалена");
        assert_eq!(s.panel.price_rows, vec![("Морион-элита".to_string(), 99_000)]);
        assert_eq!(s.panel.price_total, 1);
        assert_eq!(s.panel.price_shown, 1);
        s.panel.pending.push((4, "get_prices_after_delete".to_string()));
        s.panel.apply_result(4, true, &json!({"items": [["Морион-элита", 99_000]], "total": 1, "shown": 1}), "");
        assert_eq!(s.panel.status, "цена удалена");
        assert_eq!(s.panel.price_rows.len(), 1);

        // Ошибка удаления сессии не затирается автообновлением и не ставит get_sessions в очередь.
        s.panel.pending.push((5, "delete_session".to_string()));
        s.panel.apply_result(5, false, &json!(null), "сессия не найдена");
        assert_eq!(s.panel.error, "delete_session: сессия не найдена");
        assert!(s.panel.status.is_empty());
        assert!(s.panel.pending.is_empty(), "после ошибки нет отложенного get_sessions");
        // Успешное удаление без движка не падает; ошибка очищается.
        s.panel.pending.push((6, "delete_session".to_string()));
        s.panel.apply_result(6, true, &json!({"deleted": true, "file": "session_x.json", "reset": false}), "");
        assert!(s.panel.error.is_empty());
        assert!(s.panel.pending.is_empty());

        // Успешное удаление цены при пустом поиске локально обновляет строку/счётчик.
        s.panel.price_query.text.clear();
        s.panel.price_rows = vec![("Морион".to_string(), 9_900), ("Клык орка".to_string(), 1_500)];
        s.panel.price_total = 2;
        s.panel.price_shown = 2;
        s.panel.pending.push((7, "delete_price".to_string()));
        s.panel.apply_result(7, true, &json!({"deleted": "Морион"}), "");
        assert_eq!(s.panel.price_rows, vec![("Клык орка".to_string(), 1_500)]);
        assert_eq!(s.panel.price_total, 1);
        assert_eq!(s.panel.price_shown, 1);
        assert_eq!(s.panel.status, "цена удалена");
        // Ошибка отложенного запроса показывает реальное имя команды get_prices.
        s.panel.pending.push((8, "get_prices_after_set".to_string()));
        s.panel.apply_result(8, false, &json!(null), "нет базы");
        assert_eq!(s.panel.error, "get_prices: нет базы");
        assert!(s.panel.status.is_empty());
    }

    #[test]
    fn price_suggestions_and_confirm_requests() {
        assert_eq!(
            parse_price_suggestions(&json!({"items": [["Клык орка", 1500], ["Клык", 900]]})),
            vec![("Клык орка".to_string(), 1500), ("Клык".to_string(), 900)]
        );
        assert!(parse_price_suggestions(&json!({})).is_empty());
        assert_eq!(
            parse_price_suggestions(&json!({"items": [["", 1], ["x"]]})),
            vec![("x".to_string(), 0)]
        );

        let mut s = state();
        s.panel.unknown_suggestions = vec![("Старое".to_string(), 1)];
        pick_unknown(&mut s, "Клык волка");
        assert_eq!(s.panel.sel_unknown.as_deref(), Some("Клык волка"));
        assert_eq!(s.panel.unknown_target.text, "Клык волка");
        assert!(s.panel.unknown_suggestions.is_empty(), "старые подсказки очищены");
        assert_eq!(s.panel.error, "движок не запущен");
        // Имя цели не перезаписывается, если пользователь уже ввёл своё.
        s.panel.unknown_target.text = "Своё имя".to_string();
        pick_unknown(&mut s, "Шкура");
        assert_eq!(s.panel.unknown_target.text, "Своё имя");

        assert_eq!(
            confirm_action_request(&ConfirmAction::DeletePrice("Морион".into())),
            ("delete_price", Some(json!({"name": "Морион"})))
        );
        assert_eq!(
            confirm_action_request(&ConfirmAction::DeleteSession("session_x.json".into())),
            ("delete_session", Some(json!({"file": "session_x.json"})))
        );
        assert_eq!(confirm_action_request(&ConfirmAction::ClearHistory), ("clear_history", None));
        assert_eq!(
            confirm_action_request(&ConfirmAction::RemoveUnknown("Шкура".into())),
            ("remove_unknown", Some(json!({"name": "Шкура"})))
        );
        assert_eq!(
            confirm_action_request(&ConfirmAction::ClearUnknown),
            ("clear_unknown", Some(json!({"history": true})))
        );
        assert_eq!(confirm_action_request(&ConfirmAction::ClearAliases), ("clear_aliases", None));
        assert_eq!(confirm_action_request(&ConfirmAction::ResetSettings), ("reset_settings", None));

        let mut p = PanelState::default();
        p.confirm = Some(Confirm {
            question: "Удалить?".to_string(),
            action: ConfirmAction::DeleteSession("session_x.json".into()),
        });
        apply_confirm_state(&mut p);
        assert!(p.confirm.is_none());
        assert_eq!(p.error, "движок не запущен");
        assert!(p.pending.is_empty(), "get_sessions не шлётся до успешного удаления");
    }

    #[test]
    fn session_rows_parse_per_hour() {
        let rows = parse_session_rows(&json!({"history": [{
            "file": "session_x.json", "date": "2026-12-12 10:00", "total": 5000,
            "gold_picked": 4000, "items_value": 1000, "duration_seconds": 600,
            "per_hour": 30000, "location": "Пещеры"
        }]}));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].per_hour, 30_000);
        assert_eq!(rows[0].gold, 4_000);
        assert_eq!(rows[0].items_value, 1_000);
        assert_eq!(rows[0].seconds, 600);
    }

    #[test]
    fn catalog_views_build_with_data_and_empty_states() {
        assert_eq!(Section::History.label(), "Сессии");
        let mut s = state();
        // Цены: пустое состояние.
        assert_eq!(prices_view(&s).key_ref(), Some("prices-section"));
        s.panel.price_rows = vec![
            ("Морион".to_string(), 9_900),
            ("Клык орка".to_string(), 1_500),
            ("Агат".to_string(), 100),
        ];
        s.panel.price_total = 1_837;
        s.panel.price_shown = 3;
        s.panel.alias_rows = vec![("морионк".to_string(), "Морион".to_string())];
        for sort in [PriceSort::Default, PriceSort::PriceDesc, PriceSort::PriceAsc, PriceSort::NameAsc] {
            s.panel.price_sort = sort;
            assert_eq!(prices_view(&s).key_ref(), Some("prices-section"));
        }
        // Поиск без результатов.
        s.panel.price_query.text = "редкий зверь".to_string();
        s.panel.price_rows.clear();
        s.panel.price_total = 0;
        s.panel.price_shown = 0;
        assert_eq!(prices_view(&s).key_ref(), Some("prices-section"));

        // Сессии: пусто и с таблицей.
        assert_eq!(history_view(&s).key_ref(), Some("history-section"));
        s.panel.session_rows = vec![
            SessionRow {
                file: "session_a.json".to_string(),
                date: "2026-12-12 10:00".to_string(),
                total: 1_284_500,
                gold: 428_166,
                items_value: 856_334,
                per_hour: 184_500,
                seconds: 870,
                location: "Пещеры гоблинов".to_string(),
                character: "Кирилл".to_string(),
            },
            SessionRow {
                file: "session_b.json".to_string(),
                date: "2026-12-10 20:45".to_string(),
                total: 640_000,
                gold: 210_000,
                items_value: 430_000,
                per_hour: 128_000,
                seconds: 1800,
                location: "Шахты Аранты".to_string(),
                character: "Альт".to_string(),
            },
        ];
        assert_eq!(history_view(&s).key_ref(), Some("history-section"));

        // Неизвестные: пусто, затем с выбранным трофеем и подсказками.
        assert_eq!(unknown_view(&s).key_ref(), Some("unknown-section"));
        s.stats.unknown_names = 1;
        s.stats.unknown_count = 2;
        s.stats.unknown_map = vec![("Шкура".to_string(), 2)];
        s.panel.sel_unknown = Some("Шкура".to_string());
        s.panel.unknown_suggestions = vec![("Шкура волка".to_string(), 1_200), ("Клык".to_string(), 0)];
        s.panel.unknown_history = vec![UnknownHistoryRow {
            name: "Клык волка".to_string(),
            qty: 7,
            last_date: "2026-12-21 23:10".to_string(),
            sessions: 4,
        }];
        assert_eq!(unknown_view(&s).key_ref(), Some("unknown-section"));

        // Настройки: карточка цены знака перенесена сюда, вид собирается.
        s.panel.section = Section::Settings;
        s.panel.fx_monitors = vec!["Монитор 1".to_string()];
        s.panel.cfg_fuzzy_distance.text = "2".to_string();
        s.panel.cfg_card_sign_price.text = "50 000".to_string();
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
        assert_eq!(excluded_card(&s).key_ref(), Some("card-excluded"));

        // Вкладка «Расширенные»: список мирных локаций с галочками (фильтр и пустой список).
        s.panel.cfg_ocr_workers.text = "auto".to_string();
        s.panel.excluded_open = true;
        s.panel.excluded_filter.text = "адамант".to_string();
        s.panel.excluded_set.insert("адамант".to_string());
        let root = excluded_card(&s);
        assert_eq!(root.key_ref(), Some("card-excluded"));
        s.panel.excluded_filter.text = "нет-такой-локации".to_string();
        assert_eq!(excluded_card(&s).key_ref(), Some("card-excluded"));
        s.panel.excluded_open = false;
        s.panel.excluded_filter.text.clear();
        assert_eq!(excluded_card(&s).key_ref(), Some("card-excluded"));
    }

    #[test]
    fn about_card_builds_in_info_section() {
        assert_eq!(about_card().key_ref(), Some("card-about"));
        let mut s = state();
        assert_eq!(info_section_view(&s).key_ref(), Some("info-section"));
        assert_eq!(update_card(&s).key_ref(), Some("card-update"));
        // «Инфо» — отдельный раздел навигации рядом с «Настройками», а не вкладка настроек.
        assert_eq!(Section::Info.label(), "Инфо");
        let nav = nav_sections();
        let settings_pos = nav.iter().position(|s| *s == Section::Settings).unwrap();
        assert_eq!(nav.get(settings_pos + 1), Some(&Section::Info));
        s.panel.section = Section::Settings;
        s.panel.settings_tab = SettingsTab::General;
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
        select(&mut s, Section::Info);
        assert_eq!(s.panel.section, Section::Info);
        assert_eq!(s.panel.settings_tab, SettingsTab::General);
    }

    #[test]
    fn update_card_and_modal_build_for_phases() {
        let mut s = state();
        assert_eq!(update_card(&s).key_ref(), Some("card-update"));
        let rel = crate::update::ReleaseInfo {
            version: "1.2.0".into(),
            tag: "v1.2.0".into(),
            name: "LootTrack 1.2.0".into(),
            notes: "Что нового:\n- автообновление".into(),
            html_url: "https://example.com/release".into(),
            asset_url: "https://example.com/LootTrack-portable.zip".into(),
            asset_size: 40 * 1024 * 1024,
            asset_sha256: Some("0".repeat(64)),
        };
        s.update.release = Some(rel);
        s.update.phase = crate::update::UpdatePhase::Available;
        s.update.prompt_open = true;
        assert_eq!(update_card(&s).key_ref(), Some("card-update"));
        assert_eq!(update_modal(&s).key_ref(), Some("update-overlay"));
        // Баннер показывается, когда модалка закрыта и установка не идёт.
        assert!(update_banner(&s).is_none());
        s.update.prompt_open = false;
        let banner = update_banner(&s).expect("баннер обновления");
        assert_eq!(banner.key_ref(), Some("update-banner"));
        s.update.phase = crate::update::UpdatePhase::Downloading {
            downloaded: 0,
            total: 100,
        };
        assert!(update_banner(&s).is_none());
        s.update.phase = crate::update::UpdatePhase::Available;
        s.update.prompt_open = true;
        s.update.phase = crate::update::UpdatePhase::Downloading {
            downloaded: 10 * 1024 * 1024,
            total: 40 * 1024 * 1024,
        };
        assert_eq!(update_modal(&s).key_ref(), Some("update-overlay"));
        s.update.phase = crate::update::UpdatePhase::Error;
        s.update.error = "сеть недоступна".into();
        assert_eq!(update_modal(&s).key_ref(), Some("update-overlay"));
        assert_eq!(update_card(&s).key_ref(), Some("card-update"));
        s.panel.section = Section::Settings;
        s.panel.settings_tab = SettingsTab::General;
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
    }

    #[test]
    fn hotkeys_card_settings_read_save_and_defaults() {
        assert_eq!(hotkeys_card(&state().panel).key_ref(), Some("card-hotkeys"));
        let mut s = state();
        s.panel.pending.push((1, "get_settings".to_string()));
        s.panel.apply_result(1, true, &json!({"settings": {}}), "");
        assert_eq!(s.panel.cfg_pause_key.text, "F9");
        assert_eq!(s.panel.cfg_toggle_key.text, "F10");
        assert_eq!(s.panel.cfg_panel_key.text, "F11");
        let payload = settings_save_values(&s.panel);
        assert_eq!(
            payload["values"]["hotkeys"],
            json!({ "pause": "f9", "toggle": "f10", "panel": "f11" })
        );

        s.panel.cfg_pause_key.text = "Ctrl+Alt+P".into();
        s.panel.cfg_toggle_key.text = "ctrl+shift+h".into();
        s.panel.cfg_panel_key.text = "F12".into();
        let payload = settings_save_values(&s.panel);
        assert_eq!(
            payload["values"]["hotkeys"],
            json!({ "pause": "ctrl+alt+p", "toggle": "ctrl+shift+h", "panel": "f12" })
        );

        // get_settings с settings.hotkeys: значения показываются в полях.
        s.panel.pending.push((2, "get_settings".to_string()));
        s.panel.apply_result(
            2,
            true,
            &json!({"settings": {"hotkeys": {"pause": "ctrl+alt+p", "toggle": "F8", "panel": "ctrl+shift+h"}}}),
            "",
        );
        assert_eq!(s.panel.cfg_pause_key.text, "ctrl+alt+p");
        assert_eq!(s.panel.cfg_toggle_key.text, "F8");
        assert_eq!(s.panel.cfg_panel_key.text, "ctrl+shift+h");
        // Битые/частичные значения → дефолты по действиям.
        s.panel.pending.push((3, "get_settings".to_string()));
        s.panel.apply_result(
            3,
            true,
            &json!({"settings": {"hotkeys": {"pause": "a", "toggle": "F25"}}}),
            "",
        );
        assert_eq!(s.panel.cfg_pause_key.text, "F9");
        assert_eq!(s.panel.cfg_toggle_key.text, "F10");
        assert_eq!(s.panel.cfg_panel_key.text, "F11");

        let mut st = state();
        st.panel.section = Section::Settings;
        st.panel.settings_tab = SettingsTab::General;
        assert_eq!(settings_view(&st).key_ref(), Some("settings-section"));
    }

    #[test]
    fn settings_tabs_and_views_build_for_all_tabs_with_and_without_wizard() {
        assert_eq!(SettingsTab::default(), SettingsTab::General);
        assert_eq!(
            SettingsTab::ALL,
            [
                SettingsTab::General,
                SettingsTab::Capture,
                SettingsTab::Alerts,
                SettingsTab::Trophies,
                SettingsTab::Profiles,
                SettingsTab::Service,
            ]
        );
        assert_eq!(SettingsTab::General.label(), "Общее");
        assert_eq!(SettingsTab::Capture.label(), "Захват и OCR");
        assert_eq!(SettingsTab::Alerts.label(), "Оповещения");
        assert_eq!(SettingsTab::Trophies.label(), "Трофеи и цены");
        assert_eq!(SettingsTab::Profiles.label(), "Профили");
        assert_eq!(SettingsTab::Service.label(), "Сервис");
        assert_eq!(SettingsTab::General.key(), "general");
        assert_eq!(SettingsTab::Capture.key(), "capture");
        assert_eq!(SettingsTab::Alerts.key(), "alerts");
        assert_eq!(SettingsTab::Trophies.key(), "trophies");
        assert_eq!(SettingsTab::Profiles.key(), "profiles");
        assert_eq!(SettingsTab::Service.key(), "service");

        let mut s = state();
        s.panel.section = Section::Settings;
        s.panel.fx_monitors = vec!["Монитор 1".to_string()];
        for wizard_step in [0u8, 1, 2, 3, 4] {
            s.panel.wizard_step = wizard_step;
            for tab in SettingsTab::ALL {
                s.panel.settings_tab = tab;
                let root = settings_view(&s);
                assert_eq!(root.key_ref(), Some("settings-section"), "{tab:?} wizard={wizard_step}");
            }
        }
        // Выбор раздела «Настройки» сбрасывает вкладку на «Общее».
        s.panel.settings_tab = SettingsTab::Capture;
        s.panel.wizard_step = 0;
        select(&mut s, Section::Settings);
        assert_eq!(s.panel.settings_tab, SettingsTab::General);
        assert_eq!(s.panel.section, Section::Settings);
    }

    #[test]
    fn settings_save_includes_all_fields_visible_on_either_tab() {
        let mut s = state();
        s.panel.settings_tab = SettingsTab::Capture;
        s.panel.cfg_interval.text = "0.25".into();
        s.panel.cfg_autosave.text = "300".into();
        s.panel.cfg_force_ocr.text = "6".into();
        s.panel.cfg_loc_scan.text = "15".into();
        s.panel.cfg_fuzzy.text = "0.82".into();
        s.panel.cfg_fuzzy_distance.text = "1".into();
        s.panel.cfg_ocr_lang.text = "rus+eng".into();
        s.panel.cfg_ocr_workers.text = "auto".into();
        s.panel.character_nicknames = vec![
            "Гаубица".to_string(),
            "ActiveBaby".to_string(),
            "Кирилл_777".to_string(),
        ];
        s.panel.excluded_set = ["столица варлон", "таверна"]
            .into_iter()
            .map(String::from)
            .collect();
        s.panel.cfg_card_sign_price.text = "50 000".into();
        s.panel.cfg_volume.text = "80".into();
        s.panel.cfg_fx_threshold.text = "5 000".into();
        s.panel.cfg_fx_duration.text = "1.5".into();
        s.panel.cfg_fx_intensity.text = "100".into();
        s.panel.fx_monitor = 1;
        s.panel.cfg_exp_enabled = true;
        s.panel.cfg_exp_hud = false;

        // Поля «Основных» (карты, опыт, громкость) уходят и при открытой вкладке «Расширенные».
        let payload = settings_save_values(&s.panel);
        let v = &payload["values"];
        assert_eq!(v["engine"]["interval"], json!(0.25));
        assert_eq!(v["engine"]["autosave_seconds"], json!(300));
        assert_eq!(v["engine"]["force_ocr_seconds"], json!(6.0));
        assert_eq!(v["engine"]["location_scan_seconds"], json!(15));
        assert_eq!(v["engine"]["fuzzy_threshold"], json!(0.82));
        assert_eq!(v["engine"]["fuzzy_max_distance"], json!(1));
        assert_eq!(v["engine"]["ocr_lang"], json!("rus+eng"));
        assert_eq!(v["engine"]["ocr_workers"], json!("auto"));
        assert_eq!(
            v["engine"]["character_nicknames"],
            json!(["Гаубица", "ActiveBaby", "Кирилл_777"])
        );
        assert_eq!(v["engine"]["excluded_locations"], json!(["Столица Варлон", "Таверна"]));
        assert_eq!(v["engine"]["exp_enabled"], json!(true));
        assert_eq!(v["engine"]["exp_hud"], json!(false));
        assert_eq!(v["alerts"]["volume"], json!(0.8));
        assert_eq!(v["fx"]["threshold"], json!(5000));
        assert_eq!(v["fx"]["duration_seconds"], json!(1.5));
        assert_eq!(v["fx"]["intensity"], json!(1.0));
        assert_eq!(v["fx"]["monitor"], json!(1));
        assert_eq!(v["cards"]["sign_price"], json!(50000));

        // И на «Основных» все поля, включая поля «Расширенных».
        s.panel.settings_tab = SettingsTab::General;
        s.panel.cfg_ocr_workers.text = "3".into();
        let payload = settings_save_values(&s.panel);
        assert_eq!(payload["values"]["engine"]["ocr_workers"], json!(3));
        assert_eq!(payload["values"]["cards"]["sign_price"], json!(50000));

        // clamp_scale: проверочный диапазон 80–150%, границы 50–150%, шаг 10%.
        assert_eq!(hud::clamp_scale(0.8), 0.8);
        assert_eq!(hud::clamp_scale(1.0), 1.0);
        assert_eq!(hud::clamp_scale(1.25), 1.3);
        assert_eq!(hud::clamp_scale(1.3), 1.3);
        assert_eq!(hud::clamp_scale(1.5), 1.5);
        assert_eq!(hud::clamp_scale(0.5), 0.5);
        assert_eq!(hud::clamp_scale(1.8), 1.5);
        assert_eq!(hud::clamp_scale(0.1), 0.5);
    }

    #[test]
    fn character_nicknames_list_loads_adds_edits_and_deletes() {
        let mut p = PanelState::default();
        apply_settings_fields(
            &mut p,
            &json!({"engine": {"character_nicknames": ["Гаубица", " ActiveBaby ", "Гаубица", "!!!", "Кирилл_777"]}}),
        );
        assert_eq!(p.character_nicknames, vec!["Гаубица", "ActiveBaby", "Кирилл_777"]);
        assert!(p.cfg_character_nicknames.text.is_empty());
        apply_settings_fields(&mut p, &json!({"engine": {}}));
        assert!(p.character_nicknames.is_empty());

        // Один ник за раз: один и тот же текст больше не разбивается по запятым/пробелам.
        assert_eq!(nickname_from_input(" Гаубица "), Some("Гаубица".to_string()));
        assert_eq!(nickname_from_input("Кирилл_777"), Some("Кирилл_777".to_string()));
        assert_eq!(nickname_from_input("Гаубица, ActiveBaby"), None);
        assert_eq!(nickname_from_input("Гаубица ActiveBaby"), None);
        assert_eq!(nickname_from_input("!!!"), None);

        let mut s = state();
        s.panel.cfg_character_nicknames.text = "Гаубица".into();
        add_character_nick(&mut s);
        assert_eq!(s.panel.character_nicknames, vec!["Гаубица"]);
        assert!(s.panel.cfg_character_nicknames.text.is_empty());
        // Дубль без учёта регистра не добавляется.
        s.panel.cfg_character_nicknames.text = "гаубица".into();
        add_character_nick(&mut s);
        assert_eq!(s.panel.character_nicknames.len(), 1);
        assert!(s.panel.error.contains("уже есть"));
        // Второй ник — отдельная строка списка.
        s.panel.cfg_character_nicknames.text = "ActiveBaby".into();
        add_character_nick(&mut s);
        assert_eq!(s.panel.character_nicknames, vec!["Гаубица", "ActiveBaby"]);
        // Изменение выбранной строки (Enter/«Сохранить»).
        s.panel.character_nick_edit = Some((0, test_nick_edit("Гаубика")));
        save_character_nick_edit(&mut s);
        assert_eq!(s.panel.character_nicknames, vec!["Гаубика", "ActiveBaby"]);
        assert!(s.panel.character_nick_edit.is_none());
        // Дубль при изменении отклоняется, строка остаётся прежней.
        s.panel.character_nick_edit = Some((0, test_nick_edit("activebaby")));
        save_character_nick_edit(&mut s);
        assert_eq!(s.panel.character_nicknames, vec!["Гаубика", "ActiveBaby"]);
        assert!(s.panel.character_nick_edit.is_some());
        // Удаление строки.
        remove_character_nick(&mut s, 0);
        assert_eq!(s.panel.character_nicknames, vec!["ActiveBaby"]);
        assert!(s.panel.character_nick_edit.is_none());
        // Карточка строится и с пустым списком, и с записями.
        let empty = PanelState::default();
        assert_eq!(character_nicknames_card(&empty).key_ref(), Some("card-character-nicknames"));
        assert_eq!(character_nicknames_card(&s.panel).key_ref(), Some("card-character-nicknames"));
    }

    #[test]
    fn profiles_response_updates_list_and_switch_clears_stale_lists() {
        let mut s = state();
        s.panel.pending.push((1, "get_profiles".to_string()));
        s.panel.apply_result(
            1,
            true,
            &json!({
                "active": "base",
                "active_name": "Феникс",
                "profiles": [
                    {"id": "base", "name": "Феникс", "active": true, "base": true},
                    {"id": "p1", "name": "Gelius", "active": false, "base": false}
                ]
            }),
            "",
        );
        assert_eq!(s.panel.profiles.len(), 2);
        assert_eq!(s.panel.profiles_active_name, "Феникс");
        assert_eq!(s.panel.profiles_active, "base");
        assert!(s.panel.profiles[0].active && s.panel.profiles[0].base);
        assert!(!s.panel.profiles[1].active && !s.panel.profiles[1].base);

        // Переключение: статус с автосохранением, старые списки очищены.
        s.panel.profiles_open = true;
        s.panel.profile_rename = Some(("p1".to_string(), TextEdit::default()));
        s.panel.alias_rows = vec![("марион".to_string(), "Морион".to_string())];
        s.panel.analytics_stale = false;
        s.panel.price_rows = vec![("Морион".to_string(), 9900)];
        s.panel.price_total = 1;
        s.panel.session_rows = vec![SessionRow {
            file: "session_old.json".to_string(),
            date: "2026-12-27 10:00".to_string(),
            total: 1,
            gold: 0,
            items_value: 1,
            per_hour: 1,
            seconds: 1,
            location: "Пещеры".to_string(),
            character: "Кирилл".to_string(),
        }];
        s.panel.pending.push((2, "switch_profile".to_string()));
        s.panel.apply_result(
            2,
            true,
            &json!({
                "active": "p1",
                "active_name": "Gelius",
                "switched": true,
                "saved": true,
                "name": "Gelius",
                "profiles": [
                    {"id": "base", "name": "Феникс", "active": false, "base": true},
                    {"id": "p1", "name": "Gelius", "active": true, "base": false}
                ]
            }),
            "",
        );
        assert_eq!(s.panel.profiles_active, "p1");
        assert_eq!(s.panel.profiles_active_name, "Gelius");
        assert!(s.panel.status.contains("Gelius") && s.panel.status.contains("сохранена"), "{}", s.panel.status);
        assert!(s.panel.price_rows.is_empty());
        assert_eq!(s.panel.price_total, 0);
        assert!(s.panel.session_rows.is_empty());
        assert!(s.panel.alias_rows.is_empty(), "синонимы прошлого профиля очищены");
        assert!(s.panel.analytics_stale, "встроенная аналитика перечитается под новый профиль");
        // Переход в другой раздел закрывает меню профилей и форму переименования.
        assert!(s.panel.profiles_open);
        select(&mut s, Section::Prices);
        assert!(!s.panel.profiles_open);
        assert!(s.panel.profile_rename.is_none());
        select(&mut s, Section::Settings);

        // Создание: поле имени очищено, статус с числом скопированных цен.
        s.panel.profile_new_name.text = "Lumia".to_string();
        s.panel.pending.push((3, "create_profile".to_string()));
        s.panel.apply_result(
            3,
            true,
            &json!({
                "id": "p2", "name": "Lumia", "copied_prices": 1957,
                "active": "p1", "active_name": "Gelius",
                "profiles": [
                    {"id": "base", "name": "Феникс", "active": false, "base": true},
                    {"id": "p1", "name": "Gelius", "active": true, "base": false},
                    {"id": "p2", "name": "Lumia", "active": false, "base": false}
                ]
            }),
            "",
        );
        assert!(s.panel.profile_new_name.text.is_empty());
        assert!(s.panel.status.contains("Lumia") && s.panel.status.contains("1957"), "{}", s.panel.status);
        assert_eq!(s.panel.profiles.len(), 3);

        // Переименование: форма переименования закрывается.
        s.panel.profile_rename = Some(("p2".to_string(), TextEdit::default()));
        s.panel.pending.push((4, "rename_profile".to_string()));
        s.panel.apply_result(
            4,
            true,
            &json!({
                "id": "p2", "name": "Lumia 2",
                "active": "p1", "active_name": "Gelius",
                "profiles": [
                    {"id": "base", "name": "Феникс", "active": false, "base": true},
                    {"id": "p1", "name": "Gelius", "active": true, "base": false},
                    {"id": "p2", "name": "Lumia 2", "active": false, "base": false}
                ]
            }),
            "",
        );
        assert!(s.panel.profile_rename.is_none());
        assert_eq!(s.panel.status, "профиль переименован");
        assert_eq!(s.panel.profiles[2].name, "Lumia 2");

        // Удаление: меню профилей снова открыто с обновлённым списком.
        s.panel.profiles_open = false;
        s.panel.pending.push((5, "delete_profile".to_string()));
        s.panel.apply_result(
            5,
            true,
            &json!({
                "deleted": "p2",
                "active": "p1", "active_name": "Gelius",
                "profiles": [
                    {"id": "base", "name": "Феникс", "active": false, "base": true},
                    {"id": "p1", "name": "Gelius", "active": true, "base": false}
                ]
            }),
            "",
        );
        assert!(s.panel.profiles_open);
        assert_eq!(s.panel.profiles.len(), 2);
        assert_eq!(s.panel.status, "профиль удалён");
        // Если пользователь ушёл в другой раздел, ответ delete_profile не
        // открывает меню профилей поверх чужого раздела.
        select(&mut s, Section::Prices);
        s.panel.pending.push((7, "delete_profile".to_string()));
        s.panel.apply_result(
            7,
            true,
            &json!({
                "deleted": "p1",
                "active": "base", "active_name": "Феникс",
                "profiles": [{"id": "base", "name": "Феникс", "active": true, "base": true}]
            }),
            "",
        );
        assert!(!s.panel.profiles_open, "меню профилей не всплывает поверх другого раздела");

        // Ошибка команды профиля — в error, статус не затирается.
        s.panel.pending.push((6, "create_profile".to_string()));
        s.panel.apply_result(6, false, &json!(null), "профиль с именем «Gelius» уже есть");
        assert_eq!(s.panel.error, "create_profile: профиль с именем «Gelius» уже есть");
        assert!(s.panel.status.is_empty());

        assert_eq!(
            confirm_action_request(&ConfirmAction::DeleteProfile("p1".into(), "Gelius".into())),
            ("delete_profile", Some(json!({"id": "p1"})))
        );
    }

    #[test]
    fn slot_selectors_and_slotted_unknown_pick() {
        let mut s = state();
        set_price_slots(&mut s, 2);
        assert_eq!(s.panel.price_slots, 2);
        set_price_slots(&mut s, 9);
        assert_eq!(s.panel.price_slots, 3, "слоты ограничены 0..3");
        set_price_slots(&mut s, -1);
        assert_eq!(s.panel.price_slots, 0);

        // Неизвестный со слотами: цель — базовое имя, слоты предзаполнены.
        pick_unknown(&mut s, "Видящий истину (2 слота)");
        assert_eq!(s.panel.sel_unknown.as_deref(), Some("Видящий истину (2 слота)"));
        assert_eq!(s.panel.unknown_target.text, "Видящий истину");
        assert_eq!(s.panel.unknown_slots, 2);
        // Обычный неизвестный — слоты 0.
        s.panel.unknown_target.text.clear();
        pick_unknown(&mut s, "Шкура");
        assert_eq!(s.panel.unknown_slots, 0);
        assert_eq!(s.panel.unknown_target.text, "Шкура");

        // Вьюхи с профилями и слотами собираются без паники.
        s.panel.section = Section::Settings;
        s.panel.settings_tab = SettingsTab::General;
        s.panel.profiles = vec![
            ProfileRow { id: "base".into(), name: "Феникс".into(), active: true, base: true },
            ProfileRow { id: "p1".into(), name: "Gelius".into(), active: false, base: false },
        ];
        s.panel.profiles_active_name = "Феникс".into();
        let _ = settings_view(&s);
        s.panel.profiles_open = true;
        let _ = profiles_modal(&s);
        s.panel.profiles_open = false;
        s.panel.section = Section::Prices;
        s.panel.price_form_open = true;
        let _ = prices_view(&s);
        s.panel.section = Section::Unknown;
        let _ = unknown_view(&s);
    }

    #[test]
    fn animation_picker_allows_multiple_effects_and_labels() {
        let mut s = state();
        assert_eq!(anim_label("cards"), "карты");
        assert_eq!(anim_label("cards,coins"), "карты + монеты");
        assert_eq!(anim_label("rings,sparks,flash"), "кольца + искры + вспышка");
        assert_eq!(anim_label("none"), "нет");
        assert_eq!(anim_label(""), "нет");

        // Пикер анимации строится с галочками; отмеченные id сохраняются в строке.
        s.panel.picker = Some("animation".to_string());
        s.panel.new_animation = "cards,coins".to_string();
        let modal = picker_modal(&s);
        assert_eq!(modal.key_ref(), Some("picker-overlay"));
        let toggled = crate::fx::toggle_id(&s.panel.new_animation, "cards");
        assert_eq!(toggled, "coins");
        let added = crate::fx::toggle_id(&toggled, "stars");
        assert_eq!(added, "coins,stars");

        // Форма порога с несколькими эффектами и подписью собирается.
        s.panel.picker = None;
        s.panel.section = Section::Settings;
        s.panel.alert_tiers = vec![(5000, "game.mp3".to_string(), "cards,coins".to_string())];
        s.panel.new_animation = added;
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
    }

    #[test]
    fn hall_of_fame_view_and_thanks_setting_save() {
        let mut s = state();
        s.panel.section = Section::HallOfFame;
        let view = hall_of_fame_view();
        assert_eq!(view.key_ref(), Some("fame-section"));
        s.panel.section = Section::Settings;
        s.panel.settings_tab = SettingsTab::General;
        s.panel.cfg_supporters_thanks = true;
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
        let payload = settings_save_values(&s.panel);
        assert_eq!(payload["values"]["supporters"]["thanks"], json!(true));
        s.panel.cfg_supporters_thanks = false;
        let payload = settings_save_values(&s.panel);
        assert_eq!(payload["values"]["supporters"]["thanks"], json!(false));
        assert_eq!(Section::HallOfFame.label(), "Зал славы");
    }

    #[test]
    fn nav_sections_always_include_hall_of_fame() {
        let sections = nav_sections();
        let pos = sections
            .iter()
            .position(|s| *s == Section::HallOfFame)
            .expect("Зал славы в навигации всегда");
        assert_eq!(sections.get(pos + 1), Some(&Section::Settings));
        assert_eq!(sections.get(pos.wrapping_sub(1)), Some(&Section::Analytics));
        // «Инфо» — последний пункт навигации, сразу после «Настроек».
        assert_eq!(sections.last(), Some(&Section::Info));
    }

    #[test]
    fn wizard_screen_builds_all_steps_and_regions_banner() {
        let mut s = state();
        for step in 1..=4u8 {
            s.panel.wizard_step = step;
            assert_eq!(wizard_screen(&s).key_ref(), Some("wizard-screen"), "step={step}");
        }
        // Без областей настройки показывают плашку «Настроить» (мастер можно открыть заново).
        s.panel.wizard_step = 0;
        s.panel.wizard_done = true;
        s.panel.regions_text = "окно: Royal Quest\nчат: не задана".to_string();
        s.panel.has_chat = false;
        s.panel.has_location = false;
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
        s.panel.has_chat = true;
        s.panel.has_location = true;
        assert_eq!(settings_view(&s).key_ref(), Some("settings-section"));
    }

    #[test]
    fn wizard_tracks_regions_and_ocr_check() {
        assert!(should_auto_start_wizard(false, true, false, 0));
        assert!(should_auto_start_wizard(true, false, false, 0));
        assert!(!should_auto_start_wizard(true, true, false, 0));
        assert!(!should_auto_start_wizard(false, false, true, 0));
        assert!(!should_auto_start_wizard(false, false, false, 2));

        let mut s = state();
        s.panel.wizard_done = true;
        s.panel.pending.push((1, "get_regions".to_string()));
        s.panel.apply_result(
            1,
            true,
            &json!({
                "window_title": "Royal Quest",
                "client_size": [1920, 1080],
                "chat": [10, 20, 300, 200],
                "location": [40, 20, 160, 40],
                "exp": null,
                "character": [80, 20, 200, 40]
            }),
            "",
        );
        assert!(s.panel.has_chat && s.panel.has_location && !s.panel.has_exp && s.panel.has_character);
        assert_eq!(s.panel.window_label, "Royal Quest · 1920×1080");
        assert!(!s.panel.check_done);
        s.panel.pending.push((2, "check_regions".to_string()));
        s.panel.apply_result(
            2,
            true,
            &json!({
                "chat": ["Получено: 100 золота", "Камень"],
                "location": "Пещера",
                "exp": [],
                "character": "Гаубица"
            }),
            "",
        );
        assert!(s.panel.check_done);
        assert_eq!(s.panel.check_chat, "Получено: 100 золота | Камень");
        assert_eq!(s.panel.check_location, "Пещера");
        assert!(s.panel.check_exp.is_empty());
        assert_eq!(s.panel.check_character, "Гаубица");
        assert!(s.panel.regions_check.contains("локация: Пещера"));
        // Области обновились — прошлая проверка OCR сбрасывается.
        s.panel.pending.push((3, "get_regions".to_string()));
        s.panel.apply_result(
            3,
            true,
            &json!({"window_title":"Royal Quest","client_size":[1920,1080],"chat":null,"location":null,"exp":null}),
            "",
        );
        assert!(!s.panel.has_chat && !s.panel.has_location && !s.panel.has_character);
        assert!(!s.panel.check_done);
        assert!(s.panel.check_chat.is_empty());
    }
}

===== END FILE: ui-rune/src/panel.rs =====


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


===== FILE: ui-rune/src/theme.rs (196 lines, 7860 bytes) =====
//! Темы оформления HUD: «Glass» (по умолчанию) и «Royal Quest» (пергаментная
//! таблица, глянцевые кнопки, тёмно-синие рамки).

use rune::tok::{Family, TextStyle};
use rune::Color;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Glass,
    Royal,
}

impl Theme {
    pub fn from_name(name: &str) -> Self {
        match name {
            "royal" => Theme::Royal,
            _ => Theme::Glass,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Glass => "glass",
            Theme::Royal => "royal",
        }
    }

    pub fn is_royal(self) -> bool {
        matches!(self, Theme::Royal)
    }
}

/// Серифный шрифт для темы Royal Quest (капс/числа как в игре).
const ROYAL_SERIF: Family = Family::Named("Palatino Linotype, Georgia, Times New Roman, serif");

// --- палитра Royal Quest ---
/// Тёмно-коричневый текст на пергаменте.
pub const R_BROWN: Color = Color { r: 0.180, g: 0.129, b: 0.067, a: 1.0 };
/// Светло-коричневый (подписи на пергаменте).
pub const R_BROWN_LIGHT: Color = Color { r: 0.588, g: 0.439, b: 0.227, a: 1.0 };
/// Текст на тёмном фоне / кнопках.
pub const R_CREAM: Color = Color { r: 0.953, g: 0.906, b: 0.812, a: 1.0 };
/// Золотистый акцент.
pub const R_GOLD: Color = Color { r: 0.941, g: 0.776, b: 0.416, a: 1.0 };
/// Кольцо радиокружка (включённый/доступный).
pub const R_RING: Color = Color { r: 0.588, g: 0.451, b: 0.243, a: 1.0 };
/// Кольцо радиокружка (выключенный/сводная строка).
pub const R_RING_DIM: Color = Color { r: 0.470, g: 0.353, b: 0.188, a: 1.0 };
/// Тёмная середина кружка.
pub const R_DARK: Color = Color { r: 0.133, g: 0.098, b: 0.055, a: 1.0 };
/// Зелёная точка (категория показана).
pub const R_GREEN: Color = Color { r: 0.455, g: 0.808, b: 0.290, a: 1.0 };
/// Кремовый текст на глянцевых кнопках/лентах.
pub const R_BTN_TEXT: Color = Color { r: 0.980, g: 0.941, b: 0.843, a: 1.0 };
/// Текст неактивной (скрытой) категории.
pub const R_MUTED: Color = Color { r: 0.180, g: 0.129, b: 0.067, a: 0.38 };

pub fn title(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(11.0, 700.0).tracking(0.4),
        Theme::Royal => TextStyle::new(13.0, 700.0).tracking(1.6).family(ROYAL_SERIF),
    }
}

pub fn label(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(9.5, 600.0).tracking(0.3),
        Theme::Royal => TextStyle::new(10.0, 600.0).tracking(1.0).family(ROYAL_SERIF),
    }
}

pub fn hero(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(36.0, 700.0)
            .tracking(-0.6)
            .features("'tnum' 1"),
        Theme::Royal => TextStyle::new(38.0, 700.0)
            .tracking(0.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn tiny(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(9.0, 600.0),
        Theme::Royal => TextStyle::new(9.5, 600.0).tracking(0.5).family(ROYAL_SERIF),
    }
}

pub fn section(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(10.5, 600.0),
        Theme::Royal => TextStyle::new(11.0, 600.0).tracking(0.3).family(ROYAL_SERIF),
    }
}

pub fn body(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(12.0, 500.0),
        Theme::Royal => TextStyle::new(12.5, 600.0).tracking(0.8).family(ROYAL_SERIF),
    }
}

pub fn value(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(15.0, 600.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(15.5, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn stat_value(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(17.0, 600.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(18.0, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn compact(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(20.0, 700.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(20.0, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

// --- стили темы Royal Quest ---
/// Шапка «LOOTTRACK» на стальной плашке.
pub fn royal_header() -> TextStyle {
    TextStyle::new(15.5, 700.0).tracking(2.2).family(ROYAL_SERIF)
}
/// Мини-шапка вертикального компакта 76×18.
pub fn royal_tiny() -> TextStyle {
    TextStyle::new(6.8, 700.0).tracking(0.7).family(ROYAL_SERIF)
}
/// Заголовок мини-шапки с логотипом слева (уже, чтобы влезть между логотипом и краем).
pub fn royal_tiny_center() -> TextStyle {
    TextStyle::new(6.0, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Название строки в пергаментной таблице.
pub fn royal_name() -> TextStyle {
    TextStyle::new(11.5, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Значение в строке обычной таблицы.
pub fn royal_value() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Значение в компактной таблице (вторичные строки) — как в обычном режиме.
pub fn royal_value_cv() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Значение главной метрики в вертикальном компакте — как в обычном режиме.
pub fn royal_value_cv_main() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Текст глянцевой кнопки 172×34.
pub fn royal_btn() -> TextStyle {
    TextStyle::new(11.5, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Текст кнопки 76×28 (вертикальный компакт).
pub fn royal_btn_sm() -> TextStyle {
    TextStyle::new(9.2, 700.0).tracking(0.2).family(ROYAL_SERIF)
}
/// Текст ленты «ПАУЗА» (176×32).
pub fn royal_ribbon() -> TextStyle {
    TextStyle::new(12.5, 700.0).tracking(2.4).family(ROYAL_SERIF)
}
/// Текст маленькой ленты 64×16.
pub fn royal_ribbon_small() -> TextStyle {
    TextStyle::new(5.8, 700.0).tracking(0.8).family(ROYAL_SERIF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_roundtrip() {
        assert_eq!(Theme::from_name("glass"), Theme::Glass);
        // Удалённая тема «Фэнтези» и неизвестные имена открываются как Glass.
        assert_eq!(Theme::from_name("fantasy"), Theme::Glass);
        assert_eq!(Theme::from_name("royal"), Theme::Royal);
        assert_eq!(Theme::from_name("unknown"), Theme::Glass);
        assert_eq!(Theme::Glass.name(), "glass");
        assert_eq!(Theme::Royal.name(), "royal");
        assert!(Theme::Royal.is_royal());
        assert!(!Theme::Glass.is_royal());
        // HUD-темы только Glass и Royal Quest: «opencode» — тема окон, не HUD.
        assert_eq!(Theme::from_name("opencode"), Theme::Glass);
    }
}
===== END FILE: ui-rune/src/theme.rs =====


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
