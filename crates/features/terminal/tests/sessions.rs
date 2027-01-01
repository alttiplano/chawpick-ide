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
    // Simulate the PTY selecting a fallback even though the requested path exists.
    if let Some(fallback) = env::var_os("CHAWPICK_TEST_PTY_FALLBACK") {
        env::set_current_dir(fallback).unwrap();
    }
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
    #[cfg(target_os = "linux")]
    for shell in app_terminal::shells()
        .into_iter()
        .filter(|p| p.ends_with("bash") || p.ends_with("fish"))
    {
        restore_layout(project.path(), dir.clone(), &shell);
    }
    wrong_working_directory(&mut sessions);
    #[cfg(unix)]
    native_shell(&mut sessions);
    #[cfg(unix)]
    interactive_shells(&mut sessions, project.path());
    #[cfg(unix)]
    {
        let id = open(&mut sessions, "fixture-queries");
        wait_exit(&sessions, id, Exit::Code(7));
        assert!(sessions.remove(id));
    }
    #[cfg(unix)]
    agents_and_shell(&mut sessions);
    parallel(&mut sessions, &executor);
    burst(&mut sessions, &wakes);
    cancellation(&mut sessions, &executor);
    #[cfg(target_os = "linux")]
    {
        descendants(&mut sessions, false);
        descendants(&mut sessions, true);
    }
    failure_and_retry(&mut sessions, handles);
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
    sessions.bind_project(replacement.path(), dir.clone());
    let wrong = open(&mut sessions, "fixture-fast");
    wait(|| sessions.state(wrong).unwrap().finished());
    assert_eq!(sessions.state(wrong), Some(State::Failed(Error::Directory)));
    sessions.bind_project(project.path(), dir);
    let a = open(&mut sessions, "fixture-blocked");
    let b = open(&mut sessions, "fixture-blocked");
    wait_text(&sessions, a, "BLOCKED");
    wait_text(&sessions, b, "BLOCKED");
    sessions.shutdown();
    assert!(fd_count() <= handles);
    println!("PTY lifecycle, isolation and teardown passed");
}

fn fixture(action: &str) {
    match action {
        "fixture-interactive" | "fixture-other" => {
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
        #[cfg(unix)]
        "fixture-server" => {
            let server = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            std::fs::write("server.port", server.local_addr().unwrap().port().to_string()).unwrap();
            println!("SERVER-READY");
            for (i, connection) in server.incoming().enumerate() {
                writeln!(connection.unwrap(), "{i}").unwrap();
                println!("REQUEST-{i}");
            }
        }
        "fixture-burst" => {
            for n in 0..12_000 {
                println!("line {n}");
            }
        }
        #[cfg(unix)]
        "fixture-queries" => {
            use std::io::Read;
            let raw = process::Command::new("stty").args(["raw", "-echo"]).status().unwrap();
            assert!(raw.success());
            // Generate more replies than the PTY can buffer. Start reading
            // independently so a paused producer can resume.
            let producer = std::thread::spawn(|| {
                io::stdout().write_all(&b"\x1b[6n".repeat(16_384)).unwrap();
                io::stdout().flush().unwrap();
            });
            std::thread::sleep(Duration::from_millis(100));
            let expected = b"\x1b[1;1R".repeat(16_384);
            let mut actual = vec![0; expected.len()];
            io::stdin().read_exact(&mut actual).unwrap();
            assert!(actual == expected);
            producer.join().unwrap();
        }
        "fixture-fast" => (),
        "fixture-blocked" => {
            println!("BLOCKED");
            std::thread::sleep(LIMIT * 2);
        }
        _ => unreachable!(),
    }
    print!("FINAL");
    io::stdout().flush().unwrap();
    process::exit(7);
}

fn wrong_working_directory(sessions: &mut Sessions) {
    let fallback = tempfile::tempdir().unwrap();
    let program = Program::new(env::current_exe().unwrap())
        .arg("fixture-fast")
        .env("CHAWPICK_TEST_PTY_FALLBACK", fallback.path());
    let id = sessions.open(Target::Agent, program, Size::default()).unwrap();
    wait_exit(sessions, id, Exit::Code(126));
    assert!(!contents(sessions, id).contains("FINAL"));
    assert!(sessions.remove(id));
}

#[cfg(unix)]
fn native_shell(sessions: &mut Sessions) {
    let program = Program::new("sh")
        .arg("-c")
        .arg(r#"test -t 0 && test "$TERM" = xterm-256color && printf 'FINAL' && exit 7"#);
    let id = sessions.open(Target::Shell, program, Size::default()).unwrap();
    wait_exit(sessions, id, Exit::Code(7));
    assert!(sessions.remove(id));
}

#[cfg(unix)]
fn interactive_shells(sessions: &mut Sessions, root: &std::path::Path) {
    use std::io::Read;
    use std::net::TcpStream;

    let shells = app_terminal::shells();
    let preferred = shells.first().unwrap();
    let mut open = |path: &std::path::Path| {
        // Never load a developer's interactive configuration or write their history.
        let shell = match path.file_name().unwrap().to_str() {
            Some("fish") => Program::new(path).arg("--no-config"),
            Some("bash") => Program::new(path).arg("--noprofile").arg("--norc"),
            Some("zsh") => Program::new(path).arg("-f"),
            _ => Program::new("sh"),
        };
        let program = shell
            .arg("-i")
            .env("HOME", root)
            .env("ENV", "")
            .env("HISTFILE", "/dev/null")
            .env("XDG_DATA_HOME", root)
            .env("XDG_CONFIG_HOME", root)
            .env("TEST_SERVER", env::current_exe().unwrap());
        sessions.open(Target::Shell, program, Size::default()).unwrap()
    };
    let server = open(preferred);
    let second = open(preferred);
    let other = open(std::path::Path::new("sh"));
    sessions.write(server, b"\"$TEST_SERVER\" fixture-server\r").unwrap();
    wait_text(sessions, server, "SERVER-READY");
    let probe = |id| sessions.check_shell(id).unwrap().recv_timeout(LIMIT).unwrap();
    assert_eq!(probe(server), Activity::Active);
    let port: u16 = std::fs::read_to_string(root.join("server.port"))
        .unwrap()
        .parse()
        .unwrap();
    let request = |expected: &str| {
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(LIMIT)).unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).unwrap();
        assert_eq!(reply.trim(), expected);
    };
    sessions.set_visible(server, false).unwrap();
    request("0");
    sessions.write(second, b"printf 'SECOND-%s\\n' OK\r").unwrap();
    wait_text(sessions, second, "SECOND-OK");
    wait(|| probe(second) == Activity::IdleConfirmed);
    sessions.write(second, b"unsubmitted").unwrap();
    wait_text(sessions, second, "unsubmitted");
    wait(|| probe(second) == Activity::IdleConfirmed);
    assert_eq!(probe(server), Activity::Active);
    sessions.write(other, b"exit 0\r").unwrap();
    wait_exit(sessions, other, Exit::Code(0));
    request("1");
    sessions.set_visible(server, true).unwrap();
    wait_text(sessions, server, "REQUEST-1");
    sessions.write(server, b"\x03").unwrap();
    sessions.write(server, b"printf 'RESUMED-%s\\n' OK\r").unwrap();
    wait_text(sessions, server, "RESUMED-OK");
    wait(|| probe(server) == Activity::IdleConfirmed);
    assert!(sessions.remove(other));
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    for id in [server, second] {
        sessions.close(id);
        wait_exit(sessions, id, Exit::Cancelled);
        assert!(sessions.remove(id));
    }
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

#[cfg(unix)]
fn agents_and_shell(sessions: &mut Sessions) {
    let shell = Program::new("sh")
        .arg("-c")
        .arg(r#"echo READY; read -r line; echo "RECEIVED-$line"; echo FINAL; exit 7"#);
    let ids = [
        open(sessions, "fixture-interactive"),
        open(sessions, "fixture-interactive"),
        open(sessions, "fixture-other"),
        sessions.open(Target::Shell, shell, Size::default()).unwrap(),
    ];
    for id in ids {
        wait_text(sessions, id, "READY");
    }
    let lines = ["one", "two", "other", "shell"];
    for i in [2, 0, 3, 1] {
        let id = ids[i];
        let size = Size {
            columns: 83 + i as u16,
            ..Size::default()
        };
        sessions.resize(id, size).unwrap();
        sessions.write(id, format!("{}\r", lines[i]).as_bytes()).unwrap();
    }
    for (i, id) in ids.into_iter().enumerate() {
        wait_exit(sessions, id, Exit::Code(7));
        let output = contents(sessions, id);
        assert_eq!(sessions.screen(id).unwrap().size.columns, 83 + i as u16);
        for (j, line) in lines.iter().enumerate() {
            assert_eq!(output.contains(&format!("RECEIVED-{line}")), i == j);
        }
        assert!(sessions.remove(id));
    }
}

fn parallel(sessions: &mut Sessions, executor: &Executor) {
    let b = open(sessions, "fixture-interactive");
    let a = open(sessions, "fixture-interactive");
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
    sessions.write(b, b"beta\r").unwrap();
    wait_exit(sessions, b, Exit::Code(7));
    assert!(contents(sessions, b).contains("RECEIVED-beta"));
    assert!(!contents(sessions, a).contains("beta"));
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
    sessions.close(id);
    wait_exit(sessions, id, Exit::Cancelled);
    assert!(sessions.remove(id));
}

fn failure_and_retry(sessions: &mut Sessions, handles: usize) {
    // Retained outcomes must not hold pipes or exhaust the preparation queue.
    let mut failed = Vec::new();
    for _ in 0..33 {
        let id = sessions
            .open(Target::Shell, Program::new("./missing"), Size::default())
            .unwrap();
        wait(|| sessions.state(id).unwrap().finished());
        failed.push(id);
    }
    let id = open(sessions, "fixture-fast");
    wait_exit(sessions, id, Exit::Code(7));
    wait(|| fd_count() <= handles);
    for failed_id in failed {
        let event = sessions.take_update(failed_id).unwrap();
        assert_eq!(event.target, Target::Shell);
        assert_eq!(event.state, State::Failed(Error::Program));
        assert!(sessions.remove(failed_id));
    }
    assert!(sessions.remove(id));
}

#[cfg(target_os = "linux")]
fn descendants(sessions: &mut Sessions, natural_exit: bool) {
    // The same-group child ignores a hangup and would outlive the session.
    let program = Program::new("sh")
        .arg("-c")
        .arg("trap '' HUP; sleep 15 & echo PID-$! READY; read line; printf FINAL; exit 7");
    let id = sessions.open(Target::Shell, program, Size::default()).unwrap();
    wait_text(sessions, id, "READY");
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
    if natural_exit {
        sessions.write(id, b"exit\r").unwrap();
        wait_exit(sessions, id, Exit::Code(7));
    } else {
        sessions.close(id);
        wait_exit(sessions, id, Exit::Cancelled);
    }
    wait(|| std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |stat| stat.contains(") Z ")));
    assert!(sessions.remove(id));
}

#[cfg(target_os = "linux")]
fn restore_layout(root: &std::path::Path, directory: Arc<std::fs::File>, shell: &std::path::Path) {
    let profile = tempfile::tempdir().unwrap();
    let executor = Executor::new(1);
    let mut cache = app_terminal::Cache::default();
    let mut sessions = Sessions::new(&executor, || {});
    sessions.bind_project(root, directory.clone());
    assert!(
        cache
            .load(profile.path(), &sessions)
            .unwrap()
            .recv_timeout(LIMIT)
            .unwrap()
            .is_none()
    );
    let launch = |program: Program| {
        let program = if shell.ends_with("fish") {
            program.arg("--no-config")
        } else {
            program.arg("--noprofile").arg("--norc")
        };
        program
            .arg("-i")
            .env("HOME", root)
            .env("HISTFILE", "/dev/null")
            .env("XDG_CONFIG_HOME", root)
            .env("XDG_DATA_HOME", root)
            .env("PS1", "READY> ")
    };
    let mut open = || {
        sessions
            .open(Target::Shell, launch(Program::new(shell)), Size::default())
            .unwrap()
    };
    let first = open();
    let second = open();
    let third = open();
    std::fs::create_dir_all(root.join("nested")).unwrap();
    sessions
        .write(first, b"cd nested && printf '\\033[1;32mHERE-%s\\033[0m\\n' OK\r")
        .unwrap();
    wait_text(&sessions, first, "HERE-OK");
    sessions.write(second, b"printf 'REMOVE-%s\\n' OK\r").unwrap();
    sessions.write(third, b"printf 'KEEP-%s\\n' OK\r").unwrap();
    wait_text(&sessions, second, "REMOVE-OK");
    wait_text(&sessions, third, "KEEP-OK");
    cache.save_on_stop(
        &sessions,
        false,
        true,
        Some(first),
        [first, second, third].into_iter().map(|id| (id, shell)),
    );
    sessions.shutdown();
    cache.shutdown();

    let mut sessions = Sessions::new(&executor, || {});
    sessions.bind_project(root, directory);
    let mut cache = app_terminal::Cache::default();
    let mut layout = cache
        .load(profile.path(), &sessions)
        .unwrap()
        .recv_timeout(LIMIT)
        .unwrap()
        .unwrap();
    assert!(!layout.visible);
    assert_eq!(layout.tabs.len(), 3);
    assert!(layout.tabs[0].selected && !layout.tabs[1].selected);
    let mut restore = || {
        let tab = layout.tabs.remove(0);
        assert_eq!(tab.path(), shell);
        sessions
            .open(
                Target::Shell,
                launch(tab.program(Some("History restored"))),
                Size::default(),
            )
            .unwrap()
    };
    let restored = restore();
    let remove = restore();
    let keep = restore();
    wait_text(&sessions, remove, "REMOVE-OK");
    wait_text(&sessions, keep, "KEEP-OK");
    sessions
        .write(restored, b"test -d ../nested && printf 'RESTORED-%s\\n' OK\r")
        .unwrap();
    wait_text(&sessions, restored, "RESTORED-OK");
    assert!(contents(&sessions, restored).contains("HERE-OK"));
    assert!(contents(&sessions, restored).contains("History restored"));
    let screen = sessions.screen(restored).unwrap();
    assert!(screen.rows.iter().any(|row| {
        row.iter()
            .any(|cell| cell.text == "H" && cell.foreground == app_terminal::Color::Indexed(2) && cell.bold)
    }));

    // Inspect the on-disk layout while all other sessions are still live.
    let saved = || {
        let path = std::fs::read_dir(profile.path().join("terminals"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "json"))?;
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).ok()?).ok()
    };
    sessions.close(remove);
    wait_exit(&sessions, remove, Exit::Cancelled);
    wait(|| {
        cache.poll();
        saved().is_some_and(|v| v["tabs"].as_array().unwrap().len() == 2)
    });
    assert!(
        saved().unwrap()["tabs"][1]["history"]
            .as_str()
            .unwrap()
            .contains("KEEP-OK")
    );
    sessions.write(restored, b"clear\rprintf 'AFTER-%s\\n' OK\r").unwrap();
    wait_text(&sessions, restored, "AFTER-OK");
    assert!(!contents(&sessions, restored).contains("HERE-OK"));
    wait(|| {
        cache.poll();
        saved().is_some_and(|v| v["tabs"][0]["history"].is_null())
    });
    assert!(
        saved().unwrap()["tabs"][1]["history"]
            .as_str()
            .unwrap()
            .contains("KEEP-OK")
    );
    cache.save_on_stop(
        &sessions,
        true,
        true,
        Some(restored),
        [restored, keep].into_iter().map(|id| (id, shell)),
    );
    sessions.shutdown();
    cache.shutdown();
    let disk = saved().unwrap();
    let text = disk["tabs"][0]["history"].as_str().unwrap();
    assert!(text.contains("AFTER-OK") && !text.contains("HERE-OK") && !text.contains("History restored"));
    assert!(disk["tabs"][1]["history"].as_str().unwrap().contains("KEEP-OK"));
}
