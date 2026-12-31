<!-- LootTrack audit bundle: ЧАСТЬ 13 из 15. Не отвечай, пока не получишь все части и промт. -->


===== FILE: tests/test_backend_fixes.py (514 lines, 21216 bytes) =====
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
===== END FILE: tests/test_backend_fixes.py =====


===== FILE: tests/test_capture_config.py (117 lines, 4438 bytes) =====
import unittest

from loottrack.models import Region

from .base import TempDirCase

try:
    from loottrack.capture.config import CaptureConfig

    IMPORTS_OK = True
except ImportError:
    IMPORTS_OK = False


@unittest.skipUnless(IMPORTS_OK, "нужны pywin32 и Pillow")
class CaptureConfigTests(TempDirCase, unittest.TestCase):
    def make(self, data=None) -> CaptureConfig:
        path = self.tmp / "config.json"
        if data is not None:
            import json

            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return CaptureConfig(path=path)

    def test_defaults(self):
        config = self.make()
        self.assertEqual(config.window_title, "Royal Quest")
        self.assertIsNone(config.chat)
        self.assertFalse(config.has_chat)
        self.assertEqual(config.calibrated_size, (0, 0))

    def test_plain_list_region(self):
        config = self.make({"regions": {"chat": [10, 20, 300, 120]}})
        self.assertEqual(config.chat, Region(10, 20, 300, 120))

    def test_dict_region_ignored(self):
        config = self.make({"regions": {"chat": {"rect": "мусор"}}})
        self.assertIsNone(config.chat)

    def test_set_region_writes_size(self):
        config = self.make()
        config.set_region("chat", Region(10, 20, 300, 120), (1920, 1080))
        self.assertEqual(config.calibrated_size, (1920, 1080))
        reloaded = self.make()
        self.assertEqual(reloaded.chat, Region(10, 20, 300, 120))

    def test_resolve_without_calibration(self):
        config = self.make({"regions": {"chat": [10, 20, 300, 120]}})
        self.assertEqual(config.resolve("chat", (3840, 2160)), Region(10, 20, 300, 120))

    def test_resolve_scales_to_current_window(self):
        config = self.make(
            {
                "game": {"client_size": [1920, 1080]},
                "regions": {"chat": {"rect": [960, 540, 1910, 1070], "client_size": [1920, 1080]}},
            }
        )
        scaled = config.resolve("chat", (3840, 2160))
        self.assertEqual(scaled, Region(1920, 1080, 3820, 2140))

    def test_resolve_same_size(self):
        region = Region(1, 2, 300, 400)
        config = self.make(
            {
                "game": {"client_size": [1920, 1080]},
                "regions": {"chat": region.as_list()},
            }
        )
        self.assertEqual(config.resolve("chat", (1920, 1080)), region)

    def test_window_title_migrated(self):
        config = self.make({"game": {"window_title": "Royal Quest HD"}})
        self.assertEqual(config.window_title, "Royal Quest HD")

    def test_reload_picks_up_file_changes(self):
        config = self.make()
        self.assertIsNone(config.chat)
        self.write_json("config.json", {"regions": {"chat": [5, 6, 300, 200]}})
        config.reload()
        self.assertEqual(config.chat, Region(5, 6, 300, 200))

    def test_invalid_rect_falls_back_to_none(self):
        config = self.make({"regions": {"chat": [0, 0, 3, 3]}})
        self.assertIsNone(config.chat)

    def test_exp_region_default_and_migration(self):
        config = self.make()
        self.assertIsNone(config.exp)
        old = self.make({"regions": {"chat": [10, 20, 300, 120]}})
        self.assertIsNone(old.exp)
        self.assertEqual(old.chat, Region(10, 20, 300, 120))

    def test_set_regions_writes_exp_and_keeps_optional(self):
        config = self.make()
        ok = config.set_regions(
            Region(10, 20, 300, 120),
            Region(400, 5, 800, 40),
            Region(10, 500, 600, 900),
            (1920, 1080),
        )
        self.assertTrue(ok)
        reloaded = self.make()
        self.assertEqual(reloaded.chat, Region(10, 20, 300, 120))
        self.assertEqual(reloaded.location, Region(400, 5, 800, 40))
        self.assertEqual(reloaded.exp, Region(10, 500, 600, 900))
        # Пропуск области опыта сохраняет null, не ломая чат и локацию.
        ok = config.set_regions(
            Region(10, 20, 300, 120), Region(400, 5, 800, 40), None, (1920, 1080)
        )
        self.assertTrue(ok)
        reloaded = self.make()
        self.assertIsNone(reloaded.exp)
        self.assertEqual(reloaded.location, Region(400, 5, 800, 40))


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_capture_config.py =====


===== FILE: tests/test_cards.py (98 lines, 4165 bytes) =====
"""Карты: знаки, цена знака и явное переопределение цены."""

import sqlite3
import unittest
from pathlib import Path

from loottrack.data.cards import CardBook
from loottrack.data.prices import PriceBook
from loottrack.domain.parser import ChatParser

from .base import TempDirCase


class CardTests(TempDirCase, unittest.TestCase):
    def make_cards(self) -> CardBook:
        path = self.tmp / "cards.db"
        con = sqlite3.connect(path)
        try:
            con.execute("create table cards(name text primary key, signs integer)")
            con.execute("insert into cards values(?, ?)", ("Карта Денгура", 190))
            con.execute("insert into cards values(?, ?)", ("Карта Воко", 190))
            con.execute("insert into cards values(?, ?)", ("Карта Скорпиона", 30))
            con.execute("insert into cards values(?, ?)", ("Карта Пустая", 0))
            con.commit()
        finally:
            con.close()
        return CardBook(path)

    def test_lookup_and_search(self):
        cards = self.make_cards()
        self.assertEqual(cards.lookup("карта денгура"), ("Карта Денгура", 190))
        self.assertIsNone(cards.lookup("нет такой"))
        self.assertEqual(cards.lookup("Карта Пустая"), ("Карта Пустая", 0))
        self.assertEqual(len(cards.search("денгур")), 1)

    def test_card_price_and_override(self):
        cards = self.make_cards()
        book = PriceBook(
            self.tmp / "prices.json",
            self.tmp / "aliases.json",
            cards=cards,
            sign_price=50_000,
        )
        self.assertEqual(book.price_of("Карта Денгура"), 190 * 50_000)
        book.add("Карта Денгура", 12_000_000)
        self.assertEqual(book.price_of("Карта Денгура"), 12_000_000)
        lower = book.add("Карта Денгура", 1_000_000)
        self.assertEqual(lower.price, 190 * 50_000)
        self.assertEqual(book.price_of("Карта Денгура"), 190 * 50_000)
        book.sign_price = 100_000
        self.assertEqual(book.price_of("Карта Денгура"), 190 * 100_000)
        empty = book.add("Карта Пустая", 100)
        self.assertEqual(empty.price, 0)
        self.assertIsNone(book.price_of("Карта Пустая"))

    def test_card_parses_with_price(self):
        cards = self.make_cards()
        book = PriceBook(
            self.tmp / "prices.json",
            self.tmp / "aliases.json",
            cards=cards,
            sign_price=50_000,
        )
        events = ChatParser(book).parse_frame(
            ["00:35:00 Получен предмет: Карта Скорпиона"], "Эндинополис"
        )
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].name, "Карта Скорпиона")
        self.assertEqual(events[0].unit_price, 30 * 50_000)
        self.assertEqual(events[0].total, 30 * 50_000)

    def test_existing_item_price_not_changed(self):
        cards = self.make_cards()
        book = PriceBook(
            self.write_json("prices.json", {"Морион": 9900}),
            self.tmp / "aliases.json",
            cards=cards,
            sign_price=50_000,
        )
        self.assertEqual(book.price_of("Морион"), 9900)
        self.assertEqual(book.resolve("Морион").price, 9900)

    def test_import_sqlite(self):
        source = self.tmp / "source.db"
        con = sqlite3.connect(source)
        try:
            con.execute("create table cards(name text primary key, signs integer)")
            con.execute("insert into cards values('Карта Воко', 180)")
            con.commit()
        finally:
            con.close()
        cards = CardBook(self.tmp / "cards.db")
        self.assertEqual(cards.import_sqlite(source), 1)
        self.assertEqual(cards.lookup("Карта Воко"), ("Карта Воко", 180))


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_cards.py =====


===== FILE: tests/test_categories.py (79 lines, 3038 bytes) =====
"""Категории предметов в снимке статистики."""

import sqlite3
import unittest

from loottrack.data.types import TypeBook
from loottrack.domain.stats import SessionStats
from loottrack.models import GoldEvent, ItemEvent

from .base import TempDirCase


def item(name, price, qty=1):
    return ItemEvent(
        name=name,
        raw_name=name,
        quantity=qty,
        unit_price=price,
        total=price * qty,
        time="12:00:00",
        location="Тест",
    )


class CategoryTests(TempDirCase, unittest.TestCase):
    def make_types(self):
        path = self.tmp / "cards.db"
        con = sqlite3.connect(path)
        try:
            con.execute(
                "create table item_types(name text primary key, type text, subtype text)"
            )
            con.executemany(
                "insert into item_types values(?, ?, ?)",
                [
                    ("Руда", "Ресурс", None),
                    ("Меч", "Оружие", "Меч"),
                    ("Броня", "Экипировка", "Доспех"),
                    ("Зелье", "Расходник", "Зелье"),
                    ("Карта Скорпиона", "Карта", "Карты монстров"),
                    ("Белая глина", "Трофей", None),
                    ("Клешня краба", "Трофей", None),
                    ("Лён", "Трофей", "Предметы для ремесла"),
                ],
            )
            con.commit()
        finally:
            con.close()
        return TypeBook(path)

    def test_category_totals(self):
        stats = SessionStats(self.make_types())
        stats.apply(item("Руда", 10, 2))
        stats.apply(item("Меч", 100))
        stats.apply(item("Броня", 200))
        stats.apply(item("Зелье", 30))
        stats.apply(item("Белая глина", 70))
        stats.apply(item("Клешня краба", 68))
        stats.apply(item("Лён", 10))
        snap = stats.snapshot()
        self.assertEqual(snap.categories["Ресурс"], 20 + 10)
        self.assertEqual(snap.categories["Оружие"], 100)
        self.assertEqual(snap.categories["Экипировка"], 200)
        self.assertEqual(snap.categories["Расходник"], 30)
        self.assertEqual(snap.categories["Трофей"], 68 + 70)

    def test_unknown_item_has_zero_value(self):
        stats = SessionStats(self.make_types())
        stats.apply(item("Карта Скорпиона", 1_500_000))
        stats.apply(GoldEvent(500, "12:00:01", "Тест"))
        stats.apply(item("Руда", 10, 2))
        snap = stats.snapshot()
        self.assertEqual(snap.categories["Карта"], 1_500_000)
        self.assertEqual(snap.categories["Ресурс"], 20)
        self.assertNotIn("Золото", snap.categories)


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_categories.py =====


===== FILE: tests/test_commands.py (332 lines, 12124 bytes) =====
"""Тесты роутера команд v2: данные во временном каталоге, без OCR и игры."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from loottrack.alerts import NO_SOUND, AlertBook
from loottrack.commands import CommandError, CommandRouter
from loottrack.config import Settings
from loottrack.data import PriceBook, SessionStore
from loottrack.domain.stats import SessionStats
from loottrack.models import ItemEvent, StatsSnapshot


class FakeCapture:
    window_title = "Royal Quest"

    def __init__(self):
        self.chat = None
        self.location = None
        self.calibrated_size = (0, 0)
        self.reloads = 0

    def reload(self):
        self.reloads += 1


class FakeAudio:
    def __init__(self):
        self.played = []
        self.volume = 0.8

    def play(self, path):
        self.played.append(path)

    def set_volume(self, volume):
        self.volume = volume


class RouterTestBase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.settings = Settings(root / "settings.json")
        self.book = PriceBook(root / "prices.json", root / "aliases.json")
        self.stats = SessionStats()
        self.store = SessionStore(root / "sessions")
        self.capture = FakeCapture()
        self.alerts = AlertBook(self.settings)
        self.audio = FakeAudio()
        self.reloads = 0
        self.router = CommandRouter(
            settings=self.settings,
            book=self.book,
            stats=self.stats,
            store=self.store,
            capture=self.capture,
            alerts=self.alerts,
            audio=self.audio,
            on_reload=lambda: self.__setattr__("reloads", self.reloads + 1),
        )

    def tearDown(self):
        self.tmp.cleanup()

    def unknown(self, name, qty):
        self.stats.apply(
            ItemEvent(
                name=name,
                raw_name=name,
                quantity=qty,
                unit_price=None,
                total=0,
                time="12:00:00",
                location="Неизвестно",
            )
        )


class SettingsCommandsTests(RouterTestBase):
    def test_get_settings_has_options(self):
        data = self.router.apply("get_settings", None)
        self.assertIn("settings", data)
        self.assertIn("sounds", data)
        self.assertIn("animations", data)
        self.assertEqual(data["no_sound"], NO_SOUND)

    def test_set_settings_patches_and_saves(self):
        data = self.router.apply("set_settings", {"values": {"engine": {"interval": 0.5}}})
        self.assertEqual(data["settings"]["engine"]["interval"], 0.5)
        self.assertEqual(self.settings.get("engine.interval"), 0.5)

    def test_set_settings_requires_values(self):
        with self.assertRaises(CommandError):
            self.router.apply("set_settings", {})

    def test_fuzzy_threshold_applies_to_book(self):
        self.router.apply(
            "set_settings", {"values": {"engine": {"fuzzy_threshold": 0.9}}}
        )
        self.assertEqual(self.book.threshold, 0.9)

    def test_reset_settings(self):
        self.settings.set("engine.interval", 0.1)
        self.router.apply("reset_settings", None)
        self.assertEqual(self.settings.get("engine.interval"), 0.25)

    def test_set_goal_is_unknown_command(self):
        with self.assertRaises(CommandError):
            self.router.apply("set_goal", {"target": 100000, "enabled": True})


class PriceCommandsTests(RouterTestBase):
    def test_set_get_delete_round_trip(self):
        self.router.apply("set_price", {"name": "Морион", "price": 9900})
        data = self.router.apply("get_prices", {"query": "мори"})
        self.assertEqual(data["items"], [["Морион", 9900]])
        self.assertEqual(data["total"], 1)
        self.router.apply("delete_price", {"name": "Морион"})
        self.assertEqual(self.router.apply("get_prices", None)["total"], 0)

    def test_set_price_validation(self):
        with self.assertRaises(CommandError):
            self.router.apply("set_price", {"name": "", "price": 5})
        with self.assertRaises(CommandError):
            self.router.apply("set_price", {"name": "X", "price": -1})
        with self.assertRaises(CommandError):
            self.router.apply("set_price", {"name": "X", "price": "abc"})

    def test_delete_missing_price(self):
        with self.assertRaises(CommandError):
            self.router.apply("delete_price", {"name": "Призрак"})

    def test_aliases_clear(self):
        self.book.add("Морион", 9900)
        self.book.add_alias("морионк", "Морион")
        self.router.apply("get_aliases", None)
        data = self.router.apply("clear_aliases", None)
        self.assertEqual(data["cleared"], 1)
        self.assertEqual(self.book.aliases, {})


class UnknownCommandsTests(RouterTestBase):
    def test_set_alias_rebinds_unknown(self):
        self.book.add("Морион", 9900)
        self.unknown("морионк", 2)
        data = self.router.apply("set_alias", {"raw": "морионк", "target": "Морион"})
        self.assertEqual(data["qty"], 2)
        self.assertEqual(self.stats.items.get("Морион"), 2)
        self.assertEqual(self.stats.unknown, {})
        self.assertIn("морионк", self.book.aliases)

    def test_bind_price_moves_unknown(self):
        self.unknown("Клык", 3)
        data = self.router.apply(
            "bind_price", {"raw": "Клык", "canonical": "Клык орка", "price": 500}
        )
        self.assertEqual(data["qty"], 3)
        self.assertEqual(self.stats.items_value, 1500)

    def test_remove_and_clear_unknown(self):
        self.unknown("Клык", 3)
        self.unknown("Шкура", 1)
        data = self.router.apply("remove_unknown", {"name": "Клык"})
        self.assertEqual(data["removed"], 3)
        data = self.router.apply("clear_unknown", None)
        self.assertEqual(data["cleared"], 1)

    def test_bind_price_requires_positive(self):
        self.unknown("Клык", 1)
        with self.assertRaises(CommandError):
            self.router.apply("bind_price", {"raw": "Клык", "canonical": "X", "price": 0})


class SessionCommandsTests(RouterTestBase):
    def _save_session(self, total, location):
        snapshot = StatsSnapshot(
            gold_picked=total,
            items_value=0,
            total=total,
            per_hour=1000,
            items_count=0,
            unique_items=0,
            elapsed_seconds=60,
            items={},
            unknown={},
            location=location,
        )
        return self.store.save(snapshot, [])

    def test_get_sessions_and_session(self):
        path = self._save_session(5000, "Пещеры")
        data = self.router.apply("get_sessions", None)
        self.assertEqual(len(data["history"]), 1)
        self.assertEqual(data["history"][0]["file"], path.name)
        session = self.router.apply("get_session", {"file": path.name})
        self.assertEqual(session["session"]["total"], 5000)

    def test_get_session_missing(self):
        with self.assertRaises(CommandError):
            self.router.apply("get_session", {"file": "нет.json"})

    def test_reset_session(self):
        self.stats.gold = 500
        self.router.apply("reset", None)
        self.assertEqual(self.stats.gold, 0)


class AnalyticsCommandsTests(RouterTestBase):
    def test_analytics_aggregates_locations_and_items(self):
        from dataclasses import replace

        from loottrack.models import LocationStat

        snapshot = replace(
            StatsSnapshot(
                gold_picked=1000,
                items_value=2000,
                total=3000,
                per_hour=3000,
                items_count=2,
                unique_items=1,
                elapsed_seconds=60,
                items={"Морион": 2},
                unknown={},
                location="Пещеры",
            ),
            location_stats=(
                LocationStat(
                    location="Пещеры",
                    gold=1000,
                    items_value=2000,
                    total=3000,
                    seconds=60,
                    per_hour=3000,
                    is_current=True,
                ),
            ),
        )
        self.store.save(snapshot, [])
        self.book.add("Морион", 900)

        data = self.router.apply("get_analytics", {"days": 0})
        self.assertEqual(data["sessions"], 1)
        self.assertEqual(data["total"], 3000)
        self.assertEqual(data["locations"][0]["location"], "Пещеры")
        self.assertEqual(data["items"], [["Морион", 2, 1800]])

    def test_analytics_days_filter(self):
        from datetime import datetime, timedelta

        path = self.store.save(
            StatsSnapshot(
                gold_picked=10,
                items_value=0,
                total=10,
                per_hour=100,
                items_count=0,
                unique_items=0,
                elapsed_seconds=6,
            ),
            [],
        )
        # Подделываем дату в истории: свежая и древняя.
        history = self.store._history
        history[0]["date"] = (datetime.now() - timedelta(days=10)).strftime("%Y-%m-%d %H:%M")
        data = self.router.apply("get_analytics", {"days": 7})
        self.assertEqual(data["sessions"], 0)
        data = self.router.apply("get_analytics", {"days": 30})
        self.assertEqual(data["sessions"], 1)
        self.assertTrue(path.exists())

    def test_analytics_exp_and_kills(self):
        self.store.save(
            StatsSnapshot(
                gold_picked=10,
                items_value=0,
                total=10,
                per_hour=100,
                elapsed_seconds=60,
                exp=500,
                exp_per_hour=30_000,
                kills={"Кабан": 3, "Луговая Жужа": 1},
            ),
            [],
        )
        data = self.router.apply("get_analytics", {"days": 0})
        self.assertEqual(data["exp"], 500)
        self.assertEqual(data["exp_per_hour"], 30_000)
        self.assertEqual(data["kills"], 4)
        self.assertEqual(data["monsters"], [["Кабан", 3], ["Луговая Жужа", 1]])

    def test_analytics_old_session_without_exp(self):
        self.store.save(
            StatsSnapshot(gold_picked=10, total=10, elapsed_seconds=60),
            [],
        )
        data = self.router.apply("get_analytics", {"days": 0})
        self.assertEqual(data["exp"], 0)
        self.assertEqual(data["kills"], 0)
        self.assertEqual(data["monsters"], [])


class RegionAndSoundTests(RouterTestBase):
    def test_get_regions(self):
        data = self.router.apply("get_regions", None)
        self.assertEqual(data["window_title"], "Royal Quest")
        self.assertIsNone(data["chat"])
        self.assertIsNone(data["exp"])

    def test_reload_regions_calls_back(self):
        self.router.apply("reload_regions", None)
        self.assertEqual(self.capture.reloads, 1)
        self.assertEqual(self.reloads, 1)

    def test_preview_sound_missing(self):
        with self.assertRaises(CommandError):
            self.router.apply("preview_sound", {"name": "нет-такого.mp3"})

    def test_preview_sound_no_sound(self):
        data = self.router.apply("preview_sound", {"name": NO_SOUND})
        self.assertEqual(data, {})

    def test_unknown_command(self):
        with self.assertRaises(CommandError):
            self.router.apply("rm_rf", None)


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_commands.py =====


===== FILE: tests/test_config.py (157 lines, 6740 bytes) =====
import unittest

from loottrack.config import DEFAULT_TIER, DEFAULT_TIERS, DEFAULTS, Settings
from loottrack.jsonio import read_json, write_json
from loottrack.models import Region

from .base import TempDirCase


class SettingsTests(TempDirCase, unittest.TestCase):
    def make(self, data=None) -> Settings:
        path = self.tmp / "settings.json"
        if data is not None:
            path.write_text(__import__("json").dumps(data, ensure_ascii=False), encoding="utf-8")
        return Settings(path=path)

    def test_defaults_on_empty_file(self):
        settings = self.make()
        self.assertEqual(settings.get("hud.opacity"), DEFAULTS["hud"]["opacity"])
        self.assertEqual(settings.get("engine.interval"), 0.25)
        self.assertEqual(settings.get("engine.ocr_workers"), "auto")

    def test_partial_file_is_merged_with_defaults(self):
        settings = self.make({"hud": {"x": 5}})
        self.assertEqual(settings.get("hud.x"), 5)
        self.assertEqual(settings.get("hud.opacity"), DEFAULTS["hud"]["opacity"])
        self.assertEqual(settings.get("engine.interval"), 0.25)

    def test_missing_key_returns_default(self):
        settings = self.make()
        self.assertEqual(settings.get("нет.такого.ключа", "запасное"), "запасное")
        self.assertIsNone(settings.get("нет.такого.ключа"))

    def test_set_writes_immediately(self):
        settings = self.make()
        settings.set("hud.x", 42)
        self.assertEqual(read_json(self.tmp / "settings.json", {})["hud"]["x"], 42)

    def test_set_without_save(self):
        settings = self.make()
        settings.set("hud.x", 42, save=False)
        self.assertEqual(settings.get("hud.x"), 42)
        self.assertNotIn("x", read_json(self.tmp / "settings.json", {}).get("hud", {}))
        settings.flush()
        self.assertEqual(read_json(self.tmp / "settings.json", {})["hud"]["x"], 42)

    def test_patch_is_deep(self):
        settings = self.make()
        settings.patch({"alerts": {"enabled": False}})
        self.assertFalse(settings.get("alerts.enabled"))
        self.assertEqual(len(settings.get("alerts.tiers")), len(DEFAULT_TIERS))

    def test_default_tier_created(self):
        settings = self.make()
        tiers = settings.get("alerts.tiers")
        self.assertEqual(len(tiers), len(DEFAULT_TIERS))
        self.assertEqual(tiers[0]["threshold"], DEFAULT_TIER["threshold"])
        self.assertEqual([t["threshold"] for t in tiers], [5000, 10000, 30000, 100000, 1000000])
        self.assertEqual(tiers[0]["animation"], "none")
        self.assertEqual(tiers[1]["animation"], "none")
        self.assertTrue(all(t["sound"] for t in tiers))
        self.assertTrue(all(t["animation"] != "none" for t in tiers[2:]))

    def test_empty_tier_list_replaced(self):
        settings = self.make({"alerts": {"tiers": []}})
        self.assertEqual(len(settings.get("alerts.tiers")), len(DEFAULT_TIERS))

    def test_reset_restores_defaults(self):
        settings = self.make()
        settings.set("hud.x", 999)
        settings.patch({"engine": {"interval": 9.0}})
        settings.reset()
        self.assertEqual(settings.get("hud.x"), DEFAULTS["hud"]["x"])
        self.assertEqual(settings.get("engine.interval"), DEFAULTS["engine"]["interval"])
        self.assertEqual(len(settings.get("alerts.tiers")), len(DEFAULT_TIERS))

    def test_data_is_copy(self):
        settings = self.make()
        data = settings.data
        data["hud"]["x"] = 12345
        self.assertNotEqual(settings.get("hud.x"), 12345)

    def test_ensure_file_creates_once(self):
        path = self.tmp / "fresh.json"
        settings = Settings(path=path)
        self.assertTrue(settings.ensure_file())
        self.assertTrue(path.exists())
        self.assertEqual(settings.get("hud.opacity"), DEFAULTS["hud"]["opacity"])

    def test_ensure_file_keeps_existing(self):
        path = self.tmp / "keep.json"
        write_json(path, {"hud": {"x": 777}})
        settings = Settings(path=path)
        self.assertFalse(settings.ensure_file())
        self.assertEqual(read_json(path, {})["hud"]["x"], 777)


class JsonIoTests(TempDirCase, unittest.TestCase):
    def test_roundtrip_unicode(self):
        path = self.tmp / "data.json"
        write_json(path, {"Ключ Каменный": 1500})
        self.assertEqual(read_json(path, {}), {"Ключ Каменный": 1500})

    def test_missing_file_returns_default(self):
        self.assertEqual(read_json(self.tmp / "нет.json", {"a": 1}), {"a": 1})

    def test_broken_file_returns_default(self):
        path = self.tmp / "broken.json"
        path.write_text("{ не json", encoding="utf-8")
        self.assertEqual(read_json(path, {"fallback": True}), {"fallback": True})

    def test_write_is_atomic_no_temp_left(self):
        path = self.tmp / "data.json"
        write_json(path, {"a": 1})
        self.assertEqual([p.name for p in self.tmp.iterdir()], ["data.json"])

    def test_write_creates_parent_dirs(self):
        target = self.tmp / "нет" / "папки" / "data.json"
        self.assertTrue(write_json(target, {"a": 1}))
        self.assertEqual(read_json(target, {}), {"a": 1})


class RegionTests(unittest.TestCase):
    def test_size_and_validity(self):
        region = Region(10, 20, 110, 70)
        self.assertEqual((region.width, region.height), (100, 50))
        self.assertTrue(region.is_valid)
        self.assertFalse(Region(0, 0, 4, 4).is_valid)

    def test_as_list_roundtrip(self):
        region = Region(10, 20, 110, 70)
        self.assertEqual(Region.from_value(region.as_list()), region)

    def test_from_value_rejects_garbage(self):
        self.assertIsNone(Region.from_value(None))
        self.assertIsNone(Region.from_value([1, 2]))
        self.assertIsNone(Region.from_value("строка"))
        self.assertIsNone(Region.from_value(["a", "b", "c", "d"]))
        self.assertIsNone(Region.from_value([0, 0, 4, 4]))

    def test_scaled(self):
        region = Region(0, 0, 1920, 1080)
        scaled = region.scaled(1920, 1080, 3840, 2160)
        self.assertEqual(scaled.as_list(), [0, 0, 3840, 2160])

    def test_scaled_same_size_returns_self(self):
        region = Region(1, 2, 3, 4)
        self.assertIs(region.scaled(100, 100, 100, 100), region)

    def test_scaled_keeps_aspect_offset(self):
        region = Region(100, 100, 500, 300)
        scaled = region.scaled(1000, 1000, 2000, 2000)
        self.assertEqual(scaled.as_list(), [200, 200, 1000, 600])


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_config.py =====


===== FILE: tests/test_db.py (325 lines, 12946 bytes) =====
"""Тесты SQLite: схема, CRUD, миграция JSON, аналитика и бэкап."""

from __future__ import annotations

import builtins
import json
import zipfile

import unittest
from unittest import mock

from loottrack.alerts import AlertBook
from loottrack.commands import CommandRouter
from loottrack.config import Settings
from loottrack.data.db import Database, open_database
from loottrack.data.prices import PriceBook
from loottrack.data.sessions import SessionStore
from loottrack.domain.stats import SessionStats
from loottrack.models import GoldEvent, ItemEvent

from .base import TempDirCase


class FakeCapture:
    window_title = "Royal Quest"
    chat = None
    location = None
    calibrated_size = (0, 0)

    def reload(self):
        pass


class FakeAudio:
    volume = 0.8

    def play(self, path):
        pass

    def set_volume(self, volume):
        self.volume = volume


def snapshot_with(values, gold=0):
    stats = SessionStats()
    stats.set_location("Локация")
    for name, quantity, price in values:
        stats.apply(
            ItemEvent(
                name=name,
                raw_name=name,
                quantity=quantity,
                unit_price=price,
                total=price * quantity,
                time="12:00:00",
                location="Локация",
            )
        )
    if gold:
        stats.apply(GoldEvent(gold, "12:01:00", "Локация"))
    return stats


class DatabaseTests(TempDirCase, unittest.TestCase):
    def setUp(self):
        super().setUp()
        self.db = Database(self.tmp / "loottrack.db")

    def tearDown(self):
        self.db.close()
        super().tearDown()

    def test_schema_created(self):
        names = {
            row[0]
            for row in self.db.conn.execute(
                "select name from sqlite_master where type='table'"
            )
        }
        for table in ("prices", "aliases", "sessions", "session_items",
                      "session_locations", "meta"):
            self.assertIn(table, names)

    def test_prices_and_aliases(self):
        self.db.replace_prices({"Морион": 9900, "Клык": 202})
        self.db.set_price("Морион", 10_000)
        self.db.set_price("Новый", 5)
        self.assertEqual(
            self.db.load_prices(), {"Морион": 10_000, "Клык": 202, "Новый": 5}
        )
        self.db.delete_price("Клык")
        self.assertNotIn("Клык", self.db.load_prices())
        self.db.set_alias("марион", "Морион")
        self.assertEqual(self.db.load_aliases(), {"марион": "Морион"})
        self.db.delete_alias("марион")
        self.assertEqual(self.db.load_aliases(), {})

    def test_session_roundtrip(self):
        store = SessionStore(directory=self.tmp / "sessions", db=self.db)
        stats = snapshot_with([("Морион", 2, 9900)], gold=500)
        path = store.save(stats.snapshot(), stats.event_log)
        history = store.history()
        self.assertEqual(len(history), 1)
        self.assertEqual(history[0]["file"], path.name)
        self.assertEqual(history[0]["total"], 20_300)
        self.assertEqual(history[0]["locations"], ["Локация"])
        self.assertEqual(store.best()["total"], 20_300)
        payload = store.load_session(path.name)
        self.assertIsNotNone(payload)
        self.assertEqual(payload["items"], {"Морион": 2})
        self.assertEqual(len(payload["event_log"]), 2)
        self.assertTrue(store.delete_session(path.name))
        self.assertEqual(store.history(), [])

    def test_clear_history(self):
        store = SessionStore(directory=self.tmp / "sessions", db=self.db)
        stats = snapshot_with([("Морион", 1, 100)])
        store.save(stats.snapshot(), stats.event_log)
        self.assertEqual(store.clear_history(), 1)
        self.assertEqual(store.history(), [])

    def test_analytics_rows_from_db(self):
        store = SessionStore(directory=self.tmp / "sessions", db=self.db)
        stats = snapshot_with([("Морион", 1, 9900)])
        store.save(stats.snapshot(), stats.event_log)
        rows = store.analytics_rows()
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["entry"]["total"], 9900)
        self.assertEqual(rows[0]["payload"]["items"], {"Морион": 1})

    def test_get_analytics_does_not_read_session_files(self):
        store = SessionStore(directory=self.tmp / "sessions", db=self.db)
        stats = snapshot_with([("Морион", 1, 9900)])
        store.save(stats.snapshot(), stats.event_log)
        # Если аналитика вернётся к чтению файлов, этот «маячок» упадёт.
        (self.tmp / "sessions" / "session_decoy.json").write_text(
            "{ битый", encoding="utf-8"
        )
        settings = Settings(self.tmp / "settings.json")
        router = CommandRouter(
            settings=settings,
            book=PriceBook(db=self.db),
            stats=SessionStats(),
            store=store,
            capture=FakeCapture(),
            alerts=AlertBook(settings),
            audio=FakeAudio(),
        )
        real_open = builtins.open

        def guarded(file, *args, **kwargs):
            name = str(file)
            if "session_" in name and name.endswith(".json"):
                raise AssertionError(f"аналитика открыла файл сессии: {name}")
            return real_open(file, *args, **kwargs)

        with mock.patch("builtins.open", side_effect=guarded):
            data = router.apply("get_analytics", {})
        self.assertEqual(data["sessions"], 1)
        self.assertEqual(data["total"], 9900)

    def test_json_fallback_without_db(self):
        root = self.tmp / "fallback"
        sessions = root / "sessions"
        book = PriceBook(root / "prices.json", root / "aliases.json")
        book.add("Морион", 9900)
        store = SessionStore(directory=sessions)
        stats = snapshot_with([("Морион", 1, 9900)])
        store.save(stats.snapshot(), stats.event_log)

        broken = self.tmp / "broken"
        broken.mkdir()
        self.assertIsNone(
            open_database(
                broken,
                root / "prices.json",
                root / "aliases.json",
                sessions,
            )
        )
        fallback_book = PriceBook(root / "prices.json", root / "aliases.json")
        fallback_store = SessionStore(directory=sessions)
        self.assertEqual(fallback_book.price_of("Морион"), 9900)
        self.assertEqual(len(fallback_store.history()), 1)
        self.assertEqual(
            fallback_store.load_session(store.current_file.name)["items"],
            {"Морион": 1},
        )

    def test_pricebook_uses_db(self):
        book = PriceBook(db=self.db)
        book.add("Морион", 9900)
        book.add_alias("марион", "Морион")
        again = PriceBook(db=self.db)
        self.assertEqual(again.price_of("Морион"), 9900)
        self.assertEqual(again.resolve("марион").canonical, "Морион")
        self.assertTrue(again.delete("Морион"))
        self.assertEqual(PriceBook(db=self.db).prices, {})

    def test_backup_zip(self):
        (self.tmp / "settings.json").write_text("{}", encoding="utf-8")
        self.db.replace_prices({"Морион": 12_345})
        self.db.set_alias("марион", "Морион")
        store = SessionStore(directory=self.tmp / "sessions", db=self.db)
        stats = snapshot_with([("Морион", 1, 100)])
        saved = store.save(stats.snapshot(), stats.event_log)
        path = store.backup()
        self.assertIsNotNone(path)
        with zipfile.ZipFile(path) as archive:
            names = set(archive.namelist())
            payload = archive.read(f"sessions/{saved.name}").decode("utf-8")
            history = json.loads(
                archive.read("sessions/history.json").decode("utf-8")
            )
            prices = json.loads(archive.read("prices.json").decode("utf-8"))
            aliases = json.loads(archive.read("aliases.json").decode("utf-8"))
        self.assertIn("loottrack.db", names)
        self.assertIn("settings.json", names)
        self.assertIn(f"sessions/{saved.name}", names)
        self.assertIn('"Морион"', payload)
        self.assertEqual(len(history), 1)
        self.assertEqual(history[0]["file"], saved.name)
        self.assertEqual(prices, {"Морион": 12_345})
        self.assertEqual(aliases, {"марион": "Морион"})

    def test_migration_from_json(self):
        sessions = self.tmp / "sessions"
        sessions.mkdir()
        payload = snapshot_with([("Морион", 1, 9900)], gold=100).snapshot().to_dict()
        payload["saved_at"] = "2026-12-01T10:00:00"
        (sessions / "session_20261201_100000.json").write_text(
            json.dumps(payload, ensure_ascii=False), encoding="utf-8"
        )
        (sessions / "history.json").write_text(
            json.dumps(
                [
                    {
                        "file": "session_20261201_100000.json",
                        "date": "2026-12-01 10:00",
                        "total": payload["total"],
                    }
                ]
            ),
            encoding="utf-8",
        )
        (self.tmp / "prices.json").write_text(
            json.dumps({"Морион": {"price": 9900}}), encoding="utf-8"
        )
        (self.tmp / "aliases.json").write_text(
            json.dumps({"марион": "Морион"}), encoding="utf-8"
        )
        other = Database(self.tmp / "other.db")
        try:
            marker = self.tmp / "other.db.migrated"
            self.assertTrue(
                other.migrate_json(
                    self.tmp / "prices.json",
                    self.tmp / "aliases.json",
                    sessions,
                    marker,
                )
            )
            self.assertTrue(marker.exists())
            self.assertEqual(other.load_prices(), {"Морион": 9900})
            self.assertEqual(other.load_aliases(), {"марион": "Морион"})
            self.assertEqual(len(other.history()), 1)
            self.assertEqual(other.history()[0]["date"], "2026-12-01 10:00")
            self.assertEqual(
                other.load_session("session_20261201_100000.json")["items"],
                {"Морион": 1},
            )
            self.assertFalse(
                other.migrate_json(
                    self.tmp / "prices.json",
                    self.tmp / "aliases.json",
                    sessions,
                    marker,
                )
            )
            self.assertEqual(len(other.history()), 1)
        finally:
            other.close()

    def test_migration_rejects_broken_session(self):
        sessions = self.tmp / "sessions"
        sessions.mkdir()
        (sessions / "session_broken.json").write_text("{ битый", encoding="utf-8")
        other = Database(self.tmp / "broken-migration.db")
        marker = self.tmp / "broken-migration.db.migrated"
        try:
            with self.assertRaises(ValueError):
                other.migrate_json(
                    self.tmp / "prices.json",
                    self.tmp / "aliases.json",
                    sessions,
                    marker,
                )
            self.assertFalse(marker.exists())
            self.assertEqual(other.history(), [])
        finally:
            other.close()

    def test_export_session_does_not_overwrite_json(self):
        store = SessionStore(directory=self.tmp / "sessions", db=self.db)
        stats = snapshot_with([("Морион", 1, 100)])
        saved = store.save(stats.snapshot(), stats.event_log)
        original = self.tmp / "sessions" / saved.name
        original.write_text("legacy", encoding="utf-8")
        exported = store.export_session(saved.name)
        self.assertIsNotNone(exported)
        self.assertNotEqual(exported, original)
        self.assertEqual(original.read_text(encoding="utf-8"), "legacy")
        self.assertTrue(exported.name.endswith("_export.json"))

    def test_open_database_falls_back_on_broken_path(self):
        # Каталог вместо файла БД: открыть нельзя, но приложение не падает.
        broken = self.tmp / "broken"
        broken.mkdir()
        from loottrack.data.db import open_database

        self.assertIsNone(open_database(broken))


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_db.py =====


===== FILE: tests/test_engine_pause.py (15 lines, 414 bytes) =====
"""Мирная локация: чат не читается вообще (ни голд, ни покупки)."""

import unittest

from loottrack.engine import chat_enabled


class ChatPauseTests(unittest.TestCase):
    def test_chat_disabled_in_town(self):
        self.assertFalse(chat_enabled(True))
        self.assertTrue(chat_enabled(False))


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_engine_pause.py =====


===== FILE: tests/test_exp.py (381 lines, 17754 bytes) =====
"""Тесты разбора лога боя: убийства монстров и опыт."""

from __future__ import annotations

import queue
import tempfile
import time
import unittest
from datetime import datetime
from pathlib import Path
from unittest.mock import MagicMock

from PIL import Image

from loottrack.alerts import AlertBook
from loottrack.config import Settings
from loottrack.data import MonsterBook, PriceBook, SessionStore
from loottrack.domain.exp import ExpParser, KillEvent
from loottrack.domain.stats import SessionStats
from loottrack.engine import Engine
from loottrack.models import Region


class ExpParserTests(unittest.TestCase):
    def test_parses_screenshot_lines(self):
        parser = ExpParser(clock=lambda: datetime(2026, 12, 20, 20, 40, 0))
        events = parser.parse_frame(
            [
                "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
                "20:39:29 Кабан погибает. Получено опыта: 70.",
                "20:39:47 Слепая Жужа погибает. Получено опыта: 314.",
                "20:39:50 Жук Носорог погибает. Получено опыта: 105.",
                "20:40:00 Росинка погибает. Получено опыта: 14.",
            ]
        )
        self.assertEqual(
            [e.monster for e in events],
            ["Луговая Жужа", "Кабан", "Слепая Жужа", "Жук Носорог", "Росинка"],
        )
        self.assertEqual([e.exp for e in events], [14, 70, 314, 105, 14])
        self.assertEqual(events[0], KillEvent("Луговая Жужа", 14, "20:39:28"))

    def test_arbitrary_names_and_spaces(self):
        parser = ExpParser()
        events = parser.parse_frame(
            [
                "12:00:01 Жук Носорог погибает, Получено опыта: 1 234.",
                "12:00:02 Тёмный страж-маг погибает. Получено опыта: 99.",
                "мусорная строка без формата",
                "12:00:03 X погибает. Получено опыта: 5.",
            ]
        )
        self.assertEqual(len(events), 2)
        self.assertEqual(events[0].monster, "Жук Носорог")
        self.assertEqual(events[0].exp, 1234)
        self.assertEqual(events[1].monster, "Тёмный страж-маг")
        self.assertEqual(events[1].exp, 99)

    def test_deduplicates_frames_and_primes(self):
        parser = ExpParser()
        frame = [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70.",
        ]
        self.assertEqual(parser.prime(frame), 2)
        self.assertEqual(parser.parse_frame(frame), [])
        next_frame = frame + ["20:39:34 Кабан погибает. Получено опыта: 124."]
        events = parser.parse_frame(next_frame)
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].exp, 124)

    def test_two_kills_in_one_second(self):
        parser = ExpParser()
        events = parser.parse_frame(
            [
                "20:39:56 Желудь погибает. Получено опыта: 70.",
                "20:39:56 Желудь погибает. Получено опыта: 70.",
            ]
        )
        self.assertEqual(len(events), 2)

    def test_skips_old_history(self):
        parser = ExpParser()
        events = parser.parse_frame(
            [
                "20:39:00 Кабан погибает. Получено опыта: 70.",
                "20:39:05 Жук Носорог погибает. Получено опыта: 105.",
                "20:30:00 Старый моб погибает. Получено опыта: 5.",
            ]
        )
        self.assertEqual([e.monster for e in events], ["Кабан", "Жук Носорог"])

    def test_kill_only_lines_count_as_kills_with_zero_exp(self):
        parser = ExpParser()
        events = parser.parse_frame(
            [
                "15:04:58 Мерцающая Жужа погибает.",
                "15:05:00 Мерцающая Жужа погибает.",
                "15:05:01 Мерцающая Жужа погибает.",
                "15:05:02 Кабан погибает. Получено опыта: 70.",
                "15:05:03 Крыса погибает. Получено опыта: 0.",
                "15:05:04 ... погибает.",
                "15:05:05 Я погибает.",
            ]
        )
        self.assertEqual(len(events), 4, "строка с опытом не должна задваиваться")
        self.assertEqual(events[0], KillEvent("Мерцающая Жужа", 0, "15:04:58"))
        self.assertEqual([e.exp for e in events], [0, 0, 0, 70])
        self.assertEqual(events[3], KillEvent("Кабан", 70, "15:05:02"))
        self.assertEqual(parser.dropped, 3)

    def test_kill_only_prime_and_dedupe(self):
        parser = ExpParser()
        frame = [
            "15:04:58 Мерцающая Жужа погибает.",
            "15:05:00 Мерцающая Жужа погибает.",
        ]
        self.assertEqual(parser.prime(frame), 2)
        self.assertEqual(parser.parse_frame(frame), [])
        events = parser.parse_frame(frame + ["15:05:02 Жук погибает."])
        self.assertEqual(events, [KillEvent("Жук", 0, "15:05:02")])

    def test_kill_only_without_time_deduplicates(self):
        parser = ExpParser()
        events = parser.parse_frame(
            [
                "Мерцающая Жужа погибает.",
                "Мерцающая Жужа погибает.",
                "Жук погибает.",
            ]
        )
        self.assertEqual(
            events,
            [KillEvent("Мерцающая Жужа", 0, ""), KillEvent("Жук", 0, "")],
        )
        self.assertEqual(parser.duplicates, 1)

    def test_canonicalizes_monster_names_with_book(self):
        parser = ExpParser(
            clock=lambda: datetime(2026, 12, 20, 20, 40, 0), monsters=MonsterBook()
        )
        events = parser.parse_frame(
            [
                "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
                "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
                "20:39:30 Кабан ООО погибает.",
                "20:39:31 Неизвестный моб погибает. Получено опыта: 5.",
                "20:39:32 Зомби воин погибает. Получено опыта: 7.",
            ]
        )
        self.assertEqual(
            [e.monster for e in events],
            ["Луговая Жужа", "Жук Носорог", "Кабан", "Неизвестный моб", "Зомби Воин"],
        )
        self.assertEqual([e.exp for e in events], [14, 105, 0, 5, 7])

    def test_canonical_dedupe_without_time_kill_only_and_prime(self):
        parser = ExpParser(monsters=MonsterBook())
        events = parser.parse_frame(
            [
                "Кабан погибает.",
                "Кабан ООО погибает.",
                "Луковая Жужа погибает.",
                "Луговая Жужа погибает.",
            ]
        )
        self.assertEqual(
            events,
            [KillEvent("Кабан", 0, ""), KillEvent("Луговая Жужа", 0, "")],
            "OCR-варианты одного имени без времени дедуплицируются по каноническому ключу",
        )
        self.assertEqual(parser.duplicates, 2)

        primed = ExpParser(monsters=MonsterBook())
        self.assertEqual(
            primed.prime(["20:39:28 Луковая Жужа погибает. Получено опыта: 14."]), 1
        )
        events = primed.parse_frame(
            [
                "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
                "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
            ]
        )
        self.assertEqual(
            events, [KillEvent("Жук Носорог", 105, "20:39:29")],
            "prime запомнил канонический ключ",
        )

    def test_monster_threshold_changes_parser_result(self):
        book = MonsterBook(threshold=0.95)
        parser = ExpParser(monsters=book)
        events = parser.parse_frame(
            ["20:39:28 Луковая Жужа погибает. Получено опыта: 14."]
        )
        self.assertEqual(events[0].monster, "Луковая Жужа")
        book.set_threshold(0.82)
        events = parser.parse_frame(
            ["20:39:29 Луковая Жужа погибает. Получено опыта: 14."]
        )
        self.assertEqual(events[0].monster, "Луговая Жужа")


class _ExpCapture:
    window_title = "Royal Quest"

    def __init__(self):
        self.exp = Region(0, 0, 10, 10)

    def resolve(self, name, size):
        return self.exp if name == "exp" else None


class _ExpWindow:
    def find(self, force=False):
        return True

    def is_minimized(self):
        return False

    def client_size(self):
        return (100, 100)

    def client_origin(self):
        return (0, 0)


class ExpScanTests(unittest.TestCase):
    """Движок читает область опыта: prime, смена кадра, выключатель."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.settings = Settings(root / "settings.json")
        self.ocr = MagicMock()
        self.ocr.read_chat_lines.return_value = []
        self.ocr.read_line.return_value = None
        self.engine = Engine(
            settings=self.settings,
            capture=_ExpCapture(),
            book=PriceBook(root / "prices.json", root / "aliases.json"),
            stats=SessionStats(),
            store=SessionStore(root / "sessions"),
            alerts=AlertBook(self.settings),
            audio=MagicMock(),
            ocr=self.ocr,
            outbox=queue.Queue(),
        )
        self.engine.window = _ExpWindow()
        self.image = Image.new("RGB", (16, 16), (10, 20, 30))
        self.engine.grabber.grab_region = lambda region, origin: self.image
        self.engine._last_loc_scan = time.monotonic()
        self.engine._last_save = time.monotonic()
        self.engine.settings.set("engine.autosave_seconds", 99999)

    def tearDown(self):
        self.tmp.cleanup()

    def scan(self, now):
        self.engine._scan_exp((100, 100), (0, 0), now)

    def test_prime_then_count_new_lines_only(self):
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14."
        ]
        self.scan(100.0)
        self.assertEqual(self.engine.stats.exp, 0, "старые строки при синхронизации не считаются")
        self.assertEqual(self.ocr.read_chat_lines.call_count, 1)

        # В пределах ocr_min_gap повторно не читаем.
        self.scan(100.2)
        self.assertEqual(self.ocr.read_chat_lines.call_count, 1)

        # Картинка изменилась, появилась новая строка.
        self.image = Image.new("RGB", (16, 16), (200, 10, 10))
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Кабан погибает. Получено опыта: 70.",
        ]
        self.scan(102.0)
        self.assertEqual(self.engine.stats.exp, 70)
        self.assertEqual(self.engine.stats.kills, {"Кабан": 1})

        # Та же картинка — OCR не запускается.
        calls = self.ocr.read_chat_lines.call_count
        self.scan(104.0)
        self.assertEqual(self.ocr.read_chat_lines.call_count, calls)

    def test_disabled_setting_skips_ocr_and_reenable_primes(self):
        self.settings.set("engine.exp_enabled", False)
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Кабан погибает. Получено опыта: 70."
        ]
        self.scan(100.0)
        self.scan(102.0)
        self.assertEqual(self.ocr.read_chat_lines.call_count, 0)
        self.assertEqual(self.engine.stats.exp, 0)

        self.settings.set("engine.exp_enabled", True)
        self.scan(104.0)  # prime: старая видимая строка не считается
        self.assertEqual(self.engine.stats.exp, 0)
        self.assertEqual(self.ocr.read_chat_lines.call_count, 1)

        self.image = Image.new("RGB", (16, 16), (1, 200, 1))
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Кабан погибает. Получено опыта: 70.",
            "20:39:29 Жук Носорог погибает. Получено опыта: 105.",
        ]
        self.scan(106.0)
        self.assertEqual(self.engine.stats.exp, 105)
        self.assertEqual(self.engine.stats.kills, {"Жук Носорог": 1})

    def test_hidden_hud_still_counts_and_saves_exp(self):
        # «Скрыть из худа»: учёт включён, показ на HUD выключен.
        self.settings.set("engine.exp_enabled", True)
        self.settings.set("engine.exp_hud", False)
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Кабан погибает. Получено опыта: 70."
        ]
        self.scan(100.0)  # prime
        self.image = Image.new("RGB", (16, 16), (7, 7, 7))
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Кабан погибает. Получено опыта: 70.",
            "20:39:29 Луговая Жужа погибает. Получено опыта: 14.",
            "20:39:30 Мерцающая Жужа погибает.",
        ]
        self.scan(102.0)
        self.assertEqual(self.engine.stats.exp, 14)
        self.assertEqual(
            self.engine.stats.kills, {"Луговая Жужа": 1, "Мерцающая Жужа": 1}
        )
        # Данные попадают в снимок сессии (история), а не теряются.
        snap = self.engine.stats.snapshot().to_dict()
        self.assertEqual(snap["exp"], 14)
        self.assertEqual(snap["kills"], {"Луговая Жужа": 1, "Мерцающая Жужа": 1})

    def test_kill_only_line_counts_in_stats(self):
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Кабан погибает. Получено опыта: 70."
        ]
        self.scan(100.0)
        self.image = Image.new("RGB", (16, 16), (5, 5, 5))
        self.ocr.read_chat_lines.return_value = [
            "20:39:28 Кабан погибает. Получено опыта: 70.",
            "20:39:29 Мерцающая Жужа погибает.",
        ]
        self.scan(102.0)
        self.assertEqual(self.engine.stats.exp, 0, "старая опытная строка не засчитана")
        self.assertEqual(self.engine.stats.kills, {"Мерцающая Жужа": 1})

    def test_engine_canonicalizes_names_and_syncs_threshold(self):
        self.ocr.read_chat_lines.return_value = [
            "20:39:27 Кабан погибает. Получено опыта: 70."
        ]
        self.scan(100.0)  # prime
        self.image = Image.new("RGB", (16, 16), (9, 9, 9))
        self.ocr.read_chat_lines.return_value = [
            "20:39:27 Кабан погибает. Получено опыта: 70.",
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
        ]
        self.scan(102.0)
        self.assertEqual(self.engine.stats.exp, 119)
        self.assertEqual(
            self.engine.stats.kills, {"Луговая Жужа": 1, "Жук Носорог": 1}
        )
        # Смена порога подхватывается в _scan_exp без перезапуска движка.
        self.settings.set("engine.fuzzy_threshold", 0.95)
        self.image = Image.new("RGB", (16, 16), (11, 11, 11))
        self.ocr.read_chat_lines.return_value = [
            "20:39:27 Кабан погибает. Получено опыта: 70.",
            "20:39:28 Луковая Жужа погибает. Получено опыта: 14.",
            "20:39:29 Жук Насорог погибает. Получено опыта: 105.",
            "20:39:30 Жук Насорог погибает. Получено опыта: 105.",
        ]
        self.scan(104.0)
        self.assertEqual(self.engine.monsters.threshold, 0.95)
        self.assertEqual(self.engine.stats.kills.get("Жук Насорог"), 1)


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_exp.py =====


===== FILE: tests/test_locations.py (59 lines, 2158 bytes) =====
import unittest

from loottrack.data.locations import LocationBook


class LocationBookTests(unittest.TestCase):
    def test_plain_name_accepted(self):
        book = LocationBook()
        self.assertEqual(book.accept("Столица Варлонов"), "Столица Варлонов")

    def test_case_and_spaces(self):
        book = LocationBook()
        book.accept("Столица Варлонов")
        self.assertEqual(book.accept("  СТОЛИЦА   варлонов "), "Столица Варлонов")

    def test_yo_normalized(self):
        book = LocationBook()
        book.accept("Зелёная Роща")
        self.assertEqual(book.accept("Зеленая Роща"), "Зелёная Роща")

    def test_ocr_jitter_stays_on_known_name(self):
        book = LocationBook({"Столица Варлонов"})
        self.assertEqual(book.accept("Столица Варлово"), "Столица Варлонов")

    def test_latin_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("8 CF ENG a"))
        self.assertEqual(book.rejected, 1)

    def test_digits_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("Зона 3 -5"))
        self.assertIsNone(book.accept("3-4-5"))

    def test_too_short_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("Оп"))
        self.assertIsNone(book.accept("Г"))

    def test_too_long_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("А" * 40))

    def test_empty_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("   "))

    def test_new_names_are_learned(self):
        book = LocationBook()
        book.accept("Первая локация")
        self.assertIn("Первая локация", book.known)

    def test_trimmed_punctuation(self):
        book = LocationBook()
        self.assertEqual(book.accept(" Столица Варлонов. "), "Столица Варлонов")


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_locations.py =====


===== FILE: tests/test_monsters.py (160 lines, 8247 bytes) =====
"""Тесты справочника имён монстров (monsters.db)."""

from __future__ import annotations

import sqlite3
import tempfile
import unittest
from pathlib import Path

from loottrack.data.monsters import MonsterBook, import_sqlite, read_names
from loottrack.paths import MONSTERS_DB

REAL_SOURCE = Path.home() / "Downloads" / "royalquest_monsters.sqlite"


class MonsterBookTests(unittest.TestCase):
    def test_project_db_has_778_names_and_meta(self):
        self.assertTrue(MONSTERS_DB.is_file(), f"нет {MONSTERS_DB}")
        con = sqlite3.connect(str(MONSTERS_DB))
        try:
            total = con.execute("select count(*) from monsters").fetchone()[0]
            meta = dict(con.execute("select key, value from meta").fetchall())
            columns = [row[1] for row in con.execute("pragma table_info(monsters)")]
        finally:
            con.close()
        self.assertEqual(total, 778)
        self.assertEqual(meta.get("monsters_total"), "778")
        self.assertEqual(meta.get("source"), "royalquest_monsters.sqlite")
        self.assertEqual(columns, ["name"])
        self.assertEqual(len(read_names(MONSTERS_DB)), 778)
        self.assertEqual(len(MonsterBook()), 778)

    def test_exact_normalization_and_ocr_variants(self):
        book = MonsterBook()
        self.assertEqual(book.resolve("Кабан"), "Кабан")
        self.assertEqual(book.resolve("кабан"), "Кабан")
        self.assertEqual(book.resolve("КАБАН."), "Кабан")
        self.assertEqual(book.resolve("Луговая Жужа"), "Луговая Жужа")
        self.assertEqual(book.resolve("Луговая Жужа."), "Луговая Жужа")
        self.assertEqual(book.resolve("Луковая Жужа"), "Луговая Жужа")
        self.assertEqual(book.resolve("Мерцаюшая Жужа"), "Мерцающая Жужа")
        self.assertEqual(book.resolve("Жук Насорог"), "Жук Носорог")
        self.assertEqual(book.resolve("Жук-Носорог"), "Жук Носорог")
        self.assertEqual(book.resolve("Активный топливный элеменг"), "Активный топливный элемент")
        self.assertEqual(book.resolve("Неизвестный моб"), "Неизвестный моб")

    def test_noise_suffix_and_parentheses(self):
        book = MonsterBook()
        self.assertEqual(book.resolve("Кабан ООО"), "Кабан")
        self.assertEqual(book.resolve("Кабан ааа"), "Кабан")
        self.assertEqual(
            book.resolve("Кабан длинноеслово"),
            "Кабан длинноеслово",
            "хвост со словом длиннее 3 букв не считается шумом",
        )
        self.assertEqual(book.resolve("Ядовитый Таракан спутник"), "Ядовитый Таракан (спутник)")
        self.assertEqual(book.resolve("Кабан (спутник"), "Кабан (спутник)")
        self.assertEqual(book.resolve("Кабан (спутник)"), "Кабан (спутник)")

    def test_short_names_only_exact(self):
        book = MonsterBook()
        for name in ("Гог", "Жук", "Огр", "Орк", "Уж"):
            self.assertEqual(book.resolve(name), name)
        self.assertEqual(book.resolve("уж"), "Уж")
        self.assertEqual(book.resolve("Ужь"), "Ужь")
        self.assertEqual(book.resolve("Жуи"), "Жуи")
        self.assertEqual(book.resolve("Огп"), "Огп")

    def test_collisions_resolve_to_first_alphabetically(self):
        book = MonsterBook()
        self.assertEqual(book.resolve("Зомби воин"), "Зомби Воин")
        self.assertEqual(book.resolve("ЗОМБИ ВОИН"), "Зомби Воин")
        self.assertEqual(book.resolve("Огненный гролинг"), "Огненный Гролинг")
        self.assertEqual(book.resolve("Чёрный скарабей"), "Чёрный Скарабей")
        self.assertEqual(book.resolve("Черный Скарабей"), "Чёрный Скарабей")

    def test_missing_broken_and_empty_db_fall_back_to_raw(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            missing = MonsterBook(root / "missing.db")
            self.assertEqual(len(missing), 0)
            self.assertEqual(missing.resolve("Луковая Жужа"), "Луковая Жужа")

            broken_path = root / "broken.db"
            broken_path.write_bytes(b"not a sqlite database")
            broken = MonsterBook(broken_path)
            self.assertEqual(len(broken), 0)
            self.assertEqual(broken.resolve("Кабан"), "Кабан")

            empty_path = root / "empty.db"
            con = sqlite3.connect(str(empty_path))
            con.execute("CREATE TABLE monsters (name TEXT PRIMARY KEY)")
            con.commit()
            con.close()
            empty = MonsterBook(empty_path)
            self.assertEqual(len(empty), 0)
            self.assertEqual(empty.resolve("Луковая Жужа"), "Луковая Жужа")

            no_table_path = root / "no_table.db"
            con = sqlite3.connect(str(no_table_path))
            con.execute("CREATE TABLE other (name TEXT)")
            con.commit()
            con.close()
            no_table = MonsterBook(no_table_path)
            self.assertEqual(len(no_table), 0)
            self.assertEqual(no_table.resolve("Кабан"), "Кабан")

    def test_threshold_change_clears_cache(self):
        book = MonsterBook(threshold=0.95)
        self.assertEqual(book.resolve("Луковая Жужа"), "Луковая Жужа")
        book.set_threshold(0.82)
        self.assertEqual(book.resolve("Луковая Жужа"), "Луговая Жужа")
        book.set_threshold(0.95)
        self.assertEqual(book.resolve("Луковая Жужа"), "Луковая Жужа")
        self.assertEqual(book.resolve("кабан"), "Кабан")

    def test_import_sqlite_builds_compact_db(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "full.sqlite"
            con = sqlite3.connect(str(source))
            con.execute(
                "CREATE TABLE monsters (name TEXT PRIMARY KEY, level INTEGER, xp INTEGER)"
            )
            con.executemany(
                "INSERT INTO monsters(name, level, xp) VALUES (?, ?, ?)",
                [("Луговая Жужа", 5, 14), ("Кабан", 3, 70), ("Жук", 1, 5)],
            )
            con.commit()
            con.close()

            target = root / "monsters.db"
            count = import_sqlite(source, target)
            self.assertEqual(count, 3)
            self.assertEqual(read_names(target), ["Жук", "Кабан", "Луговая Жужа"])
            con = sqlite3.connect(str(target))
            try:
                tables = {
                    row[0]
                    for row in con.execute("select name from sqlite_master where type='table'")
                }
                meta = dict(con.execute("select key, value from meta").fetchall())
                columns = [row[1] for row in con.execute("pragma table_info(monsters)")]
            finally:
                con.close()
            self.assertEqual(tables, {"monsters", "meta"})
            self.assertEqual(columns, ["name"], "xp/level не переносятся")
            self.assertEqual(meta, {"source": "full.sqlite", "monsters_total": "3"})

    @unittest.skipUnless(REAL_SOURCE.is_file(), "нет исходной БД монстров в Downloads")
    def test_import_real_source_matches_project_db(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "monsters.db"
            count = import_sqlite(REAL_SOURCE, target)
            self.assertEqual(count, 778)
            self.assertEqual(read_names(target), read_names(MONSTERS_DB))


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_monsters.py =====


===== FILE: tests/test_ocr.py (263 lines, 11873 bytes) =====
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
===== END FILE: tests/test_ocr.py =====


===== FILE: tests/test_parser.py (350 lines, 18758 bytes) =====
import unittest
from datetime import datetime

from loottrack.domain.parser import ChatParser
from loottrack.models import GoldEvent, ItemEvent

from .base import TempDirCase


class ParserTests(TempDirCase, unittest.TestCase):
    def setUp(self):
        super().setUp()
        self.book = self.make_book()
        self.parser = ChatParser(
            self.book, clock=lambda: datetime(2026, 1, 1, 12, 35, 0)
        )

    def parse(self, *lines, location="Локация"):
        return self.parser.parse_frame(list(lines), location)

    def test_item_line(self):
        events = self.parse("12:34:56 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(events), 1)
        event = events[0]
        self.assertIsInstance(event, ItemEvent)
        self.assertEqual(event.name, "Морион")
        self.assertEqual(event.quantity, 1)
        self.assertEqual(event.total, 9900)
        self.assertEqual(event.location, "Локация")

    def test_item_line_without_colon(self):
        events = self.parse("12:34:56 Получен предмет Морион")
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].name, "Морион")

    def test_truncated_timestamp_keeps_item(self):
        """Область чата, сдвинутая вправо, срезает начало строки.

        Таймстамп «12:34:56» приходит как «4:56» — с одним двоеточием. Такая
        строка не должна теряться: количество обязано распознаваться, а время
        берётся последнее разобранное, как в исходной версии приложения.
        """
        events = self.parse(
            "12:34:56 Получен предмет: Морион (1 шт.)",
            "4:57 Получен предмет: Морион (3 шт.)",
        )
        self.assertEqual(len(events), 2)
        self.assertEqual(events[1].name, "Морион")
        self.assertEqual(events[1].quantity, 3)
        self.assertEqual(events[1].time, "12:34:56")

    def test_truncated_timestamp_keeps_gold(self):
        events = self.parse(
            "12:34:56 Поднято 1 250 золота",
            "4:57 Поднято 300 золота",
        )
        self.assertEqual(len(events), 2)
        self.assertIsInstance(events[1], GoldEvent)
        self.assertEqual(events[1].amount, 300)

    def test_gold_with_ocr_zopota(self):
        # В Эндинополисе OCR читает «золота» как «зопота».
        events = self.parse("00:27:43 Поднято 375 зопота ®")
        self.assertEqual(len(events), 1)
        self.assertIsInstance(events[0], GoldEvent)
        self.assertEqual(events[0].amount, 375)

    def test_quantity_is_stripped_from_name(self):
        events = self.parse("12:34:56 Получен предмет: Ключ Каменный (3 шт.)")
        self.assertEqual(events[0].name, "Ключ Каменный")
        self.assertEqual(events[0].quantity, 3)
        self.assertEqual(events[0].total, 4500)

    def test_ocr_letter_quantity(self):
        self.assertEqual(self.parse("12:34:56 Получен предмет: Ключ Каменный (ХО шт.)")[0].quantity, 10)
        self.assertEqual(self.parse("12:34:57 Получен предмет: Ключ Каменный (Х2 шт.)")[0].quantity, 12)

    def test_multiplier_form(self):
        events = self.parse("12:34:58 Получен предмет: Ключ Каменный х3")
        self.assertEqual(events[0].name, "Ключ Каменный")
        self.assertEqual(events[0].quantity, 3)

    def test_ocr_digit_fixes(self):
        self.assertEqual(self.parse("12:34:56 Получен предмет: Ключ Каменный (ЗО шт.)")[0].quantity, 30)
        self.assertEqual(self.parse("12:34:57 Получен предмет: Ключ Каменный (бО шт.)")[0].quantity, 60)

    def test_quantity_glued_to_name_is_not_counted(self):
        """Реальный мусор OCR: «Морион 8бшт» — 8 не является количеством."""
        events = self.parse("12:34:59 Получен предмет: Морион 8бшт")
        self.assertEqual(events[0].quantity, 1)
        self.assertTrue(events[0].resolved)
        self.assertEqual(events[0].name, "Морион")

    def test_gold_line(self):
        events = self.parse("12:35:00 Поднято 1 250 золота")
        self.assertEqual(len(events), 1)
        self.assertIsInstance(events[0], GoldEvent)
        self.assertEqual(events[0].amount, 1250)

    def test_gold_line_without_spaces(self):
        events = self.parse("12:35:00 Поднято 1250 золота")
        self.assertEqual(events[0].amount, 1250)

    def test_unknown_item_has_no_price(self):
        events = self.parse("12:35:10 Получен предмет: Неизвестный артефакт (1 шт.)")
        event = events[0]
        self.assertFalse(event.resolved)
        self.assertEqual(event.unit_price, None)
        self.assertEqual(event.total, 0)
        self.assertEqual(event.name, "Неизвестный артефакт")

    def test_ocr_noise_resolves_to_price(self):
        events = self.parse("12:35:10 Получен предмет: Клык орка ООО (1 шт.)")
        self.assertTrue(events[0].resolved)
        self.assertEqual(events[0].name, "Клык орка")
        self.assertEqual(events[0].total, 202)

    def test_transliteration_resolves(self):
        events = self.parse("12:35:10 Получен предмет: Moрион (1 шт.)")
        self.assertTrue(events[0].resolved)
        self.assertEqual(events[0].name, "Морион")

    def test_garbage_is_dropped(self):
        events = self.parse(
            "12:35:10 Получен предмет: .. (1 шт.)",
            "12:35:11 Получен предмет: 1234 (1 шт.)",
            "не то и не это",
        )
        self.assertEqual(events, [])
        self.assertEqual(self.parser.dropped, 2)

    def test_duplicate_line_ignored(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line)), 1)
        self.assertEqual(len(self.parse(line)), 0)
        self.assertEqual(self.parser.duplicates, 1)

    def test_same_line_twice_in_one_frame(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line, line)), 2)

    def test_same_item_different_time_counted(self):
        first = self.parse("12:35:20 Получен предмет: Морион (1 шт.)")
        second = self.parse("12:36:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(first) + len(second), 2)

    def test_prime_skips_existing_lines(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(self.parser.prime([line]), 1)
        self.assertEqual(self.parse(line), [])

    def test_prime_allows_new_lines(self):
        self.parser.prime(["12:35:20 Получен предмет: Морион (1 шт.)"])
        events = self.parse("12:36:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(events), 1)

    def test_reset_allows_counting_again(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.parse(line)
        self.assertEqual(self.parse(line), [])
        self.parser.reset()
        self.assertEqual(len(self.parse(line)), 1)

    def test_seen_cache_is_bounded(self):
        for minute in range(60, 200):
            self.parse(f"12:{minute % 60:02d}:{minute % 60:02d} Получен предмет: Морион (1 шт.)")
        self.assertLessEqual(len(self.parser._seen), 2000 + 1000)

    def test_mixed_frame(self):
        events = self.parse(
            "12:35:20 Получен предмет: Морион (1 шт.)",
            "12:35:21 Поднято 500 золота",
            "12:35:22 Получен предмет: Неизвестный артефакт (1 шт.)",
        )
        self.assertEqual([type(e).__name__ for e in events], ["ItemEvent", "GoldEvent", "ItemEvent"])
        self.assertEqual(events[0].total, 9900)
        self.assertEqual(events[1].amount, 500)
        self.assertFalse(events[2].resolved)

    def test_scrolling_history_adds_nothing(self):
        self.parse("12:35:20 Получен предмет: Морион (1 шт.)")
        scrolled_back = self.parse("12:30:01 Получен предмет: Морион (1 шт.)")
        self.assertEqual(scrolled_back, [])

    def test_scrolling_back_and_forth_is_stable(self):
        current = ["12:35:20 Получен предмет: Морион (1 шт.)", "12:35:21 Поднято 500 золота"]
        self.assertEqual(len(self.parse(*current)), 2)
        history = ["12:10:00 Получен предмет: Морион (1 шт.)"]
        self.assertEqual(self.parse(*history), [])
        self.assertEqual(self.parse(*current), [])

    def test_new_loot_counted_after_scrolling_back(self):
        self.parse("12:35:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(self.parse("12:10:00 Получен предмет: Морион (1 шт.)"), [])
        fresh = self.parse("12:36:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(fresh), 1)

    def test_primed_history_never_counted(self):
        self.parser.prime(["12:35:20 Получен предмет: Морион (1 шт.)"])
        self.assertEqual(self.parse("12:35:20 Получен предмет: Морион (1 шт.)"), [])
        self.assertEqual(self.parse("12:30:00 Получен предмет: Морион (1 шт.)"), [])

    def test_same_second_duplicates_survive_reread(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line, line)), 2)
        self.assertEqual(self.parse(line, line), [])

    def test_second_duplicate_in_next_frame_counted(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line)), 1)
        self.assertEqual(len(self.parse(line, line)), 1)

    def test_garbage_timestamp_does_not_block_new_loot(self):
        # Мусорные часы из OCR не должны сдвинуть границу свежести и отсечь лут.
        self.assertEqual(len(self.parse("99:99:99 Получен предмет: Морион (1 шт.)")), 1)
        self.assertEqual(len(self.parse("12:35:20 Получен предмет: Морион (1 шт.)")), 1)

    def test_bogus_future_time_is_not_newest(self):
        self.parser = ChatParser(
            self.book, clock=lambda: datetime(2026, 1, 1, 0, 29, 0)
        )
        self.assertEqual(
            len(self.parse("00:23:00 Получен предмет: Морион (1 шт.)")), 1
        )
        self.assertEqual(
            self.parse("9:22:25 Получен предмет: Морион (1 шт.)"), []
        )
        self.assertEqual(
            len(self.parse("00:29:00 Получен предмет: Морион (1 шт.)")), 1
        )

    def test_stuck_future_newest_is_recovered(self):
        self.parser = ChatParser(
            self.book, clock=lambda: datetime(2026, 1, 1, 0, 29, 0)
        )
        self.parser._newest = "9:22:25"
        self.assertEqual(
            len(self.parse("00:29:00 Получен предмет: Морион (1 шт.)")), 1
        )

    def test_scroll_shifted_frame_keeps_counting_new_lines(self):
        base = [
            "12:35:20 Получен предмет: Морион (1 шт.)",
            "12:35:21 Получен предмет: Морион (1 шт.)",
        ]
        self.assertEqual(len(self.parse(*base)), 2)
        shifted = base + ["12:35:22 Получен предмет: Морион (1 шт.)"]
        self.assertEqual(len(self.parse(*shifted)), 1)
        self.assertEqual(self.parse(*shifted), [])

    def test_midnight_wrap_keeps_counting(self):
        self.assertEqual(len(self.parse("23:59:58 Получен предмет: Морион (1 шт.)")), 1)
        wrapped = self.parse("00:00:05 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(wrapped), 1)
        self.assertEqual(wrapped[0].time, "00:00:05")

    def test_same_hour_regression_is_still_history(self):
        # 12:59 -> 12:01 это прокрутка назад, а не смена суток.
        self.assertEqual(len(self.parse("12:59:58 Получен предмет: Морион (1 шт.)")), 1)
        self.assertEqual(self.parse("12:01:05 Получен предмет: Морион (1 шт.)"), [])

    def test_ocr_noise_on_newest_line_is_not_new_loot(self):
        # Одна и та же строка в свежайшей секунде, но OCR её исказил.
        self.assertEqual(len(self.parse("23:36:01 Получен предмет: Сонные шары")), 1)
        self.assertEqual(self.parse("23:36:01 Получен предмет: Орбитула"), [])

    def test_ocr_noise_on_newest_second_with_three_lines(self):
        first = [
            "23:36:01 Получен предмет: Сонные шары",
            "23:36:01 Получен предмет: Желатин",
            "23:36:01 Получен предмет: Орбитула",
        ]
        self.assertEqual(len(self.parse(*first)), 3)
        noisy = [
            "23:36:01 Получен предмет: Сонные шары",
            "23:36:01 Получен предмет: Желатин",
            "23:36:01 Получен предмет: Мраунглис",
        ]
        self.assertEqual(self.parse(*noisy), [])

    def test_new_line_after_noisy_reread_still_counted(self):
        self.assertEqual(len(self.parse("23:36:01 Получен предмет: Сонные шары")), 1)
        # та же строка, но с искажённым названием, новым лутом не является
        self.assertEqual(self.parse("23:36:01 Получен предмет: Орбитула"), [])
        after = self.parse("23:36:02 Поднято 400 золота")
        self.assertEqual(len(after), 1)

    def test_latin_garbage_is_dropped(self):
        # «Foca» вместо «Роса», «one» вместо настоящего названия: латиницу, которую
        # не удалось привязать к базе, оригинальный парсер отбрасывал — повторяем.
        self.assertEqual(self.parse("23:46:23 Получен предмет: Foca"), [])
        self.assertEqual(self.parse("23:48:23 Получен предмет: one"), [])
        self.assertEqual(self.parser.dropped, 2)

    def test_fragment_without_time_is_dropped(self):
        # Рваный OCR рвёт строку на фрагменты без времени — лутом они не являются.
        self.assertEqual(
            len(
                self.parse(
                    "23:48:23 Получен предмет: Сухой лист",
                    "Получен предмет: Щепка 6",
                    "Получен предмет: Щепка Ю",
                    "Получен предмет: one",
                )
            ),
            1,
        )
        self.assertEqual(self.parser.duplicates, 0)

    def test_known_item_without_time_is_kept(self):
        # Обрезанный таймстамп у известного предмета терять нельзя.
        events = self.parse("Получен предмет: Морион (3 шт.)")
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].quantity, 3)

    def test_line_read_late_is_still_counted(self):
        """Строка, прочитанная OCR с опозданием, не становится историей.

        В первом кадре слово «золота» искажено, золото не разобрано, а более
        свежая секунда уже закрепилась. Во втором кадре строку читают верно —
        она не должна отбрасываться только потому, что её время позади.
        """
        self.parse(
            "12:34:56 Поднято 366 збуга =e",
            "12:34:57 Получен предмет: Морион",
        )
        late = self.parse("12:34:56 Поднято 366 золота")
        self.assertEqual(len(late), 1)
        self.assertIsInstance(late[0], GoldEvent)
        self.assertEqual(late[0].amount, 366)

    def test_line_read_late_does_not_duplicate(self):
        # Допуск не должен второй раз считать строку, которая уже посчитана.
        self.parse("12:34:56 Получен предмет: Морион")
        self.parse("12:34:57 Получен предмет: Ключ Каменный")
        self.assertEqual(self.parse("12:34:56 Получен предмет: Морион"), [])
        self.assertEqual(self.parse("12:34:56 Получен предмет: Морион"), [])

    def test_old_history_is_still_rejected(self):
        # Допуск касается только строк вблизи свежайшей: далеко ушедшую
        # историю прокрутки по-прежнему считать нельзя.
        self.parse("12:34:00 Получен предмет: Морион")
        self.parse("12:34:10 Получен предмет: Ключ Каменный")
        self.assertEqual(self.parse("12:34:00 Получен предмет: Морион"), [])
        # на границе допуска и дальше — уже история
        self.assertEqual(self.parse("12:34:04 Получен предмет: Морион"), [])


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_parser.py =====


===== FILE: tests/test_prices.py (131 lines, 5395 bytes) =====
import unittest

from loottrack.data.prices import normalize

from .base import TempDirCase


class NormalizeTests(unittest.TestCase):
    def test_case_and_punctuation(self):
        self.assertEqual(normalize("Ключ Каменный"), "ключ каменный")
        self.assertEqual(normalize("Ключ (Каменный)"), "ключ каменный")

    def test_yo_is_equal(self):
        self.assertEqual(normalize("Ёлка"), normalize("Елка"))

    def test_spaces_collapse(self):
        self.assertEqual(normalize("  Зелёный   мох "), "зеленый мох")


class PriceBookTests(TempDirCase, unittest.TestCase):
    def test_exact_match(self):
        book = self.make_book()
        match = book.resolve("Морион")
        self.assertTrue(match.found)
        self.assertEqual(match.canonical, "Морион")
        self.assertEqual(match.price, 9900)
        self.assertEqual(match.source, "exact")

    def test_case_and_punctuation_insensitive(self):
        book = self.make_book()
        self.assertEqual(book.resolve("мОРИОН!").canonical, "Морион")

    def test_fuzzy_typo(self):
        book = self.make_book()
        match = book.resolve("Мориоон")
        self.assertTrue(match.found)
        self.assertEqual(match.canonical, "Морион")

    def test_ocr_noise_suffix_is_matched(self):
        """Реальные примеры из старых сессий: мусор в конце названия."""
        book = self.make_book()
        cases = {
            "Клык орка ООО": "Клык орка",
            "Клык орка и О": "Клык орка",
            "Клык орка И ож о": "Клык орка",
            "Зеленый мох. р о": "Зелёный мох",
            "Зеленый мох. о ии -": "Зелёный мох",
            "Северный мох 0 о": "Северный мох",
        }
        for raw, expected in cases.items():
            with self.subTest(raw=raw):
                match = book.resolve(raw)
                self.assertTrue(match.found, f"{raw} -> {match}")
                self.assertEqual(normalize(match.canonical), normalize(expected))

    def test_unrelated_name_not_matched(self):
        book = self.make_book()
        match = book.resolve("Супер меч дракона")
        self.assertFalse(match.found)

    def test_short_name_not_matched(self):
        book = self.make_book()
        self.assertFalse(book.resolve("Zm").found)

    def test_cache_reused(self):
        book = self.make_book()
        first = book.resolve("Мориоон")
        second = book.resolve("Мориоон")
        self.assertIs(first, second)

    def test_alias_has_priority(self):
        book = self.make_book()
        book.add_alias("Клык орка ООО", "Клык орка")
        match = book.resolve("Клык орка ООО")
        self.assertEqual(match.source, "alias")
        self.assertEqual(match.price, 202)

    def test_alias_persisted(self):
        book = self.make_book()
        book.add_alias("Клык орка ООО", "Клык орка")
        self.assertIn("клык орка ооо", book.aliases)
        self.assertTrue((self.tmp / "aliases.json").exists())

    def test_remove_alias(self):
        book = self.make_book()
        book.add_alias("Мориоон", "Морион")
        book.remove_alias("Мориоон")
        self.assertNotIn("мориоон", book.aliases)
        self.assertEqual(book.resolve("Мориоон").source, "fuzzy")

    def test_add_reuses_canonical_name(self):
        book = self.make_book()
        match = book.add("морион", 12_000)
        self.assertEqual(match.canonical, "Морион")
        self.assertEqual(book.price_of("Морион"), 12_000)

    def test_add_new_item(self):
        book = self.make_book()
        book.add("Сундук с сокровищами", 500)
        self.assertEqual(book.price_of("Сундук с сокровищами"), 500)
        self.assertIn("Сундук с сокровищами", book.prices)

    def test_delete(self):
        book = self.make_book()
        self.assertTrue(book.delete("Морион"))
        self.assertIsNone(book.price_of("Морион"))
        self.assertFalse(book.delete("Морион"))

    def test_search_and_suggestions(self):
        book = self.make_book()
        names = [name for name, _ in book.search("мох")]
        self.assertEqual(sorted(names), ["Зеленый мох", "Северный мох"])
        self.assertTrue(book.suggestions("мо"))

    def test_prices_saved_sorted_desc(self):
        book = self.make_book()
        book.add("Сундук", 99_999)
        saved = self.tmp / "prices.json"
        import json

        data = json.loads(saved.read_text(encoding="utf-8"))
        self.assertEqual(next(iter(data)), "Сундук")

    def test_broken_prices_file_ignored(self):
        book = self.make_book(prices={"Хороший": 10, "Сломанный": "не число"})
        self.assertEqual(book.price_of("Хороший"), 10)
        self.assertIsNone(book.price_of("Сломанный"))


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_prices.py =====


===== FILE: tests/test_protocol.py (228 lines, 9652 bytes) =====
"""Тесты протокола движок ↔ внешний UI."""

import json
import unittest

from loottrack import protocol
from loottrack.domain.stats import SessionStats
from loottrack.models import GoldEvent, ItemEvent


class StatsMessageTests(unittest.TestCase):
    def setUp(self):
        self.stats = SessionStats()
        self.stats.apply(GoldEvent(1500, "12:00:00", "Неизвестно"))
        self.stats.apply(
            ItemEvent(
                name="Морион",
                raw_name="Морион",
                quantity=2,
                unit_price=9900,
                total=19800,
                time="12:01:00",
                location="Неизвестно",
            )
        )

    def test_stats_contains_snapshot_fields(self):
        message = protocol.stats_message(self.stats.snapshot(), last_event="+1,500 голд")
        self.assertEqual(message["t"], "stats")
        self.assertEqual(message["v"], 2)
        self.assertEqual(message["gold_picked"], 1500)
        self.assertEqual(message["items_value"], 19800)
        self.assertEqual(message["total"], 21300)
        self.assertEqual(message["items"], {"Морион": 2})
        self.assertEqual(message["last_event"], "+1,500 голд")

    def test_stats_flags(self):
        message = protocol.stats_message(
            self.stats.snapshot(),
            window_found=False,
            paused=True,
        )
        self.assertFalse(message["window_found"])
        self.assertTrue(message["paused"])
        self.assertNotIn("goal", message)

    def test_encode_is_single_line_utf8(self):
        line = protocol.encode(protocol.stats_message(self.stats.snapshot()))
        self.assertNotIn("\n", line)
        self.assertIn("Морион", line)
        self.assertEqual(json.loads(line)["total"], 21300)

    def test_unknown_count_semantics(self):
        self.stats.apply(
            ItemEvent(
                name="Клык",
                raw_name="Клык",
                quantity=3,
                unit_price=None,
                total=0,
                time="12:02:00",
                location="Неизвестно",
            )
        )
        message = protocol.stats_message(self.stats.snapshot())
        self.assertEqual(message["unknown_items"], 1)
        self.assertEqual(message["unknown_count"], 3)

    def test_stats_item_values_only_with_events_and_not_in_snapshot(self):
        snapshot = self.stats.snapshot()
        self.assertNotIn("item_values", snapshot.to_dict())
        plain = protocol.stats_message(snapshot)
        self.assertNotIn("item_values", plain)

        self.stats.apply(
            ItemEvent(
                name="Клык",
                raw_name="Клык",
                quantity=3,
                unit_price=None,
                total=0,
                time="12:02:00",
                location="Неизвестно",
            )
        )
        values = self.stats.item_values()
        self.assertEqual(values, {"Морион": 19_800})
        message = protocol.stats_message(self.stats.snapshot(), item_values=values)
        self.assertEqual(message["item_values"], {"Морион": 19_800})
        # item_values не попадает в сохраняемый снимок, даже если передан в stats.
        self.assertNotIn("item_values", self.stats.snapshot().to_dict())

    def test_stats_exp_and_kills_fields(self):
        self.stats.apply_kill("Кабан", 70)
        self.stats.apply_kill("Жук Носорог", 105)
        message = protocol.stats_message(
            self.stats.snapshot(), item_values=self.stats.item_values(), exp_enabled=True
        )
        self.assertEqual(message["exp"], 175)
        self.assertIn("exp_per_hour", message)
        self.assertEqual(message["kills"], {"Кабан": 1, "Жук Носорог": 1})
        self.assertTrue(message["exp_enabled"])
        self.assertTrue(message["exp_hud"])
        # «Скрыть из худа»: учёт идёт, но строки на HUD скрыты.
        hidden = protocol.stats_message(
            self.stats.snapshot(), exp_enabled=True, exp_hud=False
        )
        self.assertTrue(hidden["exp_enabled"])
        self.assertFalse(hidden["exp_hud"])
        # Полное выключение (в т.ч. старый вызов без exp_hud).
        off = protocol.stats_message(self.stats.snapshot(), exp_enabled=False)
        self.assertFalse(off["exp_enabled"])
        self.assertFalse(off["exp_hud"])
        # При выключенном учёте показ на HUD скрыт даже при exp_hud=True.
        off2 = protocol.stats_message(
            self.stats.snapshot(), exp_enabled=False, exp_hud=True
        )
        self.assertFalse(off2["exp_enabled"])
        self.assertFalse(off2["exp_hud"])
        # Опыт/убийства сохраняются в снимке (в отличие от item_values).
        self.assertEqual(self.stats.snapshot().to_dict()["kills"], {"Кабан": 1, "Жук Носорог": 1})

    def test_drop_animation_field(self):
        message = protocol.drop_message("Карта", 120_000, 50_000, "coins")
        self.assertEqual(message["animation"], "coins")
        self.assertEqual(message["total"], 120_000)

    def test_session_commands_are_accepted(self):        # Иначе headless молча отбрасывает команду, и UI «ничего не делает».
        for name in ("delete_session", "clear_history", "check_regions"):
            line = json.dumps({"t": "cmd", "v": 2, "name": name, "data": {}, "id": 1})
            parsed = protocol.parse_command(line)
            self.assertIsNotNone(parsed, name)
            self.assertEqual(parsed.name, name)


class EventMessageTests(unittest.TestCase):
    def test_drop(self):
        message = protocol.drop_message("Морион", 9900, 5000)
        self.assertEqual(message["t"], "drop")
        self.assertEqual(message["total"], 9900)
        self.assertEqual(message["threshold"], 5000)

    def test_notice(self):
        message = protocol.notice_message("Окно игры не найдено", "warn")
        self.assertEqual(message["level"], "warn")

    def test_session_saved(self):
        message = protocol.session_saved_message("session_1.json")
        self.assertEqual(message["file"], "session_1.json")

    def test_window(self):
        message = protocol.window_message(True, "Royal Quest")
        self.assertEqual(message["title"], "Royal Quest")


class CommandTests(unittest.TestCase):
    def test_round_trip_legacy(self):
        line = protocol.encode(protocol.command("bind_price", "Морион", "Морион", 9900))
        cmd = protocol.parse_command(line)
        self.assertEqual(cmd.name, "bind_price")
        self.assertEqual(
            cmd.data, {"raw": "Морион", "canonical": "Морион", "price": 9900}
        )
        self.assertIsNone(cmd.id)

    def test_zero_arg_command(self):
        line = protocol.encode(protocol.command("reset"))
        cmd = protocol.parse_command(line)
        self.assertEqual((cmd.name, cmd.data), ("reset", {}))

    def test_unknown_command_rejected(self):
        line = protocol.encode({"t": "cmd", "name": "rm_rf", "args": []})
        self.assertIsNone(protocol.parse_command(line))

    def test_wrong_arity_rejected(self):
        line = protocol.encode({"t": "cmd", "name": "bind_price", "args": ["a"]})
        self.assertIsNone(protocol.parse_command(line))

    def test_command_builder_validates(self):
        with self.assertRaises(ValueError):
            protocol.command("nope")
        with self.assertRaises(ValueError):
            protocol.command("bind_price", "a")

    def test_v2_request_round_trip(self):
        line = protocol.encode(
            protocol.request("set_price", {"name": "Морион", "price": 9900}, id=7)
        )
        cmd = protocol.parse_command(line)
        self.assertEqual(cmd.name, "set_price")
        self.assertEqual(cmd.data["price"], 9900)
        self.assertEqual(cmd.id, 7)

    def test_v2_unknown_command_rejected(self):
        line = protocol.encode({"t": "cmd", "name": "rm_rf", "data": {}})
        self.assertIsNone(protocol.parse_command(line))

    def test_v2_request_builder_validates(self):
        with self.assertRaises(ValueError):
            protocol.request("nope")

    def test_result_message(self):
        message = protocol.result_message(3, True, data={"x": 1})
        self.assertEqual(
            message, {"t": "result", "v": 2, "id": 3, "ok": True, "data": {"x": 1}}
        )
        error = protocol.result_message(3, False, error="плохо")
        self.assertFalse(error["ok"])
        self.assertEqual(error["error"], "плохо")
        self.assertNotIn("data", error)


class DecodeTests(unittest.TestCase):
    def test_garbage(self):
        self.assertIsNone(protocol.decode(""))
        self.assertIsNone(protocol.decode("   "))
        self.assertIsNone(protocol.decode("{not json"))
        self.assertIsNone(protocol.decode("[1,2,3]"))

    def test_plain_object(self):
        self.assertEqual(protocol.decode('{"t":"stats"}'), {"t": "stats"})

    def test_bom_is_ignored(self):
        self.assertEqual(protocol.decode('\ufeff{"t":"stats"}'), {"t": "stats"})


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_protocol.py =====


===== FILE: tests/test_sessions.py (129 lines, 5410 bytes) =====
import json
import unittest

from loottrack.data.sessions import SessionStore
from loottrack.domain.stats import SessionStats
from loottrack.models import GoldEvent, ItemEvent

from .base import TempDirCase


def snapshot_with(values):
    stats = SessionStats()
    for name, quantity, price in values:
        stats.apply(
            ItemEvent(
                name=name,
                raw_name=name,
                quantity=quantity,
                unit_price=price,
                total=price * quantity,
                time="12:00:00",
                location="Локация",
            )
        )
    stats.set_location("Локация")
    return stats


class SessionStoreTests(TempDirCase, unittest.TestCase):
    def setUp(self):
        super().setUp()
        self.store = SessionStore(directory=self.tmp / "sessions")

    def test_creates_directory(self):
        self.assertTrue((self.tmp / "sessions").is_dir())

    def test_save_writes_session_file(self):
        stats = snapshot_with([("Морион", 1, 9900)])
        path = self.store.save(stats.snapshot(), stats.event_log)
        self.assertTrue(path.exists())
        data = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(data["items"], {"Морион": 1})
        self.assertEqual(data["total"], 9900)
        self.assertIn("saved_at", data)
        self.assertEqual(len(data["event_log"]), 1)

    def test_history_entry_created(self):
        stats = snapshot_with([("Морион", 1, 9900)])
        self.store.save(stats.snapshot(), stats.event_log)
        history = self.store.history()
        self.assertEqual(len(history), 1)
        entry = history[0]
        self.assertEqual(entry["total"], 9900)
        self.assertEqual(entry["file"], self.store.current_file.name)
        self.assertEqual(entry["locations"], ["Локация"])
        self.assertEqual(entry["location"], "Локация")

    def test_repeated_save_updates_same_entry(self):
        stats = snapshot_with([("Морион", 1, 9900)])
        self.store.save(stats.snapshot(), stats.event_log)
        stats.apply(GoldEvent(500, "12:01:00", "Локация"))
        self.store.save(stats.snapshot(), stats.event_log)
        history = self.store.history()
        self.assertEqual(len(history), 1)
        self.assertEqual(history[0]["total"], 10_400)

    def test_history_is_newest_first(self):
        for value in (100, 200, 300):
            store = SessionStore(directory=self.tmp / "sessions")
            stats = snapshot_with([("Морион", 1, value)])
            store.save(stats.snapshot(), stats.event_log)
        history = SessionStore(directory=self.tmp / "sessions").history()
        self.assertEqual([e["items_value"] for e in history], [300, 200, 100])

    def test_best_session(self):
        for value, elapsed in ((100, 3600), (900, 10), (400, 600)):
            store = SessionStore(directory=self.tmp / "sessions")
            stats = snapshot_with([("Морион", 1, value)])
            stats.started_at -= elapsed
            store.save(stats.snapshot(), stats.event_log)
        best = SessionStore(directory=self.tmp / "sessions").best()
        self.assertEqual(best["items_value"], 900)

    def test_best_on_empty_history(self):
        self.assertIsNone(self.store.best())

    def test_known_locations(self):
        stats = snapshot_with([("Морион", 1, 100)])
        self.store.save(stats.snapshot(), stats.event_log)
        self.assertIn("Локация", self.store.known_locations())

    def test_known_locations_skips_unknown(self):
        self.write_json("sessions/history.json", [{"location": "Неизвестно", "locations": []}])
        store = SessionStore(directory=self.tmp / "sessions")
        self.assertEqual(store.known_locations(), set())

    def test_load_session_rejects_history(self):
        self.assertIsNone(self.store.load_session("history.json"))
        self.assertIsNone(self.store.load_session("../prices.json"))

    def test_event_log_is_capped(self):
        stats = SessionStats()
        for _ in range(900):
            stats.apply(GoldEvent(1, "12:00:00", "Локация"))
        path = self.store.save(stats.snapshot(), stats.event_log)
        data = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(len(data["event_log"]), 800)

    def test_corrupt_history_is_ignored(self):
        (self.tmp / "sessions").mkdir(exist_ok=True)
        (self.tmp / "sessions" / "history.json").write_text("{ битый json", encoding="utf-8")
        store = SessionStore(directory=self.tmp / "sessions")
        self.assertEqual(store.history(), [])

    def test_save_includes_exp_and_kills(self):
        stats = SessionStats()
        stats.apply_kill("Кабан", 70)
        stats.apply_kill("Кабан", 124)
        path = self.store.save(stats.snapshot(), stats.event_log)
        data = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(data["exp"], 194)
        self.assertIn("exp_per_hour", data)
        self.assertEqual(data["kills"], {"Кабан": 2})
        # Журнал событий не засоряется убийствами.
        self.assertEqual(data["event_log"], [])


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_sessions.py =====


===== FILE: tests/test_stats.py (248 lines, 11766 bytes) =====
import time
import unittest

from loottrack.domain.stats import UNKNOWN_LOCATION, SessionStats
from loottrack.models import GoldEvent, ItemEvent


def item(name, quantity=1, price=100, total=None):
    return ItemEvent(
        name=name,
        raw_name=name,
        quantity=quantity,
        unit_price=price,
        total=price * quantity if total is None else total,
        time="12:00:00",
        location=UNKNOWN_LOCATION,
    )


class StatsTests(unittest.TestCase):
    def setUp(self):
        self.stats = SessionStats()

    def test_gold_only(self):
        self.stats.apply(GoldEvent(1000, "12:00:00", UNKNOWN_LOCATION))
        self.assertEqual(self.stats.gold, 1000)
        self.assertEqual(self.stats.total, 1000)
        self.assertEqual(self.stats.last_event, "+1,000 голд")

    def test_item_accumulates(self):
        self.stats.apply(item("Морион", 1, 9900))
        self.stats.apply(item("Морион", 2, 9900))
        self.assertEqual(self.stats.items["Морион"], 3)
        self.assertEqual(self.stats.items_value, 29_700)
        self.assertEqual(self.stats.total, 29_700)
        self.assertEqual(self.stats.snapshot().unique_items, 1)
        self.assertEqual(self.stats.snapshot().items_count, 3)

    def test_unknown_item_tracked_separately(self):
        self.stats.apply(item("Непонятная вещь", price=None, total=0))
        self.assertEqual(self.stats.unknown["Непонятная вещь"], 1)
        self.assertEqual(self.stats.items_value, 0)

    def test_snapshot_counts_unknown_items(self):
        # Раньше неизвестные не входили в «подобрано предметов».
        self.stats.apply(item("Морион", 2, 9900))
        self.stats.apply(item("Непонятная вещь", price=None, total=0))
        self.stats.apply(item("Ещё одна вещь", price=None, total=0))
        snap = self.stats.snapshot()
        self.assertEqual(snap.items_count, 4)
        self.assertEqual(snap.unique_items, 3)

    def test_reprice_updates_items_value(self):
        self.stats.apply(item("Карта Борозубки", 1, 1_600_000))
        self.assertEqual(self.stats.items_value, 1_600_000)
        prices = {"Карта Борозубки": 2_470}
        self.stats.reprice(lambda name: prices.get(name))
        self.assertEqual(self.stats.items_value, 2_470)
        self.assertEqual(self.stats.total, 2_470)
        self.assertEqual(self.stats.event_log[-1]["price"], 2_470)
        self.assertEqual(self.stats.event_log[-1]["total"], 2_470)

    def test_pause_stops_elapsed_and_per_hour(self):
        from unittest.mock import patch

        with patch("loottrack.domain.stats.time.monotonic") as clock:
            clock.return_value = 0.0
            stats = SessionStats()
            stats.apply(GoldEvent(7200, "12:00:00", UNKNOWN_LOCATION))
            clock.return_value = 10.0
            self.assertEqual(stats.elapsed, 10)
            stats.pause()
            clock.return_value = 40.0
            self.assertEqual(stats.elapsed, 10, "на паузе время не идёт")
            stats.resume()
            clock.return_value = 45.0
            self.assertEqual(stats.elapsed, 15)
            # 7200 за 15 активных секунд = 1 728 000 в час.
            self.assertEqual(stats.per_hour, 1_728_000)

    def test_reset_while_paused_keeps_pause(self):
        from unittest.mock import patch

        with patch("loottrack.domain.stats.time.monotonic") as clock:
            clock.return_value = 100.0
            stats = SessionStats()
            stats.pause()
            clock.return_value = 110.0
            stats.reset()
            self.assertEqual(stats.elapsed, 0)
            self.assertEqual(stats.per_hour, 0)
            clock.return_value = 140.0
            self.assertEqual(stats.elapsed, 0, "сброс на паузе не запускает время")
            self.assertEqual(stats.per_hour, 0)
            stats.resume()
            clock.return_value = 145.0
            self.assertEqual(stats.elapsed, 5, "после resume время идёт с нуля")
            stats.reset()
            clock.return_value = 155.0
            self.assertEqual(stats.elapsed, 10, "сброс без паузы идёт как раньше")

    def test_bind_price_moves_unknown_to_known(self):
        self.stats.apply(item("Непонятная вещь", 2, None, 0))
        qty = self.stats.bind_price("Непонятная вещь", "Непонятная вещь", 500)
        self.assertEqual(qty, 2)
        self.assertEqual(self.stats.items["Непонятная вещь"], 2)
        self.assertEqual(self.stats.items_value, 1000)
        self.assertNotIn("Непонятная вещь", self.stats.unknown)

    def test_bind_price_to_other_name(self):
        self.stats.apply(item("Морпон", 1, None, 0))
        self.stats.bind_price("Морпон", "Морион", 9900)
        self.assertEqual(self.stats.items["Морион"], 1)
        self.assertEqual(self.stats.items_value, 9900)
        self.assertEqual(self.stats.unknown, {})

    def test_bind_unknown_name_returns_zero(self):
        self.assertEqual(self.stats.bind_price("Нету", "Морион", 100), 0)

    def test_remove_and_clear_unknown(self):
        self.stats.apply(item("А", price=None, total=0))
        self.stats.apply(item("Б", price=None, total=0))
        self.assertEqual(self.stats.remove_unknown("А"), 1)
        self.assertEqual(self.stats.clear_unknown(), 1)
        self.assertEqual(self.stats.unknown, {})

    def test_location_tracking(self):
        self.assertTrue(self.stats.set_location("Столица Варлонов"))
        self.assertEqual(self.stats.location, "Столица Варлонов")
        self.assertFalse(self.stats.set_location("Столица Варлонов"))
        self.stats.apply(GoldEvent(5000, "12:00:00", "Столица Варлонов"))
        summary = self.stats.location_summary()
        self.assertEqual(len(summary), 1)
        self.assertEqual(summary[0].location, "Столица Варлонов")
        self.assertEqual(summary[0].total, 5000)
        self.assertTrue(summary[0].is_current)

    def test_location_split_on_change(self):
        self.stats.set_location("Первая")
        self.stats.apply(GoldEvent(1000, "12:00:00", "Первая"))
        self.stats.set_location("Вторая")
        self.stats.apply(GoldEvent(3000, "12:00:01", "Вторая"))
        summary = {s.location: s for s in self.stats.location_summary()}
        self.assertEqual(summary["Первая"].total, 1000)
        self.assertEqual(summary["Вторая"].total, 3000)

    def test_unknown_location_not_reported(self):
        self.stats.apply(GoldEvent(100, "12:00:00", UNKNOWN_LOCATION))
        self.assertEqual(self.stats.location_summary(), [])

    def test_event_log_recorded(self):
        self.stats.apply(item("Морион", 1, 9900))
        self.stats.apply(GoldEvent(100, "12:00:00", UNKNOWN_LOCATION))
        self.assertEqual(len(self.stats.event_log), 2)
        self.assertEqual(self.stats.event_log[0]["type"], "item")
        self.assertEqual(self.stats.event_log[1]["type"], "gold")

    def test_snapshot_dict_shape(self):
        self.stats.apply(item("Морион", 1, 9900))
        data = self.stats.snapshot().to_dict()
        for key in (
            "gold_picked", "items_value", "total", "per_hour", "items_count", "unique_items",
            "unknown_items", "elapsed_seconds", "items", "unknown", "location", "location_stats",
        ):
            self.assertIn(key, data)
        self.assertEqual(data["items"], {"Морион": 1})
        # item_values — только поле протокола stats, не сохраняемого снимка.
        self.assertNotIn("item_values", data)

    def test_item_values_sums_resolved_events_only(self):
        self.stats.apply(item("Морион", 1, 9900))
        self.stats.apply(item("Морион", 2, 9900))
        self.stats.apply(item("Клык", 3, 100))
        self.stats.apply(item("Неизвестная вещь", 2, None, 0))
        self.assertEqual(self.stats.item_values(), {"Морион": 29_700, "Клык": 300})

    def test_item_values_follows_bind_and_reprice(self):
        self.stats.apply(item("Морпон", 2, None, 0))
        self.assertEqual(self.stats.item_values(), {})
        self.stats.bind_price("Морпон", "Морион", 500)
        self.assertEqual(self.stats.item_values(), {"Морион": 1_000})
        self.stats.reprice(lambda name: 700 if name == "Морион" else None)
        self.assertEqual(self.stats.item_values(), {"Морион": 1_400})

    def test_per_hour_zero_at_start(self):
        self.assertEqual(self.stats.per_hour, 0)

    def test_per_hour_positive(self):
        self.stats.started_at -= 10
        self.stats.apply(GoldEvent(3600, "12:00:00", UNKNOWN_LOCATION))
        self.assertGreater(self.stats.per_hour, 100_000)

    def test_reset_clears_everything(self):
        self.stats.apply(item("Морион", 1, 9900))
        self.stats.set_location("Первая")
        self.stats.reset()
        snapshot = self.stats.snapshot()
        self.assertEqual(snapshot.total, 0)
        self.assertEqual(snapshot.location, UNKNOWN_LOCATION)
        self.assertEqual(self.stats.event_log, [])
        self.assertEqual(snapshot.location_stats, ())

    def test_gold_history_samples(self):
        for _ in range(5):
            self.stats.apply(GoldEvent(100, "12:00:00", UNKNOWN_LOCATION))
        self.assertLessEqual(len(self.stats.gold_history), 1)
        self.stats._last_history = 0.0
        self.stats.apply(GoldEvent(100, "12:00:01", UNKNOWN_LOCATION))
        self.assertEqual(len(self.stats.gold_history), 2)
        self.assertEqual(self.stats.gold_history[-1][1], self.stats.total)

    def test_elapsed_is_non_negative(self):
        self.assertGreaterEqual(self.stats.elapsed, 0)
        time.sleep(0.01)

    def test_exp_kills_and_exp_per_hour(self):
        from unittest.mock import patch

        with patch("loottrack.domain.stats.time.monotonic") as clock:
            clock.return_value = 0.0
            stats = SessionStats()
            stats.apply_kill("Кабан", 70)
            stats.apply_kill("Кабан", 124)
            stats.apply_kill("Луговая Жужа", 14)
            stats.apply_kill("Мерцающая Жужа", 0)
            self.assertEqual(stats.exp, 208)
            self.assertEqual(
                stats.kills, {"Кабан": 2, "Луговая Жужа": 1, "Мерцающая Жужа": 1}
            )
            clock.return_value = 10.0
            self.assertEqual(stats.exp_per_hour, 208 * 360)
            stats.pause()
            clock.return_value = 40.0
            self.assertEqual(stats.exp_per_hour, 208 * 360, "на паузе опыт в час заморожен")
            snap = stats.snapshot()
            self.assertEqual(snap.exp, 208)
            self.assertEqual(snap.exp_per_hour, 208 * 360)
            self.assertEqual(
                snap.kills, {"Кабан": 2, "Луговая Жужа": 1, "Мерцающая Жужа": 1}
            )
            stats.reset()
            self.assertEqual(stats.exp, 0)
            self.assertEqual(stats.kills, {})
            self.assertEqual(stats.exp_per_hour, 0)


if __name__ == "__main__":
    unittest.main()
===== END FILE: tests/test_stats.py =====


===== FILE: tests/test_trace.py (57 lines, 2484 bytes) =====
"""Трассировка обязана объяснять, почему строка не стала лутом."""

import unittest

from loottrack import trace
from loottrack.domain.parser import ChatParser

from .base import TempDirCase


class TraceTests(TempDirCase, unittest.TestCase):
    def setUp(self):
        super().setUp()
        trace.disable()
        self.path = trace.setup(True, self.tmp / "trace.log")
        self.assertIsNotNone(self.path)
        self.parser = ChatParser(self.make_book())

    def tearDown(self):
        trace.disable()
        super().tearDown()

    def read(self) -> str:
        return self.path.read_text(encoding="utf-8")

    def test_accept_and_reject_reasons_are_written(self):
        self.parser.parse_frame(
            [
                "12:34:56 Получен предмет: Морион",
                "12:34:56 Получен предмет: Foca",
                "12:34:56 Нет места в рюкзаке",
            ],
            "Локация",
        )
        text = self.read()
        self.assertIn("ПРИНЯТО: item 'Морион'", text)
        self.assertIn("ПРОПУСК: латиница, предмет не найден: 'Foca'", text)
        self.assertIn("не разобрано", text)

    def test_missing_time_with_unknown_item_is_explained(self):
        self.parser.parse_frame(["Получен предмет: Незнакомый"], "Локация")
        self.assertIn("не прочитано время, а предмет не известен", self.read())

    def test_duplicate_explains_which_row_was_taken(self):
        self.parser.parse_frame(["12:34:56 Получен предмет: Морион"], "Локация")
        self.parser.parse_frame(["12:34:56 Получен предмет: Морион"], "Локация")
        self.assertIn("строка 1 секунды 12:34:56 уже учтена", self.read())

    def test_nothing_written_when_disabled(self):
        trace.disable()
        self.parser.parse_frame(["12:34:56 Получен предмет: Морион"], "Локация")
        self.assertEqual(self.read().strip(), "")

    def test_disabled_by_default_does_not_break_parsing(self):
        trace.disable()
        events = self.parser.parse_frame(["12:34:56 Получен предмет: Морион"], "Локация")
        self.assertEqual(len(events), 1)
===== END FILE: tests/test_trace.py =====


===== FILE: tools/fx-studio/README.md (97 lines, 10826 bytes) =====
# LootTrack FX Studio (офлайн, для разработки)

Отдельная студия для эффектов дропа. В приложение не встраивается и в Portable не попадает —
это инструмент разработчика. Открывается двойным кликом по `index.html` в Chrome/Edge/любом
современном браузере: сборка, npm, сервер и интернет не нужны.

## Как работаем

1. **Промпт в чат модели** («залп искр», «золотой дождь», «фейерверк на весь экран», референс,
   скриншот/описание) → модель пишет JSON эффекта в `effects/<id>.json` (или присылает текстом).
2. **Смотрим в студии:** «Открыть JSON…» (или перетащить файл на страницу / вставить JSON в поле
   «JSON» и нажать «Применить из текста»).
3. **Крутим руками:** ползунки/числа у каждого слоя, цвет, палитра, задержка старта, сид слоя;
   добавление/удаление/порядок слоёв; длительность, id и название эффекта. Фон — тёмный,
   шахматка, светлый или скриншот игры; баннер «ДОРОГОЙ ДРОП» с тестовым именем/суммой.
4. **Возвращаем результат:** «Сохранить JSON» (файл `<id>.json`) или «Копировать» → отдать в чат
   модели. Модель кладёт файл в `effects/` и пересобирает приложение.

## Управление

- `▶/⏸` (пробел), `↺ Повтор` (`R`), перемотка таймлайном, скорость `0.25×/0.5×/1×/2×`, `цикл`.
- `Интенсивность` (50–200%) — как настройка «Интенсивность, %» в приложении: множитель количества частиц слоёв (карты, монеты, искры, фейерверк, метеоры, конфетти, звёзды).
- `Ники для надписей` (поле справа, через запятую, до 3) — предпросмотр полупрозрачных
  надписей «Спасибо, <ник>!» без фона в разных местах по краям (как в приложении при ценном
  дропе; пусто — скрыть).
- `Сид`: одинаковый сид даёт одинаковую картинку; `RND` — случайный (проверить другой расклад).
- Примеры (`Пример` → «Загрузить пример») — копии всех эффектов из `effects/*.json`
  (`presets.js` собирается скриптом `build_presets.py` из `effects/*.json`). Hash-ссылка
  `index.html#sparks&t=800&seed=7&intensity=1.5` открывает пример на нужном кадре.

## Формат эффекта (`effects/<id>.json`)

```json
{
  "version": 1,
  "id": "cards",
  "name": "Карты",
  "duration_ms": 2200,
  "layers": [
    { "type": "cards", "delay_ms": 0, "seed": 0, "count": 16, "speed_min": 0.75,
      "speed_max": 1.4, "size": 64, "alpha": 0.95, "fade": 0.55, "safe_radius": 300,
      "sway_px": 18, "sway_cycles": 1.2, "tilt_deg": 7 }
  ]
}
```

Общие поля слоя: `type`, `delay_ms` (0–5000), `seed` (сдвиг сида слоя).
Типы слоёв (дефолты и диапазоны — в `renderer.js`, `FX.TYPES`, они же в `ui-rune/src/fx.rs`):

Стиль — Royal Quest: золото, тёплые искры, холодные молнии, магические звёзды; центр экрана по
возможности свободен (лучи/искры расходятся от центра наружу, падающее и метеоры обходят центр).
**Иконки в студии — настоящие из приложения:** `assets.js` собирается `build_assets.py` из
`ui-rune/assets` (`card.png`, `gold.png`, `trophy.png`, `gear.png`, `consumable.png`,
`resource.png`, `items.png`, `exp.png`, `unknown.png`, `royal/slot32.png`, `royal/logo.png`);
карты, монеты, добыча и карточка дропа рисуются ими же (как в `LootTrack.exe`).
**Карточка дропа** (вверху экрана, как в приложении): тёмная панель с золотой рамкой, слот с
иконкой типа предмета и пульсирующим свечением, заголовок `ДОРОГОЙ ДРОП` и название предмета
крупно (Palatino Linotype/Georgia) — **без стоимости**; вход с подъездом/масштабом и плавное
затухание. В панели студии можно выбрать название и иконку типа (авто/карта/монета/трофей/
экипировка/расходник/ресурс/сумка); в приложении тип приходит из движка (категория предмета).

| type | что рисует |
| --- | --- |
| `rings` | кольца из центра наружу: мягкое свечение + тонкое яркое ядро (`count`, `start_radius`, `end_radius`, `width`, `color`, `alpha`, `glow`, `stagger`) |
| `cards` | падающие карты с покачиванием и наклоном (`count`, `speed_min/max`, `size`, `alpha`, `fade`, `safe_radius`, `sway_px`, `sway_cycles`, `tilt_deg`) |
| `coins` | падающие монеты: покачивание, наклон и вращение вокруг оси (сжатие по X) (`count`, `speed_min/max`, `size_min/max`, `alpha`, `fade`, `safe_radius`, `spin_cycles`, `sway_px`, `sway_cycles`, `tilt_deg`) |
| `sparks` | светящиеся искры с ядром и шлейфом из 2 точек; стартуют с кольца вокруг центра (`count`, `origin_x/y`, `start_radius`, `angle_min/max`, `speed_min/max`, `gravity`, `size_min/max`, `trail_length`, `color`, `alpha`, `life_ms`, `spawn_ms`) |
| `fireworks` | взрывы в верхней части: вспышка-заря, частицы с хвостиками, внутреннее кольцо (`bursts`, `particles`, `burst_delay_ms`, `colors[]`, `x_min/max`, `y_min/max`, `speed_min/max`, `inner_ratio`, `gravity`, `size_min/max`, `trail_length`, `flash_size`, `alpha`, `life_ms`) |
| `meteors` | метеоры: яркая голова + длинный сужающийся хвост, пылинки; из верхних углов в обе стороны (`side_spawn` — чекбокс), (`count`, `angle_deg`, `speed_min/max`, `length`, `thickness`, `color`, `alpha`, `spawn_ms`, `life_ms`) |
| `lightning` | ветвящиеся молнии волнами: свечение + ядро + белая сердцевина, двойное мерцание, вспышка в точке удара (`bolts`, `waves`, `interval_ms`, `spawn_ms`, `life_ms`, `x_min/max`, `y_top`, `y_bottom`, `segments`, `jitter`, `branches`, `thickness`, `color`, `alpha`) |
| `confetti` | бумажные прямоугольники с бликом: кувыркаются (вращение + сжатие), покачиваются, обходят центр (`count`, `colors[]`, `size_min/max`, `speed_min/max`, `sway_px`, `sway_cycles`, `spin_cycles`, `alpha`, `fade`, `ratio`, `safe_radius`) |
| `stars` | настоящие звёзды: 4-лучевые искорки и 5-конечные звёзды, свечение, мерцание; центр свободен (`count`, `colors[]`, `size_min/max`, `spawn_ms`, `life_ms`, `x_min/max`, `y_min/max`, `center_radius`, `five_point_ratio`, `alpha`) |
| `fountain` | фонтан монет: настоящие `gold.png` вылетают из кольца вокруг центра вверх/в стороны, гравитация, вращение (`count`, `start_radius`, `angle_min/max`, `speed_min/max`, `gravity`, `size_min/max`, `spin_speed`, `glow`, `alpha`, `spawn_ms`, `life_ms`) |
| `loot` | дождь добычи: падают иконки `trophy/gear/consumable/resource/items` с покачиванием/наклоном, обходят центр (`count`, `speed_min/max`, `size_min/max`, `sway_px`, `sway_cycles`, `tilt_deg`, `alpha`, `fade`, `safe_radius`) |
| `vortex` | вихрь карт: настоящие `card.png` кружат по орбите вокруг центра и разлетаются (`count`, `radius_start`, `radius_end`, `turns`, `wobble_px`, `size_min/max`, `spin_cycles`, `clockwise` — чекбокс, `alpha`, `fade`) |
| `flash` | мягкая вспышка на весь экран (`color`, `alpha`, `fade_p`) |

В одном эффекте можно комбинировать любые слои — например, `rings` + `sparks` + `flash`.
В пороге настроек можно отметить несколько эффектов-файлов галочками: они запустятся
одновременно (слои всех выбранных эффектов складываются в один кадр).

## Как эффект попадает в приложение

- Файл `effects/<id>.json` кладётся в `effects/` проекта и пересобирается Portable: файлы
  копируются в `dist/LootTrackPortable/effects/` и в zip.
- Приложение подхватывает `effects/*.json` рядом с `LootTrack.exe` (и в `data_dir/effects`)
  при старте; файл с тем же `id` заменяет встроенный, новый `id` добавляется в список галочек.
  Встроенные копии (`effects/*.json`) зашиты в exe и работают, даже если папки нет.
- Спрайты карт/монет в студии — упрощённые рисунки для превью; в приложении рисуются
  настоящие иконки. Формулы позиций/прозрачности/масштаба одинаковые.

## Пересобрать примеры после правки `effects/`

```
.venv\Scripts\python.exe tools\fx-studio\build_presets.py
.venv\Scripts\python.exe tools\fx-studio\build_assets.py
```
===== END FILE: tools/fx-studio/README.md =====
