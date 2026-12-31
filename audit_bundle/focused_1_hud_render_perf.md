# Аудит репозитория LootTrack (desktop HUD-оверлей для игры)

Ты — Principal Software Architect, Senior Performance Engineer и Product/UI-инженер. Проведи комплексный аудит предоставленного репозитория десктопного приложения с игровым оверлеем (HUD) и окном настроек. Не придирайся к мелочам форматирования. Смотри в корень: производительность, надёжность логики, качество интерфейса и вектор развития продукта.

### Контекст проекта
- **Стек:** Rust (edition 2024), UI-фреймворк Rune (github.com/anomalyco/rune, рендер через wgpu/winit), встроенный в тот же процесс Rust-движок: Win32 API (windows-sys/windows), OCR через FFI `libtesseract-5.dll` (Tesseract 5, rus+eng), SQLite через `rusqlite` (bundled), `serde_json`, `regex`, `image`, `png`, `zip`. Упаковка portable-сборки — `packaging/build_portable.py`. В репозитории также лежит Python 3.11+ legacy-движок `loottrack/` (эталон для parity-тестов, в релиз не входит) и тесты на Rust и Python.
- **Суть приложения:** Приложение работает параллельно с игрой (Royal Quest), отображает прозрачный оверлей (HUD) поверх экрана и имеет окно настроек (панель 1160×780: «Текущая сессия», «Аналитика», «Неизвестные», «Цены», «Сессии», «Зал славы», «Настройки», «Инфо»). Важны минимальный расход CPU/RAM, отсутствие фризов и просадок FPS в игре.
- **Ветка:** `ui-redesign` (форк LootTrack v1.0.5 с новым UI: сайдбар, тёмная палитра, 6 вкладок настроек, сегментные табы).

### Проведи аудит по 4 направлениям:

#### 1. Оптимизация и ресурсы (CPU, RAM, GPU, FPS игры)
- Есть ли лишние аллокации памяти в горячих циклах (захват экрана, распознавание, рендер кадра)?
- Правильно ли разнесены потоки: не блокирует ли тяжёлая логика (I/O, распознавание, вычисления) поток отрисовки UI или главный цикл?
- Нет ли утечек памяти, дескрипторов ОС (GDI/DirectX/хендлов окон) или лишних перерисовок интерфейса, когда данные не изменились?
- Как текущая реализация влияет на фреймтайм и тиринг в игре (композитинг окна, прозрачность, VSync)?

#### 2. Логика работы, баги и «костыли»
- Найди слабые места в архитектуре: где логика завязана на «магические числа», жёсткие тайминги (`sleep`), глобальное состояние или хрупкие обходные пути (костыли).
- Проверь краевые случаи (edge cases): сворачивание/разворачивание игры, смена разрешения, потеря фокуса, переключение между кликабельным и click-through режимами HUD, некорректные данные на входе.
- Есть ли гонки данных (race conditions) или проблемы при синхронизации настроек между окном конфигурации и активным оверлеем?

#### 3. Улучшение UI/UX (HUD и окно настроек)
- Оцени текущую реализацию обоих интерфейсов (HUD + Settings UI) с точки зрения читаемости, отзывчивости и удобства для игрока.
- Предложи конкретные улучшения дизайна и UX: как сделать HUD информативным, но не перегруженным (анимации, визуальная иерархия, контрастность поверх динамичной игры), а окно настроек — современным и интуитивным.
- Подскажи, какие библиотеки, шейдеры или паттерны вёрстки лучше использовать в моём стеке, чтобы интерфейс выглядел дорого и плавно, не нагружая систему.

#### 4. Куда двигаться дальше (Архитектура и Roadmap развития)
- Какие полезные фичи логично добавить в этот продукт дальше, чтобы повысить его ценность для пользователя?
- Предложи целевую архитектуру для масштабирования (модульность, система плагинов/конфигов, телеметрия/логирование, автообновления).
- Распиши пошаговый план реализации: какие инструменты, крейты/библиотеки и архитектурные паттерны выбрать, чтобы внедрить эти улучшения максимально чисто и быстро.

### Формат ответа
1. **Вердикт по коду и оптимизации** (список проблем с указанием файла/функции, критичности и готовым примером исправления).
2. **План прокачки UI/UX** (конкретные идеи + как их технически реализовать в текущем стеке).
3. **Архитектурный Roadmap** (Топ-5 шагов развития проекта: что делать в первую очередь, какие инструменты взять и как перестроить модули).

### Код репозитория
Дерево файлов и исходный код приведены в этом тексте ниже: каждый файл размечен заголовком `===== FILE: путь (N строк, B байт) =====` и закрывается `===== END FILE: путь =====`. Бинарные ассеты (Tesseract-OCR/, sounds/, скриншоты, SQLite-базы, PNG-иконки) не включены — анализируй код, конфиги и JSON-эффекты. При ссылках указывай путь файла и имя функции/структуры.


<!-- Фокус 1: HUD, рендер, производительность, потоки, обновления, FX, хоткеи. Включённые файлы: ui-rune/Cargo.toml, ui-rune/build.rs, ui-rune/.cargo/config.toml, ui-rune/src/lib.rs, ui-rune/src/main.rs, ui-rune/src/hud.rs, ui-rune/src/fx.rs, ui-rune/src/hotkeys.rs, ui-rune/src/theme.rs, ui-rune/src/protocol.rs, ui-rune/src/assets.rs, ui-rune/src/item_icons.rs, ui-rune/src/royal.rs, ui-rune/src/update.rs, ui-rune/src/supporters.rs, ui-rune/src/info.rs -->


===== FILE: ui-rune/Cargo.toml (48 lines, 2484 bytes) =====
[package]
name = "loottrack-ui"
version = "1.0.5"
edition = "2024"
description = "LootTrack HUD на Rune: нативное окно поверх игры"
license = "MIT"

[dependencies]
rune = { git = "https://github.com/anomalyco/rune", rev = "e2efa0e025397f16cf7472035d9aff8519a680c2", default-features = false, features = ["embedded-fonts", "accessibility"] }
serde_json = "1"
regex = "1"
chrono = { version = "0.4", default-features = false, features = ["clock", "std"] }
image = { version = "0.25", default-features = false }
rusqlite = { version = "0.32", features = ["bundled"] }
zip = { version = "2.6.1", default-features = false, features = ["deflate"] }
png = "0.17"

[dev-dependencies]
image = { version = "0.25", default-features = false, features = ["png"] }

[build-dependencies]
png = "0.17"

[target.'cfg(windows)'.dependencies]
windows-sys = { version = "0.59", features = ["Win32_Foundation", "Win32_Graphics_Gdi", "Win32_Media_Multimedia", "Win32_Networking_WinHttp", "Win32_Security", "Win32_System_LibraryLoader", "Win32_System_Threading", "Win32_UI_WindowsAndMessaging", "Win32_UI_Input_KeyboardAndMouse"] }
# Rune без фичи media не включает Win32_System_Variant сам (нужен jump_list.rs).
windows = { version = "0.62.2", features = ["Win32_System_Variant"] }

# Rune патчит winit/naga/wgpu-hal/parley_engine/sctk-adwaita своими форками.
# Cargo не наследует [patch.crates-io] из зависимости, поэтому пин повторяется
# здесь ровно тем же rev — иначе соберутся две копии Rune.
[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "e2efa0e025397f16cf7472035d9aff8519a680c2" }
sctk-adwaita = { git = "https://github.com/anomalyco/rune", rev = "e2efa0e025397f16cf7472035d9aff8519a680c2" }
parley_engine = { git = "https://github.com/anomalyco/rune", rev = "e2efa0e025397f16cf7472035d9aff8519a680c2" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "e2efa0e025397f16cf7472035d9aff8519a680c2" }
naga = { git = "https://github.com/anomalyco/rune", rev = "e2efa0e025397f16cf7472035d9aff8519a680c2" }

[profile.dev]
# Зависимости Rune тяжёлые: их отладочная информация не нужна для UI.
[profile.dev.package."*"]
debug = false

[profile.release]
lto = "fat"
codegen-units = 1
strip = true
panic = "abort"
===== END FILE: ui-rune/Cargo.toml =====


===== FILE: ui-rune/build.rs (163 lines, 7338 bytes) =====
//! Декодирует PNG-иконки в сырой RGBA и генерирует константы для UI.

use std::env;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let mut generated = String::from("// generated by build.rs\n");

    for (name, file) in [
        ("GOLD", "assets/gold.png"),
        ("CARD", "assets/card.png"),
        ("TROPHY", "assets/trophy.png"),
        ("HALL_CROWN", "assets/hall_crown.png"),
        ("ITEMS", "assets/items.png"),
        ("EXP", "assets/exp.png"),
        ("GEAR", "assets/gear.png"),
        ("CONSUMABLE", "assets/consumable.png"),
        ("RESOURCE", "assets/resource.png"),
        ("UNKNOWN", "assets/unknown.png"),
        ("SETTINGS", "assets/settings.png"),
        ("PRICES", "assets/prices.png"),
        ("RESET", "assets/reset.png"),
        ("PLAY_BTN", "assets/play_btn.png"),
        ("PAUSE_BTN", "assets/pause_btn.png"),
        ("TIME", "assets/time.png"),
        ("ANALYTICS", "assets/analytics.png"),
        ("ROYAL_FRAME_VERTICAL", "assets/royal/frame_vertical.png"),
        ("ROYAL_FRAME_COMPACT_VERTICAL", "assets/royal/frame_compact_vertical.png"),
        ("ROYAL_HEADER_BAR", "assets/royal/header_bar.png"),
        ("ROYAL_HEADER_MINI", "assets/royal/header_mini.png"),
        ("ROYAL_TABLE_VERTICAL", "assets/royal/table_vertical.png"),
        ("ROYAL_TABLE_COMPACT_VERTICAL", "assets/royal/table_compact_vertical.png"),
        ("ROYAL_DIVIDER_COMPACT", "assets/royal/divider_compact.png"),
        ("ROYAL_LOGO", "assets/royal/logo.png"),
        ("ROYAL_SLOT20", "assets/royal/slot20.png"),
        ("ROYAL_SLOT22", "assets/royal/slot22.png"),
        ("ROYAL_SLOT24", "assets/royal/slot24.png"),
        ("ROYAL_SLOT26", "assets/royal/slot26.png"),
        ("ROYAL_SLOT28", "assets/royal/slot28.png"),
        ("ROYAL_SLOT32", "assets/royal/slot32.png"),
        ("ROYAL_BTN_PAUSE_RED_LG", "assets/royal/btn_pause_red_lg.png"),
        ("ROYAL_BTN_PLAY_GREEN_LG", "assets/royal/btn_play_green_lg.png"),
        ("ROYAL_BTN_PAUSE_RED_SM", "assets/royal/btn_pause_red_sm.png"),
        ("ROYAL_BTN_PLAY_GREEN_SM", "assets/royal/btn_play_green_sm.png"),
        ("ROYAL_RIBBON_PAUSE", "assets/royal/ribbon_pause.png"),
        ("ROYAL_RIBBON_PAUSE_SMALL", "assets/royal/ribbon_pause_small.png"),
        ("ROYAL_ICON_COLLAPSE", "assets/royal/icon_collapse.png"),
        ("ROYAL_ICON_COLLAPSE_DOWN", "assets/royal/icon_collapse_down.png"),
        ("ROYAL_ICON_PIN", "assets/royal/icon_pin.png"),
        ("ROYAL_ICON_PIN_OPEN", "assets/royal/icon_pin_open.png"),
        ("ROYAL_ICON_CLOSE", "assets/royal/icon_close.png"),
    ] {
        let path = Path::new(&manifest).join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        let decoder = png::Decoder::new(File::open(&path).expect("png open"));
        let mut reader = decoder.read_info().expect("png info");
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).expect("png frame");
        let rgba = png_rgba(&info, &buf);
        let raw_name = format!("{}.rgba", name.to_lowercase());
        let mut out = File::create(Path::new(&out_dir).join(&raw_name)).expect("write rgba");
        out.write_all(&rgba).expect("write rgba");
        generated.push_str(&format!(
            "pub const {name}_W: u32 = {};\npub const {name}_H: u32 = {};\npub static {name}_RGBA: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{raw_name}\"));\n",
            info.width, info.height
        ));
    }

    std::fs::write(Path::new(&out_dir).join("assets.rs"), generated).expect("write assets.rs");
    embed_windows_icon(&out_dir, &manifest);
}

/// Встраивает `assets/app.ico` в PE-ресурсы exe (иконка в Проводнике/на ярлыках).
/// На не-Windows и при отсутствии `rc.exe` сборка продолжается без иконки.
fn find_rc() -> Option<PathBuf> {
    if let Ok(rc) = env::var("RC") {
        let p = PathBuf::from(rc);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut roots = Vec::new();
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(pf) = env::var(key) {
            roots.push(PathBuf::from(pf).join("Windows Kits").join("10").join("bin"));
        }
    }
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        for version in versions {
            let candidate = version.join("x64").join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let candidate = PathBuf::from("rc.exe");
    if Command::new(&candidate).arg("/?").output().is_ok() {
        return Some(candidate);
    }
    None
}

fn embed_windows_icon(out_dir: &str, manifest: &str) {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = Path::new(manifest).join("assets").join("app.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if !icon.is_file() {
        println!("cargo:warning=assets/app.ico не найден — иконка exe не встроена");
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe не найден — иконка exe не встроена");
        return;
    };
    let rc_path = Path::new(out_dir).join("app_icon.rc");
    let res_path = Path::new(out_dir).join("app_icon.res");
    if let Err(err) = std::fs::write(&rc_path, "1 ICON \"assets/app.ico\"\n") {
        println!("cargo:warning=не записать app_icon.rc: {err}");
        return;
    }
    match Command::new(&rc)
        .current_dir(manifest)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
    {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(status) => println!("cargo:warning=rc.exe завершился с {status} — иконка exe не встроена"),
        Err(err) => println!("cargo:warning=не удалось запустить rc.exe: {err} — иконка exe не встроена"),
    }
}

fn png_rgba(info: &png::OutputInfo, buf: &[u8]) -> Vec<u8> {
    match info.color_type {
        png::ColorType::Rgba => buf.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(info.width as usize * info.height as usize * 4);
            for chunk in buf.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        other => panic!("unsupported PNG color type: {other:?}"),
    }
}
===== END FILE: ui-rune/build.rs =====


===== FILE: ui-rune/.cargo/config.toml (5 lines, 320 bytes) =====
[target.x86_64-pc-windows-msvc]
# Rune в отладочной сборке рекурсивнее, чем 1 МБ стека по умолчанию:
# headless-рендер (`--snap`) и раскладка падают с stack overflow.
# 32 МБ с запасом.
rustflags = ["-C", "link-arg=/STACK:33554432"]
===== END FILE: ui-rune/.cargo/config.toml =====


===== FILE: ui-rune/src/lib.rs (3 lines, 141 bytes) =====
//! LootTrack: библиотека движка (используется бинарём HUD и parity-тестами).

pub mod engine;
===== END FILE: ui-rune/src/lib.rs =====


===== FILE: ui-rune/src/main.rs (3231 lines, 131453 bytes) =====
//! LootTrack: нативное окно Rune поверх игры + панель управления.
//!
//! Движок по умолчанию встроен в этот же процесс (`--engine=rust`,
//! `loottrack_ui::engine::run_engine`) и общается построчным JSON через
//! каналы (CommandWriter/ChannelReader). Для сравнения в dev оставлен
//! sidecar-fallback `--engine=python` / `--engine-exe` (Python main.py
//! --headless). Панель — второе окно того же приложения; F11/клик по HUD/трей
//! его открывают.

#![deny(unsafe_code)]
#![windows_subsystem = "windows"]

mod hud;
mod fx;
mod assets;
mod hotkeys;
mod info;
mod update;
mod panel;
mod analytics_window;
mod protocol;
mod royal;
mod supporters;
mod item_icons;
mod theme;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::thread;

use loottrack_ui::engine;

use rune::{
    App, AppHandle, AppSpec, SharedWindowSpec, Shortcut, ShortcutError, ShortcutId, Tray,
    TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, WindowHandle, WindowOptions,
};

use hud::State;

use serde_json::json;

/// Иконка приложения (сундук с языком — тот же логотип, что в Royal HUD):
/// 256×256 PNG для окон/панели задач; `assets/app.ico` встраивается в exe.
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

static MAIN_WINDOW: Mutex<Option<WindowHandle>> = Mutex::new(None);

static HANDLE: Mutex<Option<AppHandle<State>>> = Mutex::new(None);
/// Текущие зарегистрированные горячие клавиши и их Rune-идентификаторы.
#[derive(Clone)]
struct HotkeyRuntime {
    keys: hotkeys::Hotkeys,
    ids: [Option<ShortcutId>; 3],
}
static HOTKEYS: Mutex<Option<HotkeyRuntime>> = Mutex::new(None);
/// Явные CLI-флаги `--pause-key`/`--toggle-key`/`--panel-key`: приоритет на время запуска.
static CLI_HOTKEY_OVERRIDES: Mutex<[Option<String>; 3]> = Mutex::new([None, None, None]);
static ENGINE: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);
static PAUSED: Mutex<bool> = Mutex::new(false);
static PANEL: Mutex<Option<WindowHandle>> = Mutex::new(None);
/// Окно «О программе» (открывается кнопкой «i» на HUD; создаётся лениво).
static INFO_WINDOW: Mutex<Option<WindowHandle>> = Mutex::new(None);
/// Масштаб панели для ленивого создания окна (обновляется set_panel_scale).
static PANEL_SCALE: Mutex<f32> = Mutex::new(1.0);
/// Последняя известная позиция панели (когда окно панели закрыто).
static PANEL_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static FX: Mutex<Option<WindowHandle>> = Mutex::new(None);
static FX_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Дедлайн текущего эпизода FX: каждый новый дроп продлевает его, пока
/// вспышки не доиграют; окно всё это время остаётся показанным.
static FX_DEADLINE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// Индекс монитора FX для ленивого создания окна эффекта.
static FX_MONITOR: AtomicUsize = AtomicUsize::new(0);
static TIP: Mutex<Option<WindowHandle>> = Mutex::new(None);
static LOGO: Mutex<Option<WindowHandle>> = Mutex::new(None);
static LOGO_ACTIVE: AtomicBool = AtomicBool::new(false);
static LOGO_SIZE: AtomicU32 = AtomicU32::new(0);
/// Ожидание запуска эффекта без постоянных пробуждений fx_loop.
static FX_WAKE_LOCK: Mutex<()> = Mutex::new(());
static FX_WAKE: Condvar = Condvar::new();
static TRAY: Mutex<Option<Tray>> = Mutex::new(None);
/// Дескриптор именованного мьютекса единственного экземпляра (Windows).
static INSTANCE_MUTEX: Mutex<Option<usize>> = Mutex::new(None);
static NEXT_ID: AtomicI64 = AtomicI64::new(0);
/// (каталог проекта, каталог данных) для кнопок «открыть…».
static PATHS: Mutex<Option<(String, String)>> = Mutex::new(None);
/// Последние известные физические координаты (hud.x, hud.y, panel.x, panel.y).
static LAST_POSITIONS: Mutex<Option<(i32, i32, Option<(i32, i32)>)>> = Mutex::new(None);

/// Флаги headless-рендера Rune: окно не открывается, sidecar не нужен.
fn headless_requested() -> bool {
    std::env::args().any(|arg| {
        matches!(
            arg.as_str(),
            "--snap"
                | "--tree"
                | "--trace"
                | "--frames"
                | "--strip"
                | "--list-scenes"
                | "--list-windows"
                | "--script"
                | "--window-script"
        )
    })
}

struct Args {
    python: String,
    engine_exe: Option<String>,
    /// "rust" (по умолчанию, движок в процессе) или "python" (dev-fallback).
    engine: String,
    project: String,
    position: (i32, i32),
    pause_key: String,
    pause_key_explicit: bool,
    toggle_key: String,
    toggle_key_explicit: bool,
    panel_key: String,
    panel_key_explicit: bool,
    data_dir: Option<String>,
    fx_test: bool,
}

struct ParsedArgs {
    args: Args,
    explicit_engine: bool,
    explicit_project: bool,
    explicit_data: bool,
}

fn parse_argv<I: Iterator<Item = String>>(mut it: I) -> ParsedArgs {
    let mut args = Args {
        python: "python".to_string(),
        engine_exe: None,
        engine: "rust".to_string(),
        project: ".".to_string(),
        position: (34, 484),
        pause_key: "F9".to_string(),
        pause_key_explicit: false,
        toggle_key: "F10".to_string(),
        toggle_key_explicit: false,
        panel_key: "F11".to_string(),
        panel_key_explicit: false,
        data_dir: None,
        fx_test: false,
    };
    let mut explicit_engine = false;
    let mut explicit_project = false;
    let mut explicit_data = false;
    while let Some(arg) = it.next() {
        if let Some(value) = arg.strip_prefix("--engine=") {
            args.engine = if value.is_empty() { "rust".to_string() } else { value.to_string() };
            continue;
        }
        match arg.as_str() {
            "--python" => args.python = it.next().unwrap_or(args.python),
            "--engine" => args.engine = it.next().unwrap_or_else(|| "rust".to_string()),
            "--engine-exe" => {
                args.engine_exe = it.next();
                explicit_engine = true;
            }
            "--project" => {
                args.project = it.next().unwrap_or(args.project);
                explicit_project = true;
            }
            "--pause-key" => {
                args.pause_key = it.next().unwrap_or(args.pause_key);
                args.pause_key_explicit = true;
            }
            "--toggle-key" => {
                args.toggle_key = it.next().unwrap_or(args.toggle_key);
                args.toggle_key_explicit = true;
            }
            "--panel-key" => {
                args.panel_key = it.next().unwrap_or(args.panel_key);
                args.panel_key_explicit = true;
            }
            "--data-dir" => {
                args.data_dir = it.next();
                explicit_data = true;
            }
            "--fx-test" => args.fx_test = true,
            "--pos" => {
                if let Some(value) = it.next() {
                    let parts: Vec<&str> = value.split(',').collect();
                    if parts.len() == 2 {
                        if let (Ok(x), Ok(y)) = (parts[0].trim().parse(), parts[1].trim().parse()) {
                            args.position = (x, y);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    ParsedArgs { args, explicit_engine, explicit_project, explicit_data }
}

impl Args {
    fn parse() -> Self {
        let parsed = parse_argv(std::env::args().skip(1));
        let mut args = parsed.args;
        // Portable-запуск: каталог exe считается папкой проекта/данных, если
        // рядом есть признаки portable-раскладки (Tesseract-OCR/sounds/cards.db
        // или старый engine\LootTrackEngine.exe).
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let portable = exe_dir
            .as_ref()
            .map(|dir| {
                dir.join("cards.db").is_file()
                    || dir.join("Tesseract-OCR").is_dir()
                    || dir.join("sounds").is_dir()
                    || dir.join("engine").join("LootTrackEngine.exe").is_file()
            })
            .unwrap_or(false);
        let engine_exists = exe_dir
            .as_ref()
            .map(|dir| dir.join("engine").join("LootTrackEngine.exe").is_file())
            .unwrap_or(false);
        apply_portable_defaults(
            &mut args,
            exe_dir.as_deref(),
            portable,
            engine_exists,
            parsed.explicit_engine,
            parsed.explicit_project,
            parsed.explicit_data,
        );
        args
    }
}

/// Подставляет движок и каталоги для portable-раскладки. Возвращает true,
/// если параметры были изменены (удобно для тестов).
fn apply_portable_defaults(
    args: &mut Args,
    exe_dir: Option<&Path>,
    portable: bool,
    engine_exists: bool,
    explicit_engine: bool,
    explicit_project: bool,
    explicit_data: bool,
) -> bool {
    let Some(dir) = exe_dir else { return false };
    if !portable {
        return false;
    }
    let dir_text = dir.to_string_lossy().to_string();
    if !explicit_engine && engine_exists {
        args.engine_exe = Some(
            dir.join("engine")
                .join("LootTrackEngine.exe")
                .to_string_lossy()
                .to_string(),
        );
    }
    if !explicit_project {
        args.project = dir_text.clone();
    }
    if !explicit_data && args.data_dir.is_none() {
        args.data_dir = Some(dir_text);
    }
    true
}

/// Команда v2 в stdin движка; возвращает `id` для ожидания ответа `result`.
pub fn send_cmd(name: &str, data: Option<serde_json::Value>) -> Option<i64> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) + 1;
    let line = protocol::command(name, data.as_ref(), id);
    let Ok(mut guard) = ENGINE.lock() else { return None };
    let stdin = guard.as_mut()?;
    writeln!(stdin, "{line}").ok()?;
    stdin.flush().ok()?;
    Some(id)
}

fn send(command: &str) {
    let _ = send_cmd(command, None);
}

pub fn toggle_hud() {
    let mut hid = false;
    if let Ok(guard) = HANDLE.lock() {
        if let Some(handle) = guard.as_ref() {
            if handle.is_visible() {
                handle.hide();
                hid = true;
            } else {
                handle.show();
            }
        }
    }
    if hid {
        show_tip_window("");
    }
}

/// Открывает панель на вкладке «Аналитика» (пункт трея «Аналитика и история»):
/// отдельного окна аналитики больше нет, всё встроено в единое окно панели.
pub fn open_panel_analytics() {
    if let Ok(app) = HANDLE.lock() {
        if let Some(handle) = app.as_ref() {
            handle.update(|s: &mut State, _| {
                crate::panel::open_analytics(s);
            });
        }
    }
    open_panel();
}

/// Открывает панель, если она скрыта (кнопки HUD не должны её «закрывать»).
/// Окно панели создаётся лениво при первом открытии и закрывается при закрытии.
pub fn open_panel() {
    let Ok(mut guard) = PANEL.lock() else { return };
    let alive = guard.as_ref().is_some_and(|w| !w.is_closed());
    if !alive {
        match open_shared(panel_spec()) {
            Some(handle) => *guard = Some(handle),
            None => return,
        }
    }
    if let Some(window) = guard.as_ref() {
        if !window_visible("LootTrack — панель") {
            window.open();
            window.focus();
            center_window_title("LootTrack — панель");
        }
    }
}

/// Открывает окно «О программе» (кнопка «i» на HUD). Повторное нажатие
/// показывает и фокусирует уже открытое окно, закрытое — пересоздаёт.
pub fn open_info_window() {
    let Ok(mut guard) = INFO_WINDOW.lock() else { return };
    let alive = guard.as_ref().is_some_and(|w| !w.is_closed());
    if !alive {
        match open_shared(info_spec()) {
            Some(handle) => *guard = Some(handle),
            None => return,
        }
    }
    if let Some(window) = guard.as_ref() {
        if !window_visible(info::WINDOW_TITLE) {
            window.open();
            window.focus();
            center_window_title(info::WINDOW_TITLE);
        } else {
            window.focus();
        }
    }
}

/// Системный move-loop Windows: окно едет нативно, без «шлейфа» кадров.
#[allow(unsafe_code)]
fn drag_window_by_title(title: &str) {
    #[cfg(windows)]
    {
        if let Some(hwnd) = find_hwnd(title) {
            unsafe {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
                use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
                const WM_NCLBUTTONDOWN: u32 = 0x00A1;
                const HTCAPTION: usize = 2;
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = title;
}



/// Перетаскивание HUD.
pub fn drag_hud(drag: rune::Drag) {
    if drag.phase == rune::Phase::Down {
        drag_window_by_title("LootTrack");
    }
}

/// Перетаскивание панели настроек.
pub fn drag_panel(drag: rune::Drag) {
    if drag.phase == rune::Phase::Down {
        drag_window_by_title("LootTrack — панель");
    }
}

/// Перетаскивание окна «О программе».
pub fn drag_info(drag: rune::Drag) {
    if drag.phase == rune::Phase::Down {
        drag_window_by_title(info::WINDOW_TITLE);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn find_hwnd(title: &str) -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    if hwnd.is_null() { None } else { Some(hwnd) }
}

/// Сохраняет позицию и UI-флаги HUD (закрепление, сворачивание).
pub fn save_hud_ui(pinned: bool, collapsed: bool) {
    let values = match window_rect("LootTrack") {
        Some((x, y)) => json!({ "hud": { "x": x, "y": y, "pinned": pinned, "collapsed": collapsed } }),
        None => json!({ "hud": { "pinned": pinned, "collapsed": collapsed } }),
    };
    let _ = send_cmd("set_settings", Some(json!({ "values": values })));
}

/// Сохраняет тему оформления HUD (glass/royal).
pub fn save_hud_theme(theme: &str) {
    let theme = match theme {
        "royal" => "royal",
        _ => "glass",
    };
    let _ = send_cmd(
        "set_settings",
        Some(json!({ "values": { "hud": { "theme": theme } } })),
    );
}

/// Сохраняет масштаб интерфейса (0.5–1.5 с шагом 0.1).
pub fn save_hud_scale(scale: f32) {
    let scale = hud::clamp_scale(scale) as f64;
    let _ = send_cmd(
        "set_settings",
        Some(json!({ "values": { "hud": { "scale": scale } } })),
    );
}

/// Горячие клавиши из settings.json (`hotkeys.pause/toggle/panel`), по умолчанию F9/F10/F11.
fn load_hotkeys(project: &str, data_dir: Option<&str>) -> hotkeys::Hotkeys {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else { return hotkeys::Hotkeys::default() };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return hotkeys::Hotkeys::default();
    };
    hotkeys::Hotkeys::from_settings(&value)
}

/// Явные CLI-флаги горячих клавиш; невалидные игнорируются (берётся значение из настроек).
fn cli_hotkey_overrides(args: &Args) -> [Option<String>; 3] {
    let mut out: [Option<String>; 3] = [None, None, None];
    let mut set = |slot: usize, explicit: bool, value: &str| {
        if !explicit {
            return;
        }
        match hotkeys::parse_hotkey(value) {
            Ok(key) => out[slot] = Some(key),
            Err(err) => eprintln!(
                "LootTrack: флаг горячей клавиши {} проигнорирован: {err}",
                hotkeys::action_label(slot)
            ),
        }
    };
    set(0, args.pause_key_explicit, &args.pause_key);
    set(1, args.toggle_key_explicit, &args.toggle_key);
    set(2, args.panel_key_explicit, &args.panel_key);
    out
}

/// Накладывает явные CLI-флаги на клавиши из настроек.
fn with_overrides(
    mut keys: hotkeys::Hotkeys,
    overrides: &[Option<String>; 3],
) -> hotkeys::Hotkeys {
    if let Some(key) = &overrides[0] {
        keys.pause = key.clone();
    }
    if let Some(key) = &overrides[1] {
        keys.toggle = key.clone();
    }
    if let Some(key) = &overrides[2] {
        keys.panel = key.clone();
    }
    keys
}

fn merge_cli_overrides(keys: hotkeys::Hotkeys) -> hotkeys::Hotkeys {
    let overrides = CLI_HOTKEY_OVERRIDES
        .lock()
        .map(|g| g.clone())
        .unwrap_or([None, None, None]);
    with_overrides(keys, &overrides)
}

/// Принимает только те явные CLI-флаги, которые не создают дубликатов с
/// настройками и между собой; конфликтующий флаг игнорируется (stderr).
fn resolve_cli_overrides(
    stored: &hotkeys::Hotkeys,
    raw: [Option<String>; 3],
) -> ([Option<String>; 3], hotkeys::Hotkeys) {
    let mut effective = stored.clone();
    let mut accepted: [Option<String>; 3] = [None, None, None];
    for (index, key) in raw.into_iter().enumerate() {
        let Some(key) = key else { continue };
        let mut trial = effective.clone();
        match index {
            0 => trial.pause = key.clone(),
            1 => trial.toggle = key.clone(),
            _ => trial.panel = key.clone(),
        }
        // `effective` уже валиден и уникален, `key` — канонический из parse_hotkey;
        // validate отсекает только дубликат с другим действием.
        if hotkeys::validate(&trial.pause, &trial.toggle, &trial.panel).is_ok() {
            effective = trial;
            accepted[index] = Some(key);
        } else {
            eprintln!(
                "LootTrack: флаг {} проигнорирован: {} уже задана другим действием",
                hotkeys::action_label(index),
                hotkeys::display_hotkey(&key)
            );
        }
    }
    (accepted, effective)
}

fn set_hotkey_runtime(keys: hotkeys::Hotkeys, ids: [Option<ShortcutId>; 3]) {
    if let Ok(mut guard) = HOTKEYS.lock() {
        *guard = Some(HotkeyRuntime { keys, ids });
    }
}

fn unregister_hotkey_ids(handle: &AppHandle<State>, ids: &[Option<ShortcutId>; 3]) {
    for id in ids.iter().flatten() {
        let _ = handle.unregister_shortcut(*id);
    }
}

/// Регистрирует три комбинации; при ошибке снимает уже поставленные и возвращает
/// (индекс действия, сообщение).
fn register_hotkeys(
    handle: &AppHandle<State>,
    keys: &hotkeys::Hotkeys,
) -> Result<[Option<ShortcutId>; 3], (usize, String)> {
    let values = [&keys.pause, &keys.toggle, &keys.panel];
    let mut ids: [Option<ShortcutId>; 3] = [None, None, None];
    for (index, key) in values.iter().enumerate() {
        let shortcut: Shortcut = match key.parse() {
            Ok(shortcut) => shortcut,
            Err(err) => {
                unregister_hotkey_ids(handle, &ids);
                return Err((index, format!("неизвестная комбинация «{key}»: {err}")));
            }
        };
        let result = match index {
            0 => handle.register_shortcut(shortcut, on_pause),
            1 => handle.register_shortcut(shortcut, on_toggle_visible),
            _ => handle.register_shortcut(shortcut, on_toggle_panel),
        };
        match result {
            Ok(id) => ids[index] = Some(id),
            Err(err) => {
                unregister_hotkey_ids(handle, &ids);
                let reason = match err {
                    ShortcutError::Conflict => {
                        "комбинация уже занята другой программой".to_string()
                    }
                    other => other.to_string(),
                };
                return Err((index, reason));
            }
        }
    }
    Ok(ids)
}

/// Снимает старые регистрации и ставит новые; при ошибке возвращает прежние клавиши.
fn apply_hotkeys_with_handle(
    handle: &AppHandle<State>,
    desired: hotkeys::Hotkeys,
) -> Result<(), String> {
    let (old_keys, old_ids) = HOTKEYS
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .map(|runtime| (runtime.keys, runtime.ids))
        .unwrap_or((hotkeys::Hotkeys::default(), [None, None, None]));
    if old_ids.iter().all(|id| id.is_some()) && old_keys == desired {
        return Ok(());
    }
    unregister_hotkey_ids(handle, &old_ids);
    match register_hotkeys(handle, &desired) {
        Ok(ids) => {
            set_hotkey_runtime(desired, ids);
            Ok(())
        }
        Err((index, err)) => {
            let had_old = old_ids.iter().any(|id| id.is_some());
            let restored = if had_old {
                match register_hotkeys(handle, &old_keys) {
                    Ok(ids) => {
                        set_hotkey_runtime(old_keys, ids);
                        true
                    }
                    Err(_) => {
                        set_hotkey_runtime(old_keys, [None, None, None]);
                        false
                    }
                }
            } else {
                false
            };
            let suffix = if !had_old {
                ""
            } else if restored {
                "; оставлены прежние клавиши"
            } else {
                "; прежние клавиши вернуть не удалось"
            };
            Err(format!("{}: {err}{suffix}", hotkeys::action_label(index)))
        }
    }
}

/// Регистрирует горячие клавиши при старте. Если сохранённый набор не
/// применился (например, клавиша занята системой), берёт дефолты F9/F10/F11 и
/// затем по одной возвращает пригодные сохранённые комбинации.
fn init_hotkeys(handle: &AppHandle<State>, desired: hotkeys::Hotkeys) {
    if apply_hotkeys_with_handle(handle, desired.clone()).is_ok() {
        return;
    }
    eprintln!("LootTrack: сохранённые горячие клавиши не применились; проверяю по одной");
    let mut effective = hotkeys::Hotkeys::default();
    if let Err(err) = apply_hotkeys_with_handle(handle, effective.clone()) {
        eprintln!("LootTrack: горячие клавиши по умолчанию: {err}");
    }
    for (index, key) in [&desired.pause, &desired.toggle, &desired.panel]
        .into_iter()
        .enumerate()
    {
        let mut trial = effective.clone();
        match index {
            0 => trial.pause = key.clone(),
            1 => trial.toggle = key.clone(),
            _ => trial.panel = key.clone(),
        }
        if hotkeys::validate(&trial.pause, &trial.toggle, &trial.panel).is_err() {
            continue;
        }
        match apply_hotkeys_with_handle(handle, trial.clone()) {
            Ok(()) => effective = trial,
            Err(err) => eprintln!("LootTrack: горячая клавиша {}: {err}", hotkeys::action_label(index)),
        }
    }
}

/// Применяет `settings.hotkeys` после сохранения/сброса настроек (без перезапуска).
pub fn apply_hotkeys_settings(settings: &serde_json::Value) -> Result<(), String> {
    let desired = merge_cli_overrides(hotkeys::Hotkeys::from_settings(settings));
    let handle = match HANDLE.lock() {
        Ok(guard) => match guard.as_ref() {
            Some(handle) => handle.clone(),
            None => return Ok(()),
        },
        Err(_) => return Ok(()),
    };
    apply_hotkeys_with_handle(&handle, desired)
}

/// Масштаб интерфейса из settings.json (по умолчанию 1.0).
fn load_hud_scale(project: &str, data_dir: Option<&str>) -> f32 {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else {
        return 1.0;
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return 1.0;
    };
    let scale = value
        .get("hud")
        .and_then(|h| h.get("scale"))
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    hud::clamp_scale(scale as f32)
}

/// Базовый (при масштабе 1.0) размер окна HUD: обычный или компактный вертикальный.
/// При показе опыта (`exp_hud`) окно выше на две строки «ОПЫТ»/«ОПЫТ В ЧАС».
/// Компактный размер зависит от темы: Glass 402/466, Royal Quest 446/510.
fn hud_base_size(theme: theme::Theme, collapsed: bool, exp_hud: bool) -> (f32, f32) {
    if collapsed {
        hud::compact_size(theme, exp_hud)
    } else {
        (hud::WIDTH, if exp_hud { hud::EXP_HEIGHT } else { hud::HEIGHT })
    }
}

/// Показывать ли строки опыта на HUD: `engine.exp_enabled && engine.exp_hud`
/// (оба по умолчанию true; старый `exp_enabled: false` без `exp_hud` — скрыто).
fn load_exp_hud(project: &str, data_dir: Option<&str>) -> bool {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else { return true };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else { return true };
    let engine = value.get("engine");
    let enabled = engine
        .and_then(|e| e.get("exp_enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let hud = engine
        .and_then(|e| e.get("exp_hud"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    enabled && hud
}

/// DPI-масштаб окна (1.0 при 96 DPI, 1.25 при 125% и т.д.).
#[cfg(windows)]
#[allow(unsafe_code)]
fn window_dpi_scale(hwnd: windows_sys::Win32::Foundation::HWND) -> f32 {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC};
    unsafe {
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(hdc, 88); // LOGPIXELSX
        ReleaseDC(hwnd, hdc);
        if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 }
    }
}

/// Центрирует окно по заголовку на основном экране (физические пиксели).
#[cfg(windows)]
#[allow(unsafe_code)]
fn center_window_title(title: &str) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, GetWindowRect, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER,
    };
    if let Some(hwnd) = find_hwnd(title) {
        unsafe {
            let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetWindowRect(hwnd, &mut rect) != 0 {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                let x = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2).max(0);
                let y = ((GetSystemMetrics(SM_CYSCREEN) - h) / 2).max(0);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

#[cfg(not(windows))]
fn center_window_title(_title: &str) {}

/// Меняет физический размер окна по заголовку с учётом DPI и масштаба.
/// Используем Win32 SetWindowPos: Rune resize_instant на Windows добавляет
/// к borderless-окну невидимую рамку (+16×39 px).
#[cfg(windows)]
#[allow(unsafe_code)]
fn resize_window_title(title: &str, base_w: f32, base_h: f32, scale: f32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
    };
    let Some(hwnd) = find_hwnd(title) else { return false };
    let dpi = window_dpi_scale(hwnd);
    let width = (base_w * scale * dpi).round().max(1.0) as i32;
    let height = (base_h * scale * dpi).round().max(1.0) as i32;
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    true
}

/// Переключает размер окна HUD с учётом масштаба, DPI Windows и показа строк опыта.
pub fn set_hud_size(theme: theme::Theme, collapsed: bool, scale: f32, exp_hud: bool) {
    // В unit-тестах не трогаем окна: SetWindowPos по заголовку «LootTrack» мог бы
    // переставить размер реально запущенного HUD пользователя во время `cargo test`.
    #[cfg(test)]
    {
        let _ = (theme, collapsed, scale, exp_hud);
        return;
    }
    #[cfg(not(test))]
    {
        let (base_w, base_h) = hud_base_size(theme, collapsed, exp_hud);
        let scale = hud::clamp_scale(scale);
        #[cfg(windows)]
        if resize_window_title("LootTrack", base_w, base_h, scale) {
            return;
        }
        let Ok(guard) = MAIN_WINDOW.lock() else { return };
        if let Some(window) = guard.as_ref() {
            window.resize_instant((base_w * scale, base_h * scale));
        }
    }
}

/// Меняет размер панели под масштаб и центрирует её.
pub fn set_panel_scale(scale: f32) {
    let scale = hud::clamp_scale(scale);
    if let Ok(mut saved) = PANEL_SCALE.lock() {
        *saved = scale;
    }
    if let Ok(guard) = PANEL.lock() {
        if let Some(window) = guard.as_ref().filter(|w| !w.is_closed()) {
            let mut resized_native = false;
            #[cfg(windows)]
            {
                if resize_window_title("LootTrack — панель", panel::WIDTH, panel::HEIGHT, scale) {
                    center_window_title("LootTrack — панель");
                    resized_native = true;
                }
            }
            if !resized_native {
                window.resize_instant((panel::WIDTH * scale, panel::HEIGHT * scale));
            }
        }
    }
    // Окно «О программе» масштабируется вместе с интерфейсом (если открыто).
    if let Ok(guard) = INFO_WINDOW.lock() {
        if let Some(window) = guard.as_ref().filter(|w| !w.is_closed()) {
            let mut resized_native = false;
            #[cfg(windows)]
            {
                if resize_window_title(info::WINDOW_TITLE, info::WIDTH, info::HEIGHT, scale) {
                    center_window_title(info::WINDOW_TITLE);
                    resized_native = true;
                }
            }
            if !resized_native {
                window.resize_instant((info::WIDTH * scale, info::HEIGHT * scale));
            }
        }
    }
}

/// Флаги HUD из settings.json: (закреплён, свёрнут).
fn load_hud_flags(project: &str, data_dir: Option<&str>) -> (bool, bool) {    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else { return (false, false) };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else { return (false, false) };
    let flag = |key: &str| {
        value
            .get("hud")
            .and_then(|hud| hud.get(key))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    (flag("pinned"), flag("collapsed"))
}

/// Тема HUD из settings.json (glass/royal; старое «fantasy» → Glass).
fn load_hud_theme(project: &str, data_dir: Option<&str>) -> theme::Theme {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else {
        return theme::Theme::Glass;
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return theme::Theme::Glass;
    };
    let name = value
        .get("hud")
        .and_then(|hud| hud.get("theme"))
        .and_then(|value| value.as_str())
        .unwrap_or("glass");
    theme::Theme::from_name(name)
}

/// Открывает вторичное окно, если приложение уже запущено.
fn open_shared(spec: SharedWindowSpec<State>) -> Option<WindowHandle> {
    let guard = HANDLE.lock().ok()?;
    let handle = guard.as_ref()?;
    Some(handle.open_shared_window(spec))
}

/// Спека панели: создаётся лениво при первом открытии (без keep_running,
/// поэтому close() уничтожает окно и освобождает его GPU-ресурсы).
fn panel_spec() -> SharedWindowSpec<State> {
    let scale = PANEL_SCALE
        .lock()
        .map(|g| hud::clamp_scale(*g))
        .unwrap_or(1.0);
    let (screen_w, screen_h) = primary_screen_size();
    SharedWindowSpec::new(
        "panel",
        "LootTrack — панель",
        (panel::WIDTH * scale, panel::HEIGHT * scale),
        panel::view,
    )
    .min_size((680.0 * scale, 480.0 * scale))
    .options(
        WindowOptions::default()
            .visible(true)
            .borderless(true)
            .transparent(true)
            .resizable(false)
            .always_on_top(true)
            .position((
                ((screen_w as f32 - panel::WIDTH * scale) / 2.0).max(0.0) as i32,
                ((screen_h as f32 - panel::HEIGHT * scale) / 2.0).max(0.0) as i32,
            )),
    )
}

/// Спека окна «О программе»: создаётся лениво при первом нажатии кнопки «i»,
/// закрывается кнопкой «×» (без keep_running, как и панель).
fn info_spec() -> SharedWindowSpec<State> {
    let scale = PANEL_SCALE
        .lock()
        .map(|g| hud::clamp_scale(*g))
        .unwrap_or(1.0);
    let (screen_w, screen_h) = primary_screen_size();
    let (w, h) = (info::WIDTH * scale, info::HEIGHT * scale);
    SharedWindowSpec::new("info", info::WINDOW_TITLE, (w, h), info::view).options(
        WindowOptions::default()
            .visible(true)
            .borderless(true)
            .transparent(true)
            .resizable(false)
            .always_on_top(true)
            .min_size((320.0 * scale, 320.0 * scale))
            .position((
                ((screen_w as f32 - w) / 2.0).max(0.0) as i32,
                ((screen_h as f32 - h) / 2.0).max(0.0) as i32,
            )),
    )
}

/// Прямоугольник монитора для FX (индекс с зажимом, fallback — основной экран).
fn fx_monitor_rect(index: usize) -> (i32, i32, i32, i32) {
    #[cfg(windows)]
    {
        let rects = monitor_rects();
        if !rects.is_empty() {
            let index = if index >= rects.len() { 0 } else { index };
            return rects[index];
        }
    }
    let (w, h) = primary_screen_size();
    (0, 0, w.max(1) as i32, h.max(1) as i32)
}

/// Спека окна эффекта: создаётся лениво при первом дропе и закрывается после
/// окончания анимации (полноэкранная поверхность не висит в простое).
fn fx_spec() -> SharedWindowSpec<State> {
    let index = FX_MONITOR.load(Ordering::Relaxed);
    let (x, y, w, h) = fx_monitor_rect(index);
    let (wu, hu) = (w.max(1) as u32, h.max(1) as u32);
    SharedWindowSpec::new("fx", "LootTrack FX", (w.max(1) as f32, h.max(1) as f32), fx::view).options(
        WindowOptions::default()
            .visible(false)
            .borderless(true)
            .transparent(true)
            .click_through(true)
            .always_on_top(true)
            .resizable(false)
            .min_size((0.0, 0.0))
            .position((x, y))
            .physical_size((wu, hu))
            // Не забираем фокус у игры при показе эффекта.
            .windows(|w| w.no_activate(true)),
    )
}

/// Спека окна подсказки (создаётся при первом наведении, дальше скрывается).
fn tip_spec() -> SharedWindowSpec<State> {
    SharedWindowSpec::new(
        "tip",
        "LootTrackTip",
        (hud::TIP_WIDTH, hud::TIP_HEIGHT),
        hud::tip_window_view,
    )
    .keep_running()
    .options(
        WindowOptions::default()
            .visible(false)
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(true)
            .resizable(false)
            .min_size((0.0, 0.0))
            .position((0, 0))
            .windows(|w| w.no_activate(true)),
    )
}

/// Спека окна логотипа (создаётся только при активной теме Royal).
fn logo_spec() -> SharedWindowSpec<State> {
    SharedWindowSpec::new("logo", "LootTrackLogo", (128.0, 128.0), royal::logo_window_view)
        .options(
            WindowOptions::default()
                .visible(false)
                .borderless(true)
                .transparent(true)
                .always_on_top(true)
                .click_through(true)
                .resizable(false)
                .min_size((0.0, 0.0))
                .position((-10000, -10000))
                .windows(|w| w.no_activate(true)),
        )
}

/// Включает/выключает логотип и задаёт его логический размер (px при 100%).
pub fn set_logo_state(active: bool, size: f32) {
    LOGO_ACTIVE.store(active, Ordering::Relaxed);
    LOGO_SIZE.store(size.to_bits(), Ordering::Relaxed);
}

/// Размер логотипа для отрисовки в его окне.
pub fn logo_draw_size() -> f32 {
    f32::from_bits(LOGO_SIZE.load(Ordering::Relaxed))
}

/// Ведёт отдельное окно логотипа: центр окна — в левом верхнем углу HUD
/// с отступом 0.15 размера лого внутрь; если HUD скрыт или тема не Royal —
/// окно лого не открывается/скрывается.
#[allow(unsafe_code)]
fn logo_loop() {
    std::thread::spawn(|| {
        const OFF: i32 = -10000;
        const LOGO_WINDOW: f32 = 128.0;
        // Логотип чуть заходит внутрь HUD: центр смещён от угла на 0.15 размера.
        const INSET: f32 = 0.15;
        let mut opened = false;
        let mut last_owner: usize = 0;
        let mut last_top: Option<usize> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(8));
            let active = LOGO_ACTIVE.load(Ordering::Relaxed);
            if !active {
                // В темах не-Royal окно лого уничтожаем (spec без keep_running) и
                // освобождаем его GPU-ресурсы; при возврате Royal окно создастся заново.
                let had = LOGO.lock().map(|g| g.is_some()).unwrap_or(false);
                if opened || had {
                    if let Ok(mut guard) = LOGO.lock() {
                        if let Some(win) = guard.take() {
                            win.close();
                        }
                    }
                    opened = false;
                    last_owner = 0;
                    last_top = None;
                }
                continue;
            }
            if !opened {
                let alive = LOGO
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|w| !w.is_closed()))
                    .unwrap_or(false);
                if !alive {
                    if let Ok(mut guard) = LOGO.lock() {
                        if let Some(stale) = guard.take() {
                            stale.close();
                        }
                    }
                    if let Some(handle) = open_shared(logo_spec()) {
                        if handle.is_closed() {
                            // Ключ "logo" ещё занят предыдущим хостом (закрывается
                            // асинхронно) — повторим попытку на следующем тике.
                            continue;
                        }
                        handle.set_position((-10000, -10000));
                        if let Ok(mut guard) = LOGO.lock() {
                            *guard = Some(handle);
                        }
                    }
                }
                if let Ok(guard) = LOGO.lock() {
                    if let Some(win) = guard.as_ref().filter(|w| !w.is_closed()) {
                        win.open();
                        opened = true;
                    }
                }
                continue;
            }
            #[cfg(windows)]
            if let Some(hwnd) = find_hwnd("LootTrackLogo") {
                unsafe {
                    use windows_sys::Win32::Foundation::RECT;
                    use windows_sys::Win32::UI::WindowsAndMessaging::{
                        GetWindowRect, SetWindowLongPtrW, SetWindowPos, GWLP_HWNDPARENT,
                        HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
                        SWP_NOSIZE,
                    };
                    let mut style_changed = false;
                    // Не показывать логотип отдельным приложением в Alt+Tab/панели задач.
                    if last_top != Some(hwnd as usize) {
                        style_changed |= hide_from_alt_tab(hwnd);
                        last_top = Some(hwnd as usize);
                    }
                    // Владелец — окно HUD: при нативном перетаскивании Windows
                    // двигает дочернее окно логотипа вместе с HUD без отставания.
                    if window_visible("LootTrack") {
                        if let Some(hud) = find_hwnd("LootTrack") {
                            if last_owner != hud as usize {
                                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, hud as isize);
                                last_owner = hud as usize;
                                style_changed = true;
                            }
                        }
                    }
                    // Физический размер окна учитывает DPI (128 логических px).
                    let mut rect: RECT = std::mem::zeroed();
                    let (ww, wh) = if GetWindowRect(hwnd, &mut rect) != 0 {
                        ((rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1))
                    } else {
                        (128, 128)
                    };
                    let dpi = ww as f32 / LOGO_WINDOW;
                    let off = (logo_draw_size() * dpi * INSET).round() as i32;
                    let mut target = (OFF, OFF);
                    if window_visible("LootTrack") {
                        if let Some((hx, hy)) = window_rect("LootTrack") {
                            target = (hx + off - ww / 2, hy + off - wh / 2);
                        }
                    }
                    // Сверяем фактическую позицию окна: Rune может вернуть его
                    // к начальной позиции (-10000,-10000) при своей конфигурации.
                    let cur = if GetWindowRect(hwnd, &mut rect) != 0 {
                        (rect.left, rect.top)
                    } else {
                        (OFF, OFF)
                    };
                    if cur != target || style_changed {
                        let mut flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                        if style_changed {
                            flags |= SWP_FRAMECHANGED;
                        }
                        SetWindowPos(hwnd, HWND_TOPMOST, target.0, target.1, 0, 0, flags);
                    }
                }
            }
            #[cfg(not(windows))]
            let _ = (last_owner, last_top);
        }
    });
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn hide_from_alt_tab(hwnd: windows_sys::Win32::Foundation::HWND) -> bool {
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        };
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let new = (ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
        if new != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new as isize);
            true
        } else {
            false
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn window_visible(title: &str) -> bool {
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible};
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        !hwnd.is_null() && IsWindowVisible(hwnd) != 0
    }
}

#[cfg(not(windows))]
fn window_visible(_title: &str) -> bool {
    true
}

/// Показывает/прячет окно подсказки у курсора (HTML-подобный tooltip).
#[allow(unsafe_code)]
pub fn show_tip_window(text: &str) {
    let Ok(mut guard) = TIP.lock() else { return };
    if text.is_empty() {
        if let Some(win) = guard.as_ref().filter(|w| !w.is_closed()) {
            win.hide();
        }
        return;
    }
    let alive = guard.as_ref().is_some_and(|w| !w.is_closed());
    let mut created = false;
    if !alive {
        match open_shared(tip_spec()) {
            Some(handle) => {
                *guard = Some(handle);
                created = true;
            }
            None => return,
        }
    }
    let Some(win) = guard.as_ref() else { return };
    #[cfg(windows)]
    if let Some((cx, cy)) = cursor_position() {
        let (vx, vy, vw, vh) = virtual_screen_bounds();
        let w = hud::TIP_WIDTH as i32;
        let h = hud::TIP_HEIGHT as i32;
        let right = vx + vw as i32 - 4;
        let bottom = vy + vh as i32 - 4;
        let mut x = cx + 14;
        let mut y = cy + 20;
        if x + w > right {
            x = cx - w - 10;
        }
        if x < vx + 2 {
            x = vx + 2;
        }
        if y + h > bottom {
            y = cy - h - 10;
        }
        if y < vy + 2 {
            y = vy + 2;
        }
        win.set_position((x, y));
        win.open();
        win.raise();
        // Поверх HUD (оба окна topmost): поднимаем подсказку в верх topmost-слоя.
        if let Some(hwnd) = find_hwnd("LootTrackTip") {
            style_tip_hwnd(hwnd);
        } else if created {
            // Первый показ: окно ещё создаётся в UI-потоке — применим стили, как
            // только HWND появится (иначе первый tooltip без WS_EX_TOOLWINDOW/подъёма).
            std::thread::spawn(|| {
                for _ in 0..8 {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    if let Some(hwnd) = find_hwnd("LootTrackTip") {
                        style_tip_hwnd(hwnd);
                        break;
                    }
                }
            });
        }
        return;
    }
    win.open();
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn style_tip_hwnd(hwnd: windows_sys::Win32::Foundation::HWND) {
    let style_changed = hide_from_alt_tab(hwnd);
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_SHOWWINDOW,
        };
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        if style_changed {
            flags |= SWP_FRAMECHANGED;
        }
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn cursor_position() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn cursor_position() -> Option<(i32, i32)> {
    None
}

pub fn open_data_dir() {
    let Ok(guard) = PATHS.lock() else { return };
    if let Some((_, data)) = guard.as_ref() {
        open_explorer(data, false);
    }
}

/// Открывает папку sounds рядом с exe (создаёт при отсутствии).
pub fn open_sounds_dir() {
    let (project, data) = PATHS
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| (".".to_string(), ".".to_string()));
    let dir = engine::sounds_dir_for_open(&project, Some(data.as_str()));
    open_explorer(&dir.to_string_lossy(), false);
}

pub fn open_log_file() {
    let Ok(guard) = PATHS.lock() else { return };
    if let Some((_, data)) = guard.as_ref() {
        open_explorer(&format!("{data}\\loottrack.log"), true);
    }
}

pub fn open_trace_file() {
    let Ok(guard) = PATHS.lock() else { return };
    if let Some((_, data)) = guard.as_ref() {
        open_explorer(&format!("{data}\\trace.log"), true);
    }
}

fn open_explorer(path: &str, select: bool) {
    let mut command = Command::new("explorer");
    if select {
        command.arg(format!("/select,{path}"));
    } else {
        command.arg(path);
    }
    let _ = command.spawn();
}

fn show_fx(duration_ms: u64) {
    show_fx_impl(duration_ms, false);
}

/// Запускает эффект дропа немедленно, перебивая текущую анимацию: дедлайн
/// заменяется новым (используется при переполнении очереди анимаций).
pub fn show_fx_replace(duration_ms: u64) {
    show_fx_impl(duration_ms, true);
}

fn show_fx_impl(duration_ms: u64, replace: bool) {
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_millis(duration_ms.max(500));
    let mut guard = FX_DEADLINE.lock().unwrap_or_else(|err| err.into_inner());
    let was_active = guard.is_some();
    *guard = if replace {
        Some(deadline)
    } else {
        Some(match *guard {
            Some(old) if old > deadline => old,
            _ => deadline,
        })
    };
    if !was_active || replace {
        FX_ACTIVE.store(true, Ordering::Relaxed);
        // Окно эффекта создаётся лениво при первом дропе: в простое полноэкранная
        // поверхность (3440×1440) не держит GPU-память.
        if let Ok(mut fx) = FX.lock() {
            let alive = fx.as_ref().is_some_and(|w| !w.is_closed());
            if !alive {
                *fx = open_shared(fx_spec());
            }
            if let Some(window) = fx.as_ref() {
                window.show();
            }
        }
        FX_WAKE.notify_all();
    }
}

/// Установлен ли текущий дедлайн эффекта (новая анимация уже запущена).
fn fx_deadline_set() -> bool {
    FX_DEADLINE.lock().map(|guard| guard.is_some()).unwrap_or(false)
}

/// Применяет настройки эффекта без перезапуска.
pub fn apply_fx_settings(
    threshold: i64,
    duration_seconds: f32,
    intensity: f32,
    monitor: usize,
    thanks_enabled: bool,
    card_scale: f32,
    card_offset_x: f32,
    card_offset_y: f32,
) {
    if let Ok(guard) = HANDLE.lock() {
        if let Some(handle) = guard.as_ref() {
            handle.update(move |s: &mut State, _| {
                s.fx.configure(threshold, duration_seconds, intensity);
                s.fx.set_thanks_enabled(thanks_enabled);
                s.fx.set_card_transform(card_scale, card_offset_x, card_offset_y);
            });
        }
    }
    apply_fx_monitor(monitor);
}

/// Перемещает окно эффекта на выбранный монитор (0 — основной).
#[allow(unsafe_code)]
pub fn apply_fx_monitor(index: usize) {
    #[cfg(windows)]
    {
        let rects = monitor_rects();
        if rects.is_empty() {
            return;
        }
        let index = if index >= rects.len() { 0 } else { index };
        FX_MONITOR.store(index, Ordering::Relaxed);
        let (x, y, w, h) = rects[index];
        fx::set_screen(w.max(1) as u32, h.max(1) as u32);
        if let Ok(guard) = HANDLE.lock() {
            if let Some(handle) = guard.as_ref() {
                handle.update(move |s: &mut State, _| {
                    s.fx.screen = (w.max(1) as f32, h.max(1) as f32);
                });
            }
        }
        if let Some(hwnd) = find_hwnd("LootTrack FX") {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
                };
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    x,
                    y,
                    w.max(1),
                    h.max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        FX_MONITOR.store(index, Ordering::Relaxed);
        let _ = index;
    }
}

/// Подписи мониторов для настроек (первый — основной).
pub fn monitor_labels() -> Vec<String> {
    #[cfg(windows)]
    {
        monitor_rects()
            .iter()
            .enumerate()
            .map(|(i, (_, _, w, h))| format!("Монитор {} ({}×{})", i + 1, w, h))
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Прямоугольники мониторов в физических пикселях; основной — первый.
#[cfg(windows)]
#[allow(unsafe_code)]
fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };

    #[allow(unsafe_code)]
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        unsafe {
            let list = &mut *(data as *mut Vec<(i32, i32, i32, i32)>);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                let r = info.rcMonitor;
                list.push((r.left, r.top, r.right - r.left, r.bottom - r.top));
            }
            TRUE
        }
    }

    let mut list: Vec<(i32, i32, i32, i32)> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            0 as HDC,
            std::ptr::null(),
            Some(collect),
            &mut list as *mut _ as LPARAM,
        );
    }
    list.sort_by_key(|rect| (rect.1, rect.0));
    if let Some(primary) = list
        .iter()
        .position(|(x, y, w, h)| *x <= 0 && *y <= 0 && *x + *w > 0 && *y + *h > 0)
    {
        list.swap(0, primary);
    }
    list
}

fn fx_loop(handle: AppHandle<State>) {
    std::thread::spawn(move || loop {
        // Пока эффекта нет — спим на condvar, не тратя 30 пробуждений в секунду.
        if !FX_ACTIVE.load(Ordering::Relaxed) {
            let guard = FX_WAKE_LOCK.lock().unwrap_or_else(|err| err.into_inner());
            if !FX_ACTIVE.load(Ordering::Relaxed) {
                let _ = FX_WAKE.wait_timeout(guard, std::time::Duration::from_secs(60));
            }
            continue;
        }
        // Эффект — полноэкранный прозрачный оверлей. 30 кадров достаточно
        // для плавности и заметно меньше грузят DWM/игру, чем 60.
        let frame_ms = if cfg!(debug_assertions) { 50 } else { 33 };
        std::thread::sleep(std::time::Duration::from_millis(frame_ms));
        if !FX_ACTIVE.load(Ordering::Relaxed) {
            continue;
        }
        handle.update(|s: &mut State, _| {
            s.fx.frame = s.fx.frame.wrapping_add(1);
        });
        // Текущая анимация доиграла? Сразу запускаем следующую из очереди HUD
        // (очередь анимаций независима от очереди звуков движка).
        let due = {
            let mut guard = FX_DEADLINE.lock().unwrap_or_else(|err| err.into_inner());
            match *guard {
                Some(deadline) if std::time::Instant::now() >= deadline => {
                    *guard = None;
                    true
                }
                _ => false,
            }
        };
        if due {
            let (tx, rx) = mpsc::channel();
            handle.update(move |s: &mut State, _| {
                // Если новый дроп уже запустил эффект сам (show_fx выставил свежий
                // дедлайн), очередь не трогаем.
                let next_ms = if fx_deadline_set() { None } else { s.start_next_queued_fx() };
                if let Some(ms) = next_ms {
                    // Дедлайн ставим прямо в UI-потоке (не полагаемся на таймаут
                    // цикла): следующая анимация не потеряется при задержке кадра.
                    let mut guard = FX_DEADLINE.lock().unwrap_or_else(|err| err.into_inner());
                    if guard.is_none() {
                        *guard = Some(std::time::Instant::now() + std::time::Duration::from_millis(ms));
                    }
                    FX_ACTIVE.store(true, Ordering::Relaxed);
                    FX_WAKE.notify_all();
                }
                let _ = tx.send(next_ms.is_some());
            });
            // Ждём выполнения замыкания в UI-потоке (без таймаута, чтобы не
            // закрыть окно и не потерять следующую анимацию при задержке).
            let started = rx.recv().unwrap_or(false);
            if !started {
                let guard = FX_DEADLINE.lock().unwrap_or_else(|err| err.into_inner());
                if guard.is_none() {
                    FX_ACTIVE.store(false, Ordering::Relaxed);
                    // Закрываем окно: следующий дроп создаст его заново, а в простое
                    // поверхность не держит GPU-память.
                    if let Ok(mut fx) = FX.lock() {
                        if let Some(window) = fx.take() {
                            window.close();
                        }
                    }
                }
            }
        }
    });
}

pub fn toggle_panel() {
    let Ok(mut guard) = PANEL.lock() else { return };
    let alive = guard.as_ref().is_some_and(|w| !w.is_closed());
    if alive && window_visible("LootTrack — панель") {
        // Закрываем, а не скрываем: окно и его GPU-ресурсы освобождаются.
        if let Some(window) = guard.take() {
            window.close();
        }
        return;
    }
    if !alive {
        match open_shared(panel_spec()) {
            Some(handle) => *guard = Some(handle),
            None => return,
        }
    }
    if let Some(window) = guard.as_ref() {
        if !window_visible("LootTrack — панель") {
            window.open();
            window.focus();
            center_window_title("LootTrack — панель");
        }
    }
}

pub fn toggle_pause() {
    let Ok(mut paused) = PAUSED.lock() else { return };
    *paused = !*paused;
    send(if *paused { "pause" } else { "resume" });
}

fn on_pause(_: &mut State, _: &mut Tx) {
    toggle_pause();
}

fn on_toggle_visible(_: &mut State, _: &mut Tx) {
    toggle_hud();
}

fn on_toggle_panel(_: &mut State, _: &mut Tx) {
    toggle_panel();
}

fn view(s: &State, cx: &mut rune::Cx<State>) -> rune::El {
    if s.info_preview {
        info::view(s, cx)
    } else if s.panel_preview {
        panel::view(s, cx)
    } else {
        hud::view(s, cx)
    }
}

fn demo(s: &mut State) {
    s.stats = protocol::Stats {
        total: 1_284_500,
        gold: 428_166,
        items_value: 856_334,
        rate: 184_500,
        items: 56,
        unique: 5,
        unknown_names: 2,
        unknown_count: 4,
        elapsed: 870,
        location: "Пещеры голбинов".to_string(),
        character: "Кирилл".to_string(),
        window_found: true,
        paused: false,
        last_event: "+1 500 голд".to_string(),
        ocr_lag: 0,
        items_map: vec![("Морион".to_string(), 5), ("Клык орка".to_string(), 2)],
        item_values_map: vec![
            ("Морион".to_string(), 5 * 9_900),
            ("Клык орка".to_string(), 2 * 1_500),
        ],
        unknown_map: vec![("Клык волка".to_string(), 3), ("Шкура".to_string(), 1)],
        categories: vec![
            ("Ресурс".to_string(), 120_000),
            ("Оружие".to_string(), 300_000),
            ("Расходник".to_string(), 50_000),
        ],
        location_stats: vec![],
        exp: 12_345,
        exp_rate: 5_100,
        kills: vec![("Кабан".to_string(), 12), ("Луговая Жужа".to_string(), 5)],
        exp_enabled: true,
        exp_hud: true,
    };
    s.status = "игра на связи".to_string();
    s.status_level = hud::Level::Ok;
}

fn unknown_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Unknown;
    s.panel.unknown_history = vec![
        panel::UnknownHistoryRow {
            name: "Клык волка".to_string(),
            qty: 7,
            last_date: "2026-12-21 23:10".to_string(),
            sessions: 4,
        },
        panel::UnknownHistoryRow {
            name: "Шкура".to_string(),
            qty: 3,
            last_date: "2026-12-20 19:45".to_string(),
            sessions: 2,
        },
        panel::UnknownHistoryRow {
            name: "Зеркальный оскопок".to_string(),
            qty: 2,
            last_date: "2026-12-19 01:20".to_string(),
            sessions: 1,
        },
    ];
    s.panel.sel_unknown = Some("Клык волка".to_string());
    s.panel.unknown_target.text = "Клык волка".to_string();
    s.panel.unknown_price.text = "1 500".to_string();
    s.panel.unknown_suggestions = vec![
        ("Клык орка".to_string(), 1_500),
        ("Клык волка".to_string(), 1_200),
        ("Клык".to_string(), 900),
    ];
}

fn prices_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Prices;
    s.panel.price_rows = vec![
        ("Морион".to_string(), 9_900),
        ("Клык орка".to_string(), 1_500),
        ("Северный мох".to_string(), 101),
        ("Зеленый мох".to_string(), 60),
        ("Ключ Каменный".to_string(), 1_500),
        ("Сердце Террана".to_string(), 320),
    ];
    s.panel.price_total = 1_837;
    s.panel.price_shown = 6;
    s.panel.alias_rows = vec![("морионк".to_string(), "Морион".to_string())];
}

fn history_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::History;
    s.panel.session_rows = vec![
        panel::SessionRow {
            file: "session_20261212_010000.json".to_string(),
            date: "2026-12-12 01:00".to_string(),
            total: 1_284_500,
            gold: 428_166,
            items_value: 856_334,
            per_hour: 184_500,
            seconds: 870,
            location: "Пещеры голбинов".to_string(),
            character: "Кирилл".to_string(),
        },
        panel::SessionRow {
            file: "session_20261210_204500.json".to_string(),
            date: "2026-12-10 20:45".to_string(),
            total: 640_000,
            gold: 210_000,
            items_value: 430_000,
            per_hour: 128_000,
            seconds: 1800,
            location: "Шахты Аранты".to_string(),
            character: "Кирилл".to_string(),
        },
        panel::SessionRow {
            file: "session_20261209_150000.json".to_string(),
            date: "2026-12-09 15:00".to_string(),
            total: 105_000,
            gold: 105_000,
            items_value: 0,
            per_hour: 52_500,
            seconds: 7200,
            location: "Адамант".to_string(),
            character: "Альт".to_string(),
        },
    ];
}

fn saved_session_scene(s: &mut State) {
    history_scene(s);
    // Сохранённая сессия открывается во вкладке «Текущая сессия» (без модалки).
    s.panel.section = panel::Section::Session;
    s.panel.session_view = panel::session_detail_from_payload(&json!({
        "saved_at": "2026-12-12T01:00:00",
        "location": "Пещеры голбинов",
        "elapsed_seconds": 870,
        "total": 1_284_500,
        "gold_picked": 428_166,
        "items_value": 856_334,
        "exp": 12_345,
        "exp_per_hour": 5_100,
        "kills": {"Кабан": 12, "Луговая Жужа": 5},
        "items": {"Морион": 5, "Клык орка": 2},
        "unknown": {"Клык волка": 3, "Шкура": 1},
        "event_log": [
            {"type": "item", "name": "Морион", "quantity": 5, "total": 49500},
            {"type": "item", "name": "Клык орка", "quantity": 2, "total": 3000}
        ]
    }));
}

fn current_session_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Session;
    s.panel.session_view = Some(panel::SessionDetail::from_stats(&s.stats));
}

/// Встроенная аналитика в панели (вкладка «Аналитика», подвкладка «Обзор»).
fn analytics_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Overview);
}

fn items_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Trophies);
}

fn analytics_window_scene_with(s: &mut State, tab: analytics_window::AnalyticsTab) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Analytics;
    s.analytics_win.data = analytics_window::parse_full_analytics(&analytics_window::demo_data());
    s.analytics_win.location_options = s
        .analytics_win
        .data
        .as_ref()
        .map(|d| d.location_options.clone())
        .unwrap_or_default();
    s.analytics_win.tab = tab;
    let (key, asc) = tab.default_sort();
    s.analytics_win.sort_key = key;
    s.analytics_win.sort_asc = asc;
}

fn analytics_window_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Overview);
}

fn analytics_sessions_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Sessions);
}

fn analytics_trophies_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Trophies);
}

fn analytics_monsters_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Monsters);
}

fn analytics_locations_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Locations);
}

fn analytics_location_picker_scene(s: &mut State) {
    analytics_window_scene_with(s, analytics_window::AnalyticsTab::Locations);
    let mut opts = s.analytics_win.location_options.clone();
    for i in 1..=57 {
        opts.push(format!("Локация {:02}", i));
    }
    opts.push("Очень длинное название локации для проверки обрезки подписи кнопки".to_string());
    opts.sort();
    s.analytics_win.location_options = opts;
    s.analytics_win.location_pick = true;
    s.analytics_win.location.text = "Очень длинное название локации для проверки обрезки подписи кнопки".to_string();
}

fn fx_scene(s: &mut State) {
    demo(s);
    s.fx.trigger("Карта Борозубки", 1_600_000, "cards");
    s.fx.frame = 24;
}

fn settings_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Settings;
    s.panel.settings_tab = panel::SettingsTab::General;
    s.panel.cfg_interval.text = "0.25".to_string();
    s.panel.cfg_autosave.text = "300".to_string();
    s.panel.cfg_force_ocr.text = "6".to_string();
    s.panel.cfg_loc_scan.text = "15".to_string();
    s.panel.cfg_fuzzy.text = "0.82".to_string();
    s.panel.cfg_fuzzy_distance.text = "2".to_string();
    s.panel.cfg_card_sign_price.text = "50 000".to_string();
    s.panel.cfg_pause_key.text = "F9".to_string();
    s.panel.cfg_toggle_key.text = "F10".to_string();
    s.panel.cfg_panel_key.text = "F11".to_string();
    s.panel.cfg_ocr_lang.text = "rus+eng".to_string();
    s.panel.cfg_ocr_workers.text = "auto".to_string();
    s.panel.cfg_exp_enabled = true;
    s.panel.cfg_exp_hud = true;
    s.panel.regions_text =
        "окно: Royal Quest\nразмер: 1920×1080\nчат: 100, 500, 300, 200\nлокация: 40, 20, 160, 40\nопыт: 100, 300, 400, 200\nник: 80, 20, 200, 40"
            .to_string();
}

fn settings_advanced_scene(s: &mut State) {
    settings_scene(s);
    s.panel.settings_tab = panel::SettingsTab::Capture;
    s.panel.cfg_volume.text = "80".to_string();
    s.panel.excluded_set = engine::store::DEFAULT_EXCLUDED_LOCATIONS
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    s.panel.excluded_open = true;
    s.panel.cfg_fx_threshold.text = "5000".to_string();
    s.panel.cfg_fx_duration.text = "1.5".to_string();
    s.panel.cfg_fx_intensity.text = "100".to_string();
    s.panel.cfg_fx_card_scale.text = "100".to_string();
    s.panel.cfg_fx_card_x.text = "0".to_string();
    s.panel.cfg_fx_card_y.text = "0".to_string();
}

/// Сцена «Профили серверов»: настройки с открытым меню профилей.
fn profiles_scene(s: &mut State) {
    settings_scene(s);
    s.panel.profiles = vec![
        panel::ProfileRow { id: "base".to_string(), name: "Феникс".to_string(), active: true, base: true },
        panel::ProfileRow { id: "p20261227_230000".to_string(), name: "Gelius".to_string(), active: false, base: false },
        panel::ProfileRow { id: "p20261227_231500".to_string(), name: "Lumia".to_string(), active: false, base: false },
    ];
    s.panel.profiles_active = "base".to_string();
    s.panel.profiles_active_name = "Феникс".to_string();
    s.panel.profiles_open = true;
}

/// Сцена «Цены»: слотовые варианты и выбор слотов в форме.
fn prices_slots_scene(s: &mut State) {
    prices_scene(s);
    s.panel.price_rows.insert(0, ("Видящий истину (3 слота)".to_string(), 6_500));
    s.panel.price_rows.insert(1, ("Видящий истину (2 слота)".to_string(), 4_200));
    s.panel.price_rows.insert(2, ("Видящий истину".to_string(), 1_000));
    s.panel.price_total = 1_840;
    s.panel.price_shown = 9;
    s.panel.price_form_open = true;
    s.panel.price_name.text = "Видящий истину".to_string();
    s.panel.price_value.text = "4 200".to_string();
    s.panel.price_slots = 2;
}

/// Сцена «Неизвестные»: слотовый неизвестный и ручной выбор слотов.
fn unknown_slots_scene(s: &mut State) {
    unknown_scene(s);
    s.panel.unknown_history.insert(
        0,
        panel::UnknownHistoryRow {
            name: "Новый клинок (2 слота)".to_string(),
            qty: 1,
            last_date: "2026-12-27 22:40".to_string(),
            sessions: 1,
        },
    );
    s.panel.sel_unknown = Some("Видящий истину (2 слота)".to_string());
    s.panel.unknown_target.text = "Видящий истину".to_string();
    s.panel.unknown_slots = 2;
    s.panel.unknown_price.text = "4 200".to_string();
    s.panel.unknown_suggestions = vec![("Видящий истину".to_string(), 4_200)];
}

fn reset_scene(s: &mut State) {
    demo(s);
    s.confirm_reset = true;
}

fn long_status_scene(s: &mut State) {
    demo(s);
    s.status = "Пауза: Столица Варлон — длинное уведомление, которое не должно налезать на заголовок LOOTTRACK".to_string();
    s.status_level = hud::Level::Warn;
}

/// Сцена «О программе»: рендерит окно info (560×640) без HUD/панели.
fn info_scene(s: &mut State) {
    demo(s);
    s.info_preview = true;
}

/// Сцена раздела «Инфо» в панели (пункт навигации рядом с «Настройками»).
fn info_section_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Info;
}

/// Сцена «Первый запуск», шаг 1: окно игры найдено.
fn first_run_scene(s: &mut State) {
    demo(s);
    s.panel_preview = true;
    s.panel.section = panel::Section::Settings;
    s.panel.settings_tab = panel::SettingsTab::General;
    s.panel.wizard_done = false;
    s.panel.wizard_step = 1;
    s.stats.window_found = true;
    s.panel.window_label = "Royal Quest · 1920×1080".to_string();
}

/// Сцена «Первый запуск», шаг 2: чат и локация заданы, опыт пропущен.
fn first_run_regions_scene(s: &mut State) {
    first_run_scene(s);
    s.panel.wizard_step = 2;
    s.panel.has_chat = true;
    s.panel.has_location = true;
    s.panel.has_exp = false;
    s.panel.has_character = true;
}

/// Сцена «Первый запуск», шаг 3: результаты проверки OCR.
fn first_run_ocr_scene(s: &mut State) {
    first_run_regions_scene(s);
    s.panel.wizard_step = 3;
    s.panel.check_done = true;
    s.panel.check_chat = "Получено: 1 250 золота | Камень душ".to_string();
    s.panel.check_location = "Пещера Голбинов".to_string();
    s.panel.check_exp.clear();
    s.panel.check_character = "Гаубица".to_string();
}

/// Сцена «Первый запуск», шаг 4: готово.
fn first_run_done_scene(s: &mut State) {
    first_run_regions_scene(s);
    s.panel.wizard_step = 4;
}

fn spec(size: (f32, f32)) -> AppSpec<State> {
    AppSpec {
        min_size: Some((0.0, 0.0)),
        scenes: &[
            ("demo", demo),
            ("reset", reset_scene),
            ("status-long", long_status_scene),
            ("info", info_scene),
            ("info-section", info_section_scene),
            ("first-run", first_run_scene),
            ("first-run-regions", first_run_regions_scene),
            ("first-run-ocr", first_run_ocr_scene),
            ("first-run-done", first_run_done_scene),
            ("unknown", unknown_scene),
            ("prices", prices_scene),
            ("history", history_scene),
            ("session-modal", saved_session_scene),
            ("current", current_session_scene),
            ("analytics", analytics_scene),
            ("items", items_scene),
            ("analytics-window", analytics_window_scene),
            ("analytics-sessions", analytics_sessions_scene),
            ("analytics-trophies", analytics_trophies_scene),
            ("analytics-monsters", analytics_monsters_scene),
            ("analytics-locations", analytics_locations_scene),
            ("analytics-location-picker", analytics_location_picker_scene),
            ("fx", fx_scene),
            ("settings", settings_scene),
            ("settings-advanced", settings_advanced_scene),
            ("profiles", profiles_scene),
            ("prices-slots", prices_slots_scene),
            ("unknown-slots", unknown_slots_scene),
        ],
        ..AppSpec::new("LootTrack", size, State::default, view)
    }
}

fn tray_icon() -> TrayIcon {
    const SIZE: u32 = 32;
    // Иконка трея — тот же сундук с языком (логотип Royal HUD), уменьшенный до 32×32.
    let pixels = crate::assets::royal_logo()
        .to_rgba()
        .and_then(|(w, h, rgba)| {
            let logo = image::RgbaImage::from_raw(w, h, rgba)?;
            Some(
                image::imageops::resize(&logo, SIZE, SIZE, image::imageops::FilterType::Lanczos3)
                    .into_raw(),
            )
        })
        .unwrap_or_else(|| {
            let mut fallback = vec![0u8; (SIZE * SIZE * 4) as usize];
            for px in fallback.chunks_exact_mut(4) {
                px[0] = 231;
                px[1] = 193;
                px[2] = 89;
                px[3] = 255;
            }
            fallback
        });
    TrayIcon::rgba(SIZE, SIZE, pixels)
}

fn install_tray(handle: AppHandle<State>) {
    let spec = TraySpec::new("loottrack", "LootTrack", tray_icon())
        .tooltip("LootTrack — клик открывает HUD")
        .menu(vec![
            TrayItem::action("hud", "Показать/скрыть HUD"),
            TrayItem::action("panel", "Панель"),
            TrayItem::action("analytics", "Аналитика и история"),
            TrayItem::action("update", "Проверить обновления"),
            TrayItem::action("pause", "Пауза / Продолжить"),
            TrayItem::Separator,
            TrayItem::action("data", "Открыть папку данных"),
            TrayItem::Separator,
            TrayItem::action("quit", "Выход"),
        ]);
    match Tray::new(spec, move |event: TrayEvent| match event {
        TrayEvent::Activate { token } => match token {
            Some(tok) => handle.activate(tok),
            None => toggle_hud(),
        },
        TrayEvent::Menu(id) => match id.as_str() {
            "hud" => toggle_hud(),
            "panel" => toggle_panel(),
            "analytics" => open_panel_analytics(),
            "update" => handle.update(|s: &mut State, _tx: &mut Tx| crate::update::manual_check(s)),
            "pause" => toggle_pause(),
            "data" => open_data_dir(),
            "quit" => handle.update(|s: &mut State, tx: &mut Tx| hud::request_quit(s, tx)),
            _ => {}
        },
        _ => {}
    }) {
        Ok(tray) => {
            if let Ok(mut guard) = TRAY.lock() {
                *guard = Some(tray);
            }
        }
        Err(err) => eprintln!("трей недоступен: {err}"),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn primary_screen_size() -> (u32, u32) {
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        (
            GetSystemMetrics(SM_CXSCREEN).max(1) as u32,
            GetSystemMetrics(SM_CYSCREEN).max(1) as u32,
        )
    }
}

#[cfg(not(windows))]
fn primary_screen_size() -> (u32, u32) {
    (1920, 1080)
}

/// Границы всего виртуального рабочего стола: (x, y, w, h).
/// Нужны, чтобы HUD/панель можно было держать на втором мониторе
/// (справа или слева с отрицательными координатами).
#[cfg(windows)]
#[allow(unsafe_code)]
fn virtual_screen_bounds() -> (i32, i32, u32, u32) {
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
        };
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32,
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32,
        )
    }
}

#[cfg(not(windows))]
fn virtual_screen_bounds() -> (i32, i32, u32, u32) {
    (0, 0, 1920, 1080)
}

/// Настройки эффекта из settings.json: порог, секунды, интенсивность, монитор.
fn load_fx_settings(project: &str, data_dir: Option<&str>) -> (i64, f32, f32, usize, f32, f32, f32) {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else {
        return (0, 2.2, 1.0, 0, 1.0, 0.0, 0.0);
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return (0, 2.2, 1.0, 0, 1.0, 0.0, 0.0);
    };
    let fx = value.get("fx");
    let num = |key: &str, default: f64| {
        fx.and_then(|v| v.get(key))
            .and_then(|v| v.as_f64())
            .unwrap_or(default)
    };
    (
        num("threshold", 0.0).round() as i64,
        num("duration_seconds", 2.2) as f32,
        num("intensity", 1.0) as f32,
        fx.and_then(|v| v.get("monitor"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize,
        num("card_scale", 1.0) as f32,
        num("card_offset_x", 0.0) as f32,
        num("card_offset_y", 0.0) as f32,
    )
}

/// Показывать ли ники поддержки при ценном дропе (`supporters.thanks`, по умолчанию да).
fn load_supporters_thanks(project: &str, data_dir: Option<&str>) -> bool {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let Ok(bytes) = std::fs::read(path) else {
        return true;
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return true;
    };
    value
        .get("supporters")
        .and_then(|v| v.get("thanks"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Позиции из settings.json (hud.x/y, panel.x/y), если сохранены.
fn load_positions(project: &str, data_dir: Option<&str>) -> Option<((i32, i32), (i32, i32))> {
    let dir = data_dir.unwrap_or(project);
    let path = std::path::Path::new(dir).join("settings.json");
    let bytes = std::fs::read(path).ok()?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let hud = value.get("hud")?;
    let panel = value.get("panel")?;
    let int = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_i64()).map(|x| x as i32);
    Some((
        (int(hud, "x")?, int(hud, "y")?),
        (int(panel, "x")?, int(panel, "y")?),
    ))
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn window_rect(title: &str) -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd.is_null() {
            return None;
        }
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        Some((rect.left, rect.top))
    }
}

#[cfg(not(windows))]
fn window_rect(_title: &str) -> Option<(i32, i32)> {
    None
}

/// Запоминает текущие координаты окон (вызывается перед выходом, пока окна живы).
pub fn snapshot_positions() -> Option<(i32, i32, Option<(i32, i32)>)> {
    let hud = window_rect("LootTrack")?;
    let panel = window_rect("LootTrack — панель")
        .or_else(|| PANEL_POS.lock().ok().and_then(|g| *g));
    let pos = (hud.0, hud.1, panel);
    if let Ok(mut guard) = LAST_POSITIONS.lock() {
        *guard = Some(pos);
    }
    Some(pos)
}

/// Дописывает последние координаты в settings.json после остановки движка
/// (движок уже не перезапишет файл своим устаревшим in-memory снимком).
fn write_last_positions(project: &str, data_dir: Option<&str>) {
    let Some(pos) = LAST_POSITIONS.lock().ok().and_then(|g| *g) else {
        return;
    };
    let dir = data_dir.unwrap_or(project);
    let path = Path::new(dir).join("settings.json");
    let mut value = std::fs::read(&path)
        .ok()
        .and_then(|bytes| {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            serde_json::from_slice::<serde_json::Value>(bytes).ok()
        })
        .unwrap_or_else(|| json!({}));
    if !value.is_object() {
        value = json!({});
    }
    if let Some(obj) = value.as_object_mut() {
        let hud = obj.entry("hud").or_insert_with(|| json!({}));
        if let Some(h) = hud.as_object_mut() {
            h.insert("x".to_string(), json!(pos.0));
            h.insert("y".to_string(), json!(pos.1));
        }
        if let Some((px, py)) = pos.2 {
            let panel = obj.entry("panel").or_insert_with(|| json!({}));
            if let Some(p) = panel.as_object_mut() {
                p.insert("x".to_string(), json!(px));
                p.insert("y".to_string(), json!(py));
            }
        }
    }
    if let Ok(text) = serde_json::to_string_pretty(&value) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::write(&path, std::fs::read(&tmp).unwrap_or_default());
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// Раз в секунду проверяет позиции окон и сохраняет их в settings через движок
/// после того, как перетаскивание закончилось (debounce ~1 с).
fn position_loop() {
    std::thread::spawn(|| {
        // Option вместо i32::MIN-сентинела: `x - i32::MIN` переполняется
        // на первой итерации (в debug-сборках — паника).
        let mut last: Option<(i32, i32, Option<(i32, i32)>)> = None;
        let mut pending: Option<(i32, i32, Option<(i32, i32)>)> = None;
        let mut changed_at = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let Some(hud) = window_rect("LootTrack") else { continue };
            let panel = match window_rect("LootTrack — панель") {
                Some(pos) => {
                    if let Ok(mut saved) = PANEL_POS.lock() {
                        *saved = Some(pos);
                    }
                    Some(pos)
                }
                None => PANEL_POS.lock().ok().and_then(|g| *g),
            };
            let current = (hud.0, hud.1, panel);
            if let Ok(mut guard) = LAST_POSITIONS.lock() {
                *guard = Some(current);
            }
            let changed = match last {
                Some(l) => {
                    let panel_changed = match (current.2, l.2) {
                        (Some(c), Some(p)) => (c.0 - p.0).abs() > 1 || (c.1 - p.1).abs() > 1,
                        (None, None) => false,
                        _ => true,
                    };
                    (current.0 - l.0).abs() > 1
                        || (current.1 - l.1).abs() > 1
                        || panel_changed
                }
                None => true,
            };
            if changed {
                last = Some(current);
                pending = Some(current);
                changed_at = std::time::Instant::now();
                continue;
            }
            if let Some(pos) = pending {
                if changed_at.elapsed() >= std::time::Duration::from_secs(1) {
                    pending = None;
                    let mut values = json!({ "hud": { "x": pos.0, "y": pos.1 } });
                    if let Some((px, py)) = pos.2 {
                        values["panel"] = json!({ "x": px, "y": py });
                    }
                    let _ = send_cmd("set_settings", Some(json!({ "values": values })));
                }
            }
        }
    });
}

fn build_app(args: &Args, with_tray: bool, restore_focus: Option<isize>) -> App<State> {
    // Иконка окон (HUD, панель, аналитика, логотип) в заголовке/на панели задач/Alt+Tab.
    let _ = rune::set_app_icon(APP_ICON_PNG.to_vec());
    let (vs_x, vs_y, vs_w, vs_h) = virtual_screen_bounds();
    let hud_theme = load_hud_theme(&args.project, args.data_dir.as_deref());
    let hud_scale = load_hud_scale(&args.project, args.data_dir.as_deref());
    let (pinned, collapsed) = load_hud_flags(&args.project, args.data_dir.as_deref());
    let exp_hud = load_exp_hud(&args.project, args.data_dir.as_deref());
    let stored_hotkeys = load_hotkeys(&args.project, args.data_dir.as_deref());
    let (overrides, startup_hotkeys) =
        resolve_cli_overrides(&stored_hotkeys, cli_hotkey_overrides(args));
    if let Ok(mut guard) = CLI_HOTKEY_OVERRIDES.lock() {
        *guard = overrides;
    }
    let hud_width = hud::WIDTH * hud_scale;
    let stored = load_positions(&args.project, args.data_dir.as_deref());
    if let Ok(mut saved) = PANEL_SCALE.lock() {
        *saved = hud_scale;
    }
    if let Some((_, panel_pos)) = stored {
        if let Ok(mut saved) = PANEL_POS.lock() {
            *saved = Some(panel_pos);
        }
    }
    let start = match stored {
        Some((hud, _panel)) => hud,
        None => args.position,
    };
    let max_hud_x = (vs_x + vs_w as i32 - hud_width.ceil() as i32).max(vs_x);
    let (_, hud_base_height) = hud_base_size(hud_theme, collapsed, exp_hud);
    let max_hud_y = (vs_y + vs_h as i32 - (hud_base_height * hud_scale).ceil() as i32).max(vs_y);
    let hud_x = start.0.clamp(vs_x, max_hud_x);
    let hud_y = start.1.clamp(vs_y, max_hud_y);
    let (init_w, init_h) = hud_base_size(hud_theme, collapsed, exp_hud);
    let init_size = (init_w * hud_scale, init_h * hud_scale);
    let mut app = App::new(spec(init_size))
        .window_options(
            WindowOptions::default()
                .transparent(true)
                .borderless(true)
                .always_on_top(true)
                .resizable(false)
                .position((hud_x, hud_y))
                // Оверлей не активируется: клики доставляются сразу и не
                // отбирают фокус у игры.
                .windows(|w| w.no_activate(true)),
        )
        // Меньшие блоки сабаллокатора GPU (4 МиБ вместо 4..8 МиБ по умолчанию):
        // меньше резерв под пул при том же наборе ресурсов.
        .gpu_memory_policy(rune::GpuMemoryPolicy::Manual {
            block_size: (4 * 1024 * 1024)..(4 * 1024 * 1024),
        });
    // Закрытие HUD завершает приложение (keep_running не ставим): скрытие
    // по горячей клавише/трею работает через hide(), а закрытие окна гасит процесс.
    // Горячие клавиши регистрируются в on_ready (register_shortcut) — их можно
    // менять в настройках без перезапуска.

    // Окна панели, FX, подсказки и логотипа создаются лениво (см. open_shared).
    logo_loop();
    let (fx_threshold, fx_duration, fx_intensity, fx_monitor, fx_card_scale, fx_card_x, fx_card_y) =
        load_fx_settings(&args.project, args.data_dir.as_deref());
    let supporters_thanks = load_supporters_thanks(&args.project, args.data_dir.as_deref());
    FX_MONITOR.store(fx_monitor, Ordering::Relaxed);
    let (_, _, fx_w, fx_h) = fx_monitor_rect(fx_monitor);
    let fx_w = fx_w.max(1) as u32;
    let fx_h = fx_h.max(1) as u32;
    let screen = (fx_w as f32, fx_h as f32);
    fx::set_screen(fx_w, fx_h);
    app.handle().update(move |s: &mut State, _| {
        s.fx.screen = screen;
    });
    app.handle().update(move |s: &mut State, _| {
        s.fx.configure(fx_threshold, fx_duration, fx_intensity);
        s.fx.set_thanks_enabled(supporters_thanks);
        s.fx.set_card_transform(fx_card_scale, fx_card_x, fx_card_y);
    });
    app.handle().update(move |s: &mut State, _| {
        s.pinned = pinned;
        s.collapsed = collapsed;
        s.theme = hud_theme;
        s.scale = hud_scale;
        s.exp_hud = exp_hud;
    });

    {
        let handle = app.handle();
        app = app.on_ready(move |window: &WindowHandle| {
            if let Ok(mut guard) = MAIN_WINDOW.lock() {
                *guard = Some(window.clone());
            }
            // Окно ещё не готово в on_ready — повторяем, когда оно появилось:
            // размер зависит от свёрнутости и масштаба.
            std::thread::spawn(move || {
                for delay in [250u64, 700, 1400] {
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                    set_hud_size(hud_theme, collapsed, hud_scale, exp_hud);
                }
            });
            if with_tray {
                install_tray(handle.clone());
                init_hotkeys(&handle, startup_hotkeys.clone());
            }
            if let Some(hwnd) = restore_focus {
                restore_foreground(hwnd);
            }
        });
    }
    if with_tray {
        crate::update::spawn_periodic(app.handle());
    }
    app
}

/// Возвращает фокус окну, которое было активным до запуска HUD.
/// Иначе HUD забирает фокус у игры: Rune не получает ввод в неактивном
/// окне, поэтому без начальной активации кнопки не работают.
#[cfg(windows)]
#[allow(unsafe_code)]
fn foreground_window() -> isize {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
}

#[cfg(not(windows))]
fn foreground_window() -> isize {
    0
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn restore_foreground(hwnd: isize) {
    if hwnd != 0 {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd as _);
        }
    }
}

#[cfg(not(windows))]
fn restore_foreground(_hwnd: isize) {}

/// Запуск движка: `python -u main.py --headless` или готовый `--engine-exe`.
fn spawn_engine(args: &Args) -> std::io::Result<Child> {
    let mut command = if let Some(exe) = &args.engine_exe {
        let mut command = Command::new(exe);
        if let Some(dir) = &args.data_dir {
            command.args(["--data-dir", dir]);
        }
        command
    } else {
        let mut command = Command::new(&args.python);
        command.args(["-u", "main.py", "--headless"]);
        if let Some(dir) = &args.data_dir {
            command.args(["--data-dir", dir]);
        }
        command
    };
    // Без отдельного окна консоли у движка.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
        .current_dir(&args.project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
}

/// Писатель для stdin движка в одном процессе: копит байты и шлёт строки в канал.
struct ChannelWriter {
    tx: mpsc::Sender<Vec<u8>>,
    buf: Vec<u8>,
}

impl Write for ChannelWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            if self.tx.send(line).is_err() {
                break;
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Читатель stdout движка в одном процессе: отдаёт байты строк из канала.
struct ChannelReader {
    rx: mpsc::Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.pos < self.buf.len() {
                let n = (self.buf.len() - self.pos).min(out.len());
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            match self.rx.recv() {
                Ok(chunk) => {
                    self.buf = chunk;
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }
    }
}

fn read_engine<R: Read + Send + 'static>(reader: R, handle: AppHandle<State>) {
    thread::spawn(move || {
        // Читаем байтами: движок может прислать неполную/битую строку,
        // и тогда одна ошибка декодирования не должна рвать канал.
        let mut reader = BufReader::new(reader);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf);
                    let Some(message) = protocol::parse(&line) else { continue };
                    handle.update(move |state, _| state.apply(message));
                }
                Err(err) => {
                    eprintln!("[ui] чтение stdout движка: {err}");
                    break;
                }
            }
        }
        eprintln!("[ui] stdout движка закрыт");
        // Движок закрыл stdout: больше сообщений не будет.
        handle.update(|state, _| {
            state.status = "движок остановлен".to_string();
            state.status_level = hud::Level::Error;
        });
    });
}

enum EngineBackend {
    Sidecar(Child),
    Rust {
        join: thread::JoinHandle<()>,
        reader: Option<Box<dyn Read + Send>>,
    },
}

fn use_rust_engine(args: &Args) -> bool {
    args.engine != "python" && args.engine_exe.is_none()
}

fn run_sidecar(args: Args) {
    let mut backend = if use_rust_engine(&args) {
        let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
        let project = args.project.clone();
        let data_dir = args.data_dir.clone();
        let join = thread::spawn(move || {
            if let Err(err) = engine::run_engine(&project, data_dir.as_deref(), cmd_rx, out_tx) {
                eprintln!("[ui] движок Rust: {err}");
            }
        });
        if let Ok(mut guard) = ENGINE.lock() {
            *guard = Some(Box::new(ChannelWriter { tx: cmd_tx, buf: Vec::new() }));
        }
        EngineBackend::Rust {
            join,
            reader: Some(Box::new(ChannelReader { rx: out_rx, buf: Vec::new(), pos: 0 })),
        }
    } else {
        let mut child = match spawn_engine(&args) {
            Ok(child) => child,
            Err(err) => {
                eprintln!("не удалось запустить движок: {err}");
                eprintln!("подсказка: укажите --python путь к python.exe и --project каталог LootTrack");
                std::process::exit(3);
            }
        };
        if let Some(stdin) = child.stdin.take() {
            if let Ok(mut guard) = ENGINE.lock() {
                *guard = Some(Box::new(stdin) as Box<dyn Write + Send>);
            }
        }
        EngineBackend::Sidecar(child)
    };

    let previous = foreground_window();
    let data_dir = args.data_dir.clone().unwrap_or_else(|| args.project.clone());
    if let Ok(mut guard) = PATHS.lock() {
        *guard = Some((args.project.clone(), data_dir.clone()));
    }
    // Внешние эффекты дропа и supporters.json ищем и в --data-dir.
    fx::set_data_dir(Path::new(&data_dir));
    supporters::set_data_dir(Path::new(&data_dir));
    item_icons::set_data_dir(Path::new(&data_dir));
    let app = build_app(&args, true, Some(previous));
    let handle = app.handle();
    // Штатный выход: Rune должен вернуть управление из app.run(), чтобы
    // дождаться остановки движка (сохранение сессии) и убрать трей.
    rune::orderly_exit();
    if let Ok(mut guard) = HANDLE.lock() {
        *guard = Some(handle.clone());
    }
    // Старые временные файлы обновления убираем после старта (не мешая updater).
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(5));
        crate::update::cleanup_temp();
    });
    // Проверяем области при старте: если их нет, панель откроет мастер.
    handle.update(|s: &mut State, _| {
        panel::request(s, "get_settings", None);
        panel::request(s, "get_regions", None);
    });
    match &mut backend {
        EngineBackend::Sidecar(child) => {
            if let Some(stdout) = child.stdout.take() {
                read_engine(stdout, handle.clone());
            }
        }
        EngineBackend::Rust { reader, .. } => {
            if let Some(reader) = reader.take() {
                read_engine(reader, handle.clone());
            }
        }
    }
    fx_loop(handle.clone());
    position_loop();
    if args.fx_test {
        let demo = handle.clone();
        std::thread::spawn(move || {
            let kinds = ["cards", "coins", "rings"];
            let mut i = 0usize;
            loop {
                let kind = kinds[i % kinds.len()];
                let name = format!("Тестовый дроп {}", i + 1);
                let (tx, rx) = std::sync::mpsc::channel();
                demo.update(move |s: &mut State, _| {
                    let ms = s.fx.trigger_preview(&name, 1_600_000, kind);
                    let _ = tx.send(ms);
                });
                let ms = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(0);
                if ms > 0 {
                    show_fx(ms);
                    // 3 дропа в секунду — стресс-режим частых вспышек.
                    std::thread::sleep(std::time::Duration::from_millis(330));
                } else {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                i += 1;
            }
        });
    }

    app.run();

    // Сначала убираем иконку из трея, не дожидаясь остановки движка.
    if let Ok(mut guard) = TRAY.lock() {
        drop(guard.take());
    }
    // Закрываем stdin: движок увидит EOF, штатно остановится и сохранит
    // сессию. Раньше здесь был kill сразу после команды save — гонка,
    // из-за которой последние дропы могли не попасть в файл.
    if let Ok(mut guard) = ENGINE.lock() {
        guard.take();
    }
    match backend {
        EngineBackend::Sidecar(mut child) => {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut finished = false;
            loop {
                match child.try_wait() {
                    Ok(Some(_status)) => {
                        finished = true;
                        break;
                    }
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    _other => break,
                }
            }
            if !finished {
                // Дочерний движок не завершился сам: гасим его дерево процессов.
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let _ = Command::new("taskkill")
                        .args(["/PID", &child.id().to_string(), "/T", "/F"])
                        .creation_flags(0x0800_0000)
                        .output();
                }
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        EngineBackend::Rust { join, .. } => {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !join.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if join.is_finished() {
                let _ = join.join();
            }
        }
    }
    write_last_positions(&args.project, args.data_dir.as_deref());
}

/// Захватывает именованный мьютекс единственного экземпляра LootTrack.
/// false — экземпляр уже запущен (нужно показать его HUD и выйти).
#[cfg(windows)]
#[allow(unsafe_code)]
fn acquire_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "Local\\LootTrack_SingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if handle.is_null() {
        return true;
    }
    if already {
        unsafe { CloseHandle(handle) };
        return false;
    }
    if let Ok(mut guard) = INSTANCE_MUTEX.lock() {
        *guard = Some(handle as usize);
    }
    true
}

#[cfg(not(windows))]
fn acquire_single_instance() -> bool {
    true
}

/// Показывает HUD уже запущенного экземпляра (если он был скрыт в трее).
#[cfg(windows)]
#[allow(unsafe_code)]
fn show_existing_instance() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_SHOW};
    let wide: Vec<u16> = "LootTrack".encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn show_existing_instance() {}

fn main() {
    let raw_args: Vec<String> = std::env::args().collect();
    // Режим временного updater-процесса (копия exe, запущенная после скачивания).
    if raw_args.iter().any(|a| a == "--apply-update") {
        std::process::exit(update::run_apply_update(&raw_args));
    }
    let args = Args::parse();
    if headless_requested() {
        // Рендер в PNG/дерево: движок не запускаем, показываем пустое состояние.
        build_app(&args, false, None).run();
        return;
    }
    if !acquire_single_instance() {
        show_existing_instance();
        return;
    }
    // Старый экземпляр без мьютекса (например, прошлая сборка в трее): не
    // запускаем второй движок и звук, показываем существующий HUD.
    if find_hwnd("LootTrack").is_some() {
        show_existing_instance();
        return;
    }
    run_sidecar(args);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> Args {
        Args {
            python: "python".to_string(),
            engine_exe: None,
            engine: "rust".to_string(),
            project: ".".to_string(),
            position: (34, 484),
            pause_key: "F9".to_string(),
            pause_key_explicit: false,
            toggle_key: "F10".to_string(),
            toggle_key_explicit: false,
            panel_key: "F11".to_string(),
            panel_key_explicit: false,
            data_dir: None,
            fx_test: false,
        }
    }

    #[test]
    fn portable_defaults_fill_engine_and_dirs() {
        let mut a = args();
        let dir = Path::new(r"C:\LootTrack");
        let changed = apply_portable_defaults(&mut a, Some(dir), true, true, false, false, false);
        assert!(changed);
        assert_eq!(a.project, r"C:\LootTrack");
        assert_eq!(a.data_dir.as_deref(), Some(r"C:\LootTrack"));
        assert_eq!(
            a.engine_exe.as_deref(),
            Some(r"C:\LootTrack\engine\LootTrackEngine.exe")
        );
    }

    #[test]
    fn portable_without_engine_folder_uses_single_process() {
        let mut a = args();
        let dir = Path::new(r"C:\LootTrack");
        let changed = apply_portable_defaults(&mut a, Some(dir), true, false, false, false, false);
        assert!(changed);
        assert_eq!(a.project, r"C:\LootTrack");
        assert_eq!(a.data_dir.as_deref(), Some(r"C:\LootTrack"));
        assert!(a.engine_exe.is_none());
        assert!(use_rust_engine(&a));
    }

    #[test]
    fn hotkey_flags_cli_overrides_and_settings_load() {
        let parsed = parse_argv(
            [
                "--pause-key".to_string(),
                "ctrl+alt+p".to_string(),
                "--toggle-key".to_string(),
                "F8".to_string(),
            ]
            .into_iter(),
        );
        assert!(parsed.args.pause_key_explicit);
        assert_eq!(parsed.args.pause_key, "ctrl+alt+p");
        assert!(parsed.args.toggle_key_explicit);
        assert!(!parsed.args.panel_key_explicit);
        let overrides = cli_hotkey_overrides(&parsed.args);
        assert_eq!(overrides[0].as_deref(), Some("ctrl+alt+p"));
        assert_eq!(overrides[1].as_deref(), Some("f8"));
        assert_eq!(overrides[2], None);
        let merged = with_overrides(hotkeys::Hotkeys::default(), &overrides);
        assert_eq!(merged.pause, "ctrl+alt+p");
        assert_eq!(merged.toggle, "f8");
        assert_eq!(merged.panel, "f11");
        // Невалидный CLI-флаг игнорируется (остаётся значение из настроек).
        let bad = parse_argv(["--panel-key".to_string(), "a".to_string()].into_iter());
        assert_eq!(cli_hotkey_overrides(&bad.args)[2], None);

        // Явный флаг, дублирующий другое действие, отбрасывается; остальные применяются.
        let stored = hotkeys::Hotkeys::default();
        let (accepted, resolved) = resolve_cli_overrides(
            &stored,
            [Some("f10".to_string()), Some("ctrl+alt+h".to_string()), None],
        );
        assert_eq!(accepted[0], None, "pause=f10 конфликтует с toggle=f10");
        assert_eq!(accepted[1].as_deref(), Some("ctrl+alt+h"));
        assert_eq!(resolved.pause, "f9");
        assert_eq!(resolved.toggle, "ctrl+alt+h");
        assert_eq!(resolved.panel, "f11");
        let (accepted2, resolved2) = resolve_cli_overrides(
            &stored,
            [Some("ctrl+alt+p".to_string()), Some("ctrl+alt+p".to_string()), None],
        );
        assert_eq!(accepted2[0].as_deref(), Some("ctrl+alt+p"));
        assert_eq!(accepted2[1], None, "дубликат между флагами");
        assert_eq!(resolved2.toggle, "f10");

        let nan = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_hotkeys_test_{}_{}",
            std::process::id(),
            nan
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir_s = dir.to_string_lossy().to_string();
        assert_eq!(load_hotkeys(&dir_s, None), hotkeys::Hotkeys::default());
        std::fs::write(
            dir.join("settings.json"),
            r#"{"hotkeys":{"pause":"ctrl+alt+p","toggle":"f8","panel":"ctrl+shift+h"}}"#,
        )
        .unwrap();
        let loaded = load_hotkeys(&dir_s, None);
        assert_eq!(loaded.pause, "ctrl+alt+p");
        assert_eq!(loaded.toggle, "f8");
        assert_eq!(loaded.panel, "ctrl+shift+h");
        std::fs::write(dir.join("settings.json"), "не json").unwrap();
        assert_eq!(load_hotkeys(&dir_s, None), hotkeys::Hotkeys::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn portable_defaults_respect_explicit_args_and_missing_engine() {
        let mut a = args();
        a.project = r"D:\data".to_string();
        a.data_dir = Some(r"D:\data".to_string());
        let changed = apply_portable_defaults(
            &mut a,
            Some(Path::new(r"C:\LootTrack")),
            true,
            true,
            false,
            true,
            true,
        );
        assert!(changed);
        assert_eq!(a.project, r"D:\data");
        assert_eq!(a.data_dir.as_deref(), Some(r"D:\data"));
        assert_eq!(
            a.engine_exe.as_deref(),
            Some(r"C:\LootTrack\engine\LootTrackEngine.exe")
        );

        let mut b = args();
        let changed = apply_portable_defaults(
            &mut b,
            Some(Path::new(r"C:\dev\ui-rune\target\release")),
            false,
            false,
            false,
            false,
            false,
        );
        assert!(!changed);
        assert_eq!(b.project, ".");
        assert!(b.engine_exe.is_none());
        assert!(b.data_dir.is_none());
    }

    #[test]
    fn channel_bridge_roundtrip() {
        let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
        let mut w = ChannelWriter { tx: cmd_tx, buf: Vec::new() };
        w.write_all(b"{\"a\":1}\n{\"b\":2}\n").unwrap();
        assert_eq!(cmd_rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap(), b"{\"a\":1}\n".to_vec());
        assert_eq!(cmd_rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap(), b"{\"b\":2}\n".to_vec());
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
        out_tx.send(b"line1\n".to_vec()).unwrap();
        drop(out_tx);
        let mut r = ChannelReader { rx: out_rx, buf: Vec::new(), pos: 0 };
        let mut s = String::new();
        r.read_to_string(&mut s).unwrap();
        assert_eq!(s, "line1\n");
    }

    #[test]
    fn rust_engine_bridge_processes_commands() {
        let nan = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("loottrack_bridge_test_{}_{}", std::process::id(), nan));
        std::fs::create_dir_all(&dir).unwrap();
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_string_lossy().to_string();
        let data = dir.to_string_lossy().to_string();
        let (cmd_tx, cmd_rx) = mpsc::channel::<Vec<u8>>();
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
        let data2 = data.clone();
        let join = thread::spawn(move || engine::run_engine(&project, Some(&data2), cmd_rx, out_tx));
        let mut writer = ChannelWriter { tx: cmd_tx, buf: Vec::new() };
        writer
            .write_all(b"{\"t\":\"cmd\",\"v\":2,\"name\":\"get_settings\",\"id\":11}\n")
            .unwrap();
        let mut reader = BufReader::new(ChannelReader { rx: out_rx, buf: Vec::new(), pos: 0 });
        let mut line = String::new();
        let mut got = false;
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(20) {
            line.clear();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                if v.get("t").and_then(|t| t.as_str()) == Some("result") && v.get("id") == Some(&json!(11)) {
                    assert_eq!(v["ok"], true);
                    assert_eq!(v["data"]["no_sound"], "Без звука");
                    got = true;
                    break;
                }
            }
        }
        assert!(got, "ответ на get_settings не получен через ChannelReader");
        drop(writer);
        let res = join.join().unwrap();
        assert!(res.is_ok(), "run_engine: {:?}", res);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn engine_mode_selection() {
        let a = parse_argv(["--engine=python".to_string()].into_iter()).args;
        assert_eq!(a.engine, "python");
        assert!(!use_rust_engine(&a));
        let b = parse_argv(["--engine".to_string(), "python".to_string()].into_iter()).args;
        assert_eq!(b.engine, "python");
        assert!(!use_rust_engine(&b));
        let c = parse_argv(["--engine=rust".to_string()].into_iter()).args;
        assert!(use_rust_engine(&c));
        let mut d = args();
        assert!(use_rust_engine(&d));
        d.engine = "python".to_string();
        assert!(!use_rust_engine(&d));
        d.engine = "rust".to_string();
        d.engine_exe = Some("fake.cmd".to_string());
        assert!(!use_rust_engine(&d));
    }

    #[test]
    fn load_exp_hud_reads_three_modes() {
        let nan = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("loottrack_exp_hud_test_{}_{}", std::process::id(), nan));
        std::fs::create_dir_all(&dir).unwrap();
        let dir_s = dir.to_string_lossy().to_string();
        // Нет settings.json — показываем (дефолт).
        assert!(load_exp_hud(&dir_s, None));
        let write = |text: &str| {
            std::fs::write(dir.join("settings.json"), text).unwrap();
        };
        write(r#"{"engine":{"exp_enabled":true,"exp_hud":true}}"#);
        assert!(load_exp_hud(&dir_s, None));
        write(r#"{"engine":{"exp_enabled":true,"exp_hud":false}}"#);
        assert!(!load_exp_hud(&dir_s, None), "скрыть из худа");
        write(r#"{"engine":{"exp_enabled":false,"exp_hud":false}}"#);
        assert!(!load_exp_hud(&dir_s, None), "полностью выключено");
        write(r#"{"engine":{"exp_enabled":false}}"#);
        assert!(!load_exp_hud(&dir_s, None), "старый конфиг без exp_hud");
        write(r#"{"engine":{"exp_enabled":false,"exp_hud":true}}"#);
        assert!(!load_exp_hud(&dir_s, None), "выключенный учёт скрывает HUD");
        write(r#"{"engine":{}}"#);
        assert!(load_exp_hud(&dir_s, None));
        write("не json");
        assert!(load_exp_hud(&dir_s, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hud_base_size_is_vertical_only() {
        let g = theme::Theme::Glass;
        let r = theme::Theme::Royal;
        assert_eq!(hud_base_size(g, false, false), (hud::WIDTH, hud::HEIGHT));
        assert_eq!(hud_base_size(g, true, false), (hud::COMPACT_WIDTH, hud::COMPACT_HEIGHT));
        assert_eq!(hud_base_size(g, false, false), (360.0, 570.0));
        assert_eq!(hud_base_size(g, true, false), (88.0, 402.0));
        assert_eq!(hud_base_size(g, false, true), (360.0, 640.0));
        assert_eq!(hud_base_size(g, true, true), (88.0, 466.0));
        // Royal Quest compact сохраняет свои 88×446 / 88×510 (фон 88×446/510).
        assert_eq!(hud_base_size(r, false, false), (360.0, 570.0));
        assert_eq!(hud_base_size(r, true, false), (88.0, 446.0));
        assert_eq!(hud_base_size(r, true, true), (88.0, 510.0));
        assert_eq!(hud::compact_size(r, false), (88.0, 446.0));
        assert_eq!(hud::compact_size(g, true), (88.0, 466.0));
    }

    #[test]
    fn settings_scene_tabs_and_advanced_scene_registered() {
        let mut s = State::default();
        settings_scene(&mut s);
        assert!(s.panel_preview);
        assert_eq!(s.panel.section, panel::Section::Settings);
        assert_eq!(s.panel.settings_tab, panel::SettingsTab::General);
        settings_advanced_scene(&mut s);
        assert_eq!(s.panel.settings_tab, panel::SettingsTab::Capture);
        assert_eq!(s.panel.cfg_volume.text, "80");
        assert_eq!(s.panel.cfg_fx_threshold.text, "5000");
        // Сцены профилей и слотов.
        profiles_scene(&mut s);
        assert!(s.panel.profiles_open);
        assert_eq!(s.panel.profiles.len(), 3);
        assert_eq!(s.panel.profiles_active_name, "Феникс");
        assert_eq!(s.panel.profiles[1].name, "Gelius");
        prices_slots_scene(&mut s);
        assert_eq!(s.panel.section, panel::Section::Prices);
        assert_eq!(s.panel.price_slots, 2);
        assert!(s.panel.price_rows.iter().any(|(n, p)| n == "Видящий истину (2 слота)" && *p == 4_200));
        unknown_slots_scene(&mut s);
        assert_eq!(s.panel.section, panel::Section::Unknown);
        assert_eq!(s.panel.unknown_slots, 2);
        assert_eq!(s.panel.unknown_target.text, "Видящий истину");
        let scenes = spec((panel::WIDTH, panel::HEIGHT)).scenes;
        for name in [
            "settings",
            "settings-advanced",
            "info-section",
            "first-run",
            "first-run-regions",
            "first-run-ocr",
            "first-run-done",
            "analytics-location-picker",
            "profiles",
            "prices-slots",
            "unknown-slots",
        ] {
            assert!(scenes.iter().any(|(scene, _)| *scene == name), "нет сцены {name}");
        }
        info_section_scene(&mut s);
        assert!(s.panel_preview);
        assert_eq!(s.panel.section, panel::Section::Info);
        first_run_scene(&mut s);
        assert_eq!(s.panel.wizard_step, 1);
        first_run_regions_scene(&mut s);
        assert_eq!(s.panel.wizard_step, 2);
        assert!(s.panel.has_chat && s.panel.has_location);
        first_run_ocr_scene(&mut s);
        assert_eq!(s.panel.wizard_step, 3);
        assert!(s.panel.check_done);
        first_run_done_scene(&mut s);
        assert_eq!(s.panel.wizard_step, 4);
    }

    #[test]
    fn info_scene_is_registered_and_shows_info_window() {
        let mut s = State::default();
        info_scene(&mut s);
        assert!(s.info_preview);
        assert!(!s.panel_preview);
        assert_eq!((info::WIDTH, info::HEIGHT), (560.0, 640.0));
        assert_eq!(info::WINDOW_TITLE, "LootTrack — о программе");
        let scenes = spec((info::WIDTH, info::HEIGHT)).scenes;
        assert!(scenes.iter().any(|(scene, _)| *scene == "info"), "нет сцены info");
    }

    #[test]
    fn app_icon_png_and_tray_icon_are_ready() {
        assert_eq!(&APP_ICON_PNG[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(crate::assets::royal_logo().size(), (128, 128));
        let _ = tray_icon();
        assert!(
            rune::set_app_icon(APP_ICON_PNG.to_vec()).is_ok(),
            "PNG иконки приложения должен декодироваться Rune"
        );
    }
}
===== END FILE: ui-rune/src/main.rs =====


===== FILE: ui-rune/src/hud.rs (2026 lines, 82999 bytes) =====
﻿//! Внешний вид HUD: темп в час, золото, трофеи и кнопки разделов.

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use rune::tok::TextStyle;
use rune::{Color, Cx, El, IconSource, OwnedIcon, Tx, col, el, icon, row, text, TextEdit};

use crate::panel::Section;
use crate::protocol::Stats;
use crate::theme::{self, Theme};

pub const WIDTH: f32 = 360.0;
pub const HEIGHT: f32 = 570.0;
/// Высота обычного HUD при включённых строках «ОПЫТ» и «ОПЫТ В ЧАС».
pub const EXP_HEIGHT: f32 = 640.0;
/// Компактный вертикальный режим: узкая вертикальная полоса (внешний размер окна).
pub const COMPACT_WIDTH: f32 = 88.0;
/// Компактный Glass без строки статуса «ONLINE» и с ровной сеткой кнопок 3×2
/// (расчётная высота содержимого 401 px + 1 px запаса).
pub const COMPACT_HEIGHT: f32 = 402.0;
/// Высота компактного HUD при включённых строках опыта (465 px + 1 px запаса).
pub const COMPACT_EXP_HEIGHT: f32 = 466.0;
/// Компактный Royal Quest: свой фон `royal_frame_compact_vertical` 88×446/510 —
/// размеры окна остаются прежними.
pub const ROYAL_COMPACT_HEIGHT: f32 = 446.0;
pub const ROYAL_COMPACT_EXP_HEIGHT: f32 = 510.0;

/// Размер компактного окна HUD с учётом темы: у Glass — 402/466 (без «ONLINE»),
/// у Royal Quest — 446/510 (под его фоновый PNG).
pub fn compact_size(theme: Theme, exp_hud: bool) -> (f32, f32) {
    match (theme, exp_hud) {
        (Theme::Royal, true) => (COMPACT_WIDTH, ROYAL_COMPACT_EXP_HEIGHT),
        (Theme::Royal, false) => (COMPACT_WIDTH, ROYAL_COMPACT_HEIGHT),
        (_, true) => (COMPACT_WIDTH, COMPACT_EXP_HEIGHT),
        (_, false) => (COMPACT_WIDTH, COMPACT_HEIGHT),
    }
}

const BG: Color = Color { r: 0.05, g: 0.055, b: 0.07, a: 0.62 };
const CARD: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };
const TEXT: Color = Color { r: 0.96, g: 0.96, b: 0.97, a: 1.0 };
const DIM: Color = Color { r: 0.62, g: 0.62, b: 0.65, a: 1.0 };
const GOLD: Color = Color { r: 0.91, g: 0.76, b: 0.35, a: 1.0 };
const OK: Color = Color { r: 0.37, g: 0.82, b: 0.54, a: 1.0 };
const WARN: Color = Color { r: 0.88, g: 0.64, b: 0.23, a: 1.0 };
const DANGER: Color = Color { r: 0.86, g: 0.36, b: 0.36, a: 1.0 };

const TITLE: TextStyle = TextStyle::new(11.0, 700.0).tracking(0.4);
const LABEL: TextStyle = TextStyle::new(9.5, 600.0).tracking(0.3);
const HERO: TextStyle = TextStyle::new(36.0, 700.0)
    .tracking(-0.6)
    .features("'tnum' 1");
const TINY: TextStyle = TextStyle::new(9.0, 600.0);
const SECTION: TextStyle = TextStyle::new(10.5, 600.0);
const BODY: TextStyle = TextStyle::new(12.0, 500.0);
const VALUE: TextStyle = TextStyle::new(15.0, 600.0).features("'tnum' 1");
const STAT_VALUE: TextStyle = TextStyle::new(17.0, 600.0).features("'tnum' 1");
const COMPACT: TextStyle = TextStyle::new(20.0, 700.0).features("'tnum' 1");

fn level_color(level: Level, theme: Theme) -> Color {
    match level {
        Level::Info => c_dim(theme),
        Level::Warn => c_warn(theme),
        Level::Error => c_danger(theme),
        Level::Ok => c_ok(theme),
    }
}

fn c_text(_theme: Theme) -> Color {
    TEXT
}
fn c_dim(_theme: Theme) -> Color {
    DIM
}
fn c_gold(_theme: Theme) -> Color {
    GOLD
}
fn c_ok(_theme: Theme) -> Color {
    OK
}
fn c_warn(_theme: Theme) -> Color {
    WARN
}
fn c_danger(_theme: Theme) -> Color {
    DANGER
}
fn c_hover(_theme: Theme) -> Color {
    BTN_HOVER
}
/// Стилизует плитку/карточку в стиле «Стекло».
fn plate_style(el: El, _theme: Theme) -> El {
    el.fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
    Ok,
}

impl Level {
    fn color(self) -> Color {
        match self {
            Level::Info => DIM,
            Level::Warn => WARN,
            Level::Error => DANGER,
            Level::Ok => OK,
        }
    }
}

/// Лимит очереди анимаций дропа: при переполнении новый дроп перебивает текущую.
pub const FX_QUEUE_LIMIT: usize = 20;

/// Отложенная анимация дропа (очередь HUD, независимая от очереди звуков движка).
#[derive(Clone, Debug, PartialEq)]
pub struct DropFx {
    pub name: String,
    pub total: i64,
    pub kind: String,
    /// Категория предмета из движка (Карта/Трофей/Экипировка/…); пусто — неизвестна.
    pub category: String,
    /// Ники для плашек «Спасибо, <ник>!» (до 3, циклическая ротация).
    pub thanks: Vec<String>,
}

pub struct State {
    pub stats: Stats,
    pub status: String,
    pub status_level: Level,
    pub notice: String,
    pub drops: Vec<(String, i64)>,
    /// Очередь анимаций дропа (FIFO, без схлопывания одинаковых, лимит 20).
    pub fx_queue: VecDeque<DropFx>,
    /// Следующий индекс ника в циклической ротации «Спасибо, <ник>!».
    pub supporters_next: usize,
    /// До какого момента проигрывается текущая анимация (для очереди).
    pub fx_until: Option<Instant>,
    /// Позиция HUD закреплена (замок в шапке).
    pub pinned: bool,
    /// HUD свёрнут в компактную строку.
    pub collapsed: bool,
    /// Полноэкранный эффект дорогого дропа.
    pub fx: crate::fx::FxState,
    /// Тема оформления: стекло или Royal Quest.
    pub theme: Theme,
    /// Масштаб интерфейса HUD и панели: 0.5–1.5 с шагом 0.1.
    pub scale: f32,
    /// Текст подсказки, показанной при наведении на кнопку HUD.
    pub tip: String,
    /// Модалка «сохранить сессию и начать новую» прямо на HUD.
    pub confirm_reset: bool,
    /// Показывать ли строки опыта на HUD (`exp_hud` из `stats`; это
    /// `engine.exp_enabled && engine.exp_hud`). Учёт опыта идёт отдельно.
    pub exp_hud: bool,
    /// Состояние панели: общее с HUD, потому что второй окно рендерит тот же
    /// снимок (неизвестные) и те же ответы команд.
    pub panel: crate::panel::PanelState,
    /// Headless-сцены панели: главное окно рисует `panel::view` вместо HUD.
    /// В живом приложении всегда false.
    pub panel_preview: bool,
    /// Headless-сцена «О программе»: главное окно рисует `info::view`.
    /// В живом приложении всегда false.
    pub info_preview: bool,
    /// Состояние вкладки «Аналитика» (встроенной в единое окно панели).
    pub analytics_win: crate::analytics_window::AnalyticsWindowState,
    /// Состояние системы обновлений (версия, доступное обновление, прогресс).
    pub update: crate::update::UpdateState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            stats: Stats::default(),
            status: "запускаю…".to_string(),
            status_level: Level::Info,
            notice: String::new(),
            drops: Vec::new(),
            fx_queue: VecDeque::new(),
            supporters_next: 0,
            fx_until: None,
            pinned: false,
            collapsed: false,
            fx: crate::fx::FxState::default(),
            theme: Theme::Glass,
            scale: 1.0,
            tip: String::new(),
            confirm_reset: false,
            // Безопасный дефолт до настроек/stats: старый движок без поля
            // `exp_hud` не должен раздувать HUD до высоты с опытом.
            exp_hud: false,
            panel: {
                let mut p = crate::panel::PanelState::default();
                // По умолчанию ники поддержки при ценном дропе показываются.
                p.cfg_supporters_thanks = true;
                p
            },
            panel_preview: false,
            info_preview: false,
            analytics_win: crate::analytics_window::AnalyticsWindowState::default(),
            update: crate::update::UpdateState::default(),
        }
    }
}

/// Показывать ли строки опыта на HUD по настройкам движка:
/// `exp_enabled && exp_hud` (оба по умолчанию true). `None` — в настройках
/// нет ни одного из ключей, состояние не меняем.
fn exp_hud_from_engine(engine: &serde_json::Value) -> Option<bool> {
    let enabled = engine.get("exp_enabled").and_then(|v| v.as_bool());
    let hud = engine.get("exp_hud").and_then(|v| v.as_bool());
    if enabled.is_none() && hud.is_none() {
        return None;
    }
    Some(enabled.unwrap_or(true) && hud.unwrap_or(true))
}

impl State {
    /// Идёт ли сейчас анимация дропа (её окно/время ещё не закончились).
    fn fx_active_now(&self) -> bool {
        self.fx_until.is_some_and(|until| Instant::now() < until)
    }

    /// Кладёт анимацию дропа в очередь (FIFO). Если анимация сейчас не идёт и
    /// очередь пуста — запускает сразу; при переполнении очереди (20) новый дроп
    /// перебивает текущую. Дропы ниже «Порога эффекта» в очередь не попадают.
    /// Следующие ники поддержавших (циклически по списку supporters.json, до `max`).
    fn next_supporters(&mut self, max: usize) -> Vec<String> {
        let list = crate::supporters::list();
        if list.is_empty() || max == 0 {
            return Vec::new();
        }
        let count = max.min(list.len());
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let idx = self.supporters_next % list.len();
            self.supporters_next = self.supporters_next.wrapping_add(1);
            out.push(list[idx].clone());
        }
        out
    }

    fn enqueue_drop_fx(&mut self, name: &str, total: i64, kind: &str, category: &str, thanks: Vec<String>) {
        if total < self.fx.threshold {
            return;
        }
        // Если идёт анимация или в очереди уже есть ожидающие (граница кадров
        // fx_loop) — новый дроп встаёт в конец очереди, а не обгоняет её.
        let busy = self.fx_active_now() || !self.fx_queue.is_empty();
        if busy {
            if self.fx_queue.len() >= FX_QUEUE_LIMIT {
                self.fx_queue.clear();
                // Переполнение: старые надписи «Спасибо» гаснут вместе с очередью.
                for b in self.fx.bursts.iter_mut() {
                    b.thanks.clear();
                }
                self.start_drop_fx(name, total, kind, category, &thanks, true);
            } else {
                self.fx_queue.push_back(DropFx {
                    name: name.to_string(),
                    total,
                    kind: kind.to_string(),
                    category: category.to_string(),
                    thanks,
                });
            }
        } else {
            self.start_drop_fx(name, total, kind, category, &thanks, false);
        }
    }

    fn start_drop_fx(&mut self, name: &str, total: i64, kind: &str, category: &str, thanks: &[String], replace: bool) {
        let cat = if category.trim().is_empty() { None } else { Some(category) };
        let empty: Vec<String> = Vec::new();
        let thanks = if self.fx.thanks_enabled { thanks } else { empty.as_slice() };
        if self.fx.trigger_with_category_thanks(name, total, kind, cat, thanks) {
            let ms = self.fx.active_ms.max(500);
            self.fx_until = Some(Instant::now() + Duration::from_millis(ms));
            if replace {
                crate::show_fx_replace(ms);
            } else {
                crate::show_fx(ms);
            }
        }
    }

    /// Запускает следующую анимацию из очереди (вызывается из fx_loop по
    /// окончании текущей). Возвращает её длительность в мс, если запустилась.
    pub fn start_next_queued_fx(&mut self) -> Option<u64> {
        while let Some(next) = self.fx_queue.pop_front() {
            let cat = if next.category.trim().is_empty() { None } else { Some(next.category.as_str()) };
            let empty: Vec<String> = Vec::new();
            let thanks = if self.fx.thanks_enabled { next.thanks.as_slice() } else { empty.as_slice() };
            if self.fx.trigger_with_category_thanks(&next.name, next.total, &next.kind, cat, thanks) {
                let ms = self.fx.active_ms.max(500);
                self.fx_until = Some(Instant::now() + Duration::from_millis(ms));
                return Some(ms);
            }
        }
        self.fx_until = None;
        None
    }

    pub fn apply(&mut self, message: crate::protocol::Message) {
        use crate::protocol::Message;
        match message {
            Message::Stats(s) => {
                self.stats = s;
                let exp_hud = self.stats.exp_hud;
                if exp_hud != self.exp_hud {
                    self.exp_hud = exp_hud;
                    crate::set_hud_size(self.theme, self.collapsed, self.scale, self.exp_hud);
                }
                // Открытая вкладка «Текущая сессия» (живая) обновляется на каждом
                // новом снимке; просмотр сохранённой сессии не перезаписываем.
                if self
                    .panel
                    .session_view
                    .as_ref()
                    .is_some_and(|view| view.current)
                {
                    self.panel.session_view =
                        Some(crate::panel::SessionDetail::from_stats(&self.stats));
                }
                self.status = if self.stats.paused {
                    "пауза".to_string()
                } else if self.stats.window_found {
                    "игра на связи".to_string()
                } else {
                    "игра не найдена".to_string()
                };
                self.status_level = if self.stats.paused {
                    Level::Warn
                } else if self.stats.window_found {
                    Level::Ok
                } else {
                    Level::Warn
                };
            }
            Message::Window { found, .. } => {
                self.stats.window_found = found;
                if found {
                    self.status = "игра на связи".to_string();
                    self.status_level = Level::Ok;
                } else {
                    self.status = "игра не найдена".to_string();
                    self.status_level = Level::Warn;
                }
            }
            Message::Notice { text, level } => {
                self.status_level = match level.as_str() {
                    "error" => Level::Error,
                    "warn" => Level::Warn,
                    "ok" => Level::Ok,
                    _ => Level::Info,
                };
                self.notice = text;
            }
            Message::Drop { name, total, animation, category, .. } => {
                self.drops.push((name.clone(), total));
                if self.drops.len() > 3 {
                    self.drops.remove(0);
                }
                let kind = animation.to_ascii_lowercase();
                if total >= self.fx.threshold && !kind.is_empty() && kind != "none" {
                    let thanks = if self.fx.thanks_enabled { self.next_supporters(3) } else { Vec::new() };
                    self.enqueue_drop_fx(&name, total, &kind, &category, thanks);
                }
            }
            Message::SessionSaved(file) => {
                self.status = format!("сессия сохранена: {file}");
                self.status_level = Level::Info;
            }
            Message::Result { id, ok, data, error } => {
                // Имя pending-команды нужно до apply_result (он удаляет запись из pending):
                // горячие клавиши применяем только после set_settings/reset_settings.
                let pending_cmd = self
                    .panel
                    .pending
                    .iter()
                    .find(|(pid, _)| *pid == id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default();
                self.panel.apply_result(id, ok, &data, &error);
                crate::analytics_window::apply_result(self, id, ok, &data, &error);
                // Встроенная аналитика перечитывается после удаления сессии,
                // очистки истории или смены профиля.
                if self.panel.analytics_stale {
                    self.panel.analytics_stale = false;
                    crate::analytics_window::request_refresh(self);
                }
                if ok {
                    let mut resized = false;
                    if let Some(scale) = data
                        .get("settings")
                        .and_then(|s| s.get("hud"))
                        .and_then(|h| h.get("scale"))
                        .and_then(|v| v.as_f64())
                    {
                        let next = clamp_scale(scale as f32);
                        if (next - self.scale).abs() > 0.001 {
                            self.scale = next;
                            crate::set_panel_scale(next);
                            resized = true;
                        }
                    }
                    if let Some(engine) = data
                        .get("settings")
                        .and_then(|s| s.get("engine"))
                    {
                        if let Some(next) = exp_hud_from_engine(engine) {
                            if next != self.exp_hud {
                                self.exp_hud = next;
                                resized = true;
                            }
                        }
                    }
                    if resized {
                        crate::set_hud_size(self.theme, self.collapsed, self.scale, self.exp_hud);
                    }
                    // Новые горячие клавиши применяются сразу после сохранения/сброса
                    // настроек (без перезапуска). В тестах/без окна — no-op.
                    if matches!(pending_cmd.as_str(), "set_settings" | "reset_settings") {
                        if let Some(settings) = data.get("settings") {
                            if let Err(err) = crate::apply_hotkeys_settings(settings) {
                                self.panel.error = format!("горячие клавиши: {err}");
                                self.panel.status.clear();
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Масштаб интерфейса: 50–150%, шаг 10%.
pub fn clamp_scale(value: f32) -> f32 {
    if !value.is_finite() {
        return 1.0;
    }
    ((value * 10.0).round() / 10.0).clamp(0.5, 1.5)
}

/// 1284500 → «1 284 500» (пробелы как разделители тысяч).
pub fn money(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// Короткая запись для HUD: 999, 1к, 3.6к, 66к, 177к, 1.3кк, 2кк.
pub fn money_short(value: i64) -> String {
    let abs = value.abs();
    if abs < 1_000 {
        return money(value);
    }
    let sign = if value < 0 { "-" } else { "" };
    if abs < 10_000 {
        let text = format!("{:.1}", abs as f64 / 1_000.0);
        return format!("{sign}{}к", text.trim_end_matches(".0"));
    }
    if abs < 1_000_000 {
        let rounded = (abs as f64 / 1_000.0).round() as i64;
        if rounded >= 1_000 {
            return format!("{sign}1кк");
        }
        return format!("{sign}{rounded}к");
    }
    if abs < 1_000_000_000 {
        let text = format!("{:.1}", abs as f64 / 1_000_000.0);
        return format!("{sign}{}кк", text.trim_end_matches(".0"));
    }
    let text = format!("{:.1}", abs as f64 / 1_000_000_000.0);
    format!("{sign}{}ккк", text.trim_end_matches(".0"))
}

pub fn duration(seconds: i64) -> String {
    let h = seconds / 3600;
    let m = seconds % 3600 / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h} ч {m:02} м")
    } else if m > 0 {
        format!("{m} м {s:02} с")
    } else {
        format!("{s} с")
    }
}

/// Короткая запись времени для узкой вертикальной полосы: 8с, 12м34, 2ч05.
pub fn duration_compact(seconds: i64) -> String {
    let h = seconds / 3600;
    let m = seconds % 3600 / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h}ч{m:02}")
    } else if m > 0 {
        format!("{m}м{s:02}")
    } else {
        format!("{s}с")
    }
}

/// Иконки — SVG в стиле Lucide (лицензия ISC), по одному разу на процесс.
struct Icons {
    help: IconSource,
    info: IconSource,
    prices: IconSource,
    settings: IconSource,
    pause: IconSource,
    play: IconSource,
    close: IconSource,
    lock: IconSource,
    unlock: IconSource,
    chevron_up: IconSource,
    chevron_down: IconSource,
    chevron_right: IconSource,
}

fn svg(name: &str, body: &str) -> IconSource {
    let doc = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    );
    IconSource::Dynamic(
        OwnedIcon::from_restricted_svg(name.to_string(), &doc)
            .unwrap_or_else(|err| panic!("иконка {name}: {err:?}")),
    )
}

static ICONS: LazyLock<Icons> = LazyLock::new(|| Icons {
    help: svg(
        "help",
        r#"<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#,
    ),
    info: svg(
        "info",
        r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#,
    ),
    prices: svg(
        "prices",
        r#"<path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r="1"/>"#,
    ),
    settings: svg(
        "settings",
        r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#,
    ),
    pause: svg(
        "pause",
        r#"<rect x="6" y="4" width="4" height="16" rx="1" fill="currentColor" stroke="none"/><rect x="14" y="4" width="4" height="16" rx="1" fill="currentColor" stroke="none"/>"#,
    ),
    play: svg(
        "play",
        r#"<path d="M7 4.5v15l13-7.5z" fill="currentColor" stroke="none"/>"#,
    ),
    close: svg("close", r#"<path d="M18 6 6 18M6 6l12 12"/>"#),
    lock: svg(
        "lock",
        r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 1 1 8 0v4"/>"#,
    ),
    unlock: svg(
        "unlock",
        r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.5-2"/>"#,
    ),
    chevron_up: svg("chevron-up", r#"<path d="m18 15-6-6-6 6"/>"#),
    chevron_down: svg("chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#),
    chevron_right: svg("chevron-right", r#"<path d="m9 18 6-6-6-6"/>"#),
});

fn glyph(source: &IconSource, size: f32, color: Color) -> El {
    icon(source.clone(), size).color(color)
}

/// Иконки play/pause для темы Royal (SVG в цвет текста кнопки).
pub(crate) fn play_glyph(size: f32, color: Color) -> El {
    glyph(&ICONS.play, size, color)
}

pub(crate) fn pause_glyph(size: f32, color: Color) -> El {
    glyph(&ICONS.pause, size, color)
}

/// Иконка «i» для кнопок «О программе» в теме Royal (SVG в цвет текста).
pub(crate) fn info_glyph(size: f32, color: Color) -> El {
    glyph(&ICONS.info, size, color)
}

fn coin(size: f32) -> El {
    el()
        .w(size)
        .h(size)
        .pixels(crate::assets::gold())
}

/// Своя подсказка при наведении: рисуется внутри окна HUD (Rune .help
/// обрезается по границам маленького окна в компактных режимах).
pub(crate) fn with_tip(el: El, text: &str) -> El {
    let text = text.to_string();
    let clear = text.clone();
    el.on_hover_change(move |s: &mut State, inside: bool, _: &mut Tx| {
        if inside {
            if s.tip != text {
                s.tip = text.clone();
                crate::show_tip_window(&s.tip);
            }
        } else if s.tip == clear {
            s.tip.clear();
            crate::show_tip_window("");
        }
    })
}

fn icon_btn_base(key: &str, label: &str, _theme: Theme) -> El {
    row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(26.0)
        .h(26.0)
        .radius(7.0)
        .items_center()
        .justify_center()
        .fill(CARD).linear_gradient(PI, [(0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }), (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 })])
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 })
        .hover(BTN_HOVER)
}

fn icon_btn(key: &str, label: &str, source: &IconSource, color: Color, size: f32, theme: Theme) -> El {
    with_tip(icon_btn_base(key, label, theme).child(glyph(source, size, color)), label)
}

fn icon_px_btn(key: &str, label: &str, pixels: &'static rune::Pixels, size: f32, theme: Theme) -> El {
    with_tip(
        icon_btn_base(key, label, theme).child(el().w(size).h(size).pixels(pixels)),
        label,
    )
}

fn plate_tile(base: El, _theme: Theme) -> El {
    base.fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 },
        )
        .hover(BTN_HOVER)
}

fn hud_tile_small(key: &str, source: &IconSource, label: &str, color: Color, theme: Theme) -> El {
    let base = col()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .grow(1.0)
        .h(34.0)
        .items_center()
        .justify_center()
        .gap(1.0)
        .radius(6.0);
    with_tip(plate_tile(base, theme).child(glyph(source, 18.0, color)), label)
}

fn hud_tile_px(key: &str, pixels: &'static rune::Pixels, label: &str, _color: Color, small: bool, theme: Theme) -> El {
    let base = col()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .grow(1.0)
        .h(if small { 34.0 } else { 46.0 })
        .items_center()
        .justify_center()
        .gap(2.0)
        .radius(if small { 6.0 } else { 8.0 });
    with_tip(
        plate_tile(base, theme).child(el().w(if small { 18.0 } else { 22.0 }).h(if small { 18.0 } else { 22.0 }).pixels(pixels)),
        label,
    )
}

/// Кнопка-плитка раздела: иконка сверху, подпись снизу.
fn hud_tile(key: &str, source: &IconSource, label: &str, color: Color, theme: Theme) -> El {
    let base = col()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .grow(1.0)
        .h(46.0)
        .items_center()
        .justify_center()
        .gap(2.0)
        .radius(8.0);
    with_tip(plate_tile(base, theme).child(glyph(source, 22.0, color)), label)
}

/// Кнопка паузы в стиле Glass: нейтральный круг с иконкой «пауза», а на паузе —
/// золотой круг с иконкой «продолжить» (без игровых PNG-кнопок).
fn pause_button_colors(paused: bool) -> (Color, Color, Color) {
    if paused {
        (
            Color { r: 0.91, g: 0.76, b: 0.35, a: 0.95 },
            GOLD,
            Color { r: 0.06, g: 0.065, b: 0.08, a: 1.0 },
        )
    } else {
        (
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.28 },
            TEXT,
        )
    }
}

/// Большая кнопка паузы Glass (48×48).
fn pause_button(paused: bool, _theme: Theme) -> El {
    let label = if paused { "Продолжить" } else { "Пауза" };
    let (bg, border, fg) = pause_button_colors(paused);
    let icon = if paused {
        glyph(&ICONS.play, 20.0, fg)
    } else {
        glyph(&ICONS.pause, 18.0, fg)
    };
    with_tip(
        row()
            .key("hud-pause")
            .label(label)
            .role("button")
            .focusable(true)
            .w(48.0)
            .h(48.0)
            .radius(24.0)
            .items_center()
            .justify_center()
            .fill(bg)
            .border_gradient(1.0, border, border)
            .hover(BTN_HOVER)
            .child(icon),
        label,
    )
    .on_press(|_: &mut State| crate::toggle_pause())
}

/// Малая круглая кнопка паузы Glass для компактного HUD (38×38).
fn pause_button_small(paused: bool, _theme: Theme) -> El {
    let label = if paused { "Продолжить" } else { "Пауза" };
    let (bg, border, fg) = pause_button_colors(paused);
    let icon = if paused {
        glyph(&ICONS.play, 16.0, fg)
    } else {
        glyph(&ICONS.pause, 14.0, fg)
    };
    with_tip(
        row()
            .key("hud-pause")
            .label(label)
            .role("button")
            .focusable(true)
            .w(38.0)
            .h(38.0)
            .radius(19.0)
            .items_center()
            .justify_center()
            .fill(bg)
            .border_gradient(1.0, border, border)
            .hover(BTN_HOVER)
            .child(icon),
        label,
    )
    .on_press(|_: &mut State| crate::toggle_pause())
}

fn dialog_btn(key: &str, label: &str, color: Color, theme: Theme) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .h(28.0)
        .padding(8.0)
        .radius(7.0)
        .items_center()
        .justify_center();
    with_tip(
        plate_style(base, theme)
            .hover(c_hover(theme))
            .child(text(label).font(theme::section(theme)).color(color)),
        label,
    )
}

/// Закрытие приложения (штатный выход с сохранением сессии).
pub fn request_quit(_s: &mut State, tx: &mut Tx) {
    crate::snapshot_positions();
    tx.quit();
}

/// Сброс сессии: движок сохраняет текущую сессию (если есть данные) и начинает новую.
pub fn reset_session(_s: &mut State) {
    crate::send_cmd("reset", None);
}

pub(crate) fn reset_dialog(theme: Theme, compact: bool) -> El {
    let card = plate_style(
        col()
            .key("confirm-reset-card")
            .w(if compact { 80.0 } else { 300.0 })
            .gap(if compact { 5.0 } else { 8.0 })
            .padding(if compact { 6.0 } else { 12.0 })
            .radius(if compact { 8.0 } else { 10.0 }),
        theme,
    )
    .fill(Color { r: 0.13, g: 0.13, b: 0.14, a: 1.0 });
    let card = if compact {
        card.items_center()
            .child(text("Сбросить").font(theme::tiny(theme)).color(c_text(theme)))
            .child(text("сессию?").font(theme::tiny(theme)).color(c_text(theme)))
            .child(
                row()
                    .gap(4.0)
                    .child(
                        dialog_btn("reset-yes", "Да", c_ok(theme), theme)
                            .h(24.0)
                            .padding(4.0)
                            .on_press(|s: &mut State| {
                                s.confirm_reset = false;
                                reset_session(s);
                            }),
                    )
                    .child(
                        dialog_btn("reset-no", "Нет", c_dim(theme), theme)
                            .h(24.0)
                            .padding(4.0)
                            .on_press(|s: &mut State| {
                                s.confirm_reset = false;
                            }),
                    ),
            )
    } else {
        card.child(
            text("Сохранить текущую сессию и начать новую?")
                .font(theme::section(theme))
                .color(c_text(theme)),
        )
        .child(
            row()
                .gap(8.0)
                .child(dialog_btn("reset-yes", "Да", c_ok(theme), theme).on_press(|s: &mut State| {
                    s.confirm_reset = false;
                    reset_session(s);
                }))
                .child(
                    dialog_btn("reset-no", "Отмена", c_dim(theme), theme).on_press(|s: &mut State| {
                        s.confirm_reset = false;
                    }),
                ),
        )
    };
    col()
        .key("confirm-reset")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })
        .child(card)
}

pub fn format_money_input(edit: &mut TextEdit) {
    let digits: String = edit.text.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if edit.text != out {
        edit.text = out;
        edit.set_caret(edit.text.len());
    }
}

pub(crate) fn toggle_collapse(s: &mut crate::hud::State) {
    s.collapsed = !s.collapsed;
    crate::set_hud_size(s.theme, s.collapsed, s.scale, s.exp_hud);
    crate::save_hud_ui(s.pinned, s.collapsed);
}

/// Пора показать «OCR отстаёт»: не на паузе и лаг не меньше 10 с.
pub fn ocr_warning(lag: i64, paused: bool) -> bool {
    !paused && lag >= 10
}

fn category_line(label: &str, value: i64, icon: Option<&'static rune::Pixels>) -> El {    let mut row = row().w_full().items_center().gap(5.0);
    if let Some(icon) = icon {
        row = row.child(el().w(18.0).h(18.0).pixels(icon));
    }
    row.child(text(label).font(SECTION).color(DIM))
        .child(el().grow(1.0))
        .child(text(money_short(value)).font(STAT_VALUE).color(TEXT))
}

fn category_title(label: &str, icon: &'static rune::Pixels) -> El {
    row()
        .items_center()
        .gap(3.0)
        .child(el().w(16.0).h(16.0).pixels(icon))
        .child(text(label).font(TINY).color(DIM))
}

pub(crate) fn stat_values(s: &State) -> (i64, i64, i64, i64, i64, i64, i64) {
    let value = |name: &str| {
        s.stats
            .categories
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| *value)
            .unwrap_or(0)
    };
    let resources = value("Ресурс");
    let gear = value("Оружие") + value("Экипировка");
    let consumables = value("Расходник");
    let trophies = value("Трофей");
    let cards = value("Карта");
    (
        s.stats.gold,
        trophies,
        resources,
        gear,
        consumables,
        cards,
        s.stats.rate,
    )
}

/// Статус HUD в одну строку: переводы строк и повторные пробелы схлопываются.
fn one_line_status(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn header_row(s: &State, status_text: &str, status_color: Color) -> El {
    let theme = s.theme;
    let status_line = one_line_status(status_text);
    row()
        .key("header")
        .w_full()
        .items_center()
        .gap(6.0)
        .child(text("LOOTTRACK").font(theme::title(theme)).color(c_text(theme)))
        .child(el().grow(1.0))
        .child(el().w(7.0).h(7.0).radius(3.5).fill(status_color))
        .child(
            text(status_line.clone())
                .font(theme::section(theme))
                .color(status_color)
                .truncate()
                .help(status_line),
        )
        .child(
            icon_btn("hud-info", "О программе", &ICONS.info, c_dim(theme), 14.0, theme)
                .on_press(|_: &mut State| crate::open_info_window()),
        )
        .child(
            icon_btn("hud-collapse", "Свернуть", &ICONS.chevron_up, c_dim(theme), 13.0, theme)
                .on_press(|s: &mut State| toggle_collapse(s)),
        )
        .child(
            icon_btn(
                "hud-pin",
                if s.pinned { "Открепить" } else { "Закрепить" },
                if s.pinned { &ICONS.lock } else { &ICONS.unlock },
                if s.pinned { c_gold(theme) } else { c_dim(theme) },
                13.0,
                theme,
            )
            .on_press(|s: &mut State| {
                s.pinned = !s.pinned;
                crate::save_hud_ui(s.pinned, s.collapsed);
            }),
        )
        .child(
            icon_btn("hud-close", "Закрыть LootTrack", &ICONS.close, c_danger(theme), 12.0, theme)
                .on_press(|s: &mut State, tx: &mut Tx| request_quit(s, tx)),
        )
}

fn menu_row(small: bool, theme: Theme) -> El {
    row()
        .key("menu")
        .w_full()
        .gap(6.0)
        .child(
            hud_tile_px("hud-unknown", crate::assets::unknown(), "Открыть неизвестные", c_gold(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::select(s, Section::Unknown);
                    crate::open_panel();
                }),
        )
        .child(
            hud_tile_px("hud-prices", crate::assets::prices(), "Открыть цены", c_text(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::select(s, Section::Prices);
                    crate::open_panel();
                }),
        )
        .child(
            hud_tile_px("hud-reset", crate::assets::reset(), "Сбросить сессию", c_danger(theme), small, theme)
                .on_press(|s: &mut State| {
                    s.confirm_reset = true;
                }),
        )
        .child(
            hud_tile_px("hud-settings", crate::assets::settings(), "Открыть настройки", c_text(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::select(s, Section::Settings);
                    crate::open_panel();
                }),
        )
        .child(
            hud_tile_px("hud-items", crate::assets::items(), "Открыть предметы", c_text(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::open_current(s);
                }),
        )
        .child(
            hud_tile_px(
                "hud-analytics",
                crate::assets::analytics(),
                "Аналитика и история",
                c_gold(theme),
                small,
                theme,
            )
            .on_press(|s: &mut State| {
                crate::panel::open_analytics(s);
            }),
        )
}

fn stat_row(
    theme: Theme,
    label: &str,
    value: i64,
    icon: &'static rune::Pixels,
) -> El {
    row()
        .w_full()
        .h(44.0)
        .padding(8.0)
        .items_center()
        .gap(8.0)
        .radius(10.0)
        .fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 },
        )
        .child(el().w(28.0).h(28.0).pixels(icon))
        .child(text(label).font(theme::body(theme)).color(c_text(theme)))
        .child(el().grow(1.0))
        .child(text(money_short(value)).font(theme::stat_value(theme)).color(c_text(theme)))
        .child(glyph(&ICONS.chevron_right, 11.0, c_dim(theme)))
}

fn stats_card(s: &State) -> El {
    let theme = s.theme;
    let (gold, trophies, resources, gear, consumables, cards, _rate) = stat_values(s);
    col()
        .key("stats")
        .w_full()
        .gap(4.0)
        .child(stat_row(theme, "ЗОЛОТОМ", gold, crate::assets::gold()))
        .child(stat_row(theme, "ТРОФЕЯМИ", trophies, crate::assets::trophy()))
        .child(stat_row(theme, "РЕСУРСАМИ", resources, crate::assets::resource()))
        .child(stat_row(theme, "ЭКИПИРОВКОЙ", gear, crate::assets::gear()))
        .child(stat_row(theme, "РАСХОДНИКАМИ", consumables, crate::assets::consumable()))
        .child(stat_row(theme, "КАРТАМИ", cards, crate::assets::card()))
}

fn stat_cell(label: &str, value: i64, icon: &'static rune::Pixels) -> El {
    col()
        .grow(1.0)
        .gap(1.0)
        .child(category_title(label, icon))
        .child(text(money_short(value)).font(STAT_VALUE).color(TEXT))
}

/// Вертикальный компактный режим: узкая колонка — «Всего», категории, кнопки и пауза.
fn vstrip_base(_theme: Theme, summary: bool) -> El {
    let base = row()
        .w_full()
        .h(30.0)
        .px(3.0)
        .items_center()
        .justify_center()
        .gap(3.0)
        .radius(8.0);
    if summary {
        // Сводные строки «ВСЕГО / В ЧАС» — тёплый золотистый акцент,
        // чтобы их не путать с обычной категорией «ЗОЛОТО».
        base.fill(Color { r: 0.96, g: 0.80, b: 0.42, a: 0.10 })
            .linear_gradient(
                PI,
                [
                    (0.0, Color { r: 0.96, g: 0.80, b: 0.42, a: 0.18 }),
                    (1.0, Color { r: 0.96, g: 0.80, b: 0.42, a: 0.04 }),
                ],
            )
            .border_gradient(
                1.0,
                Color { r: 0.96, g: 0.80, b: 0.42, a: 0.60 },
                Color { r: 0.96, g: 0.80, b: 0.42, a: 0.14 },
            )
    } else {
        base.fill(CARD)
            .linear_gradient(
                PI,
                [
                    (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }),
                    (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
                ],
            )
            .border_gradient(
                1.0,
                Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
                Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 },
            )
    }
}

fn vstrip_bitmap_row(
    label: &str,
    value: i64,
    icon: &'static rune::Pixels,
    theme: Theme,
    summary: bool,
) -> El {
    vstrip_base(theme, summary)
        .key(format!("vstrip-{label}"))
        .label(label)
        .child(el().w(18.0).h(18.0).pixels(icon))
        .child(text(money_short(value)).font(theme::value(theme)).color(c_text(theme)))
}

fn vstrip_px_text_row(
    label: &str,
    value: &str,
    pixels: &'static rune::Pixels,
    theme: Theme,
) -> El {
    vstrip_base(theme, true)
        .key(format!("vstrip-{label}"))
        .label(label)
        .child(el().w(18.0).h(18.0).pixels(pixels))
        .child(
            text(value.to_string())
                .font(TextStyle::new(13.0, 700.0).features("'tnum' 1"))
                .color(c_text(theme)),
        )
}

fn vstrip_separator(_theme: Theme) -> El {
    let color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 };
    el()
        .key("vstrip-sep")
        .w_full()
        .h(1.0)
        .radius(0.5)
        .fill(color)
}

fn strip_view_vertical(s: &State) -> El {
    let theme = s.theme;
    let (gold, trophies, resources, gear, consumables, cards, _rate) = stat_values(s);
    let base = col()
        .key("root-vstrip")
        .w_full()
        .h_full()
        .padding(6.0)
        .gap(2.0)
        .radius(14.0)
        .items_center()
        .justify_center();
    let base = base.fill(BG)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }),
                (0.25, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.0 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.38 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
        );
    let mut rows = col()
        .key("vstrip-rows")
        .w_full()
        .gap(2.0)
        .items_center()
        .child(vstrip_bitmap_row("ВСЕГО", s.stats.total, crate::assets::gold(), theme, true))
        .child(vstrip_px_text_row(
            "В ЧАС",
            &format!("{}/ч", money_short(s.stats.rate)),
            crate::assets::gold(),
            theme,
        ));
    if s.exp_hud {
        rows = rows
            .child(vstrip_bitmap_row("ОПЫТ", s.stats.exp, crate::assets::exp(), theme, true))
            .child(vstrip_px_text_row(
                "ОПЫТ В ЧАС",
                &format!("{}/ч", money_short(s.stats.exp_rate)),
                crate::assets::exp(),
                theme,
            ));
    }
    rows = rows
        .child(vstrip_px_text_row(
            "ВРЕМЯ",
            &duration_compact(s.stats.elapsed),
            crate::assets::time(),
            theme,
        ))
        .child(vstrip_separator(theme))
        .child(vstrip_bitmap_row("ЗОЛОТО", gold, crate::assets::gold(), theme, false))
        .child(vstrip_bitmap_row("ТРОФЕИ", trophies, crate::assets::trophy(), theme, false))
        .child(vstrip_bitmap_row("РЕСУРСЫ", resources, crate::assets::resource(), theme, false))
        .child(vstrip_bitmap_row("ЭКИПИРОВКА", gear, crate::assets::gear(), theme, false))
        .child(vstrip_bitmap_row("РАСХОДНИКИ", consumables, crate::assets::consumable(), theme, false))
        .child(vstrip_bitmap_row("КАРТЫ", cards, crate::assets::card(), theme, false));
    let mut root = base
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(rows)
        .child(
            col()
                .key("vstrip-controls")
                .items_center()
                .gap(4.0)
                // Сетка 3×2: все шесть кнопок одного размера 26×26 и с иконками
                // одного масштаба (16 px растровые, 14 px SVG).
                .child(
                    row()
                        .key("vstrip-controls-top")
                        .items_center()
                        .justify_center()
                        .gap(4.0)
                        .child(
                            icon_px_btn("hud-analytics", "Аналитика и история", crate::assets::analytics(), 16.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| {
                                    crate::panel::open_analytics(s);
                                }),
                        )
                        .child(
                            icon_px_btn("hud-items", "Открыть предметы", crate::assets::items(), 16.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| {
                                    crate::panel::open_current(s);
                                }),
                        )
                        .child(
                            icon_btn("hud-collapse", "Развернуть", &ICONS.chevron_down, c_dim(theme), 14.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| toggle_collapse(s)),
                        ),
                )
                .child(
                    row()
                        .key("vstrip-controls-bottom")
                        .items_center()
                        .justify_center()
                        .gap(4.0)
                        .child(
                            icon_btn(
                                "hud-pin",
                                if s.pinned { "Открепить" } else { "Закрепить" },
                                if s.pinned { &ICONS.lock } else { &ICONS.unlock },
                                if s.pinned { c_gold(theme) } else { c_dim(theme) },
                                14.0,
                                theme,
                            )
                            .w(26.0)
                            .h(26.0)
                            .padding(4.0)
                            .on_press(|s: &mut State| {
                                s.pinned = !s.pinned;
                                crate::save_hud_ui(s.pinned, s.collapsed);
                            }),
                        )
                        .child(
                            icon_px_btn("hud-reset", "Сбросить сессию", crate::assets::reset(), 16.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| {
                                    s.confirm_reset = true;
                                }),
                        )
                        .child(
                            icon_btn("hud-close", "Закрыть LootTrack", &ICONS.close, c_danger(theme), 14.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State, tx: &mut Tx| request_quit(s, tx)),
                        ),
                )
                // Нижний ряд: пауза 38 px + «О программе» 24 px (38 + 6 + 24 = 68 ≤ 76 px),
                // высота компактного HUD не меняется.
                .child(
                    row()
                        .key("vstrip-bottom-row")
                        .items_center()
                        .justify_center()
                        .gap(6.0)
                        .child(pause_button_small(s.stats.paused, theme))
                        .child(
                            icon_btn("hud-info", "О программе", &ICONS.info, c_dim(theme), 14.0, theme)
                                .w(24.0)
                                .h(24.0)
                                .padding(4.0)
                                .on_press(|_: &mut State| crate::open_info_window()),
                        ),
                ),
        );
    if s.confirm_reset {
        root.push_child(reset_dialog(theme, true));
    }
    root
}

fn exp_row(theme: Theme, label: &str, value: String, icon: &'static rune::Pixels) -> El {
    row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(el().w(18.0).h(18.0).pixels(icon))
        .child(text(label).font(theme::label(theme)).color(c_dim(theme)))
        .child(el().grow(1.0))
        .child(text(value).font(theme::stat_value(theme)).color(c_text(theme)))
}

/// Карточка «ОПЫТ / ОПЫТ В ЧАС» под hero-блоком (стекло, обычный режим).
fn exp_card(s: &State) -> El {
    let theme = s.theme;
    let base = col().key("exp-card").w_full().gap(2.0).padding(8.0).radius(10.0);
    let base = base.fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 },
        );
    base.child(exp_row(theme, "ОПЫТ", money_short(s.stats.exp), crate::assets::exp()))
        .child(exp_row(
            theme,
            "ОПЫТ В ЧАС",
            format!("{}/ч", money_short(s.stats.exp_rate)),
            crate::assets::exp(),
        ))
}

fn meta_row(s: &State, location_in_header: bool) -> El {
    let theme = s.theme;
    let mut meta = row()
        .key("meta")
        .w_full()
        .items_center()
        .child(
            text(format!("время: {}", duration(s.stats.elapsed)))
                .font(theme::section(theme))
                .color(c_dim(theme)),
        )
        .child(el().grow(1.0));
    if ocr_warning(s.stats.ocr_lag, s.stats.paused) {
        meta = meta.child(
            text(format!("OCR отстаёт {} с", s.stats.ocr_lag))
                .font(theme::section(theme))
                .color(c_warn(theme)),
        );
        meta = meta.child(el().w(6.0));
    }
    // Ник показывается всегда (даже когда локация уже в статусе-шапке),
    // с ограничением ширины и подсказкой — чтобы не выходить за узкий HUD.
    if !s.stats.character.is_empty() && s.stats.character != "Неизвестно" {
        meta = meta.child(
            text(s.stats.character.clone())
                .font(theme::section(theme))
                .color(c_dim(theme))
                .w(90.0)
                .truncate()
                .help(s.stats.character.clone()),
        );
        meta = meta.child(el().w(6.0));
    }
    if !location_in_header {
        meta = meta.child(text(s.stats.location.clone()).font(theme::section(theme)).color(c_dim(theme)));
    }
    meta
}

/// Размер окна всплывающей подсказки (отдельное окно поверх всех, не
/// ограничено размерами HUD — как HTML tooltip).
pub const TIP_WIDTH: f32 = 260.0;
pub const TIP_HEIGHT: f32 = 30.0;
const TIP_STYLE: TextStyle = TextStyle::new(11.5, 600.0);

/// View отдельного окна подсказки.
pub fn tip_window_view(s: &State, _cx: &mut Cx<State>) -> El {
    let label = if s.tip.is_empty() {
        " ".to_string()
    } else {
        s.tip.clone()
    };
    row()
        .key("tip-root")
        .w_full()
        .h_full()
        .padding(0.0)
        .child(
            row()
                .key("tip-card")
                .w_full()
                .h_full()
                .items_center()
                .px(9.0)
                .radius(6.0)
                .fill(Color { r: 0.09, g: 0.10, b: 0.12, a: 0.97 })
                .border_gradient(
                    1.0,
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.28 },
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 },
                )
                .child(text(label).font(TIP_STYLE).color(TEXT)),
        )
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.scale);
    if !s.theme.is_royal() {
        crate::set_logo_state(false, 0.0);
    }
    hud_view(s)
}

fn hud_view(s: &State) -> El {
    if s.theme.is_royal() {
        return crate::royal::view(s);
    }
    if s.collapsed {
        return strip_view_vertical(s);
    }
    let theme = s.theme;
    // Уведомление важнее статуса.
    let (status_text, status_color) = if !s.notice.is_empty() {
        (s.notice.clone(), level_color(s.status_level, theme))
    } else {
        (s.status.clone(), level_color(s.status_level, theme))
    };
    // Локация уже видна в шапке (например, «пауза: Столица Варлон») — не дублируем.
    let location_in_header = !s.stats.location.is_empty()
        && status_text.to_lowercase().contains(&s.stats.location.to_lowercase());

    let base = col()
        .key("root")
        .w_full()
        .h_full()
        .padding(10.0)
        .gap(6.0)
        .radius(18.0);
    let base = base.fill(BG).linear_gradient(PI, [(0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }), (0.25, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 }), (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.0 })])
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.38 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 });
    let hero = col()
        .key("hero")
        .w_full()
        .padding(10.0)
        .gap(2.0)
        .radius(12.0);
    let hero = hero.fill(CARD).linear_gradient(PI, [(0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }), (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 })])
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 });
    let mut root = base
        // Всё полотно таскается мышью; замок блокирует это.
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(header_row(s, &status_text, status_color))
        .child(
            hero.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .items_center()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(2.0)
                                .child(text("ВСЕГО").font(theme::label(theme)).color(c_dim(theme)))
                                .child(
                                    row()
                                        .items_center()
                                        .gap(6.0)
                                        .child(text(money_short(s.stats.total)).font(theme::hero(theme)).color(c_text(theme)))
                                        .child(coin(38.0)),
                                )
                                .child(
                                    row()
                                        .items_center()
                                        .gap(5.0)
                                        .child(text("В ЧАС").font(theme::label(theme)).color(c_dim(theme)))
                                        .child(text(format!("{}/ч", money_short(s.stats.rate))).font(theme::stat_value(theme)).color(c_text(theme)))
                                        .child(coin(20.0)),
                                ),
                        )
                        .child(
                            col()
                                .items_center()
                                .gap(2.0)
                                .child(pause_button(s.stats.paused, theme))
                                .child(
                                    text(if s.stats.paused { "Продолжить" } else { "Пауза" })
                                        .font(theme::tiny(theme))
                                        .color(c_dim(theme)),
                                ),
                        ),
                ),
        )
        .child(if s.exp_hud { exp_card(s) } else { el().h(0.0) })
        .child(stats_card(s))
        .child(meta_row(s, location_in_header))
        // Кнопки прижаты к низу.
        .child(el().grow(1.0))
        .child(if s.collapsed {
            el().h(0.0)
        } else {
            menu_row(false, theme)
        });
    if s.confirm_reset {
        root.push_child(reset_dialog(theme, false));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Message;


    #[test]
    fn ocr_warning_threshold() {
        assert!(!ocr_warning(9, false));
        assert!(ocr_warning(10, false));
        assert!(!ocr_warning(30, true));
    }

    #[test]
    fn short_money_groups() {
        assert_eq!(money_short(999), "999");
        assert_eq!(money_short(1_000), "1к");
        assert_eq!(money_short(3_578), "3.6к");
        assert_eq!(money_short(66_223), "66к");
        assert_eq!(money_short(176_809), "177к");
        assert_eq!(money_short(999_999), "1кк");
        assert_eq!(money_short(1_326_060), "1.3кк");
        assert_eq!(money_short(1_972_308), "2кк");
    }

    #[test]
    fn money_groups_digits() {
        assert_eq!(money(1_284_500), "1 284 500");
        assert_eq!(money(999), "999");
        assert_eq!(money(0), "0");
        assert_eq!(money(-1_500), "-1 500");
    }

    #[test]
    fn money_input_formats_with_spaces_and_ignores_separators() {
        let mut edit = TextEdit::new("1.284.500");
        format_money_input(&mut edit);
        assert_eq!(edit.text, "1 284 500");
        // Ввод с пробелами/точками: фильтр цифр, затем разряды через пробел.
        let mut edit = TextEdit::new("284 500");
        format_money_input(&mut edit);
        assert_eq!(edit.text, "284 500");
        let mut edit = TextEdit::new("999");
        format_money_input(&mut edit);
        assert_eq!(edit.text, "999");
    }

    #[test]
    fn status_line_collapses_whitespace() {
        assert_eq!(one_line_status("  игра \n на   связи "), "игра на связи");
        assert_eq!(one_line_status("пауза"), "пауза");
        assert_eq!(one_line_status("   "), "");
    }

    #[test]
    fn duration_shapes() {
        assert_eq!(duration(45), "45 с");
        assert_eq!(duration(870), "14 м 30 с");
        assert_eq!(duration(7200), "2 ч 00 м");
    }

    #[test]
    fn stats_set_status() {
        let mut state = State::default();
        state.apply(Message::Stats(Stats { window_found: true, ..Stats::default() }));
        assert_eq!(state.status, "игра на связи");
        assert!(state.status_level == Level::Ok);

        state.apply(Message::Stats(Stats { window_found: false, ..Stats::default() }));
        assert_eq!(state.status, "игра не найдена");
        assert!(state.status_level == Level::Warn);

        state.apply(Message::Stats(Stats { paused: true, window_found: true, ..Stats::default() }));
        assert_eq!(state.status, "пауза");
    }

    #[test]
    fn drop_animations_are_queued_fifo_with_limit_20() {
        let mut st = State::default();
        let drop_item = |st: &mut State, name: &str, anim: &str, total: i64| {
            st.apply(Message::Drop {
                name: name.to_string(),
                total,
                threshold: 0,
                animation: anim.to_string(),
                category: "Карта".to_string(),
            });
        };
        // Первый дроп при простое запускается сразу.
        drop_item(&mut st, "first", "cards", 1000);
        assert!(st.fx_queue.is_empty());
        assert!(st.fx_until.is_some());
        // Следующие — в очередь FIFO, одинаковые подряд не схлопываются.
        drop_item(&mut st, "second", "coins", 1000);
        drop_item(&mut st, "second", "coins", 1000);
        drop_item(&mut st, "third", "rings", 1000);
        drop_item(&mut st, "noanim", "none", 1000);
        let names: Vec<&str> = st.fx_queue.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["second", "second", "third"]);
        // Дропы ниже «Порога эффекта» не занимают очередь и не сбрасывают её.
        st.fx.configure(500, 2.2, 1.0);
        for _ in 0..25 {
            drop_item(&mut st, "low", "coins", 499);
        }
        assert_eq!(st.fx_queue.len(), 3, "подпороговые дропы игнорируются");
        st.fx.configure(0, 2.2, 1.0);
        // Добираем очередь до лимита 20.
        for i in st.fx_queue.len()..FX_QUEUE_LIMIT {
            drop_item(&mut st, &format!("q{i}"), "coins", 1000);
        }
        assert_eq!(st.fx_queue.len(), FX_QUEUE_LIMIT);
        // Переполнение: 21-й дроп перебивает — очередь очищается, анимация стартует сразу.
        drop_item(&mut st, "overflow", "cards", 1000);
        assert!(st.fx_queue.is_empty());
        assert!(st.fx_until.is_some());
        // По окончании текущей запускается следующая по порядку.
        drop_item(&mut st, "after1", "coins", 1000);
        drop_item(&mut st, "after2", "rings", 1000);
        assert_eq!(st.fx_queue.len(), 2);
        assert!(st.start_next_queued_fx().is_some());
        assert_eq!(st.fx_queue.len(), 1);
        assert_eq!(st.fx_queue.front().map(|d| d.name.as_str()), Some("after2"));
        assert!(st.start_next_queued_fx().is_some());
        assert!(st.start_next_queued_fx().is_none());
        assert!(st.fx_until.is_none());
    }

    #[test]
    fn drop_thanks_rotate_cyclically_and_toggle() {
        let list = crate::supporters::list();
        if list.is_empty() {
            return;
        }
        let mut st = State::default();
        st.fx.configure(0, 2.2, 1.0);
        let drop = |st: &mut State, name: &str| {
            st.apply(Message::Drop {
                name: name.to_string(),
                total: 1000,
                threshold: 0,
                animation: "cards".to_string(),
                category: "Карта".to_string(),
            });
        };
        let expect = |start: usize| -> Vec<String> {
            (0..3.min(list.len()))
                .map(|k| list[(start + k) % list.len()].clone())
                .collect()
        };
        drop(&mut st, "first");
        assert_eq!(st.fx.bursts.last().unwrap().thanks, expect(0));
        assert_eq!(st.supporters_next, 3.min(list.len()));
        st.fx.clear();
        st.fx_until = None;
        drop(&mut st, "second");
        assert_eq!(st.fx.bursts.last().unwrap().thanks, expect(3));
        assert_eq!(st.fx.bursts.last().unwrap().category.as_deref(), Some("Карта"));
        // Категория и ники переживают очередь FIFO до start_next_queued_fx.
        st.fx.clear();
        st.fx_until = Some(Instant::now() + Duration::from_secs(10));
        drop(&mut st, "queued");
        assert!(st.fx.bursts.is_empty());
        assert_eq!(st.fx_queue.front().map(|d| d.category.as_str()), Some("Карта"));
        assert!(st.start_next_queued_fx().is_some());
        assert_eq!(st.fx.bursts.last().unwrap().category.as_deref(), Some("Карта"));
        assert_eq!(st.fx.bursts.last().unwrap().thanks, expect(6));
        st.fx.clear();
        st.fx_until = None;
        st.fx.set_thanks_enabled(false);
        drop(&mut st, "off");
        assert!(st.fx.bursts.last().unwrap().thanks.is_empty());
        // Дроп ниже порога эффекта не крутит ротацию и не показывает плашку.
        st.fx.configure(5000, 2.2, 1.0);
        st.fx.clear();
        st.fx_until = None;
        let before = st.supporters_next;
        drop(&mut st, "cheap");
        assert!(st.fx.bursts.is_empty());
        assert_eq!(st.supporters_next, before);
    }

    #[test]
    fn drops_keep_last_three() {
        let mut state = State::default();
        for i in 0..5 {
            state.apply(Message::Drop {
                name: format!("i{i}"),
                total: i,
                threshold: 0,
                animation: "cards".to_string(),
                category: String::new(),
            });
        }
        assert_eq!(state.drops.len(), 3);
        assert_eq!(state.drops[2].0, "i4");
    }

    #[test]
    fn current_session_tab_refreshes_on_every_stats() {
        let mut state = State::default();
        state.apply(Message::Stats(Stats {
            total: 100,
            gold: 40,
            items_value: 60,
            elapsed: 10,
            location: "Пещеры".to_string(),
            items_map: vec![("Морион".to_string(), 1)],
            item_values_map: vec![("Морион".to_string(), 60)],
            ..Stats::default()
        }));
        state.panel.session_view = Some(crate::panel::SessionDetail::from_stats(&state.stats));
        assert!(state.panel.session_view.as_ref().unwrap().current);

        // Новый stats: дроп, привязка неизвестного и пересчёт цены.
        state.apply(Message::Stats(Stats {
            total: 750,
            gold: 50,
            items_value: 700,
            elapsed: 25,
            location: "Пещеры".to_string(),
            items_map: vec![("Морион".to_string(), 3), ("Клык".to_string(), 2)],
            item_values_map: vec![("Морион".to_string(), 500), ("Клык".to_string(), 200)],
            unknown_map: vec![("Шкура".to_string(), 1)],
            ..Stats::default()
        }));
        let view = state.panel.session_view.as_ref().unwrap();
        assert!(view.current);
        assert_eq!(view.total, 750);
        assert_eq!(view.gold, 50);
        assert_eq!(view.items_value, 700);
        assert_eq!(view.seconds, 25);
        assert_eq!(view.items.len(), 2);
        assert_eq!(view.items[0].name, "Морион");
        assert_eq!(view.items[0].qty, 3);
        assert_eq!(view.items[0].total, Some(500));
        assert_eq!(view.unknown, vec![("Шкура".to_string(), 1)]);

        // Открытая сохранённая сессия не перезаписывается живыми stats.
        state.panel.session_view = Some(crate::panel::SessionDetail {
            title: "Сохранённая сессия".to_string(),
            current: false,
            location: "Старая".to_string(),
            character: "Кирилл".to_string(),
            seconds: 5,
            total: 1,
            gold: 0,
            items_value: 1,
            items: vec![],
            unknown: vec![],
            exp: None,
            exp_per_hour: None,
            kills: None,
        });
        state.apply(Message::Stats(Stats {
            total: 999,
            items_map: vec![("Другое".to_string(), 1)],
            item_values_map: vec![("Другое".to_string(), 999)],
            ..Stats::default()
        }));
        let view = state.panel.session_view.as_ref().unwrap();
        assert!(!view.current);
        assert_eq!(view.title, "Сохранённая сессия");
        assert_eq!(view.total, 1);
        assert!(view.items.is_empty());
    }

    #[test]
    fn hud_view_with_exp_hud_builds_for_all_themes() {
        use crate::theme::Theme;

        for theme in [Theme::Glass, Theme::Royal] {
            for collapsed in [false, true] {
                for exp_hud in [false, true] {
                    let s = State {
                        theme,
                        collapsed,
                        exp_hud,
                        stats: Stats { exp: 84, exp_rate: 7200, ..Stats::default() },
                        ..State::default()
                    };
                    let root = hud_view(&s);
                    assert!(root.key_ref().is_some(), "view {theme:?}/{collapsed}/{exp_hud}");
                }
            }
        }
    }

    #[test]
    fn info_button_builds_and_compact_sizes_unchanged() {
        use crate::theme::Theme;
        let btn = icon_btn(
            "hud-info",
            "О программе",
            &ICONS.info,
            c_dim(Theme::Glass),
            14.0,
            Theme::Glass,
        );
        assert_eq!(btn.key_ref(), Some("hud-info"));
        assert_eq!(compact_size(Theme::Glass, false), (88.0, 402.0));
        assert_eq!(compact_size(Theme::Glass, true), (88.0, 466.0));
        assert_eq!(compact_size(Theme::Royal, false), (88.0, 446.0));
        assert_eq!(compact_size(Theme::Royal, true), (88.0, 510.0));
    }

    #[test]
    fn exp_hud_from_engine_three_modes() {
        use serde_json::json;
        // Вкл: считать и показывать.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": true, "exp_hud": true})), Some(true));
        // «Скрыть из худа»: считать, но не показывать.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": true, "exp_hud": false})), Some(false));
        // Полностью выключить.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": false, "exp_hud": false})), Some(false));
        // Несогласованные/старые конфиги.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": false, "exp_hud": true})), Some(false));
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": false})), Some(false));
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": true})), Some(true));
        assert_eq!(exp_hud_from_engine(&json!({"exp_hud": false})), Some(false));
        // Нет ключей — не трогаем состояние.
        assert_eq!(exp_hud_from_engine(&json!({})), None);
    }

    #[test]
    fn session_tab_and_hud_buttons_build() {
        use crate::theme::Theme;

        let mut state = State::default();
        state.apply(Message::Stats(Stats {
            total: 100,
            items_map: vec![("Морион".to_string(), 1)],
            item_values_map: vec![("Морион".to_string(), 100)],
            ..Stats::default()
        }));
        // Вкладка «Текущая сессия» (живая и сохранённая) собирается без паники.
        state.panel.session_view = Some(crate::panel::SessionDetail::from_stats(&state.stats));
        let tab = crate::panel::session_tab_for_test(&state);
        assert_eq!(tab.key_ref(), Some("session-section"));
        state.panel.session_view = Some(crate::panel::SessionDetail {
            title: "Сохранённая сессия".to_string(),
            current: false,
            location: "Пещеры".to_string(),
            character: "Кирилл".to_string(),
            seconds: 1,
            total: 0,
            gold: 0,
            items_value: 0,
            items: vec![],
            unknown: vec![("Шкура".to_string(), 2)],
            exp: None,
            exp_per_hour: None,
            kills: None,
        });
        let tab = crate::panel::session_tab_for_test(&state);
        assert_eq!(tab.key_ref(), Some("session-section"));

        // Все темы и оба режима HUD собирают view с кнопкой «Предметы».
        for theme in [Theme::Glass, Theme::Royal] {
            for collapsed in [false, true] {
                let s = State { theme, collapsed, ..State::default() };
                let root = hud_view(&s);
                let expected = match (theme, collapsed) {
                    (Theme::Royal, false) => "royal-v",
                    (Theme::Royal, true) => "royal-vc",
                    (_, false) => "root",
                    (_, true) => "root-vstrip",
                };
                assert_eq!(
                    root.key_ref(),
                    Some(expected),
                    "view {theme:?}/collapsed={collapsed}"
                );
            }
        }
    }

    #[test]
    fn set_settings_result_updates_hotkey_fields_without_window() {
        let mut state = State::default();
        state.panel.wizard_done = true;
        state.panel.pending.push((7, "set_settings".to_string()));
        state.apply(Message::Result {
            id: 7,
            ok: true,
            data: serde_json::json!({
                "settings": {
                    "wizard": {"done": true},
                    "hotkeys": {"pause": "ctrl+alt+p", "toggle": "f8", "panel": "f12"}
                }
            }),
            error: String::new(),
        });
        assert_eq!(state.panel.cfg_pause_key.text, "ctrl+alt+p");
        assert_eq!(state.panel.cfg_toggle_key.text, "F8");
        assert_eq!(state.panel.cfg_panel_key.text, "F12");
        // Без HANDLE (unit-тесты) применение — no-op, ошибки нет.
        assert!(state.panel.error.is_empty(), "{}", state.panel.error);
    }

    #[test]
    fn analytics_refreshes_after_session_delete() {
        let mut state = State::default();
        state.panel.pending.push((1, "delete_session".to_string()));
        state.apply(Message::Result {
            id: 1,
            ok: true,
            data: serde_json::json!({"deleted": true, "file": "session_x.json", "reset": false}),
            error: String::new(),
        });
        // Флаг обработан: hud вызывает request_refresh для встроенной аналитики.
        assert!(!state.panel.analytics_stale);
        // Движка нет — request_refresh фиксирует попытку перечитать аналитику.
        assert_eq!(state.analytics_win.error, "движок не запущен");
        // Неуспешное удаление аналитику не перечитывает.
        state.analytics_win.error.clear();
        state.panel.pending.push((2, "delete_session".to_string()));
        state.apply(Message::Result {
            id: 2,
            ok: true,
            data: serde_json::json!({"deleted": false, "file": "session_x.json", "reset": false}),
            error: String::new(),
        });
        assert!(state.analytics_win.error.is_empty());
    }
}
===== END FILE: ui-rune/src/hud.rs =====


===== FILE: ui-rune/src/fx.rs (2652 lines, 114239 bytes) =====
//! Полноэкранный эффект дорогого дропа: data-driven слои из `effects/*.json`.
//!
//! Формат и формулы совпадают с офлайн-студией `tools/fx-studio/` (renderer.js):
//! один и тот же детерминированный RNG (`hash32`/`rnd`), одинаковые параметры слоёв
//! (`rings`, `cards`, `coins`, `sparks`, `fireworks`, `meteors`, `lightning`,
//! `confetti`, `stars`, `fountain`, `loot`, `vortex`, `flash`). Встроенные эффекты зашиты в exe (`include_str!`),
//! внешние `effects/*.json` рядом с exe / в `data_dir` / `effects` их дополняют или
//! заменяют по `id`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rune::tok::{Family, TextStyle};
use rune::{Color, Cx, El, Pixels, col, el, row, text};
use serde_json::{Map, Value as Json};

pub const EXPENSIVE: i64 = 100_000;
pub const DURATION_MS: u64 = 2_200;

/// Свободный круг в центре для падающих карт/монет (чтобы не закрывать персонажа).
const SAFE_RADIUS: f32 = 300.0;

static SCREEN: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((1920.0, 1080.0));

pub fn set_screen(width: u32, height: u32) {
    if let Ok(mut guard) = SCREEN.lock() {
        *guard = (width.max(1) as f32, height.max(1) as f32);
    }
}

fn screen() -> (f32, f32) {
    SCREEN.lock().map(|guard| *guard).unwrap_or((1920.0, 1080.0))
}

const GOLD: Rgb = Rgb { r: 0.949, g: 0.788, b: 0.329 };

/// Цвет в долях 0..1 (парсится из `#rrggbb` / `#rgb` в JSON).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

// =====================================================================================
// Каталог эффектов
// =====================================================================================

#[derive(Clone, Debug)]
pub struct Effect {
    pub id: String,
    pub name: String,
    pub duration_ms: u64,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub kind: LayerKind,
    pub delay_ms: u64,
    pub seed: u32,
}

#[derive(Clone, Debug)]
pub enum LayerKind {
    Rings {
        count: usize,
        start_radius: f32,
        end_radius: f32,
        width: f32,
        color: Rgb,
        alpha: f32,
        glow: f32,
        stagger: f32,
    },
    Cards {
        count: usize,
        speed_min: f32,
        speed_max: f32,
        size: f32,
        alpha: f32,
        fade: f32,
        safe_radius: f32,
        sway_px: f32,
        sway_cycles: f32,
        tilt_deg: f32,
    },
    Coins {
        count: usize,
        speed_min: f32,
        speed_max: f32,
        size_min: f32,
        size_max: f32,
        alpha: f32,
        fade: f32,
        safe_radius: f32,
        spin_cycles: f32,
        sway_px: f32,
        sway_cycles: f32,
        tilt_deg: f32,
    },
    Sparks {
        count: usize,
        origin_x: f32,
        origin_y: f32,
        start_radius: f32,
        angle_min: f32,
        angle_max: f32,
        speed_min: f32,
        speed_max: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
        trail_length: f32,
        color: Rgb,
        alpha: f32,
        life_ms: f32,
        spawn_ms: f32,
    },
    Fireworks {
        bursts: usize,
        particles: usize,
        burst_delay_ms: f32,
        colors: Vec<Rgb>,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
        speed_min: f32,
        speed_max: f32,
        inner_ratio: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
        trail_length: f32,
        flash_size: f32,
        alpha: f32,
        life_ms: f32,
    },
    Meteors {
        count: usize,
        side_spawn: bool,
        /// Летят из левого верхнего угла в правый нижний (диагональ экрана).
        diagonal: bool,
        angle_deg: f32,
        speed_min: f32,
        speed_max: f32,
        length: f32,
        thickness: f32,
        color: Rgb,
        alpha: f32,
        spawn_ms: f32,
        life_ms: f32,
    },
    Lightning {
        bolts: usize,
        waves: usize,
        interval_ms: f32,
        spawn_ms: f32,
        life_ms: f32,
        x_min: f32,
        x_max: f32,
        y_top: f32,
        y_bottom: f32,
        segments: usize,
        jitter: f32,
        branches: usize,
        thickness: f32,
        color: Rgb,
        alpha: f32,
    },
    Confetti {
        count: usize,
        colors: Vec<Rgb>,
        size_min: f32,
        size_max: f32,
        speed_min: f32,
        speed_max: f32,
        sway_px: f32,
        sway_cycles: f32,
        spin_cycles: f32,
        alpha: f32,
        fade: f32,
        ratio: f32,
        safe_radius: f32,
    },
    Stars {
        count: usize,
        colors: Vec<Rgb>,
        size_min: f32,
        size_max: f32,
        spawn_ms: f32,
        life_ms: f32,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
        center_radius: f32,
        five_point_ratio: f32,
        alpha: f32,
    },
    Fountain {
        count: usize,
        start_radius: f32,
        angle_min: f32,
        angle_max: f32,
        speed_min: f32,
        speed_max: f32,
        gravity: f32,
        size_min: f32,
        size_max: f32,
        spin_speed: f32,
        glow: f32,
        alpha: f32,
        spawn_ms: f32,
        life_ms: f32,
    },
    Loot {
        count: usize,
        speed_min: f32,
        speed_max: f32,
        size_min: f32,
        size_max: f32,
        sway_px: f32,
        sway_cycles: f32,
        tilt_deg: f32,
        alpha: f32,
        fade: f32,
        safe_radius: f32,
    },
    Vortex {
        count: usize,
        radius_start: f32,
        radius_end: f32,
        turns: f32,
        wobble_px: f32,
        size_min: f32,
        size_max: f32,
        spin_cycles: f32,
        clockwise: bool,
        alpha: f32,
        fade: f32,
    },
    Flash {
        color: Rgb,
        alpha: f32,
        fade_p: f32,
    },
}

const EMBEDDED: &[(&str, &str)] = &[
    ("rings", include_str!("../../effects/rings.json")),
    ("cards", include_str!("../../effects/cards.json")),
    ("coins", include_str!("../../effects/coins.json")),
    ("sparks", include_str!("../../effects/sparks.json")),
    ("fireworks", include_str!("../../effects/fireworks.json")),
    ("meteors", include_str!("../../effects/meteors.json")),
    ("lightning", include_str!("../../effects/lightning.json")),
    ("confetti", include_str!("../../effects/confetti.json")),
    ("stars", include_str!("../../effects/stars.json")),
    ("coin_fountain", include_str!("../../effects/coin_fountain.json")),
    ("loot_rain", include_str!("../../effects/loot_rain.json")),
    ("card_vortex", include_str!("../../effects/card_vortex.json")),
    ("flash", include_str!("../../effects/flash.json")),
];

struct Catalog {
    effects: Vec<Effect>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();
/// Явный каталог данных (`--data-dir`): его `effects/` тоже сканируется.
static DATA_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

pub fn set_data_dir(path: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(path.to_path_buf());
    }
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(load_catalog)
}

fn sanitize_id(v: &str) -> String {
    let mut out = String::new();
    let mut last_us = false;
    for ch in v.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
            last_us = false;
        } else if !last_us {
            out.push('_');
            last_us = true;
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() { "custom".to_string() } else { out }
}

fn effects_dirs() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(dir) = guard.as_ref() {
            candidates.push(dir.join("effects"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("effects"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("effects"));
        candidates.push(cwd.join("..").join("effects"));
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in candidates {
        if !dir.is_dir() {
            continue;
        }
        let canon = std::fs::canonicalize(&dir).unwrap_or(dir);
        if !out.contains(&canon) {
            out.push(canon);
        }
    }
    out
}

fn upsert_effect(list: &mut Vec<Effect>, eff: Effect) {
    if let Some(slot) = list.iter_mut().find(|e| e.id == eff.id) {
        *slot = eff;
    } else {
        list.push(eff);
    }
}

fn load_catalog() -> Catalog {
    let mut effects: Vec<Effect> = Vec::new();
    for (id, text) in EMBEDDED {
        if let Ok(raw) = serde_json::from_str::<Json>(text) {
            if let Some(eff) = parse_effect(&raw, id, id) {
                upsert_effect(&mut effects, eff);
            }
        }
    }
    for dir in effects_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
            })
            .collect();
        files.sort();
        for path in files {
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(err) => {
                    crate::engine::log_warn(
                        "effects",
                        &format!("не удалось прочитать {}: {err}", path.display()),
                    );
                    continue;
                }
            };
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            let raw = match serde_json::from_slice::<Json>(bytes) {
                Ok(raw) => raw,
                Err(err) => {
                    crate::engine::log_warn(
                        "effects",
                        &format!("битый JSON эффекта {}: {err}", path.display()),
                    );
                    continue;
                }
            };
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("custom");
            match parse_effect(&raw, stem, stem) {
                Some(eff) => upsert_effect(&mut effects, eff),
                None => crate::engine::log_warn(
                    "effects",
                    &format!("не удалось разобрать эффект {}", path.display()),
                ),
            }
        }
    }
    Catalog { effects }
}

/// Список эффектов для настроек: (id, название).
pub fn catalog_info() -> Vec<(String, String)> {
    catalog()
        .effects
        .iter()
        .map(|e| (e.id.clone(), e.name.clone()))
        .collect()
}

fn canonical_alias(id: &str) -> &str {
    match id {
        // легаси-значение старой панели
        "cards2" => "rings",
        other => other,
    }
}

/// Разбирает строку `kind` (id через запятую; `none`/пусто — ничего).
/// Легаси-алиасы канонизируются, дубликаты убираются.
pub fn split_ids(kind: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in kind.split(',') {
        let id = raw.trim().to_ascii_lowercase();
        if id.is_empty() || id == "none" {
            continue;
        }
        let id = canonical_alias(&id).to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Собирает строку `kind` из списка id (`none`, если пусто).
pub fn join_ids(ids: &[String]) -> String {
    let mut clean: Vec<String> = Vec::new();
    for id in ids {
        let id = id.trim().to_ascii_lowercase();
        if !id.is_empty() && id != "none" && !clean.contains(&id) {
            clean.push(id);
        }
    }
    if clean.is_empty() {
        "none".to_string()
    } else {
        clean.join(",")
    }
}

pub fn has_id(kind: &str, id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    split_ids(kind).iter().any(|x| x == &id)
}

/// Переключает галочку эффекта `id` в строке `kind`.
pub fn toggle_id(kind: &str, id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    let mut ids = split_ids(kind);
    if let Some(pos) = ids.iter().position(|x| x == &id) {
        ids.remove(pos);
    } else {
        ids.push(id);
    }
    join_ids(&ids)
}

/// Подпись для UI: «карты + монеты» (или «нет»).
pub fn label_for_ids(kind: &str) -> String {
    let ids = split_ids(kind);
    if ids.is_empty() {
        return "нет".to_string();
    }
    let cat = catalog();
    let mut names: Vec<String> = Vec::new();
    for id in ids {
        if let Some(eff) = cat.effects.iter().find(|e| e.id == id) {
            names.push(eff.name.to_lowercase());
        }
    }
    if names.is_empty() {
        "нет".to_string()
    } else {
        names.join(" + ")
    }
}

/// Резолвит `kind` в список эффектов каталога. Неизвестные id пропускаются;
/// если не разрешилось ничего — прежний fallback «кольца».
pub fn resolve_kind(kind: &str) -> Vec<Effect> {
    let ids = split_ids(kind);
    if ids.is_empty() {
        return Vec::new();
    }
    let cat = catalog();
    let mut out: Vec<Effect> = Vec::new();
    for id in ids {
        if let Some(eff) = cat.effects.iter().find(|e| e.id == id) {
            if !out.iter().any(|e| e.id == eff.id) {
                out.push(eff.clone());
            }
        }
    }
    if out.is_empty() {
        if let Some(rings) = cat.effects.iter().find(|e| e.id == "rings") {
            out.push(rings.clone());
        }
    }
    out
}

// ---- парсинг JSON ----------------------------------------------------------------

fn fnum(o: &Map<String, Json>, key: &str, def: f32) -> f32 {
    match o.get(key) {
        Some(Json::Number(n)) => n.as_f64().map(|f| f as f32).unwrap_or(def),
        Some(Json::String(s)) => s.trim().replace(',', ".").parse::<f32>().unwrap_or(def),
        _ => def,
    }
}

fn fclamp(o: &Map<String, Json>, key: &str, def: f32, min: f32, max: f32) -> f32 {
    let v = fnum(o, key, def);
    if v.is_finite() { v.clamp(min, max) } else { def }
}

fn iclamp(o: &Map<String, Json>, key: &str, def: usize, min: usize, max: usize) -> usize {
    let v = fclamp(o, key, def as f32, min as f32, max as f32).round();
    (v as usize).clamp(min, max)
}

fn parse_hex_str(raw: &str) -> Option<Rgb> {
    let s = raw.trim().trim_start_matches('#');
    let full = if s.len() == 3 {
        let mut out = String::with_capacity(6);
        for ch in s.chars() {
            out.push(ch);
            out.push(ch);
        }
        out
    } else if s.len() == 6 {
        s.to_string()
    } else {
        return None;
    };
    if !full.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&full[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&full[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&full[4..6], 16).ok()? as f32 / 255.0;
    Some(Rgb { r, g, b })
}

fn color_of(o: &Map<String, Json>, key: &str, def: Rgb) -> Rgb {
    o.get(key)
        .and_then(Json::as_str)
        .and_then(parse_hex_str)
        .unwrap_or(def)
}

fn palette_of(o: &Map<String, Json>, key: &str, def: &[Rgb]) -> Vec<Rgb> {
    let mut out: Vec<Rgb> = Vec::new();
    match o.get(key) {
        Some(Json::Array(arr)) => {
            for item in arr {
                if let Some(c) = item.as_str().and_then(parse_hex_str) {
                    out.push(c);
                }
            }
        }
        Some(Json::String(s)) => {
            for part in s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                if let Some(c) = parse_hex_str(part) {
                    out.push(c);
                }
            }
        }
        _ => {}
    }
    if out.is_empty() {
        def.to_vec()
    } else {
        out
    }
}

fn bool_of(o: &Map<String, Json>, key: &str, def: bool) -> bool {
    match o.get(key) {
        Some(Json::Bool(b)) => *b,
        _ => def,
    }
}

fn parse_layer(v: &Json) -> Option<Layer> {
    let o = v.as_object()?;
    let ty = o.get("type")?.as_str()?;
    let delay_ms = fclamp(o, "delay_ms", 0.0, 0.0, 5000.0).round() as u64;
    let seed = fclamp(o, "seed", 0.0, 0.0, 4_294_967_295.0).round() as u32;
    let kind = match ty {
        "rings" => LayerKind::Rings {
            count: iclamp(o, "count", 3, 1, 12),
            start_radius: fclamp(o, "start_radius", 90.0, 0.0, 900.0),
            end_radius: fclamp(o, "end_radius", 700.0, 10.0, 2200.0),
            width: fclamp(o, "width", 2.5, 1.0, 20.0),
            color: color_of(o, "color", GOLD),
            alpha: fclamp(o, "alpha", 0.5, 0.05, 1.0),
            glow: fclamp(o, "glow", 0.4, 0.0, 1.0),
            stagger: fclamp(o, "stagger", 0.08, 0.0, 0.5),
        },
        "cards" => LayerKind::Cards {
            count: iclamp(o, "count", 16, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.75, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.4, 0.1, 4.0),
            size: fclamp(o, "size", 64.0, 16.0, 200.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.55, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", SAFE_RADIUS, 0.0, 800.0),
            sway_px: fclamp(o, "sway_px", 18.0, 0.0, 120.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.2, 0.0, 5.0),
            tilt_deg: fclamp(o, "tilt_deg", 7.0, 0.0, 45.0),
        },
        "coins" => LayerKind::Coins {
            count: iclamp(o, "count", 20, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.7, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.4, 0.1, 4.0),
            size_min: fclamp(o, "size_min", 20.0, 4.0, 120.0),
            size_max: fclamp(o, "size_max", 32.0, 4.0, 120.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.5, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", SAFE_RADIUS, 0.0, 800.0),
            spin_cycles: fclamp(o, "spin_cycles", 1.6, 0.0, 6.0),
            sway_px: fclamp(o, "sway_px", 14.0, 0.0, 120.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.1, 0.0, 5.0),
            tilt_deg: fclamp(o, "tilt_deg", 8.0, 0.0, 45.0),
        },
        "sparks" => LayerKind::Sparks {
            count: iclamp(o, "count", 56, 1, 400),
            origin_x: fclamp(o, "origin_x", 0.5, 0.0, 1.0),
            origin_y: fclamp(o, "origin_y", 0.5, 0.0, 1.0),
            start_radius: fclamp(o, "start_radius", 140.0, 0.0, 900.0),
            angle_min: fclamp(o, "angle_min", 0.0, -360.0, 360.0),
            angle_max: fclamp(o, "angle_max", 360.0, -360.0, 720.0),
            speed_min: fclamp(o, "speed_min", 480.0, 0.0, 4000.0),
            speed_max: fclamp(o, "speed_max", 1080.0, 0.0, 4000.0),
            gravity: fclamp(o, "gravity", 560.0, -3000.0, 4000.0),
            size_min: fclamp(o, "size_min", 4.0, 1.0, 40.0),
            size_max: fclamp(o, "size_max", 9.0, 1.0, 60.0),
            trail_length: fclamp(o, "trail_length", 72.0, 0.0, 300.0),
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.812, b: 0.4 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            life_ms: fclamp(o, "life_ms", 950.0, 50.0, 5000.0),
            spawn_ms: fclamp(o, "spawn_ms", 140.0, 0.0, 5000.0),
        },
        "fireworks" => LayerKind::Fireworks {
            bursts: iclamp(o, "bursts", 4, 1, 16),
            particles: iclamp(o, "particles", 24, 1, 160),
            burst_delay_ms: fclamp(o, "burst_delay_ms", 300.0, 20.0, 2000.0),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 1.0, g: 0.82, b: 0.4 },
                    Rgb { r: 1.0, g: 0.365, b: 0.365 },
                    Rgb { r: 0.357, g: 0.784, b: 0.961 },
                    Rgb { r: 0.388, g: 0.839, b: 0.545 },
                    Rgb { r: 0.78, g: 0.573, b: 1.0 },
                ],
            ),
            x_min: fclamp(o, "x_min", 0.18, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.82, 0.0, 1.0),
            y_min: fclamp(o, "y_min", 0.14, 0.0, 1.0),
            y_max: fclamp(o, "y_max", 0.46, 0.0, 1.0),
            speed_min: fclamp(o, "speed_min", 260.0, 0.0, 2000.0),
            speed_max: fclamp(o, "speed_max", 700.0, 0.0, 2000.0),
            inner_ratio: fclamp(o, "inner_ratio", 0.55, 0.2, 1.0),
            gravity: fclamp(o, "gravity", 320.0, -1000.0, 3000.0),
            size_min: fclamp(o, "size_min", 4.0, 1.0, 40.0),
            size_max: fclamp(o, "size_max", 9.0, 1.0, 60.0),
            trail_length: fclamp(o, "trail_length", 42.0, 0.0, 200.0),
            flash_size: fclamp(o, "flash_size", 200.0, 20.0, 600.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            life_ms: fclamp(o, "life_ms", 1300.0, 100.0, 5000.0),
        },
        "meteors" => LayerKind::Meteors {
            count: iclamp(o, "count", 10, 1, 100),
            side_spawn: bool_of(o, "side_spawn", true),
            diagonal: bool_of(o, "diagonal", false),
            angle_deg: fclamp(o, "angle_deg", 32.0, -80.0, 80.0),
            speed_min: fclamp(o, "speed_min", 950.0, 50.0, 5000.0),
            speed_max: fclamp(o, "speed_max", 1500.0, 50.0, 5000.0),
            length: fclamp(o, "length", 240.0, 0.0, 800.0),
            thickness: fclamp(o, "thickness", 8.0, 1.0, 40.0),
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.851, b: 0.627 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            spawn_ms: fclamp(o, "spawn_ms", 700.0, 0.0, 5000.0),
            life_ms: fclamp(o, "life_ms", 1400.0, 100.0, 5000.0),
        },
        "lightning" => LayerKind::Lightning {
            bolts: iclamp(o, "bolts", 2, 1, 8),
            waves: iclamp(o, "waves", 2, 1, 8),
            interval_ms: fclamp(o, "interval_ms", 500.0, 50.0, 2000.0),
            spawn_ms: fclamp(o, "spawn_ms", 250.0, 0.0, 1000.0),
            life_ms: fclamp(o, "life_ms", 280.0, 40.0, 1500.0),
            x_min: fclamp(o, "x_min", 0.12, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.88, 0.0, 1.0),
            y_top: fclamp(o, "y_top", 0.02, 0.0, 1.0),
            y_bottom: fclamp(o, "y_bottom", 0.66, 0.0, 1.0),
            segments: iclamp(o, "segments", 12, 3, 40),
            jitter: fclamp(o, "jitter", 90.0, 0.0, 400.0),
            branches: iclamp(o, "branches", 2, 0, 4),
            thickness: fclamp(o, "thickness", 5.0, 1.0, 30.0),
            color: color_of(o, "color", Rgb { r: 0.749, g: 0.902, b: 1.0 }),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
        },
        "confetti" => LayerKind::Confetti {
            count: iclamp(o, "count", 60, 1, 400),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 0.949, g: 0.788, b: 0.329 },
                    Rgb { r: 0.910, g: 0.365, b: 0.290 },
                    Rgb { r: 0.357, g: 0.784, b: 0.961 },
                    Rgb { r: 0.388, g: 0.839, b: 0.545 },
                    Rgb { r: 0.725, g: 0.549, b: 1.0 },
                    Rgb { r: 1.0, g: 0.953, b: 0.839 },
                ],
            ),
            size_min: fclamp(o, "size_min", 10.0, 2.0, 60.0),
            size_max: fclamp(o, "size_max", 22.0, 2.0, 80.0),
            speed_min: fclamp(o, "speed_min", 0.55, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 1.05, 0.1, 4.0),
            sway_px: fclamp(o, "sway_px", 52.0, 0.0, 300.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.8, 0.0, 10.0),
            spin_cycles: fclamp(o, "spin_cycles", 2.4, 0.0, 8.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.45, 0.0, 1.0),
            ratio: fclamp(o, "ratio", 0.6, 0.1, 3.0),
            safe_radius: fclamp(o, "safe_radius", 250.0, 0.0, 800.0),
        },
        "stars" => LayerKind::Stars {
            count: iclamp(o, "count", 32, 1, 300),
            colors: palette_of(
                o,
                "colors",
                &[
                    Rgb { r: 1.0, g: 0.965, b: 0.863 },
                    Rgb { r: 1.0, g: 0.878, b: 0.541 },
                    Rgb { r: 1.0, g: 0.82, b: 0.4 },
                    Rgb { r: 0.749, g: 0.902, b: 1.0 },
                    Rgb { r: 0.851, g: 0.769, b: 1.0 },
                ],
            ),
            size_min: fclamp(o, "size_min", 12.0, 2.0, 80.0),
            size_max: fclamp(o, "size_max", 28.0, 2.0, 120.0),
            spawn_ms: fclamp(o, "spawn_ms", 900.0, 0.0, 5000.0),
            life_ms: fclamp(o, "life_ms", 850.0, 50.0, 5000.0),
            x_min: fclamp(o, "x_min", 0.05, 0.0, 1.0),
            x_max: fclamp(o, "x_max", 0.95, 0.0, 1.0),
            y_min: fclamp(o, "y_min", 0.08, 0.0, 1.0),
            y_max: fclamp(o, "y_max", 0.86, 0.0, 1.0),
            center_radius: fclamp(o, "center_radius", 230.0, 0.0, 800.0),
            five_point_ratio: fclamp(o, "five_point_ratio", 0.35, 0.0, 1.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
        },
        "fountain" => LayerKind::Fountain {
            count: iclamp(o, "count", 34, 1, 200),
            start_radius: fclamp(o, "start_radius", 90.0, 0.0, 600.0),
            angle_min: fclamp(o, "angle_min", 195.0, -360.0, 360.0),
            angle_max: fclamp(o, "angle_max", 345.0, -360.0, 720.0),
            speed_min: fclamp(o, "speed_min", 620.0, 0.0, 3000.0),
            speed_max: fclamp(o, "speed_max", 1150.0, 0.0, 3000.0),
            gravity: fclamp(o, "gravity", 1400.0, -3000.0, 4000.0),
            size_min: fclamp(o, "size_min", 30.0, 8.0, 160.0),
            size_max: fclamp(o, "size_max", 54.0, 8.0, 160.0),
            spin_speed: fclamp(o, "spin_speed", 5.0, 0.0, 20.0),
            glow: fclamp(o, "glow", 0.55, 0.0, 1.0),
            alpha: fclamp(o, "alpha", 1.0, 0.05, 1.0),
            spawn_ms: fclamp(o, "spawn_ms", 220.0, 0.0, 3000.0),
            life_ms: fclamp(o, "life_ms", 1200.0, 100.0, 5000.0),
        },
        "loot" => LayerKind::Loot {
            count: iclamp(o, "count", 26, 1, 200),
            speed_min: fclamp(o, "speed_min", 0.5, 0.1, 4.0),
            speed_max: fclamp(o, "speed_max", 0.95, 0.1, 4.0),
            size_min: fclamp(o, "size_min", 42.0, 16.0, 160.0),
            size_max: fclamp(o, "size_max", 68.0, 16.0, 160.0),
            sway_px: fclamp(o, "sway_px", 24.0, 0.0, 120.0),
            sway_cycles: fclamp(o, "sway_cycles", 1.1, 0.0, 5.0),
            tilt_deg: fclamp(o, "tilt_deg", 14.0, 0.0, 45.0),
            alpha: fclamp(o, "alpha", 0.95, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.5, 0.0, 1.0),
            safe_radius: fclamp(o, "safe_radius", 260.0, 0.0, 800.0),
        },
        "vortex" => LayerKind::Vortex {
            count: iclamp(o, "count", 18, 1, 120),
            radius_start: fclamp(o, "radius_start", 150.0, 0.0, 900.0),
            radius_end: fclamp(o, "radius_end", 430.0, 10.0, 1600.0),
            turns: fclamp(o, "turns", 1.35, 0.0, 6.0),
            wobble_px: fclamp(o, "wobble_px", 24.0, 0.0, 200.0),
            size_min: fclamp(o, "size_min", 44.0, 16.0, 200.0),
            size_max: fclamp(o, "size_max", 64.0, 16.0, 200.0),
            spin_cycles: fclamp(o, "spin_cycles", 0.9, 0.0, 6.0),
            clockwise: bool_of(o, "clockwise", true),
            alpha: fclamp(o, "alpha", 0.92, 0.05, 1.0),
            fade: fclamp(o, "fade", 0.25, 0.0, 1.0),
        },
        "flash" => LayerKind::Flash {
            color: color_of(o, "color", Rgb { r: 1.0, g: 0.949, b: 0.8 }),
            alpha: fclamp(o, "alpha", 0.28, 0.02, 1.0),
            fade_p: fclamp(o, "fade_p", 0.4, 0.05, 1.0),
        },
        _ => return None,
    };
    Some(Layer { kind, delay_ms, seed })
}

fn parse_effect(raw: &Json, fallback_id: &str, fallback_name: &str) -> Option<Effect> {
    let o = raw.as_object()?;
    let id_raw = o.get("id").and_then(Json::as_str).unwrap_or(fallback_id);
    let id = sanitize_id(id_raw);
    let name = o
        .get("name")
        .and_then(Json::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_string());
    let duration_ms = fclamp(o, "duration_ms", 2200.0, 300.0, 10000.0).round() as u64;
    let layers: Vec<Layer> = o
        .get("layers")
        .and_then(Json::as_array)
        .map(|arr| arr.iter().filter_map(parse_layer).collect())
        .unwrap_or_default();
    Some(Effect { id, name, duration_ms, layers })
}

// =====================================================================================
// Детерминированный RNG и математика (совпадает с renderer.js)
// =====================================================================================

fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

fn rnd(seed: u32, n: u32) -> f32 {
    (hash32(seed.wrapping_add(n.wrapping_mul(0x9e3779b9))) >> 8) as f32 / 16_777_216.0
}

fn layer_seed(base: u32, effect_index: usize, layer_index: usize, layer_seed_value: u32) -> u32 {
    let mix = ((effect_index as u32)
        .wrapping_mul(131)
        .wrapping_add((layer_index as u32).wrapping_mul(17))
        .wrapping_add(1))
    .wrapping_mul(0x85ebca6b);
    hash32(base ^ mix ^ layer_seed_value)
}

fn effect_seed(base: u32, effect_index: usize) -> u32 {
    base ^ (effect_index as u32).wrapping_mul(0x9e3779b1)
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

fn rgba(c: Rgb, a: f32) -> Color {
    Color { r: c.r, g: c.g, b: c.b, a: a.clamp(0.0, 1.0) }
}

fn share_count(count: usize, share: f32, min: usize) -> usize {
    ((count as f32 * share).round() as usize).max(min)
}

fn lighten(c: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb { r: c.r + (1.0 - c.r) * t, g: c.g + (1.0 - c.g) * t, b: c.b + (1.0 - c.b) * t }
}

fn palette_color(palette: &[Rgb], r: f32) -> Rgb {
    if palette.is_empty() {
        return GOLD;
    }
    let idx = ((r * palette.len() as f32).floor() as isize).rem_euclid(palette.len() as isize) as usize;
    palette[idx]
}

// ---- процедурные спрайты (белые маски, цвет через pixels_tint) --------------------

fn make_pixels(w: usize, h: usize, f: impl Fn(f32, f32) -> f32) -> Pixels {
    let mut data = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let a = f(u, v).clamp(0.0, 1.0);
            data[(y * w + x) * 4 + 3] = (a * 255.0).round() as u8;
        }
    }
    Pixels::from_rgba(w as u32, h as u32, data)
}

static SPR_GLOW: OnceLock<Pixels> = OnceLock::new();
fn spr_glow() -> &'static Pixels {
    SPR_GLOW.get_or_init(|| {
        make_pixels(48, 48, |u, v| {
            let x = u * 2.0 - 1.0;
            let y = v * 2.0 - 1.0;
            let r = (x * x + y * y).sqrt();
            (1.0 - r).max(0.0).powf(2.2)
        })
    })
}

static SPR_STAR4: OnceLock<Pixels> = OnceLock::new();
fn spr_star4() -> &'static Pixels {
    SPR_STAR4.get_or_init(|| {
        make_pixels(64, 64, |u, v| {
            let x = u * 2.0 - 1.0;
            let y = v * 2.0 - 1.0;
            let r2 = x * x + y * y;
            let core = (-r2 / 0.02).exp();
            let rx = (1.0 - x.abs()).max(0.0).powf(2.0) * (1.0 - y.abs() * 12.0).max(0.0).powf(1.3);
            let ry = (1.0 - y.abs()).max(0.0).powf(2.0) * (1.0 - x.abs() * 12.0).max(0.0).powf(1.3);
            core * 0.95 + 0.9 * rx.max(ry)
        })
    })
}

fn star5_poly() -> [(f32, f32); 10] {
    let mut p = [(0.0f32, 0.0f32); 10];
    for (i, slot) in p.iter_mut().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { 0.82 } else { 0.82 * 0.42 };
        *slot = (a.cos() * r, a.sin() * r);
    }
    p
}

fn point_in_star5(px: f32, py: f32, poly: &[(f32, f32); 10]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

static SPR_STAR5: OnceLock<Pixels> = OnceLock::new();
fn spr_star5() -> &'static Pixels {
    SPR_STAR5.get_or_init(|| {
        let poly = star5_poly();
        make_pixels(64, 64, |u, v| {
            let mut cov = 0.0f32;
            for sy in 0..3 {
                for sx in 0..3 {
                    let x = (((u * 64.0 - 0.5) + (sx as f32 + 0.5) / 3.0) / 64.0) * 2.0 - 1.0;
                    let y = (((v * 64.0 - 0.5) + (sy as f32 + 0.5) / 3.0) / 64.0) * 2.0 - 1.0;
                    if point_in_star5(x, y, &poly) {
                        cov += 1.0 / 9.0;
                    }
                }
            }
            let x = u * 2.0 - 1.0;
            let y = v * 2.0 - 1.0;
            let r = (x * x + y * y).sqrt();
            let halo = (1.0 - r).max(0.0).powf(2.2) * 0.36;
            (cov + halo).min(1.0)
        })
    })
}

static SPR_PAPER: OnceLock<Pixels> = OnceLock::new();
fn spr_paper() -> &'static Pixels {
    SPR_PAPER.get_or_init(|| {
        make_pixels(32, 24, |u, v| {
            let px = u * 32.0;
            let py = v * 24.0;
            let (cx, cy, rr) = (16.0f32, 12.0f32, 4.0f32);
            let qx = (px - cx).abs() - (cx - rr);
            let qy = (py - cy).abs() - (cy - rr);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rr;
            (0.5 - d).clamp(0.0, 1.0)
        })
    })
}

static SPR_TAIL: OnceLock<Pixels> = OnceLock::new();
fn spr_tail() -> &'static Pixels {
    SPR_TAIL.get_or_init(|| {
        make_pixels(128, 24, |u, v| {
            let vy = v * 2.0 - 1.0;
            let half = 0.16 + 0.84 * u;
            let q = (vy.abs() / half).min(1.0);
            u.powf(2.0) * (1.0 - q).powf(1.5)
        })
    })
}

fn sprite(key: String, x: f32, y: f32, w: f32, h: f32, tex: &'static Pixels, c: Rgb, alpha: f32) -> El {
    el().key(key)
        .absolute(x, y)
        .w(w.max(0.5))
        .h(h.max(0.5))
        .pixels(tex)
        .pixels_tint(rgba(c, alpha))
}

fn glow_el(key: String, x: f32, y: f32, r: f32, c: Rgb, alpha: f32) -> El {
    sprite(key, x - r, y - r, r * 2.0, r * 2.0, spr_glow(), c, alpha)
}

fn push_ring(out: &mut Vec<El>, key: String, diameter: f32, width: f32, c: Rgb, alpha: f32, glow: f32) {
    // Все окружности кольца — в одном контейнере-наложении (`el()` + absolute(0,0)),
    // иначе `col()` складывал бы их вертикальной стопкой (баг «колец по вертикали»).
    let ring = |k: &str, w: f32, col_rgb: Rgb, a: f32| {
        el().key(k.to_string())
            .absolute(0.0, 0.0)
            .w(diameter)
            .h(diameter)
            .radius(diameter / 2.0)
            .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
            .border_sides([w; 4], rgba(col_rgb, a.clamp(0.0, 1.0)))
    };
    let mut stack = el().w(diameter).h(diameter);
    if glow > 0.0 {
        stack = stack.child(ring("glow", (width * 4.4).max(0.5), c, alpha * glow * 0.85));
    }
    stack = stack
        .child(ring("line", width, c, alpha))
        .child(ring("inner", (width * 0.38).max(0.7), lighten(c, 0.65), alpha * 0.75));
    out.push(
        col().key(key).absolute(0.0, 0.0).w_full().h_full().items_center().justify_center().child(stack),
    );
}

fn paper_el(key: String, cx: f32, cy: f32, w: f32, h: f32, angle: f32, sx: f32, c: Rgb, alpha: f32) -> El {
    let dw = (w * sx).max(1.0);
    el().key(key)
        .absolute(cx - dw / 2.0, cy - h / 2.0)
        .w(dw)
        .h(h.max(0.5))
        .pixels(spr_paper())
        .pixels_tint(rgba(c, alpha))
        .rotate(angle)
}

fn push_bolt_segment(out: &mut Vec<El>, key: String, x1: f32, y1: f32, x2: f32, y2: f32, thick: f32, c: Rgb, alpha: f32) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 || alpha <= 0.004 {
        return;
    }
    let angle = dy.atan2(dx);
    let mx = (x1 + x2) / 2.0;
    let my = (y1 + y2) / 2.0;
    let glow_h = thick * 3.8;
    out.push(
        el().key(format!("{key}-g"))
            .absolute(mx - len / 2.0, my - glow_h / 2.0)
            .w(len)
            .h(glow_h)
            .radius(glow_h / 2.0)
            .fill(rgba(c, alpha * 0.22))
            .rotate(angle),
    );
    out.push(
        el().key(format!("{key}-w"))
            .absolute(mx - len / 2.0, my - thick * 0.9)
            .w(len)
            .h(thick * 1.8)
            .radius(thick * 0.9)
            .fill(rgba(c, alpha * 0.65))
            .rotate(angle),
    );
    out.push(
        el().key(format!("{key}-c"))
            .absolute(mx - len / 2.0, my - thick / 2.0)
            .w(len)
            .h(thick.max(0.8))
            .radius(thick / 2.0)
            .fill(rgba(lighten(c, 0.78), alpha))
            .rotate(angle),
    );
}

fn sprite_star4(key: String, x: f32, y: f32, size: f32, c: Rgb, alpha: f32) -> El {
    sprite(key, x - size / 2.0, y - size / 2.0, size, size, spr_star4(), c, alpha)
}

fn sprite_star5(key: String, x: f32, y: f32, size: f32, c: Rgb, alpha: f32) -> El {
    sprite(key, x - size * 1.12 / 2.0, y - size * 1.12 / 2.0, size * 1.12, size * 1.12, spr_star5(), c, alpha)
}

// =====================================================================================
// Состояние эффекта
// =====================================================================================

/// Один активный burst (может включать несколько эффектов сразу).
#[derive(Clone)]
pub struct FxBurst {
    pub started: Instant,
    pub active_ms: u64,
    pub name: String,
    pub total: i64,
    pub seed: u64,
    pub intensity: f32,
    pub effects: Vec<Effect>,
    /// Категория предмета из движка (Карта/Трофей/Экипировка/…); None — неизвестна.
    pub category: Option<String>,
    /// Ники поддержавших для плашек «Спасибо, <ник>!» (до 3, если включено).
    pub thanks: Vec<String>,
}

impl FxBurst {
    pub(crate) fn progress(&self) -> Option<f32> {
        let elapsed = self.started.elapsed().as_secs_f32();
        let p = elapsed / (self.active_ms as f32 / 1000.0);
        if p >= 1.0 { None } else { Some(p.clamp(0.0, 1.0)) }
    }
}

/// Лимит одновременных burst'ов: при потоке дропов старые вытесняются, чтобы
/// не росло число элементов в кадре.
pub const MAX_BURSTS: usize = 4;

pub struct FxState {
    pub started: Option<Instant>,
    pub name: String,
    pub total: i64,
    pub frame: u64,
    pub screen: (f32, f32),
    /// Базовая длительность эффекта из настроек, мс.
    pub duration_ms: u64,
    /// Фактическая длительность текущего burst, мс.
    pub active_ms: u64,
    /// Глобальный порог показа эффекта.
    pub threshold: i64,
    /// Интенсивность (0.5..2.0).
    pub intensity: f32,
    /// Случайный сид текущего burst.
    pub seed: u64,
    /// Строка kind текущего burst (id через запятую).
    pub kind: String,
    /// Показывать ли плашку «Спасибо, <ник>!» при ценном дропе.
    pub thanks_enabled: bool,
    /// Масштаб карточки дропа (0.5..1.5, настройка «Масштаб уведомления, %»).
    pub card_scale: f32,
    /// Смещение карточки дропа от центра/верха, px.
    pub card_offset_x: f32,
    pub card_offset_y: f32,
    /// Активные вспышки.
    pub bursts: Vec<FxBurst>,
}

impl Default for FxState {
    fn default() -> Self {
        Self {
            started: None,
            name: String::new(),
            total: 0,
            frame: 0,
            screen: (1920.0, 1080.0),
            duration_ms: DURATION_MS,
            active_ms: DURATION_MS,
            threshold: 0,
            intensity: 1.0,
            seed: 0x9E3779B97F4A7C15,
            kind: String::new(),
            thanks_enabled: true,
            card_scale: 1.0,
            card_offset_x: 0.0,
            card_offset_y: 0.0,
            bursts: Vec::new(),
        }
    }
}

impl FxState {
    /// Применяет настройки из settings.json: порог, длительность, интенсивность.
    pub fn configure(&mut self, threshold: i64, duration_seconds: f32, intensity: f32) {
        self.threshold = threshold.max(0);
        self.duration_ms = ((duration_seconds.max(0.5)) * 1000.0).round() as u64;
        self.active_ms = self.duration_ms;
        self.intensity = intensity.clamp(0.5, 2.0);
    }

    /// Включает/выключает плашки «Спасибо, <ник>!» (настройка `supporters.thanks`).
    pub fn set_thanks_enabled(&mut self, enabled: bool) {
        self.thanks_enabled = enabled;
    }

    /// Масштаб (0.5..1.5) и смещение (px) карточки дропа (настройки `fx.card_scale`,
    /// `fx.card_offset_x`, `fx.card_offset_y`).
    pub fn set_card_transform(&mut self, scale: f32, offset_x: f32, offset_y: f32) {
        self.card_scale = if scale.is_finite() { scale.clamp(0.5, 1.5) } else { 1.0 };
        self.card_offset_x = if offset_x.is_finite() { offset_x.clamp(-2000.0, 2000.0) } else { 0.0 };
        self.card_offset_y = if offset_y.is_finite() { offset_y.clamp(-2000.0, 2000.0) } else { 0.0 };
    }

    /// Запускает эффект(ы) по строке `kind` (id через запятую); `false` — сумма ниже порога.
    /// Новый дроп добавляется к текущим, а не сбрасывает их.
    pub fn trigger(&mut self, name: &str, total: i64, kind: &str) -> bool {
        self.trigger_with_category(name, total, kind, None)
    }

    /// Как `trigger`, но с категорией предмета из движка (иконка типа в карточке дропа).
    pub fn trigger_with_category(&mut self, name: &str, total: i64, kind: &str, category: Option<&str>) -> bool {
        self.trigger_with_category_thanks(name, total, kind, category, &[])
    }

    /// Полный запуск: категория предмета + ники для плашек «Спасибо, <ник>!».
    pub fn trigger_with_category_thanks(
        &mut self,
        name: &str,
        total: i64,
        kind: &str,
        category: Option<&str>,
        thanks: &[String],
    ) -> bool {
        if total < self.threshold {
            return false;
        }
        let now = Instant::now();
        self.bursts
            .retain(|b| b.started.elapsed() < Duration::from_millis(b.active_ms));
        let effects = resolve_kind(kind);
        let effect_max = effects.iter().map(|e| e.duration_ms).max().unwrap_or(0);
        let thanks_vec: Vec<String> = thanks
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(3)
            .collect();
        // Окно оверлея не короче 2.6 с, пока показываются надписи «Спасибо, <ник>!».
        let thanks_min = if thanks_vec.is_empty() { 0 } else { THANKS_MS };
        let base = self.duration_ms.max(effect_max).max(thanks_min);
        let active_ms = if total >= EXPENSIVE { base + 2000 } else { base };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15)
            ^ (total as u64).wrapping_mul(0xBF58476D1CE4E5B9)
            ^ self.bursts.len() as u64;
        let kind = kind.to_ascii_lowercase();
        self.bursts.push(FxBurst {
            started: now,
            active_ms,
            name: name.to_string(),
            total,
            seed,
            intensity: self.intensity,
            effects,
            category: category
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            thanks: thanks_vec,
        });
        if self.bursts.len() > MAX_BURSTS {
            let drop_n = self.bursts.len() - MAX_BURSTS;
            self.bursts.drain(0..drop_n);
        }
        self.started = Some(now);
        self.name = name.to_string();
        self.total = total;
        self.kind = kind;
        self.frame = 0;
        self.seed = seed;
        self.active_ms = active_ms;
        true
    }

    /// Предпросмотр не зависит от пользовательского порога.
    pub fn trigger_preview(&mut self, name: &str, total: i64, kind: &str) -> u64 {
        let threshold = self.threshold;
        self.threshold = 0;
        let fired = self.trigger(name, total, kind);
        self.threshold = threshold;
        if fired { self.active_ms } else { 0 }
    }

    /// Очищает состояние после завершения эпизода анимации.
    pub fn clear(&mut self) {
        self.bursts.clear();
        self.started = None;
        self.frame = 0;
    }
}

// =====================================================================================
// Отрисовка (elements)
// =====================================================================================

/// Элементы одного эффекта на момент `elapsed_ms`.
/// `share` — доля частиц при нескольких одновременных дропах, `intensity` — настройка
/// «Интенсивность, %» (0.5..2.0), масштабирует количество частиц слоёв.
#[allow(clippy::too_many_arguments)]
fn effect_elements(
    eff: &Effect,
    elapsed_ms: u64,
    w: f32,
    h: f32,
    eff_seed: u32,
    share: f32,
    intensity: f32,
    prefix: &str,
    origin: Option<(f32, f32)>,
) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    let dur = eff.duration_ms.max(1);
    if elapsed_ms >= dur {
        return out;
    }
    let density = (share * intensity.clamp(0.5, 2.0)).max(0.05);
    for (li, layer) in eff.layers.iter().enumerate() {
        if layer.delay_ms >= dur {
            continue;
        }
        let delay = layer.delay_ms;
        if elapsed_ms < delay {
            continue;
        }
        let local = elapsed_ms - delay;
        let span = (dur - delay).max(1);
        let p = (local as f32 / span as f32).clamp(0.0, 1.0);
        let seed = layer_seed(eff_seed, 0, li, layer.seed);
        let lpref = format!("{prefix}l{li}");
        draw_layer_ms(&mut out, &layer.kind, local, p, w, h, seed, &lpref, density, origin);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_layer_ms(
    out: &mut Vec<El>,
    kind: &LayerKind,
    local_ms: u64,
    p: f32,
    w: f32,
    h: f32,
    seed: u32,
    prefix: &str,
    share: f32,
    origin: Option<(f32, f32)>,
) {
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    match kind {
        LayerKind::Rings { count, start_radius, end_radius, width, color, alpha, glow, stagger } => {
            for i in 0..*count {
                let off = i as f32 * *stagger;
                let denom = (1.0 - off).max(0.15);
                let t = ((p - off) / denom).clamp(0.0, 1.0);
                let radius = start_radius + (end_radius - start_radius) * ease_out_cubic(t);
                let a = alpha * (1.0 - t);
                if radius <= 0.5 || a <= 0.004 {
                    continue;
                }
                let diameter = (radius * 2.0).max(1.0);
                push_ring(out, format!("fx-{prefix}-ring-{i}"), diameter, *width, *color, a, *glow);
            }
        }
        LayerKind::Cards { count, speed_min, speed_max, size, alpha, fade, safe_radius, sway_px, sway_cycles, tilt_deg } => {
            let n = share_count(*count, share, 4);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let r6 = rnd(seed, iu * 6 + 6);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 26.0) + theta.sin() * sway_px;
                let y = -size * 2.5 + phase * (h + size * 5.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + size / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let a = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if a <= 0.004 {
                    continue;
                }
                let angle = (theta + 0.9 + r6 * 1.4).sin() * tilt_deg.to_radians();
                out.push(
                    el().key(format!("fx-{prefix}-card-{i}"))
                        .absolute(x, y)
                        .w(*size)
                        .h(*size)
                        .radius((size * 0.1).clamp(2.0, 10.0))
                        .pixels(crate::assets::card())
                        .opacity(a)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Coins { count, speed_min, speed_max, size_min, size_max, alpha, fade, safe_radius, spin_cycles, sway_px, sway_cycles, tilt_deg } => {
            let n = share_count(*count, share, 5);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let size = size_min + r3 * (size_max - size_min);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 20.0) + theta.sin() * sway_px;
                let y = -80.0 + phase * (h + 160.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + size / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let a = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if a <= 0.004 {
                    continue;
                }
                let spin = (p * spin_cycles + r6) * tau;
                let sx = 0.28 + 0.72 * spin.cos().abs();
                let angle = (theta + 0.4).sin() * tilt_deg.to_radians();
                let dw = (size * sx).max(1.0);
                let cx = x + size / 2.0;
                out.push(
                    el().key(format!("fx-{prefix}-coin-{i}"))
                        .absolute(cx - dw / 2.0, y)
                        .w(dw)
                        .h(size)
                        .pixels(crate::assets::gold())
                        .opacity(a)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Sparks { count, origin_x, origin_y, start_radius, angle_min, angle_max, speed_min, speed_max, gravity, size_min, size_max, trail_length, color, alpha, life_ms, spawn_ms } => {
            let n = share_count(*count, share, 1);
            let ox = origin_x * w;
            let oy = origin_y * h;
            let hot = lighten(*color, 0.55);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let ang = (angle_min + r2 * (angle_max - angle_min)).to_radians();
                let v = speed_min + r3 * (speed_max - speed_min);
                let dist = start_radius + v * sec;
                let x = ox + ang.cos() * dist;
                let y = oy + ang.sin() * dist + 0.5 * gravity * sec * sec;
                let vx = ang.cos() * v;
                let vy = ang.sin() * v + gravity * sec;
                let sp = (vx * vx + vy * vy).sqrt().max(1.0);
                let size = size_min + r4 * (size_max - size_min);
                let fade = (1.0 - dt / life_ms).clamp(0.0, 1.0);
                let twinkle = 0.78 + 0.22 * (dt * 0.05 + r5 * tau).sin();
                let a = (fade * alpha * twinkle).clamp(0.0, 1.0);
                if a <= 0.004 {
                    continue;
                }
                let trail = trail_length * (0.4 + 0.6 * fade);
                if trail > 1.0 {
                    for q in 1..=2 {
                        let f = (q as f32 / 2.0) * trail;
                        let ta = a * (0.44 - 0.17 * q as f32);
                        if ta > 0.004 {
                            let tr = size * (1.7 - 0.45 * q as f32);
                            out.push(glow_el(
                                format!("fx-{prefix}-spark-{i}-t{q}"),
                                x - vx / sp * f,
                                y - vy / sp * f,
                                tr,
                                *color,
                                ta,
                            ));
                        }
                    }
                }
                out.push(glow_el(format!("fx-{prefix}-spark-{i}"), x, y, size * 2.2, hot, a));
            }
        }
        LayerKind::Fireworks { bursts, particles, burst_delay_ms, colors, x_min, x_max, y_min, y_max, speed_min, speed_max, inner_ratio, gravity, size_min, size_max, trail_length, flash_size, alpha, life_ms } => {
            let per = share_count(*particles, share, 1);
            for b in 0..*bursts {
                let start = b as f32 * burst_delay_ms;
                let age = local_ms as f32 - start;
                if age < 0.0 || age >= *life_ms {
                    continue;
                }
                let bu = b as u32;
                let base = bu * 7919;
                let cx = (x_min + rnd(seed, base + 1) * (x_max - x_min)) * w;
                let cy = (y_min + rnd(seed, base + 2) * (y_max - y_min)) * h;
                let color = palette_color(colors, rnd(seed, base + 3));
                let hot = lighten(color, 0.35);
                let flash_p = (age / 220.0).clamp(0.0, 1.0);
                if flash_p < 1.0 {
                    let fa = (alpha * (1.0 - flash_p) * (1.0 - flash_p) * 0.85).clamp(0.0, 1.0);
                    if fa > 0.004 {
                        out.push(glow_el(
                            format!("fx-{prefix}-fw-flash-{b}"),
                            cx,
                            cy,
                            flash_size * (0.7 + 0.3 * (1.0 - flash_p)),
                            hot,
                            fa,
                        ));
                    }
                }
                let sec = age / 1000.0;
                let life_fade = (1.0 - age / life_ms).clamp(0.0, 1.0);
                for k in 0..per {
                    let ib = bu * 100_003 + (k as u32) * 5 + 11;
                    let r1 = rnd(seed, ib);
                    let r2 = rnd(seed, ib + 1);
                    let r3 = rnd(seed, ib + 2);
                    let r4 = rnd(seed, ib + 3);
                    let r5 = rnd(seed, ib + 4);
                    let ang = r1 * tau;
                    let mut v = speed_min + r2 * (speed_max - speed_min);
                    if k % 5 < 2 {
                        v *= inner_ratio;
                    }
                    let x = cx + ang.cos() * v * sec;
                    let y = cy + ang.sin() * v * sec + 0.5 * gravity * sec * sec;
                    let vx = ang.cos() * v;
                    let vy = ang.sin() * v + gravity * sec;
                    let sp = (vx * vx + vy * vy).sqrt().max(1.0);
                    let size = size_min + r3 * (size_max - size_min);
                    let twinkle = 0.62 + 0.38 * (age * 0.035 + r4 * tau).sin();
                    let a = (life_fade * alpha * twinkle).clamp(0.0, 1.0);
                    if a <= 0.004 {
                        continue;
                    }
                    let trail = trail_length * (0.4 + 0.6 * life_fade);
                    if trail > 1.0 {
                        let ta = (a * 0.45 * (0.7 + 0.3 * r5)).clamp(0.0, 1.0);
                        if ta > 0.004 {
                            out.push(glow_el(
                                format!("fx-{prefix}-fw-{b}-{k}-t"),
                                x - vx / sp * trail,
                                y - vy / sp * trail,
                                size * 1.5,
                                color,
                                ta,
                            ));
                        }
                    }
                    out.push(glow_el(format!("fx-{prefix}-fw-{b}-{k}"), x, y, size * 2.1, hot, a));
                }
            }
        }
        LayerKind::Meteors { count, side_spawn, diagonal, angle_deg, speed_min, speed_max, length, thickness, color, alpha, spawn_ms, life_ms } => {
            let n = share_count(*count, share, 1);
            let a = angle_deg.to_radians();
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let r7 = rnd(seed, iu * 7 + 7);
                let (dx, dy, x0, y0) = if *diagonal {
                    // Метеорный поток из левого верхнего угла в правый нижний:
                    // направление на правый нижний угол с лёгким разбросом.
                    // r2 общий с разбросом скорости (как в renderer.js) — паритет со студией.
                    let (ddx, ddy) = meteor_diagonal_dir(w, h, r2);
                    let x0 = -length * 0.35 + r3 * w * 0.24;
                    let y0 = -length * 0.35 + r4 * h * 0.16;
                    (ddx, ddy, x0, y0)
                } else {
                    let sign = if *side_spawn { if i % 2 == 0 { 1.0 } else { -1.0 } } else { 1.0 };
                    let ang = if *side_spawn { a * sign } else { a };
                    let (dx, dy) = (ang.sin(), ang.cos());
                    let x0 = if *side_spawn {
                        if sign > 0.0 { -0.08 + r3 * 0.44 } else { 0.64 + r3 * 0.44 }
                    } else {
                        -0.15 + r3 * 1.3
                    } * w;
                    let y0 = -30.0 - r4 * length * 0.5;
                    (dx, dy, x0, y0)
                };
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let v = speed_min + r2 * (speed_max - speed_min);
                let x = x0 + dx * v * sec;
                let y = y0 + dy * v * sec;
                if x < -length || x > w + length || y > h + length {
                    continue;
                }
                let life_fade = (1.0 - dt / life_ms).clamp(0.0, 1.0);
                let tail_len = length * (0.75 + 0.25 * r5);
                let head = thickness * (0.85 + 0.35 * r6);
                let al = (life_fade * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                if tail_len > 0.5 {
                    let mx = x - dx * tail_len / 2.0;
                    let my = y - dy * tail_len / 2.0;
                    let th = (head * 2.6).max(0.5);
                    out.push(
                        el().key(format!("fx-{prefix}-meteor-{i}-tail"))
                            .absolute(mx - tail_len / 2.0, my - th / 2.0)
                            .w(tail_len)
                            .h(th)
                            .pixels(spr_tail())
                            .pixels_tint(rgba(*color, (al * 0.92).clamp(0.0, 1.0)))
                            .rotate(dy.atan2(dx)),
                    );
                }
                let dust_a = (al * 0.55).clamp(0.0, 1.0);
                if dust_a > 0.004 {
                    let dl = tail_len * 0.42;
                    let px = x - dx * dl + (r7 - 0.5) * head * 1.5;
                    let py = y - dy * dl;
                    out.push(glow_el(format!("fx-{prefix}-meteor-{i}-dust"), px, py, head * 0.75, *color, dust_a));
                }
                let ga = (al * 0.9).clamp(0.0, 1.0);
                if ga > 0.004 {
                    out.push(glow_el(format!("fx-{prefix}-meteor-{i}-glow"), x, y, head * 3.3, *color, ga));
                }
                out.push(glow_el(format!("fx-{prefix}-meteor-{i}-core"), x, y, head * 1.25, lighten(*color, 0.78), al));
            }
        }
        LayerKind::Lightning { bolts, waves, interval_ms, spawn_ms, life_ms, x_min, x_max, y_top, y_bottom, segments, jitter, branches, thickness, color, alpha } => {
            let n = (*segments).max(3);
            for wi in 0..*waves {
                let wave_start = wi as f32 * interval_ms;
                for bi in 0..*bolts {
                    let idx = (wi as u32) * 1000 + (bi as u32) * 37;
                    let r1 = rnd(seed, idx + 1);
                    let r2 = rnd(seed, idx + 2);
                    let r3 = rnd(seed, idx + 3);
                    let start = wave_start + r1 * spawn_ms;
                    let dt = local_ms as f32 - start;
                    if dt < 0.0 || dt >= *life_ms {
                        continue;
                    }
                    let phase = dt / life_ms;
                    let flicker = if phase < 0.18 {
                        1.0
                    } else if phase < 0.36 {
                        0.35
                    } else if phase < 0.58 {
                        0.95
                    } else {
                        ((1.0 - phase) / 0.42).clamp(0.0, 1.0)
                    };
                    let al = (flicker * alpha).clamp(0.0, 1.0);
                    if al <= 0.004 {
                        continue;
                    }
                    let base_x = (x_min + r2 * (x_max - x_min)) * w;
                    let y0 = y_top * h;
                    let y1 = y_bottom * h;
                    let slant = (r3 - 0.5) * w * 0.07;
                    let mut verts: Vec<(f32, f32)> = Vec::with_capacity(n + 1);
                    for k in 0..=n {
                        let fr = k as f32 / n as f32;
                        let env = (pi * fr).sin().max(0.0).powf(0.7);
                        let jx = (rnd(seed, idx * 53 + (k as u32) * 3 + 5) - 0.5) * 2.0 * jitter * env;
                        let jy = (rnd(seed, idx * 53 + (k as u32) * 3 + 6) - 0.5) * jitter * 0.3 * env;
                        verts.push((base_x + slant * fr + jx, y0 + (y1 - y0) * fr + jy));
                    }
                    for k in 0..n {
                        let (ax, ay) = verts[k];
                        let (bx, by) = verts[k + 1];
                        push_bolt_segment(out, format!("fx-{prefix}-bolt-{wi}-{bi}-{k}"), ax, ay, bx, by, *thickness, *color, al);
                    }
                    let brs = *branches;
                    for br in 0..brs {
                        let bru = br as u32;
                        let rb1 = rnd(seed, idx * 97 + bru * 29 + 7);
                        let rb2 = rnd(seed, idx * 97 + bru * 29 + 8);
                        let rb3 = rnd(seed, idx * 97 + bru * 29 + 9);
                        let k0 = (2 + (rb1 * ((n as f32 - 4.0).max(1.0))).floor() as usize).min(n - 1);
                        let (mut bx, mut by) = verts[k0];
                        let sign = if rb2 < 0.5 { -1.0 } else { 1.0 };
                        let bseg = 4usize;
                        let step_y = ((y1 - y0) / n as f32) * 0.72;
                        for q in 1..=bseg {
                            let qu = q as u32;
                            let nx = bx + sign * (8.0 + rb3 * 10.0)
                                + (rnd(seed, idx * 131 + bru * 17 + qu * 3 + 1) - 0.5) * jitter * 0.55;
                            let ny = by + step_y
                                + (rnd(seed, idx * 131 + bru * 17 + qu * 3 + 2) - 0.5) * step_y * 0.4;
                            let th = thickness * 0.5 * (1.0 - (q as f32 / bseg as f32) * 0.35);
                            let ba = al * 0.75 * (1.0 - (q as f32 / (bseg as f32 + 1.0)) * 0.45);
                            push_bolt_segment(out, format!("fx-{prefix}-br-{wi}-{bi}-{br}-{q}"), bx, by, nx, ny, th, *color, ba);
                            bx = nx;
                            by = ny;
                        }
                    }
                    if flicker > 0.5 {
                        let (tx, ty) = verts[n];
                        let ga = (al * 0.35).clamp(0.0, 1.0);
                        if ga > 0.004 {
                            out.push(glow_el(format!("fx-{prefix}-bolt-{wi}-{bi}-tipg"), tx, ty, thickness * 10.0, *color, ga));
                        }
                        let ca = (al * 0.7).clamp(0.0, 1.0);
                        if ca > 0.004 {
                            out.push(glow_el(format!("fx-{prefix}-bolt-{wi}-{bi}-tip"), tx, ty, thickness * 3.5, lighten(*color, 0.8), ca));
                        }
                    }
                }
            }
        }
        LayerKind::Confetti { count, colors, size_min, size_max, speed_min, speed_max, sway_px, sway_cycles, spin_cycles, alpha, fade, ratio, safe_radius } => {
            let n = share_count(*count, share, 2);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let r7 = rnd(seed, iu * 7 + 7);
                let size = size_min + r3 * (size_max - size_min);
                let ph = (size * ratio).max(2.0);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 20.0) + theta.sin() * sway_px;
                let y = -40.0 + phase * (h + 80.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + ph / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let spin = (p * spin_cycles + r6) * tau;
                let sx = 0.22 + 0.78 * (spin * 2.0).cos().abs();
                let angle = spin * 0.35 + (theta + 1.1).sin() * 0.55;
                let color = palette_color(colors, r7);
                let al = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                out.push(paper_el(format!("fx-{prefix}-conf-{i}"), x + size / 2.0, y + ph / 2.0, size, ph, angle, sx, color, al));
            }
        }
        LayerKind::Stars { count, colors, size_min, size_max, spawn_ms, life_ms, x_min, x_max, y_min, y_max, center_radius, five_point_ratio, alpha } => {
            let n = share_count(*count, share, 1);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let r6 = rnd(seed, iu * 6 + 6);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let lp = dt / life_ms;
                let x = (x_min + r2 * (x_max - x_min)) * w;
                let y = (y_min + r3 * (y_max - y_min)) * h;
                if *center_radius > 0.0 && (x - w / 2.0).hypot(y - h / 2.0) < *center_radius {
                    continue;
                }
                let env = (pi * lp).sin();
                let size = (size_min + r4 * (size_max - size_min)) * env.max(0.0).powf(0.75);
                if size < 1.0 {
                    continue;
                }
                let al = (env.max(0.0).powf(0.8) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                let color = palette_color(colors, r5);
                if r6 < *five_point_ratio {
                    out.push(sprite_star5(format!("fx-{prefix}-star5-{i}"), x, y, size, color, al));
                } else {
                    out.push(sprite_star4(format!("fx-{prefix}-star4-{i}"), x, y, size, color, al));
                }
            }
        }
        LayerKind::Fountain { count, start_radius, angle_min, angle_max, speed_min, speed_max, gravity, size_min, size_max, spin_speed, glow, alpha, spawn_ms, life_ms } => {
            let n = share_count(*count, share, 1);
            // Фонтан начинается из области карточки дропа (её центр по X и нижний край),
            // если она есть; иначе — из центра экрана (предпросмотр без карточки).
            let (ox, oy) = origin.unwrap_or((w / 2.0, h / 2.0));
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let r6 = rnd(seed, iu * 6 + 6);
                let start = r1 * spawn_ms;
                let dt = local_ms as f32 - start;
                if dt < 0.0 || dt >= *life_ms {
                    continue;
                }
                let sec = dt / 1000.0;
                let ang = (angle_min + r2 * (angle_max - angle_min)).to_radians();
                let v = speed_min + r3 * (speed_max - speed_min);
                let sx0 = ox + ang.cos() * start_radius;
                let sy0 = oy + ang.sin() * start_radius;
                let x = sx0 + ang.cos() * v * sec;
                let y = sy0 + ang.sin() * v * sec + 0.5 * gravity * sec * sec;
                let size = size_min + r4 * (size_max - size_min);
                let dir = if r6 < 0.5 { -1.0 } else { 1.0 };
                let spin = (r5 - 0.5) * tau + spin_speed * sec * dir;
                let lp = dt / life_ms;
                let edge = ((1.0 - lp) / 0.25).clamp(0.0, 1.0);
                let al = (edge * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                if *glow > 0.0 {
                    let ga = (al * glow * 0.65).clamp(0.0, 1.0);
                    if ga > 0.004 {
                        out.push(glow_el(
                            format!("fx-{prefix}-fount-{i}-g"),
                            x,
                            y,
                            size * 0.95,
                            Rgb { r: 1.0, g: 0.82, b: 0.4 },
                            ga,
                        ));
                    }
                }
                let cw = size;
                let ch = size * 0.96;
                out.push(
                    el().key(format!("fx-{prefix}-fount-{i}"))
                        .absolute(x - cw / 2.0, y - ch / 2.0)
                        .w(cw)
                        .h(ch)
                        .pixels(crate::assets::gold())
                        .opacity(al)
                        .rotate(spin),
                );
            }
        }
        LayerKind::Loot { count, speed_min, speed_max, size_min, size_max, sway_px, sway_cycles, tilt_deg, alpha, fade, safe_radius } => {
            let icons: [&'static Pixels; 5] = [
                crate::assets::trophy(),
                crate::assets::gear(),
                crate::assets::consumable(),
                crate::assets::resource(),
                crate::assets::items(),
            ];
            let n = share_count(*count, share, 1);
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 7 + 1);
                let r2 = rnd(seed, iu * 7 + 2);
                let r3 = rnd(seed, iu * 7 + 3);
                let r4 = rnd(seed, iu * 7 + 4);
                let r5 = rnd(seed, iu * 7 + 5);
                let r6 = rnd(seed, iu * 7 + 6);
                let r7 = rnd(seed, iu * 7 + 7);
                let size = size_min + r3 * (size_max - size_min);
                let speed = speed_min + r2 * (speed_max - speed_min);
                let phase = fract(p * speed + r4);
                let theta = (p * sway_cycles + r5) * tau;
                let x = 10.0 + r1 * (w - size - 26.0) + theta.sin() * sway_px;
                let y = -size * 2.0 + phase * (h + size * 4.0);
                let dx = x + size / 2.0 - w / 2.0;
                let dy = y + size / 2.0 - h / 2.0;
                if (dx * dx + dy * dy).sqrt() < *safe_radius {
                    continue;
                }
                let al = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                let angle = (theta + 0.9 + r6 * 1.4).sin() * tilt_deg.to_radians();
                let idx = (((r7 * 5.0).floor() as isize).rem_euclid(5)) as usize;
                out.push(
                    el().key(format!("fx-{prefix}-loot-{i}"))
                        .absolute(x, y)
                        .w(size)
                        .h(size)
                        .pixels(icons[idx])
                        .opacity(al)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Vortex { count, radius_start, radius_end, turns, wobble_px, size_min, size_max, spin_cycles, clockwise, alpha, fade } => {
            let n = share_count(*count, share, 1);
            let dir = if *clockwise { 1.0 } else { -1.0 };
            for i in 0..n {
                let iu = i as u32;
                let r1 = rnd(seed, iu * 6 + 1);
                let r2 = rnd(seed, iu * 6 + 2);
                let r3 = rnd(seed, iu * 6 + 3);
                let r4 = rnd(seed, iu * 6 + 4);
                let r5 = rnd(seed, iu * 6 + 5);
                let theta = r1 * tau + dir * p * turns * tau;
                let radius = radius_start
                    + (radius_end - radius_start) * ease_out_cubic(p)
                    + (p * 2.0 * tau + r2 * tau).sin() * wobble_px;
                let x = w / 2.0 + theta.cos() * radius;
                let y = h / 2.0 + theta.sin() * radius;
                let size = size_min + r3 * (size_max - size_min);
                let al = ((1.0 - p * fade) * alpha).clamp(0.0, 1.0);
                if al <= 0.004 {
                    continue;
                }
                let self_dir = if r5 < 0.5 { -1.0 } else { 1.0 };
                let angle = theta + std::f32::consts::FRAC_PI_2 + (r4 - 0.5) * 0.9 + p * spin_cycles * tau * self_dir;
                out.push(
                    el().key(format!("fx-{prefix}-vortex-{i}"))
                        .absolute(x - size / 2.0, y - size / 2.0)
                        .w(size)
                        .h(size)
                        .pixels(crate::assets::card())
                        .opacity(al)
                        .rotate(angle),
                );
            }
        }
        LayerKind::Flash { color, alpha, fade_p } => {
            let u = (p / fade_p.max(0.0001)).clamp(0.0, 1.0);
            let a = alpha * (1.0 - u) * (1.0 - u);
            if a <= 0.004 {
                return;
            }
            out.push(
                el().key(format!("fx-{prefix}-flash"))
                    .absolute(0.0, 0.0)
                    .w(w)
                    .h(h)
                    .fill(rgba(*color, a)),
            );
        }
    }
}

/// Полное окно эффекта (оверлей): все активные burst'ы + баннер последнего дропа.
pub fn view(s: &crate::hud::State, _: &mut Cx<crate::hud::State>) -> El {
    let active: Vec<&FxBurst> = s
        .fx
        .bursts
        .iter()
        .filter(|b| b.started.elapsed() < Duration::from_millis(b.active_ms))
        .collect();
    let Some(latest) = active.last().copied() else {
        return el().key("fx-empty").w_full().h_full();
    };
    let burst_n = active.len();
    // При потоке дропов делим частицы между вспышками, чтобы кадр не рос.
    let share = match burst_n {
        0 | 1 => 1.0,
        2 => 0.75,
        _ => 0.5,
    };
    let (w, h) = screen();
    // Источник фонтана монет — карточка дропа (центр по X, нижний край), с учётом
    // её масштаба и смещения из настроек.
    let layout = banner_layout(w, h, &s.fx);
    let fountain_origin = Some(fountain_origin(&layout));
    let mut root = col().key("fx-root").w_full().h_full();
    for (bi, burst) in active.iter().enumerate() {
        let elapsed = burst.started.elapsed().as_millis() as u64;
        let base_seed = burst.seed as u32;
        for (ei, eff) in burst.effects.iter().enumerate() {
            let eff_seed = effect_seed(base_seed, ei);
            let prefix = format!("b{bi}e{ei}");
            for el in effect_elements(eff, elapsed, w, h, eff_seed, share, burst.intensity, &prefix, fountain_origin) {
                root.push_child(el);
            }
        }
    }
    if let Some(card) = drop_card(latest, w, h, &s.fx) {
        root.push_child(card);
    }
    if s.fx.thanks_enabled {
        for (bi, burst) in active.iter().enumerate() {
            let elapsed = burst.started.elapsed().as_millis() as u64;
            for (slot, nick) in burst.thanks.iter().enumerate() {
                if let Some(t) = thanks_text(bi, slot, nick, elapsed, w, h) {
                    root.push_child(t);
                }
            }
        }
    }
    root
}

const THANKS_MS: u64 = 2_600;
const THANKS_SHOW_MS: u64 = 1_700;
const THANKS_STAGGER_MS: u64 = 260;
/// Позиции «Спасибо, <ник>!» по краям (доли экрана): правый верх, левый верх-середина, правый низ.
const THANKS_ANCHORS: [(f32, f32); 3] = [(0.86, 0.20), (0.14, 0.42), (0.88, 0.66)];
const THANKS_MAX_ALPHA: f32 = 0.62;

/// Надпись «Спасибо, <ник>!» без фона и панели: полупрозрачный текст красивым шрифтом
/// на периферии экрана, лёгкий подъём вверх, плавное появление/затухание.
fn thanks_text(idx: usize, slot: usize, nick: &str, elapsed_ms: u64, w: f32, h: f32) -> Option<El> {
    if elapsed_ms >= THANKS_MS || nick.trim().is_empty() || slot >= 3 {
        return None;
    }
    let start = slot as u64 * THANKS_STAGGER_MS;
    if elapsed_ms < start {
        return None;
    }
    let local = elapsed_ms - start;
    if local >= THANKS_SHOW_MS {
        return None;
    }
    let t_in = (local as f32 / 250.0).clamp(0.0, 1.0);
    let e = ease_out_cubic(t_in);
    let out = ((THANKS_SHOW_MS - local) as f32 / 500.0).clamp(0.0, 1.0);
    let alpha = e.min(out) * THANKS_MAX_ALPHA;
    if alpha <= 0.004 {
        return None;
    }
    let drift = -(local as f32 / THANKS_SHOW_MS as f32) * 10.0;
    let (ax, ay) = THANKS_ANCHORS[slot % 3];
    let bw = 360.0f32;
    let bh = 44.0f32;
    let x = (w * ax - bw / 2.0).clamp(8.0, (w - bw - 8.0).max(8.0));
    let y = (h * ay - bh / 2.0 + drift).clamp(8.0, (h - bh - 8.0).max(8.0));
    let inner = row()
        .w(bw)
        .h(bh)
        .items_center()
        .justify_center()
        .gap(8.0)
        .child(el().w(16.0).h(16.0).pixels(spr_star4()).pixels_tint(Color { r: 0.949, g: 0.788, b: 0.329, a: 0.9 }))
        .child(
            text(format!("Спасибо, {nick}!"))
                .font(TextStyle::new(23.0, 700.0).family(Family::Named(BANNER_SERIF)))
                .color(Color { r: 1.0, g: 0.953, b: 0.84, a: 1.0 })
                .truncate(),
        );
    Some(col().key(format!("fx-thanks-{idx}-{slot}")).absolute(x, y).opacity(alpha).child(inner))
}

/// Иконка слева в карточке дропа (по эффектам текущего дропа).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BannerIcon {
    Card,
    Gold,
    Trophy,
    Gear,
    Consumable,
    Resource,
    Bag,
}

/// Иконка типа предмета: приоритет — категория из движка (реальный тип предмета),
/// иначе (предпросмотр/старые сообщения) — по выбранным эффектам дропа.
pub(crate) fn banner_icon(category: Option<&str>, effects: &[Effect]) -> BannerIcon {
    if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty()) {
        return match cat {
            "Карта" | "Карты" => BannerIcon::Card,
            "Трофей" | "Трофеи" => BannerIcon::Trophy,
            "Экипировка" | "Оружие" => BannerIcon::Gear,
            "Расходник" | "Расходники" => BannerIcon::Consumable,
            "Ресурс" | "Ресурсы" => BannerIcon::Resource,
            _ => BannerIcon::Bag,
        };
    }
    for eff in effects {
        match eff.id.as_str() {
            "cards" | "card_vortex" => return BannerIcon::Card,
            "coins" | "coin_fountain" => return BannerIcon::Gold,
            "loot_rain" => return BannerIcon::Bag,
            _ => {}
        }
    }
    for eff in effects {
        for layer in &eff.layers {
            match layer.kind {
                LayerKind::Cards { .. } | LayerKind::Vortex { .. } => return BannerIcon::Card,
                LayerKind::Coins { .. } | LayerKind::Fountain { .. } => return BannerIcon::Gold,
                LayerKind::Loot { .. } => return BannerIcon::Bag,
                _ => {}
            }
        }
    }
    BannerIcon::Trophy
}

fn banner_pixels(icon: BannerIcon) -> &'static Pixels {
    match icon {
        BannerIcon::Card => crate::assets::card(),
        BannerIcon::Gold => crate::assets::gold(),
        BannerIcon::Trophy => crate::assets::trophy(),
        BannerIcon::Gear => crate::assets::gear(),
        BannerIcon::Consumable => crate::assets::consumable(),
        BannerIcon::Resource => crate::assets::resource(),
        BannerIcon::Bag => crate::assets::items(),
    }
}

const BANNER_SERIF: &str = "Palatino Linotype, Georgia, Times New Roman, serif";
const BANNER_W: f32 = 700.0;
const BANNER_H: f32 = 120.0;

/// Геометрия карточки дропа на экране w×h с учётом масштаба и смещения из настроек
/// (без анимации входа): левый верх, ширина и высота видимой карточки.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BannerLayout {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn banner_layout(w: f32, h: f32, fx: &FxState) -> BannerLayout {
    let bw = (BANNER_W * fx.card_scale).max(1.0);
    let bh = (BANNER_H * fx.card_scale).max(1.0);
    let x = ((w - bw) / 2.0 + fx.card_offset_x).clamp(8.0, (w - bw - 8.0).max(8.0));
    let y = (h * 0.10).max(44.0) + fx.card_offset_y;
    let y = y.clamp(8.0, (h - bh - 8.0).max(8.0));
    BannerLayout { x, y, w: bw, h: bh }
}

/// Направление диагонального метеора из левого верхнего угла в правый нижний
/// (с небольшим случайным разбросом угла ±7°).
fn meteor_diagonal_dir(w: f32, h: f32, r: f32) -> (f32, f32) {
    let len = (w * w + h * h).sqrt().max(1.0);
    let (ux, uy) = (w / len, h / len);
    let jitter = (r - 0.5) * 0.24;
    let (sj, cj) = jitter.sin_cos();
    (ux * cj - uy * sj, ux * sj + uy * cj)
}

/// Точка старта фонтана монет — центр X и нижний край видимой карточки дропа
/// (`banner_layout` уже учитывает масштаб/смещение и зажим в экран).
fn fountain_origin(layout: &BannerLayout) -> (f32, f32) {
    (layout.x + layout.w / 2.0, layout.y + layout.h)
}

/// Центр `(cx, cy)` и итоговый масштаб видимой карточки на момент входа `e` (0..1).
/// Rune `.scale()` масштабирует вокруг центра layout-бокса (700×120), поэтому центр
/// ставим в центр `layout` — иначе при масштабе ≠100% карточка съезжает по Y
/// относительно `banner_layout`, зажима в экран и точки старта фонтана.
/// `(1-e)*30` — подъезд сверху, как в студии (`FX.banner`).
fn card_geometry(layout: &BannerLayout, e: f32, user_scale: f32) -> (f32, f32, f32) {
    let e = e.clamp(0.0, 1.0);
    let scale = user_scale * (0.92 + 0.08 * e);
    let cx = layout.x + layout.w / 2.0;
    let cy = layout.y + layout.h / 2.0 - (1.0 - e) * 30.0;
    (cx, cy, scale)
}

/// Карточка дропа в стиле Royal Quest (верхняя часть экрана, центр свободен).
fn drop_card(latest: &FxBurst, w: f32, h: f32, fx: &FxState) -> Option<El> {
    let active_ms = latest.active_ms.max(1);
    let elapsed_ms = latest.started.elapsed().as_millis() as u64;
    let p = (elapsed_ms as f32 / active_ms as f32).clamp(0.0, 1.0);
    if p >= 1.0 {
        return None;
    }
    let t_in = (elapsed_ms as f32 / 220.0).clamp(0.0, 1.0);
    let e = ease_out_cubic(t_in);
    let layout = banner_layout(w, h, fx);
    let (cx, cy, scale) = card_geometry(&layout, e, fx.card_scale);
    // Центр layout-бокса 700×120 ставим в `cy`; `.scale(scale)` сохраняет центр,
    // поэтому видимый бокс совпадает с [layout.y, layout.y + layout.h].
    let y_top = cy - BANNER_H / 2.0;
    let alpha = ((1.0 - p) * 2.4).clamp(0.0, 1.0);
    let icon = banner_icon(latest.category.as_deref(), &latest.effects);
    let accent = match icon {
        BannerIcon::Gold => Rgb { r: 1.0, g: 0.82, b: 0.4 },
        BannerIcon::Card => Rgb { r: 0.663, g: 0.863, b: 1.0 },
        BannerIcon::Gear => Rgb { r: 0.65, g: 0.78, b: 0.95 },
        BannerIcon::Consumable => Rgb { r: 0.95, g: 0.48, b: 0.42 },
        BannerIcon::Resource => Rgb { r: 0.62, g: 0.86, b: 0.55 },
        _ => GOLD,
    };
    let pulse = 0.55 + 0.45 * ((elapsed_ms as f32) * 0.008).sin();
    // Иконка предмета из item_icons.db, если она есть; иначе — стандартная иконка типа.
    let item_px = crate::item_icons::icon_for(&latest.name);
    let px = item_px.unwrap_or_else(|| banner_pixels(icon));
    let (iw, ih) = px.size();
    let ratio = iw as f32 / ih.max(1) as f32;
    let (bw, bh) = if ratio >= 1.0 { (62.0, 62.0 / ratio) } else { (62.0 * ratio, 62.0) };

    let gold_top = Color { r: 0.957, g: 0.839, b: 0.518, a: 1.0 };
    let gold_bottom = Color { r: 0.525, g: 0.376, b: 0.122, a: 1.0 };
    let panel = Color { r: 0.084, g: 0.092, b: 0.122, a: 0.95 };
    let glow_r = 80.0f32;
    let glow_a = (0.55 * pulse * 0.75).clamp(0.0, 1.0);

    let slot = col()
        .key("drop-slot")
        .w(88.0)
        .h(88.0)
        .items_center()
        .justify_center()
        .child(
            el().absolute(-(glow_r - 44.0), -(glow_r - 44.0))
                .w(glow_r * 2.0)
                .h(glow_r * 2.0)
                .pixels(spr_glow())
                .pixels_tint(rgba(accent, glow_a)),
        )
        .child(
            col()
                .key("drop-slot-frame")
                .w(88.0)
                .h(88.0)
                .items_center()
                .justify_center()
                .radius(12.0)
                .fill(Color { r: 0.06, g: 0.07, b: 0.10, a: 0.96 })
                .border_gradient(2.0, gold_top, gold_bottom)
                .child(el().key("drop-icon").w(bw).h(bh).pixels(px)),
        );

    let info = col()
        .key("drop-info")
        .grow(1.0)
        .gap(3.0)
        .justify_center()
        .child(
            text("ДОРОГОЙ ДРОП")
                .font(TextStyle::new(15.0, 700.0).family(Family::Named(BANNER_SERIF)).tracking(2.4))
                .color(rgba(GOLD, 1.0)),
        )
        .child(el().w(544.0).h(1.0).fill(rgba(GOLD, 0.32)))
        .child(
            text(latest.name.clone())
                .font(TextStyle::new(34.0, 700.0).family(Family::Named(BANNER_SERIF)))
                .color(Color { r: 1.0, g: 0.965, b: 0.863, a: 1.0 })
                .truncate(),
        );

    let inner_line = Color { r: 1.0, g: 0.922, b: 0.667, a: 0.18 };
    let content = row()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .child(slot)
        .child(info);
    let card = col()
        .key("fx-drop-card")
        .w(700.0)
        .h(120.0)
        .radius(14.0)
        .fill(panel)
        .border_gradient(2.5, gold_top, gold_bottom)
        .scale(scale)
        .opacity(alpha)
        .child(
            el().key("drop-inner-line")
                .absolute(6.0, 6.0)
                .w(688.0)
                .h(108.0)
                .radius(10.0)
                .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
                .border_gradient(1.0, inner_line, inner_line),
        )
        .child(content);

    Some(
        col().key("fx-banner")
            .absolute(cx - w / 2.0, y_top)
            .w_full()
            .items_center()
            .child(card),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_blocks_cheap_drops() {
        let mut fx = FxState::default();
        fx.configure(1000, 2.2, 1.0);
        assert!(!fx.trigger("дешёвый", 500, "cards"));
        assert!(fx.started.is_none());
        assert!(fx.trigger("дорогой", 1000, "cards"));
        assert!(fx.started.is_some());
    }

    #[test]
    fn rapid_drops_keep_bursts_and_cap_them() {
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        for i in 0..10 {
            assert!(fx.trigger(&format!("дроп-{i}"), 1000, "cards"));
        }
        assert_eq!(fx.bursts.len(), MAX_BURSTS);
        assert_eq!(fx.name, "дроп-9");
        assert_eq!(fx.total, 1000);
        assert_eq!(fx.active_ms, 2200);
        assert_eq!(fx.bursts.last().map(|b| b.name.as_str()), Some("дроп-9"));
        for b in &fx.bursts {
            assert_eq!(b.active_ms, 2200);
        }
    }

    #[test]
    fn cheap_drop_does_not_create_burst() {
        let mut fx = FxState::default();
        fx.configure(100, 2.2, 1.0);
        assert!(!fx.trigger("дешёвый", 50, "cards"));
        assert!(fx.bursts.is_empty());
        assert!(fx.started.is_none());
    }

    #[test]
    fn duration_grows_for_expensive_drop() {
        let mut fx = FxState::default();
        fx.configure(0, 3.0, 1.0);
        fx.trigger("обычный", 1000, "cards");
        assert_eq!(fx.active_ms, 3000);
        fx.trigger("дорогой", EXPENSIVE, "cards");
        assert_eq!(fx.active_ms, 5000);
    }

    fn embedded_effects() -> Vec<Effect> {
        EMBEDDED
            .iter()
            .filter_map(|(id, text)| {
                let raw: Json = serde_json::from_str(text).ok()?;
                parse_effect(&raw, id, id)
            })
            .collect()
    }

    #[test]
    fn intensity_scales_real_particle_counts() {
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "cards")
            .expect("встроенный cards");
        let count = |intensity: f32| -> usize {
            [100u64, 300, 500, 700, 900, 1100, 1300, 1500, 1700, 1900]
                .iter()
                .map(|&t| effect_elements(&eff, t, 1920.0, 1080.0, 12345, 1.0, intensity, "b0", None).len())
                .sum()
        };
        let low = count(0.5);
        let mid = count(1.0);
        let high = count(2.0);
        assert!(low > 0, "при 50% частицы должны быть");
        assert!(low < mid, "50% ({low}) < 100% ({mid})");
        assert!(mid < high, "100% ({mid}) < 200% ({high})");
        assert_eq!(count(0.0), low, "интенсивность ограничена снизу 0.5");
        assert_eq!(count(9.0), high, "интенсивность ограничена сверху 2.0");
    }

    #[test]
    fn embedded_catalog_has_all_effect_types() {
        let effects = embedded_effects();
        for id in [
            "rings", "cards", "coins", "sparks", "fireworks", "meteors", "lightning",
            "confetti", "stars", "coin_fountain", "loot_rain", "card_vortex", "flash",
        ] {
            assert!(effects.iter().any(|e| e.id == id), "нет встроенного эффекта {id}");
            assert!(catalog_info().iter().any(|(x, _)| x == id), "нет эффекта {id} в каталоге");
        }
        for eff in &effects {
            assert!(!eff.layers.is_empty(), "у {} нет слоёв", eff.id);
            assert!((300..=10000).contains(&eff.duration_ms), "длительность {}", eff.id);
            // Длительности встроенных эффектов не длиннее DURATION_MS, чтобы не менять
            // базовое поведение active_ms (2200 мс).
            assert!(eff.duration_ms <= DURATION_MS, "{} длиннее базовой", eff.id);
        }
    }

    #[test]
    fn ids_split_join_toggle_and_labels() {
        assert_eq!(join_ids(&[]), "none");
        assert_eq!(join_ids(&["Cards".into(), "coins".into(), "cards".into()]), "cards,coins");
        assert_eq!(split_ids("cards, coins, none"), vec!["cards".to_string(), "coins".to_string()]);
        assert_eq!(split_ids("cards2, rings, rings"), vec!["rings".to_string()]);
        assert!(has_id("cards,coins", "coins"));
        assert!(!has_id("cards,coins", "rings"));
        assert!(has_id("cards2", "rings"));
        assert_eq!(toggle_id("cards2", "rings"), "none");
        assert_eq!(toggle_id("cards2", "coins"), "rings,coins");
        assert_eq!(toggle_id("cards,coins", "coins"), "cards");
        assert_eq!(toggle_id("cards", "coins"), "cards,coins");
        assert_eq!(toggle_id("cards", "cards"), "none");
        assert_eq!(label_for_ids("none"), "нет");
        assert_eq!(label_for_ids("cards,coins"), "карты + монеты");
        assert_eq!(label_for_ids("cards2"), "кольца");
        assert_eq!(label_for_ids("unknown"), "нет");
    }

    #[test]
    fn resolve_kind_supports_multiple_and_falls_back_to_rings() {
        let both = resolve_kind("cards,coins");
        assert_eq!(both.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["cards", "coins"]);
        let dedup = resolve_kind("cards,cards");
        assert_eq!(dedup.len(), 1);
        let fallback = resolve_kind("unknown_id");
        assert_eq!(fallback.first().map(|e| e.id.as_str()), Some("rings"));
        let legacy = resolve_kind("cards2");
        assert_eq!(legacy.first().map(|e| e.id.as_str()), Some("rings"));
        assert!(resolve_kind("none").is_empty());
        assert!(resolve_kind("").is_empty());
    }

    #[test]
    fn trigger_resolves_combined_kind_and_keeps_effect_duration() {
        let mut fx = FxState::default();
        fx.configure(0, 1.0, 1.0);
        assert!(fx.trigger("комбо", 1000, "cards, coins"));
        let burst = fx.bursts.last().unwrap();
        assert_eq!(burst.effects.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["cards", "coins"]);
        // Длительность эффекта (2200) больше настроенной (1000) — берём максимум.
        assert_eq!(burst.active_ms, 2200);
    }

    #[test]
    fn every_embedded_effect_builds_elements_at_multiple_times() {
        for eff in &embedded_effects() {
            let mut total = 0usize;
            for t in [0u64, 60, 150, 300, 450, 600, 800, 1100, 1500, eff.duration_ms.saturating_sub(50)] {
                let els = effect_elements(eff, t, 1920.0, 1080.0, 12345, 1.0, 1.0, "b0", None);
                total += els.len();
            }
            assert!(total > 0, "эффект {} не рисует ни одного элемента", eff.id);
        }
    }

    #[test]
    fn multi_effect_elements_are_deterministic_for_same_seed() {
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "sparks")
            .expect("встроенный sparks");
        let a = effect_elements(&eff, 300, 1920.0, 1080.0, 777, 1.0, 1.0, "x", None);
        let b = effect_elements(&eff, 300, 1920.0, 1080.0, 777, 1.0, 1.0, "x", None);
        assert_eq!(a.len(), b.len());
        assert!(!a.is_empty());
    }

    #[test]
    fn banner_icon_maps_category_and_effect_themes() {
        // Категория из движка имеет приоритет: иконка типа предмета.
        assert_eq!(banner_icon(Some("Карта"), &[]), BannerIcon::Card);
        assert_eq!(banner_icon(Some("Трофей"), &[]), BannerIcon::Trophy);
        assert_eq!(banner_icon(Some("Экипировка"), &[]), BannerIcon::Gear);
        assert_eq!(banner_icon(Some("Оружие"), &[]), BannerIcon::Gear);
        assert_eq!(banner_icon(Some("Расходник"), &[]), BannerIcon::Consumable);
        assert_eq!(banner_icon(Some("Ресурс"), &[]), BannerIcon::Resource);
        assert_eq!(banner_icon(Some("Неизвестно"), &[]), BannerIcon::Bag);
        assert_eq!(banner_icon(Some("Экипировка"), &resolve_kind("cards")), BannerIcon::Gear);
        // Без категории (предпросмотр/старые сообщения) — по эффектам дропа.
        assert_eq!(banner_icon(None, &resolve_kind("cards")), BannerIcon::Card);
        assert_eq!(banner_icon(None, &resolve_kind("card_vortex")), BannerIcon::Card);
        assert_eq!(banner_icon(None, &resolve_kind("coins")), BannerIcon::Gold);
        assert_eq!(banner_icon(None, &resolve_kind("coin_fountain")), BannerIcon::Gold);
        assert_eq!(banner_icon(None, &resolve_kind("loot_rain")), BannerIcon::Bag);
        assert_eq!(banner_icon(None, &resolve_kind("rings")), BannerIcon::Trophy);
        assert_eq!(banner_icon(None, &resolve_kind("cards,coins")), BannerIcon::Card);
        assert_eq!(banner_icon(None, &resolve_kind("coins,cards")), BannerIcon::Gold);
        // Карточка хранит категорию burst'а и строится для активного дропа.
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        assert!(fx.trigger_with_category("Клинок", 1000, "cards", Some("Экипировка")));
        let burst = fx.bursts.last().unwrap().clone();
        assert_eq!(burst.category.as_deref(), Some("Экипировка"));
        assert_eq!(banner_icon(burst.category.as_deref(), &burst.effects), BannerIcon::Gear);
        assert!(drop_card(&burst, 1920.0, 1080.0, &FxState::default()).is_some());
    }

    #[test]
    fn thanks_texts_and_burst_nicknames() {
        assert!(thanks_text(0, 0, "Murder", 0, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 0, "Murder", 20, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 0, "Murder", 500, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 0, "Murder", THANKS_SHOW_MS - 30, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 0, "Murder", THANKS_SHOW_MS, 1920.0, 1080.0).is_none());
        // Вторая надпись появляется с задержкой 260 мс в другом месте.
        assert!(thanks_text(0, 1, "Разлом", 100, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 1, "Разлом", 300, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 2, "WitherBlade", 600, 1920.0, 1080.0).is_some());
        assert!(thanks_text(0, 3, "Лишний", 600, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 0, "   ", 500, 1920.0, 1080.0).is_none());
        assert!(thanks_text(0, 0, "Murder", 500, 200.0, 150.0).is_some());
        // Сразу три ника в разных местах за один дроп.
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        let nicks = vec!["Разлом".to_string(), "Murder".to_string(), "WitherBlade".to_string()];
        assert!(fx.trigger_with_category_thanks("Клинок", 1000, "cards", Some("Экипировка"), &nicks));
        let burst = fx.bursts.last().unwrap();
        assert_eq!(burst.thanks, nicks);
        assert_eq!(burst.category.as_deref(), Some("Экипировка"));
        assert!(burst.active_ms >= THANKS_MS, "окно оверлея должно быть не короче 2.6 с");
        assert!(fx.trigger("Карта", 1000, "cards"));
        assert!(fx.bursts.last().unwrap().thanks.is_empty());
        fx.set_thanks_enabled(false);
        assert!(!fx.thanks_enabled);
    }

    #[test]
    fn layer_with_delay_past_duration_is_skipped() {
        let raw: Json = serde_json::from_str(
            r#"{"id":"late","name":"Поздний","duration_ms":1000,
                "layers":[{"type":"flash","delay_ms":1000,"alpha":1.0},
                          {"type":"stars","delay_ms":500,"count":1,"spawn_ms":0,"life_ms":1000,
                           "size_min":10,"size_max":10,"x_min":0.5,"x_max":0.5,"y_min":0.5,"y_max":0.5,
                           "center_radius":0}]}"#,
        )
        .unwrap();
        let eff = parse_effect(&raw, "late", "late").unwrap();
        assert!(effect_elements(&eff, 0, 1920.0, 1080.0, 1, 1.0, 1.0, "p", None).is_empty());
        // Слой stars (delay 500) виден после 500 (один спрайт звезды); flash с
        // delay == duration не рисуется никогда (в т.ч. на 999 мс).
        let at_600 = effect_elements(&eff, 600, 1920.0, 1080.0, 1, 1.0, 1.0, "p", None);
        assert_eq!(at_600.len(), 1);
        let at_999 = effect_elements(&eff, 999, 1920.0, 1080.0, 1, 1.0, 1.0, "p", None);
        assert_eq!(at_999.len(), 1);
    }

    #[test]
    fn meteor_diagonal_points_from_top_left_to_bottom_right() {
        for r in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (dx, dy) = meteor_diagonal_dir(1920.0, 1080.0, r);
            assert!(dx > 0.2 && dy > 0.1, "вправо-вниз: dx={dx}, dy={dy}");
            assert!((dx * dx + dy * dy - 1.0).abs() < 1e-4, "единичный вектор");
        }
        // Без разброса — точно на правый нижний угол (вектор коллинеарен (w, h)).
        let (dx, dy) = meteor_diagonal_dir(1600.0, 900.0, 0.5);
        let norm = (dx * dx + dy * dy).sqrt();
        assert!((dx / norm * 900.0 - dy / norm * 1600.0).abs() < 1e-3);
    }

    #[test]
    fn banner_layout_applies_scale_offset_and_clamps_to_screen() {
        let mut fx = FxState::default();
        let base = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!((base.w, base.h), (700.0, 120.0));
        assert_eq!(base.x, (1920.0 - 700.0) / 2.0);
        assert_eq!(base.y, 108.0);
        // Масштаб 50% — видимая карточка 350×60, центрируется по X.
        fx.set_card_transform(0.5, 0.0, 0.0);
        let small = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!((small.w, small.h), (350.0, 60.0));
        assert_eq!(small.x, (1920.0 - 350.0) / 2.0);
        // Смещение сдвигает карточку, но не выпускает за экран.
        fx.set_card_transform(1.0, 200.0, -40.0);
        let moved = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!(moved.x, (1920.0 - 700.0) / 2.0 + 200.0);
        assert_eq!(moved.y, 108.0 - 40.0);
        fx.set_card_transform(1.0, -5000.0, 5000.0);
        let clamped = banner_layout(1920.0, 1080.0, &fx);
        assert_eq!(clamped.x, 8.0);
        assert_eq!(clamped.y, 1080.0 - 120.0 - 8.0);
        // Экстремальные значения настроек ограничиваются.
        fx.set_card_transform(9.0, f32::NAN, -100000.0);
        assert_eq!(fx.card_scale, 1.5);
        assert_eq!(fx.card_offset_x, 0.0);
        assert_eq!(fx.card_offset_y, -2000.0);

        // Видимый бокс карточки (`.scale()` в Rune масштабирует вокруг центра layout-бокса):
        // центр из card_geometry даёт [layout.y, layout.y + layout.h] при 50/100/150%,
        // нижний край совпадает с точкой старта фонтана.
        for us in [0.5, 1.0, 1.5] {
            let mut fx = FxState::default();
            fx.set_card_transform(us, 0.0, 0.0);
            let layout = banner_layout(1920.0, 1080.0, &fx);
            let (cx, cy, scale) = card_geometry(&layout, 1.0, us);
            let half_h = 60.0 * scale;
            assert!((cx - (layout.x + layout.w / 2.0)).abs() < 1e-3);
            assert!((cy - half_h - layout.y).abs() < 1e-3, "верх видимой = layout.y при {us}");
            assert!((cy + half_h - (layout.y + layout.h)).abs() < 1e-3, "низ видимой = layout.y+h при {us}");
            let fo = fountain_origin(&layout);
            assert!((fo.0 - cx).abs() < 1e-3);
            assert!((fo.1 - (cy + half_h)).abs() < 1e-3, "фонтан из нижнего края видимой карточки");
        }
        // Вход: при e=0 центр выше на 30 px и масштаб 92% от пользовательского.
        let layout = banner_layout(1920.0, 1080.0, &FxState::default());
        let (_, cy0, sc0) = card_geometry(&layout, 0.0, 1.0);
        let (_, cy1, sc1) = card_geometry(&layout, 1.0, 1.0);
        assert!((cy1 - cy0 - 30.0).abs() < 1e-3);
        assert!((sc0 - 0.92).abs() < 1e-4 && (sc1 - 1.0).abs() < 1e-4);
        // При экстремальном смещении и масштабе 50% видимый бокс остаётся в пределах экрана.
        let mut fx = FxState::default();
        fx.set_card_transform(0.5, 0.0, 5000.0);
        let layout = banner_layout(1920.0, 1080.0, &fx);
        let (_, cy, scale) = card_geometry(&layout, 1.0, 0.5);
        let half_h = 60.0 * scale;
        assert!(cy - half_h >= 8.0 - 1e-3, "верх в экране");
        assert!(cy + half_h <= 1080.0 - 8.0 + 1e-3, "низ в экране");
    }

    #[test]
    fn rings_render_elements() {
        // Smoke-тест: рендер колец не пуст (структуру наложения проверяет push_ring).
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "rings")
            .expect("встроенный rings");
        let els = effect_elements(&eff, 300, 1920.0, 1080.0, 7, 1.0, 1.0, "b0", None);
        assert!(!els.is_empty(), "кольца должны рисоваться");
        let keys: Vec<String> = els.iter().filter_map(|e| e.key_ref().map(str::to_string)).collect();
        assert!(keys.iter().any(|k| k.contains("ring-0")), "{keys:?}");
    }

    #[test]
    fn fountain_origin_is_banner_bottom_center_and_renders() {
        let mut fx = FxState::default();
        fx.set_card_transform(0.5, 100.0, 20.0);
        let layout = banner_layout(1920.0, 1080.0, &fx);
        // Точка старта фонтана = центр X и нижний край карточки (с учётом масштаба/смещения).
        let fo = fountain_origin(&layout);
        assert_eq!(fo, (layout.x + layout.w / 2.0, layout.y + layout.h));
        assert_eq!(layout.w, 350.0);
        assert!((fo.1 - (layout.y + 60.0)).abs() < 1e-3);
        // Рендер с origin и без него не падает и не пуст (smoke).
        let eff = embedded_effects()
            .into_iter()
            .find(|e| e.id == "coin_fountain")
            .expect("встроенный coin_fountain");
        let with_origin = effect_elements(&eff, 400, 1920.0, 1080.0, 3, 1.0, 1.0, "b0", Some(fo));
        let centered = effect_elements(&eff, 400, 1920.0, 1080.0, 3, 1.0, 1.0, "b0", None);
        assert!(!with_origin.is_empty() && !centered.is_empty());
    }
}
===== END FILE: ui-rune/src/fx.rs =====


===== FILE: ui-rune/src/hotkeys.rs (221 lines, 10132 bytes) =====
//! Горячие клавиши LootTrack: разбор и проверка комбинаций, чтение из
//! `settings.json` (`hotkeys.pause/toggle/panel`) и отображение в форме настроек.
//!
//! Сами комбинации регистрирует `main.rs` через Rune `register_shortcut`/
//! `unregister_shortcut`; здесь — только чистая логика без привязки к окну.

use serde_json::Value;
use rune::{KeyPlatform, Shortcut};

pub const DEFAULT_PAUSE: &str = "F9";
pub const DEFAULT_TOGGLE: &str = "F10";
pub const DEFAULT_PANEL: &str = "F11";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotkeys {
    /// Канонические строки Rune (`f9`, `ctrl+alt+p`).
    pub pause: String,
    pub toggle: String,
    pub panel: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            pause: "f9".to_string(),
            toggle: "f10".to_string(),
            panel: "f11".to_string(),
        }
    }
}

/// Подпись действия для сообщений об ошибках и интерфейса.
pub fn action_label(index: usize) -> &'static str {
    match index {
        0 => "Пауза",
        1 => "Показать/скрыть HUD",
        _ => "Панель",
    }
}

/// Разбирает комбинацию и возвращает каноническую запись Rune (`f9`,
/// `ctrl+alt+p`). Проверяет те же правила, что Rune при регистрации
/// (`Shortcut::require_modifier`): без модификатора можно только F1–F24 и
/// Print Screen, а для остальных клавиш нужен Ctrl, Alt или Super (Win);
/// одного Shift недостаточно. Ошибка — понятный текст для пользователя.
pub fn parse_hotkey(input: &str) -> Result<String, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("пустая комбинация".to_string());
    }
    let shortcut = Shortcut::parse_on(text, KeyPlatform::Windows)
        .map_err(|_| format!("неизвестная клавиша «{text}» (пример: F9 или ctrl+alt+p)"))?;
    if shortcut.require_modifier().is_err() {
        return Err(format!(
            "«{text}»: нужен Ctrl, Alt или Win (одного Shift недостаточно), либо выбери F1–F24"
        ));
    }
    Ok(shortcut.to_string())
}

/// Запись для поля формы: функциональные клавиши с заглавной `F` (`F9`,
/// `ctrl+alt+F8`), остальное — как в канонической строке.
pub fn display_hotkey(canonical: &str) -> String {
    canonical
        .split('+')
        .map(|part| {
            if part.len() >= 2
                && part.starts_with('f')
                && part[1..].chars().all(|c| c.is_ascii_digit())
            {
                part.to_ascii_uppercase()
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Проверяет все три комбинации: синтаксис, допустимость без модификатора,
/// различие между действиями. Возвращает канонические строки.
pub fn validate(pause: &str, toggle: &str, panel: &str) -> Result<Hotkeys, String> {
    let parse = |index: usize, value: &str| {
        parse_hotkey(value).map_err(|err| format!("{}: {err}", action_label(index)))
    };
    let parsed = Hotkeys {
        pause: parse(0, pause)?,
        toggle: parse(1, toggle)?,
        panel: parse(2, panel)?,
    };
    let values = [&parsed.pause, &parsed.toggle, &parsed.panel];
    for (i, a) in values.iter().enumerate() {
        for (j, b) in values.iter().enumerate().skip(i + 1) {
            if a == b {
                return Err(format!(
                    "{} и {}: комбинация {} указана дважды",
                    action_label(i),
                    action_label(j),
                    display_hotkey(a)
                ));
            }
        }
    }
    Ok(parsed)
}

impl Hotkeys {
    /// Читает `settings.hotkeys`; отсутствующее/невалидное значение заменяется
    /// дефолтом (`F9`/`F10`/`F11`). Дубликаты (например, после ручной правки
    /// `settings.json`) разрешаются по порядку действий: занятая комбинация
    /// заменяется дефолтом этого действия или первой свободной дефолтной.
    pub fn from_settings(settings: &Value) -> Self {
        let raw = settings.get("hotkeys");
        let defaults = ["f9", "f10", "f11"];
        let field = |index: usize, key: &str| {
            raw.and_then(|h| h.get(key))
                .and_then(Value::as_str)
                .and_then(|s| parse_hotkey(s).ok())
                .unwrap_or_else(|| defaults[index].to_string())
        };
        let candidates = [field(0, "pause"), field(1, "toggle"), field(2, "panel")];
        let mut used: Vec<String> = Vec::new();
        let mut chosen = [String::new(), String::new(), String::new()];
        for (index, candidate) in candidates.into_iter().enumerate() {
            let mut pick = candidate;
            if used.contains(&pick) {
                pick = defaults[index].to_string();
            }
            if used.contains(&pick) {
                pick = defaults
                    .iter()
                    .find(|fallback| !used.contains(&fallback.to_string()))
                    .map(|fallback| fallback.to_string())
                    .unwrap_or(pick);
            }
            used.push(pick.clone());
            chosen[index] = pick;
        }
        Self {
            pause: chosen[0].clone(),
            toggle: chosen[1].clone(),
            panel: chosen[2].clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validate_normalizes_and_displays_hotkeys() {
        let keys = validate("F9", "F10", "F11").unwrap();
        assert_eq!(keys, Hotkeys::default());
        assert_eq!(display_hotkey(&keys.pause), "F9");
        assert_eq!(display_hotkey(&keys.toggle), "F10");
        assert_eq!(display_hotkey(&keys.panel), "F11");

        let custom = validate("Ctrl+Alt+F8", "ctrl+shift+h", "print").unwrap();
        assert_eq!(custom.pause, "ctrl+alt+f8");
        assert_eq!(custom.toggle, "ctrl+shift+h");
        assert_eq!(custom.panel, "printscreen");
        assert_eq!(display_hotkey(&custom.pause), "ctrl+alt+F8");
        assert_eq!(display_hotkey(&custom.toggle), "ctrl+shift+h");
    }

    #[test]
    fn validate_rejects_bad_bare_and_duplicate_hotkeys() {
        for bad in ["", "   ", "ctrl+unknown", "F25", "ctrl+alt+f25", "ctrl++a"] {
            assert!(parse_hotkey(bad).is_err(), "{bad}");
        }
        // Без модификатора можно только F1–F24 и Print Screen; одного Shift мало.
        for bad_mod in ["a", "7", "space", "enter", "shift+a", "shift+7"] {
            let err = parse_hotkey(bad_mod).unwrap_err();
            assert!(err.contains("нужен Ctrl, Alt или Win"), "{bad_mod}: {err}");
        }
        // Shift вместе с Ctrl/Alt допустим, Super (Win) тоже проходит проверку Rune.
        assert_eq!(parse_hotkey("ctrl+shift+h").unwrap(), "ctrl+shift+h");
        assert_eq!(parse_hotkey("super+p").unwrap(), "super+p");
        let dup = validate("F9", "f9", "F11").unwrap_err();
        assert!(dup.contains("указана дважды"), "{dup}");
        let dup2 = validate("F9", "F10", "ctrl+alt+p").unwrap();
        assert_eq!(dup2.panel, "ctrl+alt+p");
        assert!(validate("F9", "F10", "F10").is_err());
        let label = validate("", "F10", "F11").unwrap_err();
        assert!(label.starts_with("Пауза:"), "{label}");
    }

    #[test]
    fn settings_read_hotkeys_with_defaults_and_fallbacks() {
        assert_eq!(Hotkeys::from_settings(&json!({})), Hotkeys::default());
        let keys = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "ctrl+alt+p", "toggle": "F8", "panel": "ctrl+shift+h" }
        }));
        assert_eq!(keys.pause, "ctrl+alt+p");
        assert_eq!(keys.toggle, "f8");
        assert_eq!(keys.panel, "ctrl+shift+h");
        // Битые/пустые значения → дефолт соответствующего действия.
        let broken = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "a", "toggle": 42, "panel": "ctrl+shift+h" }
        }));
        assert_eq!(broken.pause, "f9");
        assert_eq!(broken.toggle, "f10");
        assert_eq!(broken.panel, "ctrl+shift+h");
        // Дубликаты после ручной правки settings.json разрешаются без потери
        // валидных действий: занятая комбинация заменяется свободным дефолтом.
        let dup = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "f8", "toggle": "F8", "panel": "F8" }
        }));
        assert_eq!(dup, Hotkeys { pause: "f8".into(), toggle: "f10".into(), panel: "f11".into() });
        let swap = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "f10", "toggle": "f10", "panel": "f11" }
        }));
        assert_eq!(swap.pause, "f10");
        assert_eq!(swap.toggle, "f9");
        assert_eq!(swap.panel, "f11");
        assert!(validate(&dup.pause, &dup.toggle, &dup.panel).is_ok());
        assert!(validate(&swap.pause, &swap.toggle, &swap.panel).is_ok());
    }
}
===== END FILE: ui-rune/src/hotkeys.rs =====


===== FILE: ui-rune/src/theme.rs (196 lines, 7860 bytes) =====
//! Темы оформления HUD: «Glass» (по умолчанию) и «Royal Quest» (пергаментная
//! таблица, глянцевые кнопки, тёмно-синие рамки).

use rune::tok::{Family, TextStyle};
use rune::Color;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Glass,
    Royal,
}

impl Theme {
    pub fn from_name(name: &str) -> Self {
        match name {
            "royal" => Theme::Royal,
            _ => Theme::Glass,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Glass => "glass",
            Theme::Royal => "royal",
        }
    }

    pub fn is_royal(self) -> bool {
        matches!(self, Theme::Royal)
    }
}

/// Серифный шрифт для темы Royal Quest (капс/числа как в игре).
const ROYAL_SERIF: Family = Family::Named("Palatino Linotype, Georgia, Times New Roman, serif");

// --- палитра Royal Quest ---
/// Тёмно-коричневый текст на пергаменте.
pub const R_BROWN: Color = Color { r: 0.180, g: 0.129, b: 0.067, a: 1.0 };
/// Светло-коричневый (подписи на пергаменте).
pub const R_BROWN_LIGHT: Color = Color { r: 0.588, g: 0.439, b: 0.227, a: 1.0 };
/// Текст на тёмном фоне / кнопках.
pub const R_CREAM: Color = Color { r: 0.953, g: 0.906, b: 0.812, a: 1.0 };
/// Золотистый акцент.
pub const R_GOLD: Color = Color { r: 0.941, g: 0.776, b: 0.416, a: 1.0 };
/// Кольцо радиокружка (включённый/доступный).
pub const R_RING: Color = Color { r: 0.588, g: 0.451, b: 0.243, a: 1.0 };
/// Кольцо радиокружка (выключенный/сводная строка).
pub const R_RING_DIM: Color = Color { r: 0.470, g: 0.353, b: 0.188, a: 1.0 };
/// Тёмная середина кружка.
pub const R_DARK: Color = Color { r: 0.133, g: 0.098, b: 0.055, a: 1.0 };
/// Зелёная точка (категория показана).
pub const R_GREEN: Color = Color { r: 0.455, g: 0.808, b: 0.290, a: 1.0 };
/// Кремовый текст на глянцевых кнопках/лентах.
pub const R_BTN_TEXT: Color = Color { r: 0.980, g: 0.941, b: 0.843, a: 1.0 };
/// Текст неактивной (скрытой) категории.
pub const R_MUTED: Color = Color { r: 0.180, g: 0.129, b: 0.067, a: 0.38 };

pub fn title(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(11.0, 700.0).tracking(0.4),
        Theme::Royal => TextStyle::new(13.0, 700.0).tracking(1.6).family(ROYAL_SERIF),
    }
}

pub fn label(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(9.5, 600.0).tracking(0.3),
        Theme::Royal => TextStyle::new(10.0, 600.0).tracking(1.0).family(ROYAL_SERIF),
    }
}

pub fn hero(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(36.0, 700.0)
            .tracking(-0.6)
            .features("'tnum' 1"),
        Theme::Royal => TextStyle::new(38.0, 700.0)
            .tracking(0.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn tiny(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(9.0, 600.0),
        Theme::Royal => TextStyle::new(9.5, 600.0).tracking(0.5).family(ROYAL_SERIF),
    }
}

pub fn section(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(10.5, 600.0),
        Theme::Royal => TextStyle::new(11.0, 600.0).tracking(0.3).family(ROYAL_SERIF),
    }
}

pub fn body(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(12.0, 500.0),
        Theme::Royal => TextStyle::new(12.5, 600.0).tracking(0.8).family(ROYAL_SERIF),
    }
}

pub fn value(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(15.0, 600.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(15.5, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn stat_value(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(17.0, 600.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(18.0, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn compact(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass => TextStyle::new(20.0, 700.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(20.0, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

// --- стили темы Royal Quest ---
/// Шапка «LOOTTRACK» на стальной плашке.
pub fn royal_header() -> TextStyle {
    TextStyle::new(15.5, 700.0).tracking(2.2).family(ROYAL_SERIF)
}
/// Мини-шапка вертикального компакта 76×18.
pub fn royal_tiny() -> TextStyle {
    TextStyle::new(6.8, 700.0).tracking(0.7).family(ROYAL_SERIF)
}
/// Заголовок мини-шапки с логотипом слева (уже, чтобы влезть между логотипом и краем).
pub fn royal_tiny_center() -> TextStyle {
    TextStyle::new(6.0, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Название строки в пергаментной таблице.
pub fn royal_name() -> TextStyle {
    TextStyle::new(11.5, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Значение в строке обычной таблицы.
pub fn royal_value() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Значение в компактной таблице (вторичные строки) — как в обычном режиме.
pub fn royal_value_cv() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Значение главной метрики в вертикальном компакте — как в обычном режиме.
pub fn royal_value_cv_main() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Текст глянцевой кнопки 172×34.
pub fn royal_btn() -> TextStyle {
    TextStyle::new(11.5, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Текст кнопки 76×28 (вертикальный компакт).
pub fn royal_btn_sm() -> TextStyle {
    TextStyle::new(9.2, 700.0).tracking(0.2).family(ROYAL_SERIF)
}
/// Текст ленты «ПАУЗА» (176×32).
pub fn royal_ribbon() -> TextStyle {
    TextStyle::new(12.5, 700.0).tracking(2.4).family(ROYAL_SERIF)
}
/// Текст маленькой ленты 64×16.
pub fn royal_ribbon_small() -> TextStyle {
    TextStyle::new(5.8, 700.0).tracking(0.8).family(ROYAL_SERIF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_roundtrip() {
        assert_eq!(Theme::from_name("glass"), Theme::Glass);
        // Удалённая тема «Фэнтези» и неизвестные имена открываются как Glass.
        assert_eq!(Theme::from_name("fantasy"), Theme::Glass);
        assert_eq!(Theme::from_name("royal"), Theme::Royal);
        assert_eq!(Theme::from_name("unknown"), Theme::Glass);
        assert_eq!(Theme::Glass.name(), "glass");
        assert_eq!(Theme::Royal.name(), "royal");
        assert!(Theme::Royal.is_royal());
        assert!(!Theme::Glass.is_royal());
        // HUD-темы только Glass и Royal Quest: «opencode» — тема окон, не HUD.
        assert_eq!(Theme::from_name("opencode"), Theme::Glass);
    }
}
===== END FILE: ui-rune/src/theme.rs =====


===== FILE: ui-rune/src/protocol.rs (372 lines, 16350 bytes) =====
//! Разбор строк протокола движка (см. `loottrack/protocol.py`).
//!
//! Разбор намеренно мягкий: неизвестные поля игнорируются, отсутствующие
//! получают нейтральные значения. UI не должен падать из-за лишнего поля.

use serde_json::{Value, json};

#[derive(Debug, Default, Clone)]
pub struct LocationStat {
    pub location: String,
    pub gold: i64,
    pub items_value: i64,
    pub total: i64,
    pub seconds: i64,
    /// Разбирается на будущее: в текущем UI не отображается.
    #[allow(dead_code)]
    pub per_hour: i64,
    pub is_current: bool,
}

#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub total: i64,
    pub gold: i64,
    /// Стоимость предметов; на HUD не выводится отдельно (входит в total).
    #[allow(dead_code)]
    pub items_value: i64,
    pub rate: i64,
    pub items: i64,
    /// Уникальных имён; в компактном HUD не выводим.
    #[allow(dead_code)]
    pub unique: i64,
    pub unknown_names: i64,
    pub unknown_count: i64,
    pub elapsed: i64,
    pub location: String,
    /// Ник персонажа текущей сессии (пусто/«Неизвестно», пока не распознан).
    pub character: String,
    pub window_found: bool,
    pub paused: bool,
    /// Разбирается для отладки; на HUD имена добычи не показываем —
    /// они пишутся в loottrack.log и в журнал сессии.
    #[allow(dead_code)]
    pub last_event: String,
    /// Секунды с последнего успешного OCR; 0 — ещё не было.
    pub ocr_lag: i64,
    /// Известные предметы текущей сессии; используется в окне «Текущая сессия».
    pub items_map: Vec<(String, i64)>,
    /// Суммарная стоимость известных предметов (имя → сумма по журналу).
    /// Необязательное поле: старые движки его не присылают.
    pub item_values_map: Vec<(String, i64)>,
    pub unknown_map: Vec<(String, i64)>,
    pub categories: Vec<(String, i64)>,
    pub location_stats: Vec<LocationStat>,
    /// Опыт текущей сессии и опыт в час.
    pub exp: i64,
    pub exp_rate: i64,
    /// Убитые монстры: имя → количество.
    pub kills: Vec<(String, i64)>,
    /// Включён ли учёт опыта/убийств (настройка `engine.exp_enabled`).
    /// Старые движки поле не присылают → false.
    pub exp_enabled: bool,
    /// Показывать ли строки опыта на HUD (настройка `engine.exp_hud` при
    /// включённом учёте). Старые движки поле не присылают → берём `exp_enabled`.
    pub exp_hud: bool,
}

impl Stats {
    /// Общее количество убитых монстров.
    pub fn kills_total(&self) -> i64 {
        self.kills.iter().map(|(_, qty)| *qty).sum()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Stats(Stats),
    Drop {
        name: String,
        total: i64,
        /// Порог сработавшего алерта; UI его не показывает.
        #[allow(dead_code)]
        threshold: i64,
        /// Какую анимацию проигрывать (none/rings/cards/coins).
        animation: String,
        /// Категория предмета из справочника типов (Карта/Трофей/Экипировка/…), если есть.
        category: String,
    },
    Notice { text: String, level: String },
    SessionSaved(String),
    /// Заголовок окна не показываем: состояние «найдено/не найдено» и так
    /// приходит в каждом снимке.
    #[allow(dead_code)]
    Window { found: bool, title: String },
    /// Ответ на команду с `id` (протокол v2): `ok` + `data` либо ошибка.
    Result { id: i64, ok: bool, data: Value, error: String },
}

fn int(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Карта «имя → количество» из объекта снимка (`items`/`unknown`).
fn pairs(v: &Value, key: &str) -> Vec<(String, i64)> {
    v.get(key)
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(k, val)| (k.clone(), val.as_i64().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default()
}

fn location_stats(v: &Value) -> Vec<LocationStat> {
    v.get("location_stats")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let obj = entry.as_object()?;
                    Some(LocationStat {
                        location: obj.get("location").and_then(Value::as_str).unwrap_or_default().to_string(),
                        gold: obj.get("gold").and_then(Value::as_i64).unwrap_or(0),
                        items_value: obj.get("items_value").and_then(Value::as_i64).unwrap_or(0),
                        total: obj.get("total").and_then(Value::as_i64).unwrap_or(0),
                        seconds: obj.get("seconds").and_then(Value::as_i64).unwrap_or(0),
                        per_hour: obj.get("per_hour").and_then(Value::as_i64).unwrap_or(0),
                        is_current: obj.get("is_current").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse(line: &str) -> Option<Message> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    let obj = value.as_object()?;
    match obj.get("t")?.as_str()? {
        "stats" => {
            let exp_enabled = flag(&value, "exp_enabled");
            // Обратная совместимость: старый движок шлёт только `exp_enabled`.
            let exp_hud = value
                .get("exp_hud")
                .and_then(Value::as_bool)
                .map(|hud| hud && exp_enabled)
                .unwrap_or(exp_enabled);
            Some(Message::Stats(Stats {
                total: int(&value, "total"),
                gold: int(&value, "gold_picked"),
                items_value: int(&value, "items_value"),
                rate: int(&value, "per_hour"),
                items: int(&value, "items_count"),
                unique: int(&value, "unique_items"),
                unknown_names: int(&value, "unknown_items"),
                unknown_count: int(&value, "unknown_count"),
                elapsed: int(&value, "elapsed_seconds"),
                location: text(&value, "location"),
                character: text(&value, "character"),
                window_found: flag(&value, "window_found"),
                paused: flag(&value, "paused"),
                last_event: text(&value, "last_event"),
                ocr_lag: obj
                    .get("ocr")
                    .and_then(|o| o.get("lag"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                items_map: pairs(&value, "items"),
                item_values_map: pairs(&value, "item_values"),
                unknown_map: pairs(&value, "unknown"),
                categories: pairs(&value, "categories"),
                location_stats: location_stats(&value),
                exp: int(&value, "exp"),
                exp_rate: int(&value, "exp_per_hour"),
                kills: pairs(&value, "kills"),
                exp_enabled,
                exp_hud,
            }))
        }
        "drop" => Some(Message::Drop {
            name: text(&value, "name"),
            total: int(&value, "total"),
            threshold: int(&value, "threshold"),
            animation: text(&value, "animation"),
            category: text(&value, "category"),
        }),
        "notice" => Some(Message::Notice {
            text: text(&value, "text"),
            level: text(&value, "level"),
        }),
        "session_saved" => Some(Message::SessionSaved(text(&value, "file"))),
        "window" => Some(Message::Window {
            found: flag(&value, "found"),
            title: text(&value, "title"),
        }),
        "result" => Some(Message::Result {
            id: int(&value, "id"),
            ok: flag(&value, "ok"),
            data: value.get("data").cloned().unwrap_or(Value::Null),
            error: text(&value, "error"),
        }),
        _ => None,
    }
}

/// Команда v2 одной строкой для stdin движка: имя, данные (если есть) и `id`.
pub fn command(name: &str, data: Option<&Value>, id: i64) -> String {
    let mut obj = json!({ "t": "cmd", "v": 2, "name": name, "id": id });
    if let Some(data) = data {
        obj["data"] = data.clone();
    }
    obj.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stats() {
        let line = r#"{"t":"stats","v":1,"total":1284500,"gold_picked":428166,"items_value":856334,
            "per_hour":184500,"items_count":56,"unique_items":5,"unknown_items":4,
            "elapsed_seconds":870,"location":"Пещеры голбинов","window_found":true,
            "paused":false,"last_event":"+1 500 голд","goal":{"target":2500000,"enabled":true}}"#;
        let Message::Stats(s) = parse(line).unwrap() else { panic!("stats") };
        assert_eq!(s.total, 1_284_500);
        assert_eq!(s.gold, 428_166);
        assert_eq!(s.rate, 184_500);
        assert_eq!(s.elapsed, 870);
        assert_eq!(s.location, "Пещеры голбинов");
        assert!(s.window_found);
    }

    #[test]
    fn missing_fields_are_neutral() {
        let Message::Stats(s) = parse(r#"{"t":"stats"}"#).unwrap() else { panic!() };
        assert_eq!(s.total, 0);
        assert!(!s.window_found);
        assert!(s.character.is_empty());
    }

    #[test]
    fn parses_character_nick() {
        let Message::Stats(s) =
            parse(r#"{"t":"stats","v":2,"character":"Кирилл","location":"Пещеры"}"#).unwrap()
        else {
            panic!()
        };
        assert_eq!(s.character, "Кирилл");
        assert_eq!(s.location, "Пещеры");
    }

    #[test]
    fn parses_other_messages() {
        let Message::Notice { level, .. } = parse(r#"{"t":"notice","text":"ok","level":"warn"}"#).unwrap() else { panic!() };
        assert_eq!(level, "warn");
        let Message::Window { found, title } = parse(r#"{"t":"window","found":true,"title":"Royal Quest"}"#).unwrap() else { panic!() };
        assert!(found);
        assert_eq!(title, "Royal Quest");
        let Message::Drop { threshold, animation, .. } = parse(r#"{"t":"drop","name":"Морион","total":9900,"threshold":5000,"animation":"cards"}"#).unwrap() else { panic!() };
        assert_eq!(threshold, 5000);
        assert_eq!(animation, "cards");
    }

    #[test]
    fn parses_stats_maps_and_unknown_count() {
        let line = r#"{"t":"stats","v":2,"total":100,"gold_picked":40,"items_value":60,
            "per_hour":500,"items_count":5,"unique_items":2,"unknown_items":2,"unknown_count":7,
            "elapsed_seconds":60,"location":"Пещеры","window_found":true,"paused":false,
            "last_event":"","items":{"Морион":3,"Клык":2},
            "item_values":{"Морион":29700,"Клык":300},"unknown":"bad",
            "exp":1234,"exp_per_hour":567,"kills":{"Кабан":2,"Жук Носорог":1},"exp_enabled":true,
            "ocr":{"lag":12},
            "location_stats":[{"location":"Пещеры","gold":40,"items_value":60,"total":100,
            "seconds":60,"per_hour":500,"is_current":true}]}"#;
        let Message::Stats(s) = parse(line).unwrap() else { panic!("stats") };
        // serde_json по умолчанию хранит ключи отсортированными (BTreeMap).
        assert_eq!(s.items_map, vec![("Клык".into(), 2), ("Морион".into(), 3)]);
        assert_eq!(
            s.item_values_map,
            vec![("Клык".into(), 300), ("Морион".into(), 29700)]
        );
        assert!(s.unknown_map.is_empty()); // не-объект → пусто, без паники
        assert_eq!(s.unknown_names, 2);
        assert_eq!(s.unknown_count, 7);
        assert_eq!(s.ocr_lag, 12);
        assert_eq!(s.location_stats.len(), 1);
        assert_eq!(s.location_stats[0].location, "Пещеры");
        assert!(s.location_stats[0].is_current);
        assert_eq!(s.exp, 1234);
        assert_eq!(s.exp_rate, 567);
        assert_eq!(s.kills_total(), 3);
        assert_eq!(s.kills, vec![("Жук Носорог".to_string(), 1), ("Кабан".to_string(), 2)]);
        assert!(s.exp_enabled);
        // Старый движок без `exp_hud`: показ на HUD следует за учётом.
        assert!(s.exp_hud);
    }

    #[test]
    fn exp_hud_falls_back_to_exp_enabled_and_hides_when_disabled() {
        let parse = |line: &str| match parse(line).unwrap() {
            Message::Stats(s) => s,
            _ => panic!("stats"),
        };
        let hidden = parse(r#"{"t":"stats","exp_enabled":true,"exp_hud":false}"#);
        assert!(hidden.exp_enabled);
        assert!(!hidden.exp_hud);
        let off = parse(r#"{"t":"stats","exp_enabled":false,"exp_hud":true}"#);
        assert!(!off.exp_enabled);
        assert!(!off.exp_hud, "при выключенном учёте строки опыта скрыты");
        let old_off = parse(r#"{"t":"stats","exp_enabled":false}"#);
        assert!(!old_off.exp_enabled);
        assert!(!old_off.exp_hud);
        let old_on = parse(r#"{"t":"stats","exp_enabled":true}"#);
        assert!(old_on.exp_hud);
        let legacy = parse(r#"{"t":"stats"}"#);
        assert!(!legacy.exp_enabled && !legacy.exp_hud);
    }

    #[test]
    fn parses_result_ok_and_error() {
        let Message::Result { id, ok, data, error } =
            parse(r#"{"t":"result","v":2,"id":7,"ok":true,"data":{"total":1}}"#).unwrap()
        else { panic!("result") };
        assert_eq!(id, 7);
        assert!(ok);
        assert_eq!(data["total"], 1);
        assert!(error.is_empty());

        let Message::Result { id, ok, data, error } =
            parse(r#"{"t":"result","v":2,"id":8,"ok":false,"error":"нет команды"}"#).unwrap()
        else { panic!("result") };
        assert_eq!(id, 8);
        assert!(!ok);
        assert_eq!(error, "нет команды");
        assert!(data.is_null());
    }

    #[test]
    fn command_builder_omits_empty_data() {
        let line = command("get_settings", None, 3);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["name"], "get_settings");
        assert_eq!(value["id"], 3);
        assert!(value.get("data").is_none());

        let line = command("set_price", Some(&serde_json::json!({"name": "Морион", "price": 9900})), 4);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["data"]["price"], 9900);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("").is_none());
        assert!(parse("not json").is_none());
        assert!(parse(r#"{"t":"unknown"}"#).is_none());
        assert!(parse("[1,2]").is_none());
    }

}
===== END FILE: ui-rune/src/protocol.rs =====


===== FILE: ui-rune/src/assets.rs (342 lines, 14076 bytes) =====
//! Встроенные игровые иконки: золото и карта (RGBA из build.rs).

use std::sync::LazyLock;

use rune::Pixels;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

static GOLD: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::GOLD_W,
        generated::GOLD_H,
        generated::GOLD_RGBA.to_vec(),
    )
});

static CARD: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::CARD_W,
        generated::CARD_H,
        generated::CARD_RGBA.to_vec(),
    )
});

static TROPHY: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::TROPHY_W,
        generated::TROPHY_H,
        generated::TROPHY_RGBA.to_vec(),
    )
});

/// Корона «Зала славы» (88×73, прозрачный фон) — перед никами поддержавших.
static HALL_CROWN: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::HALL_CROWN_W,
        generated::HALL_CROWN_H,
        generated::HALL_CROWN_RGBA.to_vec(),
    )
});

static ITEMS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::ITEMS_W,
        generated::ITEMS_H,
        generated::ITEMS_RGBA.to_vec(),
    )
});

static EXP: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::EXP_W,
        generated::EXP_H,
        generated::EXP_RGBA.to_vec(),
    )
});

static GEAR: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::GEAR_W,
        generated::GEAR_H,
        generated::GEAR_RGBA.to_vec(),
    )
});

static CONSUMABLE: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::CONSUMABLE_W,
        generated::CONSUMABLE_H,
        generated::CONSUMABLE_RGBA.to_vec(),
    )
});

static RESOURCE: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::RESOURCE_W,
        generated::RESOURCE_H,
        generated::RESOURCE_RGBA.to_vec(),
    )
});

static UNKNOWN: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::UNKNOWN_W,
        generated::UNKNOWN_H,
        generated::UNKNOWN_RGBA.to_vec(),
    )
});

static SETTINGS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::SETTINGS_W,
        generated::SETTINGS_H,
        generated::SETTINGS_RGBA.to_vec(),
    )
});

static PRICES: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::PRICES_W,
        generated::PRICES_H,
        generated::PRICES_RGBA.to_vec(),
    )
});

static RESET: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::RESET_W,
        generated::RESET_H,
        generated::RESET_RGBA.to_vec(),
    )
});

static ANALYTICS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::ANALYTICS_W,
        generated::ANALYTICS_H,
        generated::ANALYTICS_RGBA.to_vec(),
    )
});

macro_rules! embedded_asset {
    ($static_name:ident, $fn_name:ident, $w:ident, $h:ident, $rgba:ident) => {
        static $static_name: LazyLock<Pixels> = LazyLock::new(|| {
            Pixels::from_rgba(generated::$w, generated::$h, generated::$rgba.to_vec())
        });

        pub fn $fn_name() -> &'static Pixels {
            &$static_name
        }
    };
}

embedded_asset!(PLAY_BTN, play_btn, PLAY_BTN_W, PLAY_BTN_H, PLAY_BTN_RGBA);
embedded_asset!(PAUSE_BTN, pause_btn, PAUSE_BTN_W, PAUSE_BTN_H, PAUSE_BTN_RGBA);
embedded_asset!(TIME, time, TIME_W, TIME_H, TIME_RGBA);
embedded_asset!(ROYAL_FRAME_VERTICAL, royal_frame_vertical, ROYAL_FRAME_VERTICAL_W, ROYAL_FRAME_VERTICAL_H, ROYAL_FRAME_VERTICAL_RGBA);
embedded_asset!(ROYAL_FRAME_COMPACT_VERTICAL, royal_frame_compact_vertical, ROYAL_FRAME_COMPACT_VERTICAL_W, ROYAL_FRAME_COMPACT_VERTICAL_H, ROYAL_FRAME_COMPACT_VERTICAL_RGBA);
embedded_asset!(ROYAL_HEADER_BAR, royal_header_bar, ROYAL_HEADER_BAR_W, ROYAL_HEADER_BAR_H, ROYAL_HEADER_BAR_RGBA);
embedded_asset!(ROYAL_HEADER_MINI, royal_header_mini, ROYAL_HEADER_MINI_W, ROYAL_HEADER_MINI_H, ROYAL_HEADER_MINI_RGBA);
embedded_asset!(ROYAL_TABLE_VERTICAL, royal_table_vertical, ROYAL_TABLE_VERTICAL_W, ROYAL_TABLE_VERTICAL_H, ROYAL_TABLE_VERTICAL_RGBA);
embedded_asset!(ROYAL_TABLE_COMPACT_VERTICAL, royal_table_compact_vertical, ROYAL_TABLE_COMPACT_VERTICAL_W, ROYAL_TABLE_COMPACT_VERTICAL_H, ROYAL_TABLE_COMPACT_VERTICAL_RGBA);
embedded_asset!(ROYAL_DIVIDER_COMPACT, royal_divider_compact, ROYAL_DIVIDER_COMPACT_W, ROYAL_DIVIDER_COMPACT_H, ROYAL_DIVIDER_COMPACT_RGBA);
embedded_asset!(ROYAL_LOGO, royal_logo, ROYAL_LOGO_W, ROYAL_LOGO_H, ROYAL_LOGO_RGBA);
embedded_asset!(ROYAL_SLOT20, royal_slot20, ROYAL_SLOT20_W, ROYAL_SLOT20_H, ROYAL_SLOT20_RGBA);
embedded_asset!(ROYAL_SLOT22, royal_slot22, ROYAL_SLOT22_W, ROYAL_SLOT22_H, ROYAL_SLOT22_RGBA);
embedded_asset!(ROYAL_SLOT24, royal_slot24, ROYAL_SLOT24_W, ROYAL_SLOT24_H, ROYAL_SLOT24_RGBA);
embedded_asset!(ROYAL_SLOT26, royal_slot26, ROYAL_SLOT26_W, ROYAL_SLOT26_H, ROYAL_SLOT26_RGBA);
embedded_asset!(ROYAL_SLOT28, royal_slot28, ROYAL_SLOT28_W, ROYAL_SLOT28_H, ROYAL_SLOT28_RGBA);
embedded_asset!(ROYAL_SLOT32, royal_slot32, ROYAL_SLOT32_W, ROYAL_SLOT32_H, ROYAL_SLOT32_RGBA);
embedded_asset!(ROYAL_BTN_PAUSE_RED_LG, royal_btn_pause_red_lg, ROYAL_BTN_PAUSE_RED_LG_W, ROYAL_BTN_PAUSE_RED_LG_H, ROYAL_BTN_PAUSE_RED_LG_RGBA);
embedded_asset!(ROYAL_BTN_PLAY_GREEN_LG, royal_btn_play_green_lg, ROYAL_BTN_PLAY_GREEN_LG_W, ROYAL_BTN_PLAY_GREEN_LG_H, ROYAL_BTN_PLAY_GREEN_LG_RGBA);
embedded_asset!(ROYAL_BTN_PAUSE_RED_SM, royal_btn_pause_red_sm, ROYAL_BTN_PAUSE_RED_SM_W, ROYAL_BTN_PAUSE_RED_SM_H, ROYAL_BTN_PAUSE_RED_SM_RGBA);
embedded_asset!(ROYAL_BTN_PLAY_GREEN_SM, royal_btn_play_green_sm, ROYAL_BTN_PLAY_GREEN_SM_W, ROYAL_BTN_PLAY_GREEN_SM_H, ROYAL_BTN_PLAY_GREEN_SM_RGBA);
embedded_asset!(ROYAL_RIBBON_PAUSE, royal_ribbon_pause, ROYAL_RIBBON_PAUSE_W, ROYAL_RIBBON_PAUSE_H, ROYAL_RIBBON_PAUSE_RGBA);
embedded_asset!(ROYAL_RIBBON_PAUSE_SMALL, royal_ribbon_pause_small, ROYAL_RIBBON_PAUSE_SMALL_W, ROYAL_RIBBON_PAUSE_SMALL_H, ROYAL_RIBBON_PAUSE_SMALL_RGBA);
embedded_asset!(ROYAL_ICON_COLLAPSE, royal_icon_collapse, ROYAL_ICON_COLLAPSE_W, ROYAL_ICON_COLLAPSE_H, ROYAL_ICON_COLLAPSE_RGBA);
embedded_asset!(ROYAL_ICON_COLLAPSE_DOWN, royal_icon_collapse_down, ROYAL_ICON_COLLAPSE_DOWN_W, ROYAL_ICON_COLLAPSE_DOWN_H, ROYAL_ICON_COLLAPSE_DOWN_RGBA);
embedded_asset!(ROYAL_ICON_PIN, royal_icon_pin, ROYAL_ICON_PIN_W, ROYAL_ICON_PIN_H, ROYAL_ICON_PIN_RGBA);
embedded_asset!(ROYAL_ICON_PIN_OPEN, royal_icon_pin_open, ROYAL_ICON_PIN_OPEN_W, ROYAL_ICON_PIN_OPEN_H, ROYAL_ICON_PIN_OPEN_RGBA);
embedded_asset!(ROYAL_ICON_CLOSE, royal_icon_close, ROYAL_ICON_CLOSE_W, ROYAL_ICON_CLOSE_H, ROYAL_ICON_CLOSE_RGBA);

/// Растягивает середину базовой картинки, не трогая верхние `top` и нижние
/// `bottom` строк: так получаются фоны HUD высотой с опытом (640 / 510) из
/// базовых 570 / 446 без хранения отдельных PNG в exe.
fn stretch_middle(base: &Pixels, new_h: u32, top: u32, bottom: u32) -> Pixels {
    let (w, h) = base.size();
    let (_, _, rgba) = base.to_rgba().expect("базовая картинка HUD должна быть RGBA");
    assert!(new_h > h && top + bottom < h, "некорректные размеры растяжения");
    let extra = new_h - h;
    let mid_h = h - top - bottom;
    let row = (w * 4) as usize;
    let mut out = vec![0u8; (w * new_h * 4) as usize];
    let top_bytes = top as usize * row;
    out[..top_bytes].copy_from_slice(&rgba[..top_bytes]);
    let mid = image::RgbaImage::from_raw(w, mid_h, rgba[top_bytes..top_bytes + mid_h as usize * row].to_vec())
        .expect("середина базовой картинки");
    let stretched = image::imageops::resize(&mid, w, mid_h + extra, image::imageops::FilterType::Lanczos3);
    let mid_bytes = (mid_h + extra) as usize * row;
    out[top_bytes..top_bytes + mid_bytes].copy_from_slice(stretched.as_raw());
    let bottom_src = rgba.len() - bottom as usize * row;
    out[top_bytes + mid_bytes..].copy_from_slice(&rgba[bottom_src..]);
    Pixels::from_rgba(w, new_h, out)
}

/// Таблица Royal на 11 строк (320×422): верх + 9 строк (0..331), две полосы
/// строки 25..59, нижнее поле с рамкой (331..354).
fn royal_table_exp_rgba(base: &Pixels) -> Pixels {
    let (w, h) = base.size();
    let (_, _, rgba) = base.to_rgba().expect("таблица Royal должна быть RGBA");
    assert_eq!((w, h), (320, 354), "ожидается royal/table_vertical.png 320×354");
    let row = (w * 4) as usize;
    let mut out = Vec::with_capacity(422 * row);
    out.extend_from_slice(&rgba[..331 * row]);
    let band = &rgba[25 * row..59 * row];
    out.extend_from_slice(band);
    out.extend_from_slice(band);
    out.extend_from_slice(&rgba[331 * row..]);
    Pixels::from_rgba(w, 422, out)
}

static ROYAL_FRAME_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| stretch_middle(royal_frame_vertical(), 640, 70, 70));
static ROYAL_FRAME_COMPACT_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| stretch_middle(royal_frame_compact_vertical(), 510, 34, 34));
static ROYAL_TABLE_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| royal_table_exp_rgba(royal_table_vertical()));

/// Фоны HUD с опытом: генерируются из базовых картинок при первом обращении.
pub fn royal_frame_vertical_exp() -> &'static Pixels {
    &ROYAL_FRAME_VERTICAL_EXP
}

pub fn royal_frame_compact_vertical_exp() -> &'static Pixels {
    &ROYAL_FRAME_COMPACT_VERTICAL_EXP
}

pub fn royal_table_vertical_exp() -> &'static Pixels {
    &ROYAL_TABLE_VERTICAL_EXP
}

pub fn gold() -> &'static Pixels {
    &GOLD
}

pub fn card() -> &'static Pixels {
    &CARD
}

pub fn trophy() -> &'static Pixels {
    &TROPHY
}

pub fn hall_crown() -> &'static Pixels {
    &HALL_CROWN
}

pub fn items() -> &'static Pixels {
    &ITEMS
}

pub fn exp() -> &'static Pixels {
    &EXP
}

pub fn gear() -> &'static Pixels {
    &GEAR
}

pub fn consumable() -> &'static Pixels {
    &CONSUMABLE
}

pub fn resource() -> &'static Pixels {
    &RESOURCE
}

pub fn unknown() -> &'static Pixels {
    &UNKNOWN
}

pub fn settings() -> &'static Pixels {
    &SETTINGS
}

pub fn prices() -> &'static Pixels {
    &PRICES
}

pub fn reset() -> &'static Pixels {
    &RESET
}

/// Иконка раздела «Аналитика и история» в HUD (маг с посохом).
pub fn analytics() -> &'static Pixels {
    &ANALYTICS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(p: &Pixels) -> (u32, u32, Vec<u8>) {
        p.to_rgba().expect("RGBA")
    }

    #[test]
    fn exp_backgrounds_are_generated_from_base_assets() {
        assert_eq!(royal_frame_vertical_exp().size(), (360, 640));
        assert_eq!(royal_frame_compact_vertical_exp().size(), (88, 510));
        assert_eq!(royal_table_vertical_exp().size(), (320, 422));

        // Верх и низ фонов совпадают с базовой картинкой, середина растянута.
        for (base, exp, top, bottom) in [
            (royal_frame_vertical(), royal_frame_vertical_exp(), 70u32, 70u32),
            (royal_frame_compact_vertical(), royal_frame_compact_vertical_exp(), 34, 34),
        ] {
            let (bw, bh, b) = rgba(base);
            let (ew, eh, e) = rgba(exp);
            assert_eq!(bw, ew);
            assert!(eh > bh);
            let brow = (bw * 4) as usize;
            let erow = (ew * 4) as usize;
            assert_eq!(&b[..top as usize * brow], &e[..top as usize * erow]);
            assert_eq!(
                &b[(bh - bottom) as usize * brow..],
                &e[(eh - bottom) as usize * erow..]
            );
            // Середина сгенерирована и не совпадает с исходной по высоте.
            assert!(e[top as usize * erow..(eh - bottom) as usize * erow]
                .iter()
                .any(|&v| v != 0));
        }

        // Таблица Royal: верх 0..331, две полосы 25..59, низ 331..354.
        let (_, _, b) = rgba(royal_table_vertical());
        let (tw, th, t) = rgba(royal_table_vertical_exp());
        assert_eq!((tw, th), (320, 422));
        let row = (tw * 4) as usize;
        assert_eq!(&t[..331 * row], &b[..331 * row]);
        assert_eq!(&t[331 * row..365 * row], &b[25 * row..59 * row]);
        assert_eq!(&t[365 * row..399 * row], &b[25 * row..59 * row]);
        assert_eq!(&t[399 * row..], &b[331 * row..]);
    }

    #[test]
    fn hall_crown_has_transparent_corners_and_opaque_center() {
        let (w, h, data) = rgba(hall_crown());
        assert_eq!((w, h), (88, 73));
        let alpha = |x: u32, y: u32| data[((y * w + x) * 4 + 3) as usize];
        // Углы и края прозрачные (фон вырезан), в центре есть непрозрачные пиксели.
        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
            assert_eq!(alpha(x, y), 0, "угол ({x},{y}) должен быть прозрачным");
        }
        let opaque = (0..w).flat_map(|x| (0..h).map(move |y| (x, y))).filter(|&(x, y)| alpha(x, y) > 200).count();
        let transparent = (0..w).flat_map(|x| (0..h).map(move |y| (x, y))).filter(|&(x, y)| alpha(x, y) < 16).count();
        assert!(opaque > 1500, "непрозрачных пикселей короны мало: {opaque}");
        assert!(transparent > 2500, "фон короны вырезан не полностью: {transparent}");
    }
}
===== END FILE: ui-rune/src/assets.rs =====


===== FILE: ui-rune/src/item_icons.rs (270 lines, 11236 bytes) =====
//! Иконки предметов для карточки дропа: `item_icons.db` (SQLite-таблица `icons`:
//! `key`, `name`, `data` — PNG 64×64) рядом с exe / в `--data-dir` / в корне проекта.
//! Поиск по нормализованному названию (регистр, `ё→е`, пунктуация, суффикс слотов);
//! если иконки нет — `fx.rs` подставляет стандартную иконку типа предмета.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OpenFlags};
use rune::Pixels;

use crate::engine::store::parse_slot_key;

/// Ограничение числа закэшированных ключей (положительных и отрицательных),
/// чтобы HashMap не рос бесконечно на уникальных названиях дропов.
const MAX_CACHE: usize = 4096;

struct Store {
    /// Соединение открывается один раз на процесс: заменённую `item_icons.db`
    /// приложение подхватит только после перезапуска (менять при закрытом exe).
    conn: Option<Connection>,
    /// `Box::leak` для положительных иконок — не больше числа строк БД (≤ 2121).
    cache: HashMap<String, Option<&'static Pixels>>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static OVERRIDE_DB: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Каталог данных (`--data-dir`): там тоже ищем `item_icons.db`.
pub fn set_data_dir(dir: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(dir.to_path_buf());
    }
}

/// Нормализованный ключ названия предмета: без суффикса слотов, нижний регистр,
/// `ё→е`, пунктуация → пробел, пробелы схлопнуты. Должен совпадать с ключами в `item_icons.db`.
pub fn normalize_key(name: &str) -> String {
    let base = parse_slot_key(name.trim()).0;
    let mut out = String::new();
    let mut last_space = true;
    for ch in base.chars() {
        let c = match ch {
            'ё' | 'Ё' => 'е',
            _ => ch,
        };
        if c.is_alphanumeric() || c == '_' {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = OVERRIDE_DB.lock() {
        if let Some(path) = guard.as_ref() {
            out.push(path.clone());
        }
    }
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(dir) = guard.as_ref() {
            out.push(dir.join("item_icons.db"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("item_icons.db"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("item_icons.db"));
        out.push(cwd.join("..").join("item_icons.db"));
    }
    out
}

fn open_db() -> Option<Connection> {
    for path in candidate_paths() {
        if path.is_file() {
            if let Ok(conn) = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
                return Some(conn);
            }
        }
    }
    None
}

/// Иконка предмета по названию (PNG → RGBA → `Pixels`). Кэшируется на процесс;
/// `None` — иконки для предмета нет (будет стандартная иконка категории).
pub fn icon_for(name: &str) -> Option<&'static Pixels> {
    let key = normalize_key(name);
    if key.is_empty() {
        return None;
    }
    let mut guard = STORE.lock().ok()?;
    if guard.is_none() {
        *guard = Some(Store { conn: open_db(), cache: HashMap::new() });
    }
    let store = guard.as_mut()?;
    if let Some(cached) = store.cache.get(&key) {
        return *cached;
    }
    let mut pixels: Option<&'static Pixels> = None;
    if let Some(conn) = store.conn.as_ref() {
        if let Ok(mut stmt) = conn.prepare("SELECT data FROM icons WHERE key = ?1 LIMIT 1") {
            if let Ok(data) = stmt.query_row(params![key], |r| r.get::<_, Vec<u8>>(0)) {
                if let Some((w, h, rgba)) = decode_png(&data) {
                    let leaked: &'static Pixels = Box::leak(Box::new(Pixels::from_rgba(w, h, rgba)));
                    pixels = Some(leaked);
                }
            }
        }
    }
    if store.cache.len() < MAX_CACHE {
        store.cache.insert(key, pixels);
    }
    pixels
}

/// Декодирует PNG в RGBA8 (8 бит на канал; RGB/RGBA/Gray/GrayAlpha/индексированные).
fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_item_icons_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[
                255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 255, 0,
            ])
            .unwrap();
        }
        out
    }

    fn reset_test_store() {
        if let Ok(mut guard) = STORE.lock() {
            *guard = None;
        }
        if let Ok(mut guard) = OVERRIDE_DB.lock() {
            *guard = None;
        }
    }

    fn encode_png(color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 1);
            enc.set_color(color);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(data).unwrap();
        }
        out
    }

    #[test]
    fn normalize_key_strips_case_punctuation_and_slot_suffix() {
        assert_eq!(normalize_key("Морион"), "морион");
        assert_eq!(normalize_key("  Морион (2 слота) "), "морион");
        assert_eq!(normalize_key("Ёлка"), "елка");
        assert_eq!(normalize_key("\"Запредельные шалости\": Элитный доступ"), "запредельные шалости элитный доступ");
        assert_eq!(normalize_key("Клык орка (1 слот)"), "клык орка");
        assert_eq!(normalize_key("   "), "");
    }

    #[test]
    fn decode_png_reads_rgba_pixels() {
        let (w, h, rgba) = decode_png(&tiny_png()).expect("PNG");
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgba.len(), 16);
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[4..8], &[0, 255, 0, 128]);
        assert!(decode_png(b"not a png").is_none());
        // RGB → RGBA (альфа 255).
        let (w, h, rgb) = decode_png(&encode_png(png::ColorType::Rgb, &[10, 20, 30, 40, 50, 60])).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgb, vec![10, 20, 30, 255, 40, 50, 60, 255]);
        // Grayscale → RGBA.
        let (_, _, gray) = decode_png(&encode_png(png::ColorType::Grayscale, &[7, 200])).unwrap();
        assert_eq!(gray, vec![7, 7, 7, 255, 200, 200, 200, 255]);
        // Grayscale+Alpha → RGBA.
        let (_, _, ga) = decode_png(&encode_png(png::ColorType::GrayscaleAlpha, &[50, 128, 90, 200])).unwrap();
        assert_eq!(ga, vec![50, 50, 50, 128, 90, 90, 90, 200]);
    }

    #[test]
    fn icon_lookup_from_db_and_fallback() {
        let dir = temp_dir("lookup");
        let db = dir.join("item_icons.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE icons (key TEXT PRIMARY KEY, name TEXT NOT NULL, data BLOB NOT NULL);
                 CREATE INDEX idx_icons_name ON icons(name);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO icons(key, name, data) VALUES (?1, ?2, ?3)",
                params!["морион", "Морион", tiny_png()],
            )
            .unwrap();
            // Битый blob в БД не должен ронять поиск — для него fallback (None).
            conn.execute(
                "INSERT INTO icons(key, name, data) VALUES (?1, ?2, ?3)",
                params!["битый", "Битый", b"not a png".to_vec()],
            )
            .unwrap();
        }
        reset_test_store();
        if let Ok(mut guard) = OVERRIDE_DB.lock() {
            *guard = Some(db.clone());
        }
        let found = icon_for("Морион").expect("иконка Мориона");
        assert_eq!(found.size(), (2, 2));
        // Слот-суффикс и регистр не мешают поиску.
        assert!(icon_for("морион (2 слота)").is_some());
        assert!(icon_for("Неизвестный предмет").is_none());
        assert!(icon_for("Битый").is_none(), "битый PNG → fallback без паники");
        assert!(icon_for("").is_none());
        reset_test_store();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
===== END FILE: ui-rune/src/item_icons.rs =====


===== FILE: ui-rune/src/royal.rs (733 lines, 23462 bytes) =====
//! Тема HUD «Royal Quest» (вариант C): окно-таблица на пергаменте,
//! тёмно-синяя стальная рамка, глянцевые кнопки «Пауза»/«Продолжить»,
//! плитки меню и компактные полосы.
//!
//! Режимы:
//! - вертикальный обычный 360×570;
//! - вертикальный компакт 88×446.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, Tx, col, el, row, text};

use crate::assets;
use crate::hud::{self, State};
use crate::panel::Section;
use crate::theme;
use crate::theme::{R_BROWN, R_BTN_TEXT, R_CREAM};

/// Ключи категорий для settings.json (hud.hidden_categories).
pub const CATEGORY_KEYS: [&str; 6] = ["gold", "trophy", "resource", "gear", "consumable", "card"];

fn t(s: impl Into<String>, st: TextStyle, c: Color) -> El {
    text(s.into()).font(st).color(c)
}

fn slot_bg(size: f32) -> &'static rune::Pixels {
    if size <= 20.0 {
        assets::royal_slot20()
    } else if size <= 22.0 {
        assets::royal_slot22()
    } else if size <= 24.0 {
        assets::royal_slot24()
    } else if size <= 26.0 {
        assets::royal_slot26()
    } else if size <= 28.0 {
        assets::royal_slot28()
    } else {
        assets::royal_slot32()
    }
}

/// Квадратная кнопка-плитка: фон slotN.png + цветная PNG-иконка.
fn ctrl_btn(
    key: &str,
    label: &str,
    icon: &'static rune::Pixels,
    box_sz: f32,
    icon_sz: f32,
) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(box_sz)
        .h(box_sz)
        .items_center()
        .justify_center()
        .pixels(slot_bg(box_sz))
        .child(el().w(icon_sz).h(icon_sz).pixels(icon));
    hud::with_tip(base, label)
}

fn collapse_btn(s: &State, sz: f32, isz: f32) -> El {
    let label = if s.collapsed { "Развернуть" } else { "Свернуть" };
    let icon = if s.collapsed {
        assets::royal_icon_collapse_down()
    } else {
        assets::royal_icon_collapse()
    };
    ctrl_btn("hud-collapse", label, icon, sz, isz).on_press(|s: &mut State| hud::toggle_collapse(s))
}

fn pin_btn(s: &State, sz: f32, isz: f32) -> El {
    let label = if s.pinned { "Открепить" } else { "Закрепить" };
    let icon = if s.pinned {
        assets::royal_icon_pin()
    } else {
        assets::royal_icon_pin_open()
    };
    ctrl_btn("hud-pin", label, icon, sz, isz).on_press(|s: &mut State| {
        s.pinned = !s.pinned;
        crate::save_hud_ui(s.pinned, s.collapsed);
    })
}

fn close_btn(sz: f32, isz: f32) -> El {
    ctrl_btn("hud-close", "Закрыть LootTrack", assets::royal_icon_close(), sz, isz)
        .on_press(|s: &mut State, tx: &mut Tx| hud::request_quit(s, tx))
}

/// Кнопка «О программе» в стиле квадратной плитки slotN.png (развёрнутый Royal).
fn info_btn(sz: f32, isz: f32) -> El {
    let base = row()
        .key("hud-info")
        .label("О программе")
        .role("button")
        .focusable(true)
        .w(sz)
        .h(sz)
        .items_center()
        .justify_center()
        .pixels(slot_bg(sz))
        .child(hud::info_glyph(isz, R_CREAM));
    hud::with_tip(base, "О программе").on_press(|_: &mut State| crate::open_info_window())
}

/// Маленькая «i» в полосе royal_header_mini компактного Royal (14×14).
fn info_mini_btn() -> El {
    let base = row()
        .key("hud-info")
        .label("О программе")
        .role("button")
        .focusable(true)
        .w(14.0)
        .h(14.0)
        .radius(7.0)
        .items_center()
        .justify_center()
        .hover(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 })
        .child(hud::info_glyph(11.0, R_CREAM));
    hud::with_tip(base, "О программе").on_press(|_: &mut State| crate::open_info_window())
}

/// Глянцевая кнопка «Пауза» (красная) / «Продолжить»-«Играть» (зелёная).
/// variant: 0 = lg 172×34, 1 = sm 76×28 (компакт вертикальный).
fn pause_btn(s: &State, variant: u8) -> El {
    let paused = s.stats.paused;
    let (w, h, tex, label, style, glyph_sz, gap) = match variant {
        0 => (
            172.0,
            34.0,
            if paused {
                assets::royal_btn_play_green_lg()
            } else {
                assets::royal_btn_pause_red_lg()
            },
            if paused { "Продолжить" } else { "Пауза" },
            theme::royal_btn(),
            12.0,
            4.5,
        ),
        _ => (
            76.0,
            28.0,
            if paused {
                assets::royal_btn_play_green_sm()
            } else {
                assets::royal_btn_pause_red_sm()
            },
            if paused { "Играть" } else { "Пауза" },
            theme::royal_btn_sm(),
            9.0,
            3.5,
        ),
    };
    let glyph = if paused {
        hud::play_glyph(glyph_sz, R_BTN_TEXT)
    } else {
        hud::pause_glyph(glyph_sz, R_BTN_TEXT)
    };
    let base = row()
        .key("hud-pause")
        .label(label)
        .role("button")
        .focusable(true)
        .w(w)
        .h(h)
        .items_center()
        .justify_center()
        .pixels(tex)
        .child(
            row()
                .items_center()
                .gap(gap)
                .child(glyph)
                .child(t(el2(label), style, R_BTN_TEXT)),
        );
    hud::with_tip(base, label).on_press(|_: &mut State| crate::toggle_pause())
}

/// В Rune `text` принимает String/&str напрямую; хелпер для явного владения.
fn el2(s: &str) -> String {
    s.to_string()
}

fn menu_tile(
    key: &str,
    label: &str,
    icon: &'static rune::Pixels,
    tile: f32,
    isz: f32,
) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(tile)
        .h(tile)
        .items_center()
        .justify_center()
        .pixels(slot_bg(tile))
        .child(el().w(isz).h(isz).pixels(icon));
    hud::with_tip(base, label)
}

fn menu_unknown(tile: f32, isz: f32) -> El {
    menu_tile("hud-unknown", "Открыть неизвестные", assets::unknown(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Unknown);
            crate::open_panel();
        },
    )
}

fn menu_prices(tile: f32, isz: f32) -> El {
    menu_tile("hud-prices", "Открыть цены", assets::prices(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Prices);
            crate::open_panel();
        },
    )
}

fn reset_btn(sz: f32, isz: f32) -> El {
    ctrl_btn("hud-reset", "Сбросить сессию", assets::reset(), sz, isz).on_press(|s: &mut State| {
        s.confirm_reset = true;
    })
}

fn menu_reset(tile: f32, isz: f32) -> El {
    menu_tile("hud-reset", "Сбросить сессию", assets::reset(), tile, isz).on_press(
        |s: &mut State| {
            s.confirm_reset = true;
        },
    )
}

fn menu_settings(tile: f32, isz: f32) -> El {
    menu_tile("hud-settings", "Открыть настройки", assets::settings(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Settings);
            crate::open_panel();
        },
    )
}

fn menu_items(tile: f32, isz: f32) -> El {
    menu_tile("hud-items", "Открыть предметы", assets::items(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::open_current(s);
        },
    )
}

fn menu_analytics(tile: f32, isz: f32) -> El {
    menu_tile("hud-analytics", "Аналитика и история", assets::analytics(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::open_analytics(s);
        },
    )
}

fn menu_row(tile: f32, isz: f32) -> El {
    row()
        .key("royal-menu")
        .w_full()
        .h(tile)
        .items_center()
        .justify_center()
        .gap(5.0)
        .child(menu_unknown(tile, isz))
        .child(menu_prices(tile, isz))
        .child(menu_reset(tile, isz))
        .child(menu_settings(tile, isz))
        .child(menu_items(tile, isz))
        .child(menu_analytics(tile, isz))
}

struct RRow {
    key: &'static str,
    name: &'static str,
    value: String,
    icon: Option<&'static rune::Pixels>,
    cat: Option<usize>,
}

fn summary_rows(s: &State) -> Vec<RRow> {
    let mut rows = vec![
        RRow {
            key: "total",
            name: "ВСЕГО",
            value: hud::money_short(s.stats.total),
            icon: Some(assets::gold()),
            cat: None,
        },
        RRow {
            key: "rate",
            name: "В ЧАС",
            value: format!("{}/ч", hud::money_short(s.stats.rate)),
            icon: Some(assets::gold()),
            cat: None,
        },
    ];
    if s.exp_hud {
        rows.push(RRow {
            key: "exp",
            name: "ОПЫТ",
            value: hud::money_short(s.stats.exp),
            icon: Some(assets::exp()),
            cat: None,
        });
        rows.push(RRow {
            key: "exp_rate",
            name: "ОПЫТ В ЧАС",
            value: format!("{}/ч", hud::money_short(s.stats.exp_rate)),
            icon: Some(assets::exp()),
            cat: None,
        });
    }
    rows.push(RRow {
        key: "time",
        name: "ВРЕМЯ",
        value: hud::duration(s.stats.elapsed),
        icon: Some(assets::time()),
        cat: None,
    });
    rows
}

fn category_rows(s: &State) -> [RRow; 6] {
    let (gold, trophies, resources, gear, consumables, cards, _rate) = hud::stat_values(s);
    [
        RRow { key: "gold", name: "ЗОЛОТОМ", value: hud::money_short(gold), icon: Some(assets::gold()), cat: Some(0) },
        RRow { key: "trophy", name: "ТРОФЕЯМИ", value: hud::money_short(trophies), icon: Some(assets::trophy()), cat: Some(1) },
        RRow { key: "resource", name: "РЕСУРСАМИ", value: hud::money_short(resources), icon: Some(assets::resource()), cat: Some(2) },
        RRow { key: "gear", name: "ЭКИПИРОВКОЙ", value: hud::money_short(gear), icon: Some(assets::gear()), cat: Some(3) },
        RRow { key: "consumable", name: "РАСХОДНИКАМИ", value: hud::money_short(consumables), icon: Some(assets::consumable()), cat: Some(4) },
        RRow { key: "card", name: "КАРТАМИ", value: hud::money_short(cards), icon: Some(assets::card()), cat: Some(5) },
    ]
}

fn v_divider() -> El {
    el()
        .w(1.0)
        .h(32.0)
        .fill(Color { r: 0.470, g: 0.321, b: 0.157, a: 0.42 })
}

fn table_row_normal(_s: &State, i: usize, r: &RRow) -> El {
    row()
        .key(format!("royal-row-{i}"))
        .w_full()
        .h(34.0)
        .items_center()
        .child(
            row()
                .w(124.0)
                .h(34.0)
                .items_center()
                .pl(12.0)
                .child(t(r.name, theme::royal_name(), R_BROWN)),
        )
        .child(v_divider())
        .child(
            row()
                .w(43.0)
                .h(34.0)
                .items_center()
                .justify_center()
                .child(match r.icon {
                    Some(icon) => el().w(26.0).h(26.0).pixels(icon),
                    None => el().w(26.0).h(26.0),
                }),
        )
        .child(v_divider())
        .child(
            row()
                .grow(1.0)
                .h(34.0)
                .items_center()
                .justify_end()
                .pr(14.0)
                .child(t(r.value.clone(), theme::royal_value(), R_BROWN)),
        )
}

fn table_vertical(s: &State) -> El {
    let mut table = col()
        .key("royal-table")
        .w(320.0)
        .h(if s.exp_hud { 422.0 } else { 354.0 })
        .pixels(if s.exp_hud {
            assets::royal_table_vertical_exp()
        } else {
            assets::royal_table_vertical()
        })
        .pt(24.0)
        .pb(24.0)
        .px(12.0);
    let sums = summary_rows(s);
    let mut row_index = 0usize;
    for r in &sums {
        table = table.child(table_row_normal(s, row_index, r));
        row_index += 1;
    }
    for r in category_rows(s).iter() {
        table = table.child(table_row_normal(s, row_index, r));
        row_index += 1;
    }
    table
}

fn ribbon_pause_normal() -> El {
    row()
        .key("royal-pause-ribbon")
        .w(176.0)
        .h(32.0)
        .pixels(assets::royal_ribbon_pause())
        .items_center()
        .justify_center()
        .child(t("ПАУЗА", theme::royal_ribbon(), R_BTN_TEXT))
        .absolute(92.0, 78.0)
}

fn ribbon_pause_small() -> El {
    row()
        .key("royal-pause-ribbon-sm")
        .w(64.0)
        .h(16.0)
        .pixels(assets::royal_ribbon_pause_small())
        .items_center()
        .justify_center()
        .child(t("ПАУЗА", theme::royal_ribbon_small(), R_BTN_TEXT))
        .absolute(12.0, 21.0)
}

fn header_normal(_s: &State) -> El {
    row()
        .key("header")
        .w_full()
        .h(38.0)
        .pixels(assets::royal_header_bar())
        .items_center()
        .px(5.0)
        .child(el().w(48.0).h(38.0))
        .child(
            row()
                .grow(1.0)
                .items_center()
                .justify_center()
                .child(t("LOOTTRACK", theme::royal_header(), R_CREAM)),
        )
        .child(
            row()
                .w(48.0)
                .h(38.0)
                .items_center()
                .justify_end()
                .child(close_btn(24.0, 16.0)),
        )
}

fn toolbar_normal(s: &State) -> El {
    row()
        .key("royal-toolbar")
        .w_full()
        .h(22.0)
        .items_center()
        .justify_end()
        .pr(8.0)
        .gap(3.0)
        .child(info_btn(22.0, 14.0))
        .child(collapse_btn(s, 22.0, 15.0))
        .child(pin_btn(s, 22.0, 15.0))
}

// ===================== вертикальный обычный =====================
fn v_normal(s: &State) -> El {
    let mut root = col()
        .key("royal-v")
        .w_full()
        .h_full()
        .pixels(if s.exp_hud {
            assets::royal_frame_vertical_exp()
        } else {
            assets::royal_frame_vertical()
        })
        .px(16.0)
        .pt(11.0)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(header_normal(s))
        .child(el().h(4.0))
        .child(toolbar_normal(s))
        .child(el().h(9.0))
        .child(row().w_full().justify_center().child(table_vertical(s)));
    root = root
        .child(el().h(12.0))
        .child(menu_row(32.0, 20.0))
        .child(el().h(8.0))
        .child(row().w_full().justify_center().child(pause_btn(s, 0)))
        .child(el().grow(1.0));
    if s.stats.paused {
        root.push_child(ribbon_pause_normal());
    }
    root
}

// ===================== вертикальный компакт =====================
fn compact_row(
    icon: Option<&'static rune::Pixels>,
    value: String,
    icon_sz: f32,
    h: f32,
    style: TextStyle,
    fill: Option<Color>,
) -> El {
    let row_el = row()
        .w_full()
        .h(h)
        .items_center()
        .pl(3.0)
        .pr(3.0);
    let row_el = match icon {
        Some(icon) => row_el.child(el().w(icon_sz).h(icon_sz).pixels(icon)),
        None => row_el.child(el().w(icon_sz).h(icon_sz)),
    };
    let row_el = row_el
        .child(el().grow(1.0))
        .child(t(value, style, R_CREAM));
    if let Some(c) = fill {
        row_el.fill(c)
    } else {
        row_el
    }
}

/// Вертикальный компакт 88×446: без пергамента, крупные
/// иконки/значения на тёмной подложке рамки.
fn v_compact(s: &State) -> El {
    let mut root = col()
        .key("royal-vc")
        .w_full()
        .h_full()
        .pixels(if s.exp_hud {
            assets::royal_frame_compact_vertical_exp()
        } else {
            assets::royal_frame_compact_vertical()
        })
        .items_center()
        .px(4.0)
        .pt(6.0)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(
            row()
                .w(76.0)
                .h(18.0)
                .pixels(assets::royal_header_mini())
                .items_center()
                // Слева такой же спейсер, как кнопка «i» справа, чтобы надпись
                // LOOTTRACK осталась по центру полосы.
                .child(el().w(14.0).h(14.0))
                .child(
                    row()
                        .grow(1.0)
                        .items_center()
                        .justify_center()
                        .child(t("LOOTTRACK", theme::royal_tiny_center(), R_CREAM)),
                )
                .child(info_mini_btn()),
        )
        .child(el().h(4.0));
    let sums = summary_rows(s);
    let main_fill = Color { r: 1.0, g: 0.86, b: 0.58, a: 0.08 };
    let main_count = if s.exp_hud { 4 } else { 2 };
    for r in sums.iter().take(main_count) {
        root = root.child(compact_row(
            r.icon,
            r.value.clone(),
            26.0,
            32.0,
            theme::royal_value_cv_main(),
            Some(main_fill),
        ));
    }
    root = root.child(row().w(80.0).h(10.0).pixels(assets::royal_divider_compact()));
    let mut rest: Vec<(String, &'static rune::Pixels)> = vec![(
        hud::duration_compact(s.stats.elapsed),
        assets::time(),
    )];
    for r in category_rows(s) {
        rest.push((r.value, r.icon.unwrap_or_else(assets::gold)));
    }
    for (i, (value, icon)) in rest.into_iter().enumerate() {
        let fill = if i % 2 == 1 {
            Some(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.035 })
        } else {
            None
        };
        root = root.child(compact_row(
            Some(icon),
            value,
            26.0,
            30.0,
            theme::royal_value_cv(),
            fill,
        ));
    }
    root = root
        .child(el().h(8.0))
        .child(el().w(76.0).h(1.0).fill(Color { r: 0.80, g: 0.64, b: 0.36, a: 0.45 }))
        .child(el().h(8.0))
        .child(
            col()
                .w(80.0)
                .gap(3.0)
                .items_center()
                .child(
                    row()
                        .gap(4.0)
                        .child(
                            ctrl_btn(
                                "hud-analytics",
                                "Аналитика и история",
                                assets::analytics(),
                                24.0,
                                16.0,
                            )
                            .on_press(|s: &mut State| {
                                crate::panel::open_analytics(s);
                            }),
                        )
                        .child(
                            ctrl_btn(
                                "hud-items",
                                "Открыть предметы",
                                assets::items(),
                                24.0,
                                16.0,
                            )
                            .on_press(|s: &mut State| {
                                crate::panel::open_current(s);
                            }),
                        )
                        .child(collapse_btn(s, 24.0, 16.0)),
                )
                .child(
                    row()
                        .gap(4.0)
                        .child(pin_btn(s, 24.0, 16.0))
                        .child(reset_btn(24.0, 16.0))
                        .child(close_btn(24.0, 16.0)),
                ),
        )
        .child(el().h(14.0))
        .child(row().w_full().justify_center().child(pause_btn(s, 1)))
        .child(el().grow(1.0));
    if s.stats.paused {
        root.push_child(ribbon_pause_small());
    }
    root
}

/// Логотип рисуется в отдельном прозрачном окне 128×128 поверх всего;
/// его центр выставляется в левый верхний угол HUD (см. logo_loop).
pub fn logo_window_view(s: &State, _cx: &mut Cx<State>) -> El {
    let base = crate::logo_draw_size();
    let k = if s.scale > 0.0 { s.scale } else { 1.0 };
    let sz = (base * k).clamp(0.0, 128.0);
    if sz <= 0.0 {
        return el().key("logo-win").w_full().h_full().padding(0.0);
    }
    row()
        .key("logo-win")
        .w_full()
        .h_full()
        .padding(0.0)
        .items_center()
        .justify_center()
        .child(el().w(sz).h(sz).pixels(assets::royal_logo()))
}

pub(crate) fn view(s: &State) -> El {
    let (mut root, logo_sz) = if s.collapsed {
        (v_compact(s), 40.0)
    } else {
        (v_normal(s), 72.0)
    };
    crate::set_logo_state(true, logo_sz);
    if s.confirm_reset {
        root.push_child(hud::reset_dialog(s.theme, s.collapsed));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_rows_include_exp_only_when_hud_visible() {
        let on = State { exp_hud: true, ..State::default() };
        let keys: Vec<&str> = summary_rows(&on).iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["total", "rate", "exp", "exp_rate", "time"]);
        let off = State { exp_hud: false, ..State::default() };
        let keys: Vec<&str> = summary_rows(&off).iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["total", "rate", "time"]);
    }

    #[test]
    fn info_buttons_build_with_expected_keys() {
        assert_eq!(info_btn(22.0, 14.0).key_ref(), Some("hud-info"));
        assert_eq!(info_mini_btn().key_ref(), Some("hud-info"));
    }

    #[test]
    fn category_rows_use_instrumental_case() {
        let s = State::default();
        let names: Vec<&str> = category_rows(&s).iter().map(|r| r.name).collect();
        assert_eq!(
            names,
            vec!["ЗОЛОТОМ", "ТРОФЕЯМИ", "РЕСУРСАМИ", "ЭКИПИРОВКОЙ", "РАСХОДНИКАМИ", "КАРТАМИ"]
        );
    }
}
===== END FILE: ui-rune/src/royal.rs =====


===== FILE: ui-rune/src/update.rs (1275 lines, 53405 bytes) =====
//! Автообновление LootTrack через GitHub Releases.
//!
//! Проверка `releases/latest` (WinHTTP), сравнение версий, скачивание портативного
//! zip с проверкой SHA-256, распаковка в staging и запуск временного updater-процесса
//! (копии текущего exe с `--apply-update`), который после выхода приложения заменяет
//! программные файлы, не трогая пользовательские данные, и запускает новый exe.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::hud::State;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/KirillAbramkin/LootTrack/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/KirillAbramkin/LootTrack/releases/latest";
pub const ASSET_NAME: &str = "LootTrack-portable.zip";

const AUTO_CHECK_DELAY: Duration = Duration::from_secs(8);
const AUTO_CHECK_PERIOD: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Нормализованная версия без `v` (например, `1.2.0`).
    pub version: String,
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub asset_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading { downloaded: u64, total: u64 },
    Installing,
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    pub release: Option<ReleaseInfo>,
    pub error: String,
    /// Открыта модалка «Доступно обновление».
    pub prompt_open: bool,
    /// Версия, про которую уже автоматически предлагали обновление в этом запуске.
    pub prompted_version: Option<String>,
    /// Версия, отложенная кнопкой «Позже» (до следующего запуска).
    pub dismissed_version: Option<String>,
}

impl UpdateState {
    pub fn version(&self) -> &str {
        APP_VERSION
    }
}

// ---------------------------------------------------------------------------
// Версии
// ---------------------------------------------------------------------------

fn version_tuple(text: &str) -> Option<[u64; 3]> {
    let clean = text.trim().trim_start_matches(['v', 'V']);
    let numeric = clean.split(['-', '+']).next()?;
    let mut parts = numeric.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some([major, minor, patch])
}

/// `latest` новее `current` (сравнение числовых частей semver).
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (version_tuple(latest), version_tuple(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Разбор ответа GitHub Releases
// ---------------------------------------------------------------------------

pub fn parse_release_json(value: &Value) -> Result<ReleaseInfo, String> {
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("в ответе GitHub нет tag_name")?
        .trim()
        .to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if version_tuple(&version).is_none() {
        return Err(format!("непонятный тег версии: {tag}"));
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&tag)
        .to_string();
    let notes = value
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let html_url = value
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();
    let assets = value
        .get("assets")
        .and_then(Value::as_array)
        .ok_or("в релизе нет списка assets")?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some(ASSET_NAME))
        .ok_or_else(|| format!("в релизе нет ассета {ASSET_NAME}"))?;
    let asset_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or("у ассета нет browser_download_url")?
        .to_string();
    if !asset_url.starts_with("https://") {
        return Err("ссылка на ассет должна быть https".to_string());
    }
    let asset_size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
    let asset_sha256 = asset
        .get("digest")
        .and_then(Value::as_str)
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64);
    Ok(ReleaseInfo {
        version,
        tag,
        name,
        notes,
        html_url,
        asset_url,
        asset_size,
        asset_sha256,
    })
}

pub fn check_for_update(current: &str) -> Result<Option<ReleaseInfo>, String> {
    let ua = format!("LootTrack/{current}");
    let headers = format!(
        "Accept: application/vnd.github+json\r\nUser-Agent: {ua}\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
    );
    let mut body = Vec::new();
    http::get(RELEASES_API_URL, &ua, &headers, |chunk| {
        body.extend_from_slice(chunk);
        Ok(())
    })?;
    let value: Value = serde_json::from_slice(&body)
        .map_err(|e| format!("некорректный ответ GitHub: {e}"))?;
    let release = parse_release_json(&value)?;
    if is_newer_version(&release.version, current) {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// SHA-256 (чистый Rust; без внешних зависимостей)
// ---------------------------------------------------------------------------

pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

// ---------------------------------------------------------------------------
// Сеть: WinHTTP (только Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[allow(unsafe_code)]
mod http {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn parse_https(url: &str) -> Result<(String, u16, String), String> {
        let rest = url
            .strip_prefix("https://")
            .ok_or("поддерживаются только https-ссылки")?;
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (
                h,
                p.parse::<u16>().map_err(|_| "неверный порт в ссылке")?,
            ),
            None => (hostport, INTERNET_DEFAULT_HTTPS_PORT),
        };
        if host.is_empty() {
            return Err("пустой хост в ссылке".to_string());
        }
        Ok((host.to_string(), port, path.to_string()))
    }

    /// Выполняет HTTPS GET и передаёт тело по частям в `on_chunk`.
    #[allow(unsafe_code)]
    pub fn get(
        url: &str,
        user_agent: &str,
        headers: &str,
        mut on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        let (host, port, path) = parse_https(url)?;
        let agent_w = wide(user_agent);
        let host_w = wide(&host);
        let path_w = wide(&path);
        let verb_w = wide("GET");
        let headers_w = wide(headers);
        unsafe {
            let session = WinHttpOpen(
                agent_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            );
            if session.is_null() {
                return Err("не удалось инициализировать WinHTTP".to_string());
            }
            let result = (|| -> Result<(), String> {
                WinHttpSetTimeouts(session, 5000, 10000, 15000, 30000);
                let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
                if connect.is_null() {
                    return Err("не удалось подключиться к серверу".to_string());
                }
                let res = (|| -> Result<(), String> {
                    let request = WinHttpOpenRequest(
                        connect,
                        verb_w.as_ptr(),
                        path_w.as_ptr(),
                        ptr::null(),
                        ptr::null(),
                        ptr::null(),
                        WINHTTP_FLAG_SECURE,
                    );
                    if request.is_null() {
                        return Err("не удалось создать HTTP-запрос".to_string());
                    }
                    let res = (|| -> Result<(), String> {
                        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
                        let _ = WinHttpSetOption(
                            request,
                            WINHTTP_OPTION_REDIRECT_POLICY,
                            &policy as *const u32 as *const c_void,
                            std::mem::size_of::<u32>() as u32,
                        );
                        let ok = if headers.is_empty() {
                            WinHttpSendRequest(
                                request,
                                ptr::null(),
                                0,
                                ptr::null(),
                                0,
                                0,
                                0,
                            )
                        } else {
                            WinHttpSendRequest(
                                request,
                                headers_w.as_ptr(),
                                headers_w.len().saturating_sub(1) as u32,
                                ptr::null(),
                                0,
                                0,
                                0,
                            )
                        };
                        if ok == 0 {
                            return Err("не удалось отправить HTTP-запрос".to_string());
                        }
                        if WinHttpReceiveResponse(request, ptr::null_mut()) == 0 {
                            return Err("сервер не ответил".to_string());
                        }
                        let mut status: u32 = 0;
                        let mut len = std::mem::size_of::<u32>() as u32;
                        let got = WinHttpQueryHeaders(
                            request,
                            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                            ptr::null(),
                            &mut status as *mut u32 as *mut c_void,
                            &mut len,
                            ptr::null_mut(),
                        );
                        if got == 0 {
                            return Err("не удалось узнать статус ответа".to_string());
                        }
                        match status {
                            200 => {}
                            404 => {
                                return Err(
                                    "не найдено (404): возможно, репозиторий ещё приватный или релиз отсутствует"
                                        .to_string(),
                                )
                            }
                            other => return Err(format!("HTTP {other}")),
                        }
                        let mut buf = vec![0u8; 64 * 1024];
                        loop {
                            let mut read: u32 = 0;
                            if WinHttpReadData(
                                request,
                                buf.as_mut_ptr() as *mut c_void,
                                buf.len() as u32,
                                &mut read,
                            ) == 0
                            {
                                return Err("ошибка чтения ответа".to_string());
                            }
                            if read == 0 {
                                break;
                            }
                            on_chunk(&buf[..read as usize])?;
                        }
                        Ok(())
                    })();
                    WinHttpCloseHandle(request);
                    res
                })();
                WinHttpCloseHandle(connect);
                res
            })();
            WinHttpCloseHandle(session);
            result
        }
    }
}

#[cfg(not(windows))]
mod http {
    pub fn get(
        _url: &str,
        _user_agent: &str,
        _headers: &str,
        _on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        Err("обновления поддерживаются только в Windows".to_string())
    }
}

// ---------------------------------------------------------------------------
// Скачивание, распаковка, установка
// ---------------------------------------------------------------------------

pub fn download_asset(
    url: &str,
    dest: &Path,
    expected_size: u64,
    expected_sha256: &str,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("не удалось создать папку загрузки: {e}"))?;
    }
    let mut file = File::create(dest).map_err(|e| format!("не удалось создать файл: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_report = Instant::now();
    on_progress(0, expected_size);
    let ua = format!("LootTrack/{APP_VERSION}");
    let download_result = http::get(url, &ua, "", |chunk| {
        downloaded += chunk.len() as u64;
        if expected_size > 0 && downloaded > expected_size {
            return Err(format!(
                "файл больше ожидаемого размера ({downloaded} > {expected_size} Б) — загрузка прервана"
            ));
        }
        file.write_all(chunk)
            .map_err(|e| format!("ошибка записи файла: {e}"))?;
        hasher.update(chunk);
        if last_report.elapsed() >= Duration::from_millis(200) {
            last_report = Instant::now();
            on_progress(downloaded, expected_size);
        }
        Ok(())
    });
    if let Err(err) = download_result {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err(err);
    }
    if let Err(err) = file.flush() {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err(format!("ошибка записи файла: {err}"));
    }
    drop(file);
    on_progress(downloaded, expected_size);
    if expected_size > 0 && downloaded != expected_size {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "размер загруженного файла {downloaded} Б не совпадает с ожидаемым {expected_size} Б"
        ));
    }
    let actual = hasher.finalize_hex();
    if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "контрольная сумма не совпадает (ожидалось {expected_sha256}, получено {actual})"
        ));
    }
    Ok(())
}

pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<usize, String> {
    fs::create_dir_all(dest).map_err(|e| format!("не удалось создать папку распаковки: {e}"))?;
    let file = File::open(zip_path).map_err(|e| format!("не удалось открыть архив: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("некорректный zip-архив: {e}"))?;
    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("ошибка чтения архива: {e}"))?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("недопустимый путь в архиве: {}", entry.name()));
        };
        let out = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("не удалось создать папку: {e}"))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("не удалось создать папку: {e}"))?;
        }
        let mut f = File::create(&out).map_err(|e| format!("не удалось создать файл: {e}"))?;
        std::io::copy(&mut entry, &mut f).map_err(|e| format!("ошибка распаковки: {e}"))?;
        count += 1;
    }
    Ok(count)
}

/// Копирует программные файлы из staging в целевую папку; существующие файлы
/// `sounds/*` не перезаписываются (пользовательские звуки сохраняются).
pub fn apply_staging_files(staging: &Path, target: &Path) -> Result<usize, String> {
    if !staging.is_dir() {
        return Err("папка обновления не найдена".to_string());
    }
    let mut count = 0usize;
    copy_tree(staging, target, staging, &mut count)?;
    Ok(count)
}

fn copy_tree(src: &Path, dst: &Path, root: &Path, count: &mut usize) -> Result<(), String> {
    let entries = fs::read_dir(src).map_err(|e| format!("не удалось прочитать {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_path_buf();
        let out = dst.join(&rel);
        if path.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("не удалось создать {}: {e}", out.display()))?;
            copy_tree(&path, dst, root, count)?;
            continue;
        }
        let rel_text = rel.to_string_lossy().replace('\\', "/").to_lowercase();
        if rel_text.starts_with("sounds/") && out.exists() {
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("не удалось создать {}: {e}", parent.display()))?;
        }
        let mut last_err = None;
        for _ in 0..20 {
            match fs::copy(&path, &out) {
                Ok(_) => {
                    last_err = None;
                    break;
                }
                Err(err) => {
                    last_err = Some(err);
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
        }
        if let Some(err) = last_err {
            return Err(format!("не удалось скопировать {}: {err}", rel.display()));
        }
        *count += 1;
    }
    Ok(())
}

/// Ожидание выхода процесса по PID (Windows); по таймауту продолжает работу.
#[cfg(windows)]
#[allow(unsafe_code)]
fn wait_for_pid(pid: u32, timeout_ms: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return Ok(());
        }
        let result = WaitForSingleObject(handle, timeout_ms);
        CloseHandle(handle);
        if result == WAIT_OBJECT_0 {
            Ok(())
        } else if result == WAIT_TIMEOUT {
            Err(format!(
                "процесс {pid} не завершился за {} с",
                timeout_ms / 1000
            ))
        } else {
            Err(format!("ожидание процесса {pid} завершилось кодом {result}"))
        }
    }
}

#[cfg(not(windows))]
fn wait_for_pid(_pid: u32, _timeout_ms: u32) -> Result<(), String> {
    Ok(())
}

fn append_update_log(target: &Path, message: &str) {
    let path = target.join("update.log");
    let line = format!("[{}] {message}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Запускает временную копию текущего exe в режиме `--apply-update`.
pub fn spawn_updater(staging: &Path, target: &Path) -> Result<(), String> {
    let temp_dir = std::env::temp_dir().join("LootTrackUpdate");
    fs::create_dir_all(&temp_dir).map_err(|e| format!("не удалось создать временную папку: {e}"))?;
    let updater = temp_dir.join("LootTrackUpdater.exe");
    let current = std::env::current_exe().map_err(|e| format!("не удалось найти exe: {e}"))?;
    fs::copy(&current, &updater).map_err(|e| format!("не удалось подготовить updater: {e}"))?;
    let mut command = Command::new(&updater);
    command
        .arg("--apply-update")
        .arg("--wait-pid")
        .arg(std::process::id().to_string())
        .arg("--staging")
        .arg(staging)
        .arg("--target")
        .arg(target)
        .current_dir(&temp_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
        .spawn()
        .map_err(|e| format!("не удалось запустить updater: {e}"))?;
    Ok(())
}

/// Пытается запустить `LootTrack.exe` из целевой папки (возврат приложения
/// при ошибке обновления) и пишет результат в `update.log`.
fn try_start_target(target: &Path) -> bool {
    let exe = target.join("LootTrack.exe");
    if !exe.is_file() {
        append_update_log(
            target,
            "В целевой папке нет LootTrack.exe — запуск невозможен",
        );
        return false;
    }
    match Command::new(&exe).current_dir(target).spawn() {
        Ok(child) => {
            append_update_log(target, &format!("Запущен LootTrack.exe (pid {})", child.id()));
            true
        }
        Err(err) => {
            append_update_log(target, &format!("Не удалось запустить LootTrack.exe: {err}"));
            false
        }
    }
}

/// Режим updater-процесса: дождаться выхода старого приложения, скопировать
/// обновлённые файлы, запустить новый exe. Вызывается из `main()` до всего.
pub fn run_apply_update(args: &[String]) -> i32 {
    let target = arg_value(args, "--target")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let staging = arg_value(args, "--staging")
        .map(PathBuf::from)
        .unwrap_or_default();
    let wait_pid = arg_value(args, "--wait-pid").and_then(|s| s.parse::<u32>().ok());
    append_update_log(
        &target,
        &format!(
            "Запуск обновления: до обновления {APP_VERSION}, pid={wait_pid:?}, staging={}, target={}",
            staging.display(),
            target.display()
        ),
    );
    if let Some(pid) = wait_pid {
        if let Err(err) = wait_for_pid(pid, 60_000) {
            append_update_log(&target, &format!("Ожидание процесса: {err}"));
            try_start_target(&target);
            return 1;
        }
    }
    if !staging.join("LootTrack.exe").is_file() {
        let msg = "в папке обновления нет LootTrack.exe";
        append_update_log(&target, &format!("Ошибка: {msg}"));
        try_start_target(&target);
        return 1;
    }
    if !staging.join("Tesseract-OCR").is_dir() {
        let msg = "в папке обновления нет Tesseract-OCR";
        append_update_log(&target, &format!("Ошибка: {msg}"));
        try_start_target(&target);
        return 1;
    }
    match apply_staging_files(&staging, &target) {
        Ok(count) => append_update_log(&target, &format!("Скопировано файлов: {count}")),
        Err(err) => {
            append_update_log(&target, &format!("Ошибка копирования: {err}"));
            try_start_target(&target);
            return 1;
        }
    }
    let exe = target.join("LootTrack.exe");
    match Command::new(&exe).current_dir(&target).spawn() {
        Ok(child) => {
            append_update_log(&target, &format!("Запущен новый LootTrack.exe (pid {})", child.id()));
            // Убираем staging и zip; сам updater-файл удалится при следующем запуске.
            if let Some(parent) = staging.parent() {
                let _ = fs::remove_dir_all(&staging);
                let _ = fs::remove_file(parent.join("LootTrack-portable.zip"));
            }
            0
        }
        Err(err) => {
            append_update_log(
                &target,
                &format!("Не удалось запустить новый LootTrack.exe: {err}"),
            );
            try_start_target(&target);
            1
        }
    }
}

/// Удаляет старые временные файлы обновления при обычном запуске (игнорируя занятые).
pub fn cleanup_temp() {
    let temp_dir = std::env::temp_dir().join("LootTrackUpdate");
    let _ = fs::remove_dir_all(&temp_dir);
}

// ---------------------------------------------------------------------------
// Фоновые проверки/установка (UI-поток обновляется через AppHandle::update)
// ---------------------------------------------------------------------------

static CHECK_BUSY: AtomicBool = AtomicBool::new(false);
static INSTALL_BUSY: AtomicBool = AtomicBool::new(false);

/// Применяет результат проверки к состоянию; возвращает true, если нужно открыть панель.
pub fn apply_check_result(
    update: &mut UpdateState,
    result: Result<Option<ReleaseInfo>, String>,
    manual: bool,
) -> bool {
    match result {
        Ok(Some(release)) => {
            let version = release.version.clone();
            update.release = Some(release);
            update.phase = UpdatePhase::Available;
            update.error.clear();
            if manual {
                update.prompt_open = true;
                update.prompted_version = Some(version);
                true
            } else if update.dismissed_version.as_deref() != Some(version.as_str())
                && update.prompted_version.as_deref() != Some(version.as_str())
            {
                update.prompted_version = Some(version);
                update.prompt_open = true;
                true
            } else {
                false
            }
        }
        Ok(None) => {
            update.release = None;
            update.prompt_open = false;
            update.error.clear();
            update.phase = UpdatePhase::UpToDate;
            manual
        }
        Err(err) => {
            if manual {
                update.error = err;
                update.phase = UpdatePhase::Error;
                true
            } else {
                // Автопроверка не беспокоит ошибками (например, репозиторий ещё приватный).
                if update.release.is_none() && matches!(update.phase, UpdatePhase::Checking) {
                    update.phase = UpdatePhase::Idle;
                }
                false
            }
        }
    }
}

/// Запускает фоновую проверку обновлений: через 8 секунд после старта и затем
/// каждые 6 часов. Ошибки автоматической проверки не показываются.
pub fn spawn_periodic(handle: crate::AppHandle<State>) {
    std::thread::spawn(move || {
        std::thread::sleep(AUTO_CHECK_DELAY);
        loop {
            if !CHECK_BUSY.swap(true, Ordering::SeqCst) {
                let result = check_for_update(APP_VERSION);
                let h = handle.clone();
                h.update(move |s: &mut State, _| {
                    let open = apply_check_result(&mut s.update, result, false);
                    if open {
                        crate::open_panel();
                    }
                });
                CHECK_BUSY.store(false, Ordering::SeqCst);
            }
            std::thread::sleep(AUTO_CHECK_PERIOD);
        }
    });
}

/// Ручная проверка обновлений (кнопка в настройках / пункт трея).
pub fn manual_check(s: &mut State) {
    s.panel.section = crate::panel::Section::Settings;
    s.panel.settings_tab = crate::panel::SettingsTab::General;
    if CHECK_BUSY.swap(true, Ordering::SeqCst) {
        // Уже идёт проверка — показываем статус и открываем карточку обновлений.
        s.update.phase = UpdatePhase::Checking;
        s.update.error.clear();
        crate::open_panel();
        return;
    }
    let handle = crate::HANDLE
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned());
    s.update.phase = UpdatePhase::Checking;
    s.update.error.clear();
    let Some(handle) = handle else {
        s.update.phase = UpdatePhase::Error;
        s.update.error = "проверка доступна только в запущенном приложении".to_string();
        CHECK_BUSY.store(false, Ordering::SeqCst);
        return;
    };
    crate::open_panel();
    std::thread::spawn(move || {
        let result = check_for_update(APP_VERSION);
        handle.update(move |s: &mut State, _| {
            let open = apply_check_result(&mut s.update, result, true);
            if open {
                crate::open_panel();
            }
        });
        CHECK_BUSY.store(false, Ordering::SeqCst);
    });
}

/// Запускает скачивание/распаковку/подготовку обновления в фоне.
pub fn start_install(s: &mut State) {
    let Some(release) = s.update.release.clone() else {
        s.update.phase = UpdatePhase::Error;
        s.update.error = "нет данных об обновлении — проверьте обновления ещё раз".to_string();
        return;
    };
    if INSTALL_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = crate::HANDLE
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().cloned());
    let Some(handle) = handle else {
        INSTALL_BUSY.store(false, Ordering::SeqCst);
        s.update.phase = UpdatePhase::Error;
        s.update.error = "установка доступна только в запущенном приложении".to_string();
        return;
    };
    s.update.phase = UpdatePhase::Downloading {
        downloaded: 0,
        total: release.asset_size,
    };
    s.update.error.clear();
    std::thread::spawn(move || {
        match install_release(&release, &handle) {
            Ok(()) => {
                handle.update(|s: &mut State, tx: &mut crate::Tx| {
                    s.update.phase = UpdatePhase::Installing;
                    s.update.error.clear();
                    crate::snapshot_positions();
                    tx.quit();
                });
            }
            Err(err) => {
                handle.update(move |s: &mut State, _| {
                    s.update.phase = UpdatePhase::Error;
                    s.update.error = err;
                    s.update.prompt_open = true;
                });
                INSTALL_BUSY.store(false, Ordering::SeqCst);
            }
        }
    });
}

fn install_release(release: &ReleaseInfo, handle: &crate::AppHandle<State>) -> Result<(), String> {
    let Some(expected_sha) = release.asset_sha256.clone() else {
        return Err("в релизе не указана SHA-256 ассета — обновление отменено".to_string());
    };
    let temp_dir = std::env::temp_dir().join("LootTrackUpdate");
    let work = temp_dir.join("work");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("не удалось создать временную папку: {e}"))?;
    let zip_path = work.join(ASSET_NAME);
    let mut last_report = Instant::now();
    download_asset(
        &release.asset_url,
        &zip_path,
        release.asset_size,
        &expected_sha,
        |downloaded, total| {
            if last_report.elapsed() >= Duration::from_millis(200) || downloaded == total {
                last_report = Instant::now();
                let h = handle.clone();
                h.update(move |s: &mut State, _| {
                    if matches!(s.update.phase, UpdatePhase::Downloading { .. }) {
                        s.update.phase = UpdatePhase::Downloading { downloaded, total };
                    }
                });
            }
        },
    )?;
    let staging = work.join("staging");
    extract_zip(&zip_path, &staging)?;
    if !staging.join("LootTrack.exe").is_file() {
        return Err("в архиве обновления нет LootTrack.exe".to_string());
    }
    if !staging.join("Tesseract-OCR").is_dir() {
        return Err("в архиве обновления нет Tesseract-OCR".to_string());
    }
    let current = std::env::current_exe().map_err(|e| format!("не удалось найти exe: {e}"))?;
    let target = current
        .parent()
        .ok_or("не удалось определить папку приложения")?
        .to_path_buf();
    spawn_updater(&staging, &target)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Тесты
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn version_comparison_handles_v_prefix_and_numbers() {
        assert!(is_newer_version("1.2.0", "1.0.0"));
        assert!(is_newer_version("v1.10.0", "v1.2.0"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("2.0", "1.9.9"));
        assert!(!is_newer_version("не версия", "1.0.0"));
    }

    #[test]
    fn release_json_parses_asset_notes_and_digest() {
        let digest = "a".repeat(64);
        let value = json!({
            "tag_name": "v1.2.0",
            "name": "LootTrack 1.2.0",
            "body": "Что нового:\n- обновления по воздуху",
            "html_url": "https://github.com/KirillAbramkin/LootTrack/releases/tag/v1.2.0",
            "assets": [
                {"name": "other.zip", "browser_download_url": "https://example.com/other.zip", "size": 1},
                {
                    "name": "LootTrack-portable.zip",
                    "browser_download_url": "https://github.com/KirillAbramkin/LootTrack/releases/download/v1.2.0/LootTrack-portable.zip",
                    "size": 41729387u64,
                    "digest": format!("sha256:{digest}")
                }
            ]
        });
        let release = parse_release_json(&value).unwrap();
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.tag, "v1.2.0");
        assert_eq!(release.name, "LootTrack 1.2.0");
        assert!(release.notes.contains("обновления по воздуху"));
        assert_eq!(release.asset_size, 41_729_387);
        assert_eq!(release.asset_sha256.as_deref(), Some(digest.as_str()));
        // Нет ассета — ошибка.
        assert!(parse_release_json(&json!({"tag_name": "v1.2.0", "assets": []})).is_err());
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Длинный ввод с несколькими блоками.
        let long = vec![b'a'; 1000];
        let mut h = Sha256::new();
        h.update(&long[..10]);
        h.update(&long[10..]);
        assert_eq!(
            h.finalize_hex(),
            sha256_hex(&long)
        );
        assert_eq!(
            sha256_hex(&long),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn extract_zip_and_apply_staging_preserve_user_data_and_sounds() {
        let base = std::env::temp_dir().join(format!(
            "loottrack_update_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let zip_path = base.join("test.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("LootTrack.exe", opts).unwrap();
            zw.write_all(b"new-exe").unwrap();
            zw.start_file("locations.db", opts).unwrap();
            zw.write_all(b"new-db").unwrap();
            zw.start_file("sounds/game.mp3", opts).unwrap();
            zw.write_all(b"new-sound").unwrap();
            zw.start_file("sounds/new.mp3", opts).unwrap();
            zw.write_all(b"new-sound-2").unwrap();
            zw.finish().unwrap();
        }
        let staging = base.join("staging");
        let extracted = extract_zip(&zip_path, &staging).unwrap();
        assert_eq!(extracted, 4);
        assert!(staging.join("LootTrack.exe").is_file());

        let target = base.join("target");
        fs::create_dir_all(target.join("sounds")).unwrap();
        fs::write(target.join("LootTrack.exe"), b"old-exe").unwrap();
        fs::write(target.join("loottrack.db"), b"user-db").unwrap();
        fs::write(target.join("settings.json"), b"user-settings").unwrap();
        fs::write(target.join("sounds").join("game.mp3"), b"user-sound").unwrap();
        let copied = apply_staging_files(&staging, &target).unwrap();
        assert_eq!(copied, 3);
        assert_eq!(fs::read(target.join("LootTrack.exe")).unwrap(), b"new-exe");
        assert_eq!(fs::read(target.join("locations.db")).unwrap(), b"new-db");
        // Пользовательские данные не тронуты, звук не перезаписан, новый звук добавлен.
        assert_eq!(fs::read(target.join("loottrack.db")).unwrap(), b"user-db");
        assert_eq!(fs::read(target.join("settings.json")).unwrap(), b"user-settings");
        assert_eq!(
            fs::read(target.join("sounds").join("game.mp3")).unwrap(),
            b"user-sound"
        );
        assert_eq!(
            fs::read(target.join("sounds").join("new.mp3")).unwrap(),
            b"new-sound-2"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn extract_zip_rejects_parent_and_absolute_paths() {
        let base = std::env::temp_dir().join(format!(
            "loottrack_update_traversal_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let dest = base.join("dest");
        // ZipWriter::start_file не пропускает "../" в имени — проверяем через
        // ручную минимальную запись с таким именем в central directory.
        // Проще: проверяем, что enclosed_name защищает и для безопасного имени
        // с точкой-точкой внутри (не выходящего наружу), а также что
        // экстрактор не создаёт файл вне dest.
        let safe_zip = base.join("safe.zip");
        {
            let file = File::create(&safe_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("LootTrack.exe", opts).unwrap();
            zw.write_all(b"exe").unwrap();
            zw.finish().unwrap();
        }
        assert_eq!(extract_zip(&safe_zip, &dest).unwrap(), 1);
        assert!(dest.join("LootTrack.exe").is_file());
        // Архив с "../" в имени: extract_zip должен отказаться и не писать наружу.
        let raw_zip = base.join("evil.zip");
        {
            let file = File::create(&raw_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../evil.txt", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        let evil_dest = base.join("evil_dest");
        let err = extract_zip(&raw_zip, &evil_dest).unwrap_err();
        assert!(err.contains("недопустимый путь"), "{err}");
        assert!(!base.join("evil.txt").exists(), "файл не должен выйти из dest");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore]
    fn live_check_github_api_returns_update_or_clear_error() {
        match check_for_update(APP_VERSION) {
            Ok(Some(rel)) => assert!(!rel.version.is_empty()),
            Ok(None) => {}
            Err(err) => assert!(
                err.contains("404") || err.contains("приватный") || err.contains("WinHTTP") || err.contains("HTTP"),
                "неожиданная ошибка сети: {err}"
            ),
        }
    }

    #[test]
    fn update_state_transitions_prompt_once_and_manual_reopens() {
        let release = ReleaseInfo {
            version: "1.2.0".to_string(),
            tag: "v1.2.0".to_string(),
            name: "LootTrack 1.2.0".to_string(),
            notes: "- изменения".to_string(),
            html_url: "https://example.com".to_string(),
            asset_url: "https://example.com/LootTrack-portable.zip".to_string(),
            asset_size: 100,
            asset_sha256: Some("0".repeat(64)),
        };
        let mut state = UpdateState::default();
        assert!(apply_check_result(&mut state, Ok(Some(release.clone())), false));
        assert_eq!(state.phase, UpdatePhase::Available);
        assert!(state.prompt_open);
        // Повторная авто-проверка не открывает модалку снова.
        let mut state2 = state.clone();
        state2.prompt_open = false;
        assert!(!apply_check_result(&mut state2, Ok(Some(release.clone())), false));
        assert!(!state2.prompt_open);
        // «Позже» + повторная авто-проверка не беспокоят, ручная — открывает.
        state2.dismissed_version = Some("1.2.0".to_string());
        assert!(!apply_check_result(&mut state2, Ok(Some(release.clone())), false));
        assert!(apply_check_result(&mut state2, Ok(Some(release)), true));
        assert!(state2.prompt_open);
        // Нет обновления.
        assert!(apply_check_result(&mut state2, Ok(None), true));
        assert_eq!(state2.phase, UpdatePhase::UpToDate);
        // Ошибка авто — без показа (Idle), ручная — Error с текстом.
        let mut state3 = UpdateState {
            phase: UpdatePhase::Checking,
            ..UpdateState::default()
        };
        assert!(!apply_check_result(&mut state3, Err("сеть недоступна".into()), false));
        assert_eq!(state3.phase, UpdatePhase::Idle);
        assert!(state3.error.is_empty());
        let mut state4 = UpdateState::default();
        assert!(apply_check_result(&mut state4, Err("сеть недоступна".into()), true));
        assert_eq!(state4.phase, UpdatePhase::Error);
        assert_eq!(state4.error, "сеть недоступна");
    }
}
===== END FILE: ui-rune/src/update.rs =====


===== FILE: ui-rune/src/supporters.rs (247 lines, 10064 bytes) =====
//! Зал славы: ники игроков, поддержавших LootTrack.
//!
//! Список лежит в `supporters.json` (рядом с exe / в data-dir / в корне проекта),
//! хронологический, без топа/сумм/дат; пополняется вручную без пересборки exe.
//! Форматы: массив строк `["Ник"]` или массив объектов `[{"name":"Ник","note":"за тестирование"}]`
//! (также `nick` и обёртка `{"supporters":[...]}`); `note` — необязательная подпись
//! в «Зале славы» (в надписях «Спасибо, <ник>!» показывается только ник).
//! Файла нет или список пуст — вкладка «Зал славы» доступна, но показывает
//! заглушку «Здесь могли быть ВЫ», а надписи «Спасибо, <ник>!» не показываются.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

static ENTRIES: OnceLock<Vec<(String, String)>> = OnceLock::new();
static LIST: OnceLock<Vec<String>> = OnceLock::new();
static NOTES: OnceLock<HashMap<String, String>> = OnceLock::new();
static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_data_dir(path: &Path) {
    if let Ok(mut guard) = DATA_DIR.lock() {
        *guard = Some(path.to_path_buf());
    }
}

fn add_entry(out: &mut Vec<(String, String)>, name: &str, note: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let note = note.trim();
    if let Some(pos) = out.iter().position(|(n, _)| n == name) {
        if !note.is_empty() {
            out[pos].1 = note.to_string();
        }
        return;
    }
    out.push((name.to_string(), note.to_string()));
}

/// Разбирает JSON: массив строк/объектов или `{"supporters": [...]}` → `(ник, заметка)`.
fn parse_supporters(raw: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let items: &[Value] = match raw {
        Value::Array(a) => a.as_slice(),
        Value::Object(o) => o
            .get("supporters")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        _ => &[],
    };
    for item in items {
        match item {
            Value::String(s) => add_entry(&mut out, s, ""),
            Value::Object(o) => {
                let name = o
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| o.get("nick").and_then(Value::as_str));
                let note = o.get("note").and_then(Value::as_str).unwrap_or("");
                if let Some(s) = name {
                    add_entry(&mut out, s, note);
                }
            }
            _ => {}
        }
    }
    out
}

/// Читает список из конкретного файла; ошибки/пустой файл → пустой список.
pub(crate) fn load_from(path: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    match serde_json::from_slice::<Value>(bytes) {
        Ok(raw) => parse_supporters(&raw),
        Err(err) => {
            crate::engine::log_warn(
                "supporters",
                &format!("битый JSON {}: {err}", path.display()),
            );
            Vec::new()
        }
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = DATA_DIR.lock() {
        if let Some(dir) = guard.as_ref() {
            out.push(dir.join("supporters.json"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("supporters.json"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("supporters.json"));
        out.push(cwd.join("..").join("supporters.json"));
    }
    out
}

fn load() -> Vec<(String, String)> {
    for path in candidate_paths() {
        if path.is_file() {
            return load_from(&path);
        }
    }
    Vec::new()
}

fn ensure() {
    let entries = ENTRIES.get_or_init(load);
    let _ = LIST.get_or_init(|| entries.iter().map(|(name, _)| name.clone()).collect());
    let _ = NOTES.get_or_init(|| {
        entries
            .iter()
            .filter(|(_, note)| !note.is_empty())
            .map(|(name, note)| (name.clone(), note.clone()))
            .collect()
    });
}

/// Список ников (хронологический). Кэшируется на время работы приложения.
pub fn list() -> &'static [String] {
    ensure();
    LIST.get().map(Vec::as_slice).unwrap_or(&[])
}

/// Необязательная заметка к нику (например, «за тестирование»); пусто — заметки нет.
pub fn note_for(name: &str) -> &'static str {
    ensure();
    NOTES
        .get()
        .and_then(|notes| notes.get(name.trim()))
        .map(String::as_str)
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack_supporters_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_array_object_and_dedup_with_order() {
        let raw: Value = serde_json::from_str(r#"[" Гаубица ", "ActiveBaby", "", "Гаубица", "Murder"]"#).unwrap();
        assert_eq!(
            parse_supporters(&raw),
            vec![
                ("Гаубица".to_string(), String::new()),
                ("ActiveBaby".to_string(), String::new()),
                ("Murder".to_string(), String::new())
            ]
        );
        let raw: Value = serde_json::from_str(r#"{"supporters":[{"name":"Разлом"},{"nick":"WitherBlade"},"Гаубица"]}"#).unwrap();
        assert_eq!(
            parse_supporters(&raw),
            vec![
                ("Разлом".to_string(), String::new()),
                ("WitherBlade".to_string(), String::new()),
                ("Гаубица".to_string(), String::new())
            ]
        );
        // Заметка (`note`): сохраняется/уточняется; в надписях «Спасибо» используется только ник.
        let raw: Value = serde_json::from_str(
            r#"[{"name":"ГубкаБот","note":"за тестирование"},{"name":"ГубкаБот"},{"nick":"Альт","note":"  друг  "}]"#,
        )
        .unwrap();
        assert_eq!(
            parse_supporters(&raw),
            vec![
                ("ГубкаБот".to_string(), "за тестирование".to_string()),
                ("Альт".to_string(), "друг".to_string())
            ]
        );
        assert!(parse_supporters(&serde_json::json!([])).is_empty());
        assert!(parse_supporters(&serde_json::json!({"supporters": []})).is_empty());
        assert!(parse_supporters(&serde_json::json!({"other": ["x"]})).is_empty());
        assert!(parse_supporters(&serde_json::json!(42)).is_empty());
    }

    #[test]
    fn load_from_reads_bom_and_skips_broken_or_missing() {
        let dir = temp_dir("load");
        let path = dir.join("supporters.json");
        std::fs::write(&path, "\u{feff}[\"Гаубица\", \"ActiveBaby\", \"Murder\", \"Разлом\", \"WitherBlade\"]").unwrap();
        assert_eq!(
            load_from(&path),
            vec![
                ("Гаубица".to_string(), String::new()),
                ("ActiveBaby".to_string(), String::new()),
                ("Murder".to_string(), String::new()),
                ("Разлом".to_string(), String::new()),
                ("WitherBlade".to_string(), String::new())
            ]
        );
        let noted = dir.join("noted.json");
        std::fs::write(&noted, r#"[{"name":"ГубкаБот","note":"за тестирование"}]"#).unwrap();
        assert_eq!(
            load_from(&noted),
            vec![("ГубкаБот".to_string(), "за тестирование".to_string())]
        );
        let bad = dir.join("bad.json");
        std::fs::write(&bad, b"{not json").unwrap();
        assert!(load_from(&bad).is_empty());
        assert!(load_from(&dir.join("missing.json")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repo_example_has_first_supporter_with_note() {
        // Первый реальный сторонник: ГубкаБот — за тестирование.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("supporters.json");
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let arr = raw.as_array().expect("supporters.json — массив");
        assert_eq!(arr.len(), 1, "{raw}");
        assert_eq!(arr[0]["name"], "ГубкаБот");
        assert_eq!(arr[0]["note"], "за тестирование");
        assert_eq!(
            load_from(&path),
            vec![("ГубкаБот".to_string(), "за тестирование".to_string())]
        );
    }
}
===== END FILE: ui-rune/src/supporters.rs =====


===== FILE: ui-rune/src/info.rs (310 lines, 13711 bytes) =====
//! Окно «О программе» и общий текст для карточки «О ПРОГРАММЕ» в разделе «Инфо».
//!
//! Текст один для HUD-окна и панели: `message_content()`. Кнопка «i» на HUD
//! открывает отдельное окно `info::view` (см. `crate::open_info_window`),
//! раздел панели «Инфо» (пункт навигации рядом с «Настройками») встраивает тот же
//! `message_content()`.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, ScrollSpec, Tx, col, el, row, text};

use crate::hud::State;

/// Размер окна «О программе» (логические px при масштабе 100%).
pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 640.0;
/// Заголовок окна (по нему окно центрируется и масштабируется в main.rs).
pub const WINDOW_TITLE: &str = "LootTrack — о программе";

/// Ссылка на репозиторий LootTrack (открывается кнопкой «Открыть GitHub»).
pub const GITHUB_URL: &str = "https://github.com/KirillAbramkin/LootTrack";

pub const TITLE_TEXT: &str = "LootTrack — от игрока для игроков";
pub const GREETING: &str =
    "Привет! Я в Royal Quest с 2012 года — и все эти годы мечтал о трекере, который считает фарм за меня. Не дождался — сделал сам. Один, по вечерам после работы. Бывает, засиживаюсь до ночи: не могу остановиться.";
pub const FREE: &str =
    "LootTrack бесплатный и останется таким: без рекламы, подписок и платных функций. Я делаю его не ради денег — просто хотел, чтобы такой инструмент был у каждого.";
pub const THANKS_INTRO: &str =
    "Если он экономит тебе время, ты можешь сказать мне «спасибо» письмом с чем-нибудь ценным на игровую почту:";
pub const SERVER_PHOENIX: &str = "• Сервер Феникс — Гаубица";
pub const SERVER_HELIOS: &str = "• Сервер Гелиос — ActiveBaby";
pub const AFTER_THANKS: &str =
    "Даже мелочь — уже поддержка. Это совершенно не обязательно: платных функций нет и не будет, трекер одинаково работает у всех. Признаюсь: пока таких писем не было ни одного. Первое я запомню навсегда.";
pub const SUPPORT_INTRO: &str = "Поддержать можно и бесплатно, за пару секунд:";
pub const SUPPORT_STAR: &str =
    "• поставь звезду на GitHub — так о трекере узнает больше игроков;";
pub const SUPPORT_FEEDBACK: &str =
    "• напиши, чего не хватает или что сломалось, — в issues на GitHub или письмом на игровую почту (ники выше); это напрямую влияет на следующие обновления;";
pub const SUPPORT_FRIENDS: &str = "• расскажи о LootTrack друзьям и согильдийцам.";
pub const FAREWELL: &str = "Спасибо, что пользуешься LootTrack. Удачного фарма!";

// Палитра в стиле панели (OpenCode): тёмный плоский фон, нейтральные карточки.
const BG: Color = Color { r: 0.0044, g: 0.0052, b: 0.0070, a: 1.0 };
const CARD: Color = Color { r: 0.0080, g: 0.0110, b: 0.0176, a: 1.0 };
const CARD_HI: Color = Color { r: 0.0130, g: 0.0185, b: 0.0319, a: 1.0 };
const TEXT: Color = Color { r: 0.8388, g: 0.8714, b: 0.9387, a: 1.0 };
const BODY_COLOR: Color = Color { r: 0.48, g: 0.52, b: 0.60, a: 1.0 };
const DIM: Color = Color { r: 0.3140, g: 0.3613, b: 0.4508, a: 1.0 };
const ACCENT: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 1.0 };
const SERVER_COLOR: Color = Color { r: 0.90, g: 0.66, b: 0.20, a: 1.0 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };

const TITLE_FONT: TextStyle = TextStyle::new(19.0, 700.0);
const SECTION_FONT: TextStyle = TextStyle::new(12.0, 600.0);
const BODY: TextStyle = TextStyle::new(14.0, 400.0);
const SERVER_FONT: TextStyle = TextStyle::new(14.5, 600.0);
const FINAL_FONT: TextStyle = TextStyle::new(15.0, 600.0);
const BTN_FONT: TextStyle = TextStyle::new(13.0, 600.0);

fn para(content: &str) -> El {
    text(content.to_string())
        .font(BODY)
        .color(BODY_COLOR)
        .w_full()
        .wrap()
        .selectable(true)
}

fn btn(key: &str, label: &str, color: Color) -> El {
    el()
        .key(key)
        .label(label)
        .help(label)
        .role("button")
        .focusable(true)
        .h(34.0)
        .padding(11.0)
        .radius(9.0)
        .fill(CARD)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.07 })
        .hover_fill(CARD_HI)
        .items_center()
        .child(text(label.to_string()).font(BTN_FONT).color(color))
}

/// Строка версии в шапке окна «О программе».
pub fn version_line() -> String {
    format!("Версия {}", crate::update::APP_VERSION)
}

/// Общий текст «О программе»: используется в окне и в карточке настроек.
pub fn message_content() -> El {
    col()
        .key("about-content")
        .w_full()
        .max_w(860.0)
        .gap(10.0)
        .child(
            text(TITLE_TEXT)
                .key("about-title")
                .font(TITLE_FONT)
                .color(ACCENT)
                .w_full()
                .wrap(),
        )
        .child(para(GREETING))
        .child(para(FREE))
        .child(para(THANKS_INTRO))
        .child(
            col()
                .key("about-servers")
                .w_full()
                .gap(4.0)
                .padding(12.0)
                .radius(10.0)
                .fill(CARD)
                .border_gradient(
                    1.0,
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
                )
                .child(
                    text(SERVER_PHOENIX)
                        .key("about-server-phoenix")
                        .font(SERVER_FONT)
                        .color(SERVER_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SERVER_HELIOS)
                        .key("about-server-helios")
                        .font(SERVER_FONT)
                        .color(SERVER_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        )
        .child(para(AFTER_THANKS))
        .child(para(SUPPORT_INTRO))
        .child(
            col()
                .key("about-support")
                .w_full()
                .gap(4.0)
                .child(
                    text(SUPPORT_STAR)
                        .key("about-support-star")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SUPPORT_FEEDBACK)
                        .key("about-support-feedback")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SUPPORT_FRIENDS)
                        .key("about-support-friends")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        )
        .child(
            col()
                .key("about-github")
                .w_full()
                .gap(6.0)
                .child(
                    text(GITHUB_URL)
                        .key("about-github-url")
                        .font(BODY)
                        .color(ACCENT)
                        .w_full()
                        .wrap_anywhere()
                        .selectable(true),
                )
                .child(
                    btn("about-github-open", "Открыть GitHub", ACCENT)
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            let _ = tx.open_url(GITHUB_URL);
                        }),
                ),
        )
        .child(
            text(FAREWELL)
                .key("about-farewell")
                .font(FINAL_FONT)
                .color(TEXT)
                .w_full()
                .wrap(),
        )
}

/// Содержимое окна «О программе» (без масштабирования — для тестов и сцены).
fn window_view() -> El {
    let mut body = col()
        .key("info-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        // Текст длинный: на маленьком экране/масштабе 150% окно прокручивается.
        .scroll(ScrollSpec { stick_bottom: false });
    body.push_child(message_content());
    col()
        .key("info-root")
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(12.0)
        .radius(14.0)
        .fill(BG)
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
        )
        .on_drag(|_: &mut State, d: &mut rune::Drag, _: &mut Tx| crate::drag_info(*d))
        .child(
            row()
                .key("info-header")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text("LOOTTRACK").font(TITLE_FONT).color(ACCENT))
                .child(text("О программе").font(SECTION_FONT).color(DIM))
                .child(el().grow(1.0))
                .child(
                    text(version_line())
                        .font(SECTION_FONT)
                        .color(DIM),
                )
                .child(
                    btn("info-close", "×", DIM)
                        .help("Закрыть окно «О программе»")
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            tx.close_window();
                        }),
                ),
        )
        .child(body)
}

/// View отдельного окна «О программе».
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.scale);
    window_view()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_text_has_servers_github_stars_and_no_telegram() {
        assert_eq!(WINDOW_TITLE, "LootTrack — о программе");
        assert_eq!((WIDTH, HEIGHT), (560.0, 640.0));
        let all = [
            TITLE_TEXT,
            GREETING,
            FREE,
            THANKS_INTRO,
            SERVER_PHOENIX,
            SERVER_HELIOS,
            AFTER_THANKS,
            SUPPORT_INTRO,
            SUPPORT_STAR,
            SUPPORT_FEEDBACK,
            SUPPORT_FRIENDS,
            GITHUB_URL,
            FAREWELL,
        ]
        .join("\n");
        assert_eq!(TITLE_TEXT, "LootTrack — от игрока для игроков");
        assert!(GREETING.contains("в Royal Quest с 2012 года"));
        assert!(GREETING.contains("Не дождался — сделал сам"));
        assert!(FREE.contains("без рекламы, подписок и платных функций"));
        assert!(AFTER_THANKS.contains("Первое я запомню навсегда"));
        assert!(SUPPORT_INTRO.contains("Поддержать можно и бесплатно"));
        assert!(SUPPORT_STAR.contains("звезду на GitHub"));
        assert!(SUPPORT_FEEDBACK.contains("в issues на GitHub"));
        assert!(SUPPORT_FRIENDS.contains("согильдийцам"));
        assert!(SERVER_PHOENIX.starts_with("• Сервер Феникс — Гаубица"));
        assert!(SERVER_HELIOS.starts_with("• Сервер Гелиос — ActiveBaby"));
        assert!(all.contains("https://github.com/KirillAbramkin/LootTrack"));
        assert!(!all.contains("Неваляшка"));
        assert!(!all.contains("соклановц"));
        assert!(!all.contains("Telegram"));
        assert!(!all.contains("@abram_kv"));
    }

    #[test]
    fn about_content_and_window_view_build() {
        assert_eq!(version_line(), "Версия 1.0.5");
        assert_eq!(message_content().key_ref(), Some("about-content"));
        assert_eq!(window_view().key_ref(), Some("info-root"));
    }
}
===== END FILE: ui-rune/src/info.rs =====
