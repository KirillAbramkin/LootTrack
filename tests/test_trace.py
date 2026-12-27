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
