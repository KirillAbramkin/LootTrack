"""Справочник имён монстров: точный индекс и нечёткий поиск с кэшем.

Используется только для канонизации имён из лога боя (OCR часто искажает
названия). Опыт и уровень из БД не берутся: `xp` в исходной БД расходится с
игровым опытом из логов (`Луговая Жужа`: 3 против 14, `Кабан`: 31 против 70).

Формат `monsters.db` — компактная SQLite-БД:
    monsters(name TEXT PRIMARY KEY)  — 778 имён из справочника;
    meta(key TEXT PRIMARY KEY, value TEXT) — `source`, `monsters_total`.

Алгоритм поиска повторяет `PriceBook`: нормализация (ё→е, регистр,
пунктуация→пробел), точное совпадение, затем нечёткое с триграммным
префильтром 0.35, `SequenceMatcher.ratio() >= threshold` или «шумный хвост»
(как в `data/prices.py`). Выбор лучшего score, при равенстве — первый по
алфавиту; короткие имена (< 4 символов) — только точное совпадение.
"""

from __future__ import annotations

import os
import sqlite3
from difflib import SequenceMatcher
from pathlib import Path

from ..log import get_logger
from ..paths import MONSTERS_DB
from .prices import (
    LENGTH_FLOOR,
    MIN_FUZZY_LEN,
    TRIGRAM_MIN_CONTAINMENT,
    _is_noise_suffix,
    _trigrams,
    normalize,
)

log = get_logger("data.monsters")


def read_names(path: Path | str) -> list[str]:
    """Читает отсортированные уникальные имена из `monsters.db`.

    Отсутствующий файл, повреждённая БД или отсутствие таблицы `monsters`
    поднимают исключение — вызывающая сторона решает, как откатиться.
    """
    path = Path(path)
    if not path.is_file():
        raise FileNotFoundError(f"нет файла {path}")
    con = sqlite3.connect(str(path))
    try:
        rows = con.execute("SELECT name FROM monsters").fetchall()
    finally:
        con.close()
    names: set[str] = set()
    for (name,) in rows:
        if isinstance(name, str):
            name = name.strip()
            if name:
                names.add(name)
    return sorted(names)


def import_sqlite(source: Path | str, target: Path | str) -> int:
    """Собирает компактную `monsters.db` (только имена) из полной БД монстров.

    Возвращает количество импортированных имён. Файл пишется атомарно:
    сначала во временный файл рядом, затем заменяет целевой.
    """
    source = Path(source)
    target = Path(target)
    if not source.is_file():
        raise FileNotFoundError(f"нет исходной БД монстров: {source}")
    con = sqlite3.connect(str(source))
    try:
        rows = con.execute("SELECT name FROM monsters").fetchall()
    finally:
        con.close()
    names = sorted(
        {
            name.strip()
            for (name,) in rows
            if isinstance(name, str) and name.strip()
        }
    )
    if not names:
        raise ValueError("в исходной БД нет имён монстров")
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.with_name(target.name + ".tmp")
    if tmp.exists():
        tmp.unlink()
    out = sqlite3.connect(str(tmp))
    try:
        # Меньший размер страницы: файл компактнее, а в zip разница небольшая.
        out.execute("PRAGMA page_size=1024")
        out.execute("CREATE TABLE monsters (name TEXT PRIMARY KEY)")
        out.execute("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT)")
        out.executemany("INSERT INTO monsters(name) VALUES (?)", [(name,) for name in names])
        out.executemany(
            "INSERT INTO meta(key, value) VALUES (?, ?)",
            [
                ("source", source.name),
                ("monsters_total", str(len(names))),
            ],
        )
        out.commit()
        out.execute("VACUUM")
    finally:
        out.close()
    os.replace(tmp, target)
    return len(names)


class MonsterBook:
    """Справочник имён монстров с точным и нечётким поиском."""

    def __init__(self, path: Path | str | None = None, threshold: float = 0.82):
        self.path = Path(path) if path is not None else MONSTERS_DB
        self.threshold = float(threshold)
        self.names: list[str] = []
        self._index: dict[str, str] = {}
        self._norm_keys: list[tuple[str, str, frozenset]] = []
        self._cache: dict[str, str | None] = {}
        self.load()

    def load(self) -> None:
        try:
            names = read_names(self.path)
        except (OSError, sqlite3.Error) as exc:
            log.warning("Не удалось прочитать справочник монстров %s: %s", self.path, exc)
            names = []
        self._build(names)
        log.info("Монстров в справочнике: %d", len(self.names))

    def _build(self, names: list[str]) -> None:
        self.names = sorted(set(names))
        self._index = {}
        self._norm_keys = []
        for name in self.names:
            key = normalize(name)
            if key and key not in self._index:
                self._index[key] = name
                self._norm_keys.append((key, name, _trigrams(key)))
        self._cache.clear()

    def __len__(self) -> int:
        return len(self.names)

    def set_threshold(self, threshold: float) -> None:
        threshold = float(threshold)
        if threshold != self.threshold:
            self.threshold = threshold
            self._cache.clear()

    def resolve(self, raw_name: str) -> str:
        """Каноническое имя из справочника или сырое имя, если совпадения нет."""
        key = normalize(raw_name)
        if not key or not self._norm_keys:
            return raw_name
        canonical = self._index.get(key)
        if canonical:
            return canonical
        if key in self._cache:
            cached = self._cache[key]
            return cached if cached is not None else raw_name
        found = self._fuzzy(key)
        self._cache[key] = found
        return found if found is not None else raw_name

    def _fuzzy(self, key: str) -> str | None:
        if len(key) < MIN_FUZZY_LEN:
            return None
        best_name: str | None = None
        best_score = 0.0
        matcher = SequenceMatcher(autojunk=False)
        matcher.set_seq2(key)
        qtri = _trigrams(key)
        for cand_key, candidate, cand_tri in self._norm_keys:
            if len(qtri & cand_tri) < TRIGRAM_MIN_CONTAINMENT * len(cand_tri):
                continue
            matcher.set_seq1(cand_key)
            if matcher.real_quick_ratio() < LENGTH_FLOOR:
                continue
            ratio = matcher.ratio()
            if ratio >= self.threshold:
                score = ratio
            elif _is_noise_suffix(matcher, cand_key, key):
                score = self.threshold
            else:
                continue
            # Строгое сравнение: при равенстве остаётся первый по алфавиту.
            if score > best_score:
                best_score = score
                best_name = candidate
        return best_name
