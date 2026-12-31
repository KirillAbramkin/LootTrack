# Что осталось реализовать (статус на 2026-12-31)

Проект: `LootTrack` (ветка `ui-redesign`), рабочая папка `D:\loottrack` (при переносе путь может быть другим — скрипты это учитывают).
Спеки: `specs/README.md`, `specs/00_full_change_backlog.md`, `specs/01_performance_plain.md`.

## Сделано (реализовано и проверено тестами)

Тесты после всех изменений: `123 + 129 + 14 passed, 0 failed` (через `specs\cargo-offline.ps1 test --locked --offline`).

- **LT-001 `find-own-window`** — поиск своих окон только по PID (`find_own_hwnd`), старый экземпляр по имени exe (`find_app_hwnd`), тест `same_process...`.
- **LT-002 `pause-sync`** — убран `static PAUSED`; движок обрабатывает `toggle_pause`; в `Stats` поля `town_paused`/`manual_paused`; HUD показывает «Пауза: город» и не переключает паузу в городе.
- **LT-003 `profile-db-fallback`** — fallback БД профиля не пишет `profiles.json` (работает на базовой только в этом запуске + notice); `switch_profile_cmd` откатывает состояние при ошибке; тест `failed_profile_db_falls_back...`.
- **LT-004 `force-ocr-resync`** — `chat_primed`/`chat_active_until` в `Engine`; `resync_after_pause`; force-OCR считает только принудительные чтения; ранние выходы не пропускают сканы; `last_exp_ocr` обновляется сразу после захвата; адаптивный ритм активного чата (`CHAT_ACTIVE_GAP_SECONDS = 0.35`, 5 с после изменений); тест `chat_due_respects_gap_and_force`.
- **LT-005 `change-detector`** — безаллокационный `ChangeDetector` (сетка 32×32, шум 6, порог 31 пиксель); `read_chat_lines_raw`/`read_chat_lines`/`read_chat_lines_with_slots` возвращают `Result`; ошибки OCR сбрасывают детекторы; тесты детектора.
- **LT-006 `trace-and-log`** — `trace.ocr=false` по умолчанию (есть `LOOTTRACK_TRACE_OCR=1`), `AtomicBool`, ротация trace (лимит 2 МБ), логгер с `size: u64` под мьютексом, документация в `ui-rune/README.md` и `docs/BUILD.md`; фикстуры обновлены.
- **LT-007 `remove-logo`** — удалены окно `LootTrackLogo`, `logo_loop`, статики/функции логотипа; ассет `royal_logo` оставлен для трея.
- **LT-008 `ocr-pool-limit`** — auto ≤ 2 воркеров, `AUTO_SLOW_MS=400`, без сжатия/дёрганья, `THREAD_PRIORITY_BELOW_NORMAL`, `OMP_THREAD_LIMIT=1`, таймаут 5 с, флаг `is_chat` (опыт не портит `last_chat_ms`); тесты/фикстура обновлены.
- **LT-009 `ocr-gray-resize`** — `resize_gray` (серый до ресайза), `pipeline_rgb_gray` переписан, предобработка ника через серый, ленивые варианты `read_character`; parity golden OCR стал лучше (`(1 шт.}` вместо `(1 wi.)`) — фикстура обновлена.

Изменённые файлы (не закоммичено, см. `git status`): `docs/BUILD.md`, `ui-rune/README.md`, `ui-rune/src/engine/{capture,commands,mod,ocr,store}.rs`, `ui-rune/src/{hud,main,protocol,royal}.rs`, `ui-rune/tests/engine_parity.rs`, `ui-rune/tests/fixtures/engine/{commands_cases,ocr_expected}.json`.
Резервная копия дифа: `specs/wip-uncommitted.patch`.

## Осталось реализовать (6 спек)

### 1. LT-010 `capture-dib-reuse` — спека `specs/2026-12-30-capture-dib-reuse.md`
Файлы: `ui-rune/src/engine/capture.rs` (+ при необходимости `engine/mod.rs`).
- Один DIB под максимальный размер (cap_w×cap_h), чтение областей по stride без `DeleteObject`/`CreateDIBSection` на каждый кадр.
- `GetDC(null)` освобождать (`ReleaseDC`) в `Drop`/при смене разрешения и переоткрывать; не держать вечно.
- Чистая функция выбора размера буфера + тесты; ручная проверка GDI Objects за 2+ часа.
- Проверка: `cargo test --offline --locked`, ручной прогон смены разрешения.

### 2. LT-011 `settings-draft` — спека `specs/2026-12-30-settings-draft.md`
Файлы: `ui-rune/src/panel.rs`, `ui-rune/src/engine/commands.rs`.
- `SettingsDraft`/`saved_snapshot`/`dirty_settings`: не затирать несохранённые правки при частичных `set_settings`/`get_settings`; `select(Settings)` не сбрасывает вкладку и черновик (обновить тест, ожидающий сброс).
- Убрать дублирующую кнопку `tiers-save`; мгновенные контролы перевести в черновик (кроме вида/темы).
- Валидация: `float_num` с `,`→`.` и `Result`, `FieldSpec { min, max }`, подсветка DANGER/текст диапазона, блокировка сохранения; clamp в `cmd_set_settings`.
- Sticky-бар сохранения, `.on_drag` только на `panel-header`, `confirm-card` — absolute-оверлей; не чистить `panel.status` фоновыми командами.
- Пересчёт `town_paused` в `cmd_set_settings` при `excluded_locations`.
- Проверка: unit-тесты `panel`/`commands` (валидация, dirty, clamp, town_paused) + ручной сценарий.

### 3. LT-032 `shared-chat-exp-region` — спека `specs/2026-12-30-shared-chat-exp-region.md` (R2)
Файлы: `engine/capture.rs`, `engine/picker.rs`, `engine/mod.rs`, `panel.rs`, `main.rs`.
- Спросить ДО выделения областей: «Опыт вместе с лутом (3 области)» / «Отдельный чат опыта (4 области)».
- Вместе: 3 шага (чат → локация → ник), `exp_same_as_chat=true` в `config.json`, `resolve("exp")` = область чата и следует за ней; отдельно: 4 шага как сейчас.
- Движок: при общей области один `grab_region("chat")` и (по возможности) один проход OCR для чата и опыта; при отдельной — как раньше.
- Тесты `CaptureConfig` (флаг/старое чтение конфига), `picker` (3 vs 4 шага), планировщик захватов (1 vs 2), парсеры на общих строках; ручной прогон быстрых пачек.

### 4. LT-018 `fx-card-window` — спека `specs/2026-12-30-fx-card-window.md` (R2)
Файлы: `fx.rs`, `main.rs`, `hud.rs`, `protocol.rs`, `engine/mod.rs`, `panel.rs`, `engine/store.rs`, `engine/commands.rs`.
- В `Drop`-сообщение добавить `quantity` (опционально; старые → 1), `FxBurst` хранит количество; `drop_message`/`fire_alert`/`Message::Drop`/очередь FX прокидывают.
- Редизайн карточки: компактная (~460×72), `[сундук-мимик royal_logo] [иконка предмета item_icons] [название ×кол-во]`, без заголовка «ДОРОГОЙ ДРОП»/двойной рамки/большой подложки.
- Тумблеры: `fx.card_enabled` (дефолт true — скрыть карточку/окно) и `fx.card_show_price` (дефолт true — цена мелко, опционально).
- Окно FX по размеру карточки для режима «только карточка» (не fullscreen); обычные анимации — как раньше.
- Тесты: парсинг quantity, `drop_card` с «×N», геометрия окна, дефолты настроек; `--snap` карточки; ручной прогон.

### 5. LT-027 `lazy-stats-analytics` — спека `specs/2026-12-30-lazy-stats-analytics.md`
Файлы: `engine/mod.rs`, `main.rs`, `protocol.rs`, `hud.rs`, `panel.rs`, `analytics_window.rs`.
- Лёгкий stats-тик для HUD (числа) без тяжёлых `items/item_values/unknown/kills`; тяжёлый снимок — по изменению ревизии/запросу.
- Аналитика/сессии грузятся/обновляются при переходе в раздел «Аналитика» и смене вкладок/фильтров (уже есть `request_refresh` — сохранить/дополнить), а не каждую секунду в фоне.
- Совместимость парсера протокола (лёгкий/полный stats), тесты на лёгкую проекцию и вызовы refresh.

### 6. LT-033 `hud-custom-trackers` — спека `specs/2026-12-30-hud-custom-trackers.md` (R2)
Файлы: `hud.rs`, `protocol.rs`, `panel.rs`, `engine/mod.rs`, `engine/store.rs`, `engine/commands.rs`, `main.rs`.
- Настройки в общем меню HUD: стандартные тумблеры «Опыт», «Опыт/ч», «Убитые монстры», «Монстры/ч»; трекеры трёх типов в `hud.trackers`:
  - `item` (поиск по ценам): метрики `qty`, `gold`, `qty_per_hour`, `gold_per_hour`;
  - `category` (Трофей, Расходник, Ресурс, …): `qty`, `gold`, `qty_per_hour`, `gold_per_hour`;
  - `monster` (из `monsters.db`, иконка-заглушка пока): `kills`, `kills_per_hour`.
- Команда `get_tracker_catalog` → `{"categories": [...], "monsters": [...]}` для UI; валидация настроек в `cmd_set_settings`.
- Расчёт по сессии: предметы — `items_map`/`item_values_map`; категории — количества по `items_map`+справочник типов, золото из `categories`; монстры — `kills`; часы = `elapsed/3600` (защита от 0).
- Значения для выбранных трекеров + `kills_total`/`kills_per_hour` в лёгком stats (связка с LT-027); HUD-блок с иконкой/именем/метриками (обычный и компактный режим), пусто → блока нет; тесты расчёта/валидации/HUD-вью.
- Иконки: предмет — `item_icons::icon_for`, категория — иконка категории, монстр — общая заглушка (подготовка иконок позже).

## Порядок следующего захода
LT-010 → LT-011 → LT-032 → LT-018 → LT-027 → LT-033. После каждой — `specs\cargo-offline.ps1 test --locked --offline` (и `check`), фиксировать result; в конце — общий прогон и ручной тест распознавания на живой игре.

## Как проверять (на новом ПК)
```powershell
powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 test --locked --offline
powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 check --locked --offline
```
Текущая база: `123 + 129 + 14 passed, 0 failed`.

## Открытые вопросы к пользователю (не блокируют старт)
- LT-032: формат выбора в мастере — две кнопки/сегмента «Вместе с лутом (3 области)» / «Отдельный чат опыта (4 области)» (базово — да).
- LT-018: как располагать цену (мелкой строкой под названием — базово), `×N` всегда (базово — да).
- LT-033: показывать трекеры в компакте (базово — да, сжато), показывать 0 до первого дропа (базово — да).
