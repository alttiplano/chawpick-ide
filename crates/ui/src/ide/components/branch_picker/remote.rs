mod add;
mod connect;
#[cfg(any(test, debug_assertions))]
mod github;
mod publish;
use app_git::{
    Error, Snapshot,
    remotes::{Failure, Job, Operation, Options, Reply, Review, Scope, Target},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, PointerButton, Ui};

#[derive(Default)]
pub(crate) struct Remote {
    pub job: Option<Job>,
    pub connection: Option<connect::Dialog>,
    configuring: bool,
    dismissed_configuration: bool,
    form: Option<add::Form>,
    publication: Option<publish::Form>,
    #[cfg(any(test, debug_assertions))]
    github: Option<github::Dialog>,
    push_focus: Option<egui::Id>,
    preferred: Option<String>,
    options: Option<Options>,
    review: Option<Review>,
    pub committed: bool,
    message: Option<Text>,
    waiting: bool,
    pub cancel: bool,
}

impl Remote {
    pub fn connect_github(&mut self, trigger: Option<egui::Id>) {
        self.connection = Some(connect::Dialog::new(trigger));
    }

    #[cfg(any(test, debug_assertions))]
    pub fn preview_github(&mut self, trigger: Option<egui::Id>) {
        self.github = Some(github::Dialog::new(trigger));
    }

    pub fn block(&mut self, reason: Text) {
        self.waiting = false;
        self.message = Some(reason)
    }
    pub fn configure(&mut self) {
        self.start(Job::List);
        self.configuring = true;
    }
    pub fn push_active(&mut self, focus: Option<egui::Id>) {
        self.push_focus = focus;
        self.job = Some(Job::PushActive);
    }
    pub fn inspect_push(&mut self, focus: Option<egui::Id>) {
        self.start(Job::InspectPush);
        self.push_focus = focus;
    }
    pub fn begin(&mut self, target: Target) {
        self.start(Job::Options(target));
    }
    pub(super) fn start(&mut self, job: Job) {
        *self = Self {
            preferred: self.preferred.take(),
            job: Some(job),
            waiting: true,
            ..Default::default()
        };
    }
    pub fn finish_push(&mut self, result: Result<Reply, Error>) -> Option<Text> {
        // A missing or ambiguous destination still needs user input.
        *self = Self {
            push_focus: self.push_focus.take(),
            preferred: self.preferred.take(),
            waiting: true,
            ..Default::default()
        };
        self.finish(result);
        self.message.take()
    }

    pub fn finish(&mut self, result: Result<Reply, Error>) {
        // The coordinator still refreshes repository status after cancellation.
        if std::mem::take(&mut self.dismissed_configuration) {
            return;
        }
        if !self.waiting
            && matches!(
                result,
                Ok(Reply::Destination(_)
                    | Reply::NeedsOrigin(..)
                    | Reply::Names(..)
                    | Reply::Options(_)
                    | Reply::Reviewed(_))
            )
        {
            return;
        }
        self.waiting = false;
        match result {
            Ok(Reply::Authorize(_)) => self.message = Some(Text::GitAuthFailed),
            Ok(Reply::Destination(destination)) => {
                self.publication = Some(publish::Form::existing(destination, self.push_focus.take()));
            }
            Ok(Reply::NeedsOrigin(repo, branch)) => {
                self.publication = Some(publish::Form::new(repo, branch, self.push_focus.take()));
            }
            Ok(Reply::Added(name)) => {
                self.preferred = Some(name);
                self.form = None;
                self.configuring = false;
                self.message = Some(Text::GitRemoteSaved);
            }
            Ok(Reply::Names(repo, names)) => self.form = Some(add::Form::new(repo, names)),
            Ok(Reply::Options(mut options)) => {
                if let Some(previous) = &self.options
                    && previous.target == options.target
                    && options.remotes.contains(&previous.remote)
                    && !options.tracked
                {
                    options.remote.clone_from(&previous.remote);
                    options.destination.clone_from(&previous.destination);
                } else if !options.tracked
                    && options.target.operation == Operation::Push
                    && let Some(name) = &self.preferred
                    && options.remotes.contains(name)
                {
                    options.remote.clone_from(name);
                }
                self.options = Some(options);
            }
            Ok(Reply::Reviewed(plan)) => self.review = Some(plan),
            Ok(Reply::Deleted) => {
                self.message = Some(Text::GitDeleted);
                self.options = None;
            }
            Ok(Reply::UpToDate) => self.message = Some(Text::GitUpToDate),
            Ok(Reply::PushFailed(Some(reason))) | Err(Error::Remote(reason)) => {
                self.message = Some(match reason {
                    Failure::UnsafeTransport => Text::GithubUnsafe,
                    Failure::AccountUnavailable => Text::GithubReconnect,
                    Failure::Authentication => Text::GitAuthFailed,
                    Failure::Permission => Text::GitPermission,
                    Failure::NotFound => Text::GitNotFound,
                    Failure::Network => Text::GitNetwork,
                    Failure::HostKey => Text::GitHostKey,
                    Failure::Rejected => Text::GitPushRejected,
                });
            }
            Ok(Reply::PushFailed(None)) => self.message = Some(Text::GitPushFailed),
            Ok(Reply::PushUnknown) => self.message = Some(Text::GitPushUnknown),
            Ok(reply @ (Reply::Published | Reply::Pushed | Reply::Tracked)) => {
                self.message = Some(match reply {
                    Reply::Tracked => Text::GitTracked,
                    Reply::Published => Text::GitPublished,
                    _ => Text::GitPushed,
                });
                self.options = None;
            }
            Ok(Reply::Fetched) => {}
            Ok(Reply::Pulled) => {
                self.message = Some(Text::GitPulled);
                self.options = None;
            }
            Err(_) if self.configuring => {
                self.message = Some(Text::GitRemoteFailed);
            }
            Err(e) => {
                self.message = Some(match e {
                    Error::Protected => Text::GitProtected,
                    Error::PartialDelete => Text::GitPartialDelete,
                    Error::Tracking => Text::GitTrackFailed,
                    Error::Diverged => Text::GitDiverged,
                    Error::Destination => Text::GitTargetChanged,
                    Error::InvalidBranch => Text::GitBranchInvalid,
                    Error::Changed => Text::GitBranchChanged,
                    Error::TimedOut | Error::Cancelled => Text::GitUnknown,
                    _ => Text::GitRemoteError,
                })
            }
        }
    }
    pub(in crate::ide) fn dialog(&mut self, ui: &mut Ui, lang: Language, data: Option<&Snapshot>) {
        #[cfg(any(test, debug_assertions))]
        if let Some(dialog) = &mut self.github {
            if dialog.show(ui.ctx(), lang) {
                self.github = None;
            }
            return;
        }
        if let Some(dialog) = &mut self.connection {
            if dialog.show(ui.ctx(), lang) {
                self.connection = None;
            }
            return;
        }
        if let Some(form) = &mut self.publication {
            match form.show(ui, lang, data) {
                publish::Action::Editing => return,
                publish::Action::Dismiss => self.publication = None,
                publish::Action::Changed => {
                    self.publication = None;
                    self.block(Text::GitBranchChanged);
                }
                publish::Action::Publish(plan) => {
                    self.job = Some(*plan);
                    self.publication = None;
                }
            }
            return;
        }
        if self.form.is_none() && self.options.is_none() && self.message.is_none() && !self.waiting {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("git-remote")).show(ui.ctx(), |ui| {
            ui.set_width(360_f32.min(ui.ctx().content_rect().width() - 48.));
            if self.committed {
                ui.label(lang.text(Text::GitCommitted));
            }
            if self.waiting {
                ui.label(lang.text(Text::GitBusy));
            } else if let Some(msg) = self.message {
                ui.label(lang.text(msg));
                if self.configuring && ui.button(lang.text(Text::GitRetry)).clicked() {
                    self.configure();
                }
                if let Some(choice) = &self.options
                    && msg != Text::GitPartialDelete
                    && ui.button(lang.text(Text::GitRetry)).clicked()
                {
                    self.message = None;
                    self.review = None;
                    if choice.target.operation == Operation::Push {
                        self.job = Some(Job::Options(choice.target.clone()));
                        self.waiting = true;
                    }
                }
            } else if let Some(form) = &mut self.form {
                let action = egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() - 120.).max(80.))
                    .show(ui, |ui| form.show(ui, lang))
                    .inner;
                match action {
                    Some(add::Action::Reuse(name)) => {
                        self.preferred = Some(name);
                        return true;
                    }
                    Some(add::Action::Save(plan)) => {
                        self.job = Some(Job::Add(plan));
                        self.waiting = true;
                    }
                    None => {}
                }
            } else if let Some(plan) = &self.review {
                if confirmation(ui, lang, plan) {
                    self.job = self.review.take().map(Job::Confirm);
                    self.waiting = true;
                }
            } else if let Some(choice) = &mut self.options {
                if let Some(job) = destination(ui, lang, choice, data) {
                    self.job = Some(job);
                    self.waiting = true;
                } else if choice.target.operation == Operation::Push
                    && choice.remotes.is_empty()
                    && ui.button(lang.text(Text::GitAddRemote)).clicked()
                {
                    self.configure();
                }
            }
            if let Some(data) = data {
                ui.label(lang.text_with(
                    Text::GitActive,
                    &[("branch", data.branch.as_deref().unwrap_or(lang.text(Text::GitDetached)))],
                ));
            }
            ui.button(lang.text(if self.message.is_some() {
                Text::Close
            } else {
                Text::Cancel
            }))
            .clicked()
        });
        if modal.should_close() || modal.inner {
            *self = Self {
                preferred: self.preferred.take(),
                dismissed_configuration: self.configuring && self.waiting,
                cancel: self.waiting,
                ..Default::default()
            };
        }
    }
}

fn scope_label(scope: Scope) -> Text {
    match scope {
        Scope::Local => Text::GitLocal,
        Scope::Remote => Text::GitRemoteOnly,
        Scope::Both => Text::GitBoth,
    }
}

fn destination(ui: &mut Ui, lang: Language, choice: &mut Options, data: Option<&Snapshot>) -> Option<Job> {
    ui.heading(lang.text(match choice.target.operation {
        Operation::Pull => Text::GitPull,
        Operation::Push if !choice.tracked => Text::GitPublish,
        Operation::Push => Text::GitPush,
        Operation::Delete(_) => Text::GitDelete,
    }));
    ui.label(lang.text_with(Text::GitSource, &[("branch", &choice.target.source.name)]));
    if let Operation::Delete(scope) = &mut choice.target.operation {
        ui.horizontal_wrapped(|ui| {
            for value in [Scope::Local, Scope::Remote, Scope::Both] {
                if value == Scope::Local || !choice.remotes.is_empty() {
                    ui.radio_value(scope, value, lang.text(scope_label(value)));
                }
            }
        });
    }
    let local = choice.target.operation == Operation::Delete(Scope::Local);
    if !local {
        if choice.remotes.is_empty() {
            ui.label(lang.text(Text::GitNoRemote));
            return None;
        }
        egui::ComboBox::from_label(lang.text(Text::GitRemote))
            .selected_text(&choice.remote)
            .show_ui(ui, |ui| {
                for r in &choice.remotes {
                    ui.selectable_value(&mut choice.remote, r.clone(), r);
                }
            });
        ui.label(lang.text(Text::GitDestination));
        if matches!(choice.target.operation, Operation::Delete(_)) {
            ui.monospace(&choice.destination);
        } else {
            ui.text_edit_singleline(&mut choice.destination);
        }
    }
    let pull = choice.target.operation == Operation::Pull;
    let label = if !pull {
        Text::GitReview
    } else if data.and_then(|s| s.branch.as_ref()) == Some(&choice.target.source.name) {
        Text::GitPull
    } else {
        Text::GitSwitchPull
    };
    let enabled = local || (!choice.remote.is_empty() && !choice.destination.is_empty());
    if ui.add_enabled(enabled, Button::new(lang.text(label))).clicked() {
        Some(if pull {
            Job::Pull(choice.clone())
        } else {
            Job::Review(choice.clone())
        })
    } else {
        None
    }
}

fn confirmation(ui: &mut Ui, lang: Language, plan: &Review) -> bool {
    let choice = plan.choice();
    let delete = matches!(choice.target.operation, Operation::Delete(_));
    ui.heading(lang.text(if delete {
        Text::GitDelete
    } else if plan.publishing() {
        Text::GitPublish
    } else {
        Text::GitPush
    }));
    if let Operation::Delete(scope) = choice.target.operation {
        ui.strong(lang.text(scope_label(scope)));
    }
    ui.label(lang.text_with(Text::GitSource, &[("branch", &choice.target.source.name)]));
    ui.monospace(&choice.target.source.oid);
    if choice.target.operation != Operation::Delete(Scope::Local) {
        ui.label(lang.text(Text::GitDestination));
        ui.monospace(format!("{} / {}", choice.remote, choice.destination));
    }
    if !delete {
        ui.label(lang.text_with(Text::GitOutgoing, &[("count", &plan.outgoing().to_string())]));
        if plan.already_published() {
            ui.label(lang.text(Text::GitUpToDate));
            return !choice.tracked && confirm_button(ui, lang.text(Text::GitSetTracking));
        }
        if !choice.tracked {
            ui.label(lang.text(Text::GitTracking));
        }
    }
    let label = if delete {
        Text::GitDeleteConfirm
    } else if plan.publishing() {
        Text::GitPublish
    } else {
        Text::GitSend
    };
    confirm_button(ui, lang.text(label))
}

fn confirm_button(ui: &mut Ui, label: &str) -> bool {
    let button = ui.push_id("confirm-git", |ui| ui.button(label)).inner;
    confirmed(ui, &button)
}

fn confirmed(ui: &Ui, button: &egui::Response) -> bool {
    let pointer = button.clicked_by(PointerButton::Primary);
    if pointer {
        button.surrender_focus()
    }
    let key = ui.input(|i| {
        i.events.iter().any(|e| {
            matches!(e,egui::Event::Key{
        key:egui::Key::Enter|egui::Key::Space,pressed:true,repeat:false,modifiers,..
    } if modifiers.is_none())
        })
    });
    button.clicked() && !button.double_clicked() && !button.triple_clicked() && (pointer || key)
}
