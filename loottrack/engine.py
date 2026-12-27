"""Рабочий поток: захват → OCR → разбор → статистика → алерты."""

from __future__ import annotations

import queue
import threading
import time

from .alerts import AlertBook, AudioPlayer
from .capture import CaptureConfig, ChangeDetector, GameWindow, ScreenGrabber
from .commands import CommandError, CommandRouter
from .config import Settings
from .data import LocationBook, MonsterBook, PriceBook, SessionStore
from .domain import ChatParser, SessionStats
from .domain.exp import ExpParser
from .log import get_logger
from .ocr import OCREngine
from . import protocol, trace
from .messages import (
    DropMessage,
    NoticeMessage,
    ResultMessage,
    SessionSavedMessage,
    StatsMessage,
    WindowMessage,
)
from .models import GoldEvent, StatsSnapshot

log = get_logger("engine")


def chat_enabled(town_paused: bool) -> bool:
    """В мирной локации чат не читаем: покупки и голд не считаются."""
    return not town_paused

PUMP_INTERVAL = 0.02


class Engine(threading.Thread):
    """Единственный поток, который трогает OCR, парсер и статистику.

    Интерфейс общается с ним через `outbox` (исходящие сообщения)
    и `commands` (входящие команды). Доступ к общим объектам — под `lock`.

    Lock-политика (B-08):
    - `stats` и `parser` мутируются только под `self.lock` и только из
      потока движка: `_process_chat` и `_apply_command`.
    - `_push_stats` делает `stats.snapshot()`; вызывается из потока движка,
      поэтому отдельный lock не нужен — мутации к моменту вызова завершены.
    - Чтение снимка из другого потока (headless `_emit_stats`) — под `lock`.
    - `outbox`/`commands` — `queue.Queue`, блокировка не нужна.
    """

    def __init__(
        self,
        settings: Settings,
        capture: CaptureConfig,
        book: PriceBook,
        stats: SessionStats,
        store: SessionStore,
        alerts: AlertBook,
        audio: AudioPlayer,
        ocr: OCREngine,
        outbox: queue.Queue,
    ):
        super().__init__(name="engine", daemon=True)
        self.settings = settings
        self.capture = capture
        self.book = book
        self.stats = stats
        self.store = store
        self.alerts = alerts
        self.audio = audio
        self.ocr = ocr
        self.outbox = outbox
        self.lock = threading.RLock()
        self.commands: queue.Queue = queue.Queue()
        self._stopping = threading.Event()
        self._paused_flag = threading.Event()
        self._reload = threading.Event()
        self.running = False
        self.locations = LocationBook(store.known_locations())
        self.parser = ChatParser(book)
        self.monsters = MonsterBook(
            threshold=float(settings.get("engine.fuzzy_threshold", 0.82))
        )
        self.exp_parser = ExpParser(monsters=self.monsters)
        self.grabber = ScreenGrabber()
        self.window = GameWindow(capture.window_title)
        self._chat_detector = ChangeDetector()
        self._loc_detector = ChangeDetector()
        self._exp_detector = ChangeDetector()
        self._last_ocr = 0.0
        self._last_loc_scan = 0.0
        self._last_exp_ocr = 0.0
        self._exp_primed = False
        # Серия settled-циклов подряд без изменений картинки; обнуляется
        # любым OCR и на reload. Нужна, чтобы выключать force-OCR на
        # стабильной картинке (см. _cycle).
        self._silent_streak = 0
        # Авто-пауза в «нефармовых» локациях (город/башни): покупки не считаем.
        self._town_paused = False
        self._last_save = time.monotonic()
        self._window_reported = True
        self._warned_no_region = False
        self._warned_grab = False
        self._skip_reason = ""
        self._skip_count = 0
        self._skip_at = 0.0
        self._skip_detail = ""
        self.last_stats: StatsSnapshot | None = None
        # Команды интерфейса v2 выполняются здесь же, в потоке движка.
        self.router = CommandRouter(
            settings=settings,
            book=book,
            stats=stats,
            store=store,
            capture=capture,
            alerts=alerts,
            audio=audio,
            on_reload=self.reload_capture,
            ocr=ocr,
        )

    def post(self, command: str, *args, data: dict | None = None, id: int | None = None) -> None:
        self.commands.put((command, args, data, id))

    @property
    def town_paused(self) -> bool:
        """Авто-пауза из-за нефармовой локации (город/башни)."""
        return self._town_paused

    def pause(self) -> None:
        with self.lock:
            self.stats.pause()
        self._paused_flag.set()

    def resume(self) -> None:
        # Если мы в городе, время всё равно остаётся на авто-паузе.
        if not self._town_paused:
            with self.lock:
                self.stats.resume()
        self._paused_flag.clear()

    def stop(self) -> None:
        self._stopping.set()

    def reload_capture(self) -> None:
        self._reload.set()

    def _on_reload(self) -> None:
        log.info("Перечитываю области захвата")
        self.window.refresh_title(self.capture.window_title)
        self._chat_detector.reset()
        self._loc_detector.reset()
        self._exp_detector.reset()
        self._last_ocr = 0.0
        self._last_loc_scan = 0.0
        self._last_exp_ocr = 0.0
        self._exp_primed = False
        self._silent_streak = 0
        self._warned_no_region = False

    def run(self) -> None:  # noqa: C901 - основной цикл, линейная логика
        log.info("Движок запущен")
        self.running = True
        self._window_reported = False
        primed = False
        stats_pushed = False

        while not self._stopping.is_set():
            cycle_started = time.perf_counter()
            # Команды обрабатываем и на паузе: интерфейс должен отвечать всегда.
            self._drain_commands()
            maintain = getattr(self.ocr, "maintain", None)
            if callable(maintain):
                try:
                    maintain()
                except Exception:
                    log.exception("Ошибка обслуживания OCR")
            if not self._paused_flag.is_set():
                try:
                    primed_now = self._cycle(primed)
                    primed = primed_now
                    if not stats_pushed:
                        self._push_stats(())
                        stats_pushed = True
                except Exception:
                    log.exception("Ошибка в цикле опроса")
                    time.sleep(1.0)
            self._sleep_until(cycle_started)

        self.grabber.close()
        self.running = False
        # Команды, поставленные напоследок (например, запросы при закрытии UI),
        # всё равно должны получить ответы.
        self._drain_commands()
        if self._stopping.is_set():
            self._final_save()
        log.info("Движок остановлен")

    def _sleep_until(self, started: float) -> None:
        interval = float(self.settings.get("engine.interval", 0.25))
        remaining = interval - (time.perf_counter() - started)
        if remaining > 0:
            self._stopping.wait(remaining)
        else:
            self._stopping.wait(0.01)

    def _cycle(self, primed: bool) -> bool:
        if self._reload.is_set():
            self._reload.clear()
            self._on_reload()
        if not self.window.find():
            self._report_window(False)
            self._stopping.wait(1.0)
            return primed
        self._report_window(True)
        if self.window.is_minimized():
            self.window.restore()
            self._stopping.wait(0.5)

        client_size = self.window.client_size()
        origin = self.window.client_origin()
        if client_size[0] <= 0 or client_size[1] <= 0:
            if not self._warned_grab:
                self._warned_grab = True
                log.warning("Нулевой размер клиента игры: %s, origin %s", client_size, origin)
            self._stopping.wait(1.0)
            return primed
        if not chat_enabled(self._town_paused):
            # Город/башня: чат не читаем совсем (покупки и голд не считаются),
            # но локацию опрашиваем чаще, чтобы поймать выход.
            self._scan_location(client_size, origin, time.monotonic())
            self._autosave()
            return primed
        chat_region = self.capture.resolve("chat", client_size)
        if chat_region is None:
            if not self._warned_no_region:
                self._warned_no_region = True
                self._notify(
                    "Область чата не задана. Меню → Настройки → Выбрать область.",
                    "warn",
                )
            self._stopping.wait(2.0)
            return primed

        image = self.grabber.grab_region(chat_region, origin)
        if image is None:
            if self.grabber.failed:
                self._stopping.wait(1.0)
            elif not self._warned_grab:
                self._warned_grab = True
                log.warning(
                    "Захват чата вернул пустой кадр: область %s, клиент %s, origin %s",
                    chat_region,
                    client_size,
                    origin,
                )
            return primed

        now = time.monotonic()
        if not primed:
            self._last_ocr = now
            self._process_chat(image, prime=True)
            log.info("Чат синхронизирован, слежу за новыми строками")
            primed = True
        else:
            elapsed = now - self._last_ocr
            force = elapsed >= float(self.settings.get("engine.force_ocr_seconds", 6.0))
            gap = float(self.settings.get("engine.ocr_min_gap", 1.0))
            # Прокрутка чата меняет картинку каждый цикл, и без паузы OCR
            # прогонялся бы подряд несколько раз в секунду. Часть лута приходит
            # не чаще раза в секунду, поэтому ограничиваем частоту чтения.
            settled = elapsed >= gap
            # changed() проверяем только когда пауза прошла: он запоминает
            # картинку, и преждевременный вызов потерял бы сигнал об изменении.
            changed = self._chat_detector.changed(image) if settled else False
            # Force-OCR — страховка от «потерянного» сигнала детектора. Если
            # детектор несколько циклов подряд подтверждает стабильную
            # картинку, форс только жжёт CPU на одном и том же кадре.
            # force_silence=0 возвращает прежний форс каждые force_ocr_seconds.
            silence_limit = int(self.settings.get("engine.force_silence", 4))
            suppressed = False
            if force and silence_limit > 0 and self._silent_streak >= silence_limit:
                force = False
                suppressed = True
                self._trace_skip(
                    "force-OCR выключен: картинка стабильна",
                    "%d циклов без изменений" % self._silent_streak,
                )
            if force or (settled and changed):
                self._flush_skip_trace()
                self._last_ocr = now
                self._silent_streak = 0
                self._process_chat(image, prime=False)
            elif not settled:
                # Причина должна быть постоянной: иначе счётчик не накапливается
                # и каждая строка пишется отдельно, забивая трассировку.
                self._trace_skip("ждём паузу между чтениями", "прошло %.2fс из %.2fс" % (elapsed, gap))
            else:
                self._silent_streak += 1
                # При подавлённом форсе причина уже записана выше.
                if not suppressed:
                    self._trace_skip("картинка чата не изменилась", "%.2fс с последнего чтения" % elapsed)
            if force:
                self._push_stats(())

        self._scan_location(client_size, origin, now)
        self._scan_exp(client_size, origin, now)
        self._autosave()
        return primed

    def _trace_skip(self, reason: str, detail: str = "") -> None:
        """Пишет в трассировку, почему OCR в этом цикле не запускался.

        Цикл идёт четыре раза в секунду, а чтение — примерно раз в секунду,
        поэтому `reason` обязан быть постоянным: он накапливается по счётчику
        и выводится не чаще раза в две секунды. Меняющаяся деталь (сколько
        прошло времени) подставляется в момент вывода.
        """
        if not trace.enabled():
            return
        self._skip_detail = detail
        if reason != self._skip_reason or time.monotonic() - self._skip_at >= 2.0:
            self._flush_skip_trace()
            self._skip_reason = reason
            self._skip_at = time.monotonic()
        self._skip_count += 1

    def _flush_skip_trace(self) -> None:
        if trace.enabled() and self._skip_count:
            text = "нет OCR x%d подряд: %s" % (self._skip_count, self._skip_reason)
            if self._skip_detail:
                text += " (%s)" % self._skip_detail
            trace.write(text)
        self._skip_count = 0
        self._skip_reason = ""
        self._skip_detail = ""

    def _process_chat(self, image, prime: bool) -> None:
        lines = self.ocr.read_chat_lines(image)
        if prime:
            with self.lock:
                self.parser.prime(lines)
            return

        with self.lock:
            events = self.parser.parse_frame(lines, self.stats.location)
            if not events:
                return
            new_items = []
            for event in events:
                self.stats.apply(event)
                if isinstance(event, GoldEvent):
                    continue
                new_items.append(event)
                self._fire_alert(event)
        note_drops = getattr(self.ocr, "note_drops", None)
        if callable(note_drops):
            note_drops(len(events))
        self._push_stats(tuple(new_items))

    def _fire_alert(self, event) -> None:
        if not event.resolved or event.total <= 0:
            return
        tier = self.alerts.check(event.total)
        if tier is None:
            return
        if tier.has_sound:
            self.audio.play(self.alerts.sound_path(tier.sound))
        self.outbox.put(DropMessage(event.name, event.total, tier))

    def _scan_location(self, client_size, origin, now: float) -> None:
        # В «нефармовой» локации опрашиваем чаще, чтобы быстро поймать выход.
        key = "engine.location_scan_fast" if self._town_paused else "engine.location_scan_seconds"
        fallback = 3.0 if self._town_paused else 15.0
        interval = float(self.settings.get(key, fallback))
        if now - self._last_loc_scan < interval:
            return
        self._last_loc_scan = now
        region = self.capture.resolve("location", client_size)
        if region is None:
            return
        image = self.grabber.grab_region(region, origin)
        if image is None or not self._loc_detector.changed(image):
            return
        text = self.ocr.read_line(image)
        if not text:
            return
        name = self.locations.accept(text)
        if not name:
            if self.locations.rejected % 10 == 1:
                log.debug("Отброшено название локации: %r", text)
            return
        excluded = {
            str(item).strip().lower()
            for item in (self.settings.get("engine.excluded_locations", []) or [])
        }
        now_excluded = name.strip().lower() in excluded
        with self.lock:
            changed = self.stats.set_location(name)
        if now_excluded:
            if not self._town_paused:
                # Вход в город/башню: покупки с рынка не считаем, время стоит.
                self._town_paused = True
                if not self._paused_flag.is_set():
                    with self.lock:
                        self.stats.pause()
                self._notify(f"пауза: {name}", "info")
                self._push_stats(())
            return
        if self._town_paused:
            self._town_paused = False
            if not self._paused_flag.is_set():
                with self.lock:
                    self.stats.resume()
            self._notify("фарм продолжен", "ok")
            self._push_stats(())
            return
        if changed:
            self._push_stats(())

    def _exp_enabled(self) -> bool:
        return bool(self.settings.get("engine.exp_enabled", True))

    def _scan_exp(self, client_size, origin, now: float) -> None:
        """Чтение области опыта (лог боя) и учёт убийств/опыта."""
        self.monsters.set_threshold(float(self.settings.get("engine.fuzzy_threshold", 0.82)))
        if not self._exp_enabled():
            self._exp_primed = False
            self._last_exp_ocr = 0.0
            self._exp_detector.reset()
            return
        if getattr(self.capture, "exp", None) is None:
            self._exp_primed = False
            self._last_exp_ocr = 0.0
            return
        region = self.capture.resolve("exp", client_size)
        if region is None:
            self._exp_primed = False
            self._last_exp_ocr = 0.0
            return
        gap = float(self.settings.get("engine.ocr_min_gap", 1.0))
        if self._last_exp_ocr and now - self._last_exp_ocr < gap:
            return
        image = self.grabber.grab_region(region, origin)
        if image is None:
            return
        if not self._exp_primed:
            self._last_exp_ocr = now
            self._exp_detector.changed(image)
            lines = self.ocr.read_chat_lines(image)
            with self.lock:
                skipped = self.exp_parser.prime(lines)
            log.info("Журнал опыта синхронизирован, пропущено строк: %d", skipped)
            self._exp_primed = True
            return
        if not self._exp_detector.changed(image):
            return
        self._last_exp_ocr = now
        lines = self.ocr.read_chat_lines(image)
        with self.lock:
            events = self.exp_parser.parse_frame(lines)
            if not events:
                return
            for event in events:
                self.stats.apply_kill(event.monster, event.exp)
                log.info("Добыча: опыт +%d за %s (%s)", event.exp, event.monster, self.stats.location)
        self._push_stats(())

    def _autosave(self) -> None:
        interval = float(self.settings.get("engine.autosave_seconds", 300))
        if time.monotonic() - self._last_save < interval:
            return
        self._last_save = time.monotonic()
        self._save()

    def _save(self) -> None:
        try:
            with self.lock:
                snapshot = self.stats.snapshot()
                events = list(self.stats.event_log)
            path = self.store.save(snapshot, events)
        except Exception as exc:
            log.warning("Не удалось сохранить сессию: %s", exc)
            return
        log.info("Сессия сохранена: %s", path.name)
        self.outbox.put(SessionSavedMessage(path.name))

    def _final_save(self) -> None:
        self._save()

    def _drain_commands(self) -> None:
        while True:
            try:
                command, args, data, cmd_id = self.commands.get_nowait()
            except queue.Empty:
                return
            self._apply_command(command, args, data, cmd_id)

    def _apply_command(
        self, command: str, args: tuple, data: dict | None, cmd_id: int | None
    ) -> None:
        if data is None:
            data = protocol.legacy_data(command, args)
        if command == "save":
            self._save()
            if cmd_id is not None:
                self.outbox.put(ResultMessage(cmd_id, True, data={"saved": True}))
            return
        if command == "reset":
            # Сброс = сохранить текущую сессию и начать новую, а не потерять её.
            self._save()
            self.store.rotate()
            with self.lock:
                self.stats.reset()
            self._last_save = time.monotonic()
            self._notify("Сессия сохранена, начата новая", "ok")
            self._push_stats(())
            if cmd_id is not None:
                self.outbox.put(
                    ResultMessage(cmd_id, True, data={"saved": True, "reset": True})
                )
            return
        try:
            if command in CommandRouter.MUTATIONS:
                # Мутации трогают статистику: под той же блокировкой, что и насос.
                with self.lock:
                    payload = self.router.apply(command, data)
            else:
                payload = self.router.apply(command, data)
        except CommandError as exc:
            log.warning("Команда %s отклонена: %s", command, exc)
            if cmd_id is not None:
                self.outbox.put(ResultMessage(cmd_id, False, error=str(exc)))
            return
        except Exception:
            log.exception("Ошибка команды %s", command)
            if cmd_id is not None:
                self.outbox.put(ResultMessage(cmd_id, False, error="внутренняя ошибка"))
            return
        if command in CommandRouter.MUTATIONS:
            with self.lock:
                self._push_stats(())
        if cmd_id is not None:
            self.outbox.put(ResultMessage(cmd_id, True, data=payload))

    def _push_stats(self, new_items: tuple) -> None:
        snapshot = self.stats.snapshot()
        self.last_stats = snapshot
        self.outbox.put(StatsMessage(snapshot, new_items, self.stats.last_event))

    def _report_window(self, found: bool) -> None:
        if found == self._window_reported:
            return
        self._window_reported = found
        self.outbox.put(WindowMessage(found, self.window.get_title() if found else ""))

    def _notify(self, text: str, level: str = "info") -> None:
        self.outbox.put(NoticeMessage(text, level))
