mod account;
mod components;
mod ide;
mod onboarding;
mod panels;
mod theme;
mod update;
mod window_state;

#[cfg(test)]
mod test_support;

use account::Account;
use app_i18n::Language;
use app_settings::Settings;
use components::window_frame;
use eframe::egui;
use onboarding::Stage;
use panels::status_bar::{self, Clicked};
use panels::{center_panel, left_panel::LeftPanel, right_panel};
use theme::{MotionPreference, SystemAppearance};
use update::Updates;
use window_state::WindowState;

pub use window_state::{INITIAL_SIZE, MIN_SIZE};

/// Pass this to the viewport builder to avoid drawing two title bars.
pub const NATIVE_TITLE_BAR: bool = window_frame::NATIVE_TITLE_BAR;

pub struct App {
    launch: app_update::Launcher,
    left: LeftPanel,
    #[cfg(debug_assertions)]
    wordmark: ide::WordmarkPreview,
    updates: Option<Updates>,
    account: Account,
    settings: Settings,
    language: Language,
    onboarding: Option<Stage>,
    system: SystemAppearance,
    window: WindowState,
}

impl App {
    /// Starts session restoration in the background before the first onboarding frame.
    pub fn new(
        web: String,
        cc: &eframe::CreationContext<'_>,
        format: Option<app_update::Format>,
        launch: app_update::Launcher,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        let account = Account::new(web, ctx);
        let settings = Settings::load(app_brand::MACHINE_NAME);
        // Start restoration first so it can overlap the desktop appearance query.
        let system = SystemAppearance::follow(ctx);
        let preferences = settings.preferences();
        ctx.set_theme(theme::preference(preferences.theme));
        Self {
            launch,
            left: LeftPanel::default(),
            #[cfg(debug_assertions)]
            wordmark: ide::WordmarkPreview::default(),
            updates: (!cfg!(debug_assertions)).then(|| Updates::live(format, ctx)),
            account,
            language: preferences.language.unwrap_or_else(Language::detect),
            onboarding: None,
            settings,
            system,
            window: WindowState::load(cc.storage),
        }
    }

    fn show_onboarding(&mut self, ui: &mut egui::Ui, motion: MotionPreference) {
        if self.account.session_ended() {
            egui::Panel::bottom("expired_session").show(ui, |ui| {
                ui.label(self.language.text(app_i18n::Text::SessionEnded));
            });
        }
        if Stage::choose(&mut self.onboarding, &mut self.settings, ui, self.language, motion) {
            self.account.start_sign_in(ui.ctx());
        }
        // Continue on the language screen applies it to the rest of the app.
        self.language = self.settings.preferences().language.unwrap_or(self.language);
    }

    fn show_main(&mut self, ui: &mut egui::Ui) {
        ui.visuals_mut().panel_fill = theme::Palette::of(ui.ctx()).background;
        self.window.editor(ui.ctx());
        let motion = self.system.motion_preference();
        if cfg!(debug_assertions) {
            let updates = self.updates.get_or_insert_with(Updates::new);
            updates.tick(ui, motion);
        }
        let show_action = self.updates.as_ref().is_some_and(Updates::has_title_action);
        #[cfg(debug_assertions)]
        let center = ui.max_rect().center().x;
        let actions = |ui: &mut egui::Ui| {
            if let Some(updates) = &mut self.updates {
                updates.title(ui, self.language, motion);
            }
            #[cfg(debug_assertions)]
            self.wordmark.show(ui, center);
        };
        if window_frame::NATIVE_TITLE_BAR && (show_action || cfg!(debug_assertions)) {
            egui::Panel::top("update_action")
                .exact_size(theme::WINDOW_BAR_HEIGHT)
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions)
                });
        } else {
            window_frame::editor_bar(ui, self.language, actions);
        }
        #[cfg(debug_assertions)]
        self.wordmark
            .overlay(ui, motion, self.updates.as_ref().is_some_and(Updates::is_open));

        egui::Panel::bottom("status_bar").exact_size(26.0).show(ui, |ui| {
            match status_bar::show(ui, self.account.session(), self.language, self.updates.is_some()) {
                Some(Clicked::CheckForUpdates) => {
                    if let Some(updates) = &mut self.updates {
                        updates.check(ui.ctx());
                    }
                }
                Some(Clicked::SignOut) => {
                    self.account.sign_out();
                    ui.ctx().request_repaint();
                }
                None => {}
            }
        });

        if let Some(session) = self.account.session() {
            if !session.is_saved() {
                egui::Panel::top("temporary_session").show(ui, |ui| {
                    ui.label(self.language.text(app_i18n::Text::SessionNotSaved));
                });
            }
            self.show_editor(ui);
        }

        if let Some(updates) = &mut self.updates {
            let temporary = self.account.session().is_some_and(|s| !s.is_saved());
            updates.overlay(ui, self.language, motion, temporary);
        } else {
            window_frame::resize_edges(ui);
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
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.window.save(storage);
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.system.update(ui.ctx());
        self.account.update();
        if let Some(updates) = &mut self.updates {
            let ready =
                !self.settings.preferences().voice_pending && !matches!(self.onboarding, Some(Stage::Waiting(_)));
            if updates.coordinate(
                ui.ctx(),
                self.account.session(),
                ready,
                self.settings.save_state(),
                self.launch,
            ) {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.centered_and_justified(|ui| ui.label(self.language.text(app_i18n::Text::UpdateRestarting)));
                });
                return;
            }
        }

        let signed_in = self.account.session().is_some();
        let motion = self.system.motion_preference();
        if signed_in && self.onboarding.is_none() && self.settings.preferences().voice_pending {
            self.onboarding = Stage::restore_pending(self.settings.preferences(), ui.input(|i| i.time));
        }
        let copied = self.account.waiting() && self.account.waiting_input(ui.ctx());
        let active = signed_in || self.account.waiting();
        if self.account.needs_onboarding() || matches!(self.onboarding, Some(Stage::Waiting(_))) {
            self.window.onboarding(ui.ctx());
        }
        if !active && let Some(Stage::Waiting(waiting)) = &mut self.onboarding {
            waiting.interrupt();
        }
        if let Some(Stage::Waiting(waiting)) = &mut self.onboarding
            && active
        {
            let progress = waiting.update(ui.ctx(), self.language, signed_in, copied);
            match waiting.show(ui, self.settings.preferences(), motion, progress) {
                onboarding::WaitingOutcome::Done => {
                    self.settings.set_voice_pending(false);
                    self.onboarding = None;
                    self.show_main(ui);
                }
                onboarding::WaitingOutcome::ReopenBrowser => {
                    self.account.reopen_browser(ui.ctx());
                    window_frame::resize_edges(ui);
                }
                onboarding::WaitingOutcome::Stay => {
                    window_frame::resize_edges(ui);
                }
            }
        } else if signed_in {
            self.show_main(ui);
        } else if self.account.needs_onboarding() {
            if cfg!(debug_assertions) {
                self.updates = None;
            } else if let Some(updates) = &mut self.updates {
                updates.dismiss();
            }
            self.show_onboarding(ui, motion);
        } else {
            window_frame::account_bar(ui, self.language);
            egui::CentralPanel::default().show(ui, |ui| self.account.show_pending(ui, self.language));
            window_frame::resize_edges(ui);
        }
        if (signed_in || self.account.needs_onboarding())
            && let Some(updates) = &mut self.updates
        {
            updates.usable_frame(ui.ctx(), self.language);
        }
    }
}
