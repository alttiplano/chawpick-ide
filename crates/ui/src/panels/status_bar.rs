//! Bottom bar: app name and version on the left; the account and the update button on the right.

use app_account::Session;
use app_i18n::{Language, Text};
use eframe::egui;

/// A click in the bar.
pub enum Clicked {
    CheckForUpdates,
    SignOut,
}

/// What the bar shows about the signed-in person.
struct Account<'a> {
    username: &'a str,
    profile_url: String,
    offline: bool,
}

/// Draws the bar. With a `session`, it also shows the @username, "View profile" and "Sign out",
/// and "Offline" while the website can't be reached.
pub fn show(ui: &mut egui::Ui, session: Option<&Session>, language: Language) -> Option<Clicked> {
    let account = session.map(|session| Account {
        username: session.username(),
        profile_url: session.profile_url(),
        offline: session.is_offline(),
    });
    draw(ui, account, language)
}

fn draw(ui: &mut egui::Ui, account: Option<Account<'_>>, language: Language) -> Option<Clicked> {
    ui.horizontal_centered(|ui| {
        ui.label(format!("{} {}", app_brand::DISPLAY_NAME, app_brand::VERSION));

        // Right to left: the first widget added sits at the far right.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut clicked = None;
            if ui.small_button(language.text(Text::CheckForUpdates)).clicked() {
                clicked = Some(Clicked::CheckForUpdates);
            }
            if let Some(account) = account {
                ui.separator();
                if ui.small_button(language.text(Text::SignOut)).clicked() {
                    clicked = Some(Clicked::SignOut);
                }
                ui.hyperlink_to(language.text(Text::ViewProfile), account.profile_url);

                // What's left up to the app's name goes to "Offline" first, then to the username,
                // which ends in "…" when it doesn't fit. Its tooltip and the screen reader get it whole.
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

/// How wide `text` is in the bar's font, on one line.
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

    /// Sixteen characters, as long as a username gets.
    const LONGEST_USERNAME: &str = "abcdefghijklmnop";

    /// The bar in a window `width` points wide, signed in as `username`, offline.
    fn bar(language: Language, width: f32, username: &str) -> Vec<Widget> {
        let window = Window::new(vec2(width, 400.0), 1.0, 1.0);
        window.frame(Vec::new(), |ui| {
            egui::Panel::bottom("status_bar").exact_size(26.0).show(ui, |ui| {
                let account = Account {
                    username,
                    profile_url: String::new(),
                    offline: true,
                };
                draw(ui, Some(account), language);
            });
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
