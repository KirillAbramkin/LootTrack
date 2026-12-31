# Сборка LootTrack из исходников

Документ для разработки и сборки. Пользователям он не нужен — достаточно
скачать `LootTrack-portable.zip` со страницы Releases.

## Что понадобится

- Rust (stable, edition 2024) и MSVC Build Tools с Windows SDK (`rc.exe` нужен
  для встраивания иконки в exe; без него сборка пройдёт с предупреждением).
- Python 3.11+ — для скрипта сборки portable и Python-тестов.
- Папка `Tesseract-OCR/` с portable Tesseract 5: `libtesseract-5.dll`, его
  DLL-зависимости и `tessdata/rus.traineddata`, `tessdata/eng.traineddata`.
  Бинарники Tesseract в репозиторий не входят (берутся из официальной сборки
  Tesseract для Windows).
- Папка `sounds/` с любыми звуками оповещений (`.mp3`, `.wav`, `.ogg`) — в
  репозиторий не входит.
- Справочники `cards.db`, `monsters.db`, `locations.db` и стартовый
  `prices.json` уже лежат в корне репозитория.

## Шаги

```powershell
git clone https://github.com/KirillAbramkin/LootTrack.git
cd LootTrack
py -m venv .venv
.venv\Scripts\python.exe -m pip install -r requirements.txt
cd ui-rune
cargo test
cd ..
.venv\Scripts\python.exe packaging\build_portable.py --build --zip
.venv\Scripts\python.exe packaging\build_portable.py --check
```

Готовый результат: `dist\LootTrackPortable\` и `dist\LootTrack-portable.zip`.

Python-тесты:

```powershell
.venv\Scripts\python.exe -m unittest discover -s tests -t .
```

## Headless-снимки интерфейса

Для снимков нужна debug-сборка (`cargo build`). Команды выполняются из
каталога `ui-rune`:

```powershell
cargo run -- --list-scenes
cargo run -- --snap hud.png --scene demo --size 360x570
cargo run -- --snap panel_prices.png --scene prices --size 1000x700
cargo run -- --snap analytics.png --scene analytics-window --size 1160x780
cargo run -- --snap settings.png --scene settings --size 1000x700
```

Сцены HUD: `demo`, `reset`, `status-long`, `fx`. Сцены панели (1000×700):
`unknown`, `prices`, `history`, `session-modal`, `current`, `analytics`, `items`,
`settings`, `settings-advanced`. Сцены окна аналитики (1160×780):
`analytics-window`, `analytics-sessions`, `analytics-trophies`,
`analytics-monsters`, `analytics-locations`, `analytics-location-picker`.

## Структура

```text
ui-rune/       основное приложение: HUD, панель, аналитика и встроенный Rust-движок
               (OCR, парсер чата, цены, SQLite, оповещения)
loottrack/     Python-версия движка (legacy/эталон для parity-тестов, в релиз не входит)
tests/         Python-тесты
packaging/     сборка portable (build_portable.py), LootTrack.vbs, README/INSTALL для архива
docs/          скриншоты и эта документация
*.db, prices.json  справочники и стартовая база цен
```

Подробности по Rust-части и параметрам запуска — в
[ui-rune/README.md](../ui-rune/README.md).

## Диагностика OCR (только для разработчиков)

- `trace.ocr` (`settings.json`) по умолчанию `false` — это тестовый параметр.
- Включение: `trace.ocr: true` или переменная окружения `LOOTTRACK_TRACE_OCR=1`.
- Файл `trace.log` пишется в папке данных, ротируется и ограничен по размеру
  (`TRACE_MAX_BYTES`); не оставляйте включённым в обычной игре.
