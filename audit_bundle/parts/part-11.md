<!-- LootTrack audit bundle: ЧАСТЬ 11 из 15. Не отвечай, пока не получишь все части и промт. -->


===== FILE: loottrack/domain/parser.py (451 lines, 21496 bytes) =====
"""Разбор строк игрового чата в события."""

from __future__ import annotations

import re
from collections import OrderedDict
from datetime import datetime

from .. import trace
from ..data.prices import PriceBook
from ..log import get_logger
from ..models import GoldEvent, ItemEvent

log = get_logger("domain.parser")

RE_ITEM = re.compile(r"(\d{1,2}:\d{2}:\d{2})\s*Получен\s*предмет[:\s]?\s*(.+)", re.IGNORECASE)
RE_GOLD = re.compile(r"(\d{1,2}:\d{2}:\d{2})\s*Поднято\s+([\d\s]{1,12}?)\s*з[а-яё]{4}[ао]", re.IGNORECASE)
# Те же шаблоны без требования времени. Область чата, сдвинутая на несколько
# пикселей вправо, срезает начало строки, и таймстамп «00:13:03» приходит как
# «3:03» — с одним двоеточием, поэтому RE_ITEM не срабатывает и предмет
# молча теряется вместе со своим количеством. Оригинал в таком случае не
# терял строку, а брал время последней разобранной, и повторяем это здесь.
RE_ITEM_NO_TIME = re.compile(r"Получен\s*предмет[:\s]?\s*(.+)", re.IGNORECASE)
RE_GOLD_NO_TIME = re.compile(r"Поднято\s+([\d\s]{1,12}?)\s*з[а-яё]{4}[ао]", re.IGNORECASE)
RE_QTY = re.compile(
    r"[\(\[]?\s*([0-9ЗзОоЧчХхXxбБ]{1,3})\s*шт\.?\s*[\)\]]?"
    r"|[хxХX]\s*([0-9]{1,3})",
    re.IGNORECASE,
)
RE_STRIP = re.compile(r"[*\"`«»|\\/_\[\]{}()<>°#@!&^~?$]")
RE_SPACES = re.compile(r"\s+")
RE_LETTERS = re.compile(r"[^\W\d_]", re.UNICODE)
RE_LATIN = re.compile(r"[A-Za-z]")

MIN_NAME_LEN = 3
MIN_LETTERS = 3
MAX_SEEN = 2000
# Строка может отставать от свежайшей обработанной секунды на несколько
# секунд и всё ещё быть новой: OCR не раз в читает слово «Получен» или
# «золота», и только в следующем кадре строка доходит до парсера целиком.
# Если отсекать её сразу как историю, непосчитанной она останется навсегда.
HISTORY_GRACE = 5

TRANSLIT = str.maketrans(
    {
        "a": "а", "e": "е", "o": "о", "p": "р", "c": "с", "x": "х", "y": "у",
        "k": "к", "m": "м", "t": "т", "b": "в", "h": "н", "n": "п",
        "A": "А", "E": "Е", "O": "О", "P": "Р", "C": "С", "X": "Х", "Y": "У",
        "K": "К", "M": "М", "T": "Т", "B": "В", "H": "Н",
    }
)

_DIGIT_FIXES = {"З": "3", "з": "3", "О": "0", "о": "0", "Ч": "4", "ч": "4", "б": "6", "Б": "6"}


class ChatParser:
    def __init__(self, book: PriceBook, clock=None):
        self.book = book
        self._clock = clock or datetime.now
        self._seen: OrderedDict[str, int] = OrderedDict()
        self._last_time = ""
        self._newest = ""
        self._accepted_at: dict[str, int] = {}
        self.dropped = 0
        self.duplicates = 0
        self._take_note = ""
        self._prime_mode = False

    def reset(self) -> None:
        self._seen.clear()
        self._last_time = ""
        self._newest = ""
        self._accepted_at.clear()
        self.dropped = 0
        self.duplicates = 0
        self._take_note = ""
        self._prime_mode = False

    def prime(self, lines: list[str]) -> int:
        """Помечает строки текущего чата как уже обработанные, не начисляя лут."""
        frame: dict[str, int] = {}
        count = 0
        self._prime_mode = True
        if trace.enabled():
            trace.write("-- синхронизация чата: строки идут в зачёт не будут")
        try:
            for line in lines:
                if self._parse_line(line, frame, "") is not None:
                    count += 1
        finally:
            self._prime_mode = False
        log.info("Пропущено строк текущего чата: %d", count)
        if trace.enabled():
            trace.write("-- синхронизация: помечено строк %d" % count)
        return count

    def parse_frame(self, lines: list[str], location: str) -> list[ItemEvent | GoldEvent]:
        events: list[ItemEvent | GoldEvent] = []
        frame: dict[str, int] = {}
        for line in lines:
            event = self._parse_line(line, frame, location)
            if event is not None:
                events.append(event)
        if trace.enabled():
            trace.write(
                "-- разбор кадра: строк %d, событий %d (всего отброшено %d, повторов %d)"
                % (len(lines), len(events), self.dropped, self.duplicates)
            )
        return events

    def _match_item(self, line: str) -> tuple[str, str, bool] | None:
        """Время, остаток строки и признак того, что время прочитано из строки.

        Третий элемент нужен, чтобы отличить настоящий лут с обрезанным
        таймстампом от фрагмента OCR без времени: такие фрагменты берутся, только
        если предмет известный. Иначе «Получен предмет: Щепка 6» превращается в
        лут и раздувает счётчик строк секунды.
        """
        match = RE_ITEM.search(line)
        if match:
            time_str, rest = match.group(1), match.group(2)
        else:
            loose = RE_ITEM_NO_TIME.search(line)
            if not loose:
                return None
            time_str, rest = "", loose.group(1)
        from_line = bool(time_str) and self._valid_time(time_str)
        return self._keep_time(time_str), rest, from_line

    def _match_gold(self, line: str) -> tuple[str, int] | None:
        """Время и сумма для сообщения о поднятом золоте."""
        match = RE_GOLD.search(line)
        if match:
            time_str, amount = match.group(1), self._parse_amount(match.group(2))
        else:
            loose = RE_GOLD_NO_TIME.search(line)
            if not loose:
                return None
            time_str, amount = "", self._parse_amount(loose.group(1))
        return self._keep_time(time_str), amount

    def _keep_time(self, time_str: str) -> str:
        """Проверяет время из OCR и запоминает последнее надёжное."""
        if time_str and not self._valid_time(time_str):
            time_str = ""
        if time_str:
            self._last_time = time_str
        elif self._last_time:
            time_str = self._last_time
        return time_str

    @staticmethod
    def _valid_time(value: str) -> bool:
        """Часы из OCR иногда приходят мусором вроде «99:99:99».

        Такое значение нельзя принимать: сдвинутая граница свежести отсекла бы
        весь дальнейший лут как «историю».
        """
        parts = value.split(":")
        if len(parts) not in (2, 3) or not all(part.isdigit() for part in parts):
            return False
        hours, minutes = int(parts[0]), int(parts[1])
        if hours > 23 or minutes > 59:
            return False
        return len(parts) == 2 or int(parts[2]) <= 59

    @staticmethod
    def _seconds(value: str) -> int | None:
        """Секунды суток для надёжного сравнения времени."""
        parts = value.split(":")
        if len(parts) != 3 or not all(part.isdigit() for part in parts):
            return None
        hours, minutes, seconds = (int(part) for part in parts)
        if hours > 23 or minutes > 59 or seconds > 59:
            return None
        return hours * 3600 + minutes * 60 + seconds

    def _too_old(self, time_str: str, newest: str) -> bool:
        """Отстаёт ли строка от свежайшей больше, чем на допуск.

        Без допуска строка, прочитанная OCR с опозданием (в первом кадре её
        слово «Получен» или «золота» было искажено), навсегда оставалась бы
        непосчитанной: более свежие строки уже закрепили за собой свежайшую
        секунду, и эта смотрелась историей.
        """
        line, last = self._seconds(time_str), self._seconds(newest)
        if line is None or last is None:
            return True
        delta = last - line
        if delta < -12 * 3600:  # переход через полночь: 23:59 -> 00:00
            delta += 24 * 3600
        return delta > HISTORY_GRACE

    def _near_now(self, time_str: str) -> bool:
        """Похоже ли время на текущие игровые часы (±2 часа)."""
        value = self._seconds(time_str)
        if value is None:
            return False
        now = self._clock()
        current = now.hour * 3600 + now.minute * 60 + now.second
        delta = abs(current - value)
        delta = min(delta, 24 * 3600 - delta)
        return delta <= 2 * 3600

    def _future_noise(self, time_str: str, newest: str) -> bool:
        """OCR прочитал «00:22» как «9:22» — не двигаем границу свежести."""
        if not newest or not time_str:
            return False
        if (self._seconds(time_str) or 0) <= (self._seconds(newest) or 0):
            return False
        return self._near_now(newest) and not self._near_now(time_str)

    def _clock_rescue(self, time_str: str, newest: str) -> bool:
        """Свежайшее время — мусор, а строка совпадает с реальными часами."""
        return self._near_now(time_str) and not self._near_now(newest)

    def _take(self, time_str: str, key: str, frame: dict) -> bool:
        """Считать ли строку новой и отмечать её принятой.

        Сверка идёт по времени и по номеру строки внутри секунды, а не по
        тексту предмета. Текст OCR каждый раз чуть искажает («Сонные шары» то
        «Орбитула»), и сверка по названию считала одну и ту же строку заново.
        Номер строки внутри секунды от шума не зависит.

        Строки старше свежайшей обработанной секунды считаются историей: это
        прокрутка чата назад, и добавлять из неё нечего.

        Причина решения запоминается в `_take_note` — её пишет трассировка.
        """
        if not time_str:
            # Время не прочиталось и подставить нечего: остаётся сверка по тексту.
            if not self._register(key):
                self.duplicates += 1
                self._take_note = "повтор по тексту строки"
                return False
            self._take_note = "время не прочитано, сверено по тексту"
            return True

        newest = self._newest
        if self._future_noise(time_str, newest):
            self._take_note = "неправдоподобное время: %s" % time_str
            return False
        if newest and time_str < newest and not self._is_wrap(time_str):
            if self._too_old(time_str, newest):
                if not self._clock_rescue(time_str, newest):
                    self._take_note = "история: %s < свежайшей %s" % (time_str, newest)
                    return False
                # OCR однажды записал «9:22» вместо «00:22» — чиним границу.
                self._newest = ""
                self._accepted_at.clear()
        if (
            not self._newest
            or time_str > self._newest
            or self._is_wrap(time_str)
        ):
            self._newest = time_str
            self._accepted_at.clear()

        row = frame.get(time_str, 0) + 1
        frame[time_str] = row
        already = self._accepted_at.get(time_str, 0)
        if row <= already:
            self.duplicates += 1
            self._take_note = (
                "повтор: строка %d секунды %s уже учтена (принято %d)"
                % (row, time_str, already)
            )
            return False
        self._accepted_at[time_str] = already + 1
        if not self._register(f"{time_str}|{already + 1}"):
            self._take_note = "повтор ключа %s|%d" % (time_str, already + 1)
            return False
        self._take_note = "строка %d секунды %s" % (row, time_str)
        return True

    def _is_wrap(self, time_str: str) -> bool:
        """В полночь игровые часы идут назад: 23:59 -> 00:00.

        Без такой проверки весь лут после полуночи выглядел бы как история.
        """
        try:
            new_hour = int(time_str.split(":")[0])
            old_hour = int(self._newest.split(":")[0])
        except (ValueError, IndexError):
            return False
        return old_hour >= 22 and new_hour <= 2

    def _parse_line(self, line: str, frame: dict, location: str) -> ItemEvent | GoldEvent | None:
        item = self._match_item(line)
        if item is not None:
            time_str, rest, from_line = item
            name, qty = self._split_name(rest)
            if not name:
                self.dropped += 1
                return self._trace_reject(line, "не осталось названия предмета")
            if self._is_garbage(name):
                self.dropped += 1
                return self._trace_reject(line, "имя слишком короткое: %r" % name)
            reason = self._reject_reason(name, from_line)
            if reason:
                self.dropped += 1
                return self._trace_reject(line, reason)
            key = f"{time_str}|item|{name.lower()}|{qty}"
            if not self._take(time_str, key, frame):
                return self._trace_reject(line, self._take_note)
            event = self._make_item(time_str, name, qty, location)
            return self._trace_accept(
                line,
                "item %r x%d время=%s, %s" % (event.name, qty, time_str or "нет", self._take_note),
                event,
            )

        gold = self._match_gold(line)
        if gold is not None:
            time_str, amount = gold
            if amount <= 0:
                return self._trace_reject(line, "не разобралась сумма золота")
            key = f"{time_str}|gold|{amount}"
            if not self._take(time_str, key, frame):
                return self._trace_reject(line, self._take_note)
            event = GoldEvent(amount, time_str, location)
            return self._trace_accept(
                line, "gold %d время=%s, %s" % (amount, time_str or "нет", self._take_note), event
            )

        return self._trace_reject(
            line, "не разобрано: нет ни «Получен предмет», ни «Поднято … золота»"
        )

    def _trace_reject(self, line: str, why: str) -> None:
        if trace.enabled():
            tag = "СИНХР-ОТКАЗ" if self._prime_mode else "ПРОПУСК"
            trace.write('  [%d] "%s" -> %s: %s' % (trace.frame(), line, tag, why))
        return None

    def _trace_accept(self, line: str, what: str, event):
        if trace.enabled():
            tag = "СИНХР-ПРИНЯТО" if self._prime_mode else "ПРИНЯТО"
            trace.write('  [%d] "%s" -> %s: %s' % (trace.frame(), line, tag, what))
        return event

    def _make_item(self, time_str: str, name: str, qty: int, location: str) -> ItemEvent:
        match = self._resolve(name)
        if match.found:
            return ItemEvent(
                name=match.canonical,
                raw_name=name,
                quantity=qty,
                unit_price=match.price,
                total=match.price * qty,
                time=time_str,
                location=location,
                ratio=match.ratio,
            )
        return ItemEvent(
            name=name,
            raw_name=name,
            quantity=qty,
            unit_price=None,
            total=0,
            time=time_str,
            location=location,
            ratio=match.ratio,
        )

    def _resolve(self, name: str):
        match = self.book.resolve(name)
        if match.found or not RE_LATIN.search(name):
            return match
        translit = name.translate(TRANSLIT)
        if translit != name:
            alt = self.book.resolve(translit)
            if alt.found:
                return alt
        return match

    def _split_name(self, text: str) -> tuple[str, int]:
        quantity = 1
        matches = [
            m
            for m in RE_QTY.finditer(text)
            if m.start() == 0 or not text[m.start() - 1].isalnum()
        ]
        if matches:
            last = matches[-1]
            quantity = self._parse_quantity(last.group(1) or last.group(2))
            for m in reversed(matches):
                text = text[: m.start()] + " " + text[m.end():]
        name = RE_STRIP.sub(" ", text)
        name = RE_SPACES.sub(" ", name).strip(" .,;:!-")
        return name, max(1, quantity)

    @staticmethod
    def _parse_quantity(raw: str) -> int:
        raw = raw.strip()
        if not raw:
            return 1
        # «Х» — это OCR-замена цифры «1», а не числа десять: «ХО» читается как
        # 10, «Х2» как 12. В lootAnalyzer здесь стояло «Х»→10, из-за чего
        # «Х2» превращалось в 102; здесь и��то поведение закреплено тестом.
        raw = raw.replace("Х", "1").replace("х", "1").replace("X", "1").replace("x", "1")
        for bad, good in _DIGIT_FIXES.items():
            raw = raw.replace(bad, good)
        digits = re.sub(r"\D", "", raw)
        if not digits:
            return 1
        try:
            return max(1, int(digits))
        except ValueError:
            return 1

    @staticmethod
    def _parse_amount(raw: str) -> int:
        digits = re.sub(r"[^\d]", "", raw)
        try:
            return int(digits) if digits else 0
        except ValueError:
            return 0

    @staticmethod
    def _is_garbage(name: str) -> bool:
        if len(name) < MIN_NAME_LEN:
            return True
        return len(RE_LETTERS.findall(name)) < MIN_LETTERS

    def _reject_reason(self, name: str, from_line: bool) -> str | None:
        """Причина отказа в луте или None, если брать строку можно.

        Оригинальный парсер отбрасывал латиницу, которую не удалось привязать к
        известному предмету, и вообще не брал строки без прочитанного времени.
        Здесь то же самое: строка без времени принимается, только если предмет
        известный, иначе фрагменты OCR вроде «Получен предмет: one» становятся
        лутом. Латиницу, не привязавшуюся к базе, отбрасываем всегда — иначе
        «Foca» вместо «Роса» попадёт в сессию отдельным предметом.
        """
        if self._resolve(name).found:
            return None
        if RE_LATIN.search(name):
            return "латиница, предмет не найден: %r" % name
        if not from_line:
            return "не прочитано время, а предмет не известен: %r" % name
        return None

    def _register(self, key: str) -> bool:
        if key in self._seen:
            return False
        self._seen[key] = 0
        if len(self._seen) > MAX_SEEN:
            for _ in range(MAX_SEEN // 2):
                self._seen.popitem(last=False)
        return True
===== END FILE: loottrack/domain/parser.py =====


===== FILE: loottrack/domain/stats.py (321 lines, 14093 bytes) =====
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
===== END FILE: loottrack/domain/stats.py =====


===== FILE: loottrack/engine.py (561 lines, 24862 bytes) =====
﻿"""Рабочий поток: захват → OCR → разбор → статистика → алерты."""

from __future__ import annotations

import queue
import threading
import time

from .alerts import AlertBook, AudioPlayer
from .capture import CaptureConfig, ChangeDetector, GameWindow, ScreenGrabber
from .commands import CommandError, CommandRouter
from .config import Settings
from .data import LocationBook, MonsterBook, PriceBook, SessionStore
from .domain import ChatParser, SessionStats
from .domain.exp import ExpParser
from .log import get_logger
from .ocr import OCREngine
from . import protocol, trace
from .messages import (
    DropMessage,
    NoticeMessage,
    ResultMessage,
    SessionSavedMessage,
    StatsMessage,
    WindowMessage,
)
from .models import GoldEvent, StatsSnapshot

log = get_logger("engine")


def chat_enabled(town_paused: bool) -> bool:
    """В мирной локации чат не читаем: покупки и голд не считаются."""
    return not town_paused

PUMP_INTERVAL = 0.02


class Engine(threading.Thread):
    """Единственный поток, который трогает OCR, парсер и статистику.

    Интерфейс общается с ним через `outbox` (исходящие сообщения)
    и `commands` (входящие команды). Доступ к общим объектам — под `lock`.

    Lock-политика (B-08):
    - `stats` и `parser` мутируются только под `self.lock` и только из
      потока движка: `_process_chat` и `_apply_command`.
    - `_push_stats` делает `stats.snapshot()`; вызывается из потока движка,
      поэтому отдельный lock не нужен — мутации к моменту вызова завершены.
    - Чтение снимка из другого потока (headless `_emit_stats`) — под `lock`.
    - `outbox`/`commands` — `queue.Queue`, блокировка не нужна.
    """

    def __init__(
        self,
        settings: Settings,
        capture: CaptureConfig,
        book: PriceBook,
        stats: SessionStats,
        store: SessionStore,
        alerts: AlertBook,
        audio: AudioPlayer,
        ocr: OCREngine,
        outbox: queue.Queue,
    ):
        super().__init__(name="engine", daemon=True)
        self.settings = settings
        self.capture = capture
        self.book = book
        self.stats = stats
        self.store = store
        self.alerts = alerts
        self.audio = audio
        self.ocr = ocr
        self.outbox = outbox
        self.lock = threading.RLock()
        self.commands: queue.Queue = queue.Queue()
        self._stopping = threading.Event()
        self._paused_flag = threading.Event()
        self._reload = threading.Event()
        self.running = False
        self.locations = LocationBook(store.known_locations())
        self.parser = ChatParser(book)
        self.monsters = MonsterBook(
            threshold=float(settings.get("engine.fuzzy_threshold", 0.82))
        )
        self.exp_parser = ExpParser(monsters=self.monsters)
        self.grabber = ScreenGrabber()
        self.window = GameWindow(capture.window_title)
        self._chat_detector = ChangeDetector()
        self._loc_detector = ChangeDetector()
        self._exp_detector = ChangeDetector()
        self._last_ocr = 0.0
        self._last_loc_scan = 0.0
        self._last_exp_ocr = 0.0
        self._exp_primed = False
        # Серия settled-циклов подряд без изменений картинки; обнуляется
        # любым OCR и на reload. Нужна, чтобы выключать force-OCR на
        # стабильной картинке (см. _cycle).
        self._silent_streak = 0
        # Авто-пауза в «нефармовых» локациях (город/башни): покупки не считаем.
        self._town_paused = False
        self._last_save = time.monotonic()
        self._window_reported = True
        self._warned_no_region = False
        self._warned_grab = False
        self._skip_reason = ""
        self._skip_count = 0
        self._skip_at = 0.0
        self._skip_detail = ""
        self.last_stats: StatsSnapshot | None = None
        # Команды интерфейса v2 выполняются здесь же, в потоке движка.
        self.router = CommandRouter(
            settings=settings,
            book=book,
            stats=stats,
            store=store,
            capture=capture,
            alerts=alerts,
            audio=audio,
            on_reload=self.reload_capture,
            ocr=ocr,
        )

    def post(self, command: str, *args, data: dict | None = None, id: int | None = None) -> None:
        self.commands.put((command, args, data, id))

    @property
    def town_paused(self) -> bool:
        """Авто-пауза из-за нефармовой локации (город/башни)."""
        return self._town_paused

    def pause(self) -> None:
        with self.lock:
            self.stats.pause()
        self._paused_flag.set()

    def resume(self) -> None:
        # Если мы в городе, время всё равно остаётся на авто-паузе.
        if not self._town_paused:
            with self.lock:
                self.stats.resume()
        self._paused_flag.clear()

    def stop(self) -> None:
        self._stopping.set()

    def reload_capture(self) -> None:
        self._reload.set()

    def _on_reload(self) -> None:
        log.info("Перечитываю области захвата")
        self.window.refresh_title(self.capture.window_title)
        self._chat_detector.reset()
        self._loc_detector.reset()
        self._exp_detector.reset()
        self._last_ocr = 0.0
        self._last_loc_scan = 0.0
        self._last_exp_ocr = 0.0
        self._exp_primed = False
        self._silent_streak = 0
        self._warned_no_region = False

    def run(self) -> None:  # noqa: C901 - основной цикл, линейная логика
        log.info("Движок запущен")
        self.running = True
        self._window_reported = False
        primed = False
        stats_pushed = False

        while not self._stopping.is_set():
            cycle_started = time.perf_counter()
            # Команды обрабатываем и на паузе: интерфейс должен отвечать всегда.
            self._drain_commands()
            maintain = getattr(self.ocr, "maintain", None)
            if callable(maintain):
                try:
                    maintain()
                except Exception:
                    log.exception("Ошибка обслуживания OCR")
            if not self._paused_flag.is_set():
                try:
                    primed_now = self._cycle(primed)
                    primed = primed_now
                    if not stats_pushed:
                        self._push_stats(())
                        stats_pushed = True
                except Exception:
                    log.exception("Ошибка в цикле опроса")
                    time.sleep(1.0)
            self._sleep_until(cycle_started)

        self.grabber.close()
        self.running = False
        # Команды, поставленные напоследок (например, запросы при закрытии UI),
        # всё равно должны получить ответы.
        self._drain_commands()
        if self._stopping.is_set():
            self._final_save()
        log.info("Движок остановлен")

    def _sleep_until(self, started: float) -> None:
        interval = float(self.settings.get("engine.interval", 0.25))
        remaining = interval - (time.perf_counter() - started)
        if remaining > 0:
            self._stopping.wait(remaining)
        else:
            self._stopping.wait(0.01)

    def _cycle(self, primed: bool) -> bool:
        if self._reload.is_set():
            self._reload.clear()
            self._on_reload()
        if not self.window.find():
            self._report_window(False)
            self._stopping.wait(1.0)
            return primed
        self._report_window(True)
        if self.window.is_minimized():
            self.window.restore()
            self._stopping.wait(0.5)

        client_size = self.window.client_size()
        origin = self.window.client_origin()
        if client_size[0] <= 0 or client_size[1] <= 0:
            if not self._warned_grab:
                self._warned_grab = True
                log.warning("Нулевой размер клиента игры: %s, origin %s", client_size, origin)
            self._stopping.wait(1.0)
            return primed
        if not chat_enabled(self._town_paused):
            # Город/башня: чат не читаем совсем (покупки и голд не считаются),
            # но локацию опрашиваем чаще, чтобы поймать выход.
            self._scan_location(client_size, origin, time.monotonic())
            self._autosave()
            return primed
        chat_region = self.capture.resolve("chat", client_size)
        if chat_region is None:
            if not self._warned_no_region:
                self._warned_no_region = True
                self._notify(
                    "Область чата не задана. Меню → Настройки → Выбрать область.",
                    "warn",
                )
            self._stopping.wait(2.0)
            return primed

        image = self.grabber.grab_region(chat_region, origin)
        if image is None:
            if self.grabber.failed:
                self._stopping.wait(1.0)
            elif not self._warned_grab:
                self._warned_grab = True
                log.warning(
                    "Захват чата вернул пустой кадр: область %s, клиент %s, origin %s",
                    chat_region,
                    client_size,
                    origin,
                )
            return primed

        now = time.monotonic()
        if not primed:
            self._last_ocr = now
            self._process_chat(image, prime=True)
            log.info("Чат синхронизирован, слежу за новыми строками")
            primed = True
        else:
            elapsed = now - self._last_ocr
            force = elapsed >= float(self.settings.get("engine.force_ocr_seconds", 6.0))
            gap = float(self.settings.get("engine.ocr_min_gap", 1.0))
            # Прокрутка чата меняет картинку каждый цикл, и без паузы OCR
            # прогонялся бы подряд несколько раз в секунду. Часть лута приходит
            # не чаще раза в секунду, поэтому ограничиваем частоту чтения.
            settled = elapsed >= gap
            # changed() проверяем только когда пауза прошла: он запоминает
            # картинку, и преждевременный вызов потерял бы сигнал об изменении.
            changed = self._chat_detector.changed(image) if settled else False
            # Force-OCR — страховка от «потерянного» сигнала детектора. Если
            # детектор несколько циклов подряд подтверждает стабильную
            # картинку, форс только жжёт CPU на одном и том же кадре.
            # force_silence=0 возвращает прежний форс каждые force_ocr_seconds.
            silence_limit = int(self.settings.get("engine.force_silence", 4))
            suppressed = False
            if force and silence_limit > 0 and self._silent_streak >= silence_limit:
                force = False
                suppressed = True
                self._trace_skip(
                    "force-OCR выключен: картинка стабильна",
                    "%d циклов без изменений" % self._silent_streak,
                )
            if force or (settled and changed):
                self._flush_skip_trace()
                self._last_ocr = now
                self._silent_streak = 0
                self._process_chat(image, prime=False)
            elif not settled:
                # Причина должна быть постоянной: иначе счётчик не накапливается
                # и каждая строка пишется отдельно, забивая трассировку.
                self._trace_skip("ждём паузу между чтениями", "прошло %.2fс из %.2fс" % (elapsed, gap))
            else:
                self._silent_streak += 1
                # При подавлённом форсе причина уже записана выше.
                if not suppressed:
                    self._trace_skip("картинка чата не изменилась", "%.2fс с последнего чтения" % elapsed)
            if force:
                self._push_stats(())

        self._scan_location(client_size, origin, now)
        self._scan_exp(client_size, origin, now)
        self._autosave()
        return primed

    def _trace_skip(self, reason: str, detail: str = "") -> None:
        """Пишет в трассировку, почему OCR в этом цикле не запускался.

        Цикл идёт четыре раза в секунду, а чтение — примерно раз в секунду,
        поэтому `reason` обязан быть постоянным: он накапливается по счётчику
        и выводится не чаще раза в две секунды. Меняющаяся деталь (сколько
        прошло времени) подставляется в момент вывода.
        """
        if not trace.enabled():
            return
        self._skip_detail = detail
        if reason != self._skip_reason or time.monotonic() - self._skip_at >= 2.0:
            self._flush_skip_trace()
            self._skip_reason = reason
            self._skip_at = time.monotonic()
        self._skip_count += 1

    def _flush_skip_trace(self) -> None:
        if trace.enabled() and self._skip_count:
            text = "нет OCR x%d подряд: %s" % (self._skip_count, self._skip_reason)
            if self._skip_detail:
                text += " (%s)" % self._skip_detail
            trace.write(text)
        self._skip_count = 0
        self._skip_reason = ""
        self._skip_detail = ""

    def _process_chat(self, image, prime: bool) -> None:
        lines = self.ocr.read_chat_lines(image)
        if prime:
            with self.lock:
                self.parser.prime(lines)
            return

        with self.lock:
            events = self.parser.parse_frame(lines, self.stats.location)
            if not events:
                return
            new_items = []
            for event in events:
                self.stats.apply(event)
                if isinstance(event, GoldEvent):
                    continue
                new_items.append(event)
                self._fire_alert(event)
        note_drops = getattr(self.ocr, "note_drops", None)
        if callable(note_drops):
            note_drops(len(events))
        self._push_stats(tuple(new_items))

    def _fire_alert(self, event) -> None:
        if not event.resolved or event.total <= 0:
            return
        tier = self.alerts.check(event.total)
        if tier is None:
            return
        if tier.has_sound:
            self.audio.play(self.alerts.sound_path(tier.sound))
        self.outbox.put(DropMessage(event.name, event.total, tier))

    def _scan_location(self, client_size, origin, now: float) -> None:
        # В «нефармовой» локации опрашиваем чаще, чтобы быстро поймать выход.
        key = "engine.location_scan_fast" if self._town_paused else "engine.location_scan_seconds"
        fallback = 3.0 if self._town_paused else 15.0
        interval = float(self.settings.get(key, fallback))
        if now - self._last_loc_scan < interval:
            return
        self._last_loc_scan = now
        region = self.capture.resolve("location", client_size)
        if region is None:
            return
        image = self.grabber.grab_region(region, origin)
        if image is None or not self._loc_detector.changed(image):
            return
        text = self.ocr.read_line(image)
        if not text:
            return
        name = self.locations.accept(text)
        if not name:
            if self.locations.rejected % 10 == 1:
                log.debug("Отброшено название локации: %r", text)
            return
        excluded = {
            str(item).strip().lower()
            for item in (self.settings.get("engine.excluded_locations", []) or [])
        }
        now_excluded = name.strip().lower() in excluded
        with self.lock:
            changed = self.stats.set_location(name)
        if now_excluded:
            if not self._town_paused:
                # Вход в город/башню: покупки с рынка не считаем, время стоит.
                self._town_paused = True
                if not self._paused_flag.is_set():
                    with self.lock:
                        self.stats.pause()
                self._notify(f"пауза: {name}", "info")
                self._push_stats(())
            return
        if self._town_paused:
            self._town_paused = False
            if not self._paused_flag.is_set():
                with self.lock:
                    self.stats.resume()
            self._notify("фарм продолжен", "ok")
            self._push_stats(())
            return
        if changed:
            self._push_stats(())

    def _exp_enabled(self) -> bool:
        return bool(self.settings.get("engine.exp_enabled", True))

    def _scan_exp(self, client_size, origin, now: float) -> None:
        """Чтение области опыта (лог боя) и учёт убийств/опыта."""
        self.monsters.set_threshold(float(self.settings.get("engine.fuzzy_threshold", 0.82)))
        if not self._exp_enabled():
            self._exp_primed = False
            self._last_exp_ocr = 0.0
            self._exp_detector.reset()
            return
        if getattr(self.capture, "exp", None) is None:
            self._exp_primed = False
            self._last_exp_ocr = 0.0
            return
        region = self.capture.resolve("exp", client_size)
        if region is None:
            self._exp_primed = False
            self._last_exp_ocr = 0.0
            return
        gap = float(self.settings.get("engine.ocr_min_gap", 1.0))
        if self._last_exp_ocr and now - self._last_exp_ocr < gap:
            return
        image = self.grabber.grab_region(region, origin)
        if image is None:
            return
        if not self._exp_primed:
            self._last_exp_ocr = now
            self._exp_detector.changed(image)
            lines = self.ocr.read_chat_lines(image)
            with self.lock:
                skipped = self.exp_parser.prime(lines)
            log.info("Журнал опыта синхронизирован, пропущено строк: %d", skipped)
            self._exp_primed = True
            return
        if not self._exp_detector.changed(image):
            return
        self._last_exp_ocr = now
        lines = self.ocr.read_chat_lines(image)
        with self.lock:
            events = self.exp_parser.parse_frame(lines)
            if not events:
                return
            for event in events:
                self.stats.apply_kill(event.monster, event.exp)
                log.info("Добыча: опыт +%d за %s (%s)", event.exp, event.monster, self.stats.location)
        self._push_stats(())

    def _autosave(self) -> None:
        interval = float(self.settings.get("engine.autosave_seconds", 300))
        if time.monotonic() - self._last_save < interval:
            return
        self._last_save = time.monotonic()
        self._save()

    def _save(self) -> None:
        try:
            with self.lock:
                snapshot = self.stats.snapshot()
                events = list(self.stats.event_log)
            path = self.store.save(snapshot, events)
        except Exception as exc:
            log.warning("Не удалось сохранить сессию: %s", exc)
            return
        log.info("Сессия сохранена: %s", path.name)
        self.outbox.put(SessionSavedMessage(path.name))

    def _final_save(self) -> None:
        self._save()

    def _drain_commands(self) -> None:
        while True:
            try:
                command, args, data, cmd_id = self.commands.get_nowait()
            except queue.Empty:
                return
            self._apply_command(command, args, data, cmd_id)

    def _apply_command(
        self, command: str, args: tuple, data: dict | None, cmd_id: int | None
    ) -> None:
        if data is None:
            data = protocol.legacy_data(command, args)
        if command == "save":
            self._save()
            if cmd_id is not None:
                self.outbox.put(ResultMessage(cmd_id, True, data={"saved": True}))
            return
        if command == "reset":
            # Сброс = сохранить текущую сессию и начать новую, а не потерять её.
            self._save()
            self.store.rotate()
            with self.lock:
                self.stats.reset()
            self._last_save = time.monotonic()
            self._notify("Сессия сохранена, начата новая", "ok")
            self._push_stats(())
            if cmd_id is not None:
                self.outbox.put(
                    ResultMessage(cmd_id, True, data={"saved": True, "reset": True})
                )
            return
        try:
            if command in CommandRouter.MUTATIONS:
                # Мутации трогают статистику: под той же блокировкой, что и насос.
                with self.lock:
                    payload = self.router.apply(command, data)
            else:
                payload = self.router.apply(command, data)
        except CommandError as exc:
            log.warning("Команда %s отклонена: %s", command, exc)
            if cmd_id is not None:
                self.outbox.put(ResultMessage(cmd_id, False, error=str(exc)))
            return
        except Exception:
            log.exception("Ошибка команды %s", command)
            if cmd_id is not None:
                self.outbox.put(ResultMessage(cmd_id, False, error="внутренняя ошибка"))
            return
        if command in CommandRouter.MUTATIONS:
            with self.lock:
                self._push_stats(())
        if cmd_id is not None:
            self.outbox.put(ResultMessage(cmd_id, True, data=payload))

    def _push_stats(self, new_items: tuple) -> None:
        snapshot = self.stats.snapshot()
        self.last_stats = snapshot
        self.outbox.put(StatsMessage(snapshot, new_items, self.stats.last_event))

    def _report_window(self, found: bool) -> None:
        if found == self._window_reported:
            return
        self._window_reported = found
        self.outbox.put(WindowMessage(found, self.window.get_title() if found else ""))

    def _notify(self, text: str, level: str = "info") -> None:
        self.outbox.put(NoticeMessage(text, level))
===== END FILE: loottrack/engine.py =====


===== FILE: loottrack/headless.py (306 lines, 13437 bytes) =====
"""Запуск движка без графического интерфейса.

UI вынесен в отдельный процесс (Rust/Rune). Здесь остаётся только движок:
захват, OCR, разбор и статистика. Наружу — построчный JSON в stdout,
команды — построчным JSON из stdin (см. loottrack/protocol.py).
"""

from __future__ import annotations

import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path

# pygame печатает приветствие в stdout при импорте, а stdout занят протоколом.
os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")

from . import protocol, trace
from .alerts import AlertBook, AudioPlayer
from .capture import CaptureConfig
from .config import Settings
from .data import CardBook, PriceBook, SessionStore, TypeBook, open_database
from .domain import SessionStats
from .engine import Engine
from .log import get_logger, setup_logging
from .messages import (
    DropMessage,
    NoticeMessage,
    ResultMessage,
    SessionSavedMessage,
    StatsMessage,
    WindowMessage,
)
from .paths import (
    ALIASES_FILE,
    APP_DIR,
    DB_FILE,
    DB_MIGRATED_MARKER,
    PRICES_FILE,
    SESSIONS_DIR,
)

log = get_logger("headless")

TICK_SECONDS = 1.0


class HeadlessApp:
    """Движок и две нити: чтение команд из stdin и запись сообщений в stdout."""

    def __init__(self, settings: Settings, capture: CaptureConfig, ocr):
        self.settings = settings
        self.capture = capture
        self.ocr = ocr
        self.db = open_database(
            DB_FILE, PRICES_FILE, ALIASES_FILE, SESSIONS_DIR, DB_MIGRATED_MARKER
        )
        self.book = PriceBook(
            threshold=float(settings.get("engine.fuzzy_threshold", 0.82)),
            db=self.db,
            cards=CardBook(),
            sign_price=int(settings.get("cards.sign_price", 50_000) or 50_000),
        )
        self.stats = SessionStats(TypeBook())
        self.store = SessionStore(db=self.db)
        self.alerts = AlertBook(settings)
        self.audio = AudioPlayer(volume=float(settings.get("alerts.volume", 0.8) or 0.8))
        self.outbox: queue.Queue = queue.Queue()
        self.engine: Engine | None = None
        self._picker: subprocess.Popen | None = None
        self._stopping = threading.Event()
        # Игра может быть не запущена: стартуем как «не найдена», движок пришлёт
        # WindowMessage, когда окно появится.
        self._window_found = False
        self._paused = False
        self._last_emit = 0.0
        self._write_lock = threading.Lock()

    # --- транспорт -----------------------------------------------------
    def emit(self, message: dict) -> None:
        line = protocol.encode(message)
        with self._write_lock:
            try:
                sys.stdout.write(line + "\n")
                sys.stdout.flush()
            except (BrokenPipeError, OSError):
                # UI закрылся — движку больше некому рассказывать.
                self._stopping.set()

    def _emit_stats(self, snapshot=None) -> None:
        # Снимок из сообщения дешевле пересъёмки: движок уже посчитал его под своей
        # блокировкой, а last_event всё равно берём из живого состояния.
        with self.engine.lock:
            if snapshot is None:
                snapshot = self.stats.snapshot()
            last_event = self.stats.last_event
            item_values = self.stats.item_values()
        self._last_emit = time.monotonic()
        paused = self._paused
        if self.engine is not None and getattr(self.engine, "town_paused", False):
            paused = True
        exp_enabled = bool(self.settings.get("engine.exp_enabled", True))
        exp_hud = exp_enabled and bool(self.settings.get("engine.exp_hud", True))
        self.emit(
            protocol.stats_message(
                snapshot,
                window_found=self._window_found,
                paused=paused,
                last_event=last_event,
                ocr=protocol.ocr_metrics(self.ocr),
                item_values=item_values,
                exp_enabled=exp_enabled,
                exp_hud=exp_hud,
            )
        )

    def _handle_message(self, message) -> None:
        if isinstance(message, StatsMessage):
            self._emit_stats(snapshot=message.stats)
        elif isinstance(message, DropMessage):
            self.emit(
                protocol.drop_message(
                    message.name,
                    message.total,
                    message.tier.threshold,
                    getattr(message.tier, "animation", ""),
                )
            )
        elif isinstance(message, NoticeMessage):
            self.emit(protocol.notice_message(message.text, message.level))
        elif isinstance(message, SessionSavedMessage):
            self.emit(protocol.session_saved_message(message.path))
        elif isinstance(message, WindowMessage):
            self._window_found = message.found
            self.emit(protocol.window_message(message.found, message.title))
        elif isinstance(message, ResultMessage):
            self.emit(
                protocol.result_message(
                    message.id, message.ok, data=message.data, error=message.error
                )
            )
        else:
            log.warning("Неизвестный тип сообщения движка: %s", type(message).__name__)

    def _pump(self) -> None:
        """Переносит сообщения движка в stdout и раз в секунду шлёт снимок."""
        while not self._stopping.is_set():
            try:
                message = self.outbox.get(timeout=0.2)
            except queue.Empty:
                if time.monotonic() - self._last_emit >= TICK_SECONDS:
                    try:
                        self._emit_stats()
                    except Exception:
                        log.exception("Не удалось отправить статистику")
                continue
            try:
                self._handle_message(message)
            except Exception:
                log.exception("Ошибка обработки сообщения %s", type(message).__name__)

    def _read_commands(self) -> None:
        for line in sys.stdin:
            if self._stopping.is_set():
                return
            cmd = protocol.parse_command(line)
            if cmd is None:
                # Битая команда не должна молча исчезать: если id есть, отвечаем ошибкой.
                raw = protocol.decode(line)
                if raw and raw.get("t") == protocol.T_CMD and isinstance(raw.get("id"), int):
                    self._answer(raw["id"], False, error=f"неверная команда: {raw.get('name')}")
                continue
            if cmd.name == "pause":
                self._paused = True
                self.engine.pause()
                self._answer(cmd.id, True)
            elif cmd.name == "resume":
                self._paused = False
                self.engine.resume()
                self._answer(cmd.id, True)
            elif cmd.name == "pick_regions":
                self._pick_regions(cmd)
            else:
                self.engine.post(cmd.name, data=cmd.data, id=cmd.id)
        log.info("stdin закрыт, завершаю работу")

    def _answer(self, cmd_id: int | None, ok: bool, data: dict | None = None, error: str = "") -> None:
        if cmd_id is None:
            return
        self.emit(protocol.result_message(cmd_id, ok, data=data, error=error))

    def _pick_regions(self, cmd) -> None:
        """Окно выбора областей — отдельный subprocess; ждём в своём потоке."""
        if self._picker is not None and self._picker.poll() is None:
            self._answer(cmd.id, False, error="окно выбора областей уже открыто")
            return
        project = Path(__file__).resolve().parents[1]
        if getattr(sys, "frozen", False):
            # Portable: тот же exe с отдельным режимом выбора областей.
            command = [sys.executable, "--select-region"]
            cwd = Path(sys.executable).resolve().parent
        else:
            command = [sys.executable, "-m", "loottrack.tools.select_region"]
            cwd = project
        try:
            flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
            env = dict(os.environ)
            env["LOOTTRACK_DATA_DIR"] = str(APP_DIR)
            self._picker = subprocess.Popen(
                command,
                cwd=str(cwd),
                creationflags=flags,
                env=env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        except OSError as exc:
            self._answer(cmd.id, False, error=f"не удалось запустить выбор областей: {exc}")
            return
        threading.Thread(target=self._wait_picker, args=(cmd.id,), daemon=True).start()

    def _wait_picker(self, cmd_id: int | None) -> None:
        picker = self._picker
        code = picker.wait() if picker is not None else 1
        self._picker = None
        if self._stopping.is_set():
            return
        if code == 0:
            self.capture.reload()
            if self.engine is not None:
                self.engine.reload_capture()
            self._answer(cmd_id, True, data={"reloaded": True})
        else:
            self._answer(cmd_id, False, error="выбор областей отменён")

    # --- запуск --------------------------------------------------------
    def run(self) -> int:
        self.engine = Engine(
            settings=self.settings,
            capture=self.capture,
            book=self.book,
            stats=self.stats,
            store=self.store,
            alerts=self.alerts,
            audio=self.audio,
            ocr=self.ocr,
            outbox=self.outbox,
        )
        self.engine.start()
        pump = threading.Thread(target=self._pump, name="headless-pump", daemon=True)
        pump.start()
        reader = threading.Thread(target=self._read_commands, name="headless-stdin", daemon=True)
        reader.start()
        log.info("Headless-движок запущен, протокол v%d", protocol.PROTOCOL_VERSION)

        try:
            while not self._stopping.is_set():
                if not reader.is_alive():
                    # stdin закрыт — это штатный способ попросить выход.
                    self._stopping.set()
                time.sleep(0.2)
        except KeyboardInterrupt:
            log.info("Прервано пользователем")
        finally:
            self.engine.stop()
            self.engine.join(timeout=10)
            if self.engine.is_alive():
                # Движок не успел досохраниться: хвост сообщений может
                # потеряться, но об этом хотя бы известно.
                log.warning("Движок не остановлен за 10с; финальное сохранение могло потеряться")
            if self.db is not None and not self.engine.is_alive():
                self.db.close()
            self.audio.stop()
            self._flush_outbox()
            self.emit(protocol.notice_message("Движок остановлен", "info"))
        return 0

    def _flush_outbox(self) -> None:
        """Докручивает хвост сообщений: последние ответы должны дойти до stdout."""
        while True:
            try:
                message = self.outbox.get_nowait()
            except queue.Empty:
                return
            try:
                self._handle_message(message)
            except Exception:
                log.exception("Ошибка обработки сообщения %s", type(message).__name__)


def run(settings: Settings, capture: CaptureConfig, ocr) -> int:
    setup_logging(verbose=False)
    # Протокол — UTF-8 независимо от локали Windows (иначе кириллица
    # превращается в cp1251 и внешний UI не может разобрать строку).
    for stream in (sys.stdout, sys.stdin):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError):
            pass
    if settings.get("trace.ocr", True):
        trace.setup(True)
    app = HeadlessApp(settings, capture, ocr)
    return app.run()
===== END FILE: loottrack/headless.py =====


===== FILE: loottrack/jsonio.py (47 lines, 1612 bytes) =====
"""Чтение и атомарная запись JSON."""

from __future__ import annotations

import json
import logging
import os
import tempfile
from pathlib import Path
from typing import Any

log = logging.getLogger(__name__)


def read_json(path: Path, default: Any = None) -> Any:
    try:
        # utf-8-sig: файл мог быть сохранён Блокнотом/PowerShell с BOM.
        with open(path, "r", encoding="utf-8-sig") as fh:
            return json.load(fh)
    except FileNotFoundError:
        return default
    except (json.JSONDecodeError, OSError) as exc:
        log.warning("Не удалось прочитать %s: %s", path.name, exc)
        broken = path.with_suffix(path.suffix + ".broken")
        try:
            os.replace(path, broken)
            log.warning("Повреждённый файл сохранён как %s", broken.name)
        except OSError:
            pass
        return default


def write_json(path: Path, data: Any, indent: int = 2) -> bool:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=str(path.parent), prefix=path.name, suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(data, fh, ensure_ascii=False, indent=indent)
        os.replace(tmp_name, path)
        return True
    except OSError as exc:
        log.error("Не удалось записать %s: %s", path.name, exc)
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        return False
===== END FILE: loottrack/jsonio.py =====


===== FILE: loottrack/log.py (40 lines, 1202 bytes) =====
"""Логирование в консоль и в раскручивающийся файл."""

from __future__ import annotations

import logging
import logging.handlers

from .paths import LOG_FILE

_CONFIGURED = False


def setup_logging(verbose: bool = True) -> None:
    global _CONFIGURED
    if _CONFIGURED:
        return
    _CONFIGURED = True

    root = logging.getLogger()
    root.setLevel(logging.DEBUG if verbose else logging.INFO)
    fmt = logging.Formatter("%(asctime)s %(levelname)-7s %(name)-14s %(message)s", "%H:%M:%S")

    console = logging.StreamHandler()
    console.setLevel(logging.DEBUG if verbose else logging.INFO)
    console.setFormatter(fmt)
    root.addHandler(console)

    try:
        file_handler = logging.handlers.RotatingFileHandler(
            LOG_FILE, maxBytes=2_000_000, backupCount=3, encoding="utf-8"
        )
        file_handler.setLevel(logging.DEBUG)
        file_handler.setFormatter(fmt)
        root.addHandler(file_handler)
    except OSError:
        root.warning("Не удалось открыть файл лога")


def get_logger(name: str) -> logging.Logger:
    return logging.getLogger(name)
===== END FILE: loottrack/log.py =====


===== FILE: loottrack/messages.py (73 lines, 1478 bytes) =====
"""Сообщения от рабочего потока к потоку интерфейса."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Union

from .models import AlertTier, ItemEvent, StatsSnapshot


@dataclass(frozen=True)
class StatsMessage:
    stats: StatsSnapshot
    new_items: tuple[ItemEvent, ...] = ()
    last_event: str = ""


@dataclass(frozen=True)
class DropMessage:
    name: str
    total: int
    tier: AlertTier


@dataclass(frozen=True)
class WindowMessage:
    found: bool
    title: str = ""


@dataclass(frozen=True)
class NoticeMessage:
    text: str
    level: str = "info"


@dataclass(frozen=True)
class SessionSavedMessage:
    path: str


@dataclass(frozen=True)
class RegionsMessage:
    """Области захвата изменились, перезагрузить конфиг."""

    origin: str = "engine"


@dataclass(frozen=True)
class ResultMessage:
    """Ответ на команду v2: идентификатор, успех и данные или текст ошибки."""

    id: int | None
    ok: bool
    data: dict | None = None
    error: str = ""


@dataclass(frozen=True)
class QuitMessage:
    reason: str = "engine"


Message = Union[
    StatsMessage,
    DropMessage,
    WindowMessage,
    NoticeMessage,
    SessionSavedMessage,
    RegionsMessage,
    ResultMessage,
    QuitMessage,
]
===== END FILE: loottrack/messages.py =====


===== FILE: loottrack/models.py (180 lines, 4986 bytes) =====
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
===== END FILE: loottrack/models.py =====


===== FILE: loottrack/ocr/__init__.py (3 lines, 98 bytes) =====
from .engine import OCREngine, TesseractNotFound

__all__ = ["OCREngine", "TesseractNotFound"]
===== END FILE: loottrack/ocr/__init__.py =====


===== FILE: loottrack/ocr/engine.py (565 lines, 24384 bytes) =====
"""Обёртка над Tesseract с учётом порогов и метрик.

Основной путь — персистентный `libtesseract-5.dll` через ctypes: процесс
`tesseract.exe` на каждый вызов не запускается, модель `rus+eng` грузится один
раз, а длинный чат распознаётся параллельно по горизонтальным полосам (у
каждого потока свой `TessBaseAPI`). Число экземпляров задаётся настройкой
`engine.ocr_workers`: `"auto"` (старт с 1, рост до 5 при нагрузке) или
фиксированное `1..5`. При ошибке загрузки/инициализации FFI или распознавания
используется прежний fallback через `pytesseract`.
"""

from __future__ import annotations

import atexit
import ctypes
import os
import re
import threading
import time
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import local as _thread_local

from PIL import Image
import pytesseract

from ..log import get_logger
from ..paths import TESSERACT_DIR, find_tesseract
from .. import trace
from . import preprocess

log = get_logger("ocr")

CHAT_CONFIG = "--psm 6 --oem 3"
LINE_CONFIG = "--psm 7 --oem 3"
CHAT_PSM = 6
LINE_PSM = 7
# Больше полос — меньше времени на кадр, но больше одновременных ядер.
MAX_OCR_WORKERS = 5
# Политика auto: повышаем работников при медленном кадре или частых дропах;
# после 60 с без OCR-активности возвращаемся к одному экземпляру.
AUTO_SLOW_MS = 100
AUTO_DROP_WINDOW_S = 5.0
AUTO_DROP_THRESHOLD = 3
AUTO_COOLDOWN_S = 60.0
_CLEAN_RE = re.compile(r"[^\w\s\-]", re.UNICODE)
_SPACES_RE = re.compile(r"\s+")


class TesseractNotFound(RuntimeError):
    pass


def normalize_workers(value) -> int | str:
    """Приводит `engine.ocr_workers` к `'auto'` или целому 1..5.

    Некорректное значение заменяется на `'auto'` с предупреждением.
    """
    original = value
    if isinstance(value, str):
        text = value.strip().lower()
        if text == "auto":
            return "auto"
        if text.isdigit():
            value = int(text)
        else:
            value = None
    elif isinstance(value, bool):
        value = None
    elif isinstance(value, float):
        value = int(value) if value.is_integer() else None
    if isinstance(value, int) and 1 <= value <= MAX_OCR_WORKERS:
        return value
    log.warning(
        "engine.ocr_workers=%r: ожидается 'auto' или 1..%d; использую 'auto'",
        original,
        MAX_OCR_WORKERS,
    )
    return "auto"


def select_workers(
    setting: int | str,
    current: int,
    bands: int,
    last_chat_ms: int,
    drops_in_window: int,
) -> tuple[int, str]:
    """Решает, нужно ли в режиме `auto` поднять число работников.

    Возвращает `(target, reason)`; `reason` пустой, если менять нечего.
    Для фиксированного режима всегда возвращает заданное число.
    """
    if setting != "auto":
        return int(setting), ""
    desired = max(1, min(MAX_OCR_WORKERS, int(bands)))
    if desired > 1 and last_chat_ms > AUTO_SLOW_MS:
        return desired, f"медленно {int(last_chat_ms)} мс"
    if desired > 1 and drops_in_window >= AUTO_DROP_THRESHOLD:
        return desired, f"дропы {drops_in_window}/{AUTO_DROP_WINDOW_S:g} с"
    return current, ""


def _short_path(path) -> str:
    """Короткий 8.3-путь Windows: Tesseract плохо читает кириллицу в env."""
    if os.name != "nt":
        return str(path)
    try:
        buffer = ctypes.create_unicode_buffer(1024)
        if ctypes.windll.kernel32.GetShortPathNameW(str(path), buffer, 1024):
            return buffer.value
    except Exception:  # noqa: BLE001 — путь остаётся длинным
        pass
    return str(path)


def _encode_path(path: Path) -> bytes:
    text = _short_path(path)
    try:
        return text.encode("ascii")
    except UnicodeEncodeError:
        return text.encode("utf-8")


def split_bands(image: Image.Image, parts: int) -> list[tuple[int, int]]:
    """Делит изображение на горизонтальные полосы по промежуткам между строками.

    Возвращает `[(y0, y1), ...]`. Если надёжных промежутков не нашлось,
    возвращает одну полосу `(0, height)` — тогда точность гарантированно не
    пострадает от разрезания строки.
    """
    gray = image if image.mode == "L" else image.convert("L")
    w, h = gray.size
    parts = min(max(1, parts), max(1, h // 60))
    if parts <= 1:
        return [(0, h)]
    mask = gray.point(lambda v: 255 if v < 128 else 0)
    try:
        resample = Image.Resampling.BOX
    except AttributeError:  # Pillow < 9.1
        resample = Image.BOX
    prof = mask.resize((1, h), resample).tobytes()
    runs: list[tuple[int, int]] = []
    start: int | None = None
    for y, value in enumerate(prof):
        low = value <= 12
        if low and start is None:
            start = y
        elif not low and start is not None:
            # Короткие «низкие» полосы — это края глифов, а не промежутки
            # между строками; резать по ним нельзя (иначе строка попадёт
            # на границу полосы и распознается хуже).
            if y - start >= 6:
                runs.append((start, y - 1))
            start = None
    if start is not None and h - start >= 6:
        runs.append((start, h - 1))
    cuts = [0]
    for i in range(1, parts):
        target = h * i / parts
        near = [
            (abs((a + b) / 2 - target), (a + b) // 2)
            for a, b in runs
            if a > cuts[-1] + 4 and abs((a + b) / 2 - target) <= h / (parts * 2)
        ]
        if near:
            cuts.append(min(near)[1])
    cuts.append(h)
    if len(cuts) <= 2:
        return [(0, h)]
    return [(cuts[i], cuts[i + 1]) for i in range(len(cuts) - 1)]


class _TessFFI:
    """ctypes-обёртка над libtesseract с отдельным TessBaseAPI на поток."""

    def __init__(self, tess_dir: Path, tessdata: Path, lang: str, workers: int):
        self._tess_dir = tess_dir
        self._tessdata = _encode_path(tessdata)
        self._lang = lang.encode("ascii", errors="replace")
        self._workers = max(1, min(MAX_OCR_WORKERS, int(workers)))
        self._tls = _thread_local()
        self._apis: list[int] = []
        self._apis_lock = threading.Lock()
        self._closed = False
        self._dll_dir = None
        dll_path = tess_dir / "libtesseract-5.dll"
        if not dll_path.is_file():
            raise OSError(f"нет {dll_path}")
        if os.name == "nt" and hasattr(os, "add_dll_directory"):
            self._dll_dir = os.add_dll_directory(str(tess_dir))
        self._lib = ctypes.CDLL(str(dll_path))
        lib = self._lib
        lib.TessBaseAPICreate.restype = ctypes.c_void_p
        lib.TessBaseAPIInit3.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.TessBaseAPIInit3.restype = ctypes.c_int
        lib.TessBaseAPISetPageSegMode.argtypes = [ctypes.c_void_p, ctypes.c_int]
        lib.TessBaseAPISetPageSegMode.restype = None
        lib.TessBaseAPISetImage.argtypes = [
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
        ]
        lib.TessBaseAPISetImage.restype = None
        lib.TessBaseAPIGetUTF8Text.argtypes = [ctypes.c_void_p]
        lib.TessBaseAPIGetUTF8Text.restype = ctypes.c_void_p
        lib.TessDeleteText.argtypes = [ctypes.c_void_p]
        lib.TessDeleteText.restype = None
        lib.TessBaseAPIEnd.argtypes = [ctypes.c_void_p]
        lib.TessBaseAPIEnd.restype = None
        lib.TessBaseAPIDelete.argtypes = [ctypes.c_void_p]
        lib.TessBaseAPIDelete.restype = None
        self._executor: ThreadPoolExecutor | None = None

    @property
    def workers(self) -> int:
        return self._workers

    def start(self) -> None:
        self._apply_pool(self._workers)

    def resize(self, workers: int) -> None:
        """Меняет число потоков/экземпляров API.

        Рост не пересоздаёт пул: `ThreadPoolExecutor` создаётся сразу с запасом
        `MAX_OCR_WORKERS`, а новые потоки/API поднимаются лениво при следующем
        распознавании (их инициализация идёт параллельно с работой старых).
        Снижение пересоздаёт пул и освобождает лишние `TessBaseAPI`.
        """
        workers = max(1, min(MAX_OCR_WORKERS, int(workers)))
        if workers == self._workers and self._executor is not None:
            return
        if workers > self._workers and self._executor is not None and not self._closed:
            self._workers = workers
            return
        self._apply_pool(workers)

    def _stop_pool(self) -> None:
        executor, self._executor = self._executor, None
        if executor is not None:
            executor.shutdown(wait=True)
        with self._apis_lock:
            apis, self._apis = self._apis, []
        for api in apis:
            try:
                self._lib.TessBaseAPIEnd(api)
                self._lib.TessBaseAPIDelete(api)
            except Exception:  # noqa: BLE001 — при выходе важнее не упасть
                pass

    def _apply_pool(self, workers: int) -> None:
        if self._closed:
            return
        self._stop_pool()
        self._workers = workers
        self._executor = ThreadPoolExecutor(
            max_workers=MAX_OCR_WORKERS,
            thread_name_prefix="ocr",
            initializer=self._init_worker,
        )
        # Прогрев: поднимаем только текущие workers потоков/API; остальные
        # потоки появятся лениво при росте, не занимая память заранее.
        blank = Image.new("L", (8, 8), 255)
        list(self._executor.map(lambda _: self._recognize_gray(blank, CHAT_PSM), range(workers)))

    def _init_worker(self) -> None:
        self._api()

    def _api(self):
        api = getattr(self._tls, "api", None)
        if api is not None:
            return api
        lib = self._lib
        api = lib.TessBaseAPICreate()
        if not api:
            raise RuntimeError("TessBaseAPICreate вернул NULL")
        rc = lib.TessBaseAPIInit3(api, self._tessdata, self._lang)
        if rc != 0:
            lib.TessBaseAPIDelete(api)
            raise RuntimeError(f"TessBaseAPIInit3 вернул {rc}")
        self._tls.api = api
        with self._apis_lock:
            self._apis.append(api)
        return api

    def _recognize_gray(self, image: Image.Image, psm: int) -> str:
        gray = image if image.mode == "L" else image.convert("L")
        raw = gray.tobytes()
        buf = ctypes.create_string_buffer(raw, len(raw))
        w, h = gray.size
        api = self._api()
        lib = self._lib
        lib.TessBaseAPISetPageSegMode(api, psm)
        lib.TessBaseAPISetImage(api, ctypes.cast(buf, ctypes.c_void_p), w, h, 1, w)
        pointer = lib.TessBaseAPIGetUTF8Text(api)
        if not pointer:
            return ""
        try:
            return ctypes.string_at(pointer).decode("utf-8", errors="replace")
        finally:
            lib.TessDeleteText(pointer)

    def recognize_chat(self, image: Image.Image) -> str:
        assert self._executor is not None
        bands = split_bands(image, self._workers)
        if len(bands) <= 1:
            future = self._executor.submit(self._recognize_gray, image, CHAT_PSM)
            return future.result()
        futures = [
            self._executor.submit(self._recognize_gray, image.crop((0, y0, image.width, y1)), CHAT_PSM)
            for y0, y1 in bands
        ]
        chunks = []
        for future in futures:
            text = future.result().strip("\f\r\n ")
            if text:
                chunks.append(text)
        return "\n".join(chunks)

    def recognize_line(self, image: Image.Image) -> str:
        assert self._executor is not None
        future = self._executor.submit(self._recognize_gray, image, LINE_PSM)
        return future.result()

    def close(self) -> None:
        """Останавливает пул и освобождает API/DLL-каталог.

        API создавались в потоках пула, но Tesseract не привязан к потоку
        жёстко: `shutdown(wait=True)` гарантирует, что вызовов распознавания
        в полёте уже нет, а `OCREngine` используется из одного потока движка,
        поэтому освобождать API здесь безопасно.
        """
        if self._closed:
            return
        self._closed = True
        self._stop_pool()
        dll_dir, self._dll_dir = self._dll_dir, None
        if dll_dir is not None:
            try:
                dll_dir.close()
            except Exception:  # noqa: BLE001
                pass


class OCREngine:
    def __init__(self, lang: str = "rus+eng", scale: int = 2, workers="auto"):
        cmd = find_tesseract()
        if not cmd:
            raise TesseractNotFound(
                "Tesseract не найден. Положите папку Tesseract-OCR рядом с программой "
                "или установите Tesseract и добавьте его в PATH."
            )
        pytesseract.pytesseract.tesseract_cmd = cmd
        self.lang = lang
        self.scale = scale
        self.workers_setting = normalize_workers(workers)
        self._auto = self.workers_setting == "auto"
        initial_workers = 1 if self._auto else int(self.workers_setting)
        self._last_chat_ms = 0
        self._last_boost = 0.0
        self._drop_times: deque[float] = deque(maxlen=256)
        self._drops_lock = threading.Lock()
        # Tesseract ищет tessdata относительно cwd, а не exe. Указываем
        # каталог явно: иначе portable-запуск из другой папки не видит языки.
        # Кириллица/пробелы в пути ломают Tesseract, поэтому на Windows
        # берём короткий 8.3-путь.
        tessdata = TESSERACT_DIR / "tessdata"
        self.tessdata_arg = ""
        if tessdata.is_dir():
            path = _short_path(tessdata)
            os.environ["TESSDATA_PREFIX"] = path
            if " " not in path:
                self.tessdata_arg = f"--tessdata-dir {path}"
        self.runs = 0
        self.failures = 0
        self.last_ms = 0
        self.last_success = 0.0
        self._backend: _TessFFI | None = None
        self._backend_error = ""
        tess_dir = Path(cmd).resolve().parent
        if not (tess_dir / "libtesseract-5.dll").is_file():
            tess_dir = TESSERACT_DIR
        if (tess_dir / "libtesseract-5.dll").is_file() and (tess_dir / "tessdata").is_dir():
            started = time.perf_counter()
            backend = None
            try:
                backend = _TessFFI(tess_dir, tess_dir / "tessdata", lang, initial_workers)
                backend.start()
                self._backend = backend
                atexit.register(self.close)
                mode = "auto" if self._auto else f"fixed {initial_workers}"
                log.info(
                    "OCR: libtesseract (%s), язык %s, масштаб %dx, работников %d (%s), запуск %d мс",
                    tess_dir,
                    lang,
                    scale,
                    initial_workers,
                    mode,
                    int((time.perf_counter() - started) * 1000),
                )
            except Exception as exc:  # noqa: BLE001 — остаётся fallback
                if backend is not None:
                    try:
                        backend.close()
                    except Exception:  # noqa: BLE001
                        pass
                self._backend_error = str(exc)
                log.warning("Постоянный OCR недоступен (%s), fallback на tesseract.exe", exc)
        else:
            log.info("OCR: fallback tesseract.exe (%s), язык %s, масштаб %dx", cmd, lang, scale)

    @property
    def current_workers(self) -> int:
        backend = self._backend
        if backend is not None:
            return backend.workers
        return 1 if self._auto else int(self.workers_setting)

    def close(self) -> None:
        backend, self._backend = self._backend, None
        if backend is not None:
            backend.close()

    def note_drops(self, count: int) -> None:
        """Сигнал от движка: в кадре распознано `count` новых событий дропа."""
        if not self._auto or count <= 0:
            return
        now = time.monotonic()
        with self._drops_lock:
            for _ in range(min(int(count), 64)):
                self._drop_times.append(now)
            cutoff = now - AUTO_DROP_WINDOW_S
            while self._drop_times and self._drop_times[0] < cutoff:
                self._drop_times.popleft()

    def _recent_drops(self, now: float) -> int:
        with self._drops_lock:
            cutoff = now - AUTO_DROP_WINDOW_S
            while self._drop_times and self._drop_times[0] < cutoff:
                self._drop_times.popleft()
            return len(self._drop_times)

    def _apply_auto_workers(self, bands: int, now: float) -> None:
        backend = self._backend
        if not self._auto or backend is None:
            return
        current = backend.workers
        target, reason = select_workers(
            self.workers_setting,
            current,
            bands,
            self._last_chat_ms,
            self._recent_drops(now),
        )
        if not reason:
            return
        if target != current:
            log.info("OCR: работников %d -> %d (%s)", current, target, reason)
            backend.resize(target)
        self._last_boost = now

    def maintain(self, now: float | None = None) -> None:
        """Вызывается движком в цикле: освобождает лишние API после простоя.

        Cooldown считается только от последнего повышающего сигнала
        (`_last_boost`: медленный кадр или частые дропы). Обычные быстрые
        OCR-вызовы его не сбрасывают, поэтому после 60 с без повышающих
        сигналов (в т.ч. при активном быстром чате) число экземпляров
        возвращается к одному.
        """
        backend = self._backend
        if not self._auto or backend is None or backend.workers <= 1:
            return
        now = time.monotonic() if now is None else now
        if self._last_boost and now - self._last_boost >= AUTO_COOLDOWN_S:
            log.info(
                "OCR: работников %d -> 1 (без повышающих сигналов %d с)",
                backend.workers,
                int(now - self._last_boost),
            )
            backend.resize(1)

    def _fallback(self, image: Image.Image, psm: int) -> str:
        config = CHAT_CONFIG if psm == CHAT_PSM else LINE_CONFIG
        if self.tessdata_arg:
            config = f"{config} {self.tessdata_arg}"
        return pytesseract.image_to_string(image, lang=self.lang, config=config)

    def _recognize_prepared(self, image: Image.Image, psm: int, chat: bool) -> str:
        backend = self._backend
        if backend is not None:
            try:
                if chat:
                    return backend.recognize_chat(image)
                return backend.recognize_line(image)
            except Exception as exc:  # noqa: BLE001 — переключаемся на fallback
                self._backend_error = str(exc)
                log.warning("Ошибка libtesseract (%s), fallback на tesseract.exe", exc)
                self.close()
        return self._fallback(image, psm)

    def read_chat_lines(self, image) -> list[str]:
        started = time.perf_counter()
        now = time.monotonic()
        try:
            prep = preprocess.for_chat(image, self.scale)
            if self._auto and self._backend is not None:
                bands = len(split_bands(prep, MAX_OCR_WORKERS))
                self._apply_auto_workers(bands, now)
            text = self._recognize_prepared(prep, CHAT_PSM, chat=True)
            self.runs += 1
            self.last_success = time.monotonic()
        except Exception as exc:  # noqa: BLE001 — как и раньше, не роняем движок
            self.failures += 1
            log.warning("Ошибка OCR: %s", exc)
            text = ""
        finally:
            self.last_ms = int((time.perf_counter() - started) * 1000)
            self._last_chat_ms = self.last_ms
        raw_lines = text.split("\n")
        index = trace.next_frame()
        if trace.enabled():
            non_empty = sum(1 for raw in raw_lines if raw.strip())
            trace.write("OCR#%d мс=%d сырых строк=%d" % (index, self.last_ms, non_empty))
        lines = []
        for raw in raw_lines:
            line = raw.strip()
            if not line:
                continue
            if len(line) > 5:
                lines.append(line)
                if trace.enabled():
                    trace.write('  + "%s"' % line)
            elif trace.enabled():
                trace.write('  ! отброшено (<6 символов): "%s"' % line)
        if trace.enabled():
            trace.write("  итого строк для парсера: %d" % len(lines))
        return lines

    def read_line(self, image) -> str | None:
        started = time.perf_counter()
        try:
            prep = preprocess.for_location(image, 3)
            text = self._recognize_prepared(prep, LINE_PSM, chat=False)
            self.runs += 1
            self.last_success = time.monotonic()
        except Exception as exc:  # noqa: BLE001
            self.failures += 1
            log.warning("Ошибка OCR: %s", exc)
            text = ""
        finally:
            self.last_ms = int((time.perf_counter() - started) * 1000)
        text = _CLEAN_RE.sub("", text)
        text = _SPACES_RE.sub(" ", text).strip()
        return text or None

    def lag_seconds(self) -> int:
        """Сколько секунд прошло с последнего успешного чтения (0 — не было)."""
        if self.last_success <= 0:
            return 0
        return max(0, int(time.monotonic() - self.last_success))
===== END FILE: loottrack/ocr/engine.py =====


===== FILE: loottrack/ocr/preprocess.py (44 lines, 1552 bytes) =====
"""Предобработка кадра перед OCR. Только C-реализации PIL, без попиксельных циклов."""

from __future__ import annotations

from PIL import Image, ImageEnhance, ImageOps, ImageStat

try:
    RESAMPLE = Image.Resampling.LANCZOS
except AttributeError:  # Pillow < 9.1
    RESAMPLE = Image.LANCZOS


def mean_luma(gray: Image.Image) -> float:
    return ImageStat.Stat(gray).mean[0]


def _binarize(gray: Image.Image, mean: float) -> Image.Image:
    threshold = 118 if mean < 100 else 128
    return gray.point(lambda v: 255 if v > threshold else 0, mode="1").convert("L")


def for_chat(image: Image.Image, scale: int = 2) -> Image.Image:
    if scale != 1:
        image = image.resize(
            (image.width * scale, image.height * scale), RESAMPLE
        )
    gray = image.convert("L")
    mean = mean_luma(gray)
    inverted = ImageOps.invert(gray)
    inverted = ImageEnhance.Contrast(inverted).enhance(3.0 if mean < 100 else 2.0)
    inverted = ImageEnhance.Sharpness(inverted).enhance(2.0)
    return _binarize(inverted, mean)


def for_location(image: Image.Image, scale: int = 3) -> Image.Image:
    if scale != 1:
        image = image.resize(
            (image.width * scale, image.height * scale), RESAMPLE
        )
    gray = image.convert("L")
    mean = mean_luma(gray)
    inverted = ImageOps.invert(gray)
    inverted = ImageEnhance.Contrast(inverted).enhance(3.5 if mean < 100 else 2.5)
    return _binarize(inverted, mean)
===== END FILE: loottrack/ocr/preprocess.py =====


===== FILE: loottrack/paths.py (88 lines, 3300 bytes) =====
"""Пути приложения. Не зависят от текущей директории и работают в .exe."""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path


def _app_dir() -> Path:
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return Path(__file__).resolve().parent.parent


def _data_dir() -> Path | None:
    """Каталог данных для dev-режима: LOOTTRACK_DATA_DIR переопределяет APP_DIR.

    Нужен, чтобы тестовые прогоны и эксперименты не писали в боевые
    settings.json/prices.json/sessions. Ресурсы (Tesseract, звуки) при этом
    остаются рядом с приложением.
    """
    value = os.environ.get("LOOTTRACK_DATA_DIR", "").strip()
    return Path(value) if value else None


APP_DIR = _app_dir()
_DATA_DIR = _data_dir()
if _DATA_DIR is not None:
    APP_DIR = _DATA_DIR

# PyInstaller 6 кладёт файлы данных в _internal рядом с exe.
BUNDLE_DIR = Path(getattr(sys, "_MEIPASS", APP_DIR)) if getattr(sys, "frozen", False) else APP_DIR

CONFIG_FILE = APP_DIR / "config.json"
SETTINGS_FILE = APP_DIR / "settings.json"
PRICES_FILE = APP_DIR / "prices.json"
ALIASES_FILE = APP_DIR / "aliases.json"
SESSIONS_DIR = APP_DIR / "sessions"
DB_FILE = APP_DIR / "loottrack.db"
DB_MIGRATED_MARKER = APP_DIR / "loottrack.db.migrated"
CARDS_DB = APP_DIR / "cards.db"
MONSTERS_DB = APP_DIR / "monsters.db"
LOG_FILE = APP_DIR / "loottrack.log"
TRACE_FILE = APP_DIR / "trace.log"


def _first_existing(candidates: tuple[Path, ...]) -> Path:
    for candidate in candidates:
        if candidate.is_dir():
            return candidate
    return candidates[0]


# Порядок поиска ресурсов (B-26), первый существующий каталог побеждает:
#   1. APP_DIR   — каталог данных (с учётом LOOTTRACK_DATA_DIR / --data-dir);
#   2. рядом с exe —Portable-развёртывание и смена каталога данных;
#   3. BUNDLE_DIR — PyInstaller 6 (onedir кладёт данные в _internal).
# Tesseract дополнительно ищется в системной установке и PATH
# (см. find_tesseract).
SOUNDS_DIR = _first_existing(
    (APP_DIR / "sounds", _app_dir() / "sounds", BUNDLE_DIR / "sounds")
)

TESSERACT_DIR = _first_existing(
    (APP_DIR / "Tesseract-OCR", _app_dir() / "Tesseract-OCR", BUNDLE_DIR / "Tesseract-OCR")
)

TESSERACT_EXE = TESSERACT_DIR / "tesseract.exe"

_TESSERACT_FALLBACKS = (
    Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Tesseract-OCR" / "tesseract.exe",
    Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)")) / "Tesseract-OCR" / "tesseract.exe",
)


def ensure_dirs() -> None:
    SESSIONS_DIR.mkdir(parents=True, exist_ok=True)


def find_tesseract() -> str | None:
    if TESSERACT_EXE.exists():
        return str(TESSERACT_EXE)
    for candidate in _TESSERACT_FALLBACKS:
        if candidate.exists():
            return str(candidate)
    return shutil.which("tesseract")
===== END FILE: loottrack/paths.py =====


===== FILE: loottrack/protocol.py (269 lines, 9736 bytes) =====
"""JSON-протокол между движком LootTrack и внешним UI.

Транспорт — построчный JSON UTF-8: одна строка, один объект. Движок печатает
исходящие сообщения, внешний интерфейс печатает команды. Протокол не знает
про Tkinter и про Rune, поэтому его можно тестировать отдельно.
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from typing import Any

PROTOCOL_VERSION = 2

T_STATS = "stats"
T_DROP = "drop"
T_NOTICE = "notice"
T_SESSION_SAVED = "session_saved"
T_WINDOW = "window"
T_CMD = "cmd"
T_RESULT = "result"

# Команды v1 с позиционными аргументами — сохранены для совместимости
# (старый Tkinter-UI и тесты). Число — количество аргументов.
COMMANDS = {
    "reset": 0,
    "save": 0,
    "pause": 0,
    "resume": 0,
    "clear_unknown": 0,
    "remove_unknown": 1,
    "bind_price": 3,
}

# Имена аргументов для v1-формы: парсер превращает список в словарь,
# чтобы движок работал с одним контрактом.
LEGACY_ARG_NAMES = {
    "remove_unknown": ("name",),
    "bind_price": ("raw", "canonical", "price"),
}

# Команды v2: данные — словарь, проверяется роутером (loottrack/commands.py).
DATA_COMMANDS = frozenset(
    {
        "reset",
        "save",
        "set_settings",
        "reset_settings",
        "get_settings",
        "get_prices",
        "set_price",
        "delete_price",
        "get_aliases",
        "clear_aliases",
        "set_alias",
        "bind_price",
        "remove_unknown",
        "clear_unknown",
        "get_sessions",
        "get_session",
        "delete_session",
        "clear_history",
        "export_backup",
        "export_session",
        "get_analytics",
        "get_regions",
        "reload_regions",
        "check_regions",
        "preview_sound",
        "pick_regions",
        # headless перехватывает их напрямую (пауза движка), роутер их не знает.
        "pause",
        "resume",
    }
)


@dataclass(frozen=True)
class Command:
    """Разобранная команда: имя, данные и идентификатор для ответа."""

    name: str
    data: dict = field(default_factory=dict)
    id: int | None = None


def ocr_metrics(ocr) -> dict[str, int] | None:
    """Здоровье OCR для статистического сообщения (B-24).

    Возвращает None, если у объекта нет метрик (duck-типы движка).
    """
    runs = getattr(ocr, "runs", None)
    if runs is None:
        return None
    lag = getattr(ocr, "lag_seconds", 0)
    if callable(lag):
        lag = lag()
    return {
        "runs": int(runs),
        "failures": int(getattr(ocr, "failures", 0)),
        "last_ms": int(getattr(ocr, "last_ms", 0)),
        "lag": int(lag or 0),
    }


def stats_message(
    snapshot,
    *,
    window_found: bool = True,
    paused: bool = False,
    last_event: str = "",
    ocr: dict[str, Any] | None = None,
    item_values: dict[str, int] | None = None,
    exp_enabled: bool = True,
    exp_hud: bool | None = None,
) -> dict[str, Any]:
    """Снимок сессии для HUD."""
    payload = snapshot.to_dict()
    # Строки опыта на HUD: только при включённом учёте и не скрытом показе.
    # Без явного exp_hud (старый вызов) — как exp_enabled.
    hud_visible = (
        bool(exp_enabled) if exp_hud is None else bool(exp_hud) and bool(exp_enabled)
    )
    payload.update(
        {
            "t": T_STATS,
            "v": PROTOCOL_VERSION,
            "window_found": bool(window_found),
            "paused": bool(paused),
            "last_event": last_event,
            "exp_enabled": bool(exp_enabled),
            "exp_hud": hud_visible,
        }
    )
    if ocr is not None:
        payload["ocr"] = ocr
    if item_values is not None:
        # Необязательное поле протокола: имя → сумма по журналу известных
        # предметов. В сохраняемый снимок сессии не пишется.
        payload["item_values"] = {
            str(name): int(total) for name, total in item_values.items()
        }
    return payload


def drop_message(name: str, total: int, threshold: int = 0, animation: str = "") -> dict[str, Any]:
    return {
        "t": T_DROP,
        "v": PROTOCOL_VERSION,
        "name": name,
        "total": int(total),
        "threshold": int(threshold),
        "animation": animation,
    }


def notice_message(text: str, level: str = "info") -> dict[str, Any]:
    return {"t": T_NOTICE, "v": PROTOCOL_VERSION, "text": text, "level": level}


def session_saved_message(filename: str) -> dict[str, Any]:
    return {"t": T_SESSION_SAVED, "v": PROTOCOL_VERSION, "file": filename}


def window_message(found: bool, title: str = "") -> dict[str, Any]:
    return {"t": T_WINDOW, "v": PROTOCOL_VERSION, "found": bool(found), "title": title}


def encode(message: dict[str, Any]) -> str:
    """Сообщение в строку для stdout (без завершающего перевода строки)."""
    return json.dumps(message, ensure_ascii=False, separators=(",", ":"))


def decode(line: str) -> dict[str, Any] | None:
    """Разбирает строку; мусор и не-объекты возвращают None."""
    # BOM в начале строки ломает json.loads; канал может прийти с ним
    # (PowerShell-пайп, файлы, сохранённые с BOM).
    line = line.lstrip("\ufeff").strip()
    if not line:
        return None
    try:
        value = json.loads(line)
    except (ValueError, TypeError):
        return None
    return value if isinstance(value, dict) else None


def command(name: str, *args: Any) -> dict[str, Any]:
    """Форма v1: позиционные аргументы. Строится и проверяется как раньше."""
    expected = COMMANDS.get(name)
    if expected is None:
        raise ValueError(f"неизвестная команда: {name}")
    if len(args) != expected:
        raise ValueError(f"{name}: ожидалось {expected} аргументов, получено {len(args)}")
    return {"t": T_CMD, "v": PROTOCOL_VERSION, "name": name, "args": list(args)}


def request(name: str, data: dict[str, Any] | None = None, id: int | None = None) -> dict[str, Any]:
    """Форма v2: команда с данными и идентификатором для ответа `result`."""
    if name not in DATA_COMMANDS:
        raise ValueError(f"неизвестная команда: {name}")
    message: dict[str, Any] = {"t": T_CMD, "v": PROTOCOL_VERSION, "name": name}
    if data:
        message["data"] = dict(data)
    if id is not None:
        message["id"] = int(id)
    return message


def result_message(
    id: int | None,
    ok: bool,
    data: dict[str, Any] | None = None,
    error: str = "",
) -> dict[str, Any]:
    """Ответ на команду: `ok:true` с данными либо `ok:false` с текстом ошибки."""
    message: dict[str, Any] = {
        "t": T_RESULT,
        "v": PROTOCOL_VERSION,
        "id": id,
        "ok": bool(ok),
    }
    if ok:
        if data is not None:
            message["data"] = data
    else:
        message["error"] = error or "неизвестная ошибка"
    return message


def legacy_data(name: str, args: tuple) -> dict[str, Any]:
    """v1-позиции → словарь данных; неизвестные команды получают {"args": [...]}."""
    if not args:
        return {}
    names = LEGACY_ARG_NAMES.get(name)
    if names and len(names) == len(args):
        return dict(zip(names, args))
    return {"args": list(args)}


def parse_command(line: str) -> Command | None:
    """Строка от UI → Command(name, data, id) или None, если это не команда.

    Принимает обе формы: v2 (`data`) и v1 (`args` с проверкой числа).
    """
    message = decode(line)
    if not message or message.get("t") != T_CMD:
        return None
    name = message.get("name")
    if not isinstance(name, str):
        return None
    raw_id = message.get("id")
    cmd_id = raw_id if isinstance(raw_id, int) and not isinstance(raw_id, bool) else None
    data = message.get("data")
    if isinstance(data, dict):
        if name not in DATA_COMMANDS:
            return None
        return Command(name, data, cmd_id)
    args = message.get("args")
    if isinstance(args, list):
        expected = COMMANDS.get(name)
        if expected is None or len(args) != expected:
            return None
        return Command(name, legacy_data(name, tuple(args)), cmd_id)
    # v2-команда без данных и без аргументов: допустима для get-запросов.
    if name in DATA_COMMANDS:
        return Command(name, {}, cmd_id)
    return None
===== END FILE: loottrack/protocol.py =====


===== FILE: loottrack/tools/__init__.py (1 lines, 128 bytes) =====
"""Вспомогательные инструменты, запускаемые отдельными процессами."""
===== END FILE: loottrack/tools/__init__.py =====


===== FILE: loottrack/tools/import_cards.py (31 lines, 1061 bytes) =====
"""Импорт карт из внешней SQLite в `cards.db` (знаки, без цен)."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from ..data.cards import CardBook
from ..paths import CARDS_DB


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Импорт карт Royal Quest")
    parser.add_argument("source", type=Path, help="SQLite с таблицей cards(name, signs)")
    parser.add_argument("--cards-db", type=Path, default=CARDS_DB)
    args = parser.parse_args(argv)
    if not args.source.is_file():
        print(f"нет файла: {args.source}")
        return 2
    try:
        count = CardBook(args.cards_db).import_sqlite(args.source)
    except Exception as exc:  # noqa: BLE001 — CLI
        print(f"ошибка импорта: {exc}")
        return 1
    print(f"карт импортировано: {count} -> {args.cards_db}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
===== END FILE: loottrack/tools/import_cards.py =====


===== FILE: loottrack/tools/import_locations.py (109 lines, 3930 bytes) =====
"""Сборка справочника локаций `locations.db` из списка Royal Quest Wiki.

Использование:
    python loottrack/tools/import_locations.py [исходный_JSON] [locations.db]

Исходник по умолчанию — `loottrack/data/rq_locations.json` (223 уникальные
локации с вики royalquest.info, типы: Столица/Обычная/Малая/PvP/Подземелье/
Призыв/Квестовая/Ивент). Целевая БД по умолчанию — `locations.db` в корне
проекта (read-only справочник рядом с cards.db/monsters.db).
"""

from __future__ import annotations

import json
import re
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_SOURCE = ROOT / "loottrack" / "data" / "rq_locations.json"
DEFAULT_TARGET = ROOT / "locations.db"
SOURCE_TAG = "royalquest.info"
SCHEMA_VERSION = "1"

_PUNCT_RE = re.compile(r"[.,:;!?\"'()\[\]«»]")
_SPACES_RE = re.compile(r"\s+")


def search_key(name: str) -> str:
    """Ключ для сравнения: нижний регистр, ё→е, пунктуация → пробел."""
    text = name.replace("ё", "е").replace("Ё", "Е").replace("—", "-").replace("–", "-").lower()
    text = _PUNCT_RE.sub(" ", text)
    return _SPACES_RE.sub(" ", text).strip()


def build(source: Path = DEFAULT_SOURCE, target: Path = DEFAULT_TARGET) -> int:
    data = json.loads(Path(source).read_text(encoding="utf-8"))
    locations = data.get("locations", [])
    names = []
    seen = set()
    for item in locations:
        name = str(item.get("name", "")).strip()
        if not name or name in seen:
            continue
        seen.add(name)
        types = [str(t) for t in item.get("types", []) if str(t).strip()]
        names.append((name, ",".join(types), search_key(name)))

    tmp = Path(str(target) + ".tmp")
    if tmp.exists():
        tmp.unlink()
    con = sqlite3.connect(str(tmp))
    try:
        con.executescript(
            """
            CREATE TABLE locations (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                types TEXT NOT NULL,
                search_key TEXT NOT NULL
            );
            CREATE INDEX idx_locations_search_key ON locations(search_key);
            CREATE TABLE meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            """
        )
        con.executemany(
            "INSERT INTO locations(name, types, search_key) VALUES (?, ?, ?)",
            names,
        )
        con.executemany(
            "INSERT INTO meta(key, value) VALUES (?, ?)",
            [
                ("schema_version", SCHEMA_VERSION),
                ("source", SOURCE_TAG),
                ("locations_total", str(len(names))),
            ],
        )
        con.commit()
    finally:
        con.close()
    if Path(target).exists():
        Path(target).unlink()
    tmp.replace(target)
    return len(names)


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    source = Path(args[0]) if len(args) >= 1 else DEFAULT_SOURCE
    target = Path(args[1]) if len(args) >= 2 else DEFAULT_TARGET
    try:
        count = build(source, target)
    except Exception as exc:  # noqa: BLE001 — CLI должен показать причину
        print(f"ошибка импорта: {exc}")
        return 1
    print(f"locations.db: {count} локаций → {target} ({target.stat().st_size} Б)")
    return 0


if __name__ == "__main__":
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass
    raise SystemExit(main())
===== END FILE: loottrack/tools/import_locations.py =====


===== FILE: loottrack/tools/import_monsters.py (52 lines, 2063 bytes) =====
"""Импорт компактного справочника монстров `monsters.db` из полной БД.

Использование:
    python loottrack/tools/import_monsters.py [исходная_БД] [monsters.db]

По умолчанию исходная БД — `royalquest_monsters.sqlite` в Downloads
пользователя, целевая — `monsters.db` в корне проекта. В компактную БД
попадают только имена монстров (`monsters(name)`) и метаданные (`meta`);
поля `xp`, `level` и др. не переносятся — для канонизации имён нужны только
имена, а `xp` в исходной БД не совпадает с игровым опытом из лога.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from loottrack.data.monsters import import_sqlite  # noqa: E402
from loottrack.paths import MONSTERS_DB  # noqa: E402

DEFAULT_SOURCE = Path(
    os.environ.get(
        "LOOTTRACK_MONSTERS_SOURCE",
        str(Path.home() / "Downloads" / "royalquest_monsters.sqlite"),
    )
)


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    source = Path(args[0]) if len(args) >= 1 else DEFAULT_SOURCE
    target = Path(args[1]) if len(args) >= 2 else MONSTERS_DB
    try:
        count = import_sqlite(source, target)
    except Exception as exc:  # noqa: BLE001 — CLI должен показать причину
        print(f"ошибка импорта: {exc}")
        return 1
    print(f"monsters.db: {count} имён → {target} ({target.stat().st_size} Б)")
    return 0


if __name__ == "__main__":
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass
    raise SystemExit(main())
===== END FILE: loottrack/tools/import_monsters.py =====


===== FILE: loottrack/tools/import_types.py (31 lines, 1054 bytes) =====
"""Импорт типов предметов (`item_types`) в общий cards.db."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from ..data.types import TypeBook
from ..paths import CARDS_DB


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Импорт типов предметов")
    parser.add_argument("source", type=Path, help="SQLite с таблицей item_types")
    parser.add_argument("--cards-db", type=Path, default=CARDS_DB)
    args = parser.parse_args(argv)
    if not args.source.is_file():
        print(f"нет файла: {args.source}")
        return 2
    try:
        count = TypeBook(args.cards_db).import_sqlite(args.source)
    except Exception as exc:  # noqa: BLE001 — CLI
        print(f"ошибка импорта: {exc}")
        return 1
    print(f"типов импортировано: {count} -> {args.cards_db}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
===== END FILE: loottrack/tools/import_types.py =====


===== FILE: loottrack/tools/migrate.py (190 lines, 7241 bytes) =====
﻿"""Перенос данных из старой версии LootTrack в новую.

    python -m loottrack.tools.migrate [старый_каталог] [--with-sessions]

Переносятся цены, звуки, настройки и области захвата. Журнал сессий переносится
только с флагом --with-sessions (копия файлов сессий занимает ~15 МБ).
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

from ..config import DEFAULT_TIERS
from ..jsonio import read_json, write_json
from ..log import get_logger, setup_logging
from ..models import Region
from ..paths import APP_DIR

log = get_logger("tools.migrate")

DEFAULT_OLD_DIR = Path.home() / "lootAnalyzer"


def migrate_prices(source: Path) -> int:
    old = read_json(source / "prices.json", None)
    if not isinstance(old, dict) or not old:
        log.warning("prices.json не найден или пуст")
        return 0
    clean = {}
    for name, value in old.items():
        if isinstance(value, dict):
            value = value.get("price", 0)
        try:
            clean[str(name)] = int(value)
        except (TypeError, ValueError):
            continue
    write_json(APP_DIR / "prices.json", clean)
    return len(clean)


def migrate_sounds(source: Path) -> int:
    old_dir = source / "sounds"
    if not old_dir.is_dir():
        return 0
    new_dir = APP_DIR / "sounds"
    new_dir.mkdir(parents=True, exist_ok=True)
    copied = 0
    for item in old_dir.iterdir():
        if item.is_file() and item.suffix.lower() in (".mp3", ".wav", ".ogg"):
            target = new_dir / item.name
            if not target.exists():
                shutil.copy2(item, target)
                copied += 1
    return copied


def migrate_settings(source: Path) -> bool:
    old = read_json(source / "settings.json", None) or {}
    overlay = old.get("overlay") or {}
    session = old.get("session") or {}
    tiers = [
        {
            "threshold": int(tier.get("threshold", 0) or 0),
            "sound": str(tier.get("sound", "")),
            "animation": str(tier.get("animation", "none")),
        }
        for tier in (old.get("alerts") or {}).get("tiers", [])
        if int(tier.get("threshold", 0) or 0) > 0
    ]
    settings = {
        "hud": {
            "x": int(overlay.get("x", 100)),
            "y": int(overlay.get("y", 100)),
            "opacity": float(overlay.get("opacity", 0.92)),
            "compact": bool(overlay.get("compact", False)),
            "font_size": int(overlay.get("font_size", 11)),
        },
        "alerts": {
            "enabled": bool((old.get("alerts") or {}).get("enabled", True)),
            "tiers": tiers or [dict(tier) for tier in DEFAULT_TIERS],
        },
        "engine": {
            "autosave_seconds": float(session.get("autosave_interval", 300)),
        },
    }
    write_json(APP_DIR / "settings.json", settings)
    return True


def migrate_config(source: Path) -> bool:
    old = read_json(source / "config.json", None) or {}
    window_rect = old.get("game_window_rect") or [0, 0, 0, 0]
    width = int(window_rect[2]) if len(window_rect) > 2 else 0
    height = int(window_rect[3]) if len(window_rect) > 3 else 0
    chat = Region.from_value(old.get("chat_region_relative") or old.get("chat_region"))
    location = Region.from_value(old.get("location_region"))
    if chat is None:
        log.warning("В старом config.json нет области чата, её нужно выбрать заново")
    payload = {
        "game": {
            "window_title": str(old.get("game_window_title") or "Royal Quest"),
            "client_size": [width, height],
        },
        "regions": {
            "chat": {"rect": chat.as_list(), "client_size": [width, height]} if chat else None,
            "location": (
                {"rect": location.as_list(), "client_size": [width, height]} if location else None
            ),
        },
    }
    write_json(APP_DIR / "config.json", payload)
    return chat is not None


def migrate_sessions(source: Path) -> int:
    old_dir = source / "sessions"
    if not old_dir.is_dir():
        return 0
    new_dir = APP_DIR / "sessions"
    new_dir.mkdir(parents=True, exist_ok=True)
    history = read_json(old_dir / "history.json", []) or []
    converted = []
    for entry in history:
        if not isinstance(entry, dict):
            continue
        session = read_json(old_dir / str(entry.get("file", "")), None) or {}
        locations = [
            item.get("location")
            for item in (session.get("location_stats") or [])
            if isinstance(item, dict) and item.get("location")
        ]
        converted.append(
            {
                "file": entry.get("file", ""),
                "date": entry.get("date", ""),
                "duration_seconds": int(entry.get("duration_seconds", 0) or 0),
                "gold_picked": int(entry.get("gold_picked", 0) or 0),
                "items_value": int(entry.get("items_value", 0) or 0),
                "total": int(entry.get("total", 0) or 0),
                "per_hour": int(entry.get("per_hour", 0) or 0),
                "items_count": int(entry.get("items_count", 0) or 0),
                "unknown_items": int(session.get("unknown_items", 0) or 0),
                "location": str(session.get("location") or "Неизвестно"),
                "locations": locations,
            }
        )
    converted.sort(key=lambda item: item["date"])
    write_json(new_dir / "history.json", converted[-500:])
    for item in old_dir.glob("session_*.json"):
        target = new_dir / item.name
        if not target.exists():
            shutil.copy2(item, target)
    return len(converted)


def migrate(source: Path, with_sessions: bool = False) -> dict:
    log.info("Источник: %s", source)
    return {
        "prices": migrate_prices(source),
        "sounds": migrate_sounds(source),
        "settings": migrate_settings(source),
        "config": migrate_config(source),
        "sessions": migrate_sessions(source) if with_sessions else 0,
    }


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    with_sessions = "--with-sessions" in argv
    args = [item for item in argv if not item.startswith("--")]
    source = Path(args[0]).resolve() if args else DEFAULT_OLD_DIR
    if not source.is_dir():
        print(f"Каталог не найден: {source}")
        return 2

    setup_logging(verbose=True)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    result = migrate(source, with_sessions=with_sessions)
    print(
        "Перенесено: цен {prices}, звуков {sounds}, сессий {sessions}\n"
        "Настройки: {settings}, области захвата: {config}".format(**result)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
===== END FILE: loottrack/tools/migrate.py =====


===== FILE: loottrack/tools/select_region.py (295 lines, 11473 bytes) =====
"""Полноэкранный выбор областей поверх застывшего кадра игры.

Окно без рамки, поверх игры, со снимком клиента в качестве фона: выглядит как
«игра замерла». Пользователь выделяет мышью сначала чат, затем локацию, затем
область опыта (лог боя; её можно пропустить — Enter на шаге опыта).
Enter — сохранить, Esc — отмена, R — заново, крестик «×» в правом верхнем
углу — закрыть выбор областей (отмена).
"""

from __future__ import annotations

import sys

from ..capture.config import CaptureConfig
from ..capture.grabber import ScreenGrabber
from ..capture.window import GameWindow
from ..log import get_logger, setup_logging
from ..models import Region

log = get_logger("tools.select_region")

HINT_BG = "#14151a"
HINT_FG = "#e8e8e8"
GOLD = "#e8c25a"
DANGER = "#f05a5a"


def _set_dpi_aware() -> None:
    """Физические пиксели для GetClientRect/BitBlt/Tk (важно на ноутбуках 125–150%)."""
    if sys.platform != "win32":
        return
    try:
        import ctypes

        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(2)
        except Exception:
            ctypes.windll.user32.SetProcessDPIAware()
    except Exception:
        pass


def select(title: str) -> int:
    setup_logging(verbose=True)
    _set_dpi_aware()
    import tkinter as tk
    from PIL import Image, ImageTk

    cfg = CaptureConfig()
    window = GameWindow(title)
    if not window.find(force=True):
        print(f"Окно «{title}» не найдено. Открой игру и повтори.")
        return 2
    window.restore()
    client_w, client_h = window.client_size()
    if client_w <= 0 or client_h <= 0:
        print("Не удалось определить размер окна игры.")
        return 2
    origin = window.client_origin()
    log.info("Клиентская область: %dx%d в точке %s", client_w, client_h, origin)

    # Если окно игры выходит за пределы видимого рабочего стола (максимизация,
    # DPI, панель задач), берём только видимую часть: иначе BitBlt вернёт
    # чёрную полосу снизу/сбоку, и она перекроет часть чата.
    vs_x, vs_y, vs_w, vs_h = ScreenGrabber._virtual_screen()
    vis_x1 = max(origin[0], vs_x)
    vis_y1 = max(origin[1], vs_y)
    vis_x2 = min(origin[0] + client_w, vs_x + vs_w)
    vis_y2 = min(origin[1] + client_h, vs_y + vs_h)
    if vis_x2 <= vis_x1 or vis_y2 <= vis_y1:
        print("Окно игры полностью за пределами экрана.")
        return 3
    off_x = vis_x1 - origin[0]
    off_y = vis_y1 - origin[1]
    vis_w = vis_x2 - vis_x1
    vis_h = vis_y2 - vis_y1

    grabber = ScreenGrabber()
    shot = grabber.grab(vis_x1, vis_y1, vis_w, vis_h)
    grabber.close()
    if shot is None:
        print("Не удалось сделать снимок окна. Возможно, оно свёрнуто или перекрыто.")
        return 3

    root = tk.Tk()
    root.overrideredirect(True)
    # Формат Tk: +X+Y, для отрицательных координат (монитор слева) — -X+Y.
    root.geometry(f"{vis_w}x{vis_h}{vis_x1:+d}{vis_y1:+d}")
    root.attributes("-topmost", True)
    root.configure(bg=HINT_BG)
    root.focus_force()
    root.update()
    root.lift()
    root.after(150, lambda: (root.lift(), root.focus_force()))

    canvas = tk.Canvas(root, width=vis_w, height=vis_h, highlightthickness=0,
                       cursor="crosshair", bg=HINT_BG)
    canvas.pack(fill="both", expand=True)
    photo = ImageTk.PhotoImage(shot)
    canvas.photo = photo
    canvas.create_image(0, 0, anchor=tk.NW, image=photo)

    state: dict = {
        "mode": "chat",
        "start": None,
        "rect": None,
        "rects": {},
        "saved": False,
        "bar_visible": False,
    }

    chat_hint = "Шаг 1 из 3: выделите мышью область ЧАТА · Esc или × — отмена · R — заново"

    bar = tk.Frame(root, bg=HINT_BG)
    hint = tk.Label(
        bar,
        text=chat_hint,
        bg=HINT_BG,
        fg=HINT_FG,
        font=("Segoe UI", 12, "bold"),
        padx=14,
        pady=8,
    )
    hint.pack(side="left")
    info = tk.Label(
        bar,
        text="",
        bg=HINT_BG,
        fg=GOLD,
        font=("Consolas", 11),
        padx=10,
    )
    info.pack(side="left")
    keys = tk.Label(
        bar,
        text="Enter — сохранить (на шаге опыта — пропустить)",
        bg=HINT_BG,
        fg="#9aa0a6",
        font=("Segoe UI", 10),
        padx=10,
    )
    keys.pack(side="left")

    # Кнопка закрытия «×» в правом верхнем углу: видна всегда (в том числе когда
    # подсказка скрыта) и отменяет выбор даже без фокуса клавиатуры.
    close_bg, close_fg = "#2a1c1c", "#ffd7d7"
    close_btn = tk.Label(
        root,
        text="×",
        bg=close_bg,
        fg=close_fg,
        font=("Segoe UI", 15, "bold"),
        width=2,
        cursor="hand2",
    )
    close_btn.place(relx=1.0, x=-8, y=8, anchor="ne")

    def show_bar() -> None:
        """Показать подсказку; она остаётся до нажатия кнопки мыши (начала выделения)."""
        bar.place(relx=0.5, y=10, anchor="n")
        bar.lift()
        close_btn.lift()
        state["bar_visible"] = True

    def hide_bar() -> None:
        if state["bar_visible"]:
            bar.place_forget()
            state["bar_visible"] = False

    def redraw_rects() -> None:
        canvas.delete("sel")
        colors = {"chat": GOLD, "location": "#7fd1ff", "exp": "#7ce38b"}
        for name, region in state["rects"].items():
            color = colors.get(name, GOLD)
            canvas.create_rectangle(
                region.left, region.top, region.right, region.bottom,
                outline=color,
                width=2,
                tags="sel",
            )
            canvas.create_text(
                region.left + 4, region.top + 2,
                text=f"{name}: {region.width}×{region.height}",
                anchor="nw", fill=color,
                font=("Consolas", 11, "bold"), tags="sel",
            )

    def on_press(event) -> None:
        hide_bar()
        state["start"] = (event.x, event.y)
        if state["rect"]:
            canvas.delete(state["rect"])
            state["rect"] = None

    def on_drag(event) -> None:
        if not state["start"]:
            return
        x1, y1 = state["start"]
        if state["rect"]:
            canvas.delete(state["rect"])
        state["rect"] = canvas.create_rectangle(x1, y1, event.x, event.y, outline=DANGER, width=2)

    def on_release(event) -> None:
        if not state["start"]:
            return
        canvas.delete(state["rect"]) if state["rect"] else None
        state["rect"] = None
        x1, y1 = state["start"]
        x2, y2 = event.x, event.y
        state["start"] = None
        left, right = min(x1, x2), max(x1, x2)
        top, bottom = min(y1, y2), max(y1, y2)
        if right - left < 12 or bottom - top < 6:
            info.config(text="Слишком маленькая область — растяните прямоугольник")
            show_bar()
            return
        name = state["mode"]
        if name not in ("chat", "location", "exp"):
            return
        # Координаты холста → координаты клиентской области игры.
        region = Region(left + off_x, top + off_y, right + off_x, bottom + off_y)
        region = Region.from_value(region.as_list()) or region
        state["rects"][name] = region
        info.config(text=f"{name}: {region.width}×{region.height}")
        if name == "chat":
            state["mode"] = "location"
            hint.config(text="Шаг 2 из 3: выделите область ЛОКАЦИИ (строка с названием)")
        elif name == "location":
            state["mode"] = "exp"
            hint.config(text="Шаг 3 из 3: выделите область ОПЫТА (лог боя) или Enter — пропустить")
        else:
            state["mode"] = "done"
            hint.config(text="Готово. Enter — сохранить, R — заново")
        show_bar()
        redraw_rects()

    def save(_event=None) -> None:
        if "chat" not in state["rects"]:
            hint.config(text="Сначала выделите область ЧАТА")
            show_bar()
            return
        if "location" not in state["rects"]:
            # Не сохраняем половинчатый результат: иначе чат уже читается,
            # а локация остаётся пустой и мастер снова показывает предупреждение.
            hint.config(text="Теперь выделите область ЛОКАЦИИ и нажмите Enter")
            show_bar()
            return
        # Область опыта необязательна: Enter на шаге опыта сохраняет без неё.
        exp_region = state["rects"].get("exp")
        ok = cfg.set_regions(
            state["rects"]["chat"],
            state["rects"]["location"],
            exp_region,
            (client_w, client_h),
        )
        if not ok:
            hint.config(text="Не удалось записать config.json — проверьте права на папку")
            return
        state["saved"] = True
        root.destroy()

    def cancel(_event=None) -> None:
        root.destroy()

    close_btn.bind("<ButtonPress-1>", cancel)
    close_btn.bind("<Enter>", lambda _e: close_btn.config(bg=DANGER, fg="#ffffff"))
    close_btn.bind("<Leave>", lambda _e: close_btn.config(bg=close_bg, fg=close_fg))

    def restart(_event=None) -> None:
        state["rects"].clear()
        state["mode"] = "chat"
        info.config(text="")
        hint.config(text=chat_hint)
        show_bar()
        redraw_rects()

    canvas.bind("<ButtonPress-1>", on_press)
    canvas.bind("<B1-Motion>", on_drag)
    canvas.bind("<ButtonRelease-1>", on_release)
    root.bind("<Return>", save)
    root.bind("<Escape>", cancel)
    root.bind("<r>", restart)
    root.bind("<R>", restart)

    show_bar()
    root.mainloop()
    if state["saved"]:
        print("Области сохранены в config.json")
        return 0
    print("Отменено, config.json не изменён")
    return 1


if __name__ == "__main__":
    sys.exit(select(CaptureConfig().window_title))
===== END FILE: loottrack/tools/select_region.py =====


===== FILE: loottrack/trace.py (86 lines, 3148 bytes) =====
"""Трассировка разбора чата: что увидел OCR и почему строка стала (не стала) лутом.

Пишется в trace.log рядом с программой и перезаписывается при каждом старте,
чтобы одна тестовая сессия соответствовала одному файлу. Выключается
настройкой  trace.ocr = false  в settings.json.

Структура файла:
    OCR#12 мс=377 сырых строк=6        -- одно чтение Tesseract
      + "23:48:27 Получен предмет: Роса"   -- строка дошла до парсера
      ! отброшено (<6 символов): "..."     -- отрезана фильтром длины
      итого строк для парсера: 4
      [12] "..." -> ПРИНЯТО item ...        -- решение парсера
      [12] "..." -> ПРОПУСК нет времени ... -- причина отказа
    нет OCR x5 подряд: ждём gap 1.0с       -- движок не успел читать
"""

from __future__ import annotations

import logging
from pathlib import Path

from .paths import TRACE_FILE

_LOGGER = logging.getLogger("loottrack.trace")
_ready = False
_frame = 0
_path: Path | None = None


def setup(enabled: bool = True, path: Path | None = None) -> Path | None:
    """Готовит файл трассировки. Повторный вызов ничего не меняет.

    `path` подменяет файл только в тестах: трассировка в реальной программе
    всегда пишется в TRACE_FILE.
    """
    global _ready, _path
    if _ready:
        return _path
    if not enabled:
        return None
    target = Path(path) if path else TRACE_FILE
    try:
        handler = logging.FileHandler(target, mode="w", encoding="utf-8")
    except OSError:
        return None
    handler.setFormatter(logging.Formatter("%(asctime)s.%(msecs)03d %(message)s", "%H:%M:%S"))
    _LOGGER.addHandler(handler)
    _LOGGER.setLevel(logging.INFO)
    _LOGGER.propagate = False
    _ready = True
    _path = target
    return target


def enabled() -> bool:
    return _ready


def disable() -> None:
    """Снимает обработчик. Нужно тестам: состояние модуля общее."""
    global _ready, _path
    for handler in list(_LOGGER.handlers):
        _LOGGER.removeHandler(handler)
        try:
            handler.close()
        except OSError:
            pass
    _ready = False
    _path = None


def write(message: str) -> None:
    if _ready:
        _LOGGER.info("%s", message)


def next_frame() -> int:
    """Нумерует чтения OCR: одно чтение Tesseract — один кадр."""
    global _frame
    _frame += 1
    return _frame


def frame() -> int:
    """Номер текущего чтения OCR (0, пока ничего не читалось)."""
    return _frame
===== END FILE: loottrack/trace.py =====


===== FILE: loottrack/ui/__init__.py (1 lines, 133 bytes) =====
"""Слой интерфейса. Всё, что работает с Tk, живёт только в главном потоке."""
===== END FILE: loottrack/ui/__init__.py =====


===== FILE: loottrack/ui/app.py (348 lines, 13403 bytes) =====
"""Главный поток приложения: окно, насос сообщений, диалоги."""

from __future__ import annotations

import queue
import tkinter as tk
from pathlib import Path

import customtkinter as ctk

from ..alerts import AlertBook, AudioPlayer, DropFx
from ..capture import CaptureConfig
from ..config import Settings
from ..data import CardBook, PriceBook, SessionStore, TypeBook, open_database
from ..domain import SessionStats
from ..engine import Engine
from ..log import get_logger
from ..messages import (
    DropMessage,
    NoticeMessage,
    RegionsMessage,
    SessionSavedMessage,
    StatsMessage,
    WindowMessage,
)
from ..models import StatsSnapshot
from ..paths import (
    ALIASES_FILE,
    DB_FILE,
    DB_MIGRATED_MARKER,
    PRICES_FILE,
    SESSIONS_DIR,
)
from . import theme
from .dialogs import REGISTRY
from .overlay import Hud
from .widgets import register_styles

log = get_logger("ui.app")

PUMP_MS = 40
NOTICE_MS = 6000
DEBUG_CAPTURE = Path(__file__).resolve().parents[2] / "debug_capture.png"

LEVEL_COLORS = {
    "info": theme.col("text_dim"),
    "warn": theme.col("warn"),
    "error": theme.col("danger"),
    "ok": theme.col("ok"),
}


class App:
    def __init__(self, settings: Settings, capture: CaptureConfig, ocr, verbose: bool = True):
        self.settings = settings
        self.capture = capture
        self.ocr = ocr
        self.verbose = verbose
        self.db = open_database(
            DB_FILE, PRICES_FILE, ALIASES_FILE, SESSIONS_DIR, DB_MIGRATED_MARKER
        )
        self.book = PriceBook(
            threshold=float(settings.get("engine.fuzzy_threshold", 0.82)),
            db=self.db,
            cards=CardBook(),
            sign_price=int(settings.get("cards.sign_price", 50_000) or 50_000),
        )
        self.stats = SessionStats(TypeBook())
        self.store = SessionStore(db=self.db)
        self.alerts = AlertBook(settings)
        self.audio = AudioPlayer()
        self.outbox: queue.Queue = queue.Queue()
        self.engine: Engine | None = None
        self.root: ctk.CTk | None = None
        self.hud: Hud | None = None
        self.fx: DropFx | None = None
        self.dialogs: dict[str, object] = {}
        self.current_stats = StatsSnapshot()
        self.current_total = 0
        self.current_rate = 0
        self.window_found = True
        self._closing = False
        self._notice_id: str | None = None

    def run(self) -> int:
        self._build_window()
        self.engine = Engine(
            settings=self.settings,
            capture=self.capture,
            book=self.book,
            stats=self.stats,
            store=self.store,
            alerts=self.alerts,
            audio=self.audio,
            ocr=self.ocr,
            outbox=self.outbox,
        )
        self.engine.start()
        self.root.after(PUMP_MS, self._pump)
        self.root.mainloop()
        return 0

    def _build_window(self) -> None:
        ctk.set_appearance_mode("dark")
        ctk.set_default_color_theme("blue")
        root = ctk.CTk()
        self.root = root
        root.title("LootTrack")
        root.configure(fg_color=theme.col("bg"))
        root.overrideredirect(True)
        root.attributes("-topmost", True)
        root.attributes("-alpha", float(self.settings.get("hud.opacity", 0.92)))
        root.geometry(
            f"+{int(self.settings.get('hud.x', 100))}+{int(self.settings.get('hud.y', 100))}"
        )
        root.protocol("WM_DELETE_WINDOW", self.request_close)
        root.bind("<Escape>", lambda _e: None)
        # Порядок важен: масштаб шрифта и ttk-стили должны примениться
        # к тому же интерпретатору, что и окно, иначе стили уедут
        # в скрытый default-root.
        self._apply_font_scale()
        self.fx = DropFx(root)
        self.hud = Hud(self)
        self.hud.set_status("запускаю…", "text_dim")

    def _apply_font_scale(self) -> None:
        """Применяет настройку «Размер шрифта»: базовый кегль — 11."""
        base = float(self.settings.get("hud.font_size", 11) or 11)
        theme.set_font_scale(base / theme.BASE_ROW)
        if self.root is not None:
            register_styles(force=True)

    def shutdown(self) -> None:
        if self._closing:
            return
        self._closing = True
        log.info("Останавливаю приложение")
        if self.fx:
            self.fx.close()
        if self.engine is not None:
            self.engine.stop()
            self.engine.join(timeout=4)
        if self.db is not None and (self.engine is None or not self.engine.is_alive()):
            self.db.close()
        self.audio.stop()
        try:
            self.root.destroy()
        except tk.TclError:
            pass

    def request_close(self) -> None:
        self.shutdown()

    def _pump(self) -> None:
        if self._closing:
            return
        for _ in range(200):
            try:
                message = self.outbox.get_nowait()
            except queue.Empty:
                break
            try:
                self._handle(message)
            except Exception:
                log.exception("Ошибка обработки сообщения %s", type(message).__name__)
        try:
            self.root.after(PUMP_MS, self._pump)
        except tk.TclError:
            pass

    def _handle(self, message) -> None:
        if isinstance(message, StatsMessage):
            self.current_stats = message.stats
            self.hud.update(message.stats, message.last_event)
        elif isinstance(message, DropMessage):
            self.fx.show(message.name, message.total, message.tier)
        elif isinstance(message, WindowMessage):
            self.window_found = message.found
            if message.found:
                self.set_status(f"игра: {message.title}", "ok")
            else:
                self.notify("Окно игры не найдено — жду", "warn")
        elif isinstance(message, NoticeMessage):
            self.notify(message.text, message.level)
        elif isinstance(message, SessionSavedMessage):
            self.set_status(f"сохранено: {message.path}", "text_dim", 3000)
        elif isinstance(message, RegionsMessage):
            self.capture.reload()
            self.engine.reload_capture()

    def set_status(self, text: str, color: str = "text_dim", timeout: int = 0) -> None:
        if self.hud is not None:
            self.hud.set_status(text, color)
        if timeout and self.root is not None:
            if self._notice_id is not None:
                try:
                    self.root.after_cancel(self._notice_id)
                except tk.TclError:
                    pass
            self._notice_id = self.root.after(timeout, lambda: self._clear_status(text))

    def _clear_status(self, text: str) -> None:
        self._notice_id = None
        if self.hud is not None and self.hud.status_text == text:
            self.hud.set_status("" if self.window_found else "игра не найдена",
                                "ok" if self.window_found else "danger")

    def notify(self, text: str, level: str = "info") -> None:
        log.info("[%s] %s", level, text)
        self.set_status(text, LEVEL_COLORS.get(level, theme.col("text_dim")), NOTICE_MS)

    def menu_action(self, key: str) -> None:
        if key == "reset":
            from tkinter import messagebox

            if messagebox.askyesno("Сброс сессии", "Обнулить статистику текущей сессии?"):
                self.engine.post("reset")
                self.notify("Сессия сброшена", "ok")
            return
        self.open_dialog(key)

    def open_settings(self) -> None:
        self.open_dialog("settings")

    def open_dialog(self, key: str) -> None:
        existing = self.dialogs.get(key)
        if existing is not None and getattr(existing, "win", None) is not None:
            try:
                existing.win.lift()
                existing.win.focus_force()
                return
            except tk.TclError:
                pass
        factory = REGISTRY.get(key)
        if factory is None:
            log.warning("Неизвестное окно: %s", key)
            return
        dialog = factory(self)
        self.dialogs[key] = dialog
        dialog.show()

    def forget_dialog(self, key: str) -> None:
        if self.dialogs.get(key) is not None:
            del self.dialogs[key]

    def save_position(self, x: int, y: int, rebuild: bool = False) -> None:
        self.settings.set("hud.x", int(x), save=False)
        self.settings.set("hud.y", int(y), save=False)
        self.settings.flush()
        if rebuild and self.hud is not None:
            self.hud.rebuild()

    def bind_price(self, raw_name: str, price: int) -> None:
        match = self._book_add(raw_name, price)
        self.engine.post("bind_price", raw_name, match.canonical, match.price)
        if match.canonical != raw_name:
            self.book.add_alias(raw_name, match.canonical)

    def bind_alias(self, raw_name: str, target: str) -> None:
        price = self.book.price_of(target) or 0
        self.book.add_alias(raw_name, target)
        if price:
            self.engine.post("bind_price", raw_name, target, price)
        else:
            self.engine.post("remove_unknown", raw_name)

    def _book_add(self, name: str, price: int):
        with self.engine.lock:
            return self.book.add(name, price)

    def set_price(self, name: str, price: int) -> None:
        self._book_add(name, price)
        self.notify(f"Цена сохранена: {name} = {price}", "ok")

    def delete_price(self, name: str) -> None:
        with self.engine.lock:
            self.book.delete(name)
        self.notify(f"Удалено из базы: {name}", "ok")

    def clear_aliases(self) -> None:
        with self.engine.lock:
            for alias in list(self.book.aliases):
                self.book.remove_alias(alias)
        self.notify("Синонимы очищены", "ok")

    def remove_unknown(self, name: str) -> None:
        self.engine.post("remove_unknown", name)

    def clear_unknown(self) -> None:
        self.engine.post("clear_unknown")
        self.notify("Список очищен", "ok")

    def preview_sound(self, sound_name: str) -> None:
        self.audio.play(self.alerts.sound_path(sound_name))

    def apply_settings(self, hud: dict, engine: dict, alerts: dict) -> None:
        self.settings.patch({"hud": hud, "engine": engine, "alerts": alerts})
        self.settings.flush()
        self._apply_font_scale()
        if self.root is not None:
            self.root.attributes("-alpha", float(hud["opacity"]))
        if "fuzzy_threshold" in engine:
            self.book.threshold = float(engine["fuzzy_threshold"])
            with self.engine.lock:
                self.book._cache.clear()
        self.alerts.reload()
        if self.hud is not None:
            # Размер шрифта тоже влияет на HUD — пересобираем всегда.
            self.hud.rebuild()
        self.notify("Настройки сохранены", "ok")

    def reset_settings(self) -> None:
        self.settings.reset()
        self.alerts.reload()
        self._apply_font_scale()
        self.root.attributes("-alpha", float(self.settings.get("hud.opacity", 0.92)))
        self.hud.rebuild()
        self.notify("Настройки сброшены", "ok")

    def reload_regions(self) -> None:
        self.capture.reload()
        self.engine.reload_capture()
        self.notify("Области захвата обновлены", "ok")

    def test_capture(self) -> str:
        from ..capture.grabber import ScreenGrabber
        from ..capture.window import GameWindow

        window = GameWindow(self.capture.window_title)
        if not window.find(force=True):
            return "Окно игры не найдено"
        size = window.client_size()
        region = self.capture.resolve("chat", size)
        if region is None:
            return "Область чата не выбрана"
        grabber = ScreenGrabber()
        image = grabber.grab_region(region, window.client_origin())
        grabber.close()
        if image is None:
            return "Захват не удался — окно свёрнуто или перекрыто"
        try:
            image.save(DEBUG_CAPTURE)
        except OSError:
            pass
        extrema = image.convert("L").getextrema()
        if extrema[1] - extrema[0] < 12:
            return f"Картинка почти чёрная ({extrema}) — область выбрана неверно"
        return f"OK: {image.width}x{image.height}, яркость {extrema[0]}..{extrema[1]}, снимок в debug_capture.png"
===== END FILE: loottrack/ui/app.py =====


===== FILE: loottrack/ui/dialogs/__init__.py (23 lines, 546 bytes) =====
from .analytics import AnalyticsDialog
from .history import HistoryDialog
from .prices import PricesDialog
from .settings import SettingsDialog
from .unknown import MatcherDialog, UnknownDialog

REGISTRY = {
    "unknown": UnknownDialog,
    "prices": PricesDialog,
    "history": HistoryDialog,
    "analytics": AnalyticsDialog,
    "settings": SettingsDialog,
}

__all__ = [
    "REGISTRY",
    "AnalyticsDialog",
    "HistoryDialog",
    "MatcherDialog",
    "PricesDialog",
    "SettingsDialog",
    "UnknownDialog",
]
===== END FILE: loottrack/ui/dialogs/__init__.py =====


===== FILE: loottrack/ui/dialogs/analytics.py (144 lines, 5405 bytes) =====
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
===== END FILE: loottrack/ui/dialogs/analytics.py =====


===== FILE: loottrack/ui/dialogs/base.py (198 lines, 7885 bytes) =====
"""Базовый класс модальных окон.

Ключевое правило: окно задаёт размер, а не содержимое. `show()` выставляет
жёсткую геометрию, отключает resize и повторно фиксирует размер после
отрисовки — иначе длинные тексты и таблицы растягивают окно.
"""

from __future__ import annotations

import tkinter as tk

import customtkinter as ctk

from ...log import get_logger
from .. import theme
from ..widgets import center_on

log = get_logger("ui.dialog")

# CustomTkinter на Windows прячет окно через super().withdraw(), чтобы
# перекрасить заголовок, и возвращает его через after(5). Этот внутренний цикл
# выполняется позже нашего deiconify() из show() и оставляет окно в состоянии
# withdrawn — визуально «открылось и сразу закрылось». Штатный выключатель
# манипуляции заголовком убирает и withdraw, и возврат.
ctk.CTkToplevel._deactivate_windows_window_header_manipulation = True


class Dialog:
    key = "dialog"
    title = "Окно"
    size = (460, 320)
    subtitle = ""

    def __init__(self, app):
        self.app = app
        self.win: ctk.CTkToplevel | None = None
        self.body: ctk.CTkFrame | None = None

    # -- геометрия ---------------------------------------------------------

    def _lock_geometry(self) -> None:
        """Фиксирует размер окна и запрещает менять его мышью."""
        if self.win is None:
            return
        w, h = self.size
        screen_w = self.win.winfo_screenwidth()
        screen_h = self.win.winfo_screenheight()
        w = min(w, screen_w - 40)
        h = min(h, screen_h - 60)
        self.size = (w, h)
        self.win.resizable(False, False)
        self.win.minsize(w, h)
        self.win.maxsize(w, h)
        center_on(self.win, self.app.root, w, h)

    def show(self) -> None:
        self.win = ctk.CTkToplevel(self.app.root)
        self.win.title(self.title)
        self.win.configure(fg_color=theme.col("bg"))
        self.win.attributes("-topmost", True)
        self.win.protocol("WM_DELETE_WINDOW", self.close)
        self.win.bind("<Escape>", lambda _e: self.close())

        outer = ctk.CTkFrame(
            self.win,
            fg_color=theme.col("panel"),
            corner_radius=theme.RADIUS["lg"],
            border_width=theme.BORDER,
            border_color=theme.col("border"),
        )
        outer.pack(fill="both", expand=True, padx=theme.SPACE["sm"], pady=theme.SPACE["sm"])
        outer.pack_propagate(False)

        self._build_header(outer)

        self.body = ctk.CTkFrame(outer, fg_color="transparent", corner_radius=0)
        self.body.pack(fill="both", expand=True, padx=theme.SPACE["lg"])

        self._lock_geometry()
        self.build(self.body)
        self._lock_geometry()
        self.win.update_idletasks()
        # CTkToplevel создаётся в состоянии withdrawn, поэтому без deiconify()
        # окно остаётся невидимым. Показываем только после сборки содержимого,
        # иначе пользователь видит пустую рамку. lift() поднимает окно над
        # полноэкранной игрой.
        self.win.deiconify()
        self.win.lift()
        self.win.attributes("-topmost", True)
        self.win.update_idletasks()

    def _build_header(self, master) -> None:
        header = ctk.CTkFrame(
            master, fg_color="transparent", height=theme.px("titlebar") + 6
        )
        header.pack(fill="x", padx=theme.SPACE["lg"], pady=(theme.SPACE["md"], 0))
        header.pack_propagate(False)
        header.grid_columnconfigure(0, weight=1)

        box = ctk.CTkFrame(header, fg_color="transparent")
        box.grid(row=0, column=0, sticky="w")
        title = ctk.CTkLabel(
            box,
            text=self.title,
            text_color=theme.col("text"),
            font=theme.font(theme.role("title"), "bold"),
            anchor="w",
        )
        title.pack(anchor="w")
        if self.subtitle:
            ctk.CTkLabel(
                box,
                text=self.subtitle,
                text_color=theme.col("text_faint"),
                font=theme.font(theme.role("small")),
                anchor="w",
            ).pack(anchor="w")

        close = ctk.CTkButton(
            header,
            text="✖",
            width=theme.px("button_w"),
            height=theme.px("button_h"),
            command=self.close,
            fg_color="transparent",
            hover_color=theme.col("danger"),
            text_color=theme.col("text_faint"),
            corner_radius=theme.RADIUS["sm"],
        )
        close.grid(row=0, column=1, sticky="e", pady=theme.SPACE["sm"])

    # -- содержимое --------------------------------------------------------

    def build(self, body) -> None:
        raise NotImplementedError

    def close(self) -> None:
        if self.win is not None:
            try:
                self.win.destroy()
            except tk.TclError:
                pass
            self.win = None
        self.app.forget_dialog(self.key)

    def info(self, text: str, level: str = "info") -> None:
        self.app.notify(text, level)


# --- Хелперы для содержимого ------------------------------------------------

def label(master, text: str, size: int | None = None, color: str = "text", **kwargs):
    kwargs.setdefault("anchor", "w")
    return ctk.CTkLabel(
        master,
        text=text,
        text_color=theme.resolve(color),
        font=theme.font(size or theme.role("row")),
        **kwargs,
    )


def entry(master, width: int = 120, textvariable=None, **kwargs):
    kwargs.setdefault("height", theme.px("control"))
    return ctk.CTkEntry(
        master,
        width=width,
        textvariable=textvariable,
        fg_color=theme.col("panel_deep"),
        border_color=theme.col("border"),
        border_width=theme.BORDER,
        text_color=theme.col("text"),
        font=theme.font(theme.role("row")),
        corner_radius=theme.RADIUS["sm"],
        **kwargs,
    )


def action_bar(master) -> ctk.CTkFrame:
    """Ряд кнопок внизу окна: слева действия, справа Отмена/Сохранить."""
    bar = ctk.CTkFrame(master, fg_color="transparent")
    # pack раздаёт высоту в порядке вызова, поэтому последний виджет ужимается
    # первым — в тесных окнах кнопки падали до 15px. before= ставит ряд в начало
    # порядка раздачи (side="bottom" по-прежнему рисует его снизу), так что ряд
    # гарантированно получает свою высоту, а нехватку места поглощает
    # растягиваемая область выше.
    pack_options = {
        "side": "bottom",
        "fill": "x",
        "padx": theme.SPACE["lg"],
        "pady": (theme.SPACE["lg"], 0),
    }
    siblings = [c for c in master.winfo_children() if isinstance(c, ctk.CTkBaseClass)]
    if siblings:
        bar.pack(before=siblings[0], **pack_options)
    else:
        bar.pack(**pack_options)
    return bar
===== END FILE: loottrack/ui/dialogs/base.py =====


===== FILE: loottrack/ui/dialogs/history.py (130 lines, 5163 bytes) =====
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
===== END FILE: loottrack/ui/dialogs/history.py =====


===== FILE: loottrack/ui/dialogs/prices.py (162 lines, 6416 bytes) =====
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
===== END FILE: loottrack/ui/dialogs/prices.py =====


===== FILE: loottrack/ui/dialogs/settings.py (328 lines, 14832 bytes) =====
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
===== END FILE: loottrack/ui/dialogs/settings.py =====


===== FILE: loottrack/ui/dialogs/unknown.py (213 lines, 8373 bytes) =====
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
===== END FILE: loottrack/ui/dialogs/unknown.py =====


===== FILE: loottrack/ui/overlay.py (450 lines, 18052 bytes) =====
"""Основное окно-оверлей: полный и компактный режимы.

Окно не должно менять размер от данных: ширина фиксирована в theme.HUD_W,
длинные значения обрезаются в Row, статус — в set_status.
"""

from __future__ import annotations

import tkinter as tk

import customtkinter as ctk

from ..log import get_logger
from ..models import StatsSnapshot
from . import theme
from .widgets import Button, Row, fit, format_duration, format_gold, text_width

log = get_logger("ui.hud")

TITLE_TEXT = "МЕНЮ ЛУТА"

TITLE_H = theme.px("titlebar")
MENU_W = theme.HUD_MENU_W
MIN_H = 40
MIN_W = 280


def _scaled(value: int) -> int:
    return max(24, round(value * theme.FONT_SCALE))


def hud_w() -> int:
    """Ширина HUD. Зависит только от настройки шрифта, не от данных."""
    return _scaled(theme.HUD_W)


def label_w() -> int:
    return _scaled(theme.HUD_ROW_LABEL_W)


def value_w() -> int:
    return _scaled(theme.HUD_ROW_VALUE_W)


def menu_w() -> int:
    return _scaled(MENU_W)


def title_h() -> int:
    return theme.px("titlebar")


def small_font() -> int:
    return max(8, round(theme.role("small") * theme.FONT_SCALE))


def title_font() -> int:
    return max(8, round(theme.role("title") * theme.FONT_SCALE))


def content_w() -> int:
    """Ширина колонки с цифрами: всё окно минус меню и полосы."""
    return hud_w() - menu_w() - 1 - 2 * theme.SPACE["lg"]

MENU_ITEMS = (
    ("unknown", "?  Неопознанные"),
    ("prices", "⚖  База цен"),
    ("history", "≡  История сессий"),
    ("analytics", "▤  Аналитика"),
    ("reset", "↺  Сбросить сессию"),
    ("settings", "⚙  Настройки"),
)

STAT_ROWS = (
    ("total", "💰 Всего за сессию"),
    ("gold", "🪙 Поднято золота"),
    ("items", "🎒 Стоимость предметов"),
    ("rate", "⚡ В час"),
    ("count", "📦 Предметов"),
    ("unique", "🧩 Уникальных"),
    ("time", "⏱  Время сессии"),
    ("location", "📍 Локация"),
)


class Hud:
    def __init__(self, app):
        self.app = app
        self.root = app.root
        self.rows: dict[str, Row] = {}
        self.compact_widgets: dict[str, object] = {}
        self.outer: ctk.CTkFrame | None = None
        self.status_widget: ctk.CTkLabel | None = None
        self.status_text = ""
        self._drag_origin: tuple[int, int] | None = None
        self._moved = False
        self._build()

    # -- построение --------------------------------------------------------

    def _build(self) -> None:
        self._clear()
        if self.app.settings.get("hud.compact", False):
            self._build_compact()
        else:
            self._build_full()
        self._apply_geometry()
        # До маппинга окна менеджер игнорирует geometry(), поэтому повторяем.
        self.root.after_idle(self._apply_geometry)

    def _clear(self) -> None:
        for child in self.root.winfo_children():
            if isinstance(child, tk.Toplevel):
                continue
            child.destroy()
        self.rows.clear()
        self.compact_widgets.clear()
        self.status_widget = None
        self.outer = None

    def rebuild(self) -> None:
        self._build()

    def toggle_compact(self) -> None:
        self.app.settings.set("hud.compact", not self.app.settings.get("hud.compact", False))
        self._build()

    def _apply_geometry(self) -> None:
        """Закрепляет размер окна: ширина из темы, высота — по контенту.

        Значения в строках обрезаются до фиксированной ширины, поэтому высота
        не зависит от данных и окно не прыгает между кадрами.
        """
        if self.outer is None:
            return
        try:
            self.root.update_idletasks()
            height = max(MIN_H, self.outer.winfo_reqheight())
            if self.app.settings.get("hud.compact", False):
                # Компактная строка по контенту: полная ширина HUD выглядит пусто.
                width = max(MIN_W, self.outer.winfo_reqwidth())
            else:
                width = hud_w()
            x, y = self.root.winfo_x(), self.root.winfo_y()
            self.root.resizable(False, False)
            self.root.minsize(width, height)
            self.root.maxsize(width, height)
            self.root.geometry(f"{width}x{height}+{x}+{y}")
        except tk.TclError:
            log.debug("Не удалось зафиксировать геометрию HUD")

    # -- статус ------------------------------------------------------------

    def _make_status(self, master, anchor: str = "w") -> ctk.CTkLabel:
        widget = ctk.CTkLabel(
            master,
            text="",
            text_color=theme.col("text_dim"),
            font=theme.font(theme.role("small")),
            anchor=anchor,
        )
        self.status_widget = widget
        return widget

    def set_status(self, text: str, color: str = "text_dim") -> None:
        self.status_text = text
        widget = self.status_widget
        if widget is None:
            return
        try:
            title_px = text_width(TITLE_TEXT, title_font())
            budget = hud_w() - title_px - 3 * theme.px("button_w") - 6 * theme.SPACE["md"]
            widget.configure(
                text=fit(text, max(60, budget), small_font()),
                text_color=theme.resolve(color),
            )
            if text and not widget.winfo_ismapped():
                widget.pack(fill="x", padx=theme.SPACE["md"], pady=(0, theme.SPACE["xs"]))
            elif not text and widget.winfo_ismapped():
                widget.pack_forget()
        except tk.TclError:
            pass

    # -- перетаскивание ----------------------------------------------------

    def _drag_widgets(self, *widgets) -> None:
        for widget in widgets:
            widget.bind("<ButtonPress-1>", self._on_press)
            widget.bind("<B1-Motion>", self._on_drag)
            widget.bind("<ButtonRelease-1>", self._on_release)

    def _on_press(self, event) -> None:
        self._drag_origin = (
            event.x_root - self.root.winfo_x(),
            event.y_root - self.root.winfo_y(),
        )
        self._moved = False

    def _on_drag(self, event) -> None:
        if not self._drag_origin:
            return
        x = event.x_root - self._drag_origin[0]
        y = event.y_root - self._drag_origin[1]
        if abs(x - self.root.winfo_x()) > 2 or abs(y - self.root.winfo_y()) > 2:
            self._moved = True
        self.root.geometry(f"+{x}+{y}")

    def _on_release(self, _event) -> None:
        self._drag_origin = None
        if self._moved:
            self.app.save_position(self.root.winfo_x(), self.root.winfo_y())

    # -- заголовок ---------------------------------------------------------

    def _titlebar_buttons(self, collapsed: bool) -> tuple:
        """Кнопки тайтлбара слева направо: настройки, свернуть, закрыть.

        Порядок одинаков в обоих режимах, меняется только средняя кнопка,
        поэтому переключение не переучивает руку.
        """
        return (
            ("⚙", self.app.open_settings, "Настройки"),
            (
                "□" if collapsed else "–",
                self.toggle_compact,
                "Развернуть HUD" if collapsed else "Свернуть HUD",
            ),
            ("✕", self.app.request_close, "Закрыть LootTrack"),
        )

    def _titlebar(self, master) -> ctk.CTkFrame:
        bar = ctk.CTkFrame(
            master, fg_color=theme.col("panel_deep"), height=title_h(), corner_radius=0
        )
        bar.pack(fill="x")
        bar.pack_propagate(False)
        title = ctk.CTkLabel(
            bar,
            text=TITLE_TEXT,
            text_color=theme.col("gold_soft"),
            font=theme.font(theme.role("title"), "bold"),
            anchor="w",
        )
        title.pack(side="left", padx=theme.SPACE["lg"])
        status = self._make_status(bar)
        status.pack(side="left", fill="x", expand=True, padx=theme.SPACE["sm"])
        # Порядок слева направо: настройки, свернуть, закрыть. Закрытие —
        # крайняя правая кнопка, как в Windows. Пакуем в обратном порядке,
        # потому что side="right" прижимает к правому краю первым.
        for text, command, tip in reversed(self._titlebar_buttons(collapsed=False)):
            Button(
                bar,
                text,
                command,
                kind="ghost",
                tip=tip,
                icon=True,
                width=theme.px("button_w"),
                height=theme.px("button_h"),
            ).pack(side="right", padx=2, pady=(theme.SPACE["xs"] + 1, 0))
        self._drag_widgets(bar, title, status)
        return bar

    # -- полный режим ------------------------------------------------------

    def _build_full(self) -> None:
        outer = ctk.CTkFrame(
            self.root,
            fg_color=theme.col("panel"),
            corner_radius=theme.RADIUS["lg"],
            border_width=theme.BORDER,
            border_color=theme.col("border"),
            width=hud_w(),
        )
        outer.pack(fill="both", expand=True)
        self.outer = outer

        self._titlebar(outer)
        ctk.CTkFrame(outer, fg_color=theme.col("border_soft"), height=1).pack(fill="x")

        body = ctk.CTkFrame(outer, fg_color="transparent", corner_radius=0)
        body.pack(fill="both", expand=True)

        # Меню фиксированной высоты: сумма пунктов, иначе при крупном шрифте
        # последний пункт обрезается.
        item_h = theme.px("row") + 2
        menu = ctk.CTkFrame(
            body,
            fg_color=theme.col("panel_deep"),
            width=menu_w(),
            height=theme.SPACE["md"] + len(MENU_ITEMS) * (item_h + 2),
            corner_radius=0,
        )
        menu.pack(side="left", fill="y")
        menu.pack_propagate(False)
        ctk.CTkFrame(menu, fg_color="transparent", height=theme.SPACE["md"]).pack()
        for key, text in MENU_ITEMS:
            Button(
                menu,
                text,
                lambda k=key: self.app.menu_action(k),
                anchor="w",
                height=item_h,
                font=theme.font(theme.role("section")),
                fg_color="transparent",
                hover_color=theme.col("menu_active"),
            ).pack(fill="x", padx=theme.SPACE["sm"], pady=1)
        ctk.CTkFrame(body, fg_color=theme.col("border_soft"), width=1).pack(side="left", fill="y")

        content = ctk.CTkFrame(body, fg_color="transparent", corner_radius=0)
        content.pack(side="left", fill="both", expand=True)
        self._build_stats(content)

    def _build_stats(self, master) -> None:
        card = ctk.CTkFrame(master, fg_color="transparent", corner_radius=0)
        card.pack(
            fill="both",
            expand=True,
            padx=theme.SPACE["lg"],
            pady=(theme.SPACE["md"], theme.SPACE["sm"]),
        )
        for key, caption in STAT_ROWS:
            row = Row(card, caption, label_w=label_w(), value_w=value_w())
            row.grid_rowconfigure(0, weight=1)
            row.pack(fill="x", pady=1)
            self.rows[key] = row
        self.rows["unknown"] = _UnknownRow(self, card)

    # -- компактный режим --------------------------------------------------

    def _build_compact(self) -> None:
        outer = ctk.CTkFrame(
            self.root,
            fg_color=theme.col("panel"),
            corner_radius=theme.RADIUS["lg"],
            border_width=0,
        )
        outer.pack(fill="both", expand=True)
        self.outer = outer

        line = ctk.CTkFrame(outer, fg_color="transparent", corner_radius=0)
        line.pack(fill="x", padx=theme.SPACE["md"], pady=theme.SPACE["sm"])
        total = ctk.CTkLabel(
            line,
            text="0 голд",
            text_color=theme.col("gold_soft"),
            font=theme.font(theme.role("row"), "bold"),
        )
        total.pack(side="left")
        ctk.CTkLabel(
            line, text="│", text_color=theme.col("border_soft"),
            font=theme.font(theme.role("body")),
        ).pack(side="left", padx=theme.SPACE["sm"])
        rate = ctk.CTkLabel(
            line,
            text="0 голд/ч",
            text_color=theme.col("text"),
            font=theme.font(theme.role("row"), "bold"),
        )
        rate.pack(side="left")
        # Те же три слота и тот же порядок, что в полном режиме.
        for text, command, tip in reversed(self._titlebar_buttons(collapsed=True)):
            Button(
                line,
                text,
                command,
                kind="ghost",
                tip=tip,
                icon=True,
                width=theme.px("button_w") - 4,
                height=theme.px("button_h"),
            ).pack(side="right", padx=2)
        self._drag_widgets(outer, line, total, rate)
        self.compact_widgets["compact_total"] = total
        self.compact_widgets["compact_rate"] = rate
        self._make_status(outer, anchor="center")

    # -- обновление --------------------------------------------------------

    def _compact_budget(self) -> tuple[int, int]:
        """Сколько пикселей отдать под «всего» и «в час» в свёрнутом HUD.

        Окно свёрнутого режима не растёт вслед за цифрами, иначе HUD дёргался бы
        на каждом луте, поэтому длинные значения обрезаются.
        """
        width = self.root.winfo_width() or MIN_W
        size = max(8, round(theme.role("body") * theme.FONT_SCALE))
        buttons = len(self._titlebar_buttons(collapsed=True)) * (theme.px("button_w") - 4 + 4)
        separator = text_width("│", size) + 2 * theme.SPACE["sm"]
        avail = max(80, width - buttons - separator - 2 * theme.SPACE["md"])
        total_px = int(avail * 0.58)
        return total_px, avail - total_px

    def update(self, stats: StatsSnapshot, last_event: str) -> None:
        self.app.current_total = stats.total
        self.app.current_rate = stats.per_hour
        if "compact_total" in self.compact_widgets:
            total_px, rate_px = self._compact_budget()
            size = max(8, round(theme.role("row") * theme.FONT_SCALE))
            self.compact_widgets["compact_total"].configure(
                text=fit(format_gold(stats.total), total_px, size)
            )
            self.compact_widgets["compact_rate"].configure(
                text=fit(f"{format_gold(stats.per_hour, suffix=False)}/ч", rate_px, size)
            )
        else:
            self.rows["total"].set(format_gold(stats.total), theme.col("gold_soft"))
            self.rows["gold"].set(format_gold(stats.gold_picked))
            self.rows["items"].set(format_gold(stats.items_value))
            self.rows["rate"].set(f"{format_gold(stats.per_hour)}/ч")
            self.rows["count"].set(f"{stats.items_count} шт")
            self.rows["unique"].set(f"{stats.unique_items} шт")
            self.rows["time"].set(format_duration(stats.elapsed_seconds))
            self.rows["location"].set(stats.location)
            self.rows["unknown"].update_count(len(stats.unknown))
        if last_event:
            # Последний дроп живёт в строке статуса: в ячейке итога он
            # дублировал бы сумму и всё равно обрезался бы.
            self.set_status(f"▸ {last_event}", "gold_soft")


class _UnknownRow(ctk.CTkFrame):
    def __init__(self, hud: Hud, master):
        super().__init__(master, fg_color="transparent")
        self.hud = hud
        self.pack(fill="x", pady=1)
        ctk.CTkLabel(
            self,
            text="🏷 Неопознанных",
            text_color=theme.col("text_dim"),
            font=theme.font(theme.role("row")),
            width=label_w(),
            anchor="w",
        ).pack(side="left")
        self.value = ctk.CTkLabel(
            self,
            text="нет",
            text_color=theme.col("ok"),
            font=theme.font(theme.role("row"), "bold"),
            width=value_w(),
            anchor="e",
        )
        self.value.pack(side="left", fill="x", expand=True)

    def update_count(self, count: int) -> None:
        text = f"{count} — настроить" if count else "нет"
        self.value.configure(
            text=fit(text, value_w()),
            text_color=theme.col("warn") if count else theme.col("ok"),
        )
===== END FILE: loottrack/ui/overlay.py =====


===== FILE: loottrack/ui/theme.py (172 lines, 5714 bytes) =====
"""Единая тема оформления. Все цвета, шрифты и метрики — только отсюда."""

from __future__ import annotations

# --- Палитра ---------------------------------------------------------------
# Тёмная тема — единственная активная. Контраст текста к фону >= 4.5:1.

COLORS = {
    # Поверхности: от самого глубокого к самому светлому
    "bg": "#0f1317",
    "panel_deep": "#14181c",
    "panel": "#1a1f24",
    "panel_alt": "#22282e",
    "panel_hover": "#2b323a",
    "menu_active": "#3a3222",
    # Границы
    "border": "#3a424a",
    "border_soft": "#2a3037",
    "border_focus": "#5a646e",
    # Акценты
    "gold": "#c9a227",
    "gold_hover": "#e0bb3d",
    "gold_soft": "#f0c040",
    "accent": "#4a9eff",
    "accent_hover": "#6bb3ff",
    # Текст
    "text": "#e8e8e8",
    "text_dim": "#98a1a9",
    "text_faint": "#6b747c",
    "text_dark": "#1a1f24",
    "text_on_accent": "#0f1317",
    # Состояния
    "ok": "#4ecca3",
    "warn": "#ffa500",
    "danger": "#e74c3c",
    "danger_hover": "#f0655a",
    "danger_deep": "#6b2b2b",
    "danger_deep_hover": "#8a3a3a",
    # Прочее
    "progress": "#8a2b2b",
    "progress_fill": "#b03a3a",
    "row_alt": "#171c21",
    "row_hover": "#1f252b",
    "parchment": "#e8dcc0",
    "parchment_border": "#a58b53",
    "parchment_text": "#2a2118",
    "overlay_scrim": "#000000",
}

FONT = "Segoe UI"
FONT_MONO = "Consolas"
FONT_DISPLAY = "Georgia"
# Иконки: в Segoe UI этих глифов нет, Tk подставляет разные шрифты по одному
# символу. Segoe UI Symbol содержит весь набор — см. icon_font().
ICON_FONT = "Segoe UI Symbol"

# Типографическая шкала. Названия — по роли, не по кеглю.
SIZES = {
    "display": 22,
    "hud": 16,
    "title": 13,
    "section": 11,
    "row": 11,
    "body": 11,
    "small": 9,
    "tiny": 8,
}

# Роли в SIZES
HUD_VALUE = "hud"
TITLE = "title"
SECTION = "section"
ROW = "row"
SMALL = "small"

# --- Метрики ---------------------------------------------------------------
# Единая шкала отступов кратна 4 — глазу проще считать.

SPACE = {
    "xs": 2,
    "sm": 4,
    "md": 8,
    "lg": 12,
    "xl": 16,
    "xxl": 24,
}

RADIUS = {
    "none": 0,
    "sm": 3,
    "md": 6,
    "lg": 10,
}

BORDER = 1

# Высота интерактивных элементов
SIZES_PX = {
    "control": 28,
    "control_sm": 24,
    "row": 26,
    "titlebar": 30,
    "button_h": 22,
    "button_w": 28,
}

# --- Геометрия HUD ----------------------------------------------------------
# Всё фиксировано и согласовано: MENU_W + 1 + (LABEL_W + VALUE_W) + 2*SPACE_LG <= HUD_W.
# Контент никогда не двигает окно, а текст не выходит за свои колонки.

HUD_W = 580
HUD_MENU_W = 168
HUD_ROW_LABEL_W = 150
HUD_ROW_VALUE_W = 230


# --- Типографика с масштабом -----------------------------------------------
# Пользователь двигает «Размер шрифта» в настройках, поэтому размеры в разметке
# задаются как базовые роли, а реальный кегль считается через FONT_SCALE.

BASE_ROW = 11
FONT_SCALE = 1.0
MIN_SCALE = 0.7
MAX_SCALE = 1.6


def set_font_scale(value: float) -> None:
    """Масштаб шрифтов из настройки hud.font_size (11 — как есть)."""
    global FONT_SCALE
    FONT_SCALE = min(MAX_SCALE, max(MIN_SCALE, float(value)))


# --- API -------------------------------------------------------------------

# `RADIUS` и `SPACE` — словари, но почти везде нужен конкретный размер.
# Здесь оставлены плоские алиасы, чтобы не тащить словари в разметку.
R = RADIUS["md"]


def col(name: str) -> str:
    return COLORS[name]


def resolve(color: str) -> str:
    """Принимает и имя палитры, и готовый hex: theme.resolve(color_for(1000))."""
    if color.startswith("#") or color in ("transparent", "clear"):
        return color
    return COLORS[color]


def font(size: int = BASE_ROW, weight: str = "normal", family: str = FONT) -> tuple:
    return (family, max(8, round(size * FONT_SCALE)), weight)


def role(name: str) -> int:
    """Базовый кегль по названию роли: theme.role("row") -> 11."""
    return SIZES[name]


def icon_font(size: int = BASE_ROW, weight: str = "normal") -> tuple:
    """Шрифт для кнопок, где весь текст — одна иконка.

    В Segoe UI нет ни ⚙, ни ✕, ни ▤: Tk подставляет шрифт по одному символу,
    и иконки выходят разного веса и по разной базовой линии. Segoe UI Symbol
    содержит весь набор, поэтому иконки берутся из одного шрифта.
    """
    return font(size, weight, family=ICON_FONT)


def px(name: str) -> int:
    """Высота элемента с учётом масштаба шрифта: theme.px("control")."""
    return max(16, round(SIZES_PX[name] * FONT_SCALE))
===== END FILE: loottrack/ui/theme.py =====
