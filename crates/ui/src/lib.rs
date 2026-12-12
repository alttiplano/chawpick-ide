//! Everything that is drawn on screen lives in this crate.

mod account;
mod panels;
mod update_dialog;

use account::Account;
use eframe::egui;
use panels::status_bar::{self, Clicked};
use panels::{center_panel, left_panel::LeftPanel, right_panel};
use update_dialog::{UpdateChoice, UpdateOffer};

/// The whole app's state. It lives as long as the window is open.
pub struct App {
    left: LeftPanel,
    /// `Some` while the update dialog is open.
    update_offer: Option<UpdateOffer>,
    /// Signing in. The editor shows once it holds a session.
    account: Account,
}

impl App {
    /// `web` is the website to sign in with: `app_brand::web_origin()`.
    pub fn new(web: String) -> Self {
        Self {
            left: LeftPanel::default(),
            update_offer: None,
            account: Account::new(web),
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
        egui::Panel::bottom("status_bar").exact_size(26.0).show(ui, |ui| {
            match status_bar::show(ui, self.account.session()) {
                Some(Clicked::CheckForUpdates) => self.update_offer = Some(UpdateOffer::fake()),
                Some(Clicked::SignOut) => self.account.sign_out(),
                None => {}
            }
        });

        if self.account.session().is_some() {
            self.show_editor(ui);
        } else {
            // Until someone signs in, the sign-in screen fills the window above the status bar.
            egui::CentralPanel::default().show(ui, |ui| self.account.show(ui));
        }

        if let Some(offer) = &self.update_offer
            && let Some(choice) = update_dialog::show(ui.ctx(), offer)
        {
            // The real update logic plugs in here; for now both buttons just close the dialog.
            match choice {
                UpdateChoice::Later | UpdateChoice::UpdateAndRestart => self.update_offer = None,
            }
        }
    }
}
