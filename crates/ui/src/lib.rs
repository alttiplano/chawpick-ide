mod account;
mod components;
mod onboarding;
mod panels;
mod theme;
mod update_dialog;

#[cfg(test)]
mod test_support;

use account::Account;
use app_i18n::Language;
use components::window_frame;
use eframe::egui;
use panels::status_bar::{self, Clicked};
use panels::{center_panel, left_panel::LeftPanel, right_panel};
use theme::SystemTheme;
use update_dialog::UpdateOffer;

/// Pass this to the viewport builder to avoid drawing two title bars.
pub const NATIVE_TITLE_BAR: bool = window_frame::NATIVE_TITLE_BAR;

pub struct App {
    left: LeftPanel,
    update_offer: Option<UpdateOffer>,
    account: Account,
    language: Language,
    onboarding: bool,
    system_theme: SystemTheme,
}

impl App {
    /// Starts session restoration in the background before the first onboarding frame.
    pub fn new(web: String, ctx: &egui::Context) -> Self {
        let account = Account::new(web, ctx);
        // Start restoration first so it can overlap the desktop theme query.
        let system_theme = SystemTheme::follow(ctx);
        Self {
            left: LeftPanel::default(),
            update_offer: None,
            account,
            language: Language::detect(),
            onboarding: true,
            system_theme,
        }
    }

    fn show_main(&mut self, ui: &mut egui::Ui) {
        let deferred_bar = window_frame::editor_bar(ui, self.language, self.update_offer.is_some());

        egui::Panel::bottom("status_bar").exact_size(26.0).show(ui, |ui| {
            match status_bar::show(ui, self.account.session(), self.language) {
                Some(Clicked::CheckForUpdates) => self.update_offer = Some(UpdateOffer::fake()),
                Some(Clicked::SignOut) => self.account.sign_out(),
                None => {}
            }
        });

        if self.account.session().is_some() {
            self.show_editor(ui);
        } else {
            egui::CentralPanel::default().show(ui, |ui| self.account.show(ui, self.language));
        }

        let dialog = self
            .update_offer
            .as_ref()
            .map(|offer| update_dialog::show(ui.ctx(), offer, self.language));
        if let (Some(bar), Some(dialog)) = (deferred_bar, &dialog) {
            window_frame::above_modal(ui, bar, self.language, dialog.response.layer_id);
        } else {
            window_frame::resize_edges(ui);
        }
        if let Some(dialog) = dialog
            && (dialog.inner.is_some() || dialog.should_close())
        {
            self.update_offer = None;
        }
    }

    fn show_editor(&mut self, ui: &mut egui::Ui) {
        // The central panel consumes the remaining space.
        egui::Panel::left("left_panel")
            .resizable(true)
            .default_size(240.0)
            .min_size(160.0)
            .show(ui, |ui| self.left.show(ui));

        let selected = self.left.selected();

        egui::Panel::right("right_panel")
            .resizable(true)
            .default_size(240.0)
            .min_size(160.0)
            .show(ui, |ui| right_panel::show(ui, selected));

        egui::CentralPanel::default().show(ui, |ui| center_panel::show(ui, selected));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.system_theme.update(ui.ctx());
        self.account.update();

        if self.onboarding {
            if onboarding::show(ui, self.language) {
                self.onboarding = false;
                ui.ctx().request_repaint();
            }
            window_frame::resize_edges(ui);
        } else {
            self.show_main(ui);
        }
    }
}
