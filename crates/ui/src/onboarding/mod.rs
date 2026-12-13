//! The first-run screens. They come before signing in and fill the whole window: the status bar
//! belongs to the editor.

mod layout;
mod screens;

use app_i18n::Language;
use eframe::egui;

use crate::theme::Palette;

/// Draws the current screen over all of `ui`. Returns whether the person finished the onboarding.
pub fn show(ui: &mut egui::Ui, language: Language) -> bool {
    let palette = Palette::of(ui.ctx());
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(palette.background))
        .show(ui, |ui| {
            layout::split(ui, palette, |ui| screens::language::show(ui, palette, language))
        })
        .inner
}
