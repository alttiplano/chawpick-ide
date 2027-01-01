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
        view.visible = true;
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
