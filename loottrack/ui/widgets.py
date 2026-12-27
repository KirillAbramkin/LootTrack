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
