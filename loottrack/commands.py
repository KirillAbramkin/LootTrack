"""Роутер команд v2: чистые операции над настройками, ценами и историей.

Команды приходят из интерфейса (построчный JSON, см. `loottrack/protocol.py`)
и выполняются в потоке движка под его блокировкой. Здесь намеренно нет
потоков и UI: только данные, поэтому всё тестируется без OCR и игры.

Контракт: `apply(name, data)` возвращает словарь данных для ответа `result`
и поднимает `CommandError` с текстом для пользователя при ошибке валидации.
"""

from __future__ import annotations

from collections import Counter
from datetime import datetime, timedelta
from typing import Any, Callable

from .alerts.tiers import ANIMATIONS, NO_SOUND
from .log import get_logger

log = get_logger("commands")


class CommandError(Exception):
    """Ошибка входных данных или состояния; текст показывается пользователю."""


def _as_int(value: Any, field: str) -> int:
    if isinstance(value, bool):
        raise CommandError(f"{field}: нужно целое число")
    try:
        return int(value)
    except (TypeError, ValueError):
        raise CommandError(f"{field}: нужно целое число") from None


def _as_text(value: Any, field: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise CommandError(f"{field}: нужна непустая строка")
    return value.strip()


def _clamp(value: int, low: int, high: int) -> int:
    return max(low, min(high, value))


class CommandRouter:
    """Команды без побочных потоков: настройки, цены, неизвестные, история.

    `on_reload` — необязательный callback (перечитать области захвата в движке).
    """

    #: Команды, после которых движок должен переслать новый снимок статистики.
    MUTATIONS = frozenset(
        {
            "reset",
            "delete_session",
            "clear_history",
            "set_settings",
            "reset_settings",
            "set_price",
            "delete_price",
            "clear_aliases",
            "set_alias",
            "bind_price",
            "remove_unknown",
            "clear_unknown",
        }
    )

    def __init__(
        self,
        settings,
        book,
        stats,
        store,
        capture,
        alerts,
        audio,
        on_reload: Callable[[], None] | None = None,
        ocr=None,
    ):
        self.settings = settings
        self.book = book
        self.stats = stats
        self.store = store
        self.capture = capture
        self.alerts = alerts
        self.audio = audio
        self.on_reload = on_reload
        self.ocr = ocr

    # --- входная точка ---------------------------------------------------
    def apply(self, name: str, data: dict[str, Any] | None) -> dict[str, Any]:
        handler = getattr(self, "_cmd_" + name, None)
        if handler is None or not name.replace("_", "").isalnum():
            raise CommandError(f"неизвестная команда: {name}")
        if data is None:
            data = {}
        if not isinstance(data, dict):
            raise CommandError("данные команды должны быть словарём")
        return handler(data)

    # --- настройки -------------------------------------------------------
    def _cmd_get_settings(self, _data: dict) -> dict:
        return {
            "settings": self.settings.data,
            "sounds": self.alerts.available_sounds(),
            "animations": list(ANIMATIONS),
            "no_sound": NO_SOUND,
        }

    def _cmd_set_settings(self, data: dict) -> dict:
        values = data.get("values")
        if not isinstance(values, dict) or not values:
            raise CommandError("values: нужен непустой словарь настроек")
        self.settings.patch(values)
        if isinstance(values.get("engine"), dict) and "fuzzy_threshold" in values["engine"]:
            self.book.threshold = float(self.settings.get("engine.fuzzy_threshold", 0.82))
            self.book._cache.clear()
        alerts_values = values.get("alerts")
        if isinstance(alerts_values, dict) and "volume" in alerts_values:
            self.audio.set_volume(float(self.settings.get("alerts.volume", 0.8) or 0.8))
        cards_values = values.get("cards")
        if isinstance(cards_values, dict) and "sign_price" in cards_values:
            self.book.sign_price = int(self.settings.get("cards.sign_price", 50_000) or 0)
            self.stats.reprice(self.book.price_of)
        self.alerts.reload()
        return {"settings": self.settings.data}

    def _cmd_reset_settings(self, _data: dict) -> dict:
        self.settings.reset()
        self.book.threshold = float(self.settings.get("engine.fuzzy_threshold", 0.82))
        self.book._cache.clear()
        self.audio.set_volume(float(self.settings.get("alerts.volume", 0.8) or 0.8))
        self.book.sign_price = int(self.settings.get("cards.sign_price", 50_000) or 0)
        self.stats.reprice(self.book.price_of)
        self.alerts.reload()
        return {"settings": self.settings.data}

    # --- цены и синонимы --------------------------------------------------
    def _cmd_get_prices(self, data: dict) -> dict:
        query = str(data.get("query") or "")
        limit = _clamp(_as_int(data.get("limit", 500), "limit"), 1, 1000)
        items = self.book.search(query, limit=limit)
        return {
            "items": [[name, price] for name, price in items],
            "total": len(self.book),
            "shown": len(items),
        }

    def _cmd_set_price(self, data: dict) -> dict:
        name = _as_text(data.get("name"), "name")
        price = _as_int(data.get("price", -1), "price")
        if price < 0:
            raise CommandError("price: цена не может быть отрицательной")
        match = self.book.add(name, price)
        # Уже поднятые предметы в текущей сессии пересчитываем по новой цене.
        self.stats.reprice(self.book.price_of)
        return {"name": match.canonical, "price": match.price}

    def _cmd_delete_price(self, data: dict) -> dict:
        name = _as_text(data.get("name"), "name")
        if not self.book.delete(name):
            raise CommandError(f"«{name}» нет в базе цен")
        self.stats.reprice(self.book.price_of)
        return {"deleted": name}

    def _cmd_get_aliases(self, _data: dict) -> dict:
        return {"aliases": dict(self.book.aliases)}

    def _cmd_clear_aliases(self, _data: dict) -> dict:
        keys = list(self.book.aliases)
        for key in keys:
            self.book.remove_alias(key)
        return {"cleared": len(keys)}

    def _cmd_set_alias(self, data: dict) -> dict:
        raw = _as_text(data.get("raw"), "raw")
        target = _as_text(data.get("target"), "target")
        price = self.book.price_of(target) or 0
        self.book.add_alias(raw, target)
        if price:
            qty = self.stats.bind_price(raw, target, price)
        else:
            qty = self.stats.remove_unknown(raw)
        return {"target": target, "price": price, "qty": qty}

    # --- неизвестные предметы ---------------------------------------------
    def _cmd_bind_price(self, data: dict) -> dict:
        raw = _as_text(data.get("raw"), "raw")
        canonical = _as_text(data.get("canonical"), "canonical")
        price = _as_int(data.get("price", -1), "price")
        if price <= 0:
            raise CommandError("price: цена должна быть больше нуля")
        qty = self.stats.bind_price(raw, canonical, price)
        return {"qty": qty}

    def _cmd_remove_unknown(self, data: dict) -> dict:
        name = _as_text(data.get("name"), "name")
        return {"removed": self.stats.remove_unknown(name)}

    def _cmd_clear_unknown(self, _data: dict) -> dict:
        return {"cleared": self.stats.clear_unknown()}

    # --- сессия ------------------------------------------------------------
    def _cmd_reset(self, _data: dict) -> dict:
        self.stats.reset()
        return {}

    def _cmd_get_sessions(self, data: dict) -> dict:
        limit = _clamp(_as_int(data.get("limit", 200), "limit"), 1, 500)
        return {"history": self.store.history(limit=limit), "best": self.store.best()}

    def _cmd_delete_session(self, data: dict) -> dict:
        file_name = _as_text(data.get("file"), "file")
        log.info("Удаление сессии: %s", file_name)
        is_current = file_name == self.store.current_file.name
        if is_current:
            # Текущую сессию нельзя просто удалить: движок тут же запишет её
            # заново. Сначала новый файл, затем удаляем старый.
            self.store.rotate()
        deleted = self.store.delete_session(file_name)
        if is_current:
            self.stats.reset()
        return {"deleted": deleted, "file": file_name, "reset": is_current}

    def _cmd_clear_history(self, _data: dict) -> dict:
        removed = self.store.clear_history(delete_files=True)
        # Текущий файл тоже удалён: начинаем новую сессию с нуля.
        self.stats.reset()
        self.store.rotate()
        return {"removed": removed}

    def _cmd_export_backup(self, _data: dict) -> dict:
        path = self.store.backup()
        if path is None:
            raise CommandError("не удалось создать резервную копию")
        return {"path": str(path)}

    def _cmd_export_session(self, data: dict) -> dict:
        file_name = _as_text(data.get("file"), "file")
        path = self.store.export_session(file_name)
        if path is None:
            raise CommandError(f"сессия «{file_name}» не найдена")
        return {"path": str(path)}

    def _cmd_get_session(self, data: dict) -> dict:
        file_name = _as_text(data.get("file"), "file")
        session = self.store.load_session(file_name)
        if session is None:
            raise CommandError(f"сессия «{file_name}» не найдена")
        return {"session": session}

    # --- аналитика ----------------------------------------------------------
    def _cmd_get_analytics(self, data: dict) -> dict:
        days = _clamp(_as_int(data.get("days", 0), "days"), 0, 3650)
        group = str(data.get("group") or "").strip().lower()
        if group not in ("", "day", "week", "month", "year"):
            raise CommandError("group: ожидается day, week, month или year")
        only_location = str(data.get("location") or "").strip()
        excluded = {
            str(item).strip().lower()
            for item in (self.settings.get("engine.excluded_locations", []) or [])
        }
        cutoff: datetime | None = None
        if days > 0:
            cutoff = datetime.now() - timedelta(days=days)

        sessions = 0
        total = gold = items_value = seconds = 0
        exp_total = kills_total = 0
        locations: dict[str, dict[str, int]] = {}
        items: Counter[str] = Counter()
        item_values: Counter[str] = Counter()
        monsters: Counter[str] = Counter()
        buckets: dict[str, dict[str, int]] = {}

        def bucket_key(stamp: datetime | None) -> str:
            if stamp is None:
                return "без даты"
            if group == "day":
                return stamp.strftime("%Y-%m-%d")
            if group == "week":
                year, week, _ = stamp.isocalendar()
                return f"{year}-W{week:02d}"
            if group == "year":
                return stamp.strftime("%Y")
            return stamp.strftime("%Y-%m")

        for row in self.store.analytics_rows(limit=500):
            entry = row.get("entry") or {}
            payload = row.get("payload")
            stamp = _parse_date(entry.get("date"))
            if cutoff and (stamp is None or stamp < cutoff):
                continue

            session_gold = int(entry.get("gold_picked", 0) or 0)
            session_items = int(entry.get("items_value", 0) or 0)
            session_total = int(entry.get("total", 0) or 0)
            session_seconds = int(entry.get("duration_seconds", 0) or 0)

            if only_location:
                # С фильтром по локации берём только её долю из сессии.
                matched_gold = matched_items = matched_total = matched_seconds = 0
                if payload:
                    for stat in payload.get("location_stats") or []:
                        if str(stat.get("location") or "Неизвестно") != only_location:
                            continue
                        matched_seconds += int(stat.get("seconds", 0) or 0)
                        matched_total += int(stat.get("total", 0) or 0)
                        matched_gold += int(stat.get("gold", 0) or 0)
                        matched_items += int(stat.get("items_value", 0) or 0)
                elif str(entry.get("location") or "Неизвестно") == only_location:
                    matched_gold, matched_items = session_gold, session_items
                    matched_total, matched_seconds = session_total, session_seconds
                if not matched_total and not matched_seconds:
                    continue
                session_gold, session_items = matched_gold, matched_items
                session_total, session_seconds = matched_total, matched_seconds

            sessions += 1
            total += session_total
            gold += session_gold
            items_value += session_items
            seconds += session_seconds

            if payload:
                try:
                    exp_total += max(0, int(payload.get("exp", 0) or 0))
                except (TypeError, ValueError):
                    pass
                raw_kills = payload.get("kills")
                if isinstance(raw_kills, dict):
                    for monster, qty in raw_kills.items():
                        try:
                            qty_int = int(qty or 0)
                        except (TypeError, ValueError):
                            continue
                        if monster and qty_int > 0:
                            monsters[str(monster)] += qty_int
                            kills_total += qty_int

            key = bucket_key(stamp)
            b = buckets.setdefault(
                key, {"sessions": 0, "total": 0, "gold": 0, "items_value": 0, "seconds": 0}
            )
            b["sessions"] += 1
            b["total"] += session_total
            b["gold"] += session_gold
            b["items_value"] += session_items
            b["seconds"] += session_seconds

            if payload:
                for stat in payload.get("location_stats") or []:
                    name = str(stat.get("location") or "Неизвестно")
                    if name.strip().lower() in excluded:
                        continue
                    if only_location and name != only_location:
                        continue
                    bucket = locations.setdefault(name, {"seconds": 0, "total": 0, "gold": 0, "items_value": 0})
                    bucket["seconds"] += int(stat.get("seconds", 0) or 0)
                    bucket["total"] += int(stat.get("total", 0) or 0)
                    bucket["gold"] += int(stat.get("gold", 0) or 0)
                    bucket["items_value"] += int(stat.get("items_value", 0) or 0)
                if not only_location:
                    events = payload.get("event_log") or []
                    if events:
                        for event in events:
                            if event.get("type") != "item":
                                continue
                            name = str(event.get("name") or "")
                            items[name] += int(event.get("quantity", 0) or 0)
                            item_values[name] += int(event.get("total", 0) or 0)
                    else:
                        # Старые сессии без журнала: цена на момент разбора
                        # неизвестна, берём текущую.
                        for name, qty in (payload.get("items") or {}).items():
                            items[str(name)] += int(qty or 0)
                            item_values[str(name)] += (self.book.price_of(name) or 0) * int(qty or 0)
            elif not only_location:
                name = str(entry.get("location") or "Неизвестно")
                if name.strip().lower() in excluded:
                    continue
                bucket = locations.setdefault(name, {"seconds": 0, "total": 0, "gold": 0, "items_value": 0})
                bucket["seconds"] += int(entry.get("duration_seconds", 0) or 0)
                bucket["total"] += int(entry.get("total", 0) or 0)

        location_rows = [
            {
                "location": name,
                "seconds": bucket["seconds"],
                "total": bucket["total"],
                "gold": bucket["gold"],
                "items_value": bucket["items_value"],
                "per_hour": int(bucket["total"] / bucket["seconds"] * 3600) if bucket["seconds"] else 0,
            }
            for name, bucket in locations.items()
        ]
        location_rows.sort(key=lambda row: row["total"], reverse=True)

        item_rows = [
            [name, qty, item_values.get(name, 0)]
            for name, qty in items.items()
        ]
        item_rows.sort(key=lambda row: row[2], reverse=True)

        bucket_rows = [
            {
                "label": label,
                "sessions": data_["sessions"],
                "total": data_["total"],
                "gold": data_["gold"],
                "items_value": data_["items_value"],
                "seconds": data_["seconds"],
                "per_hour": int(data_["total"] / data_["seconds"] * 3600) if data_["seconds"] else 0,
            }
            for label, data_ in sorted(buckets.items())
        ]

        monster_rows = [
            [name, qty]
            for name, qty in sorted(monsters.items(), key=lambda item: (-item[1], item[0]))
        ]

        return {
            "days": days,
            "group": group,
            "location": only_location,
            "sessions": sessions,
            "total": total,
            "gold": gold,
            "items_value": items_value,
            "seconds": seconds,
            "per_hour": int(total / seconds * 3600) if seconds else 0,
            "gold_per_hour": int(gold / seconds * 3600) if seconds else 0,
            "exp": exp_total,
            "exp_per_hour": int(exp_total / seconds * 3600) if seconds else 0,
            "kills": kills_total,
            "locations": location_rows[:50],
            "items": item_rows[:50],
            "monsters": monster_rows[:50],
            "buckets": bucket_rows[-60:],
        }

    # --- области и звук ------------------------------------------------------
    def _cmd_get_regions(self, _data: dict) -> dict:
        chat = getattr(self.capture, "chat", None)
        location = getattr(self.capture, "location", None)
        exp = getattr(self.capture, "exp", None)
        return {
            "window_title": self.capture.window_title,
            "client_size": list(self.capture.calibrated_size),
            "chat": chat.as_list() if chat else None,
            "location": location.as_list() if location else None,
            "exp": exp.as_list() if exp else None,
        }

    def _cmd_reload_regions(self, _data: dict) -> dict:
        self.capture.reload()
        if self.on_reload is not None:
            self.on_reload()
        return {}

    def _cmd_check_regions(self, _data: dict) -> dict:
        """Разовое чтение областей: показывает, что реально видит OCR."""
        from .capture import GameWindow, ScreenGrabber

        window = GameWindow(self.capture.window_title)
        if not window.find(force=True):
            raise CommandError("окно игры не найдено")
        window.restore()
        size = window.client_size()
        origin = window.client_origin()
        grabber = ScreenGrabber()
        chat_lines: list[str] = []
        exp_lines: list[str] = []
        location = ""
        chat = self.capture.resolve("chat", size)
        loc = self.capture.resolve("location", size)
        exp = self.capture.resolve("exp", size) if getattr(self.capture, "exp", None) is not None else None
        if self.ocr is None:
            raise CommandError("OCR недоступен")
        try:
            if chat is not None:
                image = grabber.grab_region(chat, origin)
                if image is not None:
                    chat_lines = self.ocr.read_chat_lines(image)[:4]
            if loc is not None:
                image = grabber.grab_region(loc, origin)
                if image is not None:
                    location = self.ocr.read_line(image) or ""
            if exp is not None:
                image = grabber.grab_region(exp, origin)
                if image is not None:
                    exp_lines = self.ocr.read_chat_lines(image)[:4]
        finally:
            grabber.close()
        return {
            "chat": chat_lines,
            "location": location,
            "exp": exp_lines,
            "chat_region": chat.as_list() if chat else None,
            "location_region": loc.as_list() if loc else None,
            "exp_region": exp.as_list() if exp else None,
            "client_size": [size[0], size[1]],
        }

    def _cmd_preview_sound(self, data: dict) -> dict:
        name = str(data.get("name") or "")
        path = self.alerts.sound_path(name)
        if path is None and name and name != NO_SOUND:
            raise CommandError(f"звук «{name}» не найден")
        self.audio.play(path)
        return {}


def _parse_date(value: Any) -> datetime | None:
    if not isinstance(value, str):
        return None
    try:
        return datetime.strptime(value, "%Y-%m-%d %H:%M")
    except ValueError:
        return None