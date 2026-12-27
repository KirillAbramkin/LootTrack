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
