"""Аналитика: график накопления, топ предметов, локации."""

from __future__ import annotations

import tkinter as tk

import customtkinter as ctk

from .. import theme
from ..widgets import Button, Tree, clip, format_duration, format_gold
from .base import Dialog, action_bar, label

GRAPH_H = 130


def _table(parent, caption: str, columns, height: int):
    """Карточка с заголовком и таблицей. Возвращает дерево."""
    card = ctk.CTkFrame(parent, fg_color=theme.col("panel_deep"), corner_radius=theme.R)
    card.pack(side="left", fill="both", expand=True, padx=(0, theme.SPACE["sm"]))
    label(card, caption, size=theme.role("small"), color="gold_soft").pack(
        anchor="w", padx=theme.SPACE["md"], pady=(theme.SPACE["sm"], theme.SPACE["xs"])
    )
    tree = Tree(card, columns, height=height)
    tree.pack(fill="both", expand=True, padx=theme.SPACE["xs"], pady=(0, theme.SPACE["xs"]))
    return tree


class AnalyticsDialog(Dialog):
    key = "analytics"
    title = "Аналитика лута"
    subtitle = "Текущая сессия: график, топ предметов, локации"
    size = (720, 640)

    def build(self, body) -> None:
        self.head = label(body, "", color="text_dim")
        self.head.pack(anchor="w", pady=(theme.SPACE["lg"], theme.SPACE["md"]))

        graph = ctk.CTkFrame(
            body, fg_color=theme.col("panel_deep"), corner_radius=theme.R, height=GRAPH_H
        )
        graph.pack(fill="x")
        graph.pack_propagate(False)
        self.canvas = tk.Canvas(
            graph,
            height=GRAPH_H,
            highlightthickness=0,
            bd=0,
            bg=theme.col("panel_deep"),
        )
        self.canvas.pack(fill="both", expand=True, padx=theme.SPACE["sm"], pady=theme.SPACE["sm"])
        self.canvas.bind("<Configure>", lambda _e: self.draw_graph())

        columns = ctk.CTkFrame(body, fg_color="transparent")
        columns.pack(fill="both", expand=True, pady=theme.SPACE["md"])

        self.items_tree = _table(
            columns,
            "ТОП ПРЕДМЕТОВ",
            [("name", "Предмет", 200), ("qty", "Шт", 50), ("total", "Всего", 100)],
            11,
        )
        self.loc_tree = _table(
            columns,
            "ЛОКАЦИИ",
            [
                ("name", "Локация", 160),
                ("time", "Время", 70),
                ("total", "Всего", 90),
                ("rate", "В/ч", 80),
            ],
            11,
        )

        bar = action_bar(body)
        Button(bar, "Обновить", self.fill, width=100).pack(side="left")
        Button(bar, "Закрыть", self.close, width=100).pack(side="right")
        self.fill()

    def fill(self) -> None:
        stats = self.app.current_stats
        self.head.configure(
            text=clip(
                f"Сессия: {format_gold(stats.total)}   ·   {format_gold(stats.per_hour)}/ч   ·   "
                f"{format_duration(stats.elapsed_seconds)}   ·   локация: {stats.location}",
                96,
            )
        )

        book = self.app.book
        rows = [
            (clip(name, 26), qty, format_gold((book.price_of(name) or 0) * qty, suffix=False))
            for name, qty in stats.items.items()
        ]
        rows.sort(key=lambda row: int(row[2].replace(" ", "")), reverse=True)
        self.items_tree.fill(rows[:80])

        self.loc_tree.fill(
            [
                (
                    clip(s.location, 22),
                    format_duration(s.seconds),
                    format_gold(s.total, suffix=False),
                    format_gold(s.per_hour, suffix=False),
                )
                for s in stats.location_stats
            ]
        )
        self.draw_graph()

    def draw_graph(self) -> None:
        canvas = self.canvas
        canvas.delete("all")
        width = max(10, canvas.winfo_width())
        height = max(10, canvas.winfo_height())
        canvas.create_rectangle(0, 0, width, height, outline=theme.col("border_soft"))

        history = self.app.stats.gold_history
        font = theme.font(theme.role("small"))
        if len(history) < 2:
            canvas.create_text(
                width // 2,
                height // 2,
                text="График появится после первых дропов",
                fill=theme.col("text_dim"),
                font=font,
            )
            return

        max_x = history[-1][0] or 1
        max_y = max(point[1] for point in history) or 1
        coords = []
        for seconds, value in history:
            x = theme.SPACE["md"] + (seconds / max_x) * (width - theme.SPACE["xl"])
            y = height - theme.SPACE["md"] - (value / max_y) * (height - theme.SPACE["xl"])
            coords.extend((x, y))
        canvas.create_line(*coords, fill=theme.col("gold_soft"), width=2, smooth=True)
        canvas.create_text(
            theme.SPACE["md"],
            theme.SPACE["md"],
            text=f"пик {format_gold(max_y)}",
            anchor="w",
            fill=theme.col("text_dim"),
            font=font,
        )
