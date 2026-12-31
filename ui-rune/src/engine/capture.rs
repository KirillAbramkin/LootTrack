//! Захват экрана и окна игры (порт `capture/config.py`, `capture/window.py`,
//! `capture/grabber.py`).

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use image::RgbImage;
use serde_json::{json, Value};

use super::store::{read_json, value_as_int, write_json, Paths};

// ---------------------------------------------------------------------------
// Region и CaptureConfig (config.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Region {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn width(&self) -> i32 { self.right - self.left }
    pub fn height(&self) -> i32 { self.bottom - self.top }

    pub fn is_valid(&self) -> bool {
        self.width() > 8 && self.height() > 8
    }

    pub fn as_list(&self) -> Value {
        json!([self.left, self.top, self.right, self.bottom])
    }

    pub fn scaled(&self, base_w: i32, base_h: i32, new_w: i32, new_h: i32) -> Region {
        if base_w <= 0 || base_h <= 0 || (base_w == new_w && base_h == new_h) {
            return *self;
        }
        let kx = new_w as f64 / base_w as f64;
        let ky = new_h as f64 / base_h as f64;
        Region {
            left: (self.left as f64 * kx) as i32,
            top: (self.top as f64 * ky) as i32,
            right: (self.right as f64 * kx) as i32,
            bottom: (self.bottom as f64 * ky) as i32,
        }
    }

    pub fn from_value(value: &Value) -> Option<Region> {
        let arr = value.as_array()?;
        if arr.len() != 4 {
            return None;
        }
        let mut nums = [0i32; 4];
        for (i, v) in arr.iter().enumerate() {
            nums[i] = value_as_int(v.clone())? as i32;
        }
        let region = Region::new(nums[0], nums[1], nums[2], nums[3]);
        if region.is_valid() { Some(region) } else { None }
    }
}

pub fn default_capture_config() -> Value {
    json!({
        "game": {"window_title": "Royal Quest", "client_size": [0, 0]},
        "regions": {"chat": null, "location": null, "exp": null, "character": null},
        // Опыт в том же чате, что и лут: область опыта = область чата (3 области).
        // Старые конфиги без поля читаются как false (отдельный чат опыта, 4 области).
        "exp_same_as_chat": false
    })
}

fn parse_region(value: Option<&Value>) -> Option<Region> {
    let value = value?;
    match value {
        Value::Object(obj) => Region::from_value(obj.get("rect")?),
        other => Region::from_value(other),
    }
}

pub struct CaptureConfig {
    pub path: PathBuf,
    data: Value,
}

impl CaptureConfig {
    pub fn load(path: PathBuf) -> Self {
        let raw = read_json(&path, Value::Null);
        let mut cfg = Self { path, data: default_capture_config() };
        if raw.is_object() {
            cfg.migrate(raw);
        } else {
            cfg.migrate(default_capture_config());
        }
        if !cfg.has_chat() {
            super::log_warn("capture.config", "Область чата не задана. Меню → Настройки → Выбрать области.");
        }
        cfg
    }

    fn migrate(&mut self, raw: Value) {
        let mut base = default_capture_config();
        if let Some(game) = raw.get("game").and_then(Value::as_object) {
            if let Some(base_game) = base.get_mut("game").and_then(Value::as_object_mut) {
                for (k, v) in game {
                    base_game.insert(k.clone(), v.clone());
                }
            }
        }
        let client_size = base
            .get("game")
            .and_then(|g| g.get("client_size"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let cs_ints: Vec<i64> = [0usize, 1]
            .iter()
            .map(|&i| client_size.get(i).and_then(|v| value_as_int(v.clone())).unwrap_or(0))
            .collect();
        if let Some(game) = base.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("client_size".to_string(), json!([cs_ints[0], cs_ints[1]]));
            let title_ok = game.get("window_title").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false);
            if !title_ok {
                game.insert("window_title".to_string(), json!("Royal Quest"));
            }
        }
        let exp_same_as_chat = raw
            .get("exp_same_as_chat")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut regions = serde_json::Map::new();
        for name in ["chat", "location", "exp", "character"] {
            // При «опыт = чат» отдельная область опыта не хранится.
            let region = if name == "exp" && exp_same_as_chat {
                None
            } else {
                parse_region(raw.get("regions").and_then(|r| r.get(name)))
            };
            regions.insert(
                name.to_string(),
                match region {
                    Some(r) => json!({"rect": r.as_list(), "client_size": [cs_ints[0], cs_ints[1]]}),
                    None => Value::Null,
                },
            );
        }
        base["regions"] = Value::Object(regions);
        base["exp_same_as_chat"] = json!(exp_same_as_chat);
        self.data = base;
    }

    pub fn window_title(&self) -> String {
        self.data
            .get("game")
            .and_then(|g| g.get("window_title"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("Royal Quest")
            .to_string()
    }

    pub fn set_window_title(&mut self, value: &str) {
        if let Some(game) = self.data.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("window_title".to_string(), json!(value));
        }
    }

    pub fn calibrated_size(&self) -> (i32, i32) {
        let size = self.data.get("game").and_then(|g| g.get("client_size")).and_then(Value::as_array);
        match size {
            Some(arr) => {
                let w = arr.first().and_then(|v| value_as_int(v.clone())).unwrap_or(0) as i32;
                let h = arr.get(1).and_then(|v| value_as_int(v.clone())).unwrap_or(0) as i32;
                (w, h)
            }
            None => (0, 0),
        }
    }

    pub fn region(&self, name: &str) -> Option<Region> {
        parse_region(self.data.get("regions").and_then(|r| r.get(name)))
    }

    pub fn chat(&self) -> Option<Region> { self.region("chat") }
    pub fn location(&self) -> Option<Region> { self.region("location") }
    pub fn exp(&self) -> Option<Region> { self.region("exp") }
    pub fn character(&self) -> Option<Region> { self.region("character") }
    pub fn has_chat(&self) -> bool { self.chat().is_some() }

    /// Опыт читается из того же чата, что и лут (режим «вместе с лутом», 3 области).
    pub fn exp_same_as_chat(&self) -> bool {
        self.data
            .get("exp_same_as_chat")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn resolve(&self, name: &str, client_size: (i32, i32)) -> Option<Region> {
        // Опыт в общем чате: следуем за областью чата (включая масштабирование).
        if name == "exp" && self.exp_same_as_chat() {
            return self.resolve("chat", client_size);
        }
        let region = self.region(name)?;
        let base = self.calibrated_size();
        if base.0 <= 0 || base.1 <= 0 {
            return Some(region);
        }
        Some(region.scaled(base.0, base.1, client_size.0, client_size.1))
    }

    pub fn set_region(&mut self, name: &str, region: Option<Region>, client_size: (i32, i32)) -> bool {
        let value = match region {
            Some(r) => json!({"rect": r.as_list(), "client_size": [client_size.0, client_size.1]}),
            None => Value::Null,
        };
        if let Some(regions) = self.data.get_mut("regions").and_then(Value::as_object_mut) {
            regions.insert(name.to_string(), value);
        }
        if let Some(game) = self.data.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("client_size".to_string(), json!([client_size.0, client_size.1]));
        }
        let written = write_json(&self.path, &self.data);
        super::log_info(
            "capture.config",
            &format!(
                "Область '{}': {} (окно {}x{}){}",
                name,
                region.map(|r| format!("{:?}", r.as_list())).unwrap_or_else(|| "не задана".to_string()),
                client_size.0,
                client_size.1,
                if written { "" } else { " — НЕ УДАЛОСЬ ЗАПИСАТЬ config.json" }
            ),
        );
        written
    }

    /// Записывает области одним сохранением config.json (без частичного состояния),
    /// сохраняя текущий режим «опыт вместе с чатом / отдельно».
    pub fn set_regions(
        &mut self,
        chat: Option<Region>,
        location: Option<Region>,
        exp: Option<Region>,
        character: Option<Region>,
        client_size: (i32, i32),
    ) -> bool {
        let same = self.exp_same_as_chat();
        self.set_regions_mode(chat, location, exp, character, client_size, same)
    }

    /// Записывает области и выбранный режим опыта:
    /// `exp_same_as_chat = true` → `regions.exp = null`, опыт читается из области чата;
    /// `false` → отдельная область опыта (или null, если её пропустили).
    pub fn set_regions_mode(
        &mut self,
        chat: Option<Region>,
        location: Option<Region>,
        exp: Option<Region>,
        character: Option<Region>,
        client_size: (i32, i32),
        exp_same_as_chat: bool,
    ) -> bool {
        let exp = if exp_same_as_chat { None } else { exp };
        let make = |region: Option<Region>| match region {
            Some(r) => json!({"rect": r.as_list(), "client_size": [client_size.0, client_size.1]}),
            None => Value::Null,
        };
        if let Some(regions) = self.data.get_mut("regions").and_then(Value::as_object_mut) {
            regions.insert("chat".to_string(), make(chat));
            regions.insert("location".to_string(), make(location));
            regions.insert("exp".to_string(), make(exp));
            regions.insert("character".to_string(), make(character));
        }
        if let Some(obj) = self.data.as_object_mut() {
            obj.insert("exp_same_as_chat".to_string(), json!(exp_same_as_chat));
        }
        if let Some(game) = self.data.get_mut("game").and_then(Value::as_object_mut) {
            game.insert("client_size".to_string(), json!([client_size.0, client_size.1]));
        }
        let written = write_json(&self.path, &self.data);
        super::log_info(
            "capture.config",
            &format!(
                "Области: chat={:?}, location={:?}, exp={:?}, character={:?}, опыт={} (окно {}x{}){}",
                chat.map(|r| r.as_list()),
                location.map(|r| r.as_list()),
                exp.map(|r| r.as_list()),
                character.map(|r| r.as_list()),
                if exp_same_as_chat { "вместе с чатом" } else { "отдельно" },
                client_size.0,
                client_size.1,
                if written { "" } else { " — НЕ УДАЛОСЬ ЗАПИСАТЬ config.json" }
            ),
        );
        written
    }

    pub fn reload(&mut self) {
        let raw = read_json(&self.path, Value::Null);
        if raw.is_object() {
            self.migrate(raw);
        } else {
            self.migrate(default_capture_config());
        }
    }

    /// Сброс областей захвата и заголовка окна к заводским значениям (config.json).
    pub fn reset(&mut self) {
        self.data = default_capture_config();
        self.save();
    }

    pub fn save(&self) {
        write_json(&self.path, &self.data);
    }

    pub fn as_json(&self) -> Value {
        self.data.clone()
    }
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self { path: PathBuf::new(), data: default_capture_config() }
    }
}

#[allow(dead_code)]
pub fn default_capture_path(paths: &Paths) -> PathBuf {
    let _ = fs::create_dir_all(&paths.data_dir);
    paths.config_file()
}

// ---------------------------------------------------------------------------
// GameWindow (capture/window.py)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn EnumWindows(lpEnumFunc: Option<unsafe extern "system" fn(Hwnd, isize) -> i32>, lParam: isize) -> i32;
        pub fn IsWindow(hWnd: Hwnd) -> i32;
        pub fn IsWindowVisible(hWnd: Hwnd) -> i32;
        pub fn IsIconic(hWnd: Hwnd) -> i32;
        pub fn GetWindowTextW(hWnd: Hwnd, lpString: *mut u16, nMaxCount: i32) -> i32;
        pub fn GetWindowTextLengthW(hWnd: Hwnd) -> i32;
        pub fn GetClientRect(hWnd: Hwnd, lpRect: *mut crate::engine::capture::RECT) -> i32;
        pub fn ClientToScreen(hWnd: Hwnd, lpPoint: *mut crate::engine::capture::POINT) -> i32;
        pub fn ShowWindow(hWnd: Hwnd, nCmdShow: i32) -> i32;
        pub fn WindowFromPoint(point: crate::engine::capture::POINT) -> Hwnd;
        pub fn GetAncestor(hWnd: Hwnd, gaFlags: u32) -> Hwnd;
    }
}

/// `GetAncestor(GA_ROOT)`: корневое окно для дочерних окон игры.
#[cfg(windows)]
const GA_ROOT: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[cfg(windows)]
pub struct GameWindow {
    pub title: String,
    hwnd: Option<*mut std::ffi::c_void>,
    last_search: Option<Instant>,
}

#[cfg(not(windows))]
pub struct GameWindow {
    pub title: String,
}

#[cfg(windows)]
impl GameWindow {
    pub fn new(title: &str) -> Self {
        Self { title: title.to_string(), hwnd: None, last_search: None }
    }

    pub fn refresh_title(&mut self, title: &str) {
        self.title = title.to_string();
        self.hwnd = None;
    }

    pub fn find(&mut self, force: bool) -> bool {
        if !force {
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    if win::IsWindow(hwnd) != 0 && win::IsWindowVisible(hwnd) != 0 {
                        return true;
                    }
                }
            }
            if let Some(last) = self.last_search {
                if last.elapsed() < Duration::from_secs_f32(3.0) {
                    return false;
                }
            }
        }
        self.last_search = Some(Instant::now());
        let found = self.search();
        if let Some(hwnd) = found {
            if self.hwnd != Some(hwnd) {
                super::log_info("capture.window", &format!("Окно игры найдено: {}", self.get_title(Some(hwnd))));
            }
            self.hwnd = Some(hwnd);
            return true;
        }
        if self.hwnd.is_some() {
            super::log_warn("capture.window", "Окно игры потеряно");
        }
        self.hwnd = None;
        false
    }

    /// Выбор окна среди кандидатов: точное совпадение заголовка важнее
    /// частичного, иначе — первый из подходящих (не любое чужое окно).
    pub fn pick_window_candidate(needle: &str, candidates: &[(usize, String)]) -> Option<usize> {
        let needle = needle.to_lowercase();
        let matching: Vec<&(usize, String)> = candidates
            .iter()
            .filter(|(_, title)| title.to_lowercase().contains(&needle))
            .collect();
        if matching.is_empty() {
            return None;
        }
        for (hwnd, title) in &matching {
            if title.to_lowercase() == needle {
                return Some(*hwnd);
            }
        }
        Some(matching[0].0)
    }

    fn search(&self) -> Option<*mut std::ffi::c_void> {
        let mut found: Vec<(usize, String)> = Vec::new();
        let found_ptr = &mut found as *mut Vec<(usize, String)>;
        unsafe extern "system" fn cb(hwnd: *mut std::ffi::c_void, lparam: isize) -> i32 {
            let list = unsafe { &mut *(lparam as *mut Vec<(usize, String)>) };
            unsafe {
                if win::IsWindowVisible(hwnd) == 0 {
                    return 1;
                }
                let len = win::GetWindowTextLengthW(hwnd);
                if len <= 0 {
                    return 1;
                }
                let mut buf: Vec<u16> = vec![0; (len + 1) as usize];
                let n = win::GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
                let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                list.push((hwnd as usize, title));
            }
            1
        }
        unsafe {
            win::EnumWindows(Some(cb), found_ptr as isize);
        }
        let matching_count = found
            .iter()
            .filter(|(_, title)| title.to_lowercase().contains(&self.title.to_lowercase()))
            .count();
        if matching_count > 1 {
            let titles: Vec<&str> = found
                .iter()
                .filter(|(_, title)| title.to_lowercase().contains(&self.title.to_lowercase()))
                .map(|(_, title)| title.as_str())
                .collect();
            super::log_debug("capture.window", &format!("Кандидаты окна {:?}: {:?}", self.title, titles));
        }
        Self::pick_window_candidate(&self.title, &found).map(|h| h as *mut std::ffi::c_void)
    }

    pub fn get_title(&self, hwnd: Option<*mut std::ffi::c_void>) -> String {
        let Some(hwnd) = hwnd.or(self.hwnd) else { return String::new() };
        unsafe {
            let len = win::GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf: Vec<u16> = vec![0; (len + 1) as usize];
            let n = win::GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    pub fn client_size(&self) -> (i32, i32) {
        let Some(hwnd) = self.hwnd else { return (0, 0) };
        let mut rect = RECT::default();
        unsafe {
            if win::GetClientRect(hwnd, &mut rect) == 0 {
                return (0, 0);
            }
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    pub fn client_origin(&self) -> (i32, i32) {
        let Some(hwnd) = self.hwnd else { return (0, 0) };
        let mut pt = POINT::default();
        unsafe {
            win::ClientToScreen(hwnd, &mut pt);
        }
        (pt.x, pt.y)
    }

    /// Сырой HWND окна игры (для проверки принадлежности области захвата).
    pub fn hwnd(&self) -> Option<*mut std::ffi::c_void> {
        self.hwnd
    }

    pub fn is_minimized(&self) -> bool {
        match self.hwnd {
            Some(hwnd) => unsafe { win::IsIconic(hwnd) != 0 },
            None => false,
        }
    }

    pub fn restore(&self) -> bool {
        let Some(hwnd) = self.hwnd else { return false };
        unsafe {
            if win::IsIconic(hwnd) == 0 {
                return true;
            }
            if win::ShowWindow(hwnd, 9) == 0 {
                // SW_RESTORE = 9; возвращаемое значение 0 означает «было свёрнуто» — не ошибка
            }
        }
        true
    }
}

#[cfg(not(windows))]
impl GameWindow {
    pub fn new(title: &str) -> Self { Self { title: title.to_string() } }
    pub fn refresh_title(&mut self, title: &str) { self.title = title.to_string(); }
    pub fn find(&mut self, _force: bool) -> bool { false }
    pub fn get_title(&self, _hwnd: Option<()>) -> String { String::new() }
    pub fn client_size(&self) -> (i32, i32) { (0, 0) }
    pub fn client_origin(&self) -> (i32, i32) { (0, 0) }
    pub fn hwnd(&self) -> Option<*mut std::ffi::c_void> { None }
    pub fn is_minimized(&self) -> bool { false }
    pub fn restore(&self) -> bool { false }
}

// ---------------------------------------------------------------------------
// ScreenGrabber (capture/grabber.py) — GDI BitBlt в 32-битный DIB
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub struct ScreenGrabber {
    screen_dc: *mut std::ffi::c_void,
    mem_dc: *mut std::ffi::c_void,
    bitmap: *mut std::ffi::c_void,
    old_obj: *mut std::ffi::c_void,
    bits: *mut u8,
    /// Размер DIB-буфера (максимальный из запрошенных), а не размер кадра.
    size: (i32, i32),
    /// Размеры виртуального экрана, для которых получен `screen_dc`.
    screen_metrics: (i32, i32, i32, i32),
    pub failed: bool,
    /// Последний захват пропущен, потому что область перекрыта/окно свёрнуто.
    pub occluded: bool,
}

/// Хватает ли текущего DIB-буфера `cap` для области `need`.
pub fn dib_fits(cap: (i32, i32), need: (i32, i32)) -> bool {
    need.0 > 0 && need.1 > 0 && need.0 <= cap.0 && need.1 <= cap.1
}

/// Новый размер DIB-буфера: не уменьшается, растёт до максимума из старого и запрошенного.
pub fn grown_dib_size(cap: (i32, i32), need: (i32, i32)) -> (i32, i32) {
    (cap.0.max(need.0).max(0), cap.1.max(need.1).max(0))
}

/// Преобразует BGRA-строки DIB (ширина буфера `stride_px` пикселей) в RGB
/// для области `width`×`height` в левом верхнем углу буфера.
pub fn bgra_to_rgb(bits: &[u8], stride_px: usize, width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * height * 3);
    let stride = stride_px.max(width);
    for y in 0..height {
        let start = y * stride * 4;
        let end = start + width * 4;
        let Some(row) = bits.get(start..end) else { break };
        for px in row.chunks_exact(4) {
            out.push(px[2]);
            out.push(px[1]);
            out.push(px[0]);
        }
    }
    out
}

/// Точки 3×3 внутри прямоугольника (включительно по правому/нижнему краю)
/// для проверки, что вся область принадлежит окну игры.
pub fn region_sample_points(x: i32, y: i32, width: i32, height: i32) -> [(i32, i32); 9] {
    let w = width.max(1);
    let h = height.max(1);
    let xs = [x, x + (w - 1) / 2, x + w - 1];
    let ys = [y, y + (h - 1) / 2, y + h - 1];
    let mut out = [(0, 0); 9];
    let mut i = 0;
    for yy in ys {
        for xx in xs {
            out[i] = (xx, yy);
            i += 1;
        }
    }
    out
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hWnd: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn ReleaseDC(hWnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void) -> i32;
    fn GetSystemMetrics(nIndex: i32) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn DeleteDC(hdc: *mut std::ffi::c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut std::ffi::c_void,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppvBits: *mut *mut u8,
        hSection: *mut std::ffi::c_void,
        offset: u32,
    ) -> *mut std::ffi::c_void;
    fn SelectObject(hdc: *mut std::ffi::c_void, h: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn DeleteObject(ho: *mut std::ffi::c_void) -> i32;
    fn BitBlt(
        hdc: *mut std::ffi::c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: *mut std::ffi::c_void,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
}

#[cfg(windows)]
impl ScreenGrabber {
    pub fn new() -> Self {
        Self {
            screen_dc: std::ptr::null_mut(),
            mem_dc: std::ptr::null_mut(),
            bitmap: std::ptr::null_mut(),
            old_obj: std::ptr::null_mut(),
            bits: std::ptr::null_mut(),
            size: (0, 0),
            screen_metrics: (0, 0, 0, 0),
            failed: false,
            occluded: false,
        }
    }

    fn point_belongs_to_window(hwnd: *mut std::ffi::c_void, x: i32, y: i32) -> bool {
        unsafe {
            let hit = win::WindowFromPoint(POINT { x, y });
            if hit.is_null() {
                return false;
            }
            let root = win::GetAncestor(hit, GA_ROOT);
            let root = if root.is_null() { hit } else { root };
            root == hwnd
        }
    }

    /// Область захвата целиком видна и принадлежит окну игры (не свёрнута,
    /// не перекрыта панелью задач/другим окном/нашей панелью или HUD).
    fn window_region_available(
        hwnd: *mut std::ffi::c_void,
        sx: i32,
        sy: i32,
        width: i32,
        height: i32,
    ) -> bool {
        if width <= 0 || height <= 0 {
            return false;
        }
        unsafe {
            if win::IsWindow(hwnd) == 0
                || win::IsWindowVisible(hwnd) == 0
                || win::IsIconic(hwnd) != 0
            {
                return false;
            }
        }
        for (px, py) in region_sample_points(sx, sy, width, height) {
            if !Self::point_belongs_to_window(hwnd, px, py) {
                return false;
            }
        }
        true
    }

    pub fn virtual_screen() -> (i32, i32, i32, i32) {
        unsafe {
            (
                GetSystemMetrics(76),
                GetSystemMetrics(77),
                GetSystemMetrics(78),
                GetSystemMetrics(79),
            )
        }
    }

    fn ensure_dc(&mut self) -> bool {
        let metrics = Self::virtual_screen();
        // Сменилось разрешение/режим экрана — старые DC и DIB могли устареть:
        // освобождаем и переоткрываем (GetDC(null) не висит вечно).
        if !self.screen_dc.is_null() && self.screen_metrics != metrics {
            self.close();
        }
        if !self.mem_dc.is_null() && !self.screen_dc.is_null() {
            return true;
        }
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                self.failed = true;
                return false;
            }
            let mem = CreateCompatibleDC(screen);
            if mem.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen);
                self.failed = true;
                return false;
            }
            self.screen_dc = screen;
            self.mem_dc = mem;
            self.screen_metrics = metrics;
        }
        true
    }

    fn drop_bitmap(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() && !self.old_obj.is_null() {
                SelectObject(self.mem_dc, self.old_obj);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
        self.bitmap = std::ptr::null_mut();
        self.old_obj = std::ptr::null_mut();
        self.bits = std::ptr::null_mut();
        self.size = (0, 0);
    }

    /// DIB пересоздаётся только когда запрошенная область не помещается в текущий
    /// буфер; для меньших/равных областей используется существующий буфер (по stride).
    fn ensure_bitmap(&mut self, width: i32, height: i32) -> bool {
        if !self.bits.is_null() && dib_fits(self.size, (width, height)) {
            return true;
        }
        let (cap_w, cap_h) = grown_dib_size(self.size, (width, height));
        self.drop_bitmap();
        let bmi = BitmapInfo {
            header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: cap_w,
                bi_height: -cap_h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0, // BI_RGB
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            colors: [0],
        };
        unsafe {
            let mut bits: *mut u8 = std::ptr::null_mut();
            let bmp = CreateDIBSection(self.screen_dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return false;
            }
            let old = SelectObject(self.mem_dc, bmp);
            self.bitmap = bmp;
            self.old_obj = old;
            self.bits = bits;
            self.size = (cap_w, cap_h);
        }
        true
    }

    pub fn grab(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<RgbImage> {
        if width <= 0 || height <= 0 {
            return None;
        }
        if !self.ensure_dc() {
            return None;
        }
        if !self.ensure_bitmap(width, height) {
            return None;
        }
        let (vs_x, vs_y, vs_w, vs_h) = Self::virtual_screen();
        let vx1 = x.max(vs_x);
        let vy1 = y.max(vs_y);
        let vx2 = (x + width).min(vs_x + vs_w);
        let vy2 = (y + height).min(vs_y + vs_h);
        if vx2 <= vx1 || vy2 <= vy1 {
            return None;
        }
        let vis_w = vx2 - vx1;
        let vis_h = vy2 - vy1;
        let partial = (vis_w, vis_h) != (width, height);
        let cap_w = self.size.0.max(0) as usize;
        let cap_h = self.size.1.max(0) as usize;
        unsafe {
            if partial {
                // Чистим только запрошенную область (в буфере может быть больше строк/колонок).
                for row in 0..height as usize {
                    let start = row * cap_w * 4;
                    std::ptr::write_bytes(self.bits.add(start), 0, width as usize * 4);
                }
            }
            let ok = BitBlt(self.mem_dc, vx1 - x, vy1 - y, vis_w, vis_h, self.screen_dc, vx1, vy1, 0x00CC0020);
            if ok == 0 {
                self.close();
                self.failed = true;
                return None;
            }
            let slice = std::slice::from_raw_parts(self.bits, cap_w * cap_h * 4);
            let rgb = bgra_to_rgb(slice, cap_w, width as usize, height as usize);
            self.failed = false;
            RgbImage::from_raw(width as u32, height as u32, rgb)
        }
    }

    pub fn grab_region(
        &mut self,
        hwnd: Option<*mut std::ffi::c_void>,
        region: &Region,
        origin: (i32, i32),
    ) -> Option<RgbImage> {
        let sx = origin.0 + region.left;
        let sy = origin.1 + region.top;
        if let Some(hwnd) = hwnd {
            if !Self::window_region_available(hwnd, sx, sy, region.width(), region.height()) {
                self.occluded = true;
                return None;
            }
        }
        self.occluded = false;
        self.grab(sx, sy, region.width(), region.height())
    }

    pub fn close(&mut self) {
        self.drop_bitmap();
        unsafe {
            if !self.mem_dc.is_null() {
                DeleteDC(self.mem_dc);
            }
            if !self.screen_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), self.screen_dc);
            }
        }
        self.mem_dc = std::ptr::null_mut();
        self.screen_dc = std::ptr::null_mut();
        self.screen_metrics = (0, 0, 0, 0);
    }
}

#[cfg(windows)]
impl Drop for ScreenGrabber {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(not(windows))]
pub struct ScreenGrabber {
    pub failed: bool,
    pub occluded: bool,
}

#[cfg(not(windows))]
impl ScreenGrabber {
    pub fn new() -> Self { Self { failed: false, occluded: false } }
    pub fn virtual_screen() -> (i32, i32, i32, i32) { (0, 0, 1920, 1080) }
    pub fn grab(&mut self, _x: i32, _y: i32, _width: i32, _height: i32) -> Option<RgbImage> { None }
    pub fn grab_region(
        &mut self,
        _hwnd: Option<*mut std::ffi::c_void>,
        _region: &Region,
        _origin: (i32, i32),
    ) -> Option<RgbImage> { None }
    pub fn close(&mut self) {}
}

// ---------------------------------------------------------------------------
// ChangeDetector (capture/grabber.py)
// ---------------------------------------------------------------------------

const DETECT_SIZE: usize = 32;
const DETECT_LEN: usize = DETECT_SIZE * DETECT_SIZE;
/// Порог шума по яркости (1/255): сдвиги фона игры на 1–2 единицы не считаем изменением.
const DETECT_NOISE: u8 = 6;
/// Сколько пикселей сетки должны измениться заметнее порога (≈3% от 1024).
const DETECT_PIXELS_THRESHOLD: usize = 31;

/// Детектор изменений области: безаллокационная сетка 32×32 из &RgbImage с порогом шума.
pub struct ChangeDetector {
    prev: Option<[u8; DETECT_LEN]>,
}

impl ChangeDetector {
    pub fn new() -> Self {
        Self { prev: None }
    }

    fn sample(image: &RgbImage) -> [u8; DETECT_LEN] {
        let mut out = [0u8; DETECT_LEN];
        let w = image.width() as usize;
        let h = image.height() as usize;
        if w == 0 || h == 0 {
            return out;
        }
        let raw = image.as_raw();
        for cy in 0..DETECT_SIZE {
            let y = ((cy * h) / DETECT_SIZE).min(h - 1);
            for cx in 0..DETECT_SIZE {
                let x = ((cx * w) / DETECT_SIZE).min(w - 1);
                let i = (y * w + x) * 3;
                let r = raw[i] as u32;
                let g = raw[i + 1] as u32;
                let b = raw[i + 2] as u32;
                out[cy * DETECT_SIZE + cx] = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
            }
        }
        out
    }

    pub fn changed(&mut self, image: &RgbImage) -> bool {
        let cur = Self::sample(image);
        match &self.prev {
            None => {
                self.prev = Some(cur);
                true
            }
            Some(prev) => {
                let changed = cur
                    .iter()
                    .zip(prev.iter())
                    .filter(|(a, b)| a.abs_diff(**b) > DETECT_NOISE)
                    .count()
                    >= DETECT_PIXELS_THRESHOLD;
                if changed {
                    self.prev = Some(cur);
                }
                changed
            }
        }
    }

    pub fn reset(&mut self) {
        self.prev = None;
    }
}

impl Default for ChangeDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn window_candidate_prefers_exact_and_ignores_unrelated() {
        let titles = vec![
            (1usize, "Program Manager".to_string()),
            (2usize, "Royal Quest Launcher".to_string()),
            (3usize, "Royal Quest".to_string()),
        ];
        assert_eq!(GameWindow::pick_window_candidate("Royal Quest", &titles), Some(3));
        let partial = vec![
            (1usize, "Program Manager".to_string()),
            (2usize, "Royal Quest Launcher".to_string()),
        ];
        assert_eq!(GameWindow::pick_window_candidate("Royal Quest", &partial), Some(2));
        let none = vec![(1usize, "Program Manager".to_string()), (2usize, "Блокнот".to_string())];
        assert_eq!(GameWindow::pick_window_candidate("Royal Quest", &none), None);
        assert_eq!(GameWindow::pick_window_candidate("royal quest", &titles), Some(3));
    }

    #[test]
    fn sample_points_cover_corners_edges_and_center() {
        let pts = region_sample_points(10, 20, 20, 10);
        assert_eq!(pts.len(), 9);
        assert_eq!(pts[0], (10, 20));
        assert_eq!(pts[1], (19, 20));
        assert_eq!(pts[2], (29, 20));
        assert_eq!(pts[3], (10, 24));
        assert_eq!(pts[4], (19, 24));
        assert_eq!(pts[5], (29, 24));
        assert_eq!(pts[6], (10, 29));
        assert_eq!(pts[8], (29, 29));
        let single = region_sample_points(5, 5, 1, 1);
        assert!(single.iter().all(|p| *p == (5, 5)));
    }

    #[test]
    fn dib_buffer_grows_and_is_reused_for_smaller_regions() {
        assert!(!dib_fits((0, 0), (10, 10)));
        assert!(dib_fits((100, 100), (10, 10)));
        assert!(dib_fits((100, 100), (100, 100)));
        assert!(!dib_fits((100, 100), (101, 10)));
        assert!(!dib_fits((100, 100), (0, 10)));
        let mut cap = (0, 0);
        cap = grown_dib_size(cap, (400, 200));
        assert_eq!(cap, (400, 200));
        assert!(dib_fits(cap, (320, 120)), "меньшая область — тот же буфер");
        assert_eq!(grown_dib_size(cap, (320, 120)), cap, "буфер не уменьшается и не пересоздаётся");
        cap = grown_dib_size(cap, (600, 150));
        assert_eq!(cap, (600, 200), "растёт до максимума по каждой оси");
        cap = grown_dib_size(cap, (500, 300));
        assert_eq!(cap, (600, 300));
    }

    #[test]
    fn bgra_to_rgb_reads_subregion_with_stride() {
        let (cap_w, cap_h) = (4usize, 3usize);
        let mut buf = vec![0u8; cap_w * cap_h * 4];
        for y in 0..cap_h {
            for x in 0..cap_w {
                let i = (y * cap_w + x) * 4;
                buf[i] = (10 + x) as u8;
                buf[i + 1] = (20 + y) as u8;
                buf[i + 2] = (30 + x + y) as u8;
                buf[i + 3] = 255;
            }
        }
        let out = bgra_to_rgb(&buf, cap_w, 2, 2);
        assert_eq!(out.len(), 2 * 2 * 3);
        let px = |i: usize| (out[i * 3], out[i * 3 + 1], out[i * 3 + 2]);
        assert_eq!(px(0), (30, 20, 10));
        assert_eq!(px(1), (31, 20, 11));
        // Вторая строка читается со stride 4, а не 2 — без «съезда» картинки.
        assert_eq!(px(2), (31, 21, 10));
        assert_eq!(px(3), (32, 21, 11));
        // Битый/короткий буфер не паникует.
        assert!(bgra_to_rgb(&buf[..8], cap_w, 2, 2).len() <= 6);
    }

    #[test]
    fn screen_grabber_reuses_dib_across_sizes_and_releases_dc() {
        let mut g = ScreenGrabber::new();
        let a = g.grab(0, 0, 64, 32).expect("первый захват");
        assert_eq!((a.width(), a.height()), (64, 32));
        assert_eq!(g.size, (64, 32));
        // Меньшая область — тот же DIB (не пересоздаётся, размер буфера не уменьшается).
        let b = g.grab(0, 0, 32, 16).expect("меньший захват");
        assert_eq!((b.width(), b.height()), (32, 16));
        assert_eq!(g.size, (64, 32), "меньшая область использует тот же буфер");
        // Большая область — буфер растёт.
        let c = g.grab(10, 10, 80, 40).expect("больший захват");
        assert_eq!((c.width(), c.height()), (80, 40));
        assert_eq!(g.size, (80, 40));
        let d = g.grab(0, 0, 40, 40).expect("снова меньший");
        assert_eq!((d.width(), d.height()), (40, 40));
        assert_eq!(g.size, (80, 40));
        g.close();
        assert!(g.screen_dc.is_null() && g.mem_dc.is_null() && g.bits.is_null());
        assert_eq!(g.size, (0, 0));
        // После close можно снова захватывать (DC переоткрывается).
        let e = g.grab(0, 0, 16, 16).expect("после close");
        assert_eq!((e.width(), e.height()), (16, 16));
    }

    fn temp_config(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_capture_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir.join("config.json")
    }

    #[test]
    fn migrates_legacy_config_and_saves_character_region() {
        let path = temp_config("legacy");
        // Старый конфиг без character: три области сохраняются, character → null.
        fs::write(
            &path,
            r#"{"game":{"window_title":"Royal Quest","client_size":[1920,1080]},
                "regions":{"chat":[1,2,300,200],"location":[4,5,160,40],"exp":[6,7,400,200]}}"#,
        )
        .unwrap();
        let mut cfg = CaptureConfig::load(path.clone());
        assert_eq!(cfg.chat(), Some(Region::new(1, 2, 300, 200)));
        assert_eq!(cfg.location(), Some(Region::new(4, 5, 160, 40)));
        assert_eq!(cfg.exp(), Some(Region::new(6, 7, 400, 200)));
        assert!(cfg.character().is_none());
        assert!(cfg.set_regions(
            cfg.chat(),
            cfg.location(),
            cfg.exp(),
            Some(Region::new(10, 20, 210, 50)),
            (1920, 1080),
        ));
        let cfg2 = CaptureConfig::load(path.clone());
        assert_eq!(cfg2.character(), Some(Region::new(10, 20, 210, 50)));
        assert_eq!(cfg2.chat(), Some(Region::new(1, 2, 300, 200)));
        let raw = read_json(&path, Value::Null);
        assert_eq!(raw["regions"]["character"]["rect"], json!([10, 20, 210, 50]));
        // Без character в новой записи область сбрасывается в null.
        let mut cfg3 = cfg2;
        assert!(cfg3.set_regions(cfg3.chat(), cfg3.location(), cfg3.exp(), None, (1920, 1080)));
        let raw3 = read_json(&path, Value::Null);
        assert!(raw3["regions"]["character"].is_null());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn exp_same_as_chat_resolves_to_chat_and_follows_moves() {
        let path = temp_config("exp_same");
        // Старый конфиг без поля exp_same_as_chat — отдельный опыт (как раньше).
        fs::write(
            &path,
            r#"{"game":{"window_title":"Royal Quest","client_size":[1920,1080]},
                "regions":{"chat":[10,20,300,200],"location":[4,5,160,40],"exp":[6,7,400,200]}}"#,
        )
        .unwrap();
        let mut cfg = CaptureConfig::load(path.clone());
        assert!(!cfg.exp_same_as_chat());
        assert_eq!(cfg.resolve("exp", (1920, 1080)), Some(Region::new(6, 7, 400, 200)));

        // Режим «опыт вместе с лутом»: область опыта = область чата, exp в конфиге null.
        let chat = Region::new(10, 20, 300, 200);
        let loc = Region::new(4, 5, 160, 40);
        assert!(cfg.set_regions_mode(Some(chat), Some(loc), None, None, (1920, 1080), true));
        let cfg2 = CaptureConfig::load(path.clone());
        assert!(cfg2.exp_same_as_chat());
        assert_eq!(cfg2.exp(), None, "отдельная область опыта не хранится");
        assert_eq!(cfg2.resolve("exp", (1920, 1080)), cfg2.resolve("chat", (1920, 1080)));
        let raw = read_json(&path, Value::Null);
        assert_eq!(raw["exp_same_as_chat"], json!(true));
        assert!(raw["regions"]["exp"].is_null());
        // Смена области чата меняет и «опыт» (включая масштабирование под размер клиента).
        let moved = Region::new(30, 40, 330, 260);
        let mut cfg3 = cfg2;
        assert!(cfg3.set_regions_mode(Some(moved), Some(loc), None, None, (1920, 1080), true));
        assert_eq!(cfg3.resolve("chat", (1920, 1080)), Some(moved));
        assert_eq!(cfg3.resolve("exp", (1920, 1080)), Some(moved));
        assert_eq!(
            cfg3.resolve("exp", (960, 540)),
            Some(Region::new(15, 20, 165, 130)),
            "опыт масштабируется вместе с чатом"
        );
        assert_eq!(cfg3.resolve("exp", (960, 540)), cfg3.resolve("chat", (960, 540)));
        // Обратный выбор: отдельный чат опыта снова сохраняет свою область.
        let exp_sep = Region::new(6, 7, 400, 200);
        assert!(cfg3.set_regions_mode(Some(moved), Some(loc), Some(exp_sep), None, (1920, 1080), false));
        let cfg4 = CaptureConfig::load(path.clone());
        assert!(!cfg4.exp_same_as_chat());
        assert_eq!(cfg4.resolve("exp", (1920, 1080)), Some(exp_sep));
        let raw4 = read_json(&path, Value::Null);
        assert_eq!(raw4["exp_same_as_chat"], json!(false));
        assert_eq!(raw4["regions"]["exp"]["rect"], json!([6, 7, 400, 200]));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn exp_same_as_chat_without_chat_resolves_to_none() {
        let path = temp_config("exp_same_no_chat");
        let mut cfg = CaptureConfig::load(path.clone());
        assert!(cfg.set_regions_mode(None, None, None, None, (1920, 1080), true));
        assert_eq!(cfg.resolve("exp", (1920, 1080)), None);
        assert_eq!(cfg.resolve("exp", (1920, 1080)), cfg.resolve("chat", (1920, 1080)));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}

#[cfg(test)]
mod change_detector_tests {
    use super::ChangeDetector;
    use image::{Rgb, RgbImage};

    fn frame(color: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(64, 64, Rgb(color))
    }

    #[test]
    fn detector_ignores_small_noise_and_detects_real_change() {
        let mut d = ChangeDetector::new();
        let base = frame([20, 20, 20]);
        assert!(d.changed(&base), "первый кадр — всегда изменение");
        assert!(!d.changed(&base), "тот же кадр — не изменение");
        let noisy = frame([23, 23, 23]);
        assert!(!d.changed(&noisy), "малый шум фона игнорируется");
        let mut changed = frame([20, 20, 20]);
        for y in 0..64 {
            for x in 0..40 {
                changed.put_pixel(x, y, Rgb([240, 240, 240]));
            }
        }
        assert!(d.changed(&changed), "реальное изменение обнаружено");
        d.reset();
        assert!(d.changed(&changed), "после reset — снова изменение");
    }
}
