import unittest
from datetime import datetime

from loottrack.domain.parser import ChatParser
from loottrack.models import GoldEvent, ItemEvent

from .base import TempDirCase


class ParserTests(TempDirCase, unittest.TestCase):
    def setUp(self):
        super().setUp()
        self.book = self.make_book()
        self.parser = ChatParser(
            self.book, clock=lambda: datetime(2026, 1, 1, 12, 35, 0)
        )

    def parse(self, *lines, location="Локация"):
        return self.parser.parse_frame(list(lines), location)

    def test_item_line(self):
        events = self.parse("12:34:56 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(events), 1)
        event = events[0]
        self.assertIsInstance(event, ItemEvent)
        self.assertEqual(event.name, "Морион")
        self.assertEqual(event.quantity, 1)
        self.assertEqual(event.total, 9900)
        self.assertEqual(event.location, "Локация")

    def test_item_line_without_colon(self):
        events = self.parse("12:34:56 Получен предмет Морион")
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].name, "Морион")

    def test_truncated_timestamp_keeps_item(self):
        """Область чата, сдвинутая вправо, срезает начало строки.

        Таймстамп «12:34:56» приходит как «4:56» — с одним двоеточием. Такая
        строка не должна теряться: количество обязано распознаваться, а время
        берётся последнее разобранное, как в исходной версии приложения.
        """
        events = self.parse(
            "12:34:56 Получен предмет: Морион (1 шт.)",
            "4:57 Получен предмет: Морион (3 шт.)",
        )
        self.assertEqual(len(events), 2)
        self.assertEqual(events[1].name, "Морион")
        self.assertEqual(events[1].quantity, 3)
        self.assertEqual(events[1].time, "12:34:56")

    def test_truncated_timestamp_keeps_gold(self):
        events = self.parse(
            "12:34:56 Поднято 1 250 золота",
            "4:57 Поднято 300 золота",
        )
        self.assertEqual(len(events), 2)
        self.assertIsInstance(events[1], GoldEvent)
        self.assertEqual(events[1].amount, 300)

    def test_gold_with_ocr_zopota(self):
        # В Эндинополисе OCR читает «золота» как «зопота».
        events = self.parse("00:27:43 Поднято 375 зопота ®")
        self.assertEqual(len(events), 1)
        self.assertIsInstance(events[0], GoldEvent)
        self.assertEqual(events[0].amount, 375)

    def test_quantity_is_stripped_from_name(self):
        events = self.parse("12:34:56 Получен предмет: Ключ Каменный (3 шт.)")
        self.assertEqual(events[0].name, "Ключ Каменный")
        self.assertEqual(events[0].quantity, 3)
        self.assertEqual(events[0].total, 4500)

    def test_ocr_letter_quantity(self):
        self.assertEqual(self.parse("12:34:56 Получен предмет: Ключ Каменный (ХО шт.)")[0].quantity, 10)
        self.assertEqual(self.parse("12:34:57 Получен предмет: Ключ Каменный (Х2 шт.)")[0].quantity, 12)

    def test_multiplier_form(self):
        events = self.parse("12:34:58 Получен предмет: Ключ Каменный х3")
        self.assertEqual(events[0].name, "Ключ Каменный")
        self.assertEqual(events[0].quantity, 3)

    def test_ocr_digit_fixes(self):
        self.assertEqual(self.parse("12:34:56 Получен предмет: Ключ Каменный (ЗО шт.)")[0].quantity, 30)
        self.assertEqual(self.parse("12:34:57 Получен предмет: Ключ Каменный (бО шт.)")[0].quantity, 60)

    def test_quantity_glued_to_name_is_not_counted(self):
        """Реальный мусор OCR: «Морион 8бшт» — 8 не является количеством."""
        events = self.parse("12:34:59 Получен предмет: Морион 8бшт")
        self.assertEqual(events[0].quantity, 1)
        self.assertTrue(events[0].resolved)
        self.assertEqual(events[0].name, "Морион")

    def test_gold_line(self):
        events = self.parse("12:35:00 Поднято 1 250 золота")
        self.assertEqual(len(events), 1)
        self.assertIsInstance(events[0], GoldEvent)
        self.assertEqual(events[0].amount, 1250)

    def test_gold_line_without_spaces(self):
        events = self.parse("12:35:00 Поднято 1250 золота")
        self.assertEqual(events[0].amount, 1250)

    def test_unknown_item_has_no_price(self):
        events = self.parse("12:35:10 Получен предмет: Неизвестный артефакт (1 шт.)")
        event = events[0]
        self.assertFalse(event.resolved)
        self.assertEqual(event.unit_price, None)
        self.assertEqual(event.total, 0)
        self.assertEqual(event.name, "Неизвестный артефакт")

    def test_ocr_noise_resolves_to_price(self):
        events = self.parse("12:35:10 Получен предмет: Клык орка ООО (1 шт.)")
        self.assertTrue(events[0].resolved)
        self.assertEqual(events[0].name, "Клык орка")
        self.assertEqual(events[0].total, 202)

    def test_transliteration_resolves(self):
        events = self.parse("12:35:10 Получен предмет: Moрион (1 шт.)")
        self.assertTrue(events[0].resolved)
        self.assertEqual(events[0].name, "Морион")

    def test_garbage_is_dropped(self):
        events = self.parse(
            "12:35:10 Получен предмет: .. (1 шт.)",
            "12:35:11 Получен предмет: 1234 (1 шт.)",
            "не то и не это",
        )
        self.assertEqual(events, [])
        self.assertEqual(self.parser.dropped, 2)

    def test_duplicate_line_ignored(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line)), 1)
        self.assertEqual(len(self.parse(line)), 0)
        self.assertEqual(self.parser.duplicates, 1)

    def test_same_line_twice_in_one_frame(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line, line)), 2)

    def test_same_item_different_time_counted(self):
        first = self.parse("12:35:20 Получен предмет: Морион (1 шт.)")
        second = self.parse("12:36:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(first) + len(second), 2)

    def test_prime_skips_existing_lines(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(self.parser.prime([line]), 1)
        self.assertEqual(self.parse(line), [])

    def test_prime_allows_new_lines(self):
        self.parser.prime(["12:35:20 Получен предмет: Морион (1 шт.)"])
        events = self.parse("12:36:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(events), 1)

    def test_reset_allows_counting_again(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.parse(line)
        self.assertEqual(self.parse(line), [])
        self.parser.reset()
        self.assertEqual(len(self.parse(line)), 1)

    def test_seen_cache_is_bounded(self):
        for minute in range(60, 200):
            self.parse(f"12:{minute % 60:02d}:{minute % 60:02d} Получен предмет: Морион (1 шт.)")
        self.assertLessEqual(len(self.parser._seen), 2000 + 1000)

    def test_mixed_frame(self):
        events = self.parse(
            "12:35:20 Получен предмет: Морион (1 шт.)",
            "12:35:21 Поднято 500 золота",
            "12:35:22 Получен предмет: Неизвестный артефакт (1 шт.)",
        )
        self.assertEqual([type(e).__name__ for e in events], ["ItemEvent", "GoldEvent", "ItemEvent"])
        self.assertEqual(events[0].total, 9900)
        self.assertEqual(events[1].amount, 500)
        self.assertFalse(events[2].resolved)

    def test_scrolling_history_adds_nothing(self):
        self.parse("12:35:20 Получен предмет: Морион (1 шт.)")
        scrolled_back = self.parse("12:30:01 Получен предмет: Морион (1 шт.)")
        self.assertEqual(scrolled_back, [])

    def test_scrolling_back_and_forth_is_stable(self):
        current = ["12:35:20 Получен предмет: Морион (1 шт.)", "12:35:21 Поднято 500 золота"]
        self.assertEqual(len(self.parse(*current)), 2)
        history = ["12:10:00 Получен предмет: Морион (1 шт.)"]
        self.assertEqual(self.parse(*history), [])
        self.assertEqual(self.parse(*current), [])

    def test_new_loot_counted_after_scrolling_back(self):
        self.parse("12:35:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(self.parse("12:10:00 Получен предмет: Морион (1 шт.)"), [])
        fresh = self.parse("12:36:20 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(fresh), 1)

    def test_primed_history_never_counted(self):
        self.parser.prime(["12:35:20 Получен предмет: Морион (1 шт.)"])
        self.assertEqual(self.parse("12:35:20 Получен предмет: Морион (1 шт.)"), [])
        self.assertEqual(self.parse("12:30:00 Получен предмет: Морион (1 шт.)"), [])

    def test_same_second_duplicates_survive_reread(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line, line)), 2)
        self.assertEqual(self.parse(line, line), [])

    def test_second_duplicate_in_next_frame_counted(self):
        line = "12:35:20 Получен предмет: Морион (1 шт.)"
        self.assertEqual(len(self.parse(line)), 1)
        self.assertEqual(len(self.parse(line, line)), 1)

    def test_garbage_timestamp_does_not_block_new_loot(self):
        # Мусорные часы из OCR не должны сдвинуть границу свежести и отсечь лут.
        self.assertEqual(len(self.parse("99:99:99 Получен предмет: Морион (1 шт.)")), 1)
        self.assertEqual(len(self.parse("12:35:20 Получен предмет: Морион (1 шт.)")), 1)

    def test_bogus_future_time_is_not_newest(self):
        self.parser = ChatParser(
            self.book, clock=lambda: datetime(2026, 1, 1, 0, 29, 0)
        )
        self.assertEqual(
            len(self.parse("00:23:00 Получен предмет: Морион (1 шт.)")), 1
        )
        self.assertEqual(
            self.parse("9:22:25 Получен предмет: Морион (1 шт.)"), []
        )
        self.assertEqual(
            len(self.parse("00:29:00 Получен предмет: Морион (1 шт.)")), 1
        )

    def test_stuck_future_newest_is_recovered(self):
        self.parser = ChatParser(
            self.book, clock=lambda: datetime(2026, 1, 1, 0, 29, 0)
        )
        self.parser._newest = "9:22:25"
        self.assertEqual(
            len(self.parse("00:29:00 Получен предмет: Морион (1 шт.)")), 1
        )

    def test_scroll_shifted_frame_keeps_counting_new_lines(self):
        base = [
            "12:35:20 Получен предмет: Морион (1 шт.)",
            "12:35:21 Получен предмет: Морион (1 шт.)",
        ]
        self.assertEqual(len(self.parse(*base)), 2)
        shifted = base + ["12:35:22 Получен предмет: Морион (1 шт.)"]
        self.assertEqual(len(self.parse(*shifted)), 1)
        self.assertEqual(self.parse(*shifted), [])

    def test_midnight_wrap_keeps_counting(self):
        self.assertEqual(len(self.parse("23:59:58 Получен предмет: Морион (1 шт.)")), 1)
        wrapped = self.parse("00:00:05 Получен предмет: Морион (1 шт.)")
        self.assertEqual(len(wrapped), 1)
        self.assertEqual(wrapped[0].time, "00:00:05")

    def test_same_hour_regression_is_still_history(self):
        # 12:59 -> 12:01 это прокрутка назад, а не смена суток.
        self.assertEqual(len(self.parse("12:59:58 Получен предмет: Морион (1 шт.)")), 1)
        self.assertEqual(self.parse("12:01:05 Получен предмет: Морион (1 шт.)"), [])

    def test_ocr_noise_on_newest_line_is_not_new_loot(self):
        # Одна и та же строка в свежайшей секунде, но OCR её исказил.
        self.assertEqual(len(self.parse("23:36:01 Получен предмет: Сонные шары")), 1)
        self.assertEqual(self.parse("23:36:01 Получен предмет: Орбитула"), [])

    def test_ocr_noise_on_newest_second_with_three_lines(self):
        first = [
            "23:36:01 Получен предмет: Сонные шары",
            "23:36:01 Получен предмет: Желатин",
            "23:36:01 Получен предмет: Орбитула",
        ]
        self.assertEqual(len(self.parse(*first)), 3)
        noisy = [
            "23:36:01 Получен предмет: Сонные шары",
            "23:36:01 Получен предмет: Желатин",
            "23:36:01 Получен предмет: Мраунглис",
        ]
        self.assertEqual(self.parse(*noisy), [])

    def test_new_line_after_noisy_reread_still_counted(self):
        self.assertEqual(len(self.parse("23:36:01 Получен предмет: Сонные шары")), 1)
        # та же строка, но с искажённым названием, новым лутом не является
        self.assertEqual(self.parse("23:36:01 Получен предмет: Орбитула"), [])
        after = self.parse("23:36:02 Поднято 400 золота")
        self.assertEqual(len(after), 1)

    def test_latin_garbage_is_dropped(self):
        # «Foca» вместо «Роса», «one» вместо настоящего названия: латиницу, которую
        # не удалось привязать к базе, оригинальный парсер отбрасывал — повторяем.
        self.assertEqual(self.parse("23:46:23 Получен предмет: Foca"), [])
        self.assertEqual(self.parse("23:48:23 Получен предмет: one"), [])
        self.assertEqual(self.parser.dropped, 2)

    def test_fragment_without_time_is_dropped(self):
        # Рваный OCR рвёт строку на фрагменты без времени — лутом они не являются.
        self.assertEqual(
            len(
                self.parse(
                    "23:48:23 Получен предмет: Сухой лист",
                    "Получен предмет: Щепка 6",
                    "Получен предмет: Щепка Ю",
                    "Получен предмет: one",
                )
            ),
            1,
        )
        self.assertEqual(self.parser.duplicates, 0)

    def test_known_item_without_time_is_kept(self):
        # Обрезанный таймстамп у известного предмета терять нельзя.
        events = self.parse("Получен предмет: Морион (3 шт.)")
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].quantity, 3)

    def test_line_read_late_is_still_counted(self):
        """Строка, прочитанная OCR с опозданием, не становится историей.

        В первом кадре слово «золота» искажено, золото не разобрано, а более
        свежая секунда уже закрепилась. Во втором кадре строку читают верно —
        она не должна отбрасываться только потому, что её время позади.
        """
        self.parse(
            "12:34:56 Поднято 366 збуга =e",
            "12:34:57 Получен предмет: Морион",
        )
        late = self.parse("12:34:56 Поднято 366 золота")
        self.assertEqual(len(late), 1)
        self.assertIsInstance(late[0], GoldEvent)
        self.assertEqual(late[0].amount, 366)

    def test_line_read_late_does_not_duplicate(self):
        # Допуск не должен второй раз считать строку, которая уже посчитана.
        self.parse("12:34:56 Получен предмет: Морион")
        self.parse("12:34:57 Получен предмет: Ключ Каменный")
        self.assertEqual(self.parse("12:34:56 Получен предмет: Морион"), [])
        self.assertEqual(self.parse("12:34:56 Получен предмет: Морион"), [])

    def test_old_history_is_still_rejected(self):
        # Допуск касается только строк вблизи свежайшей: далеко ушедшую
        # историю прокрутки по-прежнему считать нельзя.
        self.parse("12:34:00 Получен предмет: Морион")
        self.parse("12:34:10 Получен предмет: Ключ Каменный")
        self.assertEqual(self.parse("12:34:00 Получен предмет: Морион"), [])
        # на границе допуска и дальше — уже история
        self.assertEqual(self.parse("12:34:04 Получен предмет: Морион"), [])


if __name__ == "__main__":
    unittest.main()
