"""Основное окно-оверлей: полный и компактный режимы.

Окно не должно менять размер от данных: ширина фиксирована в theme.HUD_W,
длинные значения обрезаются в Row, статус — в set_status.
"""

from __future__ import annotations

import tkinter as tk

import customtkinter as ctk

from ..log import get_logger
from ..models import StatsSnapshot
from . import theme
from .widgets import Button, Row, fit, format_duration, format_gold, text_width

log = get_logger("ui.hud")

TITLE_TEXT = "МЕНЮ ЛУТА"

TITLE_H = theme.px("titlebar")
MENU_W = theme.HUD_MENU_W
MIN_H = 40
MIN_W = 280


def _scaled(value: int) -> int:
    return max(24, round(value * theme.FONT_SCALE))


def hud_w() -> int:
    """Ширина HUD. Зависит только от настройки шрифта, не от данных."""
    return _scaled(theme.HUD_W)


def label_w() -> int:
    return _scaled(theme.HUD_ROW_LABEL_W)


def value_w() -> int:
    return _scaled(theme.HUD_ROW_VALUE_W)


def menu_w() -> int:
    return _scaled(MENU_W)


def title_h() -> int:
    return theme.px("titlebar")


def small_font() -> int:
    return max(8, round(theme.role("small") * theme.FONT_SCALE))


def title_font() -> int:
    return max(8, round(theme.role("title") * theme.FONT_SCALE))


def content_w() -> int:
    """Ширина колонки с цифрами: всё окно минус меню и полосы."""
    return hud_w() - menu_w() - 1 - 2 * theme.SPACE["lg"]

MENU_ITEMS = (
    ("unknown", "?  Неопознанные"),
    ("prices", "⚖  База цен"),
    ("history", "≡  История сессий"),
    ("analytics", "▤  Аналитика"),
    ("reset", "↺  Сбросить сессию"),
    ("settings", "⚙  Настройки"),
)

STAT_ROWS = (
    ("total", "💰 Всего за сессию"),
    ("gold", "🪙 Поднято золота"),
    ("items", "🎒 Стоимость предметов"),
    ("rate", "⚡ В час"),
    ("count", "📦 Предметов"),
    ("unique", "🧩 Уникальных"),
    ("time", "⏱  Время сессии"),
    ("location", "📍 Локация"),
)


class Hud:
    def __init__(self, app):
        self.app = app
        self.root = app.root
        self.rows: dict[str, Row] = {}
        self.compact_widgets: dict[str, object] = {}
        self.outer: ctk.CTkFrame | None = None
        self.status_widget: ctk.CTkLabel | None = None
        self.status_text = ""
        self._drag_origin: tuple[int, int] | None = None
        self._moved = False
        self._build()

    # -- построение --------------------------------------------------------

    def _build(self) -> None:
        self._clear()
        if self.app.settings.get("hud.compact", False):
            self._build_compact()
        else:
            self._build_full()
        self._apply_geometry()
        # До маппинга окна менеджер игнорирует geometry(), поэтому повторяем.
        self.root.after_idle(self._apply_geometry)

    def _clear(self) -> None:
        for child in self.root.winfo_children():
            if isinstance(child, tk.Toplevel):
                continue
            child.destroy()
        self.rows.clear()
        self.compact_widgets.clear()
        self.status_widget = None
        self.outer = None

    def rebuild(self) -> None:
        self._build()

    def toggle_compact(self) -> None:
        self.app.settings.set("hud.compact", not self.app.settings.get("hud.compact", False))
        self._build()

    def _apply_geometry(self) -> None:
        """Закрепляет размер окна: ширина из темы, высота — по контенту.

        Значения в строках обрезаются до фиксированной ширины, поэтому высота
        не зависит от данных и окно не прыгает между кадрами.
        """
        if self.outer is None:
            return
        try:
            self.root.update_idletasks()
            height = max(MIN_H, self.outer.winfo_reqheight())
            if self.app.settings.get("hud.compact", False):
                # Компактная строка по контенту: полная ширина HUD выглядит пусто.
                width = max(MIN_W, self.outer.winfo_reqwidth())
            else:
                width = hud_w()
            x, y = self.root.winfo_x(), self.root.winfo_y()
            self.root.resizable(False, False)
            self.root.minsize(width, height)
            self.root.maxsize(width, height)
            self.root.geometry(f"{width}x{height}+{x}+{y}")
        except tk.TclError:
            log.debug("Не удалось зафиксировать геометрию HUD")

    # -- статус ------------------------------------------------------------

    def _make_status(self, master, anchor: str = "w") -> ctk.CTkLabel:
        widget = ctk.CTkLabel(
            master,
            text="",
            text_color=theme.col("text_dim"),
            font=theme.font(theme.role("small")),
            anchor=anchor,
        )
        self.status_widget = widget
        return widget

    def set_status(self, text: str, color: str = "text_dim") -> None:
        self.status_text = text
        widget = self.status_widget
        if widget is None:
            return
        try:
            title_px = text_width(TITLE_TEXT, title_font())
            budget = hud_w() - title_px - 3 * theme.px("button_w") - 6 * theme.SPACE["md"]
            widget.configure(
                text=fit(text, max(60, budget), small_font()),
                text_color=theme.resolve(color),
            )
            if text and not widget.winfo_ismapped():
                widget.pack(fill="x", padx=theme.SPACE["md"], pady=(0, theme.SPACE["xs"]))
            elif not text and widget.winfo_ismapped():
                widget.pack_forget()
        except tk.TclError:
            pass

    # -- перетаскивание ----------------------------------------------------

    def _drag_widgets(self, *widgets) -> None:
        for widget in widgets:
            widget.bind("<ButtonPress-1>", self._on_press)
            widget.bind("<B1-Motion>", self._on_drag)
            widget.bind("<ButtonRelease-1>", self._on_release)

    def _on_press(self, event) -> None:
        self._drag_origin = (
            event.x_root - self.root.winfo_x(),
            event.y_root - self.root.winfo_y(),
        )
        self._moved = False

    def _on_drag(self, event) -> None:
        if not self._drag_origin:
            return
        x = event.x_root - self._drag_origin[0]
        y = event.y_root - self._drag_origin[1]
        if abs(x - self.root.winfo_x()) > 2 or abs(y - self.root.winfo_y()) > 2:
            self._moved = True
        self.root.geometry(f"+{x}+{y}")

    def _on_release(self, _event) -> None:
        self._drag_origin = None
        if self._moved:
            self.app.save_position(self.root.winfo_x(), self.root.winfo_y())

    # -- заголовок ---------------------------------------------------------

    def _titlebar_buttons(self, collapsed: bool) -> tuple:
        """Кнопки тайтлбара слева направо: настройки, свернуть, закрыть.

        Порядок одинаков в обоих режимах, меняется только средняя кнопка,
        поэтому переключение не переучивает руку.
        """
        return (
            ("⚙", self.app.open_settings, "Настройки"),
            (
                "□" if collapsed else "–",
                self.toggle_compact,
                "Развернуть HUD" if collapsed else "Свернуть HUD",
            ),
            ("✕", self.app.request_close, "Закрыть LootTrack"),
        )

    def _titlebar(self, master) -> ctk.CTkFrame:
        bar = ctk.CTkFrame(
            master, fg_color=theme.col("panel_deep"), height=title_h(), corner_radius=0
        )
        bar.pack(fill="x")
        bar.pack_propagate(False)
        title = ctk.CTkLabel(
            bar,
            text=TITLE_TEXT,
            text_color=theme.col("gold_soft"),
            font=theme.font(theme.role("title"), "bold"),
            anchor="w",
        )
        title.pack(side="left", padx=theme.SPACE["lg"])
        status = self._make_status(bar)
        status.pack(side="left", fill="x", expand=True, padx=theme.SPACE["sm"])
        # Порядок слева направо: настройки, свернуть, закрыть. Закрытие —
        # крайняя правая кнопка, как в Windows. Пакуем в обратном порядке,
        # потому что side="right" прижимает к правому краю первым.
        for text, command, tip in reversed(self._titlebar_buttons(collapsed=False)):
            Button(
                bar,
                text,
                command,
                kind="ghost",
                tip=tip,
                icon=True,
                width=theme.px("button_w"),
                height=theme.px("button_h"),
            ).pack(side="right", padx=2, pady=(theme.SPACE["xs"] + 1, 0))
        self._drag_widgets(bar, title, status)
        return bar

    # -- полный режим ------------------------------------------------------

    def _build_full(self) -> None:
        outer = ctk.CTkFrame(
            self.root,
            fg_color=theme.col("panel"),
            corner_radius=theme.RADIUS["lg"],
            border_width=theme.BORDER,
            border_color=theme.col("border"),
            width=hud_w(),
        )
        outer.pack(fill="both", expand=True)
        self.outer = outer

        self._titlebar(outer)
        ctk.CTkFrame(outer, fg_color=theme.col("border_soft"), height=1).pack(fill="x")

        body = ctk.CTkFrame(outer, fg_color="transparent", corner_radius=0)
        body.pack(fill="both", expand=True)

        # Меню фиксированной высоты: сумма пунктов, иначе при крупном шрифте
        # последний пункт обрезается.
        item_h = theme.px("row") + 2
        menu = ctk.CTkFrame(
            body,
            fg_color=theme.col("panel_deep"),
            width=menu_w(),
            height=theme.SPACE["md"] + len(MENU_ITEMS) * (item_h + 2),
            corner_radius=0,
        )
        menu.pack(side="left", fill="y")
        menu.pack_propagate(False)
        ctk.CTkFrame(menu, fg_color="transparent", height=theme.SPACE["md"]).pack()
        for key, text in MENU_ITEMS:
            Button(
                menu,
                text,
                lambda k=key: self.app.menu_action(k),
                anchor="w",
                height=item_h,
                font=theme.font(theme.role("section")),
                fg_color="transparent",
                hover_color=theme.col("menu_active"),
            ).pack(fill="x", padx=theme.SPACE["sm"], pady=1)
        ctk.CTkFrame(body, fg_color=theme.col("border_soft"), width=1).pack(side="left", fill="y")

        content = ctk.CTkFrame(body, fg_color="transparent", corner_radius=0)
        content.pack(side="left", fill="both", expand=True)
        self._build_stats(content)

    def _build_stats(self, master) -> None:
        card = ctk.CTkFrame(master, fg_color="transparent", corner_radius=0)
        card.pack(
            fill="both",
            expand=True,
            padx=theme.SPACE["lg"],
            pady=(theme.SPACE["md"], theme.SPACE["sm"]),
        )
        for key, caption in STAT_ROWS:
            row = Row(card, caption, label_w=label_w(), value_w=value_w())
            row.grid_rowconfigure(0, weight=1)
            row.pack(fill="x", pady=1)
            self.rows[key] = row
        self.rows["unknown"] = _UnknownRow(self, card)

    # -- компактный режим --------------------------------------------------

    def _build_compact(self) -> None:
        outer = ctk.CTkFrame(
            self.root,
            fg_color=theme.col("panel"),
            corner_radius=theme.RADIUS["lg"],
            border_width=0,
        )
        outer.pack(fill="both", expand=True)
        self.outer = outer

        line = ctk.CTkFrame(outer, fg_color="transparent", corner_radius=0)
        line.pack(fill="x", padx=theme.SPACE["md"], pady=theme.SPACE["sm"])
        total = ctk.CTkLabel(
            line,
            text="0 голд",
            text_color=theme.col("gold_soft"),
            font=theme.font(theme.role("row"), "bold"),
        )
        total.pack(side="left")
        ctk.CTkLabel(
            line, text="│", text_color=theme.col("border_soft"),
            font=theme.font(theme.role("body")),
        ).pack(side="left", padx=theme.SPACE["sm"])
        rate = ctk.CTkLabel(
            line,
            text="0 голд/ч",
            text_color=theme.col("text"),
            font=theme.font(theme.role("row"), "bold"),
        )
        rate.pack(side="left")
        # Те же три слота и тот же порядок, что в полном режиме.
        for text, command, tip in reversed(self._titlebar_buttons(collapsed=True)):
            Button(
                line,
                text,
                command,
                kind="ghost",
                tip=tip,
                icon=True,
                width=theme.px("button_w") - 4,
                height=theme.px("button_h"),
            ).pack(side="right", padx=2)
        self._drag_widgets(outer, line, total, rate)
        self.compact_widgets["compact_total"] = total
        self.compact_widgets["compact_rate"] = rate
        self._make_status(outer, anchor="center")

    # -- обновление --------------------------------------------------------

    def _compact_budget(self) -> tuple[int, int]:
        """Сколько пикселей отдать под «всего» и «в час» в свёрнутом HUD.

        Окно свёрнутого режима не растёт вслед за цифрами, иначе HUD дёргался бы
        на каждом луте, поэтому длинные значения обрезаются.
        """
        width = self.root.winfo_width() or MIN_W
        size = max(8, round(theme.role("body") * theme.FONT_SCALE))
        buttons = len(self._titlebar_buttons(collapsed=True)) * (theme.px("button_w") - 4 + 4)
        separator = text_width("│", size) + 2 * theme.SPACE["sm"]
        avail = max(80, width - buttons - separator - 2 * theme.SPACE["md"])
        total_px = int(avail * 0.58)
        return total_px, avail - total_px

    def update(self, stats: StatsSnapshot, last_event: str) -> None:
        self.app.current_total = stats.total
        self.app.current_rate = stats.per_hour
        if "compact_total" in self.compact_widgets:
            total_px, rate_px = self._compact_budget()
            size = max(8, round(theme.role("row") * theme.FONT_SCALE))
            self.compact_widgets["compact_total"].configure(
                text=fit(format_gold(stats.total), total_px, size)
            )
            self.compact_widgets["compact_rate"].configure(
                text=fit(f"{format_gold(stats.per_hour, suffix=False)}/ч", rate_px, size)
            )
        else:
            self.rows["total"].set(format_gold(stats.total), theme.col("gold_soft"))
            self.rows["gold"].set(format_gold(stats.gold_picked))
            self.rows["items"].set(format_gold(stats.items_value))
            self.rows["rate"].set(f"{format_gold(stats.per_hour)}/ч")
            self.rows["count"].set(f"{stats.items_count} шт")
            self.rows["unique"].set(f"{stats.unique_items} шт")
            self.rows["time"].set(format_duration(stats.elapsed_seconds))
            self.rows["location"].set(stats.location)
            self.rows["unknown"].update_count(len(stats.unknown))
        if last_event:
            # Последний дроп живёт в строке статуса: в ячейке итога он
            # дублировал бы сумму и всё равно обрезался бы.
            self.set_status(f"▸ {last_event}", "gold_soft")


class _UnknownRow(ctk.CTkFrame):
    def __init__(self, hud: Hud, master):
        super().__init__(master, fg_color="transparent")
        self.hud = hud
        self.pack(fill="x", pady=1)
        ctk.CTkLabel(
            self,
            text="🏷 Неопознанных",
            text_color=theme.col("text_dim"),
            font=theme.font(theme.role("row")),
            width=label_w(),
            anchor="w",
        ).pack(side="left")
        self.value = ctk.CTkLabel(
            self,
            text="нет",
            text_color=theme.col("ok"),
            font=theme.font(theme.role("row"), "bold"),
            width=value_w(),
            anchor="e",
        )
        self.value.pack(side="left", fill="x", expand=True)

    def update_count(self, count: int) -> None:
        text = f"{count} — настроить" if count else "нет"
        self.value.configure(
            text=fit(text, value_w()),
            text_color=theme.col("warn") if count else theme.col("ok"),
        )
