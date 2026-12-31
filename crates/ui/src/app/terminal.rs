use app_project::{NodeId, Session};
use app_terminal::Sessions;

pub(super) struct Terminals {
    root: Option<NodeId>,
    sessions: Sessions,
}

impl Terminals {
    pub(super) fn new(executor: &app_tasks::Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            root: None,
            sessions: Sessions::new(executor, wake),
        }
    }

    pub(super) fn sync(&mut self, project: &Session) {
        // A refresh keeps the root ID. Reopening the same path creates a new ID.
        let tree = project.tree();
        let next = tree.map(|tree| tree.root().id());
        if self.root == next {
            return;
        }
        self.root = next;
        if let Some(tree) = tree
            && let Some(directory) = tree.root_directory()
        {
            self.sessions.bind_project(tree.root_path(), directory);
        } else {
            self.sessions.reset();
        }
    }

    pub(super) fn reset(&mut self) {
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

    fn open(project: &mut Session, path: &std::path::Path) {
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
