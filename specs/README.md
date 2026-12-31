# Спецификации реализации LootTrack (по итогам аудита Gemini + Claude)

Дата: 2026-12-30
Основа: `audit_dialogue/01_claude_audit_answers.md`, `02_gemini_pass1.md`, `03_gemini_pass2_ui.md`.
Репозиторий: `D:\loottrack`, ветка `ui-redesign`.

## Как работать со спекой
- Одна спека = одна задача. Шапка — поля SDD-lite/pipeline (`SLUG`, `TASK_ID`, `LEVEL`, `FLAGS`, `FIXTURES`, `VERIFY_CMD`, `ALLOWED_PATHS`, `REVISION`, `CREATED`).
- Перед кодом — согласовать спеку («да» на черновик), после правок — `git diff`, проверка `VERIFY_CMD`, затем evidence.
- Спека после старта не переписывается «по ходу» без новой `REVISION`.
- **Среда:** Rust 1.98.1 установлен в `%USERPROFILE%\.rustup\toolchains\1.98.1-x86_64-pc-windows-msvc\bin` (добавлен в user PATH), MSVC Build Tools 2026 и Windows SDK есть. Но `cargo fetch` в этой сети не проходит: git-зависимость `anomalyco/rune` (POST github → 503) и `.crate` с `static.crates.io` (обрыв соединения) недоступны. Поэтому `VERIFY_CMD` из спек выполняется на машине с доступом к crates.io/GitHub (или после настройки зеркала/прокси); локально сейчас можно только ревью кода.
- Все спеки — про Rust-часть `ui-rune/` (Python `loottrack/` — legacy, в релиз не входит).

## Очередь (backlog)

### Батч 1 — P0 (готовы, ждут согласования)
| № | Спека | Задача | Файлы |
| --- | --- | --- | --- |
| 1 | `2026-12-30-find-own-window.md` | Поиск собственных окон только по PID (запуск из папки LootTrack, чужие окна) | `main.rs` |
| 2 | `2026-12-30-pause-sync.md` | Единая пауза: убрать `static PAUSED`, `toggle_pause` в движке, «Пауза: город» | `main.rs`, `hud.rs`, `engine/mod.rs` |
| 3 | `2026-12-30-profile-db-fallback.md` | Fallback профиля без записи на диск, атомарный `switch_profile_cmd`, notice | `engine/mod.rs` |
| 4 | `2026-12-30-force-ocr-resync.md` | Рабочий force-OCR, `chat_primed` в Engine + `resync()`, ранние выходы, честный график снимков; опыт не отключается, быстрые пачки 10–20 строк не теряются (R2) | `engine/mod.rs` |
| 5 | `2026-12-30-change-detector.md` | Безаллокационный `ChangeDetector` с порогом шума; `Result` из OCR-полос со сбросом детектора | `engine/capture.rs`, `engine/ocr.rs`, `engine/mod.rs` |
| 6 | `2026-12-30-trace-and-log.md` | `trace.ocr=false` по умолчанию (трасса только для dev/тестов), `AtomicBool`, ротация trace, счётчик размера лога (R2) | `engine/mod.rs`, `engine/store.rs` |
| 7 | `2026-12-30-remove-logo.md` | Удалить окно `LootTrackLogo` и поток `logo_loop` целиком (не парковать) (R2) | `main.rs`, `royal.rs`, `hud.rs` |
| 8 | `2026-12-30-ocr-pool-limit.md` | Auto-пул ≤ 2 воркеров, порог 350–400 мс, `BELOW_NORMAL`, `OMP_THREAD_LIMIT=1`, таймаут | `engine/ocr.rs`, `engine/mod.rs` |
| 9 | `2026-12-30-ocr-gray-resize.md` | Серый канал до ресайза, ленивые варианты `read_character` | `engine/ocr.rs` |
| 10 | `2026-12-30-capture-dib-reuse.md` | DIB по максимуму без пересоздания, владение DC | `engine/capture.rs` |
| 11 | `2026-12-30-settings-draft.md` | `SettingsDraft` + dirty-флаг, сохранение вкладки/правок, валидация `,`/`.`, clamp, sticky-бар, оверлей confirm | `panel.rs`, `engine/commands.rs` |
| 12 | `2026-12-30-shared-chat-exp-region.md` | Опыт вместе с лутом (3 области) или отдельный чат (4 области): выбор до выделения, один снимок и один OCR на двоих | `engine/capture.rs`, `engine/picker.rs`, `engine/mod.rs`, `panel.rs`, `main.rs` |
| 13 | `2026-12-30-fx-card-window.md` | Компактное окно карточки дропа, редизайн (сундук-мимик + иконка + название×кол-во), тумблер отключения уведомления | `fx.rs`, `main.rs`, `hud.rs`, `protocol.rs`, `engine/mod.rs`, `panel.rs`, `engine/store.rs`, `engine/commands.rs` |
| 14 | `2026-12-30-lazy-stats-analytics.md` | Лёгкий stats для HUD, тяжёлая аналитика/сессии грузятся при переходе в раздел | `engine/mod.rs`, `main.rs`, `protocol.rs`, `hud.rs`, `panel.rs`, `analytics_window.rs` |
| 15 | `2026-12-30-hud-custom-trackers.md` | Настраиваемые показатели HUD: трекер предметов (шт, зол, шт/ч, зол/ч) и опыт/убийства (кол-во, /ч) в общем меню настроек | `hud.rs`, `protocol.rs`, `panel.rs`, `engine/mod.rs`, `engine/store.rs`, `engine/commands.rs`, `main.rs` |

### Батч 2 — P0/P1 UI/UX (следующие спеки, ещё не написаны)
| № | Тема | Источник |
| --- | --- | --- |
| 12 | Разделить «Сброс настроек» и «Сброс областей захвата» | Gemini pass2 §1, §3 |
| 13 | 5 вкладок настроек: скрыть низкоуровневые поля в «Расширенные», профили без модалки, рекордер хоткеев, тест карточки | Gemini pass2 §2–3 |
| 14 | Click-through при `pinned` (`WS_EX_TRANSPARENT`), снятие закрепления хоткеем | Gemini pass2 §4 п.1 |
| 15 | Точка статуса + бейдж `unknown_count` в Компакте и Royal; тикер последнего дропа | Gemini pass2 §4 п.2, п.6 |
| 16 | `hidden_categories` + режим «Мини-бар» (~120 px) | Gemini pass2 §4 п.3 |
| 17 | Контраст и иерархия HUD: `hud.opacity` 0.78+, шевроны, иконки ВСЕГО/ЗОЛОТО, лента ПАУЗА в Royal, защита от мисклика по × | Gemini pass2 §4 п.4–5 |
| 18 | (готова: `2026-12-30-fx-card-window.md`) Компактное окно карточки дропа, редизайн и тумблер уведомления | Gemini pass2 §4 п.7 + уточнения пользователя |
| 19 | Надёжность апдейтера: `.bak`-откат, не открывать панель поверх игры, `dismissed_version`, тумблер автопроверки | Gemini pass1 §2 |

### Батч 3 — P1/P2 архитектура и движок (ещё не написаны)
| № | Тема | Источник |
| --- | --- | --- |
| 20 | Старт без Tesseract (`Option<OcrEngine>`), история/цены доступны | Gemini pass1 §2 п.2 |
| 21 | Двойное подтверждение локации (`pending_location`), повтор OCR локации/ника | Gemini pass1 §2 п.3 |
| 22 | Hot-reload настроек OCR (`ocr_lang/ocr_workers/ocr_scale/trace.ocr`), пересчёт `town_paused` | Gemini pass1 §2 |
| 23 | Детект перекрытия HUD и областей захвата | Gemini pass1 §2 п.4 |
| 24 | Опциональная автопауза при закрытой/свёрнутой игре | Gemini pass1 §2 п.5 |
| 25 | Фильтр окна игры по процессу/классу, проверка пересечения с окнами LootTrack | Gemini pass1 §2 |
| 26 | Асинхронный OCR с поколениями (generation) и отвязка команд | Gemini pass1 §2 п.1, Roadmap |
| 27 | (готова базовая часть: `2026-12-30-lazy-stats-analytics.md`) Лёгкий stats для HUD + аналитика по требованию; далее типизированный канал `mpsc::Sender<EngineEvent>` | Gemini pass1 §1, Roadmap + уточнения пользователя |
| 28 | Разбиение `panel.rs`: `ui/theme_tokens.rs`, `ui/widgets.rs`, `panel/{state,shell,wizard,settings,views}` | Gemini pass2 §5 |
| 29 | Разбиение `main.rs` (cli/window/fx_host/scenes/ipc) и `engine/mod.rs` (logging/protocol/scan_tasks/engine) | Gemini pass1 Roadmap |
| 30 | Объединение «Сессии» с «Аналитика → Сессии», иконки предметов в таблицах, хоткеи панели Esc/Ctrl+S/Ctrl+F | Gemini pass2 §4 п.9–10 |
| 31 | Убрать дублирование палитры/виджетов между `panel.rs`, `analytics_window.rs`, `info.rs` | Gemini pass2 §5 |

## Проверка (общая для всех спек)
- Юнит-тесты Rust: `cargo test --manifest-path ui-rune/Cargo.toml` (на машине с зависимостями).
- Headless-снимки UI: `cargo run --manifest-path ui-rune/Cargo.toml -- --snap <file>.png --scene <scene>` (сцены см. `docs/BUILD.md`).
- Замеры на живой игре: PresentMon/CapFrameX (средний FPS, 1% low), Process Explorer (CPU, threads, GDI handles), Resource Monitor (Disk I/O), ручные сценарии Alt+Tab / сворачивание / запуск из папки `LootTrack`.
- Python-тесты legacy-движка: `py -m unittest discover -s tests -t .` (не затронуты спеками батча 1).
