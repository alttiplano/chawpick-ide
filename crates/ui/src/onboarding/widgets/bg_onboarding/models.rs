use std::f32::consts::TAU;
use std::time::Duration;

use eframe::egui::{
    Color32, ColorImage, Context, FontId, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Ui, Vec2, pos2,
    vec2,
};

use super::manta_panel::Rng;
use crate::components::window_frame;
use crate::theme::{self, Palette};

const ICONS: &[u8] = include_bytes!("../../../../../../assets/images/get-started/models.png");

// Entrance timings in seconds: model chips stagger in from the sides, then the mark leads the headline.
const MODEL_ENTRANCE_SECONDS: f32 = 0.46;
const MARK_START: f32 = 0.38;
const MARK_DURATION: f32 = 0.42;
const INTRO_END: f64 = 1.35;

// Brand, center on the design grid, relative scale, monochrome, entrance delay (s).
// Cell order in scripts/model-logos.py.
#[rustfmt::skip]
const MODELS: [(&str, f32, f32, f32, bool, f32); 12] = [
    ("Claude Code", 209.0, 189.0, 1.08, false, 0.04),
    ("OpenCode",    418.0, 108.0, 0.90, true,  0.28),
    ("Antigravity", 749.0, 117.0, 0.96, false, 0.33),
    ("Codex",       947.0, 190.0, 1.12, false, 0.09),
    ("Copilot",     135.0, 358.0, 0.95, true,  0.16),
    ("Cursor",     1051.0, 342.0, 1.03, true,  0.21),
    ("Grok",        240.0, 521.0, 1.02, true,  0.40),
    ("Kiro",        999.0, 515.0, 0.99, false, 0.45),
    ("DeepSeek",    407.0, 621.0, 1.04, false, 0.52),
    ("Kilo Code",   817.0, 610.0, 1.04, true,  0.57),
    ("Qwen",        608.0, 663.0, 0.92, false, 0.68),
    ("Kimi",        902.0, 439.0, 0.84, true,  0.63),
];

struct Drift {
    phase: f32,
    speed: f32,
}

pub struct Models {
    icons: Option<TextureHandle>,
    drift: [Drift; MODELS.len()],
    elapsed: f64,
    last_frame: Option<f64>,
    settled: bool,
}

impl Models {
    pub fn new(ctx: &Context) -> Self {
        let icons = eframe::icon_data::from_png_bytes(ICONS).ok().map(|sheet| {
            let image = ColorImage::from_rgba_unmultiplied([sheet.width as usize, sheet.height as usize], &sheet.rgba);
            ctx.load_texture("models", image, TextureOptions::LINEAR)
        });
        let mut rng = Rng::from_entropy();
        Self {
            icons,
            drift: std::array::from_fn(|_| Drift {
                phase: rng.unit() as f32 * TAU,
                speed: TAU / rng.range(7.4, 13.0) as f32,
            }),
            elapsed: 0.0,
            last_frame: None,
            settled: false,
        }
    }

    /// Paints the central mark and floating model chips, returning the intro clock (or `INFINITY` when settled).
    pub fn show(&mut self, ui: &Ui, frame: Rect, palette: &Palette, animate: bool) -> f32 {
        if !animate {
            self.last_frame = None;
            self.settled = true;
        }
        if !window_frame::is_visible(ui) || !ui.is_rect_visible(frame) {
            self.last_frame = None;
            return self.intro_time();
        }
        let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5);
        if animate {
            let now = ui.ctx().input(|i| i.time);
            if let Some(last) = self.last_frame.replace(now) {
                self.elapsed += (now - last).clamp(0.0, 0.12);
            }
            if scale >= 0.36 || (!self.settled && self.elapsed < INTRO_END) {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(theme::START_FLOAT_INTERVAL));
            } else {
                self.last_frame = None;
            }
        }
        let intro = self.intro_time();
        let painter = ui.painter_at(frame);
        if frame.height() >= 240.0 && frame.width() >= 360.0 {
            let mark_p = ease_out_cubic(((intro - MARK_START) / MARK_DURATION).clamp(0.0, 1.0));
            if mark_p > 0.001 {
                let rise = (1.0 - mark_p) * 8.0 * scale;
                let mark = frame.center() - vec2(0.0, (92.0 * scale).max(53.0) - rise);
                let side = (54.0 * scale).max(28.0) * (0.94 + 0.06 * mark_p);
                self.icon(&painter, 14, mark, side, palette.foreground.gamma_multiply(mark_p));
            }
        }
        if scale < 0.36 {
            return intro;
        }
        let t = self.elapsed as f32;
        let names = frame.width() >= 560.0 && frame.height() >= 325.0;
        for (i, &(name, x, y, size, mono, delay)) in MODELS.iter().enumerate() {
            let p = ease_out_cubic(((intro - delay) / MODEL_ENTRANCE_SECONDS).clamp(0.0, 1.0));
            if p <= 0.001 {
                continue;
            }
            let rest = frame.lerp_inside(vec2((x - 24.0) / 1152.0, (y - 32.0) / 704.0));
            let outward = rest - frame.center();
            let dir = if outward.length_sq() > 1.0 {
                outward.normalized()
            } else {
                vec2(0.0, 1.0)
            };
            let slide = dir * (38.0 * scale * (1.0 - p));
            let drift = &self.drift[i];
            let sway = vec2(
                (drift.phase * 1.37 + drift.speed * 0.73 * t).cos() * 2.5 * scale,
                (drift.phase + drift.speed * t).sin() * theme::START_FLOAT_HEIGHT * scale,
            );
            // Keep subpixel coordinates so slow float motion glides smoothly at 60 Hz without 1 px stepping.
            let center = rest + slide + sway * (p * p);
            let unit = (size * scale).max(0.74) * (0.90 + 0.10 * p);
            let tint = (if mono { palette.foreground } else { Color32::WHITE }).gamma_multiply(p);
            if !names {
                self.icon(&painter, i, center, 22.0 * unit, tint);
                continue;
            }
            let ink = palette.foreground.gamma_multiply(p);
            let text = painter.layout_no_wrap(
                name.to_owned(),
                FontId::proportional(theme::START_MODEL_SIZE * unit),
                ink,
            );
            let rect = Rect::from_center_size(center, vec2(text.size().x + 56.0 * unit, 42.0 * unit));
            brackets(&painter, rect, unit, palette, p);
            self.icon(
                &painter,
                i,
                rect.left_center() + vec2(24.0 * unit, 0.0),
                24.0 * unit,
                tint,
            );
            painter.galley(rect.left_center() + vec2(44.0 * unit, -text.size().y / 2.0), text, ink);
        }
        intro
    }

    fn intro_time(&self) -> f32 {
        if self.settled {
            f32::INFINITY
        } else {
            self.elapsed as f32
        }
    }

    fn icon(&self, painter: &Painter, index: usize, center: Pos2, side: f32, color: Color32) {
        if let Some(icons) = &self.icons {
            let cell = pos2((index % 4) as f32, (index / 4) as f32) * 0.25;
            let uv = Rect::from_min_size(cell, Vec2::splat(0.25));
            painter.image(icons.id(), Rect::from_center_size(center, Vec2::splat(side)), uv, color);
        }
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

fn brackets(painter: &Painter, rect: Rect, unit: f32, palette: &Palette, alpha: f32) {
    let fill = palette.background.lerp_to_gamma(palette.water, 0.35);
    painter.rect_filled(rect, 0.0, fill.gamma_multiply(0.94 * alpha));
    let stroke = Stroke::new(1.0, palette.accent.gamma_multiply(0.64 * alpha));
    for corner in [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ] {
        let delta = rect.center() - corner;
        let direction = vec2(delta.x.signum(), delta.y.signum()) * (9.0 * unit);
        painter.line_segment([corner, corner + vec2(direction.x, 0.0)], stroke);
        painter.line_segment([corner, corner + vec2(0.0, direction.y)], stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_and_app_cells_have_ink_and_transparent_margins() {
        let sheet = eframe::icon_data::from_png_bytes(ICONS).unwrap();
        assert_eq!((sheet.width, sheet.height), (256, 256));
        for index in (0..MODELS.len()).chain([14]) {
            let offset = index / 4 * 64 * 256 + index % 4 * 64;
            let alpha = |x: usize, y: usize| sheet.rgba[(offset + y * 256 + x) * 4 + 3];
            assert!((0..64).any(|y| (0..64).any(|x| alpha(x, y) > 128)), "cell {index}");
            assert!((0..64).all(|i| alpha(i, 0) == 0 && alpha(i, 63) == 0 && alpha(0, i) == 0 && alpha(63, i) == 0));
        }
    }
}
