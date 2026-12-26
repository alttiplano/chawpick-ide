mod radar_pin;
mod surface;

use super::{Clicked, radar::RadarView};
use app_i18n::{Language, Text};
use eframe::egui;

const LOGO: &str = app_assets::icon!("chawpick.svg");

#[derive(Default)]
pub(super) struct StatusBar {
    logo: Option<egui::TextureHandle>,
    logo_pixels: u32,
    pins: radar_pin::Pins,
}

impl StatusBar {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        offline: bool,
        language: Language,
        radar: Option<RadarView<'_>>,
    ) -> Option<Clicked> {
        egui::Panel::bottom("status_bar")
            .exact_size(26.0)
            .show_separator_line(false)
            .show(ui, |ui| {
                let bar = ui.max_rect() + egui::Frame::side_top_panel(ui.style()).inner_margin;
                surface::shadow(ui, bar);
                self.paint_logo(ui, bar);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if offline {
                        ui.add(egui::Label::new(egui::RichText::new(language.text(Text::Offline)).weak()).truncate())
                            .on_hover_text(language.text(Text::OfflineDetail));
                    }
                    let Some(view) = radar else {
                        self.pins = radar_pin::Pins::default();
                        return None;
                    };
                    let metric = self.pins.show(ui, language, view)?;
                    let mut next = view.preferences.clone();
                    next.pinned.remove(&metric);
                    Some(Clicked::SetRadar(next))
                })
                .inner
            })
            .inner
    }

    fn paint_logo(&mut self, ui: &egui::Ui, bar: egui::Rect) {
        let square = egui::Rect::from_min_size(bar.min, egui::Vec2::splat(bar.height()));
        let accent = app_design::theme::Accent::of(ui.ctx());
        ui.painter().rect_filled(square, 0.0, accent);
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};

    #[test]
    fn logo_stays_white_and_centered_on_the_selected_accent() {
        use app_design::theme::Accent;
        let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
            window.resize(size * scale, scale, 1.);
            for theme in [egui::Theme::Dark, egui::Theme::Light] {
                window.set_theme(theme);
                let output = window.run(vec![], |ui| {
                    Accent::Green.apply(ui.ctx());
                    bar.show(ui, false, Language::English, None);
                });
                assert!(
                    !output
                        .widgets
                        .iter()
                        .any(|w| w.text == Language::English.text(Text::Wheel))
                );
                let id = bar.logo.as_ref().unwrap().id();
                let logo = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Mesh(mesh) if mesh.texture_id == id => {
                            assert!(mesh.vertices.iter().all(|v| v.color == egui::Color32::WHITE));
                            Some(mesh.calc_bounds())
                        }
                        _ => None,
                    })
                    .unwrap();
                let square = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Rect(r) if r.rect.width() == r.rect.height() && r.rect.contains_rect(logo) => {
                            assert_eq!(r.fill, Accent::Green.color(theme));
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
    fn shadow_fades_up_from_the_status_bar() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        for (theme, alpha) in [(egui::Theme::Dark, 82), (egui::Theme::Light, 26)] {
            window.set_theme(theme);
            let output = window.run(vec![], |ui| {
                bar.show(ui, false, Language::English, None);
            });
            let screen = window.screen();
            let edge = screen.bottom() - 26.;
            let bounds = egui::Rect::from_x_y_ranges(screen.x_range(), edge - 8. ..=edge);
            assert!(output.shapes.iter().any(|item| {
                let egui::Shape::Mesh(mesh) = &item.shape else {
                    return false;
                };
                mesh.calc_bounds() == bounds
                    && item.clip_rect.contains_rect(bounds)
                    && mesh
                        .vertices
                        .iter()
                        .all(|v| v.color == egui::Color32::from_black_alpha(if v.pos.y == edge { alpha } else { 0 }))
            }));
        }
    }

    #[test]
    fn offline_status_has_no_menu_actions() {
        for language in Language::ALL {
            let widgets = Window::new(crate::MIN_SIZE, 1., 1.).frame(vec![], |ui| {
                StatusBar::default().show(ui, true, language, None);
            });
            let offline = find(&widgets, language.text(Text::Offline)).rect;
            assert!(offline.left() > crate::MIN_SIZE.x / 2. && offline.right() <= crate::MIN_SIZE.x);
            assert!(!widgets.iter().any(|item| item.text.contains(app_brand::DISPLAY_NAME)));
            for action in [Text::Wheel, Text::CheckForUpdates, Text::ViewProfile, Text::SignOut] {
                assert!(!widgets.iter().any(|w| w.text == language.text(action)));
            }
        }
    }
}
