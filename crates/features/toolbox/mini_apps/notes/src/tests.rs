use super::*;
use app_window::test_support::{Window, find, pointer};
use egui::{Event, vec2};
use std::{fs, path::Path, thread};

#[track_caller]
fn wait_until(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5));
    }
}

#[track_caller]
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
    app.act(Action::New("Agenda".into()), window.context());
    let id = app.notes[0].id.clone();
    let content = a.join(&id).join("content.md");
    wait_until(|| {
        app.poll();
        assert!(app.notes[0].failure.is_none(), "initial note save failed");
        app.notes[0].save == LocalSave::Saved
    });
    let draw = |app: &mut Notes, events| window.frame(events, |ui| app.show(ui, Language::English));
    draw(&mut app, vec![]);
    draw(&mut app, vec![Event::Text("# Café".into())]);
    assert_eq!(app.notes[0].save, LocalSave::Dirty);
    assert!(app.due.is_some());
    assert_eq!(fs::read_to_string(&content).unwrap(), "");
    // Wait for the writer's acknowledgement before opening the file it replaces.
    wait_until(|| {
        draw(&mut app, vec![]);
        assert!(app.notes[0].failure.is_none(), "autosave failed");
        app.notes[0].save == LocalSave::Saved
    });
    assert_eq!(fs::read_to_string(&content).unwrap(), "# Café");
    draw(&mut app, vec![Event::Text(" 中文".into())]);
    assert!(app.due.is_some());
    app.close(window.context());
    drop(app);
    assert_eq!(fs::read_to_string(&content).unwrap(), "# Café 中文");
    let other = open(&window, &b);
    assert!(other.notes[0].body.is_empty());
    drop(other);
    let mut again = open(&window, &a);
    assert_eq!(again.notes[0].id, id);
    assert_eq!(again.notes[0].title(""), "Agenda");
    again.act(Action::Delete, window.context());
    wait_until(|| {
        again.poll();
        !again.deleting
    });
    assert!(!content.exists());
    assert!(again.notes[0].placeholder);
}

#[test]
fn switching_and_exiting_drain_pending_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("first".into(), None);
    app.add("second".into(), None);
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
    app.act(Action::New("First".into()), window.context());
    let mut draw = |events| window.frame(events, |ui| app.show(ui, Language::English));
    draw(vec![]);
    draw(vec![Event::Text("# First".into())]);
    for name in [
        "New note",
        "Create",
        "Reading",
        "Write",
        "File actions",
        "Delete",
        "Cancel",
        "File actions",
        "Delete",
        "Delete",
    ] {
        draw(vec![]);
        if name == "Create" {
            draw(vec![Event::Text("Second".into())]);
        }
        let pos = find(&draw(vec![]), name).rect.center();
        draw(pointer(pos, Some(true)));
        draw(pointer(pos, Some(false)));
    }
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.notes[0].body, "# First");
}

#[test]
fn legacy_rename_survives_restart_without_tracking_visits() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(740., 400.), 1., 1.);
    let path = tmp.path();
    let app = open(&window, path);
    let id = app.notes[0].id.clone();
    drop(app);
    assert!(!path.join(".intro-seen").exists());
    let dir = path.join(&id);
    fs::create_dir(&dir).unwrap();
    let metadata = serde_json::json!({"version":1,"id":id});
    fs::write(dir.join("metadata.json"), metadata.to_string()).unwrap();
    let body = "- [X] Primera tarea";
    fs::write(dir.join("content.md"), body).unwrap();
    let mut app = open(&window, path);
    assert_eq!(app.notes[0].name, "Primera tarea");
    app.act(Action::Rename("Plan del IDE".into()), window.context());
    drop(app);
    let restored = open(&window, path);
    assert_eq!(restored.notes[0].name, "Plan del IDE");
    assert_eq!(restored.notes[0].body, body);
    assert_eq!(restored.notes[0].id, id);
}

#[test]
fn name_prompt_cancels_and_rename_opens_from_header() {
    let window = Window::new(vec2(610., 400.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    let mut draw = |events| window.frame(events, |ui| app.show(ui, Language::English));
    let click = |draw: &mut dyn FnMut(Vec<Event>) -> Vec<app_window::test_support::Widget>, name: &str| {
        let pos = find(&draw(vec![]), name).rect.center();
        draw(pointer(pos, Some(true)));
        draw(pointer(pos, Some(false)));
        draw(vec![]);
    };
    click(&mut draw, "New note");
    draw(app_window::test_support::press(egui::Key::Escape));
    assert!(!egui::Popup::is_any_open(window.context()));
    click(&mut draw, "New note");
    draw(vec![Event::Text("Plan".into())]);
    click(&mut draw, "Create");
    let header = draw(vec![]);
    let plus = find(&header, "New note").rect.center();
    let pencil = find(&header, "Rename").rect.center();
    let more = find(&header, "File actions").rect.center();
    assert!(plus.x < pencil.x && pencil.x < more.x);
    assert_eq!(plus.y, pencil.y);
    assert_eq!(pencil.y, more.y);
    click(&mut draw, "Plan  ▾");
    assert_eq!(draw(vec![]).iter().filter(|w| w.text == "Rename").count(), 1);
    draw(app_window::test_support::press(egui::Key::Escape));
    draw(vec![]);
    click(&mut draw, "Rename");
    assert!(egui::Popup::is_any_open(window.context()));
    let initial = find(&draw(vec![]), "Cancel").rect;
    for _ in 0..60 {
        assert_eq!(find(&draw(vec![]), "Cancel").rect, initial);
    }
    draw(app_window::test_support::press(egui::Key::ArrowLeft));
    draw(vec![Event::Text("!".into())]);
    draw(app_window::test_support::press(egui::Key::Home));
    draw(app_window::test_support::press(egui::Key::Escape));
    click(&mut draw, "Rename");
    draw(vec![]);
    draw(vec![Event::Text(" IDE".into())]);
    draw(app_window::test_support::press(egui::Key::Enter));
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.notes[0].name, "Plan IDE");
}

#[test]
fn picker_previews_in_the_active_accent_and_only_switches_on_enter_or_click() {
    use app_design::theme::{Accent, Palette};
    use app_window::test_support::press;
    use egui::{Key, Shape, Theme};

    for theme in [Theme::Light, Theme::Dark] {
        let window = Window::new(vec2(574., 358.), 1., 1.);
        window.set_theme(theme);
        let ctx = window.context();
        let mut app = Notes::open(ctx, None);
        for i in (0..12).rev() {
            app.add(String::new(), Some(format!("Plan {i}")));
        }
        let mut draw = |events| {
            let output = window.run(events, |ui| app.show(ui, Language::English));
            (output, app.active)
        };
        let title = find(&draw(vec![]).0.widgets, "Plan 0  ▾").rect.center();
        draw(pointer(title, None));
        let hover = draw(pointer(title, None)).0;
        assert!(hover.shapes.iter().any(|item| matches!(&item.shape, Shape::Rect(r)
            if r.rect.contains(title) && r.stroke.width == 0. && r.fill == Palette::for_theme(theme).control_hover)));
        draw(pointer(title, Some(true)));
        draw(pointer(title, Some(false)));
        for _ in 0..12 {
            draw(vec![]);
        }
        for (key, label) in [
            (Key::ArrowUp, "Plan 11"),
            (Key::ArrowDown, "Plan 0"),
            (Key::ArrowDown, "Plan 1"),
        ] {
            assert_eq!(draw(press(key)).1, 0);
            let output = draw(vec![]).0;
            let center = find(&output.widgets, label).rect.center();
            assert!(
                output.shapes.iter().any(|item| matches!(&item.shape, Shape::Rect(r)
                if item.clip_rect.contains(center) && r.rect.contains(center) && r.fill == Accent::of(ctx))),
                "{label}"
            );
        }
        assert_eq!(draw(press(Key::Escape)).1, 0);
        assert!(!egui::Popup::is_any_open(ctx));
        draw(press(Key::Enter));
        draw(vec![]);
        assert!(egui::Popup::is_any_open(ctx));
        draw(press(Key::ArrowDown));
        assert_eq!(draw(press(Key::Enter)).1, 1);
        assert!(!egui::Popup::is_any_open(ctx));
        let title = find(&draw(vec![]).0.widgets, "Plan 1  ▾").rect.center();
        draw(pointer(title, Some(true)));
        draw(pointer(title, Some(false)));
        draw(vec![]);
        let row = find(&draw(vec![]).0.widgets, "Plan 2").rect.center();
        draw(pointer(row, Some(true)));
        assert_eq!(draw(pointer(row, Some(false))).1, 2);
        assert!(!egui::Popup::is_any_open(ctx));
        assert!(app.notes.iter().all(|note| note.revision == 0));
    }
}

#[test]
fn naming_popup_keeps_its_height_across_frames() {
    let window = Window::new(vec2(920., 640.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    let mut draw = |events| window.frame(events, |ui| app.show(ui, Language::English));
    let plus = find(&draw(vec![]), "New note").rect.center();
    draw(pointer(plus, Some(true)));
    draw(pointer(plus, Some(false)));
    draw(vec![]);
    let cancel = find(&draw(vec![]), "Cancel").rect;
    let ctx = window.context();
    let id = ctx.layer_id_at(cancel.center()).unwrap().id;
    let bounds = || ctx.memory(|m| m.area_rect(id).unwrap());
    let start = bounds();
    assert!(
        start.height() < 175. && window.screen().contains_rect(start),
        "{start:?}"
    );
    for _ in 0..120 {
        let widgets = draw(vec![]);
        assert_eq!(bounds(), start);
        assert!(start.contains_rect(find(&widgets, "Create").rect));
    }
}

#[test]
fn empty_notes_settle_without_a_repaint_timer_and_keep_the_draft_on_repeated_clicks() {
    let window = Window::new(vec2(900., 540.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    let mut draw = |events| window.run(events, |ui| app.show(ui, Language::English));
    for _ in 0..6 {
        draw(vec![]);
    }
    let empty = draw(vec![]);
    assert!(
        empty.repaint_delay > Duration::from_secs(1),
        "{:?}",
        empty.repaint_delay
    );
    let center = find(&empty.widgets, "Create a note").rect.center();
    for part in ["Plan", " del IDE"] {
        draw(pointer(center, Some(true)));
        draw(pointer(center, Some(false)));
        draw(vec![]);
        draw(vec![Event::Text(part.into())]);
    }
    draw(app_window::test_support::press(egui::Key::Enter));
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.notes[0].name, "Plan del IDE");
}

#[test]
fn header_actions_use_hand_cursor_and_borderless_controls() {
    use egui::{CursorIcon, Shape};
    let window = Window::new(vec2(740., 460.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    app.act(Action::New("Plan".into()), window.context());
    let mut draw = |events| window.run(events, |ui| app.show(ui, Language::English));
    for (label, click) in [
        ("New note", true),
        ("Create", false),
        ("Cancel", true),
        ("File actions", true),
        ("Import .md", false),
        ("Export .md", false),
        ("Delete", true),
        ("Delete", false),
        ("Cancel", true),
    ] {
        draw(vec![]);
        if label == "Create" {
            draw(vec![Event::Text("Draft".into())]);
        }
        let target = find(&draw(vec![]).widgets, label).rect.center();
        let out = draw(pointer(target, None));
        assert_eq!(out.cursor, CursorIcon::PointingHand, "{label}");
        if matches!(label, "Create" | "Cancel" | "Delete") {
            for shape in &out.shapes {
                if let Shape::Rect(rect) = &shape.shape
                    && rect.rect.contains(target)
                    && rect.rect.height() < 45.
                {
                    assert_eq!(rect.stroke.width, 0., "{label}");
                }
            }
        }
        if label == "Create" {
            let field = find(&out.widgets, "Draft").rect;
            assert_eq!(draw(pointer(field.center(), None)).cursor, CursorIcon::Text);
        }
        if click {
            draw(pointer(target, Some(true)));
            draw(pointer(target, Some(false)));
        }
    }
    assert_eq!(app.notes[0].name, "Plan");
}

#[test]
fn undo_restores_the_unsaved_body_and_name_on_disk_and_expires() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(800., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.act(Action::New("Viaje".into()), window.context());
    let id = app.notes[0].id.clone();
    app.notes[0].body = "último cambio".into();
    app.due = Some(Instant::now() + Duration::from_secs(1));
    app.act(Action::Delete, window.context());
    wait_until(|| {
        app.poll();
        !app.deleting
    });
    let mut draw = |events| window.frame(events, |ui| app.show(ui, Language::English));
    let undo = find(&draw(vec![]), "Undo").rect.center();
    draw(pointer(undo, Some(true)));
    draw(pointer(undo, Some(false)));
    drop(app);
    let mut app = open(&window, tmp.path());
    assert_eq!(app.notes[0].id, id);
    assert_eq!(app.notes[0].name, "Viaje");
    assert_eq!(app.notes[0].body, "último cambio");
    app.act(Action::Delete, window.context());
    wait_until(|| {
        app.poll();
        !app.deleting
    });
    app.undo_until = Some(Instant::now());
    app.act(Action::Undo, window.context());
    assert!(app.notes[0].placeholder);
}

#[test]
fn floating_undo_notice_preserves_layout_coexists_with_temp_banner_and_settles() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(574., 358.), 1., 1.);
        window.set_theme(theme);
        let mut app = Notes::open(window.context(), None);
        app.act(Action::New("Alpha".into()), window.context());
        app.notes[0].body = "keep me".into();
        app.notes[0].changed();
        app.act(Action::New("Beta".into()), window.context());
        let draw = |app: &mut Notes, lang, events| window.run(events, |ui| app.show(ui, lang));
        let heading_before = find(&draw(&mut app, Language::English, vec![]).widgets, "Heading").rect;
        app.act(Action::Delete, window.context());
        for lang in Language::ALL {
            let out = draw(&mut app, lang, vec![]);
            let undo = find(&out.widgets, lang.text(Text::NoteUndo)).rect;
            assert!(window.screen().contains_rect(undo), "{lang:?} {undo:?}");
            // Floating undo toast does not push the editor toolbar down.
            assert_eq!(
                find(&out.widgets, lang.text(Text::NoteHeading)).rect.top(),
                heading_before.top()
            );
            // Temporary profile banner remains visible alongside the floating undo toast.
            assert!(out.widgets.iter().any(|w| w.text == lang.text(Text::NoteTemp)));
        }
        let undo_pos = find(&draw(&mut app, Language::English, vec![]).widgets, "Undo")
            .rect
            .center();
        draw(&mut app, Language::English, pointer(undo_pos, Some(true)));
        draw(&mut app, Language::English, pointer(undo_pos, Some(false)));
        assert_eq!(app.notes.len(), 2);
        assert_eq!(app.notes[0].name, "Beta");
        assert!(app.undo_until.is_none());
        // After expiration, no undo toast or short repaint timer remains.
        app.act(Action::Delete, window.context());
        app.undo_until = Some(Instant::now());
        let after = draw(&mut app, Language::English, vec![]);
        assert!(app.undo_until.is_none());
        assert!(!after.widgets.iter().any(|w| w.text == "Undo"));
    }
}

#[test]
fn duplicate_names_are_blocked_in_create_and_rename_and_suffixed_on_import_and_undo() {
    use app_window::test_support::press;

    let window = Window::new(vec2(680., 420.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    app.act(Action::New("tukali".into()), window.context());
    app.act(Action::New("sara".into()), window.context());
    assert_eq!(app.notes.len(), 2);

    // Programmatic duplicate create/rename is ignored, while case-only self-rename is allowed.
    app.act(Action::New("TUKALI".into()), window.context());
    assert_eq!(app.notes.len(), 2);
    app.act(Action::Rename("TUKALI".into()), window.context());
    assert_eq!(app.notes[0].name, "sara");
    app.act(Action::Rename("Sara".into()), window.context());
    assert_eq!(app.notes[0].name, "Sara");

    // Importing duplicate names appends incrementing suffixes.
    app.add("primera copia".into(), Some("tukali".into()));
    assert_eq!(app.notes[0].name, "tukali (2)");
    app.add("segunda copia".into(), Some("TUKALI".into()));
    assert_eq!(app.notes[0].name, "TUKALI (3)");

    // Undoing a deletion after another note took its name deduplicates instead of colliding.
    app.act(Action::Delete, window.context());
    app.act(Action::New("tukali (3)".into()), window.context());
    app.act(Action::Undo, window.context());
    assert_eq!(app.notes[app.active].name, "TUKALI (3) (2)");

    // UI popup warns, disables Create, and blocks Enter on duplicates across all languages.
    let draw = |app: &mut Notes, lang, events| window.run(events, |ui| app.show(ui, lang));
    let plus = find(&draw(&mut app, Language::English, vec![]).widgets, "New note")
        .rect
        .center();
    draw(&mut app, Language::English, pointer(plus, Some(true)));
    draw(&mut app, Language::English, pointer(plus, Some(false)));
    draw(&mut app, Language::English, vec![]);
    draw(&mut app, Language::English, vec![Event::Text("TUKALI".into())]);
    let count_before = app.notes.len();
    for lang in Language::ALL {
        let out = draw(&mut app, lang, vec![]);
        let warning = find(&out.widgets, lang.text(Text::NoteNameExists)).rect;
        let cancel = find(&out.widgets, lang.text(Text::Cancel)).rect;
        let create = find(&out.widgets, lang.text(Text::NoteCreate)).rect;
        assert!(window.screen().contains_rect(create));
        assert!(
            (warning.center().y - create.center().y).abs() <= 2.,
            "{warning:?} {create:?}"
        );
        assert!(warning.right() <= cancel.left(), "{warning:?} {cancel:?}");
        assert_ne!(
            draw(&mut app, lang, pointer(create.center(), None)).cursor,
            egui::CursorIcon::PointingHand
        );
    }
    draw(&mut app, Language::English, press(egui::Key::Enter));
    assert_eq!(app.notes.len(), count_before);
    assert!(egui::Popup::is_any_open(window.context()));
    draw(&mut app, Language::English, vec![Event::Text(" nuevo".into())]);
    draw(&mut app, Language::English, press(egui::Key::Enter));
    assert_eq!(app.notes.len(), count_before + 1);
    assert_eq!(app.notes[0].name, "TUKALI nuevo");
}

#[test]
fn trash_keeps_multiple_notes_after_undo_expires_and_discards_the_rest_on_close() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(574., 358.), 1., 1.);
    let mut app = open(&window, tmp.path());
    for name in ["First", "Second", "Third"] {
        app.add(format!("Body {name}"), Some(name.into()));
        app.act(Action::Delete, window.context());
        wait_until(|| {
            app.poll();
            !app.deleting
        });
    }
    assert_eq!(app.trash.len(), 3);
    let id = app.trash[1].1.id.clone();
    app.undo_until = Some(Instant::now());
    app.act(Action::Undo, window.context());
    assert!(app.notes[0].placeholder);
    app.act(Action::New("Second".into()), window.context());
    app.act(Action::Trash, window.context());
    app.act(Action::Restore(1), window.context());
    assert_eq!(app.notes[app.active].id, id);
    assert_eq!(app.notes[app.active].name, "Second (2)");
    assert_eq!(app.notes[app.active].body, "Body Second");
    assert_eq!(app.trash.len(), 2);
    app.close(window.context());
    assert!(app.trash.is_empty() && !app.trash_open && app.undo_until.is_none());
    drop(app);
    let reopened = open(&window, tmp.path());
    assert_eq!(reopened.notes.len(), 2);
    assert!(
        reopened
            .notes
            .iter()
            .any(|n| n.id == id && n.name == "Second (2)" && n.body == "Body Second")
    );
}

#[test]
fn a_delete_reply_after_close_cannot_repopulate_the_trash() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(640., 380.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("Last".into(), None);
    app.act(Action::Delete, window.context());
    assert!(app.deleting);
    app.close(window.context());
    wait_until(|| {
        app.poll();
        !app.deleting
    });
    assert!(app.notes[0].placeholder && app.trash.is_empty() && app.undo_until.is_none());
    app.add("Another".into(), None);
    app.act(Action::Delete, window.context());
    wait_until(|| {
        app.poll();
        !app.deleting
    });
    assert_eq!(app.trash.len(), 1);
}

#[test]
fn trash_is_reachable_from_empty_notes_and_escape_returns_to_the_editor() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        for lang in Language::ALL {
            let window = Window::new(vec2(574., 358.), 1., 1.);
            window.set_theme(theme);
            let mut app = Notes::open(window.context(), None);
            let name = "A very long title ".repeat(5);
            app.add("First".into(), Some(name.clone()));
            app.act(Action::Delete, window.context());
            let draw = |app: &mut Notes, events| window.run(events, |ui| app.show(ui, lang));
            let click = |app: &mut Notes, key| {
                draw(app, vec![]);
                let pos = find(&draw(app, vec![]).widgets, lang.text(key)).rect.center();
                assert!(window.screen().contains(pos));
                draw(app, pointer(pos, Some(true)));
                draw(app, pointer(pos, Some(false)));
            };
            click(&mut app, Text::NoteFiles);
            click(&mut app, Text::NoteTrash);
            assert!(app.handles_escape());
            let out = draw(&mut app, vec![]);
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.elided))
            );
            let label = format!("{} {}", lang.text(Text::NoteRestore), name.trim());
            let row = find(&out.widgets, &label).rect;
            assert!(row.width() <= 188. && window.screen().contains_rect(row));
            assert!(out.widgets.iter().any(|w| w.text == lang.text(Text::NoteFiles)));
            click(&mut app, Text::Back);
            assert!(!app.trash_open && egui::Popup::is_any_open(window.context()));
            click(&mut app, Text::NoteTrash);
            draw(&mut app, app_window::test_support::press(egui::Key::Escape));
            assert!(!app.trash_open && app.notes[0].placeholder);
            click(&mut app, Text::NoteFiles);
            click(&mut app, Text::NoteTrash);
            draw(&mut app, vec![]);
            let restore = find(&draw(&mut app, vec![]).widgets, &label).rect.right_center() - vec2(18., 0.);
            draw(&mut app, pointer(restore, Some(true)));
            draw(&mut app, pointer(restore, Some(false)));
            assert!(!app.trash_open && app.trash.is_empty());
            assert!(!egui::Popup::is_any_open(window.context()));
            click(&mut app, Text::NoteFiles);
            click(&mut app, Text::NoteTrash);
            let empty = draw(&mut app, vec![]);
            assert!(empty.widgets.iter().any(|w| w.text == lang.text(Text::NoteTrashEmpty)));
            draw(&mut app, pointer(egui::pos2(30., 230.), Some(true)));
            draw(&mut app, pointer(egui::pos2(30., 230.), Some(false)));
            assert!(!app.trash_open);
            assert_eq!(app.notes[0].body, "First");
            assert_eq!(app.notes[0].save, LocalSave::Temporary);
        }
    }
}

#[test]
fn older_save_reply_keeps_newer_edits_dirty_and_revisions_survive_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(640., 380.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("Before".into(), None);
    app.add("Other".into(), None);
    app.act(Action::Select(1), window.context());
    app.notes[1].body.push('!');
    app.notes[1].changed();
    app.due = Some(Instant::now() + Duration::from_secs(1));
    // A queued save is acknowledged after the editor already advanced.
    wait_until(|| {
        app.poll();
        matches!(app.notes[0].save, LocalSave::Saved)
    });
    assert_eq!(app.notes[1].save, LocalSave::Dirty);
    app.flush();
    assert_eq!(app.notes[1].save, LocalSave::Writing);
    wait_until(|| {
        app.poll();
        matches!(app.notes[1].save, LocalSave::Saved)
    });
    app.act(Action::Rename("After".into()), window.context());
    drop(app);
    let app = open(&window, tmp.path());
    let restored = app.notes.iter().find(|n| n.name == "After").unwrap();
    assert_eq!(restored.revision, 2);
    assert_eq!(restored.save, LocalSave::Saved);
    assert_eq!(restored.body, "Before!");
}

#[test]
fn creating_and_reopening_a_local_note_never_reports_cloud_success() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(640., 380.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.act(Action::New("Example".into()), window.context());
    wait_until(|| {
        app.poll();
        app.notes[0].save == LocalSave::Saved
    });
    let draw = |app: &mut Notes, events| window.frame(events, |ui| app.show(ui, Language::English));
    draw(&mut app, vec![]);
    let pos = find(&draw(&mut app, vec![]), "Save").rect.center();
    draw(&mut app, pointer(pos, Some(true)));
    draw(&mut app, pointer(pos, Some(false)));
    assert!(app.notes[0].cloud.uploading);
    assert!(app.notes[0].pending_upload());
    wait_until(|| app.take_upload().is_some());
    assert_eq!(app.notes[0].save, LocalSave::Saved);
    app.close(window.context());
    drop(app);
    let mut reopened = open(&window, tmp.path());
    assert_eq!(reopened.notes[0].name, "Example");
    assert!(reopened.notes[0].pending_upload());
    let widgets = draw(&mut reopened, vec![]);
    assert!(widgets.iter().any(|w| w.text == "Save"));
    assert!(
        !widgets
            .iter()
            .any(|w| matches!(w.text.as_str(), "Saved" | "Local only" | "Saving…"))
    );
}

fn manual(app: &mut Notes, window: &Window) -> Upload {
    app.act(Action::SaveToCloud, window.context());
    let mut upload = None;
    wait_until(|| {
        upload = app.take_upload();
        upload.is_some()
    });
    upload.unwrap()
}

fn history_key(key: egui::Key) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: app_window::test_support::PRIMARY_MODIFIER | egui::Modifiers::COMMAND,
    }]
}

#[test]
fn undo_steps_through_typed_words_and_redo_restores_exact_spacing() {
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    app.add(String::new(), None);
    let mut draw = |events| {
        window.frame(events, |ui| app.show(ui, Language::English));
        app.notes[0].body.clone()
    };
    draw(vec![]);
    let sentence = "yo escribo este texto ";
    for ch in sentence.chars() {
        draw(vec![Event::Text(ch.to_string())]);
    }
    for expected in ["yo escribo este", "yo escribo", "yo", ""] {
        assert_eq!(draw(history_key(egui::Key::Z)), expected);
    }
    for expected in ["yo", "yo escribo", "yo escribo este", sentence] {
        let mut redo = history_key(egui::Key::Z);
        if let Event::Key { modifiers, .. } = &mut redo[0] {
            *modifiers |= egui::Modifiers::SHIFT;
        }
        assert_eq!(draw(redo), expected);
    }
}

#[test]
fn word_undo_ignores_empty_ime_updates_between_keystrokes() {
    use egui::{ImeEvent, Key};

    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    app.add("- [ ] ".into(), None);
    let mut draw = |events| {
        window.frame(events, |ui| app.show(ui, Language::English));
        app.notes[0].body.clone()
    };
    draw(vec![]);
    for ch in "yo escribo este texto ".chars() {
        let text = ch.to_string();
        let key = Key::from_name(&text).unwrap();
        let event = |pressed| Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![event(true), Event::Text(text)]);
        // Wayland can reply to each caret movement with an empty preedit.
        draw(vec![
            event(false),
            Event::Ime(ImeEvent::Preedit {
                text: String::new(),
                active_range_chars: None,
            }),
        ]);
    }
    assert_eq!(draw(vec![]), "- [ ] yo escribo este texto ");
    assert_eq!(draw(history_key(Key::Z)), "- [ ] yo escribo este");
    assert_eq!(draw(history_key(Key::Z)), "- [ ] yo escribo");
    assert_eq!(draw(history_key(Key::Y)), "- [ ] yo escribo este");
    assert_eq!(draw(history_key(Key::Y)), "- [ ] yo escribo este texto ");

    draw(vec![Event::Text("caf".into())]);
    draw(vec![Event::Ime(ImeEvent::Commit("é".into()))]);
    assert_eq!(
        draw(vec![Event::Ime(ImeEvent::Commit(String::new()))]),
        "- [ ] yo escribo este texto café"
    );
    assert_eq!(draw(history_key(Key::Z)), "- [ ] yo escribo este texto ");
}

#[test]
fn pauses_do_not_split_a_word_or_create_extra_undo_steps_for_spaces() {
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    app.add("- [ ] ".into(), None);
    let mut draw = |time, events| {
        window.run_at(time, events, |ui| app.show(ui, Language::English));
        app.notes[0].body.clone()
    };
    draw(0., vec![]);
    draw(0.1, vec![Event::Text("escribir ".into())]);
    draw(2., vec![]);
    draw(2.1, vec![Event::Text("te".into())]);
    draw(4., vec![]);
    draw(4.1, vec![Event::Text("xto".into())]);
    assert_eq!(draw(4.2, history_key(egui::Key::Z)), "- [ ] escribir");
    assert_eq!(draw(4.3, history_key(egui::Key::Z)), "- [ ] ");
}

#[test]
fn word_undo_preserves_the_surrounding_text_and_keeps_paste_atomic() {
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = Notes::open(window.context(), None);
    app.add("Inicio\n☕ !".into(), None);
    let mut draw = |events| {
        window.frame(events, |ui| app.show(ui, Language::English));
        app.notes[0].body.clone()
    };
    draw(vec![]);
    draw(app_window::test_support::press(egui::Key::ArrowLeft));
    draw(vec![Event::Text("café  con".into()), Event::Text(" leche".into())]);
    assert_eq!(draw(history_key(egui::Key::Z)), "Inicio\n☕ café  con!");
    assert_eq!(draw(history_key(egui::Key::Z)), "Inicio\n☕ café!");
    assert_eq!(draw(history_key(egui::Key::Z)), "Inicio\n☕ !");
    assert_eq!(draw(history_key(egui::Key::Y)), "Inicio\n☕ café!");
    draw(vec![Event::Text(" frío".into())]);
    assert_eq!(draw(history_key(egui::Key::Y)), "Inicio\n☕ café frío!");
    draw(vec![Event::Paste(" y pan tostado".into())]);
    assert_eq!(draw(history_key(egui::Key::Z)), "Inicio\n☕ café frío!");
    assert_eq!(draw(history_key(egui::Key::Z)), "Inicio\n☕ café!");
}

#[test]
fn undo_and_redo_compare_the_exact_name_and_markdown_against_the_cloud() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("Café".into(), Some("Example".into()));
    let upload = manual(&mut app, &window);
    let id = upload.id.clone();
    app.complete(upload, Outcome::Saved(1));
    wait_until(|| {
        app.poll();
        !app.notes[0].cloud.uploading
    });
    let draw = |app: &mut Notes, events| window.frame(events, |ui| app.show(ui, Language::English));
    find(&draw(&mut app, vec![]), "Saved");
    find(&draw(&mut app, vec![Event::Text(" ".into())]), "Update");
    let undone = draw(&mut app, history_key(egui::Key::Z));
    assert_eq!(app.notes[0].body, "Café");
    assert!(!app.notes[0].pending_upload());
    find(&undone, "Saved");
    app.act(Action::SaveToCloud, window.context());
    assert!(!app.notes[0].cloud.uploading);
    find(&draw(&mut app, history_key(egui::Key::Y)), "Update");
    assert_eq!(app.notes[0].body, "Café ");
    draw(&mut app, history_key(egui::Key::Z));
    app.act(Action::Rename("Other".into()), window.context());
    assert!(app.notes[0].pending_upload());
    app.act(Action::Rename("Example".into()), window.context());
    assert!(!app.notes[0].pending_upload());
    drop(app);

    let mut app = open(&window, tmp.path());
    assert!(app.notes[0].revision > 1);
    assert_eq!(app.download_index().unwrap()[&id], Some(1));
    assert!(app.take_upload().is_none());
    app.receive(id, Some(1), downloaded(2, "Newer"));
    drain_download(&mut app);
    assert_eq!(app.notes[0].body, "Newer");
}

#[test]
fn closing_notes_resets_undo_and_redo_for_every_visited_editor() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    let draw = |app: &mut Notes, events| window.frame(events, |ui| app.show(ui, Language::English));
    app.add("One".into(), None);
    draw(&mut app, vec![]);
    draw(&mut app, vec![Event::Text("!".into())]);
    app.add("Two".into(), None);
    draw(&mut app, vec![]);
    draw(&mut app, vec![Event::Text("?".into())]);
    app.act(Action::Select(1), window.context());
    draw(&mut app, vec![]);
    draw(&mut app, history_key(egui::Key::Z));
    assert_eq!(app.notes[1].body, "One");
    assert_eq!(app.notes[0].body, "Two?");
    app.close(window.context());
    draw(&mut app, vec![]);
    draw(&mut app, history_key(egui::Key::Y));
    assert_eq!(app.notes[1].body, "One");
    app.act(Action::Select(0), window.context());
    draw(&mut app, vec![]);
    draw(&mut app, history_key(egui::Key::Z));
    assert_eq!(app.notes[0].body, "Two?");
    draw(&mut app, vec![Event::Text("!".into())]);
    assert_eq!(app.notes[0].body, "Two?!");
    draw(&mut app, history_key(egui::Key::Z));
    assert_eq!(app.notes[0].body, "Two?");
    drop(app);
    let restored = open(&window, tmp.path());
    assert!(restored.notes.iter().any(|n| n.body == "Two?"));
}

#[test]
fn local_notes_and_edits_after_upload_only_change_the_cloud_button() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("First".into(), Some("Shared".into()));
    let upload = manual(&mut app, &window);
    app.complete(upload, Outcome::Saved(1));
    wait_until(|| {
        app.poll();
        !app.notes[0].cloud.uploading
    });
    let draw = |app: &mut Notes| window.frame(vec![], |ui| app.show(ui, Language::English));
    find(&draw(&mut app), "Saved");
    app.notes[0].body.push('\n');
    app.notes[0].changed();
    app.save_local();
    find(&draw(&mut app), "Update");
    app.add("Second".into(), Some("Local".into()));
    wait_until(|| {
        app.poll();
        app.notes.iter().all(|note| note.save == LocalSave::Saved)
    });
    find(&draw(&mut app), "Save");
    assert!(app.take_notices().unwrap().is_empty());
    drop(app);

    let mut app = open(&window, tmp.path());
    assert_eq!(app.notes.len(), 2);
    assert!(app.notes.iter().all(Note::pending_upload));
    assert!(app.take_notices().unwrap().is_empty());
    assert!(app.take_upload().is_none());
    let shared = app.notes.iter().position(|n| n.name == "Shared").unwrap();
    app.act(Action::Select(shared), window.context());
    assert_eq!(app.notes[shared].body, "First\n");
    find(&draw(&mut app), "Update");
}

#[test]
fn local_save_failure_clears_on_retry_even_when_the_note_is_local_only() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    // Block the writer without relying on platform-specific file permissions.
    let lock = tmp.path().join(".lock");
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    app.add("Draft".into(), None);
    wait_until(|| {
        app.poll();
        app.notes[0].failure.is_some()
    });
    let notices = app.take_notices().unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].id, app.notes[0].id);
    assert_eq!(notices[0].issue, Text::NoteSaveError);

    fs::remove_dir(lock).unwrap();
    app.act(Action::Retry, window.context());
    wait_until(|| {
        app.poll();
        app.notes[0].save == LocalSave::Saved
    });
    assert!(app.notes[0].pending_upload());
    assert!(app.take_notices().unwrap().is_empty());
    assert!(app.take_upload().is_none());
}

#[test]
fn dismiss_clears_the_visible_notice_before_the_cloud_error() {
    let ctx = Context::default();
    let mut app = Notes::open(&ctx, None);
    app.notice = Some(Text::NoteFileError);
    app.notes[0].cloud.issue = Some(Text::NoteCloudOffline);

    app.act(Action::Dismiss, &ctx);
    assert!(app.notice.is_none());
    assert_eq!(app.notes[0].cloud.issue, Some(Text::NoteCloudOffline));
    assert!(app.take_notices().is_none());

    app.act(Action::Dismiss, &ctx);
    assert!(app.notes[0].cloud.issue.is_none());
    assert!(app.take_notices().unwrap().is_empty());
}

#[test]
fn manual_upload_only_acknowledges_the_clicked_revision_and_retries_are_explicit() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("First".into(), Some("Test".into()));
    app.set_offline(true);
    app.act(Action::SaveToCloud, window.context());
    app.set_offline(false);
    assert!(!app.notes[0].cloud.uploading);
    assert_eq!(app.notes[0].cloud.issue, Some(Text::NoteCloudOffline));
    assert!(app.take_upload().is_none());
    let upload = manual(&mut app, &window);
    assert_eq!(upload.base, 0);
    assert_eq!(upload.body, "First");
    app.notes[0].body.push('!');
    app.notes[0].changed();
    app.save_local();
    app.close(window.context());
    app.complete(upload, Outcome::Saved(5));
    wait_until(|| {
        app.poll();
        !app.notes[0].cloud.uploading
    });
    assert!(app.notes[0].pending_upload());
    drop(app);
    let mut app = open(&window, tmp.path());
    assert!(app.take_upload().is_none());
    assert!(app.notes[0].pending_upload());
    assert!(app.take_notices().unwrap().is_empty());
    let upload = manual(&mut app, &window);
    assert_eq!(upload.base, 5);
    assert_eq!(upload.body, "First!");
    app.complete(upload, Outcome::Offline);
    assert!(app.take_upload().is_none());
    assert_eq!(app.take_notices().unwrap()[0].issue, Text::NoteCloudOffline);
    let retry = manual(&mut app, &window);
    assert!(app.take_notices().unwrap().is_empty());
    assert_eq!(retry.base, 5);
    app.complete(retry, Outcome::Saved(6));
    wait_until(|| {
        app.poll();
        !app.notes[0].cloud.uploading
    });
    drop(app);
    let mut app = open(&window, tmp.path());
    assert!(!app.notes[0].pending_upload());
    assert!(app.take_notices().unwrap().is_empty());
    app.act(Action::Rename("Changed".into()), window.context());
    let renamed = manual(&mut app, &window);
    assert_eq!((renamed.base, renamed.name.as_str()), (6, "Changed"));
}

#[test]
fn remote_conflict_keeps_both_versions_and_uploads_the_copy_under_its_own_id() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.add("Mine".into(), Some("Test".into()));
    let first = manual(&mut app, &window);
    let id = first.id.clone();
    let buffer = app.notes[0].buffer_id;
    app.complete(
        first,
        Outcome::Conflict(Remote {
            server: 3,
            name: "Test".into(),
            body: "Theirs".into(),
        }),
    );
    app.act(Action::Rename("Newer".into()), window.context());
    app.notes[0].body.push('!');
    app.notes[0].changed();
    app.save_local();
    wait_until(|| {
        app.poll();
        app.notes.len() == 2 && app.notes[0].save == LocalSave::Saved
    });
    assert_eq!(app.notes[0].buffer_id, buffer);
    assert_ne!(app.notes[1].buffer_id, buffer);
    assert_eq!(app.notes[1].id, id);
    assert_eq!(app.notes[1].body, "Theirs");
    assert!(!app.notes[1].pending_upload());
    assert!(app.take_upload().is_none());
    let copy = manual(&mut app, &window);
    assert_ne!(copy.id, id);
    assert_eq!(copy.name, "Newer");
    assert_eq!(copy.body, "Mine!");
    assert_eq!(copy.base, 0);
    let copy_id = copy.id.clone();
    app.complete(copy, Outcome::Failed);
    let retry = manual(&mut app, &window);
    assert_eq!(retry.id, copy_id);
    app.complete(retry, Outcome::Saved(1));
    wait_until(|| {
        app.poll();
        !app.notes[0].cloud.uploading
    });
    drop(app);
    let app = open(&window, tmp.path());
    assert_eq!(app.notes.len(), 2);
    assert!(app.notes.iter().all(|n| !n.pending_upload()));
    assert!(app.notes.iter().any(|n| n.id == copy_id && n.body == "Mine!"));
    assert!(app.notes.iter().any(|n| n.id == id && n.body == "Theirs"));
}

#[test]
fn local_conflict_rebinds_queued_writes_before_manual_upload() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut a = open(&window, tmp.path());
    a.add("Original".into(), Some("Name".into()));
    let first = manual(&mut a, &window);
    let id = first.id.clone();
    a.complete(first, Outcome::Saved(1));
    wait_until(|| {
        a.poll();
        !a.notes[0].pending_upload()
    });
    let mut b = open(&window, tmp.path());
    a.act(Action::Rename("A".into()), window.context());
    drop(a);
    b.act(Action::Rename("B".into()), window.context());
    b.act(Action::Rename("New B".into()), window.context());
    let copy = manual(&mut b, &window);
    assert_ne!(copy.id, id);
    assert_eq!(copy.id, b.notes[0].id);
    assert_eq!(copy.name, "New B");
    assert_eq!(copy.base, 0);
}

fn downloaded(server: u64, body: &str) -> Remote {
    Remote {
        server,
        name: "Example".into(),
        body: body.into(),
    }
}

fn drain_download(app: &mut Notes) {
    wait_until(|| {
        app.poll();
        matches!(app.download_state(), DownloadState::Idle | DownloadState::Failed)
    });
}

#[test]
fn downloaded_notes_keep_server_ids_and_revisions_across_restarts_without_an_upload() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    assert!(app.download_index().unwrap().is_empty());
    let id = "a".repeat(32);
    app.receive(id.clone(), None, downloaded(3, "one"));
    drain_download(&mut app);
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.download_index().unwrap()[&id], Some(3));
    assert!(app.take_upload().is_none());
    assert!(app.take_notices().unwrap().is_empty());
    app.receive(id.clone(), Some(3), downloaded(4, "two"));
    drain_download(&mut app);
    app.receive(id.clone(), Some(3), downloaded(5, "late"));
    assert_eq!(app.download_state(), DownloadState::Idle);
    drop(app);
    let mut app = open(&window, tmp.path());
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.notes[0].id, id);
    assert_eq!(app.notes[0].body, "two");
    assert!(!app.notes[0].pending_upload());
    app.act(Action::Rename("My edit".into()), window.context());
    assert_eq!(manual(&mut app, &window).base, 4);
}

#[test]
fn edits_and_deletion_during_a_download_protect_the_local_buffer_and_trash() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    let id = "b".repeat(32);
    app.receive(id.clone(), None, downloaded(1, "one"));
    drain_download(&mut app);
    app.act(Action::Rename("Local".into()), window.context());
    app.receive(id.clone(), Some(1), downloaded(2, "remote"));
    wait_until(|| {
        app.poll();
        app.notes[0].save == LocalSave::Saved
    });
    assert_eq!(app.download_index().unwrap()[&id], None);
    assert_eq!(app.notes[0].name, "Local");
    assert_eq!(app.notes[0].body, "one");
    app.act(Action::Delete, window.context());
    wait_until(|| {
        app.poll();
        !app.deleting
    });
    app.receive(id.clone(), Some(1), downloaded(3, "remote"));
    assert!(app.notes[0].placeholder);
    assert_eq!(app.download_index().unwrap()[&id], None);
    app.close(window.context());
    app.receive(id, Some(1), downloaded(3, "remote"));
    assert_eq!(app.download_state(), DownloadState::Idle);
    assert!(app.take_upload().is_none());
}

#[test]
fn a_parallel_windows_edit_is_not_replaced_by_a_login_download() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    let id = "c".repeat(32);
    app.receive(id.clone(), None, downloaded(1, "one"));
    drain_download(&mut app);
    let mut other = open(&window, tmp.path());
    other.act(Action::Rename("Other".into()), window.context());
    drop(other);
    app.receive(id, Some(1), downloaded(2, "new"));
    drain_download(&mut app);
    assert_eq!(app.download_state(), DownloadState::Failed);
    assert_eq!(app.notes[0].body, "one");
    drop(app);
    let restored = open(&window, tmp.path());
    assert_eq!(restored.notes[0].name, "Other");
    assert!(restored.notes[0].pending_upload());
}

#[test]
fn undo_while_uploading_compares_with_the_version_that_actually_succeeds() {
    let tmp = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut app = open(&window, tmp.path());
    app.receive("d".repeat(32), None, downloaded(1, "First"));
    drain_download(&mut app);
    let draw = |app: &mut Notes, events| window.frame(events, |ui| app.show(ui, Language::English));
    draw(&mut app, vec![]);
    draw(&mut app, vec![Event::Text("!".into())]);
    let upload = manual(&mut app, &window);
    assert_eq!(upload.body, "First!");
    draw(&mut app, history_key(egui::Key::Z));
    assert_eq!(app.notes[0].body, "First");
    app.complete(upload, Outcome::Saved(2));
    wait_until(|| {
        app.poll();
        !app.notes[0].cloud.uploading
    });
    find(&draw(&mut app, vec![]), "Update");
    let retry = manual(&mut app, &window);
    app.complete(retry, Outcome::Offline);
    assert_eq!(app.take_notices().unwrap()[0].issue, Text::NoteCloudOffline);
    find(&draw(&mut app, vec![Event::Text("!".into())]), "Saved");
    assert!(app.take_notices().unwrap().is_empty());
    assert!(app.take_upload().is_none());
}

#[test]
fn restart_requires_local_saves_but_not_a_cloud_connection() {
    let root = tempfile::tempdir().unwrap();
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut notes = open(&window, root.path());
    notes.set_offline(true);
    assert_eq!(notes.restart_problem(), None);
    notes.add("draft".into(), None);
    assert_eq!(notes.restart_problem(), Some(Text::UpdateBusy));
    wait_until(|| {
        notes.poll();
        notes.restart_problem().is_none()
    });
    notes.notes[0].save = LocalSave::Dirty;
    assert_eq!(notes.restart_problem(), Some(Text::RestartUnsaved));
}
