use std::sync::LazyLock;

use app_preferences::ThemeChoice;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Painter, Rect, Shape, Stroke, Vec2, pos2, vec2};

pub(super) const SWATCH_WIDTH: f32 = 132.0;
pub(super) const SWATCH_ASPECT: f32 = 1.4;
pub(super) const SWATCH_RADIUS: f32 = 9.0;
const NIGHT_SKY: Color32 = Color32::from_rgb(0x22, 0x28, 0x32);
const NIGHT_INK: Color32 = Color32::from_rgb(0xd3, 0xde, 0xed);
const DAY_SKY: Color32 = Color32::from_rgb(0xe9, 0xe7, 0xdf);
const DAY_INK: Color32 = Color32::from_rgb(0x4e, 0x5a, 0x6e);

const SWATCH_CODE_SIZE: f32 = 12.0;

struct Syntax {
    background: Color32,
    text: Color32,
    keyword: Color32,
    function: Color32,
    number: Color32,
    macro_name: Color32,
}

// Lynx NVIM and Light, limited to the tokens used in the appearance preview.
const NIGHT_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0x0f, 0x10, 0x12),
    text: Color32::from_rgb(0xed, 0xee, 0xf0),
    keyword: Color32::from_rgb(0xde, 0x51, 0xa8),
    function: Color32::from_rgb(0x3b, 0x9e, 0xff),
    number: Color32::from_rgb(0xf5, 0xa6, 0x23),
    macro_name: Color32::from_rgb(0xb3, 0x6f, 0xe0),
};
const DAY_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0xf4, 0xf4, 0xf4),
    text: Color32::from_rgb(0x2d, 0x2d, 0x2d),
    keyword: Color32::from_rgb(0x7c, 0x3a, 0xed),
    function: Color32::from_rgb(0x25, 0x63, 0xeb),
    number: Color32::from_rgb(0x04, 0x64, 0x4f),
    macro_name: Color32::from_rgb(0x7c, 0x3a, 0xed),
};

// Normalized coordinates shared by all four skies, independent of DPI and window size.
static WAVES: LazyLock<[[Vec2; 33]; 7]> = LazyLock::new(|| {
    std::array::from_fn(|row| {
        let t = row as f32 / 6.0;
        std::array::from_fn(|i| {
            let x = i as f32 / 32.0;
            let wave = (x * 7.0 + t * 2.0).sin() * 0.046 + (x * 13.0 - t * 1.5).sin() * 0.021;
            vec2(x, 0.625 + t * 0.30 + wave * (1.0 - t * 0.65))
        })
    })
});

pub(super) fn paint(painter: &Painter, rect: Rect, choice: ThemeChoice, reveal: f32) {
    let split = choice == ThemeChoice::System;
    let center = rect.center().x;
    let radius = SWATCH_RADIUS.min(rect.height() * 0.13);
    for night in [false, true] {
        if !split && night != (choice == ThemeChoice::Dark) {
            continue;
        }
        let (sky, ink) = if night {
            (NIGHT_SKY, NIGHT_INK)
        } else {
            (DAY_SKY, DAY_INK)
        };
        let syntax = if night { &NIGHT_CODE } else { &DAY_CODE };
        let sky = sky.lerp_to_gamma(syntax.background, reveal);
        let half = if !split {
            rect
        } else if night {
            rect.with_min_x(center)
        } else {
            rect.with_max_x(center)
        };
        let painter = painter.with_clip_rect(half.intersect(painter.clip_rect()));
        painter.rect_filled(rect, radius, sky);

        let unit = rect.height();
        let at = pos2(half.center().x, rect.top() + unit * 0.335).lerp(rect.lerp_inside(vec2(0.855, 0.68)), reveal);
        let r = unit * (0.115 - reveal * 0.062);
        painter.circle_filled(at, r, ink);
        if night {
            painter.circle_filled(at + vec2(0.44, -0.32) * r, r * 0.89, sky);
            for (x, y, size) in [
                (0.14, 0.36, 0.7),
                (0.28, 0.16, 1.0),
                (0.73, 0.47, 0.8),
                (0.85, 0.23, 1.1),
            ] {
                painter.circle_filled(half.lerp_inside(vec2(x, y)), size, ink.gamma_multiply(1.0 - reveal));
            }
        } else {
            for i in 0..8 {
                let ray = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * r;
                painter.line_segment([at + ray * 1.32, at + ray * 1.7], Stroke::new(1.2, ink));
            }
        }

        // Both halves share the same horizon, so the lines meet at the system preview's seam.
        for (row, wave) in WAVES.iter().enumerate() {
            let t = row as f32 / 6.0;
            let points = wave
                .iter()
                .map(|&point| {
                    let y = point.y + (0.62 * (1.0 - point.y) - 0.02) * reveal;
                    rect.lerp_inside(vec2(point.x, y))
                })
                .collect();
            painter.add(Shape::line(
                points,
                Stroke::new(1.0, ink.gamma_multiply((0.75 - t * 0.55) * (1.0 - reveal * 0.42))),
            ));
        }
        if reveal > 0.0 {
            paint_code(&painter, rect, syntax, reveal);
        }
    }
}

fn paint_code(painter: &Painter, rect: Rect, syntax: &Syntax, reveal: f32) {
    let scale = (rect.width() / SWATCH_WIDTH).min(rect.height() * SWATCH_ASPECT / SWATCH_WIDTH);
    let font = FontId::monospace(SWATCH_CODE_SIZE * scale);
    let gutter = syntax.text.gamma_multiply(0.44);
    let mut job = LayoutJob::default();
    for (text, color) in [
        ("1  ", gutter),
        ("fn ", syntax.keyword),
        ("main", syntax.function),
        ("() {\n", syntax.text),
        ("2  ", gutter),
        ("  let ", syntax.keyword),
        ("n = ", syntax.text),
        ("7", syntax.number),
        (";\n", syntax.text),
        ("3  ", gutter),
        ("  dbg!", syntax.macro_name),
        ("(n);\n", syntax.text),
        ("4  ", gutter),
        ("}", syntax.text),
    ] {
        job.append(text, 0.0, TextFormat::simple(font.clone(), color));
    }
    let galley = painter.layout_job(job);
    let origin = rect.lerp_inside(vec2(0.072, 0.41 + 0.29 * (1.0 - reveal))) - vec2(0.0, galley.size().y / 2.0);
    let mut code = painter.clone();
    code.multiply_opacity(((reveal - 0.5) / 0.5).max(0.0));
    code.galley(origin, galley, syntax.text);
}
