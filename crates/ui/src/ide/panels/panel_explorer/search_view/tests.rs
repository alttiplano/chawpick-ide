use super::*;
use crate::{
    ide::{panels::Panels, tests::active_project},
    test_support::{Window, find, press},
};
use app_preferences::{ExplorerSide, ExplorerTab, Mode};
use app_window::test_support::pointer;
use egui::{Event, Key, Theme};

pub(super) fn group(path: &str, count: usize, version: Version) -> FileHits<Version> {
    let prefix = "中😀".repeat(5);
    FileHits {
        path: path.into(),
        version,
        hits: (1..=count)
            .map(|line| app_search::Hit {
                line,
                range: 0..3,
                preview: format!("{prefix}hit{}", "xyz".repeat(40)),
                highlight: prefix.len()..prefix.len() + 3,
            })
            .collect(),
    }
}

#[test]
fn groups_survive_resize_and_only_visible_hits_are_drawn() {
    let (_dir, project) = active_project();
    let tree = project.tree().unwrap();
    std::fs::write(tree.root_path().join("fixture"), "hit").unwrap();
    let version = Version::Disk(tree.files().read("fixture".as_ref(), 100, || false).unwrap().version);
    let mut panels = Panels::default();
    panels.select_explorer(ExplorerTab::Search);
    let view = &mut panels.explorer.search;
    view.text = "hit".into();
    view.append(vec![group("a/main.rs", 1, version)]);
    view.append(vec![group("a/main.rs", 1, version), group("b/main.rs", 9998, version)]);
    assert_eq!((view.total, view.files.len()), (10000, 2));
    view.status = SearchStatus::Done(Outcome::Complete { skipped: 0 });
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut icons = Icons::default();
    for language in Language::ALL {
        for (index, accent) in Accent::ALL.into_iter().enumerate() {
            let (side, theme, scale, size, width) = if index % 2 == 0 {
                (ExplorerSide::Right, Theme::Dark, 1., crate::MIN_SIZE, 160)
            } else {
                (ExplorerSide::Left, Theme::Light, 2., crate::INITIAL_SIZE, 294)
            };
            panels.set_explorer_side(side);
            panels.sizes.explorer_width = Some(width);
            window.resize(size * scale, scale, 1.);
            window.set_theme(theme);
            accent.apply(window.context());
            let widgets = window.frame(vec![], |ui| {
                panels.show(
                    ui,
                    language,
                    Mode::Code,
                    Some(tree),
                    &mut icons,
                    &mut Default::default(),
                );
            });
            let summary = language.text_with(Text::SearchCount, &[("hits", "10000"), ("files", "2")]);
            let label = find(&widgets, &summary);
            let first = find(&widgets, "a/main.rs");
            let second = find(&widgets, "b/main.rs");
            assert!(label.rect.bottom() <= first.rect.top() && first.rect.bottom() < second.rect.top());
            assert!((1..50).contains(&panels.explorer.search.list.drawn));
        }
    }
}

#[test]
fn shortcut_focus_text_options_and_pointer_dismissal() {
    let (_dir, project) = active_project();
    let mut explorer = super::super::Explorer::default();
    let window = Window::new(vec2(160., 400.), 1., 1.);
    let mut controls = app_preferences::Controls::default();
    controls.set_shortcut(
        app_preferences::Binding::Explorer(ExplorerTab::Search),
        app_settings::shortcut(Key::J, None, egui::Modifiers::ALT),
    );
    let draw = |explorer: &mut super::super::Explorer, events| {
        window.frame(events, |ui| {
            if let Some(triggered) = crate::ide::shortcuts::pressed(ui.ctx(), &controls, false)
                && let app_preferences::Binding::Explorer(tab) = triggered.binding
            {
                explorer.select(tab);
            }
            explorer.show(ui, Language::English, project.tree(), &mut Icons::default());
        })
    };
    draw(&mut explorer, crate::ide::tests::alt_press(Key::J));
    assert!(window.context().text_edit_focused());
    let widgets = draw(&mut explorer, vec![Event::Text("cache".into())]);
    assert_eq!(explorer.search.text, "cache");
    let button = find(&widgets, Language::English.text(Text::SearchWord)).rect;
    draw(&mut explorer, pointer(button.center(), Some(true)));
    draw(&mut explorer, pointer(button.center(), Some(false)));
    assert!(explorer.search.options.whole_word);
    assert!(window.context().memory(|m| m.focused().is_none()));
    for _ in 0..8 {
        draw(&mut explorer, press(Key::Tab));
        if window.context().text_edit_focused() {
            break;
        }
    }
    assert!(window.context().text_edit_focused());
}

#[test]
fn todo_header_drag_retry_and_navigation_preserve_search() {
    let (_dir, project) = active_project();
    let tree = project.tree().unwrap();
    std::fs::write(tree.root_path().join("a.rs"), "// TODO").unwrap();
    let version = Version::Disk(tree.files().read("a.rs".as_ref(), 100, || false).unwrap().version);
    let window = Window::new(vec2(294., 480.), 1., 1.);
    let lang = Language::English;
    let mut search = Search {
        text: "hit".into(),
        ..Default::default()
    };
    search.append(vec![group("a.rs", 500, version)]);
    search.status = SearchStatus::Done(Outcome::Complete { skipped: 0 });
    let draw = |search: &mut Search, events, focus| {
        let mut action = None;
        let widgets = window.frame(events, |ui| {
            if focus {
                ui.memory_mut(|m| m.request_focus(ui.scope_id().with("todo")));
            }
            action = search.show(ui, lang, Some(tree), &mut Icons::default());
        });
        (widgets, action)
    };
    let click = |s: &mut Search, pos| {
        draw(s, pointer(pos, Some(true)), false);
        draw(s, pointer(pos, Some(false)), false).1
    };
    let header = |s: &mut Search| find(&draw(s, vec![], false).0, lang.text(Text::TodoTitle)).rect;
    let folded = header(&mut search);
    assert!(!search.todo.open);
    click(&mut search, folded.center());
    let expanded = header(&mut search);
    assert!(expanded.top() < folded.top());
    let grip = expanded.center_top() - vec2(0., 3.);
    draw(&mut search, pointer(grip, Some(true)), false);
    let end = grip - vec2(0., 70.);
    draw(&mut search, pointer(end, None), false);
    draw(&mut search, pointer(end, Some(false)), false);
    assert!(header(&mut search).top() < expanded.top());
    search.todo.status = SearchStatus::Failed;
    let widgets = draw(&mut search, vec![], false).0;
    find(&widgets, lang.text(Text::TodoError));
    click(&mut search, find(&widgets, lang.text(Text::TodoRefresh)).rect.center());
    assert!(search.todo.refresh && search.todo.open);
    search.todo.status = SearchStatus::Done(Outcome::Complete { skipped: 0 });
    find(&draw(&mut search, vec![], false).0, lang.text(Text::TodoEmpty));
    search.todo.items.push(std::sync::Arc::new(app_search::Task {
        path: std::path::Path::new("a.rs").into(),
        version,
        line: 1,
        range: 3..7,
        description: "Review".into(),
    }));
    let row = find(&draw(&mut search, vec![], false).0, "Review  a.rs:1").rect;
    assert!(
        matches!(click(&mut search, row.center()), Some(crate::ide::ProjectAction::OpenMatch(target, crate::ide::OpenMode::Preview)) if target.range == (3..7))
    );
    draw(&mut search, vec![], true);
    draw(&mut search, press(Key::Enter), false);
    assert!(!search.todo.open);
    draw(&mut search, vec![], true);
    draw(&mut search, press(Key::Space), false);
    assert!(search.todo.open);
    assert_eq!((search.text.as_str(), search.total), ("hit", 500));
}

#[test]
fn todo_only_requests_animation_while_open_busy_and_motion_is_enabled() {
    use std::time::Duration;
    let (_dir, project) = active_project();
    let window = Window::new(vec2(160., 400.), 1., 1.);
    let mut view = Search::default();
    for (open, busy, motion, quiet) in [
        (true, true, true, false),
        (true, true, true, true),
        (true, true, false, false),
        (true, false, true, false),
        (false, true, true, false),
    ] {
        view.todo.quiet = quiet.then_some(SearchStatus::Done(Outcome::Complete { skipped: 0 }));
        view.todo.open = open;
        view.todo.animate = motion;
        view.todo.status = if busy {
            SearchStatus::Pending
        } else {
            SearchStatus::Done(Outcome::Complete { skipped: 0 })
        };
        let mut delay = Duration::ZERO;
        for step in 0..5 {
            delay = window
                .run_at(step as f64, vec![], |ui| {
                    view.show(ui, Language::English, project.tree(), &mut Icons::default());
                })
                .repaint_delay;
        }
        if open && busy && motion && !quiet {
            assert!(delay <= Duration::from_millis(33));
        } else {
            assert_eq!(delay, Duration::MAX);
        }
    }
}

#[test]
fn scrolling_either_list_leaves_the_other_in_place() {
    let (_dir, project) = active_project();
    let tree = project.tree().unwrap();
    std::fs::write(tree.root_path().join("a.rs"), "// TODO").unwrap();
    let version = Version::Disk(tree.files().read("a.rs".as_ref(), 100, || false).unwrap().version);
    let window = Window::new(vec2(294., 480.), 1., 1.);
    let mut search = Search {
        text: "hit".into(),
        ..Default::default()
    };
    search.append(vec![group("a.rs", 100, version)]);
    search.todo.open = true;
    for line in 1..=100 {
        search.todo.items.push(std::sync::Arc::new(app_search::Task {
            path: std::path::Path::new("a.rs").into(),
            version,
            line,
            range: line * 10..line * 10 + 4,
            description: "Review".into(),
        }));
    }
    let mut draw = |events| {
        let widgets = window.frame(events, |ui| {
            search.show(ui, Language::English, Some(tree), &mut Icons::default());
        });
        (find(&widgets, "a.rs").rect, find(&widgets, "Review  a.rs:1").rect)
    };
    let scroll = |pos| {
        vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -6.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    let (upper, lower) = draw(vec![]);
    draw(scroll(upper.center()));
    let (moved, still) = draw(vec![]);
    assert!(moved.top() < upper.top());
    assert_eq!(still.top(), lower.top());
    draw(scroll(lower.center()));
    let (still, moved_again) = draw(vec![]);
    assert_eq!(still.top(), moved.top());
    assert!(moved_again.top() < lower.top());
}

#[test]
fn todo_dividers_share_the_same_fade_and_color() {
    let (_dir, project) = active_project();
    let mut search = Search::default();
    for (theme, width, scale) in [(Theme::Light, 160., 1.), (Theme::Dark, 294., 2.)] {
        let window = Window::new(vec2(width, 400.) * scale, scale, 1.);
        window.set_theme(theme);
        for open in [false, true] {
            search.todo.open = open;
            let mut top = 0.;
            let output = window.run_at(0., vec![], |ui| {
                top = search.todo.bounds(ui, ui.available_rect_before_wrap()).top();
                search.show(ui, Language::English, project.tree(), &mut Icons::default());
            });
            let mut lines = Vec::new();
            for item in &output.shapes {
                let egui::Shape::Path(path) = &item.shape else { continue };
                let egui::epaint::ColorMode::UV(sample) = &path.stroke.color else {
                    continue;
                };
                let [left, a, b, right] = path.points.as_slice() else {
                    continue;
                };
                if left.y < top {
                    continue;
                }
                let color = sample(item.clip_rect, *a);
                assert!(color.a() > 0);
                assert_eq!(color, sample(item.clip_rect, *b));
                assert_eq!(sample(item.clip_rect, *left).a(), 0);
                assert_eq!(sample(item.clip_rect, *right).a(), 0);
                lines.push((left.y, color));
            }
            assert_eq!(lines.len(), if open { 2 } else { 1 });
            assert!((lines[0].0 - top - 1.).abs() <= 0.5);
            if open {
                assert!(lines[1].0 > lines[0].0);
                assert_eq!(lines[0].1, lines[1].1);
            }
        }
    }
}

impl Search {
    pub(crate) fn benchmark_panel(tree: &app_project::Tree) -> impl FnMut(&mut Self, Vec<Event>) -> usize {
        let window = Window::new(vec2(294., 480.), 1., 1.);
        let mut icons = Icons::default();
        move |view, events| {
            let output = window.run(events, |ui| {
                view.show(ui, Language::English, Some(tree), &mut icons);
            });
            std::hint::black_box(window.context().tessellate(output.shapes, 1.));
            view.list.drawn
        }
    }
}
