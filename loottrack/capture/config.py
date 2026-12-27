"""Конфиг областей захвата: окно игры + прямоугольники чата и локации."""

from __future__ import annotations

from pathlib import Path

from ..jsonio import read_json, write_json
from ..log import get_logger
from ..models import Region
from ..paths import CONFIG_FILE

log = get_logger("capture.config")

DEFAULT_WINDOW_TITLE = "Royal Quest"


def default_config() -> dict:
    return {
        "game": {
            "window_title": DEFAULT_WINDOW_TITLE,
            "client_size": [0, 0],
        },
        "regions": {
            "chat": None,
            "location": None,
            "exp": None,
        },
    }


class CaptureConfig:
    """Хранит области в координатах клиентской области окна игры.

    Прямоугольник калибруется под конкретный размер окна (`client_size`),
    а при другом размере пропорционально масштабируется.
    """

    def __init__(self, path: Path | None = None):
        self.path = path or CONFIG_FILE
        self._data = read_json(self.path, None) or default_config()
        self._migrate()

    def _migrate(self) -> None:
        base = default_config()
        base["game"].update(self._data.get("game") or {})
        client_size = base["game"].get("client_size") or [0, 0]
        regions = self._data.get("regions") or {}
        migrated = {}
        for name in ("chat", "location", "exp"):
            region = _parse_region(regions.get(name))
            migrated[name] = (
                {"rect": region.as_list(), "client_size": list(client_size)} if region else None
            )
        base["regions"] = migrated
        self._data = base
        if not self.has_chat:
            log.warning(
                "Область чата не задана. Меню → Настройки → Выбрать области."
            )

    @property
    def window_title(self) -> str:
        return self._data["game"].get("window_title") or DEFAULT_WINDOW_TITLE

    @window_title.setter
    def window_title(self, value: str) -> None:
        self._data["game"]["window_title"] = value

    @property
    def calibrated_size(self) -> tuple[int, int]:
        size = self._data["game"].get("client_size") or [0, 0]
        try:
            return int(size[0]), int(size[1])
        except (TypeError, ValueError, IndexError):
            return 0, 0

    def region(self, name: str) -> Region | None:
        return _parse_region(self._data["regions"].get(name))

    @property
    def chat(self) -> Region | None:
        return self.region("chat")

    @property
    def location(self) -> Region | None:
        return self.region("location")

    @property
    def exp(self) -> Region | None:
        return self.region("exp")

    @property
    def has_chat(self) -> bool:
        return self.chat is not None

    def resolve(self, name: str, client_size: tuple[int, int]) -> Region | None:
        region = self.region(name)
        if region is None:
            return None
        base = self.calibrated_size
        if base[0] <= 0 or base[1] <= 0:
            return region
        return region.scaled(base[0], base[1], client_size[0], client_size[1])

    def set_region(self, name: str, region: Region | None, client_size: tuple[int, int]) -> bool:
        if region is None:
            self._data["regions"][name] = None
        else:
            self._data["regions"][name] = {
                "rect": region.as_list(),
                "client_size": [int(client_size[0]), int(client_size[1])],
            }
        self._data["game"]["client_size"] = [int(client_size[0]), int(client_size[1])]
        written = write_json(self.path, self._data)
        log.info(
            "Область '%s': %s (окно %dx%d)%s",
            name,
            region.as_list() if region else "не задана",
            client_size[0],
            client_size[1],
            "" if written else " — НЕ УДАЛОСЬ ЗАПИСАТЬ config.json",
        )
        return bool(written)

    def set_regions(
        self,
        chat: Region | None,
        location: Region | None,
        exp: Region | None,
        client_size: tuple[int, int],
    ) -> bool:
        """Записывает три области одним сохранением config.json."""
        size = [int(client_size[0]), int(client_size[1])]
        for name, region in (("chat", chat), ("location", location), ("exp", exp)):
            if region is None:
                self._data["regions"][name] = None
            else:
                self._data["regions"][name] = {
                    "rect": region.as_list(),
                    "client_size": list(size),
                }
        self._data["game"]["client_size"] = list(size)
        written = write_json(self.path, self._data)
        log.info(
            "Области: chat=%s, location=%s, exp=%s (окно %dx%d)%s",
            chat.as_list() if chat else "не задана",
            location.as_list() if location else "не задана",
            exp.as_list() if exp else "не задана",
            client_size[0],
            client_size[1],
            "" if written else " — НЕ УДАЛОСЬ ЗАПИСАТЬ config.json",
        )
        return bool(written)

    def reload(self) -> None:
        self._data = read_json(self.path, None) or default_config()
        self._migrate()

    def save(self) -> None:
        write_json(self.path, self._data)


def _parse_region(value) -> Region | None:
    if isinstance(value, dict):
        value = value.get("rect")
    return Region.from_value(value)
