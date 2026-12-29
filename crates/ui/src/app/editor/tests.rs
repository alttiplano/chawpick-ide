use super::*;
use std::time::Duration;

#[test]
fn refresh_keeps_the_document_when_the_file_row_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.rs");
    std::fs::write(&path, "\u{feff}中\r\nx").unwrap();
    let executor = Executor::new(1);
    let mut project = app_project::Session::with_executor(&executor, || {});
    let (sent, replies) = mpsc::channel();
    let mut editor = Editor::new(&executor, move || sent.send(()).unwrap());
    let mut original = None;
    for refresh in [false, true] {
        let (tx, rx) = mpsc::channel();
        let wake = move || tx.send(()).unwrap();
        if refresh {
            project.refresh(wake);
        } else {
            project.open(&[dir.path().into()], wake);
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        project.poll();
        let tree = project.tree().unwrap();
        let row = tree.find_path(&path).unwrap();
        let file = tree.file_request(row).unwrap();
        editor.poll(&project);
        editor.open(file, OpenMode::Preview);
        if !refresh {
            replies.recv_timeout(Duration::from_secs(5)).unwrap();
            editor.poll(&project);
        }
        assert!(editor.pending.is_empty());
        let doc = editor.documents.active().unwrap();
        assert!(doc.has_bom() && doc.is_saved());
        assert_eq!(doc.line_count(), 2);
        assert_eq!(doc.char_to_byte(3), Some(5));
        if let Some((old_row, id)) = original {
            assert_ne!(old_row, row);
            assert_eq!(id, doc.id());
        }
        original = Some((row, doc.id()));
    }
}

fn load_project(project: &mut app_project::Session, path: &std::path::Path) {
    let (send, ready) = mpsc::channel();
    project.open(&[path.into()], move || send.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
}

#[test]
fn latest_request_wins_and_a_failed_read_keeps_the_current_document() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        std::fs::write(dir.path().join(name), name).unwrap();
    }
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let tree = project.tree().unwrap();
    let file = |name: &str| {
        tree.file_request(tree.find_path(&dir.path().join(name)).unwrap())
            .unwrap()
    };
    let (send, ready) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || send.send(()).unwrap());
    editor.poll(&project);
    let (late, result) = mpsc::channel();
    editor.pending.push(Pending {
        mode: OpenMode::Preview,
        foreground: true,
        _task: editor.executor.group(Priority::Interactive, 1),
        file: file("a"),
        result,
    });
    editor.open(file("a"), OpenMode::Preview);
    assert!(late.send(Err(ReadError::Unavailable)).is_ok());
    editor.open(file("b"), OpenMode::Preview);
    let wait = |editor: &mut Editor| {
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll(&project);
        assert!(editor.pending.is_empty());
    };
    wait(&mut editor);
    assert!(late.send(Err(ReadError::Changed)).is_err());
    assert!(editor.failed.is_none());
    assert_eq!(editor.documents.active().unwrap().path(), file("b").path());
    std::fs::remove_file(file("c").path()).unwrap();
    editor.open(file("c"), OpenMode::Preview);
    wait(&mut editor);
    assert_eq!(editor.failed.as_ref().unwrap().1, ReadError::NotFound);
    assert_eq!(editor.documents.active().unwrap().path(), file("b").path());
    std::fs::write(file("c").path(), "retry").unwrap();
    editor.open(editor.failed.as_ref().unwrap().0.clone(), OpenMode::Preview);
    wait(&mut editor);
    assert!(editor.failed.is_none());
    assert_eq!(editor.documents.active().unwrap().path(), file("c").path());
}

#[test]
fn root_switch_and_profile_exit_discard_even_already_published_replies() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let path = dir.path().join("input");
    std::fs::write(&path, "sample").unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || send.send(()).unwrap());
    for leave in [false, true] {
        load_project(&mut project, dir.path());
        editor.poll(&project);
        let tree = project.tree().unwrap();
        let file = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
        editor.open(file.clone(), OpenMode::Preview);
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        if leave {
            project.leave_profile();
            editor.clear();
        } else {
            load_project(&mut project, other.path());
        }
        editor.poll(&project);
        editor.open(file, OpenMode::Preview);
        assert!(editor.documents.active().is_none() && editor.pending.is_empty());
    }
}

#[test]
fn tree_to_reader_retains_text_on_error_and_releases_it_on_close() {
    use crate::ide::{Ide, ProjectAction};
    use crate::test_support::{Window, find};
    use app_i18n::{Language, Text};
    use app_window::test_support::pointer;
    use eframe::egui;
    use std::sync::Mutex;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn demo() {}\n").unwrap();
    std::fs::write(dir.path().join("data.bin"), [0, 1, 2]).unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let mut ide = Ide::default();
    let (send, ready) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || send.send(()).unwrap());
    editor.poll(&project);
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let context = Arc::new(Mutex::new(window.context().clone()));
    let mut time = 0.;
    let mut draw = |events, project: &mut app_project::Session, editor: &mut Editor| {
        let mut action = None;
        time += 0.1;
        let output = window.run_at(time, events, |ui| {
            let next = ide.show_workspace(ui, Language::English, project, editor.view(14)).1;
            action = action.take().or(next);
        });
        if let Some(action) = action {
            super::super::project::handle(project, editor, action, &context);
        }
        output
    };
    let first = draw(vec![], &mut project, &mut editor);
    find(&first.widgets, "No file open");
    for name in ["main.rs", "data.bin"] {
        let output = draw(vec![], &mut project, &mut editor);
        let pos = find(&output.widgets, name).rect.center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)), &mut project, &mut editor);
        }
        find(
            &draw(vec![], &mut project, &mut editor).widgets,
            Language::English.text(Text::ReadingFile),
        );
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll(&project);
        if name == "main.rs" {
            std::fs::remove_file(&path).unwrap();
        }
        let open = draw(vec![], &mut project, &mut editor);
        find(&open.widgets, Language::English.text(Text::CodeEditor));
        assert!(
            open.shapes
                .iter()
                .any(|item| matches!(&item.shape,egui::Shape::Text(t) if t.galley.text()=="fn demo() {}"))
        );
        if name == "data.bin" {
            find(&open.widgets, Language::English.text(Text::FileBinary));
            let close = find(&open.widgets, Language::English.text(Text::Close)).rect.center();
            for down in [true, false] {
                draw(pointer(close, Some(down)), &mut project, &mut editor);
            }
            assert!(editor.failed.is_none());
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }
    for _ in 0..10 {
        draw(vec![], &mut project, &mut editor);
    }
    let idle = draw(vec![], &mut project, &mut editor);
    assert_eq!(
        idle.repaint_delay,
        Duration::MAX,
        "{:?}",
        window.context().repaint_causes()
    );
    super::super::project::handle(&mut project, &mut editor, ProjectAction::Close, &context);
    assert!(editor.documents.active().is_none());
    let welcome = draw(vec![], &mut project, &mut editor);
    find(&welcome.widgets, Language::English.text(Text::OpenFolder));
}

#[test]
fn pending_promotion_reuses_a_read_and_late_pins_never_steal_activation() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        std::fs::write(dir.path().join(name), name).unwrap();
    }
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let tree = project.tree().unwrap();
    let file = |name: &str| {
        tree.file_request(tree.find_path(&dir.path().join(name)).unwrap())
            .unwrap()
    };
    let (send, ready) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || send.send(()).unwrap());
    editor.poll(&project);
    let (send, result) = mpsc::channel();
    editor.pending.push(Pending {
        file: file("a"),
        result,
        mode: OpenMode::Preview,
        foreground: true,
        _task: editor.executor.group(Priority::Interactive, 1),
    });
    editor.open(file("a"), OpenMode::Pin);
    assert_eq!(editor.pending.len(), 1);
    editor.open(file("b"), OpenMode::Preview);
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    let b = editor.documents.active().unwrap().id();
    assert_eq!(editor.preview, Some(b));
    let data = file("a").read(|| false).unwrap();
    send.send(Ok((
        Buffer::build(data.blocks, data.bom, || false).unwrap(),
        data.version,
    )))
    .ok()
    .unwrap();
    editor.poll(&project);
    assert_eq!(editor.documents.iter().len(), 2);
    assert_eq!(editor.documents.active().unwrap().id(), b);
    assert!(!editor.focus);
    editor.open(file("c"), OpenMode::Preview);
    assert_eq!(editor.preview, Some(b));
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    assert!(editor.documents.get(b).is_none());
    editor.open(file("c"), OpenMode::Pin);
    assert!(editor.focus && editor.preview.is_none() && editor.pending.is_empty());
    assert_eq!(editor.documents.iter().len(), 2);
}

#[test]
fn double_click_promotes_preview_transfers_focus_and_keeps_the_same_identity() {
    use crate::ide::Ide;
    use crate::test_support::{Window, find};
    use app_i18n::Language;
    use app_window::test_support::pointer;
    use eframe::egui;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.rs"), "code").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let mut ide = Ide::default();
    let (send, ready) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || send.send(()).unwrap());
    editor.poll(&project);
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let ctx = Arc::new(std::sync::Mutex::new(window.context().clone()));
    let mut t = 0.;
    let mut draw = |events, editor: &mut Editor| {
        t += 0.03;
        let mut action = None;
        let output = window.run_at(t, events, |ui| {
            action = action
                .take()
                .or(ide.show_workspace(ui, Language::English, &project, editor.view(14)).1);
        });
        if let Some(action) = action {
            super::super::project::handle(&mut project, editor, action, &ctx);
        }
        output
    };
    let pos = find(&draw(vec![], &mut editor).widgets, "main.rs").rect.center();
    for down in [true, false] {
        draw(pointer(pos, Some(down)), &mut editor);
    }
    let tree_focus = window.context().memory(|m| m.focused()).unwrap();
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    for down in [true, false] {
        draw(pointer(pos, Some(down)), &mut editor);
    }
    assert_eq!(editor.pending.len(), 1);
    assert_eq!(editor.pending[0].mode, OpenMode::Pin);
    editor.poll(&project);
    let id = editor.documents.active().unwrap().id();
    assert!(editor.preview.is_none());
    let out = window.run(vec![], |ui| {
        ide.show_workspace(ui, Language::English, &project, editor.view(14));
    });
    assert!(
        out.widgets
            .iter()
            .any(|w| w.role == egui::Role::Tab && w.text == "main.rs")
    );
    assert_ne!(window.context().memory(|m| m.focused()).unwrap(), tree_focus);
    assert_eq!(editor.documents.active().unwrap().id(), id);
    assert!(ready.try_recv().is_err());
}

#[test]
fn drag_pins_preview_shortcuts_follow_order_and_close_returns_to_recent_then_empty() {
    use crate::ide::Ide;
    use crate::test_support::{Window, find, press};
    use app_i18n::Language;
    use app_window::test_support::pointer;
    use eframe::egui;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("third.rs");
    std::fs::write(&path, "sample").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let tree = project.tree().unwrap();
    let file = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
    let version = file.read(|| false).unwrap().version;
    let mut editor = Editor::new(&Executor::default(), || {});
    editor.poll(&project);
    let mut ide = Ide::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let ctx = Arc::new(std::sync::Mutex::new(window.context().clone()));
    let mut time = 0.;
    let mut draw = |window: &Window, editor: &mut Editor, events| {
        time += 0.05;
        let mut action = None;
        let output = window.run_at(time, events, |ui| {
            action = action
                .take()
                .or(ide.show_workspace(ui, Language::English, &project, editor.view(14)).1);
        });
        if let Some(a) = action {
            super::super::project::handle(&mut project, editor, a, &ctx);
        }
        output
    };
    let names = ["one/src/mod.rs", "two/src/mod.rs", "third.rs"];
    let ids = names.map(|name| {
        editor.documents.open(
            dir.path().join(name),
            Buffer::build(["body\n".repeat(200)], false, || false).unwrap(),
            version,
        );
        draw(&window, &mut editor, vec![]);
        editor.documents.active().unwrap().id()
    });
    editor.preview = Some(ids[2]);
    let out = draw(&window, &mut editor, vec![]);
    let tabs = |output: &crate::test_support::Output| {
        output
            .widgets
            .iter()
            .filter(|w| w.role == egui::Role::Tab)
            .map(|w| w.rect)
            .collect::<Vec<_>>()
    };
    let mut rects = tabs(&out);
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(rects.len(), 3);
    for name in ["one", "two"] {
        assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(name) && t.galley.text().contains("mod.rs"))));
    }
    assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="third.rs" && t.galley.job.sections[0].format.italics)));
    let start = out
        .widgets
        .iter()
        .find(|w| w.role == egui::Role::Tab && w.text == "third.rs")
        .unwrap()
        .rect
        .center();
    assert_eq!(start, rects[2].center());
    let end = rects[0].left_center() + egui::vec2(5., 0.);
    for (p, button) in [
        (start, None),
        (start, Some(true)),
        (start - egui::vec2(15., 0.), None),
        (end, None),
        (end, Some(false)),
    ] {
        draw(&window, &mut editor, pointer(p, button));
    }
    assert!(editor.preview.is_none(), "{rects:?}");
    let command = |key| {
        let mut events = press(key);
        if let egui::Event::Key { modifiers, .. } = &mut events[0] {
            modifiers.ctrl = key == egui::Key::Tab || !cfg!(target_os = "macos");
            modifiers.mac_cmd = !modifiers.ctrl;
            modifiers.command = key != egui::Key::Tab || !cfg!(target_os = "macos");
        }
        let mut release = events[0].clone();
        if let egui::Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        events.push(release);
        events
    };
    draw(&window, &mut editor, command(egui::Key::Tab));
    assert_eq!(editor.documents.active().unwrap().id(), ids[0]);
    draw(&window, &mut editor, vec![]);
    draw(&window, &mut editor, command(egui::Key::W));
    assert_eq!(editor.documents.active().unwrap().id(), ids[2]);
    editor.open(file, OpenMode::Preview);
    assert!(editor.pending.is_empty());
    assert_eq!(editor.documents.iter().len(), 2);
    window.resize(crate::MIN_SIZE, 1., 1.);
    editor.activate(ids[1], false);
    for _ in 0..8 {
        draw(&window, &mut editor, vec![]);
    }
    let narrow = draw(&window, &mut editor, vec![]);
    let area = find(&narrow.widgets, "Code editor").rect;
    let selected = narrow
        .widgets
        .iter()
        .find(|w| w.role == egui::Role::Tab && w.text.ends_with("mod.rs"))
        .unwrap();
    assert!(area.x_range().contains(selected.rect.center().x));
    for _ in 0..2 {
        draw(&window, &mut editor, command(egui::Key::W));
        draw(&window, &mut editor, vec![]);
    }
    assert!(editor.documents.active().is_none());
    find(&draw(&window, &mut editor, vec![]).widgets, "No file open");
}

#[test]
fn keyboard_edit_pins_preview_shows_dirty_and_round_trips_the_published_version() {
    use crate::{
        ide::Ide,
        test_support::{Window, press},
    };
    use app_i18n::Language;
    use app_window::test_support::PRIMARY_MODIFIER;
    use eframe::egui::{self, Event, Key};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo.rs");
    std::fs::write(&path, "\u{feff}original\r\n").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let tree = project.tree().unwrap();
    let file = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
    let (tx, rx) = mpsc::channel();
    let mut editor = Editor::new(&Executor::new(1), move || {
        let _ = tx.send(());
    });
    editor.poll(&project);
    editor.open(file.clone(), OpenMode::Preview);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    assert!(editor.preview.is_some());
    editor.focus = true;
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let context = Arc::new(std::sync::Mutex::new(window.context().clone()));
    let mut draw = |editor: &mut Editor, events| {
        editor.poll(&project);
        let mut action = None;
        let out = window.run(events, |ui| {
            action = action
                .take()
                .or(ide.show_workspace(ui, Language::English, &project, editor.view(14)).1);
        });
        if let Some(a) = action {
            super::super::project::handle(&mut project, editor, a, &context);
        }
        out
    };
    let chord = |key, shift| {
        let mut events = press(key);
        if let Event::Key { modifiers, .. } = &mut events[0] {
            *modifiers = PRIMARY_MODIFIER;
            modifiers.shift = shift;
        }
        events
    };
    draw(&mut editor, vec![]);
    draw(&mut editor, vec![Event::Text("中".into())]);
    let dirty = draw(&mut editor, vec![]);
    assert!(editor.preview.is_none());
    assert!(
        dirty
            .widgets
            .iter()
            .any(|w| w.role == egui::Role::Tab && w.text.contains("unsaved"))
    );
    let dot = |out: &crate::test_support::Output| {
        out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Circle(c) if c.radius == 3.5 => Some(c.center),
            _ => None,
        })
    };
    let center = dot(&dirty).unwrap();
    assert!(dot(&draw(&mut editor, vec![Event::PointerMoved(center)])).is_none());
    let mut events = chord(Key::S, false);
    events.push(Event::Text("after".into()));
    draw(&mut editor, events);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    draw(&mut editor, vec![]);
    assert!(!editor.documents.active().unwrap().is_saved());
    draw(&mut editor, chord(Key::Z, false));
    assert!(editor.documents.active().unwrap().is_saved());
    assert_eq!(file.read(|| false).unwrap().blocks.concat(), "中original\r\n");
    draw(&mut editor, vec![Event::Paste("next".into())]);
    draw(&mut editor, chord(Key::Z, false));
    assert!(editor.documents.active().unwrap().is_saved());
    draw(&mut editor, chord(Key::Z, true));
    assert!(!editor.documents.active().unwrap().is_saved());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "\u{feff}中original\r\n");
}
