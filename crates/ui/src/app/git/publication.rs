use super::{Completion, Coordinator, GitStatus, GitView};
use crate::ide::Ide;
use app_account::github::{Connection, Error as LoginError, GitAccess, Update, VERIFICATION_URL};
use app_git::{
    Error,
    remotes::{Failure, PendingPush},
};
use app_i18n::Text;
use eframe::egui;
use std::sync::{Arc, atomic::Ordering, mpsc};

#[derive(Default)]
pub(super) struct Publication {
    pub(super) pending: Option<Box<PendingPush>>,
    connection: Option<Connection>,
    pub(super) sending: Option<String>,
    feedback: Option<(Text, String)>,
}

impl Publication {
    pub(super) fn finished(&mut self, view: &mut GitView) {
        let Some(destination) = self.sending.take() else { return };
        let message = match view.notice.take() {
            Some(Text::GitPermission) => Text::GithubWriteDenied,
            Some(Text::GitAuthFailed) => Text::GithubReconnect,
            Some(other) => other,
            None => Text::GitPushUnknown,
        };
        if !matches!(
            message,
            Text::GitPublished | Text::GitPushed | Text::GitUpToDate | Text::GitTracked
        ) {
            view.notice = Some(message);
        }
        self.feedback = Some((message, destination));
    }

    fn stop(&mut self, ide: &mut Ide, error: Option<Text>) {
        self.connection = None;
        self.pending = None;
        ide.clear_publication();
        let view = ide.git();
        view.pushing = false;
        view.busy = false;
        view.picker.busy = false;
        view.refresh = true;
        view.notice = error;
        if let Some(message) = error {
            ide.publication_result(message, String::new());
        }
    }
}

impl Coordinator {
    pub(in crate::app) fn update_publication(
        &mut self,
        ctx: &egui::Context,
        ide: &mut Ide,
        project: &app_project::Session,
        profile: Option<(&str, &str)>,
        other_action: bool,
    ) {
        if let Some((message, destination)) = self.publication.feedback.take() {
            ide.clear_publication();
            ide.publication_result(message, destination);
            ctx.request_repaint();
        }
        let Some(plan) = &self.publication.pending else {
            if self.publication.sending.is_none() && ide.clear_publication() {
                ctx.request_repaint();
            }
            return;
        };
        let Some((origin, profile)) = profile else {
            self.publication.stop(ide, None);
            return;
        };
        let cancel = std::mem::take(&mut ide.git().cancel);
        let card = ide.publication().get_or_insert_with(Default::default);
        if other_action || card.cancel || cancel || self.cancel.load(Ordering::Acquire) {
            self.publication.stop(ide, None);
            ctx.request_repaint();
            return;
        }
        if self.publication.connection.is_none() {
            let wake = self.wake.clone();
            match Connection::for_push(origin, profile, plan.url(), move || wake()) {
                Ok(connection) => self.publication.connection = Some(connection),
                Err(error) => {
                    self.publication.stop(ide, Some(crate::app::github_message(error)));
                    ctx.request_repaint();
                    return;
                }
            }
            ctx.request_repaint();
        }
        while let Some(update) = self.publication.connection.as_ref().and_then(Connection::poll) {
            ctx.request_repaint();
            match update {
                Update::UserCode(code) => card.received(code),
                Update::Setup(setup) => card.setup(setup.repository(), setup.url(), setup.installing()),
                #[cfg(debug_assertions)]
                Update::Forgotten => {
                    self.publication.stop(ide, Some(Text::GithubMalformed));
                    return;
                }
                Update::Finished(result) => {
                    let error = result.err().unwrap_or(LoginError::Malformed);
                    let message = match error {
                        LoginError::Reauthorize => Some(Text::GithubReconnect),
                        LoginError::Cancelled => None,
                        _ => Some(crate::app::github_message(error)),
                    };
                    self.publication.stop(ide, message);
                    return;
                }
                Update::Authorized(access) => {
                    card.publishing(plan.destination());
                    self.publication.connection = None;
                    if project.mutating() || project.status() == app_project::OpenStatus::Opening {
                        self.publication.stop(ide, Some(Text::GitBlocked));
                    } else if let Some(tree) = project.tree() {
                        if self.resume_push(tree, access).is_err() {
                            self.publication.stop(ide, Some(Text::GitRemoteError));
                        }
                    } else {
                        self.publication.stop(ide, None);
                    }
                    return;
                }
            }
        }
        if std::mem::take(&mut card.open_link) {
            ctx.open_url(egui::OpenUrl::new_tab(card.setup_url().unwrap_or(VERIFICATION_URL)));
        }
        if std::mem::take(&mut card.check_access)
            && let Some(connection) = &self.publication.connection
        {
            connection.check_access();
        }
    }

    fn resume_push(&mut self, tree: &app_project::Tree, access: GitAccess) -> Result<(), ()> {
        let plan = self.publication.pending.take().ok_or(())?;
        let destination = plan.destination();
        let path = tree.root_path().to_owned();
        let wake = self.wake.clone();
        let cancel = Arc::clone(&self.cancel);
        let (tx, rx) = mpsc::sync_channel(1);
        self.writes
            .submit(move |token| {
                let stop = || token.cancelled() || cancel.load(Ordering::Acquire);
                let url = plan.url().to_owned();
                let reply = access
                    .run(&url, |authorize| plan.resume(&path, &stop, authorize))
                    .unwrap_or(Err(Error::Remote(Failure::AccountUnavailable)));
                let status =
                    app_git::inspect(&path, &|| token.cancelled(), |_| {}).map(|s| GitStatus::prepare(s, &path));
                if tx
                    .send(Completion {
                        reset_review: None,
                        reset: false,
                        remote: Some(reply),
                        publish: None,
                        commit: false,
                        outcome: Ok(()),
                        status,
                    })
                    .is_ok()
                {
                    wake();
                }
            })
            .map_err(|_| ())?;
        self.publication.sending = Some(destination);
        self.writing = Some(rx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_cancel_clears_pending_controls_without_a_success_or_error() {
        let mut ide = Ide::default();
        let mut publication = Publication::default();
        ide.git().busy = true;
        ide.git().pushing = true;
        ide.git().picker.busy = true;
        *ide.publication() = Some(Default::default());
        publication.stop(&mut ide, None);
        assert!(ide.publication().is_none() && publication.feedback.is_none());
        let view = ide.git();
        assert!(!view.busy && !view.pushing && !view.picker.busy);
        assert!(view.notice.is_none() && view.take_action(|_| false).is_none());
    }

    #[test]
    fn github_completion_never_schedules_another_push() {
        for (notice, expected) in [
            (Text::GitPublished, Text::GitPublished),
            (Text::GitPushUnknown, Text::GitPushUnknown),
            (Text::GitPermission, Text::GithubWriteDenied),
            (Text::GitNotFound, Text::GitNotFound),
            (Text::GitAuthFailed, Text::GithubReconnect),
            (Text::GitTargetChanged, Text::GitTargetChanged),
        ] {
            let mut view = GitView::default();
            view.notice = Some(notice);
            let mut publication = Publication {
                sending: Some("topic → origin/topic".into()),
                ..Default::default()
            };
            publication.finished(&mut view);
            assert_eq!(publication.feedback.take().unwrap().0, expected);
            publication.finished(&mut view);
            assert!(publication.pending.is_none() && publication.feedback.is_none());
            assert!(view.take_action(|_| false).is_none());
            assert_eq!(view.notice, (expected != Text::GitPublished).then_some(expected));
        }
    }
}
