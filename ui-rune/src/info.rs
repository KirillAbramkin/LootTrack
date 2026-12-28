//! Окно «О программе» и общий текст для карточки «О ПРОГРАММЕ» в настройках.
//!
//! Текст один для HUD-окна и панели: `message_content()`. Кнопка «i» на HUD
//! открывает отдельное окно `info::view` (см. `crate::open_info_window`),
//! карточка в «Настройки → Основные» встраивает тот же `message_content()`.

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

pub const TITLE_TEXT: &str = "LOOTTRACK — от игрока для игроков";
pub const GREETING: &str =
    "Привет! Я — автор LootTrack, и я сделал этот трекер для игроков Royal Quest.";
pub const STORY: &str =
    "Сначала я собрал его для себя — чтобы не считать золото, трофеи и опыт в блокноте, — а потом доработал для всех: добавил распознавание чата (OCR), базу цен и предметов, аналитику, удобные настройки и десятки обновлений. За программой — месяцы работы и постоянные доработки.";
pub const FREE: &str = "LootTrack бесплатный, без рекламы и подписок — и таким он останется.";
pub const THANKS_INTRO: &str =
    "Если трекер помогает тебе фармить и экономит время, ты можешь отблагодарить меня и отправить что-нибудь ценное письмом на игровую почту:";
pub const SERVER_PHOENIX: &str = "• Сервер Феникс — Гаубица";
pub const SERVER_HELIOS: &str = "• Сервер Гелиос — ActiveBaby";
pub const OPTIONAL: &str =
    "Это совсем не обязательно — программа работает для всех одинаково. Но каждая благодарность — это лучший стимул продолжать развитие и делать LootTrack ещё удобнее.";
pub const SUPPORT: &str =
    "А если хочешь помочь бесплатно — поставь звезду на GitHub и расскажи о трекере друзьям и соклановцам.";
pub const FAREWELL: &str = "Спасибо, что пользуешься LootTrack. Удачного фарма!";

// Палитра в стиле панели (OpenCode): тёмный плоский фон, нейтральные карточки.
const BG: Color = Color { r: 0.071, g: 0.071, b: 0.078, a: 1.0 };
const CARD: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.045 };
const TEXT: Color = Color { r: 0.925, g: 0.925, b: 0.935, a: 1.0 };
const BODY_COLOR: Color = Color { r: 0.820, g: 0.820, b: 0.850, a: 1.0 };
const DIM: Color = Color { r: 0.545, g: 0.545, b: 0.575, a: 1.0 };
const ACCENT: Color = Color { r: 0.953, g: 0.850, b: 0.590, a: 1.0 };
const SERVER_COLOR: Color = Color { r: 0.965, g: 0.900, b: 0.740, a: 1.0 };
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
        .h(38.0)
        .padding(12.0)
        .radius(10.0)
        .fill(CARD)
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
        )
        .hover(BTN_HOVER)
        .child(text(label.to_string()).font(BTN_FONT).color(color))
}

/// Общий текст «О программе»: используется в окне и в карточке настроек.
pub fn message_content() -> El {
    col()
        .key("about-content")
        .w_full()
        .max_w(860.0)
        .gap(10.0)
        .child(
            text(TITLE_TEXT)
                .key("about-title")
                .font(TITLE_FONT)
                .color(ACCENT)
                .w_full()
                .wrap(),
        )
        .child(para(GREETING))
        .child(para(STORY))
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
        .child(para(OPTIONAL))
        .child(para(SUPPORT))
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
                    text(format!("Версия {}", crate::update::APP_VERSION))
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
            STORY,
            FREE,
            THANKS_INTRO,
            SERVER_PHOENIX,
            SERVER_HELIOS,
            OPTIONAL,
            SUPPORT,
            GITHUB_URL,
            FAREWELL,
        ]
        .join("\n");
        assert!(TITLE_TEXT.contains("от игрока для игроков"));
        assert!(SERVER_PHOENIX.starts_with("• Сервер Феникс — Гаубица"));
        assert!(SERVER_HELIOS.starts_with("• Сервер Гелиос — ActiveBaby"));
        assert!(SUPPORT.contains("звезду на GitHub"));
        assert!(all.contains("https://github.com/KirillAbramkin/LootTrack"));
        assert!(!all.contains("Неваляшка"));
        assert!(!all.contains("Telegram"));
        assert!(!all.contains("@abram_kv"));
    }

    #[test]
    fn about_content_and_window_view_build() {
        assert_eq!(message_content().key_ref(), Some("about-content"));
        assert_eq!(window_view().key_ref(), Some("info-root"));
    }
}
