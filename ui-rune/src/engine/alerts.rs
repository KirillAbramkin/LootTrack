//! Пороги алертов: загрузка из настроек, поиск звуков (порт `alerts/tiers.py`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::store::{value_as_int, Settings};

pub const NO_SOUND: &str = "Без звука";
pub const ANIMATIONS: [&str; 7] = ["none", "sparks", "coins", "fireworks", "meteors", "lightning", "cards"];
pub const SOUND_FORMATS: [&str; 3] = [".mp3", ".wav", ".ogg"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertTier {
    pub threshold: i64,
    pub sound: String,
    pub animation: String,
}

impl AlertTier {
    pub fn has_sound(&self) -> bool {
        !self.sound.is_empty() && self.sound != NO_SOUND
    }

    pub fn has_animation(&self) -> bool {
        !self.animation.is_empty() && self.animation != "none"
    }
}

fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub struct AlertBook {
    pub tiers: Vec<AlertTier>,
    pub enabled: bool,
    pub sounds_dir: PathBuf,
}

impl AlertBook {
    pub fn from_settings(settings: &Settings, sounds_dir: PathBuf) -> Self {
        let mut book = Self { tiers: Vec::new(), enabled: true, sounds_dir };
        book.reload(settings);
        book
    }

    pub fn reload(&mut self, settings: &Settings) {
        let raw = settings.get("alerts.tiers").and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let mut tiers: Vec<AlertTier> = Vec::new();
        for entry in &raw {
            let Some(obj) = entry.as_object() else { continue };
            let threshold = match obj.get("threshold") {
                Some(v) => match value_as_int(v.clone()) {
                    Some(t) => t,
                    None => continue,
                },
                None => 0,
            };
            if threshold <= 0 {
                continue;
            }
            let sound = match obj.get("sound") {
                None | Some(Value::Null) => NO_SOUND.to_string(),
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            };
            let animation = match obj.get("animation") {
                None | Some(Value::Null) => "none".to_string(),
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            };
            tiers.push(AlertTier { threshold, sound, animation });
        }
        tiers.sort_by(|a, b| b.threshold.cmp(&a.threshold));
        self.tiers = tiers;
        self.enabled = truthy(settings.get("alerts.enabled").as_ref(), true);
        super::log_info("alerts.tiers", &format!("Порогов алертов: {}", self.tiers.len()));
    }

    pub fn check(&self, total: i64) -> Option<AlertTier> {
        if !self.enabled || total <= 0 {
            return None;
        }
        for tier in &self.tiers {
            if total >= tier.threshold {
                return Some(tier.clone());
            }
        }
        None
    }

    pub fn available_sounds(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.sounds_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if SOUND_FORMATS.iter().any(|ext| lower.ends_with(ext)) {
                    names.push(name);
                }
            }
        }
        names.sort();
        names
    }

    pub fn sound_path(&self, filename: &str) -> Option<PathBuf> {
        if filename.is_empty() || filename == NO_SOUND {
            return None;
        }
        let exact = self.sounds_dir.join(filename);
        if exact.is_file() {
            return Some(exact);
        }
        let stem = file_stem(filename);
        for ext in SOUND_FORMATS {
            let candidate = self.sounds_dir.join(format!("{}{}", stem, ext));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}

fn file_stem(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    match base.rfind('.') {
        Some(idx) if idx > 0 => base[..idx].to_string(),
        _ => base,
    }
}
