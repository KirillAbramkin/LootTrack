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
