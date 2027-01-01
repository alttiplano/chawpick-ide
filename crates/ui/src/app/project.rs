use super::editor::Editor;
use crate::ide::ProjectAction;
use app_project::Session;
use eframe::egui;
use std::sync::{Arc, Mutex};

pub(super) fn poll(project: &mut Session, editor: &mut Editor, repaint: &Arc<Mutex<egui::Context>>) {
    project.poll();
    editor.switching &= project.status() == app_project::OpenStatus::Opening;
    if let Some((from, to)) = project.take_move() {
        editor.moved(&from, &to);
    }
    editor.mutating = project.mutating();
    editor.poll(project);
    if !editor.mutating {
        editor.start_next();
        if !editor.saving()
            && !editor.restoring_tabs()
            && let Some(action) = editor.deferred.take()
        {
            dispatch(project, editor, action, repaint);
        }
    }
}

pub(super) fn handle(
    project: &mut Session,
    editor: &mut Editor,
    action: ProjectAction,
    repaint: &Arc<Mutex<egui::Context>>,
) {
    if matches!(
        action,
        ProjectAction::Open(_) | ProjectAction::Close | ProjectAction::CloseTab(..) | ProjectAction::RecoverSession
    ) && editor.protected()
    {
        editor.request_exit(super::editor::Exit::Project(action));
        return;
    }
    dispatch(project, editor, action, repaint);
}

pub(super) fn dispatch(
    project: &mut Session,
    editor: &mut Editor,
    action: ProjectAction,
    repaint: &Arc<Mutex<egui::Context>>,
) {
    // Serialize native mutations with publication, including the final version check.
    if matches!(action, ProjectAction::Edit { .. } | ProjectAction::Transfer(..))
        && (editor.saving() || editor.restoring_tabs())
    {
        editor.deferred.get_or_insert(action);
        return;
    }
    let target = Arc::downgrade(repaint);
    let wake = move || {
        if let Some(target) = target.upgrade() {
            let ctx = target.lock().expect("window context").clone();
            ctx.request_repaint();
        }
    };
    let switching = matches!(action, ProjectAction::Open(_) | ProjectAction::RecoverSession);
    match action {
        ProjectAction::Open(paths) => project.open(&paths, wake),
        ProjectAction::RemoveRecent(path) => project.remove_recent(path),
        ProjectAction::RetryHistory => project.retry_history(),
        ProjectAction::RetrySession => project.retry_session(),
        ProjectAction::RecoverSession => project.recover_session(),
        ProjectAction::Refresh => project.refresh(wake),
        ProjectAction::OpenFile(file, mode) => editor.open(file, mode),
        ProjectAction::OpenMatch(target, mode) => {
            if let Some(tree) = project.tree()
                && tree.root().id() == target.project
                && let Ok(file) = tree.files().request(&target.relative)
            {
                editor.open_match(file, mode, target);
            }
        }
        ProjectAction::ActivateTab(id, pin) => editor.activate(id, pin),
        ProjectAction::CloseTab(id, next) => editor.close(id, next),
        ProjectAction::CancelFile => editor.cancel(),
        ProjectAction::SaveFile(snapshot, as_new) => editor.enqueue(snapshot, as_new),
        ProjectAction::LoadChildren(id) => project.load_children(id, wake),
        ProjectAction::Edit { target, kind, name } => project.edit(target, kind, name, wake),
        ProjectAction::RejectSelection(error) => project.reject_selection(error),
        ProjectAction::Transfer(source, transfer) => project.transfer(source, transfer, wake),
        ProjectAction::CancelTransfer => project.cancel_transfer(),
        ProjectAction::DismissTransfer => project.dismiss_transfer(),
        ProjectAction::CancelOpen => project.cancel_open(),
        ProjectAction::Close => {
            editor.clear();
            project.close();
        }
    }
    if switching && project.status() == app_project::OpenStatus::Opening {
        editor.switching = true;
    }
    editor.mutating = project.mutating();
    let ctx = repaint.lock().expect("window context").clone();
    ctx.request_repaint();
}

pub(super) fn restart_state(project: &Session, preferences: app_preferences::SaveState) -> app_preferences::SaveState {
    use app_preferences::SaveState;
    use app_project::SessionSave;
    match (preferences, project.restart_status()) {
        (SaveState::Failed, _) | (_, SessionSave::Failed | SessionSave::Damaged) => SaveState::Failed,
        (SaveState::Pending, _) | (_, SessionSave::Pending) => SaveState::Pending,
        _ if project.status() == app_project::OpenStatus::Opening => SaveState::Pending,
        _ => SaveState::Saved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_project::OpenStatus;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn update_restart_waits_for_the_project_and_preserves_preference_failures() {
        use app_preferences::SaveState;
        let profile = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut session = Session::with_notifications(move || {
            let _ = tx.send(());
        });
        session.start_profile(Some(profile.path().into()));
        let (opened, ready) = mpsc::channel();
        session.open(&[root.path().into()], move || opened.send(()).unwrap());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        session.poll();
        assert_eq!(restart_state(&session, SaveState::Saved), SaveState::Pending);
        assert_eq!(restart_state(&session, SaveState::Failed), SaveState::Failed);
        while restart_state(&session, SaveState::Saved) == SaveState::Pending {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            session.poll();
        }
        assert_eq!(restart_state(&session, SaveState::Saved), SaveState::Saved);
        assert!(profile.path().join("session.json").is_file());
        session.start_profile(Some(profile.path().into()));
        while restart_state(&session, SaveState::Saved) == SaveState::Pending {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            session.poll();
        }
        assert_eq!(session.root(), Some(root.path()));
    }

    #[test]
    fn explicit_close_keeps_history_and_invalidates_an_inflight_switch() {
        let first = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut project = Session::default();
        let mut editor = Editor::new(&app_tasks::Executor::default(), || {});
        let ctx = egui::Context::default();
        let repaint = Arc::new(Mutex::new(ctx));
        let (send, ready) = mpsc::channel();
        project.open(&[first.path().into()], move || send.send(()).unwrap());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        project.poll();
        handle(
            &mut project,
            &mut editor,
            ProjectAction::Open(vec![other.path().into()]),
            &repaint,
        );
        handle(&mut project, &mut editor, ProjectAction::Close, &repaint);
        project.poll();
        assert_eq!(project.status(), OpenStatus::Idle);
        assert_eq!(project.root(), None);
        assert_eq!(project.recent(), &[first.path()]);
    }

    #[test]
    fn actions_switch_roots_and_clear_pending_work_when_leaving_the_profile() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut project = Session::default();
        let mut editor = Editor::new(&app_tasks::Executor::default(), || {});
        for (current, other) in [(&first, &second), (&second, &first)] {
            let ctx = egui::Context::default();
            let owner = std::thread::current().id();
            let (wake, ready) = mpsc::channel();
            ctx.set_repaint_observer(move |_| {
                if std::thread::current().id() != owner {
                    let _ = wake.send(());
                }
            });
            let repaint = Arc::new(Mutex::new(ctx));
            handle(
                &mut project,
                &mut editor,
                ProjectAction::Open(vec![current.path().into()]),
                &repaint,
            );
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            project.poll();
            assert_eq!(project.root(), Some(current.path()));
            handle(
                &mut project,
                &mut editor,
                ProjectAction::Open(vec![other.path().into()]),
                &repaint,
            );
            handle(&mut project, &mut editor, ProjectAction::CancelOpen, &repaint);
            project.poll();
            assert_eq!(project.root(), Some(current.path()));
            handle(
                &mut project,
                &mut editor,
                ProjectAction::Open(vec![other.path().into()]),
                &repaint,
            );
            project.leave_profile();
            project.poll();
            assert!(project.recent().is_empty());
            assert_eq!(project.root(), None);
            assert_eq!(project.status(), OpenStatus::Idle);
        }
    }
}
