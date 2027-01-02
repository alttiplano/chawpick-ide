use super::*;
use crate::test_support::project_tempdir;
use std::fs;

fn open(folder: &std::path::Path) -> app_project::Session {
    let mut project = app_project::Session::default();
    let (tx, rx) = mpsc::channel();
    project.open(&[folder.to_owned()], move || {
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    assert!(project.tree().is_some());
    project
}

#[test]
fn switching_roots_and_profiles_disconnects_old_workers() {
    let first = project_tempdir();
    let second = project_tempdir();
    let a = open(first.path());
    let b = open(second.path());
    let mut c = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    let reopened = open(first.path());
    for next in [Some(&b), Some(&reopened), None] {
        c.bind(&mut view, a.tree());
        let (tx, rx) = mpsc::sync_channel(1);
        c.pending = Some(rx);
        c.bind(&mut view, next.and_then(|p| p.tree()));
        assert!(
            tx.send(Reading {
                initial_branch: None,
                version: None,
                tracking: Vec::new(),
                branches: None,
                status: Err(Error::Failed),
                monitor: None
            })
            .is_err()
        );
        assert!(view.status.is_none());
    }
}

#[test]
fn partial_coverage_allows_manual_retry_and_hidden_frames_do_nothing() {
    let dir = project_tempdir();
    let project = open(dir.path());
    let mut c = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    let ctx = egui::Context::default();
    c.bind(&mut view, project.tree());
    c.update(&ctx, &mut view, project.tree());
    assert!(c.pending.is_none());
    let (tx, rx) = mpsc::sync_channel(1);
    c.pending = Some(rx);
    tx.send(Reading {
        initial_branch: None,
        version: None,
        tracking: Vec::new(),
        branches: None,
        status: Err(Error::Failed),
        monitor: None,
    })
    .unwrap();
    c.bind(&mut view, project.tree());
    assert!(view.partial_watch);
    view.visible = true;
    view.refresh = true;
    c.update(&ctx, &mut view, project.tree());
    assert!(c.pending.is_some() && view.status.is_none());
    c.bind(&mut view, project.tree());
    c.update(&ctx, &mut view, project.tree());
    assert!(c.monitor.is_none() && c.pending.is_none() && c.deadline.is_none());
}

#[test]
fn status_follows_external_changes_without_an_idle_timer() {
    let dir = project_tempdir();
    let git = dir.path().join(".git");
    for name in ["refs", "objects"] {
        fs::create_dir_all(git.join(name)).unwrap();
    }
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::create_dir_all(dir.path().join("hidden/nested")).unwrap();
    let project = open(dir.path());
    let (tx, rx) = mpsc::channel();
    let mut c = Coordinator::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    let mut view = GitView::default();
    let ctx = egui::Context::default();
    let tick = |c: &mut Coordinator, view: &mut GitView| {
        c.bind(view, project.tree());
        view.files = true;
        c.update(&ctx, view, project.tree());
    };
    let settle = |c: &mut Coordinator, view: &mut GitView| {
        let start = Instant::now();
        while c.pending.is_some() || c.deadline.is_some() {
            assert!(start.elapsed() < Duration::from_secs(8));
            let _ = rx.recv_timeout(Duration::from_millis(25));
            tick(c, view);
        }
    };
    tick(&mut c, &mut view);
    settle(&mut c, &mut view);
    if matches!(view.status, Some(Err(Error::MissingGit))) {
        return;
    }
    assert_eq!(
        view.status.as_ref().unwrap().as_ref().unwrap().branch.as_deref(),
        Some("main")
    );
    for _ in 0..10 {
        tick(&mut c, &mut view);
    }
    assert!(c.pending.is_none() && c.deadline.is_none());
    fs::write(dir.path().join("hidden/nested/sample"), b"").unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/dev\n").unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    tick(&mut c, &mut view);
    settle(&mut c, &mut view);
    let data = view.status.unwrap().unwrap();
    assert_eq!(data.branch.as_deref(), Some("dev"));
    assert!(
        data.changes
            .iter()
            .any(|f| f.path == std::path::Path::new("hidden/nested/sample"))
    );
}

#[test]
fn closing_the_panel_keeps_the_write_and_reports_its_result() {
    let dir = project_tempdir();
    let project = open(dir.path());
    let mut c = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    let ctx = egui::Context::default();
    for (outcome, notice) in [
        (Err(Error::Failed), Text::GitCommitError),
        (Err(Error::Identity), Text::GitIdentity),
        (Err(Error::Changed), Text::GitChanged),
        (Err(Error::TimedOut), Text::GitUnknown),
        (Ok(()), Text::GitCommitted),
    ] {
        c.bind(&mut view, project.tree());
        let (tx, rx) = mpsc::sync_channel(1);
        c.writing = Some(rx);
        c.visible = true;
        view.busy = true;
        c.update(&ctx, &mut view, project.tree());
        assert!(c.writing.is_some() && c.monitor.is_none());
        tx.send(Completion {
            reset_review: None,
            reset: false,
            publish: None,
            remote: None,
            commit: true,
            outcome,
            status: Err(Error::NoRepository),
        })
        .unwrap();
        c.bind(&mut view, project.tree());
        assert!(c.writing.is_none() && !view.busy);
        assert_eq!(view.notice, Some(notice));
        assert!(matches!(view.status, Some(Err(Error::NoRepository))));
    }
}

fn checkout(root: &std::path::Path, branch: &str) -> Snapshot {
    Snapshot {
        repository: app_git::Repository {
            root: root.to_owned(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        branch: Some(branch.into()),
        head: Some("abc".into()),
        operation_pending: false,
        upstream: None,
        ahead_behind: None,
        changes: vec![],
    }
}

#[test]
fn checkout_completion_reconciles_only_the_original_project() {
    let a = project_tempdir();
    let b = project_tempdir();
    let first = open(a.path());
    let second = open(b.path());
    let mut c = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    for stale in [false, true] {
        c.bind(&mut view, first.tree());
        let (tx, rx) = mpsc::sync_channel(1);
        c.writing = Some(rx);
        c.switching = true;
        view.busy = true;
        tx.send(Completion {
            reset_review: None,
            reset: false,
            publish: None,
            remote: None,
            commit: false,
            outcome: Ok(()),
            status: Ok(GitStatus::prepare(checkout(a.path(), "next"), a.path())),
        })
        .unwrap();
        c.bind(&mut view, if stale { second.tree() } else { first.tree() });
        assert_eq!(std::mem::take(&mut c.reconcile), !stale);
        assert!(!c.switching);
        if stale {
            assert!(view.status.is_none());
        } else {
            assert_eq!(
                view.status.as_ref().unwrap().as_ref().unwrap().branch.as_deref(),
                Some("next")
            );
        }
    }
}

#[test]
fn footer_review_shows_confirmation_and_escape_resumes_monitoring() {
    use crate::test_support::{Window, find, press};
    let dir = project_tempdir();
    let root = dir.path();
    let git = root.join(".git");
    for name in ["refs", "objects"] {
        fs::create_dir_all(git.join(name)).unwrap();
    }
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let project = open(root);
    let mut data = checkout(root, "main");
    data.changes.push(app_git::Change {
        path: "file".into(),
        original: None,
        index: '.',
        worktree: 'M',
        index_entry: vec![],
        conflict: false,
    });
    let review = app_git::reset::prepare(root, &checkout(root, "main"), &data, &|| false);
    if matches!(review, Err(Error::MissingGit)) {
        return;
    }
    let mut c = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    c.bind(&mut view, project.tree());
    view.footer = true;
    let (tx, rx) = mpsc::sync_channel(1);
    c.writing = Some(rx);
    tx.send(Completion {
        reset_review: Some(Ok(review.unwrap())),
        reset: false,
        publish: None,
        remote: None,
        commit: false,
        outcome: Ok(()),
        status: Ok(GitStatus::prepare(data, root)),
    })
    .unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    for (frame, events) in [vec![], vec![], press(egui::Key::Escape)].into_iter().enumerate() {
        let cancel = !events.is_empty();
        c.bind(&mut view, project.tree());
        view.footer = true;
        assert!(!view.visible && view.reviewing_reset());
        let widgets = window.frame(events, |ui| view.show_reset(ui, app_i18n::Language::English));
        if frame == 1 {
            find(&widgets, "git reset --hard HEAD");
        }
        assert!(view.take_action(|_| false).is_none());
        c.update(window.context(), &mut view, project.tree());
        assert_eq!(c.pending.is_some(), cancel);
    }
    assert!(!view.reviewing_reset());
}

#[test]
fn unsaved_document_vetoes_a_switch_from_the_footer_before_dispatch() {
    let dir = project_tempdir();
    let path = dir.path().join("file");
    fs::write(&path, "original").unwrap();
    let project = open(dir.path());
    let tree = project.tree().unwrap();
    let executor = Executor::default();
    let (tx, rx) = mpsc::channel();
    let mut editor = crate::app::editor::Editor::new(&executor, move || {
        let _ = tx.send(());
    });
    editor.poll(&project);
    editor.open(
        tree.file_request(tree.find_path(&path).unwrap()).unwrap(),
        crate::ide::OpenMode::Pin,
    );
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    editor.documents.active_mut().unwrap().replace(0..0, "!");
    let mut c = Coordinator::new(&executor, || {});
    let mut view = GitView::default();
    c.bind(&mut view, Some(tree));
    view.footer = true;
    view.replace(Ok(checkout(dir.path(), "main")));
    view.picker.action = Some(app_git::Switch::Existing(app_git::Branch {
        name: "dev".into(),
        oid: "def".into(),
        occupied: false,
    }));
    c.dispatch(&egui::Context::default(), &mut view, &project, &editor, false);
    assert_eq!(view.picker.error, Some(Text::GitBranchSave));
    assert!(!view.visible);
    view.request_reset(&egui::Context::default());
    c.dispatch(&egui::Context::default(), &mut view, &project, &editor, false);
    assert_eq!(view.notice, Some(Text::GitResetSave));
    assert!(!c.switching && c.writing.is_none());
    assert_eq!(
        editor
            .documents
            .active()
            .unwrap()
            .snapshot()
            .blocks()
            .collect::<String>(),
        "!original"
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
}

#[test]
fn commit_and_push_can_only_open_options_once_and_never_replays_a_failed_send() {
    use app_git::{
        Action,
        remotes::{Job, Operation},
    };
    let dir = project_tempdir();
    let project = open(dir.path());
    let mut c = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    c.bind(&mut view, project.tree());
    let (tx, rx) = mpsc::sync_channel(1);
    c.writing = Some(rx);
    tx.send(Completion {
        reset_review: None,
        reset: false,
        publish: Some("topic".into()),
        remote: None,
        commit: true,
        outcome: Ok(()),
        status: Ok(GitStatus::prepare(checkout(dir.path(), "topic"), dir.path())),
    })
    .unwrap();
    c.bind(&mut view, project.tree());
    assert_eq!(view.notice, Some(Text::GitCommitted));
    let Some(Action::Remote(job)) = view.take_action(|_| false) else {
        panic!("missing review")
    };
    assert!(matches!(*job,Job::Options(target) if target.operation==Operation::Push));
    view.picker.remote.finish(Err(Error::Failed));
    let mut actions = Vec::new();
    for turn in 0..8 {
        if turn == 5 {
            c.reset()
        }
        c.bind(&mut view, project.tree());
        view.visible = turn % 2 == 0;
        view.footer = true;
        view.replace(Ok(checkout(dir.path(), "topic")));
        actions.extend(view.take_action(|_| false));
    }
    assert!(actions.is_empty());
}

mod index;
mod initialize;

#[test]
fn reopening_after_interrupted_push_keeps_the_local_commit_and_waits_for_review() {
    use app_git::remotes::{Job, Operation, Reply, Target};
    let dir = project_tempdir();
    let project = open(dir.path());
    let root = project.tree().unwrap().root_path();
    let mut coordinator = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    coordinator.bind(&mut view, project.tree());
    let data = checkout(root, "topic");
    let target = Target::active(&data, Operation::Push).unwrap();
    view.replace(Ok(data));
    view.hide();
    let (tx, rx) = mpsc::sync_channel(1);
    coordinator.writing = Some(rx);
    tx.send(Completion {
        reset_review: None,
        reset: false,
        publish: None,
        remote: Some(Ok(Reply::PushUnknown)),
        commit: false,
        outcome: Ok(()),
        status: Ok(GitStatus::prepare(checkout(root, "topic"), root)),
    })
    .unwrap();
    coordinator.bind(&mut view, project.tree());
    view.visible = true;
    let data = view.status.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(Target::active(data, Operation::Push), Some(target.clone()));
    assert!(view.take_action(|_| false).is_none());
    view.picker.remote.begin(target.clone());
    assert!(matches!(view.take_action(|_| false), Some(app_git::Action::Remote(job)) if *job == Job::Options(target)));
}
