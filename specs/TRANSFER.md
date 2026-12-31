# Перенос проекта LootTrack на другой ПК

Дата: 2026-12-31.

## Что копировать
Копируйте **всю папку `D:\loottrack` целиком** (включая скрытые `.git`, `.cache`, `specs`, `audit_dialogue`, `audit_bundle`) в любую папку на новом ПК, например `C:\Projects\loottrack`. Путь может быть другим — офлайн-скрипт и конфиг это учитывают.

Размер сейчас: **≈ 6.6 ГБ**, из них:
- `.cache\` — 1.6 ГБ: вендор крейтов (`docsrs-vendor`), локальный git Rune (`rune-git`), `cargo-home`, скопированный Rust toolchain (`rust-toolchain`, 575 МБ);
- `ui-rune\target\` — 4.9 ГБ кэш сборки (можно не копировать, тогда первая сборка займёт ~2–5 минут; с ним сборка быстрее);
- `.git` — 77 МБ, `specs` — < 1 МБ.

Без `ui-rune\target` папка весит ~1.7 ГБ.

## Что нужно на новом ПК
- Windows 10/11 x64.
- **MSVC Build Tools + Windows SDK** (`cl.exe`, `link.exe`, `rc.exe`) — без них линковка не пойдёт. На текущем ПК это VS Build Tools 2026 + Windows SDK 10.0.26100; на новом ПК они должны быть установлены.
- **Rust ставить не обязательно**: toolchain 1.98.1 лежит внутри `.cache\rust-toolchain\bin` и используется скриптом автоматически (если его нет — скрипт возьмёт rustup из профиля).
- Python 3.11+ — только для `packaging/build_portable.py` и Python-тестов (необязательно для Rust-сборки).
- Интернет не нужен: все крейты и Rune уже в `.cache`.

## После переноса — проверить
Из корня перенесённой папки (пример для `C:\Projects\loottrack`):
```powershell
powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 check --locked --offline
powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 test --locked --offline
```
Ожидаемо: `123 + 129 + 14 passed, 0 failed` (на момент 2026-12-31).

`specs\cargo-offline.ps1` сам:
- находит `cargo.exe` в `.cache\rust-toolchain\bin` (или в `%USERPROFILE%\.rustup\...`);
- ставит `CARGO_HOME=<корень>\.cache\cargo-home`;
- подменяет `https://github.com/anomalyco/rune` на локальный `file:///<корень>/.cache/rune-git` (git config через env, без изменения глобального git config);
- генерирует `.cache\cargo-offline.generated.toml` с актуальным путём к `docsrs-vendor` (старый `cargo-offline.toml` не используется скриптом и содержит путь только для справки).

## Git и незакоммиченные изменения
Мы **не делали коммитов**. Изменения после реализации LT-001…LT-009 лежат в рабочем дереве (14 файлов, `git status` покажет `M ...`). Они перенесутся вместе с папкой.
Резервная копия дифа: `specs\wip-uncommitted.patch` (на случай, если `.git` потеряется; применять `git apply specs\wip-uncommitted.patch` из корня репозитория).

Проверить перед переносом:
```powershell
git status --short
git diff --stat
```

## Что делать дальше
Список оставшихся спек и порядок работ — в `specs\REMAINING.md`. После переноса продолжать с LT-010 `capture-dib-reuse`.
