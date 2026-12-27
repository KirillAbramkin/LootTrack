"""Накопительная статистика сессии."""

from __future__ import annotations

import time
from collections import Counter
from datetime import datetime

from ..log import get_logger
from ..models import GoldEvent, ItemEvent, LocationStat, StatsSnapshot

log = get_logger("domain.stats")

UNKNOWN_LOCATION = "Неизвестно"
GOLD_HISTORY_LIMIT = 240
HISTORY_STEP = 20.0


class SessionStats:
    def __init__(self, types=None):
        self.types = types
        self.gold = 0
        self.items_value = 0
        self.items: Counter[str] = Counter()
        self.unknown: Counter[str] = Counter()
        self.exp = 0
        self.kills: Counter[str] = Counter()
        self.event_log: list[dict] = []
        # Точки (время, итого) — только для Tkinter-аналитики (график в
        # диалоге). В снимок v2 не входят намеренно: аналитика headless
        # читает файлы сессий, а 240 точек в каждом тике раздули бы JSON.
        self.gold_history: list[tuple[float, int]] = []
        self.started_at = time.monotonic()
        # Учёт пауз: пока движок на паузе, время сессии не идёт.
        self._paused_total = 0.0
        self._pause_started: float | None = None
        self._loc_pause_base = 0.0
        self.started_wall = datetime.now()
        self.location = UNKNOWN_LOCATION
        self._loc_stats: dict[str, dict[str, int]] = {}
        self._loc_started = time.monotonic()
        self._loc_gold_base = 0
        self._loc_items_base = 0
        self._last_history = 0.0
        self._last_event_text = ""
        self._type_warnings: set[str] = set()

    def reset(self) -> None:
        now = time.monotonic()
        # Сброс на паузе начинает новую сессию тоже на паузе, иначе время
        # пойдёт, хотя движок и HUD продолжают показывать паузу.
        was_paused = self._pause_started is not None
        self.gold = 0
        self.items_value = 0
        self.items.clear()
        self.unknown.clear()
        self.exp = 0
        self.kills.clear()
        self.event_log.clear()
        self.gold_history.clear()
        self.started_at = now
        self._paused_total = 0.0
        self._pause_started = now if was_paused else None
        self._loc_pause_base = 0.0
        self.started_wall = datetime.now()
        self.location = UNKNOWN_LOCATION
        self._loc_stats.clear()
        self._loc_started = now
        self._loc_gold_base = 0
        self._loc_items_base = 0
        self._last_history = 0.0
        self._last_event_text = ""
        self._type_warnings.clear()

    @property
    def total(self) -> int:
        return self.gold + self.items_value

    def paused_seconds(self) -> float:
        """Сколько всего секунд сессия провела на паузе (с учётом текущей)."""
        total = self._paused_total
        if self._pause_started is not None:
            total += time.monotonic() - self._pause_started
        return total

    def pause(self) -> None:
        if self._pause_started is None:
            self._pause_started = time.monotonic()

    def resume(self) -> None:
        if self._pause_started is not None:
            self._paused_total += time.monotonic() - self._pause_started
            self._pause_started = None

    @property
    def elapsed(self) -> int:
        active = time.monotonic() - self.started_at - self.paused_seconds()
        return int(max(0.0, active))

    @property
    def per_hour(self) -> int:
        seconds = time.monotonic() - self.started_at - self.paused_seconds()
        return int(self.total / seconds * 3600) if seconds > 1 else 0

    @property
    def exp_per_hour(self) -> int:
        seconds = time.monotonic() - self.started_at - self.paused_seconds()
        return int(self.exp / seconds * 3600) if seconds > 1 else 0

    @property
    def last_event(self) -> str:
        return self._last_event_text

    def apply_kill(self, monster: str, exp: int) -> None:
        """Учитывает убийство монстра и полученный за него опыт (0 — без опыта)."""
        if not monster or exp < 0:
            return
        self.exp += int(exp)
        self.kills[str(monster)] += 1
        self._last_event_text = f"+{int(exp):,} опыта ({monster})"

    def apply(self, event: ItemEvent | GoldEvent) -> None:
        if isinstance(event, GoldEvent):
            self.gold += event.amount
            self._last_event_text = f"+{event.amount:,} голд"
            log.info("Добыча: золото +%d (%s)", event.amount, self.location)
        else:
            if event.resolved:
                self.items[event.name] += event.quantity
                self.items_value += event.total
                self._last_event_text = f"{event.name} x{event.quantity} ({event.total:,})"
                log.info(
                    "Добыча: %s x%d = %d (%s)",
                    event.name,
                    event.quantity,
                    event.total,
                    self.location,
                )
            else:
                self.unknown[event.name] += event.quantity
                self._last_event_text = f"{event.name} x{event.quantity} (❓)"
                log.info(
                    "Добыча: %s x%d без цены (%s)",
                    event.name,
                    event.quantity,
                    self.location,
                )
        self.event_log.append(event.to_dict())
        self._sample_history()

    def _sample_history(self) -> None:
        now = time.monotonic()
        if now - self._last_history < HISTORY_STEP:
            return
        self._last_history = now
        self.gold_history.append((now - self.started_at, self.total))
        if len(self.gold_history) > GOLD_HISTORY_LIMIT:
            del self.gold_history[: len(self.gold_history) // 2]

    def set_location(self, name: str) -> bool:
        if not name or name == self.location:
            return False
        self._flush_location()
        self.location = name
        self._loc_started = time.monotonic()
        self._loc_pause_base = self.paused_seconds()
        self._loc_gold_base = self.gold
        self._loc_items_base = self.items_value
        log.info("Локация: %s", name)
        return True

    def _location_seconds(self) -> float:
        """Активное время на текущей локации (без пауз)."""
        paused = self.paused_seconds() - self._loc_pause_base
        return max(0.0, time.monotonic() - self._loc_started - paused)

    def _flush_location(self) -> None:
        if self.location == UNKNOWN_LOCATION:
            return
        self._accumulate(self.location)

    def _accumulate(self, name: str) -> None:
        entry = self._loc_stats.setdefault(name, {"gold": 0, "items_value": 0, "seconds": 0})
        entry["gold"] += self.gold - self._loc_gold_base
        entry["items_value"] += self.items_value - self._loc_items_base
        entry["seconds"] += self._location_seconds()

    def location_summary(self) -> list[LocationStat]:
        totals = {name: dict(data) for name, data in self._loc_stats.items()}
        if self.location != UNKNOWN_LOCATION:
            current = totals.setdefault(self.location, {"gold": 0, "items_value": 0, "seconds": 0})
            current["gold"] += self.gold - self._loc_gold_base
            current["items_value"] += self.items_value - self._loc_items_base
            current["seconds"] += self._location_seconds()

        result = []
        for name, data in totals.items():
            total = data["gold"] + data["items_value"]
            seconds = int(data["seconds"])
            result.append(
                LocationStat(
                    location=name,
                    gold=data["gold"],
                    items_value=data["items_value"],
                    total=total,
                    seconds=seconds,
                    per_hour=int(total / seconds * 3600) if seconds > 0 else 0,
                    is_current=name == self.location,
                )
            )
        result.sort(key=lambda s: s.per_hour, reverse=True)
        return result

    def reprice(self, price_of) -> int:
        """Пересчитывает стоимость уже поднятых предметов по текущим ценам.

        `price_of(name)` возвращает актуальную цену или None. Нужно после
        изменения цены в базе: сессия должна обновиться сразу.
        """
        total = 0
        for entry in self.event_log:
            if entry.get("type") != "item":
                continue
            name = entry.get("name")
            quantity = int(entry.get("quantity", 0) or 0)
            price = price_of(name) if name else None
            if price is None:
                price = int(entry.get("price", 0) or 0)
            entry["price"] = int(price)
            entry["total"] = int(price) * quantity
            total += int(price) * quantity
        self.items_value = total
        return total

    def bind_price(self, raw_name: str, canonical: str, price: int) -> int:
        """Переносит неопознанный предмет в известные по новой цене."""
        qty = self.unknown.pop(raw_name, 0)
        if qty:
            self.items[canonical] = self.items.get(canonical, 0) + qty
            self.items_value += price * qty
            self._last_event_text = f"{canonical} x{qty} ({price * qty:,})"
            self._relabel_event_log(raw_name, canonical, price)
        return qty

    def _relabel_event_log(self, raw_name: str, canonical: str, price: int) -> None:
        """Перевязывает записи журнала: иначе сохранённая сессия разойдётся
        со снимком — в файле предмет останется неизвестным с ценой 0."""
        for entry in self.event_log:
            if entry.get("type") == "item_unknown" and entry.get("name") == raw_name:
                entry["type"] = "item"
                entry["name"] = canonical
                entry["price"] = price
                entry["total"] = int(entry.get("quantity", 0)) * price

    def remove_unknown(self, name: str) -> int:
        return self.unknown.pop(name, 0)

    def clear_unknown(self) -> int:
        count = sum(self.unknown.values())
        self.unknown.clear()
        return count

    def item_values(self) -> dict[str, int]:
        """Суммарная стоимость известных предметов по журналу: имя → сумма.

        Неизвестные (`item_unknown`) без цены и в карту не попадают. В
        сохраняемый снимок `StatsSnapshot.to_dict()` не входит — только в
        протокольное `stats` для окна «Текущая сессия».
        """
        totals: dict[str, int] = {}
        for entry in self.event_log:
            if entry.get("type") != "item":
                continue
            name = entry.get("name")
            if not name:
                continue
            key = str(name)
            totals[key] = totals.get(key, 0) + int(entry.get("total", 0) or 0)
        return totals

    def snapshot(self) -> StatsSnapshot:
        # Подобрано предметов = известные + неизвестные: раньше неизвестные
        # не входили в счётчик, и HUD показывал меньше реального.
        unknown_total = sum(self.unknown.values())
        return StatsSnapshot(
            gold_picked=self.gold,
            items_value=self.items_value,
            total=self.total,
            per_hour=self.per_hour,
            items_count=sum(self.items.values()) + unknown_total,
            unique_items=len(self.items) + len(self.unknown),
            elapsed_seconds=self.elapsed,
            items=dict(self.items),
            unknown=dict(self.unknown),
            location=self.location,
            location_stats=tuple(self.location_summary()),
            categories=self._category_totals(),
            exp=self.exp,
            exp_per_hour=self.exp_per_hour,
            kills=dict(self.kills),
        )

    def _category_totals(self) -> dict[str, int]:
        """Стоимость поднятого по типам предметов (Ресурс/Оружие/...)."""
        if self.types is None:
            return {"Трофей": self.items_value}
        totals: Counter[str] = Counter()
        for entry in self.event_log:
            if entry.get("type") not in ("item", "item_unknown"):
                continue
            name = entry.get("name")
            category = self.types.lookup(name) if name else None
            if not category:
                # Не теряем стоимость: неизвестный тип считаем трофеем,
                # но предупреждаем один раз на имя.
                if name and name not in self._type_warnings:
                    self._type_warnings.add(name)
                    log.warning("Тип предмета не найден: %s → трофеи", name)
                category = "Трофей"
            totals[category] += int(entry.get("total", 0) or 0)
        return dict(totals)
