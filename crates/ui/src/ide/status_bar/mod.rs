use app_account::Session;
use app_i18n::{Language, Text};
use eframe::egui;

pub(crate) enum Clicked {
    CheckForUpdates,
    SignOut,
}

struct Account<'a> {
    username: &'a str,
    profile_url: &'a str,
    offline: bool,
}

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
        session: Option<&Session>,
        language: Language,
        updates: bool,
    ) -> Option<Clicked> {
        let account = session.map(|session| Account {
            username: session.username(),
            profile_url: session.profile_url(),
            offline: session.is_offline(),
        });
        self.draw(ui, account, language, updates)
    }

    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        account: Option<Account<'_>>,
        language: Language,
        updates: bool,
    ) -> Option<Clicked> {
        egui::Panel::bottom("status_bar")
            .exact_size(26.0)
            .show(ui, |ui| {
                let width = self.paint_logo(ui);
                items(ui, account, language, updates, width)
            })
            .inner
    }

    fn paint_logo(&mut self, ui: &egui::Ui) -> f32 {
        let bar = ui.max_rect() + egui::Frame::side_top_panel(ui.style()).inner_margin;
        let square = egui::Rect::from_min_size(bar.min, egui::Vec2::splat(bar.height()));
        let blue = match ui.ctx().theme() {
            egui::Theme::Dark => egui::Color32::from_rgb(0, 150, 255),
            egui::Theme::Light => egui::Color32::from_rgb(0, 112, 204),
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

fn items(
    ui: &mut egui::Ui,
    account: Option<Account<'_>>,
    language: Language,
    updates: bool,
    logo_width: f32,
) -> Option<Clicked> {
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
            if let Some(account) = account {
                ui.separator();
                if ui.small_button(language.text(Text::SignOut)).clicked() {
                    clicked = Some(Clicked::SignOut);
                }
                ui.hyperlink_to(language.text(Text::ViewProfile), account.profile_url);

                // Reserve space for Offline first. Only the visible username may be truncated.
                let offline = account.offline.then(|| language.text(Text::Offline));
                let reserved = offline.map_or(0.0, |text| text_width(ui, text) + ui.spacing().item_spacing.x);
                let room = ui.available_width() - reserved;
                if room > 0.0 {
                    ui.allocate_ui(egui::vec2(room, ui.available_height()), |ui| {
                        ui.add(egui::Label::new(format!("@{}", account.username)).truncate());
                    });
                }
                if let Some(text) = offline {
                    ui.add(egui::Label::new(egui::RichText::new(text).weak()).truncate())
                        .on_hover_text(language.text(Text::OfflineDetail));
                }
            }
            clicked
        })
        .inner
    })
    .inner
}

fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    egui::WidgetText::from(text)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Widget, Window, find};
    use eframe::egui::{accesskit, vec2};

    // Maximum username length.
    const LONGEST_USERNAME: &str = "abcdefghijklmnop";

    fn bar(language: Language, width: f32, username: &str) -> Vec<Widget> {
        let window = Window::new(vec2(width, 400.0), 1.0, 1.0);
        window.frame(Vec::new(), |ui| {
            let account = Account {
                username,
                profile_url: "",
                offline: true,
            };
            StatusBar::default().draw(ui, Some(account), language, true);
        })
    }

    /// The bar's widgets from left to right, without the text runs inside labels.
    fn in_order(widgets: Vec<Widget>) -> Vec<Widget> {
        let mut widgets: Vec<_> = widgets
            .into_iter()
            .filter(|widget| widget.role != accesskit::Role::TextRun)
            .collect();
        widgets.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
        widgets
    }

    #[test]
    fn logo_stays_centered_in_the_bottom_left_square() {
        let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
            window.resize(size * scale, scale, 1.);
            for theme in [egui::Theme::Dark, egui::Theme::Light] {
                window.set_theme(theme);
                let output = window.run(vec![], |ui| {
                    bar.show(ui, None, Language::English, true);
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
    fn nothing_overlaps_in_the_smallest_window() {
        for language in Language::ALL {
            let widgets = in_order(bar(language, 640.0, LONGEST_USERNAME));
            assert_eq!(widgets.len(), 6, "{language:?}: {widgets:#?}");
            for pair in widgets.windows(2) {
                assert!(
                    pair[0].rect.right() <= pair[1].rect.left(),
                    "{language:?}: {:?} overlaps {:?}",
                    pair[0],
                    pair[1]
                );
            }
            assert!(widgets.iter().all(|widget| widget.rect.right() <= 640.0));
        }
    }

    #[test]
    fn a_cut_username_stays_whole_for_the_screen_reader() {
        let username = format!("@{LONGEST_USERNAME}");
        let narrow = find(&bar(Language::Spanish, 640.0, LONGEST_USERNAME), &username).rect;
        let wide = find(&bar(Language::Spanish, 1200.0, LONGEST_USERNAME), &username).rect;
        assert!(narrow.width() < wide.width(), "{narrow:?} is not cut short: {wide:?}");
    }
}
