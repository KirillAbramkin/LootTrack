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
