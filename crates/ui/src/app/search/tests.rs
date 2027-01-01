use super::*;

#[test]
fn edits_share_one_deadline_and_hiding_cancels_it() {
    let mut c = Coordinator::new(&Executor::default(), || panic!("idle worker"));
    let ctx = egui::Context::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    for ms in [0, 40, 90] {
        assert!(c.schedule(true, true, at(ms)));
        assert!(!c.due(&ctx, at(ms)));
    }
    assert!(!c.due(&ctx, at(239)));
    assert!(c.due(&ctx, at(240)));
    assert!(!c.due(&ctx, at(241)));
    assert!(c.schedule(false, false, at(250)));
    assert!(c.schedule(true, false, at(260)));
    assert!(c.schedule(false, true, at(270)));
    assert!(!c.due(&ctx, at(500)));
}

#[test]
fn dropping_a_generation_unblocks_a_full_queue_and_rejects_late_replies() {
    let mut coordinator = Coordinator::new(&Executor::default(), || {});
    let mut view = Search::default();
    let (tx, rx) = mpsc::sync_channel(1);
    coordinator.replies = Some(rx);
    tx.send(Message::Finish(SearchStatus::Invalid)).unwrap();
    let thread = std::thread::spawn(move || tx.send(Message::Finish(SearchStatus::Failed)).is_err());
    coordinator.schedule(true, true, Instant::now());
    assert!(thread.join().unwrap());
    assert!(!coordinator.drain(&mut view));
    let (tx, rx) = mpsc::sync_channel(1);
    coordinator.replies = Some(rx);
    drop(tx);
    assert!(coordinator.drain(&mut view));
    assert_eq!(view.status, SearchStatus::Failed);
    assert!(!coordinator.drain(&mut view));
    coordinator.reset();
    assert!(!coordinator.active && coordinator.deadline.is_none());
}

#[test]
fn unsaved_text_replaces_disk_even_without_hits_and_closing_restores_disk() {
    use app_search::ReadKind;
    use std::{fs, path::Path};
    let dir = crate::test_support::project_tempdir();
    let path = Path::new("file.rs");
    let full = dir.path().join(path);
    fs::write(&full, "hit").unwrap();
    let mut project = app_project::Session::default();
    let (tx, rx) = mpsc::channel();
    project.open(&[dir.path().into()], move || {
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let tree = project.tree().unwrap();
    let version = tree.files().read(path, 100, || false).unwrap().version;
    let mut docs = Documents::default();
    let buffer = || app_editor::Buffer::build(["hit"], true, || false).unwrap();
    docs.open(dir.path().with_file_name("other").join(path), buffer(), version);
    docs.open(full.clone(), buffer(), version);
    let id = docs.active().unwrap().id();
    let mut rev = Revisions::default();
    let read = |rev: &mut Revisions, docs: &Documents| {
        rev.capture(tree, docs)
            .read(path, ReadKind::Content, || false)
            .unwrap()
            .0
    };
    docs.active_mut().unwrap().replace(0..3, "none");
    assert_eq!(read(&mut rev, &docs), "none");
    assert!(!rev.changed(tree, &docs));
    docs.active_mut().unwrap().replace(4..4, "\nhit");
    assert!(rev.changed(tree, &docs));
    assert_eq!(read(&mut rev, &docs), "none\nhit");
    docs.active_mut().unwrap().undo();
    assert_eq!(read(&mut rev, &docs), "none");
    docs.confirm(docs.active().unwrap().snapshot(), full, version);
    assert_eq!(read(&mut rev, &docs), "none");
    let draft = docs.close(id).unwrap();
    assert!(rev.changed(tree, &docs));
    assert_eq!(read(&mut rev, &docs), "hit");
    docs.recover(draft, version);
    assert_eq!(read(&mut rev, &docs), "none");
    docs.close(id);
    assert_eq!(read(&mut rev, &docs), "hit");
}

#[test]
fn real_worker_revalidates_when_reopened_and_recovers_from_invalid_patterns() {
    let dir = crate::test_support::project_tempdir();
    std::fs::write(dir.path().join("source"), "hit hit").unwrap();
    let mut project = app_project::Session::default();
    let (tx, ready) = mpsc::channel();
    project.open(&[dir.path().into()], move || {
        let _ = tx.send(());
    });
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let (wake, woken) = mpsc::channel();
    let mut c = Coordinator::new(&Executor::default(), move || {
        let _ = wake.send(());
    });
    let docs = Documents::default();
    let mut view = Search::default();
    let ctx = egui::Context::default();
    let now = Instant::now();
    c.begin(&mut view, project.tree());
    view.visible = true;
    view.options.regex = true;
    for (index, query) in ["[", "hit", "missing"].into_iter().enumerate() {
        let at = now + Duration::from_secs(index as u64);
        view.text = query.into();
        view.changed = true;
        c.update(&ctx, &mut view, project.tree(), &docs, at);
        assert_eq!(view.status, SearchStatus::Pending);
        c.update(&ctx, &mut view, project.tree(), &docs, at + DELAY);
        while c.replies.is_some() {
            woken.recv_timeout(Duration::from_secs(5)).unwrap();
            c.drain(&mut view);
        }
        if index == 0 {
            assert_eq!(view.status, SearchStatus::Invalid);
        } else {
            assert_eq!(view.status, SearchStatus::Done(Outcome::Complete { skipped: 0 }));
        }
        assert_eq!(view.total, if index == 1 { 2 } else { 0 });
    }
    view.visible = false;
    c.update(&ctx, &mut view, project.tree(), &docs, now);
    assert_eq!(view.status, SearchStatus::Idle);
    assert_eq!(view.text, "missing");
    view.visible = true;
    c.update(&ctx, &mut view, project.tree(), &docs, now);
    assert_eq!(c.deadline, Some(now + DELAY));
    view.text.clear();
    c.update(&ctx, &mut view, project.tree(), &docs, now);
    assert!(c.deadline.is_none());
    c.begin(&mut view, None);
    assert!(!view.options.regex);
}
