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
