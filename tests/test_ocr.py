"""Тесты OCR: постоянный libtesseract, нарезка полос и fallback."""

from __future__ import annotations

import threading
import unittest
from collections import deque
from pathlib import Path
from unittest.mock import MagicMock, patch

from PIL import Image, ImageDraw, ImageFont

from loottrack.ocr import OCREngine
from loottrack.ocr.engine import normalize_workers, select_workers, split_bands
from loottrack.paths import TESSERACT_DIR, find_tesseract

ROOT = Path(__file__).resolve().parent.parent
DEBUG_CAPTURE = ROOT / "debug_capture.png"
HAS_TESSERACT = bool(find_tesseract())
HAS_LIB = (
    HAS_TESSERACT
    and (TESSERACT_DIR / "libtesseract-5.dll").is_file()
    and (TESSERACT_DIR / "tessdata" / "rus.traineddata").is_file()
    and (TESSERACT_DIR / "tessdata" / "eng.traineddata").is_file()
)


class SplitBandsTests(unittest.TestCase):
    def test_small_image_is_single_band(self):
        image = Image.new("L", (120, 30), 255)
        self.assertEqual(split_bands(image, 5), [(0, 30)])

    def test_solid_image_falls_back_to_single_band(self):
        image = Image.new("L", (300, 240), 0)
        self.assertEqual(split_bands(image, 5), [(0, 240)])

    def test_cuts_only_on_blank_rows(self):
        image = Image.new("L", (400, 220), 255)
        draw = ImageDraw.Draw(image)
        for top in (20, 80, 140, 190):
            draw.rectangle((10, top, 390, top + 18), fill=0)
        bands = split_bands(image, 3)
        self.assertGreaterEqual(len(bands), 2)
        self.assertEqual(bands[0][0], 0)
        self.assertEqual(bands[-1][1], 220)
        for (y0, y1), (next_y0, _) in zip(bands, bands[1:]):
            self.assertEqual(y1, next_y0, "полосы должны покрывать кадр без пропусков")
        for y0, y1 in bands:
            self.assertGreater(y1 - y0, 0)
            # Стыки полос не пересекают чёрные строки текста.
            if y0 > 0:
                strip = image.crop((0, y0 - 1, 400, y0 + 2))
                self.assertEqual(strip.getextrema(), (255, 255))


@unittest.skipUnless(HAS_TESSERACT, "Tesseract не установлен")
class FallbackTests(unittest.TestCase):
    def test_backend_error_switches_to_pytesseract(self):
        engine = OCREngine()
        real_backend = engine._backend
        fake = MagicMock()
        fake.recognize_chat.side_effect = RuntimeError("ffi failed")
        engine._backend = fake
        image = Image.new("RGB", (64, 40), (10, 10, 10))
        with patch("loottrack.ocr.engine.pytesseract.image_to_string", return_value="14:00:00 Получен предмет: Тест") as call:
            lines = engine.read_chat_lines(image)
        try:
            self.assertEqual(lines, ["14:00:00 Получен предмет: Тест"])
            call.assert_called_once()
            self.assertIsNone(engine._backend, "после ошибки FFI остаётся fallback")
            self.assertEqual(engine.failures, 0)
        finally:
            engine._backend = real_backend
            engine.close()

    def test_failed_fallback_counts_failure(self):
        engine = OCREngine()
        real_backend = engine._backend
        fake = MagicMock()
        fake.recognize_chat.side_effect = RuntimeError("ffi failed")
        engine._backend = fake
        image = Image.new("RGB", (64, 40), (10, 10, 10))
        before = engine.failures
        with patch("loottrack.ocr.engine.pytesseract.image_to_string", side_effect=RuntimeError("no tesseract")):
            lines = engine.read_chat_lines(image)
        try:
            self.assertEqual(lines, [])
            self.assertEqual(engine.failures, before + 1)
        finally:
            engine._backend = real_backend
            engine.close()


class WorkerSettingTests(unittest.TestCase):
    def test_normalize_accepts_auto_and_range(self):
        self.assertEqual(normalize_workers("auto"), "auto")
        self.assertEqual(normalize_workers(" AUTO "), "auto")
        self.assertEqual(normalize_workers("3"), 3)
        self.assertEqual(normalize_workers(1), 1)
        self.assertEqual(normalize_workers(5), 5)

    def test_invalid_setting_falls_back_to_auto(self):
        with patch("loottrack.ocr.engine.log.warning") as warning:
            for bad in (0, 6, -1, "abc", True, None):
                self.assertEqual(normalize_workers(bad), "auto")
        self.assertEqual(warning.call_count, 6)

    def test_select_workers_fixed(self):
        self.assertEqual(select_workers(3, 1, 5, 500, 10)[0], 3)
        self.assertEqual(select_workers(1, 1, 5, 500, 10)[0], 1)

    def test_select_workers_slow_and_drops(self):
        target, reason = select_workers("auto", 1, 5, 230, 0)
        self.assertEqual(target, 5)
        self.assertIn("медленно", reason)
        target, reason = select_workers("auto", 1, 4, 65, 3)
        self.assertEqual(target, 4)
        self.assertIn("дропы", reason)
        self.assertEqual(select_workers("auto", 1, 5, 65, 2), (1, ""))
        self.assertEqual(select_workers("auto", 1, 1, 500, 10), (1, ""))

    def test_select_workers_threshold_boundaries(self):
        self.assertEqual(select_workers("auto", 1, 5, 100, 2), (1, ""))
        self.assertEqual(select_workers("auto", 1, 5, 101, 0)[0], 5)
        self.assertEqual(select_workers("auto", 1, 5, 65, 3)[0], 5)
        self.assertIn("дропы 3/5", select_workers("auto", 1, 5, 65, 3)[1])


def _dummy_auto_engine(workers: int = 5) -> OCREngine:
    """OCREngine без реального OCR — для изолированных тестов политики."""
    engine = OCREngine.__new__(OCREngine)
    engine._auto = True
    engine.workers_setting = "auto"
    engine._backend = MagicMock()
    engine._backend.workers = workers
    engine._last_chat_ms = 0
    engine._last_boost = 0.0
    engine._drop_times = deque(maxlen=256)
    engine._drops_lock = threading.Lock()
    return engine


class AutoPolicyUnitTests(unittest.TestCase):
    def test_maintain_cooldown_boundary_uses_last_boost_only(self):
        engine = _dummy_auto_engine(5)
        engine._last_boost = 100.0
        with patch("loottrack.ocr.engine.log.info") as info:
            engine.maintain(now=159.9)
            engine._backend.resize.assert_not_called()
            engine.maintain(now=160.0)
        engine._backend.resize.assert_called_once_with(1)
        self.assertTrue(any("60" in str(c) or "без повышающих" in str(c) for c in info.call_args_list))

    def test_fast_active_chat_without_boost_still_shrinks(self):
        engine = _dummy_auto_engine(5)
        engine._last_boost = 100.0
        engine._last_chat_ms = 65  # быстрый кадр — не повышающий сигнал
        with patch("loottrack.ocr.engine.log.info"):
            engine.maintain(now=161.0)
        engine._backend.resize.assert_called_once_with(1)

    def test_note_drops_window_and_threshold(self):
        engine = _dummy_auto_engine(1)
        with patch("loottrack.ocr.engine.time.monotonic", return_value=0.0):
            engine.note_drops(2)
        self.assertEqual(engine._recent_drops(4.9), 2)
        with patch("loottrack.ocr.engine.time.monotonic", return_value=4.9):
            engine.note_drops(1)
        self.assertEqual(engine._recent_drops(4.9), 3)
        self.assertEqual(engine._recent_drops(5.0), 3)
        self.assertEqual(engine._recent_drops(5.1), 1)

    def test_apply_auto_workers_boost_sets_last_boost(self):
        engine = _dummy_auto_engine(1)
        engine._last_chat_ms = 250
        with patch("loottrack.ocr.engine.log.info"):
            engine._apply_auto_workers(5, 100.0)
        engine._backend.resize.assert_called_once_with(5)
        self.assertEqual(engine._last_boost, 100.0)


@unittest.skipUnless(HAS_LIB and DEBUG_CAPTURE.exists(), "нет libtesseract или реального кропа чата")
class AutoWorkersTests(unittest.TestCase):
    def test_auto_starts_with_one_and_grows_then_shrinks(self):
        engine = OCREngine(workers="auto")
        try:
            self.assertEqual(engine.current_workers, 1)
            image = Image.open(DEBUG_CAPTURE).convert("RGB")
            engine.read_chat_lines(image)
            engine.note_drops(3)
            lines = engine.read_chat_lines(image)
            self.assertGreater(engine.current_workers, 1)
            self.assertGreaterEqual(len(lines), 10)
            engine._last_boost -= 61.0
            engine.maintain()
            self.assertEqual(engine.current_workers, 1)
        finally:
            engine.close()

    def test_fixed_workers_do_not_change(self):
        engine = OCREngine(workers=2)
        try:
            self.assertEqual(engine.current_workers, 2)
            engine._apply_auto_workers(5, 0.0)
            engine.maintain(now=10000.0)
            self.assertEqual(engine.current_workers, 2)
        finally:
            engine.close()


@unittest.skipUnless(HAS_LIB and DEBUG_CAPTURE.exists(), "нет libtesseract или реального кропа чата")
class PersistentOCRTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.engine = OCREngine(workers=5)
        if cls.engine._backend is None:
            raise unittest.SkipTest(f"постоянный OCR не поднялся: {cls.engine._backend_error}")
        cls.image = Image.open(DEBUG_CAPTURE).convert("RGB")

    @classmethod
    def tearDownClass(cls):
        cls.engine.close()

    def test_chat_does_not_spawn_tesseract_process(self):
        before = self.engine.runs
        with patch("loottrack.ocr.engine.pytesseract.image_to_string", side_effect=AssertionError("запуск tesseract.exe недопустим")):
            lines = self.engine.read_chat_lines(self.image)
        self.assertGreater(self.engine.runs, before)
        self.assertGreaterEqual(len(lines), 10)
        self.assertGreater(self.engine.last_ms, 0)
        self.assertEqual(self.engine.failures, 0)
        joined = "\n".join(lines)
        self.assertIn("Белый песок", joined)
        self.assertIn("Клешня краба", joined)
        self.assertIn("Закрытая раковина", joined)
        self.assertIn("Поднято 452 золота", joined)
        self.assertIn("Получен предмет", joined)

    def test_chat_keeps_item_and_gold_line_count(self):
        lines = self.engine.read_chat_lines(self.image)
        items = [line for line in lines if "олучен предмет" in line]
        gold = [line for line in lines if "однято" in line]
        self.assertGreaterEqual(len(items), 11)
        self.assertEqual(len(gold), 1)
        self.assertIn("452", gold[0])

    def test_location_line_via_persistent_backend(self):
        image = Image.new("RGB", (360, 48), (18, 20, 24))
        draw = ImageDraw.Draw(image)
        try:
            font = ImageFont.truetype(r"C:\Windows\Fonts\arial.ttf", 22)
        except OSError:
            self.skipTest("нет системного шрифта для синтетической локации")
        draw.text((14, 11), "Пещеры голбинов", font=font, fill=(235, 232, 224))
        with patch("loottrack.ocr.engine.pytesseract.image_to_string", side_effect=AssertionError("запуск tesseract.exe недопустим")):
            value = self.engine.read_line(image)
        self.assertIsNotNone(value)
        self.assertIn("Пещеры", value)
        self.assertIn("голбинов", value)


if __name__ == "__main__":
    unittest.main()
