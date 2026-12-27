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
