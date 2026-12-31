//! Внешний вид HUD: темп в час, золото, трофеи и кнопки разделов.

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use rune::tok::TextStyle;
use rune::{Color, Cx, El, IconSource, OwnedIcon, Tx, col, el, icon, row, text, TextEdit};

use crate::panel::Section;
use crate::protocol::Stats;
use crate::theme::{self, Theme};

pub const WIDTH: f32 = 360.0;
pub const HEIGHT: f32 = 570.0;
/// Высота обычного HUD при включённых строках «ОПЫТ» и «ОПЫТ В ЧАС».
pub const EXP_HEIGHT: f32 = 640.0;
/// Компактный вертикальный режим: узкая вертикальная полоса (внешний размер окна).
pub const COMPACT_WIDTH: f32 = 88.0;
/// Компактный Glass без строки статуса «ONLINE» и с ровной сеткой кнопок 3×2
/// (расчётная высота содержимого 401 px + 1 px запаса).
pub const COMPACT_HEIGHT: f32 = 402.0;
/// Высота компактного HUD при включённых строках опыта (465 px + 1 px запаса).
pub const COMPACT_EXP_HEIGHT: f32 = 466.0;
/// Компактный Royal Quest: свой фон `royal_frame_compact_vertical` 88×446/510 —
/// размеры окна остаются прежними.
pub const ROYAL_COMPACT_HEIGHT: f32 = 446.0;
pub const ROYAL_COMPACT_EXP_HEIGHT: f32 = 510.0;

/// Размер компактного окна HUD с учётом темы: у Glass — 402/466 (без «ONLINE»),
/// у Royal Quest — 446/510 (под его фоновый PNG).
pub fn compact_size(theme: Theme, exp_hud: bool) -> (f32, f32) {
    match (theme, exp_hud) {
        (Theme::Royal, true) => (COMPACT_WIDTH, ROYAL_COMPACT_EXP_HEIGHT),
        (Theme::Royal, false) => (COMPACT_WIDTH, ROYAL_COMPACT_HEIGHT),
        (_, true) => (COMPACT_WIDTH, COMPACT_EXP_HEIGHT),
        (_, false) => (COMPACT_WIDTH, COMPACT_HEIGHT),
    }
}

const BG: Color = Color { r: 0.05, g: 0.055, b: 0.07, a: 0.62 };
const CARD: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 };
const BTN_HOVER: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 };
const TEXT: Color = Color { r: 0.96, g: 0.96, b: 0.97, a: 1.0 };
const DIM: Color = Color { r: 0.62, g: 0.62, b: 0.65, a: 1.0 };
const GOLD: Color = Color { r: 0.91, g: 0.76, b: 0.35, a: 1.0 };
const OK: Color = Color { r: 0.37, g: 0.82, b: 0.54, a: 1.0 };
const WARN: Color = Color { r: 0.88, g: 0.64, b: 0.23, a: 1.0 };
const DANGER: Color = Color { r: 0.86, g: 0.36, b: 0.36, a: 1.0 };

const TITLE: TextStyle = TextStyle::new(11.0, 700.0).tracking(0.4);
const LABEL: TextStyle = TextStyle::new(9.5, 600.0).tracking(0.3);
const HERO: TextStyle = TextStyle::new(36.0, 700.0)
    .tracking(-0.6)
    .features("'tnum' 1");
const TINY: TextStyle = TextStyle::new(9.0, 600.0);
const SECTION: TextStyle = TextStyle::new(10.5, 600.0);
const BODY: TextStyle = TextStyle::new(12.0, 500.0);
const VALUE: TextStyle = TextStyle::new(15.0, 600.0).features("'tnum' 1");
const STAT_VALUE: TextStyle = TextStyle::new(17.0, 600.0).features("'tnum' 1");
const COMPACT: TextStyle = TextStyle::new(20.0, 700.0).features("'tnum' 1");

fn level_color(level: Level, theme: Theme) -> Color {
    match level {
        Level::Info => c_dim(theme),
        Level::Warn => c_warn(theme),
        Level::Error => c_danger(theme),
        Level::Ok => c_ok(theme),
    }
}

fn c_text(_theme: Theme) -> Color {
    TEXT
}
fn c_dim(_theme: Theme) -> Color {
    DIM
}
fn c_gold(_theme: Theme) -> Color {
    GOLD
}
fn c_ok(_theme: Theme) -> Color {
    OK
}
fn c_warn(_theme: Theme) -> Color {
    WARN
}
fn c_danger(_theme: Theme) -> Color {
    DANGER
}
fn c_hover(_theme: Theme) -> Color {
    BTN_HOVER
}
/// Стилизует плитку/карточку в стиле «Стекло».
fn plate_style(el: El, _theme: Theme) -> El {
    el.fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
    Ok,
}

impl Level {
    fn color(self) -> Color {
        match self {
            Level::Info => DIM,
            Level::Warn => WARN,
            Level::Error => DANGER,
            Level::Ok => OK,
        }
    }
}

/// Лимит очереди анимаций дропа: при переполнении новый дроп перебивает текущую.
pub const FX_QUEUE_LIMIT: usize = 20;

/// Отложенная анимация дропа (очередь HUD, независимая от очереди звуков движка).
#[derive(Clone, Debug, PartialEq)]
pub struct DropFx {
    pub name: String,
    pub total: i64,
    /// Количество предмета в дропе (для «×N» в карточке).
    pub quantity: i64,
    pub kind: String,
    /// Категория предмета из движка (Карта/Трофей/Экипировка/…); пусто — неизвестна.
    pub category: String,
    /// Ники для плашек «Спасибо, <ник>!» (до 3, циклическая ротация).
    pub thanks: Vec<String>,
}

pub struct State {
    pub stats: Stats,
    pub status: String,
    pub status_level: Level,
    pub notice: String,
    pub drops: Vec<(String, i64)>,
    /// Очередь анимаций дропа (FIFO, без схлопывания одинаковых, лимит 20).
    pub fx_queue: VecDeque<DropFx>,
    /// Следующий индекс ника в циклической ротации «Спасибо, <ник>!».
    pub supporters_next: usize,
    /// До какого момента проигрывается текущая анимация (для очереди).
    pub fx_until: Option<Instant>,
    /// Позиция HUD закреплена (замок в шапке).
    pub pinned: bool,
    /// HUD свёрнут в компактную строку.
    pub collapsed: bool,
    /// Полноэкранный эффект дорогого дропа.
    pub fx: crate::fx::FxState,
    /// Тема оформления: стекло или Royal Quest.
    pub theme: Theme,
    /// Масштаб интерфейса HUD и панели: 0.5–1.5 с шагом 0.1.
    pub scale: f32,
    /// Текст подсказки, показанной при наведении на кнопку HUD.
    pub tip: String,
    /// Модалка «сохранить сессию и начать новую» прямо на HUD.
    pub confirm_reset: bool,
    /// Показывать ли строки опыта на HUD (`exp_hud` из `stats`; это
    /// `engine.exp_enabled && engine.exp_hud`). Учёт опыта идёт отдельно.
    pub exp_hud: bool,
    /// Состояние панели: общее с HUD, потому что второй окно рендерит тот же
    /// снимок (неизвестные) и те же ответы команд.
    pub panel: crate::panel::PanelState,
    /// Headless-сцены панели: главное окно рисует `panel::view` вместо HUD.
    /// В живом приложении всегда false.
    pub panel_preview: bool,
    /// Headless-сцена «О программе»: главное окно рисует `info::view`.
    /// В живом приложении всегда false.
    pub info_preview: bool,
    /// Состояние вкладки «Аналитика» (встроенной в единое окно панели).
    pub analytics_win: crate::analytics_window::AnalyticsWindowState,
    /// Состояние системы обновлений (версия, доступное обновление, прогресс).
    pub update: crate::update::UpdateState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            stats: Stats::default(),
            status: "запускаю…".to_string(),
            status_level: Level::Info,
            notice: String::new(),
            drops: Vec::new(),
            fx_queue: VecDeque::new(),
            supporters_next: 0,
            fx_until: None,
            pinned: false,
            collapsed: false,
            fx: crate::fx::FxState::default(),
            theme: Theme::Glass,
            scale: 1.0,
            tip: String::new(),
            confirm_reset: false,
            // Безопасный дефолт до настроек/stats: старый движок без поля
            // `exp_hud` не должен раздувать HUD до высоты с опытом.
            exp_hud: false,
            panel: {
                let mut p = crate::panel::PanelState::default();
                // По умолчанию ники поддержки при ценном дропе показываются.
                p.cfg_supporters_thanks = true;
                p
            },
            panel_preview: false,
            info_preview: false,
            analytics_win: crate::analytics_window::AnalyticsWindowState::default(),
            update: crate::update::UpdateState::default(),
        }
    }
}

/// Показывать ли строки опыта на HUD по настройкам движка:
/// `exp_enabled && exp_hud` (оба по умолчанию true). `None` — в настройках
/// нет ни одного из ключей, состояние не меняем.
fn exp_hud_from_engine(engine: &serde_json::Value) -> Option<bool> {
    let enabled = engine.get("exp_enabled").and_then(|v| v.as_bool());
    let hud = engine.get("exp_hud").and_then(|v| v.as_bool());
    if enabled.is_none() && hud.is_none() {
        return None;
    }
    Some(enabled.unwrap_or(true) && hud.unwrap_or(true))
}

impl State {
    /// Идёт ли сейчас анимация дропа (её окно/время ещё не закончились).
    fn fx_active_now(&self) -> bool {
        self.fx_until.is_some_and(|until| Instant::now() < until)
    }

    /// Кладёт анимацию дропа в очередь (FIFO). Если анимация сейчас не идёт и
    /// очередь пуста — запускает сразу; при переполнении очереди (20) новый дроп
    /// перебивает текущую. Дропы ниже «Порога эффекта» в очередь не попадают.
    /// Следующие ники поддержавших (циклически по списку supporters.json, до `max`).
    fn next_supporters(&mut self, max: usize) -> Vec<String> {
        let list = crate::supporters::list();
        if list.is_empty() || max == 0 {
            return Vec::new();
        }
        let count = max.min(list.len());
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let idx = self.supporters_next % list.len();
            self.supporters_next = self.supporters_next.wrapping_add(1);
            out.push(list[idx].clone());
        }
        out
    }

    fn enqueue_drop_fx(&mut self, name: &str, total: i64, quantity: i64, kind: &str, category: &str, thanks: Vec<String>) {
        if total < self.fx.threshold {
            return;
        }
        // Если идёт анимация или в очереди уже есть ожидающие (граница кадров
        // fx_loop) — новый дроп встаёт в конец очереди, а не обгоняет её.
        let busy = self.fx_active_now() || !self.fx_queue.is_empty();
        if busy {
            if self.fx_queue.len() >= FX_QUEUE_LIMIT {
                self.fx_queue.clear();
                // Переполнение: старые надписи «Спасибо» гаснут вместе с очередью.
                for b in self.fx.bursts.iter_mut() {
                    b.thanks.clear();
                }
                self.start_drop_fx(name, total, quantity, kind, category, &thanks, true);
            } else {
                self.fx_queue.push_back(DropFx {
                    name: name.to_string(),
                    total,
                    quantity: quantity.max(1),
                    kind: kind.to_string(),
                    category: category.to_string(),
                    thanks,
                });
            }
        } else {
            self.start_drop_fx(name, total, quantity, kind, category, &thanks, false);
        }
    }

    fn start_drop_fx(&mut self, name: &str, total: i64, quantity: i64, kind: &str, category: &str, thanks: &[String], replace: bool) {
        let card_only = crate::fx::kind_has_no_effects(kind);
        let cat = if category.trim().is_empty() { None } else { Some(category) };
        let empty: Vec<String> = Vec::new();
        let thanks = if self.fx.thanks_enabled && !card_only { thanks } else { empty.as_slice() };
        self.fx.card_only = card_only;
        if self.fx.trigger_full(name, total, quantity, kind, cat, thanks) {
            let ms = self.fx.active_ms.max(500);
            self.fx_until = Some(Instant::now() + Duration::from_millis(ms));
            crate::show_fx_mode(ms, card_only, replace);
        }
    }

    /// Запускает следующую анимацию из очереди (вызывается из fx_loop по
    /// окончании текущей). Возвращает её длительность в мс, если запустилась.
    pub fn start_next_queued_fx(&mut self) -> Option<u64> {
        while let Some(next) = self.fx_queue.pop_front() {
            let card_only = crate::fx::kind_has_no_effects(&next.kind);
            let cat = if next.category.trim().is_empty() { None } else { Some(next.category.as_str()) };
            let empty: Vec<String> = Vec::new();
            let thanks = if self.fx.thanks_enabled && !card_only { next.thanks.as_slice() } else { empty.as_slice() };
            self.fx.card_only = card_only;
            if self.fx.trigger_full(&next.name, next.total, next.quantity, &next.kind, cat, thanks) {
                let ms = self.fx.active_ms.max(500);
                self.fx_until = Some(Instant::now() + Duration::from_millis(ms));
                return Some(ms);
            }
        }
        self.fx_until = None;
        None
    }

    pub fn apply(&mut self, message: crate::protocol::Message) {
        use crate::protocol::Message;
        match message {
            Message::Stats(s) => {
                self.stats = s;
                let exp_hud = self.stats.exp_hud;
                if exp_hud != self.exp_hud {
                    self.exp_hud = exp_hud;
                    crate::set_hud_size(self.theme, self.collapsed, self.scale, self.exp_hud);
                }
                // Открытая вкладка «Текущая сессия» (живая) обновляется на каждом
                // новом снимке; просмотр сохранённой сессии не перезаписываем.
                if self
                    .panel
                    .session_view
                    .as_ref()
                    .is_some_and(|view| view.current)
                {
                    self.panel.session_view =
                        Some(crate::panel::SessionDetail::from_stats(&self.stats));
                }
                self.status = if self.stats.paused {
                    if self.stats.town_paused && !self.stats.manual_paused {
                        "пауза: город".to_string()
                    } else {
                        "пауза".to_string()
                    }
                } else if self.stats.window_found {
                    "игра на связи".to_string()
                } else {
                    "игра не найдена".to_string()
                };
                self.status_level = if self.stats.paused {
                    Level::Warn
                } else if self.stats.window_found {
                    Level::Ok
                } else {
                    Level::Warn
                };
            }
            Message::Window { found, .. } => {
                self.stats.window_found = found;
                if found {
                    self.status = "игра на связи".to_string();
                    self.status_level = Level::Ok;
                } else {
                    self.status = "игра не найдена".to_string();
                    self.status_level = Level::Warn;
                }
            }
            Message::Notice { text, level } => {
                self.status_level = match level.as_str() {
                    "error" => Level::Error,
                    "warn" => Level::Warn,
                    "ok" => Level::Ok,
                    _ => Level::Info,
                };
                self.notice = text;
            }
            Message::Drop { name, total, quantity, animation, category, .. } => {
                self.drops.push((name.clone(), total));
                if self.drops.len() > 3 {
                    self.drops.remove(0);
                }
                let kind = animation.to_ascii_lowercase();
                let has_effects = !crate::fx::kind_has_no_effects(&kind);
                // «Только карточка» (animation = none/пусто) тоже показывает уведомление,
                // если карточка включена; при выключенной карточке — ничего.
                if total >= self.fx.threshold && (has_effects || self.fx.card_enabled) {
                    let thanks = if self.fx.thanks_enabled && has_effects {
                        self.next_supporters(3)
                    } else {
                        Vec::new()
                    };
                    self.enqueue_drop_fx(&name, total, quantity, &kind, &category, thanks);
                }
            }
            Message::SessionSaved(file) => {
                self.status = format!("сессия сохранена: {file}");
                self.status_level = Level::Info;
            }
            Message::Result { id, ok, data, error } => {
                // Имя pending-команды нужно до apply_result (он удаляет запись из pending):
                // горячие клавиши применяем только после set_settings/reset_settings.
                let pending_cmd = self
                    .panel
                    .pending
                    .iter()
                    .find(|(pid, _)| *pid == id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default();
                self.panel.apply_result(id, ok, &data, &error);
                crate::analytics_window::apply_result(self, id, ok, &data, &error);
                // Встроенная аналитика перечитывается после удаления сессии,
                // очистки истории или смены профиля.
                if self.panel.analytics_stale {
                    self.panel.analytics_stale = false;
                    crate::analytics_window::request_refresh(self);
                }
                if ok {
                    let mut resized = false;
                    if let Some(scale) = data
                        .get("settings")
                        .and_then(|s| s.get("hud"))
                        .and_then(|h| h.get("scale"))
                        .and_then(|v| v.as_f64())
                    {
                        let next = clamp_scale(scale as f32);
                        if (next - self.scale).abs() > 0.001 {
                            self.scale = next;
                            crate::set_panel_scale(next);
                            resized = true;
                        }
                    }
                    if let Some(engine) = data
                        .get("settings")
                        .and_then(|s| s.get("engine"))
                    {
                        if let Some(next) = exp_hud_from_engine(engine) {
                            if next != self.exp_hud {
                                self.exp_hud = next;
                                resized = true;
                            }
                        }
                    }
                    if resized {
                        crate::set_hud_size(self.theme, self.collapsed, self.scale, self.exp_hud);
                    }
                    // Новые горячие клавиши применяются сразу после сохранения/сброса
                    // настроек (без перезапуска). В тестах/без окна — no-op.
                    if matches!(pending_cmd.as_str(), "set_settings" | "reset_settings") {
                        if let Some(settings) = data.get("settings") {
                            if let Err(err) = crate::apply_hotkeys_settings(settings) {
                                self.panel.error = format!("горячие клавиши: {err}");
                                self.panel.status.clear();
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Масштаб интерфейса: 50–150%, шаг 10%.
pub fn clamp_scale(value: f32) -> f32 {
    if !value.is_finite() {
        return 1.0;
    }
    ((value * 10.0).round() / 10.0).clamp(0.5, 1.5)
}

/// 1284500 → «1 284 500» (пробелы как разделители тысяч).
pub fn money(value: i64) -> String {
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

/// Короткая запись для HUD: 999, 1к, 3.6к, 66к, 177к, 1.3кк, 2кк.
pub fn money_short(value: i64) -> String {
    let abs = value.abs();
    if abs < 1_000 {
        return money(value);
    }
    let sign = if value < 0 { "-" } else { "" };
    if abs < 10_000 {
        let text = format!("{:.1}", abs as f64 / 1_000.0);
        return format!("{sign}{}к", text.trim_end_matches(".0"));
    }
    if abs < 1_000_000 {
        let rounded = (abs as f64 / 1_000.0).round() as i64;
        if rounded >= 1_000 {
            return format!("{sign}1кк");
        }
        return format!("{sign}{rounded}к");
    }
    if abs < 1_000_000_000 {
        let text = format!("{:.1}", abs as f64 / 1_000_000.0);
        return format!("{sign}{}кк", text.trim_end_matches(".0"));
    }
    let text = format!("{:.1}", abs as f64 / 1_000_000_000.0);
    format!("{sign}{}ккк", text.trim_end_matches(".0"))
}

pub fn duration(seconds: i64) -> String {
    let h = seconds / 3600;
    let m = seconds % 3600 / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h} ч {m:02} м")
    } else if m > 0 {
        format!("{m} м {s:02} с")
    } else {
        format!("{s} с")
    }
}

/// Короткая запись времени для узкой вертикальной полосы: 8с, 12м34, 2ч05.
pub fn duration_compact(seconds: i64) -> String {
    let h = seconds / 3600;
    let m = seconds % 3600 / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h}ч{m:02}")
    } else if m > 0 {
        format!("{m}м{s:02}")
    } else {
        format!("{s}с")
    }
}

/// Иконки — SVG в стиле Lucide (лицензия ISC), по одному разу на процесс.
struct Icons {
    help: IconSource,
    info: IconSource,
    prices: IconSource,
    settings: IconSource,
    pause: IconSource,
    play: IconSource,
    close: IconSource,
    lock: IconSource,
    unlock: IconSource,
    chevron_up: IconSource,
    chevron_down: IconSource,
    chevron_right: IconSource,
}

fn svg(name: &str, body: &str) -> IconSource {
    let doc = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    );
    IconSource::Dynamic(
        OwnedIcon::from_restricted_svg(name.to_string(), &doc)
            .unwrap_or_else(|err| panic!("иконка {name}: {err:?}")),
    )
}

static ICONS: LazyLock<Icons> = LazyLock::new(|| Icons {
    help: svg(
        "help",
        r#"<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#,
    ),
    info: svg(
        "info",
        r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#,
    ),
    prices: svg(
        "prices",
        r#"<path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r="1"/>"#,
    ),
    settings: svg(
        "settings",
        r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#,
    ),
    pause: svg(
        "pause",
        r#"<rect x="6" y="4" width="4" height="16" rx="1" fill="currentColor" stroke="none"/><rect x="14" y="4" width="4" height="16" rx="1" fill="currentColor" stroke="none"/>"#,
    ),
    play: svg(
        "play",
        r#"<path d="M7 4.5v15l13-7.5z" fill="currentColor" stroke="none"/>"#,
    ),
    close: svg("close", r#"<path d="M18 6 6 18M6 6l12 12"/>"#),
    lock: svg(
        "lock",
        r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 1 1 8 0v4"/>"#,
    ),
    unlock: svg(
        "unlock",
        r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.5-2"/>"#,
    ),
    chevron_up: svg("chevron-up", r#"<path d="m18 15-6-6-6 6"/>"#),
    chevron_down: svg("chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#),
    chevron_right: svg("chevron-right", r#"<path d="m9 18 6-6-6-6"/>"#),
});

fn glyph(source: &IconSource, size: f32, color: Color) -> El {
    icon(source.clone(), size).color(color)
}

/// Иконки play/pause для темы Royal (SVG в цвет текста кнопки).
pub(crate) fn play_glyph(size: f32, color: Color) -> El {
    glyph(&ICONS.play, size, color)
}

pub(crate) fn pause_glyph(size: f32, color: Color) -> El {
    glyph(&ICONS.pause, size, color)
}

/// Иконка «i» для кнопок «О программе» в теме Royal (SVG в цвет текста).
pub(crate) fn info_glyph(size: f32, color: Color) -> El {
    glyph(&ICONS.info, size, color)
}

fn coin(size: f32) -> El {
    el()
        .w(size)
        .h(size)
        .pixels(crate::assets::gold())
}

/// Своя подсказка при наведении: рисуется внутри окна HUD (Rune .help
/// обрезается по границам маленького окна в компактных режимах).
pub(crate) fn with_tip(el: El, text: &str) -> El {
    let text = text.to_string();
    let clear = text.clone();
    el.on_hover_change(move |s: &mut State, inside: bool, _: &mut Tx| {
        if inside {
            if s.tip != text {
                s.tip = text.clone();
                crate::show_tip_window(&s.tip);
            }
        } else if s.tip == clear {
            s.tip.clear();
            crate::show_tip_window("");
        }
    })
}

fn icon_btn_base(key: &str, label: &str, _theme: Theme) -> El {
    row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .w(26.0)
        .h(26.0)
        .radius(7.0)
        .items_center()
        .justify_center()
        .fill(CARD).linear_gradient(PI, [(0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }), (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 })])
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 })
        .hover(BTN_HOVER)
}

fn icon_btn(key: &str, label: &str, source: &IconSource, color: Color, size: f32, theme: Theme) -> El {
    with_tip(icon_btn_base(key, label, theme).child(glyph(source, size, color)), label)
}

fn icon_px_btn(key: &str, label: &str, pixels: &'static rune::Pixels, size: f32, theme: Theme) -> El {
    with_tip(
        icon_btn_base(key, label, theme).child(el().w(size).h(size).pixels(pixels)),
        label,
    )
}

fn plate_tile(base: El, _theme: Theme) -> El {
    base.fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 },
        )
        .hover(BTN_HOVER)
}

fn hud_tile_small(key: &str, source: &IconSource, label: &str, color: Color, theme: Theme) -> El {
    let base = col()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .grow(1.0)
        .h(34.0)
        .items_center()
        .justify_center()
        .gap(1.0)
        .radius(6.0);
    with_tip(plate_tile(base, theme).child(glyph(source, 18.0, color)), label)
}

fn hud_tile_px(key: &str, pixels: &'static rune::Pixels, label: &str, _color: Color, small: bool, theme: Theme) -> El {
    let base = col()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .grow(1.0)
        .h(if small { 34.0 } else { 46.0 })
        .items_center()
        .justify_center()
        .gap(2.0)
        .radius(if small { 6.0 } else { 8.0 });
    with_tip(
        plate_tile(base, theme).child(el().w(if small { 18.0 } else { 22.0 }).h(if small { 18.0 } else { 22.0 }).pixels(pixels)),
        label,
    )
}

/// Кнопка-плитка раздела: иконка сверху, подпись снизу.
fn hud_tile(key: &str, source: &IconSource, label: &str, color: Color, theme: Theme) -> El {
    let base = col()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .grow(1.0)
        .h(46.0)
        .items_center()
        .justify_center()
        .gap(2.0)
        .radius(8.0);
    with_tip(plate_tile(base, theme).child(glyph(source, 22.0, color)), label)
}

/// Кнопка паузы в стиле Glass: нейтральный круг с иконкой «пауза», а на паузе —
/// золотой круг с иконкой «продолжить» (без игровых PNG-кнопок).
fn pause_button_colors(paused: bool) -> (Color, Color, Color) {
    if paused {
        (
            Color { r: 0.91, g: 0.76, b: 0.35, a: 0.95 },
            GOLD,
            Color { r: 0.06, g: 0.065, b: 0.08, a: 1.0 },
        )
    } else {
        (
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.28 },
            TEXT,
        )
    }
}

/// Большая кнопка паузы Glass (48×48).
fn pause_button(paused: bool, town_only: bool, _theme: Theme) -> El {
    let label = if town_only { "Пауза: город" } else if paused { "Продолжить" } else { "Пауза" };
    let (bg, border, fg) = pause_button_colors(paused);
    let icon = if paused {
        glyph(&ICONS.play, 20.0, fg)
    } else {
        glyph(&ICONS.pause, 18.0, fg)
    };
    with_tip(
        row()
            .key("hud-pause")
            .label(label)
            .role("button")
            .focusable(true)
            .w(48.0)
            .h(48.0)
            .radius(24.0)
            .items_center()
            .justify_center()
            .fill(bg)
            .border_gradient(1.0, border, border)
            .hover(BTN_HOVER)
            .child(icon),
        label,
    )
    .on_press(move |_: &mut State| { if !town_only { crate::toggle_pause(); } })
}

/// Малая круглая кнопка паузы Glass для компактного HUD (38×38).
fn pause_button_small(paused: bool, town_only: bool, _theme: Theme) -> El {
    let label = if town_only { "Пауза: город" } else if paused { "Продолжить" } else { "Пауза" };
    let (bg, border, fg) = pause_button_colors(paused);
    let icon = if paused {
        glyph(&ICONS.play, 16.0, fg)
    } else {
        glyph(&ICONS.pause, 14.0, fg)
    };
    with_tip(
        row()
            .key("hud-pause")
            .label(label)
            .role("button")
            .focusable(true)
            .w(38.0)
            .h(38.0)
            .radius(19.0)
            .items_center()
            .justify_center()
            .fill(bg)
            .border_gradient(1.0, border, border)
            .hover(BTN_HOVER)
            .child(icon),
        label,
    )
    .on_press(move |_: &mut State| { if !town_only { crate::toggle_pause(); } })
}

fn dialog_btn(key: &str, label: &str, color: Color, theme: Theme) -> El {
    let base = row()
        .key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .h(28.0)
        .padding(8.0)
        .radius(7.0)
        .items_center()
        .justify_center();
    with_tip(
        plate_style(base, theme)
            .hover(c_hover(theme))
            .child(text(label).font(theme::section(theme)).color(color)),
        label,
    )
}

/// Закрытие приложения (штатный выход с сохранением сессии).
pub fn request_quit(_s: &mut State, tx: &mut Tx) {
    crate::snapshot_positions();
    tx.quit();
}

/// Сброс сессии: движок сохраняет текущую сессию (если есть данные) и начинает новую.
pub fn reset_session(_s: &mut State) {
    crate::send_cmd("reset", None);
}

pub(crate) fn reset_dialog(theme: Theme, compact: bool) -> El {
    let card = plate_style(
        col()
            .key("confirm-reset-card")
            .w(if compact { 80.0 } else { 300.0 })
            .gap(if compact { 5.0 } else { 8.0 })
            .padding(if compact { 6.0 } else { 12.0 })
            .radius(if compact { 8.0 } else { 10.0 }),
        theme,
    )
    .fill(Color { r: 0.13, g: 0.13, b: 0.14, a: 1.0 });
    let card = if compact {
        card.items_center()
            .child(text("Сбросить").font(theme::tiny(theme)).color(c_text(theme)))
            .child(text("сессию?").font(theme::tiny(theme)).color(c_text(theme)))
            .child(
                row()
                    .gap(4.0)
                    .child(
                        dialog_btn("reset-yes", "Да", c_ok(theme), theme)
                            .h(24.0)
                            .padding(4.0)
                            .on_press(|s: &mut State| {
                                s.confirm_reset = false;
                                reset_session(s);
                            }),
                    )
                    .child(
                        dialog_btn("reset-no", "Нет", c_dim(theme), theme)
                            .h(24.0)
                            .padding(4.0)
                            .on_press(|s: &mut State| {
                                s.confirm_reset = false;
                            }),
                    ),
            )
    } else {
        card.child(
            text("Сохранить текущую сессию и начать новую?")
                .font(theme::section(theme))
                .color(c_text(theme)),
        )
        .child(
            row()
                .gap(8.0)
                .child(dialog_btn("reset-yes", "Да", c_ok(theme), theme).on_press(|s: &mut State| {
                    s.confirm_reset = false;
                    reset_session(s);
                }))
                .child(
                    dialog_btn("reset-no", "Отмена", c_dim(theme), theme).on_press(|s: &mut State| {
                        s.confirm_reset = false;
                    }),
                ),
        )
    };
    col()
        .key("confirm-reset")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .fill(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })
        .child(card)
}

pub fn format_money_input(edit: &mut TextEdit) {
    let digits: String = edit.text.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    if edit.text != out {
        edit.text = out;
        edit.set_caret(edit.text.len());
    }
}

pub(crate) fn toggle_collapse(s: &mut crate::hud::State) {
    s.collapsed = !s.collapsed;
    crate::set_hud_size(s.theme, s.collapsed, s.scale, s.exp_hud);
    crate::save_hud_ui(s.pinned, s.collapsed);
}

/// Пора показать «OCR отстаёт»: не на паузе и лаг не меньше 10 с.
pub fn ocr_warning(lag: i64, paused: bool) -> bool {
    !paused && lag >= 10
}

fn category_line(label: &str, value: i64, icon: Option<&'static rune::Pixels>) -> El {    let mut row = row().w_full().items_center().gap(5.0);
    if let Some(icon) = icon {
        row = row.child(el().w(18.0).h(18.0).pixels(icon));
    }
    row.child(text(label).font(SECTION).color(DIM))
        .child(el().grow(1.0))
        .child(text(money_short(value)).font(STAT_VALUE).color(TEXT))
}

fn category_title(label: &str, icon: &'static rune::Pixels) -> El {
    row()
        .items_center()
        .gap(3.0)
        .child(el().w(16.0).h(16.0).pixels(icon))
        .child(text(label).font(TINY).color(DIM))
}

pub(crate) fn stat_values(s: &State) -> (i64, i64, i64, i64, i64, i64, i64) {
    let value = |name: &str| {
        s.stats
            .categories
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| *value)
            .unwrap_or(0)
    };
    let resources = value("Ресурс");
    let gear = value("Оружие") + value("Экипировка");
    let consumables = value("Расходник");
    let trophies = value("Трофей");
    let cards = value("Карта");
    (
        s.stats.gold,
        trophies,
        resources,
        gear,
        consumables,
        cards,
        s.stats.rate,
    )
}

/// Статус HUD в одну строку: переводы строк и повторные пробелы схлопываются.
fn one_line_status(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn header_row(s: &State, status_text: &str, status_color: Color) -> El {
    let theme = s.theme;
    let status_line = one_line_status(status_text);
    row()
        .key("header")
        .w_full()
        .items_center()
        .gap(6.0)
        .child(text("LOOTTRACK").font(theme::title(theme)).color(c_text(theme)))
        .child(el().grow(1.0))
        .child(el().w(7.0).h(7.0).radius(3.5).fill(status_color))
        .child(
            text(status_line.clone())
                .font(theme::section(theme))
                .color(status_color)
                .truncate()
                .help(status_line),
        )
        .child(
            icon_btn("hud-info", "О программе", &ICONS.info, c_dim(theme), 14.0, theme)
                .on_press(|_: &mut State| crate::open_info_window()),
        )
        .child(
            icon_btn("hud-collapse", "Свернуть", &ICONS.chevron_up, c_dim(theme), 13.0, theme)
                .on_press(|s: &mut State| toggle_collapse(s)),
        )
        .child(
            icon_btn(
                "hud-pin",
                if s.pinned { "Открепить" } else { "Закрепить" },
                if s.pinned { &ICONS.lock } else { &ICONS.unlock },
                if s.pinned { c_gold(theme) } else { c_dim(theme) },
                13.0,
                theme,
            )
            .on_press(|s: &mut State| {
                s.pinned = !s.pinned;
                crate::save_hud_ui(s.pinned, s.collapsed);
            }),
        )
        .child(
            icon_btn("hud-close", "Закрыть LootTrack", &ICONS.close, c_danger(theme), 12.0, theme)
                .on_press(|s: &mut State, tx: &mut Tx| request_quit(s, tx)),
        )
}

fn menu_row(small: bool, theme: Theme) -> El {
    row()
        .key("menu")
        .w_full()
        .gap(6.0)
        .child(
            hud_tile_px("hud-unknown", crate::assets::unknown(), "Открыть неизвестные", c_gold(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::select(s, Section::Unknown);
                    crate::open_panel();
                }),
        )
        .child(
            hud_tile_px("hud-prices", crate::assets::prices(), "Открыть цены", c_text(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::select(s, Section::Prices);
                    crate::open_panel();
                }),
        )
        .child(
            hud_tile_px("hud-reset", crate::assets::reset(), "Сбросить сессию", c_danger(theme), small, theme)
                .on_press(|s: &mut State| {
                    s.confirm_reset = true;
                }),
        )
        .child(
            hud_tile_px("hud-settings", crate::assets::settings(), "Открыть настройки", c_text(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::select(s, Section::Settings);
                    crate::open_panel();
                }),
        )
        .child(
            hud_tile_px("hud-items", crate::assets::items(), "Открыть предметы", c_text(theme), small, theme)
                .on_press(|s: &mut State| {
                    crate::panel::open_current(s);
                }),
        )
        .child(
            hud_tile_px(
                "hud-analytics",
                crate::assets::analytics(),
                "Аналитика и история",
                c_gold(theme),
                small,
                theme,
            )
            .on_press(|s: &mut State| {
                crate::panel::open_analytics(s);
            }),
        )
}

fn stat_row(
    theme: Theme,
    label: &str,
    value: i64,
    icon: &'static rune::Pixels,
) -> El {
    row()
        .w_full()
        .h(44.0)
        .padding(8.0)
        .items_center()
        .gap(8.0)
        .radius(10.0)
        .fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 },
        )
        .child(el().w(28.0).h(28.0).pixels(icon))
        .child(text(label).font(theme::body(theme)).color(c_text(theme)))
        .child(el().grow(1.0))
        .child(text(money_short(value)).font(theme::stat_value(theme)).color(c_text(theme)))
        .child(glyph(&ICONS.chevron_right, 11.0, c_dim(theme)))
}

fn stats_card(s: &State) -> El {
    let theme = s.theme;
    let (gold, trophies, resources, gear, consumables, cards, _rate) = stat_values(s);
    col()
        .key("stats")
        .w_full()
        .gap(4.0)
        .child(stat_row(theme, "ЗОЛОТОМ", gold, crate::assets::gold()))
        .child(stat_row(theme, "ТРОФЕЯМИ", trophies, crate::assets::trophy()))
        .child(stat_row(theme, "РЕСУРСАМИ", resources, crate::assets::resource()))
        .child(stat_row(theme, "ЭКИПИРОВКОЙ", gear, crate::assets::gear()))
        .child(stat_row(theme, "РАСХОДНИКАМИ", consumables, crate::assets::consumable()))
        .child(stat_row(theme, "КАРТАМИ", cards, crate::assets::card()))
}

fn stat_cell(label: &str, value: i64, icon: &'static rune::Pixels) -> El {
    col()
        .grow(1.0)
        .gap(1.0)
        .child(category_title(label, icon))
        .child(text(money_short(value)).font(STAT_VALUE).color(TEXT))
}

/// Вертикальный компактный режим: узкая колонка — «Всего», категории, кнопки и пауза.
fn vstrip_base(_theme: Theme, summary: bool) -> El {
    let base = row()
        .w_full()
        .h(30.0)
        .px(3.0)
        .items_center()
        .justify_center()
        .gap(3.0)
        .radius(8.0);
    if summary {
        // Сводные строки «ВСЕГО / В ЧАС» — тёплый золотистый акцент,
        // чтобы их не путать с обычной категорией «ЗОЛОТО».
        base.fill(Color { r: 0.96, g: 0.80, b: 0.42, a: 0.10 })
            .linear_gradient(
                PI,
                [
                    (0.0, Color { r: 0.96, g: 0.80, b: 0.42, a: 0.18 }),
                    (1.0, Color { r: 0.96, g: 0.80, b: 0.42, a: 0.04 }),
                ],
            )
            .border_gradient(
                1.0,
                Color { r: 0.96, g: 0.80, b: 0.42, a: 0.60 },
                Color { r: 0.96, g: 0.80, b: 0.42, a: 0.14 },
            )
    } else {
        base.fill(CARD)
            .linear_gradient(
                PI,
                [
                    (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }),
                    (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
                ],
            )
            .border_gradient(
                1.0,
                Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 },
                Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 },
            )
    }
}

fn vstrip_bitmap_row(
    label: &str,
    value: i64,
    icon: &'static rune::Pixels,
    theme: Theme,
    summary: bool,
) -> El {
    vstrip_base(theme, summary)
        .key(format!("vstrip-{label}"))
        .label(label)
        .child(el().w(18.0).h(18.0).pixels(icon))
        .child(text(money_short(value)).font(theme::value(theme)).color(c_text(theme)))
}

fn vstrip_px_text_row(
    label: &str,
    value: &str,
    pixels: &'static rune::Pixels,
    theme: Theme,
) -> El {
    vstrip_base(theme, true)
        .key(format!("vstrip-{label}"))
        .label(label)
        .child(el().w(18.0).h(18.0).pixels(pixels))
        .child(
            text(value.to_string())
                .font(TextStyle::new(13.0, 700.0).features("'tnum' 1"))
                .color(c_text(theme)),
        )
}

fn vstrip_separator(_theme: Theme) -> El {
    let color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.14 };
    el()
        .key("vstrip-sep")
        .w_full()
        .h(1.0)
        .radius(0.5)
        .fill(color)
}

fn strip_view_vertical(s: &State) -> El {
    let theme = s.theme;
    let (gold, trophies, resources, gear, consumables, cards, _rate) = stat_values(s);
    let base = col()
        .key("root-vstrip")
        .w_full()
        .h_full()
        .padding(6.0)
        .gap(2.0)
        .radius(14.0)
        .items_center()
        .justify_center();
    let base = base.fill(BG)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }),
                (0.25, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.0 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.38 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 },
        );
    let mut rows = col()
        .key("vstrip-rows")
        .w_full()
        .gap(2.0)
        .items_center()
        .child(vstrip_bitmap_row("ВСЕГО", s.stats.total, crate::assets::gold(), theme, true))
        .child(vstrip_px_text_row(
            "В ЧАС",
            &format!("{}/ч", money_short(s.stats.rate)),
            crate::assets::gold(),
            theme,
        ));
    if s.exp_hud {
        rows = rows
            .child(vstrip_bitmap_row("ОПЫТ", s.stats.exp, crate::assets::exp(), theme, true))
            .child(vstrip_px_text_row(
                "ОПЫТ В ЧАС",
                &format!("{}/ч", money_short(s.stats.exp_rate)),
                crate::assets::exp(),
                theme,
            ));
    }
    rows = rows
        .child(vstrip_px_text_row(
            "ВРЕМЯ",
            &duration_compact(s.stats.elapsed),
            crate::assets::time(),
            theme,
        ))
        .child(vstrip_separator(theme))
        .child(vstrip_bitmap_row("ЗОЛОТО", gold, crate::assets::gold(), theme, false))
        .child(vstrip_bitmap_row("ТРОФЕИ", trophies, crate::assets::trophy(), theme, false))
        .child(vstrip_bitmap_row("РЕСУРСЫ", resources, crate::assets::resource(), theme, false))
        .child(vstrip_bitmap_row("ЭКИПИРОВКА", gear, crate::assets::gear(), theme, false))
        .child(vstrip_bitmap_row("РАСХОДНИКИ", consumables, crate::assets::consumable(), theme, false))
        .child(vstrip_bitmap_row("КАРТЫ", cards, crate::assets::card(), theme, false));
    let mut root = base
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(rows)
        .child(
            col()
                .key("vstrip-controls")
                .items_center()
                .gap(4.0)
                // Сетка 3×2: все шесть кнопок одного размера 26×26 и с иконками
                // одного масштаба (16 px растровые, 14 px SVG).
                .child(
                    row()
                        .key("vstrip-controls-top")
                        .items_center()
                        .justify_center()
                        .gap(4.0)
                        .child(
                            icon_px_btn("hud-analytics", "Аналитика и история", crate::assets::analytics(), 16.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| {
                                    crate::panel::open_analytics(s);
                                }),
                        )
                        .child(
                            icon_px_btn("hud-items", "Открыть предметы", crate::assets::items(), 16.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| {
                                    crate::panel::open_current(s);
                                }),
                        )
                        .child(
                            icon_btn("hud-collapse", "Развернуть", &ICONS.chevron_down, c_dim(theme), 14.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| toggle_collapse(s)),
                        ),
                )
                .child(
                    row()
                        .key("vstrip-controls-bottom")
                        .items_center()
                        .justify_center()
                        .gap(4.0)
                        .child(
                            icon_btn(
                                "hud-pin",
                                if s.pinned { "Открепить" } else { "Закрепить" },
                                if s.pinned { &ICONS.lock } else { &ICONS.unlock },
                                if s.pinned { c_gold(theme) } else { c_dim(theme) },
                                14.0,
                                theme,
                            )
                            .w(26.0)
                            .h(26.0)
                            .padding(4.0)
                            .on_press(|s: &mut State| {
                                s.pinned = !s.pinned;
                                crate::save_hud_ui(s.pinned, s.collapsed);
                            }),
                        )
                        .child(
                            icon_px_btn("hud-reset", "Сбросить сессию", crate::assets::reset(), 16.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State| {
                                    s.confirm_reset = true;
                                }),
                        )
                        .child(
                            icon_btn("hud-close", "Закрыть LootTrack", &ICONS.close, c_danger(theme), 14.0, theme)
                                .w(26.0)
                                .h(26.0)
                                .padding(4.0)
                                .on_press(|s: &mut State, tx: &mut Tx| request_quit(s, tx)),
                        ),
                )
                // Нижний ряд: пауза 38 px + «О программе» 24 px (38 + 6 + 24 = 68 ≤ 76 px),
                // высота компактного HUD не меняется.
                .child(
                    row()
                        .key("vstrip-bottom-row")
                        .items_center()
                        .justify_center()
                        .gap(6.0)
                        .child(pause_button_small(s.stats.manual_paused, s.stats.town_paused && !s.stats.manual_paused, theme))
                        .child(
                            icon_btn("hud-info", "О программе", &ICONS.info, c_dim(theme), 14.0, theme)
                                .w(24.0)
                                .h(24.0)
                                .padding(4.0)
                                .on_press(|_: &mut State| crate::open_info_window()),
                        ),
                ),
        );
    if s.confirm_reset {
        root.push_child(reset_dialog(theme, true));
    }
    root
}

fn exp_row(theme: Theme, label: &str, value: String, icon: &'static rune::Pixels) -> El {
    row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(el().w(18.0).h(18.0).pixels(icon))
        .child(text(label).font(theme::label(theme)).color(c_dim(theme)))
        .child(el().grow(1.0))
        .child(text(value).font(theme::stat_value(theme)).color(c_text(theme)))
}

/// Карточка «ОПЫТ / ОПЫТ В ЧАС» под hero-блоком (стекло, обычный режим).
fn exp_card(s: &State) -> El {
    let theme = s.theme;
    let base = col().key("exp-card").w_full().gap(2.0).padding(8.0).radius(10.0);
    let base = base.fill(CARD)
        .linear_gradient(
            PI,
            [
                (0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }),
                (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 }),
            ],
        )
        .border_gradient(
            1.0,
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 },
            Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 },
        );
    base.child(exp_row(theme, "ОПЫТ", money_short(s.stats.exp), crate::assets::exp()))
        .child(exp_row(
            theme,
            "ОПЫТ В ЧАС",
            format!("{}/ч", money_short(s.stats.exp_rate)),
            crate::assets::exp(),
        ))
}

fn meta_row(s: &State, location_in_header: bool) -> El {
    let theme = s.theme;
    let mut meta = row()
        .key("meta")
        .w_full()
        .items_center()
        .child(
            text(format!("время: {}", duration(s.stats.elapsed)))
                .font(theme::section(theme))
                .color(c_dim(theme)),
        )
        .child(el().grow(1.0));
    if ocr_warning(s.stats.ocr_lag, s.stats.paused) {
        meta = meta.child(
            text(format!("OCR отстаёт {} с", s.stats.ocr_lag))
                .font(theme::section(theme))
                .color(c_warn(theme)),
        );
        meta = meta.child(el().w(6.0));
    }
    // Ник показывается всегда (даже когда локация уже в статусе-шапке),
    // с ограничением ширины и подсказкой — чтобы не выходить за узкий HUD.
    if !s.stats.character.is_empty() && s.stats.character != "Неизвестно" {
        meta = meta.child(
            text(s.stats.character.clone())
                .font(theme::section(theme))
                .color(c_dim(theme))
                .w(90.0)
                .truncate()
                .help(s.stats.character.clone()),
        );
        meta = meta.child(el().w(6.0));
    }
    if !location_in_header {
        meta = meta.child(text(s.stats.location.clone()).font(theme::section(theme)).color(c_dim(theme)));
    }
    meta
}

/// Размер окна всплывающей подсказки (отдельное окно поверх всех, не
/// ограничено размерами HUD — как HTML tooltip).
pub const TIP_WIDTH: f32 = 260.0;
pub const TIP_HEIGHT: f32 = 30.0;
const TIP_STYLE: TextStyle = TextStyle::new(11.5, 600.0);

/// View отдельного окна подсказки.
pub fn tip_window_view(s: &State, _cx: &mut Cx<State>) -> El {
    let label = if s.tip.is_empty() {
        " ".to_string()
    } else {
        s.tip.clone()
    };
    row()
        .key("tip-root")
        .w_full()
        .h_full()
        .padding(0.0)
        .child(
            row()
                .key("tip-card")
                .w_full()
                .h_full()
                .items_center()
                .px(9.0)
                .radius(6.0)
                .fill(Color { r: 0.09, g: 0.10, b: 0.12, a: 0.97 })
                .border_gradient(
                    1.0,
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.28 },
                    Color { r: 1.0, g: 1.0, b: 1.0, a: 0.08 },
                )
                .child(text(label).font(TIP_STYLE).color(TEXT)),
        )
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.scale);
    hud_view(s)
}

fn hud_view(s: &State) -> El {
    if s.theme.is_royal() {
        return crate::royal::view(s);
    }
    if s.collapsed {
        return strip_view_vertical(s);
    }
    let theme = s.theme;
    // Уведомление важнее статуса.
    let (status_text, status_color) = if !s.notice.is_empty() {
        (s.notice.clone(), level_color(s.status_level, theme))
    } else {
        (s.status.clone(), level_color(s.status_level, theme))
    };
    // Локация уже видна в шапке (например, «пауза: Столица Варлон») — не дублируем.
    let location_in_header = !s.stats.location.is_empty()
        && status_text.to_lowercase().contains(&s.stats.location.to_lowercase());

    let base = col()
        .key("root")
        .w_full()
        .h_full()
        .padding(10.0)
        .gap(6.0)
        .radius(18.0);
    let base = base.fill(BG).linear_gradient(PI, [(0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }), (0.25, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.02 }), (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.0 })])
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.38 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 });
    let hero = col()
        .key("hero")
        .w_full()
        .padding(10.0)
        .gap(2.0)
        .radius(12.0);
    let hero = hero.fill(CARD).linear_gradient(PI, [(0.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }), (1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.01 })])
        .border_gradient(1.0, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.22 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 });
    let mut root = base
        // Всё полотно таскается мышью; замок блокирует это.
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            if !s.pinned {
                crate::drag_hud(*d);
            }
        })
        .child(header_row(s, &status_text, status_color))
        .child(
            hero.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .items_center()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(2.0)
                                .child(text("ВСЕГО").font(theme::label(theme)).color(c_dim(theme)))
                                .child(
                                    row()
                                        .items_center()
                                        .gap(6.0)
                                        .child(text(money_short(s.stats.total)).font(theme::hero(theme)).color(c_text(theme)))
                                        .child(coin(38.0)),
                                )
                                .child(
                                    row()
                                        .items_center()
                                        .gap(5.0)
                                        .child(text("В ЧАС").font(theme::label(theme)).color(c_dim(theme)))
                                        .child(text(format!("{}/ч", money_short(s.stats.rate))).font(theme::stat_value(theme)).color(c_text(theme)))
                                        .child(coin(20.0)),
                                ),
                        )
                        .child(
                            col()
                                .items_center()
                                .gap(2.0)
                                .child(pause_button(s.stats.manual_paused, s.stats.town_paused && !s.stats.manual_paused, theme))
                                .child(
                                    text(if s.stats.town_paused && !s.stats.manual_paused {
                                        "Пауза: город"
                                    } else if s.stats.manual_paused {
                                        "Продолжить"
                                    } else {
                                        "Пауза"
                                    })
                                        .font(theme::tiny(theme))
                                        .color(c_dim(theme)),
                                ),
                        ),
                ),
        )
        .child(if s.exp_hud { exp_card(s) } else { el().h(0.0) })
        .child(stats_card(s))
        .child(meta_row(s, location_in_header))
        // Кнопки прижаты к низу.
        .child(el().grow(1.0))
        .child(if s.collapsed {
            el().h(0.0)
        } else {
            menu_row(false, theme)
        });
    if s.confirm_reset {
        root.push_child(reset_dialog(theme, false));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Message;


    #[test]
    fn ocr_warning_threshold() {
        assert!(!ocr_warning(9, false));
        assert!(ocr_warning(10, false));
        assert!(!ocr_warning(30, true));
    }

    #[test]
    fn short_money_groups() {
        assert_eq!(money_short(999), "999");
        assert_eq!(money_short(1_000), "1к");
        assert_eq!(money_short(3_578), "3.6к");
        assert_eq!(money_short(66_223), "66к");
        assert_eq!(money_short(176_809), "177к");
        assert_eq!(money_short(999_999), "1кк");
        assert_eq!(money_short(1_326_060), "1.3кк");
        assert_eq!(money_short(1_972_308), "2кк");
    }

    #[test]
    fn money_groups_digits() {
        assert_eq!(money(1_284_500), "1 284 500");
        assert_eq!(money(999), "999");
        assert_eq!(money(0), "0");
        assert_eq!(money(-1_500), "-1 500");
    }

    #[test]
    fn money_input_formats_with_spaces_and_ignores_separators() {
        let mut edit = TextEdit::new("1.284.500");
        format_money_input(&mut edit);
        assert_eq!(edit.text, "1 284 500");
        // Ввод с пробелами/точками: фильтр цифр, затем разряды через пробел.
        let mut edit = TextEdit::new("284 500");
        format_money_input(&mut edit);
        assert_eq!(edit.text, "284 500");
        let mut edit = TextEdit::new("999");
        format_money_input(&mut edit);
        assert_eq!(edit.text, "999");
    }

    #[test]
    fn status_line_collapses_whitespace() {
        assert_eq!(one_line_status("  игра \n на   связи "), "игра на связи");
        assert_eq!(one_line_status("пауза"), "пауза");
        assert_eq!(one_line_status("   "), "");
    }

    #[test]
    fn duration_shapes() {
        assert_eq!(duration(45), "45 с");
        assert_eq!(duration(870), "14 м 30 с");
        assert_eq!(duration(7200), "2 ч 00 м");
    }

    #[test]
    fn stats_set_status() {
        let mut state = State::default();
        state.apply(Message::Stats(Stats { window_found: true, ..Stats::default() }));
        assert_eq!(state.status, "игра на связи");
        assert!(state.status_level == Level::Ok);

        state.apply(Message::Stats(Stats { window_found: false, ..Stats::default() }));
        assert_eq!(state.status, "игра не найдена");
        assert!(state.status_level == Level::Warn);

        state.apply(Message::Stats(Stats { paused: true, window_found: true, ..Stats::default() }));
        assert_eq!(state.status, "пауза");
    }

    #[test]
    fn drop_animations_are_queued_fifo_with_limit_20() {
        let mut st = State::default();
        let drop_item = |st: &mut State, name: &str, anim: &str, total: i64| {
            st.apply(Message::Drop {
                name: name.to_string(),
                total,
                quantity: 1,
                threshold: 0,
                animation: anim.to_string(),
                category: "Карта".to_string(),
            });
        };
        // Первый дроп при простое запускается сразу.
        drop_item(&mut st, "first", "cards", 1000);
        assert!(st.fx_queue.is_empty());
        assert!(st.fx_until.is_some());
        // Следующие — в очередь FIFO, одинаковые подряд не схлопываются.
        drop_item(&mut st, "second", "coins", 1000);
        drop_item(&mut st, "second", "coins", 1000);
        drop_item(&mut st, "third", "rings", 1000);
        // «none» без анимации — режим «только карточка» (карточка включена по умолчанию).
        drop_item(&mut st, "noanim", "none", 1000);
        let names: Vec<&str> = st.fx_queue.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["second", "second", "third", "noanim"]);
        // Дропы ниже «Порога эффекта» не занимают очередь и не сбрасывают её.
        st.fx.configure(500, 2.2, 1.0);
        for _ in 0..25 {
            drop_item(&mut st, "low", "coins", 499);
        }
        assert_eq!(st.fx_queue.len(), 4, "подпороговые дропы игнорируются");
        st.fx.configure(0, 2.2, 1.0);
        // Добираем очередь до лимита 20.
        for i in st.fx_queue.len()..FX_QUEUE_LIMIT {
            drop_item(&mut st, &format!("q{i}"), "coins", 1000);
        }
        assert_eq!(st.fx_queue.len(), FX_QUEUE_LIMIT);
        // Переполнение: 21-й дроп перебивает — очередь очищается, анимация стартует сразу.
        drop_item(&mut st, "overflow", "cards", 1000);
        assert!(st.fx_queue.is_empty());
        assert!(st.fx_until.is_some());
        // По окончании текущей запускается следующая по порядку.
        drop_item(&mut st, "after1", "coins", 1000);
        drop_item(&mut st, "after2", "rings", 1000);
        assert_eq!(st.fx_queue.len(), 2);
        assert!(st.start_next_queued_fx().is_some());
        assert_eq!(st.fx_queue.len(), 1);
        assert_eq!(st.fx_queue.front().map(|d| d.name.as_str()), Some("after2"));
        assert!(st.start_next_queued_fx().is_some());
        assert!(st.start_next_queued_fx().is_none());
        assert!(st.fx_until.is_none());
    }

    #[test]
    fn drop_thanks_rotate_cyclically_and_toggle() {
        let list = crate::supporters::list();
        if list.is_empty() {
            return;
        }
        let mut st = State::default();
        st.fx.configure(0, 2.2, 1.0);
        let drop = |st: &mut State, name: &str| {
            st.apply(Message::Drop {
                name: name.to_string(),
                total: 1000,
                quantity: 1,
                threshold: 0,
                animation: "cards".to_string(),
                category: "Карта".to_string(),
            });
        };
        let expect = |start: usize| -> Vec<String> {
            (0..3.min(list.len()))
                .map(|k| list[(start + k) % list.len()].clone())
                .collect()
        };
        drop(&mut st, "first");
        assert_eq!(st.fx.bursts.last().unwrap().thanks, expect(0));
        assert_eq!(st.supporters_next, 3.min(list.len()));
        st.fx.clear();
        st.fx_until = None;
        drop(&mut st, "second");
        assert_eq!(st.fx.bursts.last().unwrap().thanks, expect(3));
        assert_eq!(st.fx.bursts.last().unwrap().category.as_deref(), Some("Карта"));
        // Категория и ники переживают очередь FIFO до start_next_queued_fx.
        st.fx.clear();
        st.fx_until = Some(Instant::now() + Duration::from_secs(10));
        drop(&mut st, "queued");
        assert!(st.fx.bursts.is_empty());
        assert_eq!(st.fx_queue.front().map(|d| d.category.as_str()), Some("Карта"));
        assert!(st.start_next_queued_fx().is_some());
        assert_eq!(st.fx.bursts.last().unwrap().category.as_deref(), Some("Карта"));
        assert_eq!(st.fx.bursts.last().unwrap().thanks, expect(6));
        st.fx.clear();
        st.fx_until = None;
        st.fx.set_thanks_enabled(false);
        drop(&mut st, "off");
        assert!(st.fx.bursts.last().unwrap().thanks.is_empty());
        // Дроп ниже порога эффекта не крутит ротацию и не показывает плашку.
        st.fx.configure(5000, 2.2, 1.0);
        st.fx.clear();
        st.fx_until = None;
        let before = st.supporters_next;
        drop(&mut st, "cheap");
        assert!(st.fx.bursts.is_empty());
        assert_eq!(st.supporters_next, before);
    }

    #[test]
    fn drops_keep_last_three() {
        let mut state = State::default();
        for i in 0..5 {
            state.apply(Message::Drop {
                name: format!("i{i}"),
                total: i,
                quantity: 1,
                threshold: 0,
                animation: "cards".to_string(),
                category: String::new(),
            });
        }
        assert_eq!(state.drops.len(), 3);
        assert_eq!(state.drops[2].0, "i4");
    }

    #[test]
    fn drop_card_only_mode_and_toggles() {
        let mut st = State::default();
        st.fx.configure(0, 2.2, 1.0);
        // animation = none → только карточка (без полноэкранных эффектов).
        st.apply(Message::Drop {
            name: "Морион".to_string(),
            total: 19_800,
            quantity: 3,
            threshold: 0,
            animation: "none".to_string(),
            category: "Трофей".to_string(),
        });
        let b = st.fx.bursts.last().expect("burst");
        assert!(b.effects.is_empty());
        assert_eq!(b.quantity, 3);
        assert!(st.fx.card_only);
        // Карточка выключена → «none»-дроп не создаёт бёрст/окно, анимации работают.
        st.fx.clear();
        st.fx_until = None;
        st.fx.set_card_enabled(false);
        st.apply(Message::Drop {
            name: "Тишина".to_string(),
            total: 1000,
            quantity: 1,
            threshold: 0,
            animation: "none".to_string(),
            category: String::new(),
        });
        assert!(st.fx.bursts.is_empty());
        st.apply(Message::Drop {
            name: "Карта".to_string(),
            total: 1000,
            quantity: 2,
            threshold: 0,
            animation: "cards".to_string(),
            category: "Карта".to_string(),
        });
        assert_eq!(st.fx.bursts.last().unwrap().quantity, 2);
        assert!(!st.fx.card_only);
    }

    #[test]
    fn current_session_tab_refreshes_on_every_stats() {
        let mut state = State::default();
        state.apply(Message::Stats(Stats {
            total: 100,
            gold: 40,
            items_value: 60,
            elapsed: 10,
            location: "Пещеры".to_string(),
            items_map: vec![("Морион".to_string(), 1)],
            item_values_map: vec![("Морион".to_string(), 60)],
            ..Stats::default()
        }));
        state.panel.session_view = Some(crate::panel::SessionDetail::from_stats(&state.stats));
        assert!(state.panel.session_view.as_ref().unwrap().current);

        // Новый stats: дроп, привязка неизвестного и пересчёт цены.
        state.apply(Message::Stats(Stats {
            total: 750,
            gold: 50,
            items_value: 700,
            elapsed: 25,
            location: "Пещеры".to_string(),
            items_map: vec![("Морион".to_string(), 3), ("Клык".to_string(), 2)],
            item_values_map: vec![("Морион".to_string(), 500), ("Клык".to_string(), 200)],
            unknown_map: vec![("Шкура".to_string(), 1)],
            ..Stats::default()
        }));
        let view = state.panel.session_view.as_ref().unwrap();
        assert!(view.current);
        assert_eq!(view.total, 750);
        assert_eq!(view.gold, 50);
        assert_eq!(view.items_value, 700);
        assert_eq!(view.seconds, 25);
        assert_eq!(view.items.len(), 2);
        assert_eq!(view.items[0].name, "Морион");
        assert_eq!(view.items[0].qty, 3);
        assert_eq!(view.items[0].total, Some(500));
        assert_eq!(view.unknown, vec![("Шкура".to_string(), 1)]);

        // Открытая сохранённая сессия не перезаписывается живыми stats.
        state.panel.session_view = Some(crate::panel::SessionDetail {
            title: "Сохранённая сессия".to_string(),
            current: false,
            location: "Старая".to_string(),
            character: "Кирилл".to_string(),
            seconds: 5,
            total: 1,
            gold: 0,
            items_value: 1,
            items: vec![],
            unknown: vec![],
            exp: None,
            exp_per_hour: None,
            kills: None,
        });
        state.apply(Message::Stats(Stats {
            total: 999,
            items_map: vec![("Другое".to_string(), 1)],
            item_values_map: vec![("Другое".to_string(), 999)],
            ..Stats::default()
        }));
        let view = state.panel.session_view.as_ref().unwrap();
        assert!(!view.current);
        assert_eq!(view.title, "Сохранённая сессия");
        assert_eq!(view.total, 1);
        assert!(view.items.is_empty());
    }

    #[test]
    fn hud_view_with_exp_hud_builds_for_all_themes() {
        use crate::theme::Theme;

        for theme in [Theme::Glass, Theme::Royal] {
            for collapsed in [false, true] {
                for exp_hud in [false, true] {
                    let s = State {
                        theme,
                        collapsed,
                        exp_hud,
                        stats: Stats { exp: 84, exp_rate: 7200, ..Stats::default() },
                        ..State::default()
                    };
                    let root = hud_view(&s);
                    assert!(root.key_ref().is_some(), "view {theme:?}/{collapsed}/{exp_hud}");
                }
            }
        }
    }

    #[test]
    fn info_button_builds_and_compact_sizes_unchanged() {
        use crate::theme::Theme;
        let btn = icon_btn(
            "hud-info",
            "О программе",
            &ICONS.info,
            c_dim(Theme::Glass),
            14.0,
            Theme::Glass,
        );
        assert_eq!(btn.key_ref(), Some("hud-info"));
        assert_eq!(compact_size(Theme::Glass, false), (88.0, 402.0));
        assert_eq!(compact_size(Theme::Glass, true), (88.0, 466.0));
        assert_eq!(compact_size(Theme::Royal, false), (88.0, 446.0));
        assert_eq!(compact_size(Theme::Royal, true), (88.0, 510.0));
    }

    #[test]
    fn exp_hud_from_engine_three_modes() {
        use serde_json::json;
        // Вкл: считать и показывать.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": true, "exp_hud": true})), Some(true));
        // «Скрыть из худа»: считать, но не показывать.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": true, "exp_hud": false})), Some(false));
        // Полностью выключить.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": false, "exp_hud": false})), Some(false));
        // Несогласованные/старые конфиги.
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": false, "exp_hud": true})), Some(false));
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": false})), Some(false));
        assert_eq!(exp_hud_from_engine(&json!({"exp_enabled": true})), Some(true));
        assert_eq!(exp_hud_from_engine(&json!({"exp_hud": false})), Some(false));
        // Нет ключей — не трогаем состояние.
        assert_eq!(exp_hud_from_engine(&json!({})), None);
    }

    #[test]
    fn session_tab_and_hud_buttons_build() {
        use crate::theme::Theme;

        let mut state = State::default();
        state.apply(Message::Stats(Stats {
            total: 100,
            items_map: vec![("Морион".to_string(), 1)],
            item_values_map: vec![("Морион".to_string(), 100)],
            ..Stats::default()
        }));
        // Вкладка «Текущая сессия» (живая и сохранённая) собирается без паники.
        state.panel.session_view = Some(crate::panel::SessionDetail::from_stats(&state.stats));
        let tab = crate::panel::session_tab_for_test(&state);
        assert_eq!(tab.key_ref(), Some("session-section"));
        state.panel.session_view = Some(crate::panel::SessionDetail {
            title: "Сохранённая сессия".to_string(),
            current: false,
            location: "Пещеры".to_string(),
            character: "Кирилл".to_string(),
            seconds: 1,
            total: 0,
            gold: 0,
            items_value: 0,
            items: vec![],
            unknown: vec![("Шкура".to_string(), 2)],
            exp: None,
            exp_per_hour: None,
            kills: None,
        });
        let tab = crate::panel::session_tab_for_test(&state);
        assert_eq!(tab.key_ref(), Some("session-section"));

        // Все темы и оба режима HUD собирают view с кнопкой «Предметы».
        for theme in [Theme::Glass, Theme::Royal] {
            for collapsed in [false, true] {
                let s = State { theme, collapsed, ..State::default() };
                let root = hud_view(&s);
                let expected = match (theme, collapsed) {
                    (Theme::Royal, false) => "royal-v",
                    (Theme::Royal, true) => "royal-vc",
                    (_, false) => "root",
                    (_, true) => "root-vstrip",
                };
                assert_eq!(
                    root.key_ref(),
                    Some(expected),
                    "view {theme:?}/collapsed={collapsed}"
                );
            }
        }
    }

    #[test]
    fn set_settings_result_updates_hotkey_fields_without_window() {
        let mut state = State::default();
        state.panel.wizard_done = true;
        state.panel.pending.push((7, "set_settings".to_string()));
        state.apply(Message::Result {
            id: 7,
            ok: true,
            data: serde_json::json!({
                "settings": {
                    "wizard": {"done": true},
                    "hotkeys": {"pause": "ctrl+alt+p", "toggle": "f8", "panel": "f12"}
                }
            }),
            error: String::new(),
        });
        assert_eq!(state.panel.cfg_pause_key.text, "ctrl+alt+p");
        assert_eq!(state.panel.cfg_toggle_key.text, "F8");
        assert_eq!(state.panel.cfg_panel_key.text, "F12");
        // Без HANDLE (unit-тесты) применение — no-op, ошибки нет.
        assert!(state.panel.error.is_empty(), "{}", state.panel.error);
    }

    #[test]
    fn analytics_refreshes_after_session_delete() {
        let mut state = State::default();
        state.panel.pending.push((1, "delete_session".to_string()));
        state.apply(Message::Result {
            id: 1,
            ok: true,
            data: serde_json::json!({"deleted": true, "file": "session_x.json", "reset": false}),
            error: String::new(),
        });
        // Флаг обработан: hud вызывает request_refresh для встроенной аналитики.
        assert!(!state.panel.analytics_stale);
        // Движка нет — request_refresh фиксирует попытку перечитать аналитику.
        assert_eq!(state.analytics_win.error, "движок не запущен");
        // Неуспешное удаление аналитику не перечитывает.
        state.analytics_win.error.clear();
        state.panel.pending.push((2, "delete_session".to_string()));
        state.apply(Message::Result {
            id: 2,
            ok: true,
            data: serde_json::json!({"deleted": false, "file": "session_x.json", "reset": false}),
            error: String::new(),
        });
        assert!(state.analytics_win.error.is_empty());
    }
}