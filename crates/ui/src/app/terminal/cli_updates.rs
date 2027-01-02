use crate::ide::{AgentView, CliAction};
use app_agents_cli::{
    Detector, Unavailable,
    updates::{self, Error, Offer, Report, Stage},
};
use app_i18n::Text;
use app_preferences::Agent;
use eframe::egui;
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Arc, Mutex, OnceLock, mpsc},
    time::{Duration, Instant},
};

struct Job {
    agent: Agent,
    installing: bool,
    rx: mpsc::Receiver<Event>,
}
enum Event {
    Progress(Stage),
    Finished(Result<(), Unavailable>, Option<Box<Report>>),
    Failed(Error),
}

type Scanned = (Agent, Result<(), Unavailable>, Option<Report>);

const SCAN_WORKERS: usize = 3;

enum ScanEvent {
    Restored(Vec<(Agent, Report)>),
    Checked(Vec<Scanned>),
}

struct Scan {
    pending: Vec<Scanned>,
    rx: mpsc::Receiver<ScanEvent>,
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
    if let Some(request) = view.updates.first_install.take() {
        view.updates.failures.insert(agent, (request, error));
        if error != Error::Cancelled {
            view.updates.show_failure = Some(agent);
        }
        view.updates.progress = None;
        return;
    }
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
            background: app_tasks::Executor::new(SCAN_WORKERS).group(app_tasks::Priority::Background, SCAN_WORKERS),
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
        let mut skip = BTreeSet::new();
        if let Some(job) = &self.active {
            skip.insert(job.agent);
        }
        if let Some(offer) = &self.deferred {
            skip.insert(offer.agent());
        }
        let agents = AgentView::LAUNCHER_AGENTS
            .into_iter()
            .filter(|a| updates::supported(*a) && !skip.contains(a))
            .collect::<Vec<_>>();
        let restore = self.next.is_none();
        let agents = Arc::new(agents);
        let queue = Arc::new(Mutex::new(0..agents.len()));
        let detector = Arc::new(OnceLock::new());
        let mut started = false;
        for _ in 0..SCAN_WORKERS {
            let root = project.map(Path::to_owned);
            let (wake, send) = (ctx.clone(), send.clone());
            let (queue, detector, agents) = (queue.clone(), detector.clone(), agents.clone());
            let result = self.background.submit(move |token| {
                let detector = detector.get_or_init(|| {
                    let d = Detector::new(root.as_deref())?;
                    if restore {
                        let reports = agents
                            .iter()
                            .copied()
                            .take_while(|_| !token.cancelled())
                            .filter_map(|a| updates::restore(&d, a).map(|r| (a, r)))
                            .collect::<Vec<_>>();
                        if !reports.is_empty() && send.send(ScanEvent::Restored(reports)).is_ok() {
                            wake.request_repaint();
                        }
                    }
                    Ok::<_, Unavailable>(d)
                });
                if let Ok(d) = detector {
                    let mut checked = Vec::new();
                    while !token.cancelled() {
                        let Some(index) = queue.lock().unwrap().next() else {
                            break;
                        };
                        let agent = agents[index];
                        let status = d.agent(agent).map(|_| ());
                        let report = if status.is_ok() {
                            updates::check(d, agent, false, &|| token.cancelled())
                        } else {
                            None
                        };
                        checked.push((agent, status, report));
                    }
                    if !token.cancelled() && !checked.is_empty() {
                        let _ = send.send(ScanEvent::Checked(checked));
                    }
                }
                drop(send);
                wake.request_repaint();
            });
            started |= result.is_ok();
        }
        let delay = if started {
            self.scan = Some(Scan {
                rx,
                skip,
                pending: Vec::new(),
            });
            updates::INTERVAL
        } else {
            Duration::from_secs(60)
        };
        self.next = Some(now + delay);
        ctx.request_repaint_after(delay);
    }

    fn poll_scan(&mut self, view: &mut AgentView) {
        let Some(scan) = &mut self.scan else { return };
        // Publish the whole inventory together so the count never ticks through partial results.
        loop {
            match scan.rx.try_recv() {
                Ok(ScanEvent::Restored(reports)) => {
                    for (agent, report) in reports {
                        if AgentView::LAUNCHER_AGENTS.contains(&agent) && !scan.skip.contains(&agent) {
                            view.updates.reports.entry(agent).or_insert(report);
                        }
                    }
                }
                Ok(ScanEvent::Checked(result)) => scan.pending.extend(result),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        let mut delay = updates::INTERVAL;
        for (agent, status, report) in scan.pending.drain(..) {
            if !AgentView::LAUNCHER_AGENTS.contains(&agent) || scan.skip.contains(&agent) {
                continue;
            }
            if status.is_ok() {
                view.updates.failures.remove(&agent);
            }
            view.availability.insert(agent, status);
            if let Some(report) = report {
                if let Some(age) = report.checked.and_then(|time| time.elapsed().ok())
                    && age < updates::INTERVAL
                {
                    delay = delay.min(updates::INTERVAL - age);
                }
                view.updates.reports.insert(agent, report);
            } else {
                view.updates.reports.remove(&agent);
            }
        }
        self.next = Some(Instant::now() + delay + Duration::from_secs(10));
        self.scan = None;
    }

    pub fn poll(&mut self, view: &mut AgentView) {
        self.poll_scan(view);
        view.updates.scanning = self.scan.is_some();
        let Some(job) = &self.active else { return };
        loop {
            match job.rx.try_recv() {
                Ok(Event::Finished(status, report)) => {
                    view.updates.failures.remove(&job.agent);
                    view.availability.insert(job.agent, status);
                    view.updates.progress = None;
                    view.updates.first_install = None;
                    if let Some(report) = report {
                        view.updates.reports.insert(job.agent, *report);
                    } else {
                        view.updates.reports.remove(&job.agent);
                    }
                }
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
        let inspect = matches!(action, Some(CliAction::Inspect(_)));
        let mut first = None;
        let (agent, install) = match action {
            Some(CliAction::Install(request)) => {
                let agent = request.agent();
                if !AgentView::LAUNCHER_AGENTS.contains(&agent)
                    || view.availability.get(&agent) != Some(&Err(Unavailable::Missing))
                {
                    return;
                }
                first = Some(request);
                view.updates.first_install = first;
                view.updates.failures.remove(&agent);
                view.updates.show_failure = None;
                (agent, None)
            }
            Some(CliAction::Inspect(agent) | CliAction::Check(agent)) => {
                if !AgentView::LAUNCHER_AGENTS.contains(&agent) {
                    return;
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
                if view.busy(agent) {
                    if let Some(scan) = &mut self.scan {
                        scan.skip.insert(agent);
                    }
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
        if let Some(scan) = &mut self.scan {
            scan.skip.insert(agent);
        }
        let installing = first.is_some() || install.is_some();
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
                if first.is_some() || inspect {
                    let outcome = first.map(|request| {
                        updates::install_missing(request, root.as_deref(), &|| token.cancelled(), |stage| {
                            emit(Event::Progress(stage))
                        })
                    });
                    let status = Detector::new(root.as_deref()).and_then(|d| d.agent(agent).map(|_| ()));
                    let event = match outcome {
                        Some(Ok(report)) if status.is_ok() => Event::Finished(status, Some(Box::new(report))),
                        Some(Err(error)) if status == Err(Unavailable::Missing) => Event::Failed(error),
                        _ => Event::Finished(status, None),
                    };
                    emit(event);
                    return;
                }
                if let Some(offer) = install {
                    let outcome = updates::install(&offer, root.as_deref(), &|| token.cancelled(), |stage| {
                        emit(Event::Progress(stage))
                    });
                    emit(match outcome {
                        Ok(report) => {
                            let status = Detector::new(root.as_deref()).and_then(|d| d.agent(agent).map(|_| ()));
                            Event::Finished(status, Some(Box::new(report)))
                        }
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
                    emit(Event::Finished(status, Some(Box::new(report))));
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
    fn install_needs_missing_and_one_confirmation_enqueues_only_one_job() {
        let ctx = egui::Context::default();
        let mut view = AgentView::default();
        let agent = Agent::Codex;
        let request = view.updates.options.request(agent).unwrap();
        // Keep the worker occupied so no real installer can run.
        let executor = app_tasks::Executor::new(1);
        let gate = executor.group(app_tasks::Priority::Normal, 1);
        let (release, wait) = mpsc::channel::<()>();
        gate.submit(move |_| {
            let _ = wait.recv();
        })
        .unwrap();
        let mut owner = Updates::new(&executor);
        for status in [
            None,
            Some(Ok(())),
            Some(Err(Unavailable::InspectionFailed)),
            Some(Err(Unavailable::Unverified)),
        ] {
            if let Some(status) = status {
                if status.is_ok() {
                    view.updates.failures.remove(&agent);
                }
                view.availability.insert(agent, status);
            }
            view.updates.action = Some(CliAction::Install(request));
            owner.dispatch(&ctx, &mut view, None);
            assert!(owner.active.is_none());
        }
        view.availability.insert(agent, Err(Unavailable::Missing));
        owner.dispatch(&ctx, &mut view, None);
        assert!(owner.active.is_none());
        for _ in 0..2 {
            view.updates.action = Some(CliAction::Install(request));
            owner.dispatch(&ctx, &mut view, None);
            assert!(owner.installing(agent));
            assert_eq!(view.updates.first_install, Some(request));
            assert!(view.action.is_none() && view.sessions.tabs.is_empty());
        }
        view.updates.action = Some(CliAction::Cancel);
        owner.dispatch(&ctx, &mut view, None);
        owner.poll(&mut view);
        assert!(owner.active.is_none() && view.updates.progress.is_none());
        assert_eq!(view.updates.failures.get(&agent), Some(&(request, Error::Cancelled)));
        drop(release);
    }

    #[test]
    fn hidden_jobs_finish_without_launching_and_late_replies_cannot_reopen_sessions() {
        let ctx = egui::Context::default();
        let mut owner = Updates::new(&app_tasks::Executor::default());
        let agent = Agent::Codex;
        for first in [true, false] {
            let mut view = AgentView::default();
            let (tx, rx) = mpsc::channel();
            owner.active = Some(Job {
                agent,
                installing: true,
                rx,
            });
            if first {
                view.availability.insert(agent, Err(Unavailable::Missing));
                view.updates.first_install = view.updates.options.request(agent);
            }
            assert!(!view.visible);
            for stage in [Stage::Installing, Stage::Verifying] {
                tx.send(Event::Progress(stage)).unwrap();
                owner.poll(&mut view);
                owner.dispatch(&ctx, &mut view, None);
                assert!(owner.installing(agent) && !owner.installing(Agent::Qwen));
                assert!(view.action.is_none());
            }
            let mut report = updates::simulated_update();
            report.current = report.latest.clone();
            report.offer = None;
            tx.send(Event::Finished(Ok(()), Some(Box::new(report)))).unwrap();
            owner.poll(&mut view);
            assert_eq!(view.availability[&agent], Ok(()));
            assert!(view.updates.progress.is_none() && view.updates.first_install.is_none());
            assert!(!view.updates.reports[&agent].update());
            assert!(view.action.is_none() && view.sessions.tabs.is_empty());
            assert!(tx.send(Event::Failed(Error::Cancelled)).is_err());
        }
    }

    #[test]
    fn restart_shows_cached_count_before_slow_checks_and_replaces_it_atomically() {
        let mut owner = Updates::new(&app_tasks::Executor::default());
        let mut view = AgentView::default();
        let (tx, rx) = mpsc::channel();
        owner.scan = Some(Scan {
            pending: Vec::new(),
            rx,
            skip: BTreeSet::from([Agent::Qwen]),
        });
        let mut cached = updates::simulated_update();
        cached.offer = None;
        cached.announced = true;
        tx.send(ScanEvent::Restored(vec![
            (Agent::Codex, cached.clone()),
            (Agent::Cursor, cached.clone()),
            (Agent::Kiro, cached.clone()),
            (Agent::Qwen, cached.clone()),
        ]))
        .unwrap();
        tx.send(ScanEvent::Checked(vec![(Agent::Kiro, Err(Unavailable::Missing), None)]))
            .unwrap();
        owner.poll(&mut view);
        assert!(view.updates.scanning);
        assert_eq!(view.updates.reports.len(), 2);
        assert!(view.updates.reports.values().all(Report::update));
        assert!(!view.updates.reports.contains_key(&Agent::Qwen));
        assert!(!view.updates.reports.contains_key(&Agent::Cursor));
        cached.error = Some(Error::Network);
        tx.send(ScanEvent::Checked(vec![(Agent::Codex, Ok(()), Some(cached))]))
            .unwrap();
        drop(tx);
        owner.poll(&mut view);
        assert!(!view.updates.scanning);
        assert_eq!(view.updates.reports.len(), 1);
        let offline = &view.updates.reports[&Agent::Codex];
        assert!(offline.update() && offline.offer.is_none());
        assert_eq!(offline.error, Some(Error::Network));
    }

    #[test]
    fn background_results_do_not_overwrite_manual_work_or_reach_a_new_profile() {
        let mut owner = Updates::new(&app_tasks::Executor::default());
        let ctx = egui::Context::default();
        let mut view = AgentView::default();
        let (tx, rx) = mpsc::channel();
        owner.scan = Some(Scan {
            pending: Vec::new(),
            rx,
            skip: BTreeSet::from([Agent::Qwen]),
        });
        owner.next = Some(Instant::now() + updates::INTERVAL);
        owner.schedule(&ctx, None);
        tx.send(ScanEvent::Checked(vec![(
            Agent::Qwen,
            Ok(()),
            Some(updates::simulated_update()),
        )]))
        .unwrap();
        tx.send(ScanEvent::Checked(vec![(
            Agent::Codex,
            Ok(()),
            Some(updates::simulated_update()),
        )]))
        .unwrap();
        owner.poll(&mut view);
        assert!(view.updates.reports.is_empty());
        assert!(view.updates.scanning);
        let mut old = updates::simulated_update();
        old.checked = Some(std::time::SystemTime::now() - Duration::from_secs(1800));
        tx.send(ScanEvent::Checked(vec![(Agent::Grok, Ok(()), Some(old))]))
            .unwrap();
        drop(tx);
        owner.poll(&mut view);
        assert!(!view.updates.scanning);
        assert_eq!(view.updates.reports.len(), 2);
        assert!(owner.next.unwrap() < Instant::now() + Duration::from_secs(1820));
        assert!(view.updates.reports[&Agent::Codex].update());
        assert!(!view.visible);
        let (tx, rx) = mpsc::channel();
        owner.scan = Some(Scan {
            rx,
            skip: BTreeSet::new(),
            pending: Vec::new(),
        });
        owner.reset();
        assert!(tx.send(ScanEvent::Checked(vec![(Agent::Codex, Ok(()), None)])).is_err());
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
