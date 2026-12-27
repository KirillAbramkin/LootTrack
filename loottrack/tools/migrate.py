"""Перенос данных из старой версии LootTrack в новую.

    python -m loottrack.tools.migrate [старый_каталог] [--with-sessions]

Переносятся цены, звуки, настройки и области захвата. Журнал сессий переносится
только с флагом --with-sessions (копия файлов сессий занимает ~15 МБ).
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

from ..config import DEFAULT_TIERS
from ..jsonio import read_json, write_json
from ..log import get_logger, setup_logging
from ..models import Region
from ..paths import APP_DIR

log = get_logger("tools.migrate")

DEFAULT_OLD_DIR = Path.home() / "lootAnalyzer"


def migrate_prices(source: Path) -> int:
    old = read_json(source / "prices.json", None)
    if not isinstance(old, dict) or not old:
        log.warning("prices.json не найден или пуст")
        return 0
    clean = {}
    for name, value in old.items():
        if isinstance(value, dict):
            value = value.get("price", 0)
        try:
            clean[str(name)] = int(value)
        except (TypeError, ValueError):
            continue
    write_json(APP_DIR / "prices.json", clean)
    return len(clean)


def migrate_sounds(source: Path) -> int:
    old_dir = source / "sounds"
    if not old_dir.is_dir():
        return 0
    new_dir = APP_DIR / "sounds"
    new_dir.mkdir(parents=True, exist_ok=True)
    copied = 0
    for item in old_dir.iterdir():
        if item.is_file() and item.suffix.lower() in (".mp3", ".wav", ".ogg"):
            target = new_dir / item.name
            if not target.exists():
                shutil.copy2(item, target)
                copied += 1
    return copied


def migrate_settings(source: Path) -> bool:
    old = read_json(source / "settings.json", None) or {}
    overlay = old.get("overlay") or {}
    session = old.get("session") or {}
    tiers = [
        {
            "threshold": int(tier.get("threshold", 0) or 0),
            "sound": str(tier.get("sound", "")),
            "animation": str(tier.get("animation", "none")),
        }
        for tier in (old.get("alerts") or {}).get("tiers", [])
        if int(tier.get("threshold", 0) or 0) > 0
    ]
    settings = {
        "hud": {
            "x": int(overlay.get("x", 100)),
            "y": int(overlay.get("y", 100)),
            "opacity": float(overlay.get("opacity", 0.92)),
            "compact": bool(overlay.get("compact", False)),
            "font_size": int(overlay.get("font_size", 11)),
        },
        "alerts": {
            "enabled": bool((old.get("alerts") or {}).get("enabled", True)),
            "tiers": tiers or [dict(tier) for tier in DEFAULT_TIERS],
        },
        "engine": {
            "autosave_seconds": float(session.get("autosave_interval", 300)),
        },
    }
    write_json(APP_DIR / "settings.json", settings)
    return True


def migrate_config(source: Path) -> bool:
    old = read_json(source / "config.json", None) or {}
    window_rect = old.get("game_window_rect") or [0, 0, 0, 0]
    width = int(window_rect[2]) if len(window_rect) > 2 else 0
    height = int(window_rect[3]) if len(window_rect) > 3 else 0
    chat = Region.from_value(old.get("chat_region_relative") or old.get("chat_region"))
    location = Region.from_value(old.get("location_region"))
    if chat is None:
        log.warning("В старом config.json нет области чата, её нужно выбрать заново")
    payload = {
        "game": {
            "window_title": str(old.get("game_window_title") or "Royal Quest"),
            "client_size": [width, height],
        },
        "regions": {
            "chat": {"rect": chat.as_list(), "client_size": [width, height]} if chat else None,
            "location": (
                {"rect": location.as_list(), "client_size": [width, height]} if location else None
            ),
        },
    }
    write_json(APP_DIR / "config.json", payload)
    return chat is not None


def migrate_sessions(source: Path) -> int:
    old_dir = source / "sessions"
    if not old_dir.is_dir():
        return 0
    new_dir = APP_DIR / "sessions"
    new_dir.mkdir(parents=True, exist_ok=True)
    history = read_json(old_dir / "history.json", []) or []
    converted = []
    for entry in history:
        if not isinstance(entry, dict):
            continue
        session = read_json(old_dir / str(entry.get("file", "")), None) or {}
        locations = [
            item.get("location")
            for item in (session.get("location_stats") or [])
            if isinstance(item, dict) and item.get("location")
        ]
        converted.append(
            {
                "file": entry.get("file", ""),
                "date": entry.get("date", ""),
                "duration_seconds": int(entry.get("duration_seconds", 0) or 0),
                "gold_picked": int(entry.get("gold_picked", 0) or 0),
                "items_value": int(entry.get("items_value", 0) or 0),
                "total": int(entry.get("total", 0) or 0),
                "per_hour": int(entry.get("per_hour", 0) or 0),
                "items_count": int(entry.get("items_count", 0) or 0),
                "unknown_items": int(session.get("unknown_items", 0) or 0),
                "location": str(session.get("location") or "Неизвестно"),
                "locations": locations,
            }
        )
    converted.sort(key=lambda item: item["date"])
    write_json(new_dir / "history.json", converted[-500:])
    for item in old_dir.glob("session_*.json"):
        target = new_dir / item.name
        if not target.exists():
            shutil.copy2(item, target)
    return len(converted)


def migrate(source: Path, with_sessions: bool = False) -> dict:
    log.info("Источник: %s", source)
    return {
        "prices": migrate_prices(source),
        "sounds": migrate_sounds(source),
        "settings": migrate_settings(source),
        "config": migrate_config(source),
        "sessions": migrate_sessions(source) if with_sessions else 0,
    }


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    with_sessions = "--with-sessions" in argv
    args = [item for item in argv if not item.startswith("--")]
    source = Path(args[0]).resolve() if args else DEFAULT_OLD_DIR
    if not source.is_dir():
        print(f"Каталог не найден: {source}")
        return 2

    setup_logging(verbose=True)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    result = migrate(source, with_sessions=with_sessions)
    print(
        "Перенесено: цен {prices}, звуков {sounds}, сессий {sessions}\n"
        "Настройки: {settings}, области захвата: {config}".format(**result)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
