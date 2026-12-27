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
