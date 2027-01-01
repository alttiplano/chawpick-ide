mod changes;
mod commit;
use crate::ide::components::branch_picker::Picker;
use crate::ide::file_icons;
use app_git::{
    Action, Error, Snapshot,
    remotes::{Operation, Target},
};
use app_i18n::{Language, Text};
use app_project::Tree;
use eframe::egui::{Align, Label, Layout, Ui};
use std::sync::Arc;
use std::{borrow::Cow, path::Path};

#[derive(Default)]
pub(crate) struct GitView {
    changes: changes::Changes,
    composer: commit::Composer,
    commit: Option<String>,
    pub publish_after: Option<String>,
    pub visible: bool,
    pub footer: bool,
    pub picker: Picker,
    pub refresh: bool,
    pub partial_watch: bool,
    pub status: Option<Result<Arc<Snapshot>, Error>>,
    pub busy: bool,
    pub cancel: bool,
    pub notice: Option<Text>,
    disk: Option<usize>,
    approved: bool,
    previous: Option<Arc<Snapshot>>,
}

impl GitView {
    pub(crate) fn committed(&mut self) {
        self.composer.clear();
    }

    pub(crate) fn hide(&mut self) {
        if let Some(Ok(data)) = self.status.take()
            && self.composer.has_message()
        {
            self.previous = Some(data);
        }
        self.changes.invalidate();
    }

    pub(crate) fn replace(&mut self, status: Result<Snapshot, Error>) {
        let old = self.status.take().and_then(Result::ok).or_else(|| self.previous.take());
        if let (Some(old), Ok(new)) = (old, &status)
            && self.composer.has_message()
            && !old.matches_review(new)
            && !self.busy
        {
            self.notice = Some(Text::GitChanged);
        }
        self.changes.invalidate();
        self.changes.prompt = None;
        self.disk = None;
        self.approved = false;
        self.status = Some(status.map(Arc::new));
    }

    pub(crate) fn take_action(&mut self, unsaved: impl FnOnce(&Path) -> bool) -> Option<Action> {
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
        if let Action::Stage(i) = action
            && !std::mem::take(&mut self.approved)
        {
            let data = self.status.as_ref()?.as_ref().ok()?;
            if unsaved(&data.repository.root.join(&data.changes[i].path)) {
                self.disk = Some(i);
                return None;
            }
        }
        Some(action)
    }

    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, tree: Option<&Tree>, icons: &mut file_icons::Icons) {
        self.visible = true;
        let snapshot = self.status.as_ref().and_then(|result| result.as_ref().ok());
        ui.horizontal(|ui| {
            let width = if snapshot.is_some() {
                ui.available_width() * 0.43
            } else {
                0.
            };
            super::title(ui, language.text(Text::ExplorerSourceControl), width);
            if let Some(data) = snapshot {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.refresh |= self.picker.trigger(ui, language, data, false);
                });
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
                    Error::NoRepository => Text::GitOutside,
                    Error::MissingGit => Text::GitMissing,
                    Error::TooLarge => Text::GitLarge,
                    Error::TimedOut => Text::GitTimeout,
                    Error::Diverged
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
                if tree.root_path() != data.repository.root {
                    let label = language.text_with(Text::GitRoot, &[("path", &display_path(&data.repository.root))]);
                    ui.add(Label::new(label.clone()).truncate()).on_hover_text(label);
                }
                if data.head.is_none() {
                    ui.label(language.text(Text::GitUnborn));
                }
                if self.busy {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(language.text(Text::GitBusy));
                        self.cancel |= ui.button(language.text(Text::Cancel)).clicked();
                    });
                } else if let Some(text) = self.notice {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(language.text(text));
                        if matches!(text, Text::GitChanged | Text::GitUnknown)
                            && ui.button(language.text(Text::Continue)).clicked()
                        {
                            self.notice = None;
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
                ui.add_enabled_ui(!self.busy && prompt.is_none(), |ui| {
                    self.refresh |= self.changes.show(ui, language, data, icons, self.partial_watch);
                    let id = eframe::egui::Id::unique((
                        "git-message",
                        tree.root().id(),
                        &data.repository.git_dir,
                        &data.branch,
                        data.branch.is_none().then_some(&data.head),
                    ));
                    if let Some(message) = self.composer.show(
                        ui,
                        language,
                        id,
                        !matches!(self.notice, Some(Text::GitChanged | Text::GitUnknown))
                            && !data.operation_pending
                            && self.changes.staged > 0
                            && !self.changes.conflicts,
                    ) {
                        self.commit = Some(message);
                        self.publish_after = if self.composer.publish {
                            data.branch.clone()
                        } else {
                            None
                        };
                    } else if self.composer.review
                        && let Some(target) = Target::active(data, Operation::Push)
                    {
                        self.picker.remote.begin(target);
                    }
                });
            }
        }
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
