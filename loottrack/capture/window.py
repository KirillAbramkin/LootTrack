"""Поиск окна игры и доступ к его клиентской области."""

from __future__ import annotations

import time

import win32con
import win32gui

from ..log import get_logger

log = get_logger("capture.window")

RETRY_DELAY = 3.0


class GameWindow:
    def __init__(self, title: str):
        self.title = title
        self.hwnd: int | None = None
        self._last_search = 0.0

    def refresh_title(self, title: str) -> None:
        self.title = title
        self.hwnd = None

    def find(self, force: bool = False) -> bool:
        if not force:
            if self.hwnd and win32gui.IsWindow(self.hwnd) and win32gui.IsWindowVisible(self.hwnd):
                return True
            if time.monotonic() - self._last_search < RETRY_DELAY:
                # Мёртвый hwnd не считаем найденным: иначе цикл продолжал бы
                # работать с невалидным окном до следующего полного поиска.
                return False
        self._last_search = time.monotonic()
        hwnd = self._search()
        if hwnd:
            if hwnd != self.hwnd:
                log.info("Окно игры найдено: %s", self.get_title(hwnd))
            self.hwnd = hwnd
            return True
        if self.hwnd is not None:
            log.warning("Окно игры потеряно")
        self.hwnd = None
        return False

    def _search(self) -> int | None:
        needle = self.title.casefold()
        found: list[tuple[int, str]] = []

        def callback(hwnd, _):
            if not win32gui.IsWindowVisible(hwnd):
                return True
            title = win32gui.GetWindowText(hwnd)
            if needle in title.casefold():
                found.append((hwnd, title))
            return True

        win32gui.EnumWindows(callback, None)
        if not found:
            return None
        if len(found) > 1:
            log.debug("Кандидаты окна %r: %s", self.title, [title for _, title in found])
        return self._pick(found)

    def _pick(self, found: list[tuple[int, str]]) -> int:
        """Выбор окна среди кандидатов (B-04).

        Точное совпадение заголовка побеждает частичное: «Royal Quest»
        важнее, чем «Royal Quest Launcher». Без точного — первое найденное,
        как и раньше.
        """
        needle = self.title.casefold()
        for hwnd, title in found:
            if title.casefold() == needle:
                return hwnd
        return found[0][0]

    def get_title(self, hwnd: int | None = None) -> str:
        hwnd = hwnd or self.hwnd
        return win32gui.GetWindowText(hwnd) if hwnd else ""

    def client_size(self) -> tuple[int, int]:
        hwnd = self.hwnd
        if not hwnd:
            return 0, 0
        left, top, right, bottom = win32gui.GetClientRect(hwnd)
        return right - left, bottom - top

    def client_origin(self) -> tuple[int, int]:
        hwnd = self.hwnd
        if not hwnd:
            return 0, 0
        return win32gui.ClientToScreen(hwnd, (0, 0))

    def is_minimized(self) -> bool:
        return bool(self.hwnd) and win32gui.IsIconic(self.hwnd)

    def restore(self) -> bool:
        if not self.hwnd:
            return False
        if not win32gui.IsIconic(self.hwnd):
            return True
        try:
            win32gui.ShowWindow(self.hwnd, win32con.SW_RESTORE)
        except OSError as exc:
            log.warning("Не удалось развернуть окно игры: %s", exc)
            return False
        return True
