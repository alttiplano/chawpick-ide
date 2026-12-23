pub(crate) mod frame;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(any(not(target_os = "linux"), test))]
mod reduced_motion;
mod state;

use eframe::egui;

pub use frame::NATIVE_TITLE_BAR;
pub(crate) use state::WindowState;
pub use state::{INITIAL_SIZE, MIN_SIZE};

#[cfg(target_os = "linux")]
pub(crate) use portal::SystemAppearance;
#[cfg(not(target_os = "linux"))]
pub(crate) use reduced_motion::SystemAppearance;

pub(crate) fn theme_preference(choice: app_preferences::ThemeChoice) -> egui::ThemePreference {
    use app_preferences::ThemeChoice;
    match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
        ThemeChoice::Light => egui::ThemePreference::Light,
    }
}
