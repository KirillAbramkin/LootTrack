"""База цен: поиск, правка, синонимы."""

from __future__ import annotations

import customtkinter as ctk

from .. import theme
from ..widgets import Button, Tree, clip, format_gold
from .base import Dialog, action_bar, entry, label


class PricesDialog(Dialog):
    key = "prices"
    title = "База цен"
    subtitle = "Поиск, правка цен и синонимы OCR"
    size = (700, 620)

    def build(self, body) -> None:
        self.selected: str | None = None

        head = ctk.CTkFrame(body, fg_color="transparent")
        head.pack(fill="x", pady=(theme.SPACE["lg"], theme.SPACE["sm"]))
        label(head, "Поиск", color="text_dim").pack(
            side="left", padx=(0, theme.SPACE["md"])
        )
        self.query = ctk.StringVar()
        entry(head, width=320, textvariable=self.query).pack(side="left")
        self.count = label(head, "", color="text_faint")
        self.count.pack(side="right", pady=theme.SPACE["sm"])
        self.query.trace_add("write", lambda *_a: self.refresh())

        frame = ctk.CTkFrame(
            body, fg_color=theme.col("panel_deep"), corner_radius=theme.R
        )
        frame.pack(fill="both", expand=True)
        self.tree = Tree(
            frame,
            [
                ("name", "Предмет", 370),
                ("price", "Цена", 130),
                ("value", "Всего в сессии", 140),
            ],
            height=15,
        )
        scroll = ctk.CTkScrollbar(
            frame,
            command=self.tree.yview,
            width=10,
            fg_color=theme.col("panel_deep"),
            button_color=theme.col("border"),
            button_hover_color=theme.col("gold"),
        )
        self.tree.configure(yscrollcommand=scroll.set)
        self.tree.pack(side="left", fill="both", expand=True, padx=theme.SPACE["xs"])
        scroll.pack(side="right", fill="y", pady=theme.SPACE["xs"])
        self.tree.bind("<<TreeviewSelect>>", self._on_select)
        self.tree.bind("<Double-1>", lambda _e: self.name.focus_set())

        editor = ctk.CTkFrame(
            body, fg_color=theme.col("panel_alt"), corner_radius=theme.R
        )
        editor.pack(fill="x", pady=theme.SPACE["md"])
        label(editor, "Название", color="text_dim").pack(
            side="left", padx=(theme.SPACE["lg"], theme.SPACE["md"])
        )
        self.name = ctk.StringVar()
        entry(editor, width=250, textvariable=self.name).pack(side="left")
        label(editor, "Цена", color="text_dim").pack(
            side="left", padx=(theme.SPACE["md"], theme.SPACE["sm"])
        )
        self.price = ctk.StringVar()
        entry(editor, width=100, textvariable=self.price).pack(side="left")
        Button(editor, "Сохранить", self.save, kind="accent", width=104).pack(
            side="left", padx=theme.SPACE["md"]
        )
        Button(editor, "Удалить", self.delete, kind="danger", width=94).pack(
            side="right", padx=(theme.SPACE["sm"], theme.SPACE["lg"])
        )

        aliases = ctk.CTkFrame(body, fg_color="transparent")
        aliases.pack(fill="x")
        label(aliases, "СИНОНИМЫ", size=theme.role("small"), color="gold_soft").pack(
            anchor="w", pady=theme.SPACE["xs"]
        )
        self.alias_text = label(aliases, "", color="text_faint")
        self.alias_text.pack(anchor="w", fill="x", pady=(theme.SPACE["xs"], 0))

        bar = action_bar(body)
        Button(bar, "Очистить синонимы", self.clear_aliases, width=150).pack(side="left")
        Button(bar, "Закрыть", self.close, width=100).pack(side="right")

        self.refresh()

    def refresh(self) -> None:
        items = self.app.book.search(self.query.get(), limit=1000)
        stats = self.app.current_stats.items
        rows = [
            (
                clip(name, 46),
                format_gold(price, suffix=False),
                format_gold(price * stats.get(name, 0)),
            )
            for name, price in items
        ]
        self.tree.fill(rows)
        self.count.configure(text=f"Показано {len(rows)} из {len(self.app.book)}")
        aliases = self.app.book.aliases
        text = ", ".join(f"{clip(k, 20)} → {clip(v, 20)}" for k, v in list(aliases.items())[:5])
        if not text:
            text = "нет"
        elif len(aliases) > 5:
            text += f" … всего {len(aliases)}"
        self.alias_text.configure(text=text)

    def _on_select(self, _event=None) -> None:
        selection = self.tree.selection()
        if not selection:
            return
        values = self.tree.item(selection[0], "values")
        self.selected = values[0]
        self.name.set(values[0])
        self.price.set(values[1].replace(" ", ""))

    def save(self) -> None:
        name = self.name.get().strip()
        if not name:
            self.info("Введите название предмета", "warn")
            return
        try:
            value = int(self.price.get().strip().replace(" ", ""))
        except ValueError:
            self.info("Цена должна быть целым числом", "warn")
            return
        if value < 0:
            self.info("Цена не может быть отрицательной", "warn")
            return
        self.app.set_price(name, value)
        self.refresh()

    def delete(self) -> None:
        from tkinter import messagebox

        if not self.selected:
            self.info("Выберите строку для удаления", "warn")
            return
        if not messagebox.askyesno("Удалить", f"Удалить «{self.selected}» из базы цен?"):
            return
        self.app.delete_price(self.selected)
        self.selected = None
        self.name.set("")
        self.price.set("")
        self.refresh()

    def clear_aliases(self) -> None:
        from tkinter import messagebox

        if not self.app.book.aliases:
            return
        if not messagebox.askyesno("Очистить", "Удалить все сохранённые синонимы?"):
            return
        self.app.clear_aliases()
        self.refresh()
