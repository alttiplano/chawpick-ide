mod components;
mod panels;
pub(crate) use panels::{GitStatus, GitView, Search, SearchStatus, Version};
mod shortcuts;
mod status_bar;
pub(crate) use status_bar::GithubCard;
mod title_bar;
mod workspace;

use app_account::Session;
use app_design::motion::MotionPreference;
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_preferences::{Binding, Controls, Mode, PreferenceStore, Wheel, WheelAction};
use components::{file_icons, radar, slanted_tab, svg};
use eframe::egui;

pub use components::terminal_surface::TerminalSurface;
pub(crate) use components::terminal_surface::{Tab, Tabs};
pub(crate) use panels::{AgentAction, CliAction, Code as AgentView, TerminalAction, TerminalPanels};
pub(super) use title_bar::Updates;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum FileLoad {
    #[default]
    Idle,
    Background,
    Foreground,
}

#[derive(Default)]
pub(super) struct EditorView<'a> {
    pub controls: Option<&'a Controls>,
    pub executor: Option<&'a app_tasks::Executor>,
    pub documents: Option<&'a mut app_editor::Session<app_project::FileVersion>>,
    pub preview: Option<app_editor::DocumentId>,
    pub jump: Option<std::ops::Range<usize>>,
    pub focus: bool,
    pub blocked: bool,
    pub failure: Option<(&'a app_project::FileRequest, app_project::ReadError, OpenMode)>,
    pub loading: FileLoad,
    pub code_size: u8,
}

pub(super) struct Services<'a> {
    pub frame: &'a eframe::Frame,
    pub project: &'a app_project::Session,
    pub terminal: &'a mut TerminalPanels,
    pub editor: EditorView<'a>,
    pub updates: Option<&'a mut Updates>,
    pub radar: &'a mut app_radar::Monitor,
    pub connectivity: app_window::OsConnectivity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenMode {
    Preview,
    Pin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchChannel {
    Query,
    Todo,
}

pub(super) struct SearchTarget {
    pub channel: SearchChannel,
    pub project: app_project::NodeId,
    pub relative: std::path::PathBuf,
    pub version: Version,
    pub range: std::ops::Range<usize>,
}

pub(super) enum ProjectAction {
    OpenMatch(Box<SearchTarget>, OpenMode),
    Open(Vec<std::path::PathBuf>),
    RemoveRecent(std::path::PathBuf),
    RetryHistory,
    RetrySession,
    RecoverSession,
    RejectSelection(app_project::OpenError),
    Refresh,
    LoadChildren(app_project::NodeId),
    OpenFile(app_project::FileRequest, OpenMode),
    ActivateTab(app_editor::DocumentId, bool),
    CloseTab(app_editor::DocumentId, Option<app_editor::DocumentId>),
    CancelFile,
    SaveFile(app_editor::Snapshot, bool),
    Edit {
        target: app_project::NodeId,
        kind: app_project::EditKind,
        name: String,
    },
    Transfer(app_project::NodeId, app_project::Transfer),
    CancelTransfer,
    DismissTransfer,
    CancelOpen,
    Close,
}

pub(super) enum Clicked {
    Restart,
    Project(ProjectAction),
    SetRadar(app_preferences::RadarPreferences),
    RetryRadar,
    RetrySave,
    RetryControls,
    RetryNotes,
    ReviewControls,
    CheckForUpdates,
    SetLanguage(Language),
    SetVoice(&'static str),
    SetTheme(app_preferences::ThemeChoice),
    SetAccent(app_preferences::AccentChoice),
    SetExplorerSide(app_preferences::ExplorerSide),
    ResetPanelSizes,
    SignOut,
}

#[derive(Default)]
pub(super) struct Ide {
    mode: Mode,
    title_bar: title_bar::TitleBar,
    status_bar: status_bar::StatusBar,
    panels: panels::Panels,
    file_icons: file_icons::Icons,
    workspace: workspace::Workspace,
    settings: Option<app_settings::Settings>,
    mini_app: Option<status_bar::MiniAppDialog>,
    pub(super) notes: Option<app_notes::Notes>,
    pub(super) voice: crate::app::voice::Recovery,
    connectivity: crate::app::connectivity::ConnectivityTracker,
    started: bool,
    shortcut_composing: bool,
    wheel: Option<app_action_wheel::Session>,
}

impl Ide {
    pub(super) fn publication(&mut self) -> &mut Option<GithubCard> {
        self.status_bar.publication()
    }

    pub(super) fn clear_publication(&mut self) -> bool {
        self.status_bar.clear_publication()
    }

    pub(super) fn publication_result(&mut self, message: Text, destination: String) {
        self.status_bar
            .push_floating(status_bar::FloatingNotice::publication(message, destination));
    }

    pub(super) fn git(&mut self) -> &mut GitView {
        &mut self.panels.explorer.git
    }

    pub(super) fn search(&mut self) -> &mut Search {
        &mut self.panels.explorer.search
    }
    pub(super) fn notes_context(&self) -> (bool, bool) {
        (self.mini_app.is_some(), self.status_bar.alerts.no_internet)
    }

    pub(super) fn set_notes_alert(&mut self, failed: bool) -> bool {
        std::mem::replace(&mut self.status_bar.alerts.notes_failed, failed) != failed
    }

    pub(super) fn refresh_note_notices(&mut self, ctx: &egui::Context) {
        if let Some(notices) = self.notes.as_mut().and_then(app_notes::Notes::take_notices) {
            self.status_bar.sync_notes(notices);
            ctx.request_repaint();
        }
    }

    pub(super) fn controls_context(&self) -> (bool, bool, bool) {
        (
            self.settings.is_some(),
            self.wheel.is_some(),
            self.status_bar.alerts.no_internet,
        )
    }

    pub(super) fn set_controls_alert(&mut self, alert: Option<crate::app::ControlAlert>) -> bool {
        std::mem::replace(&mut self.status_bar.alerts.controls, alert) != alert
    }

    pub(super) fn notifications_open(&self) -> bool {
        self.status_bar.notifications_open() || self.status_bar.publication_visible()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        session: Option<&Session>,
        services: Services<'_>,
        language: Language,
        motion: MotionPreference,
        store: &mut PreferenceStore,
    ) -> Option<Clicked> {
        let Services {
            project,
            editor,
            terminal,
            frame,
            mut updates,
            radar,
            connectivity,
        } = services;
        ui.visuals_mut().panel_fill = Palette::of(ui.ctx()).background;
        let preferences = store.preferences();
        let mut menu = status_bar::MenuShortcut::default();
        let mut shortcut = None;
        if session.is_some() {
            self.panels.set_explorer_side(preferences.explorer_side);
            self.panels.sizes = preferences.panel_sizes;
            self.panels.explorer.shortcuts = preferences.controls.explorer;
            menu.key = preferences.controls.start_menu;
            if !self.started {
                self.started = true;
                self.panels.visibility.bottom = preferences.start_bottom;
            }
            if let Some(visible) = terminal.bottom.restore_visible.take() {
                self.panels.visibility.bottom = visible;
            }
            if !updates.as_ref().is_some_and(|u| u.is_open()) {
                if !editor.blocked {
                    shortcut = self.workspace_shortcut(ui.ctx(), project);
                }
                if shortcut.is_none() {
                    self.handle_shortcuts(ui.ctx(), &preferences.controls, &mut menu);
                }
            }
        }
        let triggers = self.title_bar.show(
            ui,
            session,
            updates.as_deref_mut(),
            language,
            motion,
            title_bar::PanelControls {
                mode: self.mode,
                visibility: &mut self.panels.visibility,
                shortcuts: &preferences.controls,
            },
        );
        if let Some(mode) = triggers.mode {
            self.select_mode(ui.ctx(), mode);
        }
        if session.is_some() && app_window::frame::is_visible(ui) {
            let ctx = ui.ctx().clone();
            radar.watch(self.title_bar.radar_open(), &preferences.radar, move || {
                ctx.request_repaint()
            });
        } else {
            radar.stop();
        }
        let view = radar::RadarView {
            preferences: &preferences.radar,
            history: radar.history(),
            failed: radar.failed(),
        };
        if session.is_some() {
            self.voice.retain_selection(preferences.voice.as_deref());
            self.voice.update(ui.ctx(), None);
        }
        let save = store.save_state();
        if self.update_connectivity_and_alerts(
            ui,
            session.map(Session::user_id),
            session.is_some_and(Session::is_offline),
            connectivity,
            save == app_preferences::SaveState::Failed,
        ) && let Some(session) = session
        {
            session.retry_now();
        }
        self.status_bar.floating_blocked = updates.as_ref().is_some_and(|u| u.has_visible_notice());
        if let Some(card) = self.publication() {
            card.animate = motion == MotionPreference::Normal && app_window::frame::is_visible(ui);
        }
        let status_action = self.status_bar.show_with_git(
            ui,
            session.map(Session::user_id),
            language,
            session.map(|_| view),
            menu,
            session.and(project.tree()).map(|_| &mut self.panels.explorer.git),
        );
        if session.is_some() && project.tree().is_some() {
            self.git().show_reset(ui, language);
        }
        let clicked = self.title_bar.overlays(
            ui,
            session.zip(triggers.avatar),
            updates.as_deref(),
            title_bar::OverlayView {
                language,
                motion,
                menu: title_bar::MenuSelection {
                    panel_sizes: preferences.panel_sizes,
                    voice: preferences.voice.as_deref(),
                    explorer_side: preferences.explorer_side,
                },
                radar: view,
            },
        );
        if let Some(session) = session
            && !matches!(clicked, Some(Clicked::SignOut))
        {
            if self.status_bar.alerts.save_failed && self.settings.is_none() {
                egui::Panel::top("local_save_error").show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(language.text(Text::SaveError));
                        if ui.button(language.text(Text::TryAgain)).clicked() {
                            store.retry_failed_save();
                        }
                    });
                });
            }
            if !session.is_saved() {
                egui::Panel::top("temporary_session").show(ui, |ui| {
                    ui.label(language.text(Text::SessionNotSaved));
                });
            }
            app_design::theme::fonts::apply_sizes(ui, preferences.typography);
            self.workspace.has_companion = preferences.pet.companion != app_preferences::Companion::None;
            let drop_blocked = self.mode == Mode::Zen
                || project.root().is_some()
                || project.status() == app_project::OpenStatus::Opening
                || self.project_input_blocked(ui.ctx())
                || triggers.settings.is_some()
                || updates.as_ref().is_some_and(|u| u.is_open());
            self.workspace
                .welcome
                .prepare_drop(frame, ui.ctx(), drop_blocked, motion);
            self.panels.explorer_anchor = triggers.panel_left;
            self.panels.animate_grips = motion == MotionPreference::Normal;
            self.git().animate_push = motion == MotionPreference::Normal;
            self.panels.explorer.search.todo.animate = motion == MotionPreference::Normal;
            let editor = EditorView {
                controls: Some(&preferences.controls),
                blocked: editor.blocked || updates.as_ref().is_some_and(|u| u.is_open()) || triggers.settings.is_some(),
                ..editor
            };
            self.workspace
                .set_editor_options(preferences.minimap_hidden, preferences.sticky_scroll_hidden, motion);
            let drawn_mode = self.mode;
            terminal.code.updates.animate_installation = motion == MotionPreference::Normal;
            terminal.bottom.typography = preferences.typography;
            terminal.bottom.enabled = !editor.blocked && project.status() != app_project::OpenStatus::Opening;
            let (bounds, action) = self.layout_workspace(ui, language, project, editor, terminal);
            if matches!(terminal.bottom.action, Some(TerminalAction::Folder))
                || matches!(terminal.code.action, Some(AgentAction::Folder))
            {
                terminal.code.action = None;
                terminal.bottom.action = None;
                self.workspace.welcome.pick(ui.ctx(), language);
            }
            shortcut = match shortcut {
                Some(Clicked::Restart) => action.map(Clicked::Project).or(shortcut),
                _ => shortcut.or_else(|| action.map(Clicked::Project)),
            };
            if drawn_mode == Mode::Code {
                workspace::companion(ui, bounds, &preferences.pet, motion);
                let blocked = !terminal.bottom.enabled
                    || self.settings.is_some()
                    || self.title_bar.tools_open()
                    || self.status_bar.start_menu_open()
                    || self.notifications_open()
                    || self.status_bar.floating_blocked;
                if !blocked {
                    terminal.code.show_update_notice(ui.ctx(), language);
                }
            }
            if let Some(message) = self.git().take_reset_feedback() {
                self.status_bar
                    .push_floating(status_bar::FloatingNotice::git_reset(message));
                ui.ctx().request_repaint();
            }
            self.show_wheel(ui.ctx(), language, motion, &preferences.controls.wheels);
            let sizes_changed = self.panels.sizes != preferences.panel_sizes;
            if let Some(hidden) = self.workspace.take_minimap_change() {
                store.set_minimap_hidden(hidden);
            }
            if let Some(hidden) = self.workspace.take_sticky_scroll_change() {
                store.set_sticky_scroll_hidden(hidden);
            }
            if sizes_changed {
                store.set_panel_sizes(self.panels.sizes);
            }
            self.show_mini_apps(ui, language, Some(store), motion);
            let view = app_settings::View {
                language,
                motion,
                store,
                profile: Some(app_settings::Profile {
                    name: session.display_name(),
                    offline: session.is_offline(),
                    saved: session.is_saved(),
                    voice_download: self.voice.status(),
                }),
                updates: updates.is_some(),
            };
            match self.show_settings(ui.ctx(), triggers.settings, view) {
                Some(app_settings::Action::CheckForUpdates) => return Some(Clicked::CheckForUpdates),
                Some(app_settings::Action::InstallVoice(id)) => self.voice.update(ui.ctx(), Some(id)),
                Some(app_settings::Action::ViewProfile) => {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(session.profile_url()))
                }
                Some(app_settings::Action::SignOut) => return Some(Clicked::SignOut),
                None => {}
            }
        }
        clicked.or(status_action).or(shortcut)
    }

    fn workspace_shortcut(&mut self, ctx: &egui::Context, project: &app_project::Session) -> Option<Clicked> {
        if self.workspace_blocked(ctx) {
            return None;
        }
        use shortcuts::Workspace;
        match shortcuts::workspace(ctx, project.root().is_some())? {
            Workspace::Close => Some(Clicked::Project(ProjectAction::Close)),
            _ if self.workspace.editor_composing(ctx) => None,
            Workspace::Restart => {
                (!ctx.text_edit_focused() || self.workspace.find_focused(ctx)).then_some(Clicked::Restart)
            }
            Workspace::Create(kind) => {
                if project.status() == app_project::OpenStatus::Idle
                    && let Some(tree) = project.tree()
                    && !tree.root_missing()
                    && tree.transfer_progress().is_none()
                {
                    if ctx.text_edit_focused() {
                        self.panels.explorer.switch_creation(ctx, tree, kind);
                    } else {
                        self.panels.create(tree, kind);
                    }
                    ctx.request_repaint();
                }
                None
            }
        }
    }

    fn project_input_blocked(&self, ctx: &egui::Context) -> bool {
        self.workspace_blocked(ctx) || ctx.text_edit_focused()
    }

    fn workspace_blocked(&self, ctx: &egui::Context) -> bool {
        self.shortcuts_blocked()
            || components::terminal_surface::focused(ctx)
            || self.settings.is_some()
            || self.title_bar.tools_open()
            || self.status_bar.start_menu_open()
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.top_modal_layer().is_some())
    }

    fn shortcuts_blocked(&self) -> bool {
        self.mini_app.is_some()
            || self.wheel.is_some()
            || self.title_bar.avatar_open()
            || self.status_bar.notifications_open()
            || self.status_bar.radar_menu_open()
    }

    fn select_mode(&mut self, ctx: &egui::Context, mode: Mode) {
        if self.mode != mode {
            if mode == Mode::Zen {
                self.workspace.hide_editor(ctx);
            }
            self.panels.switch_mode();
            self.mode = mode;
            ctx.request_repaint();
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, controls: &Controls, menu: &mut status_bar::MenuShortcut) {
        let composing = ctx.input(|i| {
            let mut ime = false;
            for event in &i.events {
                if let egui::Event::Ime(event) = event {
                    ime = true;
                    self.shortcut_composing = matches!(event, egui::ImeEvent::Preedit { text, .. } if !text.is_empty());
                }
            }
            if !i.focused {
                self.shortcut_composing = false;
            }
            ime || self.shortcut_composing || !i.focused
        });
        if self.wheel.is_some() {
            // The wheel reads raw releases after the workspace has handled keyboard input.
            shortcuts::consume_held(ctx, controls);
            return;
        }
        if self.shortcuts_blocked() || self.workspace.editor_composing(ctx) {
            return;
        }
        if let Some(settings) = &self.settings {
            // Only the launcher may take over the Settings modal, never a shortcut recorder.
            if settings.allows_start_menu(ctx) && shortcuts::start_menu_pressed(ctx, controls) {
                self.settings = None;
                egui::Popup::close_all(ctx);
                menu.pressed = true;
                ctx.request_repaint();
            }
            return;
        }
        let tools_open = self.title_bar.tools_open();
        if let Some(triggered) = shortcuts::pressed(ctx, controls, tools_open || self.status_bar.start_menu_open()) {
            match triggered.binding {
                Binding::ToggleMode => {
                    let target = match self.mode {
                        Mode::Code => Mode::Zen,
                        Mode::Zen => Mode::Code,
                    };
                    self.select_mode(ctx, target);
                }
                Binding::Explorer(tab) => {
                    if tab == app_preferences::ExplorerTab::SourceControl
                        && matches!(self.git().status, Some(Ok(_)))
                        && let Some(id) = ctx.memory(|m| m.focused())
                    {
                        ctx.memory_mut(|m| m.surrender_focus(id));
                    }
                    self.panels.select_explorer(tab);
                }
                Binding::Panel(app_preferences::Panel::Bottom)
                    if self.panels.visibility.bottom && self.workspace.editor_focused(ctx) =>
                {
                    self.panels.focus_terminal = true;
                }
                Binding::Panel(panel) => self.panels.visibility.toggle(panel),
                Binding::Git(_) => unreachable!("Source Control handles its own shortcuts"),
                Binding::GitReset => {
                    if !composing {
                        self.git().request_reset(ctx);
                    }
                }
                Binding::StartMenu => {
                    if tools_open {
                        self.title_bar.dismiss_tools();
                    }
                    menu.pressed = true;
                }
                Binding::Wheel(index) => {
                    self.wheel = Some(app_action_wheel::Session::hold(
                        index,
                        triggered.key,
                        triggered.shortcut,
                        triggered.pointer,
                    ));
                }
            }
        }
    }

    fn show_mini_apps(
        &mut self,
        ui: &egui::Ui,
        language: Language,
        store: Option<&PreferenceStore>,
        motion: MotionPreference,
    ) {
        if let Some((app, opener)) = self.status_bar.show_start_menu(ui, language) {
            self.mini_app = Some(status_bar::MiniAppDialog::open(app, opener));
        }
        if let Some(dialog) = &mut self.mini_app {
            let notes = self.notes.get_or_insert_with(|| {
                app_notes::Notes::open(ui.ctx(), store.and_then(PreferenceStore::notes_directory))
            });
            notes.set_offline(self.status_bar.alerts.no_internet || self.status_bar.alerts.account_reconnecting);
            notes.set_motion(motion);
            if dialog.show(ui.ctx(), language, notes) {
                notes.close(ui.ctx());
                self.mini_app = None;
            }
        }
    }

    fn show_wheel(&mut self, ctx: &egui::Context, language: Language, motion: MotionPreference, wheels: &[Wheel]) {
        let Some(session) = &mut self.wheel else { return };
        let opener = egui::Id::unique("wheel_key");
        let outcome = app_action_wheel::show(ctx, language, motion, wheels, session);
        match outcome {
            app_action_wheel::Outcome::Open => return,
            app_action_wheel::Outcome::Run(WheelAction::Panel(panel)) => self.panels.visibility.toggle(panel),
            app_action_wheel::Outcome::Run(WheelAction::Settings) => {
                self.settings = Some(app_settings::Settings::open(ctx, opener));
            }
            app_action_wheel::Outcome::Run(WheelAction::OpenSettings(category)) => {
                self.settings = Some(app_settings::Settings::open_at(ctx, opener, category));
            }
            _ => {}
        }
        self.wheel = None;
        ctx.request_repaint();
    }

    fn show_settings(
        &mut self,
        ctx: &egui::Context,
        opener: Option<egui::Id>,
        view: app_settings::View<'_>,
    ) -> Option<app_settings::Action> {
        if let Some(id) = opener {
            self.settings = Some(app_settings::Settings::open(ctx, id));
        }
        let settings = self.settings.as_mut()?;
        let closed = settings.show(ctx, view);
        let action = settings.take_action();
        if closed || matches!(action, Some(app_settings::Action::CheckForUpdates)) {
            self.settings = None;
            ctx.request_repaint();
        }
        action
    }

    fn update_connectivity_and_alerts(
        &mut self,
        ui: &egui::Ui,
        owner: Option<&str>,
        session_offline: bool,
        connectivity: app_window::OsConnectivity,
        save_failed: bool,
    ) -> bool {
        let mut retry_services = false;
        let no_internet = if owner.is_some() {
            self.connectivity.sync_owner(owner);
            let net = self.connectivity.update(connectivity, ui.input(|i| i.time));
            if let Some(delay) = net.next_check_in {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(delay));
            }
            retry_services = net.retry_services;
            if net.back_online {
                self.status_bar.push_floating(status_bar::FloatingNotice::back_online());
            }
            if self.voice.take_completed() {
                self.status_bar
                    .push_floating(status_bar::FloatingNotice::voice_installed());
            }
            net.no_internet
        } else {
            self.connectivity.sync_owner(None);
            false
        };
        self.status_bar.alerts = status_bar::Alerts {
            no_internet,
            account_reconnecting: session_offline,
            save_failed,
            controls: self.status_bar.alerts.controls,
            notes_failed: self.status_bar.alerts.notes_failed,
            voice: self.voice.alert(),
        };
        retry_services
    }

    pub(super) fn save_project(&mut self, project: &mut app_project::Session) {
        self.panels.explorer.save_state(project);
    }

    pub(super) fn picked_folder(&mut self) -> Option<ProjectAction> {
        self.workspace.welcome.poll()
    }

    #[cfg(test)]
    pub(super) fn show_workspace(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        project: &app_project::Session,
        editor: EditorView<'_>,
    ) -> (egui::Rect, Option<ProjectAction>) {
        self.layout_workspace(ui, language, project, editor, &mut TerminalPanels::default())
    }

    fn layout_workspace(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        project: &app_project::Session,
        editor: EditorView<'_>,
        terminal: &mut TerminalPanels,
    ) -> (egui::Rect, Option<ProjectAction>) {
        if project.tree().is_none() {
            self.file_icons = Default::default();
        }
        // Keep project recovery and cancellation controls accessible.
        if project.tree().is_none()
            || project.status() != app_project::OpenStatus::Idle
            || matches!(
                project.save_status(),
                app_project::SessionSave::Failed | app_project::SessionSave::Damaged
            )
        {
            self.panels.bottom_expanded = false;
        }
        // A toolbar click changes the layout on the next frame.
        let expanded = self.panels.bottom_expanded
            && self.panels.visibility.bottom
            && !matches!(terminal.bottom.action, Some(TerminalAction::Hide));
        let blocked = editor.blocked
            || self.workspace_blocked(ui.ctx())
            || self.workspace.editor_focused(ui.ctx())
            || project.status() != app_project::OpenStatus::Idle;
        self.git().configure_shortcuts(editor.controls, blocked);
        // Edge panels reserve space before the workspace takes the remaining area.
        let panel_action = self
            .panels
            .show(ui, language, self.mode, project.tree(), &mut self.file_icons, terminal);
        if expanded || self.mode == Mode::Zen {
            let (bounds, action) = if expanded {
                self.workspace.hide_editor(ui.ctx());
                (egui::Rect::NOTHING, None)
            } else {
                workspace::central(ui, language, project, project.status(), |ui| {
                    self.panels.show_zen(ui, language);
                    None
                })
            };
            // Finish the current layout before exposing the editor to the opening gesture.
            let action = match panel_action {
                Some(
                    ProjectAction::OpenFile(_, OpenMode::Preview) | ProjectAction::OpenMatch(_, OpenMode::Preview),
                ) if self.mode == Mode::Zen => action,
                Some(ProjectAction::OpenFile(_, _) | ProjectAction::OpenMatch(_, _)) => {
                    self.panels.bottom_expanded = false;
                    self.select_mode(ui.ctx(), Mode::Code);
                    panel_action
                }
                _ => action.or(panel_action),
            };
            return (bounds, action);
        }
        let editor = EditorView {
            blocked: editor.blocked
                || self.workspace_blocked(ui.ctx())
                || (ui.ctx().text_edit_focused() && !self.workspace.find_focused(ui.ctx())),
            ..editor
        };
        let (bounds, action) = self.workspace.show(ui, language, project, editor, &mut self.file_icons);
        if let Some(path) = self.workspace.take_reveal() {
            self.panels.reveal(path);
            ui.ctx().request_repaint();
        }
        (bounds, action.or(panel_action))
    }
}

#[cfg(test)]
#[path = "_tests/mod.rs"]
mod tests;
