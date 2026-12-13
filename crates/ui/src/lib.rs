//! Everything that is drawn on screen lives in this crate.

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
use update_dialog::{UpdateChoice, UpdateOffer};

/// Whether the system draws the window's title bar. Elsewhere the app draws its own, so the
/// desktop entry point turns the system's off.
pub const NATIVE_TITLE_BAR: bool = window_frame::NATIVE_TITLE_BAR;

/// The whole app's state. It lives as long as the window is open.
pub struct App {
    left: LeftPanel,
    /// `Some` while the update dialog is open.
    update_offer: Option<UpdateOffer>,
    /// Signing in and the session. The editor shows while it holds one.
    account: Account,
    /// What the app speaks: the computer's language when the app has it, or else English.
    language: Language,
    /// Whether the first-run screens still show. They come before signing in.
    onboarding: bool,
    /// Keeps egui on the computer's light or dark mode.
    system_theme: SystemTheme,
}

impl App {
    /// `web` is the website to sign in with: `app_brand::web_origin()`. A session saved on this
    /// computer opens the editor directly.
    pub fn new(web: String, ctx: &egui::Context) -> Self {
        let account = Account::new(web, ctx);
        // Last: it may wait a moment for the desktop's answer, while the account already works.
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

    /// The editor, or the sign-in screen until someone signs in, with the status bar below.
    fn show_main(&mut self, ui: &mut egui::Ui) {
        if !NATIVE_TITLE_BAR {
            // The same color as the panels below, with no line between: one surface up to the top.
            egui::Panel::top("window_bar")
                .exact_size(theme::WINDOW_BAR_HEIGHT)
                .show_separator_line(false)
                .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(0))
                .show(ui, |ui| {
                    let bar = ui.max_rect();
                    window_frame::drag_area(ui, bar);
                    window_frame::controls(ui, bar, self.language);
                });
        }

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
        self.system_theme.update(ui.ctx());
        self.account.update();

        if self.onboarding {
            // It fills the window: the status bar belongs to the editor.
            if onboarding::show(ui, self.language) {
                self.onboarding = false;
                ui.ctx().request_repaint();
            }
        } else {
            self.show_main(ui);
        }
        window_frame::resize_edges(ui);
    }
}
