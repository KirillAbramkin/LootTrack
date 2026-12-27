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
