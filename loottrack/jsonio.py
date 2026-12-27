"""Чтение и атомарная запись JSON."""

from __future__ import annotations

import json
import logging
import os
import tempfile
from pathlib import Path
from typing import Any

log = logging.getLogger(__name__)


def read_json(path: Path, default: Any = None) -> Any:
    try:
        # utf-8-sig: файл мог быть сохранён Блокнотом/PowerShell с BOM.
        with open(path, "r", encoding="utf-8-sig") as fh:
            return json.load(fh)
    except FileNotFoundError:
        return default
    except (json.JSONDecodeError, OSError) as exc:
        log.warning("Не удалось прочитать %s: %s", path.name, exc)
        broken = path.with_suffix(path.suffix + ".broken")
        try:
            os.replace(path, broken)
            log.warning("Повреждённый файл сохранён как %s", broken.name)
        except OSError:
            pass
        return default


def write_json(path: Path, data: Any, indent: int = 2) -> bool:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=str(path.parent), prefix=path.name, suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(data, fh, ensure_ascii=False, indent=indent)
        os.replace(tmp_name, path)
        return True
    except OSError as exc:
        log.error("Не удалось записать %s: %s", path.name, exc)
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        return False
