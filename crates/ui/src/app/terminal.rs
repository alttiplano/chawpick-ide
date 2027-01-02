mod agents;
mod cli_updates;
mod closing;
use crate::ide::{TerminalAction, TerminalPanels};
use app_project::{NodeId, Session};
use app_terminal::{Error, Program, Sessions, Size, State, Target, Update};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc};

struct Discovery {
    result: mpsc::Receiver<Vec<PathBuf>>,
    launch: bool,
}

pub(super) struct Terminals {
    root: Option<NodeId>,
    pub(super) profile: Option<PathBuf>,
    cache: app_terminal::Cache,
    loading: Option<mpsc::Receiver<Option<app_terminal::Layout>>>,
    restored: Option<app_terminal::Layout>,
    history_marker: Option<&'static str>,
    agents: agents::Agents,
    prompt: Option<closing::Prompt>,
    sessions: Sessions,
    jobs: app_tasks::Group,
    discovery: Option<Discovery>,
    pub(super) view: TerminalPanels,
}

impl Terminals {
    pub(super) fn new(executor: &app_tasks::Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            root: None,
            profile: None,
            cache: Default::default(),
            loading: None,
            restored: None,
            history_marker: None,
            agents: agents::Agents::new(executor),
            prompt: None,
            view: Default::default(),
            jobs: executor.group(app_tasks::Priority::Interactive, 1),
            discovery: None,
            sessions: Sessions::new(executor, wake),
        }
    }

    pub(super) fn set_history(&mut self, enabled: bool, lang: app_i18n::Language) {
        if !enabled
            && self.history_marker.is_some()
            && let Some(profile) = &self.profile
        {
            self.cache.clear_history(profile);
            if let Some(layout) = &mut self.restored {
                layout.clear_history();
            }
        }
        self.history_marker = enabled.then(|| lang.text(app_i18n::Text::TerminalHistoryRestored));
    }

    pub(super) fn sync(&mut self, project: &Session) {
        // A refresh keeps the root ID. Reopening the same path creates a new ID.
        let tree = project.tree();
        let next = tree.map(|tree| tree.root().id());
        if self.root == next {
            return;
        }
        self.save_layout();
        self.prompt = None;
        self.jobs.cancel();
        self.discovery = None;
        self.view = Default::default();
        self.agents.reset(tree.map(|t| t.root_path().to_owned()));
        self.root = next;
        if let Some(tree) = tree
            && let Some(directory) = tree.root_directory()
        {
            self.sessions.bind_project(tree.root_path(), directory);
            if let Some(profile) = &self.profile {
                self.loading = self.cache.load(profile, &self.sessions);
                self.view.bottom.restoring = self.loading.is_some();
            }
        } else {
            self.sessions.reset();
        }
    }

    pub(super) fn schedule_cli_checks(&mut self, ctx: &egui::Context) {
        self.agents.schedule(ctx);
    }

    pub(super) fn poll(&mut self) {
        self.cache.poll();
        if let Some(loading) = &self.loading {
            match loading.try_recv() {
                Err(mpsc::TryRecvError::Empty) => (),
                result => {
                    self.loading = None;
                    self.view.bottom.restoring = false;
                    self.restored = result.ok().flatten();
                    if self.history_marker.is_none()
                        && let Some(layout) = &mut self.restored
                    {
                        layout.clear_history();
                    }
                    self.view.bottom.restore_visible = self.restored.as_ref().map(|layout| layout.visible);
                }
            }
        }
        self.agents.poll(&mut self.view.code, &mut self.sessions);
        if let Some(job) = &self.discovery {
            let launch = job.launch;
            match job.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => (),
                result => {
                    self.discovery = None;
                    self.view.bottom.searching = false;
                    self.view.bottom.shells = result.unwrap_or_default();
                    if self.view.bottom.shells.is_empty() {
                        self.view.bottom.sessions.error = Some(app_i18n::Text::TerminalFailed);
                    } else if launch {
                        self.open(0);
                    }
                }
            }
        }
        for panel in self.view.panels_mut() {
            panel
                .tabs
                .retain(|tab| !(tab.closing && self.sessions.remove(tab.update.id)));
            for tab in &mut panel.tabs {
                if let Some(update) = self.sessions.take_update(tab.update.id) {
                    tab.update = update;
                }
            }
        }
    }

    pub(super) fn dispatch(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.view.code.close_request.take() {
            self.request_close(id, ctx);
        }
        self.agents.dispatch(ctx, &mut self.view.code);
        for panel in self.view.panels_mut() {
            for tab in &mut panel.tabs {
                let shown = std::mem::take(&mut tab.shown);
                if !shown && tab.visible {
                    tab.surface.hide(ctx);
                }
                match tab.surface.flush(&self.sessions) {
                    Err(Error::Busy) => continue,
                    Err(Error::InputTooLarge) => panel.error = Some(app_i18n::Text::TerminalOverflow),
                    _ => {}
                }
                if shown != tab.visible && self.sessions.set_visible(tab.update.id, shown) != Err(Error::Busy) {
                    tab.visible = shown;
                }
            }
        }
        let Some(action) = self.view.bottom.action.take() else {
            return;
        };
        match action {
            TerminalAction::New if self.restored.is_some() => self.restore_shells(),
            TerminalAction::New if !self.view.bottom.shells.is_empty() => self.open(0),
            TerminalAction::New => self.discover(ctx, true),
            TerminalAction::Discover => self.discover(ctx, false),
            TerminalAction::Shell(index) => self.open(index),
            TerminalAction::Close(id) => self.request_close(id, ctx),
            TerminalAction::Select(id) => self.view.bottom.sessions.select(id),
            TerminalAction::Hide | TerminalAction::Folder => return,
        }
        ctx.request_repaint();
    }

    fn discover(&mut self, ctx: &egui::Context, launch: bool) {
        if let Some(job) = &mut self.discovery {
            job.launch |= launch;
            return;
        }
        let (send, result) = mpsc::channel();
        let wake = ctx.clone();
        self.view.bottom.sessions.error = None;
        if self
            .jobs
            .submit(move |token| {
                if !token.cancelled() && send.send(app_terminal::shells()).is_ok() {
                    wake.request_repaint();
                }
            })
            .is_ok()
        {
            self.discovery = Some(Discovery { result, launch });
            self.view.bottom.searching = true;
        } else {
            self.view.bottom.sessions.error = Some(app_i18n::Text::TerminalFailed);
        }
    }

    fn open(&mut self, index: usize) {
        let Some(path) = self.view.bottom.shells.get(index) else {
            return;
        };
        self.launch_shell(path.clone(), Program::new(path));
    }

    fn launch_shell(&mut self, path: PathBuf, program: Program) -> Option<app_terminal::SessionId> {
        match self.sessions.open(Target::Shell, program, Size::default()) {
            Ok(id) => {
                self.view.bottom.add(
                    Update {
                        id,
                        target: Target::Shell,
                        state: State::Starting,
                        screen: None,
                    },
                    path,
                );
                Some(id)
            }
            Err(_) => {
                self.view.bottom.sessions.error = Some(app_i18n::Text::TerminalFailed);
                None
            }
        }
    }

    fn restore_shells(&mut self) {
        let Some(layout) = self.restored.take() else { return };
        let mut selected = None;
        for tab in layout.tabs {
            let active = tab.selected;
            let id = self.launch_shell(tab.path().to_owned(), tab.program(self.history_marker));
            if active {
                selected = id;
            }
        }
        if let Some(id) = selected {
            self.view.bottom.sessions.select(id);
        }
    }

    fn save_layout(&mut self) {
        // Do not overwrite a hidden workspace that has not launched its saved shells.
        if self.loading.take().is_some()
            || self.restored.take().is_some()
            || self.profile.is_none()
            || self.root.is_none()
        {
            return;
        }
        let bottom = &self.view.bottom;
        self.cache.save_on_stop(
            &self.sessions,
            bottom.visible(),
            self.history_marker.is_some(),
            bottom.sessions.selected,
            bottom.open_shells(),
        );
    }

    pub(super) fn shutdown(mut self) {
        self.agents.reset(None);
        self.save_layout();
        self.sessions.shutdown();
        self.cache.shutdown();
    }

    pub(super) fn reset(&mut self) {
        self.save_layout();
        self.profile = None;
        self.history_marker = None;
        self.prompt = None;
        self.jobs.cancel();
        self.discovery = None;
        self.view = Default::default();
        self.agents.reset(None);
        self.root = None;
        self.sessions.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_terminal::{Error, Program, Size, State, Target};
    use std::sync::mpsc;
    use std::time::Duration;

    const TIMEOUT: Duration = Duration::from_secs(5);

    pub(super) fn open(project: &mut Session, path: &std::path::Path) {
        let (tx, rx) = mpsc::channel();
        project.open(&[path.to_owned()], move || tx.send(()).unwrap());
        rx.recv_timeout(TIMEOUT).unwrap();
        project.poll();
    }

    fn refresh(project: &mut Session) {
        let (tx, ready) = mpsc::channel();
        project.refresh(move || tx.send(()).unwrap());
        ready.recv_timeout(TIMEOUT).unwrap();
        project.poll();
    }

    #[test]
    fn only_a_new_project_or_profile_revokes_terminal_ids() {
        let root = tempfile::tempdir().unwrap();
        let executor = app_tasks::Executor::default();
        let mut project = Session::with_executor(&executor, || {});
        let (tx, rx) = mpsc::channel();
        let mut terminals = Terminals::new(&executor, move || tx.send(()).unwrap());
        open(&mut project, root.path());
        terminals.sync(&project);
        assert!(rx.try_recv().is_err());
        let attempt = |owner: &mut Terminals| {
            owner
                .sessions
                .open(Target::Agent, Program::new("./missing"), Size::default())
        };
        let id = attempt(&mut terminals).unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
        refresh(&mut project);
        terminals.sync(&project);
        assert_eq!(terminals.sessions.state(id), Some(State::Failed(Error::Program)));
        open(&mut project, &root.path().join("missing"));
        terminals.sync(&project);
        assert_eq!(terminals.sessions.state(id), Some(State::Failed(Error::Program)));
        project.close();
        open(&mut project, root.path());
        terminals.sync(&project);
        assert_eq!(terminals.sessions.state(id), None);
        terminals.reset();
        assert_eq!(attempt(&mut terminals), Err(Error::Directory));
    }

    #[test]
    fn failed_switch_retains_selection_and_new_roots_drop_views_and_pending_detection() {
        let executor = app_tasks::Executor::default();
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut project = Session::default();
        open(&mut project, root.path());
        let (send, rx) = mpsc::channel();
        let mut terminals = Terminals::new(&executor, move || {
            let _ = send.send(());
        });
        terminals.sync(&project);
        terminals.view.bottom.shells.push("./missing".into());
        terminals.open(0);
        rx.recv_timeout(TIMEOUT).unwrap();
        terminals.poll();
        let selected = terminals.view.bottom.sessions.selected.unwrap();
        open(&mut project, &root.path().join("missing"));
        terminals.sync(&project);
        assert_eq!(terminals.view.bottom.sessions.selected, Some(selected));
        assert!(!terminals.protected());
        terminals.discover(&egui::Context::default(), true);
        open(&mut project, other.path());
        terminals.sync(&project);
        terminals.poll();
        assert!(terminals.view.bottom.sessions.selected.is_none() && terminals.view.bottom.sessions.tabs.is_empty());
        assert!(terminals.sessions.take_update(selected).is_none());
        assert!(terminals.discovery.is_none());
        terminals.view.bottom.shells.push("./missing".into());
        terminals.open(0);
        terminals.reset();
        terminals.poll();
        assert!(terminals.view.bottom.sessions.tabs.is_empty());
        assert!(terminals.view.bottom.shells.is_empty());
    }

    #[test]
    fn refreshing_a_replaced_folder_preserves_the_original_launch_guard() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("project");
        std::fs::create_dir(&root).unwrap();
        let executor = app_tasks::Executor::default();
        let mut project = Session::with_executor(&executor, || {});
        let (tx, rx) = mpsc::channel();
        let mut terminals = Terminals::new(&executor, move || tx.send(()).unwrap());
        open(&mut project, &root);
        terminals.sync(&project);
        std::fs::rename(&root, parent.path().join("moved")).unwrap();
        std::fs::create_dir(&root).unwrap();
        refresh(&mut project);
        terminals.sync(&project);
        let id = terminals
            .sessions
            .open(Target::Agent, Program::new("./missing"), Size::default())
            .unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(terminals.sessions.state(id), Some(State::Failed(Error::Directory)));
    }
}
