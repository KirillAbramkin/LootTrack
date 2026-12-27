//! Полноэкранный эффект дорогого дропа: вспышка, кольца и карточка.

use std::time::{Duration, Instant};

use rune::tok::TextStyle;
use rune::{Color, Cx, El, col, el, text};

pub const EXPENSIVE: i64 = 100_000;
pub const DURATION_MS: u64 = 2_200;

/// Радиус зоны в центре экрана, куда не залетают карты (персонаж остаётся виден).
const SAFE_RADIUS: f32 = 300.0;

static SCREEN: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((1920.0, 1080.0));

pub fn set_screen(width: u32, height: u32) {
    if let Ok(mut guard) = SCREEN.lock() {
        *guard = (width.max(1) as f32, height.max(1) as f32);
    }
}

fn screen() -> (f32, f32) {
    SCREEN.lock().map(|guard| *guard).unwrap_or((1920.0, 1080.0))
}

const GOLD: Color = Color { r: 0.95, g: 0.79, b: 0.33, a: 1.0 };
const TEXT: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

/// Одна вспышка дропа. При быстрых подборах (2–3+ дропа в секунду) они
/// живут одновременно, не сбрасывая и не перезапуская друг друга.
#[derive(Clone)]
pub struct FxBurst {
    pub started: Instant,
    pub active_ms: u64,
    pub name: String,
    pub total: i64,
    pub kind: String,
    pub seed: u64,
    pub intensity: f32,
}

impl FxBurst {
    pub(crate) fn progress(&self) -> Option<f32> {
        let elapsed = self.started.elapsed().as_secs_f32();
        let p = elapsed / (self.active_ms as f32 / 1000.0);
        if p >= 1.0 { None } else { Some(p.clamp(0.0, 1.0)) }
    }
}

/// Максимум одновременно живущих вспышек: при потоке дропов старые
/// вытесняются, чтобы не копить сотни элементов и не перегружать кадр.
pub const MAX_BURSTS: usize = 4;

pub struct FxState {
    pub started: Option<Instant>,
    pub name: String,
    pub total: i64,
    pub frame: u64,
    pub screen: (f32, f32),
    /// Базовая длительность из настроек, мс.
    pub duration_ms: u64,
    /// Фактическая длительность последнего дропа, мс.
    pub active_ms: u64,
    /// Глобальный порог показа эффекта.
    pub threshold: i64,
    /// Множитель количества карт/монет.
    pub intensity: f32,
    /// Зерно случайности для картопада (новое на каждый дроп).
    pub seed: u64,
    /// Тип анимации из настроек: none/rings/cards/coins.
    pub kind: String,
    /// Активные вспышки (последние MAX_BURSTS, ещё не доигравшие).
    pub bursts: Vec<FxBurst>,
}

impl Default for FxState {
    fn default() -> Self {
        Self {
            started: None,
            name: String::new(),
            total: 0,
            frame: 0,
            screen: (1920.0, 1080.0),
            duration_ms: DURATION_MS,
            active_ms: DURATION_MS,
            threshold: 0,
            intensity: 1.0,
            seed: 0x9E3779B97F4A7C15,
            kind: String::new(),
            bursts: Vec::new(),
        }
    }
}

impl FxState {
    /// Применяет настройки из `settings.json` без перезапуска.
    pub fn configure(&mut self, threshold: i64, duration_seconds: f32, intensity: f32) {
        self.threshold = threshold.max(0);
        self.duration_ms = ((duration_seconds.max(0.5)) * 1000.0).round() as u64;
        self.active_ms = self.duration_ms;
        self.intensity = intensity.clamp(0.5, 2.0);
    }

    /// Запускает вспышку эффекта; `false` — сумма ниже порога.
    /// Новый дроп добавляется к текущим, а не сбрасывает их.
    pub fn trigger(&mut self, name: &str, total: i64, kind: &str) -> bool {
        if total < self.threshold {
            return false;
        }
        let now = Instant::now();
        self.bursts
            .retain(|b| b.started.elapsed() < Duration::from_millis(b.active_ms));
        let active_ms = if total >= EXPENSIVE {
            self.duration_ms + 2000
        } else {
            self.duration_ms
        };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15)
            ^ (total as u64).wrapping_mul(0xBF58476D1CE4E5B9)
            ^ self.bursts.len() as u64;
        let kind = kind.to_ascii_lowercase();
        self.bursts.push(FxBurst {
            started: now,
            active_ms,
            name: name.to_string(),
            total,
            kind: kind.clone(),
            seed,
            intensity: self.intensity,
        });
        if self.bursts.len() > MAX_BURSTS {
            let drop_n = self.bursts.len() - MAX_BURSTS;
            self.bursts.drain(0..drop_n);
        }
        self.started = Some(now);
        self.name = name.to_string();
        self.total = total;
        self.kind = kind;
        self.frame = 0;
        self.seed = seed;
        self.active_ms = active_ms;
        true
    }

    /// Предпросмотр не зависит от пользовательского порога.
    pub fn trigger_preview(&mut self, name: &str, total: i64, kind: &str) -> u64 {
        let threshold = self.threshold;
        self.threshold = 0;
        let fired = self.trigger(name, total, kind);
        self.threshold = threshold;
        if fired { self.active_ms } else { 0 }
    }

    /// Очищает состояние после завершения эпизода анимации.
    pub fn clear(&mut self) {
        self.bursts.clear();
        self.started = None;
        self.frame = 0;
    }
}

/// Сколько карт/монет рисовать при данной интенсивности.
pub fn card_count(intensity: f32) -> usize {
    (18.0 * intensity.clamp(0.5, 2.0)).round().clamp(4.0, 36.0) as usize
}

pub fn coin_count(intensity: f32) -> usize {
    (24.0 * intensity.clamp(0.5, 2.0)).round().clamp(6.0, 48.0) as usize
}

fn money(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
}

fn ease_out(p: f32) -> f32 {
    1.0 - (1.0 - p).powi(3)
}

fn ring(p: f32, index: f32, size: f32, prefix: &str) -> El {
    // Три кольца расходятся с разной задержкой и гаснут.
    let t = ((p - index * 0.08) / (1.0 - index * 0.08)).clamp(0.0, 1.0);
    let diameter = 180.0 + ease_out(t) * (size * 0.9);
    let alpha = (1.0 - t) * 0.45;
    col()
        .key(format!("fx-{prefix}-ring-{index}"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .child(
            el()
                .w(diameter)
                .h(diameter)
                .radius(diameter / 2.0)
                .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
                .border_sides(
                    [2.0; 4],
                    Color { r: GOLD.r, g: GOLD.g, b: GOLD.b, a: alpha },
                ),
        )
}

fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
    x ^ (x >> 31)
}

fn unit(seed: u64, n: u64) -> f32 {
    (mix64(seed.wrapping_add(n.wrapping_mul(0x9E3779B97F4A7C15))) >> 40) as f32
        / ((1u64 << 24) as f32)
}

/// Игровая карта — настоящая иконка из игры.
fn playing_card(width: f32, height: f32, alpha: f32) -> El {
    el()
        .key("fx-card")
        .w(width)
        .h(height)
        .radius(6.0)
        .pixels(crate::assets::card())
        .opacity(alpha)
}

/// Картопад для дорогих дропов: «случайные» колонки по всей ширине.
fn card_rain(p: f32, count: usize, seed: u64, prefix: &str) -> Vec<El> {
    let (width, height) = screen();
    let width = width.max(640.0);
    let height = height.max(480.0);
    let center_x = width * 0.5;
    let center_y = height * 0.5;
    let mut cards = Vec::new();
    for i in 0..count.max(1) {
        let n = (i as u64) * 4;
        let fx = unit(seed, n);
        let fs = unit(seed, n + 1);
        let fp = unit(seed, n + 2);
        let x = 10.0 + fx * (width - 90.0);
        let speed = 0.75 + fs * 0.65;
        let phase = (p * speed + fp) % 1.0;
        let y = -160.0 + phase * (height + 320.0);
        // Не залетаем в круг вокруг персонажа.
        let card_cx = x + 35.0;
        let card_cy = y + 48.0;
        if (card_cx - center_x).hypot(card_cy - center_y) < SAFE_RADIUS {
            continue;
        }
        let alpha = (1.0 - p * 0.55).clamp(0.0, 1.0) * 0.95;
        cards.push(
            col()
                .key(format!("fx-{prefix}-card-{i}"))
                .absolute(x, y)
                .w(64.0)
                .h(64.0)
                .child(playing_card(64.0, 64.0, alpha)),
        );
    }
    cards
}

/// Монетный дождь: золотые монеты по всей ширине, без центра.
fn coin_rain(p: f32, count: usize, seed: u64, prefix: &str) -> Vec<El> {
    let (width, height) = screen();
    let width = width.max(640.0);
    let height = height.max(480.0);
    let center_x = width * 0.5;
    let center_y = height * 0.5;
    let mut coins = Vec::new();
    for i in 0..count.max(1) {
        let n = (i as u64) * 4;
        let fx = unit(seed, n);
        let fs = unit(seed, n + 1);
        let fp = unit(seed, n + 2);
        let size = 18.0 + (n % 3) as f32 * 6.0;
        let x = 10.0 + fx * (width - size - 20.0);
        let speed = 0.7 + fs * 0.7;
        let phase = (p * speed + fp) % 1.0;
        let y = -80.0 + phase * (height + 160.0);
        if (x + size / 2.0 - center_x).hypot(y + size / 2.0 - center_y) < SAFE_RADIUS {
            continue;
        }
        let alpha = (1.0 - p * 0.5).clamp(0.0, 1.0);
        coins.push(
            el()
                .key(format!("fx-{prefix}-coin-{i}"))
                .absolute(x, y)
                .w(size)
                .h(size)
                .pixels(crate::assets::gold())
                .opacity(alpha),
        );
    }
    coins
}

pub fn view(s: &crate::hud::State, _: &mut Cx<crate::hud::State>) -> El {
    let active: Vec<&FxBurst> = s
        .fx
        .bursts
        .iter()
        .filter(|b| b.started.elapsed() < Duration::from_millis(b.active_ms))
        .collect();
    let Some(latest) = active.last().copied() else {
        return el().key("fx-empty").w_full().h_full();
    };
    let burst_n = active.len();
    // При потоке дропов делим частицы между вспышками, чтобы кадр не рос.
    let share = match burst_n {
        0 | 1 => 1.0,
        2 => 0.75,
        _ => 0.5,
    };
    let mut root = col().key("fx-root").w_full().h_full();
    for (bi, burst) in active.iter().enumerate() {
        let Some(p) = burst.progress() else { continue };
        let prefix = format!("b{bi}");
        root = root
            .child(ring(p, 0.0, 1400.0, &prefix))
            .child(ring(p, 1.0, 1300.0, &prefix))
            .child(ring(p, 2.0, 1200.0, &prefix));
        match burst.kind.as_str() {
            "cards" => {
                let count = ((card_count(burst.intensity) as f32 * share).round() as usize).max(4);
                for card in card_rain(p, count, burst.seed, &prefix) {
                    root.push_child(card);
                }
            }
            "coins" => {
                let count = ((coin_count(burst.intensity) as f32 * share).round() as usize).max(5);
                for coin in coin_rain(p, count, burst.seed, &prefix) {
                    root.push_child(coin);
                }
            }
            _ => {}
        }
    }
    let p = latest.progress().unwrap_or(0.0);
    let fade = (1.0 - p).powf(1.6);
    let card_alpha = (fade * 2.2).min(1.0);
    let banner_size = 46.0 + ease_out((p * 3.0).min(1.0)) * 18.0;
    let (_, screen_h) = screen();
    root.push_child(
        col()
            .key("fx-banner")
            .absolute(0.0, (screen_h * 0.18).max(32.0))
            .w_full()
            .items_center()
            .gap(6.0)
            .child(
                text("ДОРОГОЙ ДРОП")
                    .font(TextStyle::new(13.0, 700.0).tracking(1.6))
                    .color(Color { r: GOLD.r, g: GOLD.g, b: GOLD.b, a: card_alpha }),
            )
            .child(
                text(format!("+{}", money(latest.total)))
                    .font(TextStyle::new(banner_size, 800.0).features("'tnum' 1"))
                    .color(Color { r: TEXT.r, g: TEXT.g, b: TEXT.b, a: card_alpha }),
            )
            .child(
                text(latest.name.clone())
                    .font(TextStyle::new(20.0, 600.0))
                    .color(Color { r: TEXT.r, g: TEXT.g, b: TEXT.b, a: card_alpha }),
            )
            .child(
                col()
                    .key("fx-plate")
                    .w(520.0)
                    .h(2.0)
                    .radius(1.0)
                    .fill(Color { r: GOLD.r, g: GOLD.g, b: GOLD.b, a: card_alpha * 0.7 }),
            ),
    );
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_blocks_cheap_drops() {
        let mut fx = FxState::default();
        fx.configure(1000, 2.2, 1.0);
        assert!(!fx.trigger("дешёвый", 500, "cards"));
        assert!(fx.started.is_none());
        assert!(fx.trigger("дорогой", 1000, "cards"));
        assert!(fx.started.is_some());
    }

    #[test]
    fn rapid_drops_keep_bursts_and_cap_them() {
        let mut fx = FxState::default();
        fx.configure(0, 2.2, 1.0);
        for i in 0..10 {
            assert!(fx.trigger(&format!("дроп-{i}"), 1000, "cards"));
        }
        assert_eq!(fx.bursts.len(), MAX_BURSTS);
        assert_eq!(fx.name, "дроп-9");
        assert_eq!(fx.total, 1000);
        assert_eq!(fx.active_ms, 2200);
        assert_eq!(fx.bursts.last().map(|b| b.name.as_str()), Some("дроп-9"));
        for b in &fx.bursts {
            assert_eq!(b.active_ms, 2200);
        }
    }

    #[test]
    fn cheap_drop_does_not_create_burst() {
        let mut fx = FxState::default();
        fx.configure(100, 2.2, 1.0);
        assert!(!fx.trigger("дешёвый", 50, "cards"));
        assert!(fx.bursts.is_empty());
        assert!(fx.started.is_none());
    }

    #[test]
    fn duration_grows_for_expensive_drop() {
        let mut fx = FxState::default();
        fx.configure(0, 3.0, 1.0);
        fx.trigger("обычный", 1000, "cards");
        assert_eq!(fx.active_ms, 3000);
        fx.trigger("дорогой", EXPENSIVE, "cards");
        assert_eq!(fx.active_ms, 5000);
    }

    #[test]
    fn intensity_scales_counts() {
        assert!(card_count(0.5) < card_count(1.0));
        assert!(card_count(1.0) < card_count(2.0));
        assert!(coin_count(0.5) < coin_count(2.0));
        assert_eq!(card_count(0.0), card_count(0.5));
        assert_eq!(coin_count(9.0), coin_count(2.0));
    }
}