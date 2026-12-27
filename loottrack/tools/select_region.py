"""Полноэкранный выбор областей поверх застывшего кадра игры.

Окно без рамки, поверх игры, со снимком клиента в качестве фона: выглядит как
«игра замерла». Пользователь выделяет мышью сначала чат, затем локацию, затем
область опыта (лог боя; её можно пропустить — Enter на шаге опыта).
Enter — сохранить, Esc — отмена, R — заново, крестик «×» в правом верхнем
углу — закрыть выбор областей (отмена).
"""

from __future__ import annotations

import sys

from ..capture.config import CaptureConfig
from ..capture.grabber import ScreenGrabber
from ..capture.window import GameWindow
from ..log import get_logger, setup_logging
from ..models import Region

log = get_logger("tools.select_region")

HINT_BG = "#14151a"
HINT_FG = "#e8e8e8"
GOLD = "#e8c25a"
DANGER = "#f05a5a"


def _set_dpi_aware() -> None:
    """Физические пиксели для GetClientRect/BitBlt/Tk (важно на ноутбуках 125–150%)."""
    if sys.platform != "win32":
        return
    try:
        import ctypes

        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(2)
        except Exception:
            ctypes.windll.user32.SetProcessDPIAware()
    except Exception:
        pass


def select(title: str) -> int:
    setup_logging(verbose=True)
    _set_dpi_aware()
    import tkinter as tk
    from PIL import Image, ImageTk

    cfg = CaptureConfig()
    window = GameWindow(title)
    if not window.find(force=True):
        print(f"Окно «{title}» не найдено. Открой игру и повтори.")
        return 2
    window.restore()
    client_w, client_h = window.client_size()
    if client_w <= 0 or client_h <= 0:
        print("Не удалось определить размер окна игры.")
        return 2
    origin = window.client_origin()
    log.info("Клиентская область: %dx%d в точке %s", client_w, client_h, origin)

    # Если окно игры выходит за пределы видимого рабочего стола (максимизация,
    # DPI, панель задач), берём только видимую часть: иначе BitBlt вернёт
    # чёрную полосу снизу/сбоку, и она перекроет часть чата.
    vs_x, vs_y, vs_w, vs_h = ScreenGrabber._virtual_screen()
    vis_x1 = max(origin[0], vs_x)
    vis_y1 = max(origin[1], vs_y)
    vis_x2 = min(origin[0] + client_w, vs_x + vs_w)
    vis_y2 = min(origin[1] + client_h, vs_y + vs_h)
    if vis_x2 <= vis_x1 or vis_y2 <= vis_y1:
        print("Окно игры полностью за пределами экрана.")
        return 3
    off_x = vis_x1 - origin[0]
    off_y = vis_y1 - origin[1]
    vis_w = vis_x2 - vis_x1
    vis_h = vis_y2 - vis_y1

    grabber = ScreenGrabber()
    shot = grabber.grab(vis_x1, vis_y1, vis_w, vis_h)
    grabber.close()
    if shot is None:
        print("Не удалось сделать снимок окна. Возможно, оно свёрнуто или перекрыто.")
        return 3

    root = tk.Tk()
    root.overrideredirect(True)
    # Формат Tk: +X+Y, для отрицательных координат (монитор слева) — -X+Y.
    root.geometry(f"{vis_w}x{vis_h}{vis_x1:+d}{vis_y1:+d}")
    root.attributes("-topmost", True)
    root.configure(bg=HINT_BG)
    root.focus_force()
    root.update()
    root.lift()
    root.after(150, lambda: (root.lift(), root.focus_force()))

    canvas = tk.Canvas(root, width=vis_w, height=vis_h, highlightthickness=0,
                       cursor="crosshair", bg=HINT_BG)
    canvas.pack(fill="both", expand=True)
    photo = ImageTk.PhotoImage(shot)
    canvas.photo = photo
    canvas.create_image(0, 0, anchor=tk.NW, image=photo)

    state: dict = {
        "mode": "chat",
        "start": None,
        "rect": None,
        "rects": {},
        "saved": False,
        "bar_visible": False,
    }

    chat_hint = "Шаг 1 из 3: выделите мышью область ЧАТА · Esc или × — отмена · R — заново"

    bar = tk.Frame(root, bg=HINT_BG)
    hint = tk.Label(
        bar,
        text=chat_hint,
        bg=HINT_BG,
        fg=HINT_FG,
        font=("Segoe UI", 12, "bold"),
        padx=14,
        pady=8,
    )
    hint.pack(side="left")
    info = tk.Label(
        bar,
        text="",
        bg=HINT_BG,
        fg=GOLD,
        font=("Consolas", 11),
        padx=10,
    )
    info.pack(side="left")
    keys = tk.Label(
        bar,
        text="Enter — сохранить (на шаге опыта — пропустить)",
        bg=HINT_BG,
        fg="#9aa0a6",
        font=("Segoe UI", 10),
        padx=10,
    )
    keys.pack(side="left")

    # Кнопка закрытия «×» в правом верхнем углу: видна всегда (в том числе когда
    # подсказка скрыта) и отменяет выбор даже без фокуса клавиатуры.
    close_bg, close_fg = "#2a1c1c", "#ffd7d7"
    close_btn = tk.Label(
        root,
        text="×",
        bg=close_bg,
        fg=close_fg,
        font=("Segoe UI", 15, "bold"),
        width=2,
        cursor="hand2",
    )
    close_btn.place(relx=1.0, x=-8, y=8, anchor="ne")

    def show_bar() -> None:
        """Показать подсказку; она остаётся до нажатия кнопки мыши (начала выделения)."""
        bar.place(relx=0.5, y=10, anchor="n")
        bar.lift()
        close_btn.lift()
        state["bar_visible"] = True

    def hide_bar() -> None:
        if state["bar_visible"]:
            bar.place_forget()
            state["bar_visible"] = False

    def redraw_rects() -> None:
        canvas.delete("sel")
        colors = {"chat": GOLD, "location": "#7fd1ff", "exp": "#7ce38b"}
        for name, region in state["rects"].items():
            color = colors.get(name, GOLD)
            canvas.create_rectangle(
                region.left, region.top, region.right, region.bottom,
                outline=color,
                width=2,
                tags="sel",
            )
            canvas.create_text(
                region.left + 4, region.top + 2,
                text=f"{name}: {region.width}×{region.height}",
                anchor="nw", fill=color,
                font=("Consolas", 11, "bold"), tags="sel",
            )

    def on_press(event) -> None:
        hide_bar()
        state["start"] = (event.x, event.y)
        if state["rect"]:
            canvas.delete(state["rect"])
            state["rect"] = None

    def on_drag(event) -> None:
        if not state["start"]:
            return
        x1, y1 = state["start"]
        if state["rect"]:
            canvas.delete(state["rect"])
        state["rect"] = canvas.create_rectangle(x1, y1, event.x, event.y, outline=DANGER, width=2)

    def on_release(event) -> None:
        if not state["start"]:
            return
        canvas.delete(state["rect"]) if state["rect"] else None
        state["rect"] = None
        x1, y1 = state["start"]
        x2, y2 = event.x, event.y
        state["start"] = None
        left, right = min(x1, x2), max(x1, x2)
        top, bottom = min(y1, y2), max(y1, y2)
        if right - left < 12 or bottom - top < 6:
            info.config(text="Слишком маленькая область — растяните прямоугольник")
            show_bar()
            return
        name = state["mode"]
        if name not in ("chat", "location", "exp"):
            return
        # Координаты холста → координаты клиентской области игры.
        region = Region(left + off_x, top + off_y, right + off_x, bottom + off_y)
        region = Region.from_value(region.as_list()) or region
        state["rects"][name] = region
        info.config(text=f"{name}: {region.width}×{region.height}")
        if name == "chat":
            state["mode"] = "location"
            hint.config(text="Шаг 2 из 3: выделите область ЛОКАЦИИ (строка с названием)")
        elif name == "location":
            state["mode"] = "exp"
            hint.config(text="Шаг 3 из 3: выделите область ОПЫТА (лог боя) или Enter — пропустить")
        else:
            state["mode"] = "done"
            hint.config(text="Готово. Enter — сохранить, R — заново")
        show_bar()
        redraw_rects()

    def save(_event=None) -> None:
        if "chat" not in state["rects"]:
            hint.config(text="Сначала выделите область ЧАТА")
            show_bar()
            return
        if "location" not in state["rects"]:
            # Не сохраняем половинчатый результат: иначе чат уже читается,
            # а локация остаётся пустой и мастер снова показывает предупреждение.
            hint.config(text="Теперь выделите область ЛОКАЦИИ и нажмите Enter")
            show_bar()
            return
        # Область опыта необязательна: Enter на шаге опыта сохраняет без неё.
        exp_region = state["rects"].get("exp")
        ok = cfg.set_regions(
            state["rects"]["chat"],
            state["rects"]["location"],
            exp_region,
            (client_w, client_h),
        )
        if not ok:
            hint.config(text="Не удалось записать config.json — проверьте права на папку")
            return
        state["saved"] = True
        root.destroy()

    def cancel(_event=None) -> None:
        root.destroy()

    close_btn.bind("<ButtonPress-1>", cancel)
    close_btn.bind("<Enter>", lambda _e: close_btn.config(bg=DANGER, fg="#ffffff"))
    close_btn.bind("<Leave>", lambda _e: close_btn.config(bg=close_bg, fg=close_fg))

    def restart(_event=None) -> None:
        state["rects"].clear()
        state["mode"] = "chat"
        info.config(text="")
        hint.config(text=chat_hint)
        show_bar()
        redraw_rects()

    canvas.bind("<ButtonPress-1>", on_press)
    canvas.bind("<B1-Motion>", on_drag)
    canvas.bind("<ButtonRelease-1>", on_release)
    root.bind("<Return>", save)
    root.bind("<Escape>", cancel)
    root.bind("<r>", restart)
    root.bind("<R>", restart)

    show_bar()
    root.mainloop()
    if state["saved"]:
        print("Области сохранены в config.json")
        return 0
    print("Отменено, config.json не изменён")
    return 1


if __name__ == "__main__":
    sys.exit(select(CaptureConfig().window_title))