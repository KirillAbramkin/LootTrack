//! Определение слотовых предметов по иконкам-«картам» перед названием в чате.
//!
//! В Royal Quest слотовая экипировка/оружие отображаются в строке чата
//! «Получен предмет: …» как 1–3 одинаковые иконки-«карты» (11×14 px, шаг 15 px)
//! перед названием; без иконок — бесслотовая вещь. Иконки ищутся по шаблону
//! (нормированная корреляция по яркости) в полосе строки, координаты которой
//! приходят из hOCR Tesseract. Сильные совпадения (≥ 0.90) считаются слотами,
//! слабые (0.78–0.90) — «неуверенное» определение (предмет уходит в
//! «Неизвестные», слоты выбираются вручную).

use std::sync::OnceLock;

use image::RgbImage;

/// Ширина иконки слота в пикселях (как на скриншотах пользователя, UI 1:1).
pub const SLOT_ICON_W: u32 = 11;
/// Высота иконки слота в пикселях.
pub const SLOT_ICON_H: u32 = 14;
/// Максимум слотов у оружия.
pub const MAX_SLOTS: i64 = 3;
/// Порог NCC для уверенного совпадения иконки (на скриншотах 0.975+).
pub const SLOT_NCC_STRONG: f32 = 0.90;
/// Нижний порог слабого совпадения (шум/текст не выше 0.65).
pub const SLOT_NCC_WEAK: f32 = 0.78;
/// Допуск центра иконки относительно центра строки текста, px.
const CENTER_TOLERANCE: i32 = 4;
/// Расширение полосы поиска вокруг bbox строки, px.
const BAND_PAD: i32 = 5;

/// Эталонная иконка слота 11×14 (RGB), вырезана из скриншота чата пользователя.
pub const SLOT_ICON_RGB: [[u8; 3]; 154] = [
    [0,0,0], [13,11,7], [17,15,10], [18,16,8], [18,16,9], [20,18,11], [20,17,10], [18,16,9], [18,15,8], [22,19,13], [6,3,0],
    [0,0,0], [21,19,11], [24,20,13], [27,23,13], [26,22,14], [26,22,14], [26,22,14], [26,22,14], [27,22,14], [24,20,12], [12,8,1],
    [0,0,0], [23,19,13], [31,26,16], [35,30,18], [37,31,20], [23,21,13], [26,21,15], [35,29,19], [36,30,20], [27,24,16], [14,9,1],
    [0,0,0], [25,21,14], [32,27,16], [36,30,19], [40,34,21], [22,20,12], [25,22,14], [38,33,20], [37,32,19], [33,27,16], [16,11,1],
    [0,0,0], [27,22,13], [32,27,17], [26,21,14], [40,36,23], [32,29,18], [33,30,18], [38,35,21], [29,25,17], [33,28,17], [19,15,3],
    [0,0,0], [25,24,12], [34,28,18], [46,41,27], [52,46,28], [39,36,21], [41,36,23], [50,45,28], [45,40,25], [34,29,19], [19,13,3],
    [0,0,0], [28,26,14], [42,36,22], [49,44,29], [51,47,29], [48,44,28], [49,45,29], [49,45,28], [46,42,27], [37,34,22], [18,13,3],
    [0,0,0], [31,26,15], [41,36,23], [27,24,13], [37,34,21], [52,47,31], [52,46,29], [32,29,17], [30,28,18], [39,35,22], [19,15,4],
    [1,0,0], [28,24,15], [38,34,22], [48,43,27], [51,47,29], [45,41,27], [46,42,25], [50,45,28], [52,45,30], [40,35,21], [19,14,2],
    [0,0,0], [28,25,14], [33,29,19], [43,39,25], [50,46,28], [41,36,23], [42,39,24], [50,45,29], [45,39,26], [36,30,19], [17,13,2],
    [0,0,0], [28,25,14], [32,26,17], [29,25,17], [42,38,23], [31,28,17], [34,31,19], [40,35,22], [27,22,14], [31,26,16], [19,13,3],
    [0,0,0], [24,19,12], [32,27,16], [35,30,19], [36,31,20], [17,15,10], [25,22,12], [38,33,20], [34,29,19], [32,25,16], [16,10,1],
    [0,0,0], [21,17,11], [30,26,15], [37,31,19], [36,30,20], [22,18,12], [27,24,15], [37,32,20], [39,32,21], [32,27,17], [15,11,1],
    [3,3,2], [27,24,15], [29,23,16], [30,25,16], [31,26,16], [28,23,15], [28,22,15], [29,23,14], [31,26,16], [26,20,12], [15,10,2],
];

/// Результат определения слотов в строке.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotMatch {
    /// Число найденных иконок (0–3).
    pub count: i64,
    /// Иконка похожа на слот, но уверенности нет (0.78 ≤ NCC < 0.90) — предмет
    /// нужно отправить в «Неизвестные» для ручного выбора слотов.
    pub uncertain: bool,
}

impl SlotMatch {
    pub fn none() -> Self {
        Self { count: 0, uncertain: false }
    }
}

struct Template {
    lum: [f32; 154],
    mean: f32,
    norm: f32,
}

#[inline]
fn lum(r: u8, g: u8, b: u8) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

fn template() -> &'static Template {
    static T: OnceLock<Template> = OnceLock::new();
    T.get_or_init(|| {
        let mut lum_arr = [0.0f32; 154];
        for (i, px) in SLOT_ICON_RGB.iter().enumerate() {
            lum_arr[i] = lum(px[0], px[1], px[2]);
        }
        let mean = lum_arr.iter().sum::<f32>() / lum_arr.len() as f32;
        let var = lum_arr.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>();
        Template { lum: lum_arr, mean, norm: var.sqrt() }
    })
}

/// NCC шаблона и участка изображения с левым верхним углом (x, y).
fn ncc_at(image: &RgbImage, x: i32, y: i32) -> f32 {
    let t = template();
    let w = image.width() as i32;
    let raw = image.as_raw();
    let mut sum = 0.0f32;
    let mut sumsq = 0.0f32;
    let mut vals = [0.0f32; 154];
    let mut k = 0usize;
    for j in 0..SLOT_ICON_H as i32 {
        let row = ((y + j) as usize) * (w as usize);
        for i in 0..SLOT_ICON_W as i32 {
            let idx = (row + (x + i) as usize) * 3;
            let v = lum(raw[idx], raw[idx + 1], raw[idx + 2]);
            vals[k] = v;
            sum += v;
            sumsq += v * v;
            k += 1;
        }
    }
    let n = vals.len() as f32;
    let mean = sum / n;
    let var = sumsq - n * mean * mean;
    if var <= 1e-4 {
        return 0.0;
    }
    let mut cov = 0.0f32;
    for (k, v) in vals.iter().enumerate() {
        cov += (v - mean) * (t.lum[k] - t.mean);
    }
    cov / (var.sqrt() * t.norm)
}

/// Ищет иконки слотов в полосе строки `rect` = (x0, y0, x1, y1) в координатах
/// исходного кадра чата. Учитываются только совпадения, центр которых лежит
/// рядом с вертикальным центром строки (соседние строки не задеваются).
pub fn detect_slot_icons(image: &RgbImage, rect: (i32, i32, i32, i32)) -> SlotMatch {
    let (w, h) = (image.width() as i32, image.height() as i32);
    if w < SLOT_ICON_W as i32 || h < SLOT_ICON_H as i32 {
        return SlotMatch::none();
    }
    let (rx0, rx1) = (rect.0.min(rect.2).max(0), rect.0.max(rect.2).min(w));
    let (ry0, ry1) = (rect.1.min(rect.3).max(0), rect.1.max(rect.3).min(h));
    if rx1 <= rx0 || ry1 <= ry0 {
        return SlotMatch::none();
    }
    let center_y = (ry0 + ry1) / 2;
    // Иконка высотой 14 px должна быть отцентрирована по строке текста:
    // перебираем y_top в пределах ±CENTER_TOLERANCE от идеального центра.
    let y_top_min = (center_y - (SLOT_ICON_H as i32) / 2 - CENTER_TOLERANCE).max(0);
    let y_top_max = (center_y - (SLOT_ICON_H as i32) / 2 + CENTER_TOLERANCE).min(h - SLOT_ICON_H as i32);
    let x_min = (rx0 - BAND_PAD).max(0);
    let x_max = (rx1 + BAND_PAD).min(w - SLOT_ICON_W as i32);
    if y_top_min > y_top_max || x_min > x_max {
        return SlotMatch::none();
    }
    let mut hits: Vec<(f32, i32, i32)> = Vec::new();
    for y in y_top_min..=y_top_max {
        // Центр иконки должен попасть в допуск относительно центра строки.
        let icon_center = y + (SLOT_ICON_H as i32) / 2;
        if (icon_center - center_y).abs() > CENTER_TOLERANCE {
            continue;
        }
        for x in x_min..=x_max {
            let score = ncc_at(image, x, y);
            if score >= SLOT_NCC_WEAK {
                hits.push((score, x, y));
            }
        }
    }
    if hits.is_empty() {
        return SlotMatch::none();
    }
    // Подавление немаксимумов: одно совпадение на иконку (окно 9×9 px; шаг
    // иконок 15 px, поэтому соседние иконки не подавляют друг друга).
    hits.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
    let mut accepted: Vec<(f32, i32, i32)> = Vec::new();
    for (score, x, y) in hits {
        if accepted.iter().all(|(_, ax, ay)| (x - *ax).abs() > 4 || (y - *ay).abs() > 4) {
            accepted.push((score, x, y));
        }
    }
    let strong: Vec<(f32, i32, i32)> = accepted.iter().copied().filter(|(s, _, _)| *s >= SLOT_NCC_STRONG).collect();
    if strong.is_empty() {
        // Слабые совпадения: иконка, возможно, есть, но уверенности нет.
        return SlotMatch { count: 0, uncertain: !accepted.is_empty() };
    }
    // Слабый хит, не покрытый сильной иконкой (после NMS он не ближе 4 px к
    // strong), — рядом есть ещё что-то похожее на слот: счёт неполный, отправляем
    // предмет в «Неизвестные» для ручного выбора слотов.
    if accepted.iter().any(|(s, _, _)| *s < SLOT_NCC_STRONG) {
        return SlotMatch { count: 0, uncertain: true };
    }
    // Группируем сильные совпадения по строкам (|dy| ≤ 3) и берём самую
    // многочисленную группу — это слоты одной строки.
    let mut best = 0usize;
    for (_, _, y0) in &strong {
        let count = strong.iter().filter(|(_, _, y)| (y - y0).abs() <= 3).count();
        if count > best {
            best = count;
        }
    }
    SlotMatch { count: (best as i64).min(MAX_SLOTS), uncertain: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> RgbImage {
        let path: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slots").join(name);
        let img = image::open(&path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display()));
        img.to_rgb8()
    }

    #[test]
    fn detects_one_slot_in_full_chat_screenshot() {
        let img = fixture("slots_chat_096dc818.png");
        // Строка «22:06:42 Получен предмет: [иконка] Боевой велингский термоблокатор»
        // (иконка x=247..257, y=234..247).
        let m = detect_slot_icons(&img, (5, 234, 560, 248));
        assert_eq!(m, SlotMatch { count: 1, uncertain: false });
        // Соседние бесслотовые строки не должны подхватывать чужую иконку.
        let above = detect_slot_icons(&img, (5, 219, 520, 232));
        assert_eq!(above, SlotMatch::none());
        let below = detect_slot_icons(&img, (5, 250, 520, 263));
        assert_eq!(below, SlotMatch::none());
    }

    #[test]
    fn detects_three_two_one_zero_on_crops() {
        let img3 = fixture("slots_chat_4eac5cfc.png");
        // «22:11:26 Получен предмет: [3 иконки] Видящий истину» (y=31..44).
        let m3 = detect_slot_icons(&img3, (5, 31, 400, 44));
        assert_eq!(m3, SlotMatch { count: 3, uncertain: false });
        // «22:11:27 Получен предмет: [1 иконка] Силовая пластина» (y=51..64).
        let m1 = detect_slot_icons(&img3, (5, 51, 400, 64));
        assert_eq!(m1, SlotMatch { count: 1, uncertain: false });
        // «22:11:19 Получен предмет: Мерцающий мох» — без иконок (y=10..23).
        let m0 = detect_slot_icons(&img3, (5, 10, 400, 23));
        assert_eq!(m0, SlotMatch::none());
    }

    #[test]
    fn blank_image_has_no_slots() {
        let img = RgbImage::from_pixel(200, 40, image::Rgb([8, 8, 8]));
        assert_eq!(detect_slot_icons(&img, (0, 10, 200, 24)), SlotMatch::none());
    }

    #[test]
    fn fixture_sizes_are_sane() {
        assert_eq!(fixture("slots_chat_4eac5cfc.png").dimensions(), (413, 72));
        assert_eq!(fixture("slots_chat_096dc818.png").dimensions(), (725, 349));
    }

    #[test]
    fn weak_match_marks_uncertain_even_beside_strong_icon() {
        let noisy_patch = |seed: u32| -> Vec<[u8; 3]> {
            let mut state = seed;
            SLOT_ICON_RGB
                .iter()
                .map(|px| {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    let n = ((state >> 16) % 19) as i32 - 9; // ±9 → NCC ~0.8
                    let ch = |v: u8| (v as i32 + n).clamp(0, 255) as u8;
                    [ch(px[0]), ch(px[1]), ch(px[2])]
                })
                .collect()
        };
        let draw = |img: &mut RgbImage, x: u32, y: u32, patch: &[[u8; 3]]| {
            for j in 0..SLOT_ICON_H {
                for i in 0..SLOT_ICON_W {
                    let px = patch[(j * SLOT_ICON_W + i) as usize];
                    img.put_pixel(x + i, y + j, image::Rgb(px));
                }
            }
        };
        let mut img = RgbImage::from_pixel(120, 40, image::Rgb([8, 8, 8]));
        draw(&mut img, 10, 12, &SLOT_ICON_RGB);
        draw(&mut img, 40, 12, &noisy_patch(7));
        // Шумная иконка: слабый матч → uncertain (в «Неизвестные»).
        assert_eq!(
            detect_slot_icons(&img, (35, 12, 100, 26)),
            SlotMatch { count: 0, uncertain: true },
            "слабый матч → uncertain"
        );
        // Сильная иконка + шумная рядом в одной полосе: счёт неполный → uncertain.
        assert_eq!(
            detect_slot_icons(&img, (5, 12, 100, 26)),
            SlotMatch { count: 0, uncertain: true },
            "weak рядом с strong → uncertain"
        );
        // Только сильная иконка — 1 слот, без uncertain.
        let mut clean = RgbImage::from_pixel(80, 40, image::Rgb([8, 8, 8]));
        draw(&mut clean, 20, 12, &SLOT_ICON_RGB);
        assert_eq!(detect_slot_icons(&clean, (10, 12, 70, 26)), SlotMatch { count: 1, uncertain: false });
    }
}
