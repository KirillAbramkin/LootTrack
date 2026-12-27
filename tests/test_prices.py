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
