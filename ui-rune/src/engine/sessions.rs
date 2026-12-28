//! Журнал сессий: SQLite (основной путь) или JSON-файлы (порт `data/sessions.py`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Local;
use serde_json::{json, Value};

use super::parser::StatsSnapshot;
use super::store::{
    facts_from_payload, now_history_date, now_iso_seconds, payload_is_empty, read_json, read_json_opt,
    session_entry_is_empty, write_json, Database, LocationFact, SessionRecord, UnknownHistoryRow,
};

const MAX_EVENT_LOG: usize = 800;

pub struct SessionStore {
    pub db: Option<Arc<Mutex<Database>>>,
    pub dir: PathBuf,
    current_file: String,
    history: Vec<Value>,
    /// Профиль сервера, к которому относится сессия (метка `profile` в payload).
    profile_id: String,
    profile_name: String,
}

impl SessionStore {
    pub fn new(dir: PathBuf, db: Option<Arc<Mutex<Database>>>) -> Self {
        let _ = fs::create_dir_all(&dir);
        let current = Self::make_file_in(&dir, None);
        let history = if db.is_some() {
            Vec::new()
        } else {
            read_json(&dir.join("history.json"), json!([]))
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        super::log_info("data.sessions", &format!("Файл сессии: {}", current));
        Self {
            db,
            dir,
            current_file: current,
            history,
            profile_id: String::new(),
            profile_name: String::new(),
        }
    }

    /// Задаёт профиль, которым помечаются сохраняемые сессии.
    pub fn set_profile(&mut self, id: &str, name: &str) {
        self.profile_id = id.to_string();
        self.profile_name = name.to_string();
    }

    fn stamp_profile(&self, obj: &mut serde_json::Map<String, Value>) {
        if !self.profile_name.is_empty() {
            obj.insert("profile".to_string(), json!(self.profile_name));
        }
        if !self.profile_id.is_empty() {
            obj.insert("profile_id".to_string(), json!(self.profile_id));
        }
    }

    fn make_file_in(dir: &Path, exclude: Option<&str>) -> String {
        let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let mut name = format!("session_{}.json", stamp);
        let mut index = 1;
        while dir.join(&name).exists() || exclude.map(|e| e == name).unwrap_or(false) {
            name = format!("session_{}_{}.json", stamp, index);
            index += 1;
        }
        name
    }

    pub fn current_file(&self) -> &str {
        &self.current_file
    }

    pub fn current_path(&self) -> PathBuf {
        self.dir.join(&self.current_file)
    }

    pub fn rotate(&mut self) -> String {
        let previous = self.current_file.clone();
        self.current_file = Self::make_file_in(&self.dir, Some(&previous));
        super::log_info("data.sessions", &format!("Новая сессия: {}", self.current_file));
        self.current_file.clone()
    }

    fn build_payload(&self, snapshot: &StatsSnapshot, event_log: &[Value]) -> Result<Value, String> {
        let mut payload = snapshot.to_dict();
        let obj = payload.as_object_mut().ok_or_else(|| "snapshot не объект".to_string())?;
        obj.insert("saved_at".to_string(), json!(now_iso_seconds()));
        let mut events: Vec<Value> = event_log.to_vec();
        if events.len() > MAX_EVENT_LOG {
            events = events[events.len() - MAX_EVENT_LOG..].to_vec();
        }
        obj.insert("event_log".to_string(), Value::Array(events));
        self.stamp_profile(obj);
        Ok(payload)
    }

    /// Полный (неусечённый) снимок для фактов v2: обрезка event_log до 800
    /// событий не должна влиять на аналитику.
    fn build_facts_payload(&self, snapshot: &StatsSnapshot, event_log: &[Value]) -> Result<Value, String> {
        let mut payload = snapshot.to_dict();
        let obj = payload.as_object_mut().ok_or_else(|| "snapshot не объект".to_string())?;
        obj.insert("saved_at".to_string(), json!(now_iso_seconds()));
        obj.insert("event_log".to_string(), Value::Array(event_log.to_vec()));
        self.stamp_profile(obj);
        Ok(payload)
    }

    fn persist(&mut self, payload: &Value, facts_payload: Option<&Value>) -> Result<(), String> {
        if let Some(db) = &self.db {
            let facts = facts_from_payload(facts_payload.unwrap_or(payload));
            db.lock().unwrap().save_session_facts(&self.current_file, payload, &facts)?;
        } else {
            let path = self.current_path();
            write_json(&path, payload);
            self.update_history(payload);
        }
        Ok(())
    }

    pub fn save(&mut self, snapshot: &StatsSnapshot, event_log: &[Value]) -> Result<PathBuf, String> {
        let facts_payload = self.build_facts_payload(snapshot, event_log)?;
        let payload = self.build_payload(snapshot, event_log)?;
        self.persist(&payload, Some(&facts_payload))?;
        self.remember_locations(&payload);
        Ok(self.current_path())
    }

    /// Сохраняет сессию, только если в ней есть данные; пустую пропускает.
    pub fn save_nonempty(
        &mut self,
        snapshot: &StatsSnapshot,
        event_log: &[Value],
    ) -> Result<Option<PathBuf>, String> {
        let payload = self.build_payload(snapshot, event_log)?;
        if payload_is_empty(&payload) {
            return Ok(None);
        }
        let facts_payload = self.build_facts_payload(snapshot, event_log)?;
        self.persist(&payload, Some(&facts_payload))?;
        self.remember_locations(&payload);
        Ok(Some(self.current_path()))
    }

    fn update_history(&mut self, payload: &Value) {
        let location = payload.get("location").and_then(Value::as_str).unwrap_or("Неизвестно").to_string();
        let character = payload
            .get("character")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Неизвестно")
            .to_string();
        let locations: Vec<String> = payload
            .get("location_stats")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(|s| s.get("location").and_then(Value::as_str).map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let entry = json!({
            "file": self.current_file,
            "date": now_history_date(),
            "duration_seconds": payload.get("elapsed_seconds").cloned().unwrap_or(json!(0)),
            "gold_picked": payload.get("gold_picked").cloned().unwrap_or(json!(0)),
            "items_value": payload.get("items_value").cloned().unwrap_or(json!(0)),
            "total": payload.get("total").cloned().unwrap_or(json!(0)),
            "per_hour": payload.get("per_hour").cloned().unwrap_or(json!(0)),
            "items_count": payload.get("items_count").cloned().unwrap_or(json!(0)),
            "unknown_items": payload.get("unknown_items").cloned().unwrap_or(json!(0)),
            "location": location,
            "locations": locations,
        });
        let mut entry = entry;
        if character != "Неизвестно" {
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("character".to_string(), json!(character));
            }
        }
        if let Some(pos) = self.history.iter().position(|e| e.get("file").and_then(Value::as_str) == Some(self.current_file.as_str())) {
            self.history[pos] = entry;
        } else {
            self.history.push(entry);
        }
        let keep = if self.history.len() > 500 { self.history.len() - 500 } else { 0 };
        let tail: Vec<Value> = self.history[keep..].to_vec();
        write_json(&self.dir.join("history.json"), &Value::Array(tail));
    }

    pub fn history(&self, limit: i64) -> Vec<Value> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().history(limit);
        }
        let limit = limit.max(1) as usize;
        let mut out = Vec::new();
        for entry in self.history.iter().rev() {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            out.push(entry.clone());
            if out.len() >= limit {
                break;
            }
        }
        out
    }

    /// Пустая ли запись JSON-истории: смотрим payload-файл, иначе сводные поля.
    fn json_entry_is_empty(&self, entry: &Value) -> bool {
        let payload = entry
            .get("file")
            .and_then(Value::as_str)
            .and_then(|name| self.load_session(name));
        session_entry_is_empty(entry, payload.as_ref())
    }

    pub fn best(&self) -> Option<Value> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().best();
        }
        let mut best: Option<&Value> = None;
        for entry in &self.history {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            let ph = entry.get("per_hour").and_then(Value::as_i64).unwrap_or(0);
            let best_ph = best.and_then(|b| b.get("per_hour")).and_then(Value::as_i64).unwrap_or(i64::MIN);
            if best.is_none() || ph > best_ph {
                best = Some(entry);
            }
        }
        best.cloned()
    }

    pub fn analytics_rows(&self, limit: i64) -> Vec<(Value, Option<Value>)> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().analytics_rows(limit);
        }
        let mut rows = Vec::new();
        for entry in self.history(limit) {
            let name = entry.get("file").and_then(Value::as_str).unwrap_or("").to_string();
            let payload = if name.is_empty() { None } else { self.load_session(&name) };
            rows.push((entry, payload));
        }
        rows
    }

    /// Все непустые сохранённые сессии с фактами v2 (без текущей сессии).
    pub fn analytics_sessions(&self) -> Vec<SessionRecord> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().analytics_sessions_excluding(Some(&self.current_file));
        }
        let mut out = Vec::new();
        for entry in self.history.iter().rev() {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            let file = entry.get("file").and_then(Value::as_str).unwrap_or("").to_string();
            if file == self.current_file {
                continue;
            }
            let payload = if file.is_empty() { None } else { self.load_session(&file) };
            let num = |key: &str| entry.get(key).and_then(Value::as_i64).unwrap_or(0);
            let location = entry
                .get("location")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("Неизвестно")
                .to_string();
            let character = entry
                .get("character")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "Неизвестно")
                .or_else(|| {
                    payload
                        .as_ref()
                        .and_then(|p| p.get("character"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && *s != "Неизвестно")
                })
                .unwrap_or("Неизвестно")
                .to_string();
            let mut record = SessionRecord {
                file,
                date: entry.get("date").and_then(Value::as_str).unwrap_or("").to_string(),
                duration: num("duration_seconds"),
                gold: num("gold_picked"),
                items_value: num("items_value"),
                total: num("total"),
                per_hour: num("per_hour"),
                items_count: num("items_count"),
                unknown_items: num("unknown_items"),
                unknown_count: 0,
                exp: 0,
                exp_per_hour: 0,
                kills_total: 0,
                location: location.clone(),
                character,
                items: Vec::new(),
                kills: Vec::new(),
                locations: Vec::new(),
            };
            match payload {
                Some(payload) => {
                    let facts = facts_from_payload(&payload);
                    record.items = facts.items;
                    record.kills = facts.kills;
                    record.locations = facts.locations;
                    record.exp = payload.get("exp").and_then(Value::as_i64).unwrap_or(0).max(0);
                    record.exp_per_hour = payload.get("exp_per_hour").and_then(Value::as_i64).unwrap_or(0);
                    record.kills_total = payload
                        .get("kills")
                        .and_then(Value::as_object)
                        .map(|m| m.values().map(|v| v.as_i64().unwrap_or(0).max(0)).sum())
                        .unwrap_or(0);
                    record.unknown_count = payload
                        .get("unknown")
                        .and_then(Value::as_object)
                        .map(|m| m.values().map(|v| v.as_i64().unwrap_or(0).max(0)).sum())
                        .unwrap_or(0);
                }
                None => {
                    record.locations.push(LocationFact {
                        location: location.clone(),
                        seconds: record.duration,
                        gold: 0,
                        items_value: 0,
                        total: record.total,
                        exp: 0,
                        kills_total: 0,
                    });
                }
            }
            out.push(record);
        }
        out
    }

    /// История неизвестных по сохранённым сессиям (без текущей сессии).
    pub fn unknown_history(&self) -> Vec<UnknownHistoryRow> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().unknown_history(Some(&self.current_file));
        }
        let mut map: std::collections::HashMap<String, UnknownHistoryRow> = std::collections::HashMap::new();
        for entry in self.history.iter().rev() {
            if self.json_entry_is_empty(entry) {
                continue;
            }
            let file = entry.get("file").and_then(Value::as_str).unwrap_or("");
            if file == self.current_file {
                continue;
            }
            let Some(payload) = (if file.is_empty() { None } else { self.load_session(file) }) else {
                continue;
            };
            let date = entry.get("date").and_then(Value::as_str).unwrap_or("").to_string();
            let facts = facts_from_payload(&payload);
            for unknown in facts.unknowns {
                let row = map.entry(unknown.name.clone()).or_insert_with(|| UnknownHistoryRow {
                    name: unknown.name,
                    qty: 0,
                    last_date: String::new(),
                    sessions: 0,
                });
                row.qty += unknown.qty;
                row.sessions += 1;
                if date > row.last_date {
                    row.last_date = date.clone();
                }
            }
        }
        let mut out: Vec<UnknownHistoryRow> = map.into_values().collect();
        out.sort_by(|a, b| {
            b.qty
                .cmp(&a.qty)
                .then(b.last_date.cmp(&a.last_date))
                .then(a.name.cmp(&b.name))
        });
        out
    }

    /// Полная очистка неизвестных: история и упоминания в сохранённых сессиях.
    /// Возвращает число удалённых записей истории (в БД — строк session_unknowns).
    pub fn clear_unknown_history(&mut self) -> Result<i64, String> {
        if let Some(db) = &self.db {
            let mut guard = db.lock().map_err(|e| format!("БД недоступна: {}", e))?;
            return guard.clear_unknown_history().map_err(|e| e.to_string());
        }
        let mut removed = 0i64;
        let mut cleaned: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        let mut files: Vec<String> = self
            .history
            .iter()
            .filter_map(|e| e.get("file").and_then(Value::as_str).map(str::to_string))
            .collect();
        if let Ok(rd) = fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                // Экспортные копии (`*_export.json`, `*_export_1.json`, …) не трогаем.
                if name.starts_with("session_")
                    && name.ends_with(".json")
                    && !name.contains("_export")
                    && !files.contains(&name)
                {
                    files.push(name);
                }
            }
        }
        for name in files {
            let path = self.dir.join(&name);
            let Some(mut payload) = read_json_opt(&path) else { continue };
            let Some(obj) = payload.as_object_mut() else { continue };
            let names: i64 = obj
                .get("unknown")
                .and_then(Value::as_object)
                .map(|m| m.values().filter_map(Value::as_i64).filter(|v| *v > 0).count() as i64)
                .unwrap_or(0);
            let had_events = obj
                .get("event_log")
                .and_then(Value::as_array)
                .map(|a| a.iter().any(|e| e.get("type").and_then(Value::as_str) == Some("item_unknown")))
                .unwrap_or(false);
            let nonzero = obj.get("unknown_count").and_then(Value::as_i64).unwrap_or(0) != 0
                || obj.get("unknown_items").and_then(Value::as_i64).unwrap_or(0) != 0;
            if names == 0 && !had_events && !nonzero {
                continue;
            }
            removed += names;
            let known_qty: i64 = match obj.get("items").and_then(Value::as_object) {
                Some(items) => items.values().map(|v| v.as_i64().unwrap_or(0).max(0)).sum(),
                None => {
                    let total = obj.get("items_count").and_then(Value::as_i64).unwrap_or(0);
                    let unknown = obj.get("unknown_count").and_then(Value::as_i64).unwrap_or(0);
                    (total - unknown).max(0)
                }
            };
            obj.insert("items_count".to_string(), json!(known_qty));
            obj.insert("unknown".to_string(), json!({}));
            obj.insert("unknown_items".to_string(), json!(0));
            obj.insert("unknown_count".to_string(), json!(0));
            if let Some(events) = obj.get_mut("event_log").and_then(Value::as_array_mut) {
                events.retain(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown"));
            }
            if !write_json(&path, &payload) {
                super::log_warn("data.sessions", &format!("Не удалось записать {}", path.display()));
            }
            cleaned.insert(name, known_qty);
        }
        for entry in self.history.iter_mut() {
            if let Some(obj) = entry.as_object_mut() {
                let file = obj.get("file").and_then(Value::as_str).unwrap_or("").to_string();
                if let Some(qty) = cleaned.get(&file) {
                    // items_count — только известные предметы: сессия только из
                    // неизвестных становится пустой и скрывается из истории/аналитики.
                    obj.insert("unknown_items".to_string(), json!(0));
                    obj.insert("items_count".to_string(), json!(*qty));
                }
            }
        }
        let history_path = self.dir.join("history.json");
        if !write_json(&history_path, &Value::Array(self.history.clone())) {
            super::log_warn("data.sessions", &format!("Не удалось записать {}", history_path.display()));
        }
        Ok(removed)
    }

    pub fn known_locations(&self) -> HashSet<String> {
        let mut found = self.read_known_locations();
        if let Some(db) = &self.db {
            found.extend(db.lock().unwrap().known_locations());
            return found;
        }
        for entry in &self.history {
            if let Some(locs) = entry.get("locations").and_then(Value::as_array) {
                for name in locs {
                    if let Some(s) = name.as_str() {
                        if !s.is_empty() && s != "Неизвестно" {
                            found.insert(s.to_string());
                        }
                    }
                }
            } else if let Some(s) = entry.get("location").and_then(Value::as_str) {
                if !s.is_empty() && s != "Неизвестно" {
                    found.insert(s.to_string());
                }
            }
        }
        found
    }

    /// Известные ники персонажей из сохранённых сессий (без «Неизвестно»).
    pub fn known_characters(&self) -> HashSet<String> {
        if let Some(db) = &self.db {
            return db.lock().unwrap().known_characters();
        }
        let mut found = HashSet::new();
        for entry in &self.history {
            if let Some(s) = entry.get("character").and_then(Value::as_str) {
                let s = s.trim();
                if !s.is_empty() && s != "Неизвестно" {
                    found.insert(s.to_string());
                }
            }
            if let Some(payload) = entry
                .get("file")
                .and_then(Value::as_str)
                .and_then(|name| self.load_session(name))
            {
                if let Some(s) = payload.get("character").and_then(Value::as_str) {
                    let s = s.trim();
                    if !s.is_empty() && s != "Неизвестно" {
                        found.insert(s.to_string());
                    }
                }
            }
        }
        found
    }

    fn locations_path(&self) -> PathBuf {
        self.dir.join("locations.json")
    }

    fn read_known_locations(&self) -> HashSet<String> {
        let mut found = HashSet::new();
        let data = read_json(&self.locations_path(), json!([]));
        if let Some(arr) = data.as_array() {
            for v in arr {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() && s != "Неизвестно" {
                        found.insert(s.to_string());
                    }
                }
            }
        }
        found
    }

    fn remember_locations(&mut self, payload: &Value) {
        if self.db.is_some() {
            return;
        }
        let mut names: HashSet<String> = HashSet::new();
        if let Some(stats) = payload.get("location_stats").and_then(Value::as_array) {
            for stat in stats {
                if let Some(name) = stat.get("location").and_then(Value::as_str) {
                    if !name.is_empty() && name != "Неизвестно" {
                        names.insert(name.to_string());
                    }
                }
            }
        }
        if let Some(name) = payload.get("location").and_then(Value::as_str) {
            if !name.is_empty() && name != "Неизвестно" {
                names.insert(name.to_string());
            }
        }
        if names.is_empty() {
            return;
        }
        let known = self.read_known_locations();
        if names.iter().all(|n| known.contains(n)) {
            return;
        }
        let mut all: Vec<String> = known.union(&names).cloned().collect();
        all.sort();
        write_json(&self.locations_path(), &json!(all));
    }

    fn valid_name(file_name: &str) -> bool {
        if file_name == "history.json" {
            return false;
        }
        if Path::new(file_name).file_name().map(|s| s.to_string_lossy().to_string()) != Some(file_name.to_string()) {
            return false;
        }
        file_name.starts_with("session_") && file_name.ends_with(".json")
    }

    pub fn delete_session(&mut self, file_name: &str) -> bool {
        if !Self::valid_name(file_name) {
            return false;
        }
        let mut removed = false;
        if let Some(db) = &self.db {
            removed = db.lock().unwrap().delete_session(file_name);
            let history = read_json(&self.dir.join("history.json"), json!([]));
            if let Some(arr) = history.as_array() {
                let kept: Vec<Value> = arr
                    .iter()
                    .filter(|e| e.get("file").and_then(Value::as_str) != Some(file_name))
                    .cloned()
                    .collect();
                if kept.len() != arr.len() {
                    write_json(&self.dir.join("history.json"), &Value::Array(kept));
                }
            }
        } else {
            let before = self.history.len();
            self.history.retain(|e| e.get("file").and_then(Value::as_str) != Some(file_name));
            if self.history.len() != before {
                write_json(&self.dir.join("history.json"), &Value::Array(self.history.clone()));
                removed = true;
            }
        }
        let path = self.dir.join(file_name);
        if path.exists() {
            match fs::remove_file(&path) {
                Ok(_) => removed = true,
                Err(err) => {
                    super::log_warn("data.sessions", &format!("Не удалось удалить сессию {}: {}", file_name, err));
                    return false;
                }
            }
        }
        removed
    }

    pub fn clear_history(&mut self, delete_files: bool) -> i64 {
        let mut removed = self.db.as_ref().map(|db| db.lock().unwrap().clear_history()).unwrap_or(0);
        if delete_files {
            if let Ok(rd) = fs::read_dir(&self.dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with("session_") && name.ends_with(".json") {
                        if fs::remove_file(e.path()).is_ok() {
                            removed += 1;
                        }
                    }
                }
            }
        }
        if self.db.is_none() {
            self.history.clear();
        }
        write_json(&self.dir.join("history.json"), &json!([]));
        removed
    }

    pub fn load_session(&self, file_name: &str) -> Option<Value> {
        if !Self::valid_name(file_name) {
            return None;
        }
        if let Some(db) = &self.db {
            return db.lock().unwrap().load_session(file_name);
        }
        let path = self.dir.join(file_name);
        if !path.exists() {
            return None;
        }
        read_json_opt(&path)
    }

    pub fn export_session(&self, file_name: &str, dest: Option<PathBuf>) -> Option<PathBuf> {
        let payload = self.load_session(file_name)?;
        let base = Path::new(file_name).file_name().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(file_name));
        let (mut target, from_dest) = match dest {
            Some(d) => (d, true),
            None => (self.dir.join(&base), false),
        };
        if !from_dest && target.exists() {
            let stem = target.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "session".to_string());
            target = self.dir.join(format!("{}_export.json", stem));
            let mut index = 1;
            while target.exists() {
                target = self.dir.join(format!("{}_export_{}.json", stem, index));
                index += 1;
            }
        }
        if write_json(&target, &payload) {
            Some(target)
        } else {
            None
        }
    }

    pub fn backup(&self) -> Option<PathBuf> {
        let base = self.dir.parent()?.to_path_buf();
        if let Some(db) = &self.db {
            let names = ["settings.json", "config.json", "prices.json", "aliases.json"];
            let extra: Vec<PathBuf> = names.iter().map(|n| base.join(n)).collect();
            return db.lock().unwrap().backup_zip(&base, Some(&self.dir), &extra);
        }
        let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
        let mut target = base.join(format!("loottrack-backup-{}.zip", stamp));
        let mut index = 1;
        while target.exists() {
            target = base.join(format!("loottrack-backup-{}_{}.zip", stamp, index));
            index += 1;
        }
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for name in ["settings.json", "config.json", "prices.json", "aliases.json"] {
            let path = base.join(name);
            if path.is_file() {
                entries.push((name.to_string(), fs::read(&path).unwrap_or_default()));
            }
        }
        if let Ok(rd) = fs::read_dir(&self.dir) {
            let mut names: Vec<String> = rd
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(".json"))
                .collect();
            names.sort();
            for name in names {
                entries.push((format!("sessions/{}", name), fs::read(self.dir.join(&name)).unwrap_or_default()));
            }
        }
        if let Err(err) = super::store::write_zip_stored(&target, &entries) {
            super::log_warn("data.sessions", &format!("Не удалось создать резервную копию: {}", err));
            let _ = fs::remove_file(&target);
            return None;
        }
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::parser::{Event, GoldEvent, ItemEvent, SessionStats};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "loottrack_sessions_test_{}_{}_{}",
            name,
            std::process::id(),
            nanos
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn json_fallback_skips_empty_sessions() {
        let dir = temp_dir("json_empty");
        let mut store = SessionStore::new(dir.join("sessions"), None);
        let mut stats = SessionStats::new(None);
        assert!(store.save_nonempty(&stats.snapshot(), &stats.event_log).unwrap().is_none());
        assert!(store.history(10).is_empty());
        assert!(store.best().is_none());
        assert!(store.analytics_rows(10).is_empty());

        stats.apply(&Event::Gold(GoldEvent {
            amount: 500,
            time: "12:00:00".to_string(),
            location: "Пещеры".to_string(),
        }));
        stats.apply(&Event::Item(ItemEvent {
            name: "Шкура".to_string(),
            raw_name: "Шкура".to_string(),
            quantity: 2,
            unit_price: None,
            total: 0,
            time: "12:00:01".to_string(),
            location: "Пещеры".to_string(),
            ratio: 0.0,
        }));
        let saved = store.save_nonempty(&stats.snapshot(), &stats.event_log).unwrap();
        assert!(saved.as_ref().is_some_and(|path| path.is_file()));
        assert_eq!(store.history(10).len(), 1);
        assert!(store.best().is_some());
        assert_eq!(store.analytics_rows(10).len(), 1);
        // Текущая (ещё не завершённая) сессия в аналитику и историю неизвестных не входит.
        assert!(store.analytics_sessions().is_empty(), "текущая сессия не в аналитике");
        assert!(
            store.unknown_history().is_empty(),
            "текущая сессия не должна попадать в историю неизвестных"
        );
        store.rotate();
        let sessions = store.analytics_sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].unknown_count, 2);
        assert!(sessions[0].items.is_empty());
        let hist = store.unknown_history();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].name, "Шкура");
        assert_eq!(hist[0].qty, 2);
        assert_eq!(hist[0].sessions, 1);
        assert!(!hist[0].last_date.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_unknown_history_json_fallback_skips_exports() {
        let dir = temp_dir("clear_unknown_json");
        let store_dir = dir.join("sessions");
        fs::create_dir_all(&store_dir).unwrap();
        let payload = json!({
            "saved_at": "2026-12-01T10:00:00", "elapsed_seconds": 60,
            "gold_picked": 10, "items_value": 0, "total": 10, "per_hour": 600,
            "items_count": 3, "unknown_items": 2, "unknown_count": 3,
            "location": "Пещеры", "items": {"Морион": 1}, "unknown": {"Шкура": 2, "Кость": 1},
            "event_log": [
                {"type": "item", "name": "Морион", "quantity": 1, "price": 100, "total": 100},
                {"type": "item_unknown", "name": "Шкура", "quantity": 2, "price": null, "total": 0}
            ]
        });
        let src = store_dir.join("session_20261201_100000.json");
        fs::write(&src, payload.to_string()).unwrap();
        let export = store_dir.join("session_20261201_100000_export.json");
        let export_1 = store_dir.join("session_20261201_100000_export_1.json");
        fs::write(&export, payload.to_string()).unwrap();
        fs::write(&export_1, payload.to_string()).unwrap();
        // Сессия только из неизвестных: после очистки должна исчезнуть из истории/аналитики.
        let only_unknown = json!({
            "saved_at": "2026-11-30T10:00:00", "elapsed_seconds": 60,
            "gold_picked": 0, "items_value": 0, "total": 0, "per_hour": 0,
            "items_count": 1, "unknown_items": 1, "unknown_count": 1,
            "location": "Пещеры", "items": {}, "unknown": {"Кость": 1},
            "event_log": [
                {"type": "item_unknown", "name": "Кость", "quantity": 1, "price": null, "total": 0}
            ]
        });
        let only = store_dir.join("session_20261130_100000.json");
        fs::write(&only, only_unknown.to_string()).unwrap();
        let history = json!([
            {
                "file": "session_20261201_100000.json", "date": "2026-12-01 10:00",
                "duration_seconds": 60, "gold_picked": 10, "items_value": 0, "total": 10,
                "per_hour": 600, "items_count": 3, "unknown_items": 2, "location": "Пещеры"
            },
            {
                "file": "session_20261130_100000.json", "date": "2026-11-30 10:00",
                "duration_seconds": 60, "gold_picked": 0, "items_value": 0, "total": 0,
                "per_hour": 0, "items_count": 1, "unknown_items": 1, "location": "Пещеры"
            }
        ]);
        fs::write(store_dir.join("history.json"), history.to_string()).unwrap();
        let mut store = SessionStore::new(store_dir.clone(), None);
        assert_eq!(store.history(10).len(), 2, "до очистки в истории 2 сессии");
        assert_eq!(store.unknown_history().len(), 2, "история из JSON-фолбэка до очистки");
        let removed = store.clear_unknown_history().expect("JSON-фолбэк очистки");
        assert_eq!(removed, 3, "2 имени в первой сессии + 1 в сессии только с неизвестными");
        assert!(store.unknown_history().is_empty());
        // Сессия только из неизвестных стала пустой и скрыта из истории/аналитики.
        let hist = store.history(10);
        assert_eq!(hist.len(), 1, "в истории осталась только сессия с золотом/предметом: {hist:?}");
        assert_eq!(hist[0]["file"], json!("session_20261201_100000.json"));
        let analytics = store.analytics_sessions();
        assert_eq!(analytics.len(), 1);
        assert_eq!(analytics[0].file, "session_20261201_100000.json");
        let cleaned: Value = serde_json::from_str(&fs::read_to_string(&src).unwrap()).unwrap();
        assert_eq!(cleaned["unknown"], json!({}));
        assert_eq!(cleaned["unknown_items"], json!(0));
        assert_eq!(cleaned["unknown_count"], json!(0));
        assert_eq!(cleaned["items_count"], json!(1));
        assert!(cleaned["event_log"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e.get("type").and_then(Value::as_str) != Some("item_unknown")));
        let cleaned_only: Value = serde_json::from_str(&fs::read_to_string(&only).unwrap()).unwrap();
        assert_eq!(cleaned_only["unknown"], json!({}));
        assert_eq!(cleaned_only["items_count"], json!(0));
        let saved_history: Value =
            serde_json::from_str(&fs::read_to_string(store_dir.join("history.json")).unwrap()).unwrap();
        let entry_only = saved_history
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["file"] == json!("session_20261130_100000.json"))
            .expect("запись истории");
        assert_eq!(entry_only["items_count"], json!(0));
        assert_eq!(entry_only["unknown_items"], json!(0));
        // Экспортные копии (`*_export.json`, `*_export_1.json`) не изменены.
        for path in [&export, &export_1] {
            let copy: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(
                copy["unknown"],
                json!({"Шкура": 2, "Кость": 1}),
                "{} не должен изменяться",
                path.display()
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
