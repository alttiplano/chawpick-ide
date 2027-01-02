use super::*;
use crate::test_support::{Window, find, press};
use app_project::Session;
use app_window::test_support::pointer;
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn keyboard_expansion_and_retry_after_a_missing_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("branch");
    for language in Language::ALL {
        std::fs::create_dir(&folder).unwrap();
        let mut session = Session::default();
        let (wake, ready) = mpsc::channel();
        session.open(&[dir.path().into()], move || wake.send(()).unwrap());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        session.poll();
        std::fs::remove_dir(&folder).unwrap();

        let window = Window::new(vec2(160., 400.), 1., 1.);
        let mut view = ProjectView::default();
        let mut draw = |session: &Session, events| {
            let mut load = None;
            let tree = session.tree().unwrap();
            let widgets = window.frame(events, |ui| {
                view.set_root(Some(tree.root().id()));
                load = load.or(view.show(ui, language, tree, &mut Default::default()));
            });
            (widgets, load)
        };
        draw(&session, vec![]);
        draw(&session, press(egui::Key::Tab));
        draw(&session, press(egui::Key::ArrowDown));
        let id = draw(&session, press(egui::Key::Enter)).1.unwrap();
        let read = |session: &mut Session| {
            let (wake, ready) = mpsc::channel();
            session.load_children(id, move || wake.send(()).unwrap());
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            session.poll();
        };
        read(&mut session);
        let (failed, _) = draw(&session, vec![]);
        find(&failed, language.text(Text::FolderNotFound));
        let retry = find(&failed, language.text(Text::TryAgain)).rect.center();
        std::fs::create_dir(&folder).unwrap();
        draw(&session, pointer(retry, Some(true)));
        assert_eq!(draw(&session, pointer(retry, Some(false))).1, Some(id));
        read(&mut session);
        find(&draw(&session, vec![]).0, language.text(Text::EmptyFolder));
        std::fs::remove_dir(&folder).unwrap();
    }
}

fn open(path: &std::path::Path) -> Session {
    let mut session = Session::default();
    let (wake, ready) = mpsc::channel();
    session.open(&[path.into()], move || wake.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    session.poll();
    session
}

fn finish(session: &mut Session, branch: Option<NodeId>) {
    let (wake, ready) = mpsc::channel();
    let notify = move || wake.send(()).unwrap();
    if let Some(branch) = branch {
        session.load_children(branch, notify);
    } else {
        session.refresh(notify);
    }
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    session.poll();
}

#[test]
fn refresh_preserves_the_rename_draft_and_cursor_on_the_same_path() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("file.rs");
    std::fs::write(&original, []).unwrap();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    view.set_root(Some(tree.root().id()));
    view.sync(tree);
    view.start_edit(tree, 1, app_project::EditKind::Rename);
    let window = Window::new(vec2(300., 400.), 1., 1.);
    let mut draw = |session: &Session, events| {
        let mut action = None;
        let widgets = window.frame(events, |ui| {
            view.set_root(Some(session.tree().unwrap().root().id()));
            let submitted = view.panel(ui, Language::English, session.tree(), &mut Default::default());
            action = action.take().or(submitted);
        });
        (widgets, action)
    };
    draw(&session, vec![]);
    draw(&session, vec![egui::Event::Text("draft".into())]);
    std::fs::write(dir.path().join("another.rs"), []).unwrap();
    finish(&mut session, None);
    find(&draw(&session, vec![]).0, "another.rs");
    draw(&session, vec![egui::Event::Text("2".into())]);
    let (_, action) = draw(&session, press(egui::Key::Enter));
    let Some(ProjectAction::Edit { target, name, .. }) = action else {
        panic!("expected a rename")
    };
    assert_eq!(session.tree().unwrap().path(target).unwrap(), original);
    assert_eq!(name, "draft2.rs");
}

#[test]
fn branch_guides_fade_only_at_the_bottom() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        std::fs::write(dir.path().join(name), []).unwrap();
    }
    let session = open(dir.path());
    let mut view = ProjectView::default();
    view.sync(session.tree().unwrap());
    for (theme, scale) in [
        (egui::Theme::Light, 1.),
        (egui::Theme::Dark, 1.5),
        (egui::Theme::Dark, 2.),
    ] {
        let window = Window::new(vec2(200., 320.), scale, 1.);
        window.set_theme(theme);
        let output = window.run_at(0., vec![], |ui| {
            for index in 1..=3 {
                let (_, rect) = ui.allocate_space(vec2(160., 22.));
                view.branches(ui, rect, index, 26.);
            }
        });
        let tips: Vec<_> = output
            .shapes
            .into_iter()
            .filter_map(|item| {
                let egui::Shape::Path(path) = item.shape else {
                    return None;
                };
                let egui::epaint::ColorMode::UV(color) = path.stroke.color else {
                    return None;
                };
                assert_eq!(path.points[2].y - path.points[1].y, 26. * 0.75);
                Some(
                    path.points
                        .iter()
                        .map(|&p| color(item.clip_rect, p).a())
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let alpha = Palette::of(window.context()).muted.gamma_multiply(0.32).a();
        assert_eq!(tips, [vec![alpha, alpha, 0]]);
    }
}

#[test]
fn inserting_a_batch_preserves_selection_and_refresh_remaps_native_paths() {
    let dir = tempfile::tempdir().unwrap();
    let branch = dir.path().join("branch");
    std::fs::create_dir(&branch).unwrap();
    for file in ["a", "b", "c"] {
        std::fs::write(branch.join(file), []).unwrap();
    }
    let last = dir.path().join("last");
    std::fs::write(&last, []).unwrap();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    view.set_root(Some(tree.root().id()));
    view.sync(tree);
    let id = view.activate(tree, 1).unwrap();
    assert!(view.rows[2].status);
    view.activate(tree, 3);
    let selected = view.rows[3].id;
    finish(&mut session, Some(id));
    let tree = session.tree().unwrap();
    view.sync(tree);
    assert_eq!(view.rows[view.selected.unwrap()].id, selected);
    assert_eq!(view.parent, Some(0));
    assert_eq!(view.updates, 3);
    view.activate(tree, 3);
    std::fs::write(branch.join("0"), []).unwrap();
    finish(&mut session, None);
    let tree = session.tree().unwrap();
    view.sync(tree);
    assert_eq!(view.rows.len(), 7);
    assert_eq!(view.selected, Some(4));
    assert_eq!(view.parent, Some(1));
    assert_eq!(view.selection_path, Some(branch.join("b")));
    view.activate(tree, 1);
    assert_eq!(view.rows.len(), 3);
    assert_eq!(view.selection_path, Some(branch));
    view.activate(tree, 1);
    assert_eq!(view.rows.len(), 7);
    view.collapse_all(tree);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.selected, Some(0));
    view.activate(tree, 0);
    assert_eq!(view.rows.len(), 3);
}

#[test]
fn pointer_and_arrows_follow_the_selected_branch_and_live_accent() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("branch");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("文件.d.ts"), []).unwrap();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let window = Window::new(vec2(220., 400.), 1., 1.);
    window.set_theme(egui::Theme::Dark);
    let draw = |view: &mut ProjectView, session: &Session, events| {
        let tree = session.tree().unwrap();
        let mut action = None;
        let output = window.run(events, |ui| {
            view.set_root(Some(tree.root().id()));
            action = view
                .show(ui, Language::English, tree, &mut Default::default())
                .or(action);
        });
        (output, action)
    };
    let start = draw(&mut view, &session, vec![]).0;
    let pos = find(&start.widgets, "branch").rect.center();
    draw(&mut view, &session, pointer(pos, Some(true)));
    let id = draw(&mut view, &session, pointer(pos, Some(false))).1.unwrap();
    finish(&mut session, Some(id));
    let check_selected = |out: &crate::test_support::Output, name: &str| {
        assert!(out.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::Text(text) if text.galley.text() == name
                && text.galley.job.sections[0].format.color == egui::Color32::from_rgb(245, 240, 235)
        )));
    };
    check_selected(&draw(&mut view, &session, vec![]).0, "branch");
    draw(&mut view, &session, press(egui::Key::ArrowRight));
    assert_eq!(view.selected, Some(2));
    for accent in Accent::ALL {
        accent.apply(window.context());
        let out = draw(&mut view, &session, vec![]).0;
        let selected = find(&out.widgets, "文件.d.ts").rect;
        check_selected(&out, "文件.d.ts");
        let color = Accent::of(window.context());
        let fill = crate::ide::panels::selection_fill(window.context());
        assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(r) if r.rect.contains(selected.center()) && r.fill == fill
        )));
        assert!(out.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Path(p) if p.stroke.color==egui::epaint::ColorMode::Solid(color) && p.points.last().is_some_and(|point|point.y==selected.center().y))));
    }
    draw(&mut view, &session, press(egui::Key::ArrowLeft));
    assert_eq!(view.selected, Some(1));
    draw(&mut view, &session, press(egui::Key::ArrowLeft));
    assert_eq!(view.rows.len(), 2);
    draw(&mut view, &session, press(egui::Key::Space));
    assert_eq!(view.rows.len(), 3);
}

#[test]
fn scrolling_reuses_rows_and_keeps_the_selection_across_panel_changes() {
    use crate::ide::panels::Panels;
    use app_preferences::ExplorerSide;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("branch");
    std::fs::create_dir(&folder).unwrap();
    for n in 0..300 {
        std::fs::write(folder.join(format!("file{n}")), []).unwrap();
    }
    let mut session = open(dir.path());
    let mut panels = Panels::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let draw = |panels: &mut Panels, window: &Window, session: &Session, events| {
        let mut load = None;
        let out = window.frame(events, |ui| {
            if let Some(ProjectAction::LoadChildren(id)) = panels.show(
                ui,
                Language::English,
                app_preferences::Mode::Code,
                session.tree(),
                &mut Default::default(),
                &mut Default::default(),
            ) {
                load = Some(id);
            }
        });
        assert!(out.iter().filter(|w| w.text.starts_with("file")).count() < 40);
        (out, load)
    };
    let start = draw(&mut panels, &window, &session, vec![]).0;
    let pos = find(&start, "branch").rect.center();
    draw(&mut panels, &window, &session, pointer(pos, Some(true)));
    let id = draw(&mut panels, &window, &session, pointer(pos, Some(false)))
        .1
        .unwrap();
    finish(&mut session, Some(id));
    let end = draw(&mut panels, &window, &session, press(egui::Key::End)).0;
    let last = find(&end, "file299");
    assert!(last.rect.bottom() <= window.screen().bottom() + 1.);
    let view = &panels.explorer.project;
    let updates = view.updates;
    let selection = view.selected;
    let offset = view.offset;
    assert!(offset > 0.);
    assert_eq!(selection, Some(301));
    for tab in ["Search", "Source Control", "Files"] {
        let pos = find(&end, tab).rect.center();
        draw(&mut panels, &window, &session, pointer(pos, Some(true)));
        let widgets = draw(&mut panels, &window, &session, pointer(pos, Some(false))).0;
        assert_eq!(widgets.iter().any(|w| w.text == "file299"), tab == "Files");
        assert_eq!(panels.explorer.project.selected, selection);
        assert_eq!(panels.explorer.project.offset, offset);
    }
    panels.visibility.right = false;
    assert!(
        !draw(&mut panels, &window, &session, vec![])
            .0
            .iter()
            .any(|w| w.text.starts_with("file"))
    );
    panels.set_explorer_side(ExplorerSide::Left);
    panels.visibility.left = true;
    panels.sizes.explorer_width = Some(195);
    for scale in [1., 1.5, 2.] {
        window.resize(crate::INITIAL_SIZE * scale, scale, 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            let out = draw(&mut panels, &window, &session, vec![]).0;
            let last = find(&out, "file299");
            assert!(last.rect.right() <= 195.);
            let view = &panels.explorer.project;
            assert_eq!(view.selected, selection);
            assert!((offset - view.offset).abs() < 1.);
            assert_eq!(updates, view.updates);
        }
    }
}

#[test]
#[cfg(not(debug_assertions))]
#[ignore = "30-second optimized scrolling measurement on synthetic files"]
fn measure_explorer_scroll() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("branch");
    std::fs::create_dir(&folder).unwrap();
    for n in 0..10000 {
        std::fs::write(folder.join(format!("module{n}.rs")), []).unwrap();
    }
    let mut git = super::super::GitView::default();
    let root = dir.path().to_owned();
    let data = app_git::Snapshot {
        repository: app_git::Repository {
            root: root.clone(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        head: None,
        branch: Some("main".into()),
        upstream: None,
        ahead_behind: None,
        operation_pending: false,
        changes: (0..10000)
            .map(|n| app_git::Change {
                path: format!("branch/module{n}.rs").into(),
                original: None,
                index_entry: vec![],
                index: '.',
                worktree: '?',
                conflict: false,
            })
            .collect(),
    };
    let start = Instant::now();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    git.replace(Ok(data));
    view.set_root(Some(tree.root().id()));
    view.indicators = git.indicators.clone();
    view.sync(tree);
    let id = view.activate(tree, 1).unwrap();
    finish(&mut session, Some(id));
    let tree = session.tree().unwrap();
    view.sync(tree);
    assert_eq!(view.rows.len(), 10002);
    eprintln!("open {:?}", start.elapsed());
    let mut cached = Vec::new();
    for _ in 0..30 {
        view.activate(tree, 1);
        let start = Instant::now();
        view.activate(tree, 1);
        cached.push(start.elapsed());
    }
    cached.sort();
    view.select(tree, 9990);
    let window = Window::new(vec2(293., 700.), 1., 1.);
    let mut bar = super::super::activity_bar::ActivityBar::default();
    let mut icons = Default::default();
    let mut frame = |view: &mut ProjectView, time: f64| {
        let out = window.run_at(time, vec![], |ui| {
            bar.show(ui, Language::English, [None; 3], 10000);
            view.panel(ui, Language::English, Some(tree), &mut icons);
        });
        assert!(out.widgets.len() < 60);
        std::hint::black_box(window.context().tessellate(out.shapes, 1.));
    };
    frame(&mut view, 0.);
    let updates = view.updates;
    std::thread::sleep(Duration::from_secs(2));
    let mut samples = Vec::new();
    let start = Instant::now();
    for n in 1..=1800 {
        let time = n as f64 / 60.;
        std::thread::sleep(Duration::from_secs_f64(time).saturating_sub(start.elapsed()));
        view.offset = n as f32 * 5. * view.stride;
        let tick = Instant::now();
        frame(&mut view, time);
        samples.push(tick.elapsed());
    }
    assert_eq!(updates, view.updates);
    samples.sort();
    eprintln!(
        "cached median {:?}, p95 {:?}; frame median {:?}, p95 {:?}, max {:?}, over 16.67ms {}",
        cached[14],
        cached[28],
        samples[899],
        samples[1709],
        samples[1799],
        samples.iter().filter(|s| s.as_micros() > 16667).count()
    );
}

#[test]
fn truncated_names_offer_the_full_name_and_native_path() {
    let dir = tempfile::tempdir().unwrap();
    let name = "项目-very-long-synthetic-component-name.test.ts";
    let file = dir.path().join(name);
    std::fs::write(&file, []).unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    let mut view = ProjectView::default();
    view.set_root(Some(tree.root().id()));
    let window = Window::new(vec2(160., 320.), 1., 1.);
    let mut draw = |time, events| {
        window.run_at(time, events, |ui| {
            view.show(ui, Language::English, tree, &mut Default::default());
        })
    };
    let initial = draw(0., vec![]);
    let pos = find(&initial.widgets, name).rect.center();
    draw(0.1, pointer(pos, None));
    draw(0.8, vec![]);
    let tip = draw(1., vec![]);
    for expected in [name, &file.to_string_lossy()] {
        assert!(
            tip.shapes
                .iter()
                .any(|item| matches!(&item.shape,egui::Shape::Text(text) if text.galley.text()==expected))
        );
    }
}

#[test]
fn missing_root_reserves_the_status_and_elides_only_the_struck_name() {
    let dir = tempfile::tempdir().unwrap();
    let name = "example-project-with-a-long-name";
    let root = dir.path().join(name);
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("old.txt"), []).unwrap();
    let mut session = open(&root);
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    view.set_root(Some(tree.root().id()));
    view.sync(tree);
    view.start_edit(tree, 0, app_project::EditKind::NewFile);
    std::fs::remove_dir_all(&root).unwrap();
    finish(&mut session, None);
    assert_eq!(session.status(), app_project::OpenStatus::Idle);
    let tree = session.tree().unwrap();
    assert!(tree.root_missing());
    for (theme, scale) in [(egui::Theme::Light, 1.), (egui::Theme::Dark, 1.5)] {
        let mut window = Window::new(vec2(160., 320.) * scale, scale, 1.);
        window.set_theme(theme);
        let danger = Palette::of(window.context()).danger;
        for language in Language::ALL {
            let status = language.text(Text::ExplorerRootUnavailable);
            for width in [160., 480.] {
                window.resize(vec2(width, 320.) * scale, scale, 1.);
                let out = window.run(press(egui::Key::Enter), |ui| {
                    assert!(view.panel(ui, language, Some(tree), &mut Default::default()).is_none());
                });
                let label = find(&out.widgets, name).rect;
                let state = find(&out.widgets, status).rect;
                assert!(label.right() < state.left() && state.right() <= width);
                assert!((label.center().y - state.center().y).abs() < 1.);
                assert!(
                    !out.widgets
                        .iter()
                        .any(|w| w.text == "old.txt" || w.text == language.text(Text::ExplorerStale))
                );
                let text = |value: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == value => Some(&t.galley),
                            _ => None,
                        })
                        .unwrap()
                };
                assert!(!text(status).elided);
                assert_eq!(text(name).elided, width == 160.);
                let format = &text(name).job.sections[0].format;
                assert_eq!(format.color, danger);
                assert_eq!(format.strikethrough, egui::Stroke::new(1., danger));
            }
        }
    }
    assert!(view.edit.is_none() && view.rows.is_empty());
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("new.txt"), []).unwrap();
    finish(&mut session, None);
    let window = Window::new(vec2(320., 320.), 1., 1.);
    let widgets = window.frame(vec![], |ui| {
        view.panel(ui, Language::Spanish, session.tree(), &mut Default::default());
    });
    find(&widgets, "new.txt");
    assert!(!widgets.iter().any(|w| w.text == "No disponible"));
}

#[test]
fn project_name_follows_the_accent_without_an_icon_when_collapsed_and_reopened() {
    let dir = tempfile::tempdir().unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    let name = tree.root().name().to_string_lossy();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(240., 320.), 1., 1.);
        window.context().set_theme(theme);
        let mut view = ProjectView::default();
        view.set_root(Some(tree.root().id()));
        for expanded in [true, false, true] {
            for accent in Accent::ALL {
                accent.apply(window.context());
                let out = window.run(vec![], |ui| {
                    view.show(ui, Language::English, tree, &mut Default::default());
                });
                assert_eq!(view.expanded.contains_key(&tree.root().id()), expanded);
                let expected = match theme {
                    egui::Theme::Dark => accent.color(theme).lerp_to_gamma(Palette::for_theme(theme).muted, 0.15),
                    egui::Theme::Light => accent.color(theme),
                };
                assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                    egui::Shape::Text(t) if t.galley.text() == name
                        && t.galley.job.sections[0].format.color == expected
                )));
                assert!(!out.shapes.iter().any(|item| matches!(&item.shape,
                    egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default()
                )));
            }
            view.activate(tree, 0);
        }
    }
}

#[test]
fn visible_rows_share_file_textures_and_update_the_folder_on_expansion() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    for name in ["a.rs", "b.rs", "c.svg"] {
        std::fs::write(dir.path().join(name), []).unwrap();
    }
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    let window = Window::new(vec2(240., 320.), 1., 1.);
    let mut view = ProjectView::default();
    view.set_root(Some(tree.root().id()));
    let mut icons = Default::default();
    let mut draw = |view: &mut ProjectView| {
        let out = window.run(vec![], |ui| {
            view.show(ui, Language::English, tree, &mut icons);
        });
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => Some(mesh.texture_id),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let closed = draw(&mut view);
    assert_eq!(closed.len(), 4);
    assert_eq!(closed[1], closed[2]);
    assert_ne!(closed[2], closed[3]);
    assert_eq!(draw(&mut view), closed);
    view.activate(tree, 1);
    let expanded = draw(&mut view);
    assert_ne!(closed[0], expanded[0]);
    assert_eq!(closed[1..], expanded[1..]);
    view.set_root(None);
    drop(icons);
    assert!(
        closed
            .iter()
            .all(|id| window.context().tex_manager().read().meta(*id).is_none())
    );
}

fn right_click(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    let mut events = pointer(pos, Some(pressed));
    if let egui::Event::PointerButton { button, .. } = &mut events[1] {
        *button = egui::PointerButton::Secondary;
    }
    events
}

#[test]
fn context_menu_targets_the_clicked_node_and_protects_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("other.rs");
    std::fs::write(&file, []).unwrap();
    std::fs::create_dir(dir.path().join("branch")).unwrap();
    let project = open(dir.path());
    let tree = project.tree().unwrap();
    let mut view = ProjectView::default();
    view.sync(tree);
    view.select(tree, 1);
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut draw = |events| {
        let mut copied = None;
        let widgets = window.frame(events, |ui| {
            view.panel(ui, Language::English, Some(tree), &mut Default::default());
            ui.ctx().output(|o| {
                for cmd in &o.commands {
                    if let egui::OutputCommand::CopyText(value) = cmd {
                        copied = Some(value.clone());
                    }
                }
            });
        });
        (widgets, copied)
    };
    let widgets = draw(vec![]).0;
    for (name, action, expected) in [
        ("other.rs", "Copy Relative Path", "other.rs"),
        ("other.rs", "Copy Path", file.to_str().unwrap()),
        ("branch", "Copy Relative Path", "branch"),
        (tree.root().name().to_str().unwrap(), "Copy Relative Path", "."),
    ] {
        let pos = find(&widgets, name).rect.left_center() + vec2(32., 0.);
        draw(right_click(pos, true));
        draw(right_click(pos, false));
        let menu = draw(vec![]).0;
        find(&menu, "Open Containing Folder");
        assert_eq!(
            menu.iter()
                .any(|w| w.text == format!("New Folder {}", header::NEW_FOLDER)),
            name != "other.rs"
        );
        assert_eq!(menu.iter().any(|w| w.text.starts_with("Rename")), expected != ".");
        assert_eq!(menu.iter().any(|w| w.text.starts_with("Delete")), expected != ".");
        let button = find(&menu, action).rect.center();
        draw(pointer(button, Some(true)));
        assert_eq!(draw(pointer(button, Some(false))).1.as_deref(), Some(expected));
        draw(vec![]);
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
    assert_eq!(view.selected, Some(1));
}

fn edit_frame(
    window: &Window,
    view: &mut ProjectView,
    session: &mut Session,
    events: Vec<egui::Event>,
) -> crate::test_support::Output {
    let mut action = None;
    let output = window.run(events, |ui| {
        action = view
            .panel(ui, Language::English, session.tree(), &mut Default::default())
            .or(action.take());
    });
    if let Some(ProjectAction::Edit { target, kind, name }) = action {
        let (wake, ready) = mpsc::channel();
        session.edit(target, kind, name, move || wake.send(()).unwrap());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        session.poll();
    } else {
        assert!(action.is_none());
    }
    output
}

#[test]
fn menu_creates_folder_then_file_and_f2_preserves_last_extension() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = open(dir.path());
    let root = session.tree().unwrap().root().name().to_str().unwrap().to_owned();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut view = ProjectView::default();
    let mut draw = |events| edit_frame(&window, &mut view, &mut session, events);
    for (parent, command, name) in [
        (root.as_str(), format!("New Folder {}", header::NEW_FOLDER), "branch"),
        ("branch", format!("New File {}", header::NEW_FILE), "例.test.rs"),
    ] {
        let pos = find(&draw(vec![]).widgets, parent).rect.left_center() + vec2(32., 0.);
        draw(right_click(pos, true));
        draw(right_click(pos, false));
        let button = find(&draw(vec![]).widgets, &command).rect.center();
        draw(pointer(button, Some(true)));
        draw(pointer(button, Some(false)));
        draw(vec![]);
        draw(vec![egui::Event::Text(name.into())]);
        draw(press(egui::Key::Enter));
        find(&draw(vec![]).widgets, name);
    }
    let folder = dir.path().join("branch");
    assert!(folder.join("例.test.rs").is_file());
    draw(press(egui::Key::F2));
    draw(vec![egui::Event::Text("new".into())]);
    draw(press(egui::Key::Enter));
    find(&draw(vec![]).widgets, "new.rs");
    assert!(folder.join("new.rs").is_file());
    assert!(!folder.join("例.test.rs").exists());
    draw(press(egui::Key::F2));
    draw(vec![egui::Event::Text("cancel".into())]);
    draw(press(egui::Key::Escape));
    find(&draw(vec![]).widgets, "new.rs");
    assert!(view.edit.is_none());
    assert!(folder.join("new.rs").is_file());
}

#[test]
fn duplicate_keeps_draft_in_a_separate_row_and_retries_with_live_icon() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("taken.rs"), b"unchanged").unwrap();
    let mut session = open(dir.path());
    let mut window = Window::new(vec2(300., 320.), 1., 1.);
    window.set_theme(egui::Theme::Light);
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    view.sync(tree);
    view.start_edit(tree, 0, app_project::EditKind::NewFile);
    let icon = |out: crate::test_support::Output| {
        let header_bottom = find(&out.widgets, "Explorer actions").rect.bottom();
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh)
                    if mesh.texture_id != egui::TextureId::default() && mesh.calc_bounds().top() > header_bottom =>
                {
                    Some(mesh.texture_id)
                }
                _ => None,
            })
            .unwrap()
    };
    let blank = icon(edit_frame(&window, &mut view, &mut session, vec![]));
    let rs = icon(edit_frame(
        &window,
        &mut view,
        &mut session,
        vec![egui::Event::Text("taken.rs".into())],
    ));
    assert_ne!(blank, rs);
    edit_frame(&window, &mut view, &mut session, press(egui::Key::Enter));
    window.resize(vec2(420., 480.), 1.5, 1.);
    window.set_theme(egui::Theme::Dark);
    let out = edit_frame(&window, &mut view, &mut session, vec![]);
    let msg = find(&out.widgets, Language::English.text(Text::EntryAlreadyExists));
    let names: Vec<_> = out
        .widgets
        .iter()
        .filter(|w| w.text == "taken.rs" && w.role != egui::Role::TextRun)
        .collect();
    assert_eq!(names.len(), 2, "{:?}", out.widgets);
    assert!(names.iter().any(|w| w.rect.bottom() <= msg.rect.top()));
    assert!(names.iter().any(|w| w.rect.top() >= msg.rect.bottom()));
    let svg = icon(edit_frame(
        &window,
        &mut view,
        &mut session,
        vec![egui::Event::Text(".svg".into())],
    ));
    assert_ne!(icon(out), svg);
    edit_frame(&window, &mut view, &mut session, press(egui::Key::Enter));
    let updated = edit_frame(&window, &mut view, &mut session, vec![]);
    find(&updated.widgets, "taken.rs.svg");
    assert!(view.edit.is_none());
    assert_eq!(std::fs::read(dir.path().join("taken.rs")).unwrap(), b"unchanged");
}

#[test]
fn keyboard_menu_restores_tree_focus_and_root_cannot_be_renamed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".env"), []).unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    let mut view = ProjectView::default();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let draw = |view: &mut ProjectView, events| {
        window.frame(events, |ui| {
            view.show(ui, Language::English, tree, &mut Default::default());
        })
    };
    draw(&mut view, vec![]);
    draw(&mut view, press(egui::Key::Tab));
    let focused = || window.context().memory(|m| m.focused());
    let tree_focus = focused().unwrap();
    draw(&mut view, press(egui::Key::F2));
    assert!(view.edit.is_none());
    draw(&mut view, press(egui::Key::ArrowDown));
    let mut menu = press(egui::Key::F10);
    if let egui::Event::Key { modifiers, .. } = &mut menu[0] {
        *modifiers = egui::Modifiers::SHIFT;
    }
    draw(&mut view, menu);
    find(&draw(&mut view, vec![]), "Copy Path");
    assert_ne!(focused(), Some(tree_focus));
    draw(&mut view, press(egui::Key::Escape));
    draw(&mut view, vec![]);
    assert_eq!(focused(), Some(tree_focus));
    draw(&mut view, press(egui::Key::F2));
    draw(&mut view, vec![egui::Event::Text("plain".into())]);
    find(&draw(&mut view, vec![]), "plain");
    draw(&mut view, press(egui::Key::Escape));
    assert_eq!(focused(), Some(tree_focus));
    assert!(view.edit.is_none());
}

#[test]
fn keyboard_transfers_keep_the_destination_open_and_select_the_copy() {
    for cut in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("out")).unwrap();
        std::fs::write(root.join("file"), b"input").unwrap();
        let mut session = open(root);
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut view = ProjectView::default();
        let draw = |view: &mut ProjectView, session: &Session, events| {
            window.frame(events, |ui| {
                view.show(ui, Language::English, session.tree().unwrap(), &mut Default::default());
            })
        };
        draw(&mut view, &session, vec![]);
        draw(&mut view, &session, press(egui::Key::Tab));
        draw(&mut view, &session, press(egui::Key::End));
        draw(
            &mut view,
            &session,
            vec![if cut { egui::Event::Cut } else { egui::Event::Copy }],
        );
        draw(&mut view, &session, press(egui::Key::ArrowUp));
        draw(&mut view, &session, vec![egui::Event::Paste("external".into())]);
        assert!(view.submission.is_none());
        draw(&mut view, &session, vec![egui::Event::Paste("file".into())]);
        let Some(ProjectAction::Transfer(id, op)) = view.submission.take() else {
            panic!()
        };
        let (wake, ready) = mpsc::channel();
        session.transfer(id, op, move || wake.send(()).unwrap());
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        session.poll();
        draw(&mut view, &session, vec![]);
        assert_eq!(view.selection_path, Some(root.join("out/file")));
        assert_eq!(view.clipboard.is_some(), !cut);
        assert_eq!(root.join("file").exists(), !cut);
        assert_eq!(std::fs::read(root.join("out/file")).unwrap(), b"input");
    }
}

#[test]
fn delete_requires_confirmation_and_restores_only_keyboard_focus() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.rs");
    std::fs::write(&file, b"original").unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    let mut view = ProjectView::default();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let draw = |view: &mut ProjectView, events| {
        window.frame(events, |ui| {
            view.show(ui, Language::English, tree, &mut Default::default());
        })
    };
    let focused = || window.context().memory(|m| m.focused());
    draw(&mut view, vec![]);
    draw(&mut view, press(egui::Key::Tab));
    let tree_focus = focused().unwrap();
    draw(&mut view, press(egui::Key::Delete));
    assert!(view.confirmation.is_none());
    draw(&mut view, press(egui::Key::ArrowDown));
    draw(&mut view, press(egui::Key::Delete));
    draw(&mut view, vec![]);
    let modal = draw(&mut view, vec![]);
    find(&modal, "Move “sample.rs” to Trash?");
    assert_ne!(focused(), Some(tree_focus));
    draw(&mut view, press(egui::Key::Escape));
    draw(&mut view, vec![]);
    draw(&mut view, vec![]);
    assert_eq!(focused(), Some(tree_focus));
    assert!(view.submission.is_none() && view.confirmation.is_none());
    for choice in ["Cancel", "Move to Trash"] {
        let row = find(&draw(&mut view, vec![]), "sample.rs").rect.center();
        draw(&mut view, right_click(row, true));
        draw(&mut view, right_click(row, false));
        let menu = draw(&mut view, vec![]);
        let delete = menu
            .iter()
            .find(|w| w.text.starts_with("Delete"))
            .unwrap()
            .rect
            .center();
        draw(&mut view, pointer(delete, Some(true)));
        draw(&mut view, pointer(delete, Some(false)));
        draw(&mut view, vec![]);
        let modal = draw(&mut view, vec![]);
        assert!(focused().is_none());
        let button = find(&modal, choice).rect.center();
        draw(&mut view, pointer(button, Some(true)));
        draw(&mut view, pointer(button, Some(false)));
        draw(&mut view, vec![]);
        assert!(focused().is_none());
        assert!(view.confirmation.is_none());
        assert_eq!(
            matches!(
                view.submission,
                Some(ProjectAction::Transfer(_, app_project::Transfer::Trash))
            ),
            choice == "Move to Trash"
        );
    }
    assert_eq!(std::fs::read(file).unwrap(), b"original");
}

#[test]
fn moving_expanded_folders_remaps_nested_branches_and_rejects_descendants() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    std::fs::write(root.join("a/b/leaf"), []).unwrap();
    std::fs::create_dir(root.join("out")).unwrap();
    let mut session = open(root);
    let mut view = ProjectView::default();
    view.sync(session.tree().unwrap());
    for index in [1, 2] {
        let branch = view.activate(session.tree().unwrap(), index);
        finish(&mut session, branch);
        view.sync(session.tree().unwrap());
    }
    let source = view.rows[1].id;
    let nested = view.rows[2].id;
    let out = view.rows[4].id;
    for target in [nested, out] {
        let (wake, ready) = mpsc::channel();
        session.transfer(source, app_project::Transfer::MoveTo(target), move || {
            wake.send(()).unwrap()
        });
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        session.poll();
        let tree = session.tree().unwrap();
        if target == nested {
            assert!(tree.transfer_result().unwrap().is_err());
        }
        view.sync(tree);
    }
    assert_eq!(view.selection_path, Some(root.join("out/a")));
    assert_eq!(view.expanded.len(), 4);
    assert_eq!(
        session.tree().unwrap().path(view.rows[4].id),
        Some(root.join("out/a/b/leaf"))
    );
}

#[test]
fn trash_dialog_keeps_actions_aligned_below_long_names_after_resize() {
    let dir = tempfile::tempdir().unwrap();
    let name = format!("{}例.rs", "project-".repeat(20));
    std::fs::write(dir.path().join(&name), []).unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    for language in Language::ALL {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut view = ProjectView::default();
        let mut draw = |window: &Window, events| {
            window.frame(events, |ui| {
                view.show(ui, language, tree, &mut Default::default());
            })
        };
        draw(&window, vec![]);
        for key in [egui::Key::Tab, egui::Key::ArrowDown, egui::Key::Delete] {
            draw(&window, press(key));
        }
        for (theme, size, scale) in [
            (egui::Theme::Dark, crate::INITIAL_SIZE, 1.),
            (egui::Theme::Light, crate::MIN_SIZE, 1.5),
        ] {
            window.set_theme(theme);
            window.resize(size * scale, scale, 1.);
            draw(&window, vec![]);
            draw(&window, vec![]);
            let widgets = draw(&window, vec![]);
            let question = language.text_with(Text::ConfirmTrash, &[("name", &name)]);
            let title = find(&widgets, &question).rect;
            let cancel = find(&widgets, language.text(Text::Cancel)).rect;
            let confirm = find(&widgets, language.text(Text::MoveToTrash)).rect;
            assert!(window.screen().contains_rect(title.union(confirm)));
            assert!(title.bottom() + 16. <= cancel.top());
            assert_eq!(cancel.top(), confirm.top());
            assert!(cancel.right() + 8. <= confirm.left());
            assert!(confirm.height() >= app_design::theme::BUTTON_HEIGHT);
        }
    }
}

#[cfg(target_os = "linux")]
mod external;

#[test]
fn new_window_restores_selection_and_fractional_scroll_after_rows_move() {
    use crate::ide::panels::Panels;
    let dir = tempfile::tempdir().unwrap();
    let profile = tempfile::tempdir().unwrap();
    let branch = dir.path().join("branch");
    std::fs::create_dir(&branch).unwrap();
    for i in 0..120 {
        std::fs::write(branch.join(format!("file{i}")), []).unwrap();
    }
    let mut session = Session::default();
    session.start_profile(Some(profile.path().into()));
    let (tx, rx) = mpsc::channel();
    session.open(&[dir.path().into()], move || tx.send(()).unwrap());
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    session.poll();
    let mut panels = Panels::default();
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let draw = |panels: &mut Panels, session: &mut Session, window: &Window, events| {
        let mut load = None;
        let widgets = window.frame(events, |ui| {
            if let Some(ProjectAction::LoadChildren(id)) = panels.show(
                ui,
                Language::English,
                app_preferences::Mode::Code,
                session.tree(),
                &mut Default::default(),
                &mut Default::default(),
            ) {
                load = Some(id);
            }
        });
        panels.explorer.save_state(session);
        (widgets, load)
    };
    let pos = find(&draw(&mut panels, &mut session, &window, vec![]).0, "branch")
        .rect
        .center();
    draw(&mut panels, &mut session, &window, pointer(pos, Some(true)));
    let id = draw(&mut panels, &mut session, &window, pointer(pos, Some(false)))
        .1
        .unwrap();
    finish(&mut session, Some(id));
    draw(&mut panels, &mut session, &window, press(egui::Key::End));
    let view = &mut panels.explorer.project;
    view.offset = 42.25 * view.stride;
    view.state_dirty = true;
    panels.explorer.save_state(&mut session);
    let saved = session.tree().unwrap().explorer_state().clone();
    assert_eq!(saved.selection, Some("branch/file119".into()));
    assert_eq!(saved.anchor, Some("branch/file40".into()));
    assert_eq!(saved.fraction, 0.25);
    drop(session);
    std::fs::write(branch.join("added"), []).unwrap();
    for (size, theme) in [
        (crate::MIN_SIZE, egui::Theme::Dark),
        (crate::INITIAL_SIZE, egui::Theme::Light),
    ] {
        let window = Window::new(size, 1., 1.);
        window.set_theme(theme);
        let mut panels = Panels::default();
        let (tx, rx) = mpsc::channel();
        let mut session = Session::with_notifications(move || {
            let _ = tx.send(());
        });
        session.start_profile(Some(profile.path().into()));
        while session.status() == app_project::OpenStatus::Opening {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            session.poll();
        }
        let widgets = draw(&mut panels, &mut session, &window, vec![]).0;
        find(&widgets, "file40");
        let view = &panels.explorer.project;
        assert_eq!(view.selection_path, Some(branch.join("file119")));
        assert!((view.offset / view.stride - 43.25).abs() < 0.01);
        assert_eq!(session.tree().unwrap().explorer_state(), &saved);
        assert_eq!(session.save_status(), app_project::SessionSave::Saved);
    }
}

#[test]
fn selecting_and_restoring_are_silent_but_click_and_enter_activate_native_paths() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("字符.rs");
    std::fs::write(&path, "x").unwrap();
    let mut session = open(dir.path());
    let tree = session.tree().unwrap();
    let mut view = ProjectView::default();
    view.set_root(Some(tree.root().id()));
    let window = Window::new(vec2(300., 400.), 1., 1.);
    let draw = |view: &mut ProjectView, session: &Session, events| {
        let mut action = None;
        let widgets = window.frame(events, |ui| {
            let submitted = view.panel(ui, Language::English, session.tree(), &mut Default::default());
            if let Some(ProjectAction::OpenFile(file, mode)) = submitted {
                assert!(action.is_none());
                action = Some((file.path().to_owned(), mode));
            }
        });
        (widgets, action)
    };
    let (widgets, action) = draw(&mut view, &session, vec![]);
    assert!(action.is_none());
    let pos = find(&widgets, "字符.rs").rect.center();
    draw(&mut view, &session, pointer(pos, Some(true)));
    assert_eq!(
        draw(&mut view, &session, pointer(pos, Some(false))).1.as_ref(),
        Some(&(path.clone(), crate::ide::OpenMode::Preview))
    );
    for key in [egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::ArrowRight] {
        assert!(draw(&mut view, &session, press(key)).1.is_none());
    }
    assert_eq!(
        draw(&mut view, &session, press(egui::Key::Enter)).1.as_ref(),
        Some(&(path.clone(), crate::ide::OpenMode::Pin))
    );
    let root = tree.root().id();
    let saved = view.take_state(tree).unwrap();
    session.save_explorer(root, saved);
    let mut restored = ProjectView::default();
    restored.set_root(Some(root));
    assert!(draw(&mut restored, &session, vec![]).1.is_none());
    assert_eq!(restored.selection_path.as_ref(), Some(&path));
}

#[test]
fn reveal_loads_each_missing_ancestor_on_either_side_without_opening_the_file() {
    use crate::ide::panels::Panels;
    use app_preferences::ExplorerSide;
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("src").join("项目");
    std::fs::create_dir_all(&parent).unwrap();
    let file = parent.join("mod.rs");
    std::fs::write(&file, "").unwrap();
    for side in [ExplorerSide::Left, ExplorerSide::Right] {
        let mut project = open(dir.path());
        let mut panels = Panels::default();
        panels.set_explorer_side(side);
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut icons = Default::default();
        let mut draw = |panels: &mut Panels, project: &Session| {
            let mut load = None;
            let widgets = window.frame(vec![], |ui| {
                match panels.show(
                    ui,
                    Language::English,
                    app_preferences::Mode::Code,
                    project.tree(),
                    &mut icons,
                    &mut Default::default(),
                ) {
                    Some(ProjectAction::LoadChildren(id)) => load = Some(id),
                    None => {}
                    _ => panic!("revealing a path must only load directories"),
                }
            });
            (widgets, load)
        };
        draw(&mut panels, &project);
        panels.visibility.left = false;
        panels.visibility.right = false;
        panels.explorer.project.collapse_all(project.tree().unwrap());
        panels.explorer.activity_bar.active = super::super::View::SourceControl;
        panels.reveal(file.clone());
        for path in [dir.path().join("src"), parent.clone()] {
            let request = draw(&mut panels, &project).1.unwrap();
            assert_eq!(project.tree().unwrap().path(request).unwrap(), path);
            finish(&mut project, Some(request));
        }
        let (widgets, load) = draw(&mut panels, &project);
        assert!(load.is_none());
        assert_eq!(panels.explorer.project.selection_path.as_ref(), Some(&file));
        assert_eq!(
            find(&widgets, "mod.rs").rect.center().x < window.screen().center().x,
            side == ExplorerSide::Left
        );
        panels.reveal(parent.clone());
        assert!(draw(&mut panels, &project).1.is_none());
        assert_eq!(panels.explorer.project.selection_path.as_ref(), Some(&parent));
    }
}

#[test]
fn header_creates_in_selected_folder_and_beside_selected_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let mut window = Window::new(vec2(160., 380.), 1., 1.);
    for (theme, width, label, shortcut, name) in [
        (egui::Theme::Light, 160., "New Folder", header::NEW_FOLDER, "src"),
        (egui::Theme::Dark, 293., "New File", header::NEW_FILE, "one.rs"),
        (egui::Theme::Light, 460., "New Folder", header::NEW_FOLDER, "子目录"),
    ] {
        window.set_theme(theme);
        window.resize(vec2(width, 380.), 1., 1.);
        let mut draw = |events| edit_frame(&window, &mut view, &mut session, events);
        let out = draw(vec![]);
        let button = find(&out.widgets, &format!("{label} ({shortcut})")).rect;
        assert!(window.screen().contains_rect(button));
        let actions = find(&out.widgets, "Explorer actions").rect;
        assert!(button.right() <= actions.left());
        let hover = draw(pointer(actions.center(), None));
        assert_eq!(hover.cursor, egui::CursorIcon::PointingHand);
        let background =
            |out: &crate::test_support::Output| {
                out.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Rect(r) if r.rect.center() == actions.center() && r.fill != egui::Color32::TRANSPARENT
            ))
            };
        assert!(!background(&out) && background(&hover));
        draw(pointer(button.center(), Some(true)));
        draw(pointer(button.center(), Some(false)));
        let opened = draw(vec![]);
        assert!(
            window.context().text_edit_focused(),
            "{label} {name}: {:?}",
            opened.widgets
        );
        let typed = draw(vec![egui::Event::Text(name.into())]);
        let text = typed
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t),
                _ => None,
            })
            .unwrap();
        let field = typed
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Rect(r) if r.stroke.width == 1. && r.rect.contains(text.pos) => Some(r.rect),
                _ => None,
            })
            .unwrap();
        let start = text.pos.x;
        let middle = text.pos.y + text.galley.size().y / 2.;
        assert!((start - field.left() - 6.).abs() <= 1., "{start} {field:?}");
        assert!((middle - field.center().y).abs() <= 1., "{middle} {field:?}");
        assert!(opened.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::LineSegment { points, .. }
            if (points[0].x - start).abs() <= 1. && (points[0].y.midpoint(points[1].y) - middle).abs() <= 1.
        )));
        draw(press(egui::Key::Enter));
        find(&draw(vec![]).widgets, name);
        assert!(view.edit.is_none());
    }
    assert!(dir.path().join("src/one.rs").is_file());
    assert!(dir.path().join("src/子目录").is_dir());
}

#[test]
fn header_keyboard_activation_opens_a_draft_without_submitting_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let window = Window::new(vec2(293., 400.), 1., 1.);
    let mut draw = |events| edit_frame(&window, &mut view, &mut session, events);
    draw(vec![]);
    draw(press(egui::Key::Tab));
    draw(press(egui::Key::Enter));
    draw(vec![]);
    assert!(window.context().text_edit_focused());
    draw(vec![egui::Event::Text("draft".into())]);
    draw(press(egui::Key::Escape));
    assert!(view.edit.is_none());
    assert!(session.tree().unwrap().edit_result().is_none());
    assert!(!dir.path().join("draft").exists());
}

#[test]
fn background_menu_only_creates_at_the_root_even_with_a_folder_selected() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let mut window = Window::new(vec2(293., 400.), 1., 1.);
    for (theme, width, command, name) in [
        (
            egui::Theme::Light,
            293.,
            format!("New Folder {}", header::NEW_FOLDER),
            "src",
        ),
        (
            egui::Theme::Dark,
            240.,
            format!("New File {}", header::NEW_FILE),
            "example.rs",
        ),
    ] {
        window.set_theme(theme);
        window.resize(vec2(width, 400.), 1., 1.);
        let mut draw = |events| edit_frame(&window, &mut view, &mut session, events);
        draw(vec![]);
        let blank = window.screen().right_bottom() - vec2(24., 32.);
        draw(right_click(blank, true));
        draw(right_click(blank, false));
        let menu = draw(vec![]).widgets;
        for key in [
            Text::OpenContainingFolder,
            Text::ExplorerPaste,
            Text::CopyPath,
            Text::CopyRelativePath,
            Text::ExplorerDelete,
        ] {
            assert!(!menu.iter().any(|w| w.text.starts_with(Language::English.text(key))));
        }
        let item = find(&menu, &command).rect;
        assert!(window.screen().contains_rect(item));
        draw(pointer(item.center(), Some(true)));
        draw(pointer(item.center(), Some(false)));
        draw(vec![]);
        assert!(window.context().text_edit_focused());
        draw(vec![egui::Event::Text(name.into())]);
        draw(press(egui::Key::Enter));
        find(&draw(vec![]).widgets, name);
        assert_eq!(view.selection_path, Some(dir.path().join(name)));
    }
    assert!(dir.path().join("src").is_dir());
    assert!(dir.path().join("example.rs").is_file());
}

#[test]
fn dismissing_the_background_menu_preserves_selection_without_focusing_the_tree() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("selected")).unwrap();
    let project = open(dir.path());
    let tree = project.tree().unwrap();
    let mut view = ProjectView::default();
    view.sync(tree);
    view.select(tree, 1);
    for lang in Language::ALL {
        let window = Window::new(vec2(320., 420.), 1., 1.);
        let mut draw = |events| {
            window.frame(events, |ui| {
                assert!(view.panel(ui, lang, Some(tree), &mut Default::default()).is_none());
            })
        };
        let blank = window.screen().center();
        let outside = window.screen().left_bottom() + vec2(15., -15.);
        draw(vec![]);
        for keyboard in [true, false] {
            draw(right_click(blank, true));
            draw(right_click(blank, false));
            let widgets = draw(vec![]);
            for (key, shortcut) in [(Text::NewFile, header::NEW_FILE), (Text::NewFolder, header::NEW_FOLDER)] {
                find(&widgets, &format!("{} {shortcut}", lang.text(key)));
            }
            if keyboard {
                draw(press(egui::Key::Escape));
            } else {
                draw(pointer(outside, Some(true)));
                draw(pointer(outside, Some(false)));
            }
            draw(vec![]);
            assert!(!egui::Popup::is_any_open(window.context()));
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
        assert!(view.edit.is_none());
        assert_eq!(view.selected, Some(1));
    }
}

#[test]
fn ignored_names_use_muted_text_in_both_themes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("node_modules")).unwrap();
    std::fs::write(dir.path().join(".gitignore"), "node_modules/\n").unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let window = Window::new(vec2(300., 380.), 1., 1.);
        window.set_theme(theme);
        let mut view = ProjectView::default();
        view.set_root(Some(tree.root().id()));
        let output = window.run(vec![], |ui| {
            view.show(ui, Language::English, tree, &mut Default::default());
        });
        let palette = Palette::of(window.context());
        let (ignored, normal) = match theme {
            egui::Theme::Dark => (egui::Color32::from_gray(128), egui::Color32::from_rgb(246, 245, 243)),
            egui::Theme::Light => (palette.muted, palette.foreground),
        };
        for (name, color) in [("node_modules", ignored), (".gitignore", normal)] {
            find(&output.widgets, name);
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(text) if text.galley.text() == name && text.galley.job.sections[0].format.color == color
            )));
        }
    }
}

#[test]
fn git_metadata_is_hidden_across_expansion_keyboard_navigation_and_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join(".git")).unwrap();
    std::fs::create_dir(root.join(".github")).unwrap();
    std::fs::write(root.join(".github/.git"), []).unwrap();
    std::fs::write(root.join(".gitignore"), []).unwrap();
    std::fs::write(root.join(".env"), []).unwrap();
    let mut session = open(root);
    let window = Window::new(vec2(260., 400.), 1., 1.);
    let mut view = ProjectView::default();
    let draw = |view: &mut ProjectView, session: &Session, events| {
        let tree = session.tree().unwrap();
        let mut load = None;
        let widgets = window.frame(events, |ui| {
            view.set_root(Some(tree.root().id()));
            load = load.or(view.show(ui, Language::English, tree, &mut Default::default()));
        });
        assert!(!widgets.iter().any(|w| w.text == ".git"));
        (widgets, load)
    };
    let (widgets, _) = draw(&mut view, &session, vec![]);
    for name in [".github", ".gitignore", ".env"] {
        find(&widgets, name);
    }
    draw(&mut view, &session, press(egui::Key::Tab));
    draw(&mut view, &session, press(egui::Key::ArrowDown));
    let (_, load) = draw(&mut view, &session, press(egui::Key::ArrowRight));
    let id = load.unwrap();
    assert_eq!(session.tree().unwrap().node(id).unwrap().name(), ".github");
    finish(&mut session, Some(id));
    let (widgets, _) = draw(&mut view, &session, vec![]);
    find(&widgets, Language::English.text(Text::EmptyFolder));
    draw(&mut view, &session, press(egui::Key::ArrowRight));
    assert_eq!(view.selected, Some(1));
    finish(&mut session, None);
    let (widgets, _) = draw(&mut view, &session, vec![]);
    find(&widgets, ".github");
    assert!(root.join(".git").is_dir() && root.join(".github/.git").is_file());
}

#[test]
fn git_status_contrast_covers_hover_and_every_selection_accent() {
    use crate::test_support::contrast;
    use app_design::theme::GitColor;

    let window = Window::new(vec2(260., 400.), 1., 1.);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        window.set_theme(theme);
        let palette = Palette::for_theme(theme);
        let bg = palette.background;
        for role in [
            GitColor::Added,
            GitColor::Modified,
            GitColor::Renamed,
            GitColor::Deleted,
        ] {
            let normal = role.color(theme, false);
            assert!(contrast(normal, bg) >= 4.5);
            assert!(contrast(normal, bg.blend(palette.control_hover)) >= 4.5);
            for accent in Accent::ALL {
                accent.apply(window.context());
                let selection = bg.blend(crate::ide::panels::selection_fill(window.context()));
                let ink = role.color(theme, true);
                assert!(
                    contrast(ink, selection) >= 4.5,
                    "{theme:?} {accent:?} {ink:?} on {selection:?}"
                );
            }
        }
    }
}

#[test]
fn file_indicators_follow_visible_rows_and_clear_when_git_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("folded")).unwrap();
    std::fs::write(dir.path().join("a.rs"), []).unwrap();
    std::fs::write(dir.path().join("clean"), []).unwrap();
    std::fs::write(dir.path().join("folded/other"), []).unwrap();
    let mut session = open(dir.path());
    let folded = session.tree().unwrap().find_path(&dir.path().join("folded")).unwrap();
    finish(&mut session, Some(folded));
    let tree = session.tree().unwrap();
    let root = tree.root_path();
    let window = Window::new(vec2(260., 400.), 1., 1.);
    let mut explorer = super::super::Explorer::default();
    explorer.select(super::super::View::Files);
    let draw = |ex: &mut super::super::Explorer| {
        window.run(vec![], |ui| {
            ex.show(ui, Language::English, Some(tree), &mut Default::default());
        })
    };
    explorer.git.replace(Ok(app_git::Snapshot {
        repository: app_git::Repository {
            root: root.into(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        head: None,
        branch: None,
        upstream: None,
        ahead_behind: None,
        operation_pending: false,
        changes: [("a.rs", 'A', 'M'), ("folded/other", '.', '?')]
            .map(|(path, index, worktree)| app_git::Change {
                path: path.into(),
                index,
                worktree,
                original: None,
                index_entry: vec![],
                conflict: false,
            })
            .into(),
    }));
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        window.set_theme(theme);
        for expanded in [false, true] {
            let output = draw(&mut explorer);
            let widgets = &output.widgets;
            find(widgets, "clean");
            find(widgets, "a.rs · Index: A · Working tree: M");
            let folder = find(widgets, "folded · Changes").rect;
            find(widgets, &tree.root().name().to_string_lossy());
            assert_eq!(widgets.iter().any(|w| w.text == "other · Untracked"), expanded);
            let dot = app_design::theme::GitColor::Added
                .color(theme, false)
                .gamma_multiply(0.55);
            let dots = output.shapes.iter().filter(|shape| {
                matches!(&shape.shape,
                    egui::Shape::Circle(c) if c.radius == 3. && c.fill == dot && folder.contains(c.center)
                )
            });
            assert_eq!(dots.count(), 1);
            assert!(explorer.git.files && !explorer.git.visible);
            explorer.project.toggle(tree, 1);
        }
    }
    explorer.git.replace(Err(app_git::Error::NoRepository));
    let widgets = draw(&mut explorer).widgets;
    find(&widgets, "folded");
    find(&widgets, "a.rs");
}
