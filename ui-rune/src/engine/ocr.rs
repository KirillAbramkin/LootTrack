//! Постоянный OCR через FFI `libtesseract-5.dll` + предобработка кадров
//! (порт `ocr/engine.py`, `ocr/preprocess.py`).

use std::collections::VecDeque;
use std::ffi::{c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::{GrayImage, RgbImage};
use regex::Regex;
use serde_json::Value;

use super::parser::{clean_character, match_character_dictionary, same_character};
use super::store::Paths;

pub const MAX_OCR_WORKERS: usize = 5;
/// В auto-режиме пул не растёт выше двух воркеров (бережём ядра игры).
pub const AUTO_MAX_WORKERS: usize = 2;
const CHAT_PSM: u32 = 6;
const LINE_PSM: u32 = 7;
const AUTO_SLOW_MS: i64 = 400;
const AUTO_DROP_WINDOW_S: f64 = 5.0;
const AUTO_DROP_THRESHOLD: usize = 3;
const AUTO_COOLDOWN_S: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkersSetting {
    Auto,
    Fixed(usize),
}

impl WorkersSetting {
    pub fn fixed_workers(&self) -> usize {
        match self {
            WorkersSetting::Auto => 1,
            WorkersSetting::Fixed(n) => *n,
        }
    }

    pub fn is_auto(&self) -> bool {
        matches!(self, WorkersSetting::Auto)
    }
}

pub fn normalize_workers(value: Option<&Value>) -> WorkersSetting {
    let original = value.cloned().unwrap_or(Value::Null);
    let mut candidate: Option<i64> = None;
    let mut auto = false;
    match &original {
        Value::String(s) => {
            let text = s.trim().to_lowercase();
            if text == "auto" {
                auto = true;
            } else if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
                candidate = text.parse::<i64>().ok();
            }
        }
        Value::Bool(_) => {}
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                candidate = Some(i);
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 {
                    candidate = Some(f as i64);
                }
            }
        }
        _ => {}
    }
    if auto {
        return WorkersSetting::Auto;
    }
    if let Some(n) = candidate {
        if (1..=MAX_OCR_WORKERS as i64).contains(&n) {
            return WorkersSetting::Fixed(n as usize);
        }
    }
    super::log_warn(
        "ocr",
        &format!(
            "engine.ocr_workers={}: ожидается 'auto' или 1..{}; использую 'auto'",
            original, MAX_OCR_WORKERS
        ),
    );
    WorkersSetting::Auto
}

pub fn select_workers(
    setting: WorkersSetting,
    current: usize,
    bands: usize,
    last_chat_ms: i64,
    drops_in_window: usize,
) -> (usize, String) {
    let WorkersSetting::Auto = setting else {
        return (setting.fixed_workers(), String::new());
    };
    // Без сжатия/дёрганья: пул в auto только растёт до AUTO_MAX_WORKERS.
    let desired = bands.clamp(1, AUTO_MAX_WORKERS).max(current.min(AUTO_MAX_WORKERS));
    if desired <= current {
        return (current, String::new());
    }
    if desired > 1 && last_chat_ms > AUTO_SLOW_MS {
        return (desired, format!("медленно {} мс", last_chat_ms));
    }
    if desired > 1 && drops_in_window >= AUTO_DROP_THRESHOLD {
        return (desired, format!("дропы {}/{} с", drops_in_window, AUTO_DROP_WINDOW_S as i64));
    }
    (current, String::new())
}

// ---------------------------------------------------------------------------
// Результат OCR с координатами строк (hOCR bbox)
// ---------------------------------------------------------------------------

/// Прямоугольник строки OCR в координатах изображения, переданного Tesseract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OcrLineBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl OcrLineBox {
    /// Переводит bbox из координат предобработанной картинки (масштаб `scale`,
    /// полоса начинается со строки `band_y0`) в координаты исходного кадра.
    pub fn to_source(&self, scale: i64, band_y0: i32) -> OcrLineBox {
        let s = scale.max(1) as i32;
        OcrLineBox {
            x0: self.x0 / s,
            y0: (self.y0 + band_y0) / s,
            x1: self.x1 / s,
            y1: (self.y1 + band_y0) / s,
        }
    }
}

/// Результат распознавания одного изображения (строки/полосы).
#[derive(Debug, Clone, Default)]
pub struct OcrChunk {
    pub text: String,
    /// bbox строк hOCR в порядке вывода (координаты переданного изображения).
    pub boxes: Vec<OcrLineBox>,
    /// Средняя уверенность распознавания Tesseract (0..=100, -1 если недоступна).
    pub confidence: i32,
}

/// Результат распознавания кадра чата: строки и их bbox в исходном кадре.
#[derive(Debug, Clone, Default)]
pub struct ChatRecognition {
    pub text: String,
    pub lines: Vec<(String, Option<OcrLineBox>)>,
}

/// Строка похожа на «Получен предмет: …» (в таких строках бывают иконки слотов).
pub fn is_item_line(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("получен") && lower.contains("предмет")
}

/// Разбирает hOCR-вывод Tesseract: `bbox` у каждого `<span class='ocr_line' …>`.
/// Возвращает прямоугольники в порядке документа (сверху вниз, слева направо).
pub fn parse_hocr_lines(hocr: &str) -> Vec<OcrLineBox> {
    let mut out = Vec::new();
    let bytes = hocr.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = hocr[from..].find("ocr_line") {
        let start = from + rel + "ocr_line".len();
        from = start;
        // Ищем title="bbox x0 y0 x1 y1" в пределах ближайшего тега.
        let rest = &hocr[start..];
        let tag_end = rest.find('>').map(|i| start + i).unwrap_or(bytes.len());
        let window = &hocr[start..tag_end.min(start + 400)];
        let Some(bb) = window.find("bbox ") else { continue };
        let nums: Vec<i32> = window[bb + 5..]
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<i32>().ok())
            .take(4)
            .collect();
        if nums.len() == 4 && nums[2] > nums[0] && nums[3] > nums[1] {
            out.push(OcrLineBox { x0: nums[0], y0: nums[1], x1: nums[2], y1: nums[3] });
        }
    }
    // Порядок документа hOCR совпадает с порядком строк UTF8-текста Tesseract —
    // не пересортировываем bbox, чтобы строки и координаты не разъехались.
    out
}

// ---------------------------------------------------------------------------
// FFI libtesseract (Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod ffi {
    use std::ffi::{c_char, c_int, c_void};
    use std::path::Path;
    use std::sync::Arc;

    unsafe extern "system" {
        fn LoadLibraryExW(lpLibFileName: *const u16, hFile: *mut c_void, dwFlags: u32) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        fn FreeLibrary(hLibModule: *mut c_void) -> c_int;
        fn GetShortPathNameW(lpszLongPath: *const u16, lpszShortPath: *mut u16, cchBuffer: u32) -> u32;
    }

    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;

    pub type FnCreate = unsafe extern "system" fn() -> *mut c_void;
    pub type FnInit = unsafe extern "system" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
    pub type FnSetPageSegMode = unsafe extern "system" fn(*mut c_void, c_int);
    pub type FnSetImage = unsafe extern "system" fn(*mut c_void, *const u8, c_int, c_int, c_int, c_int);
    pub type FnGetUtf8Text = unsafe extern "system" fn(*mut c_void) -> *const c_char;
    pub type FnGetHocrText = unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char;
    pub type FnMeanTextConf = unsafe extern "system" fn(*mut c_void) -> c_int;
    pub type FnDeleteText = unsafe extern "system" fn(*const c_char);
    pub type FnEnd = unsafe extern "system" fn(*mut c_void);
    pub type FnDelete = unsafe extern "system" fn(*mut c_void);

    pub struct TessLib {
        handle: usize,
        pub create: FnCreate,
        pub init: FnInit,
        pub set_page_seg_mode: FnSetPageSegMode,
        pub set_image: FnSetImage,
        pub get_utf8_text: FnGetUtf8Text,
        pub get_hocr_text: FnGetHocrText,
        pub mean_text_conf: FnMeanTextConf,
        pub delete_text: FnDeleteText,
        pub end: FnEnd,
        pub delete: FnDelete,
    }

    unsafe impl Send for TessLib {}
    unsafe impl Sync for TessLib {}

    impl Drop for TessLib {
        fn drop(&mut self) {
            unsafe {
                if self.handle != 0 {
                    FreeLibrary(self.handle as *mut c_void);
                    self.handle = 0;
                }
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn short_path(path: &Path) -> String {
        let s = path.to_string_lossy().to_string();
        let w = wide(&s);
        let mut buf: Vec<u16> = vec![0; 1024];
        let n = unsafe { GetShortPathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n > 0 && (n as usize) < buf.len() {
            return String::from_utf16_lossy(&buf[..n as usize]);
        }
        s
    }

    impl TessLib {
        pub fn load(dll_path: &Path) -> Result<Arc<TessLib>, String> {
            let w = wide(&dll_path.to_string_lossy());
            let handle = unsafe {
                LoadLibraryExW(
                    w.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
                )
            };
            if handle.is_null() {
                return Err(format!("не удалось загрузить {}", dll_path.display()));
            }
            let resolve = |name: &str| -> Result<*mut c_void, String> {
                let c = format!("{}\0", name);
                let p = unsafe { GetProcAddress(handle, c.as_ptr() as *const u8) };
                if p.is_null() {
                    Err(format!("в {} нет символа {}", dll_path.display(), name))
                } else {
                    Ok(p)
                }
            };
            let result = (|| -> Result<TessLib, String> {
                Ok(TessLib {
                    handle: handle as usize,
                    create: unsafe { std::mem::transmute(resolve("TessBaseAPICreate")?) },
                    init: unsafe { std::mem::transmute(resolve("TessBaseAPIInit3")?) },
                    set_page_seg_mode: unsafe { std::mem::transmute(resolve("TessBaseAPISetPageSegMode")?) },
                    set_image: unsafe { std::mem::transmute(resolve("TessBaseAPISetImage")?) },
                    get_utf8_text: unsafe { std::mem::transmute(resolve("TessBaseAPIGetUTF8Text")?) },
                    get_hocr_text: unsafe { std::mem::transmute(resolve("TessBaseAPIGetHOCRText")?) },
                    mean_text_conf: unsafe { std::mem::transmute(resolve("TessBaseAPIMeanTextConf")?) },
                    delete_text: unsafe { std::mem::transmute(resolve("TessDeleteText")?) },
                    end: unsafe { std::mem::transmute(resolve("TessBaseAPIEnd")?) },
                    delete: unsafe { std::mem::transmute(resolve("TessBaseAPIDelete")?) },
                })
            })();
            match result {
                Ok(lib) => Ok(Arc::new(lib)),
                Err(err) => {
                    unsafe { FreeLibrary(handle) };
                    Err(err)
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod ffi {
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::Arc;

    pub struct TessLib;
    impl TessLib {
        pub fn load(_dll_path: &Path) -> Result<Arc<TessLib>, String> {
            Err("libtesseract FFI поддерживается только на Windows".to_string())
        }
    }
    pub fn short_path(path: &Path) -> String {
        path.to_string_lossy().to_string()
    }
    #[allow(dead_code)]
    fn _touch(_: *mut c_void) {}
}

#[cfg(windows)]
struct TessApi {
    lib: Arc<ffi::TessLib>,
    api: *mut c_void,
}

#[cfg(windows)]
unsafe impl Send for TessApi {}

#[cfg(windows)]
impl TessApi {
    fn new(lib: Arc<ffi::TessLib>, tessdata: &[u8], lang: &[u8]) -> Result<Self, String> {
        let api = unsafe { (lib.create)() };
        if api.is_null() {
            return Err("TessBaseAPICreate вернул NULL".to_string());
        }
        let data = CString::new(tessdata.to_vec()).map_err(|_| "tessdata path contains NUL".to_string())?;
        let lang_c = CString::new(lang.to_vec()).map_err(|_| "lang contains NUL".to_string())?;
        let rc = unsafe { (lib.init)(api, data.as_ptr(), lang_c.as_ptr()) };
        if rc != 0 {
            unsafe { (lib.delete)(api) };
            return Err(format!("TessBaseAPIInit3 вернул {}", rc));
        }
        Ok(Self { lib, api })
    }

    fn recognize_gray(&self, image: &GrayImage, psm: u32) -> Result<OcrChunk, String> {
        let (w, h) = (image.width() as c_int, image.height() as c_int);
        let raw = image.as_raw();
        unsafe {
            (self.lib.set_page_seg_mode)(self.api, psm as c_int);
            (self.lib.set_image)(self.api, raw.as_ptr(), w, h, 1, w);
            let ptr = (self.lib.get_utf8_text)(self.api);
            if ptr.is_null() {
                return Ok(OcrChunk::default());
            }
            let text = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            (self.lib.delete_text)(ptr);
            let confidence = (self.lib.mean_text_conf)(self.api);
            // hOCR — только ради bbox строк (для поиска иконок слотов).
            let hptr = (self.lib.get_hocr_text)(self.api, 0);
            let mut boxes = Vec::new();
            if !hptr.is_null() {
                let hocr = CStr::from_ptr(hptr).to_string_lossy();
                boxes = parse_hocr_lines(&hocr);
                (self.lib.delete_text)(hptr);
            }
            Ok(OcrChunk { text, boxes, confidence })
        }
    }
}

#[cfg(windows)]
impl Drop for TessApi {
    fn drop(&mut self) {
        unsafe {
            (self.lib.end)(self.api);
            (self.lib.delete)(self.api);
        }
    }
}

// ---------------------------------------------------------------------------
// Предобработка (ocr/preprocess.py) и полосы (split_bands)
// ---------------------------------------------------------------------------

/// RGB → L как в Pillow (`L = (r*19595 + g*38470 + b*7471 + 0x8000) >> 16`).
fn rgb_to_gray(rgb: &RgbImage) -> Vec<u8> {
    let raw = rgb.as_raw();
    let mut out = Vec::with_capacity((rgb.width() * rgb.height()) as usize);
    for px in raw.chunks_exact(3) {
        let r = px[0] as u32;
        let g = px[1] as u32;
        let b = px[2] as u32;
        let l = ((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8;
        out.push(l);
    }
    out
}

fn lanczos_filter(x: f64) -> f64 {
    fn sinc(mut x: f64) -> f64 {
        if x == 0.0 {
            return 1.0;
        }
        x *= std::f64::consts::PI;
        x.sin() / x
    }
    if (-3.0..3.0).contains(&x) {
        sinc(x) * sinc(x / 3.0)
    } else {
        0.0
    }
}

struct ResampleCoeffs {
    bounds: Vec<(i32, i32)>,
    kk: Vec<i32>,
    ksize: usize,
}

const RESAMPLE_PRECISION_BITS: u32 = 22;

/// Точный порт Pillow ImagingResample (LANCZOS, 8bpc): коэффициенты и два прохода.
fn precompute_coeffs(in_size: i32, out_size: i32) -> ResampleCoeffs {
    let scale = in_size as f64 / out_size as f64;
    let filterscale = if scale < 1.0 { 1.0 } else { scale };
    let support = 3.0 * filterscale;
    let ksize = (support.ceil() as usize) * 2 + 1;
    let mut bounds: Vec<(i32, i32)> = Vec::with_capacity(out_size as usize);
    let mut kk_f: Vec<f64> = vec![0.0; out_size as usize * ksize];
    let ss = 1.0 / filterscale;
    for xx in 0..out_size {
        let center = (xx as f64 + 0.5) * scale;
        let mut xmin = (center - support + 0.5) as i32;
        if xmin < 0 {
            xmin = 0;
        }
        let mut xmax = (center + support + 0.5) as i32;
        if xmax > in_size {
            xmax = in_size;
        }
        let count = (xmax - xmin) as usize;
        let base = xx as usize * ksize;
        let mut ww = 0.0f64;
        for x in 0..count {
            let w = lanczos_filter((x as f64 + xmin as f64 - center + 0.5) * ss);
            kk_f[base + x] = w;
            ww += w;
        }
        if ww != 0.0 {
            for x in 0..count {
                kk_f[base + x] /= ww;
            }
        }
        bounds.push((xmin, count as i32));
    }
    let mut kk: Vec<i32> = vec![0; kk_f.len()];
    let one = (1i64 << RESAMPLE_PRECISION_BITS) as f64;
    for (i, &w) in kk_f.iter().enumerate() {
        let v = w * one;
        kk[i] = if w < 0.0 { (v - 0.5) as i32 } else { (v + 0.5) as i32 };
    }
    ResampleCoeffs { bounds, kk, ksize }
}

#[inline]
fn clip8_resample(v: i64) -> u8 {
    (v >> RESAMPLE_PRECISION_BITS).clamp(0, 255) as u8
}

fn resize_rgb(image: &RgbImage, scale: i64) -> RgbImage {
    if scale == 1 {
        return image.clone();
    }
    let in_w = image.width() as i32;
    let in_h = image.height() as i32;
    let out_w = (in_w * scale as i32).max(1);
    let out_h = (in_h * scale as i32).max(1);
    let hc = precompute_coeffs(in_w, out_w);
    let vc = precompute_coeffs(in_h, out_h);
    let src = image.as_raw();
    let ybox_first = vc.bounds[0].0;
    let (last_ymin, last_count) = vc.bounds[(out_h - 1) as usize];
    let ybox_last = last_ymin + last_count;
    let temp_h = (ybox_last - ybox_first).max(0) as usize;
    let out_w_usize = out_w as usize;
    let mut temp: Vec<u8> = vec![0; out_w_usize * temp_h * 3];
    let half = 1i64 << (RESAMPLE_PRECISION_BITS - 1);
    let in_w_usize = in_w as usize;
    for row in 0..temp_h {
        let src_y = ybox_first as usize + row;
        for xx in 0..out_w_usize {
            let (xmin, count) = hc.bounds[xx];
            let count = count as usize;
            let kbase = xx * hc.ksize;
            let dst = (row * out_w_usize + xx) * 3;
            for ch in 0..3 {
                let mut ss = half;
                for i in 0..count {
                    let px = src[(src_y * in_w_usize + (xmin as usize + i)) * 3 + ch] as i64;
                    ss += px * hc.kk[kbase + i] as i64;
                }
                temp[dst + ch] = clip8_resample(ss);
            }
        }
    }
    let mut out: Vec<u8> = vec![0; out_w_usize * out_h as usize * 3];
    for yy in 0..out_h as usize {
        let (ymin, count) = vc.bounds[yy];
        let ymin = (ymin - ybox_first) as usize;
        let count = count as usize;
        let kbase = yy * vc.ksize;
        for xx in 0..out_w_usize {
            let dst = (yy * out_w_usize + xx) * 3;
            for ch in 0..3 {
                let mut ss = half;
                for i in 0..count {
                    let px = temp[((ymin + i) * out_w_usize + xx) * 3 + ch] as i64;
                    ss += px * vc.kk[kbase + i] as i64;
                }
                out[dst + ch] = clip8_resample(ss);
            }
        }
    }
    RgbImage::from_raw(out_w as u32, out_h as u32, out).unwrap_or_else(|| image.clone())
}

/// Ланцош-ресайз одного серого канала (та же математика, что у resize_rgb,
/// но без работы с тремя RGB-каналами: сначала rgb_to_gray, потом ресайз).
fn resize_gray(src: &[u8], in_w: i32, in_h: i32, scale: i64) -> Vec<u8> {
    let in_w = in_w.max(1);
    let in_h = in_h.max(1);
    if scale <= 1 {
        let mut out = src.to_vec();
        out.resize((in_w * in_h) as usize, 0);
        return out;
    }
    let out_w = (in_w * scale as i32).max(1);
    let out_h = (in_h * scale as i32).max(1);
    let hc = precompute_coeffs(in_w, out_w);
    let vc = precompute_coeffs(in_h, out_h);
    let ybox_first = vc.bounds[0].0;
    let (last_ymin, last_count) = vc.bounds[(out_h - 1) as usize];
    let ybox_last = last_ymin + last_count;
    let temp_h = (ybox_last - ybox_first).max(0) as usize;
    let out_w_usize = out_w as usize;
    let in_w_usize = in_w as usize;
    let mut temp: Vec<u8> = vec![0; out_w_usize * temp_h];
    let half = 1i64 << (RESAMPLE_PRECISION_BITS - 1);
    for row in 0..temp_h {
        let src_y = ybox_first as usize + row;
        for xx in 0..out_w_usize {
            let (xmin, count) = hc.bounds[xx];
            let count = count as usize;
            let kbase = xx * hc.ksize;
            let mut ss = half;
            for i in 0..count {
                let px = src[src_y * in_w_usize + (xmin as usize + i)] as i64;
                ss += px * hc.kk[kbase + i] as i64;
            }
            temp[row * out_w_usize + xx] = clip8_resample(ss);
        }
    }
    let mut out: Vec<u8> = vec![0; out_w_usize * out_h as usize];
    for yy in 0..out_h as usize {
        let (ymin, count) = vc.bounds[yy];
        let ymin = (ymin - ybox_first) as usize;
        let count = count as usize;
        let kbase = yy * vc.ksize;
        for xx in 0..out_w_usize {
            let mut ss = half;
            for i in 0..count {
                let px = temp[(ymin + i) * out_w_usize + xx] as i64;
                ss += px * vc.kk[kbase + i] as i64;
            }
            out[yy * out_w_usize + xx] = clip8_resample(ss);
        }
    }
    out
}

fn mean_u8(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    let sum: u64 = data.iter().map(|v| *v as u64).sum();
    sum as f64 / data.len() as f64
}

/// ImageEnhance.Contrast для L-изображения: blend(mean, image, factor).
fn contrast_enhance(data: &[u8], factor: f64) -> Vec<u8> {
    let m = mean_u8(data);
    let mean = (m + 0.5).floor() as u8;
    data.iter()
        .map(|&b| {
            let v = mean as f64 + factor * (b as f64 - mean as f64);
            let r = (v + 0.5).floor();
            r.clamp(0.0, 255.0) as u8
        })
        .collect()
}

/// ImageFilter.SMOOTH: ядро 3×3 [1,1,1;1,5,1;1,1,1]/13 с повтором краёв.
fn smooth_3x3(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum: u32 = 0;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    let weight = if dx == 0 && dy == 0 { 5 } else { 1 };
                    sum += weight * data[yy * w + xx] as u32;
                }
            }
            out[y * w + x] = ((sum + 6) / 13) as u8;
        }
    }
    out
}

/// ImageEnhance.Sharpness(2.0): blend(SMOOTH(image), image, 2.0).
fn sharpen_2(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let smooth = smooth_3x3(data, w, h);
    data.iter()
        .zip(smooth.iter())
        .map(|(&b, &a)| {
            let v = a as f64 + 2.0 * (b as f64 - a as f64);
            (v + 0.5).floor().clamp(0.0, 255.0) as u8
        })
        .collect()
}

fn binarize(data: &[u8], mean_orig: f64) -> Vec<u8> {
    let threshold = if mean_orig < 100.0 { 118 } else { 128 };
    data.iter().map(|&v| if v > threshold { 255 } else { 0 }).collect()
}

fn pipeline_rgb_gray(image: &RgbImage, scale: i64) -> (Vec<u8>, f64) {
    // Серый канал до ресайза: один канал вместо трёх — примерно в 3 раза меньше работы.
    let gray0 = rgb_to_gray(image);
    let gray = resize_gray(&gray0, image.width() as i32, image.height() as i32, scale);
    let m = mean_u8(&gray);
    (gray, m)
}

pub fn preprocess_for_chat(image: &RgbImage, scale: i64) -> GrayImage {
    let scale = scale.max(1);
    let (gray, mean) = pipeline_rgb_gray(image, scale);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 3.0 } else { 2.0 };
    let enhanced = contrast_enhance(&inverted, factor);
    let (w, h) = (image.width() as usize * scale as usize, image.height() as usize * scale as usize);
    let sharp = sharpen_2(&enhanced, w, h);
    let bin = binarize(&sharp, mean);
    GrayImage::from_raw(w as u32, h as u32, bin).unwrap_or_else(|| GrayImage::new(w as u32, h as u32))
}

pub fn preprocess_for_location(image: &RgbImage, scale: i64) -> GrayImage {
    let scale = scale.max(1);
    let (gray, mean) = pipeline_rgb_gray(image, scale);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 3.5 } else { 2.5 };
    let enhanced = contrast_enhance(&inverted, factor);
    let (w, h) = (image.width() as usize * scale as usize, image.height() as usize * scale as usize);
    let bin = binarize(&enhanced, mean);
    GrayImage::from_raw(w as u32, h as u32, bin).unwrap_or_else(|| GrayImage::new(w as u32, h as u32))
}

/// Похоже ли распознанное на название локации: без `_` (Tesseract часто
/// приклеивает подчёркивания/мусор, когда в кадр попала панель кнопок).
fn location_text_clean(text: &str) -> bool {
    !text.is_empty() && !text.contains('_')
}

/// Оценка кандидата локации: уверенность Tesseract + бонус за чистый текст.
fn location_score(text: &str, confidence: i32) -> i32 {
    confidence.clamp(0, 100) + if location_text_clean(text) { 50 } else { 0 }
}

/// Вертикальные полосы тёмного текста на светлом фоне (результат
/// `preprocess_for_location`): диапазоны `[y0, y1)` подряд идущих строк, где
/// есть тёмные пиксели; полосы ниже `min_height` отбрасываются.
fn text_bands(gray: &GrayImage, min_height: u32) -> Vec<(u32, u32)> {
    let (w, h) = (gray.width(), gray.height());
    let raw = gray.as_raw();
    let mut bands = Vec::new();
    let mut start: Option<u32> = None;
    for y in 0..h {
        let row = (0..w).any(|x| raw[(y * w + x) as usize] < 128);
        match (row, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                if y - s >= min_height {
                    bands.push((s, y));
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        if h - s >= min_height {
            bands.push((s, h));
        }
    }
    bands
}

/// Кандидаты для повторного OCR локации: кропы исходной картинки по отдельным
/// текстовым полосам (название локации, панель кнопок/иконок под ним),
/// с запасом 2 px и без захвата соседних полос. Вся область целиком уже
/// пробовалась первым проходом и сюда не попадает.
fn location_band_crops(image: &RgbImage, prep: &GrayImage, scale: u32) -> Vec<(u32, u32)> {
    let scale = scale.max(1);
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 || prep.width() == 0 || prep.height() == 0 {
        return Vec::new();
    }
    let bands = text_bands(prep, (2 * scale).max(4));
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (i, &(p0, p1)) in bands.iter().enumerate() {
        // Полоса, занимающая всю высоту, — это вся область: её уже пробовали.
        if p0 <= scale / 2 && prep.height().saturating_sub(p1) <= scale / 2 {
            continue;
        }
        let mut top = (p0 / scale).saturating_sub(2);
        let mut bottom = ((p1 + scale - 1) / scale + 2).min(h);
        if i > 0 {
            top = top.max((bands[i - 1].1 + scale - 1) / scale);
        }
        if i + 1 < bands.len() {
            bottom = bottom.min(bands[i + 1].0 / scale);
        }
        if bottom <= top || bottom - top < 4 || (top == 0 && bottom == h) {
            continue;
        }
        if !out.contains(&(top, bottom)) {
            out.push((top, bottom));
        }
    }
    out.truncate(3);
    out
}

/// Порог Оцу по гистограмме яркости (0..=255).
fn otsu_threshold(data: &[u8]) -> u8 {
    if data.is_empty() {
        return 128;
    }
    let mut hist = [0u32; 256];
    for &v in data {
        hist[v as usize] += 1;
    }
    let total = data.len() as f64;
    let sum_all: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &count)| i as f64 * count as f64)
        .sum();
    let mut sum_b = 0.0;
    let mut w_b = 0.0;
    let mut best_t = 128usize;
    let mut best_var = -1.0;
    for (t, &count) in hist.iter().enumerate() {
        w_b += count as f64;
        if w_b <= 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f <= 0.0 {
            break;
        }
        sum_b += t as f64 * count as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let var = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if var > best_var {
            best_var = var;
            best_t = t;
        }
    }
    best_t as u8
}

/// Связные компоненты «светлых» пикселей (яркость > threshold): bbox и площадь.
fn bright_components(gray: &[u8], w: usize, h: usize, threshold: u8) -> Vec<(usize, usize, usize, usize, usize)> {
    let mut seen = vec![false; w * h];
    let mut comps = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if seen[start] || gray[start] <= threshold {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut x0, mut y0, mut x1, mut y1, mut area) = (w, h, 0usize, 0usize, 0usize);
        while let Some(idx) = stack.pop() {
            let x = idx % w;
            let y = idx / w;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            area += 1;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let ni = ny as usize * w + nx as usize;
                    if !seen[ni] && gray[ni] > threshold {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        comps.push((x0, y0, x1, y1, area));
    }
    comps
}

/// Обрезает область ника до текста: убирает рамку/линию снизу и шум по краям,
/// чтобы Tesseract не читал `_Гаубиа___` из рамки и фона.
fn crop_character_text(image: &RgbImage) -> RgbImage {
    let w = image.width() as usize;
    let h = image.height() as usize;
    if w == 0 || h == 0 {
        return image.clone();
    }
    let gray = rgb_to_gray(image);
    let thr = otsu_threshold(&gray);
    let comps = bright_components(&gray, w, h, thr);
    let mut bbox: Option<(usize, usize, usize, usize)> = None;
    for (x0, y0, x1, y1, area) in comps {
        let cw = x1 - x0 + 1;
        let chh = y1 - y0 + 1;
        if area < 3 || chh < 3 {
            continue;
        }
        if cw * chh > w * h * 3 / 4 {
            continue;
        }
        // Горизонтальная линия рамки/подчёркивание.
        if chh <= 3 && cw >= (w / 2).max(8) {
            continue;
        }
        if cw >= w * 3 / 4 && chh <= 5 {
            continue;
        }
        if cw > chh * 6 {
            continue;
        }
        let touches_lr = x0 == 0 || x1 + 1 == w;
        if touches_lr && chh <= (h / 4).max(3) {
            continue;
        }
        if y1 + 1 == h && chh <= (h / 4).max(3) {
            continue;
        }
        match &mut bbox {
            Some(b) => {
                b.0 = b.0.min(x0);
                b.1 = b.1.min(y0);
                b.2 = b.2.max(x1);
                b.3 = b.3.max(y1);
            }
            None => bbox = Some((x0, y0, x1, y1)),
        }
    }
    let Some((x0, y0, x1, y1)) = bbox else {
        return image.clone();
    };
    let margin = 2usize.max(h / 16);
    let left = x0.saturating_sub(margin);
    let top = y0.saturating_sub(margin);
    let right = (x1 + 1 + margin).min(w);
    let bottom = (y1 + 1 + margin).min(h);
    if right <= left || bottom <= top {
        return image.clone();
    }
    image::imageops::crop_imm(image, left as u32, top as u32, (right - left) as u32, (bottom - top) as u32).to_image()
}

/// Увеличивает серую вырезку ника до высоты ~72 px (масштаб 3–6x, LANCZOS).
/// Сначала перевод в серый, потом ресайз одного канала.
fn upscale_character(cropped: &RgbImage) -> (Vec<u8>, u32, u32) {
    let h = cropped.height().max(1) as i64;
    let scale = ((72 + h - 1) / h).clamp(3, 6);
    let gray0 = rgb_to_gray(cropped);
    let out = resize_gray(&gray0, cropped.width() as i32, cropped.height() as i32, scale);
    let w = cropped.width().max(1) * scale as u32;
    let hh = cropped.height().max(1) * scale as u32;
    (out, w, hh)
}

fn pad_gray(data: Vec<u8>, w: u32, h: u32, pad: u32, fill: u8) -> GrayImage {
    let mut out = GrayImage::from_pixel(w + pad * 2, h + pad * 2, image::Luma([fill]));
    for y in 0..h {
        for x in 0..w {
            out.put_pixel(x + pad, y + pad, image::Luma([data[(y * w + x) as usize]]));
        }
    }
    out
}

/// Вариант 1: обрезка текста + Otsu-бинаризация (тёмный текст на белом).
pub fn preprocess_for_character_binary(image: &RgbImage) -> GrayImage {
    let (gray, w, h) = upscale_character(&crop_character_text(image));
    let mean = mean_u8(&gray);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 2.8 } else { 3.2 };
    let enhanced = contrast_enhance(&inverted, factor);
    let t = otsu_threshold(&enhanced).clamp(30, 225);
    let bin: Vec<u8> = enhanced.iter().map(|&v| if v > t { 255 } else { 0 }).collect();
    pad_gray(bin, w, h, 12, 255)
}

/// Вариант 2: обрезка текста + серый контраст без жёсткой бинаризации
/// (Tesseract LSTM лучше читает антиалиасинг букв вроде «ц»).
pub fn preprocess_for_character_gray(image: &RgbImage) -> GrayImage {
    let (gray, w, h) = upscale_character(&crop_character_text(image));
    let mean = mean_u8(&gray);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 2.2 } else { 2.6 };
    let enhanced = contrast_enhance(&inverted, factor);
    pad_gray(enhanced, w, h, 12, 255)
}

/// Вариант 3 (запасной): исходная область без обрезки, масштаб ≥3x, Otsu.
pub fn preprocess_for_character_fallback(image: &RgbImage, scale: i64) -> GrayImage {
    let scale = scale.max(3);
    let (gray, mean) = pipeline_rgb_gray(image, scale);
    let (w, h) = (image.width() as u32 * scale as u32, image.height() as u32 * scale as u32);
    let inverted: Vec<u8> = gray.iter().map(|v| 255 - *v).collect();
    let factor = if mean < 100.0 { 3.0 } else { 3.5 };
    let enhanced = contrast_enhance(&inverted, factor);
    let t = otsu_threshold(&enhanced).clamp(30, 225);
    let bin: Vec<u8> = enhanced.iter().map(|&v| if v > t { 255 } else { 0 }).collect();
    pad_gray(bin, w, h, 12, 255)
}

pub fn split_bands(image: &GrayImage, parts: usize) -> Vec<(usize, usize)> {
    let w = image.width() as usize;
    let h = image.height() as usize;
    if w == 0 || h == 0 {
        return vec![(0, h)];
    }
    let parts = parts.max(1).min((h / 60).max(1));
    if parts <= 1 {
        return vec![(0, h)];
    }
    let raw = image.as_raw();
    // point(v<128 -> 255 else 0), затем resize((1,h), BOX): среднее по строке.
    let mut prof: Vec<u8> = Vec::with_capacity(h);
    for y in 0..h {
        let row = &raw[y * w..(y + 1) * w];
        let dark = row.iter().filter(|&&v| v < 128).count();
        let value = ((dark as u64 * 255 + (w as u64) / 2) / w as u64) as u8;
        prof.push(value);
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (y, &value) in prof.iter().enumerate() {
        let low = value <= 12;
        if low && start.is_none() {
            start = Some(y);
        } else if !low {
            if let Some(s) = start {
                if y >= s + 6 {
                    runs.push((s, y - 1));
                }
            }
            start = None;
        }
    }
    if let Some(s) = start {
        if h >= s + 6 {
            runs.push((s, h - 1));
        }
    }
    let mut cuts: Vec<usize> = vec![0];
    for i in 1..parts {
        let target = h as f64 * i as f64 / parts as f64;
        let mut near: Vec<(f64, usize)> = Vec::new();
        for &(a, b) in &runs {
            let center = (a + b) / 2;
            let dist = (center as f64 - target).abs();
            if a > cuts[cuts.len() - 1] + 4 && dist <= h as f64 / (parts as f64 * 2.0) {
                near.push((dist, center));
            }
        }
        if let Some((_, center)) = near.into_iter().min_by(|x, y| x.0.partial_cmp(&y.0).unwrap().then(x.1.cmp(&y.1))) {
            cuts.push(center);
        }
    }
    cuts.push(h);
    if cuts.len() <= 2 {
        return vec![(0, h)];
    }
    (0..cuts.len() - 1).map(|i| (cuts[i], cuts[i + 1])).collect()
}

// ---------------------------------------------------------------------------
// Пул воркеров Tesseract
// ---------------------------------------------------------------------------

#[cfg(windows)]
struct Job {
    image: GrayImage,
    psm: u32,
    resp: Sender<Result<OcrChunk, String>>,
}

#[cfg(windows)]
struct Worker {
    tx: Sender<Job>,
    handle: Option<JoinHandle<()>>,
}

#[cfg(windows)]
struct OcrPool {
    lib: Arc<ffi::TessLib>,
    tessdata: Vec<u8>,
    lang: Vec<u8>,
    workers: Vec<Worker>,
    next: usize,
}

#[cfg(windows)]
impl OcrPool {
    fn spawn_worker(lib: Arc<ffi::TessLib>, tessdata: Vec<u8>, lang: Vec<u8>) -> Worker {
        let (tx, rx) = mpsc::channel::<Job>();
        let handle = std::thread::Builder::new()
            .name("ocr-worker".to_string())
            .spawn(move || {
                #[cfg(windows)]
                unsafe {
                    use windows_sys::Win32::System::Threading::{
                        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                    };
                    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }
                let api = TessApi::new(lib, &tessdata, &lang);
                match api {
                    Ok(api) => {
                        while let Ok(job) = rx.recv() {
                            let res = api.recognize_gray(&job.image, job.psm);
                            let _ = job.resp.send(res);
                        }
                    }
                    Err(err) => {
                        while let Ok(job) = rx.recv() {
                            let _ = job.resp.send(Err(err.clone()));
                        }
                    }
                }
            })
            .ok();
        Worker { tx, handle }
    }

    fn new(lib: Arc<ffi::TessLib>, tessdata: Vec<u8>, lang: Vec<u8>, initial: usize) -> Result<Self, String> {
        let mut pool = Self { lib, tessdata, lang, workers: Vec::new(), next: 0 };
        pool.resize(initial.max(1), true)?;
        Ok(pool)
    }

    fn workers_count(&self) -> usize {
        self.workers.len()
    }

    /// resize(..., warmup): при старте (warmup=true) сразу проверяем воркеров
    /// распознаванием пустого кадра; при auto-росте (warmup=false) новые
    /// воркеры инициализируются в своих потоках, не блокируя цикл движка.
    fn resize(&mut self, target: usize, warmup: bool) -> Result<(), String> {
        let target = target.clamp(1, MAX_OCR_WORKERS);
        if target > self.workers.len() {
            let start = self.workers.len();
            for _ in start..target {
                self.workers.push(Self::spawn_worker(self.lib.clone(), self.tessdata.clone(), self.lang.clone()));
            }
            if warmup {
                let blank = GrayImage::from_pixel(8, 8, image::Luma([255]));
                for idx in start..target {
                    self.recognize_on(idx, &blank, CHAT_PSM)?;
                }
            }
        } else if target < self.workers.len() {
            let removed: Vec<Worker> = self.workers.drain(target..).collect();
            for mut w in removed {
                drop(w.tx);
                if let Some(handle) = w.handle.take() {
                    let _ = handle.join();
                }
            }
            if self.next >= self.workers.len() {
                self.next = 0;
            }
        }
        Ok(())
    }

    fn recognize_on(&mut self, idx: usize, image: &GrayImage, psm: u32) -> Result<OcrChunk, String> {
        let (tx, rx) = mpsc::channel();
        let worker = self.workers.get(idx).ok_or_else(|| "нет OCR-воркера".to_string())?;
        worker
            .tx
            .send(Job { image: image.clone(), psm, resp: tx })
            .map_err(|_| "OCR-воркер остановлен".to_string())?;
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|_| "OCR-воркер не ответил (таймаут)".to_string())?
    }

    fn pick_worker(&mut self) -> usize {
        let idx = self.next % self.workers.len().max(1);
        self.next = (idx + 1) % self.workers.len().max(1);
        idx
    }

    fn recognize_line(&mut self, image: &GrayImage, psm: u32) -> Result<OcrChunk, String> {
        let idx = self.pick_worker();
        self.recognize_on(idx, image, psm)
    }

    /// Распознаёт кадр чата (по полосам) и возвращает строки с bbox,
    /// переведёнными в координаты исходного кадра (`scale` — масштаб предобработки).
    fn recognize_chat(&mut self, image: &GrayImage, scale: i64) -> Result<ChatRecognition, String> {
        let workers = self.workers.len().max(1);
        let bands = split_bands(image, workers);
        let mut chunks: Vec<(OcrChunk, i32)> = Vec::new();
        if bands.len() <= 1 {
            let chunk = self.recognize_line(image, CHAT_PSM)?;
            chunks.push((chunk, 0));
        } else {
            let mut receivers = Vec::new();
            for (i, (y0, y1)) in bands.iter().enumerate() {
                let band = image::imageops::crop_imm(image, 0, *y0 as u32, image.width(), (*y1 - *y0) as u32).to_image();
                let worker_idx = (self.next + i) % self.workers.len();
                let (tx, rx) = mpsc::channel();
                self.workers[worker_idx]
                    .tx
                    .send(Job { image: band, psm: CHAT_PSM, resp: tx })
                    .map_err(|_| "OCR-воркер остановлен".to_string())?;
                receivers.push((rx, *y0 as i32));
            }
            self.next = (self.next + bands.len()) % self.workers.len();
            for (rx, y0) in receivers {
                let chunk = rx
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .map_err(|_| "OCR-воркер не ответил (таймаут)".to_string())??;
                chunks.push((chunk, y0));
            }
        }
        let mut text_chunks: Vec<String> = Vec::new();
        let mut lines: Vec<(String, Option<OcrLineBox>)> = Vec::new();
        for (chunk, band_y0) in chunks {
            let trimmed = chunk.text.trim_matches(|c: char| matches!(c, '\u{0c}' | '\r' | '\n' | ' '));
            if trimmed.is_empty() {
                continue;
            }
            let text_lines: Vec<&str> = trimmed
                .split('\n')
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            if text_lines.is_empty() {
                continue;
            }
            // bbox валидны только если Tesseract вернул столько же строк hOCR,
            // сколько непустых строк текста; иначе слоты не определяем.
            let aligned = chunk.boxes.len() == text_lines.len();
            let boxes: Vec<OcrLineBox> = chunk.boxes.iter().map(|b| b.to_source(scale, band_y0)).collect();
            for (i, line) in text_lines.iter().enumerate() {
                lines.push((line.to_string(), if aligned { boxes.get(i).copied() } else { None }));
            }
            text_chunks.push(text_lines.join("\n"));
        }
        Ok(ChatRecognition { text: text_chunks.join("\n"), lines })
    }
}

// ---------------------------------------------------------------------------
// OCREngine
// ---------------------------------------------------------------------------

fn re_clean() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\w\s\-]").unwrap())
}

fn re_spaces() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

pub struct OcrEngine {
    pub lang: String,
    pub scale: i64,
    pub workers_setting: WorkersSetting,
    #[cfg(windows)]
    pool: OcrePoolHolder,
    pub runs: u64,
    pub failures: u64,
    pub last_ms: i64,
    last_success: Option<Instant>,
    last_chat_ms: i64,
    last_boost: Option<Instant>,
    drop_times: VecDeque<Instant>,
    pub tessdata_dir: PathBuf,
}

#[cfg(windows)]
struct OcrePoolHolder {
    pool: OcrPool,
}

#[cfg(windows)]
impl OcrEngine {
    pub fn new(paths: &Paths, lang: &str, scale: i64, workers: &Value) -> Result<Self, String> {
        // Внутренние потоки Tesseract (OpenMP) ограничиваем одним, чтобы OCR не
        // забирал ядра у игры. Ставим до загрузки libtesseract.
        #[cfg(windows)]
        unsafe {
            std::env::set_var("OMP_THREAD_LIMIT", "1");
        }
        let setting = normalize_workers(Some(workers));
        let (tess_dir, tessdata) = find_tesseract(paths)?;
        let started = Instant::now();
        let dll = tess_dir.join("libtesseract-5.dll");
        let lib = ffi::TessLib::load(&dll)?;
        let short = ffi::short_path(&tessdata);
        let tessdata_bytes = short.into_bytes();
        let lang_bytes = lang.as_bytes().to_vec();
        let initial = setting.fixed_workers();
        let pool = OcrPool::new(lib, tessdata_bytes, lang_bytes, initial)?;
        let mode = if setting.is_auto() { "auto".to_string() } else { format!("fixed {}", initial) };
        super::log_info(
            "ocr",
            &format!(
                "OCR: libtesseract ({}), язык {}, масштаб {}x, работников {} ({}), запуск {} мс",
                tess_dir.display(), lang, scale, initial, mode, started.elapsed().as_millis()
            ),
        );
        Ok(Self {
            lang: lang.to_string(),
            scale,
            workers_setting: setting,
            pool: OcrePoolHolder { pool },
            runs: 0,
            failures: 0,
            last_ms: 0,
            last_success: None,
            last_chat_ms: 0,
            last_boost: None,
            drop_times: VecDeque::new(),
            tessdata_dir: tessdata,
        })
    }

    pub fn current_workers(&self) -> usize {
        self.pool.pool.workers_count()
    }

    pub fn close(&mut self) {
        let empty: Vec<Worker> = self.pool.pool.workers.drain(..).collect();
        for mut w in empty {
            drop(w.tx);
            if let Some(handle) = w.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn recent_drops(&mut self, now: Instant) -> usize {
        let cutoff = now.checked_sub(Duration::from_secs_f64(AUTO_DROP_WINDOW_S));
        while let Some(front) = self.drop_times.front() {
            if cutoff.map(|c| *front < c).unwrap_or(false) {
                self.drop_times.pop_front();
            } else {
                break;
            }
        }
        self.drop_times.len()
    }

    pub fn note_drops(&mut self, count: usize) {
        if !self.workers_setting.is_auto() || count == 0 {
            return;
        }
        let now = Instant::now();
        for _ in 0..count.min(64) {
            self.drop_times.push_back(now);
        }
        let _ = self.recent_drops(now);
    }

    fn apply_auto_workers(&mut self, bands: usize, now: Instant) {
        if !self.workers_setting.is_auto() {
            return;
        }
        let current = self.current_workers();
        let drops = self.recent_drops(now);
        let (target, reason) = select_workers(self.workers_setting, current, bands, self.last_chat_ms, drops);
        if reason.is_empty() {
            return;
        }
        if target != current {
            super::log_info("ocr", &format!("OCR: работников {} -> {} ({})", current, target, reason));
            if let Err(err) = self.pool.pool.resize(target, false) {
                super::log_warn("ocr", &format!("OCR: не удалось изменить число работников: {}", err));
            }
        }
        self.last_boost = Some(now);
    }

    pub fn maintain(&mut self, now: Option<Instant>) {
        if !self.workers_setting.is_auto() {
            return;
        }
        let workers = self.current_workers();
        if workers <= 1 {
            return;
        }
        let now = now.unwrap_or_else(Instant::now);
        let Some(boost) = self.last_boost else { return };
        if now.saturating_duration_since(boost).as_secs_f64() >= AUTO_COOLDOWN_S {
            super::log_info(
                "ocr",
                &format!(
                    "OCR: работников {} -> 1 (без повышающих сигналов {} с)",
                    workers, now.saturating_duration_since(boost).as_secs()
                ),
            );
            let _ = self.pool.pool.resize(1, false);
            self.last_boost = None;
        }
    }

    fn recognize_chat_prepared(&mut self, image: &GrayImage) -> Result<ChatRecognition, String> {
        self.pool.pool.recognize_chat(image, self.scale)
    }

    fn recognize_line_prepared(&mut self, image: &GrayImage) -> Result<OcrChunk, String> {
        self.pool.pool.recognize_line(image, LINE_PSM)
    }

    /// Распознаёт строки чата (фильтр > 5 символов) и сохраняет их bbox в
    /// координатах исходного кадра (для определения слотов).
    fn read_chat_lines_raw(
        &mut self,
        image: &RgbImage,
        is_chat: bool,
    ) -> Result<Vec<(String, Option<OcrLineBox>)>, String> {
        let started = Instant::now();
        let now = Instant::now();
        let prep = preprocess_for_chat(image, self.scale);
        if is_chat && self.workers_setting.is_auto() {
            let bands = split_bands(&prep, MAX_OCR_WORKERS).len();
            self.apply_auto_workers(bands, now);
        }
        let recognized: Vec<(String, Option<OcrLineBox>)> = match self.recognize_chat_prepared(&prep) {
            Ok(rec) => {
                self.runs += 1;
                self.last_success = Some(Instant::now());
                self.last_ms = started.elapsed().as_millis() as i64;
                if is_chat {
                    self.last_chat_ms = self.last_ms;
                }
                rec.lines
            }
            Err(err) => {
                self.failures += 1;
                self.last_ms = started.elapsed().as_millis() as i64;
                if is_chat {
                    self.last_chat_ms = self.last_ms;
                }
                super::log_warn("ocr", &format!("Ошибка OCR: {}", err));
                return Err(err);
            }
        };
        let index = super::trace_next_frame();
        if super::trace_enabled() {
            super::trace_write(&format!(
                "OCR#{} мс={} сырых строк={}",
                index,
                self.last_ms,
                recognized.len()
            ));
        }
        let mut lines = Vec::new();
        for (line, rect) in recognized {
            if line.chars().count() > 5 {
                lines.push((line.clone(), rect));
                if super::trace_enabled() {
                    super::trace_write(&format!("  + \"{}\"", line));
                }
            } else if super::trace_enabled() {
                super::trace_write(&format!("  ! отброшено (<6 символов): \"{}\"", line));
            }
        }
        if super::trace_enabled() {
            super::trace_write(&format!("  итого строк для парсера: {}", lines.len()));
        }
        Ok(lines)
    }

    /// Строки чата без определения слотов (опыт/локации и совместимость).
    pub fn read_chat_lines(&mut self, image: &RgbImage) -> Result<Vec<String>, String> {
        self.read_chat_lines_raw(image, false)
            .map(|raw| raw.into_iter().map(|(line, _)| line).collect())
    }

    /// Строки чата с определением слотов: `(строка, слоты 0..3, неуверенно)`.
    /// Иконки ищутся только в строках «Получен предмет» с известным bbox.
    pub fn read_chat_lines_with_slots(
        &mut self,
        image: &RgbImage,
    ) -> Result<Vec<(String, i64, bool)>, String> {
        let raw = self.read_chat_lines_raw(image, true)?;
        Ok(raw
            .into_iter()
            .map(|(line, rect)| {
                if is_item_line(&line) {
                    if let Some(rect) = rect {
                        let m = super::slots::detect_slot_icons(image, (rect.x0, rect.y0, rect.x1, rect.y1));
                        return (line, m.count, m.uncertain);
                    }
                }
                (line, 0, false)
            })
            .collect())
    }

    pub fn read_line(&mut self, image: &RgbImage) -> Option<String> {
        let started = Instant::now();
        let prep = preprocess_for_location(image, 3);
        let first = self.recognize_location_line(&prep);
        if let Some((text, _)) = &first {
            if location_text_clean(text) {
                self.last_ms = started.elapsed().as_millis() as i64;
                return Some(text.clone());
            }
        }
        // Если в область попала нижняя панель (кнопки/иконки под названием),
        // Tesseract PSM 7 на всей картинке может вернуть пусто или мусор с `_`.
        // Пробуем отдельные текстовые полосы и берём лучший результат.
        let mut best: Option<(String, i32)> = None;
        for (y0, y1) in location_band_crops(image, &prep, 3) {
            let crop = image::imageops::crop_imm(image, 0, y0, image.width(), y1 - y0).to_image();
            let band_prep = preprocess_for_location(&crop, 3);
            if let Some((text, conf)) = self.recognize_location_line(&band_prep) {
                let score = location_score(&text, conf);
                if best.as_ref().map_or(true, |(_, bs)| score > *bs) {
                    best = Some((text, score));
                }
            }
        }
        self.last_ms = started.elapsed().as_millis() as i64;
        match (first, best) {
            (Some((ft, fc)), Some((bt, bs))) => {
                if location_score(&ft, fc) >= bs { Some(ft) } else { Some(bt) }
            }
            (Some((ft, _)), None) => Some(ft),
            (None, Some((bt, _))) => Some(bt),
            (None, None) => None,
        }
    }

    fn recognize_location_line(&mut self, prep: &GrayImage) -> Option<(String, i32)> {
        match self.recognize_line_prepared(prep) {
            Ok(t) => {
                self.runs += 1;
                self.last_success = Some(Instant::now());
                let cleaned = re_clean().replace_all(&t.text, "");
                let cleaned = re_spaces().replace_all(&cleaned, " ").trim().to_string();
                if cleaned.is_empty() { None } else { Some((cleaned, t.confidence)) }
            }
            Err(err) => {
                self.failures += 1;
                super::log_warn("ocr", &format!("Ошибка OCR: {}", err));
                None
            }
        }
    }

    /// OCR ника персонажа: три варианта предобработки (обрезка текста + Otsu,
    /// обрезка + серый контраст, запасной без обрезки), оценка уверенности
    /// Tesseract и сопоставление со справочником ников `engine.character_nicknames`.
    pub fn read_character(&mut self, image: &RgbImage, nicknames: &[String]) -> Option<String> {
        let started = Instant::now();
        let mut candidates: Vec<(String, i32)> = Vec::new();
        for idx in 0..3usize {
            if idx == 2 && !candidates.is_empty() {
                break;
            }
            // Варианты предобработки считаем лениво: следующий — только если предыдущий не подошёл.
            let prep = match idx {
                0 => preprocess_for_character_binary(image),
                1 => preprocess_for_character_gray(image),
                _ => preprocess_for_character_fallback(image, self.scale),
            };
            let chunk = match self.recognize_line_prepared(&prep) {
                Ok(chunk) => {
                    self.runs += 1;
                    self.last_success = Some(Instant::now());
                    chunk
                }
                Err(err) => {
                    self.failures += 1;
                    super::log_warn("ocr", &format!("Ошибка OCR: {}", err));
                    continue;
                }
            };
            let raw = chunk.text.trim();
            let Some(cleaned) = clean_character(raw) else {
                continue;
            };
            let conf = chunk.confidence.clamp(0, 100);
            if let Some((dict_nick, similarity)) = match_character_dictionary(&cleaned, nicknames) {
                let score = 1000 + (similarity * 100.0) as i32 + conf / 2;
                if similarity >= 0.999 {
                    self.last_ms = started.elapsed().as_millis() as i64;
                    return Some(dict_nick);
                }
                candidates.push((dict_nick, score));
            } else {
                let alnum = cleaned.chars().filter(|c| c.is_alphanumeric()).count() as i32;
                candidates.push((cleaned.clone(), conf + alnum * 2));
                // Два варианта подряд дали один и тот же ник — он стабилен.
                if idx >= 1 && candidates.iter().filter(|(n, _)| same_character(n, &cleaned)).count() >= 2 {
                    self.last_ms = started.elapsed().as_millis() as i64;
                    return Some(cleaned);
                }
            }
        }
        self.last_ms = started.elapsed().as_millis() as i64;
        candidates.into_iter().max_by_key(|(_, score)| *score).map(|(nick, _)| nick)
    }

    pub fn lag_seconds(&self) -> i64 {
        match self.last_success {
            None => 0,
            Some(ts) => ts.elapsed().as_secs() as i64,
        }
    }

    pub fn metrics(&self) -> Value {
        serde_json::json!({
            "runs": self.runs,
            "failures": self.failures,
            "last_ms": self.last_ms,
            "lag": self.lag_seconds(),
        })
    }
}

#[cfg(windows)]
fn find_tesseract(paths: &Paths) -> Result<(PathBuf, PathBuf), String> {
    let mut candidates: Vec<PathBuf> = paths.resource_dirs.iter().map(|d| d.join("Tesseract-OCR")).collect();
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join("Tesseract-OCR"));
    }
    if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(pf86).join("Tesseract-OCR"));
    }
    for dir in &candidates {
        if dir.join("libtesseract-5.dll").is_file() && dir.join("tessdata").is_dir() {
            return Ok((dir.clone(), dir.join("tessdata")));
        }
    }
    Err(format!(
        "Tesseract не найден. Положите папку Tesseract-OCR (libtesseract-5.dll + tessdata) рядом с программой (искали: {})",
        candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; ")
    ))
}

#[cfg(not(windows))]
impl OcrEngine {
    pub fn new(_paths: &Paths, _lang: &str, _scale: i64, _workers: &Value) -> Result<Self, String> {
        Err("OCR поддерживается только на Windows".to_string())
    }
    pub fn current_workers(&self) -> usize { 1 }
    pub fn close(&mut self) {}
    pub fn note_drops(&mut self, _count: usize) {}
    pub fn maintain(&mut self, _now: Option<Instant>) {}
    pub fn read_chat_lines(&mut self, _image: &RgbImage) -> Result<Vec<String>, String> { Ok(Vec::new()) }
    pub fn read_chat_lines_with_slots(&mut self, _image: &RgbImage) -> Result<Vec<(String, i64, bool)>, String> { Ok(Vec::new()) }
    pub fn read_line(&mut self, _image: &RgbImage) -> Option<String> { None }
    pub fn read_character(&mut self, _image: &RgbImage, _nicknames: &[String]) -> Option<String> { None }
    pub fn lag_seconds(&self) -> i64 { 0 }
    pub fn metrics(&self) -> Value { serde_json::json!({"runs":0,"failures":0,"last_ms":0,"lag":0}) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_normalize() {
        assert_eq!(normalize_workers(Some(&serde_json::json!("auto"))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!(" 3 "))), WorkersSetting::Fixed(3));
        assert_eq!(normalize_workers(Some(&serde_json::json!(2.0))), WorkersSetting::Fixed(2));
        assert_eq!(normalize_workers(Some(&serde_json::json!(0))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!(true))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!(6))), WorkersSetting::Auto);
        assert_eq!(normalize_workers(Some(&serde_json::json!("abc"))), WorkersSetting::Auto);
    }

    #[test]
    fn workers_select() {
        // Auto ограничен двумя воркерами; порог медленного чтения — 400 мс.
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 5, 500, 0), (2, "медленно 500 мс".to_string()));
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 5, 150, 0), (1, String::new()));
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 1, 500, 5), (1, String::new()));
        assert_eq!(select_workers(WorkersSetting::Auto, 1, 5, 150, 3), (2, "дропы 3/5 с".to_string()));
        assert_eq!(select_workers(WorkersSetting::Auto, 2, 3, 100, 0), (2, String::new()), "пул не сжимается на кадре");
        assert_eq!(select_workers(WorkersSetting::Fixed(3), 1, 5, 500, 9), (3, String::new()));
    }

    #[test]
    fn hocr_lines_parse_bboxes_in_order() {
        let hocr = r#"<div class='ocr_page' title='image "x.png"; bbox 0 0 700 300'>
<span class='ocr_carea' id='block_1_1' title="bbox 0 0 700 300">
 <p class='ocr_par' id='par_1_1' title="bbox 0 0 700 300">
  <span class='ocr_line' id='line_1_1' title="bbox 5 10 400 24; baseline 0.01 -4; x_size 18">
   <span class='ocrx_word' id='word_1_1' title='bbox 5 10 60 24'>22:06:42</span>
  </span>
  <span class='ocr_line' id='line_1_2' title="bbox 5 32 520 46; baseline 0.0 -4">
   <span class='ocrx_word' id='word_1_2' title='bbox 5 32 60 46'>22:06:43</span>
  </span>
 </p>
</span>
</div>"#;
        let boxes = parse_hocr_lines(hocr);
        assert_eq!(
            boxes,
            vec![
                OcrLineBox { x0: 5, y0: 10, x1: 400, y1: 24 },
                OcrLineBox { x0: 5, y0: 32, x1: 520, y1: 46 },
            ]
        );
        assert!(parse_hocr_lines("").is_empty());
        assert!(parse_hocr_lines("<span class='ocr_line' title='bbox 1 2'>").is_empty());
        // Порядок документа сохраняется (не пересортировывается по y): bbox идут
        // параллельно строкам UTF8-текста Tesseract.
        let reversed = r#"<span class='ocr_line' title="bbox 0 50 100 64"></span>
<span class='ocr_line' title="bbox 0 10 100 24"></span>"#;
        let order = parse_hocr_lines(reversed);
        assert_eq!(order.len(), 2);
        assert_eq!(order[0].y0, 50);
        assert_eq!(order[1].y0, 10);
        // Координаты предобработки (scale=2, полоса с y=100) → исходный кадр.
        assert_eq!(
            OcrLineBox { x0: 10, y0: 20, x1: 400, y1: 60 }.to_source(2, 100),
            OcrLineBox { x0: 5, y0: 60, x1: 200, y1: 80 }
        );
    }

    #[test]
    fn item_line_detection() {
        assert!(is_item_line("22:06:42 Получен предмет: Боевой велингский термоблокатор"));
        assert!(is_item_line("получен предмет: Белая глина"));
        assert!(!is_item_line("22:06:30 Пещерный Гнусмас погибает."));
        assert!(!is_item_line("22:06:40 Торговец продал: Зеленая трава"));
        assert!(!is_item_line("22:06:42 Получено опыта: 14."));
    }

    #[test]
    fn text_bands_split_location_and_bottom_panel() {
        // 10×30: строка названия в строках 6..12 и панель кнопок в 20..30.
        let mut raw = vec![255u8; 10 * 30];
        for y in 6..12 {
            for x in 2..8 {
                raw[y * 10 + x] = 0;
            }
        }
        for y in 20..30 {
            for x in 0..10 {
                raw[y * 10 + x] = 0;
            }
        }
        let prep = GrayImage::from_raw(10, 30, raw).unwrap();
        assert_eq!(text_bands(&prep, 4), vec![(6, 12), (20, 30)]);
        // Мелкий шум высотой меньше порога отбрасывается.
        assert!(text_bands(&prep, 13).iter().all(|&(y0, y1)| y1 - y0 >= 13));
        let image = RgbImage::new(10, 10);
        // Полоса названия: 2..4 ± запас 2 → 0..6; панель: 4..10.
        assert_eq!(location_band_crops(&image, &prep, 3), vec![(0, 6), (4, 10)]);
        // Сплошная полоса на всю высоту — это вся область, кандидатов нет.
        let full = GrayImage::from_raw(10, 30, vec![0u8; 300]).unwrap();
        assert!(location_band_crops(&image, &full, 3).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn reads_location_with_bottom_panel() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dist = manifest.parent().unwrap().join("dist").join("LootTrackPortable");
        if !dist.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
            eprintln!("пропуск: нет Tesseract в {}", dist.display());
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "loottrack_ocr_location_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let paths = Paths::new(&dist.to_string_lossy(), Some(&tmp.to_string_lossy()));
        let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &serde_json::json!("1"))
            .expect("OCR с Tesseract из dist");
        let base = image::open(manifest.join("tests/fixtures/engine/ocr_location.png"))
            .unwrap()
            .to_rgb8();
        let (w, h) = (base.width(), base.height());
        // Под названием — панель кнопок/иконок, как в Royal Quest: из-за неё
        // PSM 7 на всей области возвращает пусто (проверка OCR показывала
        // «локация: пусто», хотя область выделена правильно).
        let extra = 12u32;
        let mut img = RgbImage::from_pixel(w, h + extra, image::Rgb([26, 26, 26]));
        image::imageops::overlay(&mut img, &base, 0, 0);
        for x in (0..w).step_by(28) {
            for xx in x..(x + 20).min(w) {
                for yy in h + 3..h + 9 {
                    img.put_pixel(xx, yy, image::Rgb([200, 200, 200]));
                }
            }
        }
        assert_eq!(ocr.read_line(&img).as_deref(), Some("Пещеры голбинов"));
        assert_eq!(ocr.failures, 0);
        ocr.close();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Сквозная проверка распознавания ника через реальный Tesseract на
    /// синтетических фикстурах (шрифт/фон/линия рамки как у плашки ника).
    #[cfg(windows)]
    #[test]
    fn reads_character_with_real_tesseract() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dist = manifest.parent().unwrap().join("dist").join("LootTrackPortable");
        if !dist.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
            eprintln!("пропуск: нет Tesseract в {}", dist.display());
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "loottrack_ocr_nick_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let paths = Paths::new(&dist.to_string_lossy(), Some(&tmp.to_string_lossy()));
        let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &serde_json::json!("1"))
            .expect("OCR с Tesseract из dist");
        let fixture = |name: &str| {
            let path = manifest.join("tests/fixtures/character").join(name);
            image::open(&path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display())).to_rgb8()
        };
        let gaubica = fixture("nick_gaubica.png");
        let old = ocr.read_line(&gaubica);
        let new = ocr.read_character(&gaubica, &[]);
        eprintln!("гаубица: read_line={old:?}, read_character(без справочника)={new:?}");
        let dict = vec![
            "Гаубица".to_string(),
            "ActiveBaby".to_string(),
            "xX_Dark-777_Xx".to_string(),
        ];
        assert_eq!(ocr.read_character(&gaubica, &dict).as_deref(), Some("Гаубица"));
        let specials = fixture("nick_specials.png");
        eprintln!("specials: read_character={:?}", ocr.read_character(&specials, &dict));
        assert_eq!(ocr.read_character(&specials, &dict).as_deref(), Some("xX_Dark-777_Xx"));
        let latin = fixture("nick_latin.png");
        eprintln!("latin: read_character={:?}", ocr.read_character(&latin, &dict));
        assert_eq!(ocr.read_character(&latin, &dict).as_deref(), Some("ActiveBaby"));
        assert!(new.is_some(), "без справочника ник тоже должен читаться");
        ocr.close();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Сквозная проверка на реальных скриншотах пользователя через Tesseract:
    /// hOCR bbox строк + поиск иконок слотов. Пропускается, если рядом нет
    /// собранного Tesseract (dist/LootTrackPortable/Tesseract-OCR).
    #[cfg(windows)]
    #[test]
    fn reads_chat_slots_with_real_tesseract() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dist = manifest.parent().unwrap().join("dist").join("LootTrackPortable");
        if !dist.join("Tesseract-OCR").join("libtesseract-5.dll").is_file() {
            eprintln!("пропуск: нет Tesseract в {}", dist.display());
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "loottrack_ocr_slots_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let paths = Paths::new(&dist.to_string_lossy(), Some(&tmp.to_string_lossy()));
        let mut ocr = OcrEngine::new(&paths, "rus+eng", 2, &serde_json::json!("1"))
            .expect("OCR с Tesseract из dist");
        let fixture = |name: &str| {
            let path = manifest.join("tests/fixtures/slots").join(name);
            image::open(&path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display())).to_rgb8()
        };
        // 1) Полный кадр чата: одна слотовая строка — 1 слот (Боевой велингский термоблокатор).
        let lines1 = ocr.read_chat_lines_with_slots(&fixture("slots_chat_096dc818.png")).expect("OCR ok");
        let slot_lines: Vec<(&str, i64)> = lines1
            .iter()
            .filter(|(_, s, _)| *s > 0)
            .map(|(l, s, _)| (l.as_str(), *s))
            .collect();
        eprintln!("096dc818 строк={} слоты={:?}", lines1.len(), slot_lines);
        assert_eq!(slot_lines.len(), 1, "ровно одна слотовая строка: {:?}", slot_lines);
        assert_eq!(slot_lines[0].1, 1);
        assert!(slot_lines[0].0.to_lowercase().contains("предмет"));
        assert!(lines1.iter().all(|(_, _, unc)| !unc), "нет неуверенных совпадений");
        assert!(lines1.iter().filter(|(l, _, _)| l.to_lowercase().contains("термоблокатор")).all(|(_, s, _)| *s == 1),
            "иконка именно у термоблокатора: {lines1:?}");
        // 2) Фрагмент чата: 3 слота (Видящий истину), 1 слот (Силовая пластина), 0 (Мерцающий мох).
        let lines2 = ocr.read_chat_lines_with_slots(&fixture("slots_chat_4eac5cfc.png")).expect("OCR ok");
        let slot_lines2: Vec<(&str, i64)> = lines2
            .iter()
            .filter(|(_, s, _)| *s > 0)
            .map(|(l, s, _)| (l.as_str(), *s))
            .collect();
        eprintln!("4eac5cfc строк={} слоты={:?}", lines2.len(), slot_lines2);
        let mut counts: Vec<i64> = slot_lines2.iter().map(|(_, s)| *s).collect();
        counts.sort();
        assert_eq!(counts, vec![1, 3], "строки: {:?}", lines2);
        assert!(lines2.iter().all(|(_, _, unc)| !unc), "нет неуверенных: {:?}", lines2);
        let vidyashiy = lines2.iter().find(|(l, _, _)| l.to_lowercase().contains("видящий"));
        assert!(vidyashiy.map(|(_, s, _)| *s) == Some(3), "Видящий истину — 3 слота: {:?}", lines2);
        let plastina = lines2.iter().find(|(l, _, _)| l.to_lowercase().contains("пластина"));
        assert!(plastina.map(|(_, s, _)| *s) == Some(1), "Силовая пластина — 1 слот: {:?}", lines2);
        let moh = lines2.iter().find(|(l, _, _)| l.to_lowercase().contains("мох"));
        assert!(moh.map(|(_, s, _)| *s) == Some(0), "Мерцающий мох — 0 слотов: {:?}", lines2);
        ocr.close();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
