use crate::ide::{AgentView, CliAction};
use app_agents_cli::{
    Detector, Unavailable,
    updates::{self, Error, Offer, Report, Stage},
};
use app_i18n::Text;
use app_preferences::Agent;
use eframe::egui;
use std::{path::Path, sync::mpsc};

struct Job {
    agent: Agent,
    installing: bool,
    rx: mpsc::Receiver<Event>,
}
enum Event {
    Progress(Stage),
    Failed(Error),
    Finished(Box<Report>, Result<(), Unavailable>),
}

pub(super) struct Updates {
    jobs: app_tasks::Group,
    active: Option<Job>,
    deferred: Option<Box<Offer>>,
}

fn fail(view: &mut AgentView, agent: Agent, error: Error) {
    let r = view
        .updates
        .reports
        .entry(agent)
        .or_insert_with(|| Report::failed(error));
    r.error = Some(error);
    r.offer = None;
    view.updates.progress = None;
}

impl Updates {
    pub fn new(executor: &app_tasks::Executor) -> Self {
        Self {
            jobs: executor.group(app_tasks::Priority::Background, 1),
            active: None,
            deferred: None,
        }
    }
    pub fn reset(&mut self) {
        self.jobs.cancel();
        self.deferred = None;
        self.active = None;
    }
    pub fn installing(&self, agent: Agent) -> bool {
        self.active.as_ref().is_some_and(|j| j.installing && j.agent == agent)
    }

    pub fn poll(&mut self, view: &mut AgentView) {
        let Some(job) = &self.active else { return };
        loop {
            match job.rx.try_recv() {
                Ok(Event::Progress(stage)) => {
                    view.updates.progress = Some((
                        job.agent,
                        match stage {
                            Stage::Installing => Text::CliDownloading,
                            Stage::Verifying => Text::CliVerifying,
                        },
                    ));
                    continue;
                }
                Ok(Event::Failed(error)) => fail(view, job.agent, error),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => fail(view, job.agent, Error::Cancelled),
                Ok(Event::Finished(report, status)) => {
                    view.availability.insert(job.agent, status);
                    view.updates.reports.insert(job.agent, *report);
                    view.updates.progress = None;
                }
            }
            break;
        }
        self.active = None;
    }
    pub fn dispatch(&mut self, ctx: &egui::Context, view: &mut AgentView, project: Option<&Path>) {
        let action = view.updates.action.take();
        if self.active.is_some() {
            if matches!(action, Some(CliAction::Cancel)) {
                self.jobs.cancel();
                ctx.request_repaint();
            }
            return;
        }
        let action = if let Some(offer) = self.deferred.take() {
            if matches!(action, Some(CliAction::Cancel)) {
                fail(view, offer.agent(), Error::Cancelled);
                ctx.request_repaint();
                return;
            }
            Some(CliAction::Apply(offer))
        } else {
            action
        };
        let (agent, explicit, install) = match action {
            Some(CliAction::Check(agent)) => (agent, true, None),
            Some(CliAction::Cancel) => return,
            Some(CliAction::Apply(offer)) => {
                let agent = offer.agent();
                if view.updates.reports.get(&agent).and_then(|r| r.offer.as_ref()) != Some(&*offer) {
                    fail(view, agent, Error::Changed);
                    return;
                }
                if view.busy(agent) {
                    self.deferred = Some(offer);
                    if view.updates.progress.is_none() {
                        ctx.request_repaint();
                    }
                    view.updates.progress = Some((agent, Text::CliDeferred));
                    return;
                }
                (agent, true, Some(offer))
            }
            None => {
                if !view.visible {
                    return;
                }
                let Some(agent) = view.availability.iter().find_map(|(&agent, status)| {
                    (status.is_ok()
                        && updates::supported(agent)
                        && view
                            .updates
                            .reports
                            .get(&agent)
                            .is_none_or(|r| r.error.is_none() && r.expired()))
                    .then_some(agent)
                }) else {
                    return;
                };
                (agent, false, None)
            }
        };
        let installing = install.is_some();
        let (send, rx) = mpsc::channel();
        let wake = ctx.clone();
        let root = project.map(Path::to_owned);
        if self
            .jobs
            .submit(move |token| {
                let emit = |event| {
                    if send.send(event).is_ok() {
                        wake.request_repaint();
                    }
                };
                if let Some(offer) = install {
                    let outcome = updates::install(&offer, root.as_deref(), &|| token.cancelled(), |stage| {
                        emit(Event::Progress(stage))
                    });
                    emit(match outcome {
                        Ok(report) => Event::Finished(Box::new(report), Ok(())),
                        Err(error) => Event::Failed(error),
                    });
                    return;
                }
                let (report, status) = match Detector::new(root.as_deref()) {
                    Ok(d) => {
                        let report = updates::check(&d, agent, explicit, &|| token.cancelled())
                            .unwrap_or_else(|| Report::failed(Error::Changed));
                        (report, d.agent(agent).map(|_| ()))
                    }
                    Err(e) => (Report::failed(Error::Changed), Err(e)),
                };
                if token.cancelled() {
                    emit(Event::Failed(Error::Cancelled));
                } else {
                    emit(Event::Finished(Box::new(report), status));
                }
            })
            .is_ok()
        {
            self.active = Some(Job { agent, rx, installing });
            view.updates.progress = Some((agent, Text::CliChecking));
        } else {
            fail(view, agent, Error::Changed);
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_confirmation_rechecks_busy_state_cancel_and_profile_reset() {
        let mut owner = Updates::new(&app_tasks::Executor::default());
        let mut view = AgentView::default();
        let ctx = egui::Context::default();
        let agent = Agent::Codex;
        let request = |view: &mut AgentView| {
            let report = updates::simulated_update();
            view.updates.action = Some(CliAction::Apply(Box::new(report.offer.clone().unwrap())));
            view.updates.reports.insert(agent, report);
        };
        view.starting = true;
        request(&mut view);
        for _ in 0..2 {
            owner.dispatch(&ctx, &mut view, None);
            assert_eq!(view.updates.progress, Some((agent, Text::CliDeferred)));
            assert!(owner.active.is_none());
        }
        view.updates.action = Some(CliAction::Cancel);
        owner.dispatch(&ctx, &mut view, None);
        assert!(owner.deferred.is_none());
        assert_eq!(view.updates.reports[&agent].error, Some(Error::Cancelled));
        request(&mut view);
        owner.dispatch(&ctx, &mut view, None);
        view.starting = false;
        view.updates.reports.clear();
        owner.dispatch(&ctx, &mut view, None);
        assert!(owner.active.is_none());
        assert_eq!(view.updates.reports[&agent].error, Some(Error::Changed));
        let (tx, rx) = mpsc::channel();
        owner.active = Some(Job {
            agent,
            rx,
            installing: true,
        });
        tx.send(Event::Progress(Stage::Installing)).unwrap();
        owner.poll(&mut view);
        assert_eq!(view.updates.progress, Some((agent, Text::CliDownloading)));
        assert!(owner.installing(agent));
        view.updates.action = Some(CliAction::Check(agent));
        owner.dispatch(&ctx, &mut view, None);
        assert!(owner.installing(agent));
        owner.reset();
        assert!(tx.send(Event::Progress(Stage::Verifying)).is_err());
        let mut next = AgentView::default();
        owner.poll(&mut next);
        assert!(next.updates.reports.is_empty());
        assert!(next.updates.progress.is_none());
    }
}
