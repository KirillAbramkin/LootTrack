"""Настройки приложения с глубоким слиянием и отложенной записью."""

from __future__ import annotations

import copy
from pathlib import Path
from typing import Any

from .jsonio import read_json, write_json
from .log import get_logger
from .models import NO_SOUND
from .paths import SETTINGS_FILE

log = get_logger("settings")

DEFAULT_TIER = {"threshold": 5000, "sound": "game.mp3", "animation": "none"}
DEFAULT_TIERS = [
    {"threshold": 5000, "sound": "game.mp3", "animation": "none"},
    {"threshold": 10000, "sound": "game.mp3", "animation": "none"},
    {"threshold": 30000, "sound": "game.mp3", "animation": "coins"},
    {"threshold": 100000, "sound": "game.mp3", "animation": "fireworks"},
    {"threshold": 1000000, "sound": "game.mp3", "animation": "cards"},
]

DEFAULTS: dict[str, Any] = {
    "hud": {
        "x": 100,
        "y": 100,
        "opacity": 0.92,
        "compact": False,
        "font_size": 11,
        "scale": 1.0,
        # Тема HUD: glass | royal (fantasy — скрытая legacy).
        "theme": "glass",
    },
    "engine": {
        "interval": 0.25,
        "ocr_lang": "rus+eng",
        # Число экземпляров постоянного OCR: "auto" (старт с 1, до 5 при
        # нагрузке) или фиксированное 1..5.
        "ocr_workers": "auto",
        "autosave_seconds": 300,
        "location_scan_seconds": 15,
        # В «нефармовой» локации опрашиваем чаще, чтобы быстро поймать выход.
        "location_scan_fast": 3.0,
        "force_ocr_seconds": 6.0,
        # Минимальная пауза между OCR-чтениями чата (секунды).
        "ocr_min_gap": 1.0,
        # После скольких стабильных циклов выключать force-OCR; 0 = всегда.
        "force_silence": 4,
        "fuzzy_threshold": 0.82,
        "ocr_scale": 2,
        # Считывать опыт и убийства монстров из отдельной области «Опыт».
        "exp_enabled": True,
        # Показывать строки опыта на HUD (при включённом учёте).
        "exp_hud": True,
        # Локации, которые не считаем местом фарма (город, башни и т.п.).
        "excluded_locations": ["Столица Варлон", "Аранта", "Башня Ксеноса"],
    },
    "trace": {
        # Единый дефолт трассировки OCR для GUI и headless.
        "ocr": True,
    },
    "alerts": {
        "enabled": True,
        "volume": 0.8,
        "tiers": [],
    },
    "fx": {
        # Глобальный минимум суммы для показа эффекта; 0 — решают тиры.
        "threshold": 0,
        "duration_seconds": 2.2,
        "intensity": 1.0,
        # 0 — основной монитор; 1.. — остальные.
        "monitor": 0,
    },
    "wizard": {
        "done": False,
    },
    "cards": {
        # Цена одного знака отличия; цена карты = знаки × знак.
        "sign_price": 50_000,
    },
}


def _deep_merge(base: dict, override: dict) -> dict:
    result = copy.deepcopy(base)
    for key, value in override.items():
        if isinstance(result.get(key), dict) and isinstance(value, dict):
            result[key] = _deep_merge(result[key], value)
        else:
            result[key] = value
    return result


class Settings:
    def __init__(self, path: Path | None = None):
        self.path = path or SETTINGS_FILE
        self._data = _deep_merge(DEFAULTS, read_json(self.path, {}) or {})
        self._dirty = False
        if not self.get("alerts.tiers"):
            self._data["alerts"]["tiers"] = [dict(tier) for tier in DEFAULT_TIERS]
            self.flush()

    def get(self, dotted: str, default: Any = None) -> Any:
        """Значение настройки по пути вида "секция.ключ".

        Явный `None` в файле неразличим от «не задано»: в обоих случаях
        возвращается `default`. Это осознано: `null` в settings.json
        означает «сбросить к дефолту», а не «оставить пустым».
        """
        node: Any = self._data
        for part in dotted.split("."):
            if not isinstance(node, dict):
                return default
            if part not in node:
                return default
            node = node[part]
        return default if node is None else node

    def set(self, dotted: str, value: Any, save: bool = True) -> None:
        parts = dotted.split(".")
        node = self._data
        for part in parts[:-1]:
            child = node.get(part)
            if not isinstance(child, dict):
                child = {}
                node[part] = child
            node = child
        node[parts[-1]] = value
        self._dirty = True
        if save:
            self.flush()

    def patch(self, values: dict[str, Any], save: bool = True) -> None:
        self._data = _deep_merge(self._data, values)
        self._dirty = True
        if save:
            self.flush()

    def flush(self) -> None:
        if not self._dirty:
            return
        if write_json(self.path, self._data):
            self._dirty = False

    def ensure_file(self) -> bool:
        """Создаёт settings.json при первом запуске, не трогая существующий."""
        if self.path.exists():
            return False
        self._dirty = True
        self.flush()
        return self.path.exists()

    def reset(self) -> None:
        self._data = copy.deepcopy(DEFAULTS)
        if not self._data["alerts"]["tiers"]:
            self._data["alerts"]["tiers"] = [dict(tier) for tier in DEFAULT_TIERS]
        self._dirty = True
        self.flush()

    @property
    def data(self) -> dict[str, Any]:
        return copy.deepcopy(self._data)
