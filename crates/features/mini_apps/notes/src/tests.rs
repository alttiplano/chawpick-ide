use super::*;
use app_window::test_support::{Window, find, pointer};
use egui::{Event, vec2};
use std::{fs, path::Path, thread};

fn wait_until(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5));
    }
}

fn open(window: &Window, root: &Path) -> Notes {
    let mut app = Notes::open(window.context(), Some(root.to_owned()));
    wait_until(|| {
        app.poll();
        !app.loading
    });
    assert!(!app.notes.is_empty());
    app
}

#[test]
fn offline_typing_autosaves_flushes_on_close_and_isolates_profiles() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a/notes");
    let b = tmp.path().join("b/notes");
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, &a);
    let id = app.notes[0].id.clone();
    let content = a.join(&id).join("content.md");
    let mut draw = |events| window.frame(events, |ui| app.show(ui, Language::English));
    draw(vec![]);
    draw(vec![Event::Text("# Café".into())]);
    assert!(!content.exists());
    wait_until(|| {
        draw(vec![]);
        content.exists()
    });
    assert_eq!(fs::read_to_string(&content).unwrap(), "# Café");
    draw(vec![Event::Text(" 中文".into())]);
    app.close();
    drop(app);
    assert_eq!(fs::read_to_string(&content).unwrap(), "# Café 中文");
    let other = open(&window, &b);
    assert!(other.notes[0].body.is_empty());
    drop(other);
    let mut again = open(&window, &a);
    assert_eq!(again.notes[0].id, id);
    assert_eq!(again.notes[0].title(""), "Café 中文");
    again.act(Action::Delete, window.context());
    wait_until(|| {
        again.poll();
        !again.deleting
    });
    assert!(!content.exists());
    assert!(again.notes[0].body.is_empty());
}

#[test]
fn switching_and_exiting_drain_pending_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("first".into());
    app.add("second".into());
    for (i, expected) in [(0, "second"), (1, "first")] {
        app.act(Action::Select(i), window.context());
        assert_eq!(app.notes[i].body, expected);
        app.notes[i].body.push('!');
        app.due = Some(Instant::now() + Duration::from_secs(1));
    }
    drop(app);
    let app = open(&window, tmp.path());
    assert_eq!(app.notes.len(), 2);
    assert!(app.notes.iter().all(|n| n.body.ends_with('!')));
}

#[test]
fn temporary_profile_supports_creation_read_mode_and_delete_confirmation() {
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    let mut draw = |events| window.frame(events, |ui| app.show(ui, Language::English));
    draw(vec![]);
    draw(vec![Event::Text("# First".into())]);
    for name in [
        "New note",
        "Reading",
        "Write",
        "File actions",
        "Delete note",
        "Cancel",
        "File actions",
        "Delete note",
        "Delete note",
    ] {
        draw(vec![]);
        let pos = find(&draw(vec![]), name).rect.center();
        draw(pointer(pos, Some(true)));
        draw(pointer(pos, Some(false)));
    }
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.notes[0].body, "# First");
}
