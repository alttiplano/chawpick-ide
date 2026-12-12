//! Bottom bar: app name and version on the left; the account and the update button on the right.

use app_account::Session;
use eframe::egui;

/// A click in the bar.
pub enum Clicked {
    CheckForUpdates,
    SignOut,
}

/// Draws the bar. With a `session`, it also shows the @username, "View profile" and "Sign out",
/// and "Offline" while the website can't be reached.
pub fn show(ui: &mut egui::Ui, session: Option<&Session>) -> Option<Clicked> {
    ui.horizontal_centered(|ui| {
        ui.label(format!("{} {}", app_brand::DISPLAY_NAME, app_brand::VERSION));

        // Right to left: the first widget added sits at the far right.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut clicked = None;
            if ui.small_button("Check for updates").clicked() {
                clicked = Some(Clicked::CheckForUpdates);
            }
            if let Some(session) = session {
                ui.separator();
                if ui.small_button("Sign out").clicked() {
                    clicked = Some(Clicked::SignOut);
                }
                ui.hyperlink_to("View profile", session.profile_url());
                ui.label(format!("@{}", session.username()));
                if session.is_offline() {
                    ui.weak("Offline").on_hover_text(
                        "Couldn't reach the website. Your session is kept and retried in the background.",
                    );
                }
            }
            clicked
        })
        .inner
    })
    .inner
}
