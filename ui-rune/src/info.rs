//! Окно «О программе» и общий текст для карточки «О ПРОГРАММЕ» в разделе «Инфо».
//!
//! Текст один для HUD-окна и панели: `message_content()`. Кнопка «i» на HUD
//! открывает отдельное окно `info::view` (см. `crate::open_info_window`),
//! раздел панели «Инфо» (пункт навигации рядом с «Настройками») встраивает тот же
//! `message_content()`.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, ScrollSpec, Tx, col, el, row, text};

use crate::hud::State;

/// Размер окна «О программе» (логические px при масштабе 100%).
pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 640.0;
/// Заголовок окна (по нему окно центрируется и масштабируется в main.rs).
pub const WINDOW_TITLE: &str = "LootTrack — о программе";

/// Ссылка на репозиторий LootTrack (открывается кнопкой «Открыть GitHub»).
pub const GITHUB_URL: &str = "https://github.com/KirillAbramkin/LootTrack";

pub const TITLE_TEXT: &str = "LootTrack — от игрока для игроков";
pub const GREETING: &str =
    "Привет! Я в Royal Quest с 2012 года — и все эти годы мечтал о трекере, который считает фарм за меня. Не дождался — сделал сам. Один, по вечерам после работы. Бывает, засиживаюсь до ночи: не могу остановиться.";
pub const FREE: &str =
    "LootTrack бесплатный и останется таким: без рекламы, подписок и платных функций. Я делаю его не ради денег — просто хотел, чтобы такой инструмент был у каждого.";
pub const THANKS_INTRO: &str =
    "Если он экономит тебе время, ты можешь сказать мне «спасибо» письмом с чем-нибудь ценным на игровую почту:";
pub const SERVER_PHOENIX: &str = "• Сервер Феникс — Гаубица";
pub const SERVER_HELIOS: &str = "• Сервер Гелиос — ActiveBaby";
pub const AFTER_THANKS: &str =
    "Даже мелочь — уже поддержка. Это совершенно не обязательно: платных функций нет и не будет, трекер одинаково работает у всех. Признаюсь: пока таких писем не было ни одного. Первое я запомню навсегда.";
pub const SUPPORT_INTRO: &str = "Поддержать можно и бесплатно, за пару секунд:";
pub const SUPPORT_STAR: &str =
    "• поставь звезду на GitHub — так о трекере узнает больше игроков;";
pub const SUPPORT_FEEDBACK: &str =
    "• напиши, чего не хватает или что сломалось, — в issues на GitHub или письмом на игровую почту (ники выше); это напрямую влияет на следующие обновления;";
pub const SUPPORT_FRIENDS: &str = "• расскажи о LootTrack друзьям и согильдийцам.";
pub const FAREWELL: &str = "Спасибо, что пользуешься LootTrack. Удачного фарма!";

// Палитра в стиле панели (OpenCode): тёмный плоский фон, нейтральные карточки.
const BG: Color = Color { r: 0.0044, g: 0.0052, b: 0.0070, a: 1.0 };
const CARD: Color = Color { r: 0.0080, g: 0.0110, b: 0.0176, a: 1.0 };
const CARD_HI: Color = Color { r: 0.0130, g: 0.0185, b: 0.0319, a: 1.0 };
const TEXT: Color = Color { r: 0.8388, g: 0.8714, b: 0.9387, a: 1.0 };
const BODY_COLOR: Color = Color { r: 0.48, g: 0.52, b: 0.60, a: 1.0 };
const DIM: Color = Color { r: 0.3140, g: 0.3613, b: 0.4508, a: 1.0 };
const ACCENT: Color = Color { r: 0.8879, g: 0.5776, b: 0.1070, a: 1.0 };
const SERVER_COLOR: Color = Color { r: 0.90, g: 0.66, b: 0.20, a: 1.0 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };

const TITLE_FONT: TextStyle = TextStyle::new(19.0, 700.0);
const SECTION_FONT: TextStyle = TextStyle::new(12.0, 600.0);
const BODY: TextStyle = TextStyle::new(14.0, 400.0);
const SERVER_FONT: TextStyle = TextStyle::new(14.5, 600.0);
const FINAL_FONT: TextStyle = TextStyle::new(15.0, 600.0);
const BTN_FONT: TextStyle = TextStyle::new(13.0, 600.0);

fn para(content: &str) -> El {
    text(content.to_string())
        .font(BODY)
        .color(BODY_COLOR)
        .w_full()
        .wrap()
        .selectable(true)
}

fn btn(key: &str, label: &str, color: Color) -> El {
    el()
        .key(key)
        .label(label)
        .help(label)
        .role("button")
        .focusable(true)
        .h(34.0)
        .padding(11.0)
        .radius(9.0)
        .fill(CARD)
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.07 })
        .hover_fill(CARD_HI)
        .items_center()
        .child(text(label.to_string()).font(BTN_FONT).color(color))
}

/// Строка версии в шапке окна «О программе».
pub fn version_line() -> String {
    format!("Версия {}", crate::update::APP_VERSION)
}

/// Общий текст «О программе»: используется в окне и в карточке настроек.
pub fn message_content() -> El {
    col()
        .key("about-content")
        .w_full()
        .max_w(860.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(14.0)
                .items_center()
                .child(el().w(64.0).h(64.0).pixels(crate::assets::royal_logo()))
                .child(
                    text(TITLE_TEXT)
                        .key("about-title")
                        .font(TITLE_FONT)
                        .color(ACCENT)
                        .grow(1.0)
                        .wrap(),
                ),
        )
        .child(para(GREETING))
        .child(para(FREE))
        .child(para(THANKS_INTRO))
        .child(
            col()
                .key("about-servers")
                .w_full()
                .gap(4.0)
                .padding(12.0)
                .radius(10.0)
                .fill(CARD)
                .border_gradient(
                    1.0,
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
                )
                .child(
                    text(SERVER_PHOENIX)
                        .key("about-server-phoenix")
                        .font(SERVER_FONT)
                        .color(SERVER_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SERVER_HELIOS)
                        .key("about-server-helios")
                        .font(SERVER_FONT)
                        .color(SERVER_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        )
        .child(para(AFTER_THANKS))
        .child(para(SUPPORT_INTRO))
        .child(
            col()
                .key("about-support")
                .w_full()
                .gap(4.0)
                .child(
                    text(SUPPORT_STAR)
                        .key("about-support-star")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SUPPORT_FEEDBACK)
                        .key("about-support-feedback")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                )
                .child(
                    text(SUPPORT_FRIENDS)
                        .key("about-support-friends")
                        .font(BODY)
                        .color(BODY_COLOR)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        )
        .child(
            col()
                .key("about-github")
                .w_full()
                .gap(6.0)
                .child(
                    text(GITHUB_URL)
                        .key("about-github-url")
                        .font(BODY)
                        .color(ACCENT)
                        .w_full()
                        .wrap_anywhere()
                        .selectable(true),
                )
                .child(
                    btn("about-github-open", "Открыть GitHub", ACCENT)
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            let _ = tx.open_url(GITHUB_URL);
                        }),
                ),
        )
        .child(
            text(FAREWELL)
                .key("about-farewell")
                .font(FINAL_FONT)
                .color(TEXT)
                .w_full()
                .wrap(),
        )
}

/// Содержимое окна «О программе» (без масштабирования — для тестов и сцены).
fn window_view() -> El {
    let mut body = col()
        .key("info-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        // Текст длинный: на маленьком экране/масштабе 150% окно прокручивается.
        .scroll(ScrollSpec { stick_bottom: false });
    body.push_child(message_content());
    col()
        .key("info-root")
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(12.0)
        .radius(14.0)
        .fill(BG)
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
        )
        .on_drag(|_: &mut State, d: &mut rune::Drag, _: &mut Tx| crate::drag_info(*d))
        .child(
            row()
                .key("info-header")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text("LOOTTRACK").font(TITLE_FONT).color(ACCENT))
                .child(text("О программе").font(SECTION_FONT).color(DIM))
                .child(el().grow(1.0))
                .child(
                    text(version_line())
                        .font(SECTION_FONT)
                        .color(DIM),
                )
                .child(
                    btn("info-close", "×", DIM)
                        .help("Закрыть окно «О программе»")
                        .on_press(|_: &mut State, tx: &mut Tx| {
                            tx.close_window();
                        }),
                ),
        )
        .child(body)
}

/// View отдельного окна «О программе».
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.scale);
    window_view()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_text_has_servers_github_stars_and_no_telegram() {
        assert_eq!(WINDOW_TITLE, "LootTrack — о программе");
        assert_eq!((WIDTH, HEIGHT), (560.0, 640.0));
        let all = [
            TITLE_TEXT,
            GREETING,
            FREE,
            THANKS_INTRO,
            SERVER_PHOENIX,
            SERVER_HELIOS,
            AFTER_THANKS,
            SUPPORT_INTRO,
            SUPPORT_STAR,
            SUPPORT_FEEDBACK,
            SUPPORT_FRIENDS,
            GITHUB_URL,
            FAREWELL,
        ]
        .join("\n");
        assert_eq!(TITLE_TEXT, "LootTrack — от игрока для игроков");
        assert!(GREETING.contains("в Royal Quest с 2012 года"));
        assert!(GREETING.contains("Не дождался — сделал сам"));
        assert!(FREE.contains("без рекламы, подписок и платных функций"));
        assert!(AFTER_THANKS.contains("Первое я запомню навсегда"));
        assert!(SUPPORT_INTRO.contains("Поддержать можно и бесплатно"));
        assert!(SUPPORT_STAR.contains("звезду на GitHub"));
        assert!(SUPPORT_FEEDBACK.contains("в issues на GitHub"));
        assert!(SUPPORT_FRIENDS.contains("согильдийцам"));
        assert!(SERVER_PHOENIX.starts_with("• Сервер Феникс — Гаубица"));
        assert!(SERVER_HELIOS.starts_with("• Сервер Гелиос — ActiveBaby"));
        assert!(all.contains("https://github.com/KirillAbramkin/LootTrack"));
        assert!(!all.contains("Неваляшка"));
        assert!(!all.contains("соклановц"));
        assert!(!all.contains("Telegram"));
        assert!(!all.contains("@abram_kv"));
    }

    #[test]
    fn about_content_and_window_view_build() {
        assert_eq!(version_line(), "Версия 1.0.5");
        assert_eq!(message_content().key_ref(), Some("about-content"));
        assert_eq!(window_view().key_ref(), Some("info-root"));
    }
}
