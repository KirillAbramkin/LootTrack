//! Горячие клавиши LootTrack: разбор и проверка комбинаций, чтение из
//! `settings.json` (`hotkeys.pause/toggle/panel`) и отображение в форме настроек.
//!
//! Сами комбинации регистрирует `main.rs` через Rune `register_shortcut`/
//! `unregister_shortcut`; здесь — только чистая логика без привязки к окну.

use serde_json::Value;
use rune::{KeyPlatform, Shortcut};

pub const DEFAULT_PAUSE: &str = "F9";
pub const DEFAULT_TOGGLE: &str = "F10";
pub const DEFAULT_PANEL: &str = "F11";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotkeys {
    /// Канонические строки Rune (`f9`, `ctrl+alt+p`).
    pub pause: String,
    pub toggle: String,
    pub panel: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            pause: "f9".to_string(),
            toggle: "f10".to_string(),
            panel: "f11".to_string(),
        }
    }
}

/// Подпись действия для сообщений об ошибках и интерфейса.
pub fn action_label(index: usize) -> &'static str {
    match index {
        0 => "Пауза",
        1 => "Показать/скрыть HUD",
        _ => "Панель",
    }
}

/// Разбирает комбинацию и возвращает каноническую запись Rune (`f9`,
/// `ctrl+alt+p`). Проверяет те же правила, что Rune при регистрации
/// (`Shortcut::require_modifier`): без модификатора можно только F1–F24 и
/// Print Screen, а для остальных клавиш нужен Ctrl, Alt или Super (Win);
/// одного Shift недостаточно. Ошибка — понятный текст для пользователя.
pub fn parse_hotkey(input: &str) -> Result<String, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("пустая комбинация".to_string());
    }
    let shortcut = Shortcut::parse_on(text, KeyPlatform::Windows)
        .map_err(|_| format!("неизвестная клавиша «{text}» (пример: F9 или ctrl+alt+p)"))?;
    if shortcut.require_modifier().is_err() {
        return Err(format!(
            "«{text}»: нужен Ctrl, Alt или Win (одного Shift недостаточно), либо выбери F1–F24"
        ));
    }
    Ok(shortcut.to_string())
}

/// Запись для поля формы: функциональные клавиши с заглавной `F` (`F9`,
/// `ctrl+alt+F8`), остальное — как в канонической строке.
pub fn display_hotkey(canonical: &str) -> String {
    canonical
        .split('+')
        .map(|part| {
            if part.len() >= 2
                && part.starts_with('f')
                && part[1..].chars().all(|c| c.is_ascii_digit())
            {
                part.to_ascii_uppercase()
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Проверяет все три комбинации: синтаксис, допустимость без модификатора,
/// различие между действиями. Возвращает канонические строки.
pub fn validate(pause: &str, toggle: &str, panel: &str) -> Result<Hotkeys, String> {
    let parse = |index: usize, value: &str| {
        parse_hotkey(value).map_err(|err| format!("{}: {err}", action_label(index)))
    };
    let parsed = Hotkeys {
        pause: parse(0, pause)?,
        toggle: parse(1, toggle)?,
        panel: parse(2, panel)?,
    };
    let values = [&parsed.pause, &parsed.toggle, &parsed.panel];
    for (i, a) in values.iter().enumerate() {
        for (j, b) in values.iter().enumerate().skip(i + 1) {
            if a == b {
                return Err(format!(
                    "{} и {}: комбинация {} указана дважды",
                    action_label(i),
                    action_label(j),
                    display_hotkey(a)
                ));
            }
        }
    }
    Ok(parsed)
}

impl Hotkeys {
    /// Читает `settings.hotkeys`; отсутствующее/невалидное значение заменяется
    /// дефолтом (`F9`/`F10`/`F11`). Дубликаты (например, после ручной правки
    /// `settings.json`) разрешаются по порядку действий: занятая комбинация
    /// заменяется дефолтом этого действия или первой свободной дефолтной.
    pub fn from_settings(settings: &Value) -> Self {
        let raw = settings.get("hotkeys");
        let defaults = ["f9", "f10", "f11"];
        let field = |index: usize, key: &str| {
            raw.and_then(|h| h.get(key))
                .and_then(Value::as_str)
                .and_then(|s| parse_hotkey(s).ok())
                .unwrap_or_else(|| defaults[index].to_string())
        };
        let candidates = [field(0, "pause"), field(1, "toggle"), field(2, "panel")];
        let mut used: Vec<String> = Vec::new();
        let mut chosen = [String::new(), String::new(), String::new()];
        for (index, candidate) in candidates.into_iter().enumerate() {
            let mut pick = candidate;
            if used.contains(&pick) {
                pick = defaults[index].to_string();
            }
            if used.contains(&pick) {
                pick = defaults
                    .iter()
                    .find(|fallback| !used.contains(&fallback.to_string()))
                    .map(|fallback| fallback.to_string())
                    .unwrap_or(pick);
            }
            used.push(pick.clone());
            chosen[index] = pick;
        }
        Self {
            pause: chosen[0].clone(),
            toggle: chosen[1].clone(),
            panel: chosen[2].clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validate_normalizes_and_displays_hotkeys() {
        let keys = validate("F9", "F10", "F11").unwrap();
        assert_eq!(keys, Hotkeys::default());
        assert_eq!(display_hotkey(&keys.pause), "F9");
        assert_eq!(display_hotkey(&keys.toggle), "F10");
        assert_eq!(display_hotkey(&keys.panel), "F11");

        let custom = validate("Ctrl+Alt+F8", "ctrl+shift+h", "print").unwrap();
        assert_eq!(custom.pause, "ctrl+alt+f8");
        assert_eq!(custom.toggle, "ctrl+shift+h");
        assert_eq!(custom.panel, "printscreen");
        assert_eq!(display_hotkey(&custom.pause), "ctrl+alt+F8");
        assert_eq!(display_hotkey(&custom.toggle), "ctrl+shift+h");
    }

    #[test]
    fn validate_rejects_bad_bare_and_duplicate_hotkeys() {
        for bad in ["", "   ", "ctrl+unknown", "F25", "ctrl+alt+f25", "ctrl++a"] {
            assert!(parse_hotkey(bad).is_err(), "{bad}");
        }
        // Без модификатора можно только F1–F24 и Print Screen; одного Shift мало.
        for bad_mod in ["a", "7", "space", "enter", "shift+a", "shift+7"] {
            let err = parse_hotkey(bad_mod).unwrap_err();
            assert!(err.contains("нужен Ctrl, Alt или Win"), "{bad_mod}: {err}");
        }
        // Shift вместе с Ctrl/Alt допустим, Super (Win) тоже проходит проверку Rune.
        assert_eq!(parse_hotkey("ctrl+shift+h").unwrap(), "ctrl+shift+h");
        assert_eq!(parse_hotkey("super+p").unwrap(), "super+p");
        let dup = validate("F9", "f9", "F11").unwrap_err();
        assert!(dup.contains("указана дважды"), "{dup}");
        let dup2 = validate("F9", "F10", "ctrl+alt+p").unwrap();
        assert_eq!(dup2.panel, "ctrl+alt+p");
        assert!(validate("F9", "F10", "F10").is_err());
        let label = validate("", "F10", "F11").unwrap_err();
        assert!(label.starts_with("Пауза:"), "{label}");
    }

    #[test]
    fn settings_read_hotkeys_with_defaults_and_fallbacks() {
        assert_eq!(Hotkeys::from_settings(&json!({})), Hotkeys::default());
        let keys = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "ctrl+alt+p", "toggle": "F8", "panel": "ctrl+shift+h" }
        }));
        assert_eq!(keys.pause, "ctrl+alt+p");
        assert_eq!(keys.toggle, "f8");
        assert_eq!(keys.panel, "ctrl+shift+h");
        // Битые/пустые значения → дефолт соответствующего действия.
        let broken = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "a", "toggle": 42, "panel": "ctrl+shift+h" }
        }));
        assert_eq!(broken.pause, "f9");
        assert_eq!(broken.toggle, "f10");
        assert_eq!(broken.panel, "ctrl+shift+h");
        // Дубликаты после ручной правки settings.json разрешаются без потери
        // валидных действий: занятая комбинация заменяется свободным дефолтом.
        let dup = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "f8", "toggle": "F8", "panel": "F8" }
        }));
        assert_eq!(dup, Hotkeys { pause: "f8".into(), toggle: "f10".into(), panel: "f11".into() });
        let swap = Hotkeys::from_settings(&json!({
            "hotkeys": { "pause": "f10", "toggle": "f10", "panel": "f11" }
        }));
        assert_eq!(swap.pause, "f10");
        assert_eq!(swap.toggle, "f9");
        assert_eq!(swap.panel, "f11");
        assert!(validate(&dup.pause, &dup.toggle, &dup.panel).is_ok());
        assert!(validate(&swap.pause, &swap.toggle, &swap.panel).is_ok());
    }
}
