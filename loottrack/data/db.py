"""SQLite-хранилище LootTrack: цены, синонимы, сессии и резервные копии.

Модуль не знает про UI и OCR. `Database` держит одно соединение в WAL-режиме
и сериализует доступ блокировкой: движок пишет сессии из своего потока, а
команды читают историю из потока интерфейса.
"""

from __future__ import annotations

import json
import sqlite3
import tempfile
import threading
import zipfile
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path
from typing import Any, Iterator

from ..log import get_logger

log = get_logger("data.db")

SCHEMA_VERSION = 1
MAX_EVENT_LOG = 800
_LOCATION_SEP = "\x1f"

SCHEMA = """
CREATE TABLE IF NOT EXISTS prices (
    name TEXT PRIMARY KEY,
    price INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS aliases (
    raw TEXT PRIMARY KEY,
    target TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file TEXT UNIQUE NOT NULL,
    date TEXT,
    duration INTEGER NOT NULL DEFAULT 0,
    gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    per_hour INTEGER NOT NULL DEFAULT 0,
    items_count INTEGER NOT NULL DEFAULT 0,
    unknown_items INTEGER NOT NULL DEFAULT 0,
    location TEXT,
    saved_at TEXT,
    payload TEXT
);
CREATE INDEX IF NOT EXISTS idx_sessions_date ON sessions(date);
CREATE TABLE IF NOT EXISTS session_items (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    qty INTEGER NOT NULL DEFAULT 0,
    value INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (session_id, name)
);
CREATE INDEX IF NOT EXISTS idx_items_session ON session_items(session_id);
CREATE TABLE IF NOT EXISTS session_locations (
    session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    location TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0,
    gold INTEGER NOT NULL DEFAULT 0,
    items_value INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (session_id, location)
);
CREATE INDEX IF NOT EXISTS idx_locations_session ON session_locations(session_id);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"""


def _as_int(value: Any) -> int:
    try:
        return int(value or 0)
    except (TypeError, ValueError):
        return 0


def _read_json_strict(path: Path, default: Any) -> Any:
    """Читает JSON без переименования файла: миграция не трогает данные."""
    try:
        text = path.read_text(encoding="utf-8-sig")
    except FileNotFoundError:
        return default
    except OSError as exc:
        raise ValueError(f"{path.name}: {exc}") from exc
    try:
        return json.loads(text)
    except ValueError as exc:
        raise ValueError(f"{path.name}: {exc}") from exc


def _entry_date(payload: dict, fallback: str | None = None) -> str:
    """Дата в формате истории `YYYY-MM-DD HH:MM`."""
    saved_at = str(payload.get("saved_at") or "").strip()
    if saved_at:
        try:
            return datetime.fromisoformat(saved_at).strftime("%Y-%m-%d %H:%M")
        except ValueError:
            pass
    text = str(fallback or "").strip()
    if text:
        return text
    return datetime.now().strftime("%Y-%m-%d %H:%M")


def _items(payload: dict) -> list[tuple[str, int, int]]:
    """Позиции сессии: имя, количество, стоимость по журналу событий."""
    qty: dict[str, int] = {}
    for name, count in (payload.get("items") or {}).items():
        key = str(name)
        if key:
            qty[key] = _as_int(count)
    values: dict[str, int] = {}
    for event in payload.get("event_log") or []:
        if not isinstance(event, dict) or event.get("type") != "item":
            continue
        name = str(event.get("name") or "")
        if not name:
            continue
        qty.setdefault(name, _as_int(event.get("quantity")))
        values[name] = values.get(name, 0) + _as_int(event.get("total"))
    return [(name, count, values.get(name, 0)) for name, count in qty.items()]


def _locations(payload: dict) -> list[tuple[str, int, int, int, int]]:
    rows: list[tuple[str, int, int, int, int]] = []
    seen: set[str] = set()
    for stat in payload.get("location_stats") or []:
        if not isinstance(stat, dict):
            continue
        name = str(stat.get("location") or "").strip()
        if not name or name in seen:
            continue
        seen.add(name)
        rows.append(
            (
                name,
                _as_int(stat.get("seconds")),
                _as_int(stat.get("gold")),
                _as_int(stat.get("items_value")),
                _as_int(stat.get("total")),
            )
        )
    if not rows:
        name = str(payload.get("location") or "Неизвестно").strip() or "Неизвестно"
        rows.append(
            (
                name,
                _as_int(payload.get("elapsed_seconds")),
                _as_int(payload.get("gold_picked")),
                _as_int(payload.get("items_value")),
                _as_int(payload.get("total")),
            )
        )
    return rows


def _entry(row: sqlite3.Row) -> dict[str, Any]:
    locations = [part for part in str(row["loc"] or "").split(_LOCATION_SEP) if part]
    location = str(row["location"] or "Неизвестно")
    if not locations:
        locations = [location]
    return {
        "file": row["file"],
        "date": row["date"] or "",
        "duration_seconds": int(row["duration"]),
        "gold_picked": int(row["gold"]),
        "items_value": int(row["items_value"]),
        "total": int(row["total"]),
        "per_hour": int(row["per_hour"]),
        "items_count": int(row["items_count"]),
        "unknown_items": int(row["unknown_items"]),
        "location": location,
        "locations": locations,
    }


def _history_query() -> str:
    return f"""
        SELECT s.*,
               (SELECT group_concat(l.location, '{_LOCATION_SEP}')
                  FROM session_locations l WHERE l.session_id = s.id) AS loc
        FROM sessions s
    """


class Database:
    """Одно соединение SQLite с сериализацией доступа."""

    def __init__(self, path: Path | str):
        self.path = Path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._lock = threading.RLock()
        self.conn = sqlite3.connect(
            str(self.path), timeout=5.0, check_same_thread=False
        )
        self.conn.row_factory = sqlite3.Row
        with self._lock:
            self.conn.execute("PRAGMA journal_mode=WAL")
            self.conn.execute("PRAGMA synchronous=NORMAL")
            self.conn.execute("PRAGMA foreign_keys=ON")
            self.conn.executescript(SCHEMA)
            self._meta_set("schema_version", str(SCHEMA_VERSION))
            self.conn.commit()
        log.info("База данных: %s", self.path)

    @classmethod
    def open(cls, path: Path | str) -> "Database | None":
        try:
            return cls(path)
        except (sqlite3.Error, OSError) as exc:
            log.warning("Не удалось открыть базу %s: %s", path, exc)
            return None

    def close(self) -> None:
        with self._lock:
            try:
                # Сворачиваем WAL при штатном выходе, чтобы рядом не оставался
                # разросшийся -wal файл.
                self.conn.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            except sqlite3.Error:
                pass
            self.conn.close()

    def __enter__(self) -> "Database":
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    @contextmanager
    def _tx(self) -> Iterator[sqlite3.Connection]:
        with self._lock:
            try:
                self.conn.execute("BEGIN IMMEDIATE")
                yield self.conn
                self.conn.commit()
            except Exception:
                self.conn.rollback()
                raise

    def _meta_get(self, key: str) -> str | None:
        with self._lock:
            row = self.conn.execute(
                "SELECT value FROM meta WHERE key = ?", (key,)
            ).fetchone()
        return str(row["value"]) if row else None

    def _meta_set(self, key: str, value: str) -> None:
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES(?, ?) "
            "ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )

    # --- цены и синонимы --------------------------------------------------
    def load_prices(self) -> dict[str, int]:
        with self._lock:
            rows = self.conn.execute("SELECT name, price FROM prices").fetchall()
        return {str(row["name"]): int(row["price"]) for row in rows}

    def replace_prices(self, prices: dict[str, int]) -> None:
        with self._tx() as conn:
            conn.execute("DELETE FROM prices")
            conn.executemany(
                "INSERT INTO prices(name, price) VALUES(?, ?)",
                [(str(name), _as_int(price)) for name, price in prices.items()],
            )

    def set_price(self, name: str, price: int) -> None:
        with self._tx() as conn:
            conn.execute(
                "INSERT INTO prices(name, price) VALUES(?, ?) "
                "ON CONFLICT(name) DO UPDATE SET price = excluded.price",
                (name, _as_int(price)),
            )

    def delete_price(self, name: str) -> None:
        with self._tx() as conn:
            conn.execute("DELETE FROM prices WHERE name = ?", (name,))

    def load_aliases(self) -> dict[str, str]:
        with self._lock:
            rows = self.conn.execute("SELECT raw, target FROM aliases").fetchall()
        return {str(row["raw"]): str(row["target"]) for row in rows}

    def set_alias(self, raw: str, target: str) -> None:
        with self._tx() as conn:
            conn.execute(
                "INSERT INTO aliases(raw, target) VALUES(?, ?) "
                "ON CONFLICT(raw) DO UPDATE SET target = excluded.target",
                (raw, target),
            )

    def delete_alias(self, raw: str) -> None:
        with self._tx() as conn:
            conn.execute("DELETE FROM aliases WHERE raw = ?", (raw,))

    def clear_aliases(self) -> None:
        with self._tx() as conn:
            conn.execute("DELETE FROM aliases")

    # --- сессии -----------------------------------------------------------
    def save_session(self, file_name: str, payload: dict[str, Any]) -> None:
        name = Path(file_name).name
        if not name.startswith("session_") or not name.endswith(".json"):
            raise ValueError(f"недопустимое имя сессии: {file_name}")
        payload = dict(payload)
        payload["saved_at"] = payload.get("saved_at") or datetime.now().isoformat(
            timespec="seconds"
        )
        payload["event_log"] = list(payload.get("event_log") or [])[-MAX_EVENT_LOG:]
        date = _entry_date(payload)
        values = (
            date,
            _as_int(payload.get("elapsed_seconds")),
            _as_int(payload.get("gold_picked")),
            _as_int(payload.get("items_value")),
            _as_int(payload.get("total")),
            _as_int(payload.get("per_hour")),
            _as_int(payload.get("items_count")),
            _as_int(payload.get("unknown_items")),
            str(payload.get("location") or "Неизвестно"),
            str(payload["saved_at"]),
            json.dumps(payload, ensure_ascii=False),
        )
        with self._tx() as conn:
            row = conn.execute(
                "SELECT id FROM sessions WHERE file = ?", (name,)
            ).fetchone()
            if row:
                session_id = int(row["id"])
                conn.execute(
                    "UPDATE sessions SET date=?, duration=?, gold=?, items_value=?, "
                    "total=?, per_hour=?, items_count=?, unknown_items=?, location=?, "
                    "saved_at=?, payload=? WHERE id=?",
                    (*values, session_id),
                )
                conn.execute(
                    "DELETE FROM session_items WHERE session_id = ?", (session_id,)
                )
                conn.execute(
                    "DELETE FROM session_locations WHERE session_id = ?", (session_id,)
                )
            else:
                cur = conn.execute(
                    "INSERT INTO sessions(file, date, duration, gold, items_value, "
                    "total, per_hour, items_count, unknown_items, location, saved_at, "
                    "payload) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    (name, *values),
                )
                session_id = int(cur.lastrowid)
            conn.executemany(
                "INSERT INTO session_items(session_id, name, qty, value) "
                "VALUES(?, ?, ?, ?)",
                [(session_id, item, qty, value) for item, qty, value in _items(payload)],
            )
            conn.executemany(
                "INSERT INTO session_locations(session_id, location, seconds, gold, "
                "items_value, total) VALUES(?, ?, ?, ?, ?, ?)",
                [(session_id, *row) for row in _locations(payload)],
            )

    def history(self, limit: int = 200) -> list[dict[str, Any]]:
        limit = max(1, min(int(limit), 10_000))
        with self._lock:
            rows = self.conn.execute(
                _history_query() + " ORDER BY s.date DESC, s.id DESC LIMIT ?",
                (limit,),
            ).fetchall()
        return [_entry(row) for row in rows]

    def best(self) -> dict[str, Any] | None:
        with self._lock:
            row = self.conn.execute(
                _history_query() + " ORDER BY s.per_hour DESC, s.id DESC LIMIT 1"
            ).fetchone()
        return _entry(row) if row else None

    def analytics_rows(self, limit: int = 500) -> list[dict[str, Any]]:
        limit = max(1, min(int(limit), 10_000))
        with self._lock:
            rows = self.conn.execute(
                _history_query() + " ORDER BY s.date DESC, s.id DESC LIMIT ?",
                (limit,),
            ).fetchall()
        result: list[dict[str, Any]] = []
        for row in rows:
            payload: dict[str, Any] | None = None
            raw = row["payload"]
            if raw:
                try:
                    loaded = json.loads(raw)
                    if isinstance(loaded, dict):
                        payload = loaded
                except (TypeError, ValueError) as exc:
                    log.warning("Битая сессия %s: %s", row["file"], exc)
            result.append({"entry": _entry(row), "payload": payload})
        return result

    def load_session(self, file_name: str) -> dict[str, Any] | None:
        name = Path(file_name).name
        if name != file_name or not name.startswith("session_") or not name.endswith(".json"):
            return None
        with self._lock:
            row = self.conn.execute(
                "SELECT payload FROM sessions WHERE file = ?", (name,)
            ).fetchone()
        if not row or not row["payload"]:
            return None
        try:
            data = json.loads(row["payload"])
        except (TypeError, ValueError):
            return None
        return data if isinstance(data, dict) else None

    def delete_session(self, file_name: str) -> bool:
        name = Path(file_name).name
        if name != file_name or not name.startswith("session_") or not name.endswith(".json"):
            return False
        with self._tx() as conn:
            cur = conn.execute("DELETE FROM sessions WHERE file = ?", (name,))
        return cur.rowcount > 0

    def clear_history(self) -> int:
        with self._tx() as conn:
            cur = conn.execute("DELETE FROM sessions")
        return int(cur.rowcount or 0)

    def known_locations(self) -> set[str]:
        with self._lock:
            rows = self.conn.execute(
                "SELECT location FROM session_locations "
                "UNION SELECT location FROM sessions"
            ).fetchall()
        return {
            str(row["location"])
            for row in rows
            if row["location"] and str(row["location"]) != "Неизвестно"
        }

    # --- миграция JSON ----------------------------------------------------
    def migrate_json(
        self,
        prices_file: Path,
        aliases_file: Path,
        sessions_dir: Path,
        marker: Path | None = None,
    ) -> bool:
        """Переносит JSON в пустую БД; повторный вызов ничего не делает."""
        if self._meta_get("migrated_json") == "1":
            return False

        raw_prices = _read_json_strict(prices_file, {}) or {}
        prices: dict[str, int] = {}
        for key, value in raw_prices.items():
            if isinstance(value, dict):
                value = value.get("price", 0)
            try:
                prices[str(key)] = int(value)
            except (TypeError, ValueError):
                continue
        raw_aliases = _read_json_strict(aliases_file, {}) or {}
        aliases = {
            str(key): str(value) for key, value in raw_aliases.items() if value
        }

        history = _read_json_strict(sessions_dir / "history.json", []) or []
        entries: dict[str, dict] = {}
        if isinstance(history, list):
            for entry in history:
                if isinstance(entry, dict) and entry.get("file"):
                    entries[str(entry["file"])] = entry
        payloads: dict[str, dict] = {}
        for path in sorted(sessions_dir.glob("session_*.json")):
            payload = _read_json_strict(path, None)
            if isinstance(payload, dict):
                payloads[path.name] = payload
            elif payload is not None:
                raise ValueError(f"{path.name}: ожидался объект сессии")
        names = list(entries) + [name for name in payloads if name not in entries]

        count = 0
        with self._tx() as conn:
            conn.executemany(
                "INSERT OR REPLACE INTO prices(name, price) VALUES(?, ?)",
                list(prices.items()),
            )
            conn.executemany(
                "INSERT OR REPLACE INTO aliases(raw, target) VALUES(?, ?)",
                list(aliases.items()),
            )
            for name in names:
                if conn.execute(
                    "SELECT 1 FROM sessions WHERE file = ?", (name,)
                ).fetchone():
                    continue
                payload = dict(payloads.get(name) or {})
                entry = entries.get(name) or {}
                payload.setdefault("saved_at", entry.get("date") or "")
                payload.setdefault("items", {})
                payload.setdefault("unknown", {})
                payload.setdefault("event_log", [])
                for key, column in (
                    ("elapsed_seconds", "duration_seconds"),
                    ("gold_picked", "gold_picked"),
                    ("items_value", "items_value"),
                    ("total", "total"),
                    ("per_hour", "per_hour"),
                    ("items_count", "items_count"),
                    ("unknown_items", "unknown_items"),
                    ("location", "location"),
                ):
                    if payload.get(key) in (None, "") and entry.get(column) is not None:
                        payload[key] = entry[column]
                values = (
                    str(name),
                    _entry_date(payload, entry.get("date")),
                    _as_int(payload.get("elapsed_seconds")),
                    _as_int(payload.get("gold_picked")),
                    _as_int(payload.get("items_value")),
                    _as_int(payload.get("total")),
                    _as_int(payload.get("per_hour")),
                    _as_int(payload.get("items_count")),
                    _as_int(payload.get("unknown_items")),
                    str(payload.get("location") or "Неизвестно"),
                    str(payload.get("saved_at") or entry.get("date") or ""),
                    json.dumps(payload, ensure_ascii=False),
                )
                cur = conn.execute(
                    "INSERT INTO sessions(file, date, duration, gold, items_value, "
                    "total, per_hour, items_count, unknown_items, location, saved_at, "
                    "payload) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    values,
                )
                session_id = int(cur.lastrowid)
                conn.executemany(
                    "INSERT INTO session_items(session_id, name, qty, value) "
                    "VALUES(?, ?, ?, ?)",
                    [
                        (session_id, item, qty, value)
                        for item, qty, value in _items(payload)
                    ],
                )
                conn.executemany(
                    "INSERT INTO session_locations(session_id, location, seconds, gold, "
                    "items_value, total) VALUES(?, ?, ?, ?, ?, ?)",
                    [(session_id, *row) for row in _locations(payload)],
                )
                count += 1
            self._meta_set("migrated_json", "1")
        if marker is not None:
            try:
                marker.write_text(
                    datetime.now().isoformat(timespec="seconds"), encoding="utf-8"
                )
            except OSError as exc:
                log.warning("Не удалось записать отметку миграции: %s", exc)
        log.info(
            "Миграция JSON → SQLite: цен %d, синонимов %d, сессий %d",
            len(prices),
            len(aliases),
            count,
        )
        return True

    # --- резервная копия --------------------------------------------------
    def backup_zip(
        self,
        base_dir: Path,
        sessions_dir: Path | None = None,
        extra_files: tuple[Path, ...] = (),
    ) -> Path | None:
        base_dir = Path(base_dir)
        base_dir.mkdir(parents=True, exist_ok=True)
        stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
        target = base_dir / f"loottrack-backup-{stamp}.zip"
        index = 1
        while target.exists():
            target = base_dir / f"loottrack-backup-{stamp}_{index}.zip"
            index += 1
        try:
            with tempfile.TemporaryDirectory() as tmp:
                snapshot = Path(tmp) / "loottrack.db"
                with self._lock:
                    dst = sqlite3.connect(str(snapshot))
                    try:
                        self.conn.backup(dst)
                    finally:
                        dst.close()
                    payloads = self.conn.execute(
                        "SELECT file, payload FROM sessions ORDER BY id"
                    ).fetchall()
                    history_rows = self.conn.execute(
                        _history_query() + " ORDER BY s.date ASC, s.id ASC"
                    ).fetchall()
                    price_rows = self.conn.execute(
                        "SELECT name, price FROM prices"
                    ).fetchall()
                    alias_rows = self.conn.execute(
                        "SELECT raw, target FROM aliases"
                    ).fetchall()
                history_json = json.dumps(
                    [_entry(row) for row in history_rows], ensure_ascii=False
                )
                prices_json = json.dumps(
                    {
                        str(row["name"]): int(row["price"])
                        for row in sorted(
                            price_rows, key=lambda r: int(r["price"]), reverse=True
                        )
                    },
                    ensure_ascii=False,
                )
                aliases_json = json.dumps(
                    {str(row["raw"]): str(row["target"]) for row in alias_rows},
                    ensure_ascii=False,
                )
                with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
                    archive.write(snapshot, "loottrack.db")
                    for path in extra_files:
                        path = Path(path)
                        if path.is_file() and path.name not in (
                            "prices.json",
                            "aliases.json",
                        ):
                            archive.write(path, path.name)
                    # Текущие цены/синонимы берём из БД, а не с диска:
                    # JSON-фолбэк после отката должен увидеть правки.
                    archive.writestr("prices.json", prices_json)
                    archive.writestr("aliases.json", aliases_json)
                    # Сессии из БД пишем как JSON: после распаковки zip
                    # можно удалить БД и вернуться на JSON без потерь.
                    written: set[str] = set()
                    for row in payloads:
                        name = str(row["file"])
                        raw = row["payload"]
                        if raw and name not in written:
                            archive.writestr(f"sessions/{name}", raw)
                            written.add(name)
                    archive.writestr("sessions/history.json", history_json)
                    written.add("history.json")
                    if sessions_dir is not None and Path(sessions_dir).is_dir():
                        for path in sorted(Path(sessions_dir).glob("*.json")):
                            if path.name not in written:
                                archive.write(path, f"sessions/{path.name}")
            return target
        except (OSError, sqlite3.Error, zipfile.BadZipFile) as exc:
            log.warning("Не удалось создать резервную копию: %s", exc)
            try:
                target.unlink()
            except OSError:
                pass
            return None


def open_database(
    path: Path,
    prices_file: Path | None = None,
    aliases_file: Path | None = None,
    sessions_dir: Path | None = None,
    marker: Path | None = None,
) -> Database | None:
    """Открывает БД и при необходимости переносит JSON; при ошибке — None."""
    db = Database.open(path)
    if db is None:
        return None
    if prices_file and aliases_file and sessions_dir:
        try:
            db.migrate_json(prices_file, aliases_file, sessions_dir, marker)
        except Exception as exc:  # noqa: BLE001 — фолбэк важнее причины
            log.warning("Миграция JSON не удалась, работаем на JSON: %s", exc)
            db.close()
            return None
    return db
