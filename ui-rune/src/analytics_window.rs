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
