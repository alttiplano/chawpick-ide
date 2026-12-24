use super::style;
use app_design::{
    motion::{MotionPreference, ease_out_cubic},
    theme::{Accent, Palette},
};
use eframe::egui::{self, Rect, Sense, Ui, Vec2, vec2};

#[derive(Default)]
pub(super) struct Artwork {
    started: Option<f64>,
    logo: Option<egui::TextureHandle>,
}

impl Artwork {
    pub(super) fn show(&mut self, ui: &mut Ui, motion: MotionPreference) {
        // Some compositors include native decorations in the requested height.
        let height = (ui.available_height() - 192.).clamp(style::LOGO, style::ART_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let now = ui.input(|i| i.time);
        let elapsed = now - *self.started.get_or_insert(now);
        let progress = if motion == MotionPreference::Normal
            && app_window::frame::is_visible(ui)
            && elapsed < style::REVEAL_SECONDS
        {
            ui.ctx().request_repaint();
            ease_out_cubic((elapsed / style::REVEAL_SECONDS) as f32)
        } else {
            1.
        };
        contours(ui, rect, progress);
        let logo = self.logo.get_or_insert_with(|| {
            let image = crate::ide::svg::render(app_assets::icon!("chawpick.svg"), 1.8).expect("bundled Chawpick logo");
            ui.ctx().load_texture("about_logo", image, egui::TextureOptions::LINEAR)
        });
        ui.painter().image(
            logo.id(),
            Rect::from_center_size(rect.center(), Vec2::splat(style::LOGO)),
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Palette::of(ui.ctx()).foreground,
        );
    }
}

fn contours(ui: &Ui, rect: Rect, progress: f32) {
    let accent = Accent::of(ui.ctx());
    let palette = Palette::of(ui.ctx());
    let center = rect.center();
    for line in -7..=7 {
        let y = line as f32 / 7.;
        let strength = 1. - y.abs();
        let tint = palette.muted.lerp_to_gamma(accent, 0.85 * strength);
        for side in [-1., 1.] {
            let points = (0..=48)
                .map(|i| {
                    let t = i as f32 / 48.;
                    let x = egui::lerp((38. - 12. * y.abs())..=(rect.width() * 0.5), t);
                    let wave = (t * 9. + y + side * 0.45).sin() * (1. - t).powi(2);
                    center
                        + vec2(
                            x * side,
                            y * (rect.height() * 0.36) - wave * (4. + strength * 9.) * progress,
                        )
                })
                .collect();
            ui.painter().add(egui::Shape::line(
                points,
                (1., tint.gamma_multiply(0.12 + 0.58 * strength * progress)),
            ));
        }
    }
}
