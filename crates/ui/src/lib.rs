//! Everything that is drawn on screen lives in this crate.

mod account;
mod panels;
mod update_dialog;

use account::Account;
use app_i18n::Language;
use eframe::egui;
use panels::status_bar::{self, Clicked};
use panels::{center_panel, left_panel::LeftPanel, right_panel};
use update_dialog::{UpdateChoice, UpdateOffer};

/// The whole app's state. It lives as long as the window is open.
pub struct App {
    left: LeftPanel,
    /// `Some` while the update dialog is open.
    update_offer: Option<UpdateOffer>,
    /// Signing in and the session. The editor shows while it holds one.
    account: Account,
    /// What the app speaks: the computer's language when the app has it, or else English.
    language: Language,
}

impl App {
    /// `web` is the website to sign in with: `app_brand::web_origin()`. A session saved on this
    /// computer opens the editor directly.
    pub fn new(web: String, ctx: &egui::Context) -> Self {
        Self {
            left: LeftPanel::default(),
            update_offer: None,
            account: Account::new(web, ctx),
            language: Language::detect(),
        }
    }

    /// The three panels around the main view.
    fn show_editor(&mut self, ui: &mut egui::Ui) {
        // Edge panels first, the central panel last: it takes the space that is left.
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
    /// Called every frame: egui redraws the whole window from the state above.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.account.update();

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
            // Until someone signs in, the sign-in screen fills the window above the status bar.
            egui::CentralPanel::default().show(ui, |ui| self.account.show(ui, self.language));
        }

        if let Some(offer) = &self.update_offer
            && let Some(choice) = update_dialog::show(ui.ctx(), offer, self.language)
        {
            // The real update logic plugs in here; for now both buttons just close the dialog.
            match choice {
                UpdateChoice::Later | UpdateChoice::UpdateAndRestart => self.update_offer = None,
            }
        }
    }
}
