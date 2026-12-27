"""Общие фикстуры для тестов."""

from __future__ import annotations

import json
import tempfile
from pathlib import Path

from loottrack.data.prices import PriceBook

SAMPLE_PRICES = {
    "Клык орка": 202,
    "Северный мох": 101,
    "Зеленый мох": 60,
    "Морион": 9900,
    "Ключ Каменный": 1500,
    "Сердце Террана": 320,
    "Корешок Эльтана": 45,
    "Осколок хрустальной реки": 900,
}


class TempDirCase:
    """Миксин: временный каталог на каждый тест."""

    def setUp(self) -> None:
        self._temp = tempfile.TemporaryDirectory()
        self.tmp = Path(self._temp.name)
        super().setUp()

    def tearDown(self) -> None:
        self._temp.cleanup()
        super().tearDown()

    def write_json(self, name: str, data) -> Path:
        path = self.tmp / name
        path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return path

    def make_book(self, prices=None, threshold: float = 0.82) -> PriceBook:
        data = SAMPLE_PRICES if prices is None else prices
        return PriceBook(
            path=self.write_json("prices.json", data),
            aliases_path=self.tmp / "aliases.json",
            threshold=threshold,
        )
