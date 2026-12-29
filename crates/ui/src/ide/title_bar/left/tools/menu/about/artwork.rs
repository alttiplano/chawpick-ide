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
        waves(ui, rect, progress);
        let logo = self.logo.get_or_insert_with(|| {
            let image =
                crate::ide::svg::render(app_assets::logo!("chawpick/mark.svg"), 1.8).expect("bundled Chawpick logo");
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

fn waves(ui: &Ui, rect: Rect, progress: f32) {
    let center = rect.center();
    let gap = style::LOGO * 0.5 + 4.;
    let span = rect.width() * 0.5 - gap - 7.;
    if span <= 0. {
        return;
    }

    let accent = Accent::of(ui.ctx());
    // Reserve room for the moving crest and a clear edge on both sides.
    let outer_spread = rect.height() * 0.5 - 10.;
    let phase = (1. - progress) * 3.8;
    for row in -3..=3 {
        let depth = row as f32 / 3.;
        let stroke = egui::epaint::PathStroke::new_uv(0.8, move |_, pos| {
            let t = (((pos.x - center.x).abs() - gap) / span).clamp(0., 1.);
            let fade = (0.25 + t * 4.).min(1.) * (1. - t) * (1. - 0.42 * t);
            accent.gamma_multiply((0.78 - 0.24 * depth.abs()) * fade)
        });
        let mut left = Vec::with_capacity(49);
        let mut right = Vec::with_capacity(49);
        for column in 0..=48 {
            let t = column as f32 / 48.;
            let x = gap + span * t;
            // Fan out from the logo, then settle into parallel contours.
            let spread = egui::lerp(outer_spread..=9.5, (1. - t).powi(6));
            let angle = t * 8. - 0.2 + phase + depth * 0.28;
            let y = depth * spread - angle.sin() * (10. - 6. * t);
            left.push(center + vec2(-x, y));
            right.push(center + vec2(x, y));
        }
        ui.painter().add(egui::Shape::line(left, stroke.clone()));
        ui.painter().add(egui::Shape::line(right, stroke));
    }
}

#[test]
fn waves_stay_mirrored_and_clear_of_the_logo_during_reveal() {
    let window = crate::test_support::Window::new(crate::MIN_SIZE, 1., 1.);
    for height in [style::LOGO, style::ART_HEIGHT] {
        let rect = Rect::from_center_size(window.screen().center(), vec2(style::SIZE.x, height));
        let inner = rect.shrink(2.);
        for step in 0..=20 {
            let progress = step as f32 / 20.;
            let output = window.run(vec![], |ui| waves(ui, rect, progress));
            let paths: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Path(path) => Some(&path.points),
                    _ => None,
                })
                .collect();
            assert_eq!(paths.len(), 14);
            let extent = paths
                .iter()
                .flat_map(|path| path.iter())
                .map(|point| (point.y - rect.center().y).abs())
                .fold(0_f32, f32::max);
            assert!(extent > height * 0.5 - 7.);
            for pair in paths.as_chunks::<2>().0 {
                for (left, right) in pair[0].iter().zip(pair[1]) {
                    assert!(inner.contains(*left) && inner.contains(*right));
                    assert!(left.x < rect.center().x - style::LOGO * 0.5);
                    assert!((left.x + right.x - 2. * rect.center().x).abs() < 0.01);
                    assert_eq!(left.y, right.y);
                }
            }
        }
    }
}
