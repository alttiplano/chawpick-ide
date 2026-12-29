use super::*;
use crate::test_support::{Window, find, press};
use app_window::test_support::pointer;

#[test]
fn header_resizes_and_accepts_pointer_and_keyboard_activation() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        for language in Language::ALL {
            let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
            window.set_theme(theme);
            let mut welcome = Welcome::default();
            for (size, scale, accent) in [
                (crate::INITIAL_SIZE, 1., Accent::Blue),
                (crate::MIN_SIZE, 1.5, Accent::Orange),
                (vec2(160., 360.), 2., Accent::Green),
            ] {
                window.resize(size * scale, scale, 1.);
                accent.apply(window.context());
                let mut draw = |events| {
                    let mut clicked = false;
                    let output = window.run(events, |ui| {
                        clicked |= welcome.header(ui, language).clicked();
                    });
                    (output, clicked)
                };
                let (out, clicked) = draw(vec![]);
                assert!(!clicked);
                let brand = find(&out.widgets, app_brand::DISPLAY_NAME).rect;
                let button = find(&out.widgets, language.text(Text::OpenFolder)).rect;
                assert!(window.screen().contains_rect(button) && window.screen().contains_rect(brand));
                assert!(!button.intersects(brand));
                assert!(
                    out.shapes.iter().any(
                        |item| matches!(&item.shape, egui::Shape::Rect(r) if r.stroke.color == accent.color(theme))
                    )
                );
                draw(pointer(button.center(), Some(true)));
                assert!(draw(pointer(button.center(), Some(false))).1);
                assert!(window.context().memory(|m| m.focused().is_none()));
                draw(press(egui::Key::Tab));
                assert!(draw(press(egui::Key::Enter)).1);
            }
        }
    }
}

#[test]
fn picker_runs_once_off_thread_and_returns_only_confirmed_selections() {
    use std::sync::mpsc;
    use std::time::Duration;
    let folder = tempfile::tempdir().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut welcome = Welcome::default();
    let owner = std::thread::current().id();
    let (wake, ready) = mpsc::channel();
    window.context().set_repaint_observer(move |_| {
        if std::thread::current().id() != owner {
            let _ = wake.send(());
        }
    });
    for selected in [None, Some(folder.path().to_owned())] {
        let (send, waiting) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let held = std::sync::Arc::new(std::sync::Mutex::new(held));
        let mut draw = |events| {
            window.frame(events, |ui| {
                let send = send.clone();
                let held = held.clone();
                let _ = welcome.show_with(ui, Language::English, &[], move || {
                    send.send(std::thread::current().id()).unwrap();
                    held.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap()
                });
            })
        };
        let initial = draw(vec![]);
        find(&initial, "No recent projects yet.");
        let button = find(&initial, "Open Folder").rect.center();
        for _ in 0..2 {
            draw(pointer(button, Some(true)));
            draw(pointer(button, Some(false)));
        }
        assert_ne!(waiting.recv_timeout(Duration::from_secs(5)).unwrap(), owner);
        assert!(welcome.poll().is_none());
        release.send(selected.clone()).unwrap();
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(waiting.try_recv().is_err());
        let actual = welcome.poll().map(|action| {
            let ProjectAction::Open(paths) = action else {
                panic!("unexpected cancellation")
            };
            paths
        });
        assert_eq!(actual, selected.map(|path| vec![path]));
        assert!(welcome.poll().is_none());
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
}

#[test]
fn recent_rows_keep_long_native_paths_and_reopen_the_clicked_folder() {
    let roots: Vec<_> = (0..6)
        .map(|n| PathBuf::from(format!("parent-{n}")).join("项目".repeat(80)))
        .collect();
    for size in [crate::INITIAL_SIZE, vec2(160., 360.)] {
        let window = Window::new(size, 1., 1.);
        let mut welcome = Welcome::default();
        let mut draw = |events| {
            let mut action = None;
            let out = window.run(events, |ui| {
                action = action
                    .take()
                    .or(welcome.show_with(ui, Language::English, &roots, || unreachable!()));
            });
            (out, action)
        };
        let (out, _) = draw(vec![]);
        find(&out.widgets, "Recent projects");
        let row = find(&out.widgets, &roots[1].to_string_lossy()).rect;
        assert!(window.screen().contains_rect(row));
        let mut names = Vec::new();
        let mut parents = Vec::new();
        for shape in &out.shapes {
            let egui::Shape::Text(text) = &shape.shape else {
                continue;
            };
            let bounds = Rect::from_min_size(text.pos, text.galley.size());
            if !shape.clip_rect.contains_rect(bounds) {
                continue;
            }
            if text.galley.text().starts_with("项目") {
                assert!(text.galley.elided);
                names.push(bounds);
            } else if text.galley.text().starts_with("parent-") {
                parents.push(bounds);
            }
        }
        if size == crate::INITIAL_SIZE {
            assert_eq!(names.len(), 4);
            assert_eq!(parents.len(), 4);
        }
        assert!(row.contains_rect(names[1]) && row.contains_rect(parents[1]));
        assert!(!names[1].intersects(parents[1]));
        draw(pointer(row.center(), Some(true)));
        let (_, action) = draw(pointer(row.center(), Some(false)));
        assert!(matches!(action, Some(ProjectAction::Open(paths)) if paths == roots[1..2]));
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
}

#[test]
fn keyboard_cancellation_returns_to_open_folder_and_tab_reaches_recents() {
    use std::sync::mpsc;
    use std::time::Duration;

    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut welcome = Welcome::default();
    let roots = [PathBuf::from("example")];
    let (send, ready) = mpsc::channel();
    let owner = std::thread::current().id();
    window.context().set_repaint_observer(move |_| {
        if std::thread::current().id() != owner {
            let _ = send.send(());
        }
    });
    let draw = |welcome: &mut Welcome, events| {
        let mut action = None;
        window.frame(events, |ui| {
            action = action
                .take()
                .or(welcome.show_with(ui, Language::English, &roots, || None));
        });
        action
    };
    draw(&mut welcome, vec![]);
    draw(&mut welcome, press(egui::Key::Tab));
    let button = window.context().memory(|m| m.focused()).unwrap();
    draw(&mut welcome, press(egui::Key::Enter));
    draw(&mut welcome, vec![]);
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(welcome.poll().is_none());
    draw(&mut welcome, vec![]);
    assert_eq!(window.context().memory(|m| m.focused()), Some(button));
    draw(&mut welcome, press(egui::Key::Tab));
    let action = draw(&mut welcome, press(egui::Key::Enter));
    assert!(matches!(action, Some(ProjectAction::Open(paths)) if paths == roots));
}
