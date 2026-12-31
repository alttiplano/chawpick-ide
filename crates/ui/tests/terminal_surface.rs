use app_i18n::Language;
use app_terminal::{Program, Sessions, Size, Target};
use app_ui::TerminalSurface;
use app_window::test_support::{Window, pointer, press};
use eframe::egui::{Event, ImeEvent, Key, OutputCommand, Pos2, Theme, vec2};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    app_terminal::run_pty_child();
    let action = std::env::args_os().nth(1);
    if action.as_deref() == Some(std::ffi::OsStr::new("fixture")) || std::env::var_os("CHAWPICK_TEST_AGENT").is_some() {
        println!("\x1b[31m界e\u{301}🙂\x1b[0m");
        println!("READY");
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        if line.trim() == "aé你z" {
            println!("COMMIT-OK");
        }
        #[cfg(unix)]
        {
            use std::process::{Command, Stdio};
            let result = Command::new("stty")
                .arg("size")
                .stdin(Stdio::inherit())
                .output()
                .unwrap();
            assert!(result.status.success());
            print!("SIZE-{}", String::from_utf8(result.stdout).unwrap());
        }
        return;
    }
    // Give the resolver a controlled PATH without mutating the test runner's environment.
    #[cfg(unix)]
    if action.as_deref() != Some(std::ffi::OsStr::new("pair")) {
        use std::{env, process::Command};
        let bin = tempfile::tempdir().unwrap();
        let exe = env::current_exe().unwrap();
        std::os::unix::fs::symlink(&exe, bin.path().join("fixture-agent")).unwrap();
        let status = Command::new(exe).arg("pair").env("PATH", bin.path()).status().unwrap();
        assert!(status.success());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut options = std::fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000);
    }
    let executor = app_tasks::Executor::default();
    let mut sessions = Sessions::new(&executor, || {});
    sessions.bind_project(dir.path(), Arc::new(options.read(true).open(dir.path()).unwrap()));
    let fixture = || Program::new(std::env::current_exe().unwrap()).arg("fixture");
    #[cfg(unix)]
    let agent = {
        use app_agents_cli::{Custom, Detector};
        let launch = Detector::new(Some(dir.path()))
            .unwrap()
            .custom(&Custom::parse("fixture-agent").unwrap())
            .unwrap();
        assert_eq!(
            launch.executable.canonicalize().unwrap(),
            std::env::current_exe().unwrap()
        );
        assert!(launch.args.is_empty());
        Program::new(launch.executable)
            .env("PATH", launch.search_path)
            .env("CHAWPICK_TEST_AGENT", "1")
    };
    #[cfg(not(unix))]
    let agent = fixture();
    let a = sessions.open(Target::Agent, agent, Size::default()).unwrap();
    let b = sessions.open(Target::Shell, fixture(), Size::default()).unwrap();
    let ready = |id| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(update) = sessions.take_update(id) {
                assert!(!update.state.finished());
                if update.screen.as_ref().is_some_and(|s| s.rows[1][0].text == "R") {
                    return update;
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let first = ready(a);
    let second = ready(b);
    let mut left = TerminalSurface::new(a);
    let mut bottom = TerminalSurface::new(b);
    let window = Window::new(vec2(640., 320.), 1., 1.);
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        window.frame(vec![], |ui| {
            assert!(left.show(ui, &second, Default::default(), Language::English).is_none());
            ui.columns(2, |columns| {
                let one = left
                    .show(&mut columns[0], &first, Default::default(), Language::English)
                    .unwrap();
                let two = bottom
                    .show(&mut columns[1], &second, Default::default(), Language::English)
                    .unwrap();
                assert_ne!(one.id, two.id);
                one.request_focus();
                assert!(!two.has_focus());
            });
        });
    }
    left.flush(&sessions).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let resized = loop {
        if let Some(update) = sessions.take_update(a)
            && update
                .screen
                .as_ref()
                .is_some_and(|s| s.size.columns < Size::default().columns)
        {
            break update;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    let size = resized.screen.as_ref().unwrap().size;
    assert_ne!(size, second.screen.as_ref().unwrap().size);
    let mut bases = [Pos2::ZERO; 2];
    let mut ids = [None; 2];
    window.frame(vec![], |ui| {
        ui.columns(2, |columns| {
            let one = left
                .show(&mut columns[0], &resized, Default::default(), Language::English)
                .unwrap();
            let two = bottom
                .show(&mut columns[1], &second, Default::default(), Language::English)
                .unwrap();
            bases = [one.rect.min, two.rect.min];
            ids = [Some(one.id), Some(two.id)];
        })
    });
    let mut draw = |events| {
        let mut copied = Vec::new();
        window.frame(events, |ui| {
            ui.columns(2, |columns| {
                left.show(&mut columns[0], &resized, Default::default(), Language::English)
                    .unwrap();
                bottom
                    .show(&mut columns[1], &second, Default::default(), Language::English)
                    .unwrap();
            });
            ui.ctx().output(|out| {
                for command in &out.commands {
                    if let OutputCommand::CopyText(text) = command {
                        copied.push(text.clone());
                    }
                }
            });
            assert!(ui.input(|i| !i.events.iter().any(|e| matches!(
                e,
                Event::Key { .. } | Event::Ime(_) | Event::Copy | Event::Cut | Event::Text(_) | Event::Paste(_)
            ))));
        });
        left.flush(&sessions).unwrap();
        copied
    };
    let cell = vec2(size.cell_width.into(), size.cell_height.into());
    for (i, expected) in ["界e\u{301}", "REA"].into_iter().enumerate() {
        let start = bases[i] + cell * vec2(0.25, 0.5 + i as f32);
        let end = start + vec2(cell.x * 2., 0.);
        draw(pointer(start, Some(true)));
        draw(pointer(end, None));
        draw(pointer(end, Some(false)));
        assert_eq!(window.context().memory(|m| m.focused()), ids[i]);
        assert_eq!(draw(vec![Event::Copy]), [expected]);
        assert_eq!(draw(vec![Event::Cut]), [expected]);
    }
    window.context().memory_mut(|m| m.request_focus(ids[0].unwrap()));
    draw(vec![]);
    assert_eq!(draw(vec![Event::Copy]), ["界e\u{301}"]);
    let mut letter = press(Key::A);
    letter.push(Event::Text("a".into()));
    draw(letter);
    draw(press(Key::Quote));
    draw(vec![Event::Text("é".into())]);
    draw(vec![Event::Ime(ImeEvent::Preedit {
        text: "ni".into(),
        active_range_chars: None,
    })]);
    draw(press(Key::Enter));
    draw(vec![
        Event::Ime(ImeEvent::Commit("你".into())),
        Event::Text("你".into()),
    ]);
    draw(vec![Event::Paste("z".into())]);
    draw(press(Key::Enter));
    while !sessions.state(a).unwrap().finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let final_screen = sessions.screen(a).unwrap();
    let text = final_screen
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("COMMIT-OK"));
    #[cfg(unix)]
    assert!(text.contains(&format!("SIZE-{} {}", size.rows, size.columns)));
    assert!(!sessions.state(b).unwrap().finished());
    assert_eq!(
        sessions.screen(b).unwrap().cursor,
        second.screen.as_ref().unwrap().cursor
    );
    assert_ne!(final_screen.cursor, second.screen.as_ref().unwrap().cursor);
    left.hide(window.context());
    assert_ne!(window.context().memory(|m| m.focused()), ids[0]);
    for id in [a, b] {
        sessions.close(id);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !sessions.state(id).unwrap().finished() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    println!("Two independent egui surfaces with real PTYs passed");
}
