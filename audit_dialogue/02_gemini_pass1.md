# Диалог с Gemini (Argon 4) — проход 1: оптимизация/скорость, логика, ревизия находок Claude

Сохранено: 2026-12-30
Промт: audit_bundle/prompt_agent_plan_pass1.md

---

1. Оптимизация и скорость — вердикт

Базовый цикл движка (ui-rune/src/engine/mod.rs:1389-1442) спит на recv_timeout, SQLite открыта в WAL (ui-rune/src/engine/store.rs:1785), кэш иконок ограничен (ui-rune/src/item_icons.rs:18), окна панели и FX создаются лениво (ui-rune/src/main.rs:320,1382). Однако обнаружены горячие точки, создающие постоянный фоновый шум в CPU/Win32/GDI/диске и пиковые просадки при OCR и FX.

Severity	file:line	Проблема	Влияние на CPU / RAM / GPU / FPS	Исправление (сложность / риск)
high (P0)	ui-rune/src/main.rs:1051-1171	logo_loop вечно спит по 8 мс (125 Гц): в Glass берёт LOGO.lock(), в Royal делает 4×FindWindowW + 2×GetWindowRect за тик (~500 FindWindowW/с с UTF-16 аллокациями)	Постоянный фон CPU и блокировки Win32 USER32, риск джиттера 1% low FPS (замерить)	Парковать поток на Condvar, когда !LOGO_ACTIVE; кэшировать HWND; обновлять позицию только по событию смены темы/размера/видимости (низкая / низкий)
high (P0)	ui-rune/src/engine/ocr.rs:22,89-107,1080-1104,1242-1259	В auto при AUTO_SLOW_MS = 100 пул растёт до MAX_OCR_WORKERS = 5 потоков обычного приоритета, сжимается/растёт от высоты текста и блокирует цикл движка на rx.recv()	Всплески CPU до 5 ядер (+ OpenMP внутри DLL, проверить) → просадки 1% low FPS; ×5 RAM на инстансы Tesseract	Ограничить auto до 2 воркеров, поднять порог до ~350–400 мс (по замерам), задать THREAD_PRIORITY_BELOW_NORMAL и OMP_THREAD_LIMIT=1 (низкая / низкий)
high (P0)	ui-rune/src/engine/capture.rs:873-889	ChangeDetector::changed делает полный image.clone() (RgbImage), конвертацию в GrayImage, Triangle-ресайз до 32×32 и строгое prev == thumb без порога шума	~600 КБ аллокаций на кадр; на полупрозрачном чате любой сдвиг 3D-фона игры на 1/255 яркости запускает холостой OCR каждую 1 с	Считать сетку 32×32 напрямую из &RgbImage в [u8; 1024] без аллокаций и сравнивать с порогом `
medium (P0)	ui-rune/src/engine/mod.rs:68,87,95,128-134,1473, store.rs:427	trace.ocr по умолчанию true: пишет каждый кадр/строку OCR с flush() без лимита файла; log_line делает metadata() + flush() на каждую запись; trace_enabled() берёт Mutex	Синхронный дисковый I/O на каждом OCR, аллокации format! и неограниченный рост trace.log	Выключить trace.ocr по умолчанию (false), добавить AtomicBool fast-path и ротацию trace.log; в Logger считать размер счётчиком u64 (низкая / низкий)
medium (P1)	ui-rune/src/engine/capture.rs:682-761, mod.rs:624,1141,1239	Один ScreenGrabber делит один DIBSection между chat/exp/location/character: разный размер пересоздаёт DeleteObject + CreateDIBSection; GetDC(null) держится бессрочно	Лишние GDI/kernel аллокации несколько раз в секунду; риск устаревания общего display DC при смене режима экрана	Выделять DIB по максимуму (cap_w, cap_h) без сброса на меньших областях (читать по stride), GetDC(null) освобождать или переоткрывать при смене размера экрана (средняя / низкий)
medium (P1)	ui-rune/src/engine/mod.rs:1140-1179,1233-1258	Чат захватывается grab_region каждые 250 мс даже при !settled (кадр выбрасывается); scan_exp на статичном опыте не обновляет last_exp_ocr и делает BitBlt 4 раза/с	4–8 лишних BitBlt (DWM VRAM→RAM readback) и 36–72 вызова WindowFromPoint в секунду	Проверять settled || force_time || !primed до grab_region чата; в scan_exp обновлять self.last_exp_ocr = Some(now) до exp_detector.changed (низкая / низкий)
medium (P1)	ui-rune/src/engine/ocr.rs:480-612,1419-1425	resize_rgb масштабирует 3 канала RGB в 2×–3× и лишь потом переводит в серый, затем ещё 4 аллокации Vec<u8>; read_character строит все 3 препроцесса заранее	В ~3× больше вычислений и буферов на предобработке каждого OCR	Делать rgb_to_gray до Lanczos-ресайза (1 канал), слить инверсию/контраст/бинаризацию; варианты в read_character считать лениво (средняя / средний — прогнать parity-тесты)
medium (P2)	ui-rune/src/fx.rs:1360-2016, main.rs:976-994,2376-2433	Полноэкранное прозрачное wgpu-окно LootTrack FX при дропе 30 раз/с аллоцирует сотни El и format!-ключей; при старте main.rs читает settings.json с диска 8 раз подряд	Прозрачный fullscreen-оверлей может выводить DWM из Independent Flip в бою (замерить PresentMon); лишний старт I/O	Добавить режим «только карточка» (окно 740×160 вместо fullscreen); читать settings.json при старте один раз (средняя / низкий)
low (P2)	ui-rune/src/main.rs:2543-2615, mod.rs:254-280,1425	In-process движок каждую 1 с сериализует полный Stats (включая items, item_values, unknown, kills) в JSON-строку и парсит обратно в UI	Фоновые аллокации и handle.update каждую 1 с даже на паузе и без новых дропов	Не пересылать тяжёлые карты без изменений revision (слать лёгкий тик времени/лага), позже перейти на mpsc::Sender<EngineEvent> (средняя / низкий)

Конкретные меры ускорения и проверки:

1. Усыпить logo_loop и убрать FindWindowW-поллинг (main.rs:1051): Condvar::wait при !LOGO_ACTIVE, кэш HWND → 0% CPU потока в Glass и минус ~500 Win32-вызовов/с в Royal. Проверка: Process Explorer (CSwitch/sec потока).
2. Убрать холостые BitBlt и пересоздание DIB (mod.rs:1140,1238, capture.rs:759): проверка таймеров до захвата + буфер max_w × max_h → снижение частоты BitBlt с ~8/с до ≤1/с на спокойном экране. Проверка: счётчик вызовов grab() в метриках и GDI Objects в Task Manager.
3. Безаллокационный ChangeDetector с порогом шума (capture.rs:873): прямое сэмплирование 32×32 из &RgbImage и допуск по яркости → устранение ложных OCR на полупрозрачном чате. Проверка: ocr.runs за 5 минут стояния в игре с прозрачным чатом без новых строк (цель: 0–1 чтение).
4. Ограничить и понизить приоритет OCR-пула (ocr.rs:99,996): clamp(1, 2) в auto, THREAD_PRIORITY_BELOW_NORMAL, OMP_THREAD_LIMIT=1 → планировщик Windows всегда отдаёт ядра рендеру игры. Проверка: 1% low FPS в CapFrameX/PresentMon под спамом чата.
5. Серый канал до ресайза (ocr.rs:595): rgb_to_gray → resize_gray → ~3× ускорение ресайза и ×3 меньше памяти буферов. Проверка: замер Instant::elapsed() на preprocess_for_chat + parity-тесты текста.
6. Отключить trace.ocr по умолчанию и кэшировать размер лога (mod.rs:68,1473, store.rs:427): ноль лишних flush()/metadata() в горячем цикле. Проверка: Resource Monitor (Disk I/O процесса = 0 Б/с между автосейвами).

// 1) ui-rune/src/engine/ocr.rs:99,996 — лимит auto-пула и низкий приоритет воркера
unsafe { windows_sys::Win32::System::Threading::SetThreadPriority(
    windows_sys::Win32::System::Threading::GetCurrentThread(), -1 /* BELOW_NORMAL */); }
// в select_workers:
let desired = bands.clamp(1, 2).max(current); // без дёрганья пула вниз-вверх на каждом кадре

// 2) ui-rune/src/main.rs:1060 — парковка logo_loop вместо sleep(8ms) в теме Glass
if !LOGO_ACTIVE.load(Ordering::Acquire) {
    let g = LOGO_WAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !LOGO_ACTIVE.load(Ordering::Acquire) { let _ = LOGO_WAKE.wait(g); }
    continue;
}

2. Логика работы — баги и противоречия

Severity	file:line	Что не так	Сценарий / последствия	Исправление
critical (P0)	ui-rune/src/main.rs:405-410,2861-2864,780,2239	find_hwnd("LootTrack") вызывает FindWindowW(null, "LootTrack") без проверки PID/класса окна	Пользователь открыл папку LootTrack в Проводнике (заголовок окна — "LootTrack") и запустил LootTrack.exe: мьютекс свободен, но строка 2861 находит окно Проводника, активирует его и завершает приложение. В работе resize_window_title может менять размер чужого окна	В find_hwnd проверять GetWindowThreadProcessId == process::id(); для single-instance полагаться только на именованный мьютекс acquire_single_instance
high (P0)	ui-rune/src/main.rs:63,1625-1629, hud.rs:770	PAUSED: Mutex<bool> в UI не синхронизирован со State.stats.paused и Engine::town_paused	В городе движок ставит town_paused (на HUD кнопка «Продолжить»). Нажатие кнопки/F9 инвертирует локальный PAUSED (false→true) и шлёт "pause" вместо "resume", вешая поверх города ещё и ручную паузу	Удалить static PAUSED; обрабатывать команду "toggle_pause" в Engine (и различать на HUD ручную паузу и «Пауза: город»)
high (P0)	ui-rune/src/engine/mod.rs:1174-1208	silent_streak растёт на каждом settled-цикле (~4 Гц) и за ~2 с достигает force_silence = 4, блокируя force_ocr_seconds = 6.0	Страховочный force-OCR при настройках по умолчанию никогда не срабатывает; пропущенная детектором строка теряется до нового движения чата	Увеличивать silent_streak только при фактическом запуске force-OCR, сбрасывать в 0 при changed
high (P0)	ui-rune/src/engine/mod.rs:531,708,868,1292,1392	primed — локальная переменная run(); parser не ресинхронизируется после паузы, смены областей и switch_profile_cmd	Строки чата, накопившиеся за время паузы или попавшие в новую область/новый профиль сервера, парсятся как свежий дроп (в т.ч. в чужой профиль)	Сделать chat_primed полем Engine; сбрасывать его (+ parser.reset() при смене профиля/областей) в reload_capture_now, switch_profile_cmd и resume
high (P1)	ui-rune/src/engine/mod.rs:918-932,1032-1050,1164-1169, ocr.rs:1101,1303	ChangeDetector запоминает кадр до OCR, а read_chat_lines_raw при ошибке возвращает пустой Vec	Сбой одной полосы чата или пустой OCR статичной локации/ника больше не перечитывается; при !primed сбой OCR помечает чат primed = true	Возвращать Result из read_chat_lines_raw; при Err/отказе сбрасывать detector.reset() (с лимитом повторов) и не ставить primed = true
high (P1)	ui-rune/src/engine/mod.rs:383-400,548-550	open_active_profile_database при ошибке открытия БД сохраняет active = "base" на диск; switch_profile_cmd неатомарен	Временный лок файла БД молча переключит профиль на базовый и смешает статистику серверов; ошибка set_active оставит новую БД при старом реестре	Не вызывать registry.save() при аварийном fallback + слать notice("error"); в switch_profile_cmd откатывать storage при ошибке set_active
medium (P1)	ui-rune/src/update.rs:615-665,897-914, main.rs:332	1) apply_staging_files перезаписывает файлы без .bak-отката; 2) spawn_periodic через 8 с после старта вызывает open_panel() с window.focus()	1) Ошибка копирования на середине (залочена DLL) оставит нерабочую смесь версий; 2) найденный апдейт выбивает фокус/сворачивает запущенную игру	Переименовывать заменяемые файлы в .bak с откатом при сбое; при автопроверке не вызывать open_panel() поверх игры — показывать бейдж на HUD
medium (P1)	ui-rune/src/engine/commands.rs:570-627, mod.rs:1473-1479	cmd_set_settings не обновляет town_paused при правке excluded_locations и не применяет ocr_lang/ocr_workers/ocr_scale/trace.ocr	Удаление текущего города из мирных не снимает паузу; смена настроек OCR возвращает ok, но молча не действует до перезапуска	Пересчитывать town_paused по stats.location сразу в cmd_set_settings; перенастраивать OcrPool/trace на лету либо явно требовать рестарт в UI
medium (P1)	ui-rune/src/main.rs:2464-2469	Поток в on_ready спит 250+700+1400 = 2350 мс и ресайзит HUD стартовыми копиями collapsed, hud_scale, exp_hud	Если за первые 2.35 с пришёл Stats с иным exp_hud или пользователь свернул HUD, поток откатит размер окна назад	Читать актуальные поля из State через handle.update или делать однократный ресайз при появлении HWND
medium (P2)	ui-rune/src/engine/capture.rs:395-410,645-669	pick_window_candidate берёт любое окно с "royal quest" в заголовке; window_region_available проверяет лишь сетку 3×3	При закрытой игре захватывается вкладка браузера/лаунчер; узкий HUD (88 px) или LootTrackTip между 9 точками попадёт в скриншот чата	Фильтровать окно по имени процесса игры / классу; проверять пересечение RECT области захвата с RECT собственных окон LootTrack

// ui-rune/src/main.rs:405 — безопасный поиск только своих окон (устраняет незапуск из папки LootTrack)
fn find_own_hwnd(title: &str) -> Option<windows_sys::Win32::Foundation::HWND> {
    let hwnd = find_hwnd_raw(title)?;
    let mut pid = 0u32;
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, &mut pid); }
    (pid == std::process::id()).then_some(hwnd)
}

// ui-rune/src/engine/mod.rs:1178 — рабочий force-OCR (считаем принудительные чтения, а не циклы 4 Гц)
let changed = settled && self.chat_detector.changed(&image);
let forced = !changed && force_time && (silence_limit <= 0 || (self.silent_streak as i64) < silence_limit);
if changed || forced {
    self.silent_streak = if changed { 0 } else { self.silent_streak + 1 };
    self.last_ocr = Some(now);
    self.process_chat(&image, false);
}

Что улучшить, изменить и добавить:

1. Асинхронный OCR с поколениями (generation: u64): не блокировать поток команд Engine::run ожиданием recognize_chat и модального pick_regions (mod.rs:1301) — отклик паузы и UI станет мгновенным, а кадры до reset/switch_profile безопасно отбросятся.
2. Мягкий старт без Tesseract (mod.rs:1479): передавать ocr: None в Engine::new вместо выхода с Err, оставляя доступными историю, аналитику, цены и настройки (требование R2).
3. Двойное подтверждение локации (pending_location): по аналогии с character_ocr_step (mod.rs:405), чтобы случайный OCR-шум не разрезал сессию в истории.
4. Детект самоперекрытия HUD и областей захвата: предупреждать в статусе, если пользователь перетащил HUD поверх прямоугольника chat/exp/location.
5. Опциональная автопауза при закрытой/свёрнутой игре (mod.rs:1104,1109): чтобы долгий Alt+Tab не занижал золото/час и опыт/час.

3. Настройки (кратко, без panel.rs)

- Рассинхронизация хранения: настройки разнесены между settings.json и config.json; main.rs:2275,2376 читает и патчит settings.json напрямую в обход Settings движка.
- Непрозрачное применение: хоткеи, масштаб и FX применяются на лету (hud.rs:408-444), но настройки OCR (ocr_lang, ocr_workers) и trace.ocr после set_settings не применяются без перезапуска (commands.rs:570).
- Опасный сброс: cmd_reset_settings (commands.rs:611-614) вызывает self.capture.reset(), стирая откалиброванные игроком области экрана вместе с обычными настройками.
- Что скрыть/упростить: низкоуровневые поля (cfg_interval, cfg_force_ocr, cfg_loc_scan, cfg_fuzzy, cfg_fuzzy_distance, cfg_ocr_lang, cfg_ocr_workers, видимые в main.rs:1884-1895, плюс trace.ocr) стоит убрать с основных экранов в свёрнутый блок «Расширенные / Диагностика». Для обновлений (update.rs:63,897) не хватает сохранения dismissed_version в settings.json и тумблера автопроверки.
- Вопросы и файлы для Прохода 2: прочитать ui-rune/src/panel.rs (6 вкладок, dirty-state при переключении вкладок, валидация инпутов, мастер первого запуска), ui-rune/src/analytics_window.rs, ui-rune/src/info.rs, ui-rune/src/engine/store.rs:399-550, alerts.rs, picker.rs и скриншоты UI.

4. Внешний вид HUD (кратко, по hud.rs, royal.rs, fx.rs)

1. Индикатор статуса в компакте и теме Royal: сейчас в strip_view_vertical (hud.rs:1211) и в обоих режимах Royal (royal.rs:479,544) полностью пропали статус подключения, notice и ocr_warning («игра не найдена», «OCR отстаёт»). Нужна компактная цветная точка-индикатор с тултипом with_tip.
2. Реальная фильтрация категорий и режим «Мини-бар»: в royal.rs:19 заготовлен CATEGORY_KEYS (hud.hidden_categories), но ни hud.rs:1104,1267, ни royal.rs:331,599 категории не скрывают — компакт высотой 402–510 px всё ещё громоздок. Скрытие ненужных категорий + режим «Мини» (только Всего, В час, Время, Пауза, ~120 px) освободят экран.
3. Click-through и автозатухание при закреплении (pinned): сейчас замок (hud.rs:1008,1541) лишь отключает drag_hud, но окно перехватывает клики мыши в бою. При pinned = true стоит включать click_through для полотна (оставляя хоткей/модификатор для разблокировки) и снижать непрозрачность фона.
4. Обратная связь по дропу и неизвестным: State.drops (последние 3 дропа, hud.rs:374) и stats.unknown_count (protocol.rs:34) собираются, но нигде на HUD не рисуются — стоит добавить числовой бейдж на кнопку «Неизвестные» и опциональную строку последнего дропа.
5. Компактный баннер дропа без fullscreen-окна: если в эффектах выключены полноэкранные частицы (нужна только карточка drop_card 700×120, fx.rs:2180), создавать окно FX строго по размеру карточки, не перекрывая весь монитор.

5. Ревизия находок Claude

- Подтверждаю:
  - Запись fallback-профиля "base" на диск при ошибке БД (engine/mod.rs:383-400) и неатомарный switch_profile_cmd (mod.rs:548-550).
  - Гонка ротации в log_line (mod.rs:68-82), включённый по умолчанию trace.ocr = true с Mutex и flush() без лимита файла (mod.rs:124-134,1473, store.rs:427).
  - Тихое проглатывание битого JSON/не-объектного data в parse_command_line (mod.rs:208-250).
  - Неработающий по умолчанию force-OCR (mod.rs:1174-1208), отсутствие ресинхронизации primed (mod.rs:1392), ранние выходы из cycle (mod.rs:1133-1161), лишние grab_region чата/опыта (mod.rs:1140,1238), отказ старта без Tesseract (mod.rs:1479), смена локации по 1 чтению (mod.rs:925-935).
  - Проверено по capture.rs:873-889 и commands.rs:578-582: ChangeDetector::changed действительно обновляет prev до OCR (блокируя повтор локации/ника/упавшей полосы чата), а изменение excluded_locations действительно не снимает town_paused.
  - Разгон/пересоздание воркеров в auto до 5 (ocr.rs:22,89-107,1029-1054), искажение last_chat_ms опытом (ocr.rs:1315,1343), потеря кадра при ошибке полосы и отсутствие таймаута rx.recv() (ocr.rs:1101), 3-канальный resize_rgb до rgb_to_gray (ocr.rs:596) и жадный read_character (ocr.rs:1421).
- Снимаю:
  - Вопрос про потерю save() при выходе: в main.rs:2685,2748-2790 вызывается rune::orderly_exit(), закрывается ENGINE и поток движка корректно ожидается (join, до 5 с), поэтому self.save() в mod.rs:1453 выполняется штатно.
- Уточняю:
  - prime() в parser.rs:413-431: не очищает накопленное окно дедупликации сам — при смене профиля/областей нужен parser.reset() перед повторным prime.
  - stats_message (mod.rs:254,1425): хотя шлётся 1 раз/с (а не 4), в in-process режиме сериализация всех карт сессии каждую секунду без изменений всё равно вызывает лишние аллокации и State::apply в UI.

6. Roadmap и дальше

Топ-5 шагов развития:

1. P0 Быстрые победы (запуск, пауза, фон CPU/диска): find_own_hwnd по PID (main.rs:405,2861), единая пауза через движок (main.rs:1625), Condvar в logo_loop (main.rs:1051), trace.ocr = false по умолчанию (store.rs:427), фикс force-OCR, resync и лишних grab_region (mod.rs:1140,1182,1238,1392). Проверка: запуск из папки LootTrack, unit-тесты решения цикла и паузы, 0 Б/с диск и 0% CPU logo_loop в простое.
2. P0 OCR и ChangeDetector без просадок FPS: безаллокационный ChangeDetector с порогом шума полупрозрачного чата (capture.rs:873), auto ≤ 2 воркера с BELOW_NORMAL и OMP_THREAD_LIMIT=1, rgb_to_gray до ресайза, Result из read_chat_lines_raw со сбросом детектора (ocr.rs:99,595,1294). Проверка: parity-тесты, микробенчмарк препроцесса, CapFrameX/PresentMon (1% low FPS в пределах 1–2%).
3. P1 Надёжность профилей, настроек и апдейтера: убрать registry.save() при временном сбое БД и добавить откат в switch_profile_cmd (mod.rs:397,548), pending_location (2 чтения), пересчёт town_paused и hot-reload настроек OCR (commands.rs:577), .bak-откат в update.rs:615 и отказ от open_panel() поверх игры при автопроверке (update.rs:907). Проверка: тесты отказов БД/апдейтера.
4. P1 Асинхронный OCR и типизированный канал UI↔Engine: отвязать поток Engine от ожидания rx.recv() Tesseract через generation, заменить in-process JSON-пайп (main.rs:2543) на типизированный mpsc с dirty-отправкой карт. Проверка: отклик pause/reset < 10 мс во время OCR.
5. P2 UX/HUD и декомпозиция монолитов: статус-индикатор в компакте/Royal, скрытие категорий и мини-HUD, click-through при pinned, окно FX по размеру карточки, разбиение крупных модулей. Проверка: --snap сцены Rune и замер фреймтайма при дропе.

- Не делать сейчас: не менять Rune на другой UI-стек; не переходить на DXGI/WGC захват до замеров BitBlt; не удалять Python-эталон до покрытия нового grayscale-ресайза тестами.

Кандидаты на разбиение файлов: main.rs (~3230 строк → cli, win32_window, fx_host, scenes, ipc), engine/mod.rs (~1510 строк → logging, protocol, scan_tasks, engine), далее panel.rs (~7110 строк), engine/store.rs (~5573 строк), engine/parser.rs (~3316 строк).

Что померить на живой игре: (1) PresentMon/CapFrameX (средний FPS, 1% low, frametime spikes): без LootTrack / HUD idle (Glass vs Royal) / спам в полупрозрачном чате / вспышка LootTrack FX; (2) CPU, число потоков процесса (OpenMP в libtesseract-5.dll), RAM и GDI handles за 2+ ч; (3) время preprocess vs TessApi::recognize_gray и число холостых срабатываний ChangeDetector; (4) Alt+Tab, Win+D, fullscreen vs borderless, путь с кириллицей и папка LootTrack.

Файлы для следующего прохода (Проход 2): ui-rune/src/panel.rs (по вкладкам/секциям), ui-rune/src/analytics_window.rs, ui-rune/src/info.rs, ui-rune/src/royal.rs:651..end, ui-rune/src/engine/store.rs:399-550, ui-rune/src/engine/alerts.rs, ui-rune/src/engine/picker.rs + скриншоты HUD и настроек.