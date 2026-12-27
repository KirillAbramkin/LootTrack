"""Фильтрация названий локаций: убирает OCR-мусор, чинит дрожание написания."""

from __future__ import annotations

import re
from difflib import SequenceMatcher

_SPACES_RE = re.compile(r"\s+")
_LETTERS_RE = re.compile(r"[^\W\d_]", re.UNICODE)
_LATIN_RE = re.compile(r"[A-Za-z]")
_DIGIT_RE = re.compile(r"\d")

MIN_LEN = 3
MAX_LEN = 32
MIN_LETTERS = 3
FUZZY_THRESHOLD = 0.72


class LocationBook:
    def __init__(self, known: set[str] | None = None):
        self.known: set[str] = set(known or ())
        self._index: dict[str, str] = {self._key(n): n for n in self.known}
        self.rejected = 0

    def _key(self, name: str) -> str:
        return _SPACES_RE.sub(" ", name.replace("ё", "е").strip().lower())

    def accept(self, text: str) -> str | None:
        name = _SPACES_RE.sub(" ", text).strip(" .:-—_")
        if not self._plausible(name):
            self.rejected += 1
            return None

        key = self._key(name)
        exact = self._index.get(key)
        if exact:
            return exact

        best_name, best_ratio = None, 0.0
        for other in self.known:
            other_key = self._key(other)
            if not other_key:
                continue
            ratio = SequenceMatcher(None, key, other_key).ratio()
            if ratio > best_ratio:
                best_ratio, best_name = ratio, other
        if best_name and best_ratio >= FUZZY_THRESHOLD:
            return best_name

        self.known.add(name)
        self._index[key] = name
        return name

    def _plausible(self, name: str) -> bool:
        if not (MIN_LEN <= len(name) <= MAX_LEN):
            return False
        if _LATIN_RE.search(name) or _DIGIT_RE.search(name):
            return False
        return len(_LETTERS_RE.findall(name)) >= MIN_LETTERS
