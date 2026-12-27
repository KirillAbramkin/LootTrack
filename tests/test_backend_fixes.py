"""Тесты оптимизации бекенда (волны 1+2): правки из анализа 2026-12-12."""

from __future__ import annotations

import inspect
import json
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import MagicMock

from PIL import Image

from loottrack.alerts import AlertBook
from loottrack.alerts.audio import AudioPlayer
from loottrack.capture.grabber import ScreenGrabber
from loottrack.capture.window import GameWindow
from loottrack.commands import CommandRouter
from loottrack.config import DEFAULTS, Settings
from loottrack.data import PriceBook, SessionStore
from loottrack.domain.stats import SessionStats
from loottrack.engine import Engine
from loottrack.jsonio import write_json
from loottrack.models import LocationStat, Region, StatsSnapshot
from loottrack import protocol


class FakeCapture:
    window_title = "LootTrackTest"

    def resolve(self, name, size):
        return Region(0, 0, 16, 16)


class FakeAudio:
    def __init__(self):
        self.played = []

    def play(self, path):
        self.played.append(path)


class ConfigDefaultsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.tmp.cleanup()

    def test_ghost_settings_have_defaults(self):
        # B-14: настройки, которые читает движок, обязаны быть в DEFAULTS.
        self.assertEqual(DEFAULTS["engine"]["ocr_min_gap"], 1.0)
        self.assertEqual(DEFAULTS["engine"]["force_silence"], 4)

    def test_trace_default_is_single_source(self):
        # B-15: единый дефолт трассировки; headless больше не имеет своего.
        self.assertTrue(DEFAULTS["trace"]["ocr"])
        settings = Settings(Path(self.tmp.name) / "settings.json")
        self.assertTrue(settings.get("trace.ocr"))
        headless_source = inspect.getsource(inspect.getmodule(__import__("loottrack.headless", fromlist=["run"])))
        self.assertNotIn('trace.ocr", False', headless_source)

    def test_get_documented_none_behaviour(self):
        # B-30: явный null в файле ведёт себя как «не задано» (задокументировано).
        settings = Settings(Path(self.tmp.name) / "settings.json")
        settings.set("engine.interval", None)
        self.assertEqual(settings.get("engine.interval", 0.25), 0.25)


class AudioVolumeCacheTests(unittest.TestCase):
    def test_set_volume_updates_cached_sounds(self):
        # B-16: кэшированные звуки обязаны получить новую громкость.
        class FakeSound:
            def __init__(self):
                self.volume = None

            def set_volume(self, value):
                self.volume = value

        player = AudioPlayer(volume=0.5)
        player.backend = "pygame"
        sound = FakeSound()
        player._cache["x.wav"] = sound
        player.set_volume(0.25)
        self.assertEqual(sound.volume, 0.25)


class SessionContainmentTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = SessionStore(Path(self.tmp.name) / "sessions")

    def tearDown(self):
        self.tmp.cleanup()

    def test_load_session_inside_directory(self):
        inside = self.store.dir / "session_x.json"
        inside.write_text(json.dumps({"a": 1}), encoding="utf-8")
        self.assertEqual(self.store.load_session("session_x.json"), {"a": 1})

    def test_load_session_rejects_traversal(self):
        # B-18: путь вне каталога сессий отбраковывается.
        (Path(self.tmp.name) / "outside.json").write_text("{}", encoding="utf-8")
        self.assertIsNone(self.store.load_session("../outside.json"))
        self.assertIsNone(self.store.load_session("history.json"))
        self.assertIsNone(self.store.load_session("no_such.json"))


class DeadWindowTests(unittest.TestCase):
    def test_dead_hwnd_is_not_reported_as_found(self):
        # B-03: мёртвый hwnd в окне ретрая не считаем найденным окном.
        window = GameWindow("ЗаведомоНикакогоОкна")
        window.hwnd = 999999
        window._last_search = time.monotonic()
        self.assertFalse(window.find())


class GrabberFailedResetTests(unittest.TestCase):
    def test_successful_grab_resets_failed(self):
        # B-02: единственный сбой не должен держать backoff навсегда.
        grabber = ScreenGrabber()
        grabber.failed = True
        try:
            image = grabber.grab(0, 0, 8, 8)
            self.assertIsNotNone(image)
            self.assertFalse(grabber.failed)
        finally:
            grabber.close()


class EngineStopTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.settings = Settings(root / "settings.json")
        self.book = PriceBook(root / "prices.json", root / "aliases.json")
        self.store = SessionStore(root / "sessions")
        self.engine = Engine(
            settings=self.settings,
            capture=FakeCapture(),
            book=self.book,
            stats=SessionStats(),
            store=self.store,
            alerts=AlertBook(self.settings),
            audio=FakeAudio(),
            ocr=MagicMock(),
            outbox=__import__("queue").Queue(),
        )

    def tearDown(self):
        self.tmp.cleanup()

    def test_stop_has_no_dead_parameter(self):
        # B-01: мёртвый параметр save удалён из контракта.
        with self.assertRaises(TypeError):
            self.engine.stop(save=True)


class ForceSilenceTests(unittest.TestCase):
    """B-22: force-OCR выключается на стабильной картинке."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.settings = Settings(root / "settings.json")
        self.book = PriceBook(root / "prices.json", root / "aliases.json")
        self.store = SessionStore(root / "sessions")
        self.ocr = MagicMock()
        self.ocr.read_chat_lines.return_value = []
        self.ocr.read_line.return_value = None
        self.engine = Engine(
            settings=self.settings,
            capture=FakeCapture(),
            book=self.book,
            stats=SessionStats(),
            store=self.store,
            alerts=AlertBook(self.settings),
            audio=FakeAudio(),
            ocr=self.ocr,
            outbox=__import__("queue").Queue(),
        )
        engine = self.engine
        engine.window.find = lambda force=False: True
        engine.window.is_minimized = lambda: False
        engine.window.client_size = lambda: (800, 600)
        engine.window.client_origin = lambda: (0, 0)
        engine.grabber.grab_region = lambda region, origin: Image.new("RGB", (16, 16), (10, 20, 30))
        # Локацию и автосейв в этих тестах не трогаем.
        engine._last_loc_scan = time.monotonic()
        engine._last_save = time.monotonic()
        # Детектор уже «запомнил» картинку: дальше changes == False.
        engine._chat_detector.changed(engine.grabber.grab_region(None, None))
        self.image = engine.grabber.grab_region(None, None)

    def tearDown(self):
        self.tmp.cleanup()

    def _force_cycle(self):
        # Цикл с прошлым OCR через 10 секунд: force-порой (6с) и settled-порой.
        self.engine._last_ocr = time.monotonic() - 10.0
        self.engine._cycle(True)

    def test_force_ocr_suppressed_on_stable_image(self):
        self.engine._silent_streak = 4  # дефолтный force_silence
        self._force_cycle()
        self.ocr.read_chat_lines.assert_not_called()
        self.assertEqual(self.engine._silent_streak, 5)

    def test_force_ocr_fires_while_streak_below_limit(self):
        self.engine._silent_streak = 3
        self._force_cycle()
        self.ocr.read_chat_lines.assert_called_once()
        self.assertEqual(self.engine._silent_streak, 0)

    def test_force_silence_zero_restores_old_behaviour(self):
        self.settings.set("engine.force_silence", 0)
        self.engine._silent_streak = 4
        self._force_cycle()
        self.ocr.read_chat_lines.assert_called_once()

    def test_changed_image_restarts_ocr(self):
        self.engine._silent_streak = 9
        self.image = Image.new("RGB", (16, 16), (200, 10, 10))
        self.engine.grabber.grab_region = lambda region, origin: self.image
        self._force_cycle()
        self.ocr.read_chat_lines.assert_called_once()
        self.assertEqual(self.engine._silent_streak, 0)


class OcrMetricsTests(unittest.TestCase):
    def test_metrics_present(self):
        # B-24: метрики OCR уезжают в протокол.
        ocr = MagicMock()
        ocr.runs = 5
        ocr.failures = 1
        ocr.last_ms = 42
        ocr.lag_seconds = lambda: 7
        self.assertEqual(
            protocol.ocr_metrics(ocr),
            {"runs": 5, "failures": 1, "last_ms": 42, "lag": 7},
        )

    def test_metrics_absent_is_none(self):
        self.assertIsNone(protocol.ocr_metrics(object()))

    def test_stats_message_includes_ocr_only_when_present(self):
        snapshot = StatsSnapshot()
        plain = protocol.stats_message(snapshot)
        self.assertNotIn("ocr", plain)
        with_ocr = protocol.stats_message(snapshot, ocr={"runs": 1, "failures": 0, "last_ms": 2})
        self.assertEqual(with_ocr["ocr"], {"runs": 1, "failures": 0, "last_ms": 2})


class EternalLocationsTests(unittest.TestCase):
    """B-27: локации не теряются при обрезке истории до 500 записей."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name) / "sessions"
        self.store = SessionStore(self.dir)

    def tearDown(self):
        self.tmp.cleanup()

    def _snapshot(self, location):
        return StatsSnapshot(
            location=location,
            location_stats=(LocationStat(location, 1, 2, 3, 4, 5, True),),
        )

    def test_locations_survive_history_trim(self):
        self.store.save(self._snapshot("Тёмные катакомбы"), [])
        # История «постарела»: заменяем её на обрезанную без старых локаций.
        trimmed = [
            {"file": f"session_{i}.json", "date": "2026-01-01 00:00", "location": "Поле"}
            for i in range(600)
        ]
        write_json(self.store.history_path, trimmed)
        other = SessionStore(self.dir)
        self.assertIn("Тёмные катакомбы", other.known_locations())
        self.assertIn("Поле", other.known_locations())

    def test_history_fallback_without_file(self):
        write_json(self.store.history_path, [{"file": "a.json", "location": "Забытые земли"}])
        other = SessionStore(self.dir)
        self.assertFalse(other.locations_path.exists())
        self.assertIn("Забытые земли", other.known_locations())

    def test_remember_skips_unknown_and_duplicates(self):
        self.store.save(self._snapshot("Неизвестно"), [])
        self.assertFalse(self.store.locations_path.exists())
        self.store.save(self._snapshot("Рудник"), [])
        first = self.store.locations_path.read_text(encoding="utf-8")
        self.store.save(self._snapshot("Рудник"), [])
        self.assertEqual(first, self.store.locations_path.read_text(encoding="utf-8"))


class WindowPickTests(unittest.TestCase):
    """B-04: точное совпадение заголовка побеждает частичное."""

    def test_exact_title_beats_launcher(self):
        window = GameWindow("Royal Quest")
        picked = window._pick([(1, "Royal Quest Launcher"), (2, "Royal Quest")])
        self.assertEqual(picked, 2)

    def test_case_insensitive_exact(self):
        window = GameWindow("royal quest")
        picked = window._pick([(1, "ROYAL QUEST"), (2, "Royal Quest Launcher")])
        self.assertEqual(picked, 1)

    def test_without_exact_takes_first(self):
        window = GameWindow("Royal Quest")
        picked = window._pick([(7, "Royal Quest Launcher"), (8, "RQ Launcher")])
        self.assertEqual(picked, 7)


class JsonBomTests(unittest.TestCase):
    def test_read_json_tolerates_bom(self):
        # Файл, сохранённый Блокнотом/PowerShell, не должен считаться битым.
        from loottrack.jsonio import read_json, write_json

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "settings.json"
            path.write_bytes(b"\xef\xbb\xbf" + b'{"a": 1}')
            self.assertEqual(read_json(path, None), {"a": 1})
            self.assertTrue(path.exists())
            self.assertFalse(path.with_suffix(".json.broken").exists())

            plain = Path(tmp) / "plain.json"
            write_json(plain, {"b": 2})
            self.assertFalse(plain.read_bytes().startswith(b"\xef\xbb\xbf"))


class ResetSessionTests(unittest.TestCase):
    """reset = сохранить текущую сессию и начать новую, а не потерять данные."""

    def setUp(self):
        import queue

        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.settings = Settings(root / "settings.json")
        self.book = PriceBook(root / "prices.json", root / "aliases.json")
        self.store = SessionStore(root / "sessions")
        self.outbox = queue.Queue()
        self.engine = Engine(
            settings=self.settings,
            capture=FakeCapture(),
            book=self.book,
            stats=SessionStats(),
            store=self.store,
            alerts=AlertBook(self.settings),
            audio=FakeAudio(),
            ocr=MagicMock(),
            outbox=self.outbox,
        )

    def tearDown(self):
        self.tmp.cleanup()

    def test_reset_saves_old_session_and_starts_new(self):
        from loottrack.models import GoldEvent

        self.engine.stats.apply(GoldEvent(1000, "12:00:00", "Неизвестно"))
        first_file = self.store.current_file
        self.engine._apply_command("reset", (), None, None)
        self.assertTrue(first_file.exists(), "старая сессия должна быть сохранена")
        self.assertNotEqual(self.store.current_file, first_file)
        self.assertEqual(self.engine.stats.total, 0)
        self.assertFalse(self.store.current_file.exists(), "новая сессия пишется при первом сохранении")

    def test_reset_while_paused_keeps_new_session_paused(self):
        from unittest.mock import patch

        with patch("loottrack.domain.stats.time.monotonic") as clock:
            clock.return_value = 100.0
            self.engine.pause()
            clock.return_value = 110.0
            self.engine._apply_command("reset", (), None, None)
            clock.return_value = 140.0
            self.assertEqual(self.engine.stats.elapsed, 0)
            self.engine.resume()
            clock.return_value = 147.0
            self.assertEqual(self.engine.stats.elapsed, 7)

    def test_maintain_runs_while_paused(self):
        self.engine.ocr = MagicMock()
        called = threading.Event()
        self.engine.ocr.maintain.side_effect = lambda: called.set()
        self.engine._paused_flag.set()
        thread = threading.Thread(target=self.engine.run, daemon=True)
        thread.start()
        try:
            self.assertTrue(called.wait(2.0), "maintain должен вызываться и на паузе")
        finally:
            self.engine.stop()
            thread.join(timeout=3.0)
        self.assertFalse(thread.is_alive())
        self.engine.ocr.read_chat_lines.assert_not_called()

    def test_process_chat_reports_drops_to_ocr(self):
        self.engine.ocr = MagicMock()
        line = f"{time.strftime('%H:%M:%S')} Поднято 100 золота"
        self.engine.ocr.read_chat_lines.return_value = [line]
        image = Image.new("RGB", (16, 16))
        self.engine._process_chat(image, prime=False)
        self.engine.ocr.note_drops.assert_called_once_with(1)
        self.engine.ocr.note_drops.reset_mock()
        self.engine._process_chat(image, prime=True)
        self.engine.ocr.note_drops.assert_not_called()


class SessionDeletionTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name) / "sessions"
        self.store = SessionStore(self.dir)

    def tearDown(self):
        self.tmp.cleanup()

    def _snapshot(self, location="Пещеры"):
        return StatsSnapshot(
            location=location,
            location_stats=(LocationStat(location, 1, 2, 3, 4, 5, True),),
        )

    def test_delete_session_removes_file_and_history(self):
        self.store.save(self._snapshot(), [])
        name = self.store.current_file.name
        self.assertTrue(self.store.current_file.exists())
        self.assertTrue(self.store.delete_session(name))
        self.assertFalse((self.dir / name).exists())
        self.assertFalse(any(e.get("file") == name for e in self.store.history()))

    def test_delete_session_rejects_traversal(self):
        self.assertFalse(self.store.delete_session("../outside.json"))
        self.assertFalse(self.store.delete_session("history.json"))

    def test_clear_history_removes_files(self):
        self.store.save(self._snapshot(), [])
        self.store.save(self._snapshot(), [])
        removed = self.store.clear_history()
        self.assertGreaterEqual(removed, 1)
        self.assertEqual(list(self.dir.glob("session_*.json")), [])
        self.assertEqual(self.store.history(), [])


class SessionCommandsTests(unittest.TestCase):
    """Удаление сессий через роутер: истории и файлы чистятся."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.settings = Settings(root / "settings.json")
        self.book = PriceBook(root / "prices.json", root / "aliases.json")
        self.store = SessionStore(root / "sessions")
        self.router = CommandRouter(
            settings=self.settings,
            book=self.book,
            stats=SessionStats(),
            store=self.store,
            capture=FakeCapture(),
            alerts=AlertBook(self.settings),
            audio=FakeAudio(),
        )

    def tearDown(self):
        self.tmp.cleanup()

    def test_delete_session_command(self):
        self.store.save(StatsSnapshot(), [])
        current = self.store.current_file.name
        result = self.router.apply("delete_session", {"file": current})
        self.assertTrue(result["reset"])
        self.assertFalse((self.store.dir / current).exists())
        self.assertNotEqual(self.store.current_file.name, current)

    def test_analytics_uses_historical_item_prices(self):
        from loottrack.domain.stats import SessionStats
        from loottrack.models import ItemEvent

        stats = SessionStats()
        stats.apply(
            ItemEvent(
                name="Карта Борозубки",
                raw_name="Карта Борозубки",
                quantity=1,
                unit_price=1_600_000,
                total=1_600_000,
                time="12:00:00",
                location="Пещеры",
            )
        )
        self.store.save(stats.snapshot(), list(stats.event_log))
        # Меняем цену в базе: история не должна пересчитаться.
        self.book.add("Карта Борозубки", 2470)
        data = self.router.apply("get_analytics", {"days": 0})
        row = next(item for item in data["items"] if item[0] == "Карта Борозубки")
        self.assertEqual(row[2], 1_600_000)

    def test_clear_history_command(self):
        self.store.save(StatsSnapshot(), [])
        result = self.router.apply("clear_history", {})
        self.assertGreaterEqual(result["removed"], 1)
        self.assertEqual(list(self.store.dir.glob("session_*.json")), [])
        self.assertEqual(self.store.history(), [])
        self.assertFalse(self.store.current_file.exists())


if __name__ == "__main__":
    unittest.main()