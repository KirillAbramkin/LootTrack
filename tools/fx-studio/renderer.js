/*
 * LootTrack FX Studio — рендерер эффектов дропа (canvas 2D, офлайн).
 * Формулы и схема параметров совпадают с ui-rune/src/fx.rs (data-driven effects).
 * Логический экран — 1920×1080; в приложении W/H — реальный размер оверлея.
 */
(function (global) {
  "use strict";

  const GOLD = "#f2c954";
  const TAU = Math.PI * 2;

  // Схема слоёв: type + параметры (min/max/step/def). Дефолты обязаны совпадать с Rust.
  // kind: "num" (по умолчанию), "color", "colors".
  const TYPES = [
    {
      type: "rings",
      label: "Кольца",
      params: [
        { key: "count", label: "Количество", min: 1, max: 12, step: 1, def: 3 },
        { key: "start_radius", label: "Начальный радиус, px", min: 0, max: 900, step: 5, def: 90 },
        { key: "end_radius", label: "Конечный радиус, px", min: 10, max: 2200, step: 10, def: 700 },
        { key: "width", label: "Толщина линии, px", min: 1, max: 20, step: 0.5, def: 2 },
        { key: "color", label: "Цвет", kind: "color", def: GOLD },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.45 },
        { key: "stagger", label: "Сдвиг колец (доля)", min: 0, max: 0.5, step: 0.01, def: 0.08 },
      ],
    },
    {
      type: "cards",
      label: "Карты",
      params: [
        { key: "count", label: "Количество", min: 1, max: 200, step: 1, def: 18 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.75 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 1.4 },
        { key: "size", label: "Размер, px", min: 16, max: 200, step: 2, def: 64 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.95 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.55 },
        { key: "safe_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 300 },
      ],
    },
    {
      type: "coins",
      label: "Монеты",
      params: [
        { key: "count", label: "Количество", min: 1, max: 200, step: 1, def: 24 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.7 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 1.4 },
        { key: "size_min", label: "Размер мин, px", min: 4, max: 120, step: 1, def: 18 },
        { key: "size_max", label: "Размер макс, px", min: 4, max: 120, step: 1, def: 30 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "safe_radius", label: "Свободный круг в центре, px", min: 0, max: 800, step: 10, def: 300 },
      ],
    },
    {
      type: "sparks",
      label: "Искры",
      params: [
        { key: "count", label: "Количество", min: 1, max: 400, step: 1, def: 64 },
        { key: "origin_x", label: "Центр X (0–1)", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "origin_y", label: "Центр Y (0–1)", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "angle_min", label: "Угол от, °", min: -360, max: 360, step: 1, def: 0 },
        { key: "angle_max", label: "Угол до, °", min: -360, max: 720, step: 1, def: 360 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 0, max: 4000, step: 10, def: 300 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 0, max: 4000, step: 10, def: 1000 },
        { key: "gravity", label: "Гравитация, px/с²", min: -3000, max: 4000, step: 20, def: 800 },
        { key: "size_min", label: "Размер мин, px", min: 1, max: 40, step: 0.5, def: 3 },
        { key: "size_max", label: "Размер макс, px", min: 1, max: 60, step: 0.5, def: 8 },
        { key: "color", label: "Цвет", kind: "color", def: "#ffd866" },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "life_ms", label: "Жизнь частицы, мс", min: 50, max: 5000, step: 10, def: 1000 },
        { key: "spawn_ms", label: "Разброс старта, мс", min: 0, max: 5000, step: 10, def: 120 },
      ],
    },
    {
      type: "fireworks",
      label: "Фейерверк",
      params: [
        { key: "bursts", label: "Взрывов", min: 1, max: 16, step: 1, def: 4 },
        { key: "particles", label: "Частиц на взрыв", min: 1, max: 160, step: 1, def: 30 },
        { key: "burst_delay_ms", label: "Пауза между взрывами, мс", min: 20, max: 2000, step: 10, def: 300 },
        { key: "colors", label: "Палитра (hex через запятую)", kind: "colors", def: ["#ffd866", "#ff6b6b", "#66ccff", "#88e08a"] },
        { key: "x_min", label: "X от (0–1)", min: 0, max: 1, step: 0.01, def: 0.2 },
        { key: "x_max", label: "X до (0–1)", min: 0, max: 1, step: 0.01, def: 0.8 },
        { key: "y_min", label: "Y от (0–1)", min: 0, max: 1, step: 0.01, def: 0.16 },
        { key: "y_max", label: "Y до (0–1)", min: 0, max: 1, step: 0.01, def: 0.48 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 0, max: 2000, step: 10, def: 220 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 0, max: 2000, step: 10, def: 620 },
        { key: "gravity", label: "Гравитация, px/с²", min: -1000, max: 3000, step: 20, def: 320 },
        { key: "size_min", label: "Размер мин, px", min: 1, max: 40, step: 0.5, def: 3 },
        { key: "size_max", label: "Размер макс, px", min: 1, max: 60, step: 0.5, def: 7 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "life_ms", label: "Жизнь взрыва, мс", min: 100, max: 5000, step: 10, def: 1300 },
      ],
    },
    {
      type: "meteors",
      label: "Метеоры",
      params: [
        { key: "count", label: "Количество", min: 1, max: 100, step: 1, def: 14 },
        { key: "angle_deg", label: "Наклон от вертикали, °", min: -80, max: 80, step: 1, def: 32 },
        { key: "speed_min", label: "Скорость мин, px/с", min: 50, max: 5000, step: 10, def: 950 },
        { key: "speed_max", label: "Скорость макс, px/с", min: 50, max: 5000, step: 10, def: 1500 },
        { key: "length", label: "Длина шлейфа, px", min: 0, max: 800, step: 5, def: 180 },
        { key: "thickness", label: "Толщина, px", min: 1, max: 30, step: 0.5, def: 6 },
        { key: "color", label: "Цвет", kind: "color", def: "#ffd88a" },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
        { key: "spawn_ms", label: "Разброс старта, мс", min: 0, max: 5000, step: 10, def: 700 },
        { key: "life_ms", label: "Время полёта, мс", min: 100, max: 5000, step: 10, def: 1500 },
        { key: "trail_dots", label: "Точек в шлейфе", min: 2, max: 16, step: 1, def: 6 },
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
        { key: "life_ms", label: "Жизнь молнии, мс", min: 40, max: 1500, step: 10, def: 240 },
        { key: "x_min", label: "X от (0–1)", min: 0, max: 1, step: 0.01, def: 0.15 },
        { key: "x_max", label: "X до (0–1)", min: 0, max: 1, step: 0.01, def: 0.85 },
        { key: "y_top", label: "Верх Y (0–1)", min: 0, max: 1, step: 0.01, def: 0.03 },
        { key: "y_bottom", label: "Низ Y (0–1)", min: 0, max: 1, step: 0.01, def: 0.72 },
        { key: "segments", label: "Сегментов", min: 3, max: 40, step: 1, def: 12 },
        { key: "jitter", label: "Дрожание, px", min: 0, max: 400, step: 5, def: 90 },
        { key: "thickness", label: "Толщина, px", min: 1, max: 30, step: 0.5, def: 6 },
        { key: "color", label: "Цвет", kind: "color", def: "#d6ecff" },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.95 },
      ],
    },
    {
      type: "confetti",
      label: "Конфетти",
      params: [
        { key: "count", label: "Количество", min: 1, max: 400, step: 1, def: 80 },
        { key: "colors", label: "Палитра (hex через запятую)", kind: "colors", def: ["#f2c954", "#ff6b6b", "#66ccff", "#88e08a", "#ff9ff3", "#ffffff"] },
        { key: "size_min", label: "Размер мин, px", min: 2, max: 60, step: 1, def: 7 },
        { key: "size_max", label: "Размер макс, px", min: 2, max: 80, step: 1, def: 16 },
        { key: "speed_min", label: "Скорость мин (кругов)", min: 0.1, max: 4, step: 0.05, def: 0.55 },
        { key: "speed_max", label: "Скорость макс", min: 0.1, max: 4, step: 0.05, def: 1.1 },
        { key: "sway_px", label: "Покачивание, px", min: 0, max: 300, step: 2, def: 40 },
        { key: "sway_cycles", label: "Колебаний за эффект", min: 0, max: 10, step: 0.1, def: 2.0 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 0.95 },
        { key: "fade", label: "Затухание", min: 0, max: 1, step: 0.01, def: 0.5 },
        { key: "ratio", label: "Высота / ширина", min: 0.1, max: 3, step: 0.05, def: 0.55 },
      ],
    },
    {
      type: "stars",
      label: "Звёзды",
      params: [
        { key: "count", label: "Количество", min: 1, max: 300, step: 1, def: 42 },
        { key: "colors", label: "Палитра (hex через запятую)", kind: "colors", def: ["#ffffff", "#ffe9a8", "#f2c954", "#cfe8ff"] },
        { key: "size_min", label: "Размер мин, px", min: 2, max: 60, step: 1, def: 5 },
        { key: "size_max", label: "Размер макс, px", min: 2, max: 100, step: 1, def: 14 },
        { key: "spawn_ms", label: "Разброс появления, мс", min: 0, max: 5000, step: 10, def: 900 },
        { key: "life_ms", label: "Жизнь звезды, мс", min: 50, max: 5000, step: 10, def: 800 },
        { key: "x_min", label: "X от (0–1)", min: 0, max: 1, step: 0.01, def: 0.05 },
        { key: "x_max", label: "X до (0–1)", min: 0, max: 1, step: 0.01, def: 0.95 },
        { key: "y_min", label: "Y от (0–1)", min: 0, max: 1, step: 0.01, def: 0.08 },
        { key: "y_max", label: "Y до (0–1)", min: 0, max: 1, step: 0.01, def: 0.85 },
        { key: "alpha", label: "Прозрачность", min: 0.05, max: 1, step: 0.01, def: 1.0 },
      ],
    },
    {
      type: "flash",
      label: "Вспышка",
      params: [
        { key: "color", label: "Цвет", kind: "color", def: "#ffffff" },
        { key: "alpha", label: "Яркость", min: 0.02, max: 1, step: 0.01, def: 0.35 },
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

  function rgba(hex, a) {
    const c = parseHex(hex);
    return "rgba(" + Math.round(c.r * 255) + "," + Math.round(c.g * 255) + "," + Math.round(c.b * 255) + "," + clamp(a, 0, 1).toFixed(3) + ")";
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
  function easeOutQuad(t) { const u = 1 - clamp(t, 0, 1); return 1 - u * u; }

  // ---------- нормализация ----------
  // Целочисленные параметры (в Rust — iclamp/round); остальные числа не округляются.
  const INT_KEYS = {
    count: true, bursts: true, particles: true, bolts: true, waves: true,
    segments: true, trail_dots: true,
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
    const rawDuration = Number.isFinite(toNum(raw.duration_ms, NaN)) ? toNum(raw.duration_ms, 2200) : 2200;
    const duration_ms = clamp(Math.round(rawDuration), 300, 10000);
    const layersIn = Array.isArray(raw.layers) ? raw.layers : [];
    const layers = layersIn.map(normalizeLayer).filter(Boolean);
    return { version: 1, id, name, duration_ms, layers };
  }

  function defaultLayer(type) {
    const schema = TYPE_BY_NAME[type];
    if (!schema) return null;
    return normalizeLayer({ type });
  }

  // ---------- рисование примитивов ----------
  function drawDot(ctx, x, y, r, colorHex, alpha) {
    if (r <= 0 || alpha <= 0.004) return;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, TAU);
    ctx.fillStyle = rgba(colorHex, alpha);
    ctx.fill();
  }

  function drawRect(ctx, x, y, w, h, radius, colorHex, alpha) {
    if (w <= 0 || h <= 0 || alpha <= 0.004) return;
    const r = Math.max(0, Math.min(radius, w / 2, h / 2));
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
    ctx.fillStyle = rgba(colorHex, alpha);
    ctx.fill();
  }

  function drawCircleOutline(ctx, cx, cy, radius, width, colorHex, alpha) {
    if (radius <= 0.5 || alpha <= 0.004) return;
    ctx.beginPath();
    ctx.arc(cx, cy, radius, 0, TAU);
    ctx.lineWidth = width;
    ctx.strokeStyle = rgba(colorHex, alpha);
    ctx.stroke();
  }

  function drawCardSprite(ctx, x, y, size, alpha) {
    if (alpha <= 0.004) return;
    ctx.save();
    ctx.globalAlpha = clamp(alpha, 0, 1);
    const r = Math.max(2, size * 0.12);
    // тёмная карта с золотой рамкой и ромбом
    drawRect(ctx, x, y, size, size, r, "#1b2230", 1);
    ctx.beginPath();
    const inset = size * 0.08;
    const rr = Math.max(1.5, size * 0.1);
    const x0 = x + inset, y0 = y + inset, w0 = size - inset * 2, h0 = size - inset * 2;
    ctx.moveTo(x0 + rr, y0);
    ctx.arcTo(x0 + w0, y0, x0 + w0, y0 + h0, rr);
    ctx.arcTo(x0 + w0, y0 + h0, x0, y0 + h0, rr);
    ctx.arcTo(x0, y0 + h0, x0, y0, rr);
    ctx.arcTo(x0, y0, x0 + w0, y0, rr);
    ctx.closePath();
    ctx.lineWidth = Math.max(1, size * 0.035);
    ctx.strokeStyle = "rgba(242,201,84,0.9)";
    ctx.stroke();
    // ромб в центре
    const cx = x + size / 2, cy = y + size / 2, d = size * 0.2;
    ctx.beginPath();
    ctx.moveTo(cx, cy - d);
    ctx.lineTo(cx + d * 0.72, cy);
    ctx.lineTo(cx, cy + d);
    ctx.lineTo(cx - d * 0.72, cy);
    ctx.closePath();
    ctx.fillStyle = "rgba(242,201,84,0.92)";
    ctx.fill();
    ctx.restore();
  }

  function drawGoldSprite(ctx, x, y, size, alpha) {
    if (alpha <= 0.004) return;
    const cx = x + size / 2, cy = y + size / 2, r = size / 2;
    ctx.save();
    ctx.globalAlpha = clamp(alpha, 0, 1);
    ctx.beginPath();
    ctx.arc(cx, cy, r, 0, TAU);
    const g = ctx.createRadialGradient(cx - r * 0.3, cy - r * 0.35, r * 0.15, cx, cy, r);
    g.addColorStop(0, "#fff4c2");
    g.addColorStop(0.55, "#f2c954");
    g.addColorStop(1, "#b8861f");
    ctx.fillStyle = g;
    ctx.fill();
    ctx.lineWidth = Math.max(1, size * 0.08);
    ctx.strokeStyle = "rgba(120,82,12,0.85)";
    ctx.stroke();
    // блик
    ctx.beginPath();
    ctx.arc(cx - r * 0.25, cy - r * 0.3, r * 0.22, 0, TAU);
    ctx.fillStyle = "rgba(255,255,255,0.55)";
    ctx.fill();
    ctx.restore();
  }

  // ---------- слои ----------
  function drawRings(ctx, layer, local_ms, p, W, H, seed) {
    const s = layer;
    const cx = W / 2, cy = H / 2;
    for (let i = 0; i < s.count; i++) {
      const off = i * s.stagger;
      const denom = Math.max(0.15, 1 - off);
      const t = clamp((p - off) / denom, 0, 1);
      const radius = s.start_radius + (s.end_radius - s.start_radius) * easeOutCubic(t);
      const alpha = s.alpha * (1 - t);
      drawCircleOutline(ctx, cx, cy, radius, s.width, s.color, alpha);
    }
  }

  function drawCards(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const n = Math.max(4, Math.round(s.count * share));
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 4 + 1);
      const r2 = rnd(seed, i * 4 + 2);
      const r3 = rnd(seed, i * 4 + 3);
      const speed = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const phase = fract(p * speed + r3);
      const x = 10 + r1 * (W - s.size - 26);
      const y = -s.size * 2.5 + phase * (H + s.size * 5);
      const dx = x + s.size / 2 - W / 2, dy = y + s.size / 2 - H / 2;
      if (Math.hypot(dx, dy) < s.safe_radius) continue;
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      drawCardSprite(ctx, x, y, s.size, alpha);
    }
  }

  function drawCoins(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const n = Math.max(5, Math.round(s.count * share));
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 5 + 1);
      const r2 = rnd(seed, i * 5 + 2);
      const r3 = rnd(seed, i * 5 + 3);
      const r4 = rnd(seed, i * 5 + 4);
      const size = s.size_min + r3 * (s.size_max - s.size_min);
      const speed = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const phase = fract(p * speed + r4);
      const x = 10 + r1 * (W - size - 20);
      const y = -80 + phase * (H + 160);
      const dx = x + size / 2 - W / 2, dy = y + size / 2 - H / 2;
      if (Math.hypot(dx, dy) < s.safe_radius) continue;
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      drawGoldSprite(ctx, x, y, size, alpha);
    }
  }

  function drawSparks(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const n = Math.max(1, Math.round(s.count * share));
    const ox = s.origin_x * W, oy = s.origin_y * H;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const start = r1 * s.spawn_ms;
      const dt = local_ms - start;
      if (dt < 0 || dt >= s.life_ms) continue;
      const sec = dt / 1000;
      const ang = (s.angle_min + r2 * (s.angle_max - s.angle_min)) * Math.PI / 180;
      const v = s.speed_min + r3 * (s.speed_max - s.speed_min);
      const x = ox + Math.cos(ang) * v * sec;
      const y = oy + Math.sin(ang) * v * sec + 0.5 * s.gravity * sec * sec;
      const size = s.size_min + r4 * (s.size_max - s.size_min);
      const alpha = clamp((1 - dt / s.life_ms) * s.alpha, 0, 1);
      drawDot(ctx, x, y, size / 2, s.color, alpha);
    }
  }

  function drawFireworks(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const per = Math.max(1, Math.round(s.particles * share));
    const palette = s.colors;
    for (let b = 0; b < s.bursts; b++) {
      const start = b * s.burst_delay_ms;
      const age = local_ms - start;
      if (age < 0 || age >= s.life_ms) continue;
      const base = b * 7919;
      const cx = (s.x_min + rnd(seed, base + 1) * (s.x_max - s.x_min)) * W;
      const cy = (s.y_min + rnd(seed, base + 2) * (s.y_max - s.y_min)) * H;
      const color = palette[Math.floor(rnd(seed, base + 3) * palette.length) % palette.length];
      const sec = age / 1000;
      for (let k = 0; k < per; k++) {
        const ib = b * 100003 + k * 5 + 11;
        const r1 = rnd(seed, ib + 0);
        const r2 = rnd(seed, ib + 1);
        const r3 = rnd(seed, ib + 2);
        const r4 = rnd(seed, ib + 3);
        const ang = r1 * TAU;
        const v = s.speed_min + r2 * (s.speed_max - s.speed_min);
        const x = cx + Math.cos(ang) * v * sec;
        const y = cy + Math.sin(ang) * v * sec + 0.5 * s.gravity * sec * sec;
        const size = s.size_min + r3 * (s.size_max - s.size_min);
        const alpha = clamp((1 - age / s.life_ms) * s.alpha, 0, 1) * (0.75 + 0.25 * r4);
        drawDot(ctx, x, y, size / 2, color, alpha);
      }
    }
  }

  function drawMeteors(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const n = Math.max(1, Math.round(s.count * share));
    const a = s.angle_deg * Math.PI / 180;
    const dx = Math.sin(a), dy = Math.cos(a);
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
      const v = s.speed_min + r2 * (s.speed_max - s.speed_min);
      const x0 = r3 * (W + 0.6 * W) - 0.3 * W;
      const y0 = -s.length - 20;
      const x = x0 + dx * v * sec;
      const y = y0 + dy * v * sec;
      if (x < -s.length || x > W + s.length || y > H + s.length) continue;
      const dots = Math.max(2, s.trail_dots);
      const lifeA = clamp(1 - dt / s.life_ms, 0, 1);
      for (let q = 0; q < dots; q++) {
        const f = q / (dots - 1);
        const px = x - dx * f * s.length;
        const py = y - dy * f * s.length;
        const size = s.thickness * (1 - 0.65 * f);
        const alpha = clamp(lifeA * (1 - 0.75 * f) * s.alpha, 0, 1) * (0.7 + 0.3 * r5);
        drawDot(ctx, px, py, size / 2, s.color, alpha);
      }
    }
  }

  function drawLightning(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    for (let w = 0; w < s.waves; w++) {
      const waveStart = w * s.interval_ms;
      for (let b = 0; b < s.bolts; b++) {
        const idx = w * 1000 + b * 37;
        const r1 = rnd(seed, idx + 1);
        const r2 = rnd(seed, idx + 2);
        const start = waveStart + r1 * s.spawn_ms;
        const dt = local_ms - start;
        if (dt < 0 || dt >= s.life_ms) continue;
        const phase = dt / s.life_ms;
        const baseX = (s.x_min + r2 * (s.x_max - s.x_min)) * W;
        const y0 = s.y_top * H, y1 = s.y_bottom * H;
        const n = Math.max(3, Math.round(s.segments));
        const verts = [];
        for (let k = 0; k <= n; k++) {
          const fr = k / n;
          const env = Math.sin(Math.PI * fr);
          const j = (rnd(seed, idx * 53 + k * 3 + 5) - 0.5) * 2 * s.jitter * env;
          verts.push([baseX + j, y0 + (y1 - y0) * fr]);
        }
        const alpha = clamp((1 - phase) * s.alpha, 0, 1);
        for (let k = 0; k < n; k++) {
          const [ax, ay] = verts[k], [bx, by] = verts[k + 1];
          for (let sub = 0; sub < 3; sub++) {
            const f = sub / 3;
            const x = ax + (bx - ax) * f, y = ay + (by - ay) * f;
            const beat = Math.sin(Math.PI * clamp((k + f) / n, 0, 1));
            const radius = (s.thickness / 2) * (0.55 + 0.45 * beat);
            drawDot(ctx, x, y, radius, s.color, alpha);
          }
        }
      }
    }
  }

  function drawConfetti(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const n = Math.max(2, Math.round(s.count * share));
    const palette = s.colors;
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
      const sway = Math.sin((p * s.sway_cycles + r5) * TAU) * s.sway_px;
      const x = 10 + r1 * (W - size - 20) + sway;
      const y = -30 + phase * (H + 60);
      const w = size, h = Math.max(2, size * s.ratio);
      const color = palette[Math.floor(r6 * palette.length) % palette.length];
      const alpha = clamp((1 - p * s.fade) * s.alpha, 0, 1);
      drawRect(ctx, x, y, w, h, Math.min(2, w / 4), color, alpha);
    }
  }

  function drawStars(ctx, layer, local_ms, p, W, H, seed, share) {
    const s = layer;
    const n = Math.max(1, Math.round(s.count * share));
    const palette = s.colors;
    for (let i = 0; i < n; i++) {
      const r1 = rnd(seed, i * 6 + 1);
      const r2 = rnd(seed, i * 6 + 2);
      const r3 = rnd(seed, i * 6 + 3);
      const r4 = rnd(seed, i * 6 + 4);
      const r5 = rnd(seed, i * 6 + 5);
      const start = r1 * s.spawn_ms;
      const dt = local_ms - start;
      if (dt < 0 || dt >= s.life_ms) continue;
      const local = dt / s.life_ms;
      const x = (s.x_min + r2 * (s.x_max - s.x_min)) * W;
      const y = (s.y_min + r3 * (s.y_max - s.y_min)) * H;
      const full = s.size_min + r4 * (s.size_max - s.size_min);
      const scale = Math.sin(Math.PI * local);
      const arm = full * scale;
      if (arm < 0.5) continue;
      const th = Math.max(1.5, full * 0.22);
      const color = palette[Math.floor(r5 * palette.length) % palette.length];
      const alpha = clamp(scale * s.alpha, 0, 1);
      drawRect(ctx, x - arm, y - th / 2, arm * 2, th, th / 2, color, alpha);
      drawRect(ctx, x - th / 2, y - arm, th, arm * 2, th / 2, color, alpha);
    }
  }

  function drawFlash(ctx, layer, local_ms, p, W, H, seed) {
    const s = layer;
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
      drawer(ctx, layer, local, p, W, H, seed, density);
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

  // ---------- баннер «ДОРОГОЙ ДРОП» (как в приложении) ----------
  function banner(ctx, elapsedMs, activeMs, W, H, sample) {
    if (!sample || activeMs <= 0) return;
    const p = clamp(elapsedMs / activeMs, 0, 2);
    if (p >= 1) return;
    const fade = Math.pow(1 - p, 1.6);
    const a = Math.min(1, fade * 2.2);
    const size = 46 + easeOutCubic(Math.min(1, p * 3)) * 18;
    const cy = Math.max(32, H * 0.18);
    ctx.save();
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    // фон-подложка не нужна; текст с тенью для читаемости
    ctx.shadowColor = "rgba(0,0,0,0.55)";
    ctx.shadowBlur = 8;
    ctx.font = "700 13px 'Segoe UI', Arial, sans-serif";
    ctx.fillStyle = rgba(GOLD, a);
    ctx.fillText("Д О Р О Г О Й   Д Р О П", W / 2, cy - 58);
    ctx.font = "800 " + size + "px 'Segoe UI', Arial, sans-serif";
    ctx.fillStyle = rgba("#ffffff", a);
    ctx.fillText("+" + Number(sample.total || 0).toLocaleString("ru-RU").replace(/,/g, " "), W / 2, cy);
    ctx.font = "600 20px 'Segoe UI', Arial, sans-serif";
    ctx.fillText(sample.name || "", W / 2, cy + 46);
    ctx.shadowBlur = 0;
    ctx.fillStyle = rgba(GOLD, a * 0.7);
    ctx.fillRect(W / 2 - 260, cy + 76, 520, 2);
    ctx.restore();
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
    clamp,
    isIntKey,
  };
})(typeof window !== "undefined" ? window : globalThis);
