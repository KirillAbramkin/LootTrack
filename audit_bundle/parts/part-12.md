<!-- LootTrack audit bundle: ЧАСТЬ 12 из 15. Не отвечай, пока не получишь все части и промт. -->


===== FILE: loottrack/ui/widgets.py (391 lines, 15054 bytes) =====
"""Переиспользуемые элементы интерфейса.

Правила, которым следуют все виджеты отсюда:
  * размер задаёт контейнер, а не содержимое — длинный текст обрезается;
  * вёрстка на grid с явными весами, pack только для одномерных рядов;
  * любой интерактивный элемент выше 24px по умолчанию.
"""

from __future__ import annotations

import tkinter as tk
from tkinter import ttk

import customtkinter as ctk

from ..log import get_logger
from . import theme

log = get_logger("ui.widgets")

_styles_ready = False

GOLD_FORMS = ("голд", "голда", "голды")
ELLIPSIS = "…"
# Средняя ширина символа относительно кегля для Segoe UI.
CHAR_W_RATIO = 0.62


def register_styles(force: bool = False) -> None:
    """Регистрирует стили ttk. force=True — применить заново после смены
    масштаба шрифта (ради новой высоты строк в таблицах)."""
    global _styles_ready
    if _styles_ready and not force:
        return
    _styles_ready = True
    style = ttk.Style()
    style.theme_use("clam")
    style.configure(
        "Loot.Treeview",
        background=theme.col("panel_deep"),
        fieldbackground=theme.col("panel_deep"),
        foreground=theme.col("text"),
        rowheight=theme.px("row"),
        borderwidth=0,
        relief="flat",
        font=theme.font(theme.role("body")),
    )
    style.configure(
        "Loot.Treeview.Heading",
        background=theme.col("panel"),
        foreground=theme.col("text_dim"),
        relief="flat",
        borderwidth=0,
        font=theme.font(theme.role("small"), "bold"),
    )
    style.map(
        "Loot.Treeview",
        background=[("selected", theme.col("menu_active"))],
        foreground=[("selected", theme.col("gold_soft"))],
    )
    style.map(
        "Loot.Treeview.Heading",
        background=[("active", theme.col("panel_alt"))],
        foreground=[("active", theme.col("gold_soft"))],
    )
    style.configure(
        "Loot.Vertical.TScrollbar",
        background=theme.col("border"),
        troughcolor=theme.col("panel_deep"),
        arrowcolor=theme.col("text_dim"),
        borderwidth=0,
        relief="flat",
    )


# --- Форматирование --------------------------------------------------------

def format_gold(value: float | int, suffix: bool = True) -> str:
    text = f"{value:,.0f}".replace(",", " ")
    return f"{text} {decline_gold(value)}" if suffix else text


def decline_gold(value: float | int) -> str:
    number = int(abs(value))
    if number % 100 in range(11, 15):
        return GOLD_FORMS[2]
    last = number % 10
    if last == 1:
        return GOLD_FORMS[0]
    if 2 <= last <= 4:
        return GOLD_FORMS[1]
    return GOLD_FORMS[2]


def format_duration(seconds: int) -> str:
    seconds = max(0, int(seconds or 0))
    hours, rest = divmod(seconds, 3600)
    minutes, secs = divmod(rest, 60)
    if hours:
        return f"{hours}ч {minutes:02d}м"
    if minutes:
        return f"{minutes}м {secs:02d}с"
    return f"{secs}с"


def format_eta(seconds: float) -> str:
    if seconds <= 0 or seconds != seconds:
        return "--"
    if seconds > 86400:
        return "долго"
    return format_duration(int(seconds))


def clip(text: str, limit: int) -> str:
    """Обрезает строку с многоточием, чтобы окно не росло от данных."""
    text = str(text)
    return text if len(text) <= limit else text[: max(0, limit - 1)] + ELLIPSIS


def text_width(text: str, size: int) -> int:
    """Оценка ширины текста в пикселях для текущего шрифта."""
    return len(str(text)) * size * CHAR_W_RATIO


def fit(text: str, width_px: int, size: int | None = None) -> str:
    """Обрезает текст так, чтобы он поместился в колонку заданной ширины.

    Точная метрика шрифта неизвестна заранее, поэтому берётся запас.
    """
    size = size or max(8, round(theme.role("row") * theme.FONT_SCALE))
    limit = max(4, int((width_px - 4) / (size * CHAR_W_RATIO)))
    return clip(text, limit)


# --- Поверхности -----------------------------------------------------------

class Panel(ctk.CTkFrame):
    """Карточка с мягкой рамкой."""

    def __init__(self, master, **kwargs):
        super().__init__(
            master,
            fg_color=kwargs.pop("fg_color", theme.col("panel")),
            corner_radius=kwargs.pop("corner_radius", theme.R),
            border_width=kwargs.pop("border_width", 0),
            border_color=kwargs.pop("border_color", theme.col("border")),
            **kwargs,
        )


class Section(ctk.CTkFrame):
    """Панель с золотой рамкой, как в игре."""

    def __init__(self, master, **kwargs):
        super().__init__(
            master,
            fg_color="transparent",
            corner_radius=theme.R,
            border_width=2,
            border_color=theme.col("parchment_border"),
        )
        self.body = ctk.CTkFrame(self, fg_color=theme.col("parchment"), corner_radius=2)
        self.body.pack(fill="both", expand=True, padx=3, pady=3)


# --- Элементы управления ---------------------------------------------------

class Tooltip:
    """Подсказка при наведении. Обязательна для кнопок без подписи."""

    DELAY = 450

    def __init__(self, widget, text: str, delay: int = DELAY):
        self.widget = widget
        self.text = text
        self.delay = delay
        self._after: str | None = None
        self._win: tk.Toplevel | None = None
        widget.bind("<Enter>", self._schedule, add="+")
        widget.bind("<Leave>", self._hide, add="+")
        # <Destroy> гасит подсказку при пересборке HUD: Toplevel не является
        # дочерним виджетом контейнера, поэтому _clear() его не убирает.
        widget.bind("<Destroy>", self._hide, add="+")
        widget.bind("<ButtonPress>", self._hide, add="+")

    def _schedule(self, _event=None) -> None:
        self._cancel()
        if self.text:
            self._after = self.widget.after(self.delay, self._show)

    def _cancel(self) -> None:
        if self._after is not None:
            try:
                self.widget.after_cancel(self._after)
            except tk.TclError:
                pass
            self._after = None

    def _show(self) -> None:
        self._after = None
        if self._win is not None or not self.text:
            return
        try:
            win = tk.Toplevel(self.widget)
            win.withdraw()
            win.overrideredirect(True)
            win.attributes("-topmost", True)
            frame = ctk.CTkFrame(
                win,
                fg_color=theme.resolve("panel_alt"),
                corner_radius=theme.RADIUS["sm"],
                border_width=1,
                border_color=theme.resolve("border"),
            )
            frame.pack()
            ctk.CTkLabel(
                frame,
                text=self.text,
                text_color=theme.resolve("text"),
                font=theme.font(theme.role("small")),
            ).pack(padx=6, pady=3)
            win.update_idletasks()
            width, height = win.winfo_reqwidth(), win.winfo_reqheight()
            x = self.widget.winfo_rootx() + self.widget.winfo_width() // 2 - width // 2
            y = self.widget.winfo_rooty() + self.widget.winfo_height() + 4
            x = max(4, min(x, self.widget.winfo_screenwidth() - width - 4))
            win.geometry(f"{width}x{height}+{x}+{y}")
            win.deiconify()
            self._win = win
        except tk.TclError:
            self._win = None

    def _hide(self, _event=None) -> None:
        self._cancel()
        if self._win is not None:
            try:
                self._win.destroy()
            except tk.TclError:
                pass
            self._win = None


class Button(ctk.CTkButton):
    """Кнопка с едиными состояниями. kind: normal | accent | danger | ghost.

    Цвета в KINDS заданы именами палитры; наружу уходят готовые hex.

    tip — текст подсказки для кнопок без подписи, icon=True — весь текст
    является иконкой, поэтому берётся шрифт theme.ICON_FONT.
    """

    KINDS = {
        "normal": ("panel_alt", "panel_hover", "text", None),
        "accent": ("gold", "gold_hover", "text_on_accent", None),
        "danger": ("danger_deep", "danger_deep_hover", "text", None),
        "ghost": ("transparent", "panel_hover", "text_dim", "border"),
    }

    def __init__(self, master, text: str, command=None, kind: str = "normal",
                 tip: str = "", icon: bool = False, **kwargs):
        fg, hover, text_color, border = self.KINDS.get(kind, self.KINDS["normal"])
        tip = kwargs.pop("tip", tip)
        icon = kwargs.pop("icon", icon)
        default_font = theme.icon_font(theme.role("row")) if icon else theme.font(theme.role("row"))
        super().__init__(
            master,
            text=text,
            command=command,
            fg_color=theme.resolve(kwargs.pop("fg_color", fg)),
            hover_color=theme.resolve(kwargs.pop("hover_color", hover)),
            text_color=theme.resolve(kwargs.pop("text_color", text_color)),
            corner_radius=kwargs.pop("corner_radius", theme.RADIUS["sm"]),
            border_width=kwargs.pop("border_width", theme.BORDER if border else 0),
            border_color=theme.resolve(kwargs.pop("border_color", "border")),
            font=kwargs.pop("font", default_font),
            height=kwargs.pop("height", theme.px("control")),
            **kwargs,
        )
        self._tooltip = Tooltip(self, tip) if tip else None


class Switch(ctk.CTkSwitch):
    """Переключатель единого вида."""

    def __init__(self, master, text: str = "", **kwargs):
        super().__init__(
            master,
            text=text,
            text_color=theme.resolve(kwargs.pop("text_color", "text")),
            font=kwargs.pop("font", theme.font(theme.role("row"))),
            progress_color=theme.resolve(kwargs.pop("progress_color", "gold")),
            button_color=theme.resolve(kwargs.pop("button_color", "gold_soft")),
            fg_color=theme.resolve(kwargs.pop("fg_color", "panel_deep")),
            **kwargs,
        )


class Tree(ttk.Treeview):
    """Таблица с фиксированными колонками."""

    def __init__(self, master, columns: list[tuple[str, str, int]], height: int = 10, **kwargs):
        register_styles()
        anchor = kwargs.pop("anchor", "w")
        names = [c[0] for c in columns]
        super().__init__(
            master,
            columns=names,
            show="headings",
            height=kwargs.pop("height", height),
            style="Loot.Treeview",
            selectmode=kwargs.pop("selectmode", "browse"),
            **kwargs,
        )
        for key, title, width in columns:
            self.heading(key, text=title, anchor=anchor)
            self.column(key, width=width, anchor=anchor, stretch=False, minwidth=40)
        self.tag_configure("odd", background=theme.col("row_alt"))
        self.tag_configure("even", background=theme.col("panel_deep"))

    def fill(self, rows: list[tuple], columns: list[str] | None = None) -> None:
        self.delete(*self.get_children())
        names = columns or self["columns"]
        for index, row in enumerate(rows):
            values = [row[c] for c in names] if isinstance(row, dict) else list(row)
            self.insert("", "end", values=values, tags=("odd" if index % 2 else "even",))


class Scroll(ctk.CTkScrollableFrame):
    """Прокручиваемая область единого вида."""

    def __init__(self, master, **kwargs):
        kwargs.setdefault("fg_color", "transparent")
        kwargs.setdefault("corner_radius", theme.RADIUS["sm"])
        kwargs.setdefault("scrollbar_button_color", theme.col("border"))
        kwargs.setdefault("scrollbar_button_hover_color", theme.col("gold"))
        super().__init__(master, **kwargs)



class Row(ctk.CTkFrame):
    """Строка «подпись — значение» с фиксированными долями ширины.

    Длинное значение обрезается, поэтому ширина строки не зависит от данных.
    """

    def __init__(
        self,
        master,
        caption: str,
        value: str = "-",
        label_w: int = theme.HUD_ROW_LABEL_W,
        value_w: int = theme.HUD_ROW_VALUE_W,
        **kwargs,
    ):
        super().__init__(master, fg_color="transparent", **kwargs)
        self._value_w = value_w
        self.caption = ctk.CTkLabel(
            self,
            text=fit(caption, label_w),
            text_color=theme.col("text_dim"),
            font=theme.font(theme.role("row")),
            width=label_w,
            anchor="w",
        )
        self.caption.grid(row=0, column=0, sticky="w")
        self.value_label = ctk.CTkLabel(
            self,
            text=fit(value, value_w),
            text_color=theme.col("text"),
            font=theme.font(theme.role("row"), "bold"),
            width=value_w,
            anchor="e",
        )
        self.value_label.grid(row=0, column=1, sticky="e")
        self.grid_columnconfigure(1, weight=1)

    def set(self, text: str, color: str | None = None) -> None:
        self.value_label.configure(text=fit(text, self._value_w))
        if color:
            self.value_label.configure(text_color=color)


def center_on(win: tk.Misc, master: tk.Misc, width: int, height: int) -> None:
    try:
        master_x = master.winfo_rootx() + master.winfo_width() // 2
        master_y = master.winfo_rooty() + master.winfo_height() // 2
    except tk.TclError:
        master_x, master_y = win.winfo_screenwidth() // 2, win.winfo_screenheight() // 2
    x = max(0, master_x - width // 2)
    y = max(0, master_y - height // 2)
    win.geometry(f"{width}x{height}+{x}+{y}")
===== END FILE: loottrack/ui/widgets.py =====


===== FILE: ui-rune/tests/engine_parity.rs (1564 lines, 76824 bytes) =====
//! Parity-тесты движка против golden-фикстур Python-эталона.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use regex::Regex;
use serde_json::{json, Map, Value};

use loottrack_ui::engine::alerts::{AlertBook, ANIMATIONS, NO_SOUND};
use loottrack_ui::engine::audio::NullAudio;
use loottrack_ui::engine::commands::CommandError;
use loottrack_ui::engine::exp::ExpParser;
use loottrack_ui::engine::ocr::{
    normalize_workers, preprocess_for_chat, select_workers, split_bands, OcrEngine, WorkersSetting,
};
use loottrack_ui::engine::parser::{
    ChatParser, Event, GoldEvent, ItemEvent, SessionStats,
};
use loottrack_ui::engine::store::{CardBook, MonsterBook, Paths, PriceBook, Settings};
use loottrack_ui::engine::Engine;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("engine")
}

fn project_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn load_fixture(name: &str) -> Value {
    let path = fixtures_dir().join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("нет фикстуры {}: {}", path.display(), e));
    serde_json::from_str(&text).expect("битый JSON фикстуры")
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("loottrack_parity_{}_{}_{}_{}", tag, std::process::id(), nanos, n));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if std::env::var_os("KEEP_PARITY_TMP").is_some() {
            eprintln!("KEEP_PARITY_TMP: {}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn normalize_value(v: &Value, tmp: &str) -> Value {
    match v {
        Value::String(s) => {
            let mut text = s.replace(tmp, "<TMP>");
            let re = Regex::new(r"loottrack-backup-\d{8}-\d{6}(_\d+)?\.zip").unwrap();
            text = re.replace_all(&text, "loottrack-backup-<STAMP>.zip").to_string();
            Value::String(text)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(|x| normalize_value(x, tmp)).collect()),
        Value::Object(obj) => {
            let mut out = Map::new();
            for (k, x) in obj {
                out.insert(k.clone(), normalize_value(x, tmp));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn make_cards_db(path: &Path, cards: &[Value]) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS cards (name TEXT PRIMARY KEY, signs INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS item_types (name TEXT PRIMARY KEY, type TEXT, subtype TEXT);",
    )
    .unwrap();
    for c in cards {
        let name = c[0].as_str().unwrap();
        let signs = c[1].as_i64().unwrap_or(0);
        conn.execute("INSERT OR REPLACE INTO cards(name, signs) VALUES(?1, ?2)", rusqlite::params![name, signs]).unwrap();
    }
}

fn make_monsters_db(path: &Path, names: &[String]) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS monsters (name TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);",
    )
    .unwrap();
    for name in names {
        conn.execute("INSERT OR REPLACE INTO monsters(name) VALUES(?1)", rusqlite::params![name]).unwrap();
    }
    conn.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES('monsters_total', ?1)",
        rusqlite::params![names.len().to_string()],
    )
    .unwrap();
}

fn parser_event_value(ev: &Event) -> Value {
    match ev {
        Event::Item(e) => json!({
            "kind": "item",
            "name": e.name,
            "raw_name": e.raw_name,
            "quantity": e.quantity,
            "price": e.unit_price,
            "total": e.total,
            "time": e.time,
            "location": e.location,
            "ratio": round3(e.ratio),
        }),
        Event::Gold(e) => json!({
            "kind": "gold", "amount": e.amount, "time": e.time, "location": e.location,
        }),
    }
}

// ---------------------------------------------------------------------------
// 1. Парсер
// ---------------------------------------------------------------------------

#[test]
fn parity_parser_cases() {
    let fixture = load_fixture("parser_cases.json");
    let cases = fixture["cases"].as_array().unwrap();
    let mut failures: Vec<String> = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let dir = TempDir::new("parser");
        let setup = &case["setup"];
        fs::write(dir.0.join("prices.json"), serde_json::to_string(&setup["prices"]).unwrap()).unwrap();
        fs::write(dir.0.join("aliases.json"), serde_json::to_string(&setup["aliases"]).unwrap()).unwrap();
        let cards = setup["cards"].as_array().cloned().unwrap_or_default();
        let card_book = if cards.is_empty() {
            None
        } else {
            make_cards_db(&dir.0.join("cards.db"), &cards);
            Some(CardBook::load(&dir.0.join("cards.db")))
        };
        let mut book = PriceBook::new(
            dir.0.join("prices.json"),
            dir.0.join("aliases.json"),
            setup["threshold"].as_f64().unwrap_or(0.82),
            None,
            card_book,
            setup["sign_price"].as_i64().unwrap_or(50000),
        );
        let mut parser = ChatParser::new();
        let clock = case["clock"].as_str().unwrap_or("2026-01-01T12:35:00");
        let time_part = clock.split('T').nth(1).unwrap_or("12:35:00");
        let parts: Vec<u32> = time_part.split(':').map(|p| p.parse().unwrap_or(0)).collect();
        parser.clock_override = Some((parts[0], parts[1], parts[2]));

        let steps = case["steps"].as_array().unwrap();
        let expected = case["expected"].as_array().unwrap();
        for (step, exp) in steps.iter().zip(expected.iter()) {
            let op = step["op"].as_str().unwrap();
            match op {
                "parse_frame" => {
                    let lines: Vec<String> = step["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                    let location = step["location"].as_str().unwrap_or("Локация");
                    let events = parser.parse_frame(&lines, location, &mut book);
                    let actual: Vec<Value> = events.iter().map(parser_event_value).collect();
                    let expected_events = exp["events"].as_array().cloned().unwrap_or_default();
                    if actual != expected_events {
                        failures.push(format!(
                            "[{}] events mismatch\n  actual:   {}\n  expected: {}",
                            name,
                            serde_json::to_string(&actual).unwrap(),
                            serde_json::to_string(&expected_events).unwrap()
                        ));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "prime" => {
                    let lines: Vec<String> = step["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                    let n = parser.prime(&lines, &mut book);
                    if n != exp["count"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime count {} != {}", name, n, exp["count"]));
                    }
                }
                "reset" => {
                    parser.reset();
                }
                other => panic!("неизвестный шаг {}", other),
            }
        }
    }
    assert!(failures.is_empty(), "parser parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 1b. Парсер опыта/убийств
// ---------------------------------------------------------------------------

#[test]
fn parity_exp_cases() {
    let fixture = load_fixture("exp_cases.json");
    let cases = fixture["cases"].as_array().unwrap();
    let mut failures: Vec<String> = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut parser = ExpParser::new();
        let clock = case["clock"].as_str().unwrap_or("12:00:00");
        let parts: Vec<u32> = clock.split(':').map(|p| p.parse().unwrap_or(0)).collect();
        parser.clock_override = Some((parts[0], parts[1], parts[2]));
        let steps = case["steps"].as_array().unwrap();
        let expected = case["expected"].as_array().unwrap();
        for (step, exp) in steps.iter().zip(expected.iter()) {
            match step["op"].as_str().unwrap() {
                "parse_frame" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let events = parser.parse_frame(&lines);
                    let actual: Vec<Value> = events
                        .iter()
                        .map(|e| json!({"monster": e.monster, "exp": e.exp, "time": e.time}))
                        .collect();
                    let expected_events = exp["events"].as_array().cloned().unwrap_or_default();
                    if actual != expected_events {
                        failures.push(format!(
                            "[{}] events mismatch\n  actual:   {}\n  expected: {}",
                            name,
                            serde_json::to_string(&actual).unwrap(),
                            serde_json::to_string(&expected_events).unwrap()
                        ));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "prime" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let n = parser.prime(&lines);
                    if n != exp["count"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime count {} != {}", name, n, exp["count"]));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "reset" => parser.reset(),
                other => panic!("неизвестный шаг {}", other),
            }
        }
    }
    assert!(failures.is_empty(), "exp parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 1c. Справочник имён монстров (monsters.db)
// ---------------------------------------------------------------------------

#[test]
fn parity_monster_cases() {
    let fixture = load_fixture("monster_cases.json");
    let names: Vec<String> = fixture["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let threshold = fixture["threshold"].as_f64().unwrap_or(0.82);
    let dir = TempDir::new("monsters");
    let db_path = dir.0.join("monsters.db");
    make_monsters_db(&db_path, &names);
    let mut book = MonsterBook::load(db_path.clone(), threshold);
    let mut failures: Vec<String> = Vec::new();
    for case in fixture["resolves"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let actual = book.resolve(q);
        let expected = case["expected"].as_str().unwrap();
        if actual != expected {
            failures.push(format!("[resolve] {:?}: {:?} != {:?}", q, actual, expected));
        }
    }
    for case in fixture["threshold_cases"].as_array().unwrap() {
        let th = case["threshold"].as_f64().unwrap();
        book.set_threshold(th);
        for item in case["resolves"].as_array().unwrap() {
            let q = item["query"].as_str().unwrap();
            let actual = book.resolve(q);
            let expected = item["expected"].as_str().unwrap();
            if actual != expected {
                failures.push(format!("[resolve @{}] {:?}: {:?} != {:?}", th, q, actual, expected));
            }
        }
    }
    for case in fixture["parser_cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let th = case["threshold"].as_f64().unwrap_or(0.82);
        let mut parser = ExpParser::new().with_monsters(MonsterBook::load(db_path.clone(), th));
        let clock = case["clock"].as_str().unwrap_or("20:40:00");
        let parts: Vec<u32> = clock.split(':').map(|p| p.parse().unwrap_or(0)).collect();
        parser.clock_override = Some((parts[0], parts[1], parts[2]));
        let steps = case["steps"].as_array().unwrap();
        let expected = case["expected"].as_array().unwrap();
        for (step, exp) in steps.iter().zip(expected.iter()) {
            match step["op"].as_str().unwrap() {
                "parse_frame" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let events = parser.parse_frame(&lines);
                    let actual: Vec<Value> = events
                        .iter()
                        .map(|e| json!({"monster": e.monster, "exp": e.exp, "time": e.time}))
                        .collect();
                    let expected_events = exp["events"].as_array().cloned().unwrap_or_default();
                    if actual != expected_events {
                        failures.push(format!(
                            "[{}] events mismatch\n  actual:   {}\n  expected: {}",
                            name,
                            serde_json::to_string(&actual).unwrap(),
                            serde_json::to_string(&expected_events).unwrap()
                        ));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "prime" => {
                    let lines: Vec<String> = step["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect();
                    let n = parser.prime(&lines);
                    if n != exp["count"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime count {} != {}", name, n, exp["count"]));
                    }
                    if parser.dropped != exp["dropped"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime dropped {} != {}", name, parser.dropped, exp["dropped"]));
                    }
                    if parser.duplicates != exp["duplicates"].as_u64().unwrap_or(0) as usize {
                        failures.push(format!("[{}] prime duplicates {} != {}", name, parser.duplicates, exp["duplicates"]));
                    }
                }
                "reset" => parser.reset(),
                "set_threshold" => {
                    let t = step["threshold"].as_f64().unwrap();
                    parser.set_monster_threshold(t);
                    if let Some(exp_th) = exp["threshold"].as_f64() {
                        let actual_th = parser.monster_book().map(|b| b.threshold).unwrap_or(0.0);
                        if actual_th != exp_th {
                            failures.push(format!("[{}] threshold {} != {}", name, actual_th, exp_th));
                        }
                    }
                }
                other => panic!("неизвестный шаг {}", other),
            }
        }
    }
    assert!(failures.is_empty(), "monster parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 2. Цены/алиасы/карты
// ---------------------------------------------------------------------------

#[test]
fn parity_prices_cases() {
    let fixture = load_fixture("prices_cases.json");
    let dir = TempDir::new("prices");
    let cards = fixture["cards"].as_array().cloned().unwrap_or_default();
    make_cards_db(&dir.0.join("cards.db"), &cards);
    let card_book = CardBook::load(&dir.0.join("cards.db"));
    fs::write(dir.0.join("prices.json"), serde_json::to_string(&fixture["prices"]).unwrap()).unwrap();
    fs::write(dir.0.join("aliases.json"), "{}").unwrap();
    let mut book = PriceBook::new(
        dir.0.join("prices.json"),
        dir.0.join("aliases.json"),
        fixture["threshold"].as_f64().unwrap_or(0.82),
        None,
        Some(card_book),
        fixture["sign_price"].as_i64().unwrap_or(50000),
    );
    let mut failures: Vec<String> = Vec::new();
    for case in fixture["resolves"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let m = book.resolve(q);
        let actual = json!({
            "canonical": m.canonical,
            "price": m.price,
            "ratio": round3(m.ratio),
            "source": m.source,
            "found": m.found(),
        });
        let expected = json!({
            "canonical": case["canonical"],
            "price": case["price"],
            "ratio": round3(case["ratio"].as_f64().unwrap_or(0.0)),
            "source": case["source"],
            "found": case["found"],
        });
        if actual != expected {
            failures.push(format!("resolve {:?}: actual {} expected {}", q, actual, expected));
        }
    }
    for case in fixture["price_of"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let actual = json!(book.price_of(q));
        if actual != case["price"] {
            failures.push(format!("price_of {:?}: {} != {}", q, actual, case["price"]));
        }
    }
    for case in fixture["searches"].as_array().unwrap() {
        let q = case["query"].as_str().unwrap();
        let actual: Vec<Value> = book.search(q, 1000).into_iter().map(|(n, p)| json!([n, p])).collect();
        let expected = case["items"].as_array().cloned().unwrap_or_default();
        if actual != expected {
            failures.push(format!("search {:?}: actual {} expected {}", q, serde_json::to_string(&actual).unwrap(), serde_json::to_string(&expected).unwrap()));
        }
    }
    assert!(failures.is_empty(), "prices parity failures:\n{}", failures.join("\n"));
}

// ---------------------------------------------------------------------------
// 3. Алерты и звуки
// ---------------------------------------------------------------------------

#[test]
fn parity_alerts_cases() {
    let fixture = load_fixture("alerts_cases.json");
    let dir = TempDir::new("alerts");
    let sounds = dir.0.join("sounds");
    fs::create_dir_all(sounds.join("sub")).unwrap();
    for name in ["game.mp3", "win.wav", "note.ogg", "readme.txt"] {
        fs::write(sounds.join(name), b"x").unwrap();
    }
    let settings_path = dir.0.join("settings.json");
    fs::write(&settings_path, json!({"alerts": {"tiers": fixture["tiers_raw"]}}).to_string()).unwrap();
    let mut settings = Settings::load(settings_path);
    let mut alerts = AlertBook::from_settings(&settings, sounds.clone());
    assert_eq!(json!(alerts.available_sounds()), fixture["available_sounds"]);
    for case in fixture["checks"].as_array().unwrap() {
        let total = case["total"].as_i64().unwrap();
        let tier = alerts.check(total);
        let actual = match tier {
            None => Value::Null,
            Some(t) => json!({"threshold": t.threshold, "sound": t.sound, "animation": t.animation,
                              "has_sound": t.has_sound(), "has_animation": t.has_animation()}),
        };
        assert_eq!(actual, case["tier"], "check({})", total);
    }
    settings.set("alerts.enabled", json!(false), false);
    alerts.reload(&settings);
    for case in fixture["checks_disabled"].as_array().unwrap() {
        let total = case["total"].as_i64().unwrap();
        let tier = alerts.check(total);
        let actual = match tier { None => Value::Null, Some(t) => json!(t.threshold) };
        assert_eq!(actual, case["tier"], "disabled check({})", total);
    }
    settings.set("alerts.enabled", json!(true), false);
    alerts.reload(&settings);
    for case in fixture["sound_paths"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let actual = alerts.sound_path(name).map(|p| p.file_name().unwrap().to_string_lossy().to_string());
        assert_eq!(json!(actual), case["file"], "sound_path({:?})", name);
    }
    assert_eq!(json!(ANIMATIONS), fixture["animations"]);
    assert_eq!(NO_SOUND, fixture["no_sound"].as_str().unwrap());
}

// ---------------------------------------------------------------------------
// 4. OCR: политика воркеров, полосы, golden-кадры
// ---------------------------------------------------------------------------

#[test]
fn parity_ocr_workers_and_bands() {
    let fixture = load_fixture("ocr_expected.json");
    for case in fixture["workers"]["normalize"].as_array().unwrap() {
        let input = &case["input"];
        let got = normalize_workers(Some(input));
        let expected = if case["expected"].as_str() == Some("auto") {
            WorkersSetting::Auto
        } else {
            WorkersSetting::Fixed(case["expected"].as_i64().unwrap() as usize)
        };
        assert_eq!(got, expected, "normalize({})", input);
    }
    for case in fixture["workers"]["select"].as_array().unwrap() {
        let setting = match &case["setting"] {
            Value::String(s) if s == "auto" => WorkersSetting::Auto,
            other => WorkersSetting::Fixed(other.as_i64().unwrap() as usize),
        };
        let (target, reason) = select_workers(
            setting,
            case["current"].as_u64().unwrap() as usize,
            case["bands"].as_u64().unwrap() as usize,
            case["last_chat_ms"].as_i64().unwrap(),
            case["drops"].as_u64().unwrap() as usize,
        );
        let expected = case["expected"].as_array().unwrap();
        assert_eq!(json!([target, reason]), json!(expected), "select {:?}", case);
    }
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    let prep = preprocess_for_chat(&chat, 2);
    let expected_size = fixture["chat_preprocessed_size"].as_array().unwrap();
    assert_eq!(prep.width(), expected_size[0].as_u64().unwrap() as u32);
    assert_eq!(prep.height(), expected_size[1].as_u64().unwrap() as u32);
    for case in fixture["split_bands"].as_array().unwrap() {
        let parts = case["parts"].as_u64().unwrap() as usize;
        let got: Vec<Value> = split_bands(&prep, parts).into_iter().map(|(a, b)| json!([a, b])).collect();
        assert_eq!(json!(got), case["expected"], "bands parts={}", parts);
    }
}

#[test]
fn portable_tesseract_ocr_works() {
    let portable = project_root().join("dist").join("LootTrackPortable");
    if !portable.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
        eprintln!("dist/LootTrackPortable ещё не собран — тест пропущен");
        return;
    }
    let dir = TempDir::new("port_ocr");
    let paths = Paths::new(&portable.to_string_lossy(), Some(&dir.0.to_string_lossy()));
    assert!(paths.tesseract_dir().starts_with(&portable), "должна использоваться папка Portable");
    let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &json!(1))
        .expect("OCR из минимального Tesseract-OCR Portable должен запуститься");
    let fixture = load_fixture("ocr_expected.json");
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    let loc = image::open(fixtures_dir().join("ocr_location.png")).unwrap().to_rgb8();
    assert_eq!(json!(ocr.read_chat_lines(&chat)), fixture["chat_expected"]);
    assert_eq!(json!(ocr.read_line(&loc)), fixture["location_expected"]);
    assert_eq!(ocr.failures, 0);
    ocr.close();
}

#[test]
#[ignore]
fn ocr_golden_latency_bench() {
    let fixture = load_fixture("ocr_expected.json");
    let dir = TempDir::new("ocr_bench");
    let project = project_root();
    let paths = Paths::new(&project.to_string_lossy(), Some(&dir.0.to_string_lossy()));
    let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &json!("auto")).expect("OCR должен запуститься");
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    // прогрев + авто-рост числа воркеров (первый кадр > 100 мс → до числа полос)
    for _ in 0..4 {
        let _ = ocr.read_chat_lines(&chat);
    }
    let mut times: Vec<i64> = Vec::new();
    for _ in 0..15 {
        let _ = ocr.read_chat_lines(&chat);
        times.push(ocr.last_ms);
    }
    times.sort();
    let p50 = times[times.len() / 2];
    let p95 = times[(times.len() * 95) / 100];
    eprintln!("OCR golden chat: setting=auto workers={} runs={} p50={} ms p95={} ms min={} max={} all={:?}",
        ocr.current_workers(), ocr.runs, p50, p95, times[0], times[times.len() - 1], times);
    assert_eq!(json!(ocr.read_chat_lines(&chat)), fixture["chat_expected"]);
    assert!(p50 <= 100, "OCR p50 {} мс > 100 мс", p50);
    ocr.close();
}

#[test]
fn parity_ocr_golden_frames() {
    let fixture = load_fixture("ocr_expected.json");
    let dir = TempDir::new("ocr");
    let project = project_root();
    let paths = Paths::new(&project.to_string_lossy(), Some(&dir.0.to_string_lossy()));
    let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &json!(1)).expect("OCR должен запуститься на репозиторном Tesseract-OCR");
    let chat = image::open(fixtures_dir().join("ocr_chat.png")).unwrap().to_rgb8();
    let loc = image::open(fixtures_dir().join("ocr_location.png")).unwrap().to_rgb8();
    let chat_lines = ocr.read_chat_lines(&chat);
    assert_eq!(json!(chat_lines), fixture["chat_expected"], "chat OCR");
    let loc_line = ocr.read_line(&loc);
    assert_eq!(json!(loc_line), fixture["location_expected"], "location OCR");
    assert_eq!(ocr.failures, 0);
    assert_eq!(ocr.runs, 2);
    ocr.close();
}

// ---------------------------------------------------------------------------
// 5. Команды v2, настройки, сессии, аналитика
// ---------------------------------------------------------------------------

#[test]
fn parity_commands_sessions_analytics() {
    let fixture = load_fixture("commands_cases.json");
    let data_files = &fixture["data_files"];
    let dir = TempDir::new("commands");
    let tmp_str = dir.0.to_string_lossy().to_string();
    fs::create_dir_all(dir.0.join("sessions")).unwrap();
    fs::create_dir_all(dir.0.join("sounds")).unwrap();
    for name in data_files["sounds"].as_array().unwrap() {
        fs::write(dir.0.join("sounds").join(name.as_str().unwrap()), b"x").unwrap();
    }
    fs::write(dir.0.join("settings.json"), serde_json::to_string_pretty(&data_files["settings"]).unwrap()).unwrap();
    fs::write(dir.0.join("config.json"), serde_json::to_string_pretty(&data_files["config"]).unwrap()).unwrap();
    fs::write(dir.0.join("prices.json"), serde_json::to_string(&data_files["prices"]).unwrap()).unwrap();
    fs::write(dir.0.join("aliases.json"), "{}").unwrap();
    make_cards_db(&dir.0.join("cards.db"), data_files["cards"].as_array().unwrap());

    let audio = NullAudio::new(0.8);
    let audio_state = audio.clone();
    let paths = Paths::new(&tmp_str, Some(&tmp_str));
    let mut engine = Engine::new(
        paths,
        Box::new(audio),
        None,
        Box::new(|_v: Value| {}),
    )
    .expect("Engine::new");

    // Seed sessions in DB (как в генераторе фикстуры).
    if let Some(db) = &engine.db {
        let mut guard = db.lock().unwrap();
        for seed in data_files["seed_sessions"].as_array().unwrap() {
            let file = seed["file"].as_str().unwrap();
            let payload = &seed["payload"];
            guard.save_session(file, payload).expect("seed session");
        }
    }

    // Начальные события статистики.
    for ev in data_files["initial_events"].as_array().unwrap() {
        let kind = ev["kind"].as_str().unwrap();
        match kind {
            "gold" => engine.stats.apply(&Event::Gold(GoldEvent {
                amount: ev["amount"].as_i64().unwrap(),
                time: ev["time"].as_str().unwrap().to_string(),
                location: ev["location"].as_str().unwrap().to_string(),
            })),
            "item" | "item_unknown" => {
                let resolved = kind == "item";
                engine.stats.apply(&Event::Item(ItemEvent {
                    name: ev["name"].as_str().unwrap().to_string(),
                    raw_name: ev["name"].as_str().unwrap().to_string(),
                    quantity: ev["quantity"].as_i64().unwrap(),
                    unit_price: if resolved { ev["price"].as_i64() } else { None },
                    total: ev["total"].as_i64().unwrap_or(0),
                    time: ev["time"].as_str().unwrap().to_string(),
                    location: ev["location"].as_str().unwrap().to_string(),
                    ratio: if resolved { 1.0 } else { 0.0 },
                }));
            }
            other => panic!("неизвестный kind {}", other),
        }
    }

    let mut failures: Vec<String> = Vec::new();
    for (idx, step) in fixture["steps"].as_array().unwrap().iter().enumerate() {
        let op = step["op"].as_str().unwrap();
        if op == "stats" {
            let snap = engine.stats.snapshot().to_dict();
            let keep = ["gold_picked", "items_value", "total", "items_count", "unique_items",
                        "unknown_items", "unknown_count", "items", "unknown", "categories", "location"];
            let mut actual = Map::new();
            for k in keep {
                actual.insert(k.to_string(), snap.get(k).cloned().unwrap_or(Value::Null));
            }
            let actual = Value::Object(actual);
            let expected = step["expected"].clone();
            if actual != expected {
                failures.push(format!("step {} stats mismatch\n actual:   {}\n expected: {}", idx, actual, expected));
            }
            continue;
        }
        let name = step["name"].as_str().unwrap();
        let data = match &step["data"] {
            Value::Null => json!({}),
            other => other.clone(),
        };
        let result: Result<Value, CommandError> = engine.router_apply(name, &data);
        match result {
            Ok(payload) => {
                if step["ok"].as_bool() != Some(true) {
                    failures.push(format!("step {} {}: unexpected ok, expected error {:?}", idx, name, step["error"]));
                    continue;
                }
                let actual = normalize_value(&payload, &tmp_str);
                let expected = step["expected"].clone();
                if actual != expected {
                    failures.push(format!(
                        "step {} {} result mismatch\n actual:   {}\n expected: {}",
                        idx, name, serde_json::to_string(&actual).unwrap(), serde_json::to_string(&expected).unwrap()
                    ));
                }
            }
            Err(err) => {
                if step["ok"].as_bool() != Some(false) {
                    failures.push(format!("step {} {}: unexpected error {:?}, expected ok {}", idx, name, err.0, step["expected"]));
                } else if err.0 != step["error"].as_str().unwrap_or("") {
                    failures.push(format!("step {} {} error mismatch: {:?} != {:?}", idx, name, err.0, step["error"]));
                }
            }
        }
    }

    // Дополнительные проверки (extra).
    let extra = &fixture["extra"];
    let played: Vec<Value> = audio_state.played.lock().unwrap().iter().map(|p| json!(p)).collect();
    if json!(played) != extra["audio_played"] {
        failures.push(format!("audio_played: {} != {}", json!(played), extra["audio_played"]));
    }
    let volume = *audio_state.volume.lock().unwrap();
    if (volume - extra["audio_volume"].as_f64().unwrap()).abs() > 1e-9 {
        failures.push(format!("audio_volume: {} != {}", volume, extra["audio_volume"]));
    }
    let mut session_files: Vec<String> = fs::read_dir(dir.0.join("sessions"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    session_files.sort();
    if json!(session_files) != extra["sessions_dir_files"] {
        failures.push(format!("sessions_dir_files: {} != {}", json!(session_files), extra["sessions_dir_files"]));
    }
    let backup_exists = fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("loottrack-backup-") && e.file_name().to_string_lossy().ends_with(".zip"));
    if backup_exists != extra["backup_exists"].as_bool().unwrap_or(false) {
        failures.push(format!("backup_exists: {} != {}", backup_exists, extra["backup_exists"]));
    }
    let price_after = json!(engine.book.price_of("Морион"));
    if price_after != extra["price_after_reset"] {
        failures.push(format!("price_after_reset: {} != {}", price_after, extra["price_after_reset"]));
    }
    assert!(failures.is_empty(), "commands parity failures ({}):\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn inprocess_engine_protocol_smoke() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("proto");
    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data = dir.0.to_string_lossy().to_string();
    let data2 = data.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    for line in [
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"get_settings\",\"id\":1}\n",
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"pause\",\"id\":2}\n",
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"get_regions\",\"id\":3}\n",
        "{\"t\":\"cmd\",\"v\":2,\"name\":\"pause\",\"id\":4}\n",
    ] {
        cmd_tx.send(line.as_bytes().to_vec()).unwrap();
    }
    let mut results: std::collections::HashMap<i64, Value> = std::collections::HashMap::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(results.contains_key(&1)
        && results.contains_key(&2)
        && results.contains_key(&3)
        && results.contains_key(&4))
        && Instant::now() < deadline
    {
        match out_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("result") {
                        if let Some(id) = v.get("id").and_then(Value::as_i64) {
                            results.insert(id, v);
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let r1 = results.get(&1).expect("get_settings result");
    assert_eq!(r1["ok"], true);
    assert_eq!(r1["data"]["settings"]["engine"]["ocr_workers"], "auto");
    assert_eq!(r1["data"]["settings"]["engine"]["exp_hud"], true);
    assert_eq!(r1["data"]["no_sound"], "Без звука");
    let r3 = results.get(&3).expect("get_regions result");
    assert_eq!(r3["data"]["window_title"], "Royal Quest");
    assert_eq!(results.get(&2).expect("pause result")["ok"], true);
    assert_eq!(results.get(&4).expect("pause 2 result")["ok"], true);

    // Сброс на паузе: пустая сессия не сохраняется, новая сессия остаётся на паузе.
    cmd_tx
        .send("{\"t\":\"cmd\",\"v\":2,\"name\":\"reset\",\"id\":5}\n".as_bytes().to_vec())
        .unwrap();
    let mut got_reset = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !got_reset && Instant::now() < deadline {
        if let Ok(bytes) = out_rx.recv_timeout(Duration::from_millis(200)) {
            let text = String::from_utf8_lossy(&bytes);
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if v.get("t").and_then(Value::as_str) == Some("result") && v["id"] == 5 {
                    assert_eq!(v["ok"], true);
                    assert_eq!(v["data"]["reset"], true);
                    assert_eq!(v["data"]["saved"], false, "пустая сессия не сохраняется");
                    got_reset = true;
                }
                if v.get("t").and_then(Value::as_str) == Some("stats") {
                    assert_eq!(v["paused"], true);
                    assert_eq!(v["elapsed_seconds"], 0);
                    assert_eq!(v["per_hour"], 0);
                }
            }
        }
    }
    assert!(got_reset, "reset result не пришёл");
    drop(cmd_tx);
    let res = join.join().expect("движок не упал");
    assert!(res.is_ok(), "run_engine: {:?}", res);
    // Финальное сохранение пустой сессии: в режиме SQLite строк в sessions нет.
    let conn = rusqlite::Connection::open(dir.0.join("loottrack.db")).unwrap();
    let count: i64 = conn
        .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "пустая сессия не должна сохраняться в loottrack.db");
}

#[test]
fn engine_emits_stats_every_second_when_idle_and_paused() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("tick");
    fs::write(
        dir.0.join("config.json"),
        json!({"game": {"window_title": "NoSuchGameWindowZZZ", "client_size": [1280, 720]},
               "regions": {"chat": null, "location": null}}).to_string(),
    )
    .unwrap();
    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data = dir.0.to_string_lossy().to_string();
    let data2 = data.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });

    let collect = |out_rx: &mpsc::Receiver<Vec<u8>>, duration: Duration| -> Vec<Value> {
        let mut stats = Vec::new();
        let deadline = Instant::now() + duration;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match out_rx.recv_timeout(deadline - now) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        if v.get("t").and_then(Value::as_str) == Some("stats") {
                            stats.push(v);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        stats
    };

    // ~3 секунды в простое без окна игры: stats должен приходить ~1 раз в секунду.
    let idle = collect(&out_rx, Duration::from_millis(3200));
    assert!(idle.len() >= 2, "ожидалось ≥2 stats за 3.2 с, пришло {}: {:?}", idle.len(),
            idle.iter().map(|s| s["elapsed_seconds"].clone()).collect::<Vec<_>>());
    assert_eq!(idle.last().unwrap()["window_found"], false);

    // На паузе stats продолжает приходить; сброс на паузе → elapsed=0, per_hour=0.
    cmd_tx.send(b"{\"t\":\"cmd\",\"v\":2,\"name\":\"pause\",\"id\":1}\n".to_vec()).unwrap();
    cmd_tx.send(b"{\"t\":\"cmd\",\"v\":2,\"name\":\"reset\",\"id\":2}\n".to_vec()).unwrap();
    let paused = collect(&out_rx, Duration::from_millis(2600));
    assert!(paused.len() >= 2, "на паузе stats не приходил регулярно: {}", paused.len());
    let last = paused.last().unwrap();
    assert_eq!(last["paused"], true);
    assert_eq!(last["elapsed_seconds"], 0);
    assert_eq!(last["per_hour"], 0);
    drop(cmd_tx);
    let res = join.join().unwrap();
    assert!(res.is_ok(), "run_engine: {:?}", res);
}

#[test]
fn stats_time_location_and_json_fallback_store() {
    use loottrack_ui::engine::sessions::SessionStore;

    let mut stats = SessionStats::new(None);
    assert!(stats.set_location("Пещеры"));
    stats.apply(&Event::Gold(GoldEvent { amount: 3600, time: "12:00:00".to_string(), location: "Пещеры".to_string() }));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let token = stats.snapshot();
    assert!(token.elapsed_seconds >= 1, "elapsed не растёт: {}", token.elapsed_seconds);
    assert!(token.per_hour >= 3600, "per_hour: {}", token.per_hour);
    // Пауза останавливает elapsed и per_hour.
    stats.pause();
    let e1 = stats.elapsed();
    let per_hour_at_pause = stats.per_hour();
    std::thread::sleep(std::time::Duration::from_millis(250));
    assert_eq!(stats.elapsed(), e1, "elapsed должен стоять на паузе");
    assert_eq!(stats.per_hour(), per_hour_at_pause, "per_hour должен стоять на паузе");
    stats.resume();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(stats.set_location("Шахты"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    let summary = stats.location_summary();
    assert_eq!(summary.len(), 2, "две локации в сводке: {:?}", summary.iter().map(|s| &s.location).collect::<Vec<_>>());
    let caves = summary.iter().find(|s| s.location == "Пещеры").unwrap();
    let mines = summary.iter().find(|s| s.location == "Шахты").unwrap();
    assert_eq!(caves.gold, 3600);
    assert_eq!(caves.total, 3600);
    assert!(!caves.is_current && mines.is_current);
    assert!(caves.seconds >= 1);
    assert!(summary.windows(2).all(|w| w[0].per_hour >= w[1].per_hour), "сводка должна быть отсортирована по per_hour");

    // JSON-фолбэк SessionStore (без SQLite): файлы, история, экспорт, удаление, бэкап.
    let dir = TempDir::new("json_store");
    let mut store = SessionStore::new(dir.0.join("sessions"), None);
    let path = store.save(&stats.snapshot(), &stats.event_log).expect("save json");
    assert!(path.is_file());
    let hist = store.history(10);
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0]["gold_picked"], 3600);
    assert!(store.best().is_some());
    let name = store.current_file().to_string();
    let loaded = store.load_session(&name).expect("load_session json");
    assert_eq!(loaded["gold_picked"], 3600);
    assert_eq!(store.analytics_rows(10).len(), 1);
    let dest = dir.0.join("exported.json");
    assert!(store.export_session(&name, Some(dest.clone())).is_some());
    assert!(dest.is_file());
    assert!(store.delete_session(&name));
    assert!(!path.exists());
    assert!(store.history(10).is_empty());
    // Новое сохранение и clear_history удаляют файлы, backup создаёт zip.
    store.save(&stats.snapshot(), &stats.event_log).unwrap();
    assert!(store.clear_history(true) >= 1);
    let zip = store.backup().expect("backup zip");
    let bytes = fs::read(&zip).unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
}

/// Живой e2e-прогон движка с настоящим захватом окна: синтетическое окно
/// «Royal Quest» (Tkinter) рисует чат и локацию, затем добавляет новую строку
/// лута; движок через GDI BitBlt + libtesseract распознаёт её, парсит,
/// начисляет предмет, срабатывает алерт и приходит `drop`. Запускать вручную:
/// `cargo test --test engine_parity live_capture_ocr_drop -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_capture_ocr_drop() {
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("live_fake_game");
    let tmp = dir.0.to_string_lossy().to_string();
    fs::write(dir.0.join("prices.json"), json!({"Морион": 9900}).to_string()).unwrap();
    fs::write(
        dir.0.join("config.json"),
        json!({
            "game": {"window_title": "Royal Quest", "client_size": [760, 260]},
            "regions": {
                "chat": {"rect": [0, 0, 760, 180], "client_size": [760, 260]},
                "location": {"rect": [0, 185, 360, 220], "client_size": [760, 260]}
            }
        }).to_string(),
    )
    .unwrap();
    let script = dir.0.join("fake_game.py");
    fs::write(
        &script,
        r##"
import tkinter as tk
root = tk.Tk()
root.title("Royal Quest")
root.overrideredirect(True)
root.geometry("760x260+1250+200")
root.attributes("-topmost", True)
root.configure(bg="#181c18")
c = tk.Canvas(root, width=760, height=260, bg="#181c18", highlightthickness=0)
c.pack(fill="both", expand=True)
c.create_text(10, 10, anchor="nw", text="12:34:56 Получен предмет: Морион (1 шт.)", fill="#e8e8e8", font=("Arial", 15))
c.create_text(10, 200, anchor="nw", text="Пещеры голбинов", fill="#ebebeb", font=("Arial", 18))
def add_line():
    c.create_text(10, 45, anchor="nw", text="12:35:10 Получен предмет: Морион (1 шт.)", fill="#e8e8e8", font=("Arial", 15))
root.after(2500, add_line)
root.after(12000, root.destroy)
root.mainloop()
"##,
    )
    .unwrap();
    let python = project_root().join(".venv").join("Scripts").join("python.exe");
    let mut child = Command::new(&python).arg(&script).spawn().expect("запуск python fake_game.py");
    std::thread::sleep(Duration::from_millis(900));

    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data2 = tmp.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    let mut stats: Vec<Value> = Vec::new();
    let mut drop_msg: Option<Value> = None;
    let mut location = String::new();
    let deadline = Instant::now() + Duration::from_secs(9);
    loop {
        let done = drop_msg.is_some() && stats.iter().any(|s| s["items_value"] == 9900);
        if done || Instant::now() >= deadline {
            break;
        }
        match out_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    match v.get("t").and_then(Value::as_str) {
                        Some("stats") => {
                            if v["location"].as_str().map(|s| !s.is_empty() && s != "Неизвестно").unwrap_or(false) {
                                location = v["location"].as_str().unwrap_or("").to_string();
                            }
                            stats.push(v);
                        }
                        Some("drop") => drop_msg = Some(v),
                        _ => {}
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(cmd_tx);
    let _ = join.join();
    let _ = child.kill();
    let _ = child.wait();
    eprintln!("live location: {:?}", location);
    eprintln!("live stats count: {}", stats.len());
    if let Some(last) = stats.last() {
        eprintln!("live last stats: items_value={} total={} items={} window_found={}",
            last["items_value"], last["total"], last["items"], last["window_found"]);
    }
    eprintln!("live drop: {:?}", drop_msg);
    assert!(stats.iter().any(|s| s["window_found"] == true), "окно игры не найдено движком");
    assert!(!location.is_empty() && location != "Неизвестно", "локация не распознана/не принята");
    assert!(location.starts_with("Пеш") && location.ends_with("бинов"), "локация: {:?}", location);
    let drop_msg = drop_msg.expect("drop message не пришёл");
    assert_eq!(drop_msg["name"], "Морион");
    assert_eq!(drop_msg["total"], 9900);
    assert_eq!(drop_msg["threshold"], 5000);
    let last = stats.last().expect("нет stats");
    assert_eq!(last["items_value"], 9900);
    assert_eq!(last["items"]["Морион"], 1);
}

/// Живой e2e-прогон области опыта: синтетическое окно рисует синий лог боя,
/// движок через GDI BitBlt + libtesseract распознаёт строки, парсер опыта
/// начисляет опыт/убийства (старые строки prime не засчитывает, строка без
/// «Получено опыта» считается убийством с опытом 0). Запускать вручную:
/// `cargo test --test engine_parity live_capture_ocr_exp -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_capture_ocr_exp() {
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("live_fake_exp");
    let tmp = dir.0.to_string_lossy().to_string();
    fs::write(dir.0.join("prices.json"), "{}").unwrap();
    fs::write(
        dir.0.join("config.json"),
        json!({
            "game": {"window_title": "LootTrackExpE2E", "client_size": [760, 260]},
            "regions": {
                "chat": {"rect": [0, 0, 760, 100], "client_size": [760, 260]},
                "location": {"rect": [0, 105, 360, 140], "client_size": [760, 260]},
                "exp": {"rect": [0, 150, 760, 250], "client_size": [760, 260]}
            }
        })
        .to_string(),
    )
    .unwrap();
    let script = dir.0.join("fake_exp_game.py");
    fs::write(
        &script,
        r##"
import tkinter as tk
root = tk.Tk()
root.title("LootTrackExpE2E")
root.overrideredirect(True)
root.geometry("760x260+20+20")
root.attributes("-topmost", True)
root.configure(bg="#101418")
c = tk.Canvas(root, width=760, height=260, bg="#101418", highlightthickness=0)
c.pack(fill="both", expand=True)
c.create_text(10, 10, anchor="nw", text="12:34:56 Вы вошли в игру.", fill="#e8e8e8", font=("Arial", 15))
c.create_text(10, 112, anchor="nw", text="Пещеры голбинов", fill="#ebebeb", font=("Arial", 18))
c.create_text(10, 153, anchor="nw", text="20:39:00 Старый моб погибает. Получено опыта: 5.", fill="#8fc4ff", font=("Arial", 14))
def add_lines():
    c.create_text(10, 177, anchor="nw", text="20:39:10 Кабан погибает. Получено опыта: 70.", fill="#8fc4ff", font=("Arial", 14))
    c.create_text(10, 201, anchor="nw", text="20:39:12 Луговая Жужа погибает. Получено опыта: 14.", fill="#8fc4ff", font=("Arial", 14))
    c.create_text(10, 225, anchor="nw", text="20:39:14 Мерцающая Жужа погибает.", fill="#8fc4ff", font=("Arial", 14))
root.after(3000, add_lines)
root.after(14000, root.destroy)
root.mainloop()
"##,
    )
    .unwrap();
    let python = project_root().join(".venv").join("Scripts").join("python.exe");
    let mut child = Command::new(&python).arg(&script).spawn().expect("запуск python fake_exp_game.py");
    std::thread::sleep(Duration::from_millis(900));

    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data2 = tmp.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    let kills_total = |s: &Value| -> i64 {
        s["kills"]
            .as_object()
            .map(|o| o.values().filter_map(Value::as_i64).sum())
            .unwrap_or(0)
    };
    let mut stats: Vec<Value> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        if stats.iter().any(|s| s["exp"] == 84 && kills_total(s) >= 3) || Instant::now() >= deadline {
            break;
        }
        match out_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("stats") {
                        stats.push(v);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(cmd_tx);
    let _ = join.join();
    let _ = child.kill();
    let _ = child.wait();
    if let Some(last) = stats.last() {
        eprintln!(
            "live exp last stats: exp={} exp_per_hour={} kills={} exp_enabled={} exp_hud={} window_found={} location={}",
            last["exp"], last["exp_per_hour"], last["kills"], last["exp_enabled"], last["exp_hud"], last["window_found"], last["location"]
        );
    }
    assert!(stats.iter().any(|s| s["window_found"] == true), "окно игры не найдено движком");
    let last = stats.last().expect("нет stats");
    assert_eq!(last["exp"], 84, "опыт должен быть 70+14 (история prime и kill-only не дают опыт)");
    assert_eq!(last["exp_enabled"], true);
    assert_eq!(last["exp_hud"], true);
    let kills = last["kills"].as_object().expect("kills объект");
    assert_eq!(kills.len(), 3, "три убийства (включая строку без опыта): {:?}", kills);
    assert_eq!(kills.values().filter_map(Value::as_i64).sum::<i64>(), 3);
}

/// Живой e2e picker'а областей: синтетическое окно «игры», команда pick_regions,
/// выделение чата и локации, Enter на шаге опыта (пропуск). Проверяет, что
/// подсказка на первом шаге есть и не скрывается при движении мыши (только при
/// mousedown), плашка не перекрывает правый верхний угол, а выделение — только
/// рамка без белой заливки. Запускать вручную:
/// `cargo test --test engine_parity live_picker_flow -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_picker_flow() {
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let dir = TempDir::new("live_picker");
    let tmp = dir.0.to_string_lossy().to_string();
    fs::write(dir.0.join("prices.json"), "{}").unwrap();
    fs::write(
        dir.0.join("config.json"),
        json!({
            "game": {"window_title": "LootTrackPickerE2E", "client_size": [800, 400]},
            "regions": {}
        })
        .to_string(),
    )
    .unwrap();
    let script = dir.0.join("fake_picker_game.py");
    fs::write(
        &script,
        r##"
import tkinter as tk
root = tk.Tk()
root.title("LootTrackPickerE2E")
root.overrideredirect(True)
root.geometry("800x400+30+30")
root.attributes("-topmost", True)
c = tk.Canvas(root, width=800, height=400, bg="#101418", highlightthickness=0)
c.pack(fill="both", expand=True)
# «локация» в правом верхнем углу — плашка подсказки не должна её перекрывать
c.create_rectangle(680, 5, 790, 25, fill="#406080", outline="")
# «чат» внизу справа: только фон, чтобы проверить отсутствие белой заливки
c.create_rectangle(400, 250, 780, 380, fill="#101418", outline="")
root.after(20000, root.destroy)
root.mainloop()
"##,
    )
    .unwrap();
    let python = project_root().join(".venv").join("Scripts").join("python.exe");
    let mut child = Command::new(&python).arg(&script).spawn().expect("запуск python fake_picker_game.py");
    std::thread::sleep(Duration::from_millis(900));

    let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let project = project_root().to_string_lossy().to_string();
    let data2 = tmp.clone();
    let join = std::thread::spawn(move || {
        loottrack_ui::engine::run_engine(&project, Some(&data2), cmd_rx, out_tx)
    });
    let mut found = false;
    let deadline = Instant::now() + Duration::from_secs(8);
    while !found && Instant::now() < deadline {
        if let Ok(bytes) = out_rx.recv_timeout(Duration::from_millis(250)) {
            let text = String::from_utf8_lossy(&bytes);
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if v.get("t").and_then(Value::as_str) == Some("stats") && v["window_found"] == true {
                    found = true;
                }
            }
        }
    }
    assert!(found, "окно игры не найдено движком");
    cmd_tx
        .send("{\"t\":\"cmd\",\"v\":2,\"name\":\"pick_regions\",\"id\":10}\n".as_bytes().to_vec())
        .unwrap();

    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
            fn SendMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let class = wide("LootTrackRegionPicker");
        let title = wide("LootTrack — выбор областей");
        let mut hwnd: *mut c_void = std::ptr::null_mut();
        let deadline = Instant::now() + Duration::from_secs(8);
        while hwnd.is_null() && Instant::now() < deadline {
            hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!hwnd.is_null(), "окно picker'а не появилось");
        let mut game = loottrack_ui::engine::capture::GameWindow::new("LootTrackPickerE2E");
        assert!(game.find(true), "тестовое окно игры не найдено");
        let (ox, oy) = game.client_origin();
        std::thread::sleep(Duration::from_millis(400));
        let shots = std::env::var("LOOTTRACK_PICKER_SHOTS").map(PathBuf::from).unwrap_or_else(|_| dir.0.join("shots"));
        fs::create_dir_all(&shots).unwrap();
        let mut grabber = loottrack_ui::engine::capture::ScreenGrabber::new();
        let mut snap = |name: &str| {
            let img = grabber.grab(ox, oy, 800, 400).expect("снимок picker'а");
            img.save(shots.join(name)).expect("сохранить скриншот");
            img
        };
        let bright_count = |img: &image::RgbImage| {
            img.enumerate_pixels()
                .filter(|(x, y, p)| *x > 100 && *x < 700 && *y >= 8 && *y < 44 && p.0.iter().all(|&v| v > 150))
                .count()
        };
        // Шаг 1: подсказка есть, локация в правом верхнем углу не перекрыта.
        let s1 = snap("picker_step1.png");
        let bright = bright_count(&s1);
        assert!(bright > 20, "на первом шаге нет подсказки (светлых пикселей: {})", bright);
        let loc_px = s1.get_pixel(730, 15).0;
        assert!(loc_px[2] > 90 && loc_px[0] < 90, "правый верхний угол перекрыт плашкой: {:?}", loc_px);
        let close_px = s1.get_pixel(762, 23).0;
        assert!(
            close_px[0] > 180 && close_px[1] < 130 && close_px[2] < 130,
            "кнопка закрытия × не нарисована в правом верхнем углу: {:?}",
            close_px
        );

        let lparam = |x: i32, y: i32| -> isize { ((y as isize) << 16) | ((x as isize) & 0xFFFF) };
        let drag = |x1: i32, y1: i32, x2: i32, y2: i32| {
            unsafe {
                SendMessageW(hwnd, 0x0201, 1, lparam(x1, y1));
                SendMessageW(hwnd, 0x0200, 1, lparam(x2, y2));
                SendMessageW(hwnd, 0x0202, 0, lparam(x2, y2));
            }
            std::thread::sleep(Duration::from_millis(350));
        };
        // Движение мыши без нажатия после паузы >0.8 с не должно скрывать подсказку
        // первого шага (баг из отзыва: подсказка пропадала при начале выделения).
        std::thread::sleep(Duration::from_millis(900));
        unsafe {
            SendMessageW(hwnd, 0x0200, 0, lparam(300, 150));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s1m = snap("picker_step1_after_move.png");
        let bright_moved = bright_count(&s1m);
        assert!(
            bright_moved > 20,
            "подсказка шага 1 скрылась при движении мыши (светлых пикселей: {})",
            bright_moved
        );

        // Шаг 2: выделяем чат (400..780, 250..380) — только рамка, без белой заливки.
        drag(400, 250, 780, 380);
        let s2 = snap("picker_step2_chat.png");
        let mut non_bg = 0;
        for y in 254..376 {
            for x in 404..776 {
                let p = s2.get_pixel(x, y).0;
                if p[0] > 40 || p[1] > 40 || p[2] > 40 {
                    non_bg += 1;
                }
            }
        }
        let total = (776 - 404) * (376 - 254);
        assert!(non_bg * 10 < total, "внутри выделения чата заливка/мусор: {}/{} пикселей", non_bg, total);
        let edge_ok = (-3..=3).any(|dx| {
            let p = s2.get_pixel((400 + dx) as u32, 300).0;
            p[0] > 150 && p[1] > 120
        });
        assert!(edge_ok, "золотая рамка чата не найдена у x=400");
        assert!(bright_count(&s2) > 20, "на втором шаге нет подсказки");
        // На шаге 2 подсказка тоже остаётся при движении мыши без кнопки.
        std::thread::sleep(Duration::from_millis(900));
        unsafe {
            SendMessageW(hwnd, 0x0200, 0, lparam(300, 150));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s2m = snap("picker_step2_after_move.png");
        let bright_moved2 = bright_count(&s2m);
        assert!(
            bright_moved2 > 20,
            "подсказка шага 2 скрылась при движении мыши (светлых пикселей: {})",
            bright_moved2
        );

        // Шаг 3: начинаем выделять локацию (680..790, 5..25); mousedown скрывает подсказку.
        unsafe {
            SendMessageW(hwnd, 0x0201, 1, lparam(680, 5));
            SendMessageW(hwnd, 0x0200, 1, lparam(790, 25));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s2h = snap("picker_step2_hidden.png");
        let bright_hidden = bright_count(&s2h);
        assert_eq!(bright_hidden, 0, "плашка не скрылась при mousedown (пикселей текста: {})", bright_hidden);
        unsafe {
            SendMessageW(hwnd, 0x0202, 0, lparam(790, 25));
        }
        std::thread::sleep(Duration::from_millis(350));
        let _s3 = snap("picker_step3_location.png");

        // Enter на шаге опыта — пропустить и сохранить.
        unsafe {
            SendMessageW(hwnd, 0x0100, 0x0D, 0);
        }
    }

    let mut result: Option<Value> = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    while result.is_none() && Instant::now() < deadline {
        match out_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("result") && v.get("id").and_then(Value::as_i64) == Some(10) {
                        result = Some(v);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let result = result.expect("нет результата pick_regions");
    assert_eq!(result["ok"], true, "pick_regions: {:?}", result);
    let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.0.join("config.json")).unwrap()).unwrap();
    let chat = cfg["regions"]["chat"]["rect"].as_array().expect("chat rect");
    let location = cfg["regions"]["location"]["rect"].as_array().expect("location rect");
    eprintln!("live picker saved: chat={:?} location={:?} exp={}", chat, location, cfg["regions"]["exp"]);
    assert_eq!(chat.iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>(), vec![400, 250, 780, 380]);
    assert_eq!(location.iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>(), vec![680, 5, 790, 25]);
    assert!(
        cfg["regions"].get("exp").map_or(true, Value::is_null),
        "exp должен отсутствовать/быть null: {}",
        cfg["regions"]["exp"]
    );

    // Повторный pick_regions: закрываем крестиком «×» в правом верхнем углу —
    // выбор отменяется, config.json не меняется.
    cmd_tx
        .send("{\"t\":\"cmd\",\"v\":2,\"name\":\"pick_regions\",\"id\":11}\n".as_bytes().to_vec())
        .unwrap();
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
            fn SendMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let class = wide("LootTrackRegionPicker");
        let title = wide("LootTrack — выбор областей");
        let mut hwnd: *mut c_void = std::ptr::null_mut();
        let deadline = Instant::now() + Duration::from_secs(8);
        while hwnd.is_null() && Instant::now() < deadline {
            hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!hwnd.is_null(), "окно picker'а не появилось повторно");
        std::thread::sleep(Duration::from_millis(400));
        let mut game = loottrack_ui::engine::capture::GameWindow::new("LootTrackPickerE2E");
        assert!(game.find(true), "тестовое окно игры не найдено");
        let (ox, oy) = game.client_origin();
        let shots = std::env::var("LOOTTRACK_PICKER_SHOTS").map(PathBuf::from).unwrap_or_else(|_| dir.0.join("shots"));
        fs::create_dir_all(&shots).unwrap();
        let mut grabber = loottrack_ui::engine::capture::ScreenGrabber::new();
        let img = grabber.grab(ox, oy, 800, 400).expect("снимок picker'а");
        img.save(shots.join("picker_close_button.png")).expect("сохранить скриншот");
        let border = img.get_pixel(762, 23).0;
        assert!(
            border[0] > 180 && border[1] < 130 && border[2] < 130,
            "кнопка × не нарисована: {:?}",
            border
        );
        let lparam = |x: i32, y: i32| -> isize { ((y as isize) << 16) | ((x as isize) & 0xFFFF) };
        unsafe {
            SendMessageW(hwnd, 0x0201, 1, lparam(777, 23));
        }
    }
    let mut cancel_result: Option<Value> = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    while cancel_result.is_none() && Instant::now() < deadline {
        match out_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if v.get("t").and_then(Value::as_str) == Some("result") && v.get("id").and_then(Value::as_i64) == Some(11) {
                        cancel_result = Some(v);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(cmd_tx);
    let _ = join.join();
    let _ = child.kill();
    let _ = child.wait();
    let cancel_result = cancel_result.expect("нет результата pick_regions (отмена крестиком)");
    eprintln!("live picker cancel by ×: {:?}", cancel_result);
    assert_eq!(cancel_result["ok"], false, "клик по × должен отменять выбор: {:?}", cancel_result);
    assert!(
        cancel_result["error"].as_str().unwrap_or("").contains("отменён"),
        "неожиданная ошибка отмены: {:?}",
        cancel_result
    );
    let cfg2: Value = serde_json::from_str(&fs::read_to_string(dir.0.join("config.json")).unwrap()).unwrap();
    assert_eq!(cfg2["regions"]["chat"]["rect"], cfg["regions"]["chat"]["rect"]);
    assert_eq!(cfg2["regions"]["location"]["rect"], cfg["regions"]["location"]["rect"]);
    assert!(cfg2["regions"].get("exp").map_or(true, Value::is_null));
}

#[test]
fn engine_reset_while_paused_keeps_timer_zero() {
    // Новая сессия на паузе: elapsed=0 и per_hour=0 до resume.
    let dir = TempDir::new("pause_reset");
    let tmp_str = dir.0.to_string_lossy().to_string();
    fs::create_dir_all(dir.0.join("sounds")).unwrap();
    let paths = Paths::new(&tmp_str, Some(&tmp_str));
    let mut engine = Engine::new(paths, Box::new(NullAudio::new(0.8)), None, Box::new(|_v: Value| {})).unwrap();
    engine.handle_command(loottrack_ui::engine::EngineCommand { name: "pause".to_string(), data: json!({}), id: None });
    std::thread::sleep(std::time::Duration::from_millis(60));
    engine.handle_command(loottrack_ui::engine::EngineCommand { name: "reset".to_string(), data: json!({}), id: None });
    std::thread::sleep(std::time::Duration::from_millis(60));
    let snap = engine.stats.snapshot();
    assert_eq!(snap.elapsed_seconds, 0);
    assert_eq!(snap.per_hour, 0);
    engine.handle_command(loottrack_ui::engine::EngineCommand { name: "resume".to_string(), data: json!({}), id: None });
    let _ = engine.stats.snapshot();
    let _ = &mut BTreeMap::<String, i64>::new();
}

#[test]
fn engine_settings_sync_monster_threshold() {
    let dir = TempDir::new("monster_threshold");
    let tmp_str = dir.0.to_string_lossy().to_string();
    fs::create_dir_all(dir.0.join("sounds")).unwrap();
    make_monsters_db(
        &dir.0.join("monsters.db"),
        &["Кабан".to_string(), "Луговая Жужа".to_string()],
    );
    let paths = Paths::new(&tmp_str, Some(&tmp_str));
    let mut engine = Engine::new(paths, Box::new(NullAudio::new(0.8)), None, Box::new(|_v: Value| {})).unwrap();
    assert_eq!(engine.exp_parser.monster_book().unwrap().threshold, 0.82);
    assert_eq!(engine.exp_parser.monster_book().unwrap().len(), 2);
    engine.handle_command(loottrack_ui::engine::EngineCommand {
        name: "set_settings".to_string(),
        data: json!({"values": {"engine": {"fuzzy_threshold": 0.95}}}),
        id: None,
    });
    assert_eq!(engine.exp_parser.monster_book().unwrap().threshold, 0.95);
    engine.handle_command(loottrack_ui::engine::EngineCommand {
        name: "reset_settings".to_string(),
        data: json!({}),
        id: None,
    });
    assert_eq!(engine.exp_parser.monster_book().unwrap().threshold, 0.82);
    assert_eq!(engine.exp_parser.monster_book().unwrap().len(), 2);
}
===== END FILE: ui-rune/tests/engine_parity.rs =====


===== FILE: ui-rune/tests/fixtures/engine/alerts_cases.json (158 lines, 2462 bytes) =====
{
 "tiers_raw": [
  {
   "threshold": 5000,
   "sound": "game.mp3",
   "animation": "none"
  },
  {
   "threshold": 10000,
   "sound": "win.wav",
   "animation": "coins"
  },
  {
   "threshold": 100000,
   "sound": "Без звука",
   "animation": "fireworks"
  },
  {
   "threshold": 0,
   "sound": "game.mp3",
   "animation": "none"
  },
  {
   "threshold": "bad",
   "sound": "game.mp3",
   "animation": "none"
  }
 ],
 "available_sounds": [
  "game.mp3",
  "note.ogg",
  "win.wav"
 ],
 "checks": [
  {
   "total": 0,
   "tier": null
  },
  {
   "total": 100,
   "tier": null
  },
  {
   "total": 4999,
   "tier": null
  },
  {
   "total": 5000,
   "tier": {
    "threshold": 5000,
    "sound": "game.mp3",
    "animation": "none",
    "has_sound": true,
    "has_animation": false
   }
  },
  {
   "total": 9999,
   "tier": {
    "threshold": 5000,
    "sound": "game.mp3",
    "animation": "none",
    "has_sound": true,
    "has_animation": false
   }
  },
  {
   "total": 10000,
   "tier": {
    "threshold": 10000,
    "sound": "win.wav",
    "animation": "coins",
    "has_sound": true,
    "has_animation": true
   }
  },
  {
   "total": 99999,
   "tier": {
    "threshold": 10000,
    "sound": "win.wav",
    "animation": "coins",
    "has_sound": true,
    "has_animation": true
   }
  },
  {
   "total": 100000,
   "tier": {
    "threshold": 100000,
    "sound": "Без звука",
    "animation": "fireworks",
    "has_sound": false,
    "has_animation": true
   }
  },
  {
   "total": 1000000,
   "tier": {
    "threshold": 100000,
    "sound": "Без звука",
    "animation": "fireworks",
    "has_sound": false,
    "has_animation": true
   }
  }
 ],
 "checks_disabled": [
  {
   "total": 5000,
   "tier": null
  },
  {
   "total": 1000000,
   "tier": null
  }
 ],
 "sound_paths": [
  {
   "name": "game.mp3",
   "file": "game.mp3"
  },
  {
   "name": "game",
   "file": "game.mp3"
  },
  {
   "name": "win",
   "file": "win.wav"
  },
  {
   "name": "win.wav",
   "file": "win.wav"
  },
  {
   "name": "missing",
   "file": null
  },
  {
   "name": "Без звука",
   "file": null
  },
  {
   "name": "",
   "file": null
  }
 ],
 "animations": [
  "none",
  "sparks",
  "coins",
  "fireworks",
  "meteors",
  "lightning",
  "cards"
 ],
 "no_sound": "Без звука"
}
===== END FILE: ui-rune/tests/fixtures/engine/alerts_cases.json =====


===== FILE: ui-rune/tests/fixtures/engine/commands_cases.json (2113 lines, 50310 bytes) =====
{
  "data_files": {
    "settings": {
      "hud": {
        "theme": "royal",
        "collapsed": true
      },
      "alerts": {
        "volume": 0.8
      }
    },
    "config": {
      "game": {
        "window_title": "NoSuchGameWindowZZZ",
        "client_size": [
          1920,
          1080
        ]
      },
      "regions": {
        "chat": {
          "rect": [
            10,
            20,
            400,
            300
          ],
          "client_size": [
            1920,
            1080
          ]
        },
        "location": {
          "rect": [
            500,
            40,
            800,
            70
          ],
          "client_size": [
            1920,
            1080
          ]
        }
      }
    },
    "prices": {
      "Клык орка": 202,
      "Северный мох": 101,
      "Зеленый мох": 60,
      "Морион": 9900,
      "Ключ Каменный": 1500,
      "Сердце Террана": 320,
      "Корешок Эльтана": 45,
      "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [
      [
        "Карта: Огненный шар",
        2
      ],
      [
        "Карта: Лёд",
        3
      ],
      [
        "Карта: Пустая",
        0
      ]
    ],
    "sounds": [
      "game.mp3",
      "win.wav",
      "note.ogg",
      "readme.txt"
    ],
    "initial_events": [
      {
        "kind": "gold",
        "amount": 500,
        "time": "12:00:00",
        "location": "Пещеры"
      },
      {
        "kind": "item",
        "name": "Морион",
        "quantity": 2,
        "price": 9900,
        "total": 19800,
        "time": "12:00:01",
        "location": "Пещеры"
      },
      {
        "kind": "item",
        "name": "Клык орка",
        "quantity": 1,
        "price": 202,
        "total": 202,
        "time": "12:00:02",
        "location": "Пещеры"
      },
      {
        "kind": "item_unknown",
        "name": "Странный камень",
        "quantity": 3,
        "price": null,
        "total": 0,
        "time": "12:00:03",
        "location": "Пещеры"
      },
      {
        "kind": "item_unknown",
        "name": "Тёмный кристалл",
        "quantity": 2,
        "price": null,
        "total": 0,
        "time": "12:00:04",
        "location": "Пещеры"
      }
    ],
    "seed_sessions": [
      {
        "file": "session_20260101_100000.json",
        "payload": {
          "saved_at": "2026-01-01T10:00:00",
          "elapsed_seconds": 3600,
          "gold_picked": 100000,
          "items_value": 50000,
          "total": 150000,
          "per_hour": 150000,
          "items_count": 10,
          "unique_items": 2,
          "unknown_items": 0,
          "unknown_count": 0,
          "location": "Пещеры",
          "items": {
            "Морион": 5,
            "Клык орка": 5
          },
          "unknown": {},
          "categories": {
            "Трофей": 50000
          },
          "location_stats": [
            {
              "location": "Пещеры",
              "gold": 100000,
              "items_value": 50000,
              "total": 150000,
              "seconds": 3000,
              "per_hour": 180000,
              "is_current": false
            },
            {
              "location": "Аранта",
              "gold": 0,
              "items_value": 0,
              "total": 0,
              "seconds": 600,
              "per_hour": 0,
              "is_current": false
            }
          ],
          "event_log": [
            {
              "type": "item",
              "name": "Морион",
              "quantity": 5,
              "price": 10000,
              "total": 50000,
              "time": "10:00:00",
              "location": "Пещеры"
            }
          ]
        }
      },
      {
        "file": "session_20260102_110000.json",
        "payload": {
          "saved_at": "2026-01-02T11:00:00",
          "elapsed_seconds": 1800,
          "gold_picked": 20000,
          "items_value": 30000,
          "total": 50000,
          "per_hour": 100000,
          "items_count": 4,
          "unique_items": 1,
          "unknown_items": 1,
          "unknown_count": 1,
          "location": "Шахты",
          "items": {
            "Ключ Каменный": 4
          },
          "unknown": {
            "Странный камень": 1
          },
          "categories": {
            "Трофей": 30000
          },
          "location_stats": [
            {
              "location": "Шахты",
              "gold": 20000,
              "items_value": 30000,
              "total": 50000,
              "seconds": 1800,
              "per_hour": 100000,
              "is_current": false
            }
          ],
          "event_log": [
            {
              "type": "item",
              "name": "Ключ Каменный",
              "quantity": 4,
              "price": 7500,
              "total": 30000,
              "time": "11:00:00",
              "location": "Шахты"
            }
          ]
        }
      }
    ]
  },
  "steps": [
    {
      "op": "command",
      "name": "get_settings",
      "data": null,
      "ok": true,
      "expected": {
        "settings": {
          "hud": {
            "x": 100,
            "y": 100,
            "opacity": 0.92,
            "compact": false,
            "font_size": 11,
            "scale": 1.0,
            "theme": "royal",
            "collapsed": true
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
            "excluded_locations": [
              "Столица Варлон",
              "Аранта",
              "Башня Ксеноса"
            ],
            "exp_enabled": true,
            "exp_hud": true
          },
          "trace": {
            "ocr": true
          },
          "alerts": {
            "enabled": true,
            "volume": 0.8,
            "tiers": [
              {
                "threshold": 5000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 10000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 30000,
                "sound": "game.mp3",
                "animation": "coins"
              },
              {
                "threshold": 100000,
                "sound": "game.mp3",
                "animation": "fireworks"
              },
              {
                "threshold": 1000000,
                "sound": "game.mp3",
                "animation": "cards"
              }
            ]
          },
          "fx": {
            "threshold": 0,
            "duration_seconds": 2.2,
            "intensity": 1.0,
            "monitor": 0
          },
          "wizard": {
            "done": false
          },
          "cards": {
            "sign_price": 50000
          }
        },
        "sounds": [
          "game.mp3",
          "note.ogg",
          "win.wav"
        ],
        "animations": [
          "none",
          "sparks",
          "coins",
          "fireworks",
          "meteors",
          "lightning",
          "cards"
        ],
        "no_sound": "Без звука"
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_prices",
      "data": {},
      "ok": true,
      "expected": {
        "items": [
          [
            "Карта: Лёд",
            150000
          ],
          [
            "Карта: Огненный шар",
            100000
          ],
          [
            "Морион",
            9900
          ],
          [
            "Ключ Каменный",
            1500
          ],
          [
            "Осколок хрустальной реки",
            900
          ],
          [
            "Сердце Террана",
            320
          ],
          [
            "Клык орка",
            202
          ],
          [
            "Северный мох",
            101
          ],
          [
            "Зеленый мох",
            60
          ],
          [
            "Корешок Эльтана",
            45
          ]
        ],
        "total": 10,
        "shown": 10
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_prices",
      "data": {
        "query": "мох",
        "limit": 10
      },
      "ok": true,
      "expected": {
        "items": [
          [
            "Северный мох",
            101
          ],
          [
            "Зеленый мох",
            60
          ]
        ],
        "total": 10,
        "shown": 2
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_prices",
      "data": {
        "limit": 1
      },
      "ok": true,
      "expected": {
        "items": [
          [
            "Карта: Лёд",
            150000
          ]
        ],
        "total": 10,
        "shown": 1
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "set_price",
      "data": {
        "name": "Морион",
        "price": 12000
      },
      "ok": true,
      "expected": {
        "name": "Морион",
        "price": 12000
      },
      "error": ""
    },
    {
      "op": "stats",
      "expected": {
        "gold_picked": 500,
        "items_value": 24202,
        "total": 24702,
        "items_count": 8,
        "unique_items": 4,
        "unknown_items": 2,
        "unknown_count": 5,
        "items": {
          "Морион": 2,
          "Клык орка": 1
        },
        "unknown": {
          "Странный камень": 3,
          "Тёмный кристалл": 2
        },
        "categories": {
          "Трофей": 24202
        },
        "location": "Неизвестно"
      }
    },
    {
      "op": "command",
      "name": "get_prices",
      "data": {
        "query": "морион"
      },
      "ok": true,
      "expected": {
        "items": [
          [
            "Морион",
            12000
          ]
        ],
        "total": 10,
        "shown": 1
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "set_price",
      "data": {
        "name": "Сундук",
        "price": 500
      },
      "ok": true,
      "expected": {
        "name": "Сундук",
        "price": 500
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_prices",
      "data": {
        "query": "сундук"
      },
      "ok": true,
      "expected": {
        "items": [
          [
            "Сундук",
            500
          ]
        ],
        "total": 11,
        "shown": 1
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "delete_price",
      "data": {
        "name": "Сундук"
      },
      "ok": true,
      "expected": {
        "deleted": "Сундук"
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "delete_price",
      "data": {
        "name": "Сундук"
      },
      "ok": false,
      "expected": null,
      "error": "«Сундук» нет в базе цен"
    },
    {
      "op": "command",
      "name": "set_price",
      "data": {
        "name": "Плохая",
        "price": -5
      },
      "ok": false,
      "expected": null,
      "error": "price: цена не может быть отрицательной"
    },
    {
      "op": "command",
      "name": "set_price",
      "data": {
        "name": "",
        "price": 10
      },
      "ok": false,
      "expected": null,
      "error": "name: нужна непустая строка"
    },
    {
      "op": "command",
      "name": "set_price",
      "data": {
        "name": "Х",
        "price": "abc"
      },
      "ok": false,
      "expected": null,
      "error": "price: нужно целое число"
    },
    {
      "op": "command",
      "name": "set_alias",
      "data": {
        "raw": "Мориоон",
        "target": "Морион"
      },
      "ok": true,
      "expected": {
        "target": "Морион",
        "price": 12000,
        "qty": 0
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_aliases",
      "data": null,
      "ok": true,
      "expected": {
        "aliases": {
          "мориоон": "Морион"
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "set_alias",
      "data": {
        "raw": "Странный камень",
        "target": "Морион"
      },
      "ok": true,
      "expected": {
        "target": "Морион",
        "price": 12000,
        "qty": 3
      },
      "error": ""
    },
    {
      "op": "stats",
      "expected": {
        "gold_picked": 500,
        "items_value": 60202,
        "total": 60702,
        "items_count": 8,
        "unique_items": 3,
        "unknown_items": 1,
        "unknown_count": 2,
        "items": {
          "Морион": 5,
          "Клык орка": 1
        },
        "unknown": {
          "Тёмный кристалл": 2
        },
        "categories": {
          "Трофей": 60202
        },
        "location": "Неизвестно"
      }
    },
    {
      "op": "command",
      "name": "set_alias",
      "data": {
        "raw": "Нет такого",
        "target": "Нет такого"
      },
      "ok": true,
      "expected": {
        "target": "Нет такого",
        "price": 0,
        "qty": 0
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "set_alias",
      "data": {
        "raw": "Тёмный кристалл",
        "target": "Морион"
      },
      "ok": true,
      "expected": {
        "target": "Морион",
        "price": 12000,
        "qty": 2
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "bind_price",
      "data": {
        "raw": "Неизвестный X",
        "canonical": "Клык орка",
        "price": 300
      },
      "ok": true,
      "expected": {
        "qty": 0
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "bind_price",
      "data": {
        "raw": "Неизвестный X",
        "canonical": "Клык орка",
        "price": 0
      },
      "ok": false,
      "expected": null,
      "error": "price: цена должна быть больше нуля"
    },
    {
      "op": "command",
      "name": "remove_unknown",
      "data": {
        "name": "Нет такого"
      },
      "ok": true,
      "expected": {
        "removed": 0
      },
      "error": ""
    },
    {
      "op": "stats",
      "expected": {
        "gold_picked": 500,
        "items_value": 84202,
        "total": 84702,
        "items_count": 8,
        "unique_items": 2,
        "unknown_items": 0,
        "unknown_count": 0,
        "items": {
          "Морион": 7,
          "Клык орка": 1
        },
        "unknown": {},
        "categories": {
          "Трофей": 84202
        },
        "location": "Неизвестно"
      }
    },
    {
      "op": "command",
      "name": "clear_unknown",
      "data": {},
      "ok": true,
      "expected": {
        "cleared": 0
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "clear_aliases",
      "data": {},
      "ok": true,
      "expected": {
        "cleared": 3
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_aliases",
      "data": {},
      "ok": true,
      "expected": {
        "aliases": {}
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "set_settings",
      "data": {
        "values": {
          "engine": {
            "fuzzy_threshold": 0.9
          },
          "cards": {
            "sign_price": 1000
          },
          "x_new": 7
        }
      },
      "ok": true,
      "expected": {
        "settings": {
          "hud": {
            "x": 100,
            "y": 100,
            "opacity": 0.92,
            "compact": false,
            "font_size": 11,
            "scale": 1.0,
            "theme": "royal",
            "collapsed": true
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
            "fuzzy_threshold": 0.9,
            "fuzzy_max_distance": 2,
            "ocr_scale": 2,
            "excluded_locations": [
              "Столица Варлон",
              "Аранта",
              "Башня Ксеноса"
            ],
            "exp_enabled": true,
            "exp_hud": true
          },
          "trace": {
            "ocr": true
          },
          "alerts": {
            "enabled": true,
            "volume": 0.8,
            "tiers": [
              {
                "threshold": 5000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 10000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 30000,
                "sound": "game.mp3",
                "animation": "coins"
              },
              {
                "threshold": 100000,
                "sound": "game.mp3",
                "animation": "fireworks"
              },
              {
                "threshold": 1000000,
                "sound": "game.mp3",
                "animation": "cards"
              }
            ]
          },
          "fx": {
            "threshold": 0,
            "duration_seconds": 2.2,
            "intensity": 1.0,
            "monitor": 0
          },
          "wizard": {
            "done": false
          },
          "cards": {
            "sign_price": 1000
          },
          "x_new": 7
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_settings",
      "data": null,
      "ok": true,
      "expected": {
        "settings": {
          "hud": {
            "x": 100,
            "y": 100,
            "opacity": 0.92,
            "compact": false,
            "font_size": 11,
            "scale": 1.0,
            "theme": "royal",
            "collapsed": true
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
            "fuzzy_threshold": 0.9,
            "fuzzy_max_distance": 2,
            "ocr_scale": 2,
            "excluded_locations": [
              "Столица Варлон",
              "Аранта",
              "Башня Ксеноса"
            ],
            "exp_enabled": true,
            "exp_hud": true
          },
          "trace": {
            "ocr": true
          },
          "alerts": {
            "enabled": true,
            "volume": 0.8,
            "tiers": [
              {
                "threshold": 5000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 10000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 30000,
                "sound": "game.mp3",
                "animation": "coins"
              },
              {
                "threshold": 100000,
                "sound": "game.mp3",
                "animation": "fireworks"
              },
              {
                "threshold": 1000000,
                "sound": "game.mp3",
                "animation": "cards"
              }
            ]
          },
          "fx": {
            "threshold": 0,
            "duration_seconds": 2.2,
            "intensity": 1.0,
            "monitor": 0
          },
          "wizard": {
            "done": false
          },
          "cards": {
            "sign_price": 1000
          },
          "x_new": 7
        },
        "sounds": [
          "game.mp3",
          "note.ogg",
          "win.wav"
        ],
        "animations": [
          "none",
          "sparks",
          "coins",
          "fireworks",
          "meteors",
          "lightning",
          "cards"
        ],
        "no_sound": "Без звука"
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_prices",
      "data": {
        "query": "карта"
      },
      "ok": true,
      "expected": {
        "items": [
          [
            "Карта: Лёд",
            3000
          ],
          [
            "Карта: Огненный шар",
            2000
          ]
        ],
        "total": 10,
        "shown": 2
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "set_settings",
      "data": {
        "values": {}
      },
      "ok": false,
      "expected": null,
      "error": "values: нужен непустой словарь настроек"
    },
    {
      "op": "command",
      "name": "set_settings",
      "data": {
        "values": "bad"
      },
      "ok": false,
      "expected": null,
      "error": "values: нужен непустой словарь настроек"
    },
    {
      "op": "command",
      "name": "preview_sound",
      "data": {
        "name": "game.mp3"
      },
      "ok": true,
      "expected": {},
      "error": ""
    },
    {
      "op": "command",
      "name": "preview_sound",
      "data": {
        "name": "Без звука"
      },
      "ok": true,
      "expected": {},
      "error": ""
    },
    {
      "op": "command",
      "name": "preview_sound",
      "data": {
        "name": "missing"
      },
      "ok": false,
      "expected": null,
      "error": "звук «missing» не найден"
    },
    {
      "op": "command",
      "name": "get_regions",
      "data": null,
      "ok": true,
      "expected": {
        "window_title": "NoSuchGameWindowZZZ",
        "client_size": [
          1920,
          1080
        ],
        "chat": [
          10,
          20,
          400,
          300
        ],
        "location": [
          500,
          40,
          800,
          70
        ],
        "exp": null
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "reload_regions",
      "data": null,
      "ok": true,
      "expected": {},
      "error": ""
    },
    {
      "op": "command",
      "name": "check_regions",
      "data": null,
      "ok": false,
      "expected": null,
      "error": "окно игры не найдено"
    },
    {
      "op": "command",
      "name": "get_sessions",
      "data": {
        "limit": 10
      },
      "ok": true,
      "expected": {
        "history": [
          {
            "file": "session_20260102_110000.json",
            "date": "2026-01-02 11:00",
            "duration_seconds": 1800,
            "gold_picked": 20000,
            "items_value": 30000,
            "total": 50000,
            "per_hour": 100000,
            "items_count": 4,
            "unknown_items": 1,
            "location": "Шахты",
            "locations": [
              "Шахты"
            ]
          },
          {
            "file": "session_20260101_100000.json",
            "date": "2026-01-01 10:00",
            "duration_seconds": 3600,
            "gold_picked": 100000,
            "items_value": 50000,
            "total": 150000,
            "per_hour": 150000,
            "items_count": 10,
            "unknown_items": 0,
            "location": "Пещеры",
            "locations": [
              "Аранта",
              "Пещеры"
            ]
          }
        ],
        "best": {
          "file": "session_20260101_100000.json",
          "date": "2026-01-01 10:00",
          "duration_seconds": 3600,
          "gold_picked": 100000,
          "items_value": 50000,
          "total": 150000,
          "per_hour": 150000,
          "items_count": 10,
          "unknown_items": 0,
          "location": "Пещеры",
          "locations": [
            "Аранта",
            "Пещеры"
          ]
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_sessions",
      "data": {
        "limit": 1
      },
      "ok": true,
      "expected": {
        "history": [
          {
            "file": "session_20260102_110000.json",
            "date": "2026-01-02 11:00",
            "duration_seconds": 1800,
            "gold_picked": 20000,
            "items_value": 30000,
            "total": 50000,
            "per_hour": 100000,
            "items_count": 4,
            "unknown_items": 1,
            "location": "Шахты",
            "locations": [
              "Шахты"
            ]
          }
        ],
        "best": {
          "file": "session_20260101_100000.json",
          "date": "2026-01-01 10:00",
          "duration_seconds": 3600,
          "gold_picked": 100000,
          "items_value": 50000,
          "total": 150000,
          "per_hour": 150000,
          "items_count": 10,
          "unknown_items": 0,
          "location": "Пещеры",
          "locations": [
            "Аранта",
            "Пещеры"
          ]
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_session",
      "data": {
        "file": "session_20260101_100000.json"
      },
      "ok": true,
      "expected": {
        "session": {
          "saved_at": "2026-01-01T10:00:00",
          "elapsed_seconds": 3600,
          "gold_picked": 100000,
          "items_value": 50000,
          "total": 150000,
          "per_hour": 150000,
          "items_count": 10,
          "unique_items": 2,
          "unknown_items": 0,
          "unknown_count": 0,
          "location": "Пещеры",
          "items": {
            "Морион": 5,
            "Клык орка": 5
          },
          "unknown": {},
          "categories": {
            "Трофей": 50000
          },
          "location_stats": [
            {
              "location": "Пещеры",
              "gold": 100000,
              "items_value": 50000,
              "total": 150000,
              "seconds": 3000,
              "per_hour": 180000,
              "is_current": false
            },
            {
              "location": "Аранта",
              "gold": 0,
              "items_value": 0,
              "total": 0,
              "seconds": 600,
              "per_hour": 0,
              "is_current": false
            }
          ],
          "event_log": [
            {
              "type": "item",
              "name": "Морион",
              "quantity": 5,
              "price": 10000,
              "total": 50000,
              "time": "10:00:00",
              "location": "Пещеры"
            }
          ]
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_session",
      "data": {
        "file": "session_00000000_000000.json"
      },
      "ok": false,
      "expected": null,
      "error": "сессия «session_00000000_000000.json» не найдена"
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "group": "",
        "location": ""
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "",
        "location": "",
        "sessions": 2,
        "total": 200000,
        "gold": 120000,
        "items_value": 80000,
        "seconds": 5400,
        "per_hour": 133333,
        "gold_per_hour": 80000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          },
          {
            "location": "Шахты",
            "seconds": 1800,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "per_hour": 100000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ],
          [
            "Ключ Каменный",
            4,
            30000
          ]
        ],
        "buckets": [
          {
            "label": "2026-01",
            "sessions": 2,
            "total": 200000,
            "gold": 120000,
            "items_value": 80000,
            "seconds": 5400,
            "per_hour": 133333
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "group": "day"
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "day",
        "location": "",
        "sessions": 2,
        "total": 200000,
        "gold": 120000,
        "items_value": 80000,
        "seconds": 5400,
        "per_hour": 133333,
        "gold_per_hour": 80000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          },
          {
            "location": "Шахты",
            "seconds": 1800,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "per_hour": 100000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ],
          [
            "Ключ Каменный",
            4,
            30000
          ]
        ],
        "buckets": [
          {
            "label": "2026-01-01",
            "sessions": 1,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "seconds": 3600,
            "per_hour": 150000
          },
          {
            "label": "2026-01-02",
            "sessions": 1,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "seconds": 1800,
            "per_hour": 100000
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "group": "week"
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "week",
        "location": "",
        "sessions": 2,
        "total": 200000,
        "gold": 120000,
        "items_value": 80000,
        "seconds": 5400,
        "per_hour": 133333,
        "gold_per_hour": 80000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          },
          {
            "location": "Шахты",
            "seconds": 1800,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "per_hour": 100000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ],
          [
            "Ключ Каменный",
            4,
            30000
          ]
        ],
        "buckets": [
          {
            "label": "2026-W01",
            "sessions": 2,
            "total": 200000,
            "gold": 120000,
            "items_value": 80000,
            "seconds": 5400,
            "per_hour": 133333
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "group": "month"
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "month",
        "location": "",
        "sessions": 2,
        "total": 200000,
        "gold": 120000,
        "items_value": 80000,
        "seconds": 5400,
        "per_hour": 133333,
        "gold_per_hour": 80000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          },
          {
            "location": "Шахты",
            "seconds": 1800,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "per_hour": 100000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ],
          [
            "Ключ Каменный",
            4,
            30000
          ]
        ],
        "buckets": [
          {
            "label": "2026-01",
            "sessions": 2,
            "total": 200000,
            "gold": 120000,
            "items_value": 80000,
            "seconds": 5400,
            "per_hour": 133333
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "group": "year"
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "year",
        "location": "",
        "sessions": 2,
        "total": 200000,
        "gold": 120000,
        "items_value": 80000,
        "seconds": 5400,
        "per_hour": 133333,
        "gold_per_hour": 80000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          },
          {
            "location": "Шахты",
            "seconds": 1800,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "per_hour": 100000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ],
          [
            "Ключ Каменный",
            4,
            30000
          ]
        ],
        "buckets": [
          {
            "label": "2026",
            "sessions": 2,
            "total": 200000,
            "gold": 120000,
            "items_value": 80000,
            "seconds": 5400,
            "per_hour": 133333
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 365
      },
      "ok": true,
      "expected": {
        "days": 365,
        "group": "",
        "location": "",
        "sessions": 2,
        "total": 200000,
        "gold": 120000,
        "items_value": 80000,
        "seconds": 5400,
        "per_hour": 133333,
        "gold_per_hour": 80000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          },
          {
            "location": "Шахты",
            "seconds": 1800,
            "total": 50000,
            "gold": 20000,
            "items_value": 30000,
            "per_hour": 100000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ],
          [
            "Ключ Каменный",
            4,
            30000
          ]
        ],
        "buckets": [
          {
            "label": "2026-01",
            "sessions": 2,
            "total": 200000,
            "gold": 120000,
            "items_value": 80000,
            "seconds": 5400,
            "per_hour": 133333
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "location": "Пещеры"
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "",
        "location": "Пещеры",
        "sessions": 1,
        "total": 150000,
        "gold": 100000,
        "items_value": 50000,
        "seconds": 3000,
        "per_hour": 180000,
        "gold_per_hour": 120000,
        "locations": [
          {
            "location": "Пещеры",
            "seconds": 3000,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "per_hour": 180000
          }
        ],
        "items": [
          [
            "Морион",
            5,
            50000
          ]
        ],
        "buckets": [
          {
            "label": "2026-01",
            "sessions": 1,
            "total": 150000,
            "gold": 100000,
            "items_value": 50000,
            "seconds": 3000,
            "per_hour": 180000
          }
        ],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "days": 0,
        "location": "Другая"
      },
      "ok": true,
      "expected": {
        "days": 0,
        "group": "",
        "location": "Другая",
        "sessions": 0,
        "total": 0,
        "gold": 0,
        "items_value": 0,
        "seconds": 0,
        "per_hour": 0,
        "gold_per_hour": 0,
        "locations": [],
        "items": [],
        "buckets": [],
        "exp": 0,
        "exp_per_hour": 0,
        "kills": 0,
        "monsters": []
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_analytics",
      "data": {
        "group": "hour"
      },
      "ok": false,
      "expected": null,
      "error": "group: ожидается day, week, month или year"
    },
    {
      "op": "command",
      "name": "export_session",
      "data": {
        "file": "session_20260101_100000.json"
      },
      "ok": true,
      "expected": {
        "path": "<TMP>\\sessions\\session_20260101_100000.json"
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "export_session",
      "data": {
        "file": "session_00000000_000000.json"
      },
      "ok": false,
      "expected": null,
      "error": "сессия «session_00000000_000000.json» не найдена"
    },
    {
      "op": "command",
      "name": "export_backup",
      "data": null,
      "ok": true,
      "expected": {
        "path": "<TMP>\\loottrack-backup-<STAMP>.zip"
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "delete_session",
      "data": {
        "file": "session_20260101_100000.json"
      },
      "ok": true,
      "expected": {
        "deleted": true,
        "file": "session_20260101_100000.json",
        "reset": false
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_sessions",
      "data": {},
      "ok": true,
      "expected": {
        "history": [
          {
            "file": "session_20260102_110000.json",
            "date": "2026-01-02 11:00",
            "duration_seconds": 1800,
            "gold_picked": 20000,
            "items_value": 30000,
            "total": 50000,
            "per_hour": 100000,
            "items_count": 4,
            "unknown_items": 1,
            "location": "Шахты",
            "locations": [
              "Шахты"
            ]
          }
        ],
        "best": {
          "file": "session_20260102_110000.json",
          "date": "2026-01-02 11:00",
          "duration_seconds": 1800,
          "gold_picked": 20000,
          "items_value": 30000,
          "total": 50000,
          "per_hour": 100000,
          "items_count": 4,
          "unknown_items": 1,
          "location": "Шахты",
          "locations": [
            "Шахты"
          ]
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "delete_session",
      "data": {
        "file": "session_00000000_000000.json"
      },
      "ok": true,
      "expected": {
        "deleted": false,
        "file": "session_00000000_000000.json",
        "reset": false
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "clear_history",
      "data": null,
      "ok": true,
      "expected": {
        "removed": 1
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_sessions",
      "data": {},
      "ok": true,
      "expected": {
        "history": [],
        "best": null
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "reset",
      "data": null,
      "ok": true,
      "expected": {},
      "error": ""
    },
    {
      "op": "stats",
      "expected": {
        "gold_picked": 0,
        "items_value": 0,
        "total": 0,
        "items_count": 0,
        "unique_items": 0,
        "unknown_items": 0,
        "unknown_count": 0,
        "items": {},
        "unknown": {},
        "categories": {},
        "location": "Неизвестно"
      }
    },
    {
      "op": "command",
      "name": "reset_settings",
      "data": null,
      "ok": true,
      "expected": {
        "settings": {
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
            "excluded_locations": [
              "Столица Варлон",
              "Аранта",
              "Башня Ксеноса"
            ],
            "exp_enabled": true,
            "exp_hud": true
          },
          "trace": {
            "ocr": true
          },
          "alerts": {
            "enabled": true,
            "volume": 0.8,
            "tiers": [
              {
                "threshold": 5000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 10000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 30000,
                "sound": "game.mp3",
                "animation": "coins"
              },
              {
                "threshold": 100000,
                "sound": "game.mp3",
                "animation": "fireworks"
              },
              {
                "threshold": 1000000,
                "sound": "game.mp3",
                "animation": "cards"
              }
            ]
          },
          "fx": {
            "threshold": 0,
            "duration_seconds": 2.2,
            "intensity": 1.0,
            "monitor": 0
          },
          "wizard": {
            "done": false
          },
          "cards": {
            "sign_price": 50000
          }
        }
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "get_settings",
      "data": null,
      "ok": true,
      "expected": {
        "settings": {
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
            "excluded_locations": [
              "Столица Варлон",
              "Аранта",
              "Башня Ксеноса"
            ],
            "exp_enabled": true,
            "exp_hud": true
          },
          "trace": {
            "ocr": true
          },
          "alerts": {
            "enabled": true,
            "volume": 0.8,
            "tiers": [
              {
                "threshold": 5000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 10000,
                "sound": "game.mp3",
                "animation": "none"
              },
              {
                "threshold": 30000,
                "sound": "game.mp3",
                "animation": "coins"
              },
              {
                "threshold": 100000,
                "sound": "game.mp3",
                "animation": "fireworks"
              },
              {
                "threshold": 1000000,
                "sound": "game.mp3",
                "animation": "cards"
              }
            ]
          },
          "fx": {
            "threshold": 0,
            "duration_seconds": 2.2,
            "intensity": 1.0,
            "monitor": 0
          },
          "wizard": {
            "done": false
          },
          "cards": {
            "sign_price": 50000
          }
        },
        "sounds": [
          "game.mp3",
          "note.ogg",
          "win.wav"
        ],
        "animations": [
          "none",
          "sparks",
          "coins",
          "fireworks",
          "meteors",
          "lightning",
          "cards"
        ],
        "no_sound": "Без звука"
      },
      "error": ""
    },
    {
      "op": "command",
      "name": "неизвестная",
      "data": {},
      "ok": false,
      "expected": null,
      "error": "неизвестная команда: неизвестная"
    }
  ],
  "extra": {
    "reload_calls": 1,
    "audio_played": [
      "game.mp3",
      null
    ],
    "audio_volume": 0.8,
    "sessions_dir_files": [
      "history.json"
    ],
    "backup_exists": true,
    "price_after_reset": 12000
  }
}
===== END FILE: ui-rune/tests/fixtures/engine/commands_cases.json =====


===== FILE: ui-rune/tests/fixtures/engine/exp_cases.json (658 lines, 18115 bytes) =====
{
  "cases": [
    {
      "name": "basic_and_spaces",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:50 Жук Носорог погибает. Получено опыта: 105.",
            "20:39:55 Кабан погибает. Получено опыта: 1 234.",
            "мусор без строки",
            "20:39:56 Крыса погибает. Получено опыта: 0.",
            "20:39:57 Я погибает. Получено опыта: 5."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Луговая Жужа",
              "exp": 14,
              "time": "20:39:28"
            },
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": "20:39:50"
            },
            {
              "monster": "Кабан",
              "exp": 1234,
              "time": "20:39:55"
            }
          ],
          "dropped": 2,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "prime_dedupe",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "prime",
          "lines": [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70.",
            "20:39:34 Кабан погибает. Получено опыта: 124."
          ]
        }
      ],
      "expected": [
        {
          "count": 2,
          "dropped": 0,
          "duplicates": 0
        },
        {
          "events": [],
          "dropped": 0,
          "duplicates": 1
        },
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 124,
              "time": "20:39:34"
            }
          ],
          "dropped": 0,
          "duplicates": 3
        }
      ]
    },
    {
      "name": "two_kills_same_second",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:56 Желудь погибает. Получено опыта: 70.",
            "20:39:56 Желудь погибает. Получено опыта: 70."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:56 Желудь погибает. Получено опыта: 70.",
            "20:39:56 Желудь погибает. Получено опыта: 70."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Желудь",
              "exp": 70,
              "time": "20:39:56"
            },
            {
              "monster": "Желудь",
              "exp": 70,
              "time": "20:39:56"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        },
        {
          "events": [],
          "dropped": 0,
          "duplicates": 2
        }
      ]
    },
    {
      "name": "no_time_and_ocr_noise",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "Кабан погибает. Получено опыта: 70.",
            "Кабан погибает. Получено опыта: 70.",
            "2O:39:28 Жук погибает. Получено опыта: 55.",
            "Кабан погибает. Получено опыта: 1 000."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:41:00 Кабан погибает. Получено опыта: 70."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": ""
            },
            {
              "monster": "Жук",
              "exp": 55,
              "time": ""
            },
            {
              "monster": "Кабан",
              "exp": 1000,
              "time": ""
            }
          ],
          "dropped": 0,
          "duplicates": 1
        },
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:41:00"
            }
          ],
          "dropped": 0,
          "duplicates": 1
        }
      ]
    },
    {
      "name": "old_history_and_out_of_order",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:00 Кабан погибает. Получено опыта: 70.",
            "20:39:05 Жук Носорог погибает. Получено опыта: 105.",
            "20:38:50 Старый моб погибает. Получено опыта: 5.",
            "20:39:02 Ранний моб погибает. Получено опыта: 7."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:39:00"
            },
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": "20:39:05"
            },
            {
              "monster": "Ранний моб",
              "exp": 7,
              "time": "20:39:02"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "reset_clears_state",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:00 Кабан погибает. Получено опыта: 70.",
            "20:39:01 Я погибает. Получено опыта: 5."
          ]
        },
        {
          "op": "reset"
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:00 Кабан погибает. Получено опыта: 70."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:39:00"
            }
          ],
          "dropped": 1,
          "duplicates": 0
        },
        {},
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:39:00"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "future_noise",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "10:00:00 Кабан погибает. Получено опыта: 70.",
            "15:00:00 Далёкий моб погибает. Получено опыта: 80.",
            "10:00:05 Жук погибает. Получено опыта: 90."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "10:00:00"
            },
            {
              "monster": "Жук",
              "exp": 90,
              "time": "10:00:05"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "clock_rescue",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "15:00:00 Старый моб погибает. Получено опыта: 10.",
            "11:59:00 Свежий моб погибает. Получено опыта: 20.",
            "15:00:00 Старый моб погибает. Получено опыта: 10."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Старый моб",
              "exp": 10,
              "time": "15:00:00"
            },
            {
              "monster": "Свежий моб",
              "exp": 20,
              "time": "11:59:00"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "midnight_wrap",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "23:59:58 Кабан погибает. Получено опыта: 70.",
            "00:00:01 Жук погибает. Получено опыта: 80.",
            "00:00:03 Кабан погибает. Получено опыта: 70."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "23:59:58"
            },
            {
              "monster": "Жук",
              "exp": 80,
              "time": "00:00:01"
            },
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "00:00:03"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "names_and_junk",
      "clock": "12:00:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:50:00 «Кабан» погибает. Получено опыта: 70.",
            "20:50:01 -Жук- погибает. Получено опыта: 5.",
            "20:50:02 ... погибает. Получено опыта: 5.",
            "20:50:03 1 погибает. Получено опыта: 5.",
            "20:50:04 Жук-Носорог погибает. Получено опыта: 1 234.",
            "20:50:05 Кабан ПОГИБАЕТ. ПОЛУЧЕНО ОПЫТА: 70.",
            "20:50:06 Кабан погибает. Получено опыта - 70."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:50:00"
            },
            {
              "monster": "Жук",
              "exp": 5,
              "time": "20:50:01"
            },
            {
              "monster": "Жук-Носорог",
              "exp": 1234,
              "time": "20:50:04"
            },
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:50:05"
            },
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "20:50:06"
            }
          ],
          "dropped": 2,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "kill_only_basic",
      "clock": "15:05:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает.",
            "15:05:01 Мерцающая Жужа погибает.",
            "15:05:02 Кабан погибает!",
            "15:05:03 Крыса погибает. Получено опыта: 0.",
            "15:05:04 ... погибает.",
            "15:05:05 Я погибает.",
            "15:05:06 Жук Носорог погибает. Получено опыта: 105."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Мерцающая Жужа",
              "exp": 0,
              "time": "15:04:58"
            },
            {
              "monster": "Мерцающая Жужа",
              "exp": 0,
              "time": "15:05:00"
            },
            {
              "monster": "Мерцающая Жужа",
              "exp": 0,
              "time": "15:05:01"
            },
            {
              "monster": "Кабан",
              "exp": 0,
              "time": "15:05:02"
            },
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": "15:05:06"
            }
          ],
          "dropped": 3,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "kill_only_prime_dedupe",
      "clock": "15:05:00",
      "steps": [
        {
          "op": "prime",
          "lines": [
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает.",
            "15:05:02 Жук погибает."
          ]
        }
      ],
      "expected": [
        {
          "count": 2,
          "dropped": 0,
          "duplicates": 0
        },
        {
          "events": [],
          "dropped": 0,
          "duplicates": 1
        },
        {
          "events": [
            {
              "monster": "Жук",
              "exp": 0,
              "time": "15:05:02"
            }
          ],
          "dropped": 0,
          "duplicates": 3
        }
      ]
    },
    {
      "name": "kill_only_two_same_second",
      "clock": "15:05:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "15:05:10 Желудь погибает.",
            "15:05:10 Желудь погибает."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "15:05:10 Желудь погибает.",
            "15:05:10 Желудь погибает."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Желудь",
              "exp": 0,
              "time": "15:05:10"
            },
            {
              "monster": "Желудь",
              "exp": 0,
              "time": "15:05:10"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        },
        {
          "events": [],
          "dropped": 0,
          "duplicates": 2
        }
      ]
    },
    {
      "name": "mixed_exp_and_kill_only",
      "clock": "15:05:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "15:05:10 Кабан погибает. Получено опыта: 70.",
            "15:05:11 Мерцающая Жужа погибает.",
            "15:05:12 Жук Носорог погибает. Получено опыта: 105.",
            "15:05:13 Мерцающая Жужа погибает.",
            "15:05:14 Крыса погибает. Получено опыта: 0."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 70,
              "time": "15:05:10"
            },
            {
              "monster": "Мерцающая Жужа",
              "exp": 0,
              "time": "15:05:11"
            },
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": "15:05:12"
            },
            {
              "monster": "Мерцающая Жужа",
              "exp": 0,
              "time": "15:05:13"
            }
          ],
          "dropped": 1,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "kill_only_no_time_dedupe",
      "clock": "15:05:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "Мерцающая Жужа погибает.",
            "Мерцающая Жужа погибает.",
            "Жук погибает.",
            "2O:39:28 Паук погибает."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Мерцающая Жужа",
              "exp": 0,
              "time": ""
            },
            {
              "monster": "Жук",
              "exp": 0,
              "time": ""
            },
            {
              "monster": "Паук",
              "exp": 0,
              "time": ""
            }
          ],
          "dropped": 0,
          "duplicates": 1
        }
      ]
    }
  ]
}
===== END FILE: ui-rune/tests/fixtures/engine/exp_cases.json =====


===== FILE: ui-rune/tests/fixtures/engine/monster_cases.json (489 lines, 12728 bytes) =====
{
  "names": [
    "Гог",
    "Жук",
    "Жук Носорог",
    "Огр",
    "Орк",
    "Уж",
    "Кабан",
    "Кабан (спутник)",
    "Кабан Вожак",
    "Бешеный Кабан",
    "Дикий Кабан",
    "Молодой Кабан",
    "Слепой Кабан",
    "Луговая Жужа",
    "Мерцающая Жужа",
    "Слепая Жужа",
    "Болотная Жужа",
    "Ночная Жужа",
    "Песчаная Жужа",
    "Самка Жужа",
    "Жужа-падальщик",
    "Жужа Вредитель",
    "Зомби",
    "Зомби Воин",
    "Зомби воин",
    "Зомби Утопленник",
    "Зомби Фермер",
    "Зомби (квест)",
    "Огненный Гролинг",
    "Огненный гролинг",
    "Гролинг",
    "Атакующий Гролинг",
    "Чёрный Скарабей",
    "Чёрный скарабей",
    "Скарабей",
    "Зловещий Скарабей",
    "Золотой Скарабей",
    "Ядовитый Таракан",
    "Ядовитый Таракан (спутник)",
    "Активный топливный элемент",
    "Алиса",
    "Алиса (Закулисье)",
    "Альфа-кусака",
    "Гоблин-мародёр",
    "Гоблин-мародёр (квест)",
    "Гоблин",
    "Росинка",
    "Бигбен (Закулисье, усиленный)"
  ],
  "threshold": 0.82,
  "resolves": [
    {
      "query": "Кабан",
      "expected": "Кабан"
    },
    {
      "query": "кабан",
      "expected": "Кабан"
    },
    {
      "query": "КАБАН.",
      "expected": "Кабан"
    },
    {
      "query": "Луговая Жужа",
      "expected": "Луговая Жужа"
    },
    {
      "query": "Луговая Жужа.",
      "expected": "Луговая Жужа"
    },
    {
      "query": "Луковая Жужа",
      "expected": "Луговая Жужа"
    },
    {
      "query": "Луковая Жужа!",
      "expected": "Луговая Жужа"
    },
    {
      "query": "Мерцающая Жужа",
      "expected": "Мерцающая Жужа"
    },
    {
      "query": "Мерцаюшая Жужа",
      "expected": "Мерцающая Жужа"
    },
    {
      "query": "Жук Носорог",
      "expected": "Жук Носорог"
    },
    {
      "query": "Жук Насорог",
      "expected": "Жук Носорог"
    },
    {
      "query": "Жук-Носорог",
      "expected": "Жук Носорог"
    },
    {
      "query": "Кабан ООО",
      "expected": "Кабан"
    },
    {
      "query": "Кабан ааа",
      "expected": "Кабан"
    },
    {
      "query": "Кабан длинноеслово",
      "expected": "Кабан длинноеслово"
    },
    {
      "query": "Зомби воин",
      "expected": "Зомби Воин"
    },
    {
      "query": "ЗОМБИ ВОИН",
      "expected": "Зомби Воин"
    },
    {
      "query": "Огненный гролинг",
      "expected": "Огненный Гролинг"
    },
    {
      "query": "Чёрный скарабей",
      "expected": "Чёрный Скарабей"
    },
    {
      "query": "Черный Скарабей",
      "expected": "Чёрный Скарабей"
    },
    {
      "query": "Уж",
      "expected": "Уж"
    },
    {
      "query": "Ужь",
      "expected": "Ужь"
    },
    {
      "query": "Жук",
      "expected": "Жук"
    },
    {
      "query": "Жуи",
      "expected": "Жуи"
    },
    {
      "query": "Орк",
      "expected": "Орк"
    },
    {
      "query": "Орки",
      "expected": "Орк"
    },
    {
      "query": "Огр",
      "expected": "Огр"
    },
    {
      "query": "Огп",
      "expected": "Огп"
    },
    {
      "query": "Гог",
      "expected": "Гог"
    },
    {
      "query": "Гоги",
      "expected": "Гог"
    },
    {
      "query": "Кабан (спутник",
      "expected": "Кабан (спутник)"
    },
    {
      "query": "Кабан (спутник)",
      "expected": "Кабан (спутник)"
    },
    {
      "query": "Ядовитый Таракан спутник",
      "expected": "Ядовитый Таракан (спутник)"
    },
    {
      "query": "Ядовитый Таракан (спутник)",
      "expected": "Ядовитый Таракан (спутник)"
    },
    {
      "query": "Активный топливный элеменг",
      "expected": "Активный топливный элемент"
    },
    {
      "query": "Гоблин мародёр",
      "expected": "Гоблин-мародёр"
    },
    {
      "query": "Альфа кусака",
      "expected": "Альфа-кусака"
    },
    {
      "query": "Неизвестный моб",
      "expected": "Неизвестный моб"
    },
    {
      "query": "Бигбен Закулисье усиленный",
      "expected": "Бигбен (Закулисье, усиленный)"
    },
    {
      "query": "",
      "expected": ""
    }
  ],
  "threshold_cases": [
    {
      "threshold": 0.95,
      "resolves": [
        {
          "query": "Луковая Жужа",
          "expected": "Луковая Жужа"
        },
        {
          "query": "Жук Насорог",
          "expected": "Жук Насорог"
        },
        {
          "query": "Мерцаюшая Жужа",
          "expected": "Мерцаюшая Жужа"
        },
        {
          "query": "Кабан ООО",
          "expected": "Кабан"
        },
        {
          "query": "Кабан",
          "expected": "Кабан"
        },
        {
          "query": "кабан",
          "expected": "Кабан"
        },
        {
          "query": "Зомби воин",
          "expected": "Зомби Воин"
        }
      ]
    }
  ],
  "parser_cases": [
    {
      "name": "canonicalizes_ocr_variants",
      "threshold": 0.82,
      "clock": "20:40:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
            "20:39:30 Кабан ООО погибает.",
            "20:39:31 Неизвестный моб погибает. Получено опыта: 5.",
            "20:39:32 Зомби воин погибает. Получено опыта: 7.",
            "20:39:33 Ужь погибает. Получено опыта: 3.",
            "20:39:34 Уж погибает. Получено опыта: 3."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Луговая Жужа",
              "exp": 14,
              "time": "20:39:28"
            },
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": "20:39:29"
            },
            {
              "monster": "Кабан",
              "exp": 0,
              "time": "20:39:30"
            },
            {
              "monster": "Неизвестный моб",
              "exp": 5,
              "time": "20:39:31"
            },
            {
              "monster": "Зомби Воин",
              "exp": 7,
              "time": "20:39:32"
            },
            {
              "monster": "Ужь",
              "exp": 3,
              "time": "20:39:33"
            },
            {
              "monster": "Уж",
              "exp": 3,
              "time": "20:39:34"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "dedupe_without_time_and_kill_only",
      "threshold": 0.82,
      "clock": "20:40:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "Кабан погибает.",
            "Кабан ООО погибает.",
            "Луковая Жужа погибает.",
            "Луговая Жужа погибает.",
            "Жук Насорог погибает. Получено опыта: 105."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Кабан",
              "exp": 0,
              "time": ""
            },
            {
              "monster": "Луговая Жужа",
              "exp": 0,
              "time": ""
            },
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": ""
            }
          ],
          "dropped": 0,
          "duplicates": 2
        }
      ]
    },
    {
      "name": "prime_then_canonical",
      "threshold": 0.82,
      "clock": "20:40:00",
      "steps": [
        {
          "op": "prime",
          "lines": [
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14."
          ]
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Жук Насорог погибает. Получено опыта: 105."
          ]
        }
      ],
      "expected": [
        {
          "count": 1,
          "dropped": 0,
          "duplicates": 0
        },
        {
          "events": [
            {
              "monster": "Жук Носорог",
              "exp": 105,
              "time": "20:39:29"
            }
          ],
          "dropped": 0,
          "duplicates": 1
        }
      ]
    },
    {
      "name": "threshold_change",
      "threshold": 0.95,
      "clock": "20:40:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14."
          ]
        },
        {
          "op": "set_threshold",
          "threshold": 0.82
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:29 Луковая Жужа погибает. Получено опыта: 14."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Луковая Жужа",
              "exp": 14,
              "time": "20:39:28"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        },
        {
          "threshold": 0.82
        },
        {
          "events": [
            {
              "monster": "Луговая Жужа",
              "exp": 14,
              "time": "20:39:29"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    },
    {
      "name": "reset_keeps_book",
      "threshold": 0.82,
      "clock": "20:40:00",
      "steps": [
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14."
          ]
        },
        {
          "op": "reset"
        },
        {
          "op": "parse_frame",
          "lines": [
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14."
          ]
        }
      ],
      "expected": [
        {
          "events": [
            {
              "monster": "Луговая Жужа",
              "exp": 14,
              "time": "20:39:28"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        },
        {},
        {
          "events": [
            {
              "monster": "Луговая Жужа",
              "exp": 14,
              "time": "20:39:28"
            }
          ],
          "dropped": 0,
          "duplicates": 0
        }
      ]
    }
  ]
}
===== END FILE: ui-rune/tests/fixtures/engine/monster_cases.json =====


===== FILE: ui-rune/tests/fixtures/engine/ocr_expected.json (248 lines, 3579 bytes) =====
{
 "chat_expected": [
  "12:34:56 Получен предмет: Морион (1 шт.}",
  "12:34:57 Поднято 1 250 золота",
  "12:35:10 Получен предмет: Клык орка (2 шт.}",
  "12:35:12 Получен предмет: Неизвестный артефакт (1 wi.)"
 ],
 "location_expected": "Пещеры голбинов",
 "workers": {
  "normalize": [
   {
    "input": "auto",
    "expected": "auto"
   },
   {
    "input": "AUTO",
    "expected": "auto"
   },
   {
    "input": " 3 ",
    "expected": 3
   },
   {
    "input": "2",
    "expected": 2
   },
   {
    "input": 1,
    "expected": 1
   },
   {
    "input": 5,
    "expected": 5
   },
   {
    "input": 0,
    "expected": "auto"
   },
   {
    "input": 6,
    "expected": "auto"
   },
   {
    "input": -1,
    "expected": "auto"
   },
   {
    "input": true,
    "expected": "auto"
   },
   {
    "input": false,
    "expected": "auto"
   },
   {
    "input": 2.0,
    "expected": 2
   },
   {
    "input": 2.5,
    "expected": "auto"
   },
   {
    "input": "abc",
    "expected": "auto"
   },
   {
    "input": null,
    "expected": "auto"
   }
  ],
  "select": [
   {
    "setting": "auto",
    "current": 1,
    "bands": 3,
    "last_chat_ms": 150,
    "drops": 0,
    "expected": [
     3,
     "медленно 150 мс"
    ]
   },
   {
    "setting": "auto",
    "current": 1,
    "bands": 1,
    "last_chat_ms": 150,
    "drops": 5,
    "expected": [
     1,
     ""
    ]
   },
   {
    "setting": "auto",
    "current": 1,
    "bands": 5,
    "last_chat_ms": 50,
    "drops": 3,
    "expected": [
     5,
     "дропы 3/5 с"
    ]
   },
   {
    "setting": "auto",
    "current": 3,
    "bands": 5,
    "last_chat_ms": 50,
    "drops": 0,
    "expected": [
     3,
     ""
    ]
   },
   {
    "setting": "auto",
    "current": 3,
    "bands": 5,
    "last_chat_ms": 150,
    "drops": 0,
    "expected": [
     5,
     "медленно 150 мс"
    ]
   },
   {
    "setting": "auto",
    "current": 2,
    "bands": 1,
    "last_chat_ms": 200,
    "drops": 9,
    "expected": [
     2,
     ""
    ]
   },
   {
    "setting": "auto",
    "current": 5,
    "bands": 5,
    "last_chat_ms": 200,
    "drops": 9,
    "expected": [
     5,
     "медленно 200 мс"
    ]
   },
   {
    "setting": 2,
    "current": 1,
    "bands": 5,
    "last_chat_ms": 200,
    "drops": 9,
    "expected": [
     2,
     ""
    ]
   },
   {
    "setting": "auto",
    "current": 1,
    "bands": 4,
    "last_chat_ms": 100,
    "drops": 0,
    "expected": [
     1,
     ""
    ]
   }
  ]
 },
 "split_bands": [
  {
   "parts": 1,
   "image": "ocr_chat.png",
   "scale": 2,
   "expected": [
    [
     0,
     240
    ]
   ]
  },
  {
   "parts": 2,
   "image": "ocr_chat.png",
   "scale": 2,
   "expected": [
    [
     0,
     114
    ],
    [
     114,
     240
    ]
   ]
  },
  {
   "parts": 3,
   "image": "ocr_chat.png",
   "scale": 2,
   "expected": [
    [
     0,
     60
    ],
    [
     60,
     168
    ],
    [
     168,
     240
    ]
   ]
  },
  {
   "parts": 5,
   "image": "ocr_chat.png",
   "scale": 2,
   "expected": [
    [
     0,
     60
    ],
    [
     60,
     114
    ],
    [
     114,
     168
    ],
    [
     168,
     240
    ]
   ]
  }
 ],
 "chat_preprocessed_size": [
  1400,
  240
 ]
}
===== END FILE: ui-rune/tests/fixtures/engine/ocr_expected.json =====


===== FILE: ui-rune/tests/fixtures/engine/parser_cases.json (2357 lines, 54579 bytes) =====
{
 "description": "ChatParser + PriceBook cases generated from Python reference",
 "cases": [
  {
   "name": "item_line",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "item_line_without_colon",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет Морион"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "truncated_timestamp_keeps_item",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Морион (1 шт.)",
      "4:57 Получен предмет: Морион (3 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 3,
       "price": 9900,
       "total": 29700,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "truncated_timestamp_keeps_gold",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Поднято 1 250 золота",
      "4:57 Поднято 300 золота"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "gold",
       "amount": 1250,
       "time": "12:34:56",
       "location": "Локация"
      },
      {
       "kind": "gold",
       "amount": 300,
       "time": "12:34:56",
       "location": "Локация"
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "gold_ocr_zopota",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "00:27:43 Поднято 375 зопота ®"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "gold",
       "amount": 375,
       "time": "00:27:43",
       "location": "Локация"
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "quantity_stripped",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Ключ Каменный (3 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 3,
       "price": 1500,
       "total": 4500,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "ocr_letter_quantity",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Ключ Каменный (ХО шт.)",
      "12:34:57 Получен предмет: Ключ Каменный (Х2 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 10,
       "price": 1500,
       "total": 15000,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 12,
       "price": 1500,
       "total": 18000,
       "time": "12:34:57",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "multiplier_form",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:58 Получен предмет: Ключ Каменный х3"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 3,
       "price": 1500,
       "total": 4500,
       "time": "12:34:58",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "ocr_digit_fixes",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Ключ Каменный (ЗО шт.)",
      "12:34:57 Получен предмет: Ключ Каменный (бО шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 30,
       "price": 1500,
       "total": 45000,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 60,
       "price": 1500,
       "total": 90000,
       "time": "12:34:57",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "quantity_glued",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:59 Получен предмет: Морион 8бшт"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион 8бшт",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:59",
       "location": "Локация",
       "ratio": 0.706
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "gold_line",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:00 Поднято 1 250 золота"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "gold",
       "amount": 1250,
       "time": "12:35:00",
       "location": "Локация"
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "gold_line_no_spaces",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:00 Поднято 1250 золота"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "gold",
       "amount": 1250,
       "time": "12:35:00",
       "location": "Локация"
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "unknown_item",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:10 Получен предмет: Неизвестный артефакт (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Неизвестный артефакт",
       "raw_name": "Неизвестный артефакт",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "12:35:10",
       "location": "Локация",
       "ratio": 0.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "noise_suffix",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:10 Получен предмет: Клык орка ООО (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Клык орка",
       "raw_name": "Клык орка ООО",
       "quantity": 1,
       "price": 202,
       "total": 202,
       "time": "12:35:10",
       "location": "Локация",
       "ratio": 0.818
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "translit",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:10 Получен предмет: Moрион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Moрион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:10",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "garbage_dropped",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:10 Получен предмет: .. (1 шт.)",
      "12:35:11 Получен предмет: 1234 (1 шт.)",
      "не то и не это"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [],
     "dropped": 2,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "duplicate_line",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 1
    }
   ]
  },
  {
   "name": "same_line_twice_frame",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)",
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "same_line_next_frame",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)",
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 1
    }
   ]
  },
  {
   "name": "prime_and_new",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "prime",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ]
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:36:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "count": 1,
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 1
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:36:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 1
    }
   ]
  },
  {
   "name": "reset_allows_again",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "reset"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 1
    },
    {
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "mixed_frame",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)",
      "12:35:21 Поднято 500 золота",
      "12:35:22 Получен предмет: Неизвестный артефакт (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "gold",
       "amount": 500,
       "time": "12:35:21",
       "location": "Локация"
      },
      {
       "kind": "item",
       "name": "Неизвестный артефакт",
       "raw_name": "Неизвестный артефакт",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "12:35:22",
       "location": "Локация",
       "ratio": 0.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "scroll_history",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:30:01 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "scroll_back_forth",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)",
      "12:35:21 Поднято 500 золота"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:10:00 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)",
      "12:35:21 Поднято 500 золота"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "gold",
       "amount": 500,
       "time": "12:35:21",
       "location": "Локация"
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 1
    }
   ]
  },
  {
   "name": "new_loot_after_scroll",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:10:00 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:36:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:36:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "garbage_timestamp",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "99:99:99 Получен предмет: Морион (1 шт.)",
      "12:35:20 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "",
       "location": "Локация",
       "ratio": 1.0
      },
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:35:20",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "bogus_future_time",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T00:29:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "00:23:00 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "9:22:25 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "00:29:00 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "00:23:00",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "00:29:00",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "midnight_wrap",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "23:59:58 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "00:00:05 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "23:59:58",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "00:00:05",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "same_hour_regression",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:59:58 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:01:05 Получен предмет: Морион (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:59:58",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "ocr_noise_newest_line",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "23:36:01 Получен предмет: Сонные шары"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "23:36:01 Получен предмет: Орбитула"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Сонные шары",
       "raw_name": "Сонные шары",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "23:36:01",
       "location": "Локация",
       "ratio": 0.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 1
    }
   ]
  },
  {
   "name": "ocr_noise_three_lines",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "23:36:01 Получен предмет: Сонные шары",
      "23:36:01 Получен предмет: Желатин",
      "23:36:01 Получен предмет: Орбитула"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "23:36:01 Получен предмет: Сонные шары",
      "23:36:01 Получен предмет: Желатин",
      "23:36:01 Получен предмет: Мраунглис"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Сонные шары",
       "raw_name": "Сонные шары",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "23:36:01",
       "location": "Локация",
       "ratio": 0.0
      },
      {
       "kind": "item",
       "name": "Желатин",
       "raw_name": "Желатин",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "23:36:01",
       "location": "Локация",
       "ratio": 0.0
      },
      {
       "kind": "item",
       "name": "Орбитула",
       "raw_name": "Орбитула",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "23:36:01",
       "location": "Локация",
       "ratio": 0.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 3
    }
   ]
  },
  {
   "name": "latin_garbage",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "23:46:23 Получен предмет: Foca",
      "23:48:23 Получен предмет: one"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [],
     "dropped": 2,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "fragments_without_time",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "23:48:23 Получен предмет: Сухой лист",
      "Получен предмет: Щепка 6",
      "Получен предмет: Щепка Ю",
      "Получен предмет: one"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Сухой лист",
       "raw_name": "Сухой лист",
       "quantity": 1,
       "price": null,
       "total": 0,
       "time": "23:48:23",
       "location": "Локация",
       "ratio": 0.0
      }
     ],
     "dropped": 3,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "known_item_without_time",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "Получен предмет: Морион (3 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 3,
       "price": 9900,
       "total": 29700,
       "time": "",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "line_read_late",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Поднято 366 збуга =e",
      "12:34:57 Получен предмет: Морион"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Поднято 366 золота"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:57",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "gold",
       "amount": 366,
       "time": "12:34:56",
       "location": "Локация"
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "late_no_duplicate",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Морион"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:57 Получен предмет: Ключ Каменный"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Морион"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:56 Получен предмет: Морион"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:56",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 1,
       "price": 1500,
       "total": 1500,
       "time": "12:34:57",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 1
    }
   ]
  },
  {
   "name": "old_history_rejected",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:34:00 Получен предмет: Морион"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:10 Получен предмет: Ключ Каменный"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:00 Получен предмет: Морион"
     ],
     "location": "Локация"
    },
    {
     "op": "parse_frame",
     "lines": [
      "12:34:04 Получен предмет: Морион"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Морион",
       "raw_name": "Морион",
       "quantity": 1,
       "price": 9900,
       "total": 9900,
       "time": "12:34:00",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [
      {
       "kind": "item",
       "name": "Ключ Каменный",
       "raw_name": "Ключ Каменный",
       "quantity": 1,
       "price": 1500,
       "total": 1500,
       "time": "12:34:10",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    },
    {
     "events": [],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "alias_beats_fuzzy",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {
     "Клык орка ООО": "Клык орка"
    },
    "cards": [],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:10 Получен предмет: Клык орка ООО (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Клык орка",
       "raw_name": "Клык орка ООО",
       "quantity": 1,
       "price": 202,
       "total": 202,
       "time": "12:35:10",
       "location": "Локация",
       "ratio": 0.818
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  },
  {
   "name": "card_price",
   "setup": {
    "prices": {
     "Клык орка": 202,
     "Северный мох": 101,
     "Зеленый мох": 60,
     "Морион": 9900,
     "Ключ Каменный": 1500,
     "Сердце Террана": 320,
     "Корешок Эльтана": 45,
     "Осколок хрустальной реки": 900
    },
    "aliases": {},
    "cards": [
     [
      "Карта: Огненный шар",
      2
     ],
     [
      "Карта: Лёд",
      3
     ]
    ],
    "sign_price": 50000,
    "threshold": 0.82
   },
   "clock": "2026-01-01T12:35:00",
   "steps": [
    {
     "op": "parse_frame",
     "lines": [
      "12:35:10 Получен предмет: Карта: Огненный шар (1 шт.)"
     ],
     "location": "Локация"
    }
   ],
   "expected": [
    {
     "events": [
      {
       "kind": "item",
       "name": "Карта: Огненный шар",
       "raw_name": "Карта: Огненный шар",
       "quantity": 1,
       "price": 100000,
       "total": 100000,
       "time": "12:35:10",
       "location": "Локация",
       "ratio": 1.0
      }
     ],
     "dropped": 0,
     "duplicates": 0
    }
   ]
  }
 ]
}
===== END FILE: ui-rune/tests/fixtures/engine/parser_cases.json =====


===== FILE: ui-rune/tests/fixtures/engine/prices_cases.json (294 lines, 5234 bytes) =====
{
 "prices": {
  "Клык орка": 202,
  "Северный мох": 101,
  "Зеленый мох": 60,
  "Морион": 9900,
  "Ключ Каменный": 1500,
  "Сердце Террана": 320,
  "Корешок Эльтана": 45,
  "Осколок хрустальной реки": 900,
  "Карта: Огненный шар": 150000,
  "Карта: Лёд": 100000
 },
 "aliases": {},
 "cards": [
  [
   "Карта: Огненный шар",
   2
  ],
  [
   "Карта: Лёд",
   3
  ],
  [
   "Карта: Пустая",
   0
  ]
 ],
 "sign_price": 50000,
 "threshold": 0.82,
 "resolves": [
  {
   "query": "Морион",
   "canonical": "Морион",
   "price": 9900,
   "ratio": 1.0,
   "source": "exact",
   "found": true
  },
  {
   "query": "мОРИОН!",
   "canonical": "Морион",
   "price": 9900,
   "ratio": 1.0,
   "source": "exact",
   "found": true
  },
  {
   "query": "Мориоон",
   "canonical": "Морион",
   "price": 9900,
   "ratio": 0.923,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Клык орка ООО",
   "canonical": "Клык орка",
   "price": 202,
   "ratio": 0.818,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Клык орка и О",
   "canonical": "Клык орка",
   "price": 202,
   "ratio": 0.818,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Клык орка И ож о",
   "canonical": "Клык орка",
   "price": 202,
   "ratio": 0.72,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Зеленый мох. р о",
   "canonical": "Зеленый мох",
   "price": 60,
   "ratio": 0.846,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Зеленый мох. о ии -",
   "canonical": "Зеленый мох",
   "price": 60,
   "ratio": 0.815,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Северный мох 0 о",
   "canonical": "Северный мох",
   "price": 101,
   "ratio": 0.857,
   "source": "fuzzy",
   "found": true
  },
  {
   "query": "Супер меч дракона",
   "canonical": "Супер меч дракона",
   "price": null,
   "ratio": 0.0,
   "source": "none",
   "found": false
  },
  {
   "query": "Zm",
   "canonical": "Zm",
   "price": null,
   "ratio": 0.0,
   "source": "short",
   "found": false
  },
  {
   "query": "Карта: Лёд",
   "canonical": "Карта: Лёд",
   "price": 150000,
   "ratio": 1.0,
   "source": "card",
   "found": true
  },
  {
   "query": "Карта: Огненный шар",
   "canonical": "Карта: Огненный шар",
   "price": 150000,
   "ratio": 1.0,
   "source": "card",
   "found": true
  },
  {
   "query": "Карта: Пустая",
   "canonical": "Карта: Пустая",
   "price": null,
   "ratio": 0.0,
   "source": "none",
   "found": false
  },
  {
   "query": "",
   "canonical": "",
   "price": null,
   "ratio": 0.0,
   "source": "empty",
   "found": false
  },
  {
   "query": "   ",
   "canonical": "   ",
   "price": null,
   "ratio": 0.0,
   "source": "empty",
   "found": false
  },
  {
   "query": "Ключ (Каменный)",
   "canonical": "Ключ Каменный",
   "price": 1500,
   "ratio": 1.0,
   "source": "exact",
   "found": true
  }
 ],
 "price_of": [
  {
   "query": "Морион",
   "price": 9900
  },
  {
   "query": "морион",
   "price": 9900
  },
  {
   "query": "Карта: Лёд",
   "price": 150000
  },
  {
   "query": "Карта: Огненный шар",
   "price": 150000
  },
  {
   "query": "Карта: Пустая",
   "price": null
  },
  {
   "query": "нет такого",
   "price": null
  }
 ],
 "searches": [
  {
   "query": "мох",
   "items": [
    [
     "Северный мох",
     101
    ],
    [
     "Зеленый мох",
     60
    ]
   ]
  },
  {
   "query": "мо",
   "items": [
    [
     "Морион",
     9900
    ],
    [
     "Северный мох",
     101
    ],
    [
     "Зеленый мох",
     60
    ]
   ]
  },
  {
   "query": "карта",
   "items": [
    [
     "Карта: Лёд",
     150000
    ],
    [
     "Карта: Огненный шар",
     150000
    ]
   ]
  },
  {
   "query": "",
   "items": [
    [
     "Карта: Лёд",
     150000
    ],
    [
     "Карта: Огненный шар",
     150000
    ],
    [
     "Морион",
     9900
    ],
    [
     "Ключ Каменный",
     1500
    ],
    [
     "Осколок хрустальной реки",
     900
    ],
    [
     "Сердце Террана",
     320
    ],
    [
     "Клык орка",
     202
    ],
    [
     "Северный мох",
     101
    ],
    [
     "Зеленый мох",
     60
    ],
    [
     "Корешок Эльтана",
     45
    ]
   ]
  },
  {
   "query": "ключ",
   "items": [
    [
     "Ключ Каменный",
     1500
    ]
   ]
  }
 ]
}
===== END FILE: ui-rune/tests/fixtures/engine/prices_cases.json =====


===== FILE: tests/__init__.py (1 lines, 0 bytes) =====

===== END FILE: tests/__init__.py =====


===== FILE: tests/base.py (46 lines, 1398 bytes) =====
"""Общие фикстуры для тестов."""

from __future__ import annotations

import json
import tempfile
from pathlib import Path

from loottrack.data.prices import PriceBook

SAMPLE_PRICES = {
    "Клык орка": 202,
    "Северный мох": 101,
    "Зеленый мох": 60,
    "Морион": 9900,
    "Ключ Каменный": 1500,
    "Сердце Террана": 320,
    "Корешок Эльтана": 45,
    "Осколок хрустальной реки": 900,
}


class TempDirCase:
    """Миксин: временный каталог на каждый тест."""

    def setUp(self) -> None:
        self._temp = tempfile.TemporaryDirectory()
        self.tmp = Path(self._temp.name)
        super().setUp()

    def tearDown(self) -> None:
        self._temp.cleanup()
        super().tearDown()

    def write_json(self, name: str, data) -> Path:
        path = self.tmp / name
        path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return path

    def make_book(self, prices=None, threshold: float = 0.82) -> PriceBook:
        data = SAMPLE_PRICES if prices is None else prices
        return PriceBook(
            path=self.write_json("prices.json", data),
            aliases_path=self.tmp / "aliases.json",
            threshold=threshold,
        )
===== END FILE: tests/base.py =====
