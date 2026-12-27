"""Обёртка над Tesseract с учётом порогов и метрик.

Основной путь — персистентный `libtesseract-5.dll` через ctypes: процесс
`tesseract.exe` на каждый вызов не запускается, модель `rus+eng` грузится один
раз, а длинный чат распознаётся параллельно по горизонтальным полосам (у
каждого потока свой `TessBaseAPI`). Число экземпляров задаётся настройкой
`engine.ocr_workers`: `"auto"` (старт с 1, рост до 5 при нагрузке) или
фиксированное `1..5`. При ошибке загрузки/инициализации FFI или распознавания
используется прежний fallback через `pytesseract`.
"""

from __future__ import annotations

import atexit
import ctypes
import os
import re
import threading
import time
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import local as _thread_local

from PIL import Image
import pytesseract

from ..log import get_logger
from ..paths import TESSERACT_DIR, find_tesseract
from .. import trace
from . import preprocess

log = get_logger("ocr")

CHAT_CONFIG = "--psm 6 --oem 3"
LINE_CONFIG = "--psm 7 --oem 3"
CHAT_PSM = 6
LINE_PSM = 7
# Больше полос — меньше времени на кадр, но больше одновременных ядер.
MAX_OCR_WORKERS = 5
# Политика auto: повышаем работников при медленном кадре или частых дропах;
# после 60 с без OCR-активности возвращаемся к одному экземпляру.
AUTO_SLOW_MS = 100
AUTO_DROP_WINDOW_S = 5.0
AUTO_DROP_THRESHOLD = 3
AUTO_COOLDOWN_S = 60.0
_CLEAN_RE = re.compile(r"[^\w\s\-]", re.UNICODE)
_SPACES_RE = re.compile(r"\s+")


class TesseractNotFound(RuntimeError):
    pass


def normalize_workers(value) -> int | str:
    """Приводит `engine.ocr_workers` к `'auto'` или целому 1..5.

    Некорректное значение заменяется на `'auto'` с предупреждением.
    """
    original = value
    if isinstance(value, str):
        text = value.strip().lower()
        if text == "auto":
            return "auto"
        if text.isdigit():
            value = int(text)
        else:
            value = None
    elif isinstance(value, bool):
        value = None
    elif isinstance(value, float):
        value = int(value) if value.is_integer() else None
    if isinstance(value, int) and 1 <= value <= MAX_OCR_WORKERS:
        return value
    log.warning(
        "engine.ocr_workers=%r: ожидается 'auto' или 1..%d; использую 'auto'",
        original,
        MAX_OCR_WORKERS,
    )
    return "auto"


def select_workers(
    setting: int | str,
    current: int,
    bands: int,
    last_chat_ms: int,
    drops_in_window: int,
) -> tuple[int, str]:
    """Решает, нужно ли в режиме `auto` поднять число работников.

    Возвращает `(target, reason)`; `reason` пустой, если менять нечего.
    Для фиксированного режима всегда возвращает заданное число.
    """
    if setting != "auto":
        return int(setting), ""
    desired = max(1, min(MAX_OCR_WORKERS, int(bands)))
    if desired > 1 and last_chat_ms > AUTO_SLOW_MS:
        return desired, f"медленно {int(last_chat_ms)} мс"
    if desired > 1 and drops_in_window >= AUTO_DROP_THRESHOLD:
        return desired, f"дропы {drops_in_window}/{AUTO_DROP_WINDOW_S:g} с"
    return current, ""


def _short_path(path) -> str:
    """Короткий 8.3-путь Windows: Tesseract плохо читает кириллицу в env."""
    if os.name != "nt":
        return str(path)
    try:
        buffer = ctypes.create_unicode_buffer(1024)
        if ctypes.windll.kernel32.GetShortPathNameW(str(path), buffer, 1024):
            return buffer.value
    except Exception:  # noqa: BLE001 — путь остаётся длинным
        pass
    return str(path)


def _encode_path(path: Path) -> bytes:
    text = _short_path(path)
    try:
        return text.encode("ascii")
    except UnicodeEncodeError:
        return text.encode("utf-8")


def split_bands(image: Image.Image, parts: int) -> list[tuple[int, int]]:
    """Делит изображение на горизонтальные полосы по промежуткам между строками.

    Возвращает `[(y0, y1), ...]`. Если надёжных промежутков не нашлось,
    возвращает одну полосу `(0, height)` — тогда точность гарантированно не
    пострадает от разрезания строки.
    """
    gray = image if image.mode == "L" else image.convert("L")
    w, h = gray.size
    parts = min(max(1, parts), max(1, h // 60))
    if parts <= 1:
        return [(0, h)]
    mask = gray.point(lambda v: 255 if v < 128 else 0)
    try:
        resample = Image.Resampling.BOX
    except AttributeError:  # Pillow < 9.1
        resample = Image.BOX
    prof = mask.resize((1, h), resample).tobytes()
    runs: list[tuple[int, int]] = []
    start: int | None = None
    for y, value in enumerate(prof):
        low = value <= 12
        if low and start is None:
            start = y
        elif not low and start is not None:
            # Короткие «низкие» полосы — это края глифов, а не промежутки
            # между строками; резать по ним нельзя (иначе строка попадёт
            # на границу полосы и распознается хуже).
            if y - start >= 6:
                runs.append((start, y - 1))
            start = None
    if start is not None and h - start >= 6:
        runs.append((start, h - 1))
    cuts = [0]
    for i in range(1, parts):
        target = h * i / parts
        near = [
            (abs((a + b) / 2 - target), (a + b) // 2)
            for a, b in runs
            if a > cuts[-1] + 4 and abs((a + b) / 2 - target) <= h / (parts * 2)
        ]
        if near:
            cuts.append(min(near)[1])
    cuts.append(h)
    if len(cuts) <= 2:
        return [(0, h)]
    return [(cuts[i], cuts[i + 1]) for i in range(len(cuts) - 1)]


class _TessFFI:
    """ctypes-обёртка над libtesseract с отдельным TessBaseAPI на поток."""

    def __init__(self, tess_dir: Path, tessdata: Path, lang: str, workers: int):
        self._tess_dir = tess_dir
        self._tessdata = _encode_path(tessdata)
        self._lang = lang.encode("ascii", errors="replace")
        self._workers = max(1, min(MAX_OCR_WORKERS, int(workers)))
        self._tls = _thread_local()
        self._apis: list[int] = []
        self._apis_lock = threading.Lock()
        self._closed = False
        self._dll_dir = None
        dll_path = tess_dir / "libtesseract-5.dll"
        if not dll_path.is_file():
            raise OSError(f"нет {dll_path}")
        if os.name == "nt" and hasattr(os, "add_dll_directory"):
            self._dll_dir = os.add_dll_directory(str(tess_dir))
        self._lib = ctypes.CDLL(str(dll_path))
        lib = self._lib
        lib.TessBaseAPICreate.restype = ctypes.c_void_p
        lib.TessBaseAPIInit3.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.TessBaseAPIInit3.restype = ctypes.c_int
        lib.TessBaseAPISetPageSegMode.argtypes = [ctypes.c_void_p, ctypes.c_int]
        lib.TessBaseAPISetPageSegMode.restype = None
        lib.TessBaseAPISetImage.argtypes = [
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
        ]
        lib.TessBaseAPISetImage.restype = None
        lib.TessBaseAPIGetUTF8Text.argtypes = [ctypes.c_void_p]
        lib.TessBaseAPIGetUTF8Text.restype = ctypes.c_void_p
        lib.TessDeleteText.argtypes = [ctypes.c_void_p]
        lib.TessDeleteText.restype = None
        lib.TessBaseAPIEnd.argtypes = [ctypes.c_void_p]
        lib.TessBaseAPIEnd.restype = None
        lib.TessBaseAPIDelete.argtypes = [ctypes.c_void_p]
        lib.TessBaseAPIDelete.restype = None
        self._executor: ThreadPoolExecutor | None = None

    @property
    def workers(self) -> int:
        return self._workers

    def start(self) -> None:
        self._apply_pool(self._workers)

    def resize(self, workers: int) -> None:
        """Меняет число потоков/экземпляров API.

        Рост не пересоздаёт пул: `ThreadPoolExecutor` создаётся сразу с запасом
        `MAX_OCR_WORKERS`, а новые потоки/API поднимаются лениво при следующем
        распознавании (их инициализация идёт параллельно с работой старых).
        Снижение пересоздаёт пул и освобождает лишние `TessBaseAPI`.
        """
        workers = max(1, min(MAX_OCR_WORKERS, int(workers)))
        if workers == self._workers and self._executor is not None:
            return
        if workers > self._workers and self._executor is not None and not self._closed:
            self._workers = workers
            return
        self._apply_pool(workers)

    def _stop_pool(self) -> None:
        executor, self._executor = self._executor, None
        if executor is not None:
            executor.shutdown(wait=True)
        with self._apis_lock:
            apis, self._apis = self._apis, []
        for api in apis:
            try:
                self._lib.TessBaseAPIEnd(api)
                self._lib.TessBaseAPIDelete(api)
            except Exception:  # noqa: BLE001 — при выходе важнее не упасть
                pass

    def _apply_pool(self, workers: int) -> None:
        if self._closed:
            return
        self._stop_pool()
        self._workers = workers
        self._executor = ThreadPoolExecutor(
            max_workers=MAX_OCR_WORKERS,
            thread_name_prefix="ocr",
            initializer=self._init_worker,
        )
        # Прогрев: поднимаем только текущие workers потоков/API; остальные
        # потоки появятся лениво при росте, не занимая память заранее.
        blank = Image.new("L", (8, 8), 255)
        list(self._executor.map(lambda _: self._recognize_gray(blank, CHAT_PSM), range(workers)))

    def _init_worker(self) -> None:
        self._api()

    def _api(self):
        api = getattr(self._tls, "api", None)
        if api is not None:
            return api
        lib = self._lib
        api = lib.TessBaseAPICreate()
        if not api:
            raise RuntimeError("TessBaseAPICreate вернул NULL")
        rc = lib.TessBaseAPIInit3(api, self._tessdata, self._lang)
        if rc != 0:
            lib.TessBaseAPIDelete(api)
            raise RuntimeError(f"TessBaseAPIInit3 вернул {rc}")
        self._tls.api = api
        with self._apis_lock:
            self._apis.append(api)
        return api

    def _recognize_gray(self, image: Image.Image, psm: int) -> str:
        gray = image if image.mode == "L" else image.convert("L")
        raw = gray.tobytes()
        buf = ctypes.create_string_buffer(raw, len(raw))
        w, h = gray.size
        api = self._api()
        lib = self._lib
        lib.TessBaseAPISetPageSegMode(api, psm)
        lib.TessBaseAPISetImage(api, ctypes.cast(buf, ctypes.c_void_p), w, h, 1, w)
        pointer = lib.TessBaseAPIGetUTF8Text(api)
        if not pointer:
            return ""
        try:
            return ctypes.string_at(pointer).decode("utf-8", errors="replace")
        finally:
            lib.TessDeleteText(pointer)

    def recognize_chat(self, image: Image.Image) -> str:
        assert self._executor is not None
        bands = split_bands(image, self._workers)
        if len(bands) <= 1:
            future = self._executor.submit(self._recognize_gray, image, CHAT_PSM)
            return future.result()
        futures = [
            self._executor.submit(self._recognize_gray, image.crop((0, y0, image.width, y1)), CHAT_PSM)
            for y0, y1 in bands
        ]
        chunks = []
        for future in futures:
            text = future.result().strip("\f\r\n ")
            if text:
                chunks.append(text)
        return "\n".join(chunks)

    def recognize_line(self, image: Image.Image) -> str:
        assert self._executor is not None
        future = self._executor.submit(self._recognize_gray, image, LINE_PSM)
        return future.result()

    def close(self) -> None:
        """Останавливает пул и освобождает API/DLL-каталог.

        API создавались в потоках пула, но Tesseract не привязан к потоку
        жёстко: `shutdown(wait=True)` гарантирует, что вызовов распознавания
        в полёте уже нет, а `OCREngine` используется из одного потока движка,
        поэтому освобождать API здесь безопасно.
        """
        if self._closed:
            return
        self._closed = True
        self._stop_pool()
        dll_dir, self._dll_dir = self._dll_dir, None
        if dll_dir is not None:
            try:
                dll_dir.close()
            except Exception:  # noqa: BLE001
                pass


class OCREngine:
    def __init__(self, lang: str = "rus+eng", scale: int = 2, workers="auto"):
        cmd = find_tesseract()
        if not cmd:
            raise TesseractNotFound(
                "Tesseract не найден. Положите папку Tesseract-OCR рядом с программой "
                "или установите Tesseract и добавьте его в PATH."
            )
        pytesseract.pytesseract.tesseract_cmd = cmd
        self.lang = lang
        self.scale = scale
        self.workers_setting = normalize_workers(workers)
        self._auto = self.workers_setting == "auto"
        initial_workers = 1 if self._auto else int(self.workers_setting)
        self._last_chat_ms = 0
        self._last_boost = 0.0
        self._drop_times: deque[float] = deque(maxlen=256)
        self._drops_lock = threading.Lock()
        # Tesseract ищет tessdata относительно cwd, а не exe. Указываем
        # каталог явно: иначе portable-запуск из другой папки не видит языки.
        # Кириллица/пробелы в пути ломают Tesseract, поэтому на Windows
        # берём короткий 8.3-путь.
        tessdata = TESSERACT_DIR / "tessdata"
        self.tessdata_arg = ""
        if tessdata.is_dir():
            path = _short_path(tessdata)
            os.environ["TESSDATA_PREFIX"] = path
            if " " not in path:
                self.tessdata_arg = f"--tessdata-dir {path}"
        self.runs = 0
        self.failures = 0
        self.last_ms = 0
        self.last_success = 0.0
        self._backend: _TessFFI | None = None
        self._backend_error = ""
        tess_dir = Path(cmd).resolve().parent
        if not (tess_dir / "libtesseract-5.dll").is_file():
            tess_dir = TESSERACT_DIR
        if (tess_dir / "libtesseract-5.dll").is_file() and (tess_dir / "tessdata").is_dir():
            started = time.perf_counter()
            backend = None
            try:
                backend = _TessFFI(tess_dir, tess_dir / "tessdata", lang, initial_workers)
                backend.start()
                self._backend = backend
                atexit.register(self.close)
                mode = "auto" if self._auto else f"fixed {initial_workers}"
                log.info(
                    "OCR: libtesseract (%s), язык %s, масштаб %dx, работников %d (%s), запуск %d мс",
                    tess_dir,
                    lang,
                    scale,
                    initial_workers,
                    mode,
                    int((time.perf_counter() - started) * 1000),
                )
            except Exception as exc:  # noqa: BLE001 — остаётся fallback
                if backend is not None:
                    try:
                        backend.close()
                    except Exception:  # noqa: BLE001
                        pass
                self._backend_error = str(exc)
                log.warning("Постоянный OCR недоступен (%s), fallback на tesseract.exe", exc)
        else:
            log.info("OCR: fallback tesseract.exe (%s), язык %s, масштаб %dx", cmd, lang, scale)

    @property
    def current_workers(self) -> int:
        backend = self._backend
        if backend is not None:
            return backend.workers
        return 1 if self._auto else int(self.workers_setting)

    def close(self) -> None:
        backend, self._backend = self._backend, None
        if backend is not None:
            backend.close()

    def note_drops(self, count: int) -> None:
        """Сигнал от движка: в кадре распознано `count` новых событий дропа."""
        if not self._auto or count <= 0:
            return
        now = time.monotonic()
        with self._drops_lock:
            for _ in range(min(int(count), 64)):
                self._drop_times.append(now)
            cutoff = now - AUTO_DROP_WINDOW_S
            while self._drop_times and self._drop_times[0] < cutoff:
                self._drop_times.popleft()

    def _recent_drops(self, now: float) -> int:
        with self._drops_lock:
            cutoff = now - AUTO_DROP_WINDOW_S
            while self._drop_times and self._drop_times[0] < cutoff:
                self._drop_times.popleft()
            return len(self._drop_times)

    def _apply_auto_workers(self, bands: int, now: float) -> None:
        backend = self._backend
        if not self._auto or backend is None:
            return
        current = backend.workers
        target, reason = select_workers(
            self.workers_setting,
            current,
            bands,
            self._last_chat_ms,
            self._recent_drops(now),
        )
        if not reason:
            return
        if target != current:
            log.info("OCR: работников %d -> %d (%s)", current, target, reason)
            backend.resize(target)
        self._last_boost = now

    def maintain(self, now: float | None = None) -> None:
        """Вызывается движком в цикле: освобождает лишние API после простоя.

        Cooldown считается только от последнего повышающего сигнала
        (`_last_boost`: медленный кадр или частые дропы). Обычные быстрые
        OCR-вызовы его не сбрасывают, поэтому после 60 с без повышающих
        сигналов (в т.ч. при активном быстром чате) число экземпляров
        возвращается к одному.
        """
        backend = self._backend
        if not self._auto or backend is None or backend.workers <= 1:
            return
        now = time.monotonic() if now is None else now
        if self._last_boost and now - self._last_boost >= AUTO_COOLDOWN_S:
            log.info(
                "OCR: работников %d -> 1 (без повышающих сигналов %d с)",
                backend.workers,
                int(now - self._last_boost),
            )
            backend.resize(1)

    def _fallback(self, image: Image.Image, psm: int) -> str:
        config = CHAT_CONFIG if psm == CHAT_PSM else LINE_CONFIG
        if self.tessdata_arg:
            config = f"{config} {self.tessdata_arg}"
        return pytesseract.image_to_string(image, lang=self.lang, config=config)

    def _recognize_prepared(self, image: Image.Image, psm: int, chat: bool) -> str:
        backend = self._backend
        if backend is not None:
            try:
                if chat:
                    return backend.recognize_chat(image)
                return backend.recognize_line(image)
            except Exception as exc:  # noqa: BLE001 — переключаемся на fallback
                self._backend_error = str(exc)
                log.warning("Ошибка libtesseract (%s), fallback на tesseract.exe", exc)
                self.close()
        return self._fallback(image, psm)

    def read_chat_lines(self, image) -> list[str]:
        started = time.perf_counter()
        now = time.monotonic()
        try:
            prep = preprocess.for_chat(image, self.scale)
            if self._auto and self._backend is not None:
                bands = len(split_bands(prep, MAX_OCR_WORKERS))
                self._apply_auto_workers(bands, now)
            text = self._recognize_prepared(prep, CHAT_PSM, chat=True)
            self.runs += 1
            self.last_success = time.monotonic()
        except Exception as exc:  # noqa: BLE001 — как и раньше, не роняем движок
            self.failures += 1
            log.warning("Ошибка OCR: %s", exc)
            text = ""
        finally:
            self.last_ms = int((time.perf_counter() - started) * 1000)
            self._last_chat_ms = self.last_ms
        raw_lines = text.split("\n")
        index = trace.next_frame()
        if trace.enabled():
            non_empty = sum(1 for raw in raw_lines if raw.strip())
            trace.write("OCR#%d мс=%d сырых строк=%d" % (index, self.last_ms, non_empty))
        lines = []
        for raw in raw_lines:
            line = raw.strip()
            if not line:
                continue
            if len(line) > 5:
                lines.append(line)
                if trace.enabled():
                    trace.write('  + "%s"' % line)
            elif trace.enabled():
                trace.write('  ! отброшено (<6 символов): "%s"' % line)
        if trace.enabled():
            trace.write("  итого строк для парсера: %d" % len(lines))
        return lines

    def read_line(self, image) -> str | None:
        started = time.perf_counter()
        try:
            prep = preprocess.for_location(image, 3)
            text = self._recognize_prepared(prep, LINE_PSM, chat=False)
            self.runs += 1
            self.last_success = time.monotonic()
        except Exception as exc:  # noqa: BLE001
            self.failures += 1
            log.warning("Ошибка OCR: %s", exc)
            text = ""
        finally:
            self.last_ms = int((time.perf_counter() - started) * 1000)
        text = _CLEAN_RE.sub("", text)
        text = _SPACES_RE.sub(" ", text).strip()
        return text or None

    def lag_seconds(self) -> int:
        """Сколько секунд прошло с последнего успешного чтения (0 — не было)."""
        if self.last_success <= 0:
            return 0
        return max(0, int(time.monotonic() - self.last_success))
