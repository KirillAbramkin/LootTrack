/* LootTrack FX Studio — интерфейс: превью, ползунки, JSON. */
(function () {
  "use strict";
  const FX = window.FX;
  const W = 1920, H = 1080;
  const $ = (id) => document.getElementById(id);
  const clone = (o) => JSON.parse(JSON.stringify(o));

  function sanitizeId(v) {
    return String(v || "custom").trim().toLowerCase().replace(/[^a-z0-9_\-]+/g, "_").replace(/^_+|_+$/g, "") || "custom";
  }

  function defaultEffect() {
    const presets = window.FX_PRESETS || [];
    const pick = presets.find((p) => p.id === "cards") || presets[0];
    if (pick) return FX.normalizeEffect(clone(pick));
    return { version: 1, id: "custom", name: "Новый эффект", duration_ms: 2200, layers: [] };
  }

  const state = {
    effect: defaultEffect(),
    elapsed: 0,
    playing: true,
    loop: true,
    speed: 1,
    intensity: 1,
    seed: 20261229,
    bgMode: "dark",
    bgImage: null,
    showBanner: true,
    sampleName: "Карта Борозубки",
    bannerIcon: "auto",
    bannerScale: 1,
    bannerOffsetX: 0,
    bannerOffsetY: 0,
    sampleThanks: "Ник1, Ник2",
  };

  const canvas = $("stage");
  const ctx = canvas.getContext("2d");

  // ---------- статус ----------
  let statusTimer = 0;
  function setStatus(text, isErr) {
    const el = $("status");
    el.textContent = text || "";
    el.classList.toggle("err", !!isErr);
    if (statusTimer) clearTimeout(statusTimer);
    if (text) statusTimer = setTimeout(() => { el.textContent = ""; el.classList.remove("err"); }, 6000);
  }

  // ---------- JSON ----------
  function effectJson() {
    return JSON.stringify(state.effect, null, 2);
  }
  function syncJson() {
    $("json-text").value = effectJson();
  }

  // ---------- рисование ----------
  function drawCover(img) {
    const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
    if (!iw || !ih) return;
    const scale = Math.max(W / iw, H / ih);
    const dw = iw * scale, dh = ih * scale;
    ctx.drawImage(img, (W - dw) / 2, (H - dh) / 2, dw, dh);
  }

  function drawBackground() {
    if (state.bgMode === "checker") {
      const s = 60;
      for (let y = 0; y < H; y += s) {
        for (let x = 0; x < W; x += s) {
          ctx.fillStyle = ((x / s + y / s) % 2 === 0) ? "#26262d" : "#1c1c22";
          ctx.fillRect(x, y, s, s);
        }
      }
    } else if (state.bgMode === "light") {
      ctx.fillStyle = "#e8e8ee";
      ctx.fillRect(0, 0, W, H);
    } else if (state.bgMode === "image" && state.bgImage) {
      drawCover(state.bgImage);
    } else {
      const g = ctx.createRadialGradient(W / 2, H * 0.42, 80, W / 2, H / 2, W * 0.72);
      g.addColorStop(0, "#25252e");
      g.addColorStop(1, "#101014");
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, W, H);
    }
  }

  // Окно предпросмотра: длительность эффекта, но не меньше 2.6 с при показанных никах.
  function cycleMs() {
    const dur = Math.max(1, state.effect.duration_ms);
    return state.sampleThanks.trim() ? Math.max(dur, 2600) : dur;
  }

  function draw(now) {
    const dur = Math.max(1, state.effect.duration_ms);
    const cycle = cycleMs();
    drawBackground();
    const bannerOpt = {
      scale: state.bannerScale,
      offsetX: state.bannerOffsetX,
      offsetY: state.bannerOffsetY,
    };
    const layout = FX.bannerLayout(W, H, bannerOpt);
    const fountainOrigin = state.showBanner
      ? { x: layout.originX, y: layout.originY }
      : null;
    if (!state.effect.layers.length) {
      ctx.save();
      ctx.fillStyle = "rgba(255,255,255,0.45)";
      ctx.font = "600 30px 'Segoe UI', Arial, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("Нет слоёв — добавь слой справа или открой JSON", W / 2, H / 2);
      ctx.restore();
    } else {
      FX.renderKinds(ctx, [state.effect], state.elapsed, W, H, {
        seed: state.seed,
        intensity: state.intensity,
        fountainOrigin,
      });
    }
    if (state.showBanner) {
      const icon = state.bannerIcon === "auto" ? FX.bannerIcon(state.effect) : state.bannerIcon;
      FX.banner(ctx, state.elapsed, Math.max(2200, dur), W, H, {
        name: state.sampleName,
        icon,
        scale: state.bannerScale,
        offsetX: state.bannerOffsetX,
        offsetY: state.bannerOffsetY,
      });
    }
    if (state.sampleThanks.trim()) {
      FX.thanks(ctx, state.elapsed, W, H, state.sampleThanks);
    }
    // таймлайн
    const tl = $("timeline");
    if (tl.max !== String(cycle)) tl.max = String(cycle);
    if (document.activeElement !== tl) tl.value = String(Math.round(Math.min(state.elapsed, cycle)));
    $("time-label").textContent = (state.elapsed / 1000).toFixed(2) + " / " + (cycle / 1000).toFixed(2) + " с";
  }

  let lastTs = 0;
  function tick(ts) {
    const dt = lastTs ? Math.min(100, ts - lastTs) : 0;
    lastTs = ts;
    if (state.playing) {
      state.elapsed += dt * state.speed;
      const dur = cycleMs();
      if (state.elapsed >= dur) {
        if (state.loop) {
          state.elapsed = state.elapsed % dur;
        } else {
          state.elapsed = dur;
          state.playing = false;
          updatePlayButton();
        }
      }
    }
    draw(ts);
    requestAnimationFrame(tick);
  }

  function updatePlayButton() {
    $("btn-play").textContent = state.playing ? "⏸ Пауза" : "▶ Играть";
  }

  function replay() {
    state.elapsed = 0;
    state.playing = true;
    updatePlayButton();
  }

  // ---------- мета эффекта ----------
  function syncMeta() {
    $("eff-id").value = state.effect.id;
    $("eff-name").value = state.effect.name;
    $("eff-duration").value = String(state.effect.duration_ms);
    $("eff-duration-num").value = String(state.effect.duration_ms);
    $("timeline").max = String(cycleMs());
    if (state.elapsed > cycleMs()) state.elapsed = 0;
  }

  function setDuration(ms) {
    const d = FX.clamp(Math.round(Number(ms) || 2200), 300, 10000);
    state.effect.duration_ms = d;
    $("eff-duration").value = String(d);
    $("eff-duration-num").value = String(d);
    $("timeline").max = String(cycleMs());
    if (state.elapsed > cycleMs()) state.elapsed = 0;
    syncJson();
  }

  // ---------- слои ----------
  function numInput(value, min, max, step, onInput, integer) {
    const input = document.createElement("input");
    input.type = "number";
    input.min = String(min);
    input.max = String(max);
    input.step = String(step);
    input.value = String(value);
    const norm = (c) => (integer ? Math.round(c) : c);
    input.addEventListener("input", () => {
      const v = parseFloat(input.value.replace(",", "."));
      if (!isFinite(v)) return;
      const c = FX.clamp(v, min, max);
      onInput(norm(c), false);
    });
    input.addEventListener("change", () => {
      const v = parseFloat(input.value.replace(",", "."));
      const c = FX.clamp(isFinite(v) ? v : min, min, max);
      onInput(norm(c), true);
    });
    return input;
  }

  function paramRow(layer, schema, onChange) {
    const p = schema;
    const row = document.createElement("div");
    row.className = "param" + (p.kind === "color" || p.kind === "colors" || p.kind === "bool" ? " wide" : "");
    const label = document.createElement("label");
    label.textContent = p.label;
    label.title = p.label + " (" + p.key + ")";
    row.appendChild(label);

    if (p.kind === "bool") {
      const input = document.createElement("input");
      input.type = "checkbox";
      input.checked = !!layer[p.key];
      input.style.width = "18px";
      input.style.height = "18px";
      input.style.accentColor = "var(--gold)";
      input.addEventListener("change", () => {
        layer[p.key] = input.checked;
        onChange();
      });
      row.appendChild(input);
      return row;
    }
    if (p.kind === "color") {
      const input = document.createElement("input");
      input.type = "color";
      input.value = layer[p.key];
      input.addEventListener("input", () => {
        layer[p.key] = input.value.toLowerCase();
        onChange();
      });
      row.appendChild(input);
      return row;
    }
    if (p.kind === "colors") {
      const input = document.createElement("input");
      input.type = "text";
      input.value = layer[p.key].join(", ");
      input.spellcheck = false;
      input.addEventListener("input", () => {
        const tokens = input.value.split(/[,;\s]+/).filter(Boolean);
        const ok = tokens.length > 0 && tokens.every((t) => /^#?([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(t));
        if (ok) {
          layer[p.key] = FX.normPalette(tokens, layer[p.key]);
          onChange();
        }
      });
      input.addEventListener("change", () => {
        layer[p.key] = FX.normPalette(input.value, p.def);
        input.value = layer[p.key].join(", ");
        onChange();
      });
      row.appendChild(input);
      return row;
    }

    const range = document.createElement("input");
    range.type = "range";
    range.min = String(p.min);
    range.max = String(p.max);
    range.step = String(p.step);
    range.value = String(layer[p.key]);
    const integer = FX.isIntKey(p.key);
    const num = numInput(layer[p.key], p.min, p.max, p.step, (v, final) => {
      layer[p.key] = v;
      range.value = String(v);
      if (final) num.value = String(v);
      onChange();
    }, integer);
    range.addEventListener("input", () => {
      let v = parseFloat(range.value);
      if (integer) v = Math.round(v);
      layer[p.key] = v;
      num.value = String(v);
      onChange();
    });
    row.appendChild(range);
    row.appendChild(num);
    return row;
  }

  function smallNumRow(labelText, value, min, max, step, onInput) {
    const row = document.createElement("div");
    row.className = "param";
    const label = document.createElement("label");
    label.textContent = labelText;
    row.appendChild(label);
    const input = numInput(value, min, max, step, onInput);
    input.style.width = "100%";
    row.appendChild(input);
    const empty = document.createElement("span");
    row.appendChild(empty);
    return row;
  }

  function renderLayers() {
    const host = $("layers");
    host.innerHTML = "";
    const layers = state.effect.layers;
    $("layers-count").textContent = layers.length ? "(" + layers.length + ")" : "(пусто)";
    layers.forEach((layer, index) => {
      const schema = FX.TYPE_BY_NAME[layer.type];
      if (!schema) return;
      const card = document.createElement("div");
      card.className = "layer";

      const head = document.createElement("div");
      head.className = "layer-head";
      const title = document.createElement("div");
      title.className = "layer-title";
      title.textContent = "Слой " + (index + 1) + " · " + schema.label;
      head.appendChild(title);

      const mkBtn = (text, tip, cls, fn) => {
        const b = document.createElement("button");
        b.className = "btn icon " + (cls || "");
        b.textContent = text;
        b.title = tip;
        b.addEventListener("click", fn);
        return b;
      };
      const up = mkBtn("↑", "Выше", "", () => {
        if (index <= 0) return;
        const t = layers[index - 1]; layers[index - 1] = layers[index]; layers[index] = t;
        renderLayers(); syncJson();
      });
      up.disabled = index === 0;
      head.appendChild(up);
      const down = mkBtn("↓", "Ниже", "", () => {
        if (index >= layers.length - 1) return;
        const t = layers[index + 1]; layers[index + 1] = layers[index]; layers[index] = t;
        renderLayers(); syncJson();
      });
      down.disabled = index === layers.length - 1;
      head.appendChild(down);
      head.appendChild(mkBtn("✕", "Удалить слой", "danger", () => {
        layers.splice(index, 1);
        renderLayers(); syncJson();
      }));
      card.appendChild(head);

      const body = document.createElement("div");
      body.className = "layer-body";
      const onChange = () => syncJson();
      for (const p of schema.params) {
        body.appendChild(paramRow(layer, p, onChange));
      }
      body.appendChild(smallNumRow("Задержка старта, мс (delay_ms)", layer.delay_ms, 0, 5000, 10, (v, final) => {
        layer.delay_ms = v;
        if (final) syncJson(); else syncJson();
      }));
      body.appendChild(smallNumRow("Сид слоя (seed)", layer.seed, 0, 4294967295, 1, (v) => {
        layer.seed = v; syncJson();
      }));
      card.appendChild(body);
      host.appendChild(card);
    });
  }

  // ---------- загрузка/сохранение ----------
  function loadEffect(raw, note) {
    const eff = FX.normalizeEffect(raw);
    state.effect = eff;
    state.elapsed = 0;
    state.playing = true;
    updatePlayButton();
    syncMeta();
    renderLayers();
    syncJson();
    if (note) setStatus(note + ": " + eff.id + " · " + eff.name + " · слоёв: " + eff.layers.length);
  }

  function parseText(text) {
    try {
      const raw = JSON.parse(text);
      return raw;
    } catch (e) {
      setStatus("Ошибка JSON: " + e.message, true);
      return null;
    }
  }

  function readFileJson(file) {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const raw = parseText(String(reader.result || ""));
      if (!raw) return;
      try { loadEffect(raw, "Загружен файл"); }
      catch (e) { setStatus("Ошибка эффекта: " + e.message, true); }
    };
    reader.onerror = () => setStatus("Не удалось прочитать файл", true);
    reader.readAsText(file, "utf-8");
  }

  function saveJson() {
    const blob = new Blob([effectJson() + "\n"], { type: "application/json;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = state.effect.id + ".json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    setStatus("Сохранено: " + state.effect.id + ".json");
  }

  function copyJson() {
    const text = effectJson();
    const done = () => setStatus("JSON скопирован в буфер");
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done, () => fallbackCopy(text, done));
    } else {
      fallbackCopy(text, done);
    }
  }
  function fallbackCopy(text, done) {
    const ta = $("json-text");
    ta.value = text;
    ta.focus();
    ta.select();
    try {
      if (document.execCommand("copy")) done();
      else setStatus("Не удалось скопировать — выдели текст в поле JSON вручную", true);
    } catch (_e) {
      setStatus("Не удалось скопировать — выдели текст в поле JSON вручную", true);
    }
  }

  // ---------- привязки ----------
  function bind() {
    // примеры
    const presets = window.FX_PRESETS || [];
    const sel = $("preset-select");
    presets.forEach((p) => {
      const o = document.createElement("option");
      o.value = p.id;
      o.textContent = (p.name || p.id) + " (" + p.id + ")";
      sel.appendChild(o);
    });
    $("btn-load-preset").addEventListener("click", () => {
      const p = presets.find((x) => x.id === sel.value);
      if (p) loadEffect(clone(p), "Пример");
    });
    sel.addEventListener("change", () => {
      const p = presets.find((x) => x.id === sel.value);
      if (p) loadEffect(clone(p), "Пример");
    });

    // типы слоёв
    const addSel = $("add-layer-type");
    FX.TYPES.forEach((t) => {
      const o = document.createElement("option");
      o.value = t.type;
      o.textContent = t.label + " (" + t.type + ")";
      addSel.appendChild(o);
    });
    $("btn-add-layer").addEventListener("click", () => {
      const layer = FX.defaultLayer(addSel.value);
      if (!layer) return;
      state.effect.layers.push(layer);
      renderLayers();
      syncJson();
      replay();
    });

    // транспорт
    $("btn-play").addEventListener("click", () => {
      if (!state.playing && state.elapsed >= state.effect.duration_ms) state.elapsed = 0;
      state.playing = !state.playing;
      updatePlayButton();
    });
    $("btn-replay").addEventListener("click", replay);
    $("timeline").addEventListener("input", () => {
      state.elapsed = Number($("timeline").value) || 0;
    });
    $("speed").addEventListener("change", () => { state.speed = Number($("speed").value) || 1; });
    $("loop").addEventListener("change", () => { state.loop = $("loop").checked; });
    $("intensity").addEventListener("input", () => {
      state.intensity = FX.clamp(Number($("intensity").value) || 1, 0.5, 2);
      $("intensity-label").textContent = Math.round(state.intensity * 100) + "%";
    });

    // фон и превью
    $("bg-mode").addEventListener("change", () => {
      state.bgMode = $("bg-mode").value;
      if (state.bgMode === "image" && !state.bgImage) setStatus("Загрузи скриншот для фона", false);
    });
    $("bg-file").addEventListener("change", () => {
      const file = $("bg-file").files && $("bg-file").files[0];
      if (!file) return;
      const img = new Image();
      const url = URL.createObjectURL(file);
      img.onload = () => {
        state.bgImage = img;
        state.bgMode = "image";
        $("bg-mode").value = "image";
        setStatus("Фон-скриншот загружен");
      };
      img.onerror = () => setStatus("Не удалось загрузить картинку", true);
      img.src = url;
    });
    $("seed-input").addEventListener("change", () => {
      const v = parseInt($("seed-input").value, 10);
      state.seed = isFinite(v) ? (v >>> 0) : 20261229;
    });
    $("btn-seed-random").addEventListener("click", () => {
      state.seed = (Math.floor(Math.random() * 0xffffffff) >>> 0);
      $("seed-input").value = String(state.seed);
    });
    $("show-banner").addEventListener("change", () => { state.showBanner = $("show-banner").checked; });
    $("sample-name").addEventListener("input", () => { state.sampleName = $("sample-name").value; });
    $("banner-icon").addEventListener("change", () => { state.bannerIcon = $("banner-icon").value; });
    $("banner-scale").addEventListener("input", () => {
      state.bannerScale = FX.clamp(Number($("banner-scale").value) || 1, 0.5, 1.5);
      $("banner-scale-label").textContent = Math.round(state.bannerScale * 100) + "%";
    });
    $("banner-offset-x").addEventListener("input", () => {
      const v = parseFloat(String($("banner-offset-x").value).replace(",", "."));
      if (isFinite(v)) state.bannerOffsetX = FX.clamp(v, -2000, 2000);
    });
    $("banner-offset-y").addEventListener("input", () => {
      const v = parseFloat(String($("banner-offset-y").value).replace(",", "."));
      if (isFinite(v)) state.bannerOffsetY = FX.clamp(v, -2000, 2000);
    });
    $("sample-thanks").addEventListener("input", () => {
      state.sampleThanks = $("sample-thanks").value;
      $("timeline").max = String(cycleMs());
      if (state.elapsed > cycleMs()) state.elapsed = 0;
    });

    // мета
    $("eff-id").addEventListener("change", () => {
      state.effect.id = sanitizeId($("eff-id").value);
      $("eff-id").value = state.effect.id;
      syncJson();
    });
    $("eff-name").addEventListener("input", () => {
      state.effect.name = $("eff-name").value;
      syncJson();
    });
    $("eff-duration").addEventListener("input", () => setDuration($("eff-duration").value));
    $("eff-duration-num").addEventListener("input", () => setDuration($("eff-duration-num").value));
    $("eff-duration-num").addEventListener("change", () => setDuration($("eff-duration-num").value));

    // JSON
    $("file-json").addEventListener("change", () => {
      readFileJson($("file-json").files && $("file-json").files[0]);
      $("file-json").value = "";
    });
    $("btn-save").addEventListener("click", saveJson);
    $("btn-copy").addEventListener("click", copyJson);
    $("btn-apply-json").addEventListener("click", () => {
      const raw = parseText($("json-text").value);
      if (!raw) return;
      try { loadEffect(raw, "Применён JSON из текста"); }
      catch (e) { setStatus("Ошибка эффекта: " + e.message, true); }
    });

    // drag&drop JSON
    document.addEventListener("dragover", (e) => { e.preventDefault(); });
    document.addEventListener("drop", (e) => {
      e.preventDefault();
      const file = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
      if (file) readFileJson(file);
    });

    // клавиатура
    document.addEventListener("keydown", (e) => {
      const tag = (e.target && e.target.tagName) || "";
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (e.code === "Space") {
        e.preventDefault();
        $("btn-play").click();
      } else if (e.key === "r" || e.key === "R" || e.key === "к" || e.key === "К") {
        replay();
      }
    });
  }

  // #sparks или #sparks&t=800&seed=7 — открыть пример и (опционально) встать на кадр.
  function applyHash() {
    const h = (location.hash || "").replace(/^#/, "");
    if (!h) return;
    const parts = h.split("&");
    let id = "";
    try {
      id = decodeURIComponent(parts[0] || "");
    } catch (_e) {
      return;
    }
    const preset = (window.FX_PRESETS || []).find((p) => p.id === id);
    if (!preset) return;
    loadEffect(clone(preset), null);
    for (const part of parts.slice(1)) {
      const eq = part.indexOf("=");
      if (eq < 0) continue;
      const k = part.slice(0, eq), v = part.slice(eq + 1);
      if (k === "t") {
        state.elapsed = FX.clamp(Number(v) || 0, 0, state.effect.duration_ms);
        state.playing = false;
      } else if (k === "seed") {
        const n = parseInt(v, 10);
        if (isFinite(n)) { state.seed = n >>> 0; $("seed-input").value = String(state.seed); }
      } else if (k === "intensity") {
        const n = parseFloat(v);
        if (isFinite(n)) {
          state.intensity = FX.clamp(n, 0.5, 2);
          $("intensity").value = String(state.intensity);
          $("intensity-label").textContent = Math.round(state.intensity * 100) + "%";
        }
      }
    }
    updatePlayButton();
  }

  bind();
  syncMeta();
  renderLayers();
  syncJson();
  updatePlayButton();
  applyHash();
  window.addEventListener("hashchange", applyHash);
  requestAnimationFrame(tick);
})();
