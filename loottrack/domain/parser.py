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
