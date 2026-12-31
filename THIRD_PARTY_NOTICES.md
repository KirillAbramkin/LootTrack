# Сторонние компоненты

LootTrack распространяется под проприетарной лицензией (см. `LICENSE`). В исходниках и
релизном архиве используются следующие сторонние компоненты.

## В релизном архиве `LootTrack-portable.zip`

- **Tesseract OCR** — Apache License 2.0, Copyright (c) 2014–2024 Tesseract OCR
  authors (https://github.com/tesseract-ocr/tesseract).
- **Leptonica** — BSD 2-Clause License, Copyright (c) 2001–2024 Leptonica
  (https://github.com/DanBloomberg/leptonica).
- **tessdata** (`rus.traineddata`, `eng.traineddata`) — Apache License 2.0,
  https://github.com/tesseract-ocr/tessdata.
- **Rune** (UI-фреймворк) — MIT License, Copyright (c) 2026 Anomaly
  (https://github.com/anomalyco/rune); сторонние уведомления Rune перечислены в
  `THIRD_PARTY_NOTICES.md` репозитория Rune.
- **Иконки интерфейса** — по мотивам Lucide Icons (ISC License,
  https://lucide.dev).
- **Прочие Rust-крейты** — лицензии перечислены в метаданных пакетов из
  `ui-rune/Cargo.lock` (как правило MIT / Apache-2.0 / BSD).
- **Шрифты**, встроенные в Rune, — см. уведомления Rune.
- **Звуки оповещений** (`sounds/`) — примеры аудиофайлов, подобранные автором
  проекта; в репозиторий не входят и в исходниках отсутствуют. Права на
  конкретные записи принадлежат их авторам; при публичном распространении
  замените их на собственные или свободные звуки.

## В репозитории исходников

- Справочники `cards.db`, `monsters.db`, `locations.db` и стартовая база
  `prices.json` собраны из открытых источников по игре Royal Quest
  (в частности, royalquest.info) и данных игры; используются как справочные.
- Ассеты темы HUD «Royal Quest» (`ui-rune/assets/royal/`) и иконки приложения
  подготовлены автором проекта.

Royal Quest — товарный знак соответствующего правообладателя. LootTrack не
аффилирован с разработчиками и издателями игры.
