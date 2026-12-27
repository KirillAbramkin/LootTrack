"""Карты: отдельная SQLite-база `cards.db` (имя → количество знаков).

Цена карты не хранится здесь: она считается как
`знаки × cards.sign_price`, а явная цена в прайсе (если выше) побеждает.
"""

from __future__ import annotations

import sqlite3
from pathlib import Path

from ..log import get_logger
from ..paths import CARDS_DB
from .prices import normalize

log = get_logger("data.cards")

SCHEMA = """
CREATE TABLE IF NOT EXISTS cards (
    name TEXT PRIMARY KEY,
    signs INTEGER NOT NULL DEFAULT 0
);
"""


class CardBook:
    def __init__(self, path: Path | None = None):
        self.path = Path(path) if path else CARDS_DB
        self.cards: dict[str, int] = {}
        self._index: dict[str, str] = {}
        self.load()

    def load(self) -> None:
        self.cards = {}
        self._index = {}
        if not self.path.exists():
            return
        try:
            con = sqlite3.connect(str(self.path))
        except sqlite3.Error as exc:
            log.warning("Не удалось открыть карты %s: %s", self.path, exc)
            return
        try:
            rows = con.execute("select name, signs from cards").fetchall()
        except sqlite3.Error as exc:
            log.warning("Не удалось прочитать карты %s: %s", self.path, exc)
            return
        finally:
            con.close()
        for name, signs in rows:
            try:
                count = int(signs or 0)
            except (TypeError, ValueError):
                continue
            name = str(name).strip()
            key = normalize(name)
            if name and key:
                self.cards[name] = count
                self._index[key] = name
        log.info("Карт в базе: %d", len(self.cards))

    def lookup(self, raw_name: str) -> tuple[str, int] | None:
        canonical = self._index.get(normalize(raw_name))
        if canonical is None:
            return None
        return canonical, self.cards.get(canonical, 0)

    def search(self, query: str) -> list[tuple[str, int]]:
        key = normalize(query)
        items = [
            (name, signs)
            for name, signs in self.cards.items()
            if not key or key in normalize(name)
        ]
        items.sort(key=lambda pair: -pair[1])
        return items

    def __len__(self) -> int:
        return len(self.cards)

    def import_sqlite(self, source: Path) -> int:
        """Переносит таблицу cards из внешней БД; существующие знаки обновляет."""
        source = Path(source)
        source_con = sqlite3.connect(str(source))
        try:
            rows = source_con.execute("select name, signs from cards").fetchall()
        finally:
            source_con.close()
        parsed = []
        for name, signs in rows:
            try:
                count = int(signs or 0)
            except (TypeError, ValueError):
                continue
            parsed.append((str(name).strip(), count))
        self.path.parent.mkdir(parents=True, exist_ok=True)
        con = sqlite3.connect(str(self.path))
        try:
            con.executescript(SCHEMA)
            con.executemany(
                "INSERT INTO cards(name, signs) VALUES(?, ?) "
                "ON CONFLICT(name) DO UPDATE SET signs = excluded.signs",
                parsed,
            )
            con.commit()
        finally:
            con.close()
        self.load()
        return len(self.cards)
