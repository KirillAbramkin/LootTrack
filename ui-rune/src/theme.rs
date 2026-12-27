//! Темы оформления HUD: «Glass» (по умолчанию), «Royal Quest» (пергаментная
//! таблица, глянцевые кнопки, тёмно-синие рамки) и «OpenCode» (тёмный плоский
//! HUD в стиле OpenCode, чуть полупрозрачный).

use rune::tok::{Family, TextStyle};
use rune::Color;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Glass,
    Royal,
    OpenCode,
}

impl Theme {
    pub fn from_name(name: &str) -> Self {
        match name {
            "royal" => Theme::Royal,
            "opencode" | "open-code" => Theme::OpenCode,
            _ => Theme::Glass,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Glass => "glass",
            Theme::Royal => "royal",
            Theme::OpenCode => "opencode",
        }
    }

    pub fn is_royal(self) -> bool {
        matches!(self, Theme::Royal)
    }
}

/// Серифный шрифт для темы Royal Quest (капс/числа как в игре).
const ROYAL_SERIF: Family = Family::Named("Palatino Linotype, Georgia, Times New Roman, serif");

// --- палитра Royal Quest ---
/// Тёмно-коричневый текст на пергаменте.
pub const R_BROWN: Color = Color { r: 0.180, g: 0.129, b: 0.067, a: 1.0 };
/// Светло-коричневый (подписи на пергаменте).
pub const R_BROWN_LIGHT: Color = Color { r: 0.588, g: 0.439, b: 0.227, a: 1.0 };
/// Текст на тёмном фоне / кнопках.
pub const R_CREAM: Color = Color { r: 0.953, g: 0.906, b: 0.812, a: 1.0 };
/// Золотистый акцент.
pub const R_GOLD: Color = Color { r: 0.941, g: 0.776, b: 0.416, a: 1.0 };
/// Кольцо радиокружка (включённый/доступный).
pub const R_RING: Color = Color { r: 0.588, g: 0.451, b: 0.243, a: 1.0 };
/// Кольцо радиокружка (выключенный/сводная строка).
pub const R_RING_DIM: Color = Color { r: 0.470, g: 0.353, b: 0.188, a: 1.0 };
/// Тёмная середина кружка.
pub const R_DARK: Color = Color { r: 0.133, g: 0.098, b: 0.055, a: 1.0 };
/// Зелёная точка (категория показана).
pub const R_GREEN: Color = Color { r: 0.455, g: 0.808, b: 0.290, a: 1.0 };
/// Кремовый текст на глянцевых кнопках/лентах.
pub const R_BTN_TEXT: Color = Color { r: 0.980, g: 0.941, b: 0.843, a: 1.0 };
/// Текст неактивной (скрытой) категории.
pub const R_MUTED: Color = Color { r: 0.180, g: 0.129, b: 0.067, a: 0.38 };

pub fn title(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(11.0, 700.0).tracking(0.4),
        Theme::Royal => TextStyle::new(13.0, 700.0).tracking(1.6).family(ROYAL_SERIF),
    }
}

pub fn label(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(9.5, 600.0).tracking(0.3),
        Theme::Royal => TextStyle::new(10.0, 600.0).tracking(1.0).family(ROYAL_SERIF),
    }
}

pub fn hero(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(36.0, 700.0)
            .tracking(-0.6)
            .features("'tnum' 1"),
        Theme::Royal => TextStyle::new(38.0, 700.0)
            .tracking(0.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn tiny(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(9.0, 600.0),
        Theme::Royal => TextStyle::new(9.5, 600.0).tracking(0.5).family(ROYAL_SERIF),
    }
}

pub fn section(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(10.5, 600.0),
        Theme::Royal => TextStyle::new(11.0, 600.0).tracking(0.3).family(ROYAL_SERIF),
    }
}

pub fn body(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(12.0, 500.0),
        Theme::Royal => TextStyle::new(12.5, 600.0).tracking(0.8).family(ROYAL_SERIF),
    }
}

pub fn value(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(15.0, 600.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(15.5, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn stat_value(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(17.0, 600.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(18.0, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

pub fn compact(theme: Theme) -> TextStyle {
    match theme {
        Theme::Glass | Theme::OpenCode => TextStyle::new(20.0, 700.0).features("'tnum' 1"),
        Theme::Royal => TextStyle::new(20.0, 700.0)
            .family(ROYAL_SERIF)
            .features("'tnum' 1"),
    }
}

// --- стили темы Royal Quest ---
/// Шапка «LOOTTRACK» на стальной плашке.
pub fn royal_header() -> TextStyle {
    TextStyle::new(15.5, 700.0).tracking(2.2).family(ROYAL_SERIF)
}
/// Мини-шапка вертикального компакта 76×18.
pub fn royal_tiny() -> TextStyle {
    TextStyle::new(6.8, 700.0).tracking(0.7).family(ROYAL_SERIF)
}
/// Заголовок мини-шапки с логотипом слева (уже, чтобы влезть между логотипом и краем).
pub fn royal_tiny_center() -> TextStyle {
    TextStyle::new(6.0, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Название строки в пергаментной таблице.
pub fn royal_name() -> TextStyle {
    TextStyle::new(11.5, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Значение в строке обычной таблицы.
pub fn royal_value() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Значение в компактной таблице (вторичные строки) — как в обычном режиме.
pub fn royal_value_cv() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Значение главной метрики в вертикальном компакте — как в обычном режиме.
pub fn royal_value_cv_main() -> TextStyle {
    TextStyle::new(14.0, 700.0).family(ROYAL_SERIF).features("'tnum' 1")
}
/// Текст глянцевой кнопки 172×34.
pub fn royal_btn() -> TextStyle {
    TextStyle::new(11.5, 700.0).tracking(0.3).family(ROYAL_SERIF)
}
/// Текст кнопки 76×28 (вертикальный компакт).
pub fn royal_btn_sm() -> TextStyle {
    TextStyle::new(9.2, 700.0).tracking(0.2).family(ROYAL_SERIF)
}
/// Текст ленты «ПАУЗА» (176×32).
pub fn royal_ribbon() -> TextStyle {
    TextStyle::new(12.5, 700.0).tracking(2.4).family(ROYAL_SERIF)
}
/// Текст маленькой ленты 64×16.
pub fn royal_ribbon_small() -> TextStyle {
    TextStyle::new(5.8, 700.0).tracking(0.8).family(ROYAL_SERIF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_roundtrip() {
        assert_eq!(Theme::from_name("glass"), Theme::Glass);
        // Удалённая тема «Фэнтези» и неизвестные имена открываются как Glass.
        assert_eq!(Theme::from_name("fantasy"), Theme::Glass);
        assert_eq!(Theme::from_name("royal"), Theme::Royal);
        assert_eq!(Theme::from_name("unknown"), Theme::Glass);
        assert_eq!(Theme::Glass.name(), "glass");
        assert_eq!(Theme::Royal.name(), "royal");
        assert!(Theme::Royal.is_royal());
        assert!(!Theme::Glass.is_royal());
        assert_eq!(Theme::from_name("opencode"), Theme::OpenCode);
        assert_eq!(Theme::from_name("open-code"), Theme::OpenCode);
        assert_eq!(Theme::OpenCode.name(), "opencode");
        assert!(!Theme::OpenCode.is_royal());
        assert_eq!(Theme::from_name(Theme::OpenCode.name()), Theme::OpenCode);
    }
}
