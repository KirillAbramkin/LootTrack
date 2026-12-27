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
