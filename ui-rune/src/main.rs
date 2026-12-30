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
