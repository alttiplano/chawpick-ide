mod changes;
mod commit;
mod graph;
mod initialize;
use initialize::Initialization;
mod reset;
mod shortcut;
use super::project_view::{Indicators, Mark};
use crate::ide::components::branch_picker::Picker;
use crate::ide::file_icons;
use app_git::{Action, Error, Snapshot, remotes::Job};
use app_i18n::{Language, Text};
use app_project::Tree;
use eframe::egui::{self, Label, Ui};
use std::sync::Arc;
use std::{borrow::Cow, path::Path};

pub(crate) struct GitStatus {
    snapshot: Snapshot,
    indicators: Arc<Indicators>,
}

impl GitStatus {
    // Build the file indicators on the same worker as the status read.
    pub(crate) fn prepare(snapshot: Snapshot, root: &Path) -> Self {
        let indicators = Indicators::new(&snapshot, root);
        Self {
            snapshot,
            indicators: Arc::new(indicators),
        }
    }
}

struct BatchWarning {
    stage: bool,
    partial: bool,
    disk: bool,
}

#[derive(Default)]
pub(crate) struct GitView {
    pub(super) indicators: Arc<Indicators>,
    pub(crate) graph: graph::Graph,
    initialization: Initialization,
    shortcuts: shortcut::Shortcuts,
    changes: changes::Changes,
    composer: commit::Composer,
    reset: reset::Reset,
    commit: Option<String>,
    pub publish_after: Option<String>,
    pub visible: bool,
    pub files: bool,
    pub footer: bool,
    pub picker: Picker,
    pub refresh: bool,
    pub partial_watch: bool,
    pub status: Option<Result<Arc<Snapshot>, Error>>,
    pub busy: bool,
    pub pushing: bool,
    pub(in crate::ide) animate_push: bool,
    pub cancel: bool,
    pub notice: Option<Text>,
    batch: Option<BatchWarning>,
    disk: Option<usize>,
    approved: bool,
    previous: Option<Arc<Snapshot>>,
}

impl GitView {
    pub(in crate::ide) fn configure_shortcuts(&mut self, controls: Option<&app_preferences::Controls>, blocked: bool) {
        if let Some(controls) = controls {
            self.shortcuts.keys = controls.git;
        }
        self.shortcuts.blocked = blocked;
    }

    pub(super) fn track_focus(&mut self, ui: &Ui) {
        // Pointer clicks on panel controls deliberately surrender keyboard focus.
        let area = ui.available_rect_before_wrap();
        if let Some(pos) = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()) {
            self.shortcuts.active = area.contains(pos) && ui.rect_contains_pointer(area);
        } else if let Some(id) = ui.memory(|m| m.focused()) {
            self.shortcuts.active = ui
                .ctx()
                .read_response(id)
                .is_some_and(|r| r.layer_id == ui.layer_id() && area.contains(r.rect.center()));
        }
    }

    pub(super) fn select(&mut self, active: bool) {
        self.shortcuts.active = active;
    }

    pub(crate) fn begin_write(&mut self, ctx: &egui::Context, action: &Action) {
        self.busy = true;
        self.pushing = matches!(action, Action::Remote(job) if matches!(**job, Job::PushActive | Job::RetryPush(..) | Job::PublishOrigin(..)));
        self.picker.busy = true;
        self.changes.feedback = None;
        if matches!(
            action,
            Action::Stage(_) | Action::Unstage(_) | Action::StageAll | Action::UnstageAll
        ) {
            self.changes.begin_index(ctx, action);
        } else if !matches!(action, Action::Remote(job) if matches!(**job, Job::InspectPush)) {
            self.notice = None;
        }
    }

    pub(crate) fn updating_index(&self) -> bool {
        self.changes.pending.is_some()
    }

    pub(crate) fn finish_index(&mut self, outcome: Result<(), Error>) {
        self.changes.pending = None;
        self.changes.feedback = outcome.err().map(|error| match error {
            Error::Changed => Text::GitChanged,
            Error::TimedOut | Error::Cancelled => Text::GitUnknown,
            _ => Text::GitIndexError,
        });
    }

    pub(crate) fn committed(&mut self) {
        self.composer.clear();
    }

    pub(crate) fn hide(&mut self) {
        self.indicators = Arc::default();
        if let Some(Ok(data)) = self.status.take()
            && self.composer.has_message()
        {
            self.previous = Some(data);
        }
        self.reset.invalidate();
        self.changes.invalidate();
        self.clear_selection();
    }

    #[cfg(test)]
    pub(crate) fn replace(&mut self, status: Result<Snapshot, Error>) {
        self.receive(status.map(|snapshot| {
            let root = snapshot.repository.root.clone();
            GitStatus::prepare(snapshot, &root)
        }));
    }

    pub(crate) fn receive(&mut self, status: Result<GitStatus, Error>) {
        if !matches!(status, Err(Error::NoRepository)) {
            self.initialization = Initialization::Closed;
        }
        let status = status.map(|data| {
            self.indicators = data.indicators;
            data.snapshot
        });
        if status.is_err() {
            self.indicators = Arc::default();
        }
        let old = self.status.take().and_then(Result::ok).or_else(|| self.previous.take());
        if let (Some(previous), Ok(current)) = (&old, &status)
            && previous.repository == current.repository
            && previous.head == current.head
            && previous.branch == current.branch
        {
            self.graph.verify = true;
        } else {
            self.graph.clear();
            self.graph.reload = true;
        }
        if let (Some(old), Ok(new)) = (old, &status)
            && self.composer.has_message()
            && !old.matches_review(new)
            && !self.busy
        {
            self.notice = Some(Text::GitChanged);
        }
        self.reset.invalidate();
        self.changes.invalidate();
        self.clear_selection();
        self.status = Some(status.map(Arc::new));
    }

    fn clear_selection(&mut self) {
        self.batch = None;
        self.changes.intent = None;
        self.changes.prompt = None;
        self.disk = None;
        self.approved = false;
    }

    pub(crate) fn take_action(&mut self, mut unsaved: impl FnMut(&Path) -> bool) -> Option<Action> {
        if let Some(action) = self.reset.action.take() {
            return Some(action);
        }
        if let Some(job) = self.picker.remote.job.take() {
            return Some(Action::Remote(Box::new(job)));
        }
        if let Some(request) = self.picker.action.take() {
            if std::mem::take(&mut self.picker.publish)
                && let app_git::Switch::Create { name, .. } = &request
            {
                self.publish_after = Some(name.clone())
            }
            return Some(Action::Switch(request));
        }
        if let Some(message) = self.commit.take() {
            return Some(Action::Commit(message));
        }
        let action = self.changes.intent.take()?;
        if std::mem::take(&mut self.approved) {
            return Some(action);
        }
        let data = self.status.as_ref()?.as_ref().ok()?;
        let mut dirty = |c: &app_git::Change| {
            unsaved(&data.repository.root.join(&c.path))
                || c.original
                    .as_ref()
                    .is_some_and(|p| unsaved(&data.repository.root.join(p)))
        };
        match action {
            Action::Stage(i) if dirty(data.changes.get(i)?) => {
                self.disk = Some(i);
                return None;
            }
            Action::StageAll | Action::UnstageAll => {
                let stage = action == Action::StageAll;
                let confirmed = self.batch.take();
                let partial = confirmed.is_none() && data.changes.iter().any(app_git::Change::partial);
                let disk = stage
                    && !confirmed.is_some_and(|w| w.disk)
                    && data.changes.iter().filter(|c| c.worktree != '.').any(&mut dirty);
                if partial || disk {
                    self.batch = Some(BatchWarning { stage, partial, disk });
                    return None;
                }
            }
            _ => {}
        }
        Some(action)
    }

    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, tree: Option<&Tree>, icons: &mut file_icons::Icons) {
        self.visible = true;
        let ready = matches!(self.status, Some(Ok(_)));
        ui.horizontal(|ui| {
            let controls = if ready {
                changes::Changes::SWITCH_WIDTH + ui.spacing().item_spacing.x
            } else {
                0.
            };
            super::title(ui, language.text(Text::ExplorerSourceControl), controls);
            if ready {
                self.changes.view_switch(ui, language);
            }
        });
        super::divider(ui);
        let Some(tree) = tree else {
            ui.label(language.text(Text::GitFolder));
            return;
        };
        if tree.root_missing() {
            ui.label(language.text(Text::FolderNotFound));
            return;
        }
        match &self.status {
            None => {
                ui.label(language.text(Text::GitLoading));
            }
            Some(Err(error)) => {
                let text = match error {
                    Error::NoRepository => return self.show_initialization(ui, language, tree.root_path()),
                    Error::MissingGit => Text::GitMissing,
                    Error::TooLarge => Text::GitLarge,
                    Error::TimedOut => Text::GitTimeout,
                    Error::Remote(_)
                    | Error::Diverged
                    | Error::Destination
                    | Error::Protected
                    | Error::PartialDelete
                    | Error::Tracking
                    | Error::BranchExists
                    | Error::BranchOccupied
                    | Error::InvalidBranch
                    | Error::Identity
                    | Error::Changed
                    | Error::Cancelled
                    | Error::Failed
                    | Error::InvalidOutput => Text::GitFailed,
                };
                ui.label(language.text(text));
                self.refresh |= ui.button(language.text(Text::GitRetry)).clicked();
            }
            Some(Ok(data)) => {
                let area = ui.available_rect_before_wrap();
                let bottom = self.graph.bounds(ui, area);
                let upper = area.with_max_y(bottom.top());
                let mut top = ui.new_child(egui::UiBuilder::new().max_rect(upper));
                top.set_clip_rect(ui.clip_rect().intersect(upper));
                // Notices and confirmations can exceed the viewport on short panels.
                let data = Arc::clone(data);
                egui::ScrollArea::vertical()
                    .id_salt("git-worktree")
                    .min_scrolled_height(0.)
                    .show(&mut top, |ui| self.worktree(ui, language, tree, icons, &data));
                let mut graph = ui.new_child(egui::UiBuilder::new().max_rect(bottom));
                graph.set_clip_rect(ui.clip_rect().intersect(bottom));
                self.graph.show(&mut graph, language);
                ui.expand_to_include_rect(area);
            }
        }
    }

    fn worktree(
        &mut self,
        ui: &mut Ui,
        language: Language,
        tree: &Tree,
        icons: &mut file_icons::Icons,
        data: &Snapshot,
    ) {
        if tree.root_path() != data.repository.root {
            let label = language.text_with(Text::GitRoot, &[("path", &display_path(&data.repository.root))]);
            ui.add(Label::new(label.clone()).truncate()).on_hover_text(label);
        }
        if data.head.is_none() {
            ui.label(language.text(Text::GitUnborn));
        }
        let updating_index = self.updating_index();
        let blocking = self.busy && !updating_index;
        let failed = matches!(
            self.notice,
            Some(
                Text::GitPushFailed
                    | Text::GitAuthFailed
                    | Text::GitPermission
                    | Text::GitNotFound
                    | Text::GitNetwork
                    | Text::GitHostKey
                    | Text::GitPushRejected
                    | Text::GitRemoteError
            )
        );
        let review = matches!(
            self.notice,
            Some(Text::GitPushUnknown | Text::GitTargetChanged | Text::GitDiverged)
        );
        if self.pushing {
            if self.shortcuts.active && !self.shortcuts.blocked {
                self.cancel |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            }
        } else if blocking {
            ui.horizontal_wrapped(|ui| {
                if self.picker.setup.applying {
                    ui.label(language.text(Text::GitSetupBusy));
                } else if self.picker.setup.waiting {
                    ui.label(language.text(Text::GitChecking));
                } else {
                    ui.label(language.text(Text::GitBusy));
                    self.cancel |= ui.button(language.text(Text::Cancel)).clicked();
                }
            });
        } else if let Some(text) = self.notice {
            ui.horizontal_wrapped(|ui| {
                ui.label(language.text(text));
                if (failed || review) && !self.busy && data.branch.is_some() && data.head.is_some() {
                    let button = ui.button(language.text(Text::GitReview));
                    if button.clicked() && !button.double_clicked() && !button.triple_clicked() {
                        let pointer = button.clicked_by(egui::PointerButton::Primary);
                        if pointer {
                            button.surrender_focus();
                        }
                        self.picker.remote.inspect_push((!pointer).then_some(button.id));
                    }
                }
                if matches!(text, Text::GitChanged | Text::GitUnknown)
                    && ui.button(language.text(Text::Continue)).clicked()
                {
                    self.notice = None;
                }
            });
        }
        let confirming = self.batch.is_some();
        if let Some(warning) = &self.batch {
            let stage = warning.stage;
            if warning.partial {
                ui.label(language.text(if stage {
                    Text::GitPartial
                } else {
                    Text::GitUnstagePartial
                }));
            }
            if warning.disk {
                ui.label(language.text(Text::GitDisk));
            }
            ui.horizontal_wrapped(|ui| {
                let key = if stage { Text::GitStage } else { Text::GitUnstage };
                if ui.button(language.text(key)).clicked() {
                    self.changes.intent = Some(if stage { Action::StageAll } else { Action::UnstageAll });
                } else if ui.button(language.text(Text::Cancel)).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    self.batch = None;
                }
            });
        }
        let prompt = self.disk.or(self.changes.prompt);
        if let Some(i) = prompt {
            let disk = self.disk.is_some();
            ui.label(language.text(if disk { Text::GitDisk } else { Text::GitPartial }));
            ui.add(Label::new(display_path(&data.changes[i].path).into_owned()).truncate());
            ui.horizontal_wrapped(|ui| {
                if ui.button(language.text(Text::GitStage)).clicked() {
                    self.approved = disk;
                    self.changes.intent = Some(Action::Stage(i));
                }
                if !disk && ui.button(language.text(Text::GitUnstage)).clicked() {
                    self.changes.intent = Some(Action::Unstage(i));
                }
                if ui.button(language.text(Text::Cancel)).clicked()
                    || ui.input(|i| i.key_pressed(eframe::egui::Key::Escape))
                    || self.changes.intent.is_some()
                {
                    self.disk = None;
                    self.changes.prompt = None;
                }
            });
        }
        ui.add_enabled_ui(!blocking && !confirming && prompt.is_none(), |ui| {
            let id = egui::Id::unique((
                "git-message",
                tree.root().id(),
                &data.repository.git_dir,
                &data.branch,
                data.branch.is_none().then_some(&data.head),
            ));
            let command = self.shortcuts.pressed(ui, id);
            self.changes
                .show(ui, language, data, icons, self.partial_watch, command);
            self.refresh |= std::mem::take(&mut self.changes.refresh);
            self.cancel |= std::mem::take(&mut self.changes.cancel);
            let valid = !matches!(self.notice, Some(Text::GitChanged | Text::GitUnknown))
                && !matches!(self.changes.feedback, Some(Text::GitChanged | Text::GitUnknown))
                && !data.operation_pending
                && !self.changes.conflicts;
            // An upstream can still be configured after its tracking ref disappears.
            let publish = data.upstream.is_none() || data.ahead_behind.is_none();
            let primary = if self.pushing {
                commit::Primary::Sending {
                    animate: self.animate_push,
                    publish,
                }
            } else if valid
                && !self.changes.has_staged()
                && data.branch.is_some()
                && data.head.is_some()
                && data.ahead_behind.is_none_or(|(ahead, _)| ahead > 0)
            {
                commit::Primary::Push { publish, retry: failed }
            } else {
                commit::Primary::Commit {
                    allowed: valid && self.changes.has_staged(),
                }
            };
            self.composer.primary_key = self.shortcuts.keys[primary.command() as usize];
            match self.composer.show(ui, language, id, primary, updating_index, command) {
                Some(commit::Intent::Commit(message, publish)) => {
                    self.commit = Some(message);
                    self.publish_after = if publish { data.branch.clone() } else { None };
                }
                Some(commit::Intent::Push(focus)) if review => self.picker.remote.inspect_push(focus),
                Some(commit::Intent::Push(focus)) => self.picker.remote.push_active(focus),
                Some(commit::Intent::Review(focus)) => self.picker.remote.inspect_push(focus),
                #[cfg(any(test, debug_assertions))]
                Some(commit::Intent::GithubPreview(trigger)) => self.picker.remote.preview_github(trigger),
                Some(commit::Intent::GithubConnect(trigger)) => self.picker.remote.connect_github(trigger),
                Some(commit::Intent::AddRemote) => self.picker.remote.configure(),
                None => {}
            }
            if data.head.is_some() && data.branch.is_none() {
                ui.label(language.text(Text::GitChooseBranch));
            }
        });
    }
}

fn display_path(path: &Path) -> Cow<'_, str> {
    let text = path.to_string_lossy();
    if text.contains(char::is_control) {
        return Cow::Owned(text.chars().fold(String::new(), |mut out, ch| {
            if ch.is_control() {
                out.extend(ch.escape_debug());
            } else {
                out.push(ch);
            }
            out
        }));
    }
    text
}

#[cfg(test)]
mod tests;
