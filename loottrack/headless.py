"""Запуск движка без графического интерфейса.

UI вынесен в отдельный процесс (Rust/Rune). Здесь остаётся только движок:
захват, OCR, разбор и статистика. Наружу — построчный JSON в stdout,
команды — построчным JSON из stdin (см. loottrack/protocol.py).
"""

from __future__ import annotations

import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path

# pygame печатает приветствие в stdout при импорте, а stdout занят протоколом.
os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")

from . import protocol, trace
from .alerts import AlertBook, AudioPlayer
from .capture import CaptureConfig
from .config import Settings
from .data import CardBook, PriceBook, SessionStore, TypeBook, open_database
from .domain import SessionStats
from .engine import Engine
from .log import get_logger, setup_logging
from .messages import (
    DropMessage,
    NoticeMessage,
    ResultMessage,
    SessionSavedMessage,
    StatsMessage,
    WindowMessage,
)
from .paths import (
    ALIASES_FILE,
    APP_DIR,
    DB_FILE,
    DB_MIGRATED_MARKER,
    PRICES_FILE,
    SESSIONS_DIR,
)

log = get_logger("headless")

TICK_SECONDS = 1.0


class HeadlessApp:
    """Движок и две нити: чтение команд из stdin и запись сообщений в stdout."""

    def __init__(self, settings: Settings, capture: CaptureConfig, ocr):
        self.settings = settings
        self.capture = capture
        self.ocr = ocr
        self.db = open_database(
            DB_FILE, PRICES_FILE, ALIASES_FILE, SESSIONS_DIR, DB_MIGRATED_MARKER
        )
        self.book = PriceBook(
            threshold=float(settings.get("engine.fuzzy_threshold", 0.82)),
            db=self.db,
            cards=CardBook(),
            sign_price=int(settings.get("cards.sign_price", 50_000) or 50_000),
        )
        self.stats = SessionStats(TypeBook())
        self.store = SessionStore(db=self.db)
        self.alerts = AlertBook(settings)
        self.audio = AudioPlayer(volume=float(settings.get("alerts.volume", 0.8) or 0.8))
        self.outbox: queue.Queue = queue.Queue()
        self.engine: Engine | None = None
        self._picker: subprocess.Popen | None = None
        self._stopping = threading.Event()
        # Игра может быть не запущена: стартуем как «не найдена», движок пришлёт
        # WindowMessage, когда окно появится.
        self._window_found = False
        self._paused = False
        self._last_emit = 0.0
        self._write_lock = threading.Lock()

    # --- транспорт -----------------------------------------------------
    def emit(self, message: dict) -> None:
        line = protocol.encode(message)
        with self._write_lock:
            try:
                sys.stdout.write(line + "\n")
                sys.stdout.flush()
            except (BrokenPipeError, OSError):
                # UI закрылся — движку больше некому рассказывать.
                self._stopping.set()

    def _emit_stats(self, snapshot=None) -> None:
        # Снимок из сообщения дешевле пересъёмки: движок уже посчитал его под своей
        # блокировкой, а last_event всё равно берём из живого состояния.
        with self.engine.lock:
            if snapshot is None:
                snapshot = self.stats.snapshot()
            last_event = self.stats.last_event
            item_values = self.stats.item_values()
        self._last_emit = time.monotonic()
        paused = self._paused
        if self.engine is not None and getattr(self.engine, "town_paused", False):
            paused = True
        exp_enabled = bool(self.settings.get("engine.exp_enabled", True))
        exp_hud = exp_enabled and bool(self.settings.get("engine.exp_hud", True))
        self.emit(
            protocol.stats_message(
                snapshot,
                window_found=self._window_found,
                paused=paused,
                last_event=last_event,
                ocr=protocol.ocr_metrics(self.ocr),
                item_values=item_values,
                exp_enabled=exp_enabled,
                exp_hud=exp_hud,
            )
        )

    def _handle_message(self, message) -> None:
        if isinstance(message, StatsMessage):
            self._emit_stats(snapshot=message.stats)
        elif isinstance(message, DropMessage):
            self.emit(
                protocol.drop_message(
                    message.name,
                    message.total,
                    message.tier.threshold,
                    getattr(message.tier, "animation", ""),
                )
            )
        elif isinstance(message, NoticeMessage):
            self.emit(protocol.notice_message(message.text, message.level))
        elif isinstance(message, SessionSavedMessage):
            self.emit(protocol.session_saved_message(message.path))
        elif isinstance(message, WindowMessage):
            self._window_found = message.found
            self.emit(protocol.window_message(message.found, message.title))
        elif isinstance(message, ResultMessage):
            self.emit(
                protocol.result_message(
                    message.id, message.ok, data=message.data, error=message.error
                )
            )
        else:
            log.warning("Неизвестный тип сообщения движка: %s", type(message).__name__)

    def _pump(self) -> None:
        """Переносит сообщения движка в stdout и раз в секунду шлёт снимок."""
        while not self._stopping.is_set():
            try:
                message = self.outbox.get(timeout=0.2)
            except queue.Empty:
                if time.monotonic() - self._last_emit >= TICK_SECONDS:
                    try:
                        self._emit_stats()
                    except Exception:
                        log.exception("Не удалось отправить статистику")
                continue
            try:
                self._handle_message(message)
            except Exception:
                log.exception("Ошибка обработки сообщения %s", type(message).__name__)

    def _read_commands(self) -> None:
        for line in sys.stdin:
            if self._stopping.is_set():
                return
            cmd = protocol.parse_command(line)
            if cmd is None:
                # Битая команда не должна молча исчезать: если id есть, отвечаем ошибкой.
                raw = protocol.decode(line)
                if raw and raw.get("t") == protocol.T_CMD and isinstance(raw.get("id"), int):
                    self._answer(raw["id"], False, error=f"неверная команда: {raw.get('name')}")
                continue
            if cmd.name == "pause":
                self._paused = True
                self.engine.pause()
                self._answer(cmd.id, True)
            elif cmd.name == "resume":
                self._paused = False
                self.engine.resume()
                self._answer(cmd.id, True)
            elif cmd.name == "pick_regions":
                self._pick_regions(cmd)
            else:
                self.engine.post(cmd.name, data=cmd.data, id=cmd.id)
        log.info("stdin закрыт, завершаю работу")

    def _answer(self, cmd_id: int | None, ok: bool, data: dict | None = None, error: str = "") -> None:
        if cmd_id is None:
            return
        self.emit(protocol.result_message(cmd_id, ok, data=data, error=error))

    def _pick_regions(self, cmd) -> None:
        """Окно выбора областей — отдельный subprocess; ждём в своём потоке."""
        if self._picker is not None and self._picker.poll() is None:
            self._answer(cmd.id, False, error="окно выбора областей уже открыто")
            return
        project = Path(__file__).resolve().parents[1]
        if getattr(sys, "frozen", False):
            # Portable: тот же exe с отдельным режимом выбора областей.
            command = [sys.executable, "--select-region"]
            cwd = Path(sys.executable).resolve().parent
        else:
            command = [sys.executable, "-m", "loottrack.tools.select_region"]
            cwd = project
        try:
            flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
            env = dict(os.environ)
            env["LOOTTRACK_DATA_DIR"] = str(APP_DIR)
            self._picker = subprocess.Popen(
                command,
                cwd=str(cwd),
                creationflags=flags,
                env=env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        except OSError as exc:
            self._answer(cmd.id, False, error=f"не удалось запустить выбор областей: {exc}")
            return
        threading.Thread(target=self._wait_picker, args=(cmd.id,), daemon=True).start()

    def _wait_picker(self, cmd_id: int | None) -> None:
        picker = self._picker
        code = picker.wait() if picker is not None else 1
        self._picker = None
        if self._stopping.is_set():
            return
        if code == 0:
            self.capture.reload()
            if self.engine is not None:
                self.engine.reload_capture()
            self._answer(cmd_id, True, data={"reloaded": True})
        else:
            self._answer(cmd_id, False, error="выбор областей отменён")

    # --- запуск --------------------------------------------------------
    def run(self) -> int:
        self.engine = Engine(
            settings=self.settings,
            capture=self.capture,
            book=self.book,
            stats=self.stats,
            store=self.store,
            alerts=self.alerts,
            audio=self.audio,
            ocr=self.ocr,
            outbox=self.outbox,
        )
        self.engine.start()
        pump = threading.Thread(target=self._pump, name="headless-pump", daemon=True)
        pump.start()
        reader = threading.Thread(target=self._read_commands, name="headless-stdin", daemon=True)
        reader.start()
        log.info("Headless-движок запущен, протокол v%d", protocol.PROTOCOL_VERSION)

        try:
            while not self._stopping.is_set():
                if not reader.is_alive():
                    # stdin закрыт — это штатный способ попросить выход.
                    self._stopping.set()
                time.sleep(0.2)
        except KeyboardInterrupt:
            log.info("Прервано пользователем")
        finally:
            self.engine.stop()
            self.engine.join(timeout=10)
            if self.engine.is_alive():
                # Движок не успел досохраниться: хвост сообщений может
                # потеряться, но об этом хотя бы известно.
                log.warning("Движок не остановлен за 10с; финальное сохранение могло потеряться")
            if self.db is not None and not self.engine.is_alive():
                self.db.close()
            self.audio.stop()
            self._flush_outbox()
            self.emit(protocol.notice_message("Движок остановлен", "info"))
        return 0

    def _flush_outbox(self) -> None:
        """Докручивает хвост сообщений: последние ответы должны дойти до stdout."""
        while True:
            try:
                message = self.outbox.get_nowait()
            except queue.Empty:
                return
            try:
                self._handle_message(message)
            except Exception:
                log.exception("Ошибка обработки сообщения %s", type(message).__name__)


def run(settings: Settings, capture: CaptureConfig, ocr) -> int:
    setup_logging(verbose=False)
    # Протокол — UTF-8 независимо от локали Windows (иначе кириллица
    # превращается в cp1251 и внешний UI не может разобрать строку).
    for stream in (sys.stdout, sys.stdin):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError):
            pass
    if settings.get("trace.ocr", True):
        trace.setup(True)
    app = HeadlessApp(settings, capture, ocr)
    return app.run()
