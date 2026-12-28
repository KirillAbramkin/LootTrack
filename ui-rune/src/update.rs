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
    s.panel.settings_tab = crate::panel::SettingsTab::Basic;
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
    if s.stats.location_pending {
        // Не перезапускаем приложение с неподтверждённой локацией: иначе сессия
        // не сохранится. Сначала просим выбрать локацию, затем продолжаем установку.
        s.update.prompt_open = true;
        crate::panel::open_clarify(s, crate::panel::ClarifyAction::InstallUpdate);
        return;
    }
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
