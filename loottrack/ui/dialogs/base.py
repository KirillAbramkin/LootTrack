"""Базовый класс модальных окон.

Ключевое правило: окно задаёт размер, а не содержимое. `show()` выставляет
жёсткую геометрию, отключает resize и повторно фиксирует размер после
отрисовки — иначе длинные тексты и таблицы растягивают окно.
"""

from __future__ import annotations

import tkinter as tk

import customtkinter as ctk

from ...log import get_logger
from .. import theme
from ..widgets import center_on

log = get_logger("ui.dialog")

# CustomTkinter на Windows прячет окно через super().withdraw(), чтобы
# перекрасить заголовок, и возвращает его через after(5). Этот внутренний цикл
# выполняется позже нашего deiconify() из show() и оставляет окно в состоянии
# withdrawn — визуально «открылось и сразу закрылось». Штатный выключатель
# манипуляции заголовком убирает и withdraw, и возврат.
ctk.CTkToplevel._deactivate_windows_window_header_manipulation = True


class Dialog:
    key = "dialog"
    title = "Окно"
    size = (460, 320)
    subtitle = ""

    def __init__(self, app):
        self.app = app
        self.win: ctk.CTkToplevel | None = None
        self.body: ctk.CTkFrame | None = None

    # -- геометрия ---------------------------------------------------------

    def _lock_geometry(self) -> None:
        """Фиксирует размер окна и запрещает менять его мышью."""
        if self.win is None:
            return
        w, h = self.size
        screen_w = self.win.winfo_screenwidth()
        screen_h = self.win.winfo_screenheight()
        w = min(w, screen_w - 40)
        h = min(h, screen_h - 60)
        self.size = (w, h)
        self.win.resizable(False, False)
        self.win.minsize(w, h)
        self.win.maxsize(w, h)
        center_on(self.win, self.app.root, w, h)

    def show(self) -> None:
        self.win = ctk.CTkToplevel(self.app.root)
        self.win.title(self.title)
        self.win.configure(fg_color=theme.col("bg"))
        self.win.attributes("-topmost", True)
        self.win.protocol("WM_DELETE_WINDOW", self.close)
        self.win.bind("<Escape>", lambda _e: self.close())

        outer = ctk.CTkFrame(
            self.win,
            fg_color=theme.col("panel"),
            corner_radius=theme.RADIUS["lg"],
            border_width=theme.BORDER,
            border_color=theme.col("border"),
        )
        outer.pack(fill="both", expand=True, padx=theme.SPACE["sm"], pady=theme.SPACE["sm"])
        outer.pack_propagate(False)

        self._build_header(outer)

        self.body = ctk.CTkFrame(outer, fg_color="transparent", corner_radius=0)
        self.body.pack(fill="both", expand=True, padx=theme.SPACE["lg"])

        self._lock_geometry()
        self.build(self.body)
        self._lock_geometry()
        self.win.update_idletasks()
        # CTkToplevel создаётся в состоянии withdrawn, поэтому без deiconify()
        # окно остаётся невидимым. Показываем только после сборки содержимого,
        # иначе пользователь видит пустую рамку. lift() поднимает окно над
        # полноэкранной игрой.
        self.win.deiconify()
        self.win.lift()
        self.win.attributes("-topmost", True)
        self.win.update_idletasks()

    def _build_header(self, master) -> None:
        header = ctk.CTkFrame(
            master, fg_color="transparent", height=theme.px("titlebar") + 6
        )
        header.pack(fill="x", padx=theme.SPACE["lg"], pady=(theme.SPACE["md"], 0))
        header.pack_propagate(False)
        header.grid_columnconfigure(0, weight=1)

        box = ctk.CTkFrame(header, fg_color="transparent")
        box.grid(row=0, column=0, sticky="w")
        title = ctk.CTkLabel(
            box,
            text=self.title,
            text_color=theme.col("text"),
            font=theme.font(theme.role("title"), "bold"),
            anchor="w",
        )
        title.pack(anchor="w")
        if self.subtitle:
            ctk.CTkLabel(
                box,
                text=self.subtitle,
                text_color=theme.col("text_faint"),
                font=theme.font(theme.role("small")),
                anchor="w",
            ).pack(anchor="w")

        close = ctk.CTkButton(
            header,
            text="✖",
            width=theme.px("button_w"),
            height=theme.px("button_h"),
            command=self.close,
            fg_color="transparent",
            hover_color=theme.col("danger"),
            text_color=theme.col("text_faint"),
            corner_radius=theme.RADIUS["sm"],
        )
        close.grid(row=0, column=1, sticky="e", pady=theme.SPACE["sm"])

    # -- содержимое --------------------------------------------------------

    def build(self, body) -> None:
        raise NotImplementedError

    def close(self) -> None:
        if self.win is not None:
            try:
                self.win.destroy()
            except tk.TclError:
                pass
            self.win = None
        self.app.forget_dialog(self.key)

    def info(self, text: str, level: str = "info") -> None:
        self.app.notify(text, level)


# --- Хелперы для содержимого ------------------------------------------------

def label(master, text: str, size: int | None = None, color: str = "text", **kwargs):
    kwargs.setdefault("anchor", "w")
    return ctk.CTkLabel(
        master,
        text=text,
        text_color=theme.resolve(color),
        font=theme.font(size or theme.role("row")),
        **kwargs,
    )


def entry(master, width: int = 120, textvariable=None, **kwargs):
    kwargs.setdefault("height", theme.px("control"))
    return ctk.CTkEntry(
        master,
        width=width,
        textvariable=textvariable,
        fg_color=theme.col("panel_deep"),
        border_color=theme.col("border"),
        border_width=theme.BORDER,
        text_color=theme.col("text"),
        font=theme.font(theme.role("row")),
        corner_radius=theme.RADIUS["sm"],
        **kwargs,
    )


def action_bar(master) -> ctk.CTkFrame:
    """Ряд кнопок внизу окна: слева действия, справа Отмена/Сохранить."""
    bar = ctk.CTkFrame(master, fg_color="transparent")
    # pack раздаёт высоту в порядке вызова, поэтому последний виджет ужимается
    # первым — в тесных окнах кнопки падали до 15px. before= ставит ряд в начало
    # порядка раздачи (side="bottom" по-прежнему рисует его снизу), так что ряд
    # гарантированно получает свою высоту, а нехватку места поглощает
    # растягиваемая область выше.
    pack_options = {
        "side": "bottom",
        "fill": "x",
        "padx": theme.SPACE["lg"],
        "pady": (theme.SPACE["lg"], 0),
    }
    siblings = [c for c in master.winfo_children() if isinstance(c, ctk.CTkBaseClass)]
    if siblings:
        bar.pack(before=siblings[0], **pack_options)
    else:
        bar.pack(**pack_options)
    return bar
