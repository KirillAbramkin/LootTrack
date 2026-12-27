"""Headless-точка входа для portable-сборки (PyInstaller).

До импорта `loottrack` разбираем `--data-dir`: пути в `paths.py` считаются
при импорте. `--check` проверяет импорт зависимостей, OCR-языки и Tk
(нужен для выбора областей).
"""

from __future__ import annotations

import os
import sys
import traceback

os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")


def _set_dpi_aware() -> None:
    """Физические пиксели для GetClientRect/BitBlt/Tk на масштабе 125–150%."""
    if sys.platform != "win32":
        return
    try:
        import ctypes

        try:
            # PROCESS_PER_MONITOR_DPI_AWARE
            ctypes.windll.shcore.SetProcessDpiAwareness(2)
        except Exception:
            ctypes.windll.user32.SetProcessDPIAware()
    except Exception:
        pass


_set_dpi_aware()


def _data_dir(argv: list[str]) -> str | None:
    for index, arg in enumerate(argv):
        if arg == "--data-dir" and index + 1 < len(argv):
            return argv[index + 1]
    return None


def _check() -> int:
    import tkinter  # noqa: F401 — нужен мастеру/выбору областей
    import pygame  # noqa: F401
    import pytesseract

    import loottrack.capture.grabber  # noqa: F401
    import loottrack.data.db  # noqa: F401
    import loottrack.engine  # noqa: F401
    from loottrack.ocr import OCREngine
    from loottrack.paths import find_tesseract

    if not find_tesseract():
        print("check: tesseract не найден")
        return 1
    ocr = OCREngine()
    try:
        langs = pytesseract.get_languages()
    except Exception as exc:  # noqa: BLE001 — check должен вернуть код, а не падать
        print(f"check: OCR не запускается: {exc}")
        return 1
    if "rus" not in langs or "eng" not in langs:
        print(f"check: нет языков OCR: {langs}")
        return 1
    print("check: ok")
    return 0


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    data_dir = _data_dir(argv)
    if data_dir:
        os.environ["LOOTTRACK_DATA_DIR"] = data_dir
    if "--check" in argv:
        return _check()
    if "--select-region" in argv:
        from loottrack.capture.config import CaptureConfig
        from loottrack.tools.select_region import select

        return select(CaptureConfig().window_title)

    from loottrack import headless, trace
    from loottrack.capture.config import CaptureConfig
    from loottrack.config import Settings
    from loottrack.log import get_logger, setup_logging
    from loottrack.ocr import OCREngine, TesseractNotFound
    from loottrack.paths import ensure_dirs

    setup_logging(verbose=os.environ.get("LOOTTRACK_DEBUG") == "1")
    log = get_logger("engine")
    try:
        ensure_dirs()
        settings = Settings()
        settings.ensure_file()
        trace.setup(bool(settings.get("trace.ocr", True)))
        try:
            ocr = OCREngine(
                lang=str(settings.get("engine.ocr_lang", "rus+eng")),
                scale=int(settings.get("engine.ocr_scale", 2)),
                workers=settings.get("engine.ocr_workers", "auto"),
            )
        except TesseractNotFound as exc:
            log.error("Tesseract не найден: %s", exc)
            return 2
        return headless.run(settings, CaptureConfig(), ocr)
    except Exception:
        log.critical("Аварийная остановка движка:\n%s", traceback.format_exc())
        return 1


if __name__ == "__main__":
    sys.exit(main())
