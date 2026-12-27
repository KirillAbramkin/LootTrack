"""Пороги алертов: загрузка из настроек, цветовые уровни, поиск звуков."""

from __future__ import annotations

from pathlib import Path

from ..config import Settings
from ..log import get_logger
from ..models import NO_SOUND, AlertTier
from ..paths import SOUNDS_DIR

log = get_logger("alerts.tiers")

ANIMATIONS = ("none", "sparks", "coins", "fireworks", "meteors", "lightning", "cards")
SOUND_FORMATS = (".mp3", ".wav", ".ogg")

COLOR_LEGENDARY = "#ff00ff"
COLOR_EPIC = "#e74c3c"
COLOR_RARE = "#ffa500"
COLOR_UNCOMMON = "#5dade2"
COLOR_COMMON = "#4ecca3"
COLOR_DEFAULT = "#e8e8e8"

COLOR_RANGES = (
    (50000, COLOR_LEGENDARY),
    (15000, COLOR_EPIC),
    (5000, COLOR_RARE),
    (2000, COLOR_UNCOMMON),
    (500, COLOR_COMMON),
)


def color_for(threshold: int) -> str:
    for limit, color in COLOR_RANGES:
        if threshold >= limit:
            return color
    return COLOR_DEFAULT


def rarity_for(threshold: int) -> str:
    if threshold >= 50000:
        return "Легендарный"
    if threshold >= 15000:
        return "Эпик"
    if threshold >= 5000:
        return "Рарный"
    if threshold >= 2000:
        return "Необычный"
    if threshold >= 500:
        return "Обычный"
    return "Мелкий"


class AlertBook:
    def __init__(self, settings: Settings, sounds_dir: Path | None = None):
        self.settings = settings
        self.sounds_dir = sounds_dir or SOUNDS_DIR
        self.tiers: list[AlertTier] = []
        self.reload()

    def reload(self) -> None:
        raw = self.settings.get("alerts.tiers", []) or []
        tiers: list[AlertTier] = []
        for entry in raw:
            try:
                threshold = int(entry.get("threshold", 0))
            except (TypeError, ValueError):
                continue
            if threshold <= 0:
                continue
            tiers.append(
                AlertTier(
                    threshold=threshold,
                    sound=str(entry.get("sound", NO_SOUND)),
                    animation=str(entry.get("animation", "none")),
                )
            )
        self.tiers = sorted(tiers, key=lambda t: t.threshold, reverse=True)
        log.info("Порогов алертов: %d", len(self.tiers))

    @property
    def enabled(self) -> bool:
        return bool(self.settings.get("alerts.enabled", True))

    def check(self, total: int) -> AlertTier | None:
        if not self.enabled or total <= 0:
            return None
        for tier in self.tiers:
            if total >= tier.threshold:
                return tier
        return None

    def available_sounds(self) -> list[str]:
        if not self.sounds_dir.exists():
            return []
        return sorted(
            p.name for p in self.sounds_dir.iterdir() if p.suffix.lower() in SOUND_FORMATS
        )

    def sound_path(self, filename: str) -> Path | None:
        if not filename or filename == NO_SOUND:
            return None
        exact = self.sounds_dir / filename
        if exact.is_file():
            return exact
        stem = Path(filename).stem
        for ext in SOUND_FORMATS:
            candidate = self.sounds_dir / f"{stem}{ext}"
            if candidate.is_file():
                return candidate
        return None

    def set_tiers(self, entries: list[dict]) -> None:
        self.settings.set("alerts.tiers", entries)
        self.reload()
