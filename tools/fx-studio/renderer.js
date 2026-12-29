/*
 * LootTrack FX Studio — рендерер эффектов дропа (canvas 2D, офлайн).
 * Формулы, схема и дефолты совпадают с ui-rune/src/fx.rs (data-driven effects).
 * Логический экран — 1920×1080; в приложении W/H — реальный размер оверлея.
 * Стиль — Royal Quest: золото, тёплые искры, холодные молнии, магические звёзды.
 */
(function (global) {
  "use strict";

  const GOLD = "#f2c954";
  const TAU = Math.PI * 2;

  // Схема слоёв: type + параметры (min/max/step/def). Дефолты обязаны совпадать с Rust.
  // kind: "num" (по умолчанию), "color", "colors", "bool".
  const TYPES = [
    {
      type: "rings",
      label: "Кольца",
      params: [
        { key: "count", label: "Количество", min: 1, max: 12, step: 1, def: 3 },
        { key: "start_radius", label: "Начальный радиус, px", min: 0, max: 900, step: 5, def: 90 },
        { key: "end_radius", label: "Конечный радиус, px", min: 10, max: 2200, step: 10, def: 700 },
        { key: "width", label: "Толщина линии, px", min: 1, max: 20, step: 0.5, def: 2.5 },
        { key: "color", label: "Цвет", kind: "color", def: GOLD },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.5 },
        { key: "glow", label: "Свечение", min: 0, max: 1, step: 0.01, def: 0.4 },
        { key: "stagger", label: "Сдвиг колец (доля)", min: 0, max: 0.5, step: 0.01, def: 0.08 },
      ],
    },
    {
      type: "cards",
      label: "Карты",
      params: [
        { key: "count", label: "Количество", min: 1, max: 200, step: 1, def: 16 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.75 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 1.4 },
        { key: "size", label: "Размер, px", min: 16, max: 200, step: 2, def: 64 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.95 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.55 },
        { key: "safe_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 300 },
        { key: "sway_px", label: "Покачивание, px", min: 0, max: 120, step: 1, def: 18 },
        { key: "sway_cycles", label: "Колебаний за эффект", min: 0, max: 5, step: 0.1, def: 1.2 },
        { key: "tilt_deg", label: "Наклон, °", min: 0, max: 45, step: 1, def: 7 },
      ],
    },
    {
      type: "coins",
      label: "Монеты",
      params: [
        { key: "count", label: "Количество", min: 1, max: 200, step: 1, def: 20 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.7 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 1.4 },
        { key: "size_min", label: "Размер мин, px", min: 4, max: 120, step: 1, def: 20 },
        { key: "size_max", label: "Размер макс, px", min: 4, max: 120, step: 1, def: 32 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "safe_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 300 },
        { key: "spin_cycles", label: "Оборотов (вращение), за эффект", min: 0, max: 6, step: 0.1, def: 1.6 },
        { key: "sway_px", label: "Покачивание, px", min: 0, max: 120, step: 1, def: 14 },
        { key: "sway_cycles", label: "Колебаний за эффект", min: 0, max: 5, step: 0.1, def: 1.1 },
        { key: "tilt_deg", label: "Наклон, °", min: 0, max: 45, step: 1, def: 8 },
      ],
    },
    {
      type: "sparks",
      label: "Искры",
      params: [
        { key: "count", label: "Количество", min: 1, max: 400, step: 1, def: 56 },
        { key: "origin_x", label: "Центр X (0–1)", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "origin_y", label: "Центр Y (0–1)", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "start_radius", label: "Стартовый радиус от центра, px", min: 0, max: 900, step: 5, def: 140 },
        { key: "angle_min", label: "Угол от, °", min: -360, max: 360, step: 1, def: 0 },
        { key: "angle_max", label: "Угол до, °", min: -360, max: 720, step: 1, def: 360 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 0, max: 4000, step: 10, def: 480 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 0, max: 4000, step: 10, def: 1080 },
        { key: "gravity", label: "Гравитация, px/с²", min: -3000, max: 4000, step: 20, def: 560 },
        { key: "size_min", label: "Размер искры мин, px", min: 1, max: 40, step: 0.5, def: 4 },
        { key: "size_max", label: "Размер искры макс, px", min: 1, max: 60, step: 0.5, def: 9 },
        { key: "trail_length", label: "Длина шлейфа, px", min: 0, max: 300, step: 2, def: 72 },
        { key: "color", label: "Цвет", kind: "color", def: "#ffcf66" },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "life_ms", label: "Жизнь частицы, мс", min: 50, max: 5000, step: 10, def: 950 },
        { key: "spawn_ms", label: "Разброс старта, мс", min: 0, max: 5000, step: 10, def: 140 },
      ],
    },
    {
      type: "fireworks",
      label: "Фейерверк",
      params: [
        { key: "bursts", label: "Взрывов", min: 1, max: 16, step: 1, def: 4 },
        { key: "particles", label: "Частиц на взрыв", min: 1, max: 160, step: 1, def: 24 },
        { key: "burst_delay_ms", label: "Пауза между взрывами, мс", min: 20, max: 2000, step: 10, def: 300 },
        { key: "colors", label: "Палитра (hex через запятую)", kind: "colors", def: ["#ffd166", "#ff5d5d", "#5bc8f5", "#63d68b", "#c792ff"] },
        { key: "x_min", label: "X от (0–1)", min: 0, max: 1, step: 0.01, def: 0.18 },
        { key: "x_max", label: "X до (0–1)", min: 0, max: 1, step: 0.01, def: 0.82 },
        { key: "y_min", label: "Y от (0–1)", min: 0, max: 1, step: 0.01, def: 0.14 },
        { key: "y_max", label: "Y до (0–1)", min: 0, max: 1, step: 0.01, def: 0.46 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 0, max: 2000, step: 10, def: 260 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 0, max: 2000, step: 10, def: 700 },
        { key: "inner_ratio", label: "Внутреннее кольцо (доля скорости)", min: 0.2, max: 1, step: 0.01, def: 0.55 },
        { key: "gravity", label: "Гравитация, px/с²", min: -1000, max: 3000, step: 20, def: 320 },
        { key: "size_min", label: "Размер частицы мин, px", min: 1, max: 40, step: 0.5, def: 4 },
        { key: "size_max", label: "Размер частицы макс, px", min: 1, max: 60, step: 0.5, def: 9 },
        { key: "trail_length", label: "Длина хвостика, px", min: 0, max: 200, step: 2, def: 42 },
        { key: "flash_size", label: "Размер вспышки взрыва, px", min: 20, max: 600, step: 10, def: 200 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "life_ms", label: "Жизнь взрыва, мс", min: 100, max: 5000, step: 10, def: 1300 },
      ],
    },
    {
      type: "meteors",
      label: "Метеоры",
      params: [
        { key: "count", label: "Количество", min: 1, max: 100, step: 1, def: 10 },
        { key: "diagonal", label: "Из левого верхнего угла в правый нижний", kind: "bool", def: false },
        { key: "side_spawn", label: "Из верхних углов (в обе стороны)", kind: "bool", def: true },
        { key: "angle_deg", label: "Наклон от вертикали, °", min: -80, max: 80, step: 1, def: 32 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 50, max: 5000, step: 10, def: 950 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 50, max: 5000, step: 10, def: 1500 },
        { key: "length", label: "Длина хвоста, px", min: 0, max: 800, step: 5, def: 240 },
        { key: "thickness", label: "Размер головы, px", min: 1, max: 40, step: 0.5, def: 8 },
        { key: "color", label: "Цвет", kind: "color", def: "#ffd9a0" },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "spawn_ms", label: "Разброс старта, мс", min: 0, max: 5000, step: 10, def: 700 },
        { key: "life_ms", label: "Время полёта, мс", min: 100, max: 5000, step: 10, def: 1400 },
      ],
    },
    {
      type: "lightning",
      label: "Молния",
      params: [
        { key: "bolts", label: "Молний в волне", min: 1, max: 8, step: 1, def: 2 },
        { key: "waves", label: "Волн", min: 1, max: 8, step: 1, def: 2 },
        { key: "interval_ms", label: "Пауза между волнами, мс", min: 50, max: 2000, step: 10, def: 500 },
        { key: "spawn_ms", label: "Разброс старта в волне, мс", min: 0, max: 1000, step: 10, def: 250 },
        { key: "life_ms", label: "Жизнь молнии, мс", min: 40, max: 1500, step: 10, def: 280 },
        { key: "x_min", label: "X от (0–1)", min: 0, max: 1, step: 0.01, def: 0.12 },
        { key: "x_max", label: "X до (0–1)", min: 0, max: 1, step: 0.01, def: 0.88 },
        { key: "y_top", label: "Верх Y (0–1)", min: 0, max: 1, step: 0.01, def: 0.02 },
        { key: "y_bottom", label: "Низ Y (0–1)", min: 0, max: 1, step: 0.01, def: 0.66 },
        { key: "segments", label: "Сегментов", min: 3, max: 40, step: 1, def: 12 },
        { key: "jitter", label: "Дрожание, px", min: 0, max: 400, step: 5, def: 90 },
        { key: "branches", label: "Ветвей", min: 0, max: 4, step: 1, def: 2 },
        { key: "thickness", label: "Толщина ядра, px", min: 1, max: 30, step: 0.5, def: 5 },
        { key: "color", label: "Цвет", kind: "color", def: "#bfe6ff" },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
      ],
    },
    {
      type: "confetti",
      label: "Конфетти",
      params: [
        { key: "count", label: "Количество", min: 1, max: 400, step: 1, def: 60 },
        { key: "colors", label: "Палитра (hex через запятую)", kind: "colors", def: ["#f2c954", "#e85d4a", "#5bc8f5", "#63d68b", "#b98cff", "#fff3d6"] },
        { key: "size_min", label: "Размер мин, px", min: 2, max: 60, step: 1, def: 10 },
        { key: "size_max", label: "Размер макс, px", min: 2, max: 80, step: 1, def: 22 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.55 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 1.05 },
        { key: "sway_px", label: "Покачивание, px", min: 0, max: 300, step: 2, def: 52 },
        { key: "sway_cycles", label: "Колебаний за эффект", min: 0, max: 10, step: 0.1, def: 1.8 },
        { key: "spin_cycles", label: "Кувырков за эффект", min: 0, max: 8, step: 0.1, def: 2.4 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.95 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.45 },
        { key: "ratio", label: "Высота / ширина", min: 0.1, max: 3, step: 0.05, def: 0.6 },
        { key: "safe_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 250 },
      ],
    },
    {
      type: "stars",
      label: "Звёзды",
      params: [
        { key: "count", label: "Количество", min: 1, max: 300, step: 1, def: 32 },
        { key: "colors", label: "Палитра (hex через запятую)", kind: "colors", def: ["#fff6dc", "#ffe08a", "#ffd166", "#bfe6ff", "#d9c4ff"] },
        { key: "size_min", label: "Размер мин, px", min: 2, max: 80, step: 1, def: 12 },
        { key: "size_max", label: "Размер макс, px", min: 2, max: 120, step: 1, def: 28 },
        { key: "spawn_ms", label: "Разброс появления, мс", min: 0, max: 5000, step: 10, def: 900 },
        { key: "life_ms", label: "Жизнь звезды, мс", min: 50, max: 5000, step: 10, def: 850 },
        { key: "x_min", label: "X от (0–1)", min: 0, max: 1, step: 0.01, def: 0.05 },
        { key: "x_max", label: "X до (0–1)", min: 0, max: 1, step: 0.01, def: 0.95 },
        { key: "y_min", label: "Y от (0–1)", min: 0, max: 1, step: 0.01, def: 0.08 },
        { key: "y_max", label: "Y до (0–1)", min: 0, max: 1, step: 0.01, def: 0.86 },
        { key: "center_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 230 },
        { key: "five_point_ratio", label: "Доля пятиконечных звёзд", min: 0, max: 1, step: 0.05, def: 0.35 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
      ],
    },
    {
      type: "fountain",
      label: "Фонтан монет",
      params: [
        { key: "count", label: "Количество монет", min: 1, max: 200, step: 1, def: 34 },
        { key: "start_radius", label: "Стартовое кольцо от центра, px", min: 0, max: 600, step: 5, def: 90 },
        { key: "angle_min", label: "Угол от, ° (270 — вверх)", min: -360, max: 360, step: 1, def: 195 },
        { key: "angle_max", label: "Угол до, °", min: -360, max: 720, step: 1, def: 345 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 0, max: 3000, step: 10, def: 620 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 0, max: 3000, step: 10, def: 1150 },
        { key: "gravity", label: "Гравитация, px/с²", min: -3000, max: 4000, step: 20, def: 1400 },
        { key: "size_min", label: "Размер монеты мин, px", min: 8, max: 160, step: 1, def: 30 },
        { key: "size_max", label: "Размер монеты макс, px", min: 8, max: 160, step: 1, def: 54 },
        { key: "spin_speed", label: "Скорость вращения, рад/с", min: 0, max: 20, step: 0.1, def: 5.0 },
        { key: "glow", label: "Свечение монет", min: 0, max: 1, step: 0.01, def: 0.55 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "spawn_ms", label: "Разброс старта, мс", min: 0, max: 3000, step: 10, def: 220 },
        { key: "life_ms", label: "Жизнь монеты, мс", min: 100, max: 5000, step: 10, def: 1200 },
      ],
    },
    {
      type: "loot",
      label: "Дождь добычи",
      params: [
        { key: "count", label: "Количество", min: 1, max: 200, step: 1, def: 26 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.5 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 0.95 },
        { key: "size_min", label: "Размер мин, px", min: 16, max: 160, step: 1, def: 42 },
        { key: "size_max", label: "Размер макс, px", min: 16, max: 160, step: 1, def: 68 },
        { key: "sway_px", label: "Покачивание, px", min: 0, max: 120, step: 1, def: 24 },
        { key: "sway_cycles", label: "Колебаний за эффект", min: 0, max: 5, step: 0.1, def: 1.1 },
        { key: "tilt_deg", label: "Наклон, °", min: 0, max: 45, step: 1, def: 14 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.95 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "safe_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 260 },
      ],
    },
    {
      type: "vortex",
      label: "Вихрь карт",
      params: [
        { key: "count", label: "Количество карт", min: 1, max: 120, step: 1, def: 18 },
        { key: "radius_start", label: "Радиус орбиты начальный, px", min: 0, max: 900, step: 5, def: 150 },
        { key: "radius_end", label: "Радиус орбиты конечный, px", min: 10, max: 1600, step: 10, def: 430 },
        { key: "turns", label: "Оборотов за эффект", min: 0, max: 6, step: 0.05, def: 1.35 },
        { key: "wobble_px", label: "Колебание радиуса, px", min: 0, max: 200, step: 2, def: 24 },
        { key: "size_min", label: "Размер мин, px", min: 16, max: 200, step: 1, def: 44 },
        { key: "size_max", label: "Размер макс, px", min: 16, max: 200, step: 1, def: 64 },
        { key: "spin_cycles", label: "Кувырков карты за эффект", min: 0, max: 6, step: 0.05, def: 0.9 },
        { key: "clockwise", label: "По часовой стрелке", kind: "bool", def: true },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.92 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.25 },
      ],
    },
    {
      type: "flash",
      label: "Вспышка",
      params: [
        { key: "color", label: "Цвет", kind: "color", def: "#fff2cc" },
        { key: "alpha", label: "Яркость", min: 0.02, max: 1, step: 0.01, def: 0.28 },
        { key: "fade_p", label: "Доля затухания", min: 0.05, max: 1, step: 0.01, def: 0.4 },
      ],
    },
  ];

  const TYPE_BY_NAME = {};
  TYPES.forEach((t) => { TYPE_BY_NAME[t.type] = t; });

  // ---------- числа и цвета ----------
  function clamp(v, lo, hi) { return v < lo ? lo : v > hi ? hi : v; }
  function fract(x) { return x - Math.floor(x); }

  function toNum(v, def) {
    if (typeof v === "number" && isFinite(v)) return v;
    if (typeof v === "string") {
      const n = parseFloat(v.replace(",", "."));
      if (isFinite(n)) return n;
    }
    return def;
  }

  function normHex(v, def) {
    if (typeof v === "string") {
      let s = v.trim();
      if (s && s[0] !== "#") s = "#" + s;
      if (/^#[0-9a-fA-F]{3}$/.test(s)) {
        s = "#" + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
      }
      if (/^#[0-9a-fA-F]{6}$/.test(s)) return s.toLowerCase();
    }
    return def;
  }

  function normPalette(v, def) {
    let list = v;
    if (typeof v === "string") list = v.split(/[,;\s]+/).filter(Boolean);
    if (!Array.isArray(list)) return def.slice();
    const out = [];
    for (const item of list) {
      if (typeof item !== "string") continue;
      let s = item.trim();
      if (!s) continue;
      if (s[0] !== "#") s = "#" + s;
      if (/^#[0-9a-fA-F]{3}$/.test(s)) s = "#" + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
      if (/^#[0-9a-fA-F]{6}$/.test(s)) out.push(s.toLowerCase());
    }
    return out.length ? out : def.slice();
  }

  function parseHex(hex) {
    const h = normHex(hex, "#ffffff");
    return {
      r: parseInt(h.slice(1, 3), 16) / 255,
      g: parseInt(h.slice(3, 5), 16) / 255,
      b: parseInt(h.slice(5, 7), 16) / 255,
    };
  }

  function rgbStr(c) {
    return Math.round(clamp(c.r, 0, 1) * 255) + "," + Math.round(clamp(c.g, 0, 1) * 255) + "," + Math.round(clamp(c.b, 0, 1) * 255);
  }

  function rgba(hex, a) {
    const c = parseHex(hex);
    return "rgba(" + rgbStr(c) + "," + clamp(a, 0, 1).toFixed(3) + ")";
  }

  function mixHex(a, b, t) {
    const ca = parseHex(a), cb = parseHex(b), k = clamp(t, 0, 1);
    return "rgb(" + rgbStr({ r: ca.r + (cb.r - ca.r) * k, g: ca.g + (cb.g - ca.g) * k, b: ca.b + (cb.b - ca.b) * k }) + ")";
  }

  function lighten(hex, t) { return mixHex(hex, "#ffffff", t); }

  // Реальные иконки игры (assets.js генерируется build_assets.py из ui-rune/assets).
  const imageCache = {};
  function img(name) {
    const src = global.FX_IMAGES && global.FX_IMAGES[name];
    if (!src || typeof Image === "undefined") return null;
    let im = imageCache[name];
    if (!im) {
      im = new Image();
      im.src = src;
      imageCache[name] = im;
    }
    return im.complete && im.naturalWidth > 0 ? im : null;
  }

  // ---------- детерминированный RNG (совпадает с Rust) ----------
  function hash32(x) {
    x = x >>> 0;
    x ^= x >>> 16;
    x = Math.imul(x, 0x7feb352d) >>> 0;
    x ^= x >>> 15;
    x = Math.imul(x, 0x846ca68b) >>> 0;
    x ^= x >>> 16;
    return x >>> 0;
  }

  function rnd(seed, n) {
    const x = hash32((seed + Math.imul(n >>> 0, 0x9e3779b9)) >>> 0);
    return (x >>> 8) / 16777216;
  }

  function layerSeed(baseSeed, effectIndex, layerIndex, layerSeedValue) {
    const mix = Math.imul((effectIndex * 131 + layerIndex * 17 + 1) >>> 0, 0x85ebca6b) >>> 0;
    return hash32(((baseSeed >>> 0) ^ mix ^ (layerSeedValue >>> 0)) >>> 0);
  }

  function easeOutCubic(t) { const u = 1 - clamp(t, 0, 1); return 1 - u * u * u; }

  // ---------- нормализация ----------
  // Целочисленные параметры (в Rust — iclamp/round); остальные числа не округляются.
  const INT_KEYS = {
    count: true, bursts: true, particles: true, bolts: true, waves: true,
    segments: true, branches: true,
  };
  function isIntKey(key) { return INT_KEYS[key] === true; }

  function normalizeLayer(raw) {
    if (!raw || typeof raw !== "object") return null;
    const schema = TYPE_BY_NAME[raw.type];
    if (!schema) return null;
    const out = {
      type: schema.type,
      delay_ms: clamp(Math.round(toNum(raw.delay_ms, 0)), 0, 5000),
      seed: Math.max(0, Math.min(4294967295, Math.round(toNum(raw.seed, 0)))),
    };
    for (const p of schema.params) {
      if (p.kind === "color") out[p.key] = normHex(raw[p.key], p.def);
      else if (p.kind === "colors") out[p.key] = normPalette(raw[p.key], p.def);
      else if (p.kind === "bool") out[p.key] = typeof raw[p.key] === "boolean" ? raw[p.key] : p.def;
      else {
        let v = clamp(toNum(raw[p.key], p.def), p.min, p.max);
        if (isIntKey(p.key)) v = Math.round(v);
        out[p.key] = v;
      }
    }
    return out;
  }

  function normalizeEffect(raw) {
    if (!raw || typeof raw !== "object") throw new Error("JSON должен быть объектом эффекта");
    const rawId = typeof raw.id === "string" ? raw.id : "custom";
    const id = rawId.trim().toLowerCase().replace(/[^a-z0-9_\-]+/g, "_").replace(/^_+|_+$/g, "") || "custom";
    const rawName = typeof raw.name === "string" ? raw.name : id;
    const name = rawName.trim() || id;
    const rawDuration = toNum(raw.duration_ms, NaN);
    const duration_ms = clamp(Math.round(Number.isFinite(rawDuration) ? rawDuration : 2200), 300, 10000);
    const layersIn = Array.isArray(raw.layers) ? raw.layers : [];
    const layers = layersIn.map(normalizeLayer).filter(Boolean);
    return { version: 1, id, name, duration_ms, layers };
  }

  function defaultLayer(type) {
    const schema = TYPE_BY_NAME[type];
    if (!schema) return null;
    return normalizeLayer({ type });
  }

  // ---------- примитивы ----------
  function roundRect(ctx, x, y, w, h, r) {
    const rr = Math.max(0, Math.min(r, w / 2, h / 2));
    ctx.beginPath();
    ctx.moveTo(x + rr, y);
    ctx.arcTo(x + w, y, x + w, y + h, rr);
    ctx.arcTo(x + w, y + h, x, y + h, rr);
    ctx.arcTo(x, y + h, x, y, rr);
    ctx.arcTo(x, y, x + w, y, rr);
    ctx.closePath();
  }

  function glow(ctx, x, y, radius, color, alpha) {
    if (radius <= 0.2 || alpha <= 0.004) return;
    const g = ctx.createRadialGradient(x, y, 0, x, y, radius);
    g.addColorStop(0, rgba(color, alpha));
    g.addColorStop(0.35, rgba(color, alpha * 0.55));
    g.addColorStop(1, rgba(color, 0));
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.arc(x, y, radius, 0, TAU);
    ctx.fill();
  }

  function drawRing(ctx, cx, cy, radius, width, color, alpha, glowAmt) {
    if (radius <= 0.5 || alpha <= 0.004) return;
    if (glowAmt > 0) {
      ctx.beginPath();
      ctx.arc(cx, cy, radius, 0, TAU);
      ctx.lineWidth = width * 4.4;
      ctx.strokeStyle = rgba(color, alpha * glowAmt * 0.85);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.arc(cx, cy, radius, 0, TAU);
    ctx.lineWidth = width;
    ctx.strokeStyle = rgba(color, alpha);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(cx, cy, radius, 0, TAU);
    ctx.lineWidth = Math.max(0.7, width * 0.38);
    ctx.strokeStyle = rgba(lighten(color, 0.65), alpha * 0.75);
    ctx.stroke();
  }

  function drawCardSpriteAt(ctx, cx, cy, size, angle, alpha) {
    if (alpha <= 0.004) return;
    const im = img("card");
    if (im) {
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(angle);
      ctx.globalAlpha = clamp(alpha, 0, 1);
      ctx.drawImage(im, -size / 2, -size / 2, size, size);
      ctx.restore();
      return;
    }
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(angle);
    ctx.globalAlpha = clamp(alpha, 0, 1);
    const x = -size / 2, y = -size / 2;
    const r = Math.min(10, Math.max(2, size * 0.1));
    roundRect(ctx, x, y, size, size, r);
    const bg = ctx.createLinearGradient(x, y, x + size, y + size);
    bg.addColorStop(0, "#2a3448");
    bg.addColorStop(1, "#141a26");
    ctx.fillStyle = bg;
    ctx.fill();
    // золотая рамка
    const inset = size * 0.075;
    roundRect(ctx, x + inset, y + inset, size - inset * 2, size - inset * 2, Math.max(1.5, size * 0.09));
    ctx.lineWidth = Math.max(1.2, size * 0.038);
    ctx.strokeStyle = "rgba(242,201,84,0.95)";
    ctx.stroke();
    // ромб-эмблема с бликом
    const d = size * 0.21;
    ctx.beginPath();
    ctx.moveTo(0, -d);
    ctx.lineTo(d * 0.72, 0);
    ctx.lineTo(0, d);
    ctx.lineTo(-d * 0.72, 0);
    ctx.closePath();
    const dg = ctx.createLinearGradient(-d, -d, d, d);
    dg.addColorStop(0, "#fff4c2");
    dg.addColorStop(0.5, "#f2c954");
    dg.addColorStop(1, "#b8861f");
    ctx.fillStyle = dg;
    ctx.fill();
    // блик на карте
    ctx.beginPath();
    ctx.moveTo(x + inset, y + inset);
    ctx.lineTo(x + size * 0.55, y + inset);
    ctx.lineTo(x + inset, y + size * 0.55);
    ctx.closePath();
    ctx.fillStyle = "rgba(255,255,255,0.10)";
    ctx.fill();
    ctx.restore();
  }

  function drawGoldSpriteAt(ctx, cx, cy, w, h, angle, alpha) {
    if (alpha <= 0.004 || w <= 0.5) return;
    const im = img("gold");
    if (im) {
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(angle);
      ctx.globalAlpha = clamp(alpha, 0, 1);
      ctx.drawImage(im, -w / 2, -h / 2, w, h);
      ctx.restore();
      return;
    }
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(angle);
    ctx.scale(w / Math.max(1, h), 1);
    const r = h / 2;
    ctx.globalAlpha = clamp(alpha, 0, 1);
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, TAU);
    const g = ctx.createRadialGradient(-r * 0.32, -r * 0.36, r * 0.1, 0, 0, r);
    g.addColorStop(0, "#fff7cf");
    g.addColorStop(0.5, "#f2c954");
    g.addColorStop(0.86, "#d39b27");
    g.addColorStop(1, "#a87314");
    ctx.fillStyle = g;
    ctx.fill();
    ctx.lineWidth = Math.max(1, h * 0.07);
    ctx.strokeStyle = "rgba(110,73,10,0.85)";
    ctx.stroke();
    // внутренний ободок
    ctx.beginPath();
    ctx.arc(0, 0, r * 0.72, 0, TAU);
    ctx.lineWidth = Math.max(0.8, h * 0.045);
    ctx.strokeStyle = "rgba(255,240,180,0.55)";
    ctx.stroke();
    // блик
    ctx.beginPath();
    ctx.arc(-r * 0.28, -r * 0.32, r * 0.2, 0, TAU);
    ctx.fillStyle = "rgba(255,255,255,0.7)";
    ctx.fill();
    ctx.restore();
  }

  /** Рисует реальную иконку приложения (card/gold/trophy/gear/...); иначе — векторный fallback. */
  function drawIconAt(ctx, name, cx, cy, w, h, angle, alpha) {
    if (alpha <= 0.004) return;
    const im = img(name);
    if (im) {
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(angle);
      ctx.globalAlpha = clamp(alpha, 0, 1);
      ctx.drawImage(im, -w / 2, -h / 2, w, h);
      ctx.restore();
      return;
    }
    if (name === "card") { drawCardSpriteAt(ctx, cx, cy, Math.min(w, h), angle, alpha); return; }
    if (name === "gold") { drawGoldSpriteAt(ctx, cx, cy, w, h, angle, alpha); return; }
    const colors = { trophy: "#f2c954", gear: "#9aa7b8", consumable: "#e0604f", resource: "#8fd07a", items: "#c89b58" };
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(angle);
    roundRect(ctx, -w / 2, -h / 2, w, h, Math.min(6, w * 0.15));
    ctx.fillStyle = rgba(colors[name] || "#c89b58", alpha);
    ctx.fill();
    ctx.restore();
  }

  function drawStar4(ctx, x, y, size, color, alpha, angle) {
    if (size < 1 || alpha <= 0.004) return;
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(angle);
    glow(ctx, 0, 0, size * 0.95, color, alpha * 0.55);
    const R = size * 0.52, r = R * 0.17;
    ctx.beginPath();
    for (let i = 0; i < 8; i++) {
      const a = i * Math.PI / 4;
      const rad = i % 2 === 0 ? R : r;
      const px = Math.cos(a) * rad, py = Math.sin(a) * rad;
      if (i === 0) ctx.moveTo(px, py); else ctx.lineTo(px, py);
    }
    ctx.closePath();
    const g = ctx.createRadialGradient(0, 0, 0, 0, 0, R);
    g.addColorStop(0, rgba("#ffffff", alpha));
    g.addColorStop(0.32, rgba(lighten(color, 0.5), alpha));
    g.addColorStop(1, rgba(color, alpha * 0.9));
    ctx.fillStyle = g;
    ctx.fill();
    ctx.beginPath();
    ctx.arc(0, 0, R * 0.18, 0, TAU);
    ctx.fillStyle = rgba("#ffffff", alpha);
    ctx.fill();
    ctx.restore();
  }

  function drawStar5(ctx, x, y, size, color, alpha) {
    if (size < 1 || alpha <= 0.004) return;
    ctx.save();
    ctx.translate(x, y);
    glow(ctx, 0, 0, size * 0.8, color, alpha * 0.5);
    const R = size * 0.47, r = R * 0.42;
    ctx.beginPath();
    for (let i = 0; i < 10; i++) {
      const a = -Math.PI / 2 + i * Math.PI / 5;
      const rad = i % 2 === 0 ? R : r;
      const px = Math.cos(a) * rad, py = Math.sin(a) * rad;
      if (i === 0) ctx.moveTo(px, py); else ctx.lineTo(px, py);
    }
    ctx.closePath();
    const g = ctx.createRadialGradient(-R * 0.28, -R * 0.32, R * 0.05, 0, 0, R * 1.08);
    g.addColorStop(0, rgba("#ffffff", alpha));
    g.addColorStop(0.42, rgba(lighten(color, 0.4), alpha));
    g.addColorStop(1, rgba(color, alpha));
    ctx.fillStyle = g;
    ctx.fill();
    ctx.lineWidth = Math.max(1, size * 0.035);
    ctx.strokeStyle = rgba("#fff9ea", alpha * 0.85);
    ctx.stroke();
    ctx.restore();
  }

  function drawPaper(ctx, cx, cy, w, h, angle, sx, color, alpha) {
    if (w <= 0.5 || h <= 0.5 || alpha <= 0.004) return;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(angle);
    ctx.scale(Math.max(0.05, sx), 1);
    const x = -w / 2, y = -h / 2, r = Math.min(3, w * 0.2);
    roundRect(ctx, x, y, w, h, r);
    const g = ctx.createLinearGradient(x, y, x + w * 0.8, y + h);
    g.addColorStop(0, rgba(lighten(color, 0.62), alpha));
    g.addColorStop(0.45, rgba(color, alpha));
    g.addColorStop(1, rgba(mixHex(color, "#000000", 0.3), alpha));
    ctx.fillStyle = g;
    ctx.fill();
    ctx.fillStyle = rgba("#ffffff", alpha * 0.4);
    ctx.fillRect(x + w * 0.14, y + h * 0.12, w * 0.72, Math.max(1, h * 0.16));
    ctx.restore();
  }

  function drawMeteorTail(ctx, bx, by, x, y, head, color, alpha) {
    ctx.save();
    ctx.lineCap = "round";
    const g = ctx.createLinearGradient(bx, by, x, y);
    g.addColorStop(0, rgba(color, 0));
    g.addColorStop(0.55, rgba(color, alpha * 0.32));
    g.addColorStop(0.88, rgba(lighten(color, 0.3), alpha * 0.8));
    g.addColorStop(1, rgba(lighten(color, 0.65), alpha));
    ctx.strokeStyle = g;
    ctx.lineWidth = head * 1.15;
    ctx.beginPath(); ctx.moveTo(bx, by); ctx.lineTo(x, y); ctx.stroke();
    const g2 = ctx.createLinearGradient(bx, by, x, y);
    g2.addColorStop(0, rgba("#ffffff", 0));
    g2.addColorStop(0.7, rgba("#ffffff", alpha * 0.35));
    g2.addColorStop(1, rgba("#ffffff", alpha * 0.95));
    ctx.strokeStyle = g2;
    ctx.lineWidth = Math.max(1, head * 0.45);
    ctx.beginPath(); ctx.moveTo(bx, by); ctx.lineTo(x, y); ctx.stroke();
    ctx.restore();
  }

  function drawBoltSegment(ctx, x1, y1, x2, y2, thick, color, alpha) {
    const dx = x2 - x1, dy = y2 - y1;
    const len = Math.hypot(dx, dy);
    if (len < 0.01 || alpha <= 0.004) return;
    ctx.save();
    ctx.translate((x1 + x2) / 2, (y1 + y2) / 2);
    ctx.rotate(Math.atan2(dy, dx));
    ctx.lineCap = "round";
    ctx.beginPath(); ctx.moveTo(-len / 2, 0); ctx.lineTo(len / 2, 0);
    ctx.strokeStyle = rgba(color, alpha * 0.22);
    ctx.lineWidth = thick * 3.8;
    ctx.stroke();
    ctx.strokeStyle = rgba(color, alpha * 0.65);
    ctx.lineWidth = thick * 1.8;
    ctx.stroke();
    ctx.strokeStyle = rgba(lighten(color, 0.78), alpha);
    ctx.lineWidth = thick;
    ctx.stroke();
    ctx.restore();
  }

  // ---------- слои ----------
  function drawRings(ctx, s, local_ms, p, W, H, seed) {
    const cx = W / 2, cy = H / 2;
    for (let i = 0; i < s.count; i++) {
      const off = i * s.stagger;
      const denom = Math.max(0.15, 1 - off);
      const t = clamp((p - off) / denom, 0, 1);
      const radius = s.start_radius + (s.end_radius - s.start_radius) * easeOutCubic(t);
      const alpha = s.alpha * (1 - t);
      if (radius <= 0.5 || alpha <= 0.004) continue;
      drawRing(ctx, cx, cy, radius, s.width, s.color, alpha, s.glow);
    }
  }

  function drawCards(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(4, Math.round(s.count * share));
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const r5 = rnd(seed, i * 6 + 5);
      const r6 = rnd(seed, i * 6 + 6);
      const speed = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const phase = fract(p * speed + r4);
      const theta = (p * s.sway_cycles + r5) * TAU;
      const x = 10 + r1 * (W - s.size - 26) + Math.sin(theta) * s.sway_px;
      const y = -s.size * 2.5 + phase * (H + s.size * 5);
      const dx = x + s.size / 2 - W / 2, dy = y + s.size / 2 - H / 2;
      if (Math.hypot(dx, dy) < s.safe_radius) continue;
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      const angle = Math.sin(theta + 0.9 + r6 * 1.4) * s.tilt_deg * Math.PI / 180;
      drawCardSpriteAt(ctx, x + s.size / 2, y + s.size / 2, s.size, angle, alpha);
    }
  }

  function drawCoins(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(5, Math.round(s.count * share));
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 7 + 1);
      const r2 = rnd(seed, i * 7 + 2);
      const r3 = rnd(seed, i * 7 + 3);
      const r4 = rnd(seed, i * 7 + 4);
      const r5 = rnd(seed, i * 7 + 5);
      const r6 = rnd(seed, i * 7 + 6);
      const size = s.size_min + r3 * (s.size_max - s.size_min);
      const speed = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const phase = fract(p * speed + r4);
      const theta = (p * s.sway_cycles + r5) * TAU;
      const x = 10 + r1 * (W - size - 20) + Math.sin(theta) * s.sway_px;
      const y = -80 + phase * (H + 160);
      const dx = x + size / 2 - W / 2, dy = y + size / 2 - H / 2;
      if (Math.hypot(dx, dy) < s.safe_radius) continue;
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      const spin = (p * s.spin_cycles + r6) * TAU;
      const sx = 0.28 + 0.72 * Math.abs(Math.cos(spin));
      const angle = Math.sin(theta + 0.4) * s.tilt_deg * Math.PI / 180;
      drawGoldSpriteAt(ctx, x + size / 2, y + size / 2, size * sx, size, angle, alpha);
    }
  }

  function drawSparks(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(1, Math.round(s.count * share));
    const ox = s.origin_x * W, oy = s.origin_y * H;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const r5 = rnd(seed, i * 6 + 5);
      const start = r1 * s.spawn_ms;
      const dt = local_ms - start;
      if (dt < 0 || dt >= s.life_ms) continue;
      const sec = dt / 1000;
      const ang = (s.angle_min + r2 * (s.angle_max - s.angle_min)) * Math.PI / 180;
      const v = s.speed_min + r3 * (s.speed_max - s.speed_min);
      const dist = s.start_radius + v * sec;
      const x = ox + Math.cos(ang) * dist;
      const y = oy + Math.sin(ang) * dist + 0.5 * s.gravity * sec * sec;
      const vx = Math.cos(ang) * v;
      const vy = Math.sin(ang) * v + s.gravity * sec;
      const sp = Math.hypot(vx, vy) || 1;
      const size = s.size_min + r4 * (s.size_max - s.size_min);
      const fade = clamp(1 - dt / s.life_ms, 0, 1);
      const twinkle = 0.78 + 0.22 * Math.sin(dt * 0.05 + r5 * TAU);
      const alpha = clamp(fade * s.alpha * twinkle, 0, 1);
      const trail = s.trail_length * (0.4 + 0.6 * fade);
      const hot = lighten(s.color, 0.55);
      if (trail > 1) {
        for (let q = 1; q <= 2; q++) {
          const f = (q / 2) * trail;
          glow(ctx, x - vx / sp * f, y - vy / sp * f, size * (1.7 - 0.45 * q), s.color, alpha * (0.44 - 0.17 * q));
        }
      }
      glow(ctx, x, y, size * 2.2, hot, alpha);
    }
  }

  function drawFireworks(ctx, s, local_ms, p, W, H, seed, share) {
    const per = Math.max(1, Math.round(s.particles * share));
    const palette = s.colors;
    for (let b = 0; b < s.bursts; b++) {
      const start = b * s.burst_delay_ms;
      const age = local_ms - start;
      if (age < 0 || age >= s.life_ms) continue;
      const bu = b;
      const base = bu * 7919;
      const cx = (s.x_min + rnd(seed, base + 1) * (s.x_max - s.x_min)) * W;
      const cy = (s.y_min + rnd(seed, base + 2) * (s.y_max - s.y_min)) * H;
      const color = palette[Math.floor(rnd(seed, base + 3) * palette.length) % palette.length];
      const hot = lighten(color, 0.35);
      const flashP = clamp(age / 220, 0, 1);
      if (flashP < 1) {
        glow(ctx, cx, cy, s.flash_size * (0.7 + 0.3 * (1 - flashP)), hot, s.alpha * (1 - flashP) * (1 - flashP) * 0.85);
      }
      const sec = age / 1000;
      const lifeFade = clamp(1 - age / s.life_ms, 0, 1);
      for (let k = 0; k < per; k++) {
        const ib = bu * 100003 + k * 5 + 11;
        const r1 = rnd(seed, ib + 0);
        const r2 = rnd(seed, ib + 1);
        const r3 = rnd(seed, ib + 2);
        const r4 = rnd(seed, ib + 3);
        const r5 = rnd(seed, ib + 4);
        const ang = r1 * TAU;
        let v = s.speed_min + r2 * (s.speed_max - s.speed_min);
        if (k % 5 < 2) v *= s.inner_ratio;
        const x = cx + Math.cos(ang) * v * sec;
        const y = cy + Math.sin(ang) * v * sec + 0.5 * s.gravity * sec * sec;
        const vx = Math.cos(ang) * v, vy = Math.sin(ang) * v + s.gravity * sec;
        const sp = Math.hypot(vx, vy) || 1;
        const size = s.size_min + r3 * (s.size_max - s.size_min);
        const twinkle = 0.62 + 0.38 * Math.sin(age * 0.035 + r4 * TAU);
        const alpha = clamp(lifeFade * s.alpha * twinkle, 0, 1);
        const trail = s.trail_length * (0.4 + 0.6 * lifeFade);
        if (trail > 1) {
          glow(ctx, x - vx / sp * trail, y - vy / sp * trail, size * 1.5, color, alpha * 0.45 * (0.7 + 0.3 * r5));
        }
        glow(ctx, x, y, size * 2.1, hot, alpha);
      }
    }
  }

  // Направление диагонального метеора: из левого верхнего угла в правый нижний
  // (+ небольшой разброс угла) — как meteor_diagonal_dir в fx.rs.
  function meteorDiagonalDir(W, H, r) {
    const len = Math.max(1, Math.hypot(W, H));
    const ux = W / len, uy = H / len;
    const jitter = (r - 0.5) * 0.24;
    const sj = Math.sin(jitter), cj = Math.cos(jitter);
    return [ux * cj - uy * sj, ux * sj + uy * cj];
  }

  function drawMeteors(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(1, Math.round(s.count * share));
    const a = s.angle_deg * Math.PI / 180;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 7 + 1);
      const r2 = rnd(seed, i * 7 + 2);
      const r3 = rnd(seed, i * 7 + 3);
      const r4 = rnd(seed, i * 7 + 4);
      const r5 = rnd(seed, i * 7 + 5);
      const r6 = rnd(seed, i * 7 + 6);
      const r7 = rnd(seed, i * 7 + 7);
      let dx, dy, x0, y0;
      if (s.diagonal) {
        [dx, dy] = meteorDiagonalDir(W, H, r2);
        x0 = -s.length * 0.35 + r3 * W * 0.24;
        y0 = -s.length * 0.35 + r4 * H * 0.16;
      } else {
        const sign = s.side_spawn ? (i % 2 === 0 ? 1 : -1) : 1;
        const ang = s.side_spawn ? a * sign : a;
        dx = Math.sin(ang); dy = Math.cos(ang);
        if (s.side_spawn) {
          x0 = sign > 0 ? (-0.08 + r3 * 0.44) * W : (0.64 + r3 * 0.44) * W;
        } else {
          x0 = (-0.15 + r3 * 1.3) * W;
        }
        y0 = -30 - r4 * s.length * 0.5;
      }
      const start = r1 * s.spawn_ms;
      const dt = local_ms - start;
      if (dt < 0 || dt >= s.life_ms) continue;
      const sec = dt / 1000;
      const v = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const x = x0 + dx * v * sec;
      const y = y0 + dy * v * sec;
      if (x < -s.length || x > W + s.length || y > H + s.length) continue;
      const lifeFade = clamp(1 - dt / s.life_ms, 0, 1);
      const tailLen = s.length * (0.75 + 0.25 * r5);
      const head = s.thickness * (0.85 + 0.35 * r6);
      const alpha = clamp(lifeFade * s.alpha, 0, 1);
      const bx = x - dx * tailLen, by = y - dy * tailLen;
      drawMeteorTail(ctx, bx, by, x, y, head, s.color, alpha * 0.92);
      // пылинки-искры за хвостом
      glow(ctx, x - dx * tailLen * 0.42 + (r7 - 0.5) * head * 1.5, y - dy * tailLen * 0.42, head * 0.75, s.color, alpha * 0.55);
      glow(ctx, x, y, head * 3.3, s.color, alpha * 0.9);
      glow(ctx, x, y, head * 1.25, lighten(s.color, 0.78), alpha);
    }
  }

  function drawLightning(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(3, Math.round(s.segments));
    for (let w = 0; w < s.waves; w++) {
      const waveStart = w * s.interval_ms;
      for (let b = 0; b < s.bolts; b++) {
        const idx = w * 1000 + b * 37;
        const r1 = rnd(seed, idx + 1);
        const r2 = rnd(seed, idx + 2);
        const r3 = rnd(seed, idx + 3);
        const start = waveStart + r1 * s.spawn_ms;
        const dt = local_ms - start;
        if (dt < 0 || dt >= s.life_ms) continue;
        const phase = dt / s.life_ms;
        let flicker;
        if (phase < 0.18) flicker = 1.0;
        else if (phase < 0.36) flicker = 0.35;
        else if (phase < 0.58) flicker = 0.95;
        else flicker = clamp((1 - phase) / 0.42, 0, 1);
        const alpha = clamp(flicker * s.alpha, 0, 1);
        if (alpha <= 0.004) continue;
        const baseX = (s.x_min + r2 * (s.x_max - s.x_min)) * W;
        const y0 = s.y_top * H, y1 = s.y_bottom * H;
        const slant = (r3 - 0.5) * W * 0.07;
        const verts = [];
        for (let k = 0; k <= n; k++) {
          const fr = k / n;
          const env = Math.pow(Math.sin(Math.PI * fr), 0.7);
          const jx = (rnd(seed, idx * 53 + k * 3 + 5) - 0.5) * 2 * s.jitter * env;
          const jy = (rnd(seed, idx * 53 + k * 3 + 6) - 0.5) * s.jitter * 0.3 * env;
          verts.push([baseX + slant * fr + jx, y0 + (y1 - y0) * fr + jy]);
        }
        for (let k = 0; k < n; k++) {
          drawBoltSegment(ctx, verts[k][0], verts[k][1], verts[k + 1][0], verts[k + 1][1], s.thickness, s.color, alpha);
        }
        // ветви
        const brs = Math.max(0, Math.round(s.branches));
        for (let br = 0; br < brs; br++) {
          const rb1 = rnd(seed, idx * 97 + br * 29 + 7);
          const rb2 = rnd(seed, idx * 97 + br * 29 + 8);
          const rb3 = rnd(seed, idx * 97 + br * 29 + 9);
          const k0 = Math.min(n - 1, 2 + Math.floor(rb1 * Math.max(1, n - 4)));
          let bx = verts[k0][0], by = verts[k0][1];
          const sign = rb2 < 0.5 ? -1 : 1;
          const bseg = 4;
          const stepY = ((y1 - y0) / n) * 0.72;
          for (let q = 1; q <= bseg; q++) {
            const nx = bx + sign * (8 + rb3 * 10) + (rnd(seed, idx * 131 + br * 17 + q * 3 + 1) - 0.5) * s.jitter * 0.55;
            const ny = by + stepY + (rnd(seed, idx * 131 + br * 17 + q * 3 + 2) - 0.5) * stepY * 0.4;
            const th = s.thickness * 0.5 * (1 - (q / bseg) * 0.35);
            const al = alpha * 0.75 * (1 - (q / (bseg + 1)) * 0.45);
            drawBoltSegment(ctx, bx, by, nx, ny, th, s.color, al);
            bx = nx; by = ny;
          }
        }
        // вспышка в точке удара
        const tip = verts[n];
        if (flicker > 0.5) {
          glow(ctx, tip[0], tip[1], s.thickness * 10, s.color, alpha * 0.35);
          glow(ctx, tip[0], tip[1], s.thickness * 3.5, lighten(s.color, 0.8), alpha * 0.7);
        }
      }
    }
  }

  function drawConfetti(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(2, Math.round(s.count * share));
    const palette = s.colors;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 7 + 1);
      const r2 = rnd(seed, i * 7 + 2);
      const r3 = rnd(seed, i * 7 + 3);
      const r4 = rnd(seed, i * 7 + 4);
      const r5 = rnd(seed, i * 7 + 5);
      const r6 = rnd(seed, i * 7 + 6);
      const r7 = rnd(seed, i * 7 + 7);
      const size = s.size_min + r3 * (s.size_max - s.size_min);
      const h = Math.max(2, size * s.ratio);
      const speed = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const phase = fract(p * speed + r4);
      const theta = (p * s.sway_cycles + r5) * TAU;
      const x = 10 + r1 * (W - size - 20) + Math.sin(theta) * s.sway_px;
      const y = -40 + phase * (H + 80);
      const dx = x + size / 2 - W / 2, dy = y + h / 2 - H / 2;
      if (Math.hypot(dx, dy) < s.safe_radius) continue;
      const spin = (p * s.spin_cycles + r6) * TAU;
      const sx = 0.22 + 0.78 * Math.abs(Math.cos(spin * 2));
      const angle = spin * 0.35 + Math.sin(theta + 1.1) * 0.55;
      const color = palette[Math.floor(r7 * palette.length) % palette.length];
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      drawPaper(ctx, x + size / 2, y + h / 2, size, h, angle, sx, color, alpha);
    }
  }

  function drawStars(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(1, Math.round(s.count * share));
    const palette = s.colors;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const r5 = rnd(seed, i * 6 + 5);
      const r6 = rnd(seed, i * 6 + 6);
      const start = r1 * s.spawn_ms;
      const dt = local_ms - start;
      if (dt < 0 || dt >= s.life_ms) continue;
      const lp = dt / s.life_ms;
      const x = (s.x_min + r2 * (s.x_max - s.x_min)) * W;
      const y = (s.y_min + r3 * (s.y_max - s.y_min)) * H;
      if (s.center_radius > 0 && Math.hypot(x - W / 2, y - H / 2) < s.center_radius) continue;
      const env = Math.sin(Math.PI * lp);
      const size = (s.size_min + r4 * (s.size_max - s.size_min)) * Math.pow(env, 0.75);
      if (size < 1) continue;
      const alpha = clamp(Math.pow(env, 0.8) * s.alpha, 0, 1);
      const color = palette[Math.floor(r5 * palette.length) % palette.length];
      if (r6 < s.five_point_ratio) drawStar5(ctx, x, y, size * 1.12, color, alpha);
      else drawStar4(ctx, x, y, size, color, alpha, 0);
    }
  }

  function drawFountain(ctx, s, local_ms, p, W, H, seed, share, origin) {
    const n = Math.max(1, Math.round(s.count * share));
    // Фонтан начинается из карточки дропа (origin = центр X / нижний край карточки),
    // если она есть; иначе — из центра экрана.
    const ox = origin ? origin.x : W / 2;
    const oy = origin ? origin.y : H / 2;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const r5 = rnd(seed, i * 6 + 5);
      const r6 = rnd(seed, i * 6 + 6);
      const start = r1 * s.spawn_ms;
      const dt = local_ms - start;
      if (dt < 0 || dt >= s.life_ms) continue;
      const sec = dt / 1000;
      const ang = (s.angle_min + r2 * (s.angle_max - s.angle_min)) * Math.PI / 180;
      const v = s.speed_min + r3 * (s.speed_max - s.speed_min);
      const sx0 = ox + Math.cos(ang) * s.start_radius;
      const sy0 = oy + Math.sin(ang) * s.start_radius;
      const x = sx0 + Math.cos(ang) * v * sec;
      const y = sy0 + Math.sin(ang) * v * sec + 0.5 * s.gravity * sec * sec;
      const size = s.size_min + r4 * (s.size_max - s.size_min);
      const dir = r6 < 0.5 ? -1 : 1;
      const spin = (r5 - 0.5) * TAU + s.spin_speed * sec * dir;
      const lp = dt / s.life_ms;
      const edge = clamp((1 - lp) / 0.25, 0, 1);
      const alpha = clamp(edge * s.alpha, 0, 1);
      if (s.glow > 0) glow(ctx, x, y, size * 0.95, "#ffd166", alpha * s.glow * 0.65);
      drawIconAt(ctx, "gold", x, y, size, size * 0.96, spin, alpha);
    }
  }

  function drawLoot(ctx, s, local_ms, p, W, H, seed, share) {
    const icons = ["trophy", "gear", "consumable", "resource", "items"];
    const n = Math.max(1, Math.round(s.count * share));
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 7 + 1);
      const r2 = rnd(seed, i * 7 + 2);
      const r3 = rnd(seed, i * 7 + 3);
      const r4 = rnd(seed, i * 7 + 4);
      const r5 = rnd(seed, i * 7 + 5);
      const r6 = rnd(seed, i * 7 + 6);
      const r7 = rnd(seed, i * 7 + 7);
      const size = s.size_min + r3 * (s.size_max - s.size_min);
      const speed = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const phase = fract(p * speed + r4);
      const theta = (p * s.sway_cycles + r5) * TAU;
      const x = 10 + r1 * (W - size - 26) + Math.sin(theta) * s.sway_px;
      const y = -size * 2 + phase * (H + size * 4);
      const dx = x + size / 2 - W / 2, dy = y + size / 2 - H / 2;
      if (Math.hypot(dx, dy) < s.safe_radius) continue;
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      const angle = Math.sin(theta + 0.9 + r6 * 1.4) * s.tilt_deg * Math.PI / 180;
      const icon = icons[Math.floor(r7 * icons.length) % icons.length];
      drawIconAt(ctx, icon, x + size / 2, y + size / 2, size, size, angle, alpha);
    }
  }

  function drawVortex(ctx, s, local_ms, p, W, H, seed, share) {
    const n = Math.max(1, Math.round(s.count * share));
    const dir = s.clockwise ? 1 : -1;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const r5 = rnd(seed, i * 6 + 5);
      const theta = r1 * TAU + dir * p * s.turns * TAU;
      const radius = s.radius_start + (s.radius_end - s.radius_start) * easeOutCubic(p)
        + Math.sin(p * 2 * TAU + r2 * TAU) * s.wobble_px;
      const x = W / 2 + Math.cos(theta) * radius;
      const y = H / 2 + Math.sin(theta) * radius;
      const size = s.size_min + r3 * (s.size_max - s.size_min);
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      const selfDir = r5 < 0.5 ? -1 : 1;
      const angle = theta + Math.PI / 2 + (r4 - 0.5) * 0.9 + p * s.spin_cycles * TAU * selfDir;
      drawIconAt(ctx, "card", x, y, size, size, angle, alpha);
    }
  }

  function drawFlash(ctx, s, local_ms, p, W, H, seed) {
    const u = clamp(p / Math.max(0.0001, s.fade_p), 0, 1);
    const alpha = s.alpha * (1 - u) * (1 - u);
    if (alpha <= 0.004) return;
    ctx.fillStyle = rgba(s.color, alpha);
    ctx.fillRect(0, 0, W, H);
  }

  const DRAWERS = {
    rings: drawRings,
    cards: drawCards,
    coins: drawCoins,
    sparks: drawSparks,
    fireworks: drawFireworks,
    meteors: drawMeteors,
    lightning: drawLightning,
    confetti: drawConfetti,
    stars: drawStars,
    fountain: drawFountain,
    loot: drawLoot,
    vortex: drawVortex,
    flash: drawFlash,
  };

  /**
   * Рисует один эффект. opts: { seed, share, intensity }.
   * elapsedMs — время с момента запуска эффекта.
   */
  function renderEffect(ctx, effect, elapsedMs, W, H, opts) {
    const o = opts || {};
    const baseSeed = (o.seed === undefined || o.seed === null) ? 12345 : (o.seed >>> 0);
    const share = o.share === undefined ? 1 : o.share;
    const intensity = o.intensity === undefined ? 1 : o.intensity;
    // Как в fx.rs: intensity (0.5..2.0) и share умножают число частиц слоёв.
    const density = Math.max(0.05, share * clamp(intensity, 0.5, 2.0));
    if (!effect || !Array.isArray(effect.layers)) return;
    const dur = Math.max(1, effect.duration_ms);
    if (elapsedMs < 0 || elapsedMs >= dur) return;
    for (let li = 0; li < effect.layers.length; li++) {
      const layer = effect.layers[li];
      const drawer = DRAWERS[layer.type];
      if (!drawer) continue;
      const delay = layer.delay_ms || 0;
      if (delay >= dur) continue;
      if (elapsedMs < delay) continue;
      const local = elapsedMs - delay;
      const span = Math.max(1, dur - delay);
      const p = clamp(local / span, 0, 1);
      if (p >= 1 && layer.type !== "flash") continue;
      const seed = layerSeed(baseSeed, 0, li, layer.seed || 0);
      drawer(ctx, layer, local, p, W, H, seed, density, o.fountainOrigin || null);
    }
  }

  /** Рисует несколько эффектов одновременно (id через запятую — как в приложении). */
  function renderKinds(ctx, effects, elapsedMs, W, H, opts) {
    const list = Array.isArray(effects) ? effects : [effects];
    for (let ei = 0; ei < list.length; ei++) {
      const eff = list[ei];
      if (!eff) continue;
      const o = Object.assign({}, opts || {});
      // В приложении каждый эффект получает свой base_seed: seed ^ (ei*2654435761).
      const mix = Math.imul(ei, 0x9e3779b1) >>> 0;
      const base = (o.seed === undefined || o.seed === null) ? 12345 : (o.seed >>> 0);
      o.seed = (base ^ mix) >>> 0;
      renderEffect(ctx, eff, elapsedMs, W, H, o);
    }
  }

  // ---------- карточка дропа в стиле Royal Quest (как в приложении) ----------
  function bannerIcon(effect) {
    // Как в fx.rs: приоритет — id эффекта, затем порядок слоёв.
    const layers = (effect && effect.layers) || [];
    const id = (effect && effect.id) || "";
    if (id === "cards" || id === "card_vortex") return "card";
    if (id === "coins" || id === "coin_fountain") return "gold";
    if (id === "loot_rain") return "items";
    for (const l of layers) {
      if (l.type === "cards" || l.type === "vortex") return "card";
      if (l.type === "coins" || l.type === "fountain") return "gold";
      if (l.type === "loot") return "items";
    }
    return "trophy";
  }

  // Геометрия карточки дропа: масштаб (50–150%) и смещение от центра/верха (px),
  // с зажимом в границы экрана — как banner_layout в fx.rs.
  function bannerLayout(W, H, opt) {
    const o = opt || {};
    const userScale = clamp(toNum(o.scale, 1), 0.5, 1.5);
    const bw = 700 * userScale, bh = 120 * userScale;
    const x = clamp((W - bw) / 2 + toNum(o.offsetX, 0), 8, Math.max(8, W - bw - 8));
    const y = clamp(Math.max(44, H * 0.10) + toNum(o.offsetY, 0), 8, Math.max(8, H - bh - 8));
    return { x, y, w: bw, h: bh, cx: x + bw / 2, originX: x + bw / 2, originY: y + bh };
  }

  function banner(ctx, elapsedMs, activeMs, W, H, sample) {
    if (!sample || activeMs <= 0) return;
    const p = clamp(elapsedMs / activeMs, 0, 2);
    if (p >= 1) return;
    const tIn = clamp(elapsedMs / 220, 0, 1);
    const e = easeOutCubic(tIn);
    const userScale = clamp(toNum(sample.scale, 1), 0.5, 1.5);
    const layout = bannerLayout(W, H, sample);
    const scale = userScale * (0.92 + 0.08 * e);
    const alpha = Math.min(1, (1 - p) * 2.4);
    const icon = sample.icon || "trophy";
    const accents = { gold: "#ffd166", card: "#a9dcff", gear: "#a6c7f2", consumable: "#f27a6b", resource: "#9edb8c" };
    const accent = accents[icon] || "#f2c954";
    const cardW = 700, cardH = 120;
    const pulse = 0.55 + 0.45 * Math.sin(elapsedMs * 0.008);

    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.translate(layout.cx, layout.y + layout.h / 2 - (1 - e) * 30);
    ctx.scale(scale, scale);

    // тень и панель
    roundRect(ctx, -cardW / 2 - 6, -cardH / 2 - 6, cardW + 12, cardH + 12, 20);
    ctx.fillStyle = "rgba(0,0,0,0.32)";
    ctx.fill();
    roundRect(ctx, -cardW / 2, -cardH / 2, cardW, cardH, 14);
    const bg = ctx.createLinearGradient(0, -cardH / 2, 0, cardH / 2);
    bg.addColorStop(0, "rgba(32,34,43,0.95)");
    bg.addColorStop(1, "rgba(15,17,23,0.95)");
    ctx.fillStyle = bg;
    ctx.fill();
    const borderG = ctx.createLinearGradient(0, -cardH / 2, 0, cardH / 2);
    borderG.addColorStop(0, "#f4d684");
    borderG.addColorStop(0.5, "#c99a3c");
    borderG.addColorStop(1, "#86601f");
    ctx.lineWidth = 2.5;
    ctx.strokeStyle = borderG;
    ctx.stroke();
    roundRect(ctx, -cardW / 2 + 6, -cardH / 2 + 6, cardW - 12, cardH - 12, 10);
    ctx.lineWidth = 1;
    ctx.strokeStyle = "rgba(255,235,170,0.18)";
    ctx.stroke();

    // слот с иконкой
    const slotX = -cardW / 2 + 18, slotS = 88;
    const icx = slotX + slotS / 2, icy = 0;
    glow(ctx, icx, icy, 80, accent, 0.55 * pulse * 0.75);
    roundRect(ctx, slotX, -slotS / 2, slotS, slotS, 12);
    const slotBg = ctx.createRadialGradient(icx, icy, 4, icx, icy, slotS * 0.7);
    slotBg.addColorStop(0, "#2b2e3a");
    slotBg.addColorStop(1, "#0b0d12");
    ctx.fillStyle = slotBg;
    ctx.fill();
    ctx.lineWidth = 2;
    ctx.strokeStyle = borderG;
    ctx.stroke();
    const im = img(icon) || img("trophy");
    if (im) {
      const box = 62;
      const k = Math.min(box / im.naturalWidth, box / im.naturalHeight);
      const iw = im.naturalWidth * k, ih = im.naturalHeight * k;
      ctx.drawImage(im, icx - iw / 2, icy - ih / 2, iw, ih);
    } else {
      ctx.save();
      ctx.globalAlpha = alpha;
      roundRect(ctx, icx - 31, icy - 31, 62, 62, 8);
      ctx.fillStyle = "rgba(242,201,84,0.25)";
      ctx.fill();
      ctx.restore();
    }

    // тексты
    const tx = slotX + slotS + 20;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    const SERIF = '"Palatino Linotype", Georgia, "Times New Roman", serif';
    ctx.fillStyle = GOLD;
    ctx.font = "700 15px " + SERIF;
    try { ctx.letterSpacing = "2.4px"; } catch (_e) { /* старый canvas */ }
    ctx.fillText("ДОРОГОЙ ДРОП", tx, -25);
    try { ctx.letterSpacing = "0px"; } catch (_e2) { /* ignore */ }
    ctx.fillStyle = "rgba(242,201,84,0.32)";
    ctx.fillRect(tx, -12, 544, 1);

    // Только название предмета (без стоимости), одна строка 34 px с обрезкой «…» (как truncate в Rune).
    const name = sample.name || "";
    const maxW = 544;
    let shown = name;
    ctx.font = "700 34px " + SERIF;
    if (ctx.measureText(shown).width > maxW) {
      while (shown.length > 1 && ctx.measureText(shown + "…").width > maxW) {
        shown = shown.slice(0, -1);
      }
      shown = shown.replace(/\s+$/, "") + "…";
    }
    ctx.fillStyle = "#fff6dc";
    ctx.fillText(shown, tx, 14);
    ctx.restore();
  }

  // ---------- надписи «Спасибо, <ник>!» без фона (до 3 ников в разных местах, 2.6 с) ----------
  const THANKS_TOTAL_MS = 2600;
  const THANKS_SHOW_MS = 1700;
  const THANKS_STAGGER_MS = 260;
  const THANKS_ANCHORS = [[0.86, 0.20], [0.14, 0.42], [0.88, 0.66]];
  const THANKS_MAX_ALPHA = 0.62;

  function thanks(ctx, elapsedMs, W, H, nicks) {
    const names = String(nicks || "").split(",").map((s) => s.trim()).filter(Boolean).slice(0, 3);
    if (!names.length || elapsedMs < 0 || elapsedMs >= THANKS_TOTAL_MS) return;
    const SERIF = '"Palatino Linotype", Georgia, "Times New Roman", serif';
    for (let slot = 0; slot < names.length; slot++) {
      const start = slot * THANKS_STAGGER_MS;
      if (elapsedMs < start) continue;
      const local = elapsedMs - start;
      if (local >= THANKS_SHOW_MS) continue;
      const e = easeOutCubic(clamp(local / 250, 0, 1));
      const out = clamp((THANKS_SHOW_MS - local) / 500, 0, 1);
      const alpha = Math.min(e, out) * THANKS_MAX_ALPHA;
      if (alpha <= 0.004) continue;
      const drift = -(local / THANKS_SHOW_MS) * 10;
      const [ax, ay] = THANKS_ANCHORS[slot % 3];
      const boxW = 360, boxH = 44;
      const cx = clamp(W * ax, boxW / 2 + 8, W - boxW / 2 - 8);
      const cy = clamp(H * ay + drift, boxH / 2 + 8, H - boxH / 2 - 8);
      const label = "Спасибо, " + names[slot] + "!";
      let size = 23;
      ctx.font = "700 " + size + "px " + SERIF;
      while (size > 14 && ctx.measureText(label).width > boxW - 8 - 16 - 8) {
        size -= 1;
        ctx.font = "700 " + size + "px " + SERIF;
      }
      const textW = ctx.measureText(label).width;
      const totalW = 16 + 8 + textW;
      const x0 = cx - totalW / 2;
      ctx.save();
      ctx.globalAlpha = alpha;
      // звёздочка (без фона)
      drawStar4(ctx, x0 + 8, cy, 16, GOLD, 0.9, 0);
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillStyle = "#fff3d6";
      ctx.fillText(label, x0 + 24, cy + 1);
      ctx.restore();
    }
  }

  global.FX = {
    TYPES,
    TYPE_BY_NAME,
    GOLD,
    normalizeEffect,
    normalizeLayer,
    defaultLayer,
    parseHex,
    normPalette,
    hash32,
    rnd,
    layerSeed,
    easeOutCubic,
    renderEffect,
    renderKinds,
    banner,
    bannerLayout,
    bannerIcon,
    thanks,
    clamp,
    isIntKey,
  };
})(typeof window !== "undefined" ? window : globalThis);
