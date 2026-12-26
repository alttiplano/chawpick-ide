mod avatar;
pub(super) mod panels;
mod update;

use app_account::Session;
use app_design::motion::MotionPreference;
use app_i18n::Language;
use eframe::egui::{Response, Ui};

use super::{PanelControls, separator};
pub(crate) use update::Updates;

#[derive(Default)]
pub(super) struct Right {
    pub(super) avatar: avatar::Avatar,
    panels: panels::Panels,
}

impl Right {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        session: Option<&Session>,
        mut updates: Option<&mut Updates>,
        language: Language,
        motion: MotionPreference,
        panels: PanelControls<'_>,
    ) -> Option<Response> {
        let trigger = session.map(|session| {
            let response = self.avatar.show(ui, session);
            if response.clicked()
                && let Some(updates) = &mut updates
                && updates.is_open()
            {
                updates.dismiss();
            }
            separator(ui, ui.spacing().item_spacing.x);
            self.panels
                .show(ui, language, panels.visibility, panels.shortcuts.panels, motion);
            response
        });
        if let Some(updates) = updates {
            if session.is_some() && updates.has_title_action() {
                separator(ui, 0.);
            }
            updates.title(ui, language, motion);
        }
        trigger
    }
}
