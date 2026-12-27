"""Воспроизведение звуков в одном фоновом потоке с кэшем."""

from __future__ import annotations

import logging
import queue
import threading
from pathlib import Path

log = logging.getLogger("alerts.audio")

pygame = None
winsound = None
try:
    import pygame as _pygame

    pygame = _pygame
except ImportError:  # pragma: no cover
    pass
if pygame is None:  # pragma: no cover
    try:
        import winsound as _winsound

        winsound = _winsound
    except ImportError:
        pass


class AudioPlayer:
    def __init__(self, volume: float = 0.8):
        self.volume = max(0.0, min(1.0, volume))
        self.backend = self._init_backend()
        self._queue: queue.Queue[Path | None] = queue.Queue()
        self._cache: dict[str, object] = {}
        self._thread = threading.Thread(target=self._worker, name="audio", daemon=True)
        self._thread.start()
        self._stopped = False

    def _init_backend(self) -> str:
        if pygame is not None:
            try:
                pygame.mixer.init(frequency=44100, size=-16, channels=2, buffer=512)
                return "pygame"
            except Exception as exc:
                log.warning("Не удалось инициализировать pygame.mixer: %s", exc)
        if winsound is not None:
            return "winsound"
        return "none"

    @property
    def available(self) -> bool:
        return self.backend != "none"

    def play(self, path: Path | None) -> None:
        if path is None or self._stopped:
            return
        self._queue.put(path)

    def set_volume(self, volume: float) -> None:
        self.volume = max(0.0, min(1.0, volume))
        if self.backend == "pygame":
            try:
                pygame.mixer.set_num_channels(8)
            except Exception:
                pass
            # Кэшированные звуки держат старую громкость: обновляем каждый.
            for sound in self._cache.values():
                try:
                    sound.set_volume(self.volume)
                except Exception:
                    pass

    def stop(self) -> None:
        if self._stopped:
            return
        self._stopped = True
        self._queue.put(None)
        if self.backend == "pygame":
            try:
                pygame.mixer.stop()
            except Exception:
                pass

    def _worker(self) -> None:
        while True:
            path = self._queue.get()
            if path is None:
                return
            try:
                self._play(path)
            except Exception as exc:
                log.warning("Ошибка воспроизведения %s: %s", path.name, exc)

    def _play(self, path: Path) -> None:
        if self.backend == "pygame":
            # Новый звук заменяет предыдущий, а не наслаивается на него.
            try:
                pygame.mixer.stop()
            except Exception:
                pass
            sound = self._cache.get(str(path))
            if sound is None:
                sound = pygame.mixer.Sound(str(path))
                sound.set_volume(self.volume)
                self._cache[str(path)] = sound
            sound.play()
        elif self.backend == "winsound" and path.suffix.lower() == ".wav":
            flags = winsound.SND_FILENAME | winsound.SND_ASYNC | winsound.SND_NODEFAULT
            winsound.PlaySound(str(path), flags)
