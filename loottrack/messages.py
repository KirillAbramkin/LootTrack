"""Сообщения от рабочего потока к потоку интерфейса."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Union

from .models import AlertTier, ItemEvent, StatsSnapshot


@dataclass(frozen=True)
class StatsMessage:
    stats: StatsSnapshot
    new_items: tuple[ItemEvent, ...] = ()
    last_event: str = ""


@dataclass(frozen=True)
class DropMessage:
    name: str
    total: int
    tier: AlertTier


@dataclass(frozen=True)
class WindowMessage:
    found: bool
    title: str = ""


@dataclass(frozen=True)
class NoticeMessage:
    text: str
    level: str = "info"


@dataclass(frozen=True)
class SessionSavedMessage:
    path: str


@dataclass(frozen=True)
class RegionsMessage:
    """Области захвата изменились, перезагрузить конфиг."""

    origin: str = "engine"


@dataclass(frozen=True)
class ResultMessage:
    """Ответ на команду v2: идентификатор, успех и данные или текст ошибки."""

    id: int | None
    ok: bool
    data: dict | None = None
    error: str = ""


@dataclass(frozen=True)
class QuitMessage:
    reason: str = "engine"


Message = Union[
    StatsMessage,
    DropMessage,
    WindowMessage,
    NoticeMessage,
    SessionSavedMessage,
    RegionsMessage,
    ResultMessage,
    QuitMessage,
]
