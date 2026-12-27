//! Звук: фоновый поток + MCI (winmm) для mp3/wav (порт `alerts/audio.py`).
//! Звуки алертов играют строго по очереди (FIFO): следующий начинается после
//! окончания текущего; при переполнении очереди (20) новый звук перебивает текущий.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Максимум ожидающих звуков в очереди; следующий звук при переполнении
/// перебивает текущий (очередь очищается).
pub const MAX_AUDIO_QUEUE: usize = 20;

/// Очередь звуков: без схлопывания одинаковых подряд, с лимитом.
#[derive(Default)]
pub struct SoundQueue {
    pending: VecDeque<PathBuf>,
}

impl SoundQueue {
    /// Кладёт звук в очередь. `true` — очередь переполнена: вызывающий должен
    /// прервать текущий звук и запустить новый сразу (очередь очищена).
    pub fn push(&mut self, path: PathBuf) -> bool {
        if self.pending.len() >= MAX_AUDIO_QUEUE {
            self.pending.clear();
            return true;
        }
        self.pending.push_back(path);
        false
    }

    pub fn pop(&mut self) -> Option<PathBuf> {
        self.pending.pop_front()
    }

    pub fn clear(&mut self) {
        self.pending.clear();
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

pub trait AudioSink: Send {
    fn play(&self, path: Option<&Path>);
    fn set_volume(&self, volume: f64);
    fn stop(&self);
}

/// Заглушка для тестов/команд без звука.
#[derive(Clone)]
pub struct NullAudio {
    pub volume: Arc<Mutex<f64>>,
    pub played: Arc<Mutex<Vec<Option<String>>>>,
}

impl NullAudio {
    pub fn new(volume: f64) -> Self {
        Self { volume: Arc::new(Mutex::new(volume)), played: Arc::new(Mutex::new(Vec::new())) }
    }
}

impl AudioSink for NullAudio {
    fn play(&self, path: Option<&Path>) {
        let name = path.map(|p| {
            Some(p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string_lossy().to_string()))
        });
        self.played.lock().unwrap().push(name.flatten());
    }
    fn set_volume(&self, volume: f64) {
        *self.volume.lock().unwrap() = volume;
    }
    fn stop(&self) {}
}

enum AudioCmd {
    Play(PathBuf),
    Stop,
    Quit,
}

pub struct MciAudio {
    tx: Mutex<Sender<AudioCmd>>,
    volume: Arc<Mutex<f64>>,
    join: Mutex<Option<JoinHandle<()>>>,
    played_seen: Arc<AtomicU64>,
}

impl MciAudio {
    pub fn new(volume: f64) -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let vol = Arc::new(Mutex::new(volume.clamp(0.0, 1.0)));
        let vol2 = vol.clone();
        let played_seen = Arc::new(AtomicU64::new(0));
        let join = std::thread::Builder::new()
            .name("audio".to_string())
            .spawn(move || {
                worker(rx, vol2);
            })
            .ok();
        Self { tx: Mutex::new(tx), volume: vol, join: Mutex::new(join), played_seen }
    }
}

impl AudioSink for MciAudio {
    fn play(&self, path: Option<&Path>) {
        let Some(path) = path else { return };
        self.played_seen.fetch_add(1, Ordering::Relaxed);
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Play(path.to_path_buf()));
        }
    }

    fn set_volume(&self, volume: f64) {
        if let Ok(mut v) = self.volume.lock() {
            *v = volume.clamp(0.0, 1.0);
        }
    }

    fn stop(&self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Stop);
        }
    }
}

impl Drop for MciAudio {
    fn drop(&mut self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Quit);
        }
        if let Ok(mut join) = self.join.lock() {
            if let Some(handle) = join.take() {
                let _ = handle.join();
            }
        }
    }
}

/// Результат запуска файла: не запустился (битый/неподдерживаемый) или играет.
enum SoundStart {
    Failed,
    Playing(Option<u64>),
}

fn worker(rx: mpsc::Receiver<AudioCmd>, volume: Arc<Mutex<f64>>) {
    let mut queue = SoundQueue::default();
    // Текущий звук: (дедлайн по известной длительности, момент старта).
    let mut current: Option<(Option<Instant>, Instant)> = None;
    loop {
        // Если ничего не играет — берём следующий из очереди; битые файлы
        // (не запустились) пропускаем сразу, не занимая очередь ожиданием.
        while current.is_none() {
            let Some(next) = queue.pop() else { break };
            let vol = *volume.lock().unwrap();
            current = start_sound(&next, vol);
        }
        let timeout = if current.is_some() { Duration::from_millis(40) } else { Duration::from_secs(60) };
        match rx.recv_timeout(timeout) {
            Ok(AudioCmd::Play(path)) => {
                let vol = *volume.lock().unwrap();
                if current.is_none() {
                    current = start_sound(&path, vol);
                } else if queue.push(path.clone()) {
                    // Переполнение очереди: новый звук перебивает текущий.
                    current = start_sound(&path, vol);
                }
            }
            Ok(AudioCmd::Stop) => {
                queue.clear();
                mci_close();
                current = None;
            }
            Ok(AudioCmd::Quit) => {
                queue.clear();
                mci_close();
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                mci_close();
                break;
            }
        }
        if let Some((deadline, started)) = current {
            if sound_finished(deadline, started) {
                current = None;
            }
        }
    }
    mci_close();
}

/// Запускает звук и возвращает (дедлайн, старт) для ожидания окончания;
/// `None` — файл не запустился (сразу берём следующий из очереди).
fn start_sound(path: &Path, volume: f64) -> Option<(Option<Instant>, Instant)> {
    let started = Instant::now();
    match play_file(path, volume) {
        SoundStart::Failed => None,
        SoundStart::Playing(len_ms) => {
            let deadline = len_ms.map(|ms| started + Duration::from_millis(ms.max(1)));
            Some((deadline, started))
        }
    }
}

/// Звук доиграл? Если длительность известна — по таймеру; иначе опрашиваем MCI.
fn sound_finished(deadline: Option<Instant>, started: Instant) -> bool {
    if let Some(deadline) = deadline {
        return Instant::now() >= deadline;
    }
    #[cfg(not(windows))]
    {
        let _ = started;
        true
    }
    #[cfg(windows)]
    {
        let elapsed = started.elapsed();
        // Страховка от зависшего статуса: не ждём дольше двух минут.
        if elapsed > Duration::from_secs(120) {
            return true;
        }
        let mode = mci_mode();
        if mode.is_empty() {
            // MCI не отдал статус — не блокируем очередь дольше 5 секунд.
            return elapsed > Duration::from_secs(5);
        }
        elapsed > Duration::from_millis(150) && mode.starts_with("stopped")
    }
}

#[cfg(windows)]
fn mci_send(command: &str) -> u32 {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
}

#[cfg(windows)]
fn mci_query(command: &str) -> String {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 128];
    let code = unsafe {
        mciSendStringW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut())
    };
    if code != 0 {
        return String::new();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

#[cfg(windows)]
fn mci_length_ms() -> Option<u64> {
    mci_query("status lt_sound length").parse::<u64>().ok().filter(|&ms| ms > 0)
}

#[cfg(windows)]
fn mci_mode() -> String {
    mci_query("status lt_sound mode").to_lowercase()
}

#[cfg(windows)]
fn mci_close() {
    let _ = mci_send("close lt_sound");
}

#[cfg(not(windows))]
fn mci_close() {}

#[cfg(windows)]
fn play_file(path: &Path, volume: f64) -> SoundStart {
    mci_close();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let kind = if ext == "wav" { "waveaudio" } else { "mpegvideo" };
    let path_text = path.to_string_lossy().to_string();
    let open = format!("open \"{}\" type {} alias lt_sound", path_text, kind);
    if mci_send(&open) != 0 {
        // Некоторые форматы MCI открывает без явного типа.
        let open_auto = format!("open \"{}\" alias lt_sound", path_text);
        if mci_send(&open_auto) != 0 {
            super::log_warn("alerts.audio", &format!("MCI: не удалось открыть {}", path_text));
            return SoundStart::Failed;
        }
    }
    let vol = (volume.clamp(0.0, 1.0) * 1000.0).round() as i64;
    let _ = mci_send(&format!("setaudio lt_sound volume to {}", vol));
    if mci_send("play lt_sound") != 0 {
        super::log_warn("alerts.audio", &format!("MCI: не удалось воспроизвести {}", path_text));
        mci_close();
        return SoundStart::Failed;
    }
    SoundStart::Playing(mci_length_ms())
}

#[cfg(not(windows))]
fn play_file(path: &Path, _volume: f64) -> SoundStart {
    super::log_warn("alerts.audio", &format!("Воспроизведение недоступно: {}", path.display()));
    SoundStart::Playing(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_queue_keeps_order_duplicates_and_caps_at_20() {
        let mut q = SoundQueue::default();
        let a = PathBuf::from("a.mp3");
        let b = PathBuf::from("b.mp3");
        // Одинаковые подряд не схлопываются.
        assert!(!q.push(a.clone()));
        assert!(!q.push(a.clone()));
        assert!(!q.push(b.clone()));
        assert_eq!(q.len(), 3);
        assert_eq!(q.pop(), Some(a.clone()));
        assert_eq!(q.pop(), Some(a.clone()));
        assert_eq!(q.pop(), Some(b.clone()));
        assert!(q.is_empty());
        // Лимит 20: 21-й звук перебивает (очередь очищается).
        for i in 0..MAX_AUDIO_QUEUE {
            assert!(!q.push(PathBuf::from(format!("s{i}.mp3"))), "i={i}");
        }
        assert_eq!(q.len(), MAX_AUDIO_QUEUE);
        assert!(q.push(PathBuf::from("overflow.mp3")));
        assert!(q.is_empty(), "при переполнении очередь очищается");
        // После переполнения очередь снова работает.
        assert!(!q.push(PathBuf::from("next.mp3")));
        assert_eq!(q.pop(), Some(PathBuf::from("next.mp3")));
    }
}
