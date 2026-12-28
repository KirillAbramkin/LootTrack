"""Собирает assets.js для FX-студии: реальные иконки приложения (PNG -> data URL).

Запуск из корня проекта:
    .venv\\Scripts\\python.exe tools\\fx-studio\\build_assets.py
"""

from __future__ import annotations

import base64
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
ASSETS = ROOT / "ui-rune" / "assets"
OUT = Path(__file__).resolve().parent / "assets.js"

# имя в studio -> файл в ui-rune/assets
ITEMS = {
    "card": "card.png",
    "gold": "gold.png",
    "trophy": "trophy.png",
    "items": "items.png",
    "gear": "gear.png",
    "consumable": "consumable.png",
    "resource": "resource.png",
    "exp": "exp.png",
    "unknown": "unknown.png",
    "slot32": "royal/slot32.png",
    "logo": "royal/logo.png",
}


def main() -> int:
    parts = []
    total = 0
    for name, rel in ITEMS.items():
        path = ASSETS / rel
        if not path.is_file():
            print(f"skip {name}: нет {path}")
            continue
        raw = path.read_bytes()
        total += len(raw)
        b64 = base64.b64encode(raw).decode("ascii")
        parts.append(f'  "{name}": "data:image/png;base64,{b64}"')
    text = (
        "/* Сгенерировано tools/fx-studio/build_assets.py из ui-rune/assets (реальные иконки игры). */\n"
        "window.FX_IMAGES = {\n" + ",\n".join(parts) + "\n};\n"
    )
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"assets.js: {len(parts)} иконок ({total} байт PNG) -> {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
