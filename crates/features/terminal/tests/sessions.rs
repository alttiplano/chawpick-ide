use app_tasks::{Executor, Priority};
use app_terminal::{Activity, Error, Exit, Program, SessionId, Sessions, Size, State, Target};
use std::env;
use std::io::{self, Write};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(12);
const LITERAL: &str = "argument with spaces; $HOME && *";

// The test binary doubles as a native interactive program. It uses the same
// pre-window dispatch as the IDE, without loading a profile or a real agent.
fn main() {
    app_terminal::run_pty_child();
    if let Some(action) = env::args().nth(1).filter(|a| a.starts_with("fixture-")) {
        fixture(&action);
        return;
    }
    let project = tempfile::Builder::new()
        .prefix("project with spaces ")
        .tempdir()
        .unwrap();
    let mut options = std::fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000);
    }
    let dir = Arc::new(options.read(true).open(project.path()).unwrap());
    let executor = Executor::new(1);
    let wakes = Arc::new(AtomicUsize::new(0));
    let count = wakes.clone();
    let mut sessions = Sessions::new(&executor, move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    sessions.bind_project(project.path(), dir.clone());
    let handles = fd_count();
    parallel(&mut sessions, &executor);
    burst(&mut sessions, &wakes);
    cancellation(&mut sessions, &executor);
    failure_and_retry(&mut sessions);
    #[cfg(target_os = "linux")]
    descendants(&mut sessions);
    let old = open(&mut sessions, "fixture-interactive");
    wait_text(&sessions, old, "READY");
    sessions.reset();
    sessions.bind_project(project.path(), dir.clone());
    assert_eq!(sessions.state(old), None);
    assert!(sessions.take_update(old).is_none());
    assert_eq!(sessions.write(old, b"late"), Err(Error::Closed));
    let next = open(&mut sessions, "fixture-fast");
    assert_ne!(next, old);
    wait_exit(&sessions, next, Exit::Code(7));
    assert!(sessions.remove(next));
    wait(|| fd_count() <= handles);
    let replacement = tempfile::tempdir().unwrap();
    sessions.bind_project(replacement.path(), dir);
    let wrong = open(&mut sessions, "fixture-fast");
    wait(|| sessions.state(wrong).unwrap().finished());
    assert_eq!(sessions.state(wrong), Some(State::Failed(Error::Directory)));
    println!("PTY lifecycle, isolation and teardown passed");
}

fn fixture(action: &str) {
    match action {
        "fixture-interactive" => {
            assert_eq!(env::args().nth(2).as_deref(), Some(LITERAL));
            assert_eq!(env::var("TEST_LITERAL").as_deref(), Ok(LITERAL));
            assert!(
                env::current_dir()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("project with spaces ")
            );
            println!("READY");
            let mut line = String::new();
            io::stdin().read_line(&mut line).unwrap();
            #[cfg(unix)]
            {
                let result = process::Command::new("stty")
                    .arg("size")
                    .stdin(process::Stdio::inherit())
                    .output()
                    .unwrap();
                assert!(result.status.success());
                print!("{}", String::from_utf8(result.stdout).unwrap());
            }
            println!("RECEIVED-{}", line.trim());
        }
        "fixture-burst" => {
            for n in 0..12_000 {
                println!("line {n}");
            }
        }
        "fixture-fast" => (),
        "fixture-blocked" => {
            println!("BLOCKED");
            std::thread::sleep(LIMIT * 2);
        }
        #[cfg(target_os = "linux")]
        "fixture-parent" => {
            let mut child = process::Command::new(env::current_exe().unwrap())
                .arg("fixture-blocked")
                .spawn()
                .unwrap();
            println!("PID-{}", child.id());
            child.wait().unwrap();
        }
        _ => unreachable!(),
    }
    print!("FINAL");
    io::stdout().flush().unwrap();
    process::exit(7);
}

fn fd_count() -> usize {
    #[cfg(target_os = "linux")]
    return std::fs::read_dir("/proc/self/fd").unwrap().count();
    #[cfg(not(target_os = "linux"))]
    0
}

fn open(sessions: &mut Sessions, action: &str) -> SessionId {
    let program = Program::new(env::current_exe().unwrap())
        .arg(action)
        .arg(LITERAL)
        .env("TEST_LITERAL", LITERAL);
    sessions.open(Target::Agent, program, Size::default()).unwrap()
}

fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for PTY");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn contents(sessions: &Sessions, id: SessionId) -> String {
    sessions
        .screen(id)
        .unwrap()
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn wait_text(sessions: &Sessions, id: SessionId, expected: &str) {
    wait(|| {
        sessions.take_update(id);
        if sessions.screen(id).is_some() && contents(sessions, id).contains(expected) {
            return true;
        }
        let state = sessions.state(id).unwrap();
        assert!(!state.finished(), "unexpected PTY state {state:?}");
        false
    });
}

fn wait_exit(sessions: &Sessions, id: SessionId, exit: Exit) {
    wait(|| sessions.state(id).unwrap().finished());
    let event = sessions.take_update(id).unwrap();
    assert_eq!(event.id, id);
    assert_eq!(event.state, State::Exited(exit));
    assert!(sessions.take_update(id).is_none());
    assert_eq!(sessions.write(id, b"late"), Err(Error::Closed));
    if exit == Exit::Code(7) {
        assert!(contents(sessions, id).contains("FINAL"));
    }
}

fn parallel(sessions: &mut Sessions, executor: &Executor) {
    let a = open(sessions, "fixture-interactive");
    let b = open(sessions, "fixture-interactive");
    wait_text(sessions, a, "READY");
    wait_text(sessions, b, "READY");
    let group = executor.group(Priority::Normal, 1);
    let (done, rx) = std::sync::mpsc::channel();
    group.submit(move |_| done.send(()).unwrap()).unwrap();
    rx.recv_timeout(LIMIT).unwrap();
    for activity in [Activity::WaitingForInput, Activity::IdleConfirmed, Activity::Unknown] {
        sessions.report_activity(b, activity).unwrap();
        wait(|| sessions.state(b) == Some(State::Running(activity)));
    }
    sessions
        .resize(
            a,
            Size {
                rows: 23,
                columns: 82,
                ..Size::default()
            },
        )
        .unwrap();
    sessions.write(a, b"al").unwrap();
    sessions.write(a, b"pha\r").unwrap();
    wait_exit(sessions, a, Exit::Code(7));
    assert_eq!(sessions.screen(a).unwrap().size.columns, 82);
    assert!(contents(sessions, a).contains("RECEIVED-alpha"));
    #[cfg(unix)]
    assert!(contents(sessions, a).contains("23 82"));
    assert!(!contents(sessions, b).contains("alpha"));
    assert_eq!(sessions.state(b), Some(State::Running(Activity::Unknown)));
    sessions.close(b);
    sessions.close(b);
    wait_exit(sessions, b, Exit::Cancelled);
    assert!(sessions.remove(a) && sessions.remove(b));
}

fn burst(sessions: &mut Sessions, wakes: &AtomicUsize) {
    let before = wakes.load(Ordering::Relaxed);
    let id = open(sessions, "fixture-burst");
    sessions.set_visible(id, false).unwrap();
    wait_exit(sessions, id, Exit::Code(7));
    let screen = sessions.screen(id).unwrap();
    assert!(
        (1..=10_000).contains(&screen.history_rows),
        "history length {}",
        screen.history_rows
    );
    assert!(contents(sessions, id).contains("line 11999"));
    assert_eq!(wakes.load(Ordering::Relaxed) - before, 1);
    assert!(sessions.remove(id));
}

fn cancellation(sessions: &mut Sessions, executor: &Executor) {
    let group = executor.group(Priority::Urgent, 1);
    let (release, rx) = std::sync::mpsc::channel();
    group.submit(move |_| rx.recv_timeout(LIMIT).unwrap()).unwrap();
    let id = open(sessions, "fixture-fast");
    assert_eq!(sessions.state(id), Some(State::Starting));
    sessions.close(id);
    assert_eq!(sessions.state(id), Some(State::Closing));
    release.send(()).unwrap();
    wait_exit(sessions, id, Exit::Cancelled);
    assert!(sessions.screen(id).is_none());
    assert!(sessions.remove(id));

    let id = open(sessions, "fixture-blocked");
    wait_text(sessions, id, "BLOCKED");
    assert_eq!(sessions.write(id, &[0; 16 * 1024 + 1]), Err(Error::InputTooLarge));
    let bytes = [b'x'; 16 * 1024];
    assert!((0..256).any(|_| sessions.write(id, &bytes) == Err(Error::Busy)));
    sessions.close(id);
    wait_exit(sessions, id, Exit::Cancelled);
    assert!(sessions.remove(id));
}

fn failure_and_retry(sessions: &mut Sessions) {
    let id = sessions
        .open(Target::Shell, Program::new("./missing"), Size::default())
        .unwrap();
    wait(|| sessions.state(id).unwrap().finished());
    let event = sessions.take_update(id).unwrap();
    assert_eq!(event.target, Target::Shell);
    assert_eq!(event.state, State::Failed(Error::Program));
    assert!(sessions.remove(id));
    let id = open(sessions, "fixture-fast");
    wait_exit(sessions, id, Exit::Code(7));
    assert!(sessions.remove(id));
}

#[cfg(target_os = "linux")]
fn descendants(sessions: &mut Sessions) {
    let id = open(sessions, "fixture-parent");
    wait_text(sessions, id, "BLOCKED");
    wait_text(sessions, id, "PID-");
    let text = contents(sessions, id);
    let pid: u32 = text
        .split("PID-")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    sessions.close(id);
    wait_exit(sessions, id, Exit::Cancelled);
    wait(|| std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |stat| stat.contains(") Z ")));
    assert!(sessions.remove(id));
}
