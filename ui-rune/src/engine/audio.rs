//! Звук: фоновый поток + MCI (winmm) для mp3/wav (порт `alerts/audio.py`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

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

fn worker(rx: mpsc::Receiver<AudioCmd>, volume: Arc<Mutex<f64>>) {
    while let Ok(cmd) = rx.recv() {
        match cmd {
            AudioCmd::Play(path) => {
                let vol = *volume.lock().unwrap();
                play_file(&path, vol);
            }
            AudioCmd::Stop => {
                mci_close();
            }
            AudioCmd::Quit => {
                mci_close();
                break;
            }
        }
        // Догоняем накопившиеся команды: новый звук заменяет предыдущий.
        while let Ok(next) = rx.try_recv() {
            match next {
                AudioCmd::Play(path) => {
                    let vol = *volume.lock().unwrap();
                    play_file(&path, vol);
                }
                AudioCmd::Stop => mci_close(),
                AudioCmd::Quit => {
                    mci_close();
                    return;
                }
            }
        }
    }
    mci_close();
}

#[cfg(windows)]
fn mci_send(command: &str) -> u32 {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
}

#[cfg(windows)]
fn mci_close() {
    let _ = mci_send("close lt_sound");
}

#[cfg(not(windows))]
fn mci_close() {}

#[cfg(windows)]
fn play_file(path: &Path, volume: f64) {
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
            return;
        }
    }
    let vol = (volume.clamp(0.0, 1.0) * 1000.0).round() as i64;
    let _ = mci_send(&format!("setaudio lt_sound volume to {}", vol));
    if mci_send("play lt_sound") != 0 {
        super::log_warn("alerts.audio", &format!("MCI: не удалось воспроизвести {}", path_text));
        mci_close();
    }
}

#[cfg(not(windows))]
fn play_file(path: &Path, _volume: f64) {
    super::log_warn("alerts.audio", &format!("Воспроизведение недоступно: {}", path.display()));
}
