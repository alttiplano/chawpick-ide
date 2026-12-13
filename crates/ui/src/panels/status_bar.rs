//! Bottom bar: app name and version on the left; the account and the update button on the right.

use app_account::Session;
use app_i18n::{Language, Text};
use eframe::egui;

/// A click in the bar.
pub enum Clicked {
    CheckForUpdates,
    SignOut,
}

/// Draws the bar. With a `session`, it also shows the @username, "View profile" and "Sign out",
/// and "Offline" while the website can't be reached.
pub fn show(ui: &mut egui::Ui, session: Option<&Session>, language: Language) -> Option<Clicked> {
    ui.horizontal_centered(|ui| {
        ui.label(format!("{} {}", app_brand::DISPLAY_NAME, app_brand::VERSION));

        // Right to left: the first widget added sits at the far right.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut clicked = None;
            if ui.small_button(language.text(Text::CheckForUpdates)).clicked() {
                clicked = Some(Clicked::CheckForUpdates);
            }
            if let Some(session) = session {
                ui.separator();
                if ui.small_button(language.text(Text::SignOut)).clicked() {
                    clicked = Some(Clicked::SignOut);
                }
                ui.hyperlink_to(language.text(Text::ViewProfile), session.profile_url());
                ui.label(format!("@{}", session.username()));
                if session.is_offline() {
                    ui.weak(language.text(Text::Offline))
                        .on_hover_text(language.text(Text::OfflineDetail));
                }
            }
            clicked
        })
        .inner
    })
    .inner
}
