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
