use super::{App, Ide, Stage, SyncProgress, accent, account::buttons, theme_preference};
use app_i18n::{Language, Text};
use app_preferences::ProfileState;
use app_window::frame;
use eframe::egui;

impl App {
    pub(super) fn apply_profile(&mut self, ctx: &egui::Context) {
        let saved = self.preference_store.preferences();
        self.language = saved.language.unwrap_or_else(Language::detect);
        ctx.set_theme(theme_preference(saved.theme));
        accent(saved.accent).apply(ctx);
        ctx.request_repaint();
    }

    pub(super) fn leave_profile(&mut self, ctx: &egui::Context) {
        self.github = None;
        self.terminals.reset();
        self.search.reset();
        self.git.reset();
        self.project.leave_profile();
        self.editor.leave_profile();
        self.control_sync = Default::default();
        self.note_sync = Default::default();
        self.preference_store.close_profile();
        self.radar.stop();
        self.ide = Ide::default();
        self.onboarding = None;
        // A text field's undo history can outlive the view owning its string.
        ctx.data_mut(|data| data.remove_by_type::<egui::text_edit::TextEditState>());
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        self.apply_profile(ctx);
    }

    /// Use the same per-profile jobs before and after the transition to the editor.
    pub(super) fn prepare_workspace(
        &mut self,
        ctx: &egui::Context,
        network: app_window::OsConnectivity,
    ) -> crate::onboarding::Workspace {
        let offline = network == app_window::OsConnectivity::Offline;
        let notes = self.update_notes(ctx, offline);
        if notes == SyncProgress::Local {
            return crate::onboarding::Workspace::local();
        }
        let controls = self.update_controls(ctx, offline);
        crate::onboarding::Workspace { controls, notes }
    }

    pub(super) fn prepare_profile(&mut self, ui: &mut egui::Ui) -> bool {
        let store = &mut self.preference_store;
        let Some(session) = self.account.session() else {
            return false;
        };
        if store.profile_state() == ProfileState::Ready {
            return true;
        }
        let origin = self.account.origin();
        let user = session.user_id();
        if store.profile_state() == ProfileState::SignedOut {
            let ctx = ui.ctx().clone();
            store.start_profile(origin, user, move || ctx.request_repaint());
        }
        let state = store.poll_profile();
        if state != ProfileState::Ready {
            frame::simple_bar(ui, self.language);
            let action = egui::CentralPanel::default()
                .show(ui, |ui| profile_status(ui, self.language, state))
                .inner;
            frame::resize_edges(ui);
            if let Some(action) = action {
                let ctx = ui.ctx().clone();
                ctx.request_repaint();
                match action {
                    Action::Retry => store.start_profile(origin, user, move || ctx.request_repaint()),
                    Action::Temporary => store.use_temporary_profile(origin, user),
                    Action::SignOut => {
                        self.account.sign_out();
                        self.leave_profile(ui.ctx());
                        return false;
                    }
                }
            }
            if store.profile_state() != ProfileState::Ready {
                return false;
            }
        }
        self.editor.watching = true;
        self.editor.profile = store.projects_directory();
        self.terminals.reset();
        self.search.bind(store.projects_directory());
        self.terminals.profile = store.projects_directory();
        self.terminals
            .set_history(store.preferences().terminal_history, self.language);
        self.project.start_profile(store.projects_directory());
        self.apply_profile(ui.ctx());
        if let Some(Stage::Waiting(waiting)) = &mut self.onboarding {
            waiting.use_profile_voice(self.language, self.preference_store.preferences().voice.as_deref());
            self.preference_store.set_voice_pending(true);
        } else if let Some(id) = pending_voice(self.preference_store.preferences(), self.language) {
            // Restored sessions never need the browser or the blocking checklist.
            self.ide.voice.update(ui.ctx(), Some(id));
            self.preference_store.set_voice_pending(false);
        }
        state == ProfileState::Ready
    }
}

pub(crate) fn pending_voice(saved: &app_preferences::Preferences, language: Language) -> Option<&'static str> {
    saved.voice_pending.then(|| {
        saved
            .voice
            .as_deref()
            .and_then(app_voice::find)
            .unwrap_or(&app_voice::voices(language)[0])
            .id
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Retry,
    Temporary,
    SignOut,
}

fn profile_status(ui: &mut egui::Ui, language: Language, state: ProfileState) -> Option<Action> {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        ui.set_max_width(ui.available_width().min(440.0));
        if state == ProfileState::Loading {
            ui.spinner();
            ui.label(language.text(Text::LoadingProfile));
            return None;
        }
        if state != ProfileState::Failed {
            return None;
        }
        ui.colored_label(ui.visuals().error_fg_color, language.text(Text::ProfileFailed));
        ui.add_space(12.0);
        let choice = buttons(
            ui,
            &[language.text(Text::TemporaryProfile), language.text(Text::TryAgain)],
        );
        if ui.button(language.text(Text::SignOut)).clicked() {
            return Some(Action::SignOut);
        }
        choice.map(|index| if index == 0 { Action::Temporary } else { Action::Retry })
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    #[test]
    fn loading_needs_no_input_and_recovery_fits_after_resize() {
        for language in Language::ALL {
            let mut window = Window::new(crate::INITIAL_SIZE, 1.0, 1.0);
            for (theme, size) in [
                (egui::Theme::Light, crate::INITIAL_SIZE),
                (egui::Theme::Dark, crate::MIN_SIZE),
            ] {
                window.set_theme(theme);
                window.resize(size, 1.0, 1.0);
                for state in [ProfileState::Loading, ProfileState::Failed] {
                    let widgets = window.frame(Vec::new(), |ui| {
                        egui::CentralPanel::default().show(ui, |ui| {
                            assert_eq!(profile_status(ui, language, state), None);
                        });
                    });
                    if state == ProfileState::Loading {
                        assert!(
                            window
                                .screen()
                                .contains_rect(find(&widgets, language.text(Text::LoadingProfile)).rect)
                        );
                        assert!(!widgets.iter().any(|w| w.role == egui::accesskit::Role::Button));
                    } else {
                        for label in [Text::TemporaryProfile, Text::TryAgain, Text::SignOut] {
                            assert!(window.screen().contains_rect(find(&widgets, language.text(label)).rect));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn storage_error_actions_work_with_the_pointer_and_keyboard() {
        for (tabs, label, expected) in [
            (1, Text::TemporaryProfile, Action::Temporary),
            (2, Text::TryAgain, Action::Retry),
            (3, Text::SignOut, Action::SignOut),
        ] {
            let window = Window::new(crate::MIN_SIZE, 1.0, 1.0);
            let frame = |events| {
                let mut action = None;
                let widgets = window.frame(events, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        action = action.or(profile_status(ui, Language::Spanish, ProfileState::Failed));
                    });
                });
                (widgets, action)
            };
            let (widgets, _) = frame(Vec::new());
            let pos = find(&widgets, Language::Spanish.text(label)).rect.center();
            for _ in 0..tabs {
                frame(press(egui::Key::Tab));
            }
            assert_eq!(frame(press(egui::Key::Enter)).1, Some(expected));
            frame(pointer(pos, Some(true)));
            assert_eq!(frame(pointer(pos, Some(false))).1, Some(expected));
        }
    }
}
