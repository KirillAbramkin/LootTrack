"""Модели данных, общие для движка и интерфейса."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class Region:
    left: int
    top: int
    right: int
    bottom: int

    @property
    def width(self) -> int:
        return self.right - self.left

    @property
    def height(self) -> int:
        return self.bottom - self.top

    @property
    def is_valid(self) -> bool:
        return self.width > 8 and self.height > 8

    def as_list(self) -> list[int]:
        return [self.left, self.top, self.right, self.bottom]

    def scaled(self, base_w: int, base_h: int, new_w: int, new_h: int) -> "Region":
        if base_w <= 0 or base_h <= 0 or (base_w, base_h) == (new_w, new_h):
            return self
        kx = new_w / base_w
        ky = new_h / base_h
        return Region(
            int(self.left * kx),
            int(self.top * ky),
            int(self.right * kx),
            int(self.bottom * ky),
        )

    @classmethod
    def from_value(cls, value: Any) -> "Region | None":
        if isinstance(value, (list, tuple)) and len(value) == 4:
            try:
                region = cls(int(value[0]), int(value[1]), int(value[2]), int(value[3]))
            except (TypeError, ValueError):
                return None
            return region if region.is_valid else None
        return None


@dataclass(frozen=True)
class Match:
    canonical: str
    price: int | None
    ratio: float
    source: str

    @property
    def found(self) -> bool:
        return self.price is not None


@dataclass(frozen=True)
class ItemEvent:
    name: str
    raw_name: str
    quantity: int
    unit_price: int | None
    total: int
    time: str
    location: str
    ratio: float = 0.0

    @property
    def resolved(self) -> bool:
        return self.unit_price is not None

    def to_dict(self) -> dict[str, Any]:
        return {
            "type": "item" if self.resolved else "item_unknown",
            "name": self.name,
            "quantity": self.quantity,
            "price": self.unit_price,
            "total": self.total,
            "time": self.time,
            "location": self.location,
        }


@dataclass(frozen=True)
class GoldEvent:
    amount: int
    time: str
    location: str

    def to_dict(self) -> dict[str, Any]:
        return {"type": "gold", "amount": self.amount, "time": self.time, "location": self.location}


@dataclass(frozen=True)
class LocationStat:
    location: str
    gold: int
    items_value: int
    total: int
    seconds: int
    per_hour: int
    is_current: bool


@dataclass(frozen=True)
class StatsSnapshot:
    gold_picked: int = 0
    items_value: int = 0
    total: int = 0
    per_hour: int = 0
    items_count: int = 0
    unique_items: int = 0
    elapsed_seconds: int = 0
    items: dict[str, int] = field(default_factory=dict)
    unknown: dict[str, int] = field(default_factory=dict)
    location: str = "Неизвестно"
    location_stats: tuple[LocationStat, ...] = ()
    categories: dict[str, int] = field(default_factory=dict)
    exp: int = 0
    exp_per_hour: int = 0
    kills: dict[str, int] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return {
            "gold_picked": self.gold_picked,
            "items_value": self.items_value,
            "total": self.total,
            "per_hour": self.per_hour,
            "items_count": self.items_count,
            "unique_items": self.unique_items,
            "unknown_items": len(self.unknown),
            "unknown_count": sum(self.unknown.values()),
            "elapsed_seconds": self.elapsed_seconds,
            "items": dict(self.items),
            "unknown": dict(self.unknown),
            "categories": dict(self.categories),
            "location": self.location,
            "exp": self.exp,
            "exp_per_hour": self.exp_per_hour,
            "kills": dict(self.kills),
            "location_stats": [
                {
                    "location": s.location,
                    "gold": s.gold,
                    "items_value": s.items_value,
                    "total": s.total,
                    "seconds": s.seconds,
                    "per_hour": s.per_hour,
                    "is_current": s.is_current,
                }
                for s in self.location_stats
            ],
        }


@dataclass(frozen=True)
class AlertTier:
    threshold: int
    sound: str
    animation: str

    @property
    def has_sound(self) -> bool:
        return bool(self.sound) and self.sound != NO_SOUND

    @property
    def has_animation(self) -> bool:
        return bool(self.animation) and self.animation != "none"


NO_SOUND = "Без звука"
