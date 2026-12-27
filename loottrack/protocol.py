"""JSON-протокол между движком LootTrack и внешним UI.

Транспорт — построчный JSON UTF-8: одна строка, один объект. Движок печатает
исходящие сообщения, внешний интерфейс печатает команды. Протокол не знает
про Tkinter и про Rune, поэтому его можно тестировать отдельно.
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from typing import Any

PROTOCOL_VERSION = 2

T_STATS = "stats"
T_DROP = "drop"
T_NOTICE = "notice"
T_SESSION_SAVED = "session_saved"
T_WINDOW = "window"
T_CMD = "cmd"
T_RESULT = "result"

# Команды v1 с позиционными аргументами — сохранены для совместимости
# (старый Tkinter-UI и тесты). Число — количество аргументов.
COMMANDS = {
    "reset": 0,
    "save": 0,
    "pause": 0,
    "resume": 0,
    "clear_unknown": 0,
    "remove_unknown": 1,
    "bind_price": 3,
}

# Имена аргументов для v1-формы: парсер превращает список в словарь,
# чтобы движок работал с одним контрактом.
LEGACY_ARG_NAMES = {
    "remove_unknown": ("name",),
    "bind_price": ("raw", "canonical", "price"),
}

# Команды v2: данные — словарь, проверяется роутером (loottrack/commands.py).
DATA_COMMANDS = frozenset(
    {
        "reset",
        "save",
        "set_settings",
        "reset_settings",
        "get_settings",
        "get_prices",
        "set_price",
        "delete_price",
        "get_aliases",
        "clear_aliases",
        "set_alias",
        "bind_price",
        "remove_unknown",
        "clear_unknown",
        "get_sessions",
        "get_session",
        "delete_session",
        "clear_history",
        "export_backup",
        "export_session",
        "get_analytics",
        "get_regions",
        "reload_regions",
        "check_regions",
        "preview_sound",
        "pick_regions",
        # headless перехватывает их напрямую (пауза движка), роутер их не знает.
        "pause",
        "resume",
    }
)


@dataclass(frozen=True)
class Command:
    """Разобранная команда: имя, данные и идентификатор для ответа."""

    name: str
    data: dict = field(default_factory=dict)
    id: int | None = None


def ocr_metrics(ocr) -> dict[str, int] | None:
    """Здоровье OCR для статистического сообщения (B-24).

    Возвращает None, если у объекта нет метрик (duck-типы движка).
    """
    runs = getattr(ocr, "runs", None)
    if runs is None:
        return None
    lag = getattr(ocr, "lag_seconds", 0)
    if callable(lag):
        lag = lag()
    return {
        "runs": int(runs),
        "failures": int(getattr(ocr, "failures", 0)),
        "last_ms": int(getattr(ocr, "last_ms", 0)),
        "lag": int(lag or 0),
    }


def stats_message(
    snapshot,
    *,
    window_found: bool = True,
    paused: bool = False,
    last_event: str = "",
    ocr: dict[str, Any] | None = None,
    item_values: dict[str, int] | None = None,
    exp_enabled: bool = True,
    exp_hud: bool | None = None,
) -> dict[str, Any]:
    """Снимок сессии для HUD."""
    payload = snapshot.to_dict()
    # Строки опыта на HUD: только при включённом учёте и не скрытом показе.
    # Без явного exp_hud (старый вызов) — как exp_enabled.
    hud_visible = (
        bool(exp_enabled) if exp_hud is None else bool(exp_hud) and bool(exp_enabled)
    )
    payload.update(
        {
            "t": T_STATS,
            "v": PROTOCOL_VERSION,
            "window_found": bool(window_found),
            "paused": bool(paused),
            "last_event": last_event,
            "exp_enabled": bool(exp_enabled),
            "exp_hud": hud_visible,
        }
    )
    if ocr is not None:
        payload["ocr"] = ocr
    if item_values is not None:
        # Необязательное поле протокола: имя → сумма по журналу известных
        # предметов. В сохраняемый снимок сессии не пишется.
        payload["item_values"] = {
            str(name): int(total) for name, total in item_values.items()
        }
    return payload


def drop_message(name: str, total: int, threshold: int = 0, animation: str = "") -> dict[str, Any]:
    return {
        "t": T_DROP,
        "v": PROTOCOL_VERSION,
        "name": name,
        "total": int(total),
        "threshold": int(threshold),
        "animation": animation,
    }


def notice_message(text: str, level: str = "info") -> dict[str, Any]:
    return {"t": T_NOTICE, "v": PROTOCOL_VERSION, "text": text, "level": level}


def session_saved_message(filename: str) -> dict[str, Any]:
    return {"t": T_SESSION_SAVED, "v": PROTOCOL_VERSION, "file": filename}


def window_message(found: bool, title: str = "") -> dict[str, Any]:
    return {"t": T_WINDOW, "v": PROTOCOL_VERSION, "found": bool(found), "title": title}


def encode(message: dict[str, Any]) -> str:
    """Сообщение в строку для stdout (без завершающего перевода строки)."""
    return json.dumps(message, ensure_ascii=False, separators=(",", ":"))


def decode(line: str) -> dict[str, Any] | None:
    """Разбирает строку; мусор и не-объекты возвращают None."""
    # BOM в начале строки ломает json.loads; канал может прийти с ним
    # (PowerShell-пайп, файлы, сохранённые с BOM).
    line = line.lstrip("\ufeff").strip()
    if not line:
        return None
    try:
        value = json.loads(line)
    except (ValueError, TypeError):
        return None
    return value if isinstance(value, dict) else None


def command(name: str, *args: Any) -> dict[str, Any]:
    """Форма v1: позиционные аргументы. Строится и проверяется как раньше."""
    expected = COMMANDS.get(name)
    if expected is None:
        raise ValueError(f"неизвестная команда: {name}")
    if len(args) != expected:
        raise ValueError(f"{name}: ожидалось {expected} аргументов, получено {len(args)}")
    return {"t": T_CMD, "v": PROTOCOL_VERSION, "name": name, "args": list(args)}


def request(name: str, data: dict[str, Any] | None = None, id: int | None = None) -> dict[str, Any]:
    """Форма v2: команда с данными и идентификатором для ответа `result`."""
    if name not in DATA_COMMANDS:
        raise ValueError(f"неизвестная команда: {name}")
    message: dict[str, Any] = {"t": T_CMD, "v": PROTOCOL_VERSION, "name": name}
    if data:
        message["data"] = dict(data)
    if id is not None:
        message["id"] = int(id)
    return message


def result_message(
    id: int | None,
    ok: bool,
    data: dict[str, Any] | None = None,
    error: str = "",
) -> dict[str, Any]:
    """Ответ на команду: `ok:true` с данными либо `ok:false` с текстом ошибки."""
    message: dict[str, Any] = {
        "t": T_RESULT,
        "v": PROTOCOL_VERSION,
        "id": id,
        "ok": bool(ok),
    }
    if ok:
        if data is not None:
            message["data"] = data
    else:
        message["error"] = error or "неизвестная ошибка"
    return message


def legacy_data(name: str, args: tuple) -> dict[str, Any]:
    """v1-позиции → словарь данных; неизвестные команды получают {"args": [...]}."""
    if not args:
        return {}
    names = LEGACY_ARG_NAMES.get(name)
    if names and len(names) == len(args):
        return dict(zip(names, args))
    return {"args": list(args)}


def parse_command(line: str) -> Command | None:
    """Строка от UI → Command(name, data, id) или None, если это не команда.

    Принимает обе формы: v2 (`data`) и v1 (`args` с проверкой числа).
    """
    message = decode(line)
    if not message or message.get("t") != T_CMD:
        return None
    name = message.get("name")
    if not isinstance(name, str):
        return None
    raw_id = message.get("id")
    cmd_id = raw_id if isinstance(raw_id, int) and not isinstance(raw_id, bool) else None
    data = message.get("data")
    if isinstance(data, dict):
        if name not in DATA_COMMANDS:
            return None
        return Command(name, data, cmd_id)
    args = message.get("args")
    if isinstance(args, list):
        expected = COMMANDS.get(name)
        if expected is None or len(args) != expected:
            return None
        return Command(name, legacy_data(name, tuple(args)), cmd_id)
    # v2-команда без данных и без аргументов: допустима для get-запросов.
    if name in DATA_COMMANDS:
        return Command(name, {}, cmd_id)
    return None
