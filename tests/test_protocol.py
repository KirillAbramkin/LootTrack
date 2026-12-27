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
