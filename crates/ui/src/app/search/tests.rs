mod benchmark;
mod persistence;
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

fn todo_project() -> (tempfile::TempDir, app_project::Session) {
    let dir = crate::test_support::project_tempdir();
    let mut project = app_project::Session::default();
    let (tx, ready) = mpsc::channel();
    project.open(&[dir.path().into()], move || {
        let _ = tx.send(());
    });
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    (dir, project)
}

#[test]
fn todo_is_lazy_progressive_and_independent_of_query_and_discards_cancelled_batches() {
    use std::fs;
    let (dir, project) = todo_project();
    let path = dir.path().join("a.rs");
    fs::write(&path, "// TODO: original").unwrap();
    let (tx, rx) = mpsc::channel();
    let mut c = Coordinator::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    let docs = Documents::default();
    let mut view = Search::default();
    let ctx = egui::Context::default();
    let now = Instant::now();
    c.begin(&mut view, project.tree());
    view.visible = true;
    let tick = |c: &mut Coordinator, v: &mut Search, time| c.update(&ctx, v, project.tree(), &docs, time);
    let wait = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    tick(&mut c, &mut view, now);
    assert_eq!(view.todo.status, SearchStatus::Idle);
    view.todo.open = true;
    tick(&mut c, &mut view, now);
    while view.todo.status == SearchStatus::Pending {
        wait();
        tick(&mut c, &mut view, now);
    }
    assert_eq!(view.todo.items[0].description, "original");
    view.todo.open = false;
    tick(&mut c, &mut view, now);
    let nested = dir.path().join("unseen");
    fs::create_dir(&nested).unwrap();
    fs::rename(&path, nested.join("z.rs")).unwrap();
    fs::write(&path, "// TODO: changed\n".repeat(70)).unwrap();
    view.todo.open = true;
    view.text = "changed".into();
    view.changed = true;
    tick(&mut c, &mut view, now);
    wait();
    tick(&mut c, &mut view, now);
    assert_eq!(view.todo.items.len(), 1);
    assert_eq!(view.todo.status, SearchStatus::Pending);
    view.visible = false;
    tick(&mut c, &mut view, now);
    assert_eq!(view.todo.items.len(), 1);
    assert_eq!(view.todo.items[0].description, "original");
    view.visible = true;
    tick(&mut c, &mut view, now);
    let resumed = now + Duration::from_millis(300);
    tick(&mut c, &mut view, resumed);
    while view.todo.status == SearchStatus::Pending || view.status == SearchStatus::Pending {
        wait();
        tick(&mut c, &mut view, resumed);
    }
    assert_eq!(view.total, 70);
    assert_eq!(view.todo.items.len(), 71);
    assert!(view.todo.items[70].path.ends_with("z.rs"));
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, "// TODO: revised\n".repeat(70)).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    fs::remove_file(nested.join("z.rs")).unwrap();
    view.todo.refresh = true;
    tick(&mut c, &mut view, resumed);
    while view.todo.status == SearchStatus::Pending {
        wait();
        tick(&mut c, &mut view, resumed);
    }
    assert_eq!(view.todo.items.len(), 70);
    assert_eq!(view.todo.items[0].description, "revised");
    assert_eq!(view.total, 70);
    c.begin(&mut view, None);
    assert!(!view.todo.open && view.todo.items.is_empty());
}

#[test]
fn todo_coalesces_editor_changes_and_reuses_unaffected_paths() {
    use std::{fs, path::Path};
    let (dir, project) = todo_project();
    let tree = project.tree().unwrap();
    let full = dir.path().join("file.rs");
    let source = "// TODO: disk";
    fs::write(&full, source).unwrap();
    fs::write(dir.path().join("same.py"), "# TODO stable").unwrap();
    let version = tree.files().read(Path::new("file.rs"), 100, || false).unwrap().version;
    let mut docs = Documents::default();
    docs.open(
        full.clone(),
        app_editor::Buffer::build([source], true, || false).unwrap(),
        version,
    );
    let id = docs.active().unwrap().id();
    let (tx, rx) = mpsc::channel();
    let mut c = Coordinator::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    let mut view = Search::default();
    let ctx = egui::Context::default();
    let now = Instant::now();
    c.begin(&mut view, Some(tree));
    view.visible = true;
    view.todo.open = true;
    let tick = |c: &mut Coordinator, v: &mut Search, docs: &Documents, ms| {
        c.update(&ctx, v, Some(tree), docs, now + Duration::from_millis(ms));
    };
    let finish = |c: &mut Coordinator, v: &mut Search, docs: &Documents, ms| {
        tick(c, v, docs, ms);
        tick(c, v, docs, ms + 150);
        while v.todo.status == SearchStatus::Pending {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            tick(c, v, docs, ms + 150);
        }
        assert_eq!(v.todo.status, SearchStatus::Done(Outcome::Complete { skipped: 0 }));
    };
    finish(&mut c, &mut view, &docs, 0);
    let stable = view.todo.items[1].clone();
    for (ms, text) in [(200, "a"), (260, "b"), (310, "c")] {
        docs.active_mut().unwrap().replace(0..1, text);
        tick(&mut c, &mut view, &docs, ms);
    }
    tick(&mut c, &mut view, &docs, 459);
    assert_eq!(view.todo.items.len(), 2);
    assert!(rx.try_recv().is_err());
    finish(&mut c, &mut view, &docs, 460);
    assert_eq!(view.todo.items.len(), 1);
    assert!(Arc::ptr_eq(&stable, &view.todo.items[0]));
    docs.active_mut().unwrap().replace(0..source.len(), "\n// TODO: editor");
    finish(&mut c, &mut view, &docs, 700);
    assert_eq!(view.todo.items[0].line, 2);
    assert_eq!(view.todo.items[0].description, "editor");
    docs.active_mut().unwrap().undo();
    finish(&mut c, &mut view, &docs, 900);
    assert_eq!(view.todo.items.len(), 1);
    let draft = docs.close(id).unwrap();
    finish(&mut c, &mut view, &docs, 1100);
    assert_eq!(view.todo.items[0].description, "disk");
    docs.recover(draft, version);
    finish(&mut c, &mut view, &docs, 1300);
    assert_eq!(view.todo.items.len(), 1);
    docs.active_mut().unwrap().replace(0..source.len(), "// TODO saved");
    finish(&mut c, &mut view, &docs, 1500);
    let before = view.todo.items[0].clone();
    docs.confirm(docs.active().unwrap().snapshot(), full, version);
    finish(&mut c, &mut view, &docs, 1700);
    assert!(!Arc::ptr_eq(&before, &view.todo.items[0]));
    assert_eq!(view.todo.items[0].description, "saved");
    assert!(Arc::ptr_eq(&stable, &view.todo.items[1]));
}

#[test]
fn visible_todo_follows_native_create_edit_rename_and_delete() {
    use std::fs;
    let dir = crate::test_support::project_tempdir();
    let (tx, rx) = mpsc::channel();
    let wake = move || {
        let _ = tx.send(());
    };
    let mut project = app_project::Session::with_notifications(wake.clone());
    project.open(&[dir.path().into()], wake.clone());
    let timeout = Duration::from_secs(5);
    // Wait for both the initial listing and the native subscription.
    for _ in 0..2 {
        rx.recv_timeout(timeout).unwrap();
        project.poll();
    }
    assert!(!project.tree().unwrap().stale());
    let mut coordinator = Coordinator::new(&Executor::default(), wake);
    let ctx = egui::Context::default();
    let docs = Documents::default();
    let mut view = Search::default();
    coordinator.begin(&mut view, project.tree());
    view.visible = true;
    view.todo.open = true;
    let mut expect = |expected: Option<(&str, &str)>| {
        let start = Instant::now();
        loop {
            project.poll();
            coordinator.update(&ctx, &mut view, project.tree(), &docs, Instant::now());
            let items = &view.todo.items;
            if view.todo.status == SearchStatus::Done(Outcome::Complete { skipped: 0 })
                && match expected {
                    None => items.is_empty(),
                    Some((path, text)) => {
                        items.len() == 1 && items[0].path.ends_with(path) && items[0].description == text
                    }
                }
            {
                break;
            }
            assert!(start.elapsed() < timeout, "waiting for {expected:?}");
            let _ = rx.recv_timeout(DELAY);
        }
    };
    expect(None);
    let source = dir.path().join("a.rs");
    let target = dir.path().join("b.rs");
    fs::write(&source, "// TODO: first").unwrap();
    expect(Some(("a.rs", "first")));
    fs::write(&source, "// TODO: other").unwrap();
    expect(Some(("a.rs", "other")));
    fs::rename(source, &target).unwrap();
    expect(Some(("b.rs", "other")));
    fs::remove_file(target).unwrap();
    expect(None);
}

fn finish_todo(c: &mut Coordinator, view: &mut Search, tree: &Tree, docs: &Documents, rx: &Receiver<()>) {
    let ctx = egui::Context::default();
    let now = Instant::now();
    view.visible = true;
    view.todo.open = true;
    c.update(&ctx, view, Some(tree), docs, now);
    c.update(&ctx, view, Some(tree), docs, now + DELAY);
    while view.todo.status == SearchStatus::Pending {
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        c.update(&ctx, view, Some(tree), docs, now + DELAY);
    }
}

#[test]
fn reopening_enumerates_new_paths_removals_and_ignore_rules() {
    use std::fs;
    let (dir, project) = todo_project();
    let profile = tempfile::tempdir().unwrap();
    let tree = project.tree().unwrap();
    let root = dir.path();
    let docs = Documents::default();
    let (tx, rx) = mpsc::channel();
    let mut c = Coordinator::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    let mut view = Search::default();
    c.begin(&mut view, Some(tree));
    c.todo.profile = Some(app_search::cache::Store::new(profile.path().into()));
    fs::write(root.join("a.rs"), "// TODO: saved").unwrap();
    fs::write(root.join("b.rs"), "// TODO: ignored").unwrap();
    fs::write(root.join("c.rs"), "").unwrap();
    finish_todo(&mut c, &mut view, tree, &docs, &rx);
    assert_eq!(view.todo.items.len(), 2);
    view.todo.open = false;
    c.update(&egui::Context::default(), &mut view, Some(tree), &docs, Instant::now());
    fs::rename(root.join("a.rs"), root.join("moved.rs")).unwrap();
    fs::write(root.join(".gitignore"), "b.rs\n").unwrap();
    fs::write(root.join("c.rs"), "// TODO: new").unwrap();
    finish_todo(&mut c, &mut view, tree, &docs, &rx);
    assert_eq!(view.todo.items.len(), 2);
    assert_eq!(view.todo.items[0].description, "new");
    assert!(view.todo.items[1].path.ends_with("moved.rs"));
}

#[test]
fn rapid_tab_returns_defer_verification_and_only_slow_checks_show_activity() {
    let (dir, project) = todo_project();
    let file = dir.path().join("a.rs");
    std::fs::write(&file, "// TODO: original").unwrap();
    let executor = Executor::new(1);
    let (tx, rx) = mpsc::channel();
    let mut c = Coordinator::new(&executor, move || {
        let _ = tx.send(());
    });
    let tree = project.tree().unwrap();
    let docs = Documents::default();
    let mut view = Search::default();
    c.begin(&mut view, Some(tree));
    view.todo.open = true;
    let ctx = egui::Context::default();
    let start = Instant::now();
    let mut tick = |view: &mut Search, visible, ms| {
        view.visible = visible;
        c.update(&ctx, view, Some(tree), &docs, start + Duration::from_millis(ms));
    };
    tick(&mut view, true, 0);
    while view.todo.status == SearchStatus::Pending {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        tick(&mut view, true, 1);
    }
    let original = view.todo.items[0].clone();
    let done = SearchStatus::Done(Outcome::Complete { skipped: 0 });
    let mut returned = 0;
    for _ in 0..20 {
        returned += 400;
        tick(&mut view, false, returned - 50);
        tick(&mut view, true, returned);
        tick(&mut view, true, returned + 299);
        assert_eq!(view.todo.status, done);
        assert!(Arc::ptr_eq(&original, &view.todo.items[0]));
    }
    assert!(rx.try_recv().is_err());
    let blocker = executor.group(Priority::Interactive, 1);
    let (release, wait) = mpsc::channel();
    blocker
        .submit(move |_| wait.recv_timeout(Duration::from_secs(10)).unwrap())
        .unwrap();
    std::fs::write(&file, "// TODO: revised").unwrap();
    tick(&mut view, true, returned + 300);
    assert_eq!(view.todo.status, SearchStatus::Pending);
    tick(&mut view, true, returned + 499);
    assert_eq!(view.todo.quiet.as_ref(), Some(&done));
    tick(&mut view, true, returned + 500);
    assert!(view.todo.quiet.is_none());
    assert!(Arc::ptr_eq(&original, &view.todo.items[0]));
    release.send(()).unwrap();
    while view.todo.status == SearchStatus::Pending {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        tick(&mut view, true, returned + 501);
    }
    assert_eq!(view.todo.items[0].description, "revised");
    tick(&mut view, false, returned + 550);
    tick(&mut view, true, returned + 600);
    view.todo.refresh = true;
    tick(&mut view, true, returned + 601);
    assert_eq!(view.todo.status, SearchStatus::Pending);
    assert!(view.todo.quiet.is_none());
}
