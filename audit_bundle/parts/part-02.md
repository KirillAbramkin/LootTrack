<!-- LootTrack audit bundle: ЧАСТЬ 2 из 15. Не отвечай, пока не получишь все части и промт. -->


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
