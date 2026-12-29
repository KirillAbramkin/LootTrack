//! Встроенные игровые иконки: золото и карта (RGBA из build.rs).

use std::sync::LazyLock;

use rune::Pixels;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

static GOLD: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::GOLD_W,
        generated::GOLD_H,
        generated::GOLD_RGBA.to_vec(),
    )
});

static CARD: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::CARD_W,
        generated::CARD_H,
        generated::CARD_RGBA.to_vec(),
    )
});

static TROPHY: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::TROPHY_W,
        generated::TROPHY_H,
        generated::TROPHY_RGBA.to_vec(),
    )
});

/// Корона «Зала славы» (88×73, прозрачный фон) — перед никами поддержавших.
static HALL_CROWN: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::HALL_CROWN_W,
        generated::HALL_CROWN_H,
        generated::HALL_CROWN_RGBA.to_vec(),
    )
});

static ITEMS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::ITEMS_W,
        generated::ITEMS_H,
        generated::ITEMS_RGBA.to_vec(),
    )
});

static EXP: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::EXP_W,
        generated::EXP_H,
        generated::EXP_RGBA.to_vec(),
    )
});

static GEAR: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::GEAR_W,
        generated::GEAR_H,
        generated::GEAR_RGBA.to_vec(),
    )
});

static CONSUMABLE: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::CONSUMABLE_W,
        generated::CONSUMABLE_H,
        generated::CONSUMABLE_RGBA.to_vec(),
    )
});

static RESOURCE: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::RESOURCE_W,
        generated::RESOURCE_H,
        generated::RESOURCE_RGBA.to_vec(),
    )
});

static UNKNOWN: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::UNKNOWN_W,
        generated::UNKNOWN_H,
        generated::UNKNOWN_RGBA.to_vec(),
    )
});

static SETTINGS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::SETTINGS_W,
        generated::SETTINGS_H,
        generated::SETTINGS_RGBA.to_vec(),
    )
});

static PRICES: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::PRICES_W,
        generated::PRICES_H,
        generated::PRICES_RGBA.to_vec(),
    )
});

static RESET: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::RESET_W,
        generated::RESET_H,
        generated::RESET_RGBA.to_vec(),
    )
});

static ANALYTICS: LazyLock<Pixels> = LazyLock::new(|| {
    Pixels::from_rgba(
        generated::ANALYTICS_W,
        generated::ANALYTICS_H,
        generated::ANALYTICS_RGBA.to_vec(),
    )
});

macro_rules! embedded_asset {
    ($static_name:ident, $fn_name:ident, $w:ident, $h:ident, $rgba:ident) => {
        static $static_name: LazyLock<Pixels> = LazyLock::new(|| {
            Pixels::from_rgba(generated::$w, generated::$h, generated::$rgba.to_vec())
        });

        pub fn $fn_name() -> &'static Pixels {
            &$static_name
        }
    };
}

embedded_asset!(PLAY_BTN, play_btn, PLAY_BTN_W, PLAY_BTN_H, PLAY_BTN_RGBA);
embedded_asset!(PAUSE_BTN, pause_btn, PAUSE_BTN_W, PAUSE_BTN_H, PAUSE_BTN_RGBA);
embedded_asset!(TIME, time, TIME_W, TIME_H, TIME_RGBA);
embedded_asset!(ROYAL_FRAME_VERTICAL, royal_frame_vertical, ROYAL_FRAME_VERTICAL_W, ROYAL_FRAME_VERTICAL_H, ROYAL_FRAME_VERTICAL_RGBA);
embedded_asset!(ROYAL_FRAME_COMPACT_VERTICAL, royal_frame_compact_vertical, ROYAL_FRAME_COMPACT_VERTICAL_W, ROYAL_FRAME_COMPACT_VERTICAL_H, ROYAL_FRAME_COMPACT_VERTICAL_RGBA);
embedded_asset!(ROYAL_HEADER_BAR, royal_header_bar, ROYAL_HEADER_BAR_W, ROYAL_HEADER_BAR_H, ROYAL_HEADER_BAR_RGBA);
embedded_asset!(ROYAL_HEADER_MINI, royal_header_mini, ROYAL_HEADER_MINI_W, ROYAL_HEADER_MINI_H, ROYAL_HEADER_MINI_RGBA);
embedded_asset!(ROYAL_TABLE_VERTICAL, royal_table_vertical, ROYAL_TABLE_VERTICAL_W, ROYAL_TABLE_VERTICAL_H, ROYAL_TABLE_VERTICAL_RGBA);
embedded_asset!(ROYAL_TABLE_COMPACT_VERTICAL, royal_table_compact_vertical, ROYAL_TABLE_COMPACT_VERTICAL_W, ROYAL_TABLE_COMPACT_VERTICAL_H, ROYAL_TABLE_COMPACT_VERTICAL_RGBA);
embedded_asset!(ROYAL_DIVIDER_COMPACT, royal_divider_compact, ROYAL_DIVIDER_COMPACT_W, ROYAL_DIVIDER_COMPACT_H, ROYAL_DIVIDER_COMPACT_RGBA);
embedded_asset!(ROYAL_LOGO, royal_logo, ROYAL_LOGO_W, ROYAL_LOGO_H, ROYAL_LOGO_RGBA);
embedded_asset!(ROYAL_SLOT20, royal_slot20, ROYAL_SLOT20_W, ROYAL_SLOT20_H, ROYAL_SLOT20_RGBA);
embedded_asset!(ROYAL_SLOT22, royal_slot22, ROYAL_SLOT22_W, ROYAL_SLOT22_H, ROYAL_SLOT22_RGBA);
embedded_asset!(ROYAL_SLOT24, royal_slot24, ROYAL_SLOT24_W, ROYAL_SLOT24_H, ROYAL_SLOT24_RGBA);
embedded_asset!(ROYAL_SLOT26, royal_slot26, ROYAL_SLOT26_W, ROYAL_SLOT26_H, ROYAL_SLOT26_RGBA);
embedded_asset!(ROYAL_SLOT28, royal_slot28, ROYAL_SLOT28_W, ROYAL_SLOT28_H, ROYAL_SLOT28_RGBA);
embedded_asset!(ROYAL_SLOT32, royal_slot32, ROYAL_SLOT32_W, ROYAL_SLOT32_H, ROYAL_SLOT32_RGBA);
embedded_asset!(ROYAL_BTN_PAUSE_RED_LG, royal_btn_pause_red_lg, ROYAL_BTN_PAUSE_RED_LG_W, ROYAL_BTN_PAUSE_RED_LG_H, ROYAL_BTN_PAUSE_RED_LG_RGBA);
embedded_asset!(ROYAL_BTN_PLAY_GREEN_LG, royal_btn_play_green_lg, ROYAL_BTN_PLAY_GREEN_LG_W, ROYAL_BTN_PLAY_GREEN_LG_H, ROYAL_BTN_PLAY_GREEN_LG_RGBA);
embedded_asset!(ROYAL_BTN_PAUSE_RED_SM, royal_btn_pause_red_sm, ROYAL_BTN_PAUSE_RED_SM_W, ROYAL_BTN_PAUSE_RED_SM_H, ROYAL_BTN_PAUSE_RED_SM_RGBA);
embedded_asset!(ROYAL_BTN_PLAY_GREEN_SM, royal_btn_play_green_sm, ROYAL_BTN_PLAY_GREEN_SM_W, ROYAL_BTN_PLAY_GREEN_SM_H, ROYAL_BTN_PLAY_GREEN_SM_RGBA);
embedded_asset!(ROYAL_RIBBON_PAUSE, royal_ribbon_pause, ROYAL_RIBBON_PAUSE_W, ROYAL_RIBBON_PAUSE_H, ROYAL_RIBBON_PAUSE_RGBA);
embedded_asset!(ROYAL_RIBBON_PAUSE_SMALL, royal_ribbon_pause_small, ROYAL_RIBBON_PAUSE_SMALL_W, ROYAL_RIBBON_PAUSE_SMALL_H, ROYAL_RIBBON_PAUSE_SMALL_RGBA);
embedded_asset!(ROYAL_ICON_COLLAPSE, royal_icon_collapse, ROYAL_ICON_COLLAPSE_W, ROYAL_ICON_COLLAPSE_H, ROYAL_ICON_COLLAPSE_RGBA);
embedded_asset!(ROYAL_ICON_COLLAPSE_DOWN, royal_icon_collapse_down, ROYAL_ICON_COLLAPSE_DOWN_W, ROYAL_ICON_COLLAPSE_DOWN_H, ROYAL_ICON_COLLAPSE_DOWN_RGBA);
embedded_asset!(ROYAL_ICON_PIN, royal_icon_pin, ROYAL_ICON_PIN_W, ROYAL_ICON_PIN_H, ROYAL_ICON_PIN_RGBA);
embedded_asset!(ROYAL_ICON_PIN_OPEN, royal_icon_pin_open, ROYAL_ICON_PIN_OPEN_W, ROYAL_ICON_PIN_OPEN_H, ROYAL_ICON_PIN_OPEN_RGBA);
embedded_asset!(ROYAL_ICON_CLOSE, royal_icon_close, ROYAL_ICON_CLOSE_W, ROYAL_ICON_CLOSE_H, ROYAL_ICON_CLOSE_RGBA);

/// Растягивает середину базовой картинки, не трогая верхние `top` и нижние
/// `bottom` строк: так получаются фоны HUD высотой с опытом (640 / 510) из
/// базовых 570 / 446 без хранения отдельных PNG в exe.
fn stretch_middle(base: &Pixels, new_h: u32, top: u32, bottom: u32) -> Pixels {
    let (w, h) = base.size();
    let (_, _, rgba) = base.to_rgba().expect("базовая картинка HUD должна быть RGBA");
    assert!(new_h > h && top + bottom < h, "некорректные размеры растяжения");
    let extra = new_h - h;
    let mid_h = h - top - bottom;
    let row = (w * 4) as usize;
    let mut out = vec![0u8; (w * new_h * 4) as usize];
    let top_bytes = top as usize * row;
    out[..top_bytes].copy_from_slice(&rgba[..top_bytes]);
    let mid = image::RgbaImage::from_raw(w, mid_h, rgba[top_bytes..top_bytes + mid_h as usize * row].to_vec())
        .expect("середина базовой картинки");
    let stretched = image::imageops::resize(&mid, w, mid_h + extra, image::imageops::FilterType::Lanczos3);
    let mid_bytes = (mid_h + extra) as usize * row;
    out[top_bytes..top_bytes + mid_bytes].copy_from_slice(stretched.as_raw());
    let bottom_src = rgba.len() - bottom as usize * row;
    out[top_bytes + mid_bytes..].copy_from_slice(&rgba[bottom_src..]);
    Pixels::from_rgba(w, new_h, out)
}

/// Таблица Royal на 11 строк (320×422): верх + 9 строк (0..331), две полосы
/// строки 25..59, нижнее поле с рамкой (331..354).
fn royal_table_exp_rgba(base: &Pixels) -> Pixels {
    let (w, h) = base.size();
    let (_, _, rgba) = base.to_rgba().expect("таблица Royal должна быть RGBA");
    assert_eq!((w, h), (320, 354), "ожидается royal/table_vertical.png 320×354");
    let row = (w * 4) as usize;
    let mut out = Vec::with_capacity(422 * row);
    out.extend_from_slice(&rgba[..331 * row]);
    let band = &rgba[25 * row..59 * row];
    out.extend_from_slice(band);
    out.extend_from_slice(band);
    out.extend_from_slice(&rgba[331 * row..]);
    Pixels::from_rgba(w, 422, out)
}

static ROYAL_FRAME_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| stretch_middle(royal_frame_vertical(), 640, 70, 70));
static ROYAL_FRAME_COMPACT_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| stretch_middle(royal_frame_compact_vertical(), 510, 34, 34));
static ROYAL_TABLE_VERTICAL_EXP: LazyLock<Pixels> =
    LazyLock::new(|| royal_table_exp_rgba(royal_table_vertical()));

/// Фоны HUD с опытом: генерируются из базовых картинок при первом обращении.
pub fn royal_frame_vertical_exp() -> &'static Pixels {
    &ROYAL_FRAME_VERTICAL_EXP
}

pub fn royal_frame_compact_vertical_exp() -> &'static Pixels {
    &ROYAL_FRAME_COMPACT_VERTICAL_EXP
}

pub fn royal_table_vertical_exp() -> &'static Pixels {
    &ROYAL_TABLE_VERTICAL_EXP
}

pub fn gold() -> &'static Pixels {
    &GOLD
}

pub fn card() -> &'static Pixels {
    &CARD
}

pub fn trophy() -> &'static Pixels {
    &TROPHY
}

pub fn hall_crown() -> &'static Pixels {
    &HALL_CROWN
}

pub fn items() -> &'static Pixels {
    &ITEMS
}

pub fn exp() -> &'static Pixels {
    &EXP
}

pub fn gear() -> &'static Pixels {
    &GEAR
}

pub fn consumable() -> &'static Pixels {
    &CONSUMABLE
}

pub fn resource() -> &'static Pixels {
    &RESOURCE
}

pub fn unknown() -> &'static Pixels {
    &UNKNOWN
}

pub fn settings() -> &'static Pixels {
    &SETTINGS
}

pub fn prices() -> &'static Pixels {
    &PRICES
}

pub fn reset() -> &'static Pixels {
    &RESET
}

/// Иконка раздела «Аналитика и история» в HUD (маг с посохом).
pub fn analytics() -> &'static Pixels {
    &ANALYTICS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(p: &Pixels) -> (u32, u32, Vec<u8>) {
        p.to_rgba().expect("RGBA")
    }

    #[test]
    fn exp_backgrounds_are_generated_from_base_assets() {
        assert_eq!(royal_frame_vertical_exp().size(), (360, 640));
        assert_eq!(royal_frame_compact_vertical_exp().size(), (88, 510));
        assert_eq!(royal_table_vertical_exp().size(), (320, 422));

        // Верх и низ фонов совпадают с базовой картинкой, середина растянута.
        for (base, exp, top, bottom) in [
            (royal_frame_vertical(), royal_frame_vertical_exp(), 70u32, 70u32),
            (royal_frame_compact_vertical(), royal_frame_compact_vertical_exp(), 34, 34),
        ] {
            let (bw, bh, b) = rgba(base);
            let (ew, eh, e) = rgba(exp);
            assert_eq!(bw, ew);
            assert!(eh > bh);
            let brow = (bw * 4) as usize;
            let erow = (ew * 4) as usize;
            assert_eq!(&b[..top as usize * brow], &e[..top as usize * erow]);
            assert_eq!(
                &b[(bh - bottom) as usize * brow..],
                &e[(eh - bottom) as usize * erow..]
            );
            // Середина сгенерирована и не совпадает с исходной по высоте.
            assert!(e[top as usize * erow..(eh - bottom) as usize * erow]
                .iter()
                .any(|&v| v != 0));
        }

        // Таблица Royal: верх 0..331, две полосы 25..59, низ 331..354.
        let (_, _, b) = rgba(royal_table_vertical());
        let (tw, th, t) = rgba(royal_table_vertical_exp());
        assert_eq!((tw, th), (320, 422));
        let row = (tw * 4) as usize;
        assert_eq!(&t[..331 * row], &b[..331 * row]);
        assert_eq!(&t[331 * row..365 * row], &b[25 * row..59 * row]);
        assert_eq!(&t[365 * row..399 * row], &b[25 * row..59 * row]);
        assert_eq!(&t[399 * row..], &b[331 * row..]);
    }

    #[test]
    fn hall_crown_has_transparent_corners_and_opaque_center() {
        let (w, h, data) = rgba(hall_crown());
        assert_eq!((w, h), (88, 73));
        let alpha = |x: u32, y: u32| data[((y * w + x) * 4 + 3) as usize];
        // Углы и края прозрачные (фон вырезан), в центре есть непрозрачные пиксели.
        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
            assert_eq!(alpha(x, y), 0, "угол ({x},{y}) должен быть прозрачным");
        }
        let opaque = (0..w).flat_map(|x| (0..h).map(move |y| (x, y))).filter(|&(x, y)| alpha(x, y) > 200).count();
        let transparent = (0..w).flat_map(|x| (0..h).map(move |y| (x, y))).filter(|&(x, y)| alpha(x, y) < 16).count();
        assert!(opaque > 1500, "непрозрачных пикселей короны мало: {opaque}");
        assert!(transparent > 2500, "фон короны вырезан не полностью: {transparent}");
    }
}
