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


<!-- Фокус 3b: логика движка — парсер чата, команды, сессии, профили, слоты, пикер области. Включённые файлы: ui-rune/src/engine/parser.rs, ui-rune/src/engine/commands.rs, ui-rune/src/engine/sessions.rs, ui-rune/src/engine/profiles.rs, ui-rune/src/engine/slots.rs, ui-rune/src/engine/picker.rs -->


===== FILE: ui-rune/src/engine/parser.rs (3316 lines, 141576 bytes) =====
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
===== END FILE: ui-rune/src/engine/parser.rs =====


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


===== FILE: ui-rune/src/engine/sessions.rs (885 lines, 39622 bytes) =====
//! Журнал сессий: SQLite (основной путь) или JSON-файлы (порт `data/sessions.py`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Local;
use serde_json::{json, Value};

use super::parser::StatsSnapshot;
use super::store::{
    facts_from_payload, now_history_date, now_iso_seconds, payload_is_empty, read_json, read_json_opt,
    session_entry_is_empty, write_json, Database, LocationFact, SessionRecord, UnknownHistoryRow,
};

const MAX_EVENT_LOG: usize = 800;

pub struct SessionStore {
    pub db: Option<Arc<Mutex<Database>>>,
    pub dir: PathBuf,
    current_file: String,
    history: Vec<Value>,
    /// Профиль сервера, к которому относится сессия (метка `profile` в payload).
    profile_id: String,
    profile_name: String,
}

impl SessionStore {
    pub fn new(dir: PathBuf, db: Option<Arc<Mutex<Database>>>) -> Self {
        let _ = fs::create_dir_all(&dir);
        let current = Self::make_file_in(&dir, None, db.as_ref());
        let history = if db.is_some() {
            Vec::new()
        } else {
            read_json(&dir.join("history.json"), json!([]))
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        super::log_info("data.sessions", &format!("Файл сессии: {}", current));
        Self {
            db,
            dir,
            current_file: current,
            history,
            profile_id: String::new(),
            profile_name: String::new(),
        }
    }

    /// Задаёт профиль, которым помечаются сохраняемые сессии.
    pub fn set_profile(&mut self, id: &str, name: &str) {
        self.profile_id = id.to_string();
        self.profile_name = name.to_string();
    }

    fn stamp_profile(&self, obj: &mut serde_json::Map<String, Value>) {
        if !self.profile_name.is_empty() {
            obj.insert("profile".to_string(), json!(self.profile_name));
        }
        if !self.profile_id.is_empty() {
            obj.insert("profile_id".to_string(), json!(self.profile_id));
        }
    }

    fn make_file_in(dir: &Path, exclude: Option<&str>, db: Option<&Arc<Mutex<Database>>>) -> String {
        let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let mut name = format!("session_{}.json", stamp);
        let mut index = 1;
        let busy = |n: &str| {
            dir.join(n).exists()
                || exclude.map(|e| e == n).unwrap_or(false)
                // В БД-режиме JSON-файлы не создаются: без проверки БД два rotate
                // в одну секунду дали бы одно имя и перезаписали бы сессию.
                || db.map(|d| d.lock().unwrap().session_exists(n)).unwrap_or(false)
        };
        while busy(&name) {
            name = format!("session_{}_{}.json", stamp, index);
            index += 1;
        }
        name
    }

    pub fn current_file(&self) -> &str {
        &self.current_file
    }

    pub fn current_path(&self) -> PathBuf {
        self.dir.join(&self.current_file)
    }

    pub fn rotate(&mut self) -> String {
        let previous = self.current_file.clone();
        self.current_file = Self::make_file_in(&self.dir, Some(&previous), self.db.as_ref());
        super::log_info("data.sessions", &format!("Новая сессия: {}", self.current_file));
        self.current_file.clone()
    }

    fn build_payload(&self, snapshot: &StatsSnapshot, event_log: &[Value]) -> Result<Value, String> {
        let mut payload = snapshot.to_dict();
        let obj = payload.as_object_mut().ok_or_else(|| "snapshot не объект".to_string())?;
        obj.insert("saved_at".to_string(), json!(now_iso_seconds()));
        let mut events: Vec<Value> = event_log.to_vec();
        if events.len() > MAX_EVENT_LOG {
            events = events[events.len() - MAX_EVENT_LOG..].to_vec();
        }
        obj.insert("event_log".to_string(), Value::Array(events));
        self.stamp_profile(obj);
        Ok(payload)
    }

    /// Полный (неусечённый) снимок для фактов v2: обрезка event_log до 800
    /// событий не должна влиять на аналитику.
    fn build_facts_payload(&self, snapshot: &StatsSnapshot, event_log: &[Value]) -> Result<Value, String> {
        let mut payload = snapshot.to_dict();
        let obj = payload.as_object_mut().ok_or_else(|| "snapshot не объект".to_string())?;
        obj.insert("saved_at".to_string(), json!(now_iso_seconds()));
        obj.insert("event_log".to_string(), Value::Array(event_log.to_vec()));
        self.stamp_profile(obj);
        Ok(payload)
    }

    fn persist(&mut self, payload: &Value, facts_payload: Option<&Value>) -> Result<(), String> {
        if let Some(db) = &self.db {
            let facts = facts_from_payload(facts_payload.unwrap_or(payload));
            db.lock().unwrap().save_session_facts(&self.current_file, payload, &facts)?;
        } else {
            let path = self.current_path();
            write_json(&path, payload);
            self.update_history(payload);
        }
        Ok(())
    }

    pub fn save(&mut self, snapshot: &StatsSnapshot, event_log: &[Value]) -> Result<PathBuf, String> {
        let facts_payload = self.build_facts_payload(snapshot, event_log)?;
        let payload = self.build_payload(snapshot, event_log)?;
        self.persist(&payload, Some(&facts_payload))?;
        self.remember_locations(&payload);
        Ok(self.current_path())
    }

    /// Сохраняет сессию, только если в ней есть данные; пустую пропускает.
    pub fn save_nonempty(
        &mut self,
        snapshot: &StatsSnapshot,
        event_log: &[Value],
    ) -> Result<Option<PathBuf>, String> {
        let payload = self.build_payload(snapshot, event_log)?;
        if payload_is_empty(&payload) {
            return Ok(None);
        }
        let facts_payload = self.build_facts_payload(snapshot, event_log)?;
        self.persist(&payload, Some(&facts_payload))?;
        self.remember_locations(&payload);
        Ok(Some(self.current_path()))
    }

    fn update_history(&mut self, payload: &Value) {
        let location = payload.get("location").and_then(Value::as_str).unwrap_or("Неизвестно").to_string();
        let character = payload
            .get("character")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Неизвестно")
            .to_string();
        let locations: Vec<String> = payload
            .get("location_stats")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(|s| s.get("location").and_then(Value::as_str).map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let entry = json!({
            "file": self.current_file,
            "date": now_history_date(),
            "duration_seconds": payload.get("elapsed_seconds").cloned().unwrap_or(json!(0)),
            "gold_picked": payload.get("gold_picked").cloned().unwrap_or(json!(0)),
            "items_value": payload.get("items_value").cloned().unwrap_or(json!(0)),
            "total": payload.get("total").cloned().unwrap_or(json!(0)),
            "per_hour": payload.get("per_hour").cloned().unwrap_or(json!(0)),
            "items_count": payload.get("items_count").cloned().unwrap_or(json!(0)),
            "unknown_items": payload.get("unknown_items").cloned().unwrap_or(json!(0)),
            "location": location,
            "locations": locations,
        });
        let mut entry = entry;
        if character != "Неизвестно" {
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("character".to_string(), json!(character));
            }
        }
        if let Some(pos) = self.history.iter().position(|e| e.get("file").and_then(Value::as_str) == Some(self.current_file.as_str())) {
            self.history[pos] = entry;
        } else {
            self.history.push(entry);
        }
        let keep = if self.history.len() > 500 { self.history.len() - 500 } else { 0 };
        let tail: Vec<Value> = self.history[keep..].to_vec();
        write_json(&self.dir.join("history.json"), &Value::Array(tail));
    }

    pub fn history(&self, limit: i64) -> Vec<Value> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().history(limit);
        }
        let limit = limit.max(1) as usize;
        let mut out = Vec::new();
        for entry in self.history.iter().rev() {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            out.push(entry.clone());
            if out.len() >= limit {
                break;
            }
        }
        out
    }

    /// Пустая ли запись JSON-истории: смотрим payload-файл, иначе сводные поля.
    fn json_entry_is_empty(&self, entry: &Value) -> bool {
        let payload = entry
            .get("file")
            .and_then(Value::as_str)
            .and_then(|name| self.load_session(name));
        session_entry_is_empty(entry, payload.as_ref())
    }

    pub fn best(&self) -> Option<Value> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().best();
        }
        let mut best: Option<&Value> = None;
        for entry in &self.history {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            let ph = entry.get("per_hour").and_then(Value::as_i64).unwrap_or(0);
            let best_ph = best.and_then(|b| b.get("per_hour")).and_then(Value::as_i64).unwrap_or(i64::MIN);
            if best.is_none() || ph > best_ph {
                best = Some(entry);
            }
        }
        best.cloned()
    }

    pub fn analytics_rows(&self, limit: i64) -> Vec<(Value, Option<Value>)> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().analytics_rows(limit);
        }
        let mut rows = Vec::new();
        for entry in self.history(limit) {
            let name = entry.get("file").and_then(Value::as_str).unwrap_or("").to_string();
            let payload = if name.is_empty() { None } else { self.load_session(&name) };
            rows.push((entry, payload));
        }
        rows
    }

    /// Все непустые сохранённые сессии с фактами v2 (без текущей сессии).
    pub fn analytics_sessions(&self) -> Vec<SessionRecord> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().analytics_sessions_excluding(Some(&self.current_file));
        }
        let mut out = Vec::new();
        for entry in self.history.iter().rev() {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            let file = entry.get("file").and_then(Value::as_str).unwrap_or("").to_string();
            if file == self.current_file {
                continue;
            }
            let payload = if file.is_empty() { None } else { self.load_session(&file) };
            let num = |key: &str| entry.get(key).and_then(Value::as_i64).unwrap_or(0);
            let location = entry
                .get("location")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("Неизвестно")
                .to_string();
            let character = entry
                .get("character")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "Неизвестно")
                .or_else(|| {
                    payload
                        .as_ref()
                        .and_then(|p| p.get("character"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && *s != "Неизвестно")
                })
                .unwrap_or("Неизвестно")
                .to_string();
            let mut record = SessionRecord {
                file,
                date: entry.get("date").and_then(Value::as_str).unwrap_or("").to_string(),
                duration: num("duration_seconds"),
                gold: num("gold_picked"),
                items_value: num("items_value"),
                total: num("total"),
                per_hour: num("per_hour"),
                items_count: num("items_count"),
                unknown_items: num("unknown_items"),
                unknown_count: 0,
                exp: 0,
                exp_per_hour: 0,
                kills_total: 0,
                location: location.clone(),
                character,
                items: Vec::new(),
                kills: Vec::new(),
                locations: Vec::new(),
            };
            match payload {
                Some(payload) => {
                    let facts = facts_from_payload(&payload);
                    record.items = facts.items;
                    record.kills = facts.kills;
                    record.locations = facts.locations;
                    record.exp = payload.get("exp").and_then(Value::as_i64).unwrap_or(0).max(0);
                    record.exp_per_hour = payload.get("exp_per_hour").and_then(Value::as_i64).unwrap_or(0);
                    record.kills_total = payload
                        .get("kills")
                        .and_then(Value::as_object)
                        .map(|m| m.values().map(|v| v.as_i64().unwrap_or(0).max(0)).sum())
                        .unwrap_or(0);
                    record.unknown_count = payload
                        .get("unknown")
                        .and_then(Value::as_object)
                        .map(|m| m.values().map(|v| v.as_i64().unwrap_or(0).max(0)).sum())
                        .unwrap_or(0);
                }
                None => {
                    record.locations.push(LocationFact {
                        location: location.clone(),
                        seconds: record.duration,
                        gold: 0,
                        items_value: 0,
                        total: record.total,
                        exp: 0,
                        kills_total: 0,
                    });
                }
            }
            out.push(record);
        }
        out
    }

    /// История неизвестных по сохранённым сессиям (без текущей сессии).
    pub fn unknown_history(&self) -> Vec<UnknownHistoryRow> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().unknown_history(Some(&self.current_file));
        }
        let mut map: std::collections::HashMap<String, UnknownHistoryRow> = std::collections::HashMap::new();
        for entry in self.history.iter().rev() {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            let file = entry.get("file").and_then(Value::as_str).unwrap_or("");
            if file == self.current_file {
                continue;
            }
            let Some(payload) = (if file.is_empty() { None } else { self.load_session(file) }) else {
                continue;
            };
            let date = entry.get("date").and_then(Value::as_str).unwrap_or("").to_string();
            let facts = facts_from_payload(&payload);
            for unknown in facts.unknowns {
                let row = map.entry(unknown.name.clone()).or_insert_with(|| UnknownHistoryRow {
                    name: unknown.name,
                    qty: 0,
                    last_date: String::new(),
                    sessions: 0,
                });
                row.qty += unknown.qty;
                row.sessions += 1;
                if date > row.last_date {
                    row.last_date = date.clone();
                }
            }
        }
        let mut out: Vec<UnknownHistoryRow> = map.into_values().collect();
        out.sort_by(|a, b| {
            b.qty
                .cmp(&a.qty)
                .then(b.last_date.cmp(&a.last_date))
                .then(a.name.cmp(&b.name))
        });
        out
    }

    /// Полная очистка неизвестных: история и упоминания в сохранённых сессиях.
    /// Возвращает число удалённых записей истории (в БД — строк session_unknowns).
    pub fn clear_unknown_history(&mut self) -> Result<i64, String> {
        if let Some(db) = &self.db {
            let mut guard = db.lock().map_err(|e| format!("БД недоступна: {}", e))?;
            return guard.clear_unknown_history().map_err(|e| e.to_string());
        }
        let mut removed = 0i64;
        let mut cleaned: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        let mut files: Vec<String> = self
            .history
            .iter()
            .filter_map(|e| e.get("file").and_then(Value::as_str).map(str::to_string))
            .collect();
        if let Ok(rd) = fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                // Экспортные копии (`*_export.json`, `*_export_1.json`, …) не трогаем.
                if name.starts_with("session_")
                    && name.ends_with(".json")
                    && !name.contains("_export")
                    && !files.contains(&name)
                {
                    files.push(name);
                }
            }
        }
        for name in files {
            let path = self.dir.join(&name);
            let Some(mut payload) = read_json_opt(&path) else { continue };
            let Some(obj) = payload.as_object_mut() else { continue };
            let names: i64 = obj
                .get("unknown")
                .and_then(Value::as_object)
                .map(|m| m.values().filter_map(Value::as_i64).filter(|v| *v > 0).count() as i64)
                .unwrap_or(0);
            let had_events = obj
                .get("event_log")
                .and_then(Value::as_array)
                .map(|a| a.iter().any(|e| e.get("type").and_then(Value::as_str) == Some("item_unknown")))
                .unwrap_or(false);
            let nonzero = obj.get("unknown_count").and_then(Value::as_i64).unwrap_or(0) != 0
                || obj.get("unknown_items").and_then(Value::as_i64).unwrap_or(0) != 0;
            if names == 0 && !had_events && !nonzero {
                continue;
            }
            removed += names;
            let known_qty: i64 = match obj.get("items").and_then(Value::as_object) {
                Some(items) => items.values().map(|v| v.as_i64().unwrap_or(0).max(0)).sum(),
                None => {
                    let total = obj.get("items_count").and_then(Value::as_i64).unwrap_or(0);
                    let unknown = obj.get("unknown_count").and_then(Value::as_i64).unwrap_or(0);
                    (total - unknown).max(0)
                }
            };
            obj.insert("items_count".to_string(), json!(known_qty));
            obj.insert("unknown".to_string(), json!({}));
            obj.insert("unknown_items".to_string(), json!(0));
            obj.insert("unknown_count".to_string(), json!(0));
            if let Some(events) = obj.get_mut("event_log").and_then(Value::as_array_mut) {
                events.retain(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown"));
            }
            if !write_json(&path, &payload) {
                super::log_warn("data.sessions", &format!("Не удалось записать {}", path.display()));
            }
            cleaned.insert(name, known_qty);
        }
        for entry in self.history.iter_mut() {
            if let Some(obj) = entry.as_object_mut() {
                let file = obj.get("file").and_then(Value::as_str).unwrap_or("").to_string();
                if let Some(qty) = cleaned.get(&file) {
                    // items_count — только известные предметы: сессия только из
                    // неизвестных становится пустой и скрывается из истории/аналитики.
                    obj.insert("unknown_items".to_string(), json!(0));
                    obj.insert("items_count".to_string(), json!(*qty));
                }
            }
        }
        let history_path = self.dir.join("history.json");
        if !write_json(&history_path, &Value::Array(self.history.clone())) {
            super::log_warn("data.sessions", &format!("Не удалось записать {}", history_path.display()));
        }
        Ok(removed)
    }

    pub fn known_locations(&self) -> HashSet<String> {
        let mut found = self.read_known_locations();
        if let Some(db) = &self.db {
            found.extend(db.lock().unwrap().known_locations());
            return found;
        }
        for entry in &self.history {
            if let Some(locs) = entry.get("locations").and_then(Value::as_array) {
                for name in locs {
                    if let Some(s) = name.as_str() {
                        if !s.is_empty() && s != "Неизвестно" {
                            found.insert(s.to_string());
                        }
                    }
                }
            } else if let Some(s) = entry.get("location").and_then(Value::as_str) {
                if !s.is_empty() && s != "Неизвестно" {
                    found.insert(s.to_string());
                }
            }
        }
        found
    }

    /// Известные ники персонажей из сохранённых сессий (без «Неизвестно»).
    pub fn known_characters(&self) -> HashSet<String> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().known_characters();
        }
        let mut found = HashSet::new();
        for entry in &self.history {
            if let Some(s) = entry.get("character").and_then(Value::as_str) {
                let s = s.trim();
                if !s.is_empty() && s != "Неизвестно" {
                    found.insert(s.to_string());
                }
            }
        }
        found
    }

    fn locations_path(&self) -> PathBuf {
        self.dir.join("locations.json")
    }

    fn read_known_locations(&self) -> HashSet<String> {
        let mut found = HashSet::new();
        let data = read_json(&self.locations_path(), json!([]));
        if let Some(arr) = data.as_array() {
            for v in arr {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() && s != "Неизвестно" {
                        found.insert(s.to_string());
                    }
                }
            }
        }
        found
    }

    fn remember_locations(&mut self, payload: &Value) {
        if self.db.is_some() {
            return;
        }
        let mut names: HashSet<String> = HashSet::new();
        if let Some(stats) = payload.get("location_stats").and_then(Value::as_array) {
            for stat in stats {
                if let Some(name) = stat.get("location").and_then(Value::as_str) {
                    if !name.is_empty() && name != "Неизвестно" {
                        names.insert(name.to_string());
                    }
                }
            }
        }
        if let Some(name) = payload.get("location").and_then(Value::as_str) {
            if !name.is_empty() && name != "Неизвестно" {
                names.insert(name.to_string());
            }
        }
        if names.is_empty() {
            return;
        }
        let known = self.read_known_locations();
        if names.iter().all(|n| known.contains(n)) {
            return;
        }
        let mut all: Vec<String> = known.union(&names).cloned().collect();
        all.sort();
        write_json(&self.locations_path(), &json!(all));
    }

    fn valid_name(file_name: &str) -> bool {
        if file_name == "history.json" {
            return false;
        }
        if Path::new(file_name).file_name().map(|s| s.to_string_lossy().to_string()) != Some(file_name.to_string()) {
            return false;
        }
        file_name.starts_with("session_") && file_name.ends_with(".json")
    }

    pub fn delete_session(&mut self, file_name: &str) -> bool {
        if !Self::valid_name(file_name) {
            return false;
        }
        let mut removed = false;
        if let Some(db) = &self.db {
            removed = db.lock().unwrap().delete_session(file_name);
            let history = read_json(&self.dir.join("history.json"), json!([]));
            if let Some(arr) = history.as_array() {
                let kept: Vec<Value> = arr
                    .iter()
                    .filter(|e| e.get("file").and_then(Value::as_str) != Some(file_name))
                    .cloned()
                    .collect();
                if kept.len() != arr.len() {
                    write_json(&self.dir.join("history.json"), &Value::Array(kept));
                }
            }
        } else {
            let before = self.history.len();
            self.history.retain(|e| e.get("file").and_then(Value::as_str) != Some(file_name));
            if self.history.len() != before {
                write_json(&self.dir.join("history.json"), &Value::Array(self.history.clone()));
                removed = true;
            }
        }
        let path = self.dir.join(file_name);
        if path.exists() {
            match fs::remove_file(&path) {
                Ok(_) => removed = true,
                Err(err) => {
                    super::log_warn("data.sessions", &format!("Не удалось удалить сессию {}: {}", file_name, err));
                    return false;
                }
            }
        }
        removed
    }

    pub fn clear_history(&mut self, delete_files: bool) -> i64 {
        let mut removed = self.db.as_ref().map(|db| db.lock().unwrap().clear_history()).unwrap_or(0);
        if delete_files {
            if let Ok(rd) = fs::read_dir(&self.dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with("session_") && name.ends_with(".json") {
                        if fs::remove_file(e.path()).is_ok() {
                            removed += 1;
                        }
                    }
                }
            }
        }
        if self.db.is_none() {
            self.history.clear();
        }
        write_json(&self.dir.join("history.json"), &json!([]));
        removed
    }

    pub fn load_session(&self, file_name: &str) -> Option<Value> {
        if !Self::valid_name(file_name) {
            return None;
        }
        if let Some(db) = &self.db {
            return db.lock().unwrap().load_session(file_name);
        }
        let path = self.dir.join(file_name);
        if !path.exists() {
            return None;
        }
        read_json_opt(&path)
    }

    pub fn export_session(&self, file_name: &str, dest: Option<PathBuf>) -> Option<PathBuf> {
        let payload = self.load_session(file_name)?;
        let base = Path::new(file_name).file_name().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(file_name));
        let (mut target, from_dest) = match dest {
            Some(d) => (d, true),
            None => (self.dir.join(&base), false),
        };
        if !from_dest && target.exists() {
            let stem = target.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "session".to_string());
            target = self.dir.join(format!("{}_export.json", stem));
            let mut index = 1;
            while target.exists() {
                target = self.dir.join(format!("{}_export_{}.json", stem, index));
                index += 1;
            }
        }
        if write_json(&target, &payload) {
            Some(target)
        } else {
            None
        }
    }

    pub fn backup(&self) -> Option<PathBuf> {
        let base = self.dir.parent()?.to_path_buf();
        if let Some(db) = &self.db {
            let names = ["settings.json", "config.json", "prices.json", "aliases.json"];
            let extra: Vec<PathBuf> = names.iter().map(|n| base.join(n)).collect();
            return db.lock().unwrap().backup_zip(&base, Some(&self.dir), &extra);
        }
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let mut target = base.join(format!("loottrack-backup-{}.zip", stamp));
        let mut index = 1;
        while target.exists() {
            target = base.join(format!("loottrack-backup-{}_{}.zip", stamp, index));
            index += 1;
        }
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for name in ["settings.json", "config.json", "prices.json", "aliases.json"] {
            let path = base.join(name);
            if path.is_file() {
                entries.push((name.to_string(), fs::read(&path).unwrap_or_default()));
            }
        }
        if let Ok(rd) = fs::read_dir(&self.dir) {
            let mut names: Vec<String> = rd
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(".json"))
                .collect();
            names.sort();
            for name in names {
                entries.push((format!("sessions/{}", name), fs::read(self.dir.join(&name)).unwrap_or_default()));
            }
        }
        if let Err(err) = super::store::write_zip_stored(&target, &entries) {
            super::log_warn("data.sessions", &format!("Не удалось создать резервную копию: {}", err));
            let _ = fs::remove_file(&target);
            return None;
        }
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::parser::{Event, GoldEvent, ItemEvent, SessionStats};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_sessions_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn json_fallback_skips_empty_sessions() {
        let dir = temp_dir("json_empty");
        let mut store = SessionStore::new(dir.join("sessions"), None);
        let mut stats = SessionStats::new(None);
        assert!(store.save_nonempty(&stats.snapshot(), &stats.event_log).unwrap().is_none());
        assert!(store.history(10).is_empty());
        assert!(store.best().is_none());
        assert!(store.analytics_rows(10).is_empty());

        stats.apply(&Event::Gold(GoldEvent {
            amount: 500,
            time: "12:00:00".to_string(),
            location: "Пещеры".to_string(),
        }));
        stats.apply(&Event::Item(ItemEvent {
            name: "Шкура".to_string(),
            raw_name: "Шкура".to_string(),
            quantity: 2,
            unit_price: None,
            total: 0,
            time: "12:00:01".to_string(),
            location: "Пещеры".to_string(),
            ratio: 0.0,
        }));
        let saved = store.save_nonempty(&stats.snapshot(), &stats.event_log).unwrap();
        assert!(saved.as_ref().is_some_and(|path| path.is_file()));
        assert_eq!(store.history(10).len(), 1);
        assert!(store.best().is_some());
        assert_eq!(store.analytics_rows(10).len(), 1);
        // Текущая (ещё не завершённая) сессия в аналитику и историю неизвестных не входит.
        assert!(store.analytics_sessions().is_empty(), "текущая сессия не в аналитике");
        assert!(
            store.unknown_history().is_empty(),
            "текущая сессия не должна попадать в историю неизвестных"
        );
        store.rotate();
        let sessions = store.analytics_sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].unknown_count, 2);
        assert!(sessions[0].items.is_empty());
        let hist = store.unknown_history();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].name, "Шкура");
        assert_eq!(hist[0].qty, 2);
        assert_eq!(hist[0].sessions, 1);
        assert!(!hist[0].last_date.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_unknown_history_json_fallback_skips_exports() {
        let dir = temp_dir("clear_unknown_json");
        let store_dir = dir.join("sessions");
        fs::create_dir_all(&store_dir).unwrap();
        let payload = json!({
            "saved_at": "2026-12-01T10:00:00", "elapsed_seconds": 60,
            "gold_picked": 10, "items_value": 0, "total": 10, "per_hour": 600,
            "items_count": 3, "unknown_items": 2, "unknown_count": 3,
            "location": "Пещеры", "items": {"Морион": 1}, "unknown": {"Шкура": 2, "Кость": 1},
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100},
                {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0}
            ]
        });
        let src = store_dir.join("session_20261201_100000.json");
        fs::write(&src, payload.to_string()).unwrap();
        let export = store_dir.join("session_20261201_100000_export.json");
        let export_1 = store_dir.join("session_20261201_100000_export_1.json");
        fs::write(&export, payload.to_string()).unwrap();
        fs::write(&export_1, payload.to_string()).unwrap();
        // Сессия только из неизвестных: после очистки должна исчезнуть из истории/аналитики.
        let only_unknown = json!({
            "saved_at": "2026-11-30T10:00:00", "elapsed_seconds": 60,
            "gold_picked": 0, "items_value": 0, "total": 0, "per_hour": 0,
            "items_count": 1, "unknown_items": 1, "unknown_count": 1,
            "location": "Пещеры", "items": {}, "unknown": {"Кость": 1},
            "event_log": [
                {"type": "item_unknown", "name": "Кость", "quantity": 1, "price": null, "total": 0}
            ]
        });
        let only = store_dir.join("session_20261130_100000.json");
        fs::write(&only, only_unknown.to_string()).unwrap();
        let history = json!([
            {
                "file": "session_20261201_100000.json", "date": "2026-12-01 10:00",
                "duration_seconds": 60, "gold_picked": 10, "items_value": 0, "total": 10,
                "per_hour": 600, "items_count": 3, "unknown_items": 2, "location": "Пещеры"
            },
            {
                "file": "session_20261130_100000.json", "date": "2026-11-30 10:00",
                "duration_seconds": 60, "gold_picked": 0, "items_value": 0, "total": 0,
                "per_hour": 0, "items_count": 1, "unknown_items": 1, "location": "Пещеры"
            }
        ]);
        fs::write(store_dir.join("history.json"), history.to_string()).unwrap();
        let mut store = SessionStore::new(store_dir.clone(), None);
        assert_eq!(store.history(10).len(), 2, "до очистки в истории 2 сессии");
        assert_eq!(store.unknown_history().len(), 2, "история из JSON-фолбэка до очистки");
        let removed = store.clear_unknown_history().expect("JSON-фолбэк очистки");
        assert_eq!(removed, 3, "2 имени в первой сессии + 1 в сессии только с неизвестными");
        assert!(store.unknown_history().is_empty());
        // Сессия только из неизвестных стала пустой и скрыта из истории/аналитики.
        let hist = store.history(10);
        assert_eq!(hist.len(), 1, "в истории осталась только сессия с золотом/предметом: {hist:?}");
        assert_eq!(hist[0]["file"], json!("session_20261201_100000.json"));
        let analytics = store.analytics_sessions();
        assert_eq!(analytics.len(), 1);
        assert_eq!(analytics[0].file, "session_20261201_100000.json");
        let cleaned: Value = serde_json::from_str(&fs::read_to_string(&src).unwrap()).unwrap();
        assert_eq!(cleaned["unknown"], json!({}));
        assert_eq!(cleaned["unknown_items"], json!(0));
        assert_eq!(cleaned["unknown_count"], json!(0));
        assert_eq!(cleaned["items_count"], json!(1));
        assert!(cleaned["event_log"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown")));
        let cleaned_only: Value = serde_json::from_str(&fs::read_to_string(&only).unwrap()).unwrap();
        assert_eq!(cleaned_only["unknown"], json!({}));
        assert_eq!(cleaned_only["items_count"], json!(0));
        let saved_history: Value =
            serde_json::from_str(&fs::read_to_string(store_dir.join("history.json")).unwrap()).unwrap();
        let entry_only = saved_history
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["file"] == json!("session_20261130_100000.json"))
            .expect("запись истории");
        assert_eq!(entry_only["items_count"], json!(0));
        assert_eq!(entry_only["unknown_items"], json!(0));
        // Экспортные копии (`*_export.json`, `*_export_1.json`) не изменены.
        for path in [&export, &export_1] {
            let copy: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(
                copy["unknown"],
                json!({"Шкура": 2, "Кость": 1}),
                "{} не должен изменяться",
                path.display()
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/engine/sessions.rs =====


===== FILE: ui-rune/src/engine/profiles.rs (348 lines, 14298 bytes) =====
//! Профили серверов: реестр `profiles.json`, пути баз и сессий профилей.
//!
//! Базовый профиль (`base`, по умолчанию «Феникс») хранит данные в корне
//! `data_dir` (`loottrack.db`, `sessions/`) — существующие данные пользователя
//! не переносятся. Новые профили живут в `data_dir/profiles/<id>/`
//! (`loottrack.db`, `sessions/`). Реестр — `data_dir/profiles.json`:
//! `{ "active": "<id>", "profiles": [ { "id", "name", "created_at" } ] }`.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde_json::{json, Value};

use super::store::write_json;

pub const BASE_PROFILE_ID: &str = "base";
pub const BASE_PROFILE_NAME: &str = "Феникс";
pub const MAX_PROFILE_NAME: usize = 40;
const PROFILES_FILE: &str = "profiles.json";
const PROFILES_DIR: &str = "profiles";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

impl Profile {
    pub fn is_base(&self) -> bool {
        self.id == BASE_PROFILE_ID
    }

    pub fn to_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "created_at": self.created_at })
    }
}

#[derive(Clone, Debug)]
pub struct ProfileRegistry {
    pub data_dir: PathBuf,
    pub active: String,
    pub profiles: Vec<Profile>,
}

fn now_iso() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Допустимый id профиля: латиница/цифры/`_`/`-` (используется как имя папки).
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Проверка и нормализация имени профиля (без учёта регистра среди других).
pub fn validate_profile_name(name: &str, profiles: &[Profile], except_id: Option<&str>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("имя профиля не может быть пустым".to_string());
    }
    if name.chars().count() > MAX_PROFILE_NAME {
        return Err(format!("имя профиля длиннее {} символов", MAX_PROFILE_NAME));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("имя профиля содержит недопустимые символы".to_string());
    }
    // Сравнение без учёта регистра (Unicode, а не только ASCII — имена кириллицей).
    let lower = name.to_lowercase();
    if profiles
        .iter()
        .any(|p| Some(p.id.as_str()) != except_id && p.name.to_lowercase() == lower)
    {
        return Err(format!("профиль с именем «{}» уже есть", name));
    }
    Ok(name.to_string())
}

impl ProfileRegistry {
    /// Загружает реестр; при отсутствии/повреждении создаёт базовый профиль
    /// «Феникс» (файл на диск запишется при первом сохранении/ensure_file).
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(PROFILES_FILE);
        let raw = fs::read(&path).ok().and_then(|bytes| {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            serde_json::from_slice::<Value>(bytes).ok()
        });
        let mut profiles: Vec<Profile> = Vec::new();
        let mut active = String::new();
        if let Some(obj) = raw.as_ref().and_then(Value::as_object) {
            if let Some(a) = obj.get("active").and_then(Value::as_str) {
                active = a.to_string();
            }
            if let Some(arr) = obj.get("profiles").and_then(Value::as_array) {
                for item in arr {
                    let id = item.get("id").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    if !valid_id(&id) || name.is_empty() || name.chars().count() > MAX_PROFILE_NAME {
                        continue;
                    }
                    let lower = name.to_lowercase();
                    if profiles.iter().any(|p| p.id == id || p.name.to_lowercase() == lower) {
                        continue;
                    }
                    let created_at = item.get("created_at").and_then(Value::as_str).unwrap_or("").to_string();
                    profiles.push(Profile { id, name, created_at });
                }
            }
        }
        if !profiles.iter().any(|p| p.is_base()) {
            profiles.insert(
                0,
                Profile {
                    id: BASE_PROFILE_ID.to_string(),
                    name: BASE_PROFILE_NAME.to_string(),
                    created_at: now_iso(),
                },
            );
        }
        if active.is_empty() || !profiles.iter().any(|p| p.id == active) {
            active = BASE_PROFILE_ID.to_string();
        }
        Self { data_dir: data_dir.to_path_buf(), active, profiles }
    }

    pub fn file(&self) -> PathBuf {
        self.data_dir.join(PROFILES_FILE)
    }

    /// Создаёт `profiles.json` с базовым профилем, если файла ещё нет.
    pub fn ensure_file(&self) -> bool {
        if self.file().is_file() {
            return false;
        }
        self.save()
    }

    pub fn save(&self) -> bool {
        let value = json!({
            "active": self.active,
            "profiles": self.profiles.iter().map(Profile::to_json).collect::<Vec<_>>(),
        });
        write_json(&self.file(), &value)
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn active_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active)
            .or_else(|| self.profiles.first())
            .expect("в реестре всегда есть базовый профиль")
    }

    /// Папка данных профиля: для базового — корень data_dir, для остальных —
    /// `data_dir/profiles/<id>`.
    pub fn profile_dir(&self, id: &str) -> PathBuf {
        if id == BASE_PROFILE_ID {
            self.data_dir.clone()
        } else {
            self.data_dir.join(PROFILES_DIR).join(id)
        }
    }

    pub fn db_path(&self, id: &str) -> PathBuf {
        if id == BASE_PROFILE_ID {
            self.data_dir.join("loottrack.db")
        } else {
            self.profile_dir(id).join("loottrack.db")
        }
    }

    pub fn sessions_dir(&self, id: &str) -> PathBuf {
        if id == BASE_PROFILE_ID {
            self.data_dir.join("sessions")
        } else {
            self.profile_dir(id).join("sessions")
        }
    }

    fn new_id(&self) -> String {
        let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let mut index = 1usize;
        loop {
            let id = if index == 1 { format!("p{}", stamp) } else { format!("p{}_{}", stamp, index) };
            let dir = self.data_dir.join(PROFILES_DIR).join(&id);
            if !self.profiles.iter().any(|p| p.id == id) && !dir.exists() {
                return id;
            }
            index += 1;
        }
    }

    /// Добавляет профиль в реестр (без создания БД — это делает движок).
    pub fn create(&mut self, name: &str) -> Result<Profile, String> {
        let name = validate_profile_name(name, &self.profiles, None)?;
        let profile = Profile { id: self.new_id(), name, created_at: now_iso() };
        self.profiles.push(profile.clone());
        self.save();
        Ok(profile)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<Profile, String> {
        let name = validate_profile_name(name, &self.profiles, Some(id))?;
        let Some(profile) = self.profiles.iter_mut().find(|p| p.id == id) else {
            return Err(format!("профиль «{}» не найден", id));
        };
        profile.name = name;
        let out = profile.clone();
        self.save();
        Ok(out)
    }

    /// Удаляет профиль и его папку. Базовый и активный профили удалять нельзя.
    pub fn remove(&mut self, id: &str) -> Result<Profile, String> {
        if id == BASE_PROFILE_ID {
            return Err("базовый профиль удалить нельзя".to_string());
        }
        if id == self.active {
            return Err("нельзя удалить активный профиль — сначала переключитесь на другой".to_string());
        }
        let Some(profile) = self.profile(id).cloned() else {
            return Err(format!("профиль «{}» не найден", id));
        };
        let dir = self.profile_dir(id);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("не удалось удалить папку профиля: {}", e))?;
        }
        self.profiles.retain(|p| p.id != id);
        self.save();
        Ok(profile)
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), String> {
        if self.profile(id).is_none() {
            return Err(format!("профиль «{}» не найден", id));
        }
        self.active = id.to_string();
        self.save();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack-profiles-{}-{}-{}",
            name,
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_registry_has_base_phoenix_and_saves_file() {
        let dir = temp_dir("default");
        let reg = ProfileRegistry::load(&dir);
        assert_eq!(reg.active, "base");
        assert_eq!(reg.profiles.len(), 1);
        assert_eq!(reg.profiles[0].name, "Феникс");
        assert!(reg.profiles[0].is_base());
        assert!(!reg.file().exists());
        assert!(reg.ensure_file());
        assert!(reg.file().is_file());
        let again = ProfileRegistry::load(&dir);
        assert_eq!(again.profiles[0].name, "Феникс");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_profile_paths_stay_in_root_and_new_profiles_use_subdir() {
        let dir = temp_dir("paths");
        let mut reg = ProfileRegistry::load(&dir);
        assert_eq!(reg.db_path("base"), dir.join("loottrack.db"));
        assert_eq!(reg.sessions_dir("base"), dir.join("sessions"));
        let p = reg.create("Gelius").unwrap();
        assert!(p.id.starts_with('p'));
        assert_eq!(reg.db_path(&p.id), dir.join("profiles").join(&p.id).join("loottrack.db"));
        assert_eq!(reg.sessions_dir(&p.id), dir.join("profiles").join(&p.id).join("sessions"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_validates_names_and_uniqueness_case_insensitive() {
        let dir = temp_dir("names");
        let mut reg = ProfileRegistry::load(&dir);
        assert!(reg.create("  ").is_err());
        assert!(reg.create(&"x".repeat(MAX_PROFILE_NAME + 1)).is_err());
        assert!(reg.create("феникс").is_err(), "базовый Феникс уже есть (без учёта регистра)");
        let gel = reg.create(" Gelius ").unwrap();
        assert_eq!(gel.name, "Gelius");
        assert!(reg.create("gelius").is_err());
        assert!(reg.rename(&gel.id, "ФЕНИКС").is_err());
        assert!(reg.rename("nope", "X").is_err());
        assert!(reg.rename(BASE_PROFILE_ID, "Lumia").is_ok());
        assert!(reg.rename(BASE_PROFILE_ID, "Lumia").is_ok(), "переименование в то же имя");
        let reloaded = ProfileRegistry::load(&dir);
        assert_eq!(reloaded.profile("base").unwrap().name, "Lumia");
        assert_eq!(reloaded.active, "base");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_forbids_base_and_active_and_deletes_folder() {
        let dir = temp_dir("remove");
        let mut reg = ProfileRegistry::load(&dir);
        let gel = reg.create("Gelius").unwrap();
        let dir_path = reg.profile_dir(&gel.id);
        fs::create_dir_all(&dir_path).unwrap();
        fs::write(dir_path.join("loottrack.db"), b"x").unwrap();
        assert!(reg.remove(BASE_PROFILE_ID).unwrap_err().contains("базовый"));
        reg.set_active(&gel.id).unwrap();
        assert!(reg.remove(&gel.id).unwrap_err().contains("активный"));
        reg.set_active("base").unwrap();
        let removed = reg.remove(&gel.id).unwrap();
        assert_eq!(removed.name, "Gelius");
        assert!(!dir_path.exists());
        assert!(reg.profile(&gel.id).is_none());
        assert!(reg.remove("nope").is_err());
        assert!(reg.set_active("nope").is_err());
        let reloaded = ProfileRegistry::load(&dir);
        assert_eq!(reloaded.profiles.len(), 1);
        assert_eq!(reloaded.active, "base");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_file_falls_back_to_base_without_panicking() {
        let dir = temp_dir("broken");
        fs::write(dir.join(PROFILES_FILE), b"{not json").unwrap();
        let reg = ProfileRegistry::load(&dir);
        assert_eq!(reg.active, "base");
        assert_eq!(reg.profiles.len(), 1);
        assert_eq!(reg.profiles[0].name, "Феникс");
        let _ = fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/engine/profiles.rs =====


===== FILE: ui-rune/src/engine/slots.rs (286 lines, 15098 bytes) =====
//! Определение слотовых предметов по иконкам-«картам» перед названием в чате.
//!
//! В Royal Quest слотовая экипировка/оружие отображаются в строке чата
//! «Получен предмет: …» как 1–3 одинаковые иконки-«карты» (11×14 px, шаг 15 px)
//! перед названием; без иконок — бесслотовая вещь. Иконки ищутся по шаблону
//! (нормированная корреляция по яркости) в полосе строки, координаты которой
//! приходят из hOCR Tesseract. Сильные совпадения (≥ 0.90) считаются слотами,
//! слабые (0.78–0.90) — «неуверенное» определение (предмет уходит в
//! «Неизвестные», слоты выбираются вручную).

use std::sync::OnceLock;

use image::RgbImage;

/// Ширина иконки слота в пикселях (как на скриншотах пользователя, UI 1:1).
pub const SLOT_ICON_W: u32 = 11;
/// Высота иконки слота в пикселях.
pub const SLOT_ICON_H: u32 = 14;
/// Максимум слотов у оружия.
pub const MAX_SLOTS: i64 = 3;
/// Порог NCC для уверенного совпадения иконки (на скриншотах 0.975+).
pub const SLOT_NCC_STRONG: f32 = 0.90;
/// Нижний порог слабого совпадения (шум/текст не выше 0.65).
pub const SLOT_NCC_WEAK: f32 = 0.78;
/// Допуск центра иконки относительно центра строки текста, px.
const CENTER_TOLERANCE: i32 = 4;
/// Расширение полосы поиска вокруг bbox строки, px.
const BAND_PAD: i32 = 5;

/// Эталонная иконка слота 11×14 (RGB), вырезана из скриншота чата пользователя.
pub const SLOT_ICON_RGB: [[u8; 3]; 154] = [
    [0,0,0], [13,11,7], [17,15,10], [18,16,8], [18,16,9], [20,18,11], [20,17,10], [18,16,9], [18,15,8], [22,19,13], [6,3,0],
    [0,0,0], [21,19,11], [24,20,13], [27,23,13], [26,22,14], [26,22,14], [26,22,14], [26,22,14], [27,22,14], [24,20,12], [12,8,1],
    [0,0,0], [23,19,13], [31,26,16], [35,30,18], [37,31,20], [23,21,13], [26,21,15], [35,29,19], [36,30,20], [27,24,16], [14,9,1],
    [0,0,0], [25,21,14], [32,27,16], [36,30,19], [40,34,21], [22,20,12], [25,22,14], [38,33,20], [37,32,19], [33,27,16], [16,11,1],
    [0,0,0], [27,22,13], [32,27,17], [26,21,14], [40,36,23], [32,29,18], [33,30,18], [38,35,21], [29,25,17], [33,28,17], [19,15,3],
    [0,0,0], [25,24,12], [34,28,18], [46,41,27], [52,46,28], [39,36,21], [41,36,23], [50,45,28], [45,40,25], [34,29,19], [19,13,3],
    [0,0,0], [28,26,14], [42,36,22], [49,44,29], [51,47,29], [48,44,28], [49,45,29], [49,45,28], [46,42,27], [37,34,22], [18,13,3],
    [0,0,0], [31,26,15], [41,36,23], [27,24,13], [37,34,21], [52,47,31], [52,46,29], [32,29,17], [30,28,18], [39,35,22], [19,15,4],
    [1,0,0], [28,24,15], [38,34,22], [48,43,27], [51,47,29], [45,41,27], [46,42,25], [50,45,28], [52,45,30], [40,35,21], [19,14,2],
    [0,0,0], [28,25,14], [33,29,19], [43,39,25], [50,46,28], [41,36,23], [42,39,24], [50,45,29], [45,39,26], [36,30,19], [17,13,2],
    [0,0,0], [28,25,14], [32,26,17], [29,25,17], [42,38,23], [31,28,17], [34,31,19], [40,35,22], [27,22,14], [31,26,16], [19,13,3],
    [0,0,0], [24,19,12], [32,27,16], [35,30,19], [36,31,20], [17,15,10], [25,22,12], [38,33,20], [34,29,19], [32,25,16], [16,10,1],
    [0,0,0], [21,17,11], [30,26,15], [37,31,19], [36,30,20], [22,18,12], [27,24,15], [37,32,20], [39,32,21], [32,27,17], [15,11,1],
    [3,3,2], [27,24,15], [29,23,16], [30,25,16], [31,26,16], [28,23,15], [28,22,15], [29,23,14], [31,26,16], [26,20,12], [15,10,2],
];

/// Результат определения слотов в строке.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotMatch {
    /// Число найденных иконок (0–3).
    pub count: i64,
    /// Иконка похожа на слот, но уверенности нет (0.78 ≤ NCC < 0.90) — предмет
    /// нужно отправить в «Неизвестные» для ручного выбора слотов.
    pub uncertain: bool,
}

impl SlotMatch {
    pub fn none() -> Self {
        Self { count: 0, uncertain: false }
    }
}

struct Template {
    lum: [f32; 154],
    mean: f32,
    norm: f32,
}

#[inline]
fn lum(r: u8, g: u8, b: u8) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

fn template() -> &'static Template {
    static T: OnceLock<Template> = OnceLock::new();
    T.get_or_init(|| {
        let mut lum_arr = [0.0f32; 154];
        for (i, px) in SLOT_ICON_RGB.iter().enumerate() {
            lum_arr[i] = lum(px[0], px[1], px[2]);
        }
        let mean = lum_arr.iter().sum::<f32>() / lum_arr.len() as f32;
        let var = lum_arr.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>();
        Template { lum: lum_arr, mean, norm: var.sqrt() }
    })
}

/// NCC шаблона и участка изображения с левым верхним углом (x, y).
fn ncc_at(image: &RgbImage, x: i32, y: i32) -> f32 {
    let t = template();
    let w = image.width() as i32;
    let raw = image.as_raw();
    let mut sum = 0.0f32;
    let mut sumsq = 0.0f32;
    let mut vals = [0.0f32; 154];
    let mut k = 0usize;
    for j in 0..SLOT_ICON_H as i32 {
        let row = ((y + j) as usize) * (w as usize);
        for i in 0..SLOT_ICON_W as i32 {
            let idx = (row + (x + i) as usize) * 3;
            let v = lum(raw[idx], raw[idx + 1], raw[idx + 2]);
            vals[k] = v;
            sum += v;
            sumsq += v * v;
            k += 1;
        }
    }
    let n = vals.len() as f32;
    let mean = sum / n;
    let var = sumsq - n * mean * mean;
    if var <= 1e-4 {
        return 0.0;
    }
    let mut cov = 0.0f32;
    for (k, v) in vals.iter().enumerate() {
        cov += (v - mean) * (t.lum[k] - t.mean);
    }
    cov / (var.sqrt() * t.norm)
}

/// Ищет иконки слотов в полосе строки `rect` = (x0, y0, x1, y1) в координатах
/// исходного кадра чата. Учитываются только совпадения, центр которых лежит
/// рядом с вертикальным центром строки (соседние строки не задеваются).
pub fn detect_slot_icons(image: &RgbImage, rect: (i32, i32, i32, i32)) -> SlotMatch {
    let (w, h) = (image.width() as i32, image.height() as i32);
    if w < SLOT_ICON_W as i32 || h < SLOT_ICON_H as i32 {
        return SlotMatch::none();
    }
    let (rx0, rx1) = (rect.0.min(rect.2).max(0), rect.0.max(rect.2).min(w));
    let (ry0, ry1) = (rect.1.min(rect.3).max(0), rect.1.max(rect.3).min(h));
    if rx1 <= rx0 || ry1 <= ry0 {
        return SlotMatch::none();
    }
    let center_y = (ry0 + ry1) / 2;
    // Иконка высотой 14 px должна быть отцентрирована по строке текста:
    // перебираем y_top в пределах ±CENTER_TOLERANCE от идеального центра.
    let y_top_min = (center_y - (SLOT_ICON_H as i32) / 2 - CENTER_TOLERANCE).max(0);
    let y_top_max = (center_y - (SLOT_ICON_H as i32) / 2 + CENTER_TOLERANCE).min(h - SLOT_ICON_H as i32);
    let x_min = (rx0 - BAND_PAD).max(0);
    let x_max = (rx1 + BAND_PAD).min(w - SLOT_ICON_W as i32);
    if y_top_min > y_top_max || x_min > x_max {
        return SlotMatch::none();
    }
    let mut hits: Vec<(f32, i32, i32)> = Vec::new();
    for y in y_top_min..=y_top_max {
        // Центр иконки должен попасть в допуск относительно центра строки.
        let icon_center = y + (SLOT_ICON_H as i32) / 2;
        if (icon_center - center_y).abs() > CENTER_TOLERANCE {
            continue;
        }
        for x in x_min..=x_max {
            let score = ncc_at(image, x, y);
            if score >= SLOT_NCC_WEAK {
                hits.push((score, x, y));
            }
        }
    }
    if hits.is_empty() {
        return SlotMatch::none();
    }
    // Подавление немаксимумов: одно совпадение на иконку (окно 9×9 px; шаг
    // иконок 15 px, поэтому соседние иконки не подавляют друг друга).
    hits.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
    let mut accepted: Vec<(f32, i32, i32)> = Vec::new();
    for (score, x, y) in hits {
        if accepted.iter().all(|(_, ax, ay)| (x - *ax).abs() > 4 || (y - *ay).abs() > 4) {
            accepted.push((score, x, y));
        }
    }
    let strong: Vec<(f32, i32, i32)> = accepted.iter().copied().filter(|(s, _, _)| *s >= SLOT_NCC_STRONG).collect();
    if strong.is_empty() {
        // Слабые совпадения: иконка, возможно, есть, но уверенности нет.
        return SlotMatch { count: 0, uncertain: !accepted.is_empty() };
    }
    // Слабый хит, не покрытый сильной иконкой (после NMS он не ближе 4 px к
    // strong), — рядом есть ещё что-то похожее на слот: счёт неполный, отправляем
    // предмет в «Неизвестные» для ручного выбора слотов.
    if accepted.iter().any(|(s, _, _)| *s < SLOT_NCC_STRONG) {
        return SlotMatch { count: 0, uncertain: true };
    }
    // Группируем сильные совпадения по строкам (|dy| ≤ 3) и берём самую
    // многочисленную группу — это слоты одной строки.
    let mut best = 0usize;
    for (_, _, y0) in &strong {
        let count = strong.iter().filter(|(_, _, y)| (y - y0).abs() <= 3).count();
        if count > best {
            best = count;
        }
    }
    SlotMatch { count: (best as i64).min(MAX_SLOTS), uncertain: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> RgbImage {
        let path: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slots").join(name);
        let img = image::open(&path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display()));
        img.to_rgb8()
    }

    #[test]
    fn detects_one_slot_in_full_chat_screenshot() {
        let img = fixture("slots_chat_096dc818.png");
        // Строка «22:06:42 Получен предмет: [иконка] Боевой велингский термоблокатор»
        // (иконка x=247..257, y=234..247).
        let m = detect_slot_icons(&img, (5, 234, 560, 248));
        assert_eq!(m, SlotMatch { count: 1, uncertain: false });
        // Соседние бесслотовые строки не должны подхватывать чужую иконку.
        let above = detect_slot_icons(&img, (5, 219, 520, 232));
        assert_eq!(above, SlotMatch::none());
        let below = detect_slot_icons(&img, (5, 250, 520, 263));
        assert_eq!(below, SlotMatch::none());
    }

    #[test]
    fn detects_three_two_one_zero_on_crops() {
        let img3 = fixture("slots_chat_4eac5cfc.png");
        // «22:11:26 Получен предмет: [3 иконки] Видящий истину» (y=31..44).
        let m3 = detect_slot_icons(&img3, (5, 31, 400, 44));
        assert_eq!(m3, SlotMatch { count: 3, uncertain: false });
        // «22:11:27 Получен предмет: [1 иконка] Силовая пластина» (y=51..64).
        let m1 = detect_slot_icons(&img3, (5, 51, 400, 64));
        assert_eq!(m1, SlotMatch { count: 1, uncertain: false });
        // «22:11:19 Получен предмет: Мерцающий мох» — без иконок (y=10..23).
        let m0 = detect_slot_icons(&img3, (5, 10, 400, 23));
        assert_eq!(m0, SlotMatch::none());
    }

    #[test]
    fn blank_image_has_no_slots() {
        let img = RgbImage::from_pixel(200, 40, image::Rgb([8, 8, 8]));
        assert_eq!(detect_slot_icons(&img, (0, 10, 200, 24)), SlotMatch::none());
    }

    #[test]
    fn fixture_sizes_are_sane() {
        assert_eq!(fixture("slots_chat_4eac5cfc.png").dimensions(), (413, 72));
        assert_eq!(fixture("slots_chat_096dc818.png").dimensions(), (725, 349));
    }

    #[test]
    fn weak_match_marks_uncertain_even_beside_strong_icon() {
        let noisy_patch = |seed: u32| -> Vec<[u8; 3]> {
            let mut state = seed;
            SLOT_ICON_RGB
                .iter()
                .map(|px| {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    let n = ((state >> 16) % 19) as i32 - 9; // ±9 → NCC ~0.8
                    let ch = |v: u8| (v as i32 + n).clamp(0, 255) as u8;
                    [ch(px[0]), ch(px[1]), ch(px[2])]
                })
                .collect()
        };
        let draw = |img: &mut RgbImage, x: u32, y: u32, patch: &[[u8; 3]]| {
            for j in 0..SLOT_ICON_H {
                for i in 0..SLOT_ICON_W {
                    let px = patch[(j * SLOT_ICON_W + i) as usize];
                    img.put_pixel(x + i, y + j, image::Rgb(px));
                }
            }
        };
        let mut img = RgbImage::from_pixel(120, 40, image::Rgb([8, 8, 8]));
        draw(&mut img, 10, 12, &SLOT_ICON_RGB);
        draw(&mut img, 40, 12, &noisy_patch(7));
        // Шумная иконка: слабый матч → uncertain (в «Неизвестные»).
        assert_eq!(
            detect_slot_icons(&img, (35, 12, 100, 26)),
            SlotMatch { count: 0, uncertain: true },
            "слабый матч → uncertain"
        );
        // Сильная иконка + шумная рядом в одной полосе: счёт неполный → uncertain.
        assert_eq!(
            detect_slot_icons(&img, (5, 12, 100, 26)),
            SlotMatch { count: 0, uncertain: true },
            "weak рядом с strong → uncertain"
        );
        // Только сильная иконка — 1 слот, без uncertain.
        let mut clean = RgbImage::from_pixel(80, 40, image::Rgb([8, 8, 8]));
        draw(&mut clean, 20, 12, &SLOT_ICON_RGB);
        assert_eq!(detect_slot_icons(&clean, (10, 12, 70, 26)), SlotMatch { count: 1, uncertain: false });
    }
}
===== END FILE: ui-rune/src/engine/slots.rs =====


===== FILE: ui-rune/src/engine/picker.rs (674 lines, 30726 bytes) =====
//! Нативный Win32-выбор областей чата, локации, опыта и ника персонажа поверх
//! застывшего кадра (замена Tk `tools/select_region.py`; команда `pick_regions`).

use super::capture::CaptureConfig;

/// Возвращает Ok(()) после сохранения обеих областей в config.json,
/// Err("выбор областей отменён") при отмене/ошибке.
pub fn pick_regions(capture: &mut CaptureConfig) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::pick(capture)
    }
    #[cfg(not(windows))]
    {
        let _ = capture;
        Err("выбор областей поддерживается только на Windows".to_string())
    }
}

#[cfg(windows)]
mod imp {
    use super::super::capture::{GameWindow, Region, ScreenGrabber};
    use super::CaptureConfig;
    use std::cell::RefCell;
    use std::ffi::c_void;

    thread_local! {
        static STATE: RefCell<Option<Box<State>>> = RefCell::new(None);
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Point { x: i32, y: i32 }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect { left: i32, top: i32, right: i32, bottom: i32 }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: usize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: *mut c_void,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: *mut c_void,
        f_erase: i32,
        rc_paint: Rect,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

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

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn UnregisterClassW(name: *const u16, hinst: *mut c_void) -> i32;
        fn CreateWindowExW(
            ex_style: u32, class: *const u16, title: *const u16, style: u32,
            x: i32, y: i32, w: i32, h: i32, parent: *mut c_void, menu: *mut c_void,
            hinst: *mut c_void, param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn UpdateWindow(hwnd: *mut c_void);
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn SetFocus(hwnd: *mut c_void) -> *mut c_void;
        fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostQuitMessage(code: i32);
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn InvalidateRect(hwnd: *mut c_void, rect: *const Rect, erase: i32) -> i32;
        fn BeginPaint(hwnd: *mut c_void, ps: *mut PaintStruct) -> *mut c_void;
        fn EndPaint(hwnd: *mut c_void, ps: *const PaintStruct) -> i32;
        fn LoadCursorW(hinst: *mut c_void, name: *const u16) -> *mut c_void;
        fn FillRect(hdc: *mut c_void, rect: *const Rect, brush: *mut c_void) -> i32;
        fn DrawTextW(hdc: *mut c_void, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateSolidBrush(color: u32) -> *mut c_void;
        fn CreatePen(style: i32, width: i32, color: u32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        fn DeleteObject(obj: *mut c_void) -> i32;
        fn Rectangle(hdc: *mut c_void, l: i32, t: i32, r: i32, b: i32) -> i32;
        fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
        fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
        fn GetStockObject(i: i32) -> *mut c_void;
        fn CreateFontW(
            height: i32, width: i32, esc: i32, orient: i32, weight: i32,
            italic: u32, underline: u32, strike: u32, charset: u32, out_prec: u32,
            clip_prec: u32, quality: u32, pitch: u32, face: *const u16,
        ) -> *mut c_void;
        fn StretchDIBits(
            hdc: *mut c_void, x_dst: i32, y_dst: i32, w_dst: i32, h_dst: i32,
            x_src: i32, y_src: i32, w_src: i32, h_src: i32,
            bits: *const c_void, bmi: *const BitmapInfo, usage: u32, rop: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const SW_SHOW: i32 = 5;
    const VK_RETURN: usize = 0x0D;
    const VK_ESCAPE: usize = 0x1B;
    const VK_R: usize = 0x52;
    const DIB_RGB_COLORS: u32 = 0;
    const SRCCOPY: u32 = 0x00CC_0020;
    const DT_LEFT: u32 = 0x0000;
    const DT_CENTER: u32 = 0x0001;
    const DT_VCENTER: u32 = 0x0004;
    const DT_SINGLELINE: u32 = 0x0020;
    const DT_CALCRECT: u32 = 0x0400;
    const NULL_BRUSH: i32 = 5;

    struct State {
        w: i32,
        h: i32,
        off_x: i32,
        off_y: i32,
        client_w: i32,
        client_h: i32,
        shot_bgr: Vec<u8>,
        mode: u8, // 0 = chat, 1 = location, 2 = exp, 3 = character, 4 = done
        start: Option<(i32, i32)>,
        drag: Option<(i32, i32)>,
        rects: [Option<Region>; 4],
        hint: String,
        info: String,
        hint_visible: bool,
        close_hover: bool,
        hwnd: *mut c_void,
    }

    const CLOSE_MARGIN: i32 = 8;
    const CLOSE_SIZE: i32 = 30;

    fn close_rect(st: &State) -> Rect {
        let right = (st.w - CLOSE_MARGIN).max(CLOSE_SIZE);
        let left = (right - CLOSE_SIZE).max(0);
        Rect { left, top: CLOSE_MARGIN, right, bottom: CLOSE_MARGIN + CLOSE_SIZE }
    }

    fn in_close(st: &State, x: i32, y: i32) -> bool {
        let r = close_rect(st);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    fn hint_for_mode(mode: u8) -> &'static str {
        match mode {
            0 => "Шаг 1 из 4: выделите мышью область ЧАТА · Esc или × — отмена · R — заново",
            1 => "Шаг 2 из 4: выделите область ЛОКАЦИИ (строка с названием)",
            2 => "Шаг 3 из 4: выделите область ОПЫТА (лог боя) или Enter — пропустить",
            3 => "Шаг 4 из 4: выделите область НИКА ПЕРСОНАЖА или Enter — пропустить",
            _ => "Готово. Enter — сохранить, R — заново",
        }
    }

    /// Показать подсказку заново (после шага или по Enter). Она остаётся видимой
    /// до первого mousedown (начала выделения), поэтому движение мыши её не прячет.
    fn show_hint(st: &mut State) {
        st.hint_visible = true;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn rgb_to_bgr(shot: &image::RgbImage) -> Vec<u8> {
        let mut out = Vec::with_capacity(shot.as_raw().len());
        for px in shot.as_raw().chunks_exact(3) {
            out.push(px[2]);
            out.push(px[1]);
            out.push(px[0]);
        }
        out
    }

    fn reset_state(st: &mut State) {
        st.mode = 0;
        st.start = None;
        st.drag = None;
        st.rects = [None, None, None, None];
        st.hint = hint_for_mode(0).to_string();
        st.info.clear();
        show_hint(st);
    }

    fn handle_key(st: &mut State, vk: usize) {
        match vk {
            VK_ESCAPE => unsafe {
                DestroyWindow(st.hwnd);
            },
            VK_R => {
                reset_state(st);
                unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
            }
            VK_RETURN => {
                if st.rects[0].is_none() {
                    st.hint = "Сначала выделите область ЧАТА".to_string();
                    show_hint(st);
                    unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
                    return;
                }
                if st.rects[1].is_none() {
                    st.hint = "Теперь выделите область ЛОКАЦИИ и нажмите Enter".to_string();
                    show_hint(st);
                    unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
                    return;
                }
                // Область опыта необязательна: Enter на шаге опыта переходит к нику.
                if st.mode == 2 {
                    st.mode = 3;
                    st.hint = hint_for_mode(3).to_string();
                    show_hint(st);
                    unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
                    return;
                }
                // Область ника персонажа необязательна: Enter на шаге ника сохраняет без неё.
                DECISION.with(|d| {
                    *d.borrow_mut() = Some((st.rects[0], st.rects[1], st.rects[2], st.rects[3], (st.client_w, st.client_h)))
                });
                unsafe { DestroyWindow(st.hwnd) };
            }
            _ => {}
        }
    }

    thread_local! {
        // (chat, location, exp, character, client_size): что сохранить при Enter (решает внешний код).
        static DECISION: RefCell<Option<(Option<Region>, Option<Region>, Option<Region>, Option<Region>, (i32, i32))>> = RefCell::new(None);
        static SAVED: RefCell<bool> = RefCell::new(false);
    }

    fn draw(st: &mut State, hdc: *mut c_void) {
        unsafe {
            let bmi = BitmapInfo {
                header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: st.w,
                    bi_height: -st.h,
                    bi_planes: 1,
                    bi_bit_count: 24,
                    bi_compression: 0,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                colors: [0],
            };
            let stride = ((st.w * 3 + 3) & !3) as usize;
            // DIB 24bpp требует выравнивания строк (у нас ширина обычно кратна 4, но подстрахуемся).
            let need_pad = stride != (st.w * 3) as usize;
            if need_pad {
                let mut padded = vec![0u8; stride * st.h as usize];
                for y in 0..st.h as usize {
                    let src = y * st.w as usize * 3;
                    let dst = y * stride;
                    padded[dst..dst + st.w as usize * 3].copy_from_slice(&st.shot_bgr[src..src + st.w as usize * 3]);
                }
                StretchDIBits(hdc, 0, 0, st.w, st.h, 0, 0, st.w, st.h, padded.as_ptr() as *const c_void, &bmi, DIB_RGB_COLORS, SRCCOPY);
            } else {
                StretchDIBits(hdc, 0, 0, st.w, st.h, 0, 0, st.w, st.h, st.shot_bgr.as_ptr() as *const c_void, &bmi, DIB_RGB_COLORS, SRCCOPY);
            }
        }
        // Рамки выделенных областей: только контур, без заливки
        // (у GDI по умолчанию выбрана белая кисть, поэтому явно берём NULL_BRUSH).
        unsafe {
            let null_brush = GetStockObject(NULL_BRUSH);
            // COLORREF — 0x00BBGGRR: chat — золото #e8c25a, location — голубой #7fd1ff,
            // exp — зелёный #7ce38b, character — сиреневый #c58bff.
            let colors = [0x5AC2E8u32, 0xFFD17Fu32, 0x8BE37Cu32, 0xFF8BC5u32];
            for (i, region) in st.rects.iter().enumerate() {
                if let Some(r) = region {
                    let pen = CreatePen(0, 2, colors[i]);
                    let old_pen = SelectObject(hdc, pen);
                    let old_brush = SelectObject(hdc, null_brush);
                    let l = r.left - st.off_x;
                    let t = r.top - st.off_y;
                    let rr = r.right - st.off_x;
                    let bb = r.bottom - st.off_y;
                    Rectangle(hdc, l, t, rr, bb);
                    SelectObject(hdc, old_brush);
                    SelectObject(hdc, old_pen);
                    DeleteObject(pen);
                }
            }
            if let (Some((sx, sy)), Some((ex, ey))) = (st.start, st.drag) {
                let pen = CreatePen(0, 2, 0x5A5AF0u32); // красный #f05a5a (COLORREF BGR)
                let old_pen = SelectObject(hdc, pen);
                let old_brush = SelectObject(hdc, null_brush);
                Rectangle(hdc, sx.min(ex), sy.min(ey), sx.max(ex), sy.max(ey));
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
            }
        }
        // Подсказка — компактная плашка по центру сверху; скрывается при нажатии
        // кнопки мыши (начало выделения), чтобы не мешать разметке.
        if st.hint_visible {
            unsafe {
                let font_name = wide("Segoe UI");
                let mut font = CreateFontW(-16, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
                let old_font = SelectObject(hdc, font);
                let text_str = if st.info.is_empty() {
                    st.hint.clone()
                } else {
                    format!("{}   {}", st.hint, st.info)
                };
                let text = wide(&text_str);
                let mut measure = Rect { left: 0, top: 0, right: 0, bottom: 0 };
                DrawTextW(hdc, text.as_ptr(), -1, &mut measure, DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
                // Оставляем место справа под кнопку закрытия «×».
                let max_bar_w = (st.w - 2 * (CLOSE_MARGIN + CLOSE_SIZE + 8)).max(16);
                if measure.right - measure.left + 32 > max_bar_w {
                    // Узкое окно игры — уменьшаем шрифт, чтобы подсказка влезла целиком.
                    SelectObject(hdc, old_font);
                    DeleteObject(font);
                    font = CreateFontW(-13, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
                    SelectObject(hdc, font);
                    measure = Rect { left: 0, top: 0, right: 0, bottom: 0 };
                    DrawTextW(hdc, text.as_ptr(), -1, &mut measure, DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
                }
                let pad_x = 16;
                let pad_y = 8;
                let bar_w = (measure.right - measure.left + pad_x * 2).min(max_bar_w);
                let bar_h = (measure.bottom - measure.top + pad_y * 2).max(28);
                let left = ((st.w - bar_w) / 2).max(0);
                let top = 8;
                let bar = Rect { left, top, right: left + bar_w, bottom: top + bar_h };
                let brush = CreateSolidBrush(0x1A1514); // #14151a в BGR
                FillRect(hdc, &bar, brush);
                DeleteObject(brush);
                SetBkMode(hdc, 1);
                SetTextColor(hdc, 0xE8E8E8);
                let mut r = Rect { left: left + pad_x, top, right: left + bar_w - pad_x, bottom: top + bar_h };
                DrawTextW(hdc, text.as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(hdc, old_font);
                DeleteObject(font);
            }
        }
        // Кнопка закрытия «×» в правом верхнем углу: видна всегда, в том числе
        // когда подсказка скрыта; клик отменяет выбор (как Esc), даже если окно
        // picker'а не получило фокус клавиатуры.
        unsafe {
            let cr = close_rect(st);
            let brush = CreateSolidBrush(if st.close_hover { 0x5A5AF0 } else { 0x1C1C2A }); // hover — красный #f05a5a
            FillRect(hdc, &cr, brush);
            DeleteObject(brush);
            let pen = CreatePen(0, 2, 0x5A5AF0);
            let old_pen = SelectObject(hdc, pen);
            let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            Rectangle(hdc, cr.left, cr.top, cr.right, cr.bottom);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(pen);
            let font_name = wide("Segoe UI");
            let font = CreateFontW(-19, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
            let old_font = SelectObject(hdc, font);
            SetBkMode(hdc, 1);
            SetTextColor(hdc, if st.close_hover { 0xFFFFFF } else { 0xD7D7FF }); // #ffd7d7
            let glyph = wide("×");
            let mut r = Rect { left: cr.left, top: cr.top, right: cr.right, bottom: cr.bottom };
            DrawTextW(hdc, glyph.as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(hdc, old_font);
            DeleteObject(font);
        }
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe extern "system" fn wnd_proc(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PaintStruct {
                    hdc: std::ptr::null_mut(), f_erase: 0, rc_paint: Rect::default(),
                    f_restore: 0, f_inc_update: 0, rgb_reserved: [0; 32],
                };
                let hdc = BeginPaint(hwnd, &mut ps);
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        draw(st, hdc);
                    }
                });
                EndPaint(hwnd, &ps);
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let on_close = STATE.with(|s| {
                    s.borrow()
                        .as_deref()
                        .map(|st| in_close(st, x, y))
                        .unwrap_or(false)
                });
                if on_close {
                    // Крестик закрывает выбор областей (отмена, как Esc).
                    DestroyWindow(hwnd);
                    return 0;
                }
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        if st.mode <= 3 {
                            st.start = Some((x, y));
                            st.drag = Some((x, y));
                            st.hint_visible = false;
                            InvalidateRect(hwnd, std::ptr::null(), 0);
                        }
                    }
                });
                0
            }
            WM_MOUSEMOVE => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        if st.start.is_some() {
                            st.drag = Some((x, y));
                            InvalidateRect(hwnd, std::ptr::null(), 0);
                        } else {
                            let hover = in_close(st, x, y);
                            if hover != st.close_hover {
                                st.close_hover = hover;
                                InvalidateRect(hwnd, std::ptr::null(), 0);
                            }
                        }
                    }
                });
                0
            }
            WM_LBUTTONUP => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        if let (Some((sx, sy)), Some((ex, ey))) = (st.start.take(), st.drag.take()) {
                            let left = sx.min(ex);
                            let right = sx.max(ex);
                            let top = sy.min(ey);
                            let bottom = sy.max(ey);
                            if right - left < 12 || bottom - top < 6 {
                                st.info = "Слишком маленькая область — растяните прямоугольник".to_string();
                                show_hint(st);
                            } else if st.mode <= 3 {
                                let region = Region::new(left + st.off_x, top + st.off_y, right + st.off_x, bottom + st.off_y);
                                st.rects[st.mode as usize] = Some(region);
                                let name = ["chat", "location", "exp", "character"][st.mode as usize];
                                st.info = format!("{}: {}×{}", name, region.width(), region.height());
                                st.mode += 1;
                                st.hint = hint_for_mode(st.mode).to_string();
                                show_hint(st);
                            }
                        }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                });
                0
            }
            WM_KEYDOWN => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        handle_key(st, wp);
                    }
                });
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn pick(capture: &mut CaptureConfig) -> Result<(), String> {
        let title = capture.window_title();
        let mut window = GameWindow::new(&title);
        if !window.find(true) {
            return Err(format!("окно «{}» не найдено", title));
        }
        window.restore();
        let (client_w, client_h) = window.client_size();
        if client_w <= 0 || client_h <= 0 {
            return Err("не удалось определить размер окна игры".to_string());
        }
        let origin = window.client_origin();
        let (vs_x, vs_y, vs_w, vs_h) = ScreenGrabber::virtual_screen();
        let vis_x1 = origin.0.max(vs_x);
        let vis_y1 = origin.1.max(vs_y);
        let vis_x2 = (origin.0 + client_w).min(vs_x + vs_w);
        let vis_y2 = (origin.1 + client_h).min(vs_y + vs_h);
        if vis_x2 <= vis_x1 || vis_y2 <= vis_y1 {
            return Err("окно игры полностью за пределами экрана".to_string());
        }
        let off_x = vis_x1 - origin.0;
        let off_y = vis_y1 - origin.1;
        let vis_w = vis_x2 - vis_x1;
        let vis_h = vis_y2 - vis_y1;
        let mut grabber = ScreenGrabber::new();
        let shot = grabber.grab(vis_x1, vis_y1, vis_w, vis_h).ok_or_else(|| "не удалось сделать снимок окна".to_string())?;
        grabber.close();
        let shot_bgr = rgb_to_bgr(&shot);

        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let class_name = wide("LootTrackRegionPicker");
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0x0020, // CS_DROPSHADOW? нет: 0; используем 0x0003 CS_HREDRAW|CS_VREDRAW
                lpfn_wnd_proc: wnd_proc as unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize as usize,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: std::ptr::null_mut(),
                h_cursor: LoadCursorW(std::ptr::null_mut(), 32515 as *const u16),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: std::ptr::null_mut(),
            };
            let wc = WndClassExW { style: 0x0003, ..wc };
            STATE.with(|s| {
                *s.borrow_mut() = Some(Box::new(State {
                    w: vis_w, h: vis_h, off_x, off_y, client_w, client_h, shot_bgr,
                    mode: 0, start: None, drag: None, rects: [None, None, None, None],
                    hint: String::new(), info: String::new(),
                    hint_visible: false,
                    close_hover: false,
                    hwnd: std::ptr::null_mut(),
                }));
                if let Some(st) = s.borrow_mut().as_deref_mut() {
                    reset_state(st);
                }
            });
            DECISION.with(|d| *d.borrow_mut() = None);
            let _ = RegisterClassExW(&wc);
            let win_title = wide("LootTrack — выбор областей");
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                win_title.as_ptr(),
                WS_POPUP | WS_VISIBLE,
                vis_x1, vis_y1, vis_w, vis_h,
                std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                STATE.with(|s| { *s.borrow_mut() = None; });
                return Err("не удалось создать окно выбора областей".to_string());
            }
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_deref_mut() {
                    st.hwnd = hwnd;
                }
            });
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnregisterClassW(class_name.as_ptr(), hinst);
        }
        STATE.with(|s| { *s.borrow_mut() = None; });
        let decision = DECISION.with(|d| d.borrow_mut().take());
        if let Some((chat, location, exp, character, (cw, ch))) = decision {
            if capture.set_regions(chat, location, exp, character, (cw, ch)) {
                Ok(())
            } else {
                Err("не удалось записать config.json — проверьте права на папку".to_string())
            }
        } else {
            Err("выбор областей отменён".to_string())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn hints_describe_every_step() {
            let chat = hint_for_mode(0);
            assert!(chat.contains("Шаг 1 из 4"), "на первом шаге нужна подсказка: {}", chat);
            assert!(chat.contains("ЧАТА") && chat.contains("Esc") && chat.contains("×") && chat.contains("R"));
            let location = hint_for_mode(1);
            assert!(location.contains("Шаг 2 из 4") && location.contains("ЛОКАЦИИ"));
            let exp = hint_for_mode(2);
            assert!(exp.contains("Шаг 3 из 4") && exp.contains("ОПЫТА") && exp.contains("Enter"));
            let character = hint_for_mode(3);
            assert!(character.contains("Шаг 4 из 4") && character.contains("НИКА") && character.contains("Enter"));
            let done = hint_for_mode(4);
            assert!(done.contains("Enter") && done.contains("сохранить"));
        }

        #[test]
        fn close_button_is_in_top_right_corner() {
            let st = State {
                w: 800, h: 400, off_x: 0, off_y: 0, client_w: 800, client_h: 400,
                shot_bgr: Vec::new(), mode: 0, start: None, drag: None, rects: [None, None, None, None],
                hint: String::new(), info: String::new(), hint_visible: true,
                close_hover: false, hwnd: std::ptr::null_mut(),
            };
            let r = close_rect(&st);
            assert_eq!((r.left, r.top, r.right, r.bottom), (762, 8, 792, 38));
            assert!(in_close(&st, 777, 23));
            assert!(!in_close(&st, 761, 23));
            assert!(!in_close(&st, 777, 39));
            assert!(!in_close(&st, 500, 200));
        }
    }
}
===== END FILE: ui-rune/src/engine/picker.rs =====
