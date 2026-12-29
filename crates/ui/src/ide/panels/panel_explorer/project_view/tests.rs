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
                load = load.or(view.show(ui, language, tree));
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
    let draw = |view: &mut ProjectView, session: &Session, events| {
        let tree = session.tree().unwrap();
        let mut action = None;
        let output = window.run(events, |ui| {
            view.set_root(Some(tree.root().id()));
            action = view.show(ui, Language::English, tree).or(action);
        });
        (output, action)
    };
    let start = draw(&mut view, &session, vec![]).0;
    let pos = find(&start.widgets, "branch").rect.center();
    draw(&mut view, &session, pointer(pos, Some(true)));
    let id = draw(&mut view, &session, pointer(pos, Some(false))).1.unwrap();
    finish(&mut session, Some(id));
    draw(&mut view, &session, press(egui::Key::ArrowRight));
    assert_eq!(view.selected, Some(2));
    for accent in [Accent::Green, Accent::Orange, Accent::Blue] {
        accent.apply(window.context());
        let out = draw(&mut view, &session, vec![]).0;
        let selected = find(&out.widgets, "文件.d.ts").rect;
        let color = Accent::of(window.context());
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
            if let Some(ProjectAction::LoadChildren(id)) = panels.show(ui, Language::English, session.tree()) {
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
    let mut session = open(dir.path());
    let mut view = ProjectView::default();
    let tree = session.tree().unwrap();
    view.set_root(Some(tree.root().id()));
    view.sync(tree);
    let id = view.activate(tree, 1).unwrap();
    finish(&mut session, Some(id));
    let tree = session.tree().unwrap();
    view.sync(tree);
    assert_eq!(view.rows.len(), 10002);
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
    let mut frame = |view: &mut ProjectView, time: f64| {
        let out = window.run_at(time, vec![], |ui| {
            bar.show(ui, Language::English);
            view.panel(ui, Language::English, Some(tree));
        });
        assert!(out.widgets.len() < 60);
        std::hint::black_box(window.context().tessellate(out.shapes, 1.));
    };
    frame(&mut view, 0.);
    let updates = view.updates;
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
            view.show(ui, Language::English, tree);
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
fn project_name_stays_blue_without_an_icon_when_collapsed_and_reopened() {
    let dir = tempfile::tempdir().unwrap();
    let session = open(dir.path());
    let tree = session.tree().unwrap();
    let name = tree.root().name().to_string_lossy();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(240., 320.), 1., 1.);
        window.context().set_theme(theme);
        Accent::Orange.apply(window.context());
        let mut view = ProjectView::default();
        view.set_root(Some(tree.root().id()));
        for expanded in [true, false, true] {
            let out = window.run(vec![], |ui| {
                view.show(ui, Language::English, tree);
            });
            assert_eq!(view.expanded.contains_key(&tree.root().id()), expanded);
            assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(t) if t.galley.text() == name && t.galley.job.sections[0].format.color == Accent::Blue.color(theme)
            )));
            assert!(!out.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default()
            )));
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
    let draw = |view: &mut ProjectView| {
        let out = window.run(vec![], |ui| {
            view.show(ui, Language::English, tree);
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
    assert!(
        closed
            .iter()
            .all(|id| window.context().tex_manager().read().meta(*id).is_none())
    );
}
