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
        editor.open(file);
        if !refresh {
            replies.recv_timeout(Duration::from_secs(5)).unwrap();
            editor.poll(&project);
        }
        assert!(editor.pending.is_none());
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
    editor.pending = Some(Pending {
        file: file("a"),
        result,
    });
    editor.open(file("a"));
    assert!(late.send(Err(ReadError::Unavailable)).is_ok());
    editor.open(file("b"));
    let wait = |editor: &mut Editor| {
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll(&project);
        assert!(editor.pending.is_none());
    };
    wait(&mut editor);
    assert!(late.send(Err(ReadError::Changed)).is_err());
    assert!(editor.failed.is_none());
    assert_eq!(editor.documents.active().unwrap().path(), file("b").path());
    std::fs::remove_file(file("c").path()).unwrap();
    editor.open(file("c"));
    wait(&mut editor);
    assert_eq!(editor.failed.as_ref().unwrap().1, ReadError::NotFound);
    assert_eq!(editor.documents.active().unwrap().path(), file("b").path());
    std::fs::write(file("c").path(), "retry").unwrap();
    editor.open(editor.failed.as_ref().unwrap().0.clone());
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
        editor.open(file.clone());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        if leave {
            project.leave_profile();
            editor.clear();
        } else {
            load_project(&mut project, other.path());
        }
        editor.poll(&project);
        editor.open(file);
        assert!(editor.documents.active().is_none() && editor.pending.is_none());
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
        find(&open.widgets, Language::English.text(Text::ReadOnlyCode));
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
