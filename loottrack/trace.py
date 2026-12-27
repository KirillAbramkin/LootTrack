"""Трассировка разбора чата: что увидел OCR и почему строка стала (не стала) лутом.

Пишется в trace.log рядом с программой и перезаписывается при каждом старте,
чтобы одна тестовая сессия соответствовала одному файлу. Выключается
настройкой  trace.ocr = false  в settings.json.

Структура файла:
    OCR#12 мс=377 сырых строк=6        -- одно чтение Tesseract
      + "23:48:27 Получен предмет: Роса"   -- строка дошла до парсера
      ! отброшено (<6 символов): "..."     -- отрезана фильтром длины
      итого строк для парсера: 4
      [12] "..." -> ПРИНЯТО item ...        -- решение парсера
      [12] "..." -> ПРОПУСК нет времени ... -- причина отказа
    нет OCR x5 подряд: ждём gap 1.0с       -- движок не успел читать
"""

from __future__ import annotations

import logging
from pathlib import Path

from .paths import TRACE_FILE

_LOGGER = logging.getLogger("loottrack.trace")
_ready = False
_frame = 0
_path: Path | None = None


def setup(enabled: bool = True, path: Path | None = None) -> Path | None:
    """Готовит файл трассировки. Повторный вызов ничего не меняет.

    `path` подменяет файл только в тестах: трассировка в реальной программе
    всегда пишется в TRACE_FILE.
    """
    global _ready, _path
    if _ready:
        return _path
    if not enabled:
        return None
    target = Path(path) if path else TRACE_FILE
    try:
        handler = logging.FileHandler(target, mode="w", encoding="utf-8")
    except OSError:
        return None
    handler.setFormatter(logging.Formatter("%(asctime)s.%(msecs)03d %(message)s", "%H:%M:%S"))
    _LOGGER.addHandler(handler)
    _LOGGER.setLevel(logging.INFO)
    _LOGGER.propagate = False
    _ready = True
    _path = target
    return target


def enabled() -> bool:
    return _ready


def disable() -> None:
    """Снимает обработчик. Нужно тестам: состояние модуля общее."""
    global _ready, _path
    for handler in list(_LOGGER.handlers):
        _LOGGER.removeHandler(handler)
        try:
            handler.close()
        except OSError:
            pass
    _ready = False
    _path = None


def write(message: str) -> None:
    if _ready:
        _LOGGER.info("%s", message)


def next_frame() -> int:
    """Нумерует чтения OCR: одно чтение Tesseract — один кадр."""
    global _frame
    _frame += 1
    return _frame


def frame() -> int:
    """Номер текущего чтения OCR (0, пока ничего не читалось)."""
    return _frame
