//! Тема HUD «Royal Quest» (вариант C): окно-таблица на пергаменте,
//! тёмно-синяя стальная рамка, глянцевые кнопки «Пауза»/«Продолжить»,
//! плитки меню и компактные полосы.
//!
//! Режимы:
//! - вертикальный обычный 360×570;
//! - вертикальный компакт 88×446.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, Tx, col, el, row, text};

use crate::assets;
use crate::hud::{self, State};
use crate::panel::Section;
use crate::theme;
use crate::theme::{R_BROWN, R_BTN_TEXT, R_CREAM};

/// Ключи категорий для settings.json (hud.hidden_categories).
pub const CATEGORY_KEYS: [&str; 6] = ["gold", "trophy", "resource", "gear", "consumable", "card"];

fn t(s: impl Into<String>, st: TextStyle, c: Color) -> El {
    text(s.into()).font(st).color(c)
}

fn slot_bg(size: f32) -> &'static rune::Pixels {
    if size <= 20.0 {
        assets::royal_slot20()
    } else if size <= 22.0 {
        assets::royal_slot22()
    } else if size <= 24.0 {
        assets::royal_slot24()
    } else if size <= 26.0 {
        assets::royal_slot26()
    } else if size <= 28.0 {
        assets::royal_slot28()
    } else {
        assets::royal_slot32()
    }
}

/// Квадратная кнопка-плитка: фон slotN.png + цветная PNG-иконка.
fn ctrl_btn(
    key: &str,
    label: &str,
    icon: &'static rune::Pixels,
    box_sz: f32,
    icon_sz: f32,
) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(box_sz)
        .h(box_sz)
        .items_center()
        .justify_center()
        .pixels(slot_bg(box_sz))
        .child(el().w(icon_sz).h(icon_sz).pixels(icon));
    hud::with_tip(base, label)
}

fn collapse_btn(s: &State, sz: f32, isz: f32) -> El {
    let label = if s.collapsed { "Развернуть" } else { "Свернуть" };
    let icon = if s.collapsed {
        assets::royal_icon_collapse_down()
    } else {
        assets::royal_icon_collapse()
    };
    ctrl_btn("hud-collapse", label, icon, sz, isz).on_press(|s: &mut State| hud::toggle_collapse(s))
}

fn pin_btn(s: &State, sz: f32, isz: f32) -> El {
    let label = if s.pinned { "Открепить" } else { "Закрепить" };
    let icon = if s.pinned {
        assets::royal_icon_pin()
    } else {
        assets::royal_icon_pin_open()
    };
    ctrl_btn("hud-pin", label, icon, sz, isz).on_press(|s: &mut State| {
        s.pinned = !s.pinned;
        crate::save_hud_ui(s.pinned, s.collapsed);
    })
}

fn close_btn(sz: f32, isz: f32) -> El {
    ctrl_btn("hud-close", "Закрыть LootTrack", assets::royal_icon_close(), sz, isz)
        .on_press(|s: &mut State, tx: &mut Tx| hud::request_quit(s, tx))
}

/// Кнопка «О программе» в стиле квадратной плитки slotN.png (развёрнутый Royal).
fn info_btn(sz: f32, isz: f32) -> El {
    let base = row()
        .key("hud-info")
        .label("О программе")
        .role("button")
        .focusable(true)
        .w(sz)
        .h(sz)
        .items_center()
        .justify_center()
        .pixels(slot_bg(sz))
        .child(hud::info_glyph(isz, R_CREAM));
    hud::with_tip(base, "О программе").on_press(|_: &mut State| crate::open_info_window())
}

/// Маленькая «i» в полосе royal_header_mini компактного Royal (14×14).
fn info_mini_btn() -> El {
    let base = row()
        .key("hud-info")
        .label("О программе")
        .role("button")
        .focusable(true)
        .w(14.0)
        .h(14.0)
        .radius(7.0)
        .items_center()
        .justify_center()
        .hover(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 })
        .child(hud::info_glyph(11.0, R_CREAM));
    hud::with_tip(base, "О программе").on_press(|_: &mut State| crate::open_info_window())
}

/// Глянцевая кнопка «Пауза» (красная) / «Продолжить»-«Играть» (зелёная).
/// variant: 0 = lg 172×34, 1 = sm 76×28 (компакт вертикальный).
fn pause_btn(s: &State, variant: u8) -> El {
    let paused = s.stats.paused;
    let (w, h, tex, label, style, glyph_sz, gap) = match variant {
        0 => (
            172.0,
            34.0,
            if paused {
                assets::royal_btn_play_green_lg()
            } else {
                assets::royal_btn_pause_red_lg()
            },
            if paused { "Продолжить" } else { "Пауза" },
            theme::royal_btn(),
            12.0,
            4.5,
        ),
        _ => (
            76.0,
            28.0,
            if paused {
                assets::royal_btn_play_green_sm()
            } else {
                assets::royal_btn_pause_red_sm()
            },
            if paused { "Играть" } else { "Пауза" },
            theme::royal_btn_sm(),
            9.0,
            3.5,
        ),
    };
    let glyph = if paused {
        hud::play_glyph(glyph_sz, R_BTN_TEXT)
    } else {
        hud::pause_glyph(glyph_sz, R_BTN_TEXT)
    };
    let base = row()
        .key("hud-pause")
        .label(label)
        .role("button")
        .focusable(true)
        .w(w)
        .h(h)
        .items_center()
        .justify_center()
        .pixels(tex)
        .child(
            row()
                .items_center()
                .gap(gap)
                .child(glyph)
                .child(t(el2(label), style, R_BTN_TEXT)),
        );
    hud::with_tip(base, label).on_press(|_: &mut State| crate::toggle_pause())
}

/// В Rune `text` принимает String/&str напрямую; хелпер для явного владения.
fn el2(s: &str) -> String {
    s.to_string()
}

fn menu_tile(
    key: &str,
    label: &str,
    icon: &'static rune::Pixels,
    tile: f32,
    isz: f32,
) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(tile)
        .h(tile)
        .items_center()
        .justify_center()
        .pixels(slot_bg(tile))
        .child(el().w(isz).h(isz).pixels(icon));
    hud::with_tip(base, label)
}

fn menu_unknown(tile: f32, isz: f32) -> El {
    menu_tile("hud-unknown", "Открыть неизвестные", assets::unknown(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Unknown);
            crate::open_panel();
        },
    )
}

fn menu_prices(tile: f32, isz: f32) -> El {
    menu_tile("hud-prices", "Открыть цены", assets::prices(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Prices);
            crate::open_panel();
        },
    )
}

fn reset_btn(sz: f32, isz: f32) -> El {
    ctrl_btn("hud-reset", "Сбросить сессию", assets::reset(), sz, isz).on_press(|s: &mut State| {
        s.confirm_reset = true;
    })
}

fn menu_reset(tile: f32, isz: f32) -> El {
    menu_tile("hud-reset", "Сбросить сессию", assets::reset(), tile, isz).on_press(
        |s: &mut State| {
            s.confirm_reset = true;
        },
    )
}

fn menu_settings(tile: f32, isz: f32) -> El {
    menu_tile("hud-settings", "Открыть настройки", assets::settings(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::select(s, Section::Settings);
            crate::open_panel();
        },
    )
}

fn menu_items(tile: f32, isz: f32) -> El {
    menu_tile("hud-items", "Открыть предметы", assets::items(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::open_current(s);
        },
    )
}

fn menu_analytics(tile: f32, isz: f32) -> El {
    menu_tile("hud-analytics", "Аналитика и история", assets::analytics(), tile, isz).on_press(
        |s: &mut State| {
            crate::panel::open_analytics(s);
        },
    )
}

fn menu_row(tile: f32, isz: f32) -> El {
    row()
        .key("royal-menu")
        .w_full()
        .h(tile)
        .items_center()
        .justify_center()
        .gap(5.0)
        .child(menu_unknown(tile, isz))
        .child(menu_prices(tile, isz))
        .child(menu_reset(tile, isz))
        .child(menu_settings(tile, isz))
        .child(menu_items(tile, isz))
        .child(menu_analytics(tile, isz))
}

struct RRow {
    key: &'static str,
    name: &'static str,
    value: String,
    icon: Option<&'static rune::Pixels>,
    cat: Option<usize>,
}

fn summary_rows(s: &State) -> Vec<RRow> {
    let mut rows = vec![
        RRow {
            key: "total",
            name: "ВСЕГО",
            value: hud::money_short(s.stats.total),
            icon: Some(assets::gold()),
            cat: None,
        },
        RRow {
            key: "rate",
            name: "В ЧАС",
            value: format!("{}/ч", hud::money_short(s.stats.rate)),
            icon: Some(assets::gold()),
            cat: None,
        },
    ];
    if s.exp_hud {
        rows.push(RRow {
            key: "exp",
            name: "ОПЫТ",
            value: hud::money_short(s.stats.exp),
            icon: Some(assets::exp()),
            cat: None,
        });
        rows.push(RRow {
            key: "exp_rate",
            name: "ОПЫТ В ЧАС",
            value: format!("{}/ч", hud::money_short(s.stats.exp_rate)),
            icon: Some(assets::exp()),
            cat: None,
        });
    }
    rows.push(RRow {
        key: "time",
        name: "ВРЕМЯ",
        value: hud::duration(s.stats.elapsed),
        icon: Some(assets::time()),
        cat: None,
    });
    rows
}

fn category_rows(s: &State) -> [RRow; 6] {
    let (gold, trophies, resources, gear, consumables, cards, _rate) = hud::stat_values(s);
    [
        RRow { key: "gold", name: "ЗОЛОТОМ", value: hud::money_short(gold), icon: Some(assets::gold()), cat: Some(0) },
        RRow { key: "trophy", name: "ТРОФЕЯМИ", value: hud::money_short(trophies), icon: Some(assets::trophy()), cat: Some(1) },
        RRow { key: "resource", name: "РЕСУРСАМИ", value: hud::money_short(resources), icon: Some(assets::resource()), cat: Some(2) },
        RRow { key: "gear", name: "ЭКИПИРОВКОЙ", value: hud::money_short(gear), icon: Some(assets::gear()), cat: Some(3) },
        RRow { key: "consumable", name: "РАСХОДНИКАМИ", value: hud::money_short(consumables), icon: Some(assets::consumable()), cat: Some(4) },
        RRow { key: "card", name: "КАРТАМИ", value: hud::money_short(cards), icon: Some(assets::card()), cat: Some(5) },
    ]
}

fn v_divider() -> El {
    el()
        .w(1.0)
        .h(32.0)
        .fill(Color { r: 0.470, g: 0.321, b: 0.157, a: 0.42 })
}

fn table_row_normal(_s: &State, i: usize, r: &RRow) -> El {
    row()
        .key(format!("royal-row-{i}"))
        .w_full()
        .h(34.0)
        .items_center()
        .child(
            row()
                .w(124.0)
                .h(34.0)
                .items_center()
                .pl(12.0)
                .child(t(r.name, theme::royal_name(), R_BROWN)),
        )
        .child(v_divider())
        .child(
            row()
                .w(43.0)
                .h(34.0)
                .items_center()
                .justify_center()
                .child(match r.icon {
                    Some(icon) => el().w(26.0).h(26.0).pixels(icon),
                    None => el().w(26.0).h(26.0),
                }),
        )
        .child(v_divider())
        .child(
            row()
                .grow(1.0)
                .h(34.0)
                .items_center()
                .justify_end()
                .pr(14.0)
                .child(t(r.value.clone(), theme::royal_value(), R_BROWN)),
        )
}

fn table_vertical(s: &State) -> El {
    let mut table = col()
        .key("royal-table")
        .w(320.0)
        .h(if s.exp_hud { 422.0 } else { 354.0 })
        .pixels(if s.exp_hud {
            assets::royal_table_vertical_exp()
        } else {
            assets::royal_table_vertical()
        })
        .pt(24.0)
        .pb(24.0)
        .px(12.0);
    let sums = summary_rows(s);
    let mut row_index = 0usize;
    for r in &sums {
        table = table.child(table_row_normal(s, row_index, r));
        row_index += 1;
    }
    for r in category_rows(s).iter() {
        table = table.child(table_row_normal(s, row_index, r));
        row_index += 1;
    }
    table
}

fn ribbon_pause_normal() -> El {
    row()
        .key("royal-pause-ribbon")
        .w(176.0)
        .h(32.0)
        .pixels(assets::royal_ribbon_pause())
        .items_center()
        .justify_center()
        .child(t("ПАУЗА", theme::royal_ribbon(), R_BTN_TEXT))
        .absolute(92.0, 78.0)
}

fn ribbon_pause_small() -> El {
    row()
        .key("royal-pause-ribbon-sm")
        .w(64.0)
        .h(16.0)
        .pixels(assets::royal_ribbon_pause_small())
        .items_center()
        .justify_center()
        .child(t("ПАУЗА", theme::royal_ribbon_small(), R_BTN_TEXT))
        .absolute(12.0, 21.0)
}

fn header_normal(_s: &State) -> El {
    row()
        .key("header")
        .w_full()
        .h(38.0)
        .pixels(assets::royal_header_bar())
        .items_center()
        .px(5.0)
        .child(el().w(48.0).h(38.0))
        .child(
            row()
                .grow(1.0)
                .items_center()
                .justify_center()
                .child(t("LOOTTRACK", theme::royal_header(), R_CREAM)),
        )
        .child(
            row()
                .w(48.0)
                .h(38.0)
                .items_center()
                .justify_end()
                .child(close_btn(24.0, 16.0)),
        )
}

fn toolbar_normal(s: &State) -> El {
    row()
        .key("royal-toolbar")
        .w_full()
        .h(22.0)
        .items_center()
        .justify_end()
        .pr(8.0)
        .gap(3.0)
        .child(info_btn(22.0, 14.0))
        .child(collapse_btn(s, 22.0, 15.0))
        .child(pin_btn(s, 22.0, 15.0))
}

// ===================== вертикальный обычный =====================
fn v_normal(s: &State) -> El {
    let mut root = col()
        .key("royal-v")
        .w_full()
        .h_full()
        .pixels(if s.exp_hud {
            assets::royal_frame_vertical_exp()
        } else {
            assets::royal_frame_vertical()
        })
        .px(16.0)
        .pt(11.0)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(header_normal(s))
        .child(el().h(4.0))
        .child(toolbar_normal(s))
        .child(el().h(9.0))
        .child(row().w_full().justify_center().child(table_vertical(s)));
    root = root
        .child(el().h(12.0))
        .child(menu_row(32.0, 20.0))
        .child(el().h(8.0))
        .child(row().w_full().justify_center().child(pause_btn(s, 0)))
        .child(el().grow(1.0));
    if s.stats.paused {
        root.push_child(ribbon_pause_normal());
    }
    root
}

// ===================== вертикальный компакт =====================
fn compact_row(
    icon: Option<&'static rune::Pixels>,
    value: String,
    icon_sz: f32,
    h: f32,
    style: TextStyle,
    fill: Option<Color>,
) -> El {
    let row_el = row()
        .w_full()
        .h(h)
        .items_center()
        .pl(3.0)
        .pr(3.0);
    let row_el = match icon {
        Some(icon) => row_el.child(el().w(icon_sz).h(icon_sz).pixels(icon)),
        None => row_el.child(el().w(icon_sz).h(icon_sz)),
    };
    let row_el = row_el
        .child(el().grow(1.0))
        .child(t(value, style, R_CREAM));
    if let Some(c) = fill {
        row_el.fill(c)
    } else {
        row_el
    }
}

/// Вертикальный компакт 88×446: без пергамента, крупные
/// иконки/значения на тёмной подложке рамки.
fn v_compact(s: &State) -> El {
    let mut root = col()
        .key("royal-vc")
        .w_full()
        .h_full()
        .pixels(if s.exp_hud {
            assets::royal_frame_compact_vertical_exp()
        } else {
            assets::royal_frame_compact_vertical()
        })
        .items_center()
        .px(4.0)
        .pt(6.0)
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(
            row()
                .w(76.0)
                .h(18.0)
                .pixels(assets::royal_header_mini())
                .items_center()
                // Слева такой же спейсер, как кнопка «i» справа, чтобы надпись
                // LOOTTRACK осталась по центру полосы.
                .child(el().w(14.0).h(14.0))
                .child(
                    row()
                        .grow(1.0)
                        .items_center()
                        .justify_center()
                        .child(t("LOOTTRACK", theme::royal_tiny_center(), R_CREAM)),
                )
                .child(info_mini_btn()),
        )
        .child(el().h(4.0));
    let sums = summary_rows(s);
    let main_fill = Color { r: 1.0, g: 0.86, b: 0.58, a: 0.08 };
    let main_count = if s.exp_hud { 4 } else { 2 };
    for r in sums.iter().take(main_count) {
        root = root.child(compact_row(
            r.icon,
            r.value.clone(),
            26.0,
            32.0,
            theme::royal_value_cv_main(),
            Some(main_fill),
        ));
    }
    root = root.child(row().w(80.0).h(10.0).pixels(assets::royal_divider_compact()));
    let mut rest: Vec<(String, &'static rune::Pixels)> = vec![(
        hud::duration_compact(s.stats.elapsed),
        assets::time(),
    )];
    for r in category_rows(s) {
        rest.push((r.value, r.icon.unwrap_or_else(assets::gold)));
    }
    for (i, (value, icon)) in rest.into_iter().enumerate() {
        let fill = if i % 2 == 1 {
            Some(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.035 })
        } else {
            None
        };
        root = root.child(compact_row(
            Some(icon),
            value,
            26.0,
            30.0,
            theme::royal_value_cv(),
            fill,
        ));
    }
    root = root
        .child(el().h(8.0))
        .child(el().w(76.0).h(1.0).fill(Color { r: 0.80, g: 0.64, b: 0.36, a: 0.45 }))
        .child(el().h(8.0))
        .child(
            col()
                .w(80.0)
                .gap(3.0)
                .items_center()
                .child(
                    row()
                        .gap(4.0)
                        .child(
                            ctrl_btn(
                                "hud-analytics",
                                "Аналитика и история",
                                assets::analytics(),
                                24.0,
                                16.0,
                            )
                            .on_press(|s: &mut State| {
                                crate::panel::open_analytics(s);
                            }),
                        )
                        .child(
                            ctrl_btn(
                                "hud-items",
                                "Открыть предметы",
                                assets::items(),
                                24.0,
                                16.0,
                            )
                            .on_press(|s: &mut State| {
                                crate::panel::open_current(s);
                            }),
                        )
                        .child(collapse_btn(s, 24.0, 16.0)),
                )
                .child(
                    row()
                        .gap(4.0)
                        .child(pin_btn(s, 24.0, 16.0))
                        .child(reset_btn(24.0, 16.0))
                        .child(close_btn(24.0, 16.0)),
                ),
        )
        .child(el().h(14.0))
        .child(row().w_full().justify_center().child(pause_btn(s, 1)))
        .child(el().grow(1.0));
    if s.stats.paused {
        root.push_child(ribbon_pause_small());
    }
    root
}

/// Логотип рисуется в отдельном прозрачном окне 128×128 поверх всего;
/// его центр выставляется в левый верхний угол HUD (см. logo_loop).
pub fn logo_window_view(s: &State, _cx: &mut Cx<State>) -> El {
    let base = crate::logo_draw_size();
    let k = if s.scale > 0.0 { s.scale } else { 1.0 };
    let sz = (base * k).clamp(0.0, 128.0);
    if sz <= 0.0 {
        return el().key("logo-win").w_full().h_full().padding(0.0);
    }
    row()
        .key("logo-win")
        .w_full()
        .h_full()
        .padding(0.0)
        .items_center()
        .justify_center()
        .child(el().w(sz).h(sz).pixels(assets::royal_logo()))
}

pub(crate) fn view(s: &State) -> El {
    let (mut root, logo_sz) = if s.collapsed {
        (v_compact(s), 40.0)
    } else {
        (v_normal(s), 72.0)
    };
    crate::set_logo_state(true, logo_sz);
    if s.confirm_reset {
        root.push_child(hud::reset_dialog(s.theme, s.collapsed));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_rows_include_exp_only_when_hud_visible() {
        let on = State { exp_hud: true, ..State::default() };
        let keys: Vec<&str> = summary_rows(&on).iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["total", "rate", "exp", "exp_rate", "time"]);
        let off = State { exp_hud: false, ..State::default() };
        let keys: Vec<&str> = summary_rows(&off).iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["total", "rate", "time"]);
    }

    #[test]
    fn info_buttons_build_with_expected_keys() {
        assert_eq!(info_btn(22.0, 14.0).key_ref(), Some("hud-info"));
        assert_eq!(info_mini_btn().key_ref(), Some("hud-info"));
    }

    #[test]
    fn category_rows_use_instrumental_case() {
        let s = State::default();
        let names: Vec<&str> = category_rows(&s).iter().map(|r| r.name).collect();
        assert_eq!(
            names,
            vec!["ЗОЛОТОМ", "ТРОФЕЯМИ", "РЕСУРСАМИ", "ЭКИПИРОВКОЙ", "РАСХОДНИКАМИ", "КАРТАМИ"]
        );
    }
}
