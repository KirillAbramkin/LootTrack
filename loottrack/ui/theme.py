"""Единая тема оформления. Все цвета, шрифты и метрики — только отсюда."""

from __future__ import annotations

# --- Палитра ---------------------------------------------------------------
# Тёмная тема — единственная активная. Контраст текста к фону >= 4.5:1.

COLORS = {
    # Поверхности: от самого глубокого к самому светлому
    "bg": "#0f1317",
    "panel_deep": "#14181c",
    "panel": "#1a1f24",
    "panel_alt": "#22282e",
    "panel_hover": "#2b323a",
    "menu_active": "#3a3222",
    # Границы
    "border": "#3a424a",
    "border_soft": "#2a3037",
    "border_focus": "#5a646e",
    # Акценты
    "gold": "#c9a227",
    "gold_hover": "#e0bb3d",
    "gold_soft": "#f0c040",
    "accent": "#4a9eff",
    "accent_hover": "#6bb3ff",
    # Текст
    "text": "#e8e8e8",
    "text_dim": "#98a1a9",
    "text_faint": "#6b747c",
    "text_dark": "#1a1f24",
    "text_on_accent": "#0f1317",
    # Состояния
    "ok": "#4ecca3",
    "warn": "#ffa500",
    "danger": "#e74c3c",
    "danger_hover": "#f0655a",
    "danger_deep": "#6b2b2b",
    "danger_deep_hover": "#8a3a3a",
    # Прочее
    "progress": "#8a2b2b",
    "progress_fill": "#b03a3a",
    "row_alt": "#171c21",
    "row_hover": "#1f252b",
    "parchment": "#e8dcc0",
    "parchment_border": "#a58b53",
    "parchment_text": "#2a2118",
    "overlay_scrim": "#000000",
}

FONT = "Segoe UI"
FONT_MONO = "Consolas"
FONT_DISPLAY = "Georgia"
# Иконки: в Segoe UI этих глифов нет, Tk подставляет разные шрифты по одному
# символу. Segoe UI Symbol содержит весь набор — см. icon_font().
ICON_FONT = "Segoe UI Symbol"

# Типографическая шкала. Названия — по роли, не по кеглю.
SIZES = {
    "display": 22,
    "hud": 16,
    "title": 13,
    "section": 11,
    "row": 11,
    "body": 11,
    "small": 9,
    "tiny": 8,
}

# Роли в SIZES
HUD_VALUE = "hud"
TITLE = "title"
SECTION = "section"
ROW = "row"
SMALL = "small"

# --- Метрики ---------------------------------------------------------------
# Единая шкала отступов кратна 4 — глазу проще считать.

SPACE = {
    "xs": 2,
    "sm": 4,
    "md": 8,
    "lg": 12,
    "xl": 16,
    "xxl": 24,
}

RADIUS = {
    "none": 0,
    "sm": 3,
    "md": 6,
    "lg": 10,
}

BORDER = 1

# Высота интерактивных элементов
SIZES_PX = {
    "control": 28,
    "control_sm": 24,
    "row": 26,
    "titlebar": 30,
    "button_h": 22,
    "button_w": 28,
}

# --- Геометрия HUD ----------------------------------------------------------
# Всё фиксировано и согласовано: MENU_W + 1 + (LABEL_W + VALUE_W) + 2*SPACE_LG <= HUD_W.
# Контент никогда не двигает окно, а текст не выходит за свои колонки.

HUD_W = 580
HUD_MENU_W = 168
HUD_ROW_LABEL_W = 150
HUD_ROW_VALUE_W = 230


# --- Типографика с масштабом -----------------------------------------------
# Пользователь двигает «Размер шрифта» в настройках, поэтому размеры в разметке
# задаются как базовые роли, а реальный кегль считается через FONT_SCALE.

BASE_ROW = 11
FONT_SCALE = 1.0
MIN_SCALE = 0.7
MAX_SCALE = 1.6


def set_font_scale(value: float) -> None:
    """Масштаб шрифтов из настройки hud.font_size (11 — как есть)."""
    global FONT_SCALE
    FONT_SCALE = min(MAX_SCALE, max(MIN_SCALE, float(value)))


# --- API -------------------------------------------------------------------

# `RADIUS` и `SPACE` — словари, но почти везде нужен конкретный размер.
# Здесь оставлены плоские алиасы, чтобы не тащить словари в разметку.
R = RADIUS["md"]


def col(name: str) -> str:
    return COLORS[name]


def resolve(color: str) -> str:
    """Принимает и имя палитры, и готовый hex: theme.resolve(color_for(1000))."""
    if color.startswith("#") or color in ("transparent", "clear"):
        return color
    return COLORS[color]


def font(size: int = BASE_ROW, weight: str = "normal", family: str = FONT) -> tuple:
    return (family, max(8, round(size * FONT_SCALE)), weight)


def role(name: str) -> int:
    """Базовый кегль по названию роли: theme.role("row") -> 11."""
    return SIZES[name]


def icon_font(size: int = BASE_ROW, weight: str = "normal") -> tuple:
    """Шрифт для кнопок, где весь текст — одна иконка.

    В Segoe UI нет ни ⚙, ни ✕, ни ▤: Tk подставляет шрифт по одному символу,
    и иконки выходят разного веса и по разной базовой линии. Segoe UI Symbol
    содержит весь набор, поэтому иконки берутся из одного шрифта.
    """
    return font(size, weight, family=ICON_FONT)


def px(name: str) -> int:
    """Высота элемента с учётом масштаба шрифта: theme.px("control")."""
    return max(16, round(SIZES_PX[name] * FONT_SCALE))
