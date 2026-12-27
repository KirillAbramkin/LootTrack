//! Профили серверов: реестр `profiles.json`, пути баз и сессий профилей.
//!
//! Базовый профиль (`base`, по умолчанию «Феникс») хранит данные в корне
//! `data_dir` (`loottrack.db`, `sessions/`) — существующие данные пользователя
//! не переносятся. Новые профили живут в `data_dir/profiles/<id>/`
//! (`loottrack.db`, `sessions/`). Реестр — `data_dir/profiles.json`:
//! `{ "active": "<id>", "profiles": [ { "id", "name", "created_at" } ] }`.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde_json::{json, Value};

use super::store::write_json;

pub const BASE_PROFILE_ID: &str = "base";
pub const BASE_PROFILE_NAME: &str = "Феникс";
pub const MAX_PROFILE_NAME: usize = 40;
const PROFILES_FILE: &str = "profiles.json";
const PROFILES_DIR: &str = "profiles";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

impl Profile {
    pub fn is_base(&self) -> bool {
        self.id == BASE_PROFILE_ID
    }

    pub fn to_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "created_at": self.created_at })
    }
}

#[derive(Clone, Debug)]
pub struct ProfileRegistry {
    pub data_dir: PathBuf,
    pub active: String,
    pub profiles: Vec<Profile>,
}

fn now_iso() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Допустимый id профиля: латиница/цифры/`_`/`-` (используется как имя папки).
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Проверка и нормализация имени профиля (без учёта регистра среди других).
pub fn validate_profile_name(name: &str, profiles: &[Profile], except_id: Option<&str>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("имя профиля не может быть пустым".to_string());
    }
    if name.chars().count() > MAX_PROFILE_NAME {
        return Err(format!("имя профиля длиннее {} символов", MAX_PROFILE_NAME));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("имя профиля содержит недопустимые символы".to_string());
    }
    // Сравнение без учёта регистра (Unicode, а не только ASCII — имена кириллицей).
    let lower = name.to_lowercase();
    if profiles
        .iter()
        .any(|p| Some(p.id.as_str()) != except_id && p.name.to_lowercase() == lower)
    {
        return Err(format!("профиль с именем «{}» уже есть", name));
    }
    Ok(name.to_string())
}

impl ProfileRegistry {
    /// Загружает реестр; при отсутствии/повреждении создаёт базовый профиль
    /// «Феникс» (файл на диск запишется при первом сохранении/ensure_file).
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(PROFILES_FILE);
        let raw = fs::read(&path).ok().and_then(|bytes| {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            serde_json::from_slice::<Value>(bytes).ok()
        });
        let mut profiles: Vec<Profile> = Vec::new();
        let mut active = String::new();
        if let Some(obj) = raw.as_ref().and_then(Value::as_object) {
            if let Some(a) = obj.get("active").and_then(Value::as_str) {
                active = a.to_string();
            }
            if let Some(arr) = obj.get("profiles").and_then(Value::as_array) {
                for item in arr {
                    let id = item.get("id").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    if !valid_id(&id) || name.is_empty() || name.chars().count() > MAX_PROFILE_NAME {
                        continue;
                    }
                    let lower = name.to_lowercase();
                    if profiles.iter().any(|p| p.id == id || p.name.to_lowercase() == lower) {
                        continue;
                    }
                    let created_at = item.get("created_at").and_then(Value::as_str).unwrap_or("").to_string();
                    profiles.push(Profile { id, name, created_at });
                }
            }
        }
        if !profiles.iter().any(|p| p.is_base()) {
            profiles.insert(
                0,
                Profile {
                    id: BASE_PROFILE_ID.to_string(),
                    name: BASE_PROFILE_NAME.to_string(),
                    created_at: now_iso(),
                },
            );
        }
        if active.is_empty() || !profiles.iter().any(|p| p.id == active) {
            active = BASE_PROFILE_ID.to_string();
        }
        Self { data_dir: data_dir.to_path_buf(), active, profiles }
    }

    pub fn file(&self) -> PathBuf {
        self.data_dir.join(PROFILES_FILE)
    }

    /// Создаёт `profiles.json` с базовым профилем, если файла ещё нет.
    pub fn ensure_file(&self) -> bool {
        if self.file().is_file() {
            return false;
        }
        self.save()
    }

    pub fn save(&self) -> bool {
        let value = json!({
            "active": self.active,
            "profiles": self.profiles.iter().map(Profile::to_json).collect::<Vec<_>>(),
        });
        write_json(&self.file(), &value)
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn active_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active)
            .or_else(|| self.profiles.first())
            .expect("в реестре всегда есть базовый профиль")
    }

    /// Папка данных профиля: для базового — корень data_dir, для остальных —
    /// `data_dir/profiles/<id>`.
    pub fn profile_dir(&self, id: &str) -> PathBuf {
        if id == BASE_PROFILE_ID {
            self.data_dir.clone()
        } else {
            self.data_dir.join(PROFILES_DIR).join(id)
        }
    }

    pub fn db_path(&self, id: &str) -> PathBuf {
        if id == BASE_PROFILE_ID {
            self.data_dir.join("loottrack.db")
        } else {
            self.profile_dir(id).join("loottrack.db")
        }
    }

    pub fn sessions_dir(&self, id: &str) -> PathBuf {
        if id == BASE_PROFILE_ID {
            self.data_dir.join("sessions")
        } else {
            self.profile_dir(id).join("sessions")
        }
    }

    fn new_id(&self) -> String {
        let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let mut index = 1usize;
        loop {
            let id = if index == 1 { format!("p{}", stamp) } else { format!("p{}_{}", stamp, index) };
            let dir = self.data_dir.join(PROFILES_DIR).join(&id);
            if !self.profiles.iter().any(|p| p.id == id) && !dir.exists() {
                return id;
            }
            index += 1;
        }
    }

    /// Добавляет профиль в реестр (без создания БД — это делает движок).
    pub fn create(&mut self, name: &str) -> Result<Profile, String> {
        let name = validate_profile_name(name, &self.profiles, None)?;
        let profile = Profile { id: self.new_id(), name, created_at: now_iso() };
        self.profiles.push(profile.clone());
        self.save();
        Ok(profile)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<Profile, String> {
        let name = validate_profile_name(name, &self.profiles, Some(id))?;
        let Some(profile) = self.profiles.iter_mut().find(|p| p.id == id) else {
            return Err(format!("профиль «{}» не найден", id));
        };
        profile.name = name;
        let out = profile.clone();
        self.save();
        Ok(out)
    }

    /// Удаляет профиль и его папку. Базовый и активный профили удалять нельзя.
    pub fn remove(&mut self, id: &str) -> Result<Profile, String> {
        if id == BASE_PROFILE_ID {
            return Err("базовый профиль удалить нельзя".to_string());
        }
        if id == self.active {
            return Err("нельзя удалить активный профиль — сначала переключитесь на другой".to_string());
        }
        let Some(profile) = self.profile(id).cloned() else {
            return Err(format!("профиль «{}» не найден", id));
        };
        let dir = self.profile_dir(id);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("не удалось удалить папку профиля: {}", e))?;
        }
        self.profiles.retain(|p| p.id != id);
        self.save();
        Ok(profile)
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), String> {
        if self.profile(id).is_none() {
            return Err(format!("профиль «{}» не найден", id));
        }
        self.active = id.to_string();
        self.save();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loottrack-profiles-{}-{}-{}",
            name,
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_registry_has_base_phoenix_and_saves_file() {
        let dir = temp_dir("default");
        let reg = ProfileRegistry::load(&dir);
        assert_eq!(reg.active, "base");
        assert_eq!(reg.profiles.len(), 1);
        assert_eq!(reg.profiles[0].name, "Феникс");
        assert!(reg.profiles[0].is_base());
        assert!(!reg.file().exists());
        assert!(reg.ensure_file());
        assert!(reg.file().is_file());
        let again = ProfileRegistry::load(&dir);
        assert_eq!(again.profiles[0].name, "Феникс");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_profile_paths_stay_in_root_and_new_profiles_use_subdir() {
        let dir = temp_dir("paths");
        let mut reg = ProfileRegistry::load(&dir);
        assert_eq!(reg.db_path("base"), dir.join("loottrack.db"));
        assert_eq!(reg.sessions_dir("base"), dir.join("sessions"));
        let p = reg.create("Gelius").unwrap();
        assert!(p.id.starts_with('p'));
        assert_eq!(reg.db_path(&p.id), dir.join("profiles").join(&p.id).join("loottrack.db"));
        assert_eq!(reg.sessions_dir(&p.id), dir.join("profiles").join(&p.id).join("sessions"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_validates_names_and_uniqueness_case_insensitive() {
        let dir = temp_dir("names");
        let mut reg = ProfileRegistry::load(&dir);
        assert!(reg.create("  ").is_err());
        assert!(reg.create(&"x".repeat(MAX_PROFILE_NAME + 1)).is_err());
        assert!(reg.create("феникс").is_err(), "базовый Феникс уже есть (без учёта регистра)");
        let gel = reg.create(" Gelius ").unwrap();
        assert_eq!(gel.name, "Gelius");
        assert!(reg.create("gelius").is_err());
        assert!(reg.rename(&gel.id, "ФЕНИКС").is_err());
        assert!(reg.rename("nope", "X").is_err());
        assert!(reg.rename(BASE_PROFILE_ID, "Lumia").is_ok());
        assert!(reg.rename(BASE_PROFILE_ID, "Lumia").is_ok(), "переименование в то же имя");
        let reloaded = ProfileRegistry::load(&dir);
        assert_eq!(reloaded.profile("base").unwrap().name, "Lumia");
        assert_eq!(reloaded.active, "base");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_forbids_base_and_active_and_deletes_folder() {
        let dir = temp_dir("remove");
        let mut reg = ProfileRegistry::load(&dir);
        let gel = reg.create("Gelius").unwrap();
        let dir_path = reg.profile_dir(&gel.id);
        fs::create_dir_all(&dir_path).unwrap();
        fs::write(dir_path.join("loottrack.db"), b"x").unwrap();
        assert!(reg.remove(BASE_PROFILE_ID).unwrap_err().contains("базовый"));
        reg.set_active(&gel.id).unwrap();
        assert!(reg.remove(&gel.id).unwrap_err().contains("активный"));
        reg.set_active("base").unwrap();
        let removed = reg.remove(&gel.id).unwrap();
        assert_eq!(removed.name, "Gelius");
        assert!(!dir_path.exists());
        assert!(reg.profile(&gel.id).is_none());
        assert!(reg.remove("nope").is_err());
        assert!(reg.set_active("nope").is_err());
        let reloaded = ProfileRegistry::load(&dir);
        assert_eq!(reloaded.profiles.len(), 1);
        assert_eq!(reloaded.active, "base");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_file_falls_back_to_base_without_panicking() {
        let dir = temp_dir("broken");
        fs::write(dir.join(PROFILES_FILE), b"{not json").unwrap();
        let reg = ProfileRegistry::load(&dir);
        assert_eq!(reg.active, "base");
        assert_eq!(reg.profiles.len(), 1);
        assert_eq!(reg.profiles[0].name, "Феникс");
        let _ = fs::remove_dir_all(&dir);
    }
}
