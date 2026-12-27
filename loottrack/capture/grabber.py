"""Быстрый захват экрана: BitBlt только нужного прямоугольника."""

from __future__ import annotations

import win32con
import win32gui
import win32ui
from PIL import Image

from ..log import get_logger
from ..models import Region

log = get_logger("capture.grabber")

SM_XVIRTUALSCREEN = 76
SM_YVIRTUALSCREEN = 77
SM_CXVIRTUALSCREEN = 78
SM_CYVIRTUALSCREEN = 79


class ScreenGrabber:
    """Держит DC-объекты между вызовами, чтобы не создавать их каждый кадр."""

    def __init__(self):
        self._desktop_dc = None
        self._screen_dc = None
        self._mem_dc = None
        self._bitmap = None
        self._bitmap_size = (0, 0)
        self.failed = False

    def grab(self, x: int, y: int, width: int, height: int) -> Image.Image | None:
        if width <= 0 or height <= 0:
            return None
        if not self._ensure_dc():
            return None
        if self._bitmap_size != (width, height) and not self._ensure_bitmap(width, height):
            return None

        vs_x, vs_y, vs_w, vs_h = self._virtual_screen()
        vx1, vy1 = max(x, vs_x), max(y, vs_y)
        vx2, vy2 = min(x + width, vs_x + vs_w), min(y + height, vs_y + vs_h)
        if vx2 <= vx1 or vy2 <= vy1:
            return None
        vis_w, vis_h = vx2 - vx1, vy2 - vy1
        partial = (vis_w, vis_h) != (width, height)

        try:
            self._mem_dc.BitBlt(
                (vx1 - x, vy1 - y),
                (vis_w, vis_h),
                self._screen_dc,
                (vx1, vy1),
                win32con.SRCCOPY,
            )
            info = self._bitmap.GetInfo()
            raw = self._bitmap.GetBitmapBits(True)
        except Exception as exc:
            log.debug("BitBlt не удался: %s", exc)
            self.close()
            self.failed = True
            return None

        stride = info["bmWidthBytes"]
        expected = stride * info["bmHeight"]
        if len(raw) < expected or info["bmBitsPixel"] != 32:
            log.debug("Неверный формат bitmap: %s", info)
            self.close()
            self.failed = True
            return None

        # Успех: сбрасываем флаг сбоя, чтобы backoff срабатывал только
        # при повторяющихся ошибках, а не после единичного.
        self.failed = False
        image = Image.frombuffer("RGB", (info["bmWidth"], info["bmHeight"]), raw, "raw", "BGRX", 0, 1)
        if stride != width * 4:
            image = image.crop((0, 0, width, info["bmHeight"]))

        if partial:
            visible = image.crop((vx1 - x, vy1 - y, vx1 - x + vis_w, vy1 - y + vis_h))
            padded = Image.new("RGB", (width, height), (0, 0, 0))
            padded.paste(visible, (vx1 - x, vy1 - y))
            return padded
        return image

    def grab_region(self, region: Region, origin: tuple[int, int]) -> Image.Image | None:
        sx = origin[0] + region.left
        sy = origin[1] + region.top
        return self.grab(sx, sy, region.width, region.height)

    def _ensure_dc(self) -> bool:
        if self._mem_dc is not None and self._desktop_dc is not None:
            return True
        try:
            self._desktop_dc = win32gui.GetWindowDC(win32gui.GetDesktopWindow())
            src_dc = win32ui.CreateDCFromHandle(self._desktop_dc)
            self._screen_dc = src_dc
            self._mem_dc = src_dc.CreateCompatibleDC()
            return True
        except Exception as exc:
            log.warning("Не удалось получить DC экрана: %s", exc)
            self.close()
            self.failed = True
            return False

    def _ensure_bitmap(self, width: int, height: int) -> bool:
        """Bitmap создаётся от DC экрана: от memory DC получается 1-битный."""
        try:
            self._drop_bitmap()
            self._bitmap = win32ui.CreateBitmap()
            self._bitmap.CreateCompatibleBitmap(self._screen_dc, width, height)
            if self._bitmap.GetInfo()["bmBitsPixel"] != 32:
                log.debug("Bitmap %dx%d не 32-битный", width, height)
                self._drop_bitmap()
                return False
            self._mem_dc.SelectObject(self._bitmap)
            self._bitmap_size = (width, height)
            return True
        except Exception as exc:
            log.warning("Не удалось создать bitmap %dx%d: %s", width, height, exc)
            self._drop_bitmap()
            return False

    def _drop_bitmap(self) -> None:
        if self._bitmap is not None:
            try:
                win32gui.DeleteObject(self._bitmap.GetHandle())
            except Exception:
                pass
            self._bitmap = None
        self._bitmap_size = (0, 0)

    @staticmethod
    def _virtual_screen() -> tuple[int, int, int, int]:
        try:
            import ctypes

            user32 = ctypes.windll.user32
            return (
                user32.GetSystemMetrics(SM_XVIRTUALSCREEN),
                user32.GetSystemMetrics(SM_YVIRTUALSCREEN),
                user32.GetSystemMetrics(SM_CXVIRTUALSCREEN),
                user32.GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        except Exception:
            # В frozen-сборке ctypes может быть недоступен (_ctypes/libffi):
            # pywin32 даёт те же метрики виртуального экрана.
            try:
                import win32api

                return (
                    win32api.GetSystemMetrics(SM_XVIRTUALSCREEN),
                    win32api.GetSystemMetrics(SM_YVIRTUALSCREEN),
                    win32api.GetSystemMetrics(SM_CXVIRTUALSCREEN),
                    win32api.GetSystemMetrics(SM_CYVIRTUALSCREEN),
                )
            except Exception:
                return 0, 0, 1920, 1080

    def close(self) -> None:
        self._drop_bitmap()
        if self._mem_dc is not None:
            try:
                self._mem_dc.DeleteDC()
            except Exception:
                pass
            self._mem_dc = None
        if self._screen_dc is not None:
            try:
                self._screen_dc.DeleteDC()
            except Exception:
                pass
            self._screen_dc = None
        if self._desktop_dc is not None:
            try:
                hdesktop = win32gui.GetDesktopWindow()
                win32gui.ReleaseDC(hdesktop, self._desktop_dc)
            except Exception:
                pass
            self._desktop_dc = None


class ChangeDetector:
    """Сравнивает миниатюру кадра с предыдущей через ImageChops."""

    def __init__(self, size: tuple[int, int] = (32, 32)):
        self.size = size
        self._prev: Image.Image | None = None

    def changed(self, image: Image.Image) -> bool:
        try:
            thumb = image.convert("L").resize(self.size, Image.BILINEAR)
        except Exception:
            return True
        if self._prev is None or self._prev.size != thumb.size:
            self._prev = thumb
            return True
        from PIL import ImageChops

        try:
            same = ImageChops.difference(thumb, self._prev).getbbox() is None
        except Exception:
            same = False
        if not same:
            self._prev = thumb
        return not same

    def reset(self) -> None:
        self._prev = None
