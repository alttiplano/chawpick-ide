use crate::ide::{AgentAction, AgentView};
use app_agents_cli::{Detector, Launch, Unavailable, updates::InstallOptions};
use app_i18n::Text;
use app_preferences::Agent;
use app_terminal::{Program, Sessions, State, Target, Update};
use eframe::egui;
use std::{collections::BTreeMap, path::PathBuf, sync::mpsc};

type Inventory = BTreeMap<Agent, Result<(), Unavailable>>;

struct Pending {
    action: AgentAction,
    result: mpsc::Receiver<Result<Launch, Unavailable>>,
}

pub(super) struct Agents {
    updates: super::cli_updates::Updates,
    launch: app_tasks::Group,
    pending: Option<Pending>,
    jobs: app_tasks::Group,
    project: Option<PathBuf>,
    scan: Option<mpsc::Receiver<(Inventory, InstallOptions)>>,
}

impl Agents {
    pub fn new(executor: &app_tasks::Executor) -> Self {
        Self {
            updates: super::cli_updates::Updates::new(executor),
            launch: executor.group(app_tasks::Priority::Interactive, 1),
            pending: None,
            jobs: executor.group(app_tasks::Priority::Background, 1),
            project: None,
            scan: None,
        }
    }

    pub fn reset(&mut self, project: Option<PathBuf>) {
        self.updates.reset();
        self.launch.cancel();
        self.pending = None;
        self.jobs.cancel();
        self.scan = None;
        self.project = project;
    }

    fn poll_inventory(&mut self, view: &mut AgentView) {
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => (),
                result => {
                    self.scan = None;
                    // An explicit launch may already have checked a newer executable.
                    let (inventory, options) =
                        result.unwrap_or_else(|_| (failed_inventory(), InstallOptions::default()));
                    view.updates.options = options;
                    for (agent, status) in inventory {
                        view.availability.entry(agent).or_insert(status);
                    }
                }
            }
        }
    }

    pub fn cancel_launch(&mut self, view: &mut AgentView) {
        self.launch.cancel();
        self.pending = None;
        view.starting = false;
    }

    pub fn poll(&mut self, view: &mut AgentView, sessions: &mut Sessions) {
        self.poll_inventory(view);
        self.updates.poll(view);
        let Some(job) = &self.pending else { return };
        let result = match job.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(Unavailable::InspectionFailed),
            Ok(result) => result,
        };
        let action = self.pending.take().unwrap().action;
        view.starting = false;
        if let AgentAction::Known(agent) = &action {
            view.availability
                .insert(*agent, result.as_ref().map(|_| ()).map_err(|e| *e));
        }
        let target = Target::Agent;
        let started = result
            .map_err(|error| match error {
                Unavailable::Missing => Text::AgentNotFound,
                _ => Text::AgentLaunchFailed,
            })
            .and_then(|launch| {
                let mut program = Program::new(launch.executable).env("PATH", launch.search_path);
                for arg in launch.args {
                    program = program.arg(arg);
                }
                sessions
                    .open(target, program, Default::default())
                    .map_err(|_| Text::AgentLaunchFailed)
            });
        match started {
            Ok(id) => view.add(
                Update {
                    id,
                    target,
                    state: State::Starting,
                    screen: None,
                },
                action,
            ),
            Err(key) => {
                view.sessions.error = Some(key);
                view.retry = Some(action);
            }
        }
    }

    fn start(&mut self, ctx: &egui::Context, view: &mut AgentView, action: AgentAction) {
        let Some(root) = self.project.clone() else { return };
        if self.pending.is_some() || action == AgentAction::Folder {
            return;
        }
        if let AgentAction::Known(agent) = action
            && self.updates.installing(agent)
        {
            view.sessions.error = Some(Text::CliDownloading);
            view.retry = Some(action);
            return;
        }
        let (tx, result) = mpsc::channel();
        let wake = ctx.clone();
        let request = action.clone();
        view.sessions.error = None;
        view.retry = None;
        if self
            .launch
            .submit(move |token| {
                if token.cancelled() {
                    return;
                }
                let launch = Detector::new(Some(&root)).and_then(|detector| match request {
                    AgentAction::Known(agent) => detector.agent(agent),
                    AgentAction::Folder => Err(Unavailable::Unverified),
                });
                if tx.send(launch).is_ok() {
                    wake.request_repaint();
                }
            })
            .is_ok()
        {
            view.starting = true;
            self.pending = Some(Pending { action, result });
        } else {
            view.sessions.error = Some(Text::AgentLaunchFailed);
            view.retry = Some(action);
        }
        ctx.request_repaint();
    }

    pub fn schedule(&mut self, ctx: &egui::Context) {
        self.updates.schedule(ctx, self.project.as_deref());
    }

    pub fn dispatch(&mut self, ctx: &egui::Context, view: &mut AgentView) {
        if let Some(action) = view.action.take() {
            self.start(ctx, view, action);
        }
        self.updates.dispatch(ctx, view, self.project.as_deref());
        if !std::mem::take(&mut view.visible)
            || view.availability.len() == app_settings::AGENTS.len()
            || self.scan.is_some()
        {
            return;
        }
        let root = self.project.clone();
        let (send, rx) = mpsc::channel();
        let wake = ctx.clone();
        if self
            .jobs
            .submit(move |token| {
                let detector = Detector::new(root.as_deref());
                let mut inventory = Inventory::new();
                for (agent, _, _) in app_settings::AGENTS {
                    if token.cancelled() {
                        return;
                    }
                    let status = detector
                        .as_ref()
                        .map_err(|e| *e)
                        .and_then(|d| d.agent(agent).map(|_| ()));
                    inventory.insert(agent, status);
                }
                let options = match detector {
                    Ok(d)
                        if [Agent::Codex, Agent::Qwen]
                            .iter()
                            .any(|a| inventory.get(a) == Some(&Err(Unavailable::Missing))) =>
                    {
                        InstallOptions::detect(&d, &|| token.cancelled())
                    }
                    _ => InstallOptions::default(),
                };
                if send.send((inventory, options)).is_ok() {
                    wake.request_repaint();
                }
            })
            .is_ok()
        {
            self.scan = Some(rx);
        } else {
            view.availability = failed_inventory();
            ctx.request_repaint();
        }
    }
}

fn failed_inventory() -> Inventory {
    app_settings::AGENTS
        .iter()
        .map(|(a, _, _)| (*a, Err(Unavailable::InspectionFailed)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_views_do_no_work_and_old_results_are_revoked() {
        let mut owner = Agents::new(&app_tasks::Executor::default());
        let mut view = AgentView::default();
        let ctx = egui::Context::default();
        owner.dispatch(&ctx, &mut view);
        assert!(owner.scan.is_none());
        view.visible = true;
        owner.dispatch(&ctx, &mut view);
        assert!(owner.scan.is_some());
        owner.reset(None);
        owner.poll_inventory(&mut view);
        assert!(view.availability.is_empty());
        view.visible = true;
        owner.dispatch(&ctx, &mut view);
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while owner.scan.is_some() {
            owner.poll_inventory(&mut view);
            assert!(std::time::Instant::now() < limit);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(view.availability.len(), app_settings::AGENTS.len());
        view.visible = true;
        owner.dispatch(&ctx, &mut view);
        assert!(owner.scan.is_none());
    }

    #[test]
    fn failed_lookup_preserves_sessions_and_late_results_cannot_launch() {
        let root = tempfile::tempdir().unwrap();
        let mut project = app_project::Session::default();
        super::super::tests::open(&mut project, root.path());
        let mut terminals = super::super::Terminals::new(&app_tasks::Executor::default(), || {});
        terminals.sync(&project);
        let fake = || {
            Ok(Launch {
                executable: "./missing".into(),
                args: vec![],
                search_path: Default::default(),
            })
        };
        let action = AgentAction::Known(Agent::Codex);
        let deliver = |agents: &mut Agents, value| {
            let (tx, result) = mpsc::channel();
            agents.pending = Some(Pending {
                action: action.clone(),
                result,
            });
            tx.send(value).unwrap();
        };
        deliver(&mut terminals.agents, fake());
        terminals.poll();
        let first = terminals.view.code.sessions.selected.unwrap();
        deliver(&mut terminals.agents, Err(Unavailable::Missing));
        terminals.poll();
        assert_eq!(terminals.view.code.sessions.selected, Some(first));
        let (send, scan) = mpsc::channel();
        terminals.agents.scan = Some(scan);
        send.send((Inventory::from([(Agent::Codex, Ok(()))]), InstallOptions::default()))
            .unwrap();
        terminals.poll();
        assert_eq!(
            terminals.view.code.availability[&Agent::Codex],
            Err(Unavailable::Missing)
        );
        assert_eq!(terminals.view.code.sessions.error, Some(Text::AgentNotFound));
        assert_eq!(terminals.view.code.retry.as_ref(), Some(&action));
        deliver(&mut terminals.agents, fake());
        terminals.poll();
        assert_eq!(terminals.view.code.sessions.tabs.len(), 2);
        assert!(terminals.view.code.retry.is_none());
        assert!(terminals.view.code.sessions.error.is_none());
        deliver(&mut terminals.agents, fake());
        terminals.agents.cancel_launch(&mut terminals.view.code);
        terminals.poll();
        assert_eq!(terminals.view.code.sessions.tabs.len(), 2);
        deliver(&mut terminals.agents, fake());
        terminals.reset();
        terminals.poll();
        assert!(terminals.view.code.sessions.tabs.is_empty());
    }
}
