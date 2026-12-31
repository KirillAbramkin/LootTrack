//! Разбор строк протокола движка (см. `loottrack/protocol.py`).
//!
//! Разбор намеренно мягкий: неизвестные поля игнорируются, отсутствующие
//! получают нейтральные значения. UI не должен падать из-за лишнего поля.

use serde_json::{Value, json};

#[derive(Debug, Default, Clone)]
pub struct LocationStat {
    pub location: String,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub seconds: i64,
    /// Разбирается на будущее: в текущем UI не отображается.
    #[allow(dead_code)]
    pub per_hour: i64,
    pub is_current: bool,
}

#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub total: i64,
    pub gold: i64,
    /// Стоимость предметов; на HUD не выводится отдельно (входит в total).
    #[allow(dead_code)]
    pub items_value: i64,
    pub rate: i64,
    pub items: i64,
    /// Уникальных имён; в компактном HUD не выводим.
    #[allow(dead_code)]
    pub unique: i64,
    pub unknown_names: i64,
    pub unknown_count: i64,
    pub elapsed: i64,
    pub location: String,
    /// Ник персонажа текущей сессии (пусто/«Неизвестно», пока не распознан).
    pub character: String,
    pub window_found: bool,
    pub paused: bool,
    /// Автопауза в мирной локации и ручная пауза раздельно (для HUD «Пауза: город»).
    pub town_paused: bool,
    pub manual_paused: bool,
    /// Разбирается для отладки; на HUD имена добычи не показываем —
    /// они пишутся в loottrack.log и в журнал сессии.
    #[allow(dead_code)]
    pub last_event: String,
    /// Секунды с последнего успешного OCR; 0 — ещё не было.
    pub ocr_lag: i64,
    /// Известные предметы текущей сессии; используется в окне «Текущая сессия».
    pub items_map: Vec<(String, i64)>,
    /// Суммарная стоимость известных предметов (имя → сумма по журналу).
    /// Необязательное поле: старые движки его не присылают.
    pub item_values_map: Vec<(String, i64)>,
    pub unknown_map: Vec<(String, i64)>,
    pub categories: Vec<(String, i64)>,
    pub location_stats: Vec<LocationStat>,
    /// Опыт текущей сессии и опыт в час.
    pub exp: i64,
    pub exp_rate: i64,
    /// Убитые монстры: имя → количество.
    pub kills: Vec<(String, i64)>,
    /// Неопознанные монстры (нет в справочнике): сырое имя → количество.
    pub unknown_monsters: Vec<(String, i64)>,
    /// Включён ли учёт опыта/убийств (настройка `engine.exp_enabled`).
    /// Старые движки поле не присылают → false.
    pub exp_enabled: bool,
    /// Показывать ли строки опыта на HUD (настройка `engine.exp_hud` при
    /// включённом учёте). Старые движки поле не присылают → берём `exp_enabled`.
    pub exp_hud: bool,
}

impl Stats {
    /// Общее количество убитых монстров.
    pub fn kills_total(&self) -> i64 {
        self.kills.iter().map(|(_, qty)| *qty).sum()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Stats(Stats),
    Drop {
        name: String,
        total: i64,
        /// Количество предмета в дропе (старые отправители без поля → 1).
        quantity: i64,
        /// Порог сработавшего алерта; UI его не показывает.
        #[allow(dead_code)]
        threshold: i64,
        /// Какую анимацию проигрывать (none/rings/cards/coins).
        animation: String,
        /// Категория предмета из справочника типов (Карта/Трофей/Экипировка/…), если есть.
        category: String,
    },
    Notice { text: String, level: String },
    SessionSaved(String),
    /// Заголовок окна не показываем: состояние «найдено/не найдено» и так
    /// приходит в каждом снимке.
    #[allow(dead_code)]
    Window { found: bool, title: String },
    /// Ответ на команду с `id` (протокол v2): `ok` + `data` либо ошибка.
    Result { id: i64, ok: bool, data: Value, error: String },
}

fn int(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Карта «имя → количество» из объекта снимка (`items`/`unknown`).
fn pairs(v: &Value, key: &str) -> Vec<(String, i64)> {
    v.get(key)
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(k, val)| (k.clone(), val.as_i64().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default()
}

/// Список пар `[["имя", количество], ...]` (`unknown_monsters`).
fn pair_list(v: &Value, key: &str) -> Vec<(String, i64)> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let a = entry.as_array()?;
                    let name = a.first()?.as_str()?.to_string();
                    let qty = a.get(1).and_then(Value::as_i64).unwrap_or(0);
                    Some((name, qty))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn location_stats(v: &Value) -> Vec<LocationStat> {
    v.get("location_stats")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let obj = entry.as_object()?;
                    Some(LocationStat {
                        location: obj.get("location").and_then(Value::as_str).unwrap_or_default().to_string(),
                        gold: obj.get("gold").and_then(Value::as_i64).unwrap_or(0),
                        items_value: obj.get("items_value").and_then(Value::as_i64).unwrap_or(0),
                        total: obj.get("total").and_then(Value::as_i64).unwrap_or(0),
                        seconds: obj.get("seconds").and_then(Value::as_i64).unwrap_or(0),
                        per_hour: obj.get("per_hour").and_then(Value::as_i64).unwrap_or(0),
                        is_current: obj.get("is_current").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse(line: &str) -> Option<Message> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    let obj = value.as_object()?;
    match obj.get("t")?.as_str()? {
        "stats" => {
            let exp_enabled = flag(&value, "exp_enabled");
            // Обратная совместимость: старый движок шлёт только `exp_enabled`.
            let exp_hud = value
                .get("exp_hud")
                .and_then(Value::as_bool)
                .map(|hud| hud && exp_enabled)
                .unwrap_or(exp_enabled);
            Some(Message::Stats(Stats {
                total: int(&value, "total"),
                gold: int(&value, "gold_picked"),
                items_value: int(&value, "items_value"),
                rate: int(&value, "per_hour"),
                items: int(&value, "items_count"),
                unique: int(&value, "unique_items"),
                unknown_names: int(&value, "unknown_items"),
                unknown_count: int(&value, "unknown_count"),
                elapsed: int(&value, "elapsed_seconds"),
                location: text(&value, "location"),
                character: text(&value, "character"),
                window_found: flag(&value, "window_found"),
                paused: flag(&value, "paused"),
                town_paused: flag(&value, "town_paused"),
                manual_paused: flag(&value, "manual_paused"),
                last_event: text(&value, "last_event"),
                ocr_lag: obj
                    .get("ocr")
                    .and_then(|o| o.get("lag"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                items_map: pairs(&value, "items"),
                item_values_map: pairs(&value, "item_values"),
                unknown_map: pairs(&value, "unknown"),
                categories: pairs(&value, "categories"),
                location_stats: location_stats(&value),
                exp: int(&value, "exp"),
                exp_rate: int(&value, "exp_per_hour"),
                kills: pairs(&value, "kills"),
                unknown_monsters: pair_list(&value, "unknown_monsters"),
                exp_enabled,
                exp_hud,
            }))
        }
        "drop" => Some(Message::Drop {
            name: text(&value, "name"),
            total: int(&value, "total"),
            quantity: value
                .get("quantity")
                .and_then(serde_json::Value::as_i64)
                .filter(|q| *q > 0)
                .unwrap_or(1),
            threshold: int(&value, "threshold"),
            animation: text(&value, "animation"),
            category: text(&value, "category"),
        }),
        "notice" => Some(Message::Notice {
            text: text(&value, "text"),
            level: text(&value, "level"),
        }),
        "session_saved" => Some(Message::SessionSaved(text(&value, "file"))),
        "window" => Some(Message::Window {
            found: flag(&value, "found"),
            title: text(&value, "title"),
        }),
        "result" => Some(Message::Result {
            id: int(&value, "id"),
            ok: flag(&value, "ok"),
            data: value.get("data").cloned().unwrap_or(Value::Null),
            error: text(&value, "error"),
        }),
        _ => None,
    }
}

/// Команда v2 одной строкой для stdin движка: имя, данные (если есть) и `id`.
pub fn command(name: &str, data: Option<&Value>, id: i64) -> String {
    let mut obj = json!({ "t": "cmd", "v": 2, "name": name, "id": id });
    if let Some(data) = data {
        obj["data"] = data.clone();
    }
    obj.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stats() {
        let line = r#"{"t":"stats","v":1,"total":1284500,"gold_picked":428166,"items_value":856334,
            "per_hour":184500,"items_count":56,"unique_items":5,"unknown_items":4,
            "elapsed_seconds":870,"location":"Пещеры голбинов","window_found":true,
            "paused":false,"last_event":"+1 500 голд","goal":{"target":2500000,"enabled":true}}"#;
        let Message::Stats(s) = parse(line).unwrap() else { panic!("stats") };
        assert_eq!(s.total, 1_284_500);
        assert_eq!(s.gold, 428_166);
        assert_eq!(s.rate, 184_500);
        assert_eq!(s.elapsed, 870);
        assert_eq!(s.location, "Пещеры голбинов");
        assert!(s.window_found);
    }

    #[test]
    fn missing_fields_are_neutral() {
        let Message::Stats(s) = parse(r#"{"t":"stats"}"#).unwrap() else { panic!() };
        assert_eq!(s.total, 0);
        assert!(!s.window_found);
        assert!(s.character.is_empty());
    }

    #[test]
    fn parses_character_nick() {
        let Message::Stats(s) =
            parse(r#"{"t":"stats","v":2,"character":"Кирилл","location":"Пещеры"}"#).unwrap()
        else {
            panic!()
        };
        assert_eq!(s.character, "Кирилл");
        assert_eq!(s.location, "Пещеры");
    }

    #[test]
    fn parses_other_messages() {
        let Message::Notice { level, .. } = parse(r#"{"t":"notice","text":"ok","level":"warn"}"#).unwrap() else { panic!() };
        assert_eq!(level, "warn");
        let Message::Window { found, title } = parse(r#"{"t":"window","found":true,"title":"Royal Quest"}"#).unwrap() else { panic!() };
        assert!(found);
        assert_eq!(title, "Royal Quest");
        let Message::Drop { threshold, animation, quantity, .. } = parse(r#"{"t":"drop","name":"Морион","total":9900,"threshold":5000,"animation":"cards"}"#).unwrap() else { panic!() };
        assert_eq!(threshold, 5000);
        assert_eq!(animation, "cards");
        assert_eq!(quantity, 1, "старый формат без quantity → 1");
        let Message::Drop { quantity, .. } = parse(
            r#"{"t":"drop","name":"Морион","total":19800,"quantity":3,"threshold":5000,"animation":"cards"}"#,
        )
        .unwrap() else { panic!() };
        assert_eq!(quantity, 3);
        let Message::Drop { quantity, .. } = parse(
            r#"{"t":"drop","name":"Морион","total":9900,"quantity":0,"threshold":5000,"animation":"cards"}"#,
        )
        .unwrap() else { panic!() };
        assert_eq!(quantity, 1, "нулевое/битое quantity → 1");
    }

    #[test]
    fn parses_stats_maps_and_unknown_count() {
        let line = r#"{"t":"stats","v":2,"total":100,"gold_picked":40,"items_value":60,
            "per_hour":500,"items_count":5,"unique_items":2,"unknown_items":2,"unknown_count":7,
            "elapsed_seconds":60,"location":"Пещеры","window_found":true,"paused":false,
            "last_event":"","items":{"Морион":3,"Клык":2},
            "item_values":{"Морион":29700,"Клык":300},"unknown":"bad",
            "exp":1234,"exp_per_hour":567,"kills":{"Кабан":2,"Жук Носорог":1},"exp_enabled":true,
            "ocr":{"lag":12},
            "location_stats":[{"location":"Пещеры","gold":40,"items_value":60,"total":100,
            "seconds":60,"per_hour":500,"is_current":true}]}"#;
        let Message::Stats(s) = parse(line).unwrap() else { panic!("stats") };
        // serde_json по умолчанию хранит ключи отсортированными (BTreeMap).
        assert_eq!(s.items_map, vec![("Клык".into(), 2), ("Морион".into(), 3)]);
        assert_eq!(
            s.item_values_map,
            vec![("Клык".into(), 300), ("Морион".into(), 29700)]
        );
        assert!(s.unknown_map.is_empty()); // не-объект → пусто, без паники
        assert_eq!(s.unknown_names, 2);
        assert_eq!(s.unknown_count, 7);
        assert_eq!(s.ocr_lag, 12);
        assert_eq!(s.location_stats.len(), 1);
        assert_eq!(s.location_stats[0].location, "Пещеры");
        assert!(s.location_stats[0].is_current);
        assert_eq!(s.exp, 1234);
        assert_eq!(s.exp_rate, 567);
        assert_eq!(s.kills_total(), 3);
        assert_eq!(s.kills, vec![("Жук Носорог".to_string(), 1), ("Кабан".to_string(), 2)]);
        assert!(s.exp_enabled);
        // Старый движок без `exp_hud`: показ на HUD следует за учётом.
        assert!(s.exp_hud);
    }

    #[test]
    fn exp_hud_falls_back_to_exp_enabled_and_hides_when_disabled() {
        let parse = |line: &str| match parse(line).unwrap() {
            Message::Stats(s) => s,
            _ => panic!("stats"),
        };
        let hidden = parse(r#"{"t":"stats","exp_enabled":true,"exp_hud":false}"#);
        assert!(hidden.exp_enabled);
        assert!(!hidden.exp_hud);
        let off = parse(r#"{"t":"stats","exp_enabled":false,"exp_hud":true}"#);
        assert!(!off.exp_enabled);
        assert!(!off.exp_hud, "при выключенном учёте строки опыта скрыты");
        let old_off = parse(r#"{"t":"stats","exp_enabled":false}"#);
        assert!(!old_off.exp_enabled);
        assert!(!old_off.exp_hud);
        let old_on = parse(r#"{"t":"stats","exp_enabled":true}"#);
        assert!(old_on.exp_hud);
        let legacy = parse(r#"{"t":"stats"}"#);
        assert!(!legacy.exp_enabled && !legacy.exp_hud);
    }

    #[test]
    fn parses_result_ok_and_error() {
        let Message::Result { id, ok, data, error } =
            parse(r#"{"t":"result","v":2,"id":7,"ok":true,"data":{"total":1}}"#).unwrap()
        else { panic!("result") };
        assert_eq!(id, 7);
        assert!(ok);
        assert_eq!(data["total"], 1);
        assert!(error.is_empty());

        let Message::Result { id, ok, data, error } =
            parse(r#"{"t":"result","v":2,"id":8,"ok":false,"error":"нет команды"}"#).unwrap()
        else { panic!("result") };
        assert_eq!(id, 8);
        assert!(!ok);
        assert_eq!(error, "нет команды");
        assert!(data.is_null());
    }

    #[test]
    fn command_builder_omits_empty_data() {
        let line = command("get_settings", None, 3);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["name"], "get_settings");
        assert_eq!(value["id"], 3);
        assert!(value.get("data").is_none());

        let line = command("set_price", Some(&serde_json::json!({"name": "Морион", "price": 9900})), 4);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["data"]["price"], 9900);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("").is_none());
        assert!(parse("not json").is_none());
        assert!(parse(r#"{"t":"unknown"}"#).is_none());
        assert!(parse("[1,2]").is_none());
    }

}
