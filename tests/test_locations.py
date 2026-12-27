import unittest

from loottrack.data.locations import LocationBook


class LocationBookTests(unittest.TestCase):
    def test_plain_name_accepted(self):
        book = LocationBook()
        self.assertEqual(book.accept("Столица Варлонов"), "Столица Варлонов")

    def test_case_and_spaces(self):
        book = LocationBook()
        book.accept("Столица Варлонов")
        self.assertEqual(book.accept("  СТОЛИЦА   варлонов "), "Столица Варлонов")

    def test_yo_normalized(self):
        book = LocationBook()
        book.accept("Зелёная Роща")
        self.assertEqual(book.accept("Зеленая Роща"), "Зелёная Роща")

    def test_ocr_jitter_stays_on_known_name(self):
        book = LocationBook({"Столица Варлонов"})
        self.assertEqual(book.accept("Столица Варлово"), "Столица Варлонов")

    def test_latin_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("8 CF ENG a"))
        self.assertEqual(book.rejected, 1)

    def test_digits_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("Зона 3 -5"))
        self.assertIsNone(book.accept("3-4-5"))

    def test_too_short_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("Оп"))
        self.assertIsNone(book.accept("Г"))

    def test_too_long_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("А" * 40))

    def test_empty_rejected(self):
        book = LocationBook()
        self.assertIsNone(book.accept("   "))

    def test_new_names_are_learned(self):
        book = LocationBook()
        book.accept("Первая локация")
        self.assertIn("Первая локация", book.known)

    def test_trimmed_punctuation(self):
        book = LocationBook()
        self.assertEqual(book.accept(" Столица Варлонов. "), "Столица Варлонов")


if __name__ == "__main__":
    unittest.main()
