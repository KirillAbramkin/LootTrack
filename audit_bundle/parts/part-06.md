<!-- LootTrack audit bundle: ЧАСТЬ 6 из 15. Не отвечай, пока не получишь все части и промт. -->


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
