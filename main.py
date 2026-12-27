"""LootTrack — точка входа.

Запуск:  python main.py
Выбор областей:  python -m loottrack.tools.select_region
Без UI (для Rune):  python main.py --headless
Данные в другом каталоге:  python main.py --data-dir <dir>
"""

from __future__ import annotations

import os
import sys
import traceback


def _apply_data_dir(argv: list[str]) -> None:
    """Ставит LOOTTRACK_DATA_DIR до импорта loottrack (пути считаются при импорте)."""
    for index, arg in enumerate(argv):
        if arg == "--data-dir" and index + 1 < len(argv):
            os.environ["LOOTTRACK_DATA_DIR"] = argv[index + 1]


def _show_error(text: str) -> None:
    print(text, file=sys.stderr)
    try:
        from tkinter import messagebox

        messagebox.showerror("LootTrack", text)
    except Exception:
        pass


def _run_region_picker() -> int:
    from loottrack.capture.config import CaptureConfig
    from loottrack.log import setup_logging
    from loottrack.paths import ensure_dirs
    from loottrack.tools.select_region import select

    ensure_dirs()
    setup_logging(verbose=True)
    return select(CaptureConfig().window_title)


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    _apply_data_dir(argv)
    if "--select-region" in argv:
        return _run_region_picker()

    from loottrack.log import get_logger, setup_logging
    from loottrack.paths import ensure_dirs

    setup_logging(verbose="--verbose" in argv)
    log = get_logger("main")
    ensure_dirs()

    from loottrack.capture.config import CaptureConfig
    from loottrack.config import Settings
    from loottrack.ocr import OCREngine, TesseractNotFound

    settings = Settings()
    settings.ensure_file()

    from loottrack import trace

    trace_file = trace.setup(bool(settings.get("trace.ocr", True)))
    if trace_file:
        log.info("Трассировка OCR пишется в %s (отключается: trace.ocr=false)", trace_file)

    capture = CaptureConfig()
    try:
        ocr = OCREngine(
            lang=str(settings.get("engine.ocr_lang", "rus+eng")),
            scale=int(settings.get("engine.ocr_scale", 2)),
            workers=settings.get("engine.ocr_workers", "auto"),
        )
    except TesseractNotFound as exc:
        _show_error(str(exc))
        return 2

    if "--headless" in argv:
        from loottrack import headless

        return headless.run(settings, capture, ocr)

    from loottrack.ui.app import App

    app = App(settings, capture, ocr)
    try:
        return app.run()
    except KeyboardInterrupt:
        log.info("Прервано пользователем")
        return 0
    except Exception:
        log.critical("Аварийная остановка:\n%s", traceback.format_exc())
        _show_error("Непредвиденная ошибка. Подробности в loottrack.log")
        return 1


if __name__ == "__main__":
    sys.exit(main())
