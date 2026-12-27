"""Настройки: оверлей, движок и OCR, области захвата, пороги алертов."""

from __future__ import annotations

import subprocess
import sys

import customtkinter as ctk

from ...alerts import ANIMATIONS, NO_SOUND, color_for, rarity_for
from ...models import AlertTier
from ...paths import APP_DIR
from .. import theme
from ..widgets import Button, Scroll, Switch, format_gold
from .base import Dialog, action_bar, entry, label

TOOL_MODULE = "loottrack.tools.select_region"
LABEL_W = 210


def _option(master, values, variable, width: int):
    return ctk.CTkOptionMenu(
        master,
        values=values,
        variable=variable,
        width=width,
        height=theme.px("control_sm"),
        fg_color=theme.col("panel_alt"),
        button_color=theme.col("border"),
        text_color=theme.col("text"),
        dropdown_fg_color=theme.col("panel_alt"),
        dropdown_text_color=theme.col("text"),
        dropdown_hover_color=theme.col("panel_hover"),
        font=theme.font(theme.role("small")),
    )


class SettingsDialog(Dialog):
    key = "settings"
    title = "Настройки"
    subtitle = "Оверлей, OCR, области захвата, алерты"
    size = (640, 780)

    def build(self, body) -> None:
        self.tier_frames: list[tuple[AlertTier, dict]] = []
        self._picker: subprocess.Popen | None = None

        scroll = Scroll(body)
        scroll.pack(fill="both", expand=True)

        self.opacity = ctk.DoubleVar(value=float(self.app.settings.get("hud.opacity", 0.92)))
        self.font_size = ctk.IntVar(value=int(self.app.settings.get("hud.font_size", 11)))
        self.compact = ctk.BooleanVar(value=bool(self.app.settings.get("hud.compact", False)))
        self.interval = ctk.StringVar(value=str(self.app.settings.get("engine.interval", 0.25)))
        self.autosave = ctk.StringVar(value=str(self.app.settings.get("engine.autosave_seconds", 300)))
        self.loc_scan = ctk.StringVar(
            value=str(self.app.settings.get("engine.location_scan_seconds", 15))
        )
        self.force_ocr = ctk.StringVar(value=str(self.app.settings.get("engine.force_ocr_seconds", 6)))
        self.fuzzy = ctk.StringVar(value=str(self.app.settings.get("engine.fuzzy_threshold", 0.82)))
        self.alerts_on = ctk.BooleanVar(value=bool(self.app.settings.get("alerts.enabled", True)))

        self._card(scroll, "Оверлей", self._build_overlay)
        self._card(scroll, "Движок и OCR", self._build_engine)
        self._card(scroll, "Области захвата", self._build_regions)
        self._card(scroll, "Пороги алертов", self._build_alerts)

        bar = action_bar(body)
        Button(bar, "Сохранить", self.save, kind="accent", width=120).pack(side="left")
        Button(bar, "Отмена", self.close, width=100).pack(
            side="left", padx=theme.SPACE["md"]
        )
        Button(bar, "Сбросить всё", self._reset_all, kind="danger", width=130).pack(side="right")

    # -- каркас ------------------------------------------------------------

    def _card(self, master, caption: str, builder) -> None:
        label(master, caption, size=theme.role("small"), color="gold_soft").pack(
            anchor="w", padx=theme.SPACE["sm"], pady=(theme.SPACE["md"], theme.SPACE["sm"])
        )
        card = ctk.CTkFrame(
            master, fg_color=theme.col("panel_alt"), corner_radius=theme.R
        )
        card.pack(fill="x", padx=theme.SPACE["sm"])
        builder(card)

    def _field(self, master, text: str, variable) -> None:
        row = ctk.CTkFrame(master, fg_color="transparent")
        row.pack(fill="x", padx=theme.SPACE["lg"], pady=theme.SPACE["xs"])
        label(row, text).pack(side="left")
        entry(row, width=90, textvariable=variable).pack(side="right")

    def _slider(self, master, text, variable, lo, hi, count) -> None:
        row = ctk.CTkFrame(master, fg_color="transparent")
        row.pack(fill="x", padx=theme.SPACE["lg"], pady=theme.SPACE["xs"])
        label(row, text, width=LABEL_W).pack(side="left")
        ctk.CTkSlider(
            row,
            from_=lo,
            to=hi,
            variable=variable,
            number_of_steps=count,
            height=14,
            fg_color=theme.col("panel_deep"),
            progress_color=theme.col("gold"),
            button_color=theme.col("gold"),
            button_hover_color=theme.col("gold_hover"),
        ).pack(side="left", fill="x", expand=True, padx=(theme.SPACE["md"], 0))

    # -- секции ------------------------------------------------------------

    def _build_overlay(self, card) -> None:
        self._slider(card, "Прозрачность", self.opacity, 0.4, 1.0, 60)
        self._slider(card, "Размер шрифта", self.font_size, 9, 16, 7)
        row = ctk.CTkFrame(card, fg_color="transparent")
        row.pack(fill="x", padx=theme.SPACE["lg"], pady=theme.SPACE["xs"])
        Switch(row, text="Компактный режим", variable=self.compact).pack(side="left")
        Button(row, "Сбросить позицию", self._reset_position, width=150).pack(side="right")
        ctk.CTkFrame(card, fg_color="transparent", height=theme.SPACE["xs"]).pack()

    def _build_engine(self, card) -> None:
        self._field(card, "Интервал сканирования, с", self.interval)
        self._field(card, "Принудительный OCR раз в, с", self.force_ocr)
        self._field(card, "Сканировать локацию раз в, с", self.loc_scan)
        self._field(card, "Автосохранение раз в, с", self.autosave)
        self._field(card, "Порог нечёткого совпадения (0.5–1.0)", self.fuzzy)
        self._status_line(card)

    def _status_line(self, master) -> None:
        parts = []
        engine = self.app.engine
        if engine is not None and engine.running:
            parts.append("движок: работает")
        ocr = self.app.ocr
        if ocr is not None:
            # Счётчики есть не у всех реализаций OCR, поэтому через getattr.
            parts.append(
                f"OCR: {getattr(ocr, 'runs', 0)} вызовов, "
                f"{getattr(ocr, 'last_ms', 0)} мс, ошибок {getattr(ocr, 'failures', 0)}"
            )
        if self.app.audio is not None:
            parts.append(f"звук: {getattr(self.app.audio, 'backend', '—')}")
        label(
            master,
            "   |   ".join(parts) or "статус неизвестен",
            size=theme.role("small"),
            color="text_faint",
        ).pack(anchor="w", padx=theme.SPACE["lg"], pady=(theme.SPACE["xs"], theme.SPACE["md"]))

    def _build_regions(self, card) -> None:
        self.region_label = label(
            card, self._describe_regions(), color="text_dim", justify="left", wraplength=560
        )
        self.region_label.pack(anchor="w", padx=theme.SPACE["lg"], pady=theme.SPACE["md"])
        buttons = ctk.CTkFrame(card, fg_color="transparent")
        buttons.pack(fill="x", padx=theme.SPACE["lg"], pady=(0, theme.SPACE["md"]))
        Button(buttons, "Выбрать области…", self._pick_regions, kind="accent", width=160).pack(side="left")
        Button(buttons, "Проверить захват", self._test_capture, width=140).pack(
            side="left", padx=theme.SPACE["md"]
        )

    def _build_alerts(self, card) -> None:
        Switch(card, text="Алерты включены", variable=self.alerts_on).pack(
            anchor="w", padx=theme.SPACE["lg"], pady=(theme.SPACE["md"], theme.SPACE["sm"])
        )
        self.tiers_box = ctk.CTkFrame(card, fg_color="transparent")
        self.tiers_box.pack(fill="x", padx=theme.SPACE["lg"])
        for tier in self.app.alerts.tiers:
            self._add_tier_ui(tier)
        Button(card, "Добавить порог", self._add_tier, width=150).pack(
            anchor="w", padx=theme.SPACE["lg"], pady=(theme.SPACE["sm"], theme.SPACE["lg"])
        )

    def _add_tier_ui(self, tier: AlertTier) -> None:
        frame = ctk.CTkFrame(
            self.tiers_box, fg_color=theme.col("panel_deep"), corner_radius=theme.R
        )
        frame.pack(fill="x", pady=theme.SPACE["xs"])
        color = color_for(tier.threshold)
        ctk.CTkFrame(frame, fg_color=color, width=3, corner_radius=0).pack(
            side="left", fill="y"
        )

        threshold = ctk.StringVar(value=str(tier.threshold))
        sound = ctk.StringVar(value=tier.sound or NO_SOUND)
        animation = ctk.StringVar(value=tier.animation or "none")

        label(
            frame, f"от {format_gold(tier.threshold)}", color=color,
            size=theme.role("small"), width=104,
        ).pack(side="left", padx=(theme.SPACE["md"], 0))
        entry(frame, width=74, textvariable=threshold).pack(
            side="left", padx=theme.SPACE["sm"]
        )
        _option(frame, self._sound_values(), sound, 186).pack(
            side="left", padx=theme.SPACE["xs"]
        )
        _option(frame, list(ANIMATIONS), animation, 116).pack(
            side="left", padx=theme.SPACE["xs"]
        )
        Button(frame, "▶", lambda s=sound: self.app.preview_sound(s.get()), width=30).pack(
            side="left", padx=theme.SPACE["xs"]
        )
        Button(frame, "✖", lambda: self._remove_tier(frame), kind="danger", width=30).pack(
            side="left", padx=theme.SPACE["xs"]
        )
        label(
            frame, rarity_for(tier.threshold), size=theme.role("small"), color="text_faint"
        ).pack(side="left", padx=theme.SPACE["xs"])
        self.tier_frames.append(
            (tier, {"frame": frame, "threshold": threshold, "sound": sound, "animation": animation})
        )

    def _remove_tier(self, frame) -> None:
        self.tier_frames = [pair for pair in self.tier_frames if pair[1]["frame"] is not frame]
        frame.destroy()

    def _sound_values(self) -> list[str]:
        return [NO_SOUND] + self.app.alerts.available_sounds()

    def _add_tier(self) -> None:
        self._add_tier_ui(AlertTier(threshold=1000, sound=NO_SOUND, animation="none"))

    # -- действия ----------------------------------------------------------

    def _describe_regions(self) -> str:
        chat = self.app.capture.chat
        location = self.app.capture.location
        size = self.app.capture.calibrated_size
        if chat is None:
            return "Область чата не выбрана — запустите «Выбрать области…»"
        return (
            f"Чат: {chat.as_list()} (окно {size[0]}x{size[1]})\n"
            f"Локация: {location.as_list() if location else 'не выбрана (статистика по зоне будет общей)'}"
        )

    def _pick_regions(self) -> None:
        if self._picker is not None and self._picker.poll() is None:
            self.info("Окно выбора уже открыто", "warn")
            return
        if getattr(sys, "frozen", False):
            command = [sys.executable, "--select-region"]
        else:
            command = [sys.executable, "-m", TOOL_MODULE]
        try:
            self._picker = subprocess.Popen(command, cwd=str(APP_DIR))
        except OSError as exc:
            self.info(f"Не удалось запустить выбор областей: {exc}", "error")
            return
        self.win.withdraw()
        self._wait_picker()

    def _wait_picker(self) -> None:
        if self._picker is None or self.win is None:
            return
        if self._picker.poll() is None:
            self.win.after(300, self._wait_picker)
            return
        code = self._picker.returncode
        self._picker = None
        self.win.deiconify()
        self.win.lift()
        self.region_label.configure(text=self._describe_regions())
        if code == 0:
            self.app.reload_regions()
            self.info("Области сохранены")
        else:
            self.info("Выбор областей отменён")

    def _test_capture(self) -> None:
        result = self.app.test_capture()
        self.info(result, "info" if result.startswith("OK") else "warn")

    def _reset_position(self) -> None:
        self.app.save_position(100, 100, rebuild=True)

    def _reset_all(self) -> None:
        from tkinter import messagebox

        if not messagebox.askyesno("Сброс", "Вернуть все настройки к значениям по умолчанию?"):
            return
        self.app.reset_settings()
        self.close()
        self.app.open_settings()

    def save(self) -> None:
        def number(var, fallback, kind=float):
            raw = str(var.get()).strip()
            if kind is float:
                raw = raw.replace(",", ".")
            try:
                return kind(raw)
            except ValueError:
                self.info("Некорректное число — использовано значение по умолчанию", "warn")
                return fallback

        tiers = []
        for _tier, widgets in self.tier_frames:
            try:
                threshold = int(widgets["threshold"].get().strip())
            except ValueError:
                continue
            if threshold <= 0:
                continue
            tiers.append(
                {
                    "threshold": threshold,
                    "sound": widgets["sound"].get(),
                    "animation": widgets["animation"].get(),
                }
            )

        self.app.apply_settings(
            hud={
                "opacity": float(self.opacity.get()),
                "font_size": int(self.font_size.get()),
                "compact": bool(self.compact.get()),
            },
            engine={
                "interval": max(0.05, number(self.interval, 0.25)),
                "force_ocr_seconds": max(1.0, number(self.force_ocr, 6.0)),
                "location_scan_seconds": max(2.0, number(self.loc_scan, 15.0)),
                "autosave_seconds": max(30.0, number(self.autosave, 300.0)),
                "fuzzy_threshold": min(1.0, max(0.5, number(self.fuzzy, 0.82))),
            },
            alerts={"enabled": bool(self.alerts_on.get()), "tiers": tiers},
        )
        self.close()
