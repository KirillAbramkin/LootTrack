//! Звук: фоновый поток + MCI (winmm) для mp3/wav.
//!
//! Звуки пороговых алертов играют **параллельно** (без очереди): каждый звук
//! открывается под своим alias и сразу запускается; одновременно до
//! `MAX_PARALLEL_SOUNDS` игровых голосов, при переполнении останавливается самый
//! старый. Предпросмотр в настройках идёт отдельным каналом: новый предпросмотр
//! сразу обрывает предыдущий предпросмотр (игровые звуки не трогает).
//! Визуальные уведомления/анимации дропов остаются в FIFO-очереди в `hud.rs`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Максимум одновременно звучащих игровых звуков (при переполнении
/// останавливается самый старый игровой голос).
pub const MAX_PARALLEL_SOUNDS: usize = 8;

pub trait AudioSink: Send {
    fn play(&self, path: Option<&Path>);
    /// Предпросмотр в настройках: обрывает предыдущий предпросмотр и запускает
    /// новый сразу; `None` — остановить предпросмотр.
    fn play_preview(&self, path: Option<&Path>);
    fn set_volume(&self, volume: f64);
    fn stop(&self);
}

/// Заглушка для тестов/команд без звука.
#[derive(Clone)]
pub struct NullAudio {
    pub volume: Arc<Mutex<f64>>,
    pub played: Arc<Mutex<Vec<Option<String>>>>,
    pub previewed: Arc<Mutex<Vec<Option<String>>>>,
}

impl NullAudio {
    pub fn new(volume: f64) -> Self {
        Self {
            volume: Arc::new(Mutex::new(volume)),
            played: Arc::new(Mutex::new(Vec::new())),
            previewed: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn name(path: Option<&Path>) -> Option<String> {
        path.map(|p| {
            p.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string_lossy().to_string())
        })
    }
}

impl AudioSink for NullAudio {
    fn play(&self, path: Option<&Path>) {
        self.played.lock().unwrap().push(Self::name(path));
    }

    fn play_preview(&self, path: Option<&Path>) {
        // Предпросмотр — тоже реально запущенный звук: для parity-фикстуры
        // (общий журнал `played`, как в Python-движке) дублируем имя и туда.
        let name = Self::name(path);
        self.previewed.lock().unwrap().push(name.clone());
        self.played.lock().unwrap().push(name);
    }

    fn set_volume(&self, volume: f64) {
        *self.volume.lock().unwrap() = volume;
    }

    fn stop(&self) {}
}

enum AudioCmd {
    Play(PathBuf),
    Preview(Option<PathBuf>),
    Stop,
    Quit,
}

pub struct MciAudio {
    tx: Mutex<Sender<AudioCmd>>,
    volume: Arc<Mutex<f64>>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl MciAudio {
    pub fn new(volume: f64) -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let vol = Arc::new(Mutex::new(volume.clamp(0.0, 1.0)));
        let vol2 = vol.clone();
        let join = std::thread::Builder::new()
            .name("audio".to_string())
            .spawn(move || {
                worker(rx, vol2);
            })
            .ok();
        Self {
            tx: Mutex::new(tx),
            volume: vol,
            join: Mutex::new(join),
        }
    }
}

impl AudioSink for MciAudio {
    fn play(&self, path: Option<&Path>) {
        let Some(path) = path else { return };
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Play(path.to_path_buf()));
        }
    }

    fn play_preview(&self, path: Option<&Path>) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(AudioCmd::Preview(path.map(|p| p.to_path_buf())));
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

/// Один одновременно звучащий голос MCI.
struct Voice {
    alias: String,
    preview: bool,
    deadline: Option<Instant>,
    started: Instant,
}

/// Результат запуска файла: не запустился (битый/неподдерживаемый) или играет.
enum SoundStart {
    Failed,
    Playing(Option<u64>),
}

fn close_voices(voices: &mut Vec<Voice>, preview_only: bool) {
    if preview_only {
        let mut i = 0;
        while i < voices.len() {
            if voices[i].preview {
                mci_close(&voices[i].alias);
                voices.remove(i);
            } else {
                i += 1;
            }
        }
    } else {
        for voice in voices.iter() {
            mci_close(&voice.alias);
        }
        voices.clear();
    }
}

fn worker(rx: mpsc::Receiver<AudioCmd>, volume: Arc<Mutex<f64>>) {
    let mut voices: Vec<Voice> = Vec::new();
    let mut next_alias: u64 = 0;
    loop {
        // Закрываем доигравшие голоса (по длительности или статусу MCI).
        let mut i = 0;
        while i < voices.len() {
            if sound_finished(voices[i].deadline, voices[i].started, &voices[i].alias) {
                mci_close(&voices[i].alias);
                voices.remove(i);
            } else {
                i += 1;
            }
        }
        let timeout = if voices.is_empty() {
            Duration::from_secs(60)
        } else {
            Duration::from_millis(40)
        };
        match rx.recv_timeout(timeout) {
            Ok(AudioCmd::Play(path)) => {
                // Ограничиваем только игровые голоса: при переполнении
                // останавливаем самый старый игровой звук.
                while voices.iter().filter(|v| !v.preview).count() >= MAX_PARALLEL_SOUNDS {
                    let Some(pos) = voices.iter().position(|v| !v.preview) else {
                        break;
                    };
                    mci_close(&voices[pos].alias);
                    voices.remove(pos);
                }
                let vol = *volume.lock().unwrap();
                next_alias += 1;
                let alias = format!("lt_snd_{next_alias}");
                if let Some(voice) = start_voice(&path, vol, &alias, false) {
                    voices.push(voice);
                }
            }
            Ok(AudioCmd::Preview(path)) => {
                // Предпросмотр: обрываем предыдущий предпросмотр и запускаем новый.
                close_voices(&mut voices, true);
                if let Some(path) = path {
                    let vol = *volume.lock().unwrap();
                    next_alias += 1;
                    let alias = format!("lt_snd_{next_alias}");
                    if let Some(voice) = start_voice(&path, vol, &alias, true) {
                        voices.push(voice);
                    }
                }
            }
            Ok(AudioCmd::Stop) => {
                close_voices(&mut voices, false);
            }
            Ok(AudioCmd::Quit) => {
                close_voices(&mut voices, false);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                close_voices(&mut voices, false);
                break;
            }
        }
    }
}

fn start_voice(path: &Path, volume: f64, alias: &str, preview: bool) -> Option<Voice> {
    let started = Instant::now();
    match play_file(path, volume, alias) {
        SoundStart::Failed => None,
        SoundStart::Playing(len_ms) => {
            let deadline = len_ms.map(|ms| started + Duration::from_millis(ms.max(1)));
            Some(Voice {
                alias: alias.to_string(),
                preview,
                deadline,
                started,
            })
        }
    }
}

/// Голос доиграл? Если длительность известна — по таймеру; иначе опрашиваем MCI.
fn sound_finished(deadline: Option<Instant>, started: Instant, alias: &str) -> bool {
    if let Some(deadline) = deadline {
        return Instant::now() >= deadline;
    }
    #[cfg(not(windows))]
    {
        let _ = (started, alias);
        true
    }
    #[cfg(windows)]
    {
        let elapsed = started.elapsed();
        // Страховка от зависшего статуса: не ждём дольше двух минут.
        if elapsed > Duration::from_secs(120) {
            return true;
        }
        let mode = mci_mode(alias);
        if mode.is_empty() {
            // MCI не отдал статус — не держим голос дольше 5 секунд.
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
        mciSendStringW(
            wide.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null_mut(),
        )
    };
    if code != 0 {
        return String::new();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

#[cfg(windows)]
fn mci_length_ms(alias: &str) -> Option<u64> {
    mci_query(&format!("status {alias} length"))
        .parse::<u64>()
        .ok()
        .filter(|&ms| ms > 0)
}

#[cfg(windows)]
fn mci_mode(alias: &str) -> String {
    mci_query(&format!("status {alias} mode")).to_lowercase()
}

#[cfg(windows)]
fn mci_close(alias: &str) {
    let _ = mci_send(&format!("close {alias}"));
}

#[cfg(not(windows))]
fn mci_close(_alias: &str) {}

#[cfg(windows)]
fn play_file(path: &Path, volume: f64, alias: &str) -> SoundStart {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = if ext == "wav" { "waveaudio" } else { "mpegvideo" };
    let path_text = path.to_string_lossy().to_string();
    let open = format!("open \"{}\" type {} alias {}", path_text, kind, alias);
    if mci_send(&open) != 0 {
        // Некоторые форматы MCI открывает без явного типа.
        let open_auto = format!("open \"{}\" alias {}", path_text, alias);
        if mci_send(&open_auto) != 0 {
            super::log_warn(
                "alerts.audio",
                &format!("MCI: не удалось открыть {}", path_text),
            );
            return SoundStart::Failed;
        }
    }
    let vol = (volume.clamp(0.0, 1.0) * 1000.0).round() as i64;
    let _ = mci_send(&format!("setaudio {} volume to {}", alias, vol));
    if mci_send(&format!("play {}", alias)) != 0 {
        super::log_warn(
            "alerts.audio",
            &format!("MCI: не удалось воспроизвести {}", path_text),
        );
        mci_close(alias);
        return SoundStart::Failed;
    }
    SoundStart::Playing(mci_length_ms(alias))
}

#[cfg(not(windows))]
fn play_file(path: &Path, _volume: f64, _alias: &str) -> SoundStart {
    super::log_warn(
        "alerts.audio",
        &format!("Воспроизведение недоступно: {}", path.display()),
    );
    SoundStart::Playing(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_parallel_sounds_is_eight() {
        assert_eq!(MAX_PARALLEL_SOUNDS, 8);
    }

    #[test]
    fn null_audio_tracks_play_and_preview() {
        let audio = NullAudio::new(0.8);
        audio.play(Some(Path::new("a.mp3")));
        audio.play_preview(Some(Path::new("b.mp3")));
        audio.play_preview(Some(Path::new("c.mp3")));
        audio.play_preview(None);
        audio.play(Some(Path::new("d.mp3")));
        // `played` — общий журнал запущенных звуков (parity-фикстура),
        // `previewed` — только канал предпросмотра.
        assert_eq!(
            *audio.played.lock().unwrap(),
            vec![
                Some("a.mp3".to_string()),
                Some("b.mp3".to_string()),
                Some("c.mp3".to_string()),
                None,
                Some("d.mp3".to_string())
            ]
        );
        assert_eq!(
            *audio.previewed.lock().unwrap(),
            vec![
                Some("b.mp3".to_string()),
                Some("c.mp3".to_string()),
                None
            ]
        );
        audio.set_volume(0.5);
        assert!((*audio.volume.lock().unwrap() - 0.5).abs() < 1e-9);
    }
}
