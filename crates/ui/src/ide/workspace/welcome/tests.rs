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

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        panic!("dropping a path must not read file contents")
    }
}

#[test]
fn completed_transfers_route_paths_and_errors_without_a_hover_event() {
    use app_project::OpenError;
    use app_window::FileDrop;

    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    window.frame(vec![], |ui| {
        let path = PathBuf::from("Mi proyecto #图");
        let (hover, action) = drop_zone::input(ui, Some(FileDrop::Path(path.clone())));
        assert!(!hover);
        assert!(matches!(action, Some(ProjectAction::Open(paths)) if paths == [path]));
        for (transfer, expected) in [
            (FileDrop::InvalidSelection, OpenError::ChooseOneFolder),
            (FileDrop::TransferFailed, OpenError::Unavailable),
        ] {
            let (hover, action) = drop_zone::input(ui, Some(transfer));
            assert!(!hover);
            assert!(matches!(action, Some(ProjectAction::RejectSelection(error)) if error == expected));
        }
        assert!(drop_zone::input(ui, None).1.is_none());
    });
}

#[test]
fn external_drop_restores_recents_and_uses_the_project_validator() {
    use app_project::{OpenError, OpenStatus, Session};
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_owned();
    let file = folder.join("example");
    std::fs::write(&file, []).unwrap();
    let mut welcome = Welcome::default();
    let mut draw = |enabled, blocked, hover, paths: &[PathBuf]| {
        welcome.file_drop = enabled;
        welcome.drop_blocked = blocked;
        let mut action = None;
        let widgets = window.frame(vec![], |ui| {
            ui.input_mut(|input| {
                if hover {
                    input.raw.hovered_files.push(egui::HoveredFile::default());
                }
                for path in paths {
                    input.raw.dropped_files.push(std::sync::Arc::new(Dropped(path.clone())));
                }
            });
            action = action.take().or(welcome.show(ui, Language::English, &[]));
        });
        (widgets, action)
    };
    let (unsupported, ignored) = draw(false, false, true, std::slice::from_ref(&folder));
    find(&unsupported, "Open Folder");
    assert!(!unsupported.iter().any(|w| w.text == "or drop a folder here"));
    assert!(ignored.is_none());
    let (blocked, ignored) = draw(true, true, true, std::slice::from_ref(&folder));
    find(&blocked, "or drop a folder here");
    find(&blocked, "Recent projects");
    assert!(ignored.is_none());
    let (hovered, pending) = draw(true, false, true, &[]);
    assert!(pending.is_none());
    find(&hovered, "Drop folder to open");
    find(&hovered, "or drop a folder here");
    assert!(!hovered.iter().any(|w| w.text == "Recent projects"));
    let (cancelled, action) = draw(true, false, false, &[]);
    find(&cancelled, "Recent projects");
    assert!(action.is_none());
    assert_eq!(find(&cancelled, "Open Folder").rect, find(&hovered, "Open Folder").rect);

    let mut project = Session::default();
    for paths in [vec![folder.clone(), folder.clone()], vec![file], vec![folder.clone()]] {
        let Some(ProjectAction::Open(selection)) = draw(true, false, false, &paths).1 else {
            panic!("missing drop")
        };
        let (send, ready) = std::sync::mpsc::channel();
        project.open(&selection, move || send.send(()).unwrap());
        if project.status() == OpenStatus::Opening {
            ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            project.poll();
        }
        if paths.len() == 1 && paths[0] == folder {
            assert_eq!(project.root(), Some(folder.as_path()));
            assert_eq!(project.recent(), paths);
        } else {
            assert_eq!(
                project.status(),
                OpenStatus::Failed {
                    error: OpenError::ChooseOneFolder,
                    retry: None
                }
            );
            assert!(project.recent().is_empty());
        }
    }
}

#[test]
fn drag_feedback_tracks_hover_only_and_restores_the_header_and_history() {
    let recent = [PathBuf::from("previous-project")];
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for language in Language::ALL {
            let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
            window.set_theme(theme);
            let mut welcome = Welcome {
                file_drop: true,
                ..Default::default()
            };
            for (size, accent) in [
                (crate::INITIAL_SIZE, Accent::Orange),
                (crate::MIN_SIZE, Accent::Blue),
                (crate::INITIAL_SIZE, Accent::Green),
            ] {
                window.resize(size, 1., 1.);
                accent.apply(window.context());
                let mut button = None;
                for (hover, drop) in [
                    (false, false),
                    (true, false),
                    (true, false),
                    (false, false),
                    (true, false),
                    (false, true),
                ] {
                    let mut opened = false;
                    let out = window.run(vec![], |ui| {
                        ui.input_mut(|i| {
                            if hover {
                                i.raw.hovered_files.push(egui::HoveredFile::default());
                            }
                            if drop {
                                i.raw.dropped_files.push(std::sync::Arc::new(Dropped("project".into())));
                            }
                        });
                        opened |= welcome.show(ui, language, &recent).is_some();
                    });
                    assert_eq!(opened, drop);
                    let rect = find(&out.widgets, language.text(Text::OpenFolder)).rect;
                    assert_eq!(*button.get_or_insert(rect), rect);
                    let has = |label| out.widgets.iter().any(|w| w.text == language.text(label));
                    assert_eq!(has(Text::RecentProjects), !hover);
                    assert_eq!(out.widgets.iter().any(|w| w.text == "previous-project"), !hover);
                    assert_eq!(has(Text::DropFolderToOpen), hover);
                    let dots = accent.color(theme).gamma_multiply(0.43);
                    assert_eq!(
                        out.shapes
                            .iter()
                            .any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.fill == dots)),
                        hover
                    );
                    assert_eq!(
                        out.shapes.iter().any(
                            |s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == Color32::from_black_alpha(38))
                        ),
                        hover
                    );
                }
            }
        }
    }
}

#[test]
fn normal_motion_dims_once_and_cancellation_clears_immediately() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut welcome = Welcome {
        file_drop: true,
        animate_drop: true,
        ..Default::default()
    };
    let mut draw = |time, hover| {
        let out = window.run_at(time, vec![], |ui| {
            if hover {
                ui.input_mut(|i| i.raw.hovered_files.push(egui::HoveredFile::default()));
            }
            assert!(welcome.show(ui, Language::English, &[]).is_none());
        });
        let alpha = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(r)
                    if r.rect.width() > 900.
                        && r.fill == Color32::from_black_alpha(r.fill.a())
                        && r.fill.a() <= 38
                        && r.fill.a() > 0 =>
                {
                    Some(r.fill.a())
                }
                _ => None,
            })
            .unwrap_or(0);
        (alpha, out.repaint_delay)
    };
    assert_eq!(draw(0., false).0, 0);
    assert!((1..38).contains(&draw(0.02, true).0));
    for frame in 2..12 {
        draw(frame as f64 * 0.02, true);
    }
    assert_eq!(draw(0.26, true), (38, std::time::Duration::MAX));
    assert_eq!(draw(0.28, false).0, 0);
    assert!((1..38).contains(&draw(0.30, true).0));
    assert_eq!(draw(0.32, false).0, 0);
}
