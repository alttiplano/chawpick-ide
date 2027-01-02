use super::*;
use crate::test_support::Window;
use eframe::egui::vec2;
use std::time::{Duration, Instant};

fn project() -> (tempfile::TempDir, app_project::Session, GitView) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = app_project::Session::default();
    let (tx, rx) = std::sync::mpsc::channel();
    project.open(&[dir.path().into()], move || tx.send(()).unwrap());
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let root = project.tree().unwrap().root_path();
    let mut view = GitView::default();
    view.replace(Ok(Snapshot {
        repository: app_git::Repository {
            root: root.into(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        head: Some("a".repeat(40)),
        branch: Some("main".into()),
        upstream: None,
        ahead_behind: None,
        operation_pending: false,
        changes: vec![],
    }));
    (dir, project, view)
}

#[test]
#[ignore = "release measurement"]
fn measure_source_control() {
    let (_dir, project, mut view) = project();
    let window = Window::new(vec2(310., 700.), 1., 1.);
    let mut icons = Default::default();
    let mut samples = vec![];
    for i in 0..610 {
        let start = Instant::now();
        let out = window.run_at(i as f64 / 60., vec![], |ui| {
            view.show(ui, Language::English, project.tree(), &mut icons)
        });
        std::hint::black_box(window.context().tessellate(out.shapes, 1.));
        if i >= 10 {
            samples.push(start.elapsed());
        }
    }
    samples.sort();
    eprintln!("panel median {:?} p95 {:?}", samples[299], samples[569]);
    std::thread::sleep(Duration::from_secs(2));
}

fn populate(view: &mut GitView, count: usize) {
    view.graph.expanded = true;
    let commits = (0..count)
        .map(|n| app_git::history::Commit {
            id: format!("{n:040x}"),
            parents: if n + 1 == count {
                vec![]
            } else if n % 10 == 0 && n + 3 < count {
                vec![format!("{:040x}", n + 1), format!("{:040x}", n + 3)]
            } else {
                vec![format!("{:040x}", n + 1)]
            },
            subject: format!("✨ Synthetic change {n} · 测试"),
            author: "Test".into(),
            date: "2026-05-01".into(),
            labels: if n % 10 == 0 {
                vec!["main".into(), "origin/main".into()]
            } else {
                vec![]
            },
        })
        .collect();
    view.graph.append(app_git::history::Page {
        commits,
        more: true,
        restart: true,
    });
}

#[test]
fn graph_paginates_only_at_visible_end_after_resize() {
    let (_dir, project, mut view) = project();
    populate(&mut view, 500);
    let mut window = Window::new(vec2(310., 700.), 1., 1.);
    let mut icons = Default::default();
    for lang in Language::ALL {
        for (size, offset) in [(vec2(310., 700.), 0.), (vec2(180., 320.), 13000.)] {
            window.resize(size, 1., 1.);
            view.graph.offset = Some(offset);
            for _ in 0..2 {
                let out = window.run(vec![], |ui| view.show(ui, lang, project.tree(), &mut icons));
                assert!(out.widgets.len() < 70);
                assert!(out.shapes.len() < 1200);
            }
            assert_eq!(view.graph.next, offset > 0.);
        }
    }
}

#[test]
#[ignore = "release measurement"]
fn measure_source_control_scroll() {
    let (_dir, project, mut view) = project();
    let window = Window::new(vec2(310., 700.), 1., 1.);
    let mut icons = Default::default();
    let start = Instant::now();
    populate(&mut view, 10000);
    eprintln!("synthetic setup {:?}", start.elapsed());
    let mut samples = vec![];
    for i in 0..610 {
        view.graph.offset = Some(i as f32 * 410.);
        let start = Instant::now();
        let out = window.run_at(i as f64 / 60., vec![], |ui| {
            view.show(ui, Language::English, project.tree(), &mut icons)
        });
        assert!(out.widgets.len() < 70);
        std::hint::black_box(window.context().tessellate(out.shapes, 1.));
        if i >= 10 {
            samples.push(start.elapsed());
        }
    }
    samples.sort();
    eprintln!(
        "scroll median {:?} p95 {:?} max {:?}",
        samples[299], samples[569], samples[599]
    );
}

#[test]
fn graph_details_and_refresh_are_explicit_and_pointer_does_not_keep_focus() {
    use crate::test_support::find;
    use app_window::test_support::pointer;
    use eframe::egui::{Theme, pos2};
    for (theme, size) in [(Theme::Light, crate::MIN_SIZE), (Theme::Dark, crate::INITIAL_SIZE)] {
        let window = Window::new(size, 1., 1.);
        window.set_theme(theme);
        let mut view = GitView::default();
        populate(&mut view, 100);
        let lang = Language::English;
        let draw = |view: &mut GitView, events| window.frame(events, |ui| view.graph.show(ui, lang));
        let click = |view: &mut GitView, pos| {
            draw(view, pointer(pos, Some(true)));
            draw(view, pointer(pos, Some(false)));
            draw(view, vec![])
        };
        let widgets = draw(&mut view, vec![]);
        let first = find(&widgets, "✨ Synthetic change 0 · 测试").rect.center();
        draw(&mut view, pointer(first, None));
        assert!(view.graph.detail.is_none() && !view.graph.next);
        let widgets = click(&mut view, first);
        assert_eq!(view.graph.detail.take(), Some(format!("{:040x}", 0)));
        find(&widgets, lang.text(Text::GitGraphCopy));
        let widgets = click(&mut view, pos2(2., 2.));
        assert!(window.context().memory(|m| m.focused().is_none()));
        let menu = find(&widgets, lang.text(Text::GitGraphMenu)).rect.center();
        let widgets = click(&mut view, menu);
        let refresh = find(&widgets, lang.text(Text::RefreshExplorer)).rect.center();
        let widgets = click(&mut view, refresh);
        assert!(view.graph.reload);
        assert!(window.context().memory(|m| m.focused().is_none()));
        let toggle = find(&widgets, lang.text(Text::GitGraph)).rect.center();
        click(&mut view, toggle);
        assert!(!view.graph.visible);
        click(&mut view, toggle);
        assert!(view.graph.visible);
    }
}

#[test]
fn graph_keyboard_opens_details_and_escape_restores_row() {
    use crate::test_support::{find, press};
    use eframe::egui::Key;
    let window = Window::new(vec2(310., 480.), 1., 1.);
    let mut view = GitView::default();
    populate(&mut view, 100);
    let lang = Language::Spanish;
    let mut draw = |events| window.frame(events, |ui| view.graph.show(ui, lang));
    draw(vec![]);
    for _ in 0..3 {
        draw(press(Key::Tab));
        draw(vec![]);
    }
    let row = window.context().memory(|m| m.focused()).unwrap();
    draw(press(Key::Enter));
    let widgets = draw(vec![]);
    find(&widgets, lang.text(Text::GitGraphCopy));
    draw(press(Key::Escape));
    draw(vec![]);
    assert_eq!(window.context().memory(|m| m.focused()), Some(row));
}

#[test]
fn graph_branch_switch_drops_rows_and_keeps_the_original_draft() {
    use eframe::egui::{Event, Id};
    let (_dir, project, mut view) = project();
    let tree = project.tree().unwrap();
    let window = Window::new(vec2(310., 540.), 1., 1.);
    let mut icons = Default::default();
    let draw = |view: &mut GitView, icons: &mut file_icons::Icons, events| {
        window.frame(events, |ui| view.show(ui, Language::English, Some(tree), icons))
    };
    populate(&mut view, 50);
    draw(&mut view, &mut icons, vec![]);
    let data = view.status.as_ref().unwrap().as_ref().unwrap();
    let message = Id::unique((
        "git-message",
        tree.root().id(),
        &data.repository.git_dir,
        &data.branch,
        None::<&String>,
    ));
    window.context().memory_mut(|m| m.request_focus(message));
    draw(&mut view, &mut icons, vec![Event::Text("Draft".into())]);
    assert!(view.composer.has_message());
    for name in ["other", "main"] {
        let data = view.status.as_ref().unwrap().as_ref().unwrap();
        view.replace(Ok(Snapshot {
            repository: data.repository.clone(),
            branch: Some(name.into()),
            head: data.head.clone(),
            changes: vec![],
            upstream: None,
            ahead_behind: None,
            operation_pending: false,
        }));
        let widgets = draw(&mut view, &mut icons, vec![]);
        assert!(!widgets.iter().any(|w| w.text.starts_with("✨ Synthetic")));
        assert_eq!(view.composer.has_message(), name == "main");
        assert!(view.graph.reload);
    }
}

#[test]
fn changes_refresh_only_requests_local_status() {
    use crate::test_support::find;
    use app_window::test_support::pointer;
    let (_dir, project, mut view) = project();
    let window = Window::new(vec2(256., 400.), 1., 1.);
    let mut icons = Default::default();
    let lang = Language::Spanish;
    let mut draw = |events| window.frame(events, |ui| view.show(ui, lang, project.tree(), &mut icons));
    let pos = find(&draw(vec![]), lang.text(Text::RefreshExplorer)).rect.center();
    for down in [true, false] {
        draw(pointer(pos, Some(down)));
    }
    assert!(view.refresh);
    assert!(view.take_action(|_| false).is_none());
}

#[test]
fn index_gestures_do_not_repeat_or_move_the_scrolled_list() {
    use app_window::test_support::pointer;
    use eframe::egui::{Event, Role};

    let (_dir, project, mut view) = project();
    let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
    data.changes = (0..100)
        .map(|i| app_git::Change {
            path: format!("file{i:02}").into(),
            index: '.',
            worktree: 'M',
            conflict: false,
            original: None,
            index_entry: vec![],
        })
        .collect();
    view.replace(Ok(data));
    let window = Window::new(vec2(290., 400.), 1., 1.);
    let mut icons = Default::default();
    let mut draw = |view: &mut GitView, time, events| {
        window
            .run_at(time, events, |ui| {
                view.show(ui, Language::English, project.tree(), &mut icons)
            })
            .widgets
    };
    let row = |widgets: &[crate::test_support::Widget]| crate::test_support::find(widgets, "file04").rect;
    let first = row(&draw(&mut view, 0., vec![]));
    draw(
        &mut view,
        0.01,
        vec![
            Event::PointerMoved(first.center()),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -6.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let scrolled = draw(&mut view, 0.1, vec![]);
    let anchor = row(&scrolled);
    assert!(anchor.top() < first.top());
    let check = scrolled
        .iter()
        .find(|w| w.role == Role::Button && w.rect.y_range().contains(anchor.center().y))
        .unwrap()
        .rect
        .center();
    let down = |pressed| pointer(check, Some(pressed));
    draw(&mut view, 0.2, down(true));
    draw(&mut view, 0.21, down(false));
    assert!(matches!(view.take_action(|_| false), Some(Action::Stage(4))));
    let complete = |view: &mut GitView| {
        let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
        data.changes[4].index = 'M';
        data.changes[4].worktree = '.';
        view.replace(Ok(data));
        view.busy = false;
        view.picker.busy = false;
        view.finish_index(Ok(()));
    };
    view.begin_write(window.context(), &Action::Stage(4));
    assert_eq!(row(&draw(&mut view, 0.22, vec![])), anchor);
    complete(&mut view);
    draw(&mut view, 0.24, down(true));
    draw(&mut view, 0.25, down(false));
    assert!(view.take_action(|_| false).is_none());
    let moved = draw(&mut view, 0.9, vec![]);
    let anchor = row(&moved);
    let check = moved
        .iter()
        .find(|w| w.role == Role::Button && w.rect.y_range().contains(anchor.center().y))
        .unwrap()
        .rect
        .center();
    let down = |pressed| pointer(check, Some(pressed));
    draw(&mut view, 1., down(true));
    draw(&mut view, 1.01, down(false));
    assert!(matches!(view.take_action(|_| false), Some(Action::Unstage(4))));
    view.begin_write(window.context(), &Action::Unstage(4));
    assert_eq!(row(&draw(&mut view, 1.4, vec![])), anchor);
    draw(&mut view, 1.5, down(true));
    draw(&mut view, 1.51, down(false));
    assert!(view.take_action(|_| false).is_none());
    draw(&mut view, 2., down(true));
    complete(&mut view);
    assert_eq!(row(&draw(&mut view, 2.01, down(false))), anchor);
    assert!(view.take_action(|_| false).is_none());
    assert!(window.context().memory(|m| m.focused().is_none()));
}

#[test]
fn first_commit_keeps_changes_at_zero_and_only_shows_staged_when_needed() {
    use crate::test_support::find;
    let (_dir, project, mut view) = project();
    let window = Window::new(vec2(300., 520.), 1., 1.);
    let mut icons = Default::default();
    for (index, worktree, letter) in [('.', '.', None), ('.', '?', Some("U")), ('A', '.', Some("A"))] {
        let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
        data.head = None;
        data.changes = letter
            .into_iter()
            .map(|_| app_git::Change {
                path: "new.rs".into(),
                index,
                worktree,
                conflict: false,
                original: None,
                index_entry: vec![],
            })
            .collect();
        view.replace(Ok(data));
        for lang in Language::ALL {
            let widgets = window.frame(vec![], |ui| view.show(ui, lang, project.tree(), &mut icons));
            find(&widgets, lang.text(Text::GitUnborn));
            let graph = find(&widgets, lang.text(Text::GitGraph)).rect;
            assert!(graph.top() > 475. && graph.bottom() <= 520.);
            assert!(find(&widgets, lang.text(Text::GitCommit)).rect.bottom() < graph.top());
            let changes = find(&widgets, lang.text(Text::GitChanges)).rect;
            let count = if worktree == '?' { "(1)" } else { "(0)" };
            assert!(find(&widgets, count).rect.y_range().contains(changes.center().y));
            assert_eq!(
                widgets.iter().any(|w| w.text == lang.text(Text::GitStagedChanges)),
                index == 'A'
            );
            if let Some(code) = letter {
                find(&widgets, code);
                find(&widgets, "new.rs");
            } else {
                find(&widgets, lang.text(Text::GitClean));
            }
        }
    }
}

#[test]
fn partial_files_have_two_distinct_controls_and_conflicts_have_one_locked_row() {
    use crate::test_support::find;
    use app_window::test_support::pointer;
    let (_dir, project, mut view) = project();
    let window = Window::new(vec2(340., 760.), 1., 1.);
    let mut icons = Default::default();
    let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
    data.changes = [
        ("partial.rs", 'A', 'M'),
        ("conflict.rs", 'U', 'U'),
        ("new.rs", 'R', '.'),
        ("deleted.rs", '.', 'D'),
    ]
    .map(|(name, index, worktree)| app_git::Change {
        path: name.into(),
        index,
        worktree,
        conflict: index == 'U',
        original: (index == 'R').then(|| "old.rs".into()),
        index_entry: vec![],
    })
    .into();
    view.replace(Ok(data));
    let mut draw = |view: &mut GitView, events| {
        window.run(events, |ui| {
            view.show(ui, Language::English, project.tree(), &mut icons)
        })
    };
    let output = draw(&mut view, vec![]);
    let widgets = output.widgets;
    for label in [
        "(2)",
        "(3)",
        "old.rs → new.rs",
        "R",
        "D",
        "!",
        Language::English.text(Text::GitResolve),
    ] {
        find(&widgets, label);
    }
    let painted = |label: &str| {
        output
            .shapes
            .iter()
            .filter(|item| matches!(&item.shape, egui::Shape::Text(text) if text.galley.text() == label))
            .count()
    };
    assert_eq!(painted("conflict.rs"), 1);
    assert_eq!(painted("partial.rs"), 2);
    let name = find(&widgets, "deleted.rs").rect;
    let action = find(&widgets, "Stage deleted.rs").rect;
    assert!(action.left() > name.right() && action.right() < find(&widgets, "D").rect.left());
    let hovered = draw(&mut view, pointer(name.center(), None));
    assert_eq!(find(&hovered.widgets, "deleted.rs").rect, name);
    assert_eq!(
        hovered
            .shapes
            .iter()
            .filter(|item| matches!(&item.shape, egui::Shape::Text(text) if text.galley.text()=="+"))
            .count(),
        painted("+") + 1
    );
    for down in [true, false] {
        draw(&mut view, pointer(name.center(), Some(down)));
    }
    assert!(view.take_action(|_| false).is_none());
    let control = |code| {
        let y = find(&widgets, code).rect.center().y;
        widgets
            .iter()
            .find(|w| w.role == egui::Role::Button && w.rect.y_range().contains(y))
            .unwrap()
            .rect
            .center()
    };
    assert!(control("A").y < find(&widgets, "Changes").rect.top());
    assert!(control("M").y > find(&widgets, "Changes").rect.bottom());
    for code in ["!", "A", "M"] {
        for down in [true, false] {
            draw(
                &mut view,
                pointer(
                    if code == "!" {
                        find(&widgets, code).rect.center()
                    } else {
                        control(code)
                    },
                    Some(down),
                ),
            );
        }
        assert!(view.take_action(|_| false).is_none());
        assert_eq!(view.changes.prompt.take(), (code != "!").then_some(0));
    }
}

#[test]
fn section_actions_cover_folded_changes_and_require_review() {
    use crate::test_support::find;
    use app_window::test_support::pointer;
    let (_dir, project, mut view) = project();
    let window = Window::new(vec2(360., 780.), 1., 1.);
    let mut icons = Default::default();
    let lang = Language::English;
    let mut click = |view: &mut GitView, key: Text| {
        let mut draw =
            |v: &mut GitView, events| window.frame(events, |ui| v.show(ui, lang, project.tree(), &mut icons));
        let widgets = draw(view, vec![]);
        let pos = find(&widgets, lang.text(key)).rect.center();
        for down in [true, false] {
            draw(view, pointer(pos, Some(down)));
        }
    };
    click(&mut view, Text::GitStageAll);
    assert!(view.take_action(|_| false).is_none());
    let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
    data.repository.root.pop();
    data.changes.push(app_git::Change {
        path: "src/新 file".into(),
        index: 'M',
        worktree: 'M',
        conflict: false,
        original: None,
        index_entry: vec![],
    });
    view.replace(Ok(data));
    click(&mut view, Text::GitChanges);
    click(&mut view, Text::GitStageAll);
    assert!(view.take_action(|p| p.ends_with("src/新 file")).is_none());
    assert!(view.batch.as_ref().is_some_and(|w| w.stage && w.disk && w.partial));
    click(&mut view, Text::Cancel);
    assert!(view.batch.is_none() && view.take_action(|_| false).is_none());
    click(&mut view, Text::GitStagedChanges);
    click(&mut view, Text::GitUnstageAll);
    assert!(view.take_action(|_| false).is_none());
    assert!(view.batch.as_ref().is_some_and(|w| !w.stage && !w.disk && w.partial));
    click(&mut view, Text::GitUnstage);
    assert!(matches!(view.take_action(|_| false), Some(Action::UnstageAll)));
    click(&mut view, Text::GitStageAll);
    assert!(view.take_action(|_| true).is_none());
    click(&mut view, Text::GitStage);
    assert!(matches!(view.take_action(|_| true), Some(Action::StageAll)));
    click(&mut view, Text::GitStageAll);
    assert!(view.take_action(|_| false).is_none());
    click(&mut view, Text::GitStage);
    assert!(view.take_action(|_| true).is_none());
    assert!(view.batch.as_ref().is_some_and(|w| w.disk && !w.partial));
    view.hide();
    assert!(view.batch.is_none() && view.take_action(|_| true).is_none());
}

#[test]
fn graph_drag_keeps_height_across_refresh_and_reopen() {
    use crate::test_support::find;
    use app_window::test_support::pointer;
    let (_dir, project, mut view) = project();
    populate(&mut view, 100);
    let window = Window::new(vec2(310., 700.), 1., 1.);
    let mut icons = Default::default();
    let mut draw = |view: &mut GitView, events| {
        let widgets = window.frame(events, |ui| {
            view.show(ui, Language::English, project.tree(), &mut icons)
        });
        find(&widgets, "Graph").rect
    };
    let before = draw(&mut view, vec![]);
    assert!((420. ..460.).contains(&before.top()));
    let start = before.center_top() - vec2(0., 5.);
    let end = start - vec2(0., 80.);
    draw(&mut view, pointer(start, Some(true)));
    draw(&mut view, pointer(end, None));
    draw(&mut view, pointer(end, Some(false)));
    let resized = draw(&mut view, vec![]);
    assert!((before.top() - resized.top() - 80.).abs() < 1.);
    let data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
    view.replace(Ok(data));
    assert_eq!(draw(&mut view, vec![]), resized);
    view.graph.clear();
    assert_eq!(draw(&mut view, vec![]), resized);
    for expanded in [false, true] {
        let toggle = draw(&mut view, vec![]);
        for down in [true, false] {
            draw(&mut view, pointer(toggle.center(), Some(down)));
        }
        assert_eq!(view.graph.visible, expanded);
    }
    assert_eq!(draw(&mut view, vec![]), resized);
}

#[test]
fn long_changes_and_history_scroll_independently_with_a_multiline_draft() {
    use crate::test_support::{Widget, find};
    use app_window::test_support::pointer;
    use egui::Event;
    let (_dir, project, mut view) = project();
    let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
    data.changes = (0..200)
        .map(|i| app_git::Change {
            path: format!("file{i:03}.rs").into(),
            index: if i < 100 { 'M' } else { '.' },
            worktree: if i < 100 { '.' } else { 'M' },
            conflict: false,
            original: None,
            index_entry: vec![],
        })
        .collect();
    view.replace(Ok(data));
    populate(&mut view, 500);
    let mut window = Window::new(vec2(310., 700.), 1., 1.);
    let mut icons = Default::default();
    let mut draw = |window: &Window, events| {
        window.frame(events, |ui| {
            view.show(ui, Language::English, project.tree(), &mut icons)
        })
    };
    let first = draw(&window, vec![]);
    let input = first
        .iter()
        .find(|w| w.role == egui::Role::MultilineTextInput)
        .unwrap()
        .rect
        .center();
    for down in [true, false] {
        draw(&window, pointer(input, Some(down)));
    }
    draw(&window, vec![Event::Text("one\ntwo\nthree\nfour\nfive".into())]);
    let positions = |widgets: &[Widget]| {
        ["file001.rs", "✨ Synthetic change 1 · 测试", "Commit", "Graph"].map(|label| find(widgets, label).rect)
    };
    let initial = positions(&draw(&window, vec![]));
    let mut scroll = |pos| {
        draw(
            &window,
            vec![
                Event::PointerMoved(pos),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -6.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        positions(&draw(&window, vec![]))
    };
    let files = scroll(initial[0].center());
    assert!(files[0].top() < initial[0].top());
    assert_eq!(files[1..], initial[1..]);
    let history = scroll(initial[1].center());
    assert_eq!(history[0], files[0]);
    assert!(history[1].top() < files[1].top());
    assert_eq!(history[2..], initial[2..]);
    for size in [vec2(180., 320.), vec2(380., 600.)] {
        window.resize(size, 1., 1.);
        let widgets = draw(&window, vec![]);
        let graph = find(&widgets, "Graph").rect;
        let commit = find(&widgets, "Commit").rect;
        assert!(commit.bottom() < graph.top() - 6., "{size:?} {commit:?} {graph:?}");
        assert!(graph.bottom() < size.y);
    }
}

#[test]
fn clean_checkout_can_push_without_creating_another_commit() {
    use app_window::test_support::pointer;
    let (_dir, project, mut view) = project();
    let mut icons = Default::default();
    for lang in Language::ALL {
        let window = Window::new(vec2(300., 520.), 1., 1.);
        let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
        data.branch = None;
        view.replace(Ok(data));
        let detached = window.frame(vec![], |ui| view.show(ui, lang, project.tree(), &mut icons));
        crate::test_support::find(&detached, lang.text(Text::GitChooseBranch));
        assert!(!detached.iter().any(|w| w.text == lang.text(Text::GitSend)));
        let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
        data.branch = Some("topic".into());
        view.replace(Ok(data));
        let mut draw = |events| window.frame(events, |ui| view.show(ui, lang, project.tree(), &mut icons));
        let widgets = draw(vec![]);
        assert!(
            !widgets
                .iter()
                .any(|w| w.text == lang.text(Text::GitAddRemote) || w.text == lang.text(Text::GitCommit))
        );
        let pos = crate::test_support::find(&widgets, lang.text(Text::GitPublish))
            .rect
            .center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)));
        }
        let Some(Action::Remote(job)) = view.take_action(|_| false) else {
            panic!("expected active push for {lang:?}")
        };
        assert!(matches!(*job, Job::PushActive));
        assert!(view.take_action(|_| false).is_none());
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
}

#[test]
fn known_upstream_publishes_directly_and_failed_pushes_allow_manual_review() {
    use crate::test_support::find;
    use app_git::remotes::{Failure, Reply};
    use app_window::test_support::pointer;

    let (_dir, project, mut view) = project();
    let mut icons = Default::default();
    let lang = Language::English;
    for (counts, failure, button, inspect) in [
        (None, None, Text::GitPublish, false),
        (None, Some(Failure::Permission), Text::GitRetryPush, false),
        (Some((1, 0)), Some(Failure::Authentication), Text::GitReview, true),
        (Some((1, 0)), Some(Failure::Permission), Text::GitRetryPush, false),
        (Some((1, 0)), None, Text::GitSend, false),
    ] {
        let window = Window::new(vec2(290., 540.), 1., 1.);
        let mut data = Arc::try_unwrap(view.status.take().unwrap().unwrap()).unwrap();
        data.upstream = Some("origin/main".into());
        data.ahead_behind = counts;
        view.replace(Ok(data));
        view.notice = failure.and_then(|why| view.picker.remote.finish_push(Ok(Reply::PushFailed(Some(why)))));
        let mut draw = |events| window.frame(events, |ui| view.show(ui, lang, project.tree(), &mut icons));
        let widgets = draw(vec![]);
        if let Some(why) = failure {
            let message = if why == Failure::Authentication {
                Text::GitAuthFailed
            } else {
                Text::GitPermission
            };
            find(&widgets, lang.text(message));
            find(&widgets, lang.text(Text::GitReview));
            find(&widgets, lang.text(Text::GitRetryPush));
        }
        let pos = find(&widgets, lang.text(button)).rect.center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)));
        }
        let Some(Action::Remote(job)) = view.take_action(|_| false) else {
            panic!("missing action")
        };
        assert!(matches!(
            (inspect, *job),
            (true, Job::InspectPush) | (false, Job::PushActive)
        ));
        assert!(view.take_action(|_| false).is_none());
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
}
