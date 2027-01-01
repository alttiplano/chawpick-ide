use super::*;
use std::{fs, path::Path};
const TIMEOUT: Duration = Duration::from_secs(10);

struct Client {
    executor: Executor,
    c: Coordinator,
    view: Search,
    rx: Receiver<()>,
}

impl Client {
    fn new(profile: Option<&Path>, project: &app_project::Session) -> Self {
        let executor = Executor::new(1);
        let (tx, rx) = mpsc::channel();
        let mut c = Coordinator::new(&executor, move || {
            let _ = tx.send(());
        });
        c.bind(profile.map(Path::to_owned));
        let mut view = Search::default();
        c.sync_project(&mut view, project);
        Self { executor, c, view, rx }
    }

    fn finish(&mut self, project: &app_project::Session, docs: &Documents) {
        finish_todo(&mut self.c, &mut self.view, project.tree().unwrap(), docs, &self.rx);
        self.flush();
    }

    fn flush(&self) {
        // A FIFO barrier on the single test worker includes pending writes and removals.
        let group = self.executor.group(Priority::Background, 1);
        let (tx, rx) = mpsc::channel();
        group.submit(move |_| tx.send(()).unwrap()).unwrap();
        rx.recv_timeout(TIMEOUT).unwrap();
    }

    fn sync(&mut self, project: &app_project::Session) {
        self.c.sync_project(&mut self.view, project);
        self.flush();
    }
}

fn open(project: &mut app_project::Session, path: &Path) {
    let (tx, rx) = mpsc::channel();
    project.open(&[path.into()], move || tx.send(()).unwrap());
    rx.recv_timeout(TIMEOUT).unwrap();
    project.poll();
}

#[test]
fn idle_search_and_hidden_or_folded_todos_request_no_work_or_repaints() {
    let (dir, project) = todo_project();
    fs::write(dir.path().join("a.rs"), "// TODO: original").unwrap();
    let profile = tempfile::tempdir().unwrap();
    let docs = Documents::default();
    Client::new(Some(profile.path()), &project).finish(&project, &docs);
    let mut client = Client::new(Some(profile.path()), &project);
    let ctx = egui::Context::default();
    ctx.set_repaint_observer(|_| panic!("idle search requested a repaint"));
    let start = Instant::now();
    for i in 0..100 {
        client.c.sync_project(&mut client.view, &project);
        client.view.visible = i % 2 == 0;
        client.view.todo.open = !client.view.visible;
        client.c.update(
            &ctx,
            &mut client.view,
            project.tree(),
            &docs,
            start + Duration::from_secs(i),
        );
        assert!(client.c.deadline.is_none() && client.c.replies.is_none());
        assert_eq!(client.view.todo.status, SearchStatus::Idle);
        assert!(client.view.todo.items.is_empty());
    }
    client.flush();
    assert!(client.rx.try_recv().is_err());
}

#[test]
fn only_confirmed_transitions_discard_the_active_profiles_snapshot() {
    let dir = crate::test_support::project_tempdir();
    let a = dir.path().join("one/project");
    let b = dir.path().join("two/project");
    for root in [&a, &b] {
        fs::create_dir_all(root).unwrap();
    }
    fs::write(a.join("file.rs"), "// TODO: original").unwrap();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let one = first.path().join("search/todo.json");
    let two = second.path().join("search/todo.json");
    let docs = Documents::default();
    let mut project = app_project::Session::default();
    open(&mut project, &a);
    let mut client = Client::new(Some(first.path()), &project);
    client.finish(&project, &docs);
    let original = fs::read(&one).unwrap();
    client.c.reset();
    client.c.bind(Some(second.path().into()));
    client.sync(&project);
    assert!(client.view.todo.items.is_empty());
    client.finish(&project, &docs);
    assert!(two.exists());
    client.view.todo.open = false;
    project.remove_recent(a.clone());
    project.open(&[], || {});
    client.sync(&project);
    open(&mut project, &dir.path().join("missing"));
    client.sync(&project);
    assert!(two.exists());
    let (tx, rx) = mpsc::channel();
    project.refresh(move || tx.send(()).unwrap());
    rx.recv_timeout(TIMEOUT).unwrap();
    project.poll();
    client.sync(&project);
    assert!(two.exists());
    open(&mut project, &b);
    client.sync(&project);
    assert!(!two.exists());
    assert!(client.view.todo.items.is_empty());
    client.finish(&project, &docs);
    assert!(two.exists());
    project.close();
    client.sync(&project);
    assert!(!two.exists());
    assert_eq!(fs::read(&one).unwrap(), original);
    open(&mut project, &a);
    client.c.bind(None);
    client.sync(&project);
    client.finish(&project, &docs);
    assert_eq!(client.view.todo.items.len(), 1);
    assert!(!two.exists());
    assert_eq!(fs::read(one).unwrap(), original);
}

#[test]
fn old_cache_restores_before_verification_and_is_rewritten_in_compact_form() {
    let (dir, project) = todo_project();
    let profile = tempfile::tempdir().unwrap();
    let path = profile.path().join("search/todo.json");
    let tree = project.tree().unwrap();
    let file = Path::new("file.rs");
    fs::write(dir.path().join(file), "// TODO: original").unwrap();
    let version = tree.files().read(file, 100, || false).unwrap().version;
    let location = app_search::cache::Location::new(profile.path(), dir.path(), tree.directory_id().unwrap());
    let original = serde_json::json!({
        "schema": 1, "rules": 1, "location": location,
        "files": [[file.as_os_str(), {
            "version": version, "markers": [{"start": 3, "line": 1, "description": "original"}]
        }]]
    });
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, original.to_string()).unwrap();
    fs::write(dir.path().join(file), "// TODO: changed").unwrap();

    let mut client = Client::new(Some(profile.path()), &project);
    let docs = Documents::default();
    let ctx = egui::Context::default();
    client.view.visible = true;
    client.view.todo.open = true;
    let tick = |client: &mut Client| {
        client
            .c
            .update(&ctx, &mut client.view, Some(tree), &docs, Instant::now())
    };
    tick(&mut client);
    client.rx.recv_timeout(TIMEOUT).unwrap();
    tick(&mut client);
    assert_eq!(client.view.todo.status, SearchStatus::Pending);
    let task = &client.view.todo.items[0];
    assert_eq!(task.description, "original");
    assert_eq!(task.range, 3..7);
    assert!(task.version == Version::Disk(version));

    client.finish(&project, &docs);
    assert_eq!(client.view.todo.items[0].description, "changed");
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["schema"], 2);
    assert_eq!(saved["files"][0][0], "file.rs");
    let reloaded = location
        .load::<app_project::CachedFileVersion>(|v| usize::try_from(v.0.byte_len()).ok())
        .unwrap();
    assert!(client.view.todo.items[0].version == Version::Disk(reloaded[file].version.0));
}

#[test]
fn restart_shows_saved_tasks_before_verification_then_reconciles_and_keeps_drafts_private() {
    let (dir, project) = todo_project();
    let profile = tempfile::tempdir().unwrap();
    let path = profile.path().join("search/todo.json");
    let file = dir.path().join("one.rs");
    let removed = dir.path().join("old.rs");
    let added = dir.path().join("added.rs");
    fs::write(&file, "// TODO: original").unwrap();
    fs::write(&removed, "// TODO: removed").unwrap();
    let mut docs = Documents::default();
    let mut initial = Client::new(Some(profile.path()), &project);
    initial.finish(&project, &docs);
    assert_eq!(initial.view.todo.items.len(), 2);
    drop(initial);
    drop(project);

    fs::write(&file, "// TODO: changed").unwrap();
    fs::remove_file(removed).unwrap();
    fs::write(&added, "// TODO: added").unwrap();
    let mut project = app_project::Session::default();
    open(&mut project, dir.path());
    let mut client = Client::new(Some(profile.path()), &project);
    let ctx = egui::Context::default();
    let now = Instant::now();
    client.view.visible = true;
    let tick = |client: &mut Client| client.c.update(&ctx, &mut client.view, project.tree(), &docs, now);
    tick(&mut client);
    client.flush();
    assert!(client.view.todo.items.is_empty() && client.rx.try_recv().is_err());
    client.view.todo.open = true;
    tick(&mut client);
    client.rx.recv_timeout(TIMEOUT).unwrap();
    // Keep the verifier queued behind a barrier before applying the cache reply.
    let blocker = client.executor.group(Priority::Interactive, 1);
    let (release, wait) = mpsc::channel();
    blocker
        .submit(move |_| {
            wait.recv_timeout(TIMEOUT).unwrap();
        })
        .unwrap();
    tick(&mut client);
    assert_eq!(client.view.todo.status, SearchStatus::Pending);
    assert_eq!(client.view.todo.items[0].description, "removed");
    assert_eq!(client.view.todo.items[1].description, "original");
    release.send(()).unwrap();
    client.finish(&project, &docs);
    assert_eq!(client.view.todo.items.len(), 2);
    assert_eq!(client.view.todo.items[0].description, "added");
    assert_eq!(client.view.todo.items[1].description, "changed");

    let version = project
        .tree()
        .unwrap()
        .files()
        .read(Path::new("one.rs"), 100, || false)
        .unwrap()
        .version;
    docs.open(
        file.clone(),
        app_editor::Buffer::build(["// TODO: changed"], true, || false).unwrap(),
        version,
    );
    docs.active_mut().unwrap().replace(9..16, "private draft");
    client.view.todo.refresh = true;
    client.finish(&project, &docs);
    assert_eq!(client.view.todo.items[1].description, "private draft");
    let saved = fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("private draft"));
    assert!(saved.contains("changed"));
    drop(client);
    let mut clean = Client::new(Some(profile.path()), &project);
    fs::remove_file(added).unwrap();
    fs::write(&file, "").unwrap();
    clean.finish(&project, &Documents::default());
    assert!(clean.view.todo.items.is_empty());
    assert!(!fs::read_to_string(&path).unwrap().contains("changed"));
    fs::write(&file, "// TODO: back").unwrap();
    let mut again = Client::new(Some(profile.path()), &project);
    again.finish(&project, &Documents::default());
    assert_eq!(again.view.todo.items[0].description, "back");
}

#[test]
fn partial_truncated_or_unwritable_results_leave_the_last_good_publication_alone() {
    let (dir, project) = todo_project();
    let profile = tempfile::tempdir().unwrap();
    let path = profile.path().join("search/todo.json");
    let file = dir.path().join("a.rs");
    fs::write(&file, "// TODO: saved").unwrap();
    let mut client = Client::new(Some(profile.path()), &project);
    let docs = Documents::default();
    client.finish(&project, &docs);
    let before = fs::read(&path).unwrap();
    fs::File::create(&file)
        .unwrap()
        .set_len(app_search::MAX_FILE_BYTES as u64 + 1)
        .unwrap();
    client.view.todo.refresh = true;
    client.finish(&project, &docs);
    assert_eq!(
        client.view.todo.status,
        SearchStatus::Done(Outcome::Complete { skipped: 1 })
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::write(&file, "// TODO: many\n".repeat(app_search::RESULT_LIMIT + 1)).unwrap();
    client.view.todo.refresh = true;
    client.finish(&project, &docs);
    assert!(matches!(
        client.view.todo.status,
        SearchStatus::Done(Outcome::Truncated { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::write(&file, "// TODO: memory").unwrap();
    fs::write(&path, "{invalid").unwrap();
    let mut recovered = Client::new(Some(profile.path()), &project);
    recovered.finish(&project, &docs);
    assert_eq!(recovered.view.todo.items[0].description, "memory");
    assert!(fs::read_to_string(&path).unwrap().contains("memory"));
    let blocked = profile.path().join("blocked");
    fs::write(&blocked, "").unwrap();
    let mut memory = Client::new(Some(&blocked), &project);
    memory.finish(&project, &docs);
    assert_eq!(memory.view.todo.items[0].description, "memory");
}

#[test]
fn replacing_or_removing_the_directory_discards_its_snapshot_while_folded() {
    let parent = crate::test_support::project_tempdir();
    let root = parent.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("file.rs"), "// TODO original").unwrap();
    let mut project = app_project::Session::default();
    open(&mut project, &root);
    let profile = tempfile::tempdir().unwrap();
    let path = profile.path().join("search/todo.json");
    let docs = Documents::default();
    let mut client = Client::new(Some(profile.path()), &project);
    client.finish(&project, &docs);
    client.view.todo.open = false;
    fs::rename(&root, parent.path().join("first")).unwrap();
    fs::create_dir(&root).unwrap();
    open(&mut project, &root);
    client.sync(&project);
    assert!(!path.exists());
    assert!(client.view.todo.items.is_empty());
    client.finish(&project, &docs);
    assert!(path.exists());
    client.view.todo.open = false;
    fs::rename(&root, parent.path().join("second")).unwrap();
    open(&mut project, &root);
    client.sync(&project);
    assert!(!path.exists());
}

#[test]
fn pending_writes_cannot_cross_sign_out_or_a_confirmed_switch() {
    for sign_out in [true, false] {
        let (dir, mut project) = todo_project();
        let other = crate::test_support::project_tempdir();
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("search/todo.json");
        let docs = Documents::default();
        let mut client = Client::new(Some(profile.path()), &project);
        client.finish(&project, &docs);
        let saved = fs::read(&path).unwrap();
        fs::write(dir.path().join("file.rs"), "// TODO: late").unwrap();
        client.view.todo.refresh = true;
        let ctx = egui::Context::default();
        let now = Instant::now();
        let blocker = client.executor.group(Priority::Interactive, 1);
        client.c.update(&ctx, &mut client.view, project.tree(), &docs, now);
        let release = loop {
            client.rx.recv_timeout(TIMEOUT).unwrap();
            let (release, wait) = mpsc::channel();
            blocker
                .submit(move |_| {
                    wait.recv_timeout(TIMEOUT).unwrap();
                })
                .unwrap();
            client.c.update(&ctx, &mut client.view, project.tree(), &docs, now);
            if client.view.todo.status != SearchStatus::Pending {
                break release;
            }
            release.send(()).unwrap();
        };
        assert_eq!(client.view.todo.items.len(), 1);
        if sign_out {
            client.c.reset();
        } else {
            open(&mut project, other.path());
            client.c.sync_project(&mut client.view, &project);
        }
        release.send(()).unwrap();
        client.flush();
        if sign_out {
            assert_eq!(fs::read(&path).unwrap(), saved);
        } else {
            assert!(!path.exists());
        }
    }
}

#[test]
fn todo_expansion_survives_restart_without_scanning_a_hidden_tab() {
    let profile = tempfile::tempdir().unwrap();
    let root = crate::test_support::project_tempdir();
    for (expected, next) in [(false, true), (true, false), (false, false)] {
        let mut project = app_project::Session::default();
        project.start_profile(Some(profile.path().into()));
        open(&mut project, root.path());
        let mut ide = crate::ide::Ide::default();
        let mut c = Coordinator::new(&Executor::default(), || panic!("hidden TODO started a scan"));
        c.bind(Some(profile.path().into()));
        c.sync_project(ide.search(), &project);
        assert_eq!(ide.search().todo.open, expected);
        c.update(
            &egui::Context::default(),
            ide.search(),
            project.tree(),
            &Documents::default(),
            Instant::now(),
        );
        assert_eq!(ide.search().todo.status, SearchStatus::Idle);
        ide.search().visible = true;
        ide.search().todo.open = next;
        ide.save_project(&mut project);
        assert_eq!(project.tree().unwrap().explorer_state().todo_open, next);
    }
    assert!(!profile.path().join("search/todo.json").exists());
}
