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
