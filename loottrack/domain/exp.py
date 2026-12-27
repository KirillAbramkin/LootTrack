"""Разбор лога боя: убийства монстров и полученный опыт.

Строки выглядят так (синий текст в отдельной области экрана):

    20:39:28 Луговая Жужа погибает. Получено опыта: 14.
    20:39:50 Жук Носорог погибает. Получено опыта: 105.
    15:04:58 Мерцающая Жужа погибает.

Последний формат — убийство без опыта (например, на максимальном уровне):
опыт 0, убийство +1. Имя монстра произвольное (одно или несколько слов).
Повторы между кадрами отсекаются по времени и номеру строки внутри секунды —
так же, как в `ChatParser`: OCR каждый раз чуть искажает текст, а время и
порядок строк стабильны. `prime()` помечает уже видимые строки как
обработанные, чтобы не засчитать историю лога при старте/переключении области.
"""

from __future__ import annotations

import re
from collections import OrderedDict
from dataclasses import dataclass
from datetime import datetime

from ..log import get_logger

log = get_logger("domain.exp")

RE_KILL = re.compile(
    r"(?:(\d{1,2}:\d{2}:\d{2})\s*)?(.+?)\s+погибает[^\w]*Получено\s*опыта\s*[:\-]?\s*([0-9][0-9\s]*)",
    re.IGNORECASE,
)
# Убийство без строки опыта: после «погибает» только знаки/пробелы до конца.
RE_KILL_ONLY = re.compile(
    r"(?:(\d{1,2}:\d{2}:\d{2})\s*)?(.+?)\s+погибает[^\w]*$",
    re.IGNORECASE,
)
RE_SPACES = re.compile(r"\s+")
RE_LETTERS = re.compile(r"[^\W\d_]", re.UNICODE)
RE_NAME_JUNK = re.compile(r"^[\s\"'`«».,:;!?()\[\]{}\-–—]+|[\s\"'`«».,:;!?()\[\]{}\-–—]+$")
# Если время не распозналось как время, оно может остаться в начале имени.
RE_LEADING_TIME = re.compile(
    r"^[0-9OoЗзIl|]{1,2}[:.][0-9OoЗзIl]{2}(?:[:.][0-9OoЗзIl]{2})?\s+"
)

MIN_NAME_LEN = 2
MIN_NAME_LETTERS = 2
MAX_SEEN = 2000
HISTORY_GRACE = 5


@dataclass(frozen=True)
class KillEvent:
    """Убийство монстра и опыт за него."""

    monster: str
    exp: int
    time: str


class ExpParser:
    def __init__(self, clock=None, monsters=None):
        self._clock = clock or datetime.now
        self._monsters = monsters
        self._seen: OrderedDict[str, int] = OrderedDict()
        self._last_time = ""
        self._newest = ""
        self._accepted_at: dict[str, int] = {}
        self.dropped = 0
        self.duplicates = 0

    def reset(self) -> None:
        self._seen.clear()
        self._last_time = ""
        self._newest = ""
        self._accepted_at.clear()
        self.dropped = 0
        self.duplicates = 0

    def prime(self, lines: list[str]) -> int:
        """Помечает строки текущего лога как уже обработанные, не начисляя опыт."""
        frame: dict[str, int] = {}
        count = 0
        for line in lines:
            if self._parse_line(line, frame) is not None:
                count += 1
        log.info("Пропущено строк лога опыта: %d", count)
        return count

    def parse_frame(self, lines: list[str]) -> list[KillEvent]:
        events: list[KillEvent] = []
        frame: dict[str, int] = {}
        for line in lines:
            event = self._parse_line(line, frame)
            if event is not None:
                events.append(event)
        return events

    def _parse_line(self, line: str, frame: dict[str, int]) -> KillEvent | None:
        match = RE_KILL.search(line)
        if match:
            raw_time = match.group(1) or ""
            monster = self._clean_name(match.group(2))
            if not self._valid_name(monster):
                self.dropped += 1
                return None
            exp_text = re.sub(r"\D", "", match.group(3))
            if not exp_text:
                self.dropped += 1
                return None
            exp = int(exp_text)
            if exp <= 0:
                self.dropped += 1
                return None
        else:
            match = RE_KILL_ONLY.search(line)
            if not match:
                return None
            # Убийство без опыта (максимальный уровень): опыт 0, убийство +1.
            raw_time = match.group(1) or ""
            monster = self._clean_name(match.group(2))
            if not self._valid_name(monster):
                self.dropped += 1
                return None
            exp = 0
        # Канонизация имени по справочнику монстров — до ключа дедупа и события.
        if self._monsters is not None:
            monster = self._monsters.resolve(monster)
        time_str = self._keep_time(raw_time)
        key = f"kill|{monster.lower()}|{exp}"
        if not self._take(time_str, key, frame):
            return None
        return KillEvent(monster=monster, exp=exp, time=time_str)

    @staticmethod
    def _clean_name(value: str) -> str:
        name = RE_SPACES.sub(" ", value).strip()
        name = RE_NAME_JUNK.sub("", name)
        name = RE_LEADING_TIME.sub("", name)
        name = RE_NAME_JUNK.sub("", name)
        return RE_SPACES.sub(" ", name).strip()

    @staticmethod
    def _valid_name(name: str) -> bool:
        return len(name) >= MIN_NAME_LEN and len(RE_LETTERS.findall(name)) >= MIN_NAME_LETTERS

    def _keep_time(self, time_str: str) -> str:
        if time_str and not self._valid_time(time_str):
            time_str = ""
        if time_str:
            self._last_time = time_str
        elif self._last_time:
            time_str = self._last_time
        return time_str

    @staticmethod
    def _valid_time(value: str) -> bool:
        parts = value.split(":")
        if len(parts) != 3 or not all(part.isdigit() for part in parts):
            return False
        hours, minutes, seconds = (int(part) for part in parts)
        return hours <= 23 and minutes <= 59 and seconds <= 59

    @staticmethod
    def _seconds(value: str) -> int | None:
        parts = value.split(":")
        if len(parts) != 3 or not all(part.isdigit() for part in parts):
            return None
        hours, minutes, seconds = (int(part) for part in parts)
        if hours > 23 or minutes > 59 or seconds > 59:
            return None
        return hours * 3600 + minutes * 60 + seconds

    def _too_old(self, time_str: str, newest: str) -> bool:
        line, last = self._seconds(time_str), self._seconds(newest)
        if line is None or last is None:
            return True
        delta = last - line
        if delta < -12 * 3600:
            delta += 24 * 3600
        return delta > HISTORY_GRACE

    def _near_now(self, time_str: str) -> bool:
        value = self._seconds(time_str)
        if value is None:
            return False
        now = self._clock()
        current = now.hour * 3600 + now.minute * 60 + now.second
        delta = abs(current - value)
        delta = min(delta, 24 * 3600 - delta)
        return delta <= 2 * 3600

    def _future_noise(self, time_str: str, newest: str) -> bool:
        if not newest or not time_str:
            return False
        if (self._seconds(time_str) or 0) <= (self._seconds(newest) or 0):
            return False
        return self._near_now(newest) and not self._near_now(time_str)

    def _clock_rescue(self, time_str: str, newest: str) -> bool:
        return self._near_now(time_str) and not self._near_now(newest)

    def _is_wrap(self, time_str: str) -> bool:
        try:
            new_hour = int(time_str.split(":")[0])
            old_hour = int(self._newest.split(":")[0])
        except (ValueError, IndexError):
            return False
        return old_hour >= 22 and new_hour <= 2

    def _register(self, key: str) -> bool:
        if key in self._seen:
            self._seen.move_to_end(key)
            return False
        self._seen[key] = 1
        if len(self._seen) > MAX_SEEN:
            self._seen.popitem(last=False)
        return True

    def _take(self, time_str: str, key: str, frame: dict[str, int]) -> bool:
        if not time_str:
            if not self._register(key):
                self.duplicates += 1
                return False
            return True
        newest = self._newest
        if self._future_noise(time_str, newest):
            return False
        if newest and time_str < newest and not self._is_wrap(time_str):
            if self._too_old(time_str, newest):
                if not self._clock_rescue(time_str, newest):
                    return False
                self._newest = ""
                self._accepted_at.clear()
        if not self._newest or time_str > self._newest or self._is_wrap(time_str):
            self._newest = time_str
            self._accepted_at.clear()
        row = frame.get(time_str, 0) + 1
        frame[time_str] = row
        already = self._accepted_at.get(time_str, 0)
        if row <= already:
            self.duplicates += 1
            return False
        self._accepted_at[time_str] = already + 1
        if not self._register(f"{time_str}|{already + 1}"):
            return False
        return True
