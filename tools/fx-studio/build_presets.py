"""Собирает presets.js для FX-студии из effects/*.json (офлайн-примеры).

Запуск из корня проекта:
    .venv\\Scripts\\python.exe tools\\fx-studio\\build_presets.py
"""

from __future__ import annotations

import io
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
EFFECTS = ROOT / "effects"
OUT = Path(__file__).resolve().parent / "presets.js"


def main() -> int:
    items = []
    for path in sorted(EFFECTS.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            print(f"skip {path.name}: {exc}")
            continue
        if not isinstance(data, dict) or not isinstance(data.get("layers"), list):
            print(f"skip {path.name}: не объект эффекта")
            continue
        items.append(data)
    body = json.dumps(items, ensure_ascii=False, indent=2)
    text = (
        "/* Сгенерировано tools/fx-studio/build_presets.py из effects/*.json. */\n"
        "window.FX_PRESETS = " + body + ";\n"
    )
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"presets.js: {len(items)} эффектов -> {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
