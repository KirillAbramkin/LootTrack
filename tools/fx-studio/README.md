# LootTrack FX Studio (офлайн, для разработки)

Отдельная студия для эффектов дропа. В приложение не встраивается и в Portable не попадает —
это инструмент разработчика. Открывается двойным кликом по `index.html` в Chrome/Edge/любом
современном браузере: сборка, npm, сервер и интернет не нужны.

## Как работаем

1. **Промпт в чат модели** («залп искр», «золотой дождь», «фейерверк на весь экран», референс,
   скриншот/описание) → модель пишет JSON эффекта в `effects/<id>.json` (или присылает текстом).
2. **Смотрим в студии:** «Открыть JSON…» (или перетащить файл на страницу / вставить JSON в поле
   «JSON» и нажать «Применить из текста»).
3. **Крутим руками:** ползунки/числа у каждого слоя, цвет, палитра, задержка старта, сид слоя;
   добавление/удаление/порядок слоёв; длительность, id и название эффекта. Фон — тёмный,
   шахматка, светлый или скриншот игры; баннер «ДОРОГОЙ ДРОП» с тестовым именем/суммой.
4. **Возвращаем результат:** «Сохранить JSON» (файл `<id>.json`) или «Копировать» → отдать в чат
   модели. Модель кладёт файл в `effects/` и пересобирает приложение.

## Управление

- `▶/⏸` (пробел), `↺ Повтор` (`R`), перемотка таймлайном, скорость `0.25×/0.5×/1×/2×`, `цикл`.
- `Сид`: одинаковый сид даёт одинаковую картинку; `🎲` — случайный (проверить другой расклад).
- Примеры (`Пример` → «Загрузить пример») — копии всех эффектов из `effects/*.json`
  (`presets.js` собирается скриптом `build_presets.py` из `effects/*.json`).

## Формат эффекта (`effects/<id>.json`)

```json
{
  "version": 1,
  "id": "cards",
  "name": "Карты",
  "duration_ms": 2200,
  "layers": [
    { "type": "cards", "delay_ms": 0, "seed": 0, "count": 18, "speed_min": 0.75,
      "speed_max": 1.4, "size": 64, "alpha": 0.95, "fade": 0.55, "safe_radius": 300 }
  ]
}
```

Общие поля слоя: `type`, `delay_ms` (0–5000), `seed` (сдвиг сида слоя).
Типы слоёв (дефолты и диапазоны — в `renderer.js`, `FX.TYPES`, они же в `ui-rune/src/fx.rs`):

| type | что рисует |
| --- | --- |
| `rings` | расходящиеся кольца из центра (`count`, `start_radius`, `end_radius`, `width`, `color`, `alpha`, `stagger`) |
| `cards` | падающие карты (`count`, `speed_min/max`, `size`, `alpha`, `fade`, `safe_radius`) |
| `coins` | падающие монеты (`count`, `speed_min/max`, `size_min/max`, `alpha`, `fade`, `safe_radius`) |
| `sparks` | радиальный разлёт точек (`count`, `origin_x/y`, `angle_min/max`, `speed_min/max`, `gravity`, `size_min/max`, `color`, `alpha`, `life_ms`, `spawn_ms`) |
| `fireworks` | серия взрывов в верхней части (`bursts`, `particles`, `burst_delay_ms`, `colors[]`, `x_min/max`, `y_min/max`, `speed_min/max`, `gravity`, `size_min/max`, `alpha`, `life_ms`) |
| `meteors` | диагональные метеоры со шлейфом (`count`, `angle_deg`, `speed_min/max`, `length`, `thickness`, `color`, `alpha`, `spawn_ms`, `life_ms`, `trail_dots`) |
| `lightning` | зигзаги молний волнами (`bolts`, `waves`, `interval_ms`, `spawn_ms`, `life_ms`, `x_min/max`, `y_top`, `y_bottom`, `segments`, `jitter`, `thickness`, `color`, `alpha`) |
| `confetti` | конфетти с покачиванием (`count`, `colors[]`, `size_min/max`, `speed_min/max`, `sway_px`, `sway_cycles`, `alpha`, `fade`, `ratio`) |
| `stars` | звёздочки-плюсики (`count`, `colors[]`, `size_min/max`, `spawn_ms`, `life_ms`, `x_min/max`, `y_min/max`, `alpha`) |
| `flash` | вспышка на весь экран (`color`, `alpha`, `fade_p`) |

В одном эффекте можно комбинировать любые слои — например, `rings` + `sparks` + `flash`.
В пороге настроек можно отметить несколько эффектов-файлов галочками: они запустятся
одновременно (слои всех выбранных эффектов складываются в один кадр).

## Как эффект попадает в приложение

- Файл `effects/<id>.json` кладётся в `effects/` проекта и пересобирается Portable: файлы
  копируются в `dist/LootTrackPortable/effects/` и в zip.
- Приложение подхватывает `effects/*.json` рядом с `LootTrack.exe` (и в `data_dir/effects`)
  при старте; файл с тем же `id` заменяет встроенный, новый `id` добавляется в список галочек.
  Встроенные копии (`effects/*.json`) зашиты в exe и работают, даже если папки нет.
- Спрайты карт/монет в студии — упрощённые рисунки для превью; в приложении рисуются
  настоящие иконки. Формулы позиций/прозрачности/масштаба одинаковые.

## Пересобрать примеры после правки `effects/`

```
.venv\Scripts\python.exe tools\fx-studio\build_presets.py
```
