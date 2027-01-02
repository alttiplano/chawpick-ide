use super::*;
use crate::test_support::project_tempdir;
use std::time::Duration;

#[test]
fn cleanup_defers_large_batches_and_never_builds_an_unbounded_backlog() {
    let editor = Editor::new(&Executor::new(1), || {});
    let (resume, wait) = mpsc::channel();
    let (started, running) = mpsc::channel();
    editor
        .cleanup
        .submit(move |_| {
            started.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
        })
        .unwrap();
    running.recv_timeout(Duration::from_secs(5)).unwrap();

    let retained = Arc::new(());
    release(&editor.cleanup, DEFER_RELEASE_CHARS - 1, retained.clone());
    assert_eq!(Arc::strong_count(&retained), 1);
    release(&editor.cleanup, DEFER_RELEASE_CHARS, retained.clone());
    assert_eq!(Arc::strong_count(&retained), 2);
    release(&editor.cleanup, DEFER_RELEASE_CHARS, retained.clone());
    assert_eq!(Arc::strong_count(&retained), 2);

    let (done, drained) = mpsc::channel();
    let barrier = editor.executor.group(Priority::Background, 1);
    barrier.submit(move |_| done.send(()).unwrap()).unwrap();
    resume.send(()).unwrap();
    drained.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(Arc::strong_count(&retained), 1);
}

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

pub(super) fn load_project(project: &mut app_project::Session, path: &std::path::Path) {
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
        let reading = draw(vec![], &mut project, &mut editor);
        find(&reading.widgets, Language::English.text(Text::ReadingFile));
        assert!(!reading.widgets.iter().any(|w| w.text == "No file open"));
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

fn assert_tab_italics(output: &crate::test_support::Output, name: &str, expected: bool) {
    assert!(output.shapes.iter().any(|item| matches!(&item.shape,
        eframe::egui::Shape::Text(t) if t.galley.text() == name && t.galley.job.sections[0].format.italics == expected)),
        "{name} should have italics={expected}");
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
    assert_tab_italics(&out, "main.rs", true);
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
    assert_tab_italics(&out, "third.rs", true);
    let close = find(&out.widgets, "Close tab third.rs").rect;
    let close_strokes = |frame: &crate::test_support::Output| {
        frame
            .shapes
            .iter()
            .filter(|item| {
                matches!(&item.shape,
                    egui::Shape::LineSegment { points, .. } if points.iter().all(|p| close.contains(*p))
                )
            })
            .count()
    };
    assert_eq!(close_strokes(&out), 2);
    editor.activate(ids[0], false);
    let inactive = draw(&window, &mut editor, vec![]);
    assert_tab_italics(&inactive, "third.rs", true);
    assert_eq!(close_strokes(&inactive), 0);
    for pos in [rects[2].center(), close.center()] {
        let hover = draw(&window, &mut editor, pointer(pos, None));
        assert_eq!(close_strokes(&hover), 2);
        assert_eq!(find(&hover.widgets, "Close tab third.rs").rect, close);
    }
    let away = draw(&window, &mut editor, pointer(window.screen().center(), None));
    assert_eq!(close_strokes(&away), 0);
    editor.activate(ids[2], false);
    draw(&window, &mut editor, vec![]);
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
    assert_tab_italics(&draw(&window, &mut editor, vec![]), "third.rs", true);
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
    assert_tab_italics(&draw(&window, &mut editor, vec![]), "third.rs", false);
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
    let dir = project_tempdir();
    let name = "a_long_document_name_that_exceeds_the_tab_width.rs";
    let path = dir.path().join(name);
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
    assert_tab_italics(&dirty, name, true);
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
    assert_tab_italics(&draw(&mut editor, vec![]), name, true);
    assert_eq!(file.read(|| false).unwrap().blocks.concat(), "中original\r\n");
    draw(&mut editor, vec![Event::Paste("next".into())]);
    draw(&mut editor, chord(Key::Z, false));
    assert!(editor.documents.active().unwrap().is_saved());
    draw(&mut editor, chord(Key::Z, true));
    assert!(!editor.documents.active().unwrap().is_saved());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "\u{feff}中original\r\n");
}

#[test]
fn hidden_tree_external_changes_preserve_identity_and_pending_edits() {
    let dir = project_tempdir();
    let path = dir.path().join("file");
    std::fs::write(&path, "first").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let (send, ready) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || {
        let _ = send.send(());
    });
    editor.watching = true;
    editor.poll(&project);
    editor.open(
        FileRequest::at(editor.project.unwrap(), path.clone()).unwrap(),
        OpenMode::Pin,
    );
    let wait = |e: &mut Editor| {
        ready.recv_timeout(Duration::from_secs(6)).unwrap();
        e.poll(&project);
    };
    wait(&mut editor);
    let id = editor.documents.active().unwrap().id();
    let view = app_editor::persistence::View {
        anchor: 1,
        caret: 5,
        offset: [1., 2.],
    };
    editor.documents.active_mut().unwrap().set_view(view);
    std::fs::write(&path, "second").unwrap();
    wait(&mut editor);
    assert_eq!(editor.documents.active().unwrap().id(), id);
    assert_eq!(editor.documents.active().unwrap().char_count(), 6);
    assert!(editor.documents.active().unwrap().view() == view);
    editor.documents.active_mut().unwrap().replace(0..0, "!");
    let published = editor.documents.active().unwrap().revision();
    editor.save_active(false);
    while editor.saving() {
        wait(&mut editor);
    }
    let rev = editor.documents.active().unwrap().revision();
    assert!(editor.documents.active().unwrap().is_saved());
    editor.documents.active_mut().unwrap().replace(0..0, "?");
    std::fs::write(&path, "third").unwrap();
    while editor.external.conflicts.is_empty() {
        wait(&mut editor);
    }
    assert_eq!(rev, published);
    assert_eq!(editor.documents.active().unwrap().revision(), published + 1);
    assert_eq!(
        editor
            .documents
            .active()
            .unwrap()
            .snapshot()
            .blocks()
            .collect::<String>(),
        "?!second"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"third");
    std::fs::remove_file(&path).unwrap();
    while editor.external.conflicts.last().is_none_or(|c| c.1.is_ok()) {
        wait(&mut editor);
    }
    assert!(!editor.documents.active().unwrap().is_saved());
}

#[test]
fn project_operations_with_no_explorer_serialize_with_saves() {
    use crate::app::project::{handle, poll};
    use crate::ide::ProjectAction;
    use app_project::{EditKind, Transfer};
    use std::{fs, sync::Mutex, time::Instant};
    let dir = project_tempdir();
    let root = dir.path();
    for folder in ["src", "out", "copies"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    let path = root.join("src/a");
    fs::write(&path, "one").unwrap();
    fs::write(root.join("src/taken"), "two").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, root);
    let mut editor = Editor::new(&Executor::default(), || {});
    let repaint = Arc::new(Mutex::new(eframe::egui::Context::default()));
    poll(&mut project, &mut editor, &repaint);
    editor.documents.open(
        path.clone(),
        Buffer::build(["one"], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let row = |p: &app_project::Session, name: &str| p.tree().unwrap().find_path(&root.join(name)).unwrap();
    let run = |p: &mut app_project::Session, e: &mut Editor, action| {
        handle(p, e, action, &repaint);
        let start = Instant::now();
        loop {
            poll(p, e, &repaint);
            if !e.saving() && !p.mutating() && e.deferred.is_none() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(6));
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let src = row(&project, "src");
    let (tx, rx) = mpsc::channel();
    project.load_children(src, move || tx.send(()).unwrap());
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let file = row(&project, "src/a");
    let rename = |target, name: &str| ProjectAction::Edit {
        target,
        kind: EditKind::Rename,
        name: name.into(),
    };
    run(&mut project, &mut editor, rename(file, "taken"));
    assert_eq!(editor.documents.active().unwrap().path(), path);
    editor.documents.active_mut().unwrap().replace(0..0, "!");
    editor.save_active(false);
    run(&mut project, &mut editor, rename(file, "b"));
    assert!(!path.exists());
    assert_eq!(editor.documents.active().unwrap().path(), root.join("src/b"));
    let copy = ProjectAction::Transfer(src, Transfer::CopyTo(row(&project, "copies")));
    run(&mut project, &mut editor, copy);
    assert_eq!(editor.documents.active().unwrap().path(), root.join("src/b"));
    let mov = ProjectAction::Transfer(row(&project, "src"), Transfer::MoveTo(row(&project, "out")));
    handle(&mut project, &mut editor, mov, &repaint);
    editor.documents.active_mut().unwrap().replace(0..0, "?");
    editor.save_active(false);
    run(&mut project, &mut editor, ProjectAction::CancelFile);
    assert_eq!(editor.documents.active().unwrap().path(), root.join("out/src/b"));
    assert_eq!(fs::read(root.join("out/src/b")).unwrap(), b"?!one");
    assert_eq!(fs::read(root.join("copies/src/b")).unwrap(), b"!one");
    assert!(!root.join("src/b").exists());
}

#[test]
fn folder_move_reopens_pending_reads_at_the_confirmed_destination() {
    let dir = project_tempdir();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    std::fs::create_dir(&from).unwrap();
    std::fs::write(from.join("file"), "old").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let (tx, rx) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || tx.send(()).unwrap());
    editor.poll(&project);
    let request = FileRequest::at(editor.project.unwrap(), from.join("file")).unwrap();
    editor.open(request, OpenMode::Pin);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.mutating = true;
    editor.poll(&project);
    assert!(editor.documents.active().is_none());
    std::fs::rename(&from, &to).unwrap();
    std::fs::write(to.join("file"), "current").unwrap();
    editor.moved(&from, &to);
    editor.mutating = false;
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    let doc = editor.documents.active().unwrap();
    assert_eq!(doc.path(), to.join("file"));
    assert_eq!(doc.snapshot().blocks().collect::<String>(), "current");
    assert!(!from.exists());
}

#[test]
fn edit_undo_and_publish_round_trip_the_original_bytes() {
    let dir = project_tempdir();
    let path = dir.path().join("input");
    for text in [
        "",
        "\u{feff}hello\r\n",
        "a\r\nb\nc\r\nlast",
        "cafe\u{301}\t字符\t👩🏽‍💻\tñ\n",
    ] {
        std::fs::write(&path, text).unwrap();
        let mut project = app_project::Session::default();
        load_project(&mut project, dir.path());
        let tree = project.tree().unwrap();
        let request = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
        let data = request.read(|| false).unwrap();
        let mut docs = Session::default();
        docs.open(
            path.clone(),
            Buffer::build(data.blocks, data.bom, || false).unwrap(),
            data.version,
        );
        let doc = docs.active_mut().unwrap();
        doc.replace(0..0, "test");
        doc.undo();
        assert!(doc.is_saved());
        app_project::save(&path, Some(data.version), doc.snapshot().blocks(), || false).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), text.as_bytes());
    }
}

#[test]
fn returning_from_a_shorter_tab_preserves_scroll_with_the_caret_offscreen() {
    use crate::{
        ide::Ide,
        test_support::{Window, find},
    };
    use app_i18n::Language;
    use app_window::test_support::pointer;
    use eframe::egui::{self, Event, vec2};

    let dir = project_tempdir();
    let mut project = app_project::Session::default();
    let mut editor = Editor::new(&Executor::default(), || {});
    for (name, lines) in [("example.md", 500), ("example.js", 55)] {
        let path = dir.path().join(name);
        let body = "body\n".repeat(lines);
        std::fs::write(&path, &body).unwrap();
        let version = app_project::inspect(&path).unwrap().unwrap();
        editor
            .documents
            .insert(path, Buffer::build([body], false, || false).unwrap(), version);
    }
    load_project(&mut project, dir.path());
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let ctx = Arc::new(std::sync::Mutex::new(window.context().clone()));
    let mut draw = |events| {
        let mut action = None;
        let widgets = window.frame(events, |ui| {
            action = action
                .take()
                .or(ide.show_workspace(ui, Language::English, &project, editor.view(14)).1);
        });
        if let Some(a) = action {
            super::super::project::handle(&mut project, &mut editor, a, &ctx);
        }
        let doc = editor.documents.active().unwrap();
        (widgets, doc.view(), doc.char_to_line(doc.view().caret).unwrap())
    };
    draw(vec![]);
    let widgets = draw(vec![]).0;
    let code = find(&widgets, "Code editor").rect;
    let font = egui::FontId::monospace(14.);
    let height = window.context().fonts_mut(|fonts| fonts.row_height(&font));
    let line_four = code.left_top() + vec2(5., 3.5 * (height + 4.).ceil());
    draw(pointer(line_four, Some(true)));
    assert_eq!(draw(pointer(line_four, Some(false))).2, 3);
    draw(vec![
        Event::PointerMoved(code.center()),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -3000.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    for _ in 0..60 {
        draw(vec![]);
    }
    let (_, saved, line) = draw(vec![]);
    assert_eq!(line, 3);
    assert!(saved.offset[1] > 2000.);
    for name in ["example.js", "example.md"].repeat(2) {
        let tab = widgets
            .iter()
            .find(|w| w.role == egui::Role::Tab && w.text == name)
            .unwrap()
            .rect
            .center();
        draw(pointer(tab, Some(true)));
        draw(pointer(tab, Some(false)));
        for _ in 0..30 {
            draw(vec![]);
        }
        let (_, current, line) = draw(vec![]);
        if name == "example.js" {
            assert_eq!(current.offset, [0., 0.]);
        } else {
            assert_eq!(line, 3);
            assert_eq!(current.offset, saved.offset);
        }
    }
}

#[test]
fn project_match_waits_for_nested_file_then_checks_the_live_revision() {
    use std::path::Path;
    let root = project_tempdir();
    let relative = Path::new("src/sample.rs");
    let path = root.path().join(relative);
    let mut project = app_project::Session::default();
    load_project(&mut project, root.path());
    std::fs::create_dir(root.path().join("src")).unwrap();
    std::fs::write(&path, "\u{feff}中😀é\r\nhit hit").unwrap();
    let (tx, rx) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    editor.poll(&project);
    let tree = project.tree().unwrap();
    let file = tree.files().request(relative).unwrap();
    let disk = Version::Disk(file.read(|| false).unwrap().version);
    let target = |version, range| {
        Box::new(SearchTarget {
            channel: crate::ide::SearchChannel::Query,
            project: file.project(),
            relative: relative.into(),
            version,
            range,
        })
    };
    assert!(tree.find_path(&path).is_none());
    editor.open_match(file.clone(), OpenMode::Preview, target(disk, 9..12));
    assert_eq!(editor.take_match(project.tree()), Ok(None));
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    assert_eq!(editor.take_match(project.tree()), Ok(Some(9..12)));
    assert_eq!(editor.take_match(project.tree()), Ok(None));
    let doc = editor.documents.active().unwrap();
    assert!(doc.has_bom());
    assert_eq!(doc.text_range(9..12).unwrap(), "hit");
    assert_eq!(editor.preview, Some(doc.id()));
    let id = doc.id();
    editor.open_match(file.clone(), OpenMode::Pin, target(disk, 5..8));
    assert!(editor.focus && editor.preview.is_none());
    assert_eq!(editor.take_match(project.tree()), Ok(Some(5..8)));
    let doc = editor.documents.active_mut().unwrap();
    doc.replace(0..0, "!");
    let version = Version::Editor(id, doc.revision());
    editor.open_match(file.clone(), OpenMode::Preview, target(version, 10..13));
    assert_eq!(editor.take_match(project.tree()), Ok(Some(10..13)));
    editor.open_match(file.clone(), OpenMode::Preview, target(version, 10..13));
    editor.documents.active_mut().unwrap().replace(0..0, "?");
    assert!(editor.take_match(project.tree()).is_err());
    let doc = editor.documents.active().unwrap();
    assert_eq!(doc.text_range(0..2).unwrap(), "?!");
    assert!(!doc.is_saved());
}

#[test]
fn late_pinned_result_never_replaces_the_latest_project_match() {
    let dir = project_tempdir();
    let mut project = app_project::Session::default();
    for path in ["a", "b"] {
        std::fs::write(dir.path().join(path), "hit hit").unwrap();
    }
    load_project(&mut project, dir.path());
    let mut editor = Editor::new(&Executor::default(), || {});
    editor.poll(&project);
    let tree = project.tree().unwrap();
    let mut start = |name: &str, range| {
        let file = tree.files().request(name.as_ref()).unwrap();
        let contents = file.read(|| false).unwrap();
        let version = contents.version;
        let (tx, result) = mpsc::channel();
        editor.pending.push(Pending {
            file: file.clone(),
            mode: OpenMode::Preview,
            foreground: false,
            result,
            _task: editor.executor.group(Priority::Interactive, 1),
        });
        editor.open_match(
            file,
            OpenMode::Pin,
            Box::new(SearchTarget {
                channel: crate::ide::SearchChannel::Query,
                project: tree.root().id(),
                relative: name.into(),
                version: Version::Disk(version),
                range,
            }),
        );
        move || {
            assert!(
                tx.send(Ok((Buffer::build(contents.blocks, false, || false).unwrap(), version)))
                    .is_ok()
            )
        }
    };
    let late = start("a", 0..3);
    let first = start("b", 4..7);
    first();
    editor.poll(&project);
    assert_eq!(editor.take_match(project.tree()), Ok(Some(4..7)));
    let active = editor.documents.active().unwrap().id();
    late();
    editor.poll(&project);
    assert_eq!(editor.take_match(project.tree()), Ok(None));
    assert_eq!(editor.documents.active().unwrap().id(), active);
    assert_eq!(editor.documents.iter().len(), 2);
}

#[test]
fn stale_deleted_and_cross_project_matches_do_not_replace_the_current_document() {
    use crate::ide::ProjectAction;
    let dir = project_tempdir();
    let other = project_tempdir();
    let path = dir.path().join("item");
    std::fs::write(&path, "hit").unwrap();
    std::fs::write(other.path().join("item"), "hit").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let (tx, rx) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    editor.poll(&project);
    let files = project.tree().unwrap().files();
    let file = files.request("item".as_ref()).unwrap();
    let version = Version::Disk(file.read(|| false).unwrap().version);
    let ctx = Arc::new(std::sync::Mutex::new(eframe::egui::Context::default()));
    let action = |relative: &str| {
        ProjectAction::OpenMatch(
            Box::new(SearchTarget {
                channel: crate::ide::SearchChannel::Todo,
                project: file.project(),
                relative: relative.into(),
                version,
                range: 0..3,
            }),
            OpenMode::Preview,
        )
    };
    super::super::project::handle(&mut project, &mut editor, action("../item"), &ctx);
    assert!(editor.pending.is_empty());
    for replace in [true, false] {
        if replace {
            std::fs::write(&path, "new").unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
        super::super::project::handle(&mut project, &mut editor, action("item"), &ctx);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll(&project);
        assert_eq!(editor.take_match(project.tree()), Err(crate::ide::SearchChannel::Todo));
        assert!(editor.documents.active().is_none());
    }
    load_project(&mut project, other.path());
    editor.poll(&project);
    super::super::project::handle(&mut project, &mut editor, action("item"), &ctx);
    assert!(editor.pending.is_empty());
    assert_eq!(editor.take_match(project.tree()), Ok(None));
}

#[test]
fn search_rows_preview_pin_and_select_without_switching_to_files() {
    use crate::ide::Ide;
    use crate::test_support::{Window, find, press};
    use app_i18n::{Language, Text};
    use app_window::test_support::pointer;
    use eframe::egui::{Key, Role};
    let dir = project_tempdir();
    let relative = std::path::Path::new("nested").join("main.rs");
    let path = dir.path().join(&relative);
    std::fs::create_dir(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "\u{feff}中😀é\r\nhit hit").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let (tx, rx) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    editor.poll(&project);
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let repaint = Arc::new(std::sync::Mutex::new(window.context().clone()));
    let mut ide = Ide::default();
    let mut t = 0.;
    let mut draw = |events, ide: &mut Ide, editor: &mut Editor, project: &mut app_project::Session| {
        t += 0.03;
        let mut action = None;
        let output = window.run_at(t, events, |ui| {
            let jump = editor.take_match(project.tree()).unwrap();
            let mut view = editor.view(14);
            view.jump = jump;
            action = action
                .take()
                .or(ide.show_workspace(ui, Language::English, project, view).1);
        });
        if let Some(action) = action {
            super::super::project::handle(project, editor, action, &repaint);
        }
        output.widgets
    };
    let initial = draw(vec![], &mut ide, &mut editor, &mut project);
    let button = initial
        .iter()
        .find(|w| w.role == Role::Button && w.text == Language::English.text(Text::ExplorerSearch))
        .unwrap()
        .rect
        .center();
    for down in [true, false] {
        draw(pointer(button, Some(down)), &mut ide, &mut editor, &mut project);
    }
    let files = project.tree().unwrap().files();
    let search = ide.search();
    search.text = "hit".into();
    let query = app_search::Query::compile("hit", Default::default()).unwrap();
    let outcome = app_search::search(
        files.root(),
        &query,
        |relative, _| {
            let data = files.read(relative, 1024, || false).unwrap();
            Ok((data.blocks.concat(), Version::Disk(data.version)))
        },
        || false,
        |batch| {
            search.append(batch);
            true
        },
    );
    search.status = crate::ide::SearchStatus::Done(outcome);
    let widgets = draw(vec![], &mut ide, &mut editor, &mut project);
    let mut points: Vec<_> = widgets
        .iter()
        .filter(|w| w.text == "2  hit hit")
        .map(|w| w.rect.center())
        .collect();
    assert_eq!(points.len(), 2);
    // AccessKit enumerates widget IDs in map order, independent of the rows on screen.
    points.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
    assert!(points[0].y < points[1].y);
    for down in [true, false] {
        draw(pointer(points[1], Some(down)), &mut ide, &mut editor, &mut project);
    }
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    editor.poll(&project);
    let widgets = draw(vec![], &mut ide, &mut editor, &mut project);
    find(&widgets, &relative.to_string_lossy());
    let doc = editor.documents.active().unwrap();
    assert_eq!(editor.preview, Some(doc.id()));
    assert_eq!((doc.view().anchor, doc.view().caret), (9, 12));
    for down in [true, false] {
        draw(pointer(points[1], Some(down)), &mut ide, &mut editor, &mut project);
    }
    assert!(editor.preview.is_none());
    // Advance the simulated clock beyond the multi-click interval.
    for _ in 0..12 {
        draw(vec![], &mut ide, &mut editor, &mut project);
    }
    for down in [true, false] {
        draw(pointer(points[1], Some(down)), &mut ide, &mut editor, &mut project);
    }
    let list_focus = window.context().memory(|m| m.focused()).unwrap();
    draw(press(Key::ArrowUp), &mut ide, &mut editor, &mut project);
    assert_eq!(window.context().memory(|m| m.focused()), Some(list_focus));
    draw(press(Key::Enter), &mut ide, &mut editor, &mut project);
    assert_eq!(editor.target.as_ref().map(|t| t.range.clone()), Some(5..8));
    let widgets = draw(vec![], &mut ide, &mut editor, &mut project);
    find(&widgets, &relative.to_string_lossy());
    let doc = editor.documents.active().unwrap();
    assert_eq!((doc.view().anchor, doc.view().caret), (5, 8));
    assert!(editor.preview.is_none());
}

#[test]
fn checkout_refresh_reloads_a_saved_tab_and_preserves_a_missing_one() {
    let dir = project_tempdir();
    let path = dir.path().join("file");
    std::fs::write(&path, "before").unwrap();
    let mut project = app_project::Session::default();
    load_project(&mut project, dir.path());
    let (tx, rx) = mpsc::channel();
    let mut editor = Editor::new(&Executor::default(), move || {
        let _ = tx.send(());
    });
    editor.watching = true;
    editor.poll(&project);
    editor.open(
        FileRequest::at(editor.project.unwrap(), path.clone()).unwrap(),
        OpenMode::Pin,
    );
    let poll = |editor: &mut Editor, project: &app_project::Session| {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll(project);
    };
    poll(&mut editor, &project);
    let id = editor.documents.active().unwrap().id();
    for removed in [false, true] {
        editor.branch_switch = true;
        if removed {
            std::fs::remove_file(&path).unwrap();
        } else {
            std::fs::write(&path, "after!").unwrap();
        }
        editor.poll(&project);
        assert!(editor.view(14).blocked);
        editor.branch_switch = false;
        editor.checkout_changed();
        let (sent, ready) = mpsc::channel();
        project.refresh(move || sent.send(()).unwrap());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        project.poll();
        assert_eq!(project.tree().unwrap().find_path(&path).is_none(), removed);
        while if removed {
            editor.external.conflicts.is_empty()
        } else {
            editor
                .documents
                .active()
                .unwrap()
                .snapshot()
                .blocks()
                .collect::<String>()
                != "after!"
        } {
            poll(&mut editor, &project);
        }
        let doc = editor.documents.active().unwrap();
        assert_eq!(doc.id(), id);
        assert_eq!(doc.is_saved(), !removed);
        assert_eq!(doc.snapshot().blocks().collect::<String>(), "after!");
    }
}
