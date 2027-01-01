use app_git::{
    Error, Snapshot,
    remotes::{Job, Operation, Options, Reply, Review, Scope, Target},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, PointerButton, Ui};

#[derive(Default)]
pub(crate) struct Remote {
    pub job: Option<Job>,
    options: Option<Options>,
    review: Option<Review>,
    pub committed: bool,
    message: Option<Text>,
    waiting: bool,
    pub cancel: bool,
    icons: [Option<egui::TextureHandle>; 3],
}

fn counts(data: &Snapshot) -> [String; 2] {
    if data.upstream.is_none() {
        return ["–".into(), "–".into()];
    }
    match data.ahead_behind {
        Some((up, down)) => [down.to_string(), up.to_string()],
        None => ["?".into(), "?".into()],
    }
}

impl Remote {
    pub fn block(&mut self, reason: Text) {
        self.waiting = false;
        self.message = Some(reason)
    }
    pub fn begin(&mut self, target: Target) {
        *self = Self {
            icons: std::mem::take(&mut self.icons),
            job: Some(Job::Options(target)),
            waiting: true,
            ..Default::default()
        };
    }
    pub fn finish(&mut self, result: Result<Reply, Error>) {
        if !self.waiting && matches!(result, Ok(Reply::Options(_) | Reply::Reviewed(_))) {
            return;
        }
        self.waiting = false;
        match result {
            Ok(Reply::Options(options)) => self.options = Some(options),
            Ok(Reply::Reviewed(plan)) => self.review = Some(plan),
            Ok(Reply::Deleted) => {
                self.message = Some(Text::GitDeleted);
                self.options = None;
            }
            Ok(Reply::Pushed) => {
                self.message = Some(Text::GitPushed);
                self.options = None;
            }
            Ok(Reply::Pulled) => {
                self.message = Some(Text::GitPulled);
                self.options = None;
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
    pub fn footer(&mut self, ui: &mut Ui, lang: Language, data: Option<&Snapshot>, busy: bool) -> bool {
        let mut refresh = false;
        if let Some(data) = data {
            let [down, up] = counts(data);
            let hint = data.upstream.as_deref().unwrap_or(lang.text(Text::GitNoTracking));
            for (slot, action, count, key, icon) in [
                (
                    0,
                    None,
                    String::new(),
                    Text::RefreshExplorer,
                    app_assets::icon!("layout/status-bar/git-refresh.svg"),
                ),
                (
                    1,
                    Some(Operation::Pull),
                    down,
                    Text::GitPull,
                    app_assets::icon!("layout/status-bar/git-incoming.svg"),
                ),
                (
                    2,
                    Some(Operation::Push),
                    up,
                    Text::GitPush,
                    app_assets::icon!("layout/status-bar/git-outgoing.svg"),
                ),
            ] {
                let label = lang.text(key);
                let enabled = !busy && (action.is_none() || data.head.is_some() && data.branch.is_some());
                let font = egui::TextStyle::Body.resolve(ui.style());
                let muted = app_design::theme::Palette::of(ui.ctx()).muted;
                let galley = ui.painter().layout_no_wrap(count.clone(), font, muted);
                let size = egui::vec2((galley.size().x + 19.).max(22.), 22.);
                let button = ui
                    .add_enabled(enabled, Button::new("").frame(false).min_size(size))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if action.is_some() {
                        format!("{label} · {hint}")
                    } else {
                        label.to_owned()
                    })
                    .on_disabled_hover_text(lang.text(if busy {
                        Text::GitBusy
                    } else if data.head.is_none() {
                        Text::GitUnborn
                    } else {
                        Text::GitDetached
                    }));
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, enabled, format!("{label} {count}").trim_end())
                });
                let color = if button.hovered() || button.has_focus() {
                    let palette = app_design::theme::Palette::of(ui.ctx());
                    ui.painter().rect_filled(button.rect, 4., palette.control_hover);
                    palette.foreground
                } else {
                    muted
                };
                let center = button.rect.center();
                if action.is_some() {
                    let pos = egui::pos2(button.rect.left() + 2., center.y - galley.size().y / 2.);
                    ui.painter().galley_with_override_text_color(pos, galley, color);
                }
                let side = if action.is_some() { 12. } else { 15. };
                let rect = egui::Rect::from_center_size(
                    if action.is_some() {
                        egui::pos2(button.rect.right() - 8., center.y)
                    } else {
                        center
                    },
                    egui::vec2(side, side),
                );
                crate::ide::svg::paint_icon(ui, &mut self.icons[slot], icon, 16., rect, color);
                if button.clicked_by(PointerButton::Primary) {
                    button.surrender_focus()
                }
                if button.clicked() {
                    if let Some(op) = action {
                        if let Some(target) = Target::active(data, op) {
                            self.begin(target)
                        }
                    } else {
                        refresh = true
                    }
                }
            }
        }
        self.dialog(ui, lang, data);
        refresh
    }

    fn dialog(&mut self, ui: &mut Ui, lang: Language, data: Option<&Snapshot>) {
        if self.options.is_none() && self.message.is_none() && !self.waiting {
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
                if self.options.is_some()
                    && !matches!(msg, Text::GitTrackFailed | Text::GitPartialDelete)
                    && ui.button(lang.text(Text::GitRetry)).clicked()
                {
                    self.message = None;
                    self.review = None;
                }
            } else if let Some(plan) = &self.review {
                if confirmation(ui, lang, plan) {
                    self.job = self.review.take().map(Job::Confirm);
                    self.waiting = true;
                }
            } else if let Some(choice) = &mut self.options
                && let Some(job) = destination(ui, lang, choice, data)
            {
                self.job = Some(job);
                self.waiting = true;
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
                icons: std::mem::take(&mut self.icons),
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
    let button = ui.push_id("confirm-git", |ui| ui.button(lang.text(label))).inner;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_is_distinct_from_zero_and_untracked() {
        let mut s = Snapshot {
            operation_pending: false,
            repository: app_git::Repository {
                root: ".".into(),
                git_dir: ".".into(),
                common_dir: ".".into(),
            },
            head: None,
            branch: None,
            upstream: None,
            ahead_behind: None,
            changes: vec![],
        };
        assert_eq!(counts(&s), ["–", "–"]);
        s.upstream = Some("team/main".into());
        assert_eq!(counts(&s), ["?", "?"]);
        s.ahead_behind = Some((0, 3));
        assert_eq!(counts(&s), ["3", "0"]);
    }
}
