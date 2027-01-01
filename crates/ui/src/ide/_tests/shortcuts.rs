use super::*;

#[test]
fn mode_changes_are_idempotent_and_obey_custom_and_disabled_shortcuts() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut controls = Controls::default();
    assert_eq!(ide.mode, Mode::Code);
    controls.set_shortcut(
        Binding::ToggleMode,
        app_settings::shortcut(Key::B, None, Modifiers::ALT),
    );
    let mut press = |controls: &Controls, repeat| {
        let event = Event::Key {
            key: Key::B,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::ALT,
        };
        window.frame(vec![event], |ui| {
            ide.handle_shortcuts(ui.ctx(), controls, &mut Default::default());
            ide.select_mode(ui.ctx(), ide.mode);
        });
        ide.mode
    };
    assert_eq!(press(&controls, false), Mode::Zen);
    assert_eq!(press(&controls, true), Mode::Zen);
    controls.set_shortcut(Binding::ToggleMode, None);
    assert_eq!(press(&controls, false), Mode::Zen);
}

#[test]
fn mode_toggle_and_explorer_shortcuts_are_independent_on_both_sides() {
    use app_preferences::ExplorerSide;
    use app_window::test_support::PRIMARY_MODIFIER;
    let (_dir, project) = active_project();
    let controls = Controls::default();
    for side in [ExplorerSide::Left, ExplorerSide::Right] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut ide = Ide::default();
        ide.panels.set_explorer_side(side);
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        let mut press = |key, modifiers| {
            let events = [true, false].map(|pressed| Event::Key {
                key,
                physical_key: Some(if key == Key::Pipe { Key::Backtick } else { key }),
                pressed,
                repeat: false,
                modifiers,
            });
            let widgets = window.frame(events.to_vec(), |ui| {
                ide.handle_shortcuts(ui.ctx(), &controls, &mut status_bar::MenuShortcut::default());
                ide.show_workspace(ui, Language::English, &project, Default::default());
            });
            (ide.mode == Mode::Code, widgets)
        };
        assert!(!press(Key::Pipe, PRIMARY_MODIFIER).0);
        for (key, title) in [
            (Key::Num3, "Search"),
            (Key::Num2, "Source Control"),
            (Key::Num1, "Explorer"),
        ] {
            let (code, widgets) = press(key, PRIMARY_MODIFIER);
            assert!(!code);
            let heading = widgets
                .iter()
                .find(|w| w.role == egui::Role::Label && w.text == title)
                .unwrap();
            assert_eq!(
                heading.rect.center().x < window.screen().center().x,
                side == ExplorerSide::Left
            );
            assert_eq!(widgets.iter().any(|w| w.text == "example"), key == Key::Num1);
        }
        assert!(press(Key::Pipe, PRIMARY_MODIFIER).0);
    }
}

const CLOSE_KEY: Key = if cfg!(target_os = "macos") {
    Key::Backspace
} else {
    Key::Delete
};

fn workspace_chord(key: Key) -> Vec<Event> {
    let mut events = vec![Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: if key == Key::R {
            Modifiers::SHIFT | Modifiers::ALT
        } else {
            app_window::test_support::PRIMARY_MODIFIER
        },
    }];
    if key == Key::R {
        events.push(Event::Text("R".into()));
    }
    events
}

#[test]
fn restart_works_without_a_project_and_ignores_key_repeat() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let project = app_project::Session::default();
    for repeat in [false, true] {
        window.frame(workspace_chord(Key::R), |ui| {
            let action = ide.workspace_shortcut(ui.ctx(), &project);
            assert_eq!(matches!(action, Some(Clicked::Restart)), !repeat);
            assert!(!ui.input(|i| i.key_pressed(Key::R) || i.events.iter().any(|e| matches!(e, Event::Text(_)))));
        });
    }
    window.frame(workspace_chord(CLOSE_KEY), |ui| {
        assert!(ide.workspace_shortcut(ui.ctx(), &project).is_none());
        assert!(ui.input(|i| i.key_pressed(CLOSE_KEY)));
    });
}

#[test]
fn workspace_shortcuts_consume_repeats_and_protect_filename_drafts() {
    let (_dir, project) = active_project();
    for key in [CLOSE_KEY, Key::R] {
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut ide = Ide::default();
        let mut text = "file".to_owned();
        window.frame(vec![], |ui| {
            ui.text_edit_singleline(&mut text).request_focus();
        });
        for repeat in [false, true] {
            window.frame(workspace_chord(key), |ui| {
                assert!(ui.ctx().text_edit_focused());
                let action = ide.workspace_shortcut(ui.ctx(), &project);
                assert_eq!(action.is_none(), repeat || key == Key::R);
                assert!(!ui.input(|i| i.key_pressed(key)));
                ui.text_edit_singleline(&mut text);
            });
            assert_eq!(text, "file");
        }
    }
}

#[test]
fn explorer_shortcuts_leave_code_untouched_and_files_takes_keyboard_focus() {
    use crate::test_support::press;
    use app_preferences::ExplorerSide;
    let (_dir, mut project) = active_project();
    let file = project.root().unwrap().join("a.rs");
    std::fs::write(&file, "code").unwrap();
    let (send, ready) = std::sync::mpsc::channel();
    project.refresh(move || send.send(()).unwrap());
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();

    let primary = |key: Key| {
        let event = |pressed| Event::Key {
            key,
            pressed,
            physical_key: Some(key),
            repeat: false,
            modifiers: app_window::test_support::PRIMARY_MODIFIER,
        };
        vec![event(true), event(false)]
    };
    for (side, theme) in [(ExplorerSide::Left, Theme::Dark), (ExplorerSide::Right, Theme::Light)] {
        let mut documents = app_editor::Session::default();
        documents.open(
            file.clone(),
            app_editor::Buffer::build(["code"], false, || false).unwrap(),
            app_project::inspect(&file).unwrap().unwrap(),
        );
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let controls = Controls::default();
        let mut ide = Ide::default();
        ide.panels.set_explorer_side(side);
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        let mut draw = |events, focus| {
            let mut action = None;
            window.frame(events, |ui| {
                assert!(ide.workspace_shortcut(ui.ctx(), &project).is_none());
                ide.handle_shortcuts(ui.ctx(), &controls, &mut status_bar::MenuShortcut::default());
                let editor = EditorView {
                    documents: Some(&mut documents),
                    focus,
                    code_size: 14,
                    ..Default::default()
                };
                action = action
                    .take()
                    .or(ide.show_workspace(ui, Language::English, &project, editor).1);
            });
            let doc = documents.active().unwrap();
            assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "code");
            (ide.workspace.editor_focused(window.context()), action)
        };
        assert!(draw(vec![], true).0);
        assert!(draw(primary(Key::Num2), false).0);
        assert!(matches!(draw(primary(Key::Num3), false), (false, None)));
        assert!(window.context().text_edit_focused());
        assert!(matches!(draw(vec![Event::Text("query".into())], false), (false, None)));
        assert!(matches!(draw(primary(Key::Num1), false), (false, None)));
        assert!(draw(press(Key::ArrowDown), false).1.is_none());
        assert!(draw(vec![], true).0);
        assert!(matches!(draw(primary(Key::Num1), false), (false, None)));
        assert!(matches!(draw(press(Key::Enter), false).1,
            Some(ProjectAction::OpenFile(request, OpenMode::Pin)) if request.path() == file));
    }
}

#[test]
fn focused_code_routes_workspace_shortcuts_and_stays_focused_during_explorer_refresh() {
    let (_dir, mut project) = active_project();
    let path = project.root().unwrap().join("x.rs");
    std::fs::write(&path, "x").unwrap();
    let mut documents = app_editor::Session::default();
    documents.open(
        path.clone(),
        app_editor::Buffer::build(["x"], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut draw = |project: &app_project::Session, events, focus: bool| {
        let mut action = None;
        let widgets = window.frame(events, |ui| {
            if !focus {
                assert!(ide.workspace.editor_focused(ui.ctx()));
            }
            action = action.take().or_else(|| ide.workspace_shortcut(ui.ctx(), project));
            ide.show_workspace(
                ui,
                Language::English,
                project,
                EditorView {
                    documents: Some(&mut documents),
                    focus,
                    code_size: 14,
                    ..Default::default()
                },
            );
        });
        find(&widgets, "Code editor");
        action
    };
    draw(&project, vec![], true);
    assert!(matches!(
        draw(&project, workspace_chord(Key::R), false),
        Some(Clicked::Restart)
    ));
    let (send, ready) = std::sync::mpsc::channel();
    project.refresh(move || send.send(()).unwrap());
    draw(&project, vec![], false);
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();
    draw(&project, vec![], false);
    assert!(matches!(
        draw(&project, workspace_chord(CLOSE_KEY), false),
        Some(Clicked::Project(ProjectAction::Close))
    ));
    let doc = documents.active().unwrap();
    assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "x");
}

#[test]
fn creation_shortcuts_open_the_correct_panel_and_never_type_the_trigger() {
    use app_preferences::ExplorerSide;
    for side in [ExplorerSide::Left, ExplorerSide::Right] {
        let (_dir, mut project) = active_project();
        let root = project.root().unwrap().to_owned();
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut ide = Ide::default();
        ide.panels.set_explorer_side(side);
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        let mut draw = |project: &mut app_project::Session, events| {
            let mut action = None;
            let widgets = window.frame(events, |ui| {
                assert!(ide.workspace_shortcut(ui.ctx(), project).is_none());
                let (_, submitted) = ide.show_workspace(ui, Language::English, project, EditorView::default());
                action = action.take().or(submitted);
            });
            if let Some(ProjectAction::Edit { target, kind, name }) = action {
                let (tx, rx) = std::sync::mpsc::channel();
                project.edit(target, kind, name, move || tx.send(()).unwrap());
                rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                project.poll();
            } else {
                assert!(action.is_none());
            }
            widgets
        };
        draw(&mut project, vec![]);
        for (key, name) in [(Key::C, "src"), (Key::X, "main.rs")] {
            let chord = |key: Key| {
                vec![
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::ALT,
                    },
                    Event::Text(key.symbol_or_name().to_lowercase()),
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: false,
                        repeat: false,
                        modifiers: Modifiers::ALT,
                    },
                ]
            };
            let other = if key == Key::X { Key::C } else { Key::X };
            draw(&mut project, chord(other));
            assert!(window.context().text_edit_focused(), "initial {key:?}");
            draw(&mut project, vec![Event::Text(name[1..].into())]);
            draw(&mut project, app_window::test_support::press(Key::Home));
            let focus = window.context().memory(|m| m.focused());
            draw(&mut project, chord(key));
            draw(&mut project, chord(key));
            assert!(window.context().text_edit_focused());
            assert_eq!(window.context().memory(|m| m.focused()), focus);
            draw(&mut project, vec![Event::Text(name[..1].into())]);
            draw(&mut project, app_window::test_support::press(Key::Enter));
            let widgets = draw(&mut project, vec![]);
            assert_eq!(
                find(&widgets, name).rect.center().x < window.screen().center().x,
                side == ExplorerSide::Left
            );
        }
        assert!(root.join("src/main.rs").is_file());
    }
}

#[test]
fn alt_tab_positions_follow_editor_focus_and_visual_order_beyond_nine_files() {
    let (_dir, project) = active_project();
    let root = project.root().unwrap();
    let file = root.join("sample.rs");
    std::fs::write(&file, "code").unwrap();
    let version = app_project::inspect(&file).unwrap().unwrap();
    let mut docs = app_editor::Session::default();
    let mut ids = (0..12)
        .map(|i| {
            let id = docs.insert(
                root.join(format!("{i}.rs")),
                app_editor::Buffer::build(["code"], false, || false).unwrap(),
                version,
            );
            docs.get(id).unwrap().set_order(11 - i);
            id
        })
        .collect::<Vec<_>>();
    ids.reverse();
    let mut controls = Controls::default();
    controls.set_shortcut(
        Binding::Panel(app_preferences::Panel::Left),
        app_settings::shortcut(Key::Num2, None, Modifiers::ALT),
    );
    let mut ide = Ide::default();
    ide.panels.visibility.left = false;
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut draw = |events, focus| {
        let mut action = None;
        window.frame(events, |ui| {
            assert!(ide.workspace_shortcut(ui.ctx(), &project).is_none());
            ide.handle_shortcuts(ui.ctx(), &controls, &mut Default::default());
            let editor = EditorView {
                controls: Some(&controls),
                documents: Some(&mut docs),
                focus,
                code_size: 14,
                ..Default::default()
            };
            action = action
                .take()
                .or(ide.show_workspace(ui, Language::English, &project, editor).1);
        });
        match action {
            Some(ProjectAction::ActivateTab(id, false)) => {
                docs.activate(id);
                Some(id)
            }
            None => None,
            _ => panic!("unexpected editor action"),
        }
    };
    let chord = |key: Key| {
        let mut events = alt_press(key);
        if key.name().len() == 1 {
            events.push(Event::Text(key.name().into()));
        }
        events.push(Event::Key {
            key,
            physical_key: None,
            modifiers: Modifiers::ALT,
            pressed: false,
            repeat: false,
        });
        events
    };
    draw(vec![], false);
    assert_eq!(draw(chord(Key::Num1), false), None);
    draw(vec![], true);
    for (key, index) in [
        (Key::Num1, 0),
        (Key::ArrowLeft, 11),
        (Key::ArrowRight, 0),
        (Key::Num9, 8),
        (Key::ArrowRight, 9),
        (Key::ArrowRight, 10),
        (Key::ArrowLeft, 9),
        (Key::Num0, 11),
    ] {
        assert_eq!(draw(chord(key), false), Some(ids[index]));
    }
    assert_eq!(draw(chord(Key::Num2), false), None);
    assert!(ide.panels.visibility.left);
    assert!(
        docs.iter()
            .all(|doc| doc.text_range(0..doc.char_count()).unwrap() == "code")
    );
}
