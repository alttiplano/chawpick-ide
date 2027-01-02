use super::*;
use crate::{app::editor::Editor, ide::OpenMode};
use egui::{Event, vec2};
use std::{fs, path::Path};

const WAIT: Duration = Duration::from_secs(30);

struct Run<'a> {
    tree: &'a Tree,
    executor: Executor,
    search: Coordinator,
    view: Search,
    docs: Documents,
    ctx: egui::Context,
    rx: Receiver<Instant>,
}

impl<'a> Run<'a> {
    fn new(tree: &'a Tree, profile: Option<&Path>, workers: usize) -> Self {
        let executor = Executor::new(workers);
        let (tx, rx) = mpsc::channel();
        let mut search = Coordinator::new(&executor, move || {
            let _ = tx.send(Instant::now());
        });
        search.bind(profile.map(Path::to_owned));
        let mut view = Search::default();
        search.begin(&mut view, Some(tree));
        view.visible = true;
        Self {
            tree,
            executor,
            search,
            view,
            docs: Documents::default(),
            ctx: egui::Context::default(),
            rx,
        }
    }

    fn tick(&mut self, now: Instant) {
        self.search
            .update(&self.ctx, &mut self.view, Some(self.tree), &self.docs, now);
    }

    fn wait(&self) -> Instant {
        self.rx.recv_timeout(WAIT).unwrap()
    }

    // FIFO fence for single-worker runs, including publication and cancellation.
    fn flush(&self) {
        let group = self.executor.group(Priority::Background, 1);
        let (tx, rx) = mpsc::channel();
        group.submit(move |_| tx.send(()).unwrap()).unwrap();
        rx.recv_timeout(WAIT).unwrap();
    }

    fn todos(&mut self, count: usize, previous: Option<&str>) -> [Duration; 3] {
        let mut draw = Search::benchmark_panel(self.tree);
        draw(&mut self.view, vec![]);
        self.view.todo.open = true;
        let start = Instant::now();
        self.tick(start);
        let mut first = None;
        while self.view.todo.status == SearchStatus::Pending {
            self.wait();
            self.tick(Instant::now());
            draw(&mut self.view, vec![]);
            if !self.view.todo.items.is_empty() && first.is_none() {
                first = Some(start.elapsed());
                if let Some(description) = previous {
                    assert_eq!(self.view.todo.items.len(), count);
                    assert_eq!(self.view.todo.status, SearchStatus::Pending);
                    assert_eq!(self.view.todo.items[0].description, description);
                }
            }
        }
        let verified = start.elapsed();
        assert_eq!(
            self.view.todo.status,
            SearchStatus::Done(Outcome::Complete { skipped: 0 })
        );
        assert_eq!(self.view.todo.items.len(), count);
        self.flush();
        [first.unwrap(), verified, start.elapsed()]
    }

    fn query(&mut self, n: usize, pattern: &str) -> [Duration; 3] {
        let mut draw = Search::benchmark_panel(self.tree);
        draw(&mut self.view, vec![]);
        self.view.text = pattern.into();
        self.view.changed = true;
        let key = Instant::now();
        self.tick(key);
        std::thread::sleep(self.search.deadline.unwrap().saturating_duration_since(Instant::now()));
        let sent = Instant::now();
        self.tick(sent);
        let first = self.wait();
        self.tick(Instant::now());
        let rows = draw(&mut self.view, vec![]);
        let visible = key.elapsed();
        while self.view.status == SearchStatus::Pending {
            self.wait();
            self.tick(Instant::now());
            draw(&mut self.view, vec![]);
        }
        let hits = match pattern {
            "cache" => 2 * n,
            "unique_hit" => 1,
            _ => 0,
        };
        assert_eq!(self.view.total, hits.min(app_search::RESULT_LIMIT));
        assert_eq!(rows > 0, hits > 0);
        let outcome = if hits > app_search::RESULT_LIMIT {
            Outcome::Truncated { skipped: 0 }
        } else {
            Outcome::Complete { skipped: 0 }
        };
        assert_eq!(self.view.status, SearchStatus::Done(outcome));
        [first.duration_since(sent), visible, sent.elapsed()]
    }

    fn both(&mut self, project: &app_project::Session, n: usize) -> [Duration; 5] {
        let mut draw = Search::benchmark_panel(self.tree);
        draw(&mut self.view, vec![]);
        let (tx, rx) = mpsc::channel();
        let mut editor = Editor::new(&self.executor, move || {
            let _ = tx.send(());
        });
        editor.poll(project);
        self.view.text = "cache".into();
        self.view.changed = true;
        let now = Instant::now();
        self.tick(now);
        self.view.todo.open = true;
        let start = Instant::now();
        self.tick(now + DELAY);
        // Hold the consumer until Search fills all four slots and TODO posts its slice.
        for _ in 0..=BATCHES {
            self.wait();
        }
        let file = self.tree.files().request(Path::new("0000/000001.rs")).unwrap();
        let open = Instant::now();
        editor.open(file, OpenMode::Preview);
        rx.recv_timeout(WAIT).unwrap();
        editor.poll(project);
        let opened = open.elapsed();
        let doc = editor.documents.active_mut().unwrap();
        let edit = Instant::now();
        doc.replace(0..0, "x");
        let typed = edit.elapsed();
        doc.undo();
        let save = Instant::now();
        editor.save_active(false);
        while editor.saving() {
            rx.recv_timeout(WAIT).unwrap();
            editor.poll(project);
        }
        let saved = save.elapsed();
        self.tick(Instant::now());
        let rows = draw(&mut self.view, vec![]);
        assert!((1..50).contains(&rows));
        let scroll = Instant::now();
        draw(
            &mut self.view,
            vec![
                Event::PointerMoved(egui::pos2(80., 120.)),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -48.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let scrolled = scroll.elapsed();
        let mut max_rows = rows;
        while self.view.status == SearchStatus::Pending || self.view.todo.status == SearchStatus::Pending {
            self.wait();
            self.tick(Instant::now());
            max_rows = max_rows.max(draw(&mut self.view, vec![]));
        }
        let elapsed = start.elapsed();
        assert_eq!(self.view.total, (2 * n).min(app_search::RESULT_LIMIT));
        assert_eq!(self.view.todo.items.len(), n / 100);
        assert_eq!(
            self.view.todo.status,
            SearchStatus::Done(Outcome::Complete { skipped: 0 })
        );
        println!(
            "rows={max_rows} hits={} tasks={}",
            self.view.total,
            self.view.todo.items.len()
        );
        [opened, typed, saved, scrolled, elapsed]
    }
}

#[cfg(target_os = "linux")]
fn memory() -> String {
    fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .filter(|s| s.starts_with("VmRSS:") || s.starts_with("VmHWM:"))
        .map(|s| s.split_whitespace().nth(1).unwrap())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(target_os = "linux")]
fn ticks() -> u64 {
    let stat = fs::read_to_string("/proc/self/stat").unwrap();
    stat.rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .skip(11)
        .take(2)
        .map(|s| s.parse::<u64>().unwrap())
        .sum()
}

#[cfg(target_os = "linux")]
fn read_bytes() -> (u64, u64) {
    let report = fs::read_to_string("/proc/self/io").unwrap();
    let n = report.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap();
    (n, n + report.len() as u64)
}

fn cycles(tree: &Tree) {
    let mut run = Run::new(tree, None, 1);
    for _ in 0..100 {
        run.tick(Instant::now());
    }
    assert!(run.rx.try_recv().is_err());
    for turn in 1..=20 {
        run.view.todo.open = true;
        run.view.text = "cache".into();
        let now = Instant::now();
        run.tick(now);
        run.wait();
        assert!(run.search.due(&run.ctx, now + DELAY));
        run.search.start(&mut run.view, tree, &run.docs);
        for _ in 0..BATCHES {
            run.wait();
        }
        let cancel = Instant::now();
        run.view.todo.open = false;
        run.view.text.clear();
        run.tick(now + DELAY);
        run.flush();
        let delay = cancel.elapsed();
        assert!(run.rx.try_recv().is_err());
        assert_eq!(run.view.todo.status, SearchStatus::Idle);
        assert_eq!(run.view.status, SearchStatus::Idle);
        println!("cycle={turn} fence_us={}", delay.as_micros());
        #[cfg(target_os = "linux")]
        if matches!(turn, 1 | 10 | 20) {
            println!("cycle={turn} peak/rss KiB={}", memory());
        }
    }
}

fn report<const N: usize>(n: usize, label: &str, mut job: impl FnMut() -> [Duration; N]) {
    job();
    #[cfg(target_os = "linux")]
    let start = ticks();
    let samples = [(); 5].map(|_| job());
    #[cfg(target_os = "linux")]
    println!("{n} {label} cpu_ticks={} peak/rss KiB={}", ticks() - start, memory());
    for i in 0..N {
        let mut times = samples.map(|s| s[i].as_nanos());
        times.sort_unstable();
        println!("{n} {label} {i} median={}ns max={}ns", times[2], times[4]);
    }
}

#[test]
#[ignore = "release measurements with temporary projects of up to 100000 files"]
fn search_todo_benchmark() {
    for n in [1000, 10000, 100000] {
        let (dir, project) = todo_project();
        let tree = project.tree().unwrap();
        for i in 1..=n {
            let folder = dir.path().join(format!("{:04}", (i - 1) / 100));
            if i % 100 == 1 {
                fs::create_dir(&folder).unwrap();
            }
            let marker = if i % 100 == 0 {
                "// TODO: Review\n"
            } else {
                "// ready\n"
            };
            let last = if i == n { "// unique_hit\n" } else { "" };
            fs::write(
                folder.join(format!("{i:06}.rs")),
                format!("fn probe() {{}}\n// cache cache\n{marker}{last}"),
            )
            .unwrap();
        }
        for pattern in ["cache", "unique_hit", "absent_token"] {
            report(n, pattern, || Run::new(tree, None, 1).query(n, pattern));
        }
        let profile = tempfile::tempdir().unwrap();
        let cache = profile.path().join("search/todo.json");
        report(n, "cold", || {
            if cache.exists() {
                fs::remove_file(&cache).unwrap();
            }
            Run::new(tree, Some(profile.path()), 1).todos(n / 100, None)
        });
        println!("{n} JSON bytes={}", fs::metadata(&cache).unwrap().len());
        let task = dir.path().join("0000/000100.rs");
        let original = fs::read_to_string(&task).unwrap();
        let changed = original.replace("Review", "Revised");
        let mut flip = false;
        report(n, "restore", || {
            let mut run = Run::new(tree, Some(profile.path()), 1);
            flip = !flip;
            fs::write(&task, if flip { &changed } else { &original }).unwrap();
            #[cfg(target_os = "linux")]
            let before = read_bytes().1 + fs::metadata(&cache).unwrap().len();
            let times = run.todos(n / 100, Some(if flip { "Review" } else { "Revised" }));
            #[cfg(target_os = "linux")]
            println!(
                "restore source bytes={} expected={}",
                read_bytes().0 - before,
                if flip { changed.len() } else { original.len() }
            );
            assert_eq!(
                run.view.todo.items[0].description,
                if flip { "Revised" } else { "Review" }
            );
            times
        });
        let mut run = Run::new(tree, Some(profile.path()), 1);
        run.todos(n / 100, Some("Review"));
        report(n, "refresh", || {
            run.view.todo.refresh = true;
            run.todos(n / 100, None)
        });
        drop(run);
        report(n, "both", || Run::new(tree, None, 2).both(&project, n));
        cycles(tree);
    }
}
