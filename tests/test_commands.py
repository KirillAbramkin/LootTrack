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