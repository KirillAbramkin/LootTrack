"""Главный поток приложения: окно, насос сообщений, диалоги."""

from __future__ import annotations

import queue
import tkinter as tk
from pathlib import Path

import customtkinter as ctk

from ..alerts import AlertBook, AudioPlayer, DropFx
from ..capture import CaptureConfig
from ..config import Settings
from ..data import CardBook, PriceBook, SessionStore, TypeBook, open_database
from ..domain import SessionStats
from ..engine import Engine
from ..log import get_logger
from ..messages import (
    DropMessage,
    NoticeMessage,
    RegionsMessage,
    SessionSavedMessage,
    StatsMessage,
    WindowMessage,
)
from ..models import StatsSnapshot
from ..paths import (
    ALIASES_FILE,
    DB_FILE,
    DB_MIGRATED_MARKER,
    PRICES_FILE,
    SESSIONS_DIR,
)
from . import theme
from .dialogs import REGISTRY
from .overlay import Hud
from .widgets import register_styles

log = get_logger("ui.app")

PUMP_MS = 40
NOTICE_MS = 6000
DEBUG_CAPTURE = Path(__file__).resolve().parents[2] / "debug_capture.png"

LEVEL_COLORS = {
    "info": theme.col("text_dim"),
    "warn": theme.col("warn"),
    "error": theme.col("danger"),
    "ok": theme.col("ok"),
}


class App:
    def __init__(self, settings: Settings, capture: CaptureConfig, ocr, verbose: bool = True):
        self.settings = settings
        self.capture = capture
        self.ocr = ocr
        self.verbose = verbose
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
        self.audio = AudioPlayer()
        self.outbox: queue.Queue = queue.Queue()
        self.engine: Engine | None = None
        self.root: ctk.CTk | None = None
        self.hud: Hud | None = None
        self.fx: DropFx | None = None
        self.dialogs: dict[str, object] = {}
        self.current_stats = StatsSnapshot()
        self.current_total = 0
        self.current_rate = 0
        self.window_found = True
        self._closing = False
        self._notice_id: str | None = None

    def run(self) -> int:
        self._build_window()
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
        self.root.after(PUMP_MS, self._pump)
        self.root.mainloop()
        return 0

    def _build_window(self) -> None:
        ctk.set_appearance_mode("dark")
        ctk.set_default_color_theme("blue")
        root = ctk.CTk()
        self.root = root
        root.title("LootTrack")
        root.configure(fg_color=theme.col("bg"))
        root.overrideredirect(True)
        root.attributes("-topmost", True)
        root.attributes("-alpha", float(self.settings.get("hud.opacity", 0.92)))
        root.geometry(
            f"+{int(self.settings.get('hud.x', 100))}+{int(self.settings.get('hud.y', 100))}"
        )
        root.protocol("WM_DELETE_WINDOW", self.request_close)
        root.bind("<Escape>", lambda _e: None)
        # Порядок важен: масштаб шрифта и ttk-стили должны примениться
        # к тому же интерпретатору, что и окно, иначе стили уедут
        # в скрытый default-root.
        self._apply_font_scale()
        self.fx = DropFx(root)
        self.hud = Hud(self)
        self.hud.set_status("запускаю…", "text_dim")

    def _apply_font_scale(self) -> None:
        """Применяет настройку «Размер шрифта»: базовый кегль — 11."""
        base = float(self.settings.get("hud.font_size", 11) or 11)
        theme.set_font_scale(base / theme.BASE_ROW)
        if self.root is not None:
            register_styles(force=True)

    def shutdown(self) -> None:
        if self._closing:
            return
        self._closing = True
        log.info("Останавливаю приложение")
        if self.fx:
            self.fx.close()
        if self.engine is not None:
            self.engine.stop()
            self.engine.join(timeout=4)
        if self.db is not None and (self.engine is None or not self.engine.is_alive()):
            self.db.close()
        self.audio.stop()
        try:
            self.root.destroy()
        except tk.TclError:
            pass

    def request_close(self) -> None:
        self.shutdown()

    def _pump(self) -> None:
        if self._closing:
            return
        for _ in range(200):
            try:
                message = self.outbox.get_nowait()
            except queue.Empty:
                break
            try:
                self._handle(message)
            except Exception:
                log.exception("Ошибка обработки сообщения %s", type(message).__name__)
        try:
            self.root.after(PUMP_MS, self._pump)
        except tk.TclError:
            pass

    def _handle(self, message) -> None:
        if isinstance(message, StatsMessage):
            self.current_stats = message.stats
            self.hud.update(message.stats, message.last_event)
        elif isinstance(message, DropMessage):
            self.fx.show(message.name, message.total, message.tier)
        elif isinstance(message, WindowMessage):
            self.window_found = message.found
            if message.found:
                self.set_status(f"игра: {message.title}", "ok")
            else:
                self.notify("Окно игры не найдено — жду", "warn")
        elif isinstance(message, NoticeMessage):
            self.notify(message.text, message.level)
        elif isinstance(message, SessionSavedMessage):
            self.set_status(f"сохранено: {message.path}", "text_dim", 3000)
        elif isinstance(message, RegionsMessage):
            self.capture.reload()
            self.engine.reload_capture()

    def set_status(self, text: str, color: str = "text_dim", timeout: int = 0) -> None:
        if self.hud is not None:
            self.hud.set_status(text, color)
        if timeout and self.root is not None:
            if self._notice_id is not None:
                try:
                    self.root.after_cancel(self._notice_id)
                except tk.TclError:
                    pass
            self._notice_id = self.root.after(timeout, lambda: self._clear_status(text))

    def _clear_status(self, text: str) -> None:
        self._notice_id = None
        if self.hud is not None and self.hud.status_text == text:
            self.hud.set_status("" if self.window_found else "игра не найдена",
                                "ok" if self.window_found else "danger")

    def notify(self, text: str, level: str = "info") -> None:
        log.info("[%s] %s", level, text)
        self.set_status(text, LEVEL_COLORS.get(level, theme.col("text_dim")), NOTICE_MS)

    def menu_action(self, key: str) -> None:
        if key == "reset":
            from tkinter import messagebox

            if messagebox.askyesno("Сброс сессии", "Обнулить статистику текущей сессии?"):
                self.engine.post("reset")
                self.notify("Сессия сброшена", "ok")
            return
        self.open_dialog(key)

    def open_settings(self) -> None:
        self.open_dialog("settings")

    def open_dialog(self, key: str) -> None:
        existing = self.dialogs.get(key)
        if existing is not None and getattr(existing, "win", None) is not None:
            try:
                existing.win.lift()
                existing.win.focus_force()
                return
            except tk.TclError:
                pass
        factory = REGISTRY.get(key)
        if factory is None:
            log.warning("Неизвестное окно: %s", key)
            return
        dialog = factory(self)
        self.dialogs[key] = dialog
        dialog.show()

    def forget_dialog(self, key: str) -> None:
        if self.dialogs.get(key) is not None:
            del self.dialogs[key]

    def save_position(self, x: int, y: int, rebuild: bool = False) -> None:
        self.settings.set("hud.x", int(x), save=False)
        self.settings.set("hud.y", int(y), save=False)
        self.settings.flush()
        if rebuild and self.hud is not None:
            self.hud.rebuild()

    def bind_price(self, raw_name: str, price: int) -> None:
        match = self._book_add(raw_name, price)
        self.engine.post("bind_price", raw_name, match.canonical, match.price)
        if match.canonical != raw_name:
            self.book.add_alias(raw_name, match.canonical)

    def bind_alias(self, raw_name: str, target: str) -> None:
        price = self.book.price_of(target) or 0
        self.book.add_alias(raw_name, target)
        if price:
            self.engine.post("bind_price", raw_name, target, price)
        else:
            self.engine.post("remove_unknown", raw_name)

    def _book_add(self, name: str, price: int):
        with self.engine.lock:
            return self.book.add(name, price)

    def set_price(self, name: str, price: int) -> None:
        self._book_add(name, price)
        self.notify(f"Цена сохранена: {name} = {price}", "ok")

    def delete_price(self, name: str) -> None:
        with self.engine.lock:
            self.book.delete(name)
        self.notify(f"Удалено из базы: {name}", "ok")

    def clear_aliases(self) -> None:
        with self.engine.lock:
            for alias in list(self.book.aliases):
                self.book.remove_alias(alias)
        self.notify("Синонимы очищены", "ok")

    def remove_unknown(self, name: str) -> None:
        self.engine.post("remove_unknown", name)

    def clear_unknown(self) -> None:
        self.engine.post("clear_unknown")
        self.notify("Список очищен", "ok")

    def preview_sound(self, sound_name: str) -> None:
        self.audio.play(self.alerts.sound_path(sound_name))

    def apply_settings(self, hud: dict, engine: dict, alerts: dict) -> None:
        self.settings.patch({"hud": hud, "engine": engine, "alerts": alerts})
        self.settings.flush()
        self._apply_font_scale()
        if self.root is not None:
            self.root.attributes("-alpha", float(hud["opacity"]))
        if "fuzzy_threshold" in engine:
            self.book.threshold = float(engine["fuzzy_threshold"])
            with self.engine.lock:
                self.book._cache.clear()
        self.alerts.reload()
        if self.hud is not None:
            # Размер шрифта тоже влияет на HUD — пересобираем всегда.
            self.hud.rebuild()
        self.notify("Настройки сохранены", "ok")

    def reset_settings(self) -> None:
        self.settings.reset()
        self.alerts.reload()
        self._apply_font_scale()
        self.root.attributes("-alpha", float(self.settings.get("hud.opacity", 0.92)))
        self.hud.rebuild()
        self.notify("Настройки сброшены", "ok")

    def reload_regions(self) -> None:
        self.capture.reload()
        self.engine.reload_capture()
        self.notify("Области захвата обновлены", "ok")

    def test_capture(self) -> str:
        from ..capture.grabber import ScreenGrabber
        from ..capture.window import GameWindow

        window = GameWindow(self.capture.window_title)
        if not window.find(force=True):
            return "Окно игры не найдено"
        size = window.client_size()
        region = self.capture.resolve("chat", size)
        if region is None:
            return "Область чата не выбрана"
        grabber = ScreenGrabber()
        image = grabber.grab_region(region, window.client_origin())
        grabber.close()
        if image is None:
            return "Захват не удался — окно свёрнуто или перекрыто"
        try:
            image.save(DEBUG_CAPTURE)
        except OSError:
            pass
        extrema = image.convert("L").getextrema()
        if extrema[1] - extrema[0] < 12:
            return f"Картинка почти чёрная ({extrema}) — область выбрана неверно"
        return f"OK: {image.width}x{image.height}, яркость {extrema[0]}..{extrema[1]}, снимок в debug_capture.png"
