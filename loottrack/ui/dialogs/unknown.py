"""Неопознанные предметы: цена, сопоставление с базой, синонимы."""

from __future__ import annotations

import customtkinter as ctk

from .. import theme
from ..widgets import Button, Tree, clip, format_gold
from .base import Dialog, action_bar, entry, label


class UnknownDialog(Dialog):
    key = "unknown"
    title = "Неопознанные предметы"
    subtitle = "Назначьте цену или сопоставьте с базой"
    size = (640, 580)

    def build(self, body) -> None:
        self.selected: str | None = None
        self.price = ctk.StringVar()

        self.hint = label(body, "Выберите предмет из списка", color="text_dim")
        self.hint.pack(anchor="w", pady=(theme.SPACE["lg"], theme.SPACE["sm"]))

        frame = ctk.CTkFrame(
            body, fg_color=theme.col("panel_deep"), corner_radius=theme.R
        )
        frame.pack(fill="both", expand=True)
        self.tree = Tree(
            frame,
            [("name", "Предмет", 330), ("qty", "Шт", 70), ("action", "Что делать", 170)],
            height=13,
            anchor="w",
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

        editor = ctk.CTkFrame(
            body, fg_color=theme.col("panel_alt"), corner_radius=theme.R
        )
        editor.pack(fill="x", pady=theme.SPACE["md"])
        label(editor, "Цена за штуку", color="text_dim").pack(
            side="left", padx=(theme.SPACE["lg"], theme.SPACE["md"])
        )
        entry(editor, width=110, textvariable=self.price).pack(side="left")
        Button(editor, "Назначить", self._assign, kind="accent", width=110).pack(
            side="left", padx=theme.SPACE["md"]
        )
        Button(editor, "Сопоставить…", self._open_matcher, width=126).pack(side="left")
        Button(editor, "Убрать", self._remove, kind="danger", width=88).pack(
            side="right", padx=(theme.SPACE["sm"], theme.SPACE["lg"])
        )
        self.win.bind("<Return>", lambda _e: self._assign())
        self.win.bind("<Delete>", lambda _e: self._remove())

        bar = action_bar(body)
        Button(bar, "Очистить всё", self._clear_all, kind="danger", width=110).pack(side="left")
        label(
            bar,
            "Сопоставить сохраняет синоним",
            size=theme.role("small"),
            color="text_faint",
        ).pack(side="right", pady=theme.SPACE["sm"])

        self.refresh()

    def refresh(self) -> None:
        unknown = dict(self.app.current_stats.unknown)
        rows = [
            (
                clip(name, 40),
                count,
                "цена известна" if name in self.app.book.prices else "назначьте цену",
            )
            for name, count in sorted(unknown.items(), key=lambda kv: -kv[1])
        ]
        self.tree.fill(rows)
        if not rows:
            self.hint.configure(
                text="Все предметы распознаны и посчитаны", text_color=theme.col("ok")
            )
        else:
            self.hint.configure(
                text=f"Не распознано: {len(rows)} наименований",
                text_color=theme.col("warn"),
            )
        self.selected = None

    def _on_select(self, _event=None) -> None:
        selection = self.tree.selection()
        if not selection:
            return
        self.selected = self.tree.item(selection[0], "values")[0]
        self.price.set("")

    def _assign(self) -> None:
        if not self.selected:
            self.info("Сначала выберите предмет", "warn")
            return
        try:
            value = int(self.price.get().strip() or 0)
        except ValueError:
            self.info("Цена должна быть числом", "warn")
            return
        if value <= 0:
            self.info("Цена должна быть больше нуля", "warn")
            return
        self.app.bind_price(self.selected, value)
        self.refresh()

    def _remove(self) -> None:
        if not self.selected:
            return
        self.app.remove_unknown(self.selected)
        self.refresh()

    def _clear_all(self) -> None:
        from tkinter import messagebox

        unknown = self.app.current_stats.unknown
        if not unknown:
            return
        if not messagebox.askyesno(
            "Очистить", f"Убрать {len(unknown)} неопознанных наименований из списка?"
        ):
            return
        self.app.clear_unknown()
        self.refresh()

    def _open_matcher(self) -> None:
        if not self.selected:
            self.info("Сначала выберите предмет", "warn")
            return
        MatcherDialog(self.app, self.selected, self._on_matched).show()
        self.win.withdraw()

    def _on_matched(self, target: str) -> None:
        self.app.bind_alias(self.selected, target)
        self.win.deiconify()
        self.win.lift()
        self.refresh()


class MatcherDialog(Dialog):
    key = "matcher"
    title = "Сопоставить с предметом"
    size = (540, 500)

    def __init__(self, app, source: str, on_pick):
        self.source = source
        self.on_pick = on_pick
        super().__init__(app)

    def build(self, body) -> None:
        label(body, "Что означает распознанный текок?", color="text_dim").pack(
            anchor="w", pady=(theme.SPACE["lg"], theme.SPACE["xs"])
        )
        self.source_label = label(body, f"«{clip(self.source, 48)}»", color="gold_soft")
        self.source_label.pack(anchor="w", pady=(0, theme.SPACE["md"]))

        query = ctk.StringVar()
        entry(body, width=460, textvariable=query).pack(fill="x")
        query.trace_add("write", lambda *_a: self.refresh(query.get()))

        frame = ctk.CTkFrame(
            body, fg_color=theme.col("panel_deep"), corner_radius=theme.R
        )
        frame.pack(fill="both", expand=True, pady=theme.SPACE["md"])
        self.tree = Tree(
            frame, [("name", "Предмет", 320), ("price", "Цена", 120)], height=13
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
        self.tree.bind("<Double-1>", lambda _e: self.pick())
        self.refresh()

        bar = action_bar(body)
        Button(bar, "Сопоставить", self.pick, kind="accent", width=130).pack(side="left")
        Button(bar, "Отмена", self.close, width=100).pack(side="right")
        self.win.bind("<Return>", lambda _e: self.pick())

    def refresh(self, query: str = "") -> None:
        items = self.app.book.search(query, limit=300)
        self.tree.fill(
            [(clip(name, 44), format_gold(price, suffix=False)) for name, price in items]
        )

    def pick(self) -> None:
        selection = self.tree.selection()
        if not selection:
            self.info("Выберите предмет в списке", "warn")
            return
        self.on_pick(self.tree.item(selection[0], "values")[0])
        self.close()
