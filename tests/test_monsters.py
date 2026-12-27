"""Тесты справочника имён монстров (monsters.db)."""

from __future__ import annotations

import sqlite3
import tempfile
import unittest
from pathlib import Path

from loottrack.data.monsters import MonsterBook, import_sqlite, read_names
from loottrack.paths import MONSTERS_DB

REAL_SOURCE = Path.home() / "Downloads" / "royalquest_monsters.sqlite"


class MonsterBookTests(unittest.TestCase):
    def test_project_db_has_778_names_and_meta(self):
        self.assertTrue(MONSTERS_DB.is_file(), f"нет {MONSTERS_DB}")
        con = sqlite3.connect(str(MONSTERS_DB))
        try:
            total = con.execute("select count(*) from monsters").fetchone()[0]
            meta = dict(con.execute("select key, value from meta").fetchall())
            columns = [row[1] for row in con.execute("pragma table_info(monsters)")]
        finally:
            con.close()
        self.assertEqual(total, 778)
        self.assertEqual(meta.get("monsters_total"), "778")
        self.assertEqual(meta.get("source"), "royalquest_monsters.sqlite")
        self.assertEqual(columns, ["name"])
        self.assertEqual(len(read_names(MONSTERS_DB)), 778)
        self.assertEqual(len(MonsterBook()), 778)

    def test_exact_normalization_and_ocr_variants(self):
        book = MonsterBook()
        self.assertEqual(book.resolve("Кабан"), "Кабан")
        self.assertEqual(book.resolve("кабан"), "Кабан")
        self.assertEqual(book.resolve("КАБАН."), "Кабан")
        self.assertEqual(book.resolve("Луговая Жужа"), "Луговая Жужа")
        self.assertEqual(book.resolve("Луговая Жужа."), "Луговая Жужа")
        self.assertEqual(book.resolve("Луковая Жужа"), "Луговая Жужа")
        self.assertEqual(book.resolve("Мерцаюшая Жужа"), "Мерцающая Жужа")
        self.assertEqual(book.resolve("Жук Насорог"), "Жук Носорог")
        self.assertEqual(book.resolve("Жук-Носорог"), "Жук Носорог")
        self.assertEqual(book.resolve("Активный топливный элеменг"), "Активный топливный элемент")
        self.assertEqual(book.resolve("Неизвестный моб"), "Неизвестный моб")

    def test_noise_suffix_and_parentheses(self):
        book = MonsterBook()
        self.assertEqual(book.resolve("Кабан ООО"), "Кабан")
        self.assertEqual(book.resolve("Кабан ааа"), "Кабан")
        self.assertEqual(
            book.resolve("Кабан длинноеслово"),
            "Кабан длинноеслово",
            "хвост со словом длиннее 3 букв не считается шумом",
        )
        self.assertEqual(book.resolve("Ядовитый Таракан спутник"), "Ядовитый Таракан (спутник)")
        self.assertEqual(book.resolve("Кабан (спутник"), "Кабан (спутник)")
        self.assertEqual(book.resolve("Кабан (спутник)"), "Кабан (спутник)")

    def test_short_names_only_exact(self):
        book = MonsterBook()
        for name in ("Гог", "Жук", "Огр", "Орк", "Уж"):
            self.assertEqual(book.resolve(name), name)
        self.assertEqual(book.resolve("уж"), "Уж")
        self.assertEqual(book.resolve("Ужь"), "Ужь")
        self.assertEqual(book.resolve("Жуи"), "Жуи")
        self.assertEqual(book.resolve("Огп"), "Огп")

    def test_collisions_resolve_to_first_alphabetically(self):
        book = MonsterBook()
        self.assertEqual(book.resolve("Зомби воин"), "Зомби Воин")
        self.assertEqual(book.resolve("ЗОМБИ ВОИН"), "Зомби Воин")
        self.assertEqual(book.resolve("Огненный гролинг"), "Огненный Гролинг")
        self.assertEqual(book.resolve("Чёрный скарабей"), "Чёрный Скарабей")
        self.assertEqual(book.resolve("Черный Скарабей"), "Чёрный Скарабей")

    def test_missing_broken_and_empty_db_fall_back_to_raw(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            missing = MonsterBook(root / "missing.db")
            self.assertEqual(len(missing), 0)
            self.assertEqual(missing.resolve("Луковая Жужа"), "Луковая Жужа")

            broken_path = root / "broken.db"
            broken_path.write_bytes(b"not a sqlite database")
            broken = MonsterBook(broken_path)
            self.assertEqual(len(broken), 0)
            self.assertEqual(broken.resolve("Кабан"), "Кабан")

            empty_path = root / "empty.db"
            con = sqlite3.connect(str(empty_path))
            con.execute("CREATE TABLE monsters (name TEXT PRIMARY KEY)")
            con.commit()
            con.close()
            empty = MonsterBook(empty_path)
            self.assertEqual(len(empty), 0)
            self.assertEqual(empty.resolve("Луковая Жужа"), "Луковая Жужа")

            no_table_path = root / "no_table.db"
            con = sqlite3.connect(str(no_table_path))
            con.execute("CREATE TABLE other (name TEXT)")
            con.commit()
            con.close()
            no_table = MonsterBook(no_table_path)
            self.assertEqual(len(no_table), 0)
            self.assertEqual(no_table.resolve("Кабан"), "Кабан")

    def test_threshold_change_clears_cache(self):
        book = MonsterBook(threshold=0.95)
        self.assertEqual(book.resolve("Луковая Жужа"), "Луковая Жужа")
        book.set_threshold(0.82)
        self.assertEqual(book.resolve("Луковая Жужа"), "Луговая Жужа")
        book.set_threshold(0.95)
        self.assertEqual(book.resolve("Луковая Жужа"), "Луковая Жужа")
        self.assertEqual(book.resolve("кабан"), "Кабан")

    def test_import_sqlite_builds_compact_db(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "full.sqlite"
            con = sqlite3.connect(str(source))
            con.execute(
                "CREATE TABLE monsters (name TEXT PRIMARY KEY, level INTEGER, xp INTEGER)"
            )
            con.executemany(
                "INSERT INTO monsters(name, level, xp) VALUES (?, ?, ?)",
                [("Луговая Жужа", 5, 14), ("Кабан", 3, 70), ("Жук", 1, 5)],
            )
            con.commit()
            con.close()

            target = root / "monsters.db"
            count = import_sqlite(source, target)
            self.assertEqual(count, 3)
            self.assertEqual(read_names(target), ["Жук", "Кабан", "Луговая Жужа"])
            con = sqlite3.connect(str(target))
            try:
                tables = {
                    row[0]
                    for row in con.execute("select name from sqlite_master where type='table'")
                }
                meta = dict(con.execute("select key, value from meta").fetchall())
                columns = [row[1] for row in con.execute("pragma table_info(monsters)")]
            finally:
                con.close()
            self.assertEqual(tables, {"monsters", "meta"})
            self.assertEqual(columns, ["name"], "xp/level не переносятся")
            self.assertEqual(meta, {"source": "full.sqlite", "monsters_total": "3"})

    @unittest.skipUnless(REAL_SOURCE.is_file(), "нет исходной БД монстров в Downloads")
    def test_import_real_source_matches_project_db(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "monsters.db"
            count = import_sqlite(REAL_SOURCE, target)
            self.assertEqual(count, 778)
            self.assertEqual(read_names(target), read_names(MONSTERS_DB))


if __name__ == "__main__":
    unittest.main()
