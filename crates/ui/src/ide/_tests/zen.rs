use super::*;
use app_i18n::Text;

#[test]
fn zen_replaces_welcome_and_empty_without_accepting_drops() {
    #[derive(Debug)]
    struct UnhandledDrop;
    impl egui::DroppedFile for UnhandledDrop {
        fn path(&self) -> &std::path::Path {
            panic!("hidden welcome must ignore dropped paths")
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            panic!("hidden welcome must ignore dropped bytes")
        }
    }
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let (_dir, project) = active_project();
    let mut ide = Ide::default();
    for (project, label) in [
        (&app_project::Session::default(), "Open Folder"),
        (&project, "No file open"),
    ] {
        for mode in [Mode::Code, Mode::Zen, Mode::Code] {
            let widgets = window.frame(vec![], |ui| {
                ide.select_mode(ui.ctx(), mode);
                if mode == Mode::Zen {
                    ui.input_mut(|i| i.raw.dropped_files.push(std::sync::Arc::new(UnhandledDrop)));
                }
                let (_, action) = ide.show_workspace(ui, Language::English, project, Default::default());
                assert!(action.is_none());
            });
            assert_eq!(widgets.iter().any(|w| w.text == label), mode == Mode::Code);
            assert_eq!(widgets.iter().any(|w| w.text == "Planning"), mode == Mode::Zen);
        }
    }
}

#[test]
fn switching_modes_during_restore_never_shows_the_empty_map() {
    let (_dir, project) = active_project();
    let mut ide = Ide::default();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    for theme in [Theme::Dark, Theme::Light] {
        window.set_theme(theme);
        for mode in [Mode::Code, Mode::Zen, Mode::Code] {
            let widgets = window.frame(vec![], |ui| {
                ide.select_mode(ui.ctx(), mode);
                let editor = EditorView {
                    loading: FileLoad::Background,
                    ..Default::default()
                };
                ide.show_workspace(ui, Language::English, &project, editor);
            });
            assert!(!widgets.iter().any(|w| w.text == "No file open"));
            assert_eq!(widgets.iter().any(|w| w.text == "Planning"), mode == Mode::Zen);
        }
    }
}

#[test]
fn hidden_editor_ignores_input_and_keeps_edits_during_save_completion() {
    let (_dir, project) = active_project();
    let path = project.root().unwrap().join("sample.rs");
    std::fs::write(&path, "x").unwrap();
    let version = app_project::inspect(&path).unwrap().unwrap();
    let mut docs = app_editor::Session::default();
    docs.open(
        path.clone(),
        app_editor::Buffer::build(["x"], false, || false).unwrap(),
        version,
    );
    let doc = docs.active_mut().unwrap();
    doc.replace(1..1, "y").unwrap();
    let saving = doc.snapshot();
    doc.replace(2..2, "z").unwrap();

    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut draw = |docs: &mut app_editor::Session<_>, mode, events| {
        let widgets = window.frame(events, |ui| {
            ide.select_mode(ui.ctx(), mode);
            let editor = EditorView {
                documents: Some(docs),
                focus: true,
                code_size: 14,
                ..Default::default()
            };
            assert!(ide.show_workspace(ui, Language::English, &project, editor).1.is_none());
        });
        assert_eq!(ide.workspace.editor_focused(window.context()), mode == Mode::Code);
        assert_eq!(
            widgets
                .iter()
                .any(|w| w.text == Language::English.text(Text::CodeEditor)),
            mode == Mode::Code
        );
    };
    draw(&mut docs, Mode::Code, vec![]);
    draw(
        &mut docs,
        Mode::Zen,
        vec![Event::Text("a".into()), Event::Paste("b".into())],
    );
    docs.confirm(saving, path, version);
    draw(&mut docs, Mode::Code, vec![]);
    let doc = docs.active_mut().unwrap();
    assert!(!doc.is_saved());
    assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "xyz");
    doc.undo().unwrap();
    assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "xy");
}

#[test]
fn sidebar_has_independent_visibility_and_width_on_either_edge() {
    use app_preferences::{ExplorerSide, Panel};
    use app_window::test_support::pointer;

    let project = app_project::Session::default();
    let mut ide = Ide::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let draw = |ide: &mut Ide, window: &Window, mode, events| {
        let mut center = egui::Rect::NOTHING;
        window.frame(events, |ui| {
            ide.select_mode(ui.ctx(), mode);
            center = ide
                .show_workspace(ui, Language::English, &project, Default::default())
                .0;
        });
        center
    };
    ide.panels.sizes.agents_width = Some(310);
    let code = draw(&mut ide, &window, Mode::Code, vec![]);
    assert_eq!(code.left(), 310.);
    ide.panels.visibility.toggle(Panel::Left);
    ide.panels.visibility.toggle(Panel::Bottom);
    let zen = draw(&mut ide, &window, Mode::Zen, vec![]);
    assert_eq!(zen.left(), 276.);
    assert_eq!(zen.right(), code.right());
    assert_eq!(code.bottom() - zen.bottom(), 266.);
    let start = zen.left_center();
    let drag = |ide: &mut Ide, start, delta| {
        let end = start + egui::vec2(delta, 0.);
        draw(ide, &window, Mode::Zen, pointer(start, Some(true)));
        let during = draw(ide, &window, Mode::Zen, pointer(end, None));
        let after = draw(ide, &window, Mode::Zen, pointer(end, Some(false)));
        assert_eq!(during, after);
        after
    };
    assert_eq!(drag(&mut ide, start, 90.), zen);
    assert_eq!(drag(&mut ide, start, -60.), zen);
    assert_eq!(ide.panels.sizes.agents_width, Some(310));
    window.resize(crate::MIN_SIZE * 1.5, 1.5, 1.);
    let small = draw(&mut ide, &window, Mode::Zen, vec![]);
    assert_eq!(window.screen().bottom() - small.bottom(), 140.);
    assert_eq!(ide.panels.sizes.bottom_height, None);
    assert!(small.width() >= 159. && small.height() >= 119.);
    window.resize(crate::INITIAL_SIZE, 1., 1.);
    ide.panels.set_explorer_side(ExplorerSide::Left);
    let mirrored = draw(&mut ide, &window, Mode::Zen, vec![]);
    assert_eq!(mirrored.width(), zen.width());
    let hidden = draw(&mut ide, &window, Mode::Code, vec![]);
    assert_eq!(hidden.right(), window.screen().right());
    assert_eq!(hidden.bottom(), zen.bottom());
    ide.panels.visibility.toggle(Panel::Right);
    assert_eq!(draw(&mut ide, &window, Mode::Zen, vec![]), mirrored);
    ide.panels.visibility.toggle(Panel::Right);
    assert_eq!(draw(&mut ide, &window, Mode::Zen, vec![]), hidden);
    assert_eq!(draw(&mut ide, &window, Mode::Code, vec![]).width(), code.width());
}

#[test]
fn planning_threads_follow_committed_roots_and_reset_with_the_profile() {
    use app_window::test_support::pointer;
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let (dir, mut project) = active_project();
    let other = dir.path().join("other");
    std::fs::create_dir(&other).unwrap();
    let original = project.root().unwrap().to_owned();
    let mut ide = Ide::default();
    let draw = |ide: &mut Ide, project: &app_project::Session, events| {
        let mut center = egui::Rect::NOTHING;
        let widgets = window.frame(events, |ui| {
            ide.select_mode(ui.ctx(), Mode::Zen);
            center = ide.show_workspace(ui, Language::English, project, Default::default()).0;
        });
        let active = widgets
            .iter()
            .find(|w| w.text.starts_with("Chat ") && center.contains(w.rect.center()));
        (active.map(|w| w.text.clone()), widgets)
    };
    let check = |ide: &mut Ide, project: &app_project::Session, number| {
        assert_eq!(draw(ide, project, vec![]).0, Some(format!("Chat {number}")));
    };
    let click = |ide: &mut Ide, project: &app_project::Session, label: &str| {
        let pos = find(&draw(ide, project, vec![]).1, label).rect.center();
        for pressed in [true, false] {
            draw(ide, project, pointer(pos, Some(pressed)));
        }
        assert!(window.context().memory(|m| m.focused().is_none()));
    };
    let open = |project: &mut app_project::Session, path| {
        let (tx, rx) = std::sync::mpsc::channel();
        project.open(&[path], move || tx.send(()).unwrap());
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        project.poll();
    };
    click(&mut ide, &project, "New chat");
    click(&mut ide, &project, "New chat");
    check(&mut ide, &project, 3);
    click(&mut ide, &project, "Chat 2");
    check(&mut ide, &project, 2);
    let (tx, rx) = std::sync::mpsc::channel();
    project.refresh(move || tx.send(()).unwrap());
    rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();
    check(&mut ide, &project, 2);
    open(&mut project, dir.path().join("missing"));
    find(
        &draw(&mut ide, &project, vec![]).1,
        Language::English.text(Text::FolderNotFound),
    );
    project.cancel_open();
    check(&mut ide, &project, 2);
    open(&mut project, other);
    check(&mut ide, &project, 1);
    project.close();
    check(&mut ide, &project, 1);
    click(&mut ide, &project, "New chat");
    open(&mut project, original);
    check(&mut ide, &project, 2);
    ide.panels.visibility.left = false;
    ide.select_mode(window.context(), Mode::Code);
    check(&mut ide, &project, 2);
    assert!(!ide.panels.visibility.left);
    ide = Ide::default();
    check(&mut ide, &project, 1);
}

#[test]
fn keyboard_creates_and_selects_threads_in_every_language() {
    use crate::test_support::press;
    for (theme, size, scale) in [
        (Theme::Light, crate::MIN_SIZE, 1.5),
        (Theme::Dark, crate::INITIAL_SIZE, 1.),
    ] {
        for language in Language::ALL {
            let window = Window::new(size * scale, scale, 1.);
            window.set_theme(theme);
            let project = app_project::Session::default();
            let mut ide = Ide::default();
            let titles = ["1", "2"].map(|number| language.text_with(Text::ZenThread, &[("number", number)]));
            let mut draw = |events| {
                let mut center = egui::Rect::NOTHING;
                let widgets = window.frame(events, |ui| {
                    ide.select_mode(ui.ctx(), Mode::Zen);
                    center = ide.show_workspace(ui, language, &project, Default::default()).0;
                });
                assert!(find(&widgets, language.text(Text::ZenNewChat)).rect.right() <= center.left());
                let title = widgets
                    .iter()
                    .find(|w| center.contains(w.rect.center()) && titles.contains(&w.text))
                    .unwrap();
                assert!(center.contains_rect(title.rect), "{language:?}: {center:?}, {title:?}");
                title.text.clone()
            };
            let first = draw(vec![]);
            draw(press(Key::Tab));
            let second = draw(press(Key::Enter));
            assert_ne!(first, second);
            draw(press(Key::Tab));
            draw(press(Key::Tab));
            assert_eq!(draw(press(Key::Enter)), first);
        }
    }
}

#[test]
fn explorer_only_opens_explicit_requests_in_code_and_preserves_the_zen_thread() {
    use crate::test_support::press;
    use app_preferences::ExplorerSide;
    use app_window::test_support::pointer;

    let (_dir, mut project) = active_project();
    let path = project.root().unwrap().join("sample.bin");
    std::fs::write(&path, [0]).unwrap();
    let (send, ready) = std::sync::mpsc::channel();
    project.refresh(move || send.send(()).unwrap());
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();

    for (side, theme, size, scale) in [
        (ExplorerSide::Left, Theme::Dark, crate::MIN_SIZE, 1.5),
        (ExplorerSide::Right, Theme::Light, crate::INITIAL_SIZE, 1.),
    ] {
        for keyboard in [false, true] {
            let window = Window::new(size * scale, scale, 1.);
            window.set_theme(theme);
            let mut ide = Ide::default();
            ide.panels.set_explorer_side(side);
            ide.select_mode(window.context(), Mode::Zen);
            let draw = |ide: &mut Ide, time, events| {
                let mut action = None;
                let output = window.run_at(time, events, |ui| {
                    if let Some(next) = ide
                        .show_workspace(ui, Language::English, &project, Default::default())
                        .1
                    {
                        assert!(action.replace(next).is_none());
                    }
                });
                (output.widgets, action)
            };
            let new_chat = find(&draw(&mut ide, 0., vec![]).0, "New chat").rect.center();
            draw(&mut ide, 0.1, pointer(new_chat, Some(true)));
            draw(&mut ide, 0.2, pointer(new_chat, Some(false)));
            let file = find(&draw(&mut ide, 1., vec![]).0, "sample.bin").rect.center();
            assert!(draw(&mut ide, 1.05, pointer(file, Some(true))).1.is_none());
            assert!(draw(&mut ide, 1.1, pointer(file, Some(false))).1.is_none());
            assert_eq!(ide.mode, Mode::Zen);
            let events = if keyboard {
                press(Key::Enter)
            } else {
                assert!(draw(&mut ide, 1.15, pointer(file, Some(true))).1.is_none());
                pointer(file, Some(false))
            };
            let Some(ProjectAction::OpenFile(request, OpenMode::Pin)) = draw(&mut ide, 1.2, events).1 else {
                panic!("expected one pinned file request");
            };
            assert_eq!(ide.mode, Mode::Code);
            assert_eq!(request.path(), path);
            assert!(draw(&mut ide, 1.3, vec![]).1.is_none());

            let error = request.read(|| false).err().unwrap();
            let failed = window.run_at(1.4, vec![], |ui| {
                let editor = EditorView {
                    failure: Some((&request, error, OpenMode::Pin)),
                    ..Default::default()
                };
                assert!(ide.show_workspace(ui, Language::English, &project, editor).1.is_none());
            });
            find(&failed.widgets, Language::English.text(Text::FileBinary));
            find(&failed.widgets, Language::English.text(Text::TryAgain));
            let mut center = egui::Rect::NOTHING;
            ide.select_mode(window.context(), Mode::Zen);
            let restored = window.run_at(1.5, vec![], |ui| {
                let (bounds, action) = ide.show_workspace(ui, Language::English, &project, Default::default());
                assert!(action.is_none());
                center = bounds;
            });
            assert!(
                restored
                    .widgets
                    .iter()
                    .any(|w| w.text == "Chat 2" && center.contains(w.rect.center()))
            );
        }
    }
}

#[test]
fn bottom_session_survives_hidden_frames_and_mode_switches_without_launch_actions() {
    use app_terminal::{Program, Sessions, State, Target, Update};
    let (_dir, project) = active_project();
    let executor = app_tasks::Executor::default();
    let mut sessions = Sessions::new(&executor, || {});
    let tree = project.tree().unwrap();
    sessions.bind_project(tree.root_path(), tree.root_directory().unwrap());
    let id = sessions
        .open(Target::Shell, Program::new("./missing"), Default::default())
        .unwrap();
    let mut terminal = TerminalPanels::default();
    terminal.bottom.enabled = true;
    terminal.bottom.sessions.add(
        Update {
            id,
            target: Target::Shell,
            state: State::Starting,
            screen: None,
        },
        "shell".into(),
    );
    let mut ide = Ide::default();
    use app_preferences::{Agent, ExplorerSide};
    let agents = [Agent::Codex, Agent::Codex, Agent::ClaudeCode].map(|agent| {
        let id = sessions
            .open(Target::Agent, Program::new("./missing"), Default::default())
            .unwrap();
        terminal.code.add(
            Update {
                id,
                target: Target::Agent,
                state: State::Starting,
                screen: None,
            },
            AgentAction::Known(agent),
        );
        id
    });
    terminal.code.sessions.select(agents[1]);
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for (side, size, scale, theme) in [
        (ExplorerSide::Right, crate::INITIAL_SIZE, 1., egui::Theme::Light),
        (ExplorerSide::Left, crate::MIN_SIZE, 1.5, egui::Theme::Dark),
    ] {
        window.resize(size * scale, scale, 1.);
        window.set_theme(theme);
        ide.panels.set_explorer_side(side);
        for mode in [Mode::Code, Mode::Zen, Mode::Code] {
            ide.select_mode(window.context(), mode);
            for visible in [true, false, true] {
                ide.panels.visibility.bottom = visible;
                window.frame(vec![], |ui| {
                    ide.layout_workspace(ui, Language::English, &project, Default::default(), &mut terminal);
                });
                assert_eq!(terminal.bottom.sessions.selected, Some(id));
                assert_eq!(terminal.bottom.sessions.tabs.len(), 1);
                assert_eq!(std::mem::take(&mut terminal.bottom.sessions.tabs[0].shown), visible);
                assert!(terminal.bottom.action.is_none());
                assert_eq!(terminal.code.sessions.selected, Some(agents[1]));
                assert!(terminal.code.action.is_none());
                for tab in &mut terminal.code.sessions.tabs {
                    assert_eq!(
                        std::mem::take(&mut tab.shown),
                        mode == Mode::Code && tab.update.id == agents[1]
                    );
                }
            }
        }
    }
}
