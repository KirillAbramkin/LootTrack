"""Пути приложения. Не зависят от текущей директории и работают в .exe."""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path


def _app_dir() -> Path:
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return Path(__file__).resolve().parent.parent


def _data_dir() -> Path | None:
    """Каталог данных для dev-режима: LOOTTRACK_DATA_DIR переопределяет APP_DIR.

    Нужен, чтобы тестовые прогоны и эксперименты не писали в боевые
    settings.json/prices.json/sessions. Ресурсы (Tesseract, звуки) при этом
    остаются рядом с приложением.
    """
    value = os.environ.get("LOOTTRACK_DATA_DIR", "").strip()
    return Path(value) if value else None


APP_DIR = _app_dir()
_DATA_DIR = _data_dir()
if _DATA_DIR is not None:
    APP_DIR = _DATA_DIR

# PyInstaller 6 кладёт файлы данных в _internal рядом с exe.
BUNDLE_DIR = Path(getattr(sys, "_MEIPASS", APP_DIR)) if getattr(sys, "frozen", False) else APP_DIR

CONFIG_FILE = APP_DIR / "config.json"
SETTINGS_FILE = APP_DIR / "settings.json"
PRICES_FILE = APP_DIR / "prices.json"
ALIASES_FILE = APP_DIR / "aliases.json"
SESSIONS_DIR = APP_DIR / "sessions"
DB_FILE = APP_DIR / "loottrack.db"
DB_MIGRATED_MARKER = APP_DIR / "loottrack.db.migrated"
CARDS_DB = APP_DIR / "cards.db"
MONSTERS_DB = APP_DIR / "monsters.db"
LOG_FILE = APP_DIR / "loottrack.log"
TRACE_FILE = APP_DIR / "trace.log"


def _first_existing(candidates: tuple[Path, ...]) -> Path:
    for candidate in candidates:
        if candidate.is_dir():
            return candidate
    return candidates[0]


# Порядок поиска ресурсов (B-26), первый существующий каталог побеждает:
#   1. APP_DIR   — каталог данных (с учётом LOOTTRACK_DATA_DIR / --data-dir);
#   2. рядом с exe —Portable-развёртывание и смена каталога данных;
#   3. BUNDLE_DIR — PyInstaller 6 (onedir кладёт данные в _internal).
# Tesseract дополнительно ищется в системной установке и PATH
# (см. find_tesseract).
SOUNDS_DIR = _first_existing(
    (APP_DIR / "sounds", _app_dir() / "sounds", BUNDLE_DIR / "sounds")
)

TESSERACT_DIR = _first_existing(
    (APP_DIR / "Tesseract-OCR", _app_dir() / "Tesseract-OCR", BUNDLE_DIR / "Tesseract-OCR")
)

TESSERACT_EXE = TESSERACT_DIR / "tesseract.exe"

_TESSERACT_FALLBACKS = (
    Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Tesseract-OCR" / "tesseract.exe",
    Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)")) / "Tesseract-OCR" / "tesseract.exe",
)


def ensure_dirs() -> None:
    SESSIONS_DIR.mkdir(parents=True, exist_ok=True)


def find_tesseract() -> str | None:
    if TESSERACT_EXE.exists():
        return str(TESSERACT_EXE)
    for candidate in _TESSERACT_FALLBACKS:
        if candidate.exists():
            return str(candidate)
    return shutil.which("tesseract")
