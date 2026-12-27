"""Полноэкранные анимации дропа. Работают в главном потоке Tk, без новых окон в потоках."""

from __future__ import annotations

import math
import random
import tkinter as tk

from ..log import get_logger
from ..models import AlertTier
from .tiers import color_for

log = get_logger("alerts.fx")

FRAME_MS = 16
MAX_ACTIVE = 3
TEXT_FONT = ("Georgia", 28, "bold")
PRICE_FONT = ("Georgia", 20, "bold")
DURATIONS = {
    "sparks": 2.5,
    "coins": 3.5,
    "fireworks": 3.0,
    "meteors": 4.0,
    "lightning": 4.0,
    "cards": 7.0,
}


class Particle:
    __slots__ = (
        "x", "y", "vx", "vy", "char", "size", "color", "life", "gravity",
        "canvas_id", "delay", "active",
    )

    def __init__(self, x, y, vx, vy, char, size, color, life=1.0, gravity=0.0, delay=0.0):
        self.x = x
        self.y = y
        self.vx = vx
        self.vy = vy
        self.char = char
        self.size = size
        self.color = color
        self.life = life
        self.gravity = gravity
        self.canvas_id = None
        self.delay = delay
        self.active = delay <= 0


class DropFx:
    def __init__(self, root: tk.Misc):
        self.root = root
        self._active: list[_Animation] = []

    def show(self, name: str, total: int, tier: AlertTier) -> None:
        kind = tier.animation
        if not tier.has_animation:
            return
        if name.strip().lower().startswith("карта"):
            kind = "cards"
        if len(self._active) >= MAX_ACTIVE:
            log.debug("Анимаций уже %d, пропускаю %s", len(self._active), name)
            return
        self._active.append(_Animation(self, name, total, kind, color_for(tier.threshold)))

    def close(self) -> None:
        for animation in list(self._active):
            animation.finish()
        self._active.clear()


class _Animation:
    def __init__(self, manager: DropFx, name: str, total: int, kind: str, color: str):
        self.manager = manager
        self.kind = kind
        self.duration = DURATIONS.get(kind, 3.0)
        self.elapsed = 0.0
        self.dt = FRAME_MS / 1000.0
        self.window = None
        self.canvas = None
        self.particles: list[Particle] = []
        self.text_items: list[int] = []
        self._after_id: str | None = None
        try:
            self._build(name, total, color)
        except tk.TclError as exc:
            log.warning("Не удалось показать анимацию: %s", exc)
            self._discard()
            return
        self._after_id = self.manager.root.after(FRAME_MS, self._step)

    def _build(self, name: str, total: int, color: str) -> None:
        win = tk.Toplevel(self.manager.root)
        self.window = win
        win.overrideredirect(True)
        win.attributes("-topmost", True)
        win.geometry(f"{win.winfo_screenwidth()}x{win.winfo_screenheight()}+0+0")
        win.configure(bg="black")
        try:
            win.attributes("-transparentcolor", "black")
        except tk.TclError:
            win.attributes("-alpha", 0.92)

        width = win.winfo_screenwidth()
        height = win.winfo_screenheight()
        canvas = tk.Canvas(win, width=width, height=height, bg="black", highlightthickness=0, bd=0)
        canvas.place(x=0, y=0)
        self.canvas = canvas

        cx = width // 2
        offset = (len(self.manager._active) - 1) * 70
        self._add_text(cx + 2, 122 + offset, name, "#000000", TEXT_FONT)
        self._add_text(cx, 120 + offset, name, color, TEXT_FONT)
        price = f"{total:,} голд"
        self._add_text(cx + 2, 167 + offset, price, "#000000", PRICE_FONT)
        self._add_text(cx, 165 + offset, price, "#f0ce73", PRICE_FONT)

        self.particles = _generate(self.kind, width, height, color)
        for p in self.particles:
            p.canvas_id = canvas.create_text(
                p.x, p.y, text=p.char, fill=p.color, font=("Segoe UI", p.size),
                anchor="center", state="normal" if p.active else "hidden",
            )

    def _add_text(self, x, y, text, fill, font) -> None:
        self.text_items.append(
            self.canvas.create_text(x, y, text=text, fill=fill, font=font, anchor="center")
        )

    def _step(self) -> None:
        if self.window is None or self.canvas is None:
            return
        self.elapsed += self.dt
        if self.elapsed >= self.duration:
            self.finish()
            return

        progress = self.elapsed / self.duration
        for p in self.particles:
            if p.canvas_id is None:
                continue
            if not p.active:
                p.delay -= self.dt
                if p.delay <= 0:
                    p.active = True
                    self._show(p)
                continue
            p.life -= self.dt
            if p.life <= 0:
                self._hide(p)
                continue
            p.vy += p.gravity
            p.x += p.vx
            p.y += p.vy
            try:
                self.canvas.coords(p.canvas_id, p.x, p.y)
            except tk.TclError:
                p.canvas_id = None

        if progress > 0.75:
            fade = max(0.0, 1.0 - (progress - 0.75) / 0.25)
            if fade < 0.3:
                for item in self.text_items:
                    self._set_state(item, "hidden")
                try:
                    self.window.attributes("-alpha", max(0.0, fade))
                except tk.TclError:
                    pass

        self._after_id = self.manager.root.after(FRAME_MS, self._step)

    def _show(self, p: Particle) -> None:
        self._set_state(p.canvas_id, "normal")

    def _hide(self, p: Particle) -> None:
        self._set_state(p.canvas_id, "hidden")

    def _set_state(self, item_id, state: str) -> None:
        try:
            self.canvas.itemconfigure(item_id, state=state)
        except tk.TclError:
            pass

    def finish(self) -> None:
        self._discard()
        if self in self.manager._active:
            self.manager._active.remove(self)

    def _discard(self) -> None:
        if self._after_id is not None:
            try:
                self.manager.root.after_cancel(self._after_id)
            except (tk.TclError, ValueError):
                pass
            self._after_id = None
        if self.window is not None:
            try:
                self.window.destroy()
            except tk.TclError:
                pass
            self.window = None
            self.canvas = None
            self.particles = []


def _generate(kind: str, sw: int, sh: int, color: str) -> list[Particle]:
    builder = {
        "sparks": _sparks,
        "coins": _coins,
        "fireworks": _fireworks,
        "meteors": _meteors,
        "lightning": _lightning,
        "cards": _cards,
    }.get(kind, _sparks)
    return builder(sw, sh, color)


def _sparks(sw, sh, color):
    chars = ["✦", "✧", "⋆", "✨", "·", "★"]
    palette = [color, "#ffffff", "#ffffaa"]
    return [
        Particle(
            random.randint(sw // 4, 3 * sw // 4), sh + random.randint(10, 100),
            random.uniform(-2, 2), random.uniform(-8, -3), random.choice(chars),
            random.randint(10, 22), random.choice(palette),
            life=random.uniform(1.5, 3.0), gravity=-0.05,
        )
        for _ in range(80)
    ]


def _coins(sw, sh, color):
    chars = ["🟡", "💰", "✨", "⭐"]
    return [
        Particle(
            random.randint(0, sw), random.randint(-sh, -20),
            random.uniform(-1.5, 1.5), random.uniform(4, 12), random.choice(chars),
            random.randint(14, 26), "#ffd700", life=random.uniform(2.0, 4.0), gravity=0.1,
        )
        for _ in range(70)
    ]


def _fireworks(sw, sh, color):
    palette = ["#ff0000", "#ff4400", "#ff8800", "#ffff00", "#00ff88", "#00ddff", "#ff00ff", "#ffffff", color]
    burst_chars = ["✦", "✧", "★", "●", "◆", "✸", "❋"]
    trail_chars = ["│", "╏", "┃"]
    particles: list[Particle] = []
    for rocket in range(random.randint(5, 8)):
        start_x = random.randint(sw // 6, 5 * sw // 6)
        explode_y = random.randint(sh // 8, sh // 3)
        explode_x = start_x + random.randint(-100, 100)
        delay = rocket * 0.3 + random.uniform(0, 0.2)
        travel = random.uniform(0.6, 1.0)
        for step in range(8):
            frac = step / 8
            particles.append(
                Particle(
                    start_x + (explode_x - start_x) * frac, sh - (sh - explode_y) * frac,
                    random.uniform(-0.3, 0.3), random.uniform(-12, -6), random.choice(trail_chars),
                    random.randint(8, 14), "#ffff88", life=random.uniform(0.3, 0.8), delay=delay + frac * travel * 0.5,
                )
            )
        burst_color = random.choice(palette)
        for _ in range(random.randint(20, 35)):
            angle = random.uniform(0, 2 * math.pi)
            speed = random.uniform(2, 9)
            particles.append(
                Particle(
                    explode_x, explode_y, math.cos(angle) * speed, math.sin(angle) * speed,
                    random.choice(burst_chars), random.randint(10, 20), burst_color,
                    life=random.uniform(1.0, 2.2), gravity=0.12, delay=delay + travel,
                )
            )
    return particles


def _meteors(sw, sh, color):
    tail = ["#ff4400", "#ff6600", "#ff8800", "#ffaa00", "#ffcc00", "#ffffff"]
    impact = ["#ff4400", "#ffaa00", "#ffff00", "#ffffff"]
    particles: list[Particle] = []
    for meteor in range(random.randint(8, 14)):
        delay = meteor * 0.25 + random.uniform(0, 0.15)
        from_right = random.random() < 0.5
        start_x = random.randint(sw // 2, sw + 200) if from_right else random.randint(-200, sw // 2)
        start_y = random.randint(-200, -50)
        angle = random.uniform(math.pi * 0.2, math.pi * 0.4) if from_right else random.uniform(math.pi * 0.6, math.pi * 0.8)
        speed = random.uniform(12, 22)
        vx, vy = math.cos(angle) * speed, abs(math.sin(angle)) * speed
        impact_x = start_x + vx * 12
        impact_y = min(start_y + vy * 12, sh * 0.85)
        particles.append(
            Particle(start_x, start_y, vx, vy, "☄", random.randint(18, 32),
                     random.choice(tail), life=random.uniform(1.0, 1.8), gravity=0.2, delay=delay)
        )
        for _ in range(25):
            angle_p = random.uniform(0, 2 * math.pi)
            speed_p = random.uniform(3, 12)
            particles.append(
                Particle(
                    impact_x + random.uniform(-20, 20), impact_y + random.uniform(-10, 10),
                    math.cos(angle_p) * speed_p, math.sin(angle_p) * speed_p - random.uniform(2, 6),
                    random.choice(["✦", "★", "●", "◆"]), random.randint(8, 18),
                    random.choice(impact), life=random.uniform(0.8, 2.0), gravity=0.15,
                    delay=delay + 0.8,
                )
            )
    return particles


def _lightning(sw, sh, color):
    palette = ["#ffffff", "#aaaaff", "#8888ff", "#bb88ff", "#ffaaff", color]
    particles: list[Particle] = []
    for _ in range(6):
        x = random.randint(0, sw)
        y = 0
        segments = random.randint(8, 16)
        for _ in range(segments):
            x = max(20, min(sw - 20, x + random.randint(-80, 80)))
            y = min(sh, y + random.randint(30, sh // segments + 20))
            particles.append(
                Particle(x, y, random.uniform(-1, 1), random.uniform(-0.5, 0.5),
                         random.choice(["⚡", "╲", "╱", "│"]), random.randint(14, 28),
                         random.choice(palette), life=random.uniform(0.3, 1.5))
            )
            if y >= sh:
                break
    for _ in range(50):
        particles.append(
            Particle(random.randint(0, sw), random.randint(0, sh),
                     random.uniform(-5, 5), random.uniform(-5, 5),
                     random.choice(["✦", "⋆", "·", "★"]), random.randint(8, 16),
                     random.choice(["#ffffff", "#aaaaff"]), life=random.uniform(0.5, 2.0))
        )
    return particles


def _cards(sw, sh, color):
    chars = ["🂡", "🂢", "🂣", "🂤", "🂥", "🂦", "🂧", "🂨", "🃁", "🃂", "🃃", "🃄", "🃏"]
    palette = ["#ffffff", "#ff4444", "#ffdd44", "#44ddff", "#ff88ff"]
    particles: list[Particle] = []
    for wave in range(4):
        delay = 2.0 + wave * 1.2
        for _ in range(20 + wave * 5):
            particles.append(
                Particle(random.randint(-50, sw + 50), random.randint(-sh * 2, -20),
                         random.uniform(-2.5, 2.5), random.uniform(4, 10), random.choice(chars),
                         random.randint(20, 36), random.choice(palette),
                         life=random.uniform(3.0, 6.0), gravity=0.04, delay=delay)
            )
    return particles
