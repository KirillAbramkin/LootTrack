"""Типы предметов: `item_types` в общей `cards.db` (name → type)."""

from __future__ import annotations

import sqlite3
from pathlib import Path

from ..log import get_logger
from ..paths import CARDS_DB
from .prices import normalize

log = get_logger("data.types")

SCHEMA = """
CREATE TABLE IF NOT EXISTS item_types (
    name TEXT PRIMARY KEY,
    type TEXT,
    subtype TEXT
);
"""

# «Трофей» из wiki с этими подтипами — ремесленные ресурсы (руда, лён, антрацит…).
RESOURCE_SUBTYPES = (
    "предметы для ремесла",
    "предметы для улучшения и крафта",
)


def item_category(kind: str, subtype: str, name: str) -> str:
    """Приводит тип wiki к категории HUD."""
    if kind == "Трофей" and subtype.strip().lower() in RESOURCE_SUBTYPES:
        return "Ресурс"
    return kind


class TypeBook:
    def __init__(self, path: Path | None = None):
        self.path = Path(path) if path else CARDS_DB
        self.types: dict[str, str] = {}
        self._index: dict[str, str] = {}
        self.load()

    def load(self) -> None:
        self.types = {}
        self._index = {}
        if not self.path.exists():
            return
        try:
            con = sqlite3.connect(str(self.path))
            try:
                rows = con.execute(
                    "select name, type, subtype from item_types"
                ).fetchall()
            finally:
                con.close()
        except sqlite3.Error as exc:
            log.warning("Не удалось прочитать типы %s: %s", self.path, exc)
            return
        for name, kind, subtype in rows:
            name = str(name or "").strip()
            kind = str(kind or "").strip()
            key = normalize(name)
            if name and key and kind:
                category = item_category(kind, str(subtype or ""), name)
                self.types[name] = category
                self._index[key] = category
        log.info("Типов предметов: %d", len(self.types))

    def lookup(self, raw_name: str) -> str | None:
        return self._index.get(normalize(raw_name)) if raw_name else None

    def import_sqlite(self, source: Path) -> int:
        source = Path(source)
        source_con = sqlite3.connect(str(source))
        try:
            rows = source_con.execute(
                "select name, type, subtype from item_types"
            ).fetchall()
        finally:
            source_con.close()
        parsed = []
        for name, kind, subtype in rows:
            name = str(name or "").strip()
            kind = str(kind or "").strip()
            if name and kind:
                parsed.append((name, kind, str(subtype or "")))
        self.path.parent.mkdir(parents=True, exist_ok=True)
        con = sqlite3.connect(str(self.path))
        try:
            con.executescript(SCHEMA)
            con.executemany(
                "INSERT INTO item_types(name, type, subtype) VALUES(?, ?, ?) "
                "ON CONFLICT(name) DO UPDATE SET type = excluded.type, "
                "subtype = excluded.subtype",
                parsed,
            )
            con.commit()
        finally:
            con.close()
        self.load()
        return len(self.types)
