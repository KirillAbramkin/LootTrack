//! Нативный Win32-выбор областей чата, локации, опыта и ника персонажа поверх
//! застывшего кадра (замена Tk `tools/select_region.py`; команда `pick_regions`).

use super::capture::CaptureConfig;

/// Сколько шагов выделения: «опыт вместе с лутом» — 3 (чат, локация, ник),
/// «опыт в отдельном чате» — 4 (чат, локация, опыт, ник).
pub fn steps_count(exp_same_as_chat: bool) -> usize {
    if exp_same_as_chat { 3 } else { 4 }
}

/// Следующий шаг после успешного выделения области `mode`
/// (0 — чат, 1 — локация, 2 — опыт, 3 — ник, 4 — готово).
pub fn next_mode(mode: u8, exp_same_as_chat: bool) -> u8 {
    match mode {
        0 => 1,
        1 if exp_same_as_chat => 3,
        1 => 2,
        2 => 3,
        3 => 4,
        _ => 4,
    }
}

/// Подсказка для шага `mode` с учётом режима опыта (3 или 4 шага).
pub fn hint_for_mode(mode: u8, exp_same_as_chat: bool) -> &'static str {
    match mode {
        0 if exp_same_as_chat => {
            "Шаг 1 из 3: выделите мышью область ЧАТА (в нём же опыт) · Esc или × — отмена · R — заново"
        }
        0 => "Шаг 1 из 4: выделите мышью область ЧАТА · Esc или × — отмена · R — заново",
        1 if exp_same_as_chat => "Шаг 2 из 3: выделите область ЛОКАЦИИ (строка с названием)",
        1 => "Шаг 2 из 4: выделите область ЛОКАЦИИ (строка с названием)",
        2 if !exp_same_as_chat => {
            "Шаг 3 из 4: выделите область ОПЫТА (лог боя) или Enter — пропустить"
        }
        3 if exp_same_as_chat => {
            "Шаг 3 из 3: выделите область НИКА ПЕРСОНАЖА или Enter — пропустить"
        }
        3 => "Шаг 4 из 4: выделите область НИКА ПЕРСОНАЖА или Enter — пропустить",
        _ => "Готово. Enter — сохранить, R — заново",
    }
}

/// Возвращает Ok(()) после сохранения областей в config.json,
/// Err("выбор областей отменён") при отмене/ошибке.
/// `exp_same_as_chat = true` — 3 шага (опыт читается из области чата).
pub fn pick_regions(capture: &mut CaptureConfig, exp_same_as_chat: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::pick(capture, exp_same_as_chat)
    }
    #[cfg(not(windows))]
    {
        let _ = (capture, exp_same_as_chat);
        Err("выбор областей поддерживается только на Windows".to_string())
    }
}

#[cfg(windows)]
mod imp {
    use super::super::capture::{GameWindow, Region, ScreenGrabber};
    use super::{hint_for_mode, next_mode, CaptureConfig};
    use std::cell::RefCell;
    use std::ffi::c_void;

    thread_local! {
        static STATE: RefCell<Option<Box<State>>> = RefCell::new(None);
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Point { x: i32, y: i32 }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect { left: i32, top: i32, right: i32, bottom: i32 }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: usize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: *mut c_void,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: *mut c_void,
        f_erase: i32,
        rc_paint: Rect,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn UnregisterClassW(name: *const u16, hinst: *mut c_void) -> i32;
        fn CreateWindowExW(
            ex_style: u32, class: *const u16, title: *const u16, style: u32,
            x: i32, y: i32, w: i32, h: i32, parent: *mut c_void, menu: *mut c_void,
            hinst: *mut c_void, param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn UpdateWindow(hwnd: *mut c_void);
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn SetFocus(hwnd: *mut c_void) -> *mut c_void;
        fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostQuitMessage(code: i32);
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn InvalidateRect(hwnd: *mut c_void, rect: *const Rect, erase: i32) -> i32;
        fn BeginPaint(hwnd: *mut c_void, ps: *mut PaintStruct) -> *mut c_void;
        fn EndPaint(hwnd: *mut c_void, ps: *const PaintStruct) -> i32;
        fn LoadCursorW(hinst: *mut c_void, name: *const u16) -> *mut c_void;
        fn FillRect(hdc: *mut c_void, rect: *const Rect, brush: *mut c_void) -> i32;
        fn DrawTextW(hdc: *mut c_void, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateSolidBrush(color: u32) -> *mut c_void;
        fn CreatePen(style: i32, width: i32, color: u32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        fn DeleteObject(obj: *mut c_void) -> i32;
        fn Rectangle(hdc: *mut c_void, l: i32, t: i32, r: i32, b: i32) -> i32;
        fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
        fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
        fn GetStockObject(i: i32) -> *mut c_void;
        fn CreateFontW(
            height: i32, width: i32, esc: i32, orient: i32, weight: i32,
            italic: u32, underline: u32, strike: u32, charset: u32, out_prec: u32,
            clip_prec: u32, quality: u32, pitch: u32, face: *const u16,
        ) -> *mut c_void;
        fn StretchDIBits(
            hdc: *mut c_void, x_dst: i32, y_dst: i32, w_dst: i32, h_dst: i32,
            x_src: i32, y_src: i32, w_src: i32, h_src: i32,
            bits: *const c_void, bmi: *const BitmapInfo, usage: u32, rop: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const SW_SHOW: i32 = 5;
    const VK_RETURN: usize = 0x0D;
    const VK_ESCAPE: usize = 0x1B;
    const VK_R: usize = 0x52;
    const DIB_RGB_COLORS: u32 = 0;
    const SRCCOPY: u32 = 0x00CC_0020;
    const DT_LEFT: u32 = 0x0000;
    const DT_CENTER: u32 = 0x0001;
    const DT_VCENTER: u32 = 0x0004;
    const DT_SINGLELINE: u32 = 0x0020;
    const DT_CALCRECT: u32 = 0x0400;
    const NULL_BRUSH: i32 = 5;

    struct State {
        w: i32,
        h: i32,
        off_x: i32,
        off_y: i32,
        client_w: i32,
        client_h: i32,
        shot_bgr: Vec<u8>,
        mode: u8, // 0 = chat, 1 = location, 2 = exp, 3 = character, 4 = done
        /// Опыт в общем чате: шаг опыта (mode 2) пропускается, всего 3 шага.
        exp_same_as_chat: bool,
        start: Option<(i32, i32)>,
        drag: Option<(i32, i32)>,
        rects: [Option<Region>; 4],
        hint: String,
        info: String,
        hint_visible: bool,
        close_hover: bool,
        hwnd: *mut c_void,
    }

    const CLOSE_MARGIN: i32 = 8;
    const CLOSE_SIZE: i32 = 30;

    fn close_rect(st: &State) -> Rect {
        let right = (st.w - CLOSE_MARGIN).max(CLOSE_SIZE);
        let left = (right - CLOSE_SIZE).max(0);
        Rect { left, top: CLOSE_MARGIN, right, bottom: CLOSE_MARGIN + CLOSE_SIZE }
    }

    fn in_close(st: &State, x: i32, y: i32) -> bool {
        let r = close_rect(st);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    /// Показать подсказку заново (после шага или по Enter). Она остаётся видимой
    /// до первого mousedown (начала выделения), поэтому движение мыши её не прячет.
    fn show_hint(st: &mut State) {
        st.hint_visible = true;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn rgb_to_bgr(shot: &image::RgbImage) -> Vec<u8> {
        let mut out = Vec::with_capacity(shot.as_raw().len());
        for px in shot.as_raw().chunks_exact(3) {
            out.push(px[2]);
            out.push(px[1]);
            out.push(px[0]);
        }
        out
    }

    fn reset_state(st: &mut State) {
        st.mode = 0;
        st.start = None;
        st.drag = None;
        st.rects = [None, None, None, None];
        st.hint = hint_for_mode(0, st.exp_same_as_chat).to_string();
        st.info.clear();
        show_hint(st);
    }

    fn handle_key(st: &mut State, vk: usize) {
        match vk {
            VK_ESCAPE => unsafe {
                DestroyWindow(st.hwnd);
            },
            VK_R => {
                reset_state(st);
                unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
            }
            VK_RETURN => {
                if st.rects[0].is_none() {
                    st.hint = "Сначала выделите область ЧАТА".to_string();
                    show_hint(st);
                    unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
                    return;
                }
                if st.rects[1].is_none() {
                    st.hint = "Теперь выделите область ЛОКАЦИИ и нажмите Enter".to_string();
                    show_hint(st);
                    unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
                    return;
                }
                // Область опыта необязательна: Enter на шаге опыта переходит к нику.
                // В режиме «опыт вместе с лутом» шага опыта нет.
                if st.mode == 2 && !st.exp_same_as_chat {
                    st.mode = 3;
                    st.hint = hint_for_mode(3, st.exp_same_as_chat).to_string();
                    show_hint(st);
                    unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 1) };
                    return;
                }
                // Область ника персонажа необязательна: Enter на шаге ника сохраняет без неё.
                DECISION.with(|d| {
                    *d.borrow_mut() = Some((
                        st.rects[0],
                        st.rects[1],
                        st.rects[2],
                        st.rects[3],
                        (st.client_w, st.client_h),
                        st.exp_same_as_chat,
                    ))
                });
                unsafe { DestroyWindow(st.hwnd) };
            }
            _ => {}
        }
    }

    thread_local! {
        // (chat, location, exp, character, client_size, exp_same_as_chat): что сохранить при Enter.
        static DECISION: RefCell<
            Option<(
                Option<Region>,
                Option<Region>,
                Option<Region>,
                Option<Region>,
                (i32, i32),
                bool,
            )>,
        > = RefCell::new(None);
        static SAVED: RefCell<bool> = RefCell::new(false);
    }

    fn draw(st: &mut State, hdc: *mut c_void) {
        unsafe {
            let bmi = BitmapInfo {
                header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: st.w,
                    bi_height: -st.h,
                    bi_planes: 1,
                    bi_bit_count: 24,
                    bi_compression: 0,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                colors: [0],
            };
            let stride = ((st.w * 3 + 3) & !3) as usize;
            // DIB 24bpp требует выравнивания строк (у нас ширина обычно кратна 4, но подстрахуемся).
            let need_pad = stride != (st.w * 3) as usize;
            if need_pad {
                let mut padded = vec![0u8; stride * st.h as usize];
                for y in 0..st.h as usize {
                    let src = y * st.w as usize * 3;
                    let dst = y * stride;
                    padded[dst..dst + st.w as usize * 3].copy_from_slice(&st.shot_bgr[src..src + st.w as usize * 3]);
                }
                StretchDIBits(hdc, 0, 0, st.w, st.h, 0, 0, st.w, st.h, padded.as_ptr() as *const c_void, &bmi, DIB_RGB_COLORS, SRCCOPY);
            } else {
                StretchDIBits(hdc, 0, 0, st.w, st.h, 0, 0, st.w, st.h, st.shot_bgr.as_ptr() as *const c_void, &bmi, DIB_RGB_COLORS, SRCCOPY);
            }
        }
        // Рамки выделенных областей: только контур, без заливки
        // (у GDI по умолчанию выбрана белая кисть, поэтому явно берём NULL_BRUSH).
        unsafe {
            let null_brush = GetStockObject(NULL_BRUSH);
            // COLORREF — 0x00BBGGRR: chat — золото #e8c25a, location — голубой #7fd1ff,
            // exp — зелёный #7ce38b, character — сиреневый #c58bff.
            let colors = [0x5AC2E8u32, 0xFFD17Fu32, 0x8BE37Cu32, 0xFF8BC5u32];
            for (i, region) in st.rects.iter().enumerate() {
                if let Some(r) = region {
                    let pen = CreatePen(0, 2, colors[i]);
                    let old_pen = SelectObject(hdc, pen);
                    let old_brush = SelectObject(hdc, null_brush);
                    let l = r.left - st.off_x;
                    let t = r.top - st.off_y;
                    let rr = r.right - st.off_x;
                    let bb = r.bottom - st.off_y;
                    Rectangle(hdc, l, t, rr, bb);
                    SelectObject(hdc, old_brush);
                    SelectObject(hdc, old_pen);
                    DeleteObject(pen);
                }
            }
            if let (Some((sx, sy)), Some((ex, ey))) = (st.start, st.drag) {
                let pen = CreatePen(0, 2, 0x5A5AF0u32); // красный #f05a5a (COLORREF BGR)
                let old_pen = SelectObject(hdc, pen);
                let old_brush = SelectObject(hdc, null_brush);
                Rectangle(hdc, sx.min(ex), sy.min(ey), sx.max(ex), sy.max(ey));
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
            }
        }
        // Подсказка — компактная плашка по центру сверху; скрывается при нажатии
        // кнопки мыши (начало выделения), чтобы не мешать разметке.
        if st.hint_visible {
            unsafe {
                let font_name = wide("Segoe UI");
                let mut font = CreateFontW(-16, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
                let old_font = SelectObject(hdc, font);
                let text_str = if st.info.is_empty() {
                    st.hint.clone()
                } else {
                    format!("{}   {}", st.hint, st.info)
                };
                let text = wide(&text_str);
                let mut measure = Rect { left: 0, top: 0, right: 0, bottom: 0 };
                DrawTextW(hdc, text.as_ptr(), -1, &mut measure, DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
                // Оставляем место справа под кнопку закрытия «×».
                let max_bar_w = (st.w - 2 * (CLOSE_MARGIN + CLOSE_SIZE + 8)).max(16);
                if measure.right - measure.left + 32 > max_bar_w {
                    // Узкое окно игры — уменьшаем шрифт, чтобы подсказка влезла целиком.
                    SelectObject(hdc, old_font);
                    DeleteObject(font);
                    font = CreateFontW(-13, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
                    SelectObject(hdc, font);
                    measure = Rect { left: 0, top: 0, right: 0, bottom: 0 };
                    DrawTextW(hdc, text.as_ptr(), -1, &mut measure, DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
                }
                let pad_x = 16;
                let pad_y = 8;
                let bar_w = (measure.right - measure.left + pad_x * 2).min(max_bar_w);
                let bar_h = (measure.bottom - measure.top + pad_y * 2).max(28);
                let left = ((st.w - bar_w) / 2).max(0);
                let top = 8;
                let bar = Rect { left, top, right: left + bar_w, bottom: top + bar_h };
                let brush = CreateSolidBrush(0x1A1514); // #14151a в BGR
                FillRect(hdc, &bar, brush);
                DeleteObject(brush);
                SetBkMode(hdc, 1);
                SetTextColor(hdc, 0xE8E8E8);
                let mut r = Rect { left: left + pad_x, top, right: left + bar_w - pad_x, bottom: top + bar_h };
                DrawTextW(hdc, text.as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(hdc, old_font);
                DeleteObject(font);
            }
        }
        // Кнопка закрытия «×» в правом верхнем углу: видна всегда, в том числе
        // когда подсказка скрыта; клик отменяет выбор (как Esc), даже если окно
        // picker'а не получило фокус клавиатуры.
        unsafe {
            let cr = close_rect(st);
            let brush = CreateSolidBrush(if st.close_hover { 0x5A5AF0 } else { 0x1C1C2A }); // hover — красный #f05a5a
            FillRect(hdc, &cr, brush);
            DeleteObject(brush);
            let pen = CreatePen(0, 2, 0x5A5AF0);
            let old_pen = SelectObject(hdc, pen);
            let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            Rectangle(hdc, cr.left, cr.top, cr.right, cr.bottom);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(pen);
            let font_name = wide("Segoe UI");
            let font = CreateFontW(-19, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
            let old_font = SelectObject(hdc, font);
            SetBkMode(hdc, 1);
            SetTextColor(hdc, if st.close_hover { 0xFFFFFF } else { 0xD7D7FF }); // #ffd7d7
            let glyph = wide("×");
            let mut r = Rect { left: cr.left, top: cr.top, right: cr.right, bottom: cr.bottom };
            DrawTextW(hdc, glyph.as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(hdc, old_font);
            DeleteObject(font);
        }
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe extern "system" fn wnd_proc(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PaintStruct {
                    hdc: std::ptr::null_mut(), f_erase: 0, rc_paint: Rect::default(),
                    f_restore: 0, f_inc_update: 0, rgb_reserved: [0; 32],
                };
                let hdc = BeginPaint(hwnd, &mut ps);
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        draw(st, hdc);
                    }
                });
                EndPaint(hwnd, &ps);
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let on_close = STATE.with(|s| {
                    s.borrow()
                        .as_deref()
                        .map(|st| in_close(st, x, y))
                        .unwrap_or(false)
                });
                if on_close {
                    // Крестик закрывает выбор областей (отмена, как Esc).
                    DestroyWindow(hwnd);
                    return 0;
                }
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        if st.mode <= 3 {
                            st.start = Some((x, y));
                            st.drag = Some((x, y));
                            st.hint_visible = false;
                            InvalidateRect(hwnd, std::ptr::null(), 0);
                        }
                    }
                });
                0
            }
            WM_MOUSEMOVE => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        if st.start.is_some() {
                            st.drag = Some((x, y));
                            InvalidateRect(hwnd, std::ptr::null(), 0);
                        } else {
                            let hover = in_close(st, x, y);
                            if hover != st.close_hover {
                                st.close_hover = hover;
                                InvalidateRect(hwnd, std::ptr::null(), 0);
                            }
                        }
                    }
                });
                0
            }
            WM_LBUTTONUP => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        if let (Some((sx, sy)), Some((ex, ey))) = (st.start.take(), st.drag.take()) {
                            let left = sx.min(ex);
                            let right = sx.max(ex);
                            let top = sy.min(ey);
                            let bottom = sy.max(ey);
                            if right - left < 12 || bottom - top < 6 {
                                st.info = "Слишком маленькая область — растяните прямоугольник".to_string();
                                show_hint(st);
                            } else if st.mode <= 3 {
                                let region = Region::new(left + st.off_x, top + st.off_y, right + st.off_x, bottom + st.off_y);
                                st.rects[st.mode as usize] = Some(region);
                                let name = ["chat", "location", "exp", "character"][st.mode as usize];
                                st.info = format!("{}: {}×{}", name, region.width(), region.height());
                                st.mode = next_mode(st.mode, st.exp_same_as_chat);
                                st.hint = hint_for_mode(st.mode, st.exp_same_as_chat).to_string();
                                show_hint(st);
                            }
                        }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                });
                0
            }
            WM_KEYDOWN => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_deref_mut() {
                        handle_key(st, wp);
                    }
                });
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn pick(capture: &mut CaptureConfig, exp_same_as_chat: bool) -> Result<(), String> {
        let title = capture.window_title();
        let mut window = GameWindow::new(&title);
        if !window.find(true) {
            return Err(format!("окно «{}» не найдено", title));
        }
        window.restore();
        let (client_w, client_h) = window.client_size();
        if client_w <= 0 || client_h <= 0 {
            return Err("не удалось определить размер окна игры".to_string());
        }
        let origin = window.client_origin();
        let (vs_x, vs_y, vs_w, vs_h) = ScreenGrabber::virtual_screen();
        let vis_x1 = origin.0.max(vs_x);
        let vis_y1 = origin.1.max(vs_y);
        let vis_x2 = (origin.0 + client_w).min(vs_x + vs_w);
        let vis_y2 = (origin.1 + client_h).min(vs_y + vs_h);
        if vis_x2 <= vis_x1 || vis_y2 <= vis_y1 {
            return Err("окно игры полностью за пределами экрана".to_string());
        }
        let off_x = vis_x1 - origin.0;
        let off_y = vis_y1 - origin.1;
        let vis_w = vis_x2 - vis_x1;
        let vis_h = vis_y2 - vis_y1;
        let mut grabber = ScreenGrabber::new();
        let shot = grabber.grab(vis_x1, vis_y1, vis_w, vis_h).ok_or_else(|| "не удалось сделать снимок окна".to_string())?;
        grabber.close();
        let shot_bgr = rgb_to_bgr(&shot);

        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let class_name = wide("LootTrackRegionPicker");
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0x0020, // CS_DROPSHADOW? нет: 0; используем 0x0003 CS_HREDRAW|CS_VREDRAW
                lpfn_wnd_proc: wnd_proc as unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize as usize,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: std::ptr::null_mut(),
                h_cursor: LoadCursorW(std::ptr::null_mut(), 32515 as *const u16),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: std::ptr::null_mut(),
            };
            let wc = WndClassExW { style: 0x0003, ..wc };
            STATE.with(|s| {
                *s.borrow_mut() = Some(Box::new(State {
                    w: vis_w, h: vis_h, off_x, off_y, client_w, client_h, shot_bgr,
                    mode: 0, exp_same_as_chat, start: None, drag: None, rects: [None, None, None, None],
                    hint: String::new(), info: String::new(),
                    hint_visible: false,
                    close_hover: false,
                    hwnd: std::ptr::null_mut(),
                }));
                if let Some(st) = s.borrow_mut().as_deref_mut() {
                    reset_state(st);
                }
            });
            DECISION.with(|d| *d.borrow_mut() = None);
            let _ = RegisterClassExW(&wc);
            let win_title = wide("LootTrack — выбор областей");
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                win_title.as_ptr(),
                WS_POPUP | WS_VISIBLE,
                vis_x1, vis_y1, vis_w, vis_h,
                std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                STATE.with(|s| { *s.borrow_mut() = None; });
                return Err("не удалось создать окно выбора областей".to_string());
            }
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_deref_mut() {
                    st.hwnd = hwnd;
                }
            });
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnregisterClassW(class_name.as_ptr(), hinst);
        }
        STATE.with(|s| { *s.borrow_mut() = None; });
        let decision = DECISION.with(|d| d.borrow_mut().take());
        if let Some((chat, location, exp, character, (cw, ch), same)) = decision {
            if capture.set_regions_mode(chat, location, exp, character, (cw, ch), same) {
                Ok(())
            } else {
                Err("не удалось записать config.json — проверьте права на папку".to_string())
            }
        } else {
            Err("выбор областей отменён".to_string())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use super::super::steps_count;

        #[test]
        fn hints_describe_every_step() {
            let chat = hint_for_mode(0, false);
            assert!(chat.contains("Шаг 1 из 4"), "на первом шаге нужна подсказка: {}", chat);
            assert!(chat.contains("ЧАТА") && chat.contains("Esc") && chat.contains("×") && chat.contains("R"));
            let location = hint_for_mode(1, false);
            assert!(location.contains("Шаг 2 из 4") && location.contains("ЛОКАЦИИ"));
            let exp = hint_for_mode(2, false);
            assert!(exp.contains("Шаг 3 из 4") && exp.contains("ОПЫТА") && exp.contains("Enter"));
            let character = hint_for_mode(3, false);
            assert!(character.contains("Шаг 4 из 4") && character.contains("НИКА") && character.contains("Enter"));
            let done = hint_for_mode(4, false);
            assert!(done.contains("Enter") && done.contains("сохранить"));
        }

        #[test]
        fn shared_exp_mode_has_three_steps_without_exp() {
            assert_eq!(steps_count(true), 3);
            assert_eq!(steps_count(false), 4);
            // «Опыт вместе с лутом»: чат → локация → ник → готово (шаг опыта пропущен).
            assert_eq!(next_mode(0, true), 1);
            assert_eq!(next_mode(1, true), 3);
            assert_eq!(next_mode(3, true), 4);
            let chat = hint_for_mode(0, true);
            assert!(chat.contains("Шаг 1 из 3") && chat.contains("ЧАТА"));
            let location = hint_for_mode(1, true);
            assert!(location.contains("Шаг 2 из 3") && location.contains("ЛОКАЦИИ"));
            let character = hint_for_mode(3, true);
            assert!(character.contains("Шаг 3 из 3") && character.contains("НИКА") && character.contains("Enter"));
            // Подсказок «из 4» и шага опыта в общем режиме нет.
            for mode in [0u8, 1, 3, 4] {
                assert!(!hint_for_mode(mode, true).contains("из 4"));
            }
            // Отдельный чат опыта: чат → локация → опыт → ник → готово.
            assert_eq!(next_mode(0, false), 1);
            assert_eq!(next_mode(1, false), 2);
            assert_eq!(next_mode(2, false), 3);
            assert_eq!(next_mode(3, false), 4);
        }

        #[test]
        fn close_button_is_in_top_right_corner() {
            let st = State {
                w: 800, h: 400, off_x: 0, off_y: 0, client_w: 800, client_h: 400,
                shot_bgr: Vec::new(), mode: 0, exp_same_as_chat: false, start: None, drag: None, rects: [None, None, None, None],
                hint: String::new(), info: String::new(), hint_visible: true,
                close_hover: false, hwnd: std::ptr::null_mut(),
            };
            let r = close_rect(&st);
            assert_eq!((r.left, r.top, r.right, r.bottom), (762, 8, 792, 38));
            assert!(in_close(&st, 777, 23));
            assert!(!in_close(&st, 761, 23));
            assert!(!in_close(&st, 777, 39));
            assert!(!in_close(&st, 500, 200));
        }
    }
}
