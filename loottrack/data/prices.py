"""База цен: точный индекс, синонимы, быстрый нечёткий поиск с кэшем."""

from __future__ import annotations

import re
from difflib import SequenceMatcher
from pathlib import Path

from ..jsonio import read_json, write_json
from ..log import get_logger
from ..models import Match
from ..paths import ALIASES_FILE, PRICES_FILE
from .db import Database

log = get_logger("data.prices")

_PUNCT_RE = re.compile(r"[^\w\s]", re.UNICODE)
_SPACES_RE = re.compile(r"\s+")
MIN_FUZZY_LEN = 4
LENGTH_FLOOR = 0.5
NOISE_MAX_CHARS = 8
NOISE_MIN_COVERAGE = 0.97
NOISE_MAX_WORD = 3
_LETTER_RE = re.compile(r"[^\W\d_]", re.UNICODE)


def _is_noise_suffix(matcher: SequenceMatcher, first: str, second: str) -> bool:
    """OCR обычно дописывает мусор в конец названия: «Клык орка ООО».

    Такое совпадение не набирает порог по общей длине, но короткое имя целиком
    входит в длинное. Считаем его совпадением, только если хвост короткий и
    не содержит похожего на настоящее слово.
    """
    delta = abs(len(first) - len(second))
    if delta > NOISE_MAX_CHARS:
        return False
    shorter, longer = (first, second) if len(first) <= len(second) else (second, first)
    if not longer.startswith(shorter):
        return False
    tail = longer[len(shorter):]
    if any(len(_LETTER_RE.findall(word)) > NOISE_MAX_WORD for word in tail.split()):
        return False
    matched = sum(block.size for block in matcher.get_matching_blocks())
    return matched >= len(shorter) * NOISE_MIN_COVERAGE


def normalize(name: str) -> str:
    text = name.replace("ё", "е").replace("Ё", "Е")
    text = _PUNCT_RE.sub(" ", text.lower())
    return _SPACES_RE.sub(" ", text).strip()


# Триграммный префильтр нечёткого поиска: кандидаты с малым пересечением
# триграмм заведомо не наберут ни ratio-порога, ни «мусорного хвоста»,
# поэтому до дорогого SequenceMatcher.ratio() их не дотащим.
# 0.35 — с запасом ниже обоих путей совпадения (ratio >= threshold даёт
# containment ~0.7+, хвост мусора ≤ 8 символов — ~0.8+).
TRIGRAM_MIN_CONTAINMENT = 0.35


def _trigrams(s: str) -> frozenset:
    if len(s) <= 3:
        return frozenset({s})
    return frozenset(s[i : i + 3] for i in range(len(s) - 2))


class PriceBook:
    def __init__(
        self,
        path: Path | None = None,
        aliases_path: Path | None = None,
        threshold: float = 0.82,
        db: Database | None = None,
        cards=None,
        sign_price: int = 50_000,
    ):
        self.path = Path(path) if path else PRICES_FILE
        self.aliases_path = Path(aliases_path) if aliases_path else ALIASES_FILE
        self.threshold = threshold
        self.db = db
        self.cards = cards
        self.sign_price = int(sign_price or 0)
        self.prices: dict[str, int] = {}
        self.aliases: dict[str, str] = {}
        self._index: dict[str, str] = {}
        # Предвычисленные нормализованные ключи: (ключ, имя, триграммы).
        # Экономит normalize() и отсев заведомо чужих кандидатов при
        # нечётком поиске.
        self._norm_keys: list[tuple[str, str, frozenset]] = []
        self._cache: dict[str, Match] = {}
        self.load()
        log.info("Предметов в базе: %d, синонимов: %d", len(self.prices), len(self.aliases))

    def load(self) -> None:
        if self.db is not None:
            self.prices = self.db.load_prices()
            self.aliases = self.db.load_aliases()
            self._rebuild_index()
            return
        raw = read_json(self.path, {}) or {}
        prices: dict[str, int] = {}
        for key, value in raw.items():
            if isinstance(value, dict):
                value = value.get("price", 0)
            try:
                prices[key] = int(value)
            except (TypeError, ValueError):
                continue
        self.prices = prices
        self.aliases = read_json(self.aliases_path, {}) or {}
        self._rebuild_index()

    def _rebuild_index(self) -> None:
        self._index = {}
        keys: list[tuple[str, str, frozenset]] = []
        for name in self.prices:
            key = normalize(name)
            if key and key not in self._index:
                self._index[key] = name
                keys.append((key, name, _trigrams(key)))
        self._norm_keys = keys
        self._cache.clear()

    def __len__(self) -> int:
        if self.cards is None:
            return len(self.prices)
        extra = sum(
            1
            for name in self.cards.cards
            if name not in self.prices and self._card_price(name) is not None
        )
        return len(self.prices) + extra

    def _card_price(self, raw_name: str) -> Match | None:
        """Цена карты: знаки × цена знака, но явная цена в прайсе выше."""
        if self.cards is None:
            return None
        found = self.cards.lookup(raw_name)
        if found is None:
            return None
        canonical, signs = found
        if signs <= 0:
            return None
        explicit = self.prices.get(canonical, 0)
        computed = signs * max(0, self.sign_price)
        price = max(computed, int(explicit or 0))
        if price <= 0:
            return None
        return Match(canonical, price, 1.0, "card")

    def price_of(self, name: str) -> int | None:
        card = self._card_price(name)
        if card is not None:
            return card.price
        canonical = self._index.get(normalize(name))
        return self.prices.get(canonical) if canonical else None

    def resolve(self, raw_name: str) -> Match:
        key = normalize(raw_name)
        if not key:
            return Match(raw_name, None, 0.0, "empty")

        card = self._card_price(raw_name)
        if card is not None:
            return card

        alias = self.aliases.get(key)
        if alias and alias in self.prices:
            return Match(alias, self.prices[alias], 1.0, "alias")

        canonical = self._index.get(key)
        if canonical:
            return Match(canonical, self.prices[canonical], 1.0, "exact")

        cached = self._cache.get(key)
        if cached is not None:
            return cached

        match = self._fuzzy(raw_name, key)
        self._cache[key] = match
        return match

    def _fuzzy(self, raw_name: str, key: str) -> Match:
        if len(key) < MIN_FUZZY_LEN:
            return Match(raw_name, None, 0.0, "short")
        best_name, best_ratio, best_score = None, 0.0, 0.0
        matcher = SequenceMatcher(autojunk=False)
        matcher.set_seq2(key)
        qtri = _trigrams(key)
        for cand_key, candidate, cand_tri in self._norm_keys:
            if len(qtri & cand_tri) < TRIGRAM_MIN_CONTAINMENT * len(cand_tri):
                continue
            matcher.set_seq1(cand_key)
            if matcher.real_quick_ratio() < LENGTH_FLOOR:
                continue
            ratio = matcher.ratio()
            if ratio >= self.threshold:
                score = ratio
            elif _is_noise_suffix(matcher, cand_key, key):
                score = self.threshold
            else:
                continue
            if score > best_score:
                best_score, best_ratio, best_name = score, ratio, candidate
                if best_score >= 0.97:
                    break
        if best_name:
            return Match(best_name, self.prices[best_name], round(best_ratio, 3), "fuzzy")
        return Match(raw_name, None, 0.0, "none")

    def search(self, query: str, limit: int = 200) -> list[tuple[str, int]]:
        key = normalize(query)
        card_names: set[str] = set()
        items: list[tuple[str, int]] = []
        if self.cards is not None:
            for name, signs in self.cards.search(query):
                if signs <= 0:
                    continue
                card = self._card_price(name)
                if card is None:
                    continue
                card_names.add(name)
                items.append((name, card.price))
        for cand_key, name, _tri in self._norm_keys:
            if name in card_names:
                continue
            if not key or key in cand_key:
                items.append((name, self.prices[name]))
        items.sort(key=lambda pair: pair[1], reverse=True)
        return items[:limit]

    def suggestions(self, query: str, limit: int = 8) -> list[str]:
        return [name for name, _ in self.search(query, limit=limit)]

    def add(self, name: str, price: int) -> Match:
        name = name.strip()
        card = self.cards.lookup(name) if self.cards is not None else None
        canonical = card[0] if card is not None else self._index.get(normalize(name), name)
        if card is not None and card[1] <= 0:
            return Match(canonical, 0, 0.0, "card")
        if card is not None and int(price) <= 0:
            effective = self._card_price(name)
            if effective is not None:
                return effective
            return Match(canonical, 0, 0.0, "card")
        self.prices[canonical] = int(price)
        norm = normalize(canonical)
        if norm and norm not in self._index:
            self._index[norm] = canonical
            self._norm_keys.append((norm, canonical, _trigrams(norm)))
        self._cache.clear()
        self.save_prices()
        if card is not None:
            effective = self._card_price(name)
            if effective is not None:
                return effective
        return Match(canonical, int(price), 1.0, "added")

    def delete(self, name: str) -> bool:
        card = self.cards.lookup(name) if self.cards is not None else None
        canonical = card[0] if card is not None else self._index.get(normalize(name), name)
        if canonical not in self.prices:
            return False
        del self.prices[canonical]
        # Полная перестройка: операция редкая (действия пользователя в UI).
        self._rebuild_index()
        self.save_prices()
        return True

    def add_alias(self, wrong_name: str, canonical: str) -> None:
        key = normalize(wrong_name)
        target = self._index.get(normalize(canonical), canonical)
        if not key or target not in self.prices:
            return
        self.aliases[key] = target
        self._cache.pop(key, None)
        if self.db is not None:
            try:
                self.db.set_alias(key, target)
            except Exception as exc:  # noqa: BLE001 — UI не должен падать из-за БД
                log.warning("Не удалось сохранить синоним: %s", exc)
        else:
            write_json(self.aliases_path, self.aliases)
        log.info("Синоним: %s → %s", wrong_name, target)

    def remove_alias(self, wrong_name: str) -> None:
        key = normalize(wrong_name)
        if self.aliases.pop(key, None) is not None:
            self._cache.pop(key, None)
            if self.db is not None:
                try:
                    self.db.delete_alias(key)
                except Exception as exc:  # noqa: BLE001
                    log.warning("Не удалось удалить синоним: %s", exc)
            else:
                write_json(self.aliases_path, self.aliases)

    def save_prices(self) -> None:
        if self.db is not None:
            try:
                self.db.replace_prices(self.prices)
            except Exception as exc:  # noqa: BLE001
                log.warning("Не удалось сохранить цены в БД: %s", exc)
            return
        write_json(self.path, dict(sorted(self.prices.items(), key=lambda kv: -kv[1])))

    def cache_stats(self) -> tuple[int, int]:
        hits = sum(1 for m in self._cache.values() if m.found)
        return hits, len(self._cache)
