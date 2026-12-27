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
