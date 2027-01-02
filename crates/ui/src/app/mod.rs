mod account;
mod cloud_sync;
pub(super) mod connectivity;
mod editor;
mod git;
pub(super) mod profile;
mod project;
mod restart;
mod search;
mod terminal;
pub(super) mod voice;

use app_design::motion::MotionPreference;
use app_design::theme::{Accent, fonts};
use app_i18n::Language;
use app_preferences::{AccentChoice, PreferenceStore, ThemeChoice};
use app_window::{OsConnectivity, SetupWindow, SystemAppearance, SystemConnectivity, WindowState, frame};
use eframe::egui;
use std::sync::{Arc, Mutex};

use crate::ide::{self, Clicked, Ide, Updates};
use crate::onboarding::{self, Stage};
use account::Account;
pub(crate) use account::github_message;
pub(super) use cloud_sync::{ControlAlert, SyncProgress};
use editor::Exit;

pub struct App {
    launch: app_update::Launcher,
    ide: Ide,
    project: app_project::Session,
    search: search::Coordinator,
    git: git::Coordinator,
    terminals: terminal::Terminals,
    editor: editor::Editor,
    expired: bool,
    update_restart_allowed: bool,
    restart: restart::Restart,
    radar: app_radar::Monitor,
    updates: Option<Updates>,
    account: Account,
    github: Option<app_account::github::Connection>,
    preference_store: PreferenceStore,
    control_sync: cloud_sync::ControlSync,
    note_sync: cloud_sync::NoteSync,
    installed_fonts: Option<app_preferences::Typography>,
    language: Language,
    onboarding: Option<Stage>,
    system: SystemAppearance,
    connectivity: SystemConnectivity,
    window: WindowState,
    next_window: Option<egui::Vec2>,
    repaint: Arc<Mutex<egui::Context>>,
}

impl App {
    /// Starts session restoration in the background before the first onboarding frame.
    pub fn new(
        web: String,
        cc: &eframe::CreationContext<'_>,
        startup_size: Option<egui::Vec2>,
        format: Option<app_update::Format>,
        launch: app_update::Launcher,
        relaunch: fn() -> bool,
        confirm: Option<fn() -> bool>,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        install_system_fonts(ctx);
        // The appearance and update workers live longer than a Wayland window.
        let repaint = Arc::new(Mutex::new(ctx.clone()));
        let wake = || {
            let target = repaint.clone();
            move || {
                let ctx = target.lock().expect("window context").clone();
                ctx.request_repaint();
            }
        };
        let executor = app_tasks::Executor::default();
        let account = Account::new(web, ctx);
        let preference_store = PreferenceStore::load(app_brand::MACHINE_NAME);
        // Start restoration first so it can overlap the desktop appearance query.
        let preferences = preference_store.preferences();
        ctx.set_theme(theme_preference(preferences.theme));
        accent(preferences.accent).apply(ctx);
        let system = SystemAppearance::follow(ctx, wake());
        let connectivity = SystemConnectivity::follow(wake());
        Self {
            launch,
            ide: Ide::default(),
            project: app_project::Session::with_executor(&executor, wake()),
            search: search::Coordinator::new(&executor, wake()),
            git: git::Coordinator::new(&executor, wake()),
            terminals: terminal::Terminals::new(&executor, wake()),
            expired: false,
            update_restart_allowed: false,
            restart: restart::Restart::new(relaunch, confirm),
            editor: editor::Editor::new(&executor, wake()),
            radar: app_radar::Monitor::default(),
            updates: (!cfg!(debug_assertions)).then(|| Updates::live(format, wake())),
            account,
            github: None,
            language: preferences.language.unwrap_or_else(Language::detect),
            onboarding: None,
            preference_store,
            control_sync: Default::default(),
            note_sync: Default::default(),
            installed_fonts: None,
            system,
            connectivity,
            window: WindowState::load(cc.storage, startup_size),
            next_window: None,
            repaint,
        }
    }

    /// Wait for managed children only after the final native event loop has returned.
    pub fn shutdown(self) {
        drop(self.github);
        drop(self.git);
        self.terminals.shutdown();
    }

    pub fn take_onboarding_size(&mut self) -> Option<egui::Vec2> {
        self.next_window.take()
    }

    /// Rebind window resources without restoring credentials or dropping unsaved profiles.
    pub fn attach_onboarding(&mut self, ctx: &egui::Context) {
        let previous = std::mem::replace(&mut *self.repaint.lock().expect("window context"), ctx.clone());
        let fallback = previous.options(|o| o.fallback_theme);
        ctx.options_mut(|o| o.fallback_theme = fallback);
        install_system_fonts(ctx);
        self.apply_profile(ctx);
        if let Some(updates) = &mut self.updates {
            updates.window_changed();
        }
    }

    fn show_onboarding(&mut self, ui: &mut egui::Ui, motion: MotionPreference) {
        if self.account.session_ended() {
            egui::Panel::bottom("expired_session").show(ui, |ui| {
                ui.label(self.language.text(app_i18n::Text::SessionEnded));
            });
        }
        if Stage::choose(
            &mut self.onboarding,
            &mut self.preference_store,
            ui,
            self.language,
            motion,
        ) {
            self.account.start_sign_in(ui.ctx());
        }
        // Continue on the language screen applies it to the rest of the app.
        self.language = self.preference_store.preferences().language.unwrap_or(self.language);
    }

    fn update_session(&mut self, ui: &mut egui::Ui) -> bool {
        let had_session = self.account.session().is_some();
        self.account.update(ui.ctx());
        if self.restart.incoming() && self.account.can_confirm_startup() && self.account.session().is_none() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return false;
        }
        if had_session && self.account.session().is_none() {
            self.github = None;
            self.search.reset();
            self.git.reset();
            self.restart.cancel_wait();
            if self.editor.protected() || self.terminals.protected() {
                self.expired = true;
                self.request_exit(Exit::Expired, ui.ctx());
            } else {
                self.leave_profile(ui.ctx());
            }
        }
        if self.expired {
            project::poll(&mut self.project, &mut self.editor, &self.repaint);
            self.editor.checkpoint(ui.ctx(), true);
            egui::CentralPanel::default().show(ui, |ui| {
                ui.label(self.language.text(app_i18n::Text::EditorExpired));
                if ui.button(self.language.text(app_i18n::Text::EditorSave)).clicked() {
                    self.request_exit(Exit::Expired, ui.ctx());
                }
            });
            self.resolve_exit(ui.ctx());
            return false;
        }
        if self.account.session().is_some() && !self.prepare_profile(ui) {
            if self.restart.incoming() && self.preference_store.profile_state() == app_preferences::ProfileState::Failed
            {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return false;
        }
        if self.restart.incoming() && self.account.session().is_some() {
            restart::status(ui, self.language);
            self.restart.confirm(ui.ctx());
            return false;
        }
        true
    }

    fn resolve_exit(&mut self, ctx: &egui::Context) {
        let exit = if self.terminals.prompting() {
            match self.terminals.review(ctx, self.language) {
                Some(Exit::CancelRestart) => Exit::CancelRestart,
                Some(exit) => {
                    self.editor.request_exit(exit);
                    return;
                }
                None => return,
            }
        } else if let Some(exit) = self.editor.dialogs(ctx, self.language) {
            exit
        } else {
            return;
        };
        match exit {
            Exit::Project(action) => {
                project::dispatch(&mut self.project, &mut self.editor, action, &self.repaint);
                if self.project.tree().is_none() {
                    self.search.sync_project(self.ide.search(), &self.project);
                }
            }
            Exit::SignOut | Exit::Expired => {
                if !self.expired {
                    self.account.sign_out();
                }
                self.expired = false;
                self.leave_profile(ctx);
            }
            Exit::Window => self.editor.finish_window_close(ctx),
            Exit::ManualRestart => self.restart.wait(),
            Exit::Restart => self.update_restart_allowed = true,
            Exit::CancelRestart => {
                if let Some(updates) = &mut self.updates {
                    updates.cancel_restart();
                }
            }
        }
        ctx.request_repaint();
    }

    fn project_action(&mut self, action: ide::ProjectAction, ctx: &egui::Context) {
        use ide::ProjectAction;
        if self.git.switching
            && matches!(
                action,
                ProjectAction::SaveFile(..)
                    | ProjectAction::Edit { .. }
                    | ProjectAction::Transfer(..)
                    | ProjectAction::OpenFile(..)
                    | ProjectAction::OpenMatch(..)
            )
        {
            return;
        }
        if matches!(
            action,
            ProjectAction::Open(_) | ProjectAction::Close | ProjectAction::RecoverSession
        ) && self.terminals.protected()
        {
            self.request_exit(Exit::Project(action), ctx);
        } else if !self.terminals.prompting() {
            project::handle(&mut self.project, &mut self.editor, action, &self.repaint);
            if self.project.tree().is_none() {
                self.search.sync_project(self.ide.search(), &self.project);
            }
        }
    }

    fn draw_ide(
        &mut self,
        ui: &mut egui::Ui,
        frame: &eframe::Frame,
        motion: MotionPreference,
        connectivity: OsConnectivity,
    ) -> Option<Clicked> {
        let code_size = self.preference_store.preferences().typography.code.size;
        let jump = self.editor.take_match(self.project.tree()).unwrap_or_else(|channel| {
            match channel {
                crate::ide::SearchChannel::Query => self.ide.search().changed = true,
                crate::ide::SearchChannel::Todo => self.ide.search().todo.refresh = true,
            }
            None
        });
        let mut editor = self.editor.view(code_size);
        editor.jump = jump;
        editor.blocked |= self.terminals.prompting();
        self.ide.show(
            ui,
            self.account.session(),
            ide::Services {
                terminal: &mut self.terminals.view,
                project: &self.project,
                editor,
                frame,
                updates: self.updates.as_mut(),
                radar: &mut self.radar,
                connectivity,
            },
            self.language,
            motion,
            &mut self.preference_store,
        )
    }

    fn show_main(
        &mut self,
        ui: &mut egui::Ui,
        frame: &eframe::Frame,
        motion: MotionPreference,
        connectivity: OsConnectivity,
    ) {
        let typography = self.preference_store.preferences().typography;
        if self
            .installed_fonts
            .is_none_or(|old| !fonts::same_faces(old, typography))
        {
            fonts::install(ui.ctx(), typography);
            self.installed_fonts = Some(typography);
        }
        self.window.apply_main_layout(ui.ctx(), frame);
        if cfg!(debug_assertions) {
            self.updates.get_or_insert_with(Updates::new).tick(ui, motion);
        }

        let before_save = self.preference_store.save_state();
        let previous = self.preference_store.preferences();
        let (theme, selected_accent) = (previous.theme, previous.accent);
        if let Some(action) = self.ide.picked_folder() {
            self.project_action(action, ui.ctx());
        }
        project::poll(&mut self.project, &mut self.editor, &self.repaint);
        self.terminals.sync(&self.project);
        self.terminals.poll();
        if self.account.session().is_some() {
            self.terminals.schedule_cli_checks(ui.ctx());
        }
        self.search.sync_project(self.ide.search(), &self.project);
        self.git.bind(self.ide.git(), self.project.tree());
        self.editor.branch_switch = self.git.switching;
        if std::mem::take(&mut self.git.reconcile) {
            self.editor.checkout_changed();
            project::dispatch(
                &mut self.project,
                &mut self.editor,
                ide::ProjectAction::Refresh,
                &self.repaint,
            );
        }
        let clicked = self.draw_ide(ui, frame, motion, connectivity);
        self.update_github(ui.ctx());
        self.git.update_publication(
            ui.ctx(),
            &mut self.ide,
            &self.project,
            self.account
                .session()
                .map(|session| (self.account.origin(), session.user_id())),
            matches!(
                &clicked,
                Some(
                    Clicked::Restart
                        | Clicked::SignOut
                        | Clicked::Project(
                            ide::ProjectAction::Open(_)
                                | ide::ProjectAction::Close
                                | ide::ProjectAction::RecoverSession
                        )
                )
            ),
        );
        self.git.dispatch(
            ui.ctx(),
            self.ide.git(),
            &self.project,
            &self.editor,
            clicked.is_some() || self.terminals.prompting(),
        );
        self.editor.branch_switch = self.git.switching;
        self.git.update(ui.ctx(), self.ide.git(), self.project.tree());
        self.search.update(
            ui.ctx(),
            self.ide.search(),
            self.project.tree(),
            &self.editor.documents,
            std::time::Instant::now(),
        );
        self.terminals
            .set_history(self.preference_store.preferences().terminal_history, self.language);
        self.terminals.dispatch(ui.ctx());

        self.editor.analyze_visible();
        self.ide.save_project(&mut self.project);
        if !matches!(clicked, Some(Clicked::SignOut)) {
            self.update_notes(ui.ctx(), false);
            self.ide.refresh_note_notices(ui.ctx());
        }
        match clicked {
            Some(Clicked::Restart) => self.request_restart(ui.ctx()),
            Some(Clicked::Project(action)) => self.project_action(action, ui.ctx()),
            Some(Clicked::CheckForUpdates) => {
                self.preference_store.retry_failed_save();
                if let Some(updates) = &mut self.updates {
                    updates.check(ui.ctx());
                }
            }
            Some(Clicked::SetLanguage(language)) => {
                self.preference_store.set_language(language);
            }
            Some(Clicked::SetVoice(id)) => {
                self.preference_store.set_voice(id);
                ui.ctx().request_repaint();
            }
            Some(Clicked::SetRadar(value)) => {
                self.preference_store.set_radar(value);
                ui.ctx().request_repaint();
            }
            Some(Clicked::RetryRadar) => {
                self.radar.stop();
                ui.ctx().request_repaint();
            }
            Some(Clicked::RetryControls) => self.control_sync.retry(),
            Some(Clicked::RetryNotes) => {
                self.retry_notes();
                ui.ctx().request_repaint();
            }
            Some(Clicked::ReviewControls) => self.control_sync.open_review(),
            Some(Clicked::RetrySave) => {
                self.preference_store.retry_failed_save();
                ui.ctx().request_repaint();
            }
            Some(Clicked::SetTheme(choice)) => {
                self.preference_store.set_theme(choice);
            }
            Some(Clicked::SetAccent(choice)) => {
                self.preference_store.set_accent(choice);
            }
            Some(Clicked::ResetPanelSizes) => {
                self.preference_store.set_panel_sizes(Default::default());
                ui.ctx().request_repaint();
            }
            Some(Clicked::SetExplorerSide(side)) => {
                self.preference_store.set_explorer_side(side);
                ui.ctx().request_repaint();
            }
            Some(Clicked::SignOut) if self.editor.protected() || self.terminals.protected() => {
                self.request_exit(Exit::SignOut, ui.ctx())
            }
            Some(Clicked::SignOut) => {
                self.account.sign_out();
                self.leave_profile(ui.ctx());
                return;
            }
            None => {}
        }

        self.update_controls(ui.ctx(), false);

        // A writer can finish after the last input event, including after Settings closes.
        let save = self.preference_store.save_state();
        if save != before_save {
            ui.ctx().request_repaint();
        }
        if save == app_preferences::SaveState::Pending {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let saved = self.preference_store.preferences();
        if saved.theme != theme {
            ui.ctx().set_theme(theme_preference(saved.theme));
        }
        if saved.accent != selected_accent {
            accent(saved.accent).apply(ui.ctx());
        }
        if let Some(language) = saved.language
            && language != self.language
        {
            self.language = language;
            ui.ctx().request_repaint();
        }
        if let Some(updates) = &mut self.updates {
            updates.set_notice_blocked(self.ide.notifications_open(), ui.ctx());
            let temporary = self.account.session().is_some_and(|s| !s.is_saved());
            updates.overlay(ui, self.language, motion, temporary);
        } else {
            frame::resize_edges(ui);
        }
    }
}

impl eframe::App for &mut App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.restart.closing() || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.restart.starting() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        self.restart.cancel_wait();
        if self.editor.intercept_close(self.next_window.is_some()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_exit(if self.expired { Exit::Expired } else { Exit::Window }, ctx);
        }
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        if self.restart.starting() || self.restart.closing() {
            return;
        }
        if !self
            .editor
            .intercept_close(self.next_window.is_some() || self.updates.as_ref().is_some_and(Updates::reopened))
        {
            return;
        }
        if let Some(root) = output.viewport_output.get_mut(&egui::ViewportId::ROOT) {
            let mut close = ctx.input(|i| i.viewport().close_requested())
                && !root.commands.contains(&egui::ViewportCommand::CancelClose);
            root.commands.retain(|cmd| {
                if *cmd == egui::ViewportCommand::Close {
                    close = true;
                    false
                } else {
                    true
                }
            });
            if close {
                root.commands.push(egui::ViewportCommand::CancelClose);
                self.request_exit(if self.expired { Exit::Expired } else { Exit::Window }, ctx);
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.window.save(storage);
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.next_window.is_some() {
            return;
        }
        if self.restart.poll(ui.ctx()) {
            restart::status(ui, self.language);
            return;
        }
        self.system.update(ui.ctx());
        let os_connectivity = self.connectivity.update();
        if !self.editor.window_close_approved && (!self.update_session(ui) || self.prepare_restart(ui)) {
            return;
        }
        if let Some(updates) = &mut self.updates {
            let ready = !self.preference_store.preferences().voice_pending
                && !matches!(self.onboarding, Some(Stage::Waiting(_)));
            if updates.coordinate(
                ui.ctx(),
                self.account.session(),
                ready,
                if self.editor.storage_failed() {
                    app_preferences::SaveState::Failed
                } else {
                    project::restart_state(&self.project, self.preference_store.restart_save_state())
                },
                self.launch,
                std::mem::take(&mut self.update_restart_allowed)
                    || (!self.editor.protected() && !self.terminals.protected()),
            ) {
                self.radar.stop();
                restart::status(ui, self.language);
                return;
            }
        }

        if self.editor.window_close_approved {
            // Keep the last document visible without polling, dispatching actions or saving discarded drafts.
            self.draw_ide(ui, frame, MotionPreference::Reduced, os_connectivity);
            if !self.updates.as_ref().is_some_and(Updates::blocks_close)
                && !ui.input(|i| i.viewport().close_requested())
            {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }

        if self.updates.as_ref().is_some_and(Updates::waiting_for_editor)
            && (self.editor.protected() || self.terminals.protected())
        {
            self.request_exit(Exit::Restart, ui.ctx());
        }
        let signed_in = self.account.session().is_some();
        if !signed_in && self.installed_fonts.take().is_some() {
            ui.ctx().set_fonts(egui::FontDefinitions::default());
        }
        let motion = if self.preference_store.preferences().reduce_motion {
            MotionPreference::Reduced
        } else {
            self.system.motion_preference()
        };
        let copied = self.account.waiting() && self.account.waiting_input(ui.ctx());
        let active = signed_in || self.account.waiting();
        if self.account.needs_onboarding() || matches!(self.onboarding, Some(Stage::Waiting(_))) {
            match self.window.apply_temporary_layout(ui.ctx(), frame) {
                SetupWindow::Current => {}
                SetupWindow::AwaitRestore => return,
                SetupWindow::Reopen(size) => {
                    self.next_window = Some(size);
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }
        if !active && let Some(Stage::Waiting(waiting)) = &mut self.onboarding {
            waiting.interrupt();
        }
        if signed_in && matches!(self.onboarding, Some(Stage::Waiting(_))) {
            let workspace = self.prepare_workspace(ui.ctx(), os_connectivity);
            if let Some(Stage::Waiting(waiting)) = &mut self.onboarding {
                waiting.workspace = workspace;
            }
        }
        if let Some(Stage::Waiting(waiting)) = &mut self.onboarding
            && active
        {
            let progress = waiting.update(ui.ctx(), self.language, signed_in, copied);
            match waiting.show(ui, self.preference_store.preferences(), motion, progress) {
                onboarding::WaitingOutcome::RetrySync => {
                    if waiting.workspace.controls == SyncProgress::Failed {
                        self.preference_store.retry_failed_save();
                        self.control_sync.retry();
                    }
                    if waiting.workspace.notes == SyncProgress::Failed {
                        self.retry_notes();
                    }
                    if let Some(session) = self.account.session() {
                        session.retry_now();
                    }
                    ui.ctx().request_repaint();
                }
                onboarding::WaitingOutcome::Continue => {
                    if let Some(recovery) = waiting.take_voice(self.language) {
                        self.ide.voice = recovery;
                    }
                    self.preference_store.set_voice_pending(false);
                    self.onboarding = None;
                    ui.ctx().request_repaint();
                }
                onboarding::WaitingOutcome::WithoutVoice(id, reason) if signed_in => {
                    self.ide.voice = voice::Recovery::failed(id, reason, 0, std::time::Instant::now());
                    self.preference_store.set_voice_pending(false);
                    self.onboarding = None;
                    ui.ctx().request_repaint();
                }
                onboarding::WaitingOutcome::Done if signed_in => {
                    self.preference_store.set_voice_pending(false);
                    self.onboarding = None;
                    self.show_main(ui, frame, motion, os_connectivity);
                }
                onboarding::WaitingOutcome::ReopenBrowser => {
                    self.account.reopen_browser(ui.ctx());
                    frame::resize_edges(ui);
                }
                onboarding::WaitingOutcome::Stay
                | onboarding::WaitingOutcome::Done
                | onboarding::WaitingOutcome::WithoutVoice(..) => {
                    frame::resize_edges(ui);
                }
            }
        } else if signed_in {
            self.show_main(ui, frame, motion, os_connectivity);
        } else if self.account.needs_onboarding() {
            if cfg!(debug_assertions) {
                self.updates = None;
            } else if let Some(updates) = &mut self.updates {
                updates.dismiss();
            }
            self.show_onboarding(ui, motion);
        } else {
            frame::simple_bar(ui, self.language);
            egui::CentralPanel::default().show(ui, |ui| self.account.show_pending(ui, self.language));
            frame::resize_edges(ui);
        }
        self.restart.notice(ui.ctx(), self.language);
        self.editor.checkpoint(ui.ctx(), false);
        self.resolve_exit(ui.ctx());
        if self.account.can_confirm_startup()
            && let Some(updates) = &mut self.updates
        {
            updates.set_notice_blocked(signed_in && self.ide.notifications_open(), ui.ctx());
            updates.usable_frame(ui.ctx(), self.language);
        }
    }
}

fn install_system_fonts(ctx: &egui::Context) {
    fonts::install_system(
        ctx,
        std::sync::Arc::new(egui_system_font_provider::SystemFontProvider::new()),
    );
}

pub(super) fn accent(choice: AccentChoice) -> Accent {
    match choice {
        AccentChoice::Blue => Accent::Blue,
        AccentChoice::Orange => Accent::Orange,
        AccentChoice::Green => Accent::Green,
        AccentChoice::Fuchsia => Accent::Fuchsia,
    }
}

pub(super) fn theme_preference(choice: ThemeChoice) -> egui::ThemePreference {
    match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
        ThemeChoice::Light => egui::ThemePreference::Light,
    }
}
