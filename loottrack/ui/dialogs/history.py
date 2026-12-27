"""История прошлых сессий."""

from __future__ import annotations

import customtkinter as ctk

from .. import theme
from ..widgets import Button, Tree, fit, format_duration, format_gold
from .base import Dialog, action_bar, label


class HistoryDialog(Dialog):
    key = "history"
    title = "История сессий"
    subtitle = "Прошлые походы и их результаты"
    size = (780, 540)

    def build(self, body) -> None:
        self.summary = label(body, "", color="text_dim")
        self.summary.pack(anchor="w", pady=(theme.SPACE["lg"], theme.SPACE["sm"]))

        frame = ctk.CTkFrame(
            body, fg_color=theme.col("panel_deep"), corner_radius=theme.R
        )
        frame.pack(fill="both", expand=True)
        self.tree = Tree(
            frame,
            [
                ("date", "Дата", 120),
                ("duration", "Время", 80),
                ("total", "Всего", 110),
                ("gold", "Золото", 100),
                ("items", "Предметы", 110),
                ("rate", "В час", 100),
                ("count", "Шт", 60),
                ("location", "Локация", 150),
            ],
            height=14,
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
        self.tree.bind("<<TreeviewSelect>>", lambda _e: self._on_select())
        self.tree.bind("<Double-1>", lambda _e: self._open_details())

        self.details = label(body, "Выберите сессию — ниже появятся её локации", color="text_faint")
        self.details.pack(anchor="w", pady=theme.SPACE["md"])

        bar = action_bar(body)
        Button(bar, "Детали сессии", self._open_details, width=130).pack(side="left")
        Button(bar, "Обновить", self._reload, width=100).pack(
            side="left", padx=theme.SPACE["md"]
        )
        Button(bar, "Закрыть", self.close, width=100).pack(side="right")
        self._reload()

    def _reload(self) -> None:
        self._rows = self.app.store.history()
        rows = []
        for entry in self._rows:
            rows.append(
                (
                    entry.get("date", "?"),
                    format_duration(entry.get("duration_seconds")),
                    format_gold(entry.get("total"), suffix=False),
                    format_gold(entry.get("gold_picked"), suffix=False),
                    format_gold(entry.get("items_value"), suffix=False),
                    format_gold(entry.get("per_hour"), suffix=False),
                    entry.get("items_count", 0),
                    fit(entry.get("location", "—"), 150),
                )
            )
        self.tree.fill(rows)
        best = self.app.store.best()
        self.summary.configure(
            text=self._summary_text(best),
            text_color=theme.col("text_dim") if best else theme.col("text_faint"),
        )

    @staticmethod
    def _summary_text(best) -> str:
        if not best:
            return "Сохранённых сессий пока нет"
        return (
            f"Лучший результат: {format_gold(best.get('total'))} "
            f"за {format_duration(best.get('duration_seconds'))} "
            f"({format_gold(best.get('per_hour'))}/ч, {best.get('date', '?')})"
        )

    def _on_select(self) -> None:
        selection = self.tree.selection()
        if not selection:
            return
        file_name = self._file_for_row(self.tree.index(selection[0]))
        if not file_name:
            return
        data = self.app.store.load_session(file_name)
        if not data:
            return
        locations = [s.get("location", "?") for s in data.get("location_stats") or []]
        width = self.win.winfo_width() if self.win else self.size[0]
        self.details.configure(
            text=fit(
                f"Файл: {file_name}   Локации: " + (", ".join(locations[:8]) or "—"),
                max(200, width - 4 * theme.SPACE["lg"]),
            )
        )

    def _file_for_row(self, index: int) -> str | None:
        history = getattr(self, "_rows", None)
        if history is None:
            history = self._rows = self.app.store.history()
        if 0 <= index < len(history):
            return history[index].get("file")
        return None

    def _open_details(self) -> None:
        selection = self.tree.selection()
        if not selection:
            self.info("Выберите сессию в списке", "warn")
            return
        self._on_select()
