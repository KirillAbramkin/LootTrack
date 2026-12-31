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
    /// Неопознанные монстры (сырое OCR-имя → сколько раз пропущено) за сессию.
    unknown: std::collections::BTreeMap<String, i64>,
    /// Идёт `prime` (старые строки чата): неопознанные в сессию не пишем.
    priming: bool,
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
            unknown: std::collections::BTreeMap::new(),
            priming: false,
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
        self.unknown.clear();
        self.dropped = 0;
        self.duplicates = 0;
    }

    /// Неопознанные монстры (сырое имя → количество), накопленные парсером.
    pub fn unknown_monsters(&self) -> &std::collections::BTreeMap<String, i64> {
        &self.unknown
    }

    /// Забирает накопленных неопознанных монстров (для «Неизвестных»/статистики).
    pub fn take_unknown_monsters(&mut self) -> std::collections::BTreeMap<String, i64> {
        std::mem::take(&mut self.unknown)
    }

    /// Помечает строки текущего лога как уже обработанные, не начисляя опыт.
    pub fn prime(&mut self, lines: &[String]) -> usize {
        let mut frame: HashMap<String, i64> = HashMap::new();
        let mut count = 0usize;
        self.priming = true;
        for line in lines {
            if self.parse_line(line, &mut frame).is_some() {
                count += 1;
            }
        }
        self.priming = false;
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
        // Не нашли в справочнике → убийство не идёт в аналитику, имя копится в
        // «неопознанных монстрах» (кроме prime старых строк).
        let monster = match self.monsters.as_mut() {
            Some(book) if !book.is_empty() => match book.resolve_opt(&monster) {
                Some(canonical) => canonical,
                None => {
                    if !self.priming {
                        *self.unknown.entry(monster).or_insert(0) += 1;
                    }
                    self.dropped += 1;
                    return None;
                }
            },
            _ => monster,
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
        assert_eq!(monsters, vec!["Луговая Жужа", "Жук Носорог", "Кабан", "Зомби Воин"]);
        assert_eq!(events[2].exp, 0, "kill-only сохраняет опыт 0");
        assert_eq!(events[3].exp, 7);
        // Не найден в справочнике → в аналитику не попадает, копится в неопознанных.
        assert_eq!(parser.unknown_monsters().get("Неизвестный моб"), Some(&1));
        let taken = parser.take_unknown_monsters();
        assert_eq!(taken.get("Неизвестный моб"), Some(&1));
        assert!(parser.unknown_monsters().is_empty());
        // При prime старые строки не засоряют неопознанных.
        let mut primed = ExpParser::new().with_monsters(test_book(0.82));
        primed.prime(&lines(&["20:39:31 Неизвестный моб погибает. Получено опыта: 5."]));
        assert!(primed.unknown_monsters().is_empty());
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
    fn shared_chat_lines_ignore_loot_and_do_not_double_count() {
        // Один и тот же кадр общего чата: строки лута EXP-парсер игнорирует,
        // опыт/убийства считаются один раз; повторный OCR того же кадра — дубль.
        let mut parser = ExpParser::new().with_monsters(test_book(0.82));
        parser.clock_override = Some((20, 40, 0));
        let frame = lines(&[
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Получен предмет: Сердце стужи",
            "20:39:30 Жук погибает. Получено опыта: 3.",
            "20:39:31 Поднято 1987 золота",
        ]);
        let events = parser.parse_frame(&frame);
        assert_eq!(events.len(), 2, "только строки опыта: {:?}", events);
        assert_eq!(events[0].monster, "Луговая Жужа");
        assert_eq!(events[0].exp, 14);
        assert_eq!(events[1].monster, "Жук");
        assert_eq!(events[1].exp, 3);
        assert!(parser.unknown_monsters().is_empty(), "строки лута не дают неопознанных монстров");
        let again = parser.parse_frame(&frame);
        assert!(again.is_empty(), "повторный кадр не задваивает опыт/убийства");
    }

    #[test]
    fn set_monster_threshold_affects_parser() {
        let mut parser = ExpParser::new().with_monsters(test_book(0.95));
        let events = parser.parse_frame(&lines(&[
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
        ]));
        assert!(events.is_empty(), "порог 0.95 не пропускает опечатку — в аналитику не идёт");
        assert_eq!(parser.unknown_monsters().get("Луковая Жужа"), Some(&1));
        parser.take_unknown_monsters();
        parser.set_monster_threshold(0.82);
        assert_eq!(parser.monster_book().unwrap().threshold, 0.82);
        let events = parser.parse_frame(&lines(&[
            "20:39:29 Луковая Жужа погибает. Получено опыта: 14.",
        ]));
        assert_eq!(events[0].monster, "Луговая Жужа");
    }
}
