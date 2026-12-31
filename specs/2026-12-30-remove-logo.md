# Спецификация: удалить окно логотипа LootTrack (вместо парковки потока)

SLUG: remove-logo
TASK_ID: LT-007
LEVEL: L1
FLAGS: none
FIXTURES: required
VERIFY_CMD: cargo test --manifest-path ui-rune/Cargo.toml
ALLOWED_PATHS:
- ui-rune/src/main.rs
- ui-rune/src/royal.rs
- ui-rune/src/hud.rs
REVISION: 2
CREATED: 2026-12-30

## 1. Что сейчас не так и когда мешает
В теме Royal поверх HUD открывается отдельное маленькое прозрачное окно `LootTrackLogo`, которым управляет фоновый поток `logo_loop` (`main.rs:1051-1171`): он просыпается каждые 8 мс (125 Гц), в теме Glass берёт `LOGO.lock()`, в Royal делает 4×`FindWindowW` + 2×`GetWindowRect` за тик (до ~500 обращений к Windows в секунду). Логотип используется только в одном компактном виде темы Royal; пользы от него мало, а фоновая нагрузка и лишнее окно/поток есть всегда.

**Решение пользователя (2026-12-30):** логотип не оптимизировать, а **полностью выпилить** — убрать окно `LootTrackLogo` и весь код `logo_loop`. Ассет `assets::royal_logo()` остаётся: он нужен для иконки трея (`main.rs:2069`), его не трогаем.

## 2. Как поймём, что стало лучше
- В коде нет окна `LootTrackLogo`, статиков `LOGO/LOGO_ACTIVE/LOGO_SIZE`, потока `logo_loop`, функций `logo_spec/set_logo_state/logo_draw_size`, `royal::logo_window_view` и вызова `set_logo_state` из `royal::view`/`hud.rs`.
- В процессе нет отдельного потока `logo_loop` и окна `LootTrackLogo` (проверяется Process Explorer / Spy++/WinSpy или поиском по коду).
- HUD в обеих темах (Glass и Royal, обычный и компактный режим) выглядит и работает как раньше, только без логотипа.
- `cargo test --offline` проходит.

## 3. Что обязано работать как раньше
- HUD, панель, трей, горячие клавиши, тема Royal/Glass, компактный/обычный режим, все сцены `--snap`.
- Иконка трея и окна (использует `assets::royal_logo()`) — не меняется.
- Позиционирование/размер HUD не зависят от логотипа (убрать только вызовы, не связанные с расчётом размера HUD).

## 4. Чего делать нельзя
- Не удалять ассет `royal_logo` (он для трея) и не менять иконку приложения.
- Не менять Rune-зависимости и прочие окна (`LootTrack`, `LootTrackTip`, `LootTrack FX`).
- Не трогать Python-часть и упаковку.

## 5. Как проверим
- Команды: `cargo test --manifest-path ui-rune/Cargo.toml` (офлайн: `specs/cargo-offline.ps1 test --locked --offline`).
- Поиск по коду: `grep -n "LootTrackLogo\|logo_loop\|LOGO_ACTIVE\|set_logo_state\|logo_draw_size\|logo_window_view\|logo_spec" ui-rune/src` — совпадений быть не должно.
- Smoke-сцены: `cargo run -- --list-scenes`, затем `--snap` для Glass/Royal (обычный/компактный) — HUD собирается без падений, логотипа нет.
- Ручной запуск: в Process Explorer/окнах Windows нет окна «LootTrackLogo», в теме Royal всё отображается корректно.

## 6. Что если не получится
Откат: `git restore -- ui-rune/src/main.rs ui-rune/src/royal.rs ui-rune/src/hud.rs` (или revert коммита). Риск низкий: удаление изолированного кода.

## Техническая часть
- Файлы и границы: `main.rs`, `royal.rs`, `hud.rs`.
- Подход:
  1. `main.rs`: удалить `static LOGO`, `LOGO_ACTIVE`, `LOGO_SIZE`, `logo_spec()`, `set_logo_state()`, `logo_draw_size()`, `logo_loop()`, вызов `logo_loop()` при старте (`main.rs:2430`), упоминание «LootTrackLogo» в `find_hwnd`/resize-логике (проверить все вхождения грепом).
  2. `royal.rs`: удалить `logo_window_view()` и вызов `crate::set_logo_state(true, logo_sz)` в `view()`; вернуть `view()` к формированию только `root` (без `logo_sz`).
  3. `hud.rs`: убрать вызов `crate::set_logo_state(false, 0.0)` (`hud.rs:1498`).
  4. Проверить, что нигде больше нет ссылок на удалённые символы; `cargo check`.
- Риски: можно случайно удалить используемую для трея константу/ассет — не трогать `assets::royal_logo()`. Убедиться, что в `royal::view` не осталось неиспользуемых переменных.

## Допущения
- Логотип нужен только в одном компактном режиме Royal (подтверждено пользователем); удаляем окно и поток целиком, не оставляя fallback.
- Номера строк — по HEAD `bd01019`.
- Проверка `cargo test` — офлайн через `specs/cargo-offline.ps1`.

## Открытые вопросы
- Нет.

## Ревизия
- R1 (2026-12-30): парковка `logo_loop` на Condvar (по находке Gemini pass1 §1).
- R2 (2026-12-30): по решению пользователя — не оптимизировать, а полностью удалить логотип и окно `LootTrackLogo`.
