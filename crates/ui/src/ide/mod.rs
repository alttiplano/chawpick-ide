mod panels;
mod status_bar;
mod svg;
mod title_bar;
mod workspace;

use app_account::Session;
use app_design::motion::MotionPreference;
use app_design::theme::{self, Palette};
use app_i18n::{Language, Text};
use eframe::egui;

use app_window::frame;
pub(super) use status_bar::Clicked;
pub(super) use title_bar::Updates;

#[derive(Default)]
pub(super) struct Ide {
    wordmark: title_bar::Wordmark,
    avatar: title_bar::Avatar,
    status_bar: status_bar::StatusBar,
    panels: panels::Panels,
}

impl Ide {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        session: Option<&Session>,
        mut updates: Option<&mut Updates>,
        language: Language,
        motion: MotionPreference,
    ) -> Option<Clicked> {
        ui.visuals_mut().panel_fill = Palette::of(ui.ctx()).background;
        let center = ui.max_rect().center().x;
        let actions = |ui: &mut egui::Ui| {
            if let Some(session) = session {
                self.avatar.show(ui, session);
            }
            if let Some(updates) = &mut updates {
                updates.title(ui, language, motion);
            }
            self.wordmark.show(ui, center);
        };
        if frame::NATIVE_TITLE_BAR {
            egui::Panel::top("update_action")
                .exact_size(theme::WINDOW_BAR_HEIGHT)
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions)
                });
        } else {
            frame::main_bar(ui, language, actions);
        }
        self.wordmark
            .overlay(ui, motion, updates.as_deref().is_some_and(Updates::is_open));

        let clicked = self.status_bar.show(ui, session, language, updates.is_some());
        if let Some(session) = session
            && !matches!(clicked, Some(Clicked::SignOut))
        {
            if !session.is_saved() {
                egui::Panel::top("temporary_session").show(ui, |ui| {
                    ui.label(language.text(Text::SessionNotSaved));
                });
            }
            self.show_workspace(ui);
        }
        clicked
    }

    fn show_workspace(&mut self, ui: &mut egui::Ui) {
        // Edge panels reserve space before the workspace takes the remaining area.
        let selected = self.panels.show(ui);
        workspace::show(ui, selected);
    }
}

#[cfg(test)]
mod tests;
