use super::Clicked;
use app_i18n::{Language, Text};
use eframe::egui;

const LOGO: &str = include_str!("../../../../../assets/icons/chawpick.svg");

#[derive(Default)]
pub(super) struct StatusBar {
    logo: Option<egui::TextureHandle>,
    logo_pixels: u32,
}

impl StatusBar {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        offline: bool,
        language: Language,
        updates: bool,
    ) -> Option<Clicked> {
        egui::Panel::bottom("status_bar")
            .exact_size(26.0)
            .show(ui, |ui| {
                let width = self.paint_logo(ui);
                items(ui, offline, language, updates, width)
            })
            .inner
    }

    fn paint_logo(&mut self, ui: &egui::Ui) -> f32 {
        let bar = ui.max_rect() + egui::Frame::side_top_panel(ui.style()).inner_margin;
        let square = egui::Rect::from_min_size(bar.min, egui::Vec2::splat(bar.height()));
        let blue = match ui.ctx().theme() {
            egui::Theme::Dark => egui::Color32::from_rgb(0, 108, 184),
            egui::Theme::Light => egui::Color32::from_rgb(0, 95, 163),
        };
        ui.painter().rect_filled(square, 0.0, blue);
        let rect = square.shrink(3.0);
        let pixels = (rect.width() * ui.pixels_per_point()).round() as u32;
        if self.logo_pixels != pixels {
            self.logo_pixels = pixels;
            self.logo = super::svg::render(LOGO, pixels as f32 / 100.0).map(|image| {
                ui.ctx()
                    .load_texture("status_logo", image, egui::TextureOptions::LINEAR)
            });
        }
        if let Some(logo) = &self.logo {
            ui.painter().image(
                logo.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        }
        square.width()
    }
}

fn items(ui: &mut egui::Ui, offline: bool, language: Language, updates: bool, logo_width: f32) -> Option<Clicked> {
    ui.horizontal_centered(|ui| {
        ui.add_space(logo_width);
        static VERSION: std::sync::LazyLock<String> =
            std::sync::LazyLock::new(|| format!("{} {}", app_brand::DISPLAY_NAME, app_brand::VERSION));
        ui.label(VERSION.as_str());

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut clicked = None;
            if updates && ui.small_button(language.text(Text::CheckForUpdates)).clicked() {
                clicked = Some(Clicked::CheckForUpdates);
            }
            if offline {
                ui.add(egui::Label::new(egui::RichText::new(language.text(Text::Offline)).weak()).truncate())
                    .on_hover_text(language.text(Text::OfflineDetail));
            }
            clicked
        })
        .inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};

    #[test]
    fn logo_stays_centered_in_the_bottom_left_square() {
        let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
            window.resize(size * scale, scale, 1.);
            for theme in [egui::Theme::Dark, egui::Theme::Light] {
                window.set_theme(theme);
                let output = window.run(vec![], |ui| {
                    bar.show(ui, false, Language::English, true);
                });
                let id = bar.logo.as_ref().unwrap().id();
                let logo = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.calc_bounds()),
                        _ => None,
                    })
                    .unwrap();
                let square = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Rect(r) if r.rect.width() == r.rect.height() && r.rect.contains_rect(logo) => {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(square.left_bottom(), window.screen().left_bottom());
                assert_eq!(square.center(), logo.center());
            }
        }
    }

    #[test]
    fn offline_and_update_fit_without_account_actions() {
        for language in Language::ALL {
            let widgets = Window::new(crate::MIN_SIZE, 1., 1.).frame(vec![], |ui| {
                StatusBar::default().show(ui, true, language, true);
            });
            let offline = find(&widgets, language.text(Text::Offline)).rect;
            let check = find(&widgets, language.text(Text::CheckForUpdates)).rect;
            assert!(offline.right() <= check.left() && check.right() <= crate::MIN_SIZE.x);
            for action in [Text::ViewProfile, Text::SignOut] {
                assert!(!widgets.iter().any(|w| w.text == language.text(action)));
            }
        }
    }
}
