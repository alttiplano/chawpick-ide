use app_design::{components::confirmation, theme::Palette};
use app_git::{
    Branch, Repository, Snapshot,
    remotes::{Addition, Destination, Job},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Id, PointerButton, Ui};

pub(super) enum Action {
    Editing,
    Dismiss,
    Changed,
    Publish(Box<Job>),
}

pub(super) struct Form {
    repository: Repository,
    branch: Branch,
    destination: Option<Box<Destination>>,
    url: String,
    plan: Option<Addition>,
    invalid: bool,
    focus_field: bool,
    trigger: Option<Id>,
}

impl Form {
    pub fn new(repository: Repository, branch: Branch, trigger: Option<Id>) -> Self {
        Self {
            repository,
            branch,
            destination: None,
            url: String::new(),
            plan: None,
            invalid: false,
            focus_field: trigger.is_some(),
            trigger,
        }
    }

    pub fn existing(destination: Box<Destination>, trigger: Option<Id>) -> Self {
        let mut form = Self::new(
            destination.repository().clone(),
            destination.choice().target.source.clone(),
            trigger,
        );
        form.destination = Some(destination);
        form
    }

    fn remote(&self) -> &str {
        self.destination.as_ref().map_or("origin", |d| &d.choice().remote)
    }

    fn submit(&mut self) -> Action {
        let replacement = self.plan.take();
        let job = if self.destination.is_some() && !self.url.trim().is_empty() && replacement.is_none() {
            None
        } else if let Some(destination) = self.destination.take() {
            Some(Job::RetryPush(destination, replacement))
        } else {
            replacement.map(|plan| Job::PublishOrigin(self.branch.clone(), plan))
        };
        if let Some(job) = job {
            return Action::Publish(Box::new(job));
        }
        self.invalid = true;
        Action::Editing
    }

    pub fn show(&mut self, ui: &Ui, lang: Language, data: Option<&Snapshot>) -> Action {
        if !data.is_some_and(|data| {
            data.repository == self.repository
                && data.branch.as_ref() == Some(&self.branch.name)
                && data.head.as_ref() == Some(&self.branch.oid)
                && data.upstream.is_some() == self.destination.as_ref().is_some_and(|d| d.choice().tracked)
        }) {
            return Action::Changed;
        }
        let publish = data.is_some_and(|data| data.ahead_behind.is_none() || data.upstream.is_none())
            || self.destination.as_ref().is_some_and(|d| d.missing_branch());
        let ctx = ui.ctx();
        let modal = egui::Modal::new(Id::unique("git-publish-origin"))
            .frame(confirmation::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(360_f32.min(ctx.content_rect().width() - 56.));
                ui.heading(lang.text(if publish { Text::GitPublish } else { Text::GitReview }));
                ui.add_space(4.);
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 160.).max(64.))
                    .show(ui, |ui| self.details(ui, lang));
                let action = if self.destination.is_some() && !self.url.trim().is_empty() {
                    Text::GitSavePush
                } else if publish {
                    Text::GitPublish
                } else {
                    Text::GitSend
                };
                let [cancel, publish] = confirmation::accent_actions(ui, lang.text(Text::Cancel), lang.text(action));
                confirmation::focus_ring(ui, &cancel);
                confirmation::focus_ring(ui, &publish);
                if cancel.clicked_by(PointerButton::Primary) {
                    cancel.surrender_focus();
                }
                if cancel.clicked() {
                    return Action::Dismiss;
                }
                if super::confirmed(ui, &publish) {
                    return self.submit();
                }
                Action::Editing
            });
        if modal.should_close() || matches!(modal.inner, Action::Dismiss) {
            if let Some(trigger) = self.trigger
                && !ctx.input(|i| i.pointer.any_click())
            {
                ctx.memory_mut(|m| m.request_focus(trigger));
            }
            return Action::Dismiss;
        }
        modal.inner
    }

    fn details(&mut self, ui: &mut Ui, lang: Language) {
        let palette = Palette::of(ui.ctx());
        let key = if let Some(destination) = &self.destination {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(destination.url().unwrap_or(lang.text(Text::GitUrlHidden))).monospace(),
                )
                .wrap(),
            );
            ui.add_space(4.);
            ui.colored_label(palette.muted, lang.text(Text::GitReplaceHint));
            Text::GitReplaceUrl
        } else {
            ui.colored_label(palette.muted, lang.text(Text::GitPublishOrigin));
            Text::GitRemoteUrl
        };
        ui.add_space(12.);
        let label = ui.label(lang.text(key));
        let mut edit = egui::TextEdit::singleline(&mut self.url)
            .desired_width(ui.available_width())
            .password(true)
            .show(ui);
        edit.state.clear_undoer();
        edit.state.store(ui.ctx(), edit.response.id);
        let field = edit.response.response.labelled_by(label.id);
        if self.focus_field && !ui.is_sizing_pass() {
            field.request_focus();
            self.focus_field = false;
        }
        if field.changed() {
            self.invalid = false;
            self.plan = Addition::new(&self.repository, self.remote(), self.url.trim());
        }
        // Only display an address after checking it for embedded credentials.
        if self.plan.is_some() {
            ui.add(egui::Label::new(egui::RichText::new(self.url.trim()).monospace()).wrap());
        } else if self.invalid {
            ui.colored_label(palette.danger, lang.text(Text::GitPublishInvalid));
        }
        ui.add_space(8.);
        ui.label(lang.text_with(Text::GitSource, &[("branch", &self.branch.name)]));
        if let Some(destination) = &self.destination {
            ui.label(lang.text_with(Text::GitRemoteBranch, &[("branch", &destination.choice().destination)]));
        }
        ui.horizontal(|ui| {
            ui.label(lang.text(Text::GitRemote));
            ui.monospace(self.remote());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::Remote;
    use super::*;
    use crate::ide::components::branch_picker::tests::snapshot;
    use crate::test_support::{Widget, Window, find, press};
    use app_git::remotes::{Job, Operation, Reply, Target};
    use app_window::test_support::pointer;
    use egui::{Event, Key, Role};

    fn open(remote: &mut Remote, data: &Snapshot, focus: Option<Id>) {
        remote.push_active(focus);
        assert!(matches!(remote.job.take(), Some(Job::PushActive)));
        let source = Target::active(data, Operation::Push).unwrap().source;
        assert!(
            remote
                .finish_push(Ok(Reply::NeedsOrigin(data.repository.clone(), source)))
                .is_none()
        );
    }

    fn confirm(widgets: &[Widget], lang: Language) -> egui::Pos2 {
        widgets
            .iter()
            .find(|w| w.role == Role::Button && w.text == lang.text(Text::GitPublish))
            .unwrap()
            .rect
            .center()
    }

    #[test]
    fn one_url_and_one_confirmation_publish_without_a_separate_add_remote_step() {
        let data = snapshot();
        for lang in Language::ALL {
            let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
            let mut remote = Remote::default();
            open(&mut remote, &data, None);
            window.set_theme(egui::Theme::Light);
            window.frame(vec![], |ui| remote.dialog(ui, lang, Some(&data)));
            window.resize(app_window::MIN_SIZE, 1., 1.);
            window.set_theme(egui::Theme::Dark);
            let mut draw = |events| window.frame(events, |ui| remote.dialog(ui, lang, Some(&data)));
            draw(vec![]);
            let widgets = draw(vec![]);
            find(&widgets, "origin");
            find(&widgets, lang.text(Text::GitRemoteUrl));
            assert!(!widgets.iter().any(|w| w.text == lang.text(Text::GitRemoteName)));
            let field = widgets
                .iter()
                .find(|w| w.role == Role::PasswordInput)
                .unwrap()
                .rect
                .center();
            for down in [true, false] {
                draw(pointer(field, Some(down)));
            }
            let url = "https://code.example/org/repo.git";
            draw(vec![Event::Paste(format!(" {url} "))]);
            let widgets = draw(vec![]);
            find(&widgets, url);
            let button = confirm(&widgets, lang);
            assert!(window.screen().contains(button));
            for down in [true, false, true, false] {
                draw(pointer(button, Some(down)));
            }
            assert!(draw(vec![]).is_empty());
            let Some(Job::PublishOrigin(source, plan)) = remote.job.take() else {
                panic!("missing publication")
            };
            assert_eq!(source.name, "main");
            assert_eq!(source.oid, "abc");
            assert!(plan == Addition::new(&data.repository, "origin", url).unwrap());
            assert!(window.context().memory(|m| m.focused().is_none()));
            assert_eq!(remote.finish_push(Ok(Reply::Published)), Some(Text::GitPublished));
            assert!(remote.job.is_none());
        }
    }

    #[test]
    fn long_ssh_addresses_leave_the_actions_reachable_at_minimum_size() {
        let window = Window::new(app_window::MIN_SIZE, 1.25, 1.);
        let lang = Language::Spanish;
        let data = snapshot();
        let mut remote = Remote::default();
        open(&mut remote, &data, Some(Id::unique("publish")));
        let mut draw = |events| window.frame(events, |ui| remote.dialog(ui, lang, Some(&data)));
        draw(vec![]);
        draw(vec![]);
        let url = format!("git@code.example:{}repo.git", "group/".repeat(90));
        draw(vec![Event::Paste(url)]);
        draw(vec![]);
        let widgets = draw(vec![]);
        let pos = confirm(&widgets, lang);
        assert!(window.screen().contains(pos));
        for down in [true, false] {
            draw(pointer(pos, Some(down)));
        }
        assert!(matches!(remote.job, Some(Job::PublishOrigin(..))));
    }

    #[test]
    fn invalid_urls_cancellation_and_stale_commits_never_publish() {
        let mut data = snapshot();
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let lang = Language::English;
        let mut remote = Remote::default();
        let trigger = Id::unique("test-publish");
        let draw = |remote: &mut Remote, data: &Snapshot, events| {
            window.frame(events, |ui| {
                ui.interact(ui.available_rect_before_wrap(), trigger, egui::Sense::click());
                remote.dialog(ui, lang, Some(data));
            })
        };
        open(&mut remote, &data, Some(trigger));
        draw(&mut remote, &data, vec![]);
        draw(&mut remote, &data, vec![]);
        assert!(window.context().text_edit_focused());
        draw(&mut remote, &data, vec![Event::Paste("git remote add origin".into())]);
        let pos = confirm(&draw(&mut remote, &data, vec![]), lang);
        for down in [true, false] {
            draw(&mut remote, &data, pointer(pos, Some(down)));
        }
        find(&draw(&mut remote, &data, vec![]), lang.text(Text::GitPublishInvalid));
        assert!(remote.job.is_none());
        draw(&mut remote, &data, press(Key::Escape));
        assert!(window.context().memory(|m| m.has_focus(trigger)));
        assert!(remote.job.is_none());

        open(&mut remote, &data, None);
        draw(&mut remote, &data, vec![]);
        let cancel = find(&draw(&mut remote, &data, vec![]), lang.text(Text::Cancel))
            .rect
            .center();
        for down in [true, false] {
            draw(&mut remote, &data, pointer(cancel, Some(down)));
        }
        assert!(remote.publication.is_none() && remote.job.is_none());
        assert!(window.context().memory(|m| m.focused().is_none()));

        open(&mut remote, &data, None);
        data.head = Some("other".into());
        draw(&mut remote, &data, vec![]);
        assert!(remote.job.is_none());
        assert_eq!(remote.message, Some(Text::GitBranchChanged));
    }
}
