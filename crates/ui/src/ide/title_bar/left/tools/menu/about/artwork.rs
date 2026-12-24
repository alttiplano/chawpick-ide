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
        dot_wave(ui, rect, progress);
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

fn dot_wave(ui: &Ui, rect: Rect, progress: f32) {
    let accent = Accent::of(ui.ctx());
    let center = rect.center();
    let phase = (1. - progress) * 3.8;
    for row in -7..=7 {
        let depth = row as f32 / 7.;
        let weight = (1. - depth.abs()).powi(2);
        for column in 0..=36 {
            let t = column as f32 / 36.;
            let envelope = (1. - t).powi(2);
            let angle = t * 10. - 0.42 + depth * 1.35 + phase;
            let x = egui::lerp(32. ..=(rect.width() * 0.5 - 7.), t);
            let y = depth * 29. - angle.sin() * envelope * 20.;
            let fade = (t * 9.).min(1.) * (1. - 0.45 * t);
            let color = accent.gamma_multiply((0.16 + weight * 0.84) * fade);
            let radius = 0.5 + weight * 0.55;
            for side in [-1., 1.] {
                ui.painter().circle_filled(center + vec2(x * side, y), radius, color);
            }
        }
    }
}
