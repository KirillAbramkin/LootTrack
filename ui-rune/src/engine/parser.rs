//! Разбор чата, статистика сессии, локации и нечёткое сравнение строк
//! (порт `loottrack/domain/parser.py`, `stats.py`, `data/locations.py`,
//! `data/prices.py` — нормализация и difflib.SequenceMatcher).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;
use std::time::Instant;

use chrono::{Local, Timelike};
use regex::Regex;
use serde_json::{json, Map, Value};

use super::store::{parse_slot_key, slot_key, PriceBook, TypeBook};

// ---------------------------------------------------------------------------
// Нормализация и триграммы (data/prices.py)
// ---------------------------------------------------------------------------

fn re_punct() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\w\s]").unwrap())
}

fn re_spaces() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

pub fn normalize(name: &str) -> String {
    let text = name.replace('ё', "е").replace('Ё', "Е").to_lowercase();
    let text = re_punct().replace_all(&text, " ");
    re_spaces().replace_all(&text, " ").trim().to_string()
}

pub fn trigrams(s: &str) -> HashSet<String> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 3 {
        let mut set = HashSet::new();
        set.insert(s.to_string());
        return set;
    }
    let mut set = HashSet::new();
    for i in 0..=chars.len() - 3 {
        let gram: String = chars[i..i + 3].iter().collect();
        set.insert(gram);
    }
    set
}

// ---------------------------------------------------------------------------
// difflib.SequenceMatcher (autojunk=False, isjunk=None)
// ---------------------------------------------------------------------------

fn calc_ratio(matches: usize, length: usize) -> f64 {
    if length > 0 {
        2.0 * matches as f64 / length as f64
    } else {
        1.0
    }
}

pub struct SequenceMatcher {
    a: Vec<char>,
    b: Vec<char>,
    b2j: HashMap<char, Vec<usize>>,
    blocks: Option<Vec<(usize, usize, usize)>>,
}

impl SequenceMatcher {
    pub fn new(a: &str, b: &str) -> Self {
        let mut m = Self { a: Vec::new(), b: Vec::new(), b2j: HashMap::new(), blocks: None };
        m.set_seq2(b);
        m.set_seq1(a);
        m
    }

    pub fn set_seq1(&mut self, a: &str) {
        self.a = a.chars().collect();
        self.blocks = None;
    }

    pub fn set_seq2(&mut self, b: &str) {
        self.b = b.chars().collect();
        self.b2j.clear();
        for (i, ch) in self.b.iter().enumerate() {
            self.b2j.entry(*ch).or_default().push(i);
        }
        self.blocks = None;
    }

    pub fn real_quick_ratio(&self) -> f64 {
        let (la, lb) = (self.a.len(), self.b.len());
        calc_ratio(la.min(lb), la + lb)
    }

    fn find_longest_match(
        &self,
        alo: usize,
        ahi: usize,
        blo: usize,
        bhi: usize,
    ) -> (usize, usize, usize) {
        let mut besti = alo;
        let mut bestj = blo;
        let mut bestsize = 0usize;
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut newj2len: HashMap<usize, usize> = HashMap::new();
            if let Some(indices) = self.b2j.get(&self.a[i]) {
                for &j in indices {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let prev = if j > 0 { j2len.get(&(j - 1)).copied().unwrap_or(0) } else { 0 };
                    let k = prev + 1;
                    newj2len.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = newj2len;
        }
        // isjunk=None: расширение по не-джанк элементам (первый цикл в Python)
        while besti > alo && bestj > blo && self.a[besti - 1] == self.b[bestj - 1] {
            besti -= 1;
            bestj -= 1;
            bestsize += 1;
        }
        while besti + bestsize < ahi
            && bestj + bestsize < bhi
            && self.a[besti + bestsize] == self.b[bestj + bestsize]
        {
            bestsize += 1;
        }
        (besti, bestj, bestsize)
    }

    pub fn matching_blocks(&mut self) -> Vec<(usize, usize, usize)> {
        if let Some(blocks) = &self.blocks {
            return blocks.clone();
        }
        let (la, lb) = (self.a.len(), self.b.len());
        let mut queue = vec![(0usize, la, 0usize, lb)];
        let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let (i, j, k) = self.find_longest_match(alo, ahi, blo, bhi);
            if k > 0 {
                blocks.push((i, j, k));
                if alo < i && blo < j {
                    queue.push((alo, i, blo, j));
                }
                if i + k < ahi && j + k < bhi {
                    queue.push((i + k, ahi, j + k, bhi));
                }
            }
        }
        blocks.sort_unstable();
        let mut non_adjacent: Vec<(usize, usize, usize)> = Vec::new();
        let (mut i1, mut j1, mut k1) = (0usize, 0usize, 0usize);
        for (i2, j2, k2) in blocks {
            if i1 + k1 == i2 && j1 + k1 == j2 {
                k1 += k2;
            } else {
                if k1 > 0 {
                    non_adjacent.push((i1, j1, k1));
                }
                i1 = i2;
                j1 = j2;
                k1 = k2;
            }
        }
        if k1 > 0 {
            non_adjacent.push((i1, j1, k1));
        }
        non_adjacent.push((la, lb, 0));
        self.blocks = Some(non_adjacent.clone());
        non_adjacent
    }

    pub fn ratio(&mut self) -> f64 {
        let blocks = self.matching_blocks();
        let matches: usize = blocks.iter().map(|b| b.2).sum();
        calc_ratio(matches, self.a.len() + self.b.len())
    }
}

// ---------------------------------------------------------------------------
// Модели событий и совпадений
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub canonical: String,
    pub price: Option<i64>,
    pub ratio: f64,
    pub source: String,
}

impl Match {
    pub fn found(&self) -> bool {
        self.price.is_some()
    }

    pub fn new(canonical: impl Into<String>, price: Option<i64>, ratio: f64, source: &str) -> Self {
        Self { canonical: canonical.into(), price, ratio, source: source.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemEvent {
    pub name: String,
    pub raw_name: String,
    pub quantity: i64,
    pub unit_price: Option<i64>,
    pub total: i64,
    pub time: String,
    pub location: String,
    pub ratio: f64,
}

impl ItemEvent {
    pub fn resolved(&self) -> bool {
        self.unit_price.is_some()
    }

    pub fn to_dict(&self) -> Value {
        let mut obj = json!({
            "type": if self.resolved() { "item" } else { "item_unknown" },
            "name": self.name,
            "quantity": self.quantity,
            "price": self.unit_price,
            "total": self.total,
            "time": self.time,
            "location": self.location,
        });
        // Поле "slots" появляется только у слотовых предметов: при slots = 0
        // формат события байт-в-байт прежний (parity с Python-эталоном).
        let slots = parse_slot_key(&self.name).1;
        if slots > 0 {
            if let Some(map) = obj.as_object_mut() {
                map.insert("slots".to_string(), json!(slots));
            }
        }
        obj
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GoldEvent {
    pub amount: i64,
    pub time: String,
    pub location: String,
}

impl GoldEvent {
    pub fn to_dict(&self) -> Value {
        json!({
            "type": "gold",
            "amount": self.amount,
            "time": self.time,
            "location": self.location,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Item(ItemEvent),
    Gold(GoldEvent),
}

impl Event {
    pub fn to_dict(&self) -> Value {
        match self {
            Event::Item(e) => e.to_dict(),
            Event::Gold(e) => e.to_dict(),
        }
    }

    pub fn time(&self) -> &str {
        match self {
            Event::Item(e) => &e.time,
            Event::Gold(e) => &e.time,
        }
    }
}

// ---------------------------------------------------------------------------
// ChatParser (domain/parser.py)
// ---------------------------------------------------------------------------

const MIN_NAME_LEN: usize = 3;
const MIN_LETTERS: usize = 3;
const MAX_SEEN: usize = 2000;
const HISTORY_GRACE: i64 = 5;
/// Допуск на «часы чуть впереди» для распознанного времени строки чата.
/// OCR-ошибка вида 13:16:40 → 13:46:40 не должна сдвигать границу свежести
/// в будущее и блокировать последующие строки как «историю».
const FUTURE_GRACE_SECS: i64 = 120;
/// Строка считается «свежей» (калибрует смещение игровых часов) только если
/// её время отличается от локальных часов не больше чем на этот допуск.
/// Иначе (старый чат после `prime`, пауза, сдвинутые часы игры) смещение не
/// фиксируем, чтобы не отбрасывать потом реальные свежие строки.
const FRESH_OFFSET_BAND_SECS: i64 = 60;

struct ReSet {
    item: Regex,
    gold: Regex,
    item_no_time: Regex,
    gold_no_time: Regex,
    qty: Regex,
    strip: Regex,
    letters: Regex,
    latin: Regex,
}

fn res() -> &'static ReSet {
    static RE: OnceLock<ReSet> = OnceLock::new();
    RE.get_or_init(|| ReSet {
        item: Regex::new(r"(?i)(\d{1,2}:\d{2}:\d{2})\s*Получен\s*предмет[:\s]?\s*(.+)").unwrap(),
        gold: Regex::new(r"(?i)(\d{1,2}:\d{2}:\d{2})\s*Поднято\s+([\d\s]{1,12}?)\s*з[а-яё]{4}[ао]").unwrap(),
        item_no_time: Regex::new(r"(?i)Получен\s*предмет[:\s]?\s*(.+)").unwrap(),
        gold_no_time: Regex::new(r"(?i)Поднято\s+([\d\s]{1,12}?)\s*з[а-яё]{4}[ао]").unwrap(),
        qty: Regex::new(r"(?i)[\(\[]?\s*([0-9ЗзОоЧчХхXxбБ]{1,3})\s*(?:шт|[шw][тtr])\.?\s*[\)\]]?|[хxХX]\s*([0-9]{1,3})").unwrap(),
        strip: Regex::new(r#"[*"`«»|\\/_\[\]{}()<>°#@!&^~?$]"#).unwrap(),
        letters: Regex::new(r"[^\W\d_]").unwrap(),
        latin: Regex::new(r"[A-Za-z]").unwrap(),
    })
}

fn translit(ch: char) -> Option<char> {
    Some(match ch {
        'a' => 'а', 'e' => 'е', 'o' => 'о', 'p' => 'р', 'c' => 'с', 'x' => 'х', 'y' => 'у',
        'k' => 'к', 'm' => 'м', 't' => 'т', 'b' => 'в', 'h' => 'н', 'n' => 'п',
        'A' => 'А', 'E' => 'Е', 'O' => 'О', 'P' => 'Р', 'C' => 'С', 'X' => 'Х', 'Y' => 'У',
        'K' => 'К', 'M' => 'М', 'T' => 'Т', 'B' => 'В', 'H' => 'Н',
        _ => return None,
    })
}

fn transliterate(name: &str) -> String {
    name.chars().map(|c| translit(c).unwrap_or(c)).collect()
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn count_letters(s: &str) -> usize {
    res().letters.find_iter(s).count()
}

pub struct ChatParser {
    seen_set: HashSet<String>,
    seen_order: VecDeque<String>,
    last_time: String,
    newest: String,
    /// Смещение игровых часов относительно локальных в момент принятия `newest`
    /// (`newest - локальные часы`, сек); нужно, чтобы отличать OCR-скачок времени
    /// от постоянно сдвинутых часов игры даже после длинной паузы.
    newest_offset: Option<i64>,
    accepted_at: HashMap<String, i64>,
    pub dropped: usize,
    pub duplicates: usize,
    take_note: String,
    prime_mode: bool,
    /// Фиксированное «текущее время» для тестов (часы, минуты, секунды).
    pub clock_override: Option<(u32, u32, u32)>,
}

impl Default for ChatParser {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatParser {
    pub fn new() -> Self {
        Self {
            seen_set: HashSet::new(),
            seen_order: VecDeque::new(),
            last_time: String::new(),
            newest: String::new(),
            newest_offset: None,
            accepted_at: HashMap::new(),
            dropped: 0,
            duplicates: 0,
            take_note: String::new(),
            prime_mode: false,
            clock_override: None,
        }
    }

    pub fn reset(&mut self) {
        self.seen_set.clear();
        self.seen_order.clear();
        self.last_time.clear();
        self.newest.clear();
        self.newest_offset = None;
        self.accepted_at.clear();
        self.dropped = 0;
        self.duplicates = 0;
        self.take_note.clear();
        self.prime_mode = false;
    }

    pub fn prime(&mut self, lines: &[String], book: &mut PriceBook) -> usize {
        let mut frame: HashMap<String, i64> = HashMap::new();
        let mut count = 0usize;
        self.prime_mode = true;
        if super::trace_enabled() {
            super::trace_write("-- синхронизация чата: строки идут в зачёт не будут");
        }
        for line in lines {
            if self.parse_line_inner(line, &mut frame, "", book, 0, false).is_some() {
                count += 1;
            }
        }
        self.prime_mode = false;
        super::log_info("domain.parser", &format!("Пропущено строк текущего чата: {}", count));
        if super::trace_enabled() {
            super::trace_write(&format!("-- синхронизация: помечено строк {}", count));
        }
        count
    }

    pub fn parse_frame(
        &mut self,
        lines: &[String],
        location: &str,
        book: &mut PriceBook,
    ) -> Vec<Event> {
        let pairs: Vec<(String, i64, bool)> = lines.iter().map(|l| (l.clone(), 0, false)).collect();
        self.parse_frame_slots(&pairs, location, book)
    }

    /// Разбор кадра с распознанными слотами: `(строка, слоты 0..3, неуверенно)`.
    /// `slots = 0` и `uncertain = false` — прежнее поведение без слотов.
    pub fn parse_frame_slots(
        &mut self,
        lines: &[(String, i64, bool)],
        location: &str,
        book: &mut PriceBook,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut frame: HashMap<String, i64> = HashMap::new();
        for (line, slots, uncertain) in lines {
            if let Some(event) = self.parse_line_inner(line, &mut frame, location, book, *slots, *uncertain) {
                events.push(event);
            }
        }
        if super::trace_enabled() {
            super::trace_write(&format!(
                "-- разбор кадра: строк {}, событий {} (всего отброшено {}, повторов {})",
                lines.len(), events.len(), self.dropped, self.duplicates
            ));
        }
        events
    }

    fn match_item(&mut self, line: &str) -> Option<(String, String, bool)> {
        let (time_str, rest) = if let Some(caps) = res().item.captures(line) {
            (caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default(),
             caps.get(2).map(|m| m.as_str().to_string()).unwrap_or_default())
        } else {
            let caps = res().item_no_time.captures(line)?;
            (String::new(), caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default())
        };
        let from_line = !time_str.is_empty() && valid_time(&time_str);
        Some((self.keep_time(time_str), rest, from_line))
    }

    fn match_gold(&mut self, line: &str) -> Option<(String, i64)> {
        let (time_str, raw_amount) = if let Some(caps) = res().gold.captures(line) {
            (caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default(),
             caps.get(2).map(|m| m.as_str().to_string()).unwrap_or_default())
        } else {
            let caps = res().gold_no_time.captures(line)?;
            (String::new(), caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default())
        };
        Some((self.keep_time(time_str), parse_amount(&raw_amount)))
    }

    fn keep_time(&mut self, mut time_str: String) -> String {
        if !time_str.is_empty() && !valid_time(&time_str) {
            time_str.clear();
        }
        if !time_str.is_empty() {
            self.last_time = time_str.clone();
        } else if !self.last_time.is_empty() {
            time_str = self.last_time.clone();
        }
        time_str
    }

    fn seconds(time: &str) -> Option<i64> {
        let parts: Vec<&str> = time.split(':').collect();
        if parts.len() != 3 || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
            return None;
        }
        let h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let s: i64 = parts[2].parse().ok()?;
        if h > 23 || m > 59 || s > 59 {
            return None;
        }
        Some(h * 3600 + m * 60 + s)
    }

    fn too_old(&self, time_str: &str, newest: &str) -> bool {
        let (Some(line), Some(last)) = (Self::seconds(time_str), Self::seconds(newest)) else {
            return true;
        };
        let mut delta = last - line;
        if delta < -12 * 3600 {
            delta += 24 * 3600;
        }
        delta > HISTORY_GRACE
    }

    fn now_seconds(&self) -> i64 {
        let (h, m, s) = match self.clock_override {
            Some((h, m, s)) => (h, m, s),
            None => {
                let now = Local::now();
                (now.hour(), now.minute(), now.second())
            }
        };
        h as i64 * 3600 + m as i64 * 60 + s as i64
    }

    /// На сколько секунд распознанное время впереди реальных часов
    /// (с учётом перехода через полночь); отрицательное — позади.
    fn seconds_ahead_of_clock(&self, time_str: &str) -> Option<i64> {
        let value = Self::seconds(time_str)?;
        let mut delta = value - self.now_seconds();
        if delta < -12 * 3600 {
            delta += 24 * 3600;
        }
        Some(delta)
    }

    /// Смещение часов, если строка выглядит свежей относительно локальных
    /// часов (|time - now| <= FRESH_OFFSET_BAND_SECS); иначе None.
    fn fresh_offset(&self, time_str: &str) -> Option<i64> {
        let ahead = self.seconds_ahead_of_clock(time_str)?;
        if ahead.abs() <= FRESH_OFFSET_BAND_SECS {
            Some(ahead)
        } else {
            None
        }
    }

    fn near_now(&self, time_str: &str) -> bool {
        let Some(value) = Self::seconds(time_str) else { return false };
        let current = self.now_seconds();
        let delta = (current - value).abs();
        let delta = delta.min(24 * 3600 - delta);
        delta <= 2 * 3600
    }

    fn future_noise(&self, time_str: &str, newest: &str) -> bool {
        if newest.is_empty() || time_str.is_empty() {
            return false;
        }
        // Сравниваем смещение кандидата с ожидаемым смещением игровых часов,
        // зафиксированным при принятии `newest`. Так OCR-скачок вперёд
        // (13:16:40 → 13:46:40) отличается от постоянно сдвинутых часов игры
        // даже после длинной паузы и до/после полуночи.
        if let (Some(cand), Some(base)) =
            (self.seconds_ahead_of_clock(time_str), self.newest_offset)
        {
            // Кандидат и впереди реальных часов, и отклонился вперёд от
            // ожидаемого смещения игровых часов — это OCR-ошибка времени.
            if cand > FUTURE_GRACE_SECS && cand - base > FUTURE_GRACE_SECS {
                return true;
            }
        }
        let new_s = Self::seconds(time_str).unwrap_or(0);
        let old_s = Self::seconds(newest).unwrap_or(0);
        if new_s <= old_s {
            return false;
        }
        self.near_now(newest) && !self.near_now(time_str)
    }

    fn clock_rescue(&self, time_str: &str, newest: &str) -> bool {
        self.near_now(time_str) && !self.near_now(newest)
    }

    fn take(&mut self, time_str: &str, key: &str, frame: &mut HashMap<String, i64>) -> bool {
        if time_str.is_empty() {
            if !self.register(key) {
                self.duplicates += 1;
                self.take_note = "повтор по тексту строки".to_string();
                return false;
            }
            self.take_note = "время не прочитано, сверено по тексту".to_string();
            return true;
        }
        let newest = self.newest.clone();
        if self.future_noise(time_str, &newest) {
            self.take_note = format!("неправдоподобное время: {}", time_str);
            return false;
        }
        if !newest.is_empty() && time_str < newest.as_str() && !self.is_wrap(time_str) {
            if self.too_old(time_str, &newest) {
                if !self.clock_rescue(time_str, &newest) {
                    self.take_note = format!("история: {} < свежайшей {}", time_str, newest);
                    return false;
                }
                self.newest.clear();
                self.newest_offset = None;
                self.accepted_at.clear();
            }
        }
        if self.newest.is_empty() || time_str > self.newest.as_str() || self.is_wrap(time_str) {
            self.newest = time_str.to_string();
            self.newest_offset = self.fresh_offset(time_str);
            self.accepted_at.clear();
        }
        let row = frame.get(time_str).copied().unwrap_or(0) + 1;
        frame.insert(time_str.to_string(), row);
        let already = self.accepted_at.get(time_str).copied().unwrap_or(0);
        if row <= already {
            self.duplicates += 1;
            self.take_note = format!(
                "повтор: строка {} секунды {} уже учтена (принято {})",
                row, time_str, already
            );
            return false;
        }
        self.accepted_at.insert(time_str.to_string(), already + 1);
        if !self.register(&format!("{}|{}", time_str, already + 1)) {
            self.take_note = format!("повтор ключа {}|{}", time_str, already + 1);
            return false;
        }
        self.take_note = format!("строка {} секунды {}", row, time_str);
        true
    }

    fn is_wrap(&self, time_str: &str) -> bool {
        let new_hour = time_str.split(':').next().and_then(|s| s.parse::<i64>().ok());
        let old_hour = self.newest.split(':').next().and_then(|s| s.parse::<i64>().ok());
        match (new_hour, old_hour) {
            (Some(new_h), Some(old_h)) => old_h >= 22 && new_h <= 2,
            _ => false,
        }
    }

    fn parse_line_inner(
        &mut self,
        line: &str,
        frame: &mut HashMap<String, i64>,
        location: &str,
        book: &mut PriceBook,
        slots: i64,
        uncertain: bool,
    ) -> Option<Event> {
        if let Some((time_str, rest, from_line)) = self.match_item(line) {
            let (name, qty) = split_name(&rest);
            if name.is_empty() {
                self.dropped += 1;
                self.trace_reject(line, "не осталось названия предмета");
                return None;
            }
            if is_garbage(&name) {
                self.dropped += 1;
                self.trace_reject(line, &format!("имя слишком короткое: {:?}", name));
                return None;
            }
            if let Some(reason) = self.reject_reason(&name, from_line, book, slots, uncertain) {
                self.dropped += 1;
                self.trace_reject(line, &reason);
                return None;
            }
            let slots = if uncertain { 0 } else { slots.clamp(0, crate::engine::store::MAX_SLOTS) };
            let key = format!("{}|item|{}|{}|{}|{}", time_str, name.to_lowercase(), qty, slots, uncertain);
            if !self.take(&time_str, &key, frame) {
                let note = self.take_note.clone();
                self.trace_reject(line, &note);
                return None;
            }
            let event = self.make_item(&time_str, &name, qty, location, book, slots, uncertain);
            let what = format!(
                "item {:?} x{} время={}, {}",
                event.name, qty,
                if time_str.is_empty() { "нет" } else { time_str.as_str() },
                self.take_note
            );
            self.trace_accept(line, &what);
            return Some(Event::Item(event));
        }
        if let Some((time_str, amount)) = self.match_gold(line) {
            if amount <= 0 {
                self.trace_reject(line, "не разобралась сумма золота");
                return None;
            }
            let key = format!("{}|gold|{}", time_str, amount);
            if !self.take(&time_str, &key, frame) {
                let note = self.take_note.clone();
                self.trace_reject(line, &note);
                return None;
            }
            let event = GoldEvent { amount, time: time_str.clone(), location: location.to_string() };
            let what = format!(
                "gold {} время={}, {}",
                amount,
                if time_str.is_empty() { "нет" } else { time_str.as_str() },
                self.take_note
            );
            self.trace_accept(line, &what);
            return Some(Event::Gold(event));
        }
        self.trace_reject(line, "не разобрано: нет ни «Получен предмет», ни «Поднято … золота»");
        None
    }

    fn trace_reject(&self, line: &str, why: &str) {
        if super::trace_enabled() {
            let tag = if self.prime_mode { "СИНХР-ОТКАЗ" } else { "ПРОПУСК" };
            super::trace_write(&format!(
                "  [{}] {:?} -> {}: {}",
                super::trace_frame_num(), line, tag, why
            ));
        }
    }

    fn trace_accept(&self, line: &str, what: &str) {
        if super::trace_enabled() {
            let tag = if self.prime_mode { "СИНХР-ПРИНЯТО" } else { "ПРИНЯТО" };
            super::trace_write(&format!(
                "  [{}] {:?} -> {}: {}",
                super::trace_frame_num(), line, tag, what
            ));
        }
    }

    fn make_item(
        &mut self,
        time_str: &str,
        name: &str,
        qty: i64,
        location: &str,
        book: &mut PriceBook,
        slots: i64,
        uncertain: bool,
    ) -> ItemEvent {
        // Неуверенная иконка слота: не гадаем цену, предмет уходит в «Неизвестные»
        // (слоты выбираются вручную при привязке).
        let m = if uncertain {
            Match::new(name, None, 0.0, "slot_uncertain")
        } else {
            self.resolve_slots(name, slots, book)
        };
        if m.found() {
            let price = m.price.unwrap_or(0);
            ItemEvent {
                name: m.canonical.clone(),
                raw_name: name.to_string(),
                quantity: qty,
                unit_price: Some(price),
                total: price * qty,
                time: time_str.to_string(),
                location: location.to_string(),
                ratio: m.ratio,
            }
        } else {
            // Неизвестный слотовый предмет — отдельное имя «Имя (N слота)».
            let display = if uncertain { name.to_string() } else { slot_key(name, slots) };
            ItemEvent {
                name: display,
                raw_name: name.to_string(),
                quantity: qty,
                unit_price: None,
                total: 0,
                time: time_str.to_string(),
                location: location.to_string(),
                ratio: m.ratio,
            }
        }
    }

    fn resolve_slots(&mut self, name: &str, slots: i64, book: &mut PriceBook) -> Match {
        let m = book.resolve_slots(name, slots);
        if m.found() || !res().latin.is_match(name) {
            return m;
        }
        let t = transliterate(name);
        if t != name {
            let alt = book.resolve_slots(&t, slots);
            if alt.found() {
                return alt;
            }
        }
        m
    }

    fn reject_reason(
        &mut self,
        name: &str,
        from_line: bool,
        book: &mut PriceBook,
        slots: i64,
        uncertain: bool,
    ) -> Option<String> {
        // Неуверенная иконка — не отбрасываем: предмет попадёт в «Неизвестные».
        if uncertain || self.resolve_slots(name, slots, book).found() {
            return None;
        }
        if res().latin.is_match(name) {
            return Some(format!("латиница, предмет не найден: {:?}", name));
        }
        if !from_line {
            return Some(format!("не прочитано время, а предмет не известен: {:?}", name));
        }
        None
    }

    fn register(&mut self, key: &str) -> bool {
        if self.seen_set.contains(key) {
            return false;
        }
        self.seen_set.insert(key.to_string());
        self.seen_order.push_back(key.to_string());
        if self.seen_set.len() > MAX_SEEN {
            for _ in 0..(MAX_SEEN / 2) {
                if let Some(old) = self.seen_order.pop_front() {
                    self.seen_set.remove(&old);
                }
            }
        }
        true
    }
}

fn valid_time(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    if !(parts.len() == 2 || parts.len() == 3) {
        return false;
    }
    if !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        return false;
    }
    let h: i64 = parts[0].parse().unwrap_or(99);
    let m: i64 = parts[1].parse().unwrap_or(99);
    if h > 23 || m > 59 {
        return false;
    }
    parts.len() == 2 || parts[2].parse::<i64>().map(|s| s <= 59).unwrap_or(false)
}

fn split_name(text: &str) -> (String, i64) {
    let mut quantity: i64 = 1;
    let matches: Vec<_> = res()
        .qty
        .captures_iter(text)
        .filter(|caps| {
            let m = caps.get(0).unwrap();
            if m.start() == 0 {
                return true;
            }
            let prev = text[..m.start()].chars().next_back();
            !prev.map(|c| c.is_alphanumeric()).unwrap_or(false)
        })
        .collect();
    if !matches.is_empty() {
        let last = matches.last().unwrap();
        let raw = last
            .get(1)
            .or_else(|| last.get(2))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        quantity = parse_quantity(&raw);
        let mut out = text.to_string();
        for caps in matches.iter().rev() {
            let m = caps.get(0).unwrap();
            out.replace_range(m.start()..m.end(), " ");
        }
        let name = res().strip.replace_all(&out, " ");
        let name = re_spaces().replace_all(&name, " ");
        let name = name.trim_matches(|c: char| matches!(c, ' ' | '.' | ',' | ';' | ':' | '!' | '-'));
        return (name.to_string(), quantity.max(1));
    }
    let name = res().strip.replace_all(text, " ");
    let name = re_spaces().replace_all(&name, " ");
    let name = name.trim_matches(|c: char| matches!(c, ' ' | '.' | ',' | ';' | ':' | '!' | '-'));
    (name.to_string(), quantity.max(1))
}

fn parse_quantity(raw: &str) -> i64 {
    let raw = raw.trim();
    if raw.is_empty() {
        return 1;
    }
    let mut s: String = raw
        .chars()
        .map(|c| match c {
            'Х' | 'х' | 'X' | 'x' => '1',
            'З' | 'з' => '3',
            'О' | 'о' => '0',
            'Ч' | 'ч' => '4',
            'б' | 'Б' => '6',
            other => other,
        })
        .collect();
    s.retain(|c| c.is_ascii_digit());
    if s.is_empty() {
        return 1;
    }
    s.parse::<i64>().map(|v| v.max(1)).unwrap_or(1)
}

fn parse_amount(raw: &str) -> i64 {
    let s: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if s.is_empty() {
        0
    } else {
        s.parse::<i64>().unwrap_or(0)
    }
}

fn is_garbage(name: &str) -> bool {
    if char_len(name) < MIN_NAME_LEN {
        return true;
    }
    count_letters(name) < MIN_LETTERS
}

// ---------------------------------------------------------------------------
// LocationBook (data/locations.py)
// ---------------------------------------------------------------------------

const LOC_MIN_LEN: usize = 3;
const LOC_MAX_LEN: usize = 32;
const LOC_MIN_LETTERS: usize = 3;
const LOC_FUZZY_THRESHOLD: f64 = 0.72;
const LOC_REF_FUZZY_THRESHOLD: f64 = 0.80;
const LOC_REF_BASE_THRESHOLD: f64 = 0.92;
const LOC_REF_FUZZY_MIN_LEN: usize = 5;

/// Эталонная локация из `locations.db` (Royal Quest Wiki).
#[derive(Clone, Debug)]
struct RefLocation {
    name: String,
    loose: String,
    base: String,
    floor: Option<i64>,
}

/// Ключ для сравнения с эталоном: нижний регистр, ё→е, латинские двойники →
/// кириллица, пунктуация → пробел, пробелы схлопнуты.
pub(crate) fn loose_location_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        let lc = ch.to_lowercase().next().unwrap_or(ch);
        let mapped = match lc {
            'ё' => 'е',
            'a' => 'а',
            'b' => 'в',
            'c' => 'с',
            'e' => 'е',
            'h' => 'н',
            'k' => 'к',
            'm' => 'м',
            'o' => 'о',
            'p' => 'р',
            't' => 'т',
            'x' => 'х',
            'y' => 'у',
            '—' | '–' => '-',
            '.' | ',' | ':' | ';' | '!' | '?' | '"' | '\'' | '(' | ')' | '[' | ']' | '«' | '»' => ' ',
            other => other,
        };
        out.push(mapped);
    }
    re_spaces().replace_all(out.trim(), " ").to_string()
}

fn floor_re_full() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(\d+)\s*[-–]?\s*й\s*этаж").unwrap())
}

fn floor_re_short() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(?:^|[\s.,-])(\d+)\s*[-–]?\s*й(?:\s|$)").unwrap())
}

/// Делит нормализованное название на базу и номер этажа:
/// «заброшенные шахты -3-й этаж» → («заброшенные шахты», Some(3)),
/// «заброшенные шахты -3-й 9» → то же (OCR без слова «этаж»).
fn split_floor(loose: &str) -> (String, Option<i64>) {
    for re in [floor_re_full(), floor_re_short()] {
        if let Some(m) = re.captures(loose) {
            let whole = m.get(0).unwrap();
            let Some(n) = m.get(1).and_then(|g| g.as_str().parse::<i64>().ok()) else { continue };
            let base = loose[..whole.start()]
                .trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | '-' | '—' | '_'))
                .to_string();
            if !base.is_empty() {
                return (base, Some(n));
            }
        }
    }
    (loose.to_string(), None)
}

pub struct LocationBook {
    pub known: Vec<String>,
    index: HashMap<String, String>,
    reference: Vec<RefLocation>,
    ref_index: HashMap<String, String>,
    pub rejected: usize,
}

impl LocationBook {
    pub fn new(known: impl IntoIterator<Item = String>) -> Self {
        let mut book = Self {
            known: Vec::new(),
            index: HashMap::new(),
            reference: Vec::new(),
            ref_index: HashMap::new(),
            rejected: 0,
        };
        for name in known {
            if !book.index.contains_key(&Self::key(&name)) {
                book.known.push(name.clone());
                book.index.insert(Self::key(&name), name);
            }
        }
        book
    }

    /// Заменяет список известных локаций (например, при переключении профиля).
    pub fn set_known(&mut self, known: impl IntoIterator<Item = String>) {
        self.known.clear();
        self.index.clear();
        for name in known {
            if !self.index.contains_key(&Self::key(&name)) {
                self.known.push(name.clone());
                self.index.insert(Self::key(&name), name);
            }
        }
    }

    /// Загружает эталонный справочник локаций из `locations.db` (read-only).
    /// При отсутствии/ошибке работа продолжается по известным локациям.
    pub fn load_reference(&mut self, path: &std::path::Path) {
        match Self::read_reference(path) {
            Ok(names) => {
                self.set_reference(&names);
                super::log_info(
                    "data.locations",
                    &format!("Локаций в справочнике: {}", self.reference.len()),
                );
            }
            Err(err) => {
                self.reference.clear();
                self.ref_index.clear();
                super::log_warn(
                    "data.locations",
                    &format!("Не удалось прочитать справочник локаций {}: {}", path.display(), err),
                );
            }
        }
    }

    /// Эталон из готового списка имён (unit-тесты и загрузчик).
    pub fn set_reference(&mut self, names: &[String]) {
        self.reference.clear();
        self.ref_index.clear();
        for raw in names {
            let name = raw.trim().to_string();
            if name.is_empty() {
                continue;
            }
            let loose = loose_location_key(&name);
            if loose.is_empty() {
                continue;
            }
            let (base, floor) = split_floor(&loose);
            self.ref_index.entry(loose.clone()).or_insert_with(|| name.clone());
            self.reference.push(RefLocation { name, loose, base, floor });
        }
    }

    pub fn reference_len(&self) -> usize {
        self.reference.len()
    }

    /// Загружен ли эталонный справочник локаций.
    pub fn has_reference(&self) -> bool {
        !self.reference.is_empty()
    }

    /// Каноническое имя локации из справочника (используется OCR и тестами).
    /// Без справочника возвращает исходную строку (fallback).
    pub fn canonical(&self, name: &str) -> Option<String> {
        let text = name.trim();
        if text.is_empty() {
            return None;
        }
        if self.reference.is_empty() {
            return Some(text.to_string());
        }
        let loose = loose_location_key(text);
        if let Some(exact) = self.ref_index.get(&loose) {
            return Some(exact.clone());
        }
        if let Some(found) = self.match_reference_structured(&loose) {
            return Some(found);
        }
        self.match_reference_prefix(&loose)
    }

    /// Уникальные канонические названия из справочника (в порядке БД) для пикера.
    pub fn reference_names(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for r in &self.reference {
            if seen.insert(r.loose.clone()) {
                out.push(
                    self.ref_index
                        .get(&r.loose)
                        .cloned()
                        .unwrap_or_else(|| r.name.clone()),
                );
            }
        }
        out
    }

    /// Похожие локации из справочника для сырого OCR-текста (топ `limit`).
    pub fn suggestions(&self, raw: &str, limit: usize) -> Vec<String> {
        if raw.trim().is_empty() || self.reference.is_empty() || limit == 0 {
            return Vec::new();
        }
        let loose = loose_location_key(raw);
        if loose.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(f64, String)> = Vec::new();
        let mut seen = HashSet::new();
        for name in self.reference_names() {
            let key = loose_location_key(&name);
            if !seen.insert(key.clone()) || key == loose {
                continue;
            }
            let mut m = SequenceMatcher::new(&loose, &key);
            let mut ratio = m.ratio();
            if key.starts_with(&loose) || loose.starts_with(&key) {
                ratio = ratio.max(0.82);
            }
            if ratio > 0.0 {
                scored.push((ratio, name));
            }
        }
        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        scored
            .into_iter()
            .filter(|(score, _)| *score >= 0.35)
            .take(limit)
            .map(|(_, name)| name)
            .collect()
    }

    /// Неоднозначное начало: `loose + " "` — префикс двух и более разных
    /// эталонов (например, «Зал замка» → 10 залов). Такое OCR-название должно
    /// уходить в pending, а не выбираться по первому в БД/fuzzy.
    fn has_ambiguous_prefix(&self, loose: &str) -> bool {
        if loose.is_empty() || self.reference.is_empty() {
            return false;
        }
        let prefix = format!("{loose} ");
        let mut found: Option<&str> = None;
        for r in &self.reference {
            if !r.loose.starts_with(&prefix) {
                continue;
            }
            match found {
                Some(prev) if prev != r.loose.as_str() => return true,
                None => found = Some(r.loose.as_str()),
                _ => {}
            }
        }
        false
    }

    /// Уникальное начало эталонного названия (например, обрезанное OCR
    /// «Центральная Алхимическая» → «Центральная Алхимическая Лаборатория»).
    fn match_reference_prefix(&self, loose: &str) -> Option<String> {
        if self.reference.is_empty() || loose.chars().count() < 8 {
            return None;
        }
        let prefix = format!("{loose} ");
        let mut found: Option<&str> = None;
        for r in &self.reference {
            if !r.loose.starts_with(&prefix) {
                continue;
            }
            match found {
                Some(existing) if existing != r.loose.as_str() => return None,
                None => found = Some(r.loose.as_str()),
                _ => {}
            }
        }
        let key = found?;
        self.ref_index.get(key).cloned()
    }

    fn read_reference(path: &std::path::Path) -> Result<Vec<String>, String> {
        if !path.is_file() {
            return Err("файл не найден".to_string());
        }
        let conn = rusqlite::Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare("SELECT name FROM locations ORDER BY id").map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())?;
        let mut names = Vec::new();
        for row in rows {
            let name = row.map_err(|e| e.to_string())?;
            let name = name.trim().to_string();
            if !name.is_empty() {
                names.push(name);
            }
        }
        Ok(names)
    }

    fn key(name: &str) -> String {
        let lower = name.trim().to_lowercase().replace('ё', "е");
        re_spaces().replace_all(&lower, " ").to_string()
    }

    /// Точное эталонное совпадение и совпадение по этажу/базе.
    fn match_reference_structured(&self, loose: &str) -> Option<String> {
        if self.reference.is_empty() {
            return None;
        }
        if let Some(exact) = self.ref_index.get(loose) {
            return Some(exact.clone());
        }
        let (cand_base, cand_floor) = split_floor(loose);
        if let Some(floor) = cand_floor {
            let mut best_name: Option<String> = None;
            let mut best_ratio = 0.0f64;
            for r in &self.reference {
                if r.floor != Some(floor) {
                    continue;
                }
                if r.base == cand_base {
                    return Some(r.name.clone());
                }
                let mut m = SequenceMatcher::new(&cand_base, &r.base);
                let ratio = m.ratio();
                if ratio > best_ratio {
                    best_ratio = ratio;
                    best_name = Some(r.name.clone());
                }
            }
            if best_ratio >= LOC_REF_BASE_THRESHOLD {
                return best_name;
            }
            // Если номер этажа распознан, не подменяем его совпадением с другим этажом/именем.
            return None;
        }
        None
    }

    /// Нестрогий фаззи по не-этажным названиям эталона: кандидат длиной ≥ 5,
    /// без цифр; эталонные имена с цифрами/этажами не участвуют («Скверна 7» и
    /// «Скверна» не должны становиться «Скверна 1»). Ничья или слишком малый
    /// отрыв от второго кандидата (< 0.03) отклоняются, чтобы не выбирать по
    /// порядку БД.
    fn match_reference_fuzzy(&self, loose: &str) -> Option<String> {
        if self.reference.is_empty()
            || loose.chars().count() < LOC_REF_FUZZY_MIN_LEN
            || loose.chars().any(|c| c.is_ascii_digit())
        {
            return None;
        }
        let mut best_name: Option<String> = None;
        let mut best_ratio = 0.0f64;
        let mut second_ratio = 0.0f64;
        let mut seen: HashSet<&str> = HashSet::new();
        for r in &self.reference {
            if r.floor.is_some() || r.loose.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            if !seen.insert(r.loose.as_str()) {
                continue;
            }
            let mut m = SequenceMatcher::new(loose, &r.loose);
            let ratio = m.ratio();
            if ratio > best_ratio {
                second_ratio = best_ratio;
                best_ratio = ratio;
                best_name = Some(r.name.clone());
            } else if ratio > second_ratio {
                second_ratio = ratio;
            }
        }
        if best_ratio >= LOC_REF_FUZZY_THRESHOLD && best_ratio - second_ratio >= 0.03 {
            best_name
        } else {
            None
        }
    }

    pub fn accept(&mut self, text: &str) -> Option<String> {
        let collapsed = re_spaces().replace_all(text, " ");
        let name = collapsed
            .trim_matches(|c: char| matches!(c, ' ' | '.' | ':' | '-' | '—' | '_'))
            .to_string();
        let key = Self::key(&name);
        let loose = loose_location_key(&name);
        // Со справочником: только эталонные локации, без добавления новых имён
        // и без приоритета старых «known» (там могли остаться OCR-ошибки).
        if !self.reference.is_empty() {
            if !loose.is_empty() {
                if let Some(exact) = self.ref_index.get(&loose) {
                    return Some(exact.clone());
                }
                if let Some(found) = self.match_reference_structured(&loose) {
                    return Some(found);
                }
                if self.has_ambiguous_prefix(&loose) {
                    self.rejected += 1;
                    return None;
                }
                if let Some(found) = self.match_reference_prefix(&loose) {
                    return Some(found);
                }
                if let Some(found) = self.match_reference_fuzzy(&loose) {
                    return Some(found);
                }
            }
            self.rejected += 1;
            return None;
        }
        // Без справочника (файл отсутствует/не прочитан) — прежнее поведение.
        if let Some(exact) = self.index.get(&key) {
            return Some(exact.clone());
        }
        if !loose.is_empty() {
            if let Some(exact_known) = self.known.iter().find(|known| loose_location_key(known) == loose) {
                return Some(exact_known.clone());
            }
        }
        if !Self::plausible(&name) {
            self.rejected += 1;
            return None;
        }
        let mut best_name: Option<String> = None;
        let mut best_ratio = 0.0f64;
        for other in &self.known {
            let other_key = Self::key(other);
            if other_key.is_empty() {
                continue;
            }
            let ratio = SequenceMatcher::new(&key, &other_key).ratio();
            if ratio > best_ratio {
                best_ratio = ratio;
                best_name = Some(other.clone());
            }
        }
        if let Some(best) = best_name {
            if best_ratio >= LOC_FUZZY_THRESHOLD {
                return Some(best);
            }
        }
        self.known.push(name.clone());
        self.index.insert(key, name.clone());
        Some(name)
    }

    fn plausible(name: &str) -> bool {
        let len = char_len(name);
        if !(LOC_MIN_LEN..=LOC_MAX_LEN).contains(&len) {
            return false;
        }
        if name.chars().any(|c| c.is_ascii_alphabetic()) || name.chars().any(|c| c.is_ascii_digit()) {
            return false;
        }
        count_letters(name) >= LOC_MIN_LETTERS
    }
}

// ---------------------------------------------------------------------------
// SessionStats (domain/stats.py)
// ---------------------------------------------------------------------------

pub const UNKNOWN_LOCATION: &str = "Неизвестно";
/// Метка сессии/снимка, пока ник персонажа не распознан.
pub const UNKNOWN_CHARACTER: &str = "Неизвестно";

/// Допустимые «спецсимволы» ника (внутри ника; по краям OCR-шум срезается).
fn is_nick_punct(c: char) -> bool {
    "_- .|!@#$%^&*+=~?/\\[]{}()<>'\":,;".contains(c)
}

/// Шумовые символы, которые OCR добавляет по краям от рамки/фона (`_Гаубиа___`).
fn is_edge_noise(c: char) -> bool {
    matches!(c, '_' | '-' | '.' | ',' | ';' | ':' | '|' | '~' | '\'' | '"' | '`' | '=' | '*')
}

/// Нормализует прочитанный OCR ник персонажа: убирает пробелы и шум по краям
/// (подчёркивания/дефисы/точки от рамки или фона), оставляет буквы, цифры и
/// спецсимволы ника (включая скобки, `%`, `!` и т.п.). `None` — текст не похож
/// на ник, его надо игнорировать.
pub fn clean_character(raw: &str) -> Option<String> {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    // OCR часто добавляет `_`/`-`/точки по краям (рамка ника, блики) — срезаем их.
    let cleaned = compact.trim_matches(is_edge_noise);
    let count = cleaned.chars().count();
    if !(2..=24).contains(&count) {
        return None;
    }
    // Ник не начинается и не заканчивается спецсимволом (иначе это мусор OCR).
    if !cleaned.chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false)
        || !cleaned.chars().last().map(|c| c.is_alphanumeric()).unwrap_or(false)
    {
        return None;
    }
    let mut has_letter = false;
    let mut punct = 0usize;
    for c in cleaned.chars() {
        if c.is_alphabetic() {
            has_letter = true;
        } else if c.is_numeric() || is_nick_punct(c) {
            if !c.is_numeric() {
                punct += 1;
            }
        } else {
            return None;
        }
    }
    if !has_letter {
        return None;
    }
    // Слишком много мусорных символов (обычно рамка/подчёркивания) — не ник.
    if punct > 8 || punct * 2 > count {
        return None;
    }
    let first = cleaned.chars().next()?;
    if cleaned.chars().all(|c| c == first) {
        return None;
    }
    Some(cleaned.to_string())
}

/// Сравнение ников без учёта регистра (OCR может изменить регистр букв).
pub fn same_character(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Приводит ник к каноническому виду для нечёткого сравнения с справочником:
/// нижний регистр, одинаковые по начертанию кириллица/латиница и похожие цифры
/// сводятся к одному символу, спецсимволы отбрасываются (`_Гаубица_` ≈ `гаубица`).
pub fn fold_character(nick: &str) -> String {
    let mut out = String::new();
    for c in nick.trim().chars() {
        let ch = c.to_lowercase().next().unwrap_or(c);
        let folded = match ch {
            'а' => 'a',
            'в' => 'b',
            'е' | 'ё' => 'e',
            'к' => 'k',
            'м' => 'm',
            'н' => 'h',
            'о' => 'o',
            'р' => 'p',
            'с' | 'ц' => 'c',
            'т' => 't',
            'у' => 'y',
            'х' => 'x',
            'і' => 'i',
            '0' => 'o',
            '1' | 'l' | '|' => 'i',
            _ if ch.is_alphanumeric() => ch,
            _ => continue,
        };
        out.push(folded);
    }
    out
}

fn edit_distance_chars(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Нечётко сопоставляет распознанный ник со справочником ников.
/// Возвращает канонический ник из справочника (с его регистром/символами) и
/// похожесть 0.0..=1.0, если ник достаточно близок.
pub fn match_character_dictionary(candidate: &str, dictionary: &[String]) -> Option<(String, f64)> {
    let candidate = clean_character(candidate)?;
    let mut best: Option<(usize, f64, &String)> = None;
    for entry in dictionary {
        let entry_clean = clean_character(entry).unwrap_or_else(|| entry.trim().to_string());
        if entry_clean.is_empty() {
            continue;
        }
        let dist = if same_character(&candidate, &entry_clean) {
            0
        } else {
            let a: Vec<char> = fold_character(&candidate).chars().collect();
            let b: Vec<char> = fold_character(&entry_clean).chars().collect();
            if a.is_empty() || b.is_empty() {
                continue;
            }
            edit_distance_chars(&a, &b)
        };
        let max_len = candidate
            .chars()
            .count()
            .max(entry_clean.chars().count())
            .max(1);
        let similarity = 1.0 - dist as f64 / max_len as f64;
        if best.map(|(d, _, _)| dist < d).unwrap_or(true) {
            best = Some((dist, similarity, entry));
        }
    }
    let (dist, similarity, entry) = best?;
    let max_len = candidate
        .chars()
        .count()
        .max(clean_character(entry).unwrap_or_else(|| entry.trim().to_string()).chars().count())
        .max(1);
    let allowed = if max_len <= 4 { 1 } else { (max_len / 4).max(1) };
    if dist <= allowed && similarity >= 0.72 {
        Some((entry.trim().to_string(), similarity))
    } else {
        None
    }
}

/// Итоговый ник: если есть справочник и распознанный текст близок к одному из
/// ников — возвращаем канонический ник из справочника, иначе очищенный OCR-текст.
pub fn resolve_character_nick(raw: &str, dictionary: &[String]) -> Option<String> {
    let cleaned = clean_character(raw)?;
    if let Some((entry, _)) = match_character_dictionary(&cleaned, dictionary) {
        return Some(entry);
    }
    Some(cleaned)
}

/// Список ников из JSON (`engine.character_nicknames`): строки, очистка и дедуп.
pub fn character_nicknames_from_value(value: Option<&Value>) -> Vec<String> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let Some(raw) = item.as_str() else { continue };
        let Some(nick) = clean_character(raw) else { continue };
        if !out.iter().any(|existing| same_character(existing, &nick)) {
            out.push(nick);
        }
    }
    out
}

fn fmt_thousands(value: i64) -> String {
    let neg = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{}", out)
    } else {
        out
    }
}

#[derive(Debug, Clone, Default)]
struct LocAcc {
    gold: i64,
    items_value: i64,
    seconds: f64,
    exp: i64,
    kills: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LocationStat {
    pub location: String,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub seconds: i64,
    pub per_hour: i64,
    pub is_current: bool,
    pub exp: i64,
    /// Убийства монстров в этой локации (имя → количество).
    pub kills: std::collections::BTreeMap<String, i64>,
}

impl LocationStat {
    pub fn to_dict(&self) -> Value {
        json!({
            "location": self.location,
            "gold": self.gold,
            "items_value": self.items_value,
            "total": self.total,
            "seconds": self.seconds,
            "per_hour": self.per_hour,
            "is_current": self.is_current,
            "exp": self.exp,
            "kills": self.kills,
        })
    }
}

#[derive(Debug, Clone)]
pub struct StatsSnapshot {
    pub gold_picked: i64,
    pub items_value: i64,
    pub total: i64,
    pub per_hour: i64,
    pub items_count: i64,
    pub unique_items: i64,
    pub elapsed_seconds: i64,
    pub items: std::collections::BTreeMap<String, i64>,
    pub unknown: std::collections::BTreeMap<String, i64>,
    pub location: String,
    /// Ник текущего персонажа (`UNKNOWN_CHARACTER`, пока не распознан).
    pub character: String,
    pub location_stats: Vec<LocationStat>,
    pub categories: std::collections::BTreeMap<String, i64>,
    pub exp: i64,
    pub exp_per_hour: i64,
    pub kills: std::collections::BTreeMap<String, i64>,
}

impl StatsSnapshot {
    pub fn to_dict(&self) -> Value {
        let unknown_count: i64 = self.unknown.values().sum();
        let items: Map<String, Value> = self.items.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        let unknown: Map<String, Value> = self.unknown.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        let categories: Map<String, Value> = self.categories.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        let kills: Map<String, Value> = self.kills.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        json!({
            "gold_picked": self.gold_picked,
            "items_value": self.items_value,
            "total": self.total,
            "per_hour": self.per_hour,
            "items_count": self.items_count,
            "unique_items": self.unique_items,
            "unknown_items": self.unknown.len() as i64,
            "unknown_count": unknown_count,
            "elapsed_seconds": self.elapsed_seconds,
            "items": items,
            "unknown": unknown,
            "categories": categories,
            "location": self.location,
            "character": self.character,
            "location_stats": self.location_stats.iter().map(|s| s.to_dict()).collect::<Vec<_>>(),
            "exp": self.exp,
            "exp_per_hour": self.exp_per_hour,
            "kills": kills,
        })
    }
}

pub struct SessionStats {
    types: Option<TypeBook>,
    pub gold: i64,
    pub items_value: i64,
    items: std::collections::BTreeMap<String, i64>,
    unknown: std::collections::BTreeMap<String, i64>,
    pub exp: i64,
    kills: std::collections::BTreeMap<String, i64>,
    pub event_log: Vec<Value>,
    started_at: Instant,
    pause_started: Option<Instant>,
    paused_total: f64,
    loc_pause_base: f64,
    pub location: String,
    /// Ник текущего персонажа (из OCR-области «Ник персонажа»).
    pub character: String,
    loc_stats: Vec<(String, LocAcc)>,
    loc_started: Instant,
    loc_gold_base: i64,
    loc_items_base: i64,
    last_event_text: String,
    type_warnings: HashSet<String>,
}

impl SessionStats {
    pub fn new(types: Option<TypeBook>) -> Self {
        let now = Instant::now();
        Self {
            types,
            gold: 0,
            items_value: 0,
            items: Default::default(),
            unknown: Default::default(),
            exp: 0,
            kills: Default::default(),
            event_log: Vec::new(),
            started_at: now,
            pause_started: None,
            paused_total: 0.0,
            loc_pause_base: 0.0,
            location: UNKNOWN_LOCATION.to_string(),
            character: UNKNOWN_CHARACTER.to_string(),
            loc_stats: Vec::new(),
            loc_started: now,
            loc_gold_base: 0,
            loc_items_base: 0,
            last_event_text: String::new(),
            type_warnings: HashSet::new(),
        }
    }

    pub fn reset(&mut self) {
        let now = Instant::now();
        let was_paused = self.pause_started.is_some();
        self.gold = 0;
        self.items_value = 0;
        self.items.clear();
        self.unknown.clear();
        self.exp = 0;
        self.kills.clear();
        self.event_log.clear();
        self.started_at = now;
        self.paused_total = 0.0;
        self.pause_started = if was_paused { Some(now) } else { None };
        self.loc_pause_base = 0.0;
        self.location = UNKNOWN_LOCATION.to_string();
        self.character = UNKNOWN_CHARACTER.to_string();
        self.loc_stats.clear();
        self.loc_started = now;
        self.loc_gold_base = 0;
        self.loc_items_base = 0;
        self.last_event_text.clear();
        self.type_warnings.clear();
    }

    pub fn total(&self) -> i64 {
        self.gold + self.items_value
    }

    pub fn paused_seconds(&self) -> f64 {
        let mut total = self.paused_total;
        if let Some(started) = self.pause_started {
            total += started.elapsed().as_secs_f64();
        }
        total
    }

    pub fn pause(&mut self) {
        if self.pause_started.is_none() {
            self.pause_started = Some(Instant::now());
        }
    }

    pub fn resume(&mut self) {
        if let Some(started) = self.pause_started {
            self.paused_total += started.elapsed().as_secs_f64();
            self.pause_started = None;
        }
    }

    pub fn is_paused(&self) -> bool {
        self.pause_started.is_some()
    }

    /// Активное время: на паузе считается от момента начала паузы (точно
    /// заморожено, без дрожания от двух вызовов Instant::now()).
    fn active_seconds(&self) -> f64 {
        match self.pause_started {
            Some(started) => (started.saturating_duration_since(self.started_at).as_secs_f64() - self.paused_total).max(0.0),
            None => (self.started_at.elapsed().as_secs_f64() - self.paused_total).max(0.0),
        }
    }

    pub fn elapsed(&self) -> i64 {
        self.active_seconds() as i64
    }

    /// Только для тестов: сдвинуть старт сессии в прошлое (проверка порогов разделения).
    #[cfg(test)]
    pub fn shift_start_for_test(&mut self, seconds: f64) {
        let delta = std::time::Duration::from_secs_f64(seconds);
        self.started_at = self.started_at.checked_sub(delta).unwrap_or(self.started_at);
        self.loc_started = self.loc_started.checked_sub(delta).unwrap_or(self.loc_started);
    }

    pub fn per_hour(&self) -> i64 {
        let seconds = self.active_seconds();
        if seconds > 1.0 {
            (self.total() as f64 / seconds * 3600.0) as i64
        } else {
            0
        }
    }

    pub fn exp_per_hour(&self) -> i64 {
        let seconds = self.active_seconds();
        if seconds > 1.0 {
            (self.exp as f64 / seconds * 3600.0) as i64
        } else {
            0
        }
    }

    /// Учитывает убийство монстра и полученный за него опыт
    /// (`exp == 0` — убийство без опыта, например на максимальном уровне).
    pub fn apply_kill(&mut self, monster: &str, exp: i64) {
        if monster.is_empty() || exp < 0 {
            return;
        }
        self.exp += exp;
        *self.kills.entry(monster.to_string()).or_insert(0) += 1;
        // Опыт и убийства относятся к локации, активной в момент убийства.
        if self.location != UNKNOWN_LOCATION {
            let loc = self.location.clone();
            let acc = self.loc_entry(&loc);
            acc.exp += exp;
            *acc.kills.entry(monster.to_string()).or_insert(0) += 1;
        }
        self.last_event_text = format!("+{} опыта ({})", fmt_thousands(exp), monster);
    }

    pub fn last_event(&self) -> &str {
        &self.last_event_text
    }

    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::Gold(e) => {
                self.gold += e.amount;
                self.last_event_text = format!("+{} голд", fmt_thousands(e.amount));
                super::log_info(
                    "domain.stats",
                    &format!("Добыча: золото +{} ({})", e.amount, self.location),
                );
            }
            Event::Item(e) => {
                if e.resolved() {
                    *self.items.entry(e.name.clone()).or_insert(0) += e.quantity;
                    self.items_value += e.total;
                    self.last_event_text = format!(
                        "{} x{} ({})",
                        e.name, e.quantity, fmt_thousands(e.total)
                    );
                    super::log_info(
                        "domain.stats",
                        &format!("Добыча: {} x{} = {} ({})", e.name, e.quantity, e.total, self.location),
                    );
                } else {
                    *self.unknown.entry(e.name.clone()).or_insert(0) += e.quantity;
                    self.last_event_text = format!("{} x{} (❓)", e.name, e.quantity);
                    super::log_info(
                        "domain.stats",
                        &format!("Добыча: {} x{} без цены ({})", e.name, e.quantity, self.location),
                    );
                }
            }
        }
        self.event_log.push(event.to_dict());
    }

    fn loc_entry(&mut self, name: &str) -> &mut LocAcc {
        if let Some(pos) = self.loc_stats.iter().position(|(n, _)| n == name) {
            return &mut self.loc_stats[pos].1;
        }
        self.loc_stats.push((name.to_string(), LocAcc::default()));
        &mut self.loc_stats.last_mut().unwrap().1
    }

    fn location_seconds(&self) -> f64 {
        let paused = self.paused_seconds() - self.loc_pause_base;
        (self.loc_started.elapsed().as_secs_f64() - paused).max(0.0)
    }

    fn flush_location(&mut self) {
        if self.location == UNKNOWN_LOCATION {
            return;
        }
        let name = self.location.clone();
        self.accumulate(&name);
    }

    fn accumulate(&mut self, name: &str) {
        let gold = self.gold - self.loc_gold_base;
        let items_value = self.items_value - self.loc_items_base;
        let seconds = self.location_seconds();
        let entry = self.loc_entry(name);
        entry.gold += gold;
        entry.items_value += items_value;
        entry.seconds += seconds;
    }

    /// Устанавливает ник персонажа; пустое/«Неизвестно» и повтор игнорируются.
    pub fn set_character(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name == UNKNOWN_CHARACTER || name == self.character {
            return false;
        }
        self.character = name.to_string();
        super::log_info("domain.stats", &format!("Персонаж: {}", name));
        true
    }

    pub fn set_location(&mut self, name: &str) -> bool {
        if name.is_empty() || name == self.location {
            return false;
        }
        self.flush_location();
        self.location = name.to_string();
        self.loc_started = Instant::now();
        self.loc_pause_base = self.paused_seconds();
        self.loc_gold_base = self.gold;
        self.loc_items_base = self.items_value;
        super::log_info("domain.stats", &format!("Локация: {}", name));
        true
    }

    /// Установка локации по валидному OCR, когда текущая локация
    /// ещё «Неизвестно»: ставит имя, не сбрасывая уже накопленные за сессию
    /// золото/предметы/время — они относятся к подтверждённой локации.
    pub fn confirm_location(&mut self, name: &str) -> bool {
        if name.is_empty() || name == UNKNOWN_LOCATION || name == self.location {
            return false;
        }
        if self.location == UNKNOWN_LOCATION {
            self.location = name.to_string();
            super::log_info("domain.stats", &format!("Локация подтверждена: {}", name));
            return true;
        }
        self.set_location(name)
    }

    pub fn location_summary(&self) -> Vec<LocationStat> {
        let mut totals: Vec<(String, LocAcc)> = self.loc_stats.clone();
        if self.location != UNKNOWN_LOCATION {
            let gold = self.gold - self.loc_gold_base;
            let items_value = self.items_value - self.loc_items_base;
            let seconds = self.location_seconds();
            if let Some((_, acc)) = totals.iter_mut().find(|(n, _)| *n == self.location) {
                acc.gold += gold;
                acc.items_value += items_value;
                acc.seconds += seconds;
            } else {
                totals.push((
                    self.location.clone(),
                    LocAcc { gold, items_value, seconds, exp: 0, kills: Default::default() },
                ));
            }
        }
        let mut result: Vec<LocationStat> = totals
            .into_iter()
            .map(|(name, data)| {
                let total = data.gold + data.items_value;
                let seconds = data.seconds as i64;
                LocationStat {
                    is_current: name == self.location,
                    location: name,
                    gold: data.gold,
                    items_value: data.items_value,
                    total,
                    seconds,
                    per_hour: if seconds > 0 {
                        (total as f64 / seconds as f64 * 3600.0) as i64
                    } else {
                        0
                    },
                    exp: data.exp,
                    kills: data.kills,
                }
            })
            .collect();
        result.sort_by(|a, b| b.per_hour.cmp(&a.per_hour));
        result
    }

    pub fn reprice(&mut self, book: &mut PriceBook) -> i64 {
        let mut total = 0i64;
        for entry in self.event_log.iter_mut() {
            if entry.get("type").and_then(Value::as_str) != Some("item") {
                continue;
            }
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let quantity = entry.get("quantity").and_then(Value::as_i64).unwrap_or(0);
            let price = book
                .price_of(&name)
                .unwrap_or_else(|| entry.get("price").and_then(Value::as_i64).unwrap_or(0));
            let obj = entry.as_object_mut().unwrap();
            obj.insert("price".to_string(), json!(price));
            obj.insert("total".to_string(), json!(price * quantity));
            total += price * quantity;
        }
        self.items_value = total;
        total
    }

    pub fn bind_price(&mut self, raw_name: &str, canonical: &str, price: i64) -> i64 {
        // Без явного выбора слотов: суффикс цели (например, «Цель (1 слот)»)
        // важнее суффикса неизвестного, иначе сохраняется суффикс неизвестного.
        let (_, raw_slots) = parse_slot_key(raw_name);
        let (can_base, can_slots) = parse_slot_key(canonical);
        let slots = if can_slots > 0 { can_slots } else { raw_slots };
        let display = slot_key(&can_base, slots);
        self.bind_unknown_to(raw_name, &display, price)
    }

    /// Привязка с явным числом слотов (ручной выбор пользователя, включая 0 —
    /// «без слотов»): суффикс неизвестного игнорируется.
    pub fn bind_price_explicit(&mut self, raw_name: &str, canonical_base: &str, slots: i64, price: i64) -> i64 {
        let display = slot_key(canonical_base, slots.clamp(0, crate::engine::store::MAX_SLOTS));
        self.bind_unknown_to(raw_name, &display, price)
    }

    fn bind_unknown_to(&mut self, raw_name: &str, canonical: &str, price: i64) -> i64 {
        let qty = self.unknown.remove(raw_name).unwrap_or(0);
        if qty > 0 {
            *self.items.entry(canonical.to_string()).or_insert(0) += qty;
            self.items_value += price * qty;
            self.last_event_text = format!(
                "{} x{} ({})",
                canonical, qty, fmt_thousands(price * qty)
            );
            self.relabel_event_log(raw_name, canonical, price);
        }
        qty
    }

    fn relabel_event_log(&mut self, raw_name: &str, canonical: &str, price: i64) {
        let slots = parse_slot_key(canonical).1;
        for entry in self.event_log.iter_mut() {
            let is_unknown = entry.get("type").and_then(Value::as_str) == Some("item_unknown");
            let name_matches = entry.get("name").and_then(Value::as_str) == Some(raw_name);
            if is_unknown && name_matches {
                let qty = entry.get("quantity").and_then(Value::as_i64).unwrap_or(0);
                let obj = entry.as_object_mut().unwrap();
                obj.insert("type".to_string(), json!("item"));
                obj.insert("name".to_string(), json!(canonical));
                obj.insert("price".to_string(), json!(price));
                obj.insert("total".to_string(), json!(qty * price));
                if slots > 0 {
                    obj.insert("slots".to_string(), json!(slots));
                }
            }
        }
    }

    pub fn remove_unknown(&mut self, name: &str) -> i64 {
        self.unknown.remove(name).unwrap_or(0)
    }

    pub fn clear_unknown(&mut self) -> i64 {
        let count: i64 = self.unknown.values().sum();
        self.unknown.clear();
        count
    }

    /// Полная очистка неизвестных текущей сессии: вместе с событиями
    /// `item_unknown` в журнале (после сохранения упоминания не возвращаются,
    /// а сессия только из неизвестных становится пустой).
    pub fn clear_unknown_with_log(&mut self) -> i64 {
        let count = self.clear_unknown();
        self.event_log
            .retain(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown"));
        count
    }

    pub fn snapshot(&mut self) -> StatsSnapshot {
        let unknown_total: i64 = self.unknown.values().sum();
        let items_count = self.items.values().sum::<i64>() + unknown_total;
        let unique_items = (self.items.len() + self.unknown.len()) as i64;
        let location_stats = self.location_summary();
        let categories = self.category_totals();
        StatsSnapshot {
            gold_picked: self.gold,
            items_value: self.items_value,
            total: self.total(),
            per_hour: self.per_hour(),
            items_count,
            unique_items,
            elapsed_seconds: self.elapsed(),
            items: self.items.clone(),
            unknown: self.unknown.clone(),
            location: self.location.clone(),
            character: self.character.clone(),
            location_stats,
            categories,
            exp: self.exp,
            exp_per_hour: self.exp_per_hour(),
            kills: self.kills.clone(),
        }
    }

    /// Суммарная стоимость известных предметов текущей сессии по журналу:
    /// имя → сумма `total` записей типа `item`. Неизвестные (`item_unknown`)
    /// без цены и в карту не попадают. Используется в протокольном `stats`
    /// для окна «Текущая сессия» (формат сохраняемого снимка не меняется).
    pub fn item_values(&self) -> std::collections::BTreeMap<String, i64> {
        let mut values = std::collections::BTreeMap::new();
        for entry in &self.event_log {
            if entry.get("type").and_then(Value::as_str) != Some("item") {
                continue;
            }
            let Some(name) = entry.get("name").and_then(Value::as_str) else { continue };
            if name.is_empty() {
                continue;
            }
            let total = entry.get("total").and_then(Value::as_i64).unwrap_or(0);
            *values.entry(name.to_string()).or_insert(0) += total;
        }
        values
    }

    fn category_totals(&mut self) -> std::collections::BTreeMap<String, i64> {
        let mut totals: std::collections::BTreeMap<String, i64> = Default::default();
        if self.types.is_none() {
            totals.insert("Трофей".to_string(), self.items_value);
            return totals;
        }
        for entry in &self.event_log {
            let kind = entry.get("type").and_then(Value::as_str).unwrap_or("");
            if kind != "item" && kind != "item_unknown" {
                continue;
            }
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
            let category = if name.is_empty() {
                None
            } else {
                // Категория ищется по базовому имени (без суффикса слотов).
                let base = parse_slot_key(name).0;
                self.types.as_ref().and_then(|t| t.lookup(&base))
            };
            let category = match category {
                Some(c) => c,
                None => {
                    if !name.is_empty() && !self.type_warnings.contains(name) {
                        self.type_warnings.insert(name.to_string());
                        super::log_warn(
                            "domain.stats",
                            &format!("Тип предмета не найден: {} → трофеи", name),
                        );
                    }
                    "Трофей".to_string()
                }
            };
            let total = entry.get("total").and_then(Value::as_i64).unwrap_or(0);
            *totals.entry(category).or_insert(0) += total;
        }
        totals
    }

    /// Категория предмета по справочнику типов (без суффикса слотов);
    /// `None`, если справочника нет или предмет в нём не найден.
    pub fn item_category(&self, raw_name: &str) -> Option<String> {
        let base = parse_slot_key(raw_name).0;
        self.types.as_ref().and_then(|t| t.lookup(&base))
    }
}

fn merge_sums(
    dst: &mut std::collections::BTreeMap<String, i64>,
    src: &std::collections::BTreeMap<String, i64>,
) {
    for (name, qty) in src {
        *dst.entry(name.clone()).or_insert(0) += *qty;
    }
}

/// Накопленные итоги прошлых сегментов логической сессии (HUD). Сегмент
/// (`SessionStats`) — то, что сохраняется в историю при смене локации или
/// персонажа; перед его сбросом значения переносятся сюда (`absorb`), поэтому
/// счётчики HUD при переходе между локациями не обнуляются. Сессия
/// закрывается только сбросом (`reset`) или выходом из LootTrack.
#[derive(Debug, Clone, Default)]
pub struct SessionAccumulator {
    gold: i64,
    items_value: i64,
    exp: i64,
    items: std::collections::BTreeMap<String, i64>,
    unknown: std::collections::BTreeMap<String, i64>,
    kills: std::collections::BTreeMap<String, i64>,
    categories: std::collections::BTreeMap<String, i64>,
    item_values: std::collections::BTreeMap<String, i64>,
    location_stats: Vec<LocationStat>,
    elapsed_seconds: f64,
}

impl SessionAccumulator {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Переносит текущий сегмент в накопленные итоги сессии. Вызывается после
    /// сохранения сегмента и перед `SessionStats::reset()`.
    pub fn absorb(&mut self, stats: &mut SessionStats) {
        let snap = stats.snapshot();
        let seg_values = stats.item_values();
        self.gold += snap.gold_picked;
        self.items_value += snap.items_value;
        self.exp += snap.exp;
        merge_sums(&mut self.items, &snap.items);
        merge_sums(&mut self.unknown, &snap.unknown);
        merge_sums(&mut self.kills, &snap.kills);
        merge_sums(&mut self.categories, &snap.categories);
        merge_sums(&mut self.item_values, &seg_values);
        self.elapsed_seconds += stats.active_seconds();
        for stat in snap.location_stats {
            self.add_location(stat);
        }
    }

    fn add_location(&mut self, stat: LocationStat) {
        if let Some(dst) = self.location_stats.iter_mut().find(|s| s.location == stat.location) {
            dst.gold += stat.gold;
            dst.items_value += stat.items_value;
            dst.seconds += stat.seconds;
            dst.exp += stat.exp;
            for (name, qty) in &stat.kills {
                *dst.kills.entry(name.clone()).or_insert(0) += *qty;
            }
        } else {
            let mut merged = stat;
            merged.is_current = false;
            merged.per_hour = 0;
            self.location_stats.push(merged);
        }
    }

    /// Снимок сессии для HUD/«Текущей сессии»: накопленные прошлые сегменты +
    /// текущий сегмент. Формат тот же, что у `SessionStats::snapshot()`.
    pub fn combined_snapshot(&self, stats: &mut SessionStats) -> StatsSnapshot {
        let seg = stats.snapshot();
        let elapsed_f = self.elapsed_seconds + stats.active_seconds();
        let gold_picked = self.gold + seg.gold_picked;
        let items_value = self.items_value + seg.items_value;
        let total = gold_picked + items_value;
        let exp = self.exp + seg.exp;
        let mut items = self.items.clone();
        merge_sums(&mut items, &seg.items);
        let mut unknown = self.unknown.clone();
        merge_sums(&mut unknown, &seg.unknown);
        let mut kills = self.kills.clone();
        merge_sums(&mut kills, &seg.kills);
        let mut categories = self.categories.clone();
        merge_sums(&mut categories, &seg.categories);
        let items_count = items.values().sum::<i64>() + unknown.values().sum::<i64>();
        let unique_items = (items.len() + unknown.len()) as i64;
        let mut locs: Vec<LocationStat> = self.location_stats.clone();
        for stat in &seg.location_stats {
            if let Some(dst) = locs.iter_mut().find(|s| s.location == stat.location) {
                dst.gold += stat.gold;
                dst.items_value += stat.items_value;
                dst.seconds += stat.seconds;
                dst.exp += stat.exp;
                for (name, qty) in &stat.kills {
                    *dst.kills.entry(name.clone()).or_insert(0) += *qty;
                }
            } else {
                locs.push(stat.clone());
            }
        }
        for loc in &mut locs {
            loc.total = loc.gold + loc.items_value;
            loc.is_current = loc.location == seg.location;
            loc.per_hour = if loc.seconds > 0 {
                (loc.total as f64 / loc.seconds as f64 * 3600.0) as i64
            } else {
                0
            };
        }
        locs.sort_by(|a, b| b.per_hour.cmp(&a.per_hour));
        StatsSnapshot {
            gold_picked,
            items_value,
            total,
            per_hour: if elapsed_f > 1.0 { (total as f64 / elapsed_f * 3600.0) as i64 } else { 0 },
            items_count,
            unique_items,
            elapsed_seconds: elapsed_f as i64,
            items,
            unknown,
            location: seg.location,
            character: seg.character,
            location_stats: locs,
            categories,
            exp,
            exp_per_hour: if elapsed_f > 1.0 { (exp as f64 / elapsed_f * 3600.0) as i64 } else { 0 },
            kills,
        }
    }

    /// `item_values` (имя → стоимость) за всю сессию для `stats`-сообщения.
    pub fn combined_item_values(
        &self,
        stats: &mut SessionStats,
    ) -> std::collections::BTreeMap<String, i64> {
        let mut out = self.item_values.clone();
        merge_sums(&mut out, &stats.item_values());
        out
    }

    /// Привязка цены к неизвестному предмету из прошлых сегментов сессии.
    pub fn bind_price(&mut self, raw: &str, canonical: &str, price: i64, category: &str) -> i64 {
        let qty = self.unknown.remove(raw).unwrap_or(0);
        if qty > 0 {
            *self.items.entry(canonical.to_string()).or_insert(0) += qty;
            let value = price * qty;
            self.items_value += value;
            *self.item_values.entry(canonical.to_string()).or_insert(0) += value;
            *self.categories.entry(category.to_string()).or_insert(0) += value;
        }
        qty
    }

    pub fn remove_unknown(&mut self, name: &str) -> i64 {
        self.unknown.remove(name).unwrap_or(0)
    }

    pub fn clear_unknown(&mut self) -> i64 {
        let count: i64 = self.unknown.values().sum();
        self.unknown.clear();
        count
    }

    /// Пересчёт стоимости накопленных предметов после смены/удаления цены
    /// (аналог `SessionStats::reprice`). Категория берётся из справочника типов.
    pub fn reprice(&mut self, book: &mut PriceBook, stats: &SessionStats) {
        let mut total = 0i64;
        let mut categories: std::collections::BTreeMap<String, i64> = Default::default();
        for (name, qty) in &self.items {
            let old = self.item_values.get(name).copied().unwrap_or(0);
            let old_unit = if *qty > 0 { old / *qty } else { 0 };
            let price = book.price_of(name).unwrap_or(old_unit);
            let value = price * *qty;
            self.item_values.insert(name.clone(), value);
            total += value;
            let category = stats.item_category(name).unwrap_or_else(|| "Трофей".to_string());
            *categories.entry(category).or_insert(0) += value;
        }
        self.items_value = total;
        self.categories = categories;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(std::path::PathBuf);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn normalize_matches_python() {
        assert_eq!(normalize("Ключ Каменный"), "ключ каменный");
        assert_eq!(normalize("Ключ (Каменный)"), "ключ каменный");
        assert_eq!(normalize("Ёлка"), normalize("Елка"));
        assert_eq!(normalize("  Зелёный   мох "), "зеленый мох");
    }

    #[test]
    fn sequence_matcher_ratio() {
        let mut m = SequenceMatcher::new("мориоон", "морион");
        let r = m.ratio();
        assert!((r - 0.923076923).abs() < 1e-6, "{r}");
        let mut m2 = SequenceMatcher::new("abcd", "bcde");
        assert!((m2.ratio() - 0.75).abs() < 1e-9);
        assert!((m2.real_quick_ratio() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn parse_quantity_fixes() {
        assert_eq!(parse_quantity("ХО"), 10);
        assert_eq!(parse_quantity("Х2"), 12);
        assert_eq!(parse_quantity("ЗО"), 30);
        assert_eq!(parse_quantity("бО"), 60);
    }

    #[test]
    fn split_name_parses_ocr_quantity_variants() {
        for (line, expected_name, expected_qty) in [
            ("Сердце стужи (3 шт.)", "Сердце стужи", 3),
            ("Сердце стужи (3wT.)", "Сердце стужи", 3),
            ("Сердце стужи (3wr.)", "Сердце стужи", 3),
            ("Сердце стужи (3wt.)", "Сердце стужи", 3),
            ("Сердце стужи (Зшт.)", "Сердце стужи", 3),
            ("Элениумное сплетение (бшт.)", "Элениумное сплетение", 6),
            ("Сердце стужи x3", "Сердце стужи", 3),
        ] {
            assert_eq!(
                split_name(line),
                (expected_name.to_string(), expected_qty),
                "{line}"
            );
        }
    }

    #[test]
    fn chat_parser_heart_quantity_from_ocr_noise() {
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "loottrack_parser_heart_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _cleanup = Cleanup(dir.clone());
        let prices = dir.join("prices.json");
        std::fs::write(&prices, r#"{"Сердце стужи": 389000}"#).unwrap();
        let mut book = PriceBook::new(
            prices.clone(),
            dir.join("aliases.json"),
            0.82,
            None,
            None,
            50_000,
        );
        let mut parser = ChatParser::new();
        let events = parser.parse_frame(
            &["11:09:41 Получен предмет: Сердце стужи (3wT.)".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(events.len(), 1);
        match &events[0] {
            Event::Item(item) => {
                assert_eq!(item.name, "Сердце стужи");
                assert_eq!(item.quantity, 3);
                assert_eq!(item.total, 389_000 * 3);
                assert_eq!(item.time, "11:09:41");
            }
            other => panic!("ожидался item, получено {other:?}"),
        }
    }

    #[test]
    fn fmt_thousands_like_python() {
        assert_eq!(fmt_thousands(0), "0");
        assert_eq!(fmt_thousands(500), "500");
        assert_eq!(fmt_thousands(1500), "1,500");
        assert_eq!(fmt_thousands(1284500), "1,284,500");
        assert_eq!(fmt_thousands(-1234), "-1,234");
    }

    #[test]
    fn item_values_sums_resolved_events_only() {
        let mut stats = SessionStats::new(None);
        let item = |name: &str, quantity: i64, unit_price: Option<i64>, total: i64| {
            Event::Item(ItemEvent {
                name: name.to_string(),
                raw_name: name.to_string(),
                quantity,
                unit_price,
                total,
                time: "12:00:00".to_string(),
                location: "Пещеры".to_string(),
                ratio: 1.0,
            })
        };
        stats.apply(&item("Морион", 2, Some(9900), 19800));
        stats.apply(&item("Морион", 1, Some(9900), 9900));
        stats.apply(&item("Клык", 3, Some(100), 300));
        stats.apply(&item("Неизвестный", 1, None, 0));
        let values = stats.item_values();
        assert_eq!(values.get("Морион"), Some(&29700));
        assert_eq!(values.get("Клык"), Some(&300));
        assert!(!values.contains_key("Неизвестный"));
    }

    #[test]
    fn exp_and_kills_accumulate_in_snapshot_and_reset() {
        let mut stats = SessionStats::new(None);
        stats.apply_kill("Кабан", 70);
        stats.apply_kill("Кабан", 124);
        stats.apply_kill("Луговая Жужа", 14);
        stats.apply_kill("Мерцающая Жужа", 0);
        assert_eq!(stats.exp, 208);
        assert_eq!(stats.kills.get("Кабан"), Some(&2));
        assert_eq!(stats.kills.get("Луговая Жужа"), Some(&1));
        assert_eq!(stats.kills.get("Мерцающая Жужа"), Some(&1));
        assert_eq!(stats.kills.values().sum::<i64>(), 4);
        let snapshot = stats.snapshot();
        assert_eq!(snapshot.exp, 208);
        assert_eq!(snapshot.kills.get("Кабан"), Some(&2));
        assert_eq!(snapshot.kills.get("Мерцающая Жужа"), Some(&1));
        let dict = snapshot.to_dict();
        assert_eq!(dict["exp"], 208);
        assert_eq!(dict["kills"]["Кабан"], 2);
        assert_eq!(dict["kills"]["Мерцающая Жужа"], 1);
        assert!(dict.get("exp_per_hour").is_some());
        // Убийства не попадают в event_log (журнал предметов/золота).
        assert!(stats.event_log.is_empty());
        stats.reset();
        assert_eq!(stats.exp, 0);
        assert!(stats.kills.is_empty());
        assert_eq!(stats.snapshot().exp, 0);
    }

    #[test]
    fn chat_parser_rejects_future_ocr_time_and_keeps_loot() {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_parser_future_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _guard = TempDirGuard(dir.clone());
        let prices = dir.join("prices.json");
        std::fs::write(
            &prices,
            r#"{"Зеркальный осколок": 500, "Хвостик ройки": 2500, "Северный мох": 100}"#,
        )
        .unwrap();
        let mut book = PriceBook::new(prices, dir.join("aliases.json"), 0.82, None, None, 50_000);
        let mut parser = ChatParser::new();
        parser.clock_override = Some((13, 17, 0));
        // Первый кадр задаёт нормальную границу свежести 13:16:40.
        let ev = parser.parse_frame(
            &["13:16:40 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        // OCR прочитал 13:16:40 как 13:46:40; реальные строки этой же секунды
        // не должны стать «историей».
        let lines = vec![
            "13:46:40 Получен предмет: Зеркальный осколок".to_string(),
            "13:16:42 Получен предмет: Хвостик ройки".to_string(),
            "13:16:43 Поднято 1987 золота".to_string(),
        ];
        let ev = parser.parse_frame(&lines, "Адамант", &mut book);
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert!(matches!(&ev[0], Event::Item(i) if i.name == "Хвостик ройки"));
        assert!(matches!(&ev[1], Event::Gold(g) if g.amount == 1987));
        let ev = parser.parse_frame(
            &["13:17:01 Получен предмет: Северный мох".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
    }

    #[test]
    fn chat_parser_keeps_clock_offset_when_game_clock_ahead() {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_parser_offset_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _guard = TempDirGuard(dir.clone());
        let prices = dir.join("prices.json");
        std::fs::write(
            &prices,
            r#"{"Зеркальный осколок": 500, "Северный мох": 100}"#,
        )
        .unwrap();
        let mut book = PriceBook::new(prices, dir.join("aliases.json"), 0.82, None, None, 50_000);
        // Часы игры, постоянно ушедшие вперёд (например, +1 час), не ломаем,
        // включая длинную паузу без строк: сравниваем смещение с моментом
        // принятия newest, а не с «запасом впереди» локальных часов.
        let mut offset = ChatParser::new();
        offset.clock_override = Some((13, 17, 0));
        let ev = offset.parse_frame(
            &["14:16:40 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        let ev = offset.parse_frame(
            &["14:16:41 Получен предмет: Северный мох".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        // Локальные часы ушли на 59 минут вперёд; новая реальная строка игры
        // по-прежнему на +1 час (15:16:02 при локальных 14:16:00).
        offset.clock_override = Some((14, 16, 0));
        let ev = offset.parse_frame(
            &["15:16:02 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1, "сдвинутые часы + длинная пауза не должны ломаться");
    }

    #[test]
    fn chat_parser_stale_prime_does_not_break_offset_or_future_filter() {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_parser_stale_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _guard = TempDirGuard(dir.clone());
        let prices = dir.join("prices.json");
        std::fs::write(
            &prices,
            r#"{"Зеркальный осколок": 500, "Хвостик ройки": 2500, "Северный мох": 100}"#,
        )
        .unwrap();
        let mut book = PriceBook::new(prices, dir.join("aliases.json"), 0.82, None, None, 50_000);
        // Часы игры +1 час, первая строка после старта — старый чат (prime, 10 мин назад).
        // Такая строка не должна калибровать смещение и блокировать свежие строки.
        let mut offset = ChatParser::new();
        offset.clock_override = Some((13, 17, 0));
        let ev = offset.parse_frame(
            &["14:07:00 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        offset.clock_override = Some((13, 17, 10));
        let ev = offset.parse_frame(
            &["14:17:10 Получен предмет: Хвостик ройки".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1, "свежая строка после stale-prime не отклоняется");
        // Пауза, во время которой выпал лут (строка с лагом 7 минут), затем свежая строка.
        offset.clock_override = Some((13, 25, 0));
        let ev = offset.parse_frame(
            &["14:18:00 Получен предмет: Северный мох".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1, "строка с лагом после паузы принимается");
        offset.clock_override = Some((13, 25, 5));
        let ev = offset.parse_frame(
            &["14:25:05 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1, "следующая свежая строка принимается");
        // Обычные часы: stale-prime не калибрует, но первая свежая строка
        // включает защиту от OCR-скачка.
        let mut local = ChatParser::new();
        local.clock_override = Some((13, 17, 0));
        let ev = local.parse_frame(
            &["13:05:00 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        assert!(local.newest_offset.is_none(), "старая строка не калибрует смещение");
        local.clock_override = Some((13, 17, 10));
        let ev = local.parse_frame(
            &["13:17:05 Получен предмет: Хвостик ройки".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        assert!(local.newest_offset.is_some(), "свежая строка включает защиту");
        let ev = local.parse_frame(
            &["13:47:05 Получен предмет: Северный мох".to_string()],
            "Адамант",
            &mut book,
        );
        assert!(ev.is_empty(), "OCR-скачок +30 минут отсекается");
    }

    #[test]
    fn chat_parser_rejects_midnight_wrap_future_ocr_time() {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_parser_midnight_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _guard = TempDirGuard(dir.clone());
        let prices = dir.join("prices.json");
        std::fs::write(
            &prices,
            r#"{"Зеркальный осколок": 500, "Северный мох": 100}"#,
        )
        .unwrap();
        let mut book = PriceBook::new(prices, dir.join("aliases.json"), 0.82, None, None, 50_000);
        let mut parser = ChatParser::new();
        parser.clock_override = Some((23, 59, 50));
        let ev = parser.parse_frame(
            &["23:59:40 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1);
        // OCR прочитал 00:00:05 как 00:20:40 (впереди на 21 минуту) — после
        // полуночи это не должно стать новой границей и «съесть» реальные строки.
        let lines = vec![
            "00:20:40 Получен предмет: Зеркальный осколок".to_string(),
            "00:00:05 Получен предмет: Северный мох".to_string(),
        ];
        let ev = parser.parse_frame(&lines, "Адамант", &mut book);
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(matches!(&ev[0], Event::Item(i) if i.name == "Северный мох"));
        let ev = parser.parse_frame(
            &["00:00:06 Получен предмет: Зеркальный осколок".to_string()],
            "Адамант",
            &mut book,
        );
        assert_eq!(ev.len(), 1, "после полуночной OCR-ошибки реальные строки принимаются");
    }

    #[test]
    fn location_book_matches_reference_and_floors() {
        // Старые known (включая мусор) не должны влиять при загруженном справочнике.
        let known = vec![
            "Столица Варлон".to_string(),
            "Мертвый город".to_string(),
            "Адамант".to_string(),
            "а ФФ Снк".to_string(),
        ];
        let reference: Vec<String> = [
            "Заброшенные шахты. -1-й этаж",
            "Заброшенные шахты. -2-й этаж",
            "Заброшенные шахты. -3-й этаж",
            "Пирамида. 1-й этаж",
            "Пирамида. 2-й этаж",
            "Столица Варлон",
            "Аранта",
            "Адамант",
            "Скверна 1",
            "Скверна 2",
            "Мёртвый город",
            "Лес Теней",
            "Эльтан",
            "Центральная Алхимическая Лаборатория",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let mut book = LocationBook::new(known);
        book.set_reference(&reference);
        assert!(book.has_reference());
        assert_eq!(book.reference_len(), reference.len());
        // OCR без слова «этаж» и с мусорным хвостом.
        assert_eq!(
            book.accept("Заброшенные шахты -3-Й 9").as_deref(),
            Some("Заброшенные шахты. -3-й этаж")
        );
        assert_eq!(
            book.accept("Заброшенные шахты -1-Й 9").as_deref(),
            Some("Заброшенные шахты. -1-й этаж")
        );
        assert_eq!(book.accept("Пирамида 2-Й 9").as_deref(), Some("Пирамида. 2-й этаж"));
        assert_eq!(
            book.accept("Заброшенные шахты. -2-й этаж").as_deref(),
            Some("Заброшенные шахты. -2-й этаж")
        );
        // Канонические имена справочника (включая «Столица Варлон» и ё→е).
        assert_eq!(book.accept("Столица Варлон").as_deref(), Some("Столица Варлон"));
        assert_eq!(book.accept("СТОЛИЦА ВАРЛОН").as_deref(), Some("Столица Варлон"));
        assert_eq!(book.accept("Мёртвый город").as_deref(), Some("Мёртвый город"));
        assert_eq!(book.accept("Мертвый город").as_deref(), Some("Мёртвый город"));
        assert_eq!(book.accept("Адамант").as_deref(), Some("Адамант"));
        assert_eq!(book.accept("Аранта").as_deref(), Some("Аранта"));
        assert_eq!(book.accept("Скверна 1").as_deref(), Some("Скверна 1"));
        // OCR-ошибки и обрезанные названия ведут к эталону.
        assert_eq!(book.accept("Пес Теней").as_deref(), Some("Лес Теней"));
        assert_eq!(book.accept("Эльан").as_deref(), Some("Эльтан"));
        assert_eq!(
            book.accept("Центральная Алхимическая").as_deref(),
            Some("Центральная Алхимическая Лаборатория")
        );
        // Числовые/короткие имена не подменяются эталонным фаззи.
        assert_eq!(book.accept("Скверна 7"), None);
        assert_eq!(book.accept("Скверна 8"), None);
        let skipped = book.accept("Скверна");
        assert_ne!(skipped.as_deref(), Some("Скверна 1"));
        assert_eq!(book.accept("Ирис 2"), None);
        // Мусор и любые новые имена отклоняются: только справочник.
        let rejected_before = book.rejected;
        assert_eq!(book.accept("О"), None);
        assert_eq!(book.accept("???"), None);
        assert_eq!(book.accept("Sew Срхс"), None);
        assert_eq!(book.accept("а ФФ Снк"), None);
        assert_eq!(book.accept("рр - МИ"), None);
        assert_eq!(book.accept("Новая пещера"), None);
        assert!(book.rejected >= rejected_before + 5);
        // Короткие имена не уводятся фаззи в «Ирис».
        let mut short = LocationBook::new(Vec::<String>::new());
        short.set_reference(&["Ирис".to_string()]);
        assert_ne!(short.accept("рис").as_deref(), Some("Ирис"));
        assert_ne!(short.accept("Ири").as_deref(), Some("Ирис"));
        assert_eq!(short.accept("Ирис").as_deref(), Some("Ирис"));
    }

    #[test]
    fn location_book_reference_ignores_old_known_and_builds_suggestions() {
        let known = vec![
            "Эльан".to_string(),
            "Мертвый город".to_string(),
            "Пес Теней".to_string(),
            "а ФФ Снк".to_string(),
            "Столица Варлон".to_string(),
        ];
        let reference: Vec<String> = ["Эльтан", "Мёртвый город", "Лес Теней", "Столица Варлон"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut book = LocationBook::new(known);
        book.set_reference(&reference);
        // Старые known игнорируются: опечатки уходят в эталон, мусор отклоняется.
        assert_eq!(book.accept("Эльан").as_deref(), Some("Эльтан"));
        assert_eq!(book.accept("Эльанн").as_deref(), Some("Эльтан"));
        assert_eq!(book.accept("Эльaн").as_deref(), Some("Эльтан"));
        assert_eq!(book.accept("Эльтан").as_deref(), Some("Эльтан"));
        assert_eq!(book.accept("МЁРТВЫЙ ГОРОД").as_deref(), Some("Мёртвый город"));
        assert_eq!(book.accept("Мёртвый гoрод").as_deref(), Some("Мёртвый город"));
        assert_eq!(book.accept("Столица Варлон").as_deref(), Some("Столица Варлон"));
        assert_eq!(book.accept("Пес Теней").as_deref(), Some("Лес Теней"));
        assert_eq!(book.accept("а ФФ Снк"), None);
        // canonical / reference_names / suggestions.
        assert_eq!(book.canonical("лес теней").as_deref(), Some("Лес Теней"));
        assert_eq!(book.canonical("столица варлон").as_deref(), Some("Столица Варлон"));
        assert_eq!(book.canonical("мусор"), None);
        let mut names = book.reference_names();
        names.sort();
        let mut expected = reference.clone();
        expected.sort();
        assert_eq!(names, expected);
        let hints = book.suggestions("Пес Теней", 3);
        assert_eq!(hints.first().map(String::as_str), Some("Лес Теней"));
        assert!(book.suggestions("а ФФ Снк", 3).iter().all(|n| n != "а ФФ Снк"));
        assert!(book.suggestions("", 3).is_empty());
    }

    #[test]
    fn item_category_lookup_strips_slots_and_handles_no_reference() {
        let no_ref = SessionStats::new(None);
        assert!(no_ref.item_category("Алебарда мёртвого легиона (2 слота)").is_none());
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("cards.db");
        let types = crate::engine::store::TypeBook::load(&path);
        let stats = SessionStats::new(Some(types));
        assert_eq!(
            stats.item_category("Алебарда мёртвого легиона (2 слота)").as_deref(),
            Some("Оружие")
        );
        assert_eq!(stats.item_category("Неизвестный предмет (1 слот)"), None);
        assert_eq!(stats.item_category(""), None);
    }

    #[test]
    fn confirm_location_keeps_accrued_unknown_segment() {
        let mut stats = SessionStats::new(None);
        stats.apply(&Event::Gold(GoldEvent {
            amount: 777,
            time: "12:00:00".to_string(),
            location: UNKNOWN_LOCATION.to_string(),
        }));
        assert_eq!(stats.total(), 777);
        assert!(stats.confirm_location("Лес Теней"));
        assert_eq!(stats.location, "Лес Теней");
        let summary = stats.location_summary();
        let row = summary
            .iter()
            .find(|s| s.location == "Лес Теней")
            .expect("подтверждённая локация в сводке");
        assert_eq!(row.total, 777);
        assert!(!stats.confirm_location("Лес Теней"));
        assert!(!stats.confirm_location(UNKNOWN_LOCATION));
    }

    #[test]
    fn location_book_without_reference_behaves_as_before() {
        let mut book = LocationBook::new(Vec::<String>::new());
        assert_eq!(book.accept("Заброшенные шахты -3-Й 9"), None);
        assert_eq!(book.accept("Новая локация").as_deref(), Some("Новая локация"));
    }

    #[test]
    fn location_book_reads_locations_db() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("locations.db");
        let mut book = LocationBook::new(Vec::<String>::new());
        book.load_reference(&path);
        assert!(book.has_reference());
        assert_eq!(book.reference_len(), 223);
        let names = book.reference_names();
        assert!(names.iter().any(|n| n == "Столица Варлон"), "в справочнике Столица Варлон");
        assert!(!names.iter().any(|n| n == "Варлон"), "старого Варлона нет");
        for name in &names {
            assert_eq!(book.accept(name).as_deref(), Some(name.as_str()), "эталон {name}");
        }
        assert_eq!(
            book.accept("Заброшенные шахты -3-Й 9").as_deref(),
            Some("Заброшенные шахты. -3-й этаж")
        );
        assert_eq!(book.accept("Пес Теней").as_deref(), Some("Лес Теней"));
        assert_eq!(book.accept("Эльан").as_deref(), Some("Эльтан"));
        assert_eq!(
            book.accept("Центральная Алхимическая").as_deref(),
            Some("Центральная Алхимическая Лаборатория")
        );
        // Неоднозначные обрезанные названия не выбираются по первому в БД/fuzzy.
        for ambiguous in ["Зал замка", "Арена замка", "Замковое подземелье"] {
            assert_eq!(book.accept(ambiguous), None, "{ambiguous}");
        }
        assert_eq!(
            book.accept("Замковое подземелье Торкип").as_deref(),
            Some("Замковое подземелье Торкил")
        );
        assert_eq!(book.canonical("столица варлон").as_deref(), Some("Столица Варлон"));
        assert_eq!(
            book.suggestions("Пес Теней", 3).first().map(String::as_str),
            Some("Лес Теней")
        );
        assert_eq!(book.accept("Пирамида 1-Й 9").as_deref(), Some("Пирамида. 1-й этаж"));
        assert_eq!(book.accept("Пирамида 2-Й 9").as_deref(), Some("Пирамида. 2-й этаж"));
        assert_eq!(book.accept("Пирамида, 3-й этаж").as_deref(), Some("Пирамида, 3-й этаж"));
        assert_eq!(book.accept("Пирамиды 0-Й 9").as_deref(), Some("Пирамиды. 0-й этаж"));
        assert_eq!(book.accept("Пирамида 0-Й 9"), None);
        assert_eq!(
            book.accept("Особняк Кукольника 2-Й 9").as_deref(),
            Some("Особняк Кукольника. 2-й этаж.")
        );
        assert_eq!(book.accept("Катакомбы 1-Й 9").as_deref(), Some("Катакомбы 1-й этаж"));
        for n in 1..=6 {
            let name = format!("Скверна {n}");
            assert_eq!(book.accept(&name).as_deref(), Some(name.as_str()), "{name}");
        }
        for bad in [
            "Скверна 7",
            "Скверна 8",
            "Ирис 2",
            "Адамант 2",
            "О",
            "???",
            "Sew Срхс",
            "а ФФ Снк",
            "рр - МИ",
            "бобр а",
        ] {
            assert_eq!(book.accept(bad), None, "{bad}");
        }
        assert_ne!(book.accept("Скверна").as_deref(), Some("Скверна 1"));
        assert_eq!(book.accept("Адамант").as_deref(), Some("Адамант"));
        assert_eq!(book.accept("Столица Варлон").as_deref(), Some("Столица Варлон"));
        assert_eq!(book.accept("Ирис").as_deref(), Some("Ирис"));
    }

    #[test]
    fn slots_prices_fallback_unknown_and_bind_keep_slot_variant() {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_parser_slots_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let _guard = TempDirGuard(dir.clone());
        let prices = dir.join("prices.json");
        std::fs::write(
            &prices,
            r#"{"Видящий истину": 1000, "Видящий истину (2 слота)": 2500, "Силовая пластина": 300}"#,
        )
        .unwrap();
        let mut book = PriceBook::new(prices.clone(), dir.join("aliases.json"), 0.82, None, None, 50_000);
        let mut parser = ChatParser::new();
        let lines = vec![
            ("10:00:01 Получен предмет: Видящий истину".to_string(), 0, false),
            ("10:00:02 Получен предмет: Видящий истину".to_string(), 2, false),
            ("10:00:03 Получен предмет: Видящий истину".to_string(), 1, false),
            ("10:00:04 Получен предмет: Силовая пластина".to_string(), 3, false),
            ("10:00:05 Получен предмет: Видящий истину".to_string(), 0, true),
            ("10:00:06 Получен предмет: Новый клинок".to_string(), 2, false),
        ];
        let events = parser.parse_frame_slots(&lines, "Пещеры", &mut book);
        assert_eq!(events.len(), 6);
        let items: Vec<(&str, Option<i64>, i64)> = events
            .iter()
            .map(|e| match e {
                Event::Item(i) => (i.name.as_str(), i.unit_price, i.total),
                other => panic!("ожидался item, получено {other:?}"),
            })
            .collect();
        assert_eq!(
            items,
            vec![
                ("Видящий истину", Some(1000), 1000),
                ("Видящий истину (2 слота)", Some(2500), 2500),
                ("Видящий истину (1 слот)", Some(1000), 1000),
                ("Силовая пластина (3 слота)", Some(300), 300),
                ("Видящий истину", None, 0),
                ("Новый клинок (2 слота)", None, 0),
            ]
        );
        // Поле "slots" в событии — только у слотовых; при 0 формат прежний.
        assert!(events[0].to_dict().get("slots").is_none());
        assert_eq!(events[1].to_dict()["slots"], json!(2));
        assert_eq!(events[1].to_dict()["name"], json!("Видящий истину (2 слота)"));
        assert_eq!(events[4].to_dict()["type"], json!("item_unknown"));
        assert!(events[4].to_dict().get("slots").is_none());
        assert_eq!(events[5].to_dict()["type"], json!("item_unknown"));
        assert_eq!(events[5].to_dict()["slots"], json!(2));

        let mut stats = SessionStats::new(None);
        for e in &events {
            stats.apply(e);
        }
        let snap = stats.snapshot();
        assert_eq!(snap.items.get("Видящий истину"), Some(&1));
        assert_eq!(snap.items.get("Видящий истину (2 слота)"), Some(&1));
        assert_eq!(snap.items.get("Видящий истину (1 слот)"), Some(&1));
        assert_eq!(snap.items_value, 1000 + 2500 + 1000 + 300);
        assert_eq!(snap.unknown.get("Видящий истину"), Some(&1));
        assert_eq!(snap.unknown.get("Новый клинок (2 слота)"), Some(&1));

        // Привязка неизвестного со слотами сохраняет суффикс варианта.
        let qty = stats.bind_price("Новый клинок (2 слота)", "Новый клинок", 5000);
        assert_eq!(qty, 1);
        let snap = stats.snapshot();
        assert_eq!(snap.items.get("Новый клинок (2 слота)"), Some(&1));
        assert!(!snap.unknown.contains_key("Новый клинок (2 слота)"));
        // Пересчёт цен: слотовая цена, fallback и новая цена слота.
        book.add("Видящий истину (1 слот)", 1500);
        stats.reprice(&mut book);
        assert_eq!(stats.items_value, 1000 + 2500 + 1500 + 300 + 5000);

        // Ручной выбор слотов в UI (суффикс у цели) важнее суффикса неизвестного.
        stats.apply(&Event::Item(ItemEvent {
            name: "Цель (2 слота)".into(),
            raw_name: "Цель".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:20".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        let qty = stats.bind_price("Цель (2 слота)", "Цель (1 слот)", 700);
        assert_eq!(qty, 1);
        let snap = stats.snapshot();
        assert_eq!(snap.items.get("Цель (1 слот)"), Some(&1));
        assert!(!snap.items.contains_key("Цель (2 слота)"));
        // Канон без суффикса — сохраняется суффикс неизвестного.
        stats.apply(&Event::Item(ItemEvent {
            name: "Щит (2 слота)".into(),
            raw_name: "Щит".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:21".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        assert_eq!(stats.bind_price("Щит (2 слота)", "Щит", 300), 1);
        assert_eq!(stats.snapshot().items.get("Щит (2 слота)"), Some(&1));
        // Явный выбор «без слотов» (slots = 0) снимает суффикс неизвестного.
        stats.apply(&Event::Item(ItemEvent {
            name: "Кираса (2 слота)".into(),
            raw_name: "Кираса".into(),
            quantity: 1,
            unit_price: None,
            total: 0,
            time: "10:00:22".into(),
            location: "Пещеры".into(),
            ratio: 0.0,
        }));
        assert_eq!(stats.bind_price_explicit("Кираса (2 слота)", "Кираса", 0, 900), 1);
        assert_eq!(stats.snapshot().items.get("Кираса"), Some(&1));
        assert!(!stats.snapshot().items.contains_key("Кираса (2 слота)"));
    }

    #[test]
    fn clean_character_accepts_nicks_and_rejects_garbage() {
        assert_eq!(clean_character("  Кирилл  "), Some("Кирилл".to_string()));
        assert_eq!(clean_character("Dark_Knight-1"), Some("Dark_Knight-1".to_string()));
        assert_eq!(clean_character("К и р и л л"), Some("Кирилл".to_string()));
        assert_eq!(clean_character("А1"), Some("А1".to_string()));
        assert_eq!(clean_character("Pro.100_Test"), Some("Pro.100_Test".to_string()));
        assert_eq!(clean_character("xX_Pro@Xx"), Some("xX_Pro@Xx".to_string()));
        // OCR-шум по краям (подчёркивания/рамка) срезается, как `_Гаубиа___`.
        assert_eq!(clean_character("_Гаубиа___"), Some("Гаубиа".to_string()));
        for bad in [
            "",
            " ",
            "А",
            "12345",
            "_-_",
            "оооооо",
            "___",
            "!!!!",
            "Ник!",
            "Pro.100%",
            "[BOSS]",
            "!!! оооо",
            "очень длинный ник персонажа больше двадцати четырёх",
        ] {
            assert_eq!(clean_character(bad), None, "{bad:?} не ник");
        }
        assert!(same_character("Кирилл", "кирилл"));
        assert!(!same_character("Кирилл", "Кирил"));
        assert!(!same_character("", ""));
    }

    #[test]
    fn character_dictionary_fixes_ocr_errors_and_homoglyphs() {
        let dict = vec![
            "Гаубица".to_string(),
            "ActiveBaby".to_string(),
            "Кирилл_777".to_string(),
            "Pro.100_Test".to_string(),
        ];
        let matched = |raw: &str| match_character_dictionary(raw, &dict).map(|(nick, _)| nick);
        assert_eq!(matched("Гаубица"), Some("Гаубица".to_string()));
        assert_eq!(matched("_Гаубиа___"), Some("Гаубица".to_string()));
        assert_eq!(matched("Гayбица"), Some("Гаубица".to_string())); // латинские a/y
        assert_eq!(matched("Active8aby"), Some("ActiveBaby".to_string()));
        assert_eq!(matched("Кирил_777"), Some("Кирилл_777".to_string()));
        assert_eq!(matched("Pro.100_Test"), Some("Pro.100_Test".to_string()));
        assert_eq!(matched("Совсем другой ник"), None);
        assert_eq!(resolve_character_nick("Гаубиа", &dict), Some("Гаубица".to_string()));
        assert_eq!(resolve_character_nick("Гаубиа", &[]), Some("Гаубиа".to_string()));
    }

    #[test]
    fn character_is_stored_in_snapshot_and_reset() {
        let mut stats = SessionStats::new(None);
        assert_eq!(stats.character, UNKNOWN_CHARACTER);
        assert_eq!(stats.snapshot().to_dict()["character"], "Неизвестно");
        assert!(stats.set_character("Кирилл"));
        assert!(!stats.set_character("Кирилл"));
        assert!(!stats.set_character(""));
        assert!(!stats.set_character(UNKNOWN_CHARACTER));
        assert_eq!(stats.snapshot().to_dict()["character"], "Кирилл");
        stats.reset();
        assert_eq!(stats.character, UNKNOWN_CHARACTER);
        assert_eq!(stats.snapshot().to_dict()["character"], "Неизвестно");
    }

    #[test]
    fn session_accumulator_combines_segments_and_locations() {
        let mut stats = SessionStats::new(None);
        stats.set_location("Лес Теней");
        stats.apply(&Event::Gold(GoldEvent {
            amount: 300,
            time: "12:00:00".into(),
            location: "Лес Теней".into(),
        }));
        stats.apply(&Event::Item(ItemEvent {
            name: "Шкура".into(),
            raw_name: "Шкура".into(),
            quantity: 2,
            unit_price: Some(50),
            total: 100,
            time: "12:00:01".into(),
            location: "Лес Теней".into(),
            ratio: 1.0,
        }));
        stats.apply(&Event::Item(ItemEvent {
            name: "Хвост".into(),
            raw_name: "Хвост".into(),
            quantity: 2,
            unit_price: None,
            total: 0,
            time: "12:00:02".into(),
            location: "Лес Теней".into(),
            ratio: 0.0,
        }));
        stats.apply_kill("Волк", 40);
        stats.shift_start_for_test(20.0);
        let mut acc = SessionAccumulator::default();
        acc.absorb(&mut stats);
        stats.reset();
        stats.set_location("Адамант");
        stats.apply(&Event::Gold(GoldEvent {
            amount: 200,
            time: "12:00:30".into(),
            location: "Адамант".into(),
        }));
        stats.apply(&Event::Item(ItemEvent {
            name: "Камень".into(),
            raw_name: "Камень".into(),
            quantity: 3,
            unit_price: None,
            total: 0,
            time: "12:00:31".into(),
            location: "Адамант".into(),
            ratio: 0.0,
        }));
        stats.shift_start_for_test(10.0);

        let snap = acc.combined_snapshot(&mut stats);
        assert_eq!(snap.gold_picked, 500);
        assert_eq!(snap.items_value, 100);
        assert_eq!(snap.total, 600);
        assert_eq!(snap.exp, 40);
        assert_eq!(snap.items.get("Шкура"), Some(&2));
        assert_eq!(snap.unknown.get("Хвост"), Some(&2));
        assert_eq!(snap.unknown.get("Камень"), Some(&3));
        assert_eq!(snap.kills.get("Волк"), Some(&1));
        assert_eq!(snap.location, "Адамант");
        assert_eq!(snap.elapsed_seconds, 30);
        assert!((71_990..=72_000).contains(&snap.per_hour), "per_hour={}", snap.per_hour);
        assert!((4_790..=4_800).contains(&snap.exp_per_hour), "exp_per_hour={}", snap.exp_per_hour);
        assert_eq!(snap.categories.get("Трофей"), Some(&100));
        assert_eq!(snap.items_count, 2 + 2 + 3);
        assert_eq!(snap.unique_items, 3);
        assert_eq!(snap.location_stats.len(), 2);
        let forest = snap.location_stats.iter().find(|l| l.location == "Лес Теней").unwrap();
        assert!(!forest.is_current);
        assert_eq!(forest.gold, 300);
        assert_eq!(forest.items_value, 100);
        assert_eq!(forest.seconds, 20);
        assert_eq!(forest.exp, 40);
        assert_eq!(forest.kills.get("Волк"), Some(&1));
        let adamant = snap.location_stats.iter().find(|l| l.location == "Адамант").unwrap();
        assert!(adamant.is_current);
        assert_eq!(adamant.gold, 200);
        assert_eq!(adamant.seconds, 10);

        // Неизвестный из прошлого сегмента привязывается по цене в аккумуляторе.
        assert_eq!(acc.bind_price("Хвост", "Хвост", 100, "Трофей"), 2);
        assert_eq!(acc.bind_price("Хвост", "Хвост", 100, "Трофей"), 0);
        let snap = acc.combined_snapshot(&mut stats);
        assert_eq!(snap.items_value, 300);
        assert_eq!(snap.total, 800);
        assert_eq!(snap.items.get("Хвост"), Some(&2));
        assert_eq!(snap.unknown.get("Хвост"), None);
        assert_eq!(snap.unknown.get("Камень"), Some(&3));
        assert_eq!(snap.categories.get("Трофей"), Some(&300));

        // Возврат в ранее посещённую локацию (A→B→A): секунды, добыча и
        // стоимость суммируются, «в час» по локации считается от общего времени.
        acc.absorb(&mut stats);
        stats.reset();
        stats.set_location("Лес Теней");
        stats.apply(&Event::Gold(GoldEvent {
            amount: 50,
            time: "12:01:00".into(),
            location: "Лес Теней".into(),
        }));
        stats.shift_start_for_test(5.0);
        let snap = acc.combined_snapshot(&mut stats);
        let forest = snap.location_stats.iter().find(|l| l.location == "Лес Теней").unwrap();
        assert!(forest.is_current);
        assert_eq!(forest.seconds, 25, "20 с прошлого захода + 5 с текущего");
        assert_eq!(forest.gold, 350);
        assert_eq!(forest.items_value, 100, "стоимость дропа на момент захода (Хвост привязан позже)");
        assert_eq!(snap.items_value, 300);
        assert!(forest.per_hour < 100_000, "per_hour от 25 с, а не от 5: {}", forest.per_hour);
        let adamant = snap.location_stats.iter().find(|l| l.location == "Адамант").unwrap();
        assert_eq!(adamant.seconds, 10);
        assert_eq!(snap.gold_picked, 550);
        // absorb сегмента «Лес Теней» тоже суммирует секунды (add_location).
        acc.absorb(&mut stats);
        stats.reset();
        let snap = acc.combined_snapshot(&mut stats);
        let forest = snap.location_stats.iter().find(|l| l.location == "Лес Теней").unwrap();
        assert_eq!(forest.seconds, 25, "add_location суммирует секунды повторного захода");
        assert_eq!(forest.gold, 350);

        // Сброс аккумулятора возвращает снимок к текущему сегменту.
        acc.reset();
        let snap = acc.combined_snapshot(&mut stats);
        assert_eq!(snap.gold_picked, 0);
        assert!(snap.location_stats.is_empty());
        assert_eq!(snap.unknown.get("Хвост"), None);
    }
}
