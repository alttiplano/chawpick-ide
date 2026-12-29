use super::*;
use std::{fs, path::Path, process::Command, time::Instant};

fn watch(path: &Path) -> (Session, mpsc::Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let mut session = Session::with_notifications(move || {
        let _ = tx.send(());
    });
    let (wake, ready) = mpsc::channel();
    session.open(&[path.into()], move || wake.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    session.poll();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    session.poll();
    assert!(!session.tree().unwrap().stale());
    (session, rx)
}

fn until(session: &mut Session, rx: &mpsc::Receiver<()>, done: impl Fn(&Tree) -> bool) {
    let start = Instant::now();
    while !done(session.tree().unwrap()) {
        assert!(start.elapsed() < Duration::from_secs(5));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        session.poll();
    }
}

#[test]
fn hidden_panel_applies_external_batches_and_keeps_the_selected_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("project");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/active"), []).unwrap();
    let (mut session, rx) = watch(root);
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    view.set_root(Some(tree.root().id()));
    view.sync(tree);
    let id = view.activate(tree, 1).unwrap();
    finish(&mut session, Some(id));
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    session.poll();
    let tree = session.tree().unwrap();
    view.sync(tree);
    view.select(tree, 2);
    let external = |script: &str| {
        assert!(
            Command::new("sh")
                .arg("-ec")
                .arg(script)
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        )
    };
    external(
        "i=0; while [ $i -lt 200 ]; do touch_name=src/f$i; : > $touch_name; i=$((i+1)); done; echo updated > src/tmp; mv src/tmp src/active; : > src/last",
    );
    until(&mut session, &rx, |t| t.find_path(&root.join("src/last")).is_some());
    assert_eq!(view.rows.len(), 3);
    assert_eq!(fs::read_to_string(root.join("src/active")).unwrap(), "updated\n");
    view.sync(session.tree().unwrap());
    assert_eq!(view.rows.len(), 204);
    assert_eq!(view.selection_path, Some(root.join("src/active")));
    external("mv src renamed; rm renamed/f0");
    until(&mut session, &rx, |t| {
        t.find_path(&root.join("renamed/active")).is_some() && t.find_path(&root.join("renamed/f0")).is_none()
    });
    view.track_paths(session.tree().unwrap());
    external("mv renamed/active renamed/current");
    until(&mut session, &rx, |t| {
        t.find_path(&root.join("renamed/current")).is_some()
    });
    let tree = session.tree().unwrap();
    view.sync(tree);
    assert_eq!(view.selection_path, Some(root.join("renamed/current")));
    assert_eq!(view.rows.len(), 203);
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let widgets = window.frame(vec![], |ui| {
        view.panel(ui, Language::English, Some(tree), &mut Default::default());
    });
    find(&widgets, "current");
    external("cd ..; mv project away");
    until(&mut session, &rx, Tree::root_missing);
    view.track_paths(session.tree().unwrap());
    assert!(view.rows.is_empty());
    assert!(view.selection_path.is_none());
    let widgets = window.frame(vec![], |ui| {
        view.panel(ui, Language::English, session.tree(), &mut Default::default());
    });
    find(&widgets, Language::English.text(Text::ExplorerRootUnavailable));
    assert!(!widgets.iter().any(|w| w.text == "current" || w.text == "renamed"));
    fs::rename(dir.path().join("away"), root).unwrap();
    until(&mut session, &rx, |t| t.find_path(&root.join("renamed")).is_some());
    let widgets = window.frame(vec![], |ui| {
        view.panel(ui, Language::English, session.tree(), &mut Default::default());
    });
    find(&widgets, "renamed");
    assert!(
        !widgets
            .iter()
            .any(|w| w.text == Language::English.text(Text::ExplorerRootUnavailable))
    );
}

#[cfg(not(debug_assertions))]
#[test]
#[ignore = "Optimized Linux measurement with two 60-second idle intervals"]
fn measure_external_changes() {
    fn ticks() -> u64 {
        let stat = fs::read_to_string("/proc/self/stat").unwrap();
        stat.rsplit_once(") ")
            .unwrap()
            .1
            .split_whitespace()
            .skip(11)
            .take(2)
            .map(|n| n.parse::<u64>().unwrap())
            .sum()
    }
    fn idle() {
        std::thread::sleep(Duration::from_secs(3));
        let start = ticks();
        let mut rss = Vec::new();
        for _ in 0..60 {
            std::thread::sleep(Duration::from_secs(1));
            let status = fs::read_to_string("/proc/self/status").unwrap();
            rss.push(
                status
                    .lines()
                    .find(|s| s.starts_with("VmRSS:"))
                    .unwrap()
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .parse::<u64>()
                    .unwrap(),
            );
        }
        rss.sort();
        eprintln!("60s CPU ticks {}, RSS {} KiB", ticks() - start, rss[29]);
    }
    let window = Window::new(vec2(293., 700.), 1., 1.);
    let mut view = ProjectView::default();
    let mut icons = Default::default();
    let mut render = |view: &mut ProjectView, tree: Option<&Tree>| {
        let output = window.run(vec![], |ui| {
            view.panel(ui, Language::English, tree, &mut icons);
        });
        std::hint::black_box(window.context().tessellate(output.shapes, 1.));
        output.widgets
    };
    render(&mut view, None);
    idle();
    let dir = tempfile::tempdir().unwrap();
    for n in 0..10000 {
        fs::write(dir.path().join(format!("module{n}.rs")), []).unwrap();
    }
    let (mut session, rx) = watch(dir.path());
    render(&mut view, session.tree());
    idle();
    assert!(rx.try_recv().is_err());
    let mut timings = Vec::new();
    for n in (0..30).rev() {
        let name = format!("entry{n}.rs");
        let path = dir.path().join(&name);
        let start = Instant::now();
        assert!(Command::new("touch").arg(&path).status().unwrap().success());
        until(&mut session, &rx, |t| t.find_path(&path).is_some());
        let widgets = render(&mut view, session.tree());
        find(&widgets, &name);
        timings.push(start.elapsed());
    }
    timings.sort();
    eprintln!(
        "external creation to frame median {:?}, p95 {:?}, max {:?}",
        timings[14], timings[28], timings[29]
    );
}
