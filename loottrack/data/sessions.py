"""Журнал сессий: SQLite (основной путь) или JSON-файлы (фолбэк)."""

from __future__ import annotations

import zipfile
from datetime import datetime
from pathlib import Path
from typing import Any

from ..jsonio import read_json, write_json
from ..log import get_logger
from ..models import ItemEvent, StatsSnapshot
from ..paths import SESSIONS_DIR
from .db import MAX_EVENT_LOG, Database

log = get_logger("data.sessions")


class SessionStore:
    def __init__(self, directory: Path | None = None, db: Database | None = None):
        self.db = db
        self.dir = directory or SESSIONS_DIR
        self.dir = Path(self.dir)
        self.dir.mkdir(parents=True, exist_ok=True)
        self._file = self._make_file()
        self._history = [] if db is not None else (read_json(self.history_path, []) or [])
        self._last_save = 0.0
        log.info("Файл сессии: %s", self._file.name)

    @property
    def history_path(self) -> Path:
        return self.dir / "history.json"

    @property
    def current_file(self) -> Path:
        return self._file

    def _make_file(self, exclude: str | None = None) -> Path:
        stamp = datetime.now().strftime("%Y%m%d_%H%M%S")
        path = self.dir / f"session_{stamp}.json"
        index = 1
        while path.exists() or (exclude is not None and path.name == exclude):
            path = self.dir / f"session_{stamp}_{index}.json"
            index += 1
        return path

    def rotate(self) -> Path:
        """Начинает новую сессию: следующий save() пишет под новым именем."""
        previous = self._file
        self._file = self._make_file(exclude=previous.name)
        self._last_save = 0.0
        log.info("Новая сессия: %s", self._file.name)
        return self._file

    def save(self, stats: StatsSnapshot, event_log: list[ItemEvent | dict]) -> Path:
        payload = stats.to_dict()
        payload["saved_at"] = datetime.now().isoformat(timespec="seconds")
        payload["event_log"] = [
            e.to_dict() if isinstance(e, ItemEvent) else e for e in event_log[-MAX_EVENT_LOG:]
        ]
        if self.db is not None:
            self.db.save_session(self._file.name, payload)
        else:
            write_json(self._file, payload)
            self._update_history(payload)
        self._remember_locations(payload)
        return self._file

    def _update_history(self, payload: dict) -> None:
        entry = {
            "file": self._file.name,
            "date": datetime.now().strftime("%Y-%m-%d %H:%M"),
            "duration_seconds": payload["elapsed_seconds"],
            "gold_picked": payload["gold_picked"],
            "items_value": payload["items_value"],
            "total": payload["total"],
            "per_hour": payload["per_hour"],
            "items_count": payload["items_count"],
            "unknown_items": payload["unknown_items"],
            "location": payload["location"],
            "locations": [s["location"] for s in payload["location_stats"]],
        }
        for index, item in enumerate(self._history):
            if item.get("file") == entry["file"]:
                self._history[index] = entry
                break
        else:
            self._history.append(entry)
        write_json(self.history_path, self._history[-500:])

    def history(self, limit: int = 200) -> list[dict]:
        if self.db is not None:
            return self.db.history(limit)
        return self._history[-limit:][::-1]

    def best(self) -> dict | None:
        if self.db is not None:
            return self.db.best()
        if not self._history:
            return None
        return max(self._history, key=lambda s: s.get("per_hour", 0))

    def analytics_rows(self, limit: int = 500) -> list[dict[str, Any]]:
        """Записи истории вместе с payload для аналитики.

        В SQLite-режиме файлы сессий не открываются: всё приходит из БД.
        """
        if self.db is not None:
            return self.db.analytics_rows(limit)
        rows: list[dict[str, Any]] = []
        for entry in self.history(limit):
            file_name = entry.get("file", "")
            payload = self.load_session(file_name) if file_name else None
            rows.append({"entry": entry, "payload": payload})
        return rows

    def known_locations(self) -> set[str]:
        """Локации для фильтрации OCR-мусора (B-27)."""
        found = self._read_known_locations()
        if self.db is not None:
            found |= self.db.known_locations()
            return found
        for entry in self._history:
            for name in entry.get("locations") or [entry.get("location")]:
                if name and name != "Неизвестно":
                    found.add(name)
        return found

    @property
    def locations_path(self) -> Path:
        return self.dir / "locations.json"

    def _read_known_locations(self) -> set[str]:
        found: set[str] = set()
        data = read_json(self.locations_path, []) or []
        if isinstance(data, list):
            for name in data:
                if isinstance(name, str) and name and name != "Неизвестно":
                    found.add(name)
        return found

    def _remember_locations(self, payload: dict) -> None:
        """Добавляет локации снимка в вечный список; файл не переписываем зря."""
        if self.db is not None:
            # В режиме БД локации уже в session_locations; JSON не трогаем.
            return
        names: set[str] = set()
        for stat in payload.get("location_stats") or []:
            name = stat.get("location")
            if name and name != "Неизвестно":
                names.add(name)
        name = payload.get("location")
        if name and name != "Неизвестно":
            names.add(name)
        if not names:
            return
        known = self._read_known_locations()
        if names <= known:
            return
        write_json(self.locations_path, sorted(known | names))

    def delete_session(self, file_name: str) -> bool:
        """Удаляет сессию из БД/истории и её JSON-файл, если он остался."""
        directory = self.dir.resolve()
        path = (self.dir / file_name).resolve()
        if path.parent != directory or path.name == "history.json":
            return False
        if not path.name.startswith("session_") or not path.name.endswith(".json"):
            return False
        removed = False
        if self.db is not None:
            removed = self.db.delete_session(file_name)
            history = read_json(self.history_path, []) or []
            if isinstance(history, list):
                kept = [e for e in history if e.get("file") != file_name]
                if len(kept) != len(history):
                    write_json(self.history_path, kept)
        else:
            before = len(self._history)
            self._history = [e for e in self._history if e.get("file") != file_name]
            if len(self._history) != before:
                write_json(self.history_path, self._history)
                removed = True
        if path.exists():
            try:
                path.unlink()
                removed = True
            except OSError as exc:
                log.warning("Не удалось удалить сессию %s: %s", path.name, exc)
                return False
        return removed

    def clear_history(self, delete_files: bool = True) -> int:
        """Очищает историю; при delete_files удаляет и JSON-файлы."""
        removed = self.db.clear_history() if self.db is not None else 0
        if delete_files:
            for path in self.dir.glob("session_*.json"):
                try:
                    path.unlink()
                    removed += 1
                except OSError as exc:
                    log.warning("Не удалось удалить %s: %s", path.name, exc)
        if self.db is None:
            self._history = []
        # Даже в режиме БД чистим старый history.json, чтобы JSON-фолбэк
        # не «воскресил» удалённые сессии.
        write_json(self.history_path, [])
        return removed

    def load_session(self, file_name: str) -> dict | None:
        """Чтение сессии; пути вне каталога сессий отбраковываются."""
        directory = self.dir.resolve()
        path = (self.dir / file_name).resolve()
        if path.parent != directory or path.name == "history.json":
            return None
        if not path.name.startswith("session_") or not path.name.endswith(".json"):
            return None
        if self.db is not None:
            return self.db.load_session(file_name)
        if not path.exists():
            return None
        return read_json(path, None)

    def export_session(self, file_name: str, dest: Path | None = None) -> Path | None:
        """Экспорт сессии в JSON (для дебага/переноса)."""
        payload = self.load_session(file_name)
        if payload is None:
            return None
        target = Path(dest) if dest else self.dir / Path(file_name).name
        if dest is None and target.exists():
            # Мигрированный JSON не перезаписываем: рядом кладём копию.
            stem = target.stem
            index = 1
            target = target.with_name(f"{stem}_export.json")
            while target.exists():
                target = target.with_name(f"{stem}_export_{index}.json")
                index += 1
        write_json(target, payload)
        return target

    def backup(self) -> Path | None:
        """Zip с БД и настройками (или с JSON-файлами в режиме фолбэка)."""
        base = self.dir.parent
        if self.db is not None:
            names = ("settings.json", "config.json", "prices.json", "aliases.json")
            return self.db.backup_zip(
                base,
                self.dir,
                tuple(base / name for name in names),
            )
        stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
        target = base / f"loottrack-backup-{stamp}.zip"
        index = 1
        while target.exists():
            target = base / f"loottrack-backup-{stamp}_{index}.zip"
            index += 1
        try:
            with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
                for name in ("settings.json", "config.json", "prices.json", "aliases.json"):
                    path = base / name
                    if path.is_file():
                        archive.write(path, name)
                for path in sorted(self.dir.glob("*.json")):
                    archive.write(path, f"sessions/{path.name}")
            return target
        except OSError as exc:
            log.warning("Не удалось создать резервную копию: %s", exc)
            return None
