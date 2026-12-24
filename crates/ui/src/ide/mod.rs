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
pub(super) use title_bar::Updates;

pub(super) enum Clicked {
    CheckForUpdates,
    SignOut,
}

#[derive(Default)]
pub(super) struct Ide {
    wordmark: title_bar::Wordmark,
    avatar: title_bar::Avatar,
    layout: title_bar::LayoutIcons,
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
        let mut trigger = None;
        let mut actions = |ui: &mut egui::Ui| {
            if let Some(session) = session {
                let response = self.avatar.show(ui, session);
                if response.clicked()
                    && let Some(updates) = &mut updates
                    && updates.is_open()
                {
                    updates.dismiss();
                }
                trigger = Some(response);
                title_bar::separator(ui, ui.spacing().item_spacing.x);
                self.layout.show(ui);
            }
            if let Some(updates) = &mut updates {
                if session.is_some() && updates.has_title_action() {
                    title_bar::separator(ui, 0.);
                }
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
            frame::main_bar(ui, language, |ui| {
                title_bar::separator(ui, theme::BUTTON_GAP);
                actions(ui);
            });
        }
        let updating = updates.as_deref().is_some_and(Updates::is_open);
        let status = self.status_bar.show(
            ui,
            session.is_some_and(Session::is_offline),
            language,
            updates.is_some(),
        );
        let account = session.zip(trigger).and_then(|(session, trigger)| {
            self.avatar
                .menu(ui, &trigger, session, language, motion, updating || status.is_some())
        });
        self.wordmark.overlay(ui, motion, updating || self.avatar.is_open());
        let clicked = account.or(status);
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
