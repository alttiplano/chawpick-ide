use crate::ide::{AgentView, CliAction};
use app_agents_cli::{
    Detector, Unavailable,
    updates::{self, Error, Offer, Report, Stage},
};
use app_i18n::Text;
use app_preferences::Agent;
use eframe::egui;
use std::{collections::BTreeSet, path::Path, sync::mpsc, time::Instant};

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

type Scanned = (Agent, Result<(), Unavailable>, Option<Report>);

struct Scan {
    rx: mpsc::Receiver<Scanned>,
    // A user action during discovery supersedes the background result for that agent.
    skip: BTreeSet<Agent>,
}

pub(super) struct Updates {
    background: app_tasks::Group,
    receipts: app_tasks::Group,
    scan: Option<Scan>,
    next: Option<Instant>,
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
            // A slow provider must leave both shared workers available to the editor.
            background: app_tasks::Executor::new(1).group(app_tasks::Priority::Background, 1),
            scan: None,
            next: None,
            receipts: executor.group(app_tasks::Priority::Background, 4),
            jobs: executor.group(app_tasks::Priority::Background, 1),
            active: None,
            deferred: None,
        }
    }
    pub fn reset(&mut self) {
        self.background.cancel();
        self.scan = None;
        self.next = None;
        self.jobs.cancel();
        self.deferred = None;
        self.active = None;
    }
    pub fn installing(&self, agent: Agent) -> bool {
        self.active.as_ref().is_some_and(|j| j.installing && j.agent == agent)
    }

    pub fn schedule(&mut self, ctx: &egui::Context, project: Option<&Path>) {
        let now = Instant::now();
        if let Some(next) = self.next
            && now < next
        {
            ctx.request_repaint_after(next.duration_since(now));
            return;
        }
        if self.scan.is_some() {
            return;
        }
        let (send, rx) = mpsc::channel();
        let root = project.map(Path::to_owned);
        let wake = ctx.clone();
        let mut skip = BTreeSet::new();
        if let Some(job) = &self.active {
            skip.insert(job.agent);
        }
        if let Some(offer) = &self.deferred {
            skip.insert(offer.agent());
        }
        let ignored = skip.clone();
        let refresh = self.next.is_some();
        let result = self.background.submit(move |token| {
            if let Ok(d) = Detector::new(root.as_deref()) {
                for (agent, _, _) in app_settings::AGENTS {
                    if token.cancelled() {
                        break;
                    }
                    if !updates::supported(agent) || ignored.contains(&agent) {
                        continue;
                    }
                    let status = d.agent(agent).map(|_| ());
                    let report = if status.is_ok() {
                        updates::check(&d, agent, refresh, &|| token.cancelled())
                    } else {
                        None
                    };
                    if token.cancelled() || send.send((agent, status, report)).is_err() {
                        break;
                    }
                    wake.request_repaint();
                }
            }
            drop(send);
            wake.request_repaint();
        });
        if result.is_ok() {
            self.scan = Some(Scan { rx, skip });
        }
        let delay = if result.is_ok() {
            updates::INTERVAL
        } else {
            std::time::Duration::from_secs(60)
        };
        self.next = Some(now + delay);
        ctx.request_repaint_after(delay);
    }

    fn poll_scan(&mut self, view: &mut AgentView) {
        let Some(scan) = &self.scan else { return };
        loop {
            match scan.rx.try_recv() {
                Ok((agent, status, report)) => {
                    if scan.skip.contains(&agent) {
                        continue;
                    }
                    view.availability.insert(agent, status);
                    if let Some(report) = report {
                        view.updates.reports.insert(agent, report);
                    } else {
                        view.updates.reports.remove(&agent);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    break;
                }
            }
        }
    }

    pub fn poll(&mut self, view: &mut AgentView) {
        self.poll_scan(view);
        view.updates.scanning = self.scan.is_some();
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
        let shown = std::mem::take(&mut view.updates.shown);
        if !shown.is_empty() {
            let root = project.map(Path::to_owned);
            let _ = self.receipts.submit(move |token| {
                if let Ok(d) = Detector::new(root.as_deref()) {
                    for (agent, version) in shown {
                        if token.cancelled() {
                            break;
                        }
                        let _ = updates::remember(&d, agent, &version);
                    }
                }
            });
        }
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
        let (agent, install) = match action {
            Some(CliAction::Check(agent)) => {
                if let Some(scan) = &mut self.scan {
                    scan.skip.insert(agent);
                }
                (agent, None)
            }
            Some(CliAction::Cancel) => return,
            Some(CliAction::Apply(offer)) => {
                let agent = offer.agent();
                if view.updates.reports.get(&agent).and_then(|r| r.offer.as_ref()) != Some(&*offer) {
                    fail(view, agent, Error::Changed);
                    return;
                }
                if let Some(scan) = &mut self.scan {
                    scan.skip.insert(agent);
                }
                if view.busy(agent) {
                    self.deferred = Some(offer);
                    if view.updates.progress.is_none() {
                        ctx.request_repaint();
                    }
                    view.updates.progress = Some((agent, Text::CliDeferred));
                    return;
                }
                (agent, Some(offer))
            }
            None => return,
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
                        let report = updates::check(&d, agent, true, &|| token.cancelled())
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
    fn background_results_do_not_overwrite_manual_work_or_reach_a_new_profile() {
        let mut owner = Updates::new(&app_tasks::Executor::default());
        let ctx = egui::Context::default();
        let mut view = AgentView::default();
        let (tx, rx) = mpsc::channel();
        owner.scan = Some(Scan {
            rx,
            skip: BTreeSet::from([Agent::Qwen]),
        });
        owner.next = Some(Instant::now() + updates::INTERVAL);
        owner.schedule(&ctx, None);
        tx.send((Agent::Qwen, Ok(()), Some(updates::simulated_update())))
            .unwrap();
        tx.send((Agent::Codex, Ok(()), Some(updates::simulated_update())))
            .unwrap();
        owner.poll(&mut view);
        assert_eq!(view.updates.reports.len(), 1);
        assert!(view.updates.reports[&Agent::Codex].update());
        assert!(!view.visible);
        owner.reset();
        assert!(tx.send((Agent::Codex, Ok(()), None)).is_err());
        assert!(owner.next.is_none());
    }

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
