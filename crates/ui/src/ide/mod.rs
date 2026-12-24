mod panels;
mod status_bar;
mod svg;
mod title_bar;
mod workspace;

use app_account::Session;
use app_design::motion::MotionPreference;
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use eframe::egui;

pub(super) use title_bar::Updates;

pub(super) enum Clicked {
    CheckForUpdates,
    SetVoice(&'static str),
    SetAccent(app_preferences::AccentChoice),
    SignOut,
}

#[derive(Default)]
pub(super) struct Ide {
    title_bar: title_bar::TitleBar,
    status_bar: status_bar::StatusBar,
    panels: panels::Panels,
    settings: Option<app_settings::Settings>,
}

impl Ide {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        session: Option<&Session>,
        mut updates: Option<&mut Updates>,
        language: Language,
        motion: MotionPreference,
        voice: Option<&str>,
    ) -> Option<Clicked> {
        ui.visuals_mut().panel_fill = Palette::of(ui.ctx()).background;
        let triggers = self.title_bar.show(
            ui,
            session,
            updates.as_deref_mut(),
            language,
            motion,
            &mut self.panels.visibility,
        );
        self.status_bar
            .show(ui, session.is_some_and(Session::is_offline), language);
        let clicked = self.title_bar.overlays(
            ui,
            session.zip(triggers.avatar),
            language,
            motion,
            updates.as_deref(),
            voice,
        );
        if let Some(session) = session
            && !matches!(clicked, Some(Clicked::SignOut))
        {
            if !session.is_saved() {
                egui::Panel::top("temporary_session").show(ui, |ui| {
                    ui.label(language.text(Text::SessionNotSaved));
                });
            }
            self.show_workspace(ui, language);
            self.show_settings(ui.ctx(), triggers.settings, language);
        }
        clicked
    }

    fn show_settings(&mut self, ctx: &egui::Context, opener: Option<egui::Id>, language: Language) {
        if let Some(id) = opener {
            self.settings = Some(app_settings::Settings::open(id));
        }
        if let Some(settings) = &mut self.settings
            && settings.show(ctx, language)
        {
            self.settings = None;
        }
    }

    fn show_workspace(&mut self, ui: &mut egui::Ui, language: Language) {
        // Edge panels reserve space before the workspace takes the remaining area.
        let selected = self.panels.show(ui, language);
        workspace::show(ui, selected);
    }
}

#[cfg(test)]
mod tests;
