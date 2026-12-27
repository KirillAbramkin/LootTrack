from .audio import AudioPlayer
from .tiers import ANIMATIONS, NO_SOUND, AlertBook, color_for, rarity_for

__all__ = [
    "ANIMATIONS",
    "AlertBook",
    "AudioPlayer",
    "DropFx",
    "NO_SOUND",
    "color_for",
    "rarity_for",
]


def __getattr__(name: str):
    """DropFx тянет Tkinter; headless-движку он не нужен."""
    if name == "DropFx":
        from .fx import DropFx

        return DropFx
    raise AttributeError(name)
