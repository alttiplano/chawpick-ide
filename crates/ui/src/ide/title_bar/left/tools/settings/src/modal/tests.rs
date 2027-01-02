use super::Settings;
use crate::View;
use app_i18n::{Language, Text};
use app_preferences::PreferenceStore;
use app_window::test_support::{Window, find, pointer};
use egui::{Color32, Event, Id, Rect, Shape, Theme, Ui, pos2, vec2};

fn view(store: &mut PreferenceStore, language: Language) -> View<'_> {
    View {
        language,
        store,
        profile: None,
        motion: app_design::motion::MotionPreference::Reduced,
        updates: false,
    }
}

#[test]
fn modal_resizes_and_keeps_both_panels_and_close_button_inside() {
    let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut settings = Settings::open(window.context(), Id::unique("gear"));
    window.run(vec![], |ui| {
        assert!(!settings.show(ui.ctx(), view(&mut store, Language::English)))
    });
    for theme in [Theme::Dark, Theme::Light] {
        window.set_theme(theme);
        for (size, scale, sidebar_width) in [
            (app_window::INITIAL_SIZE, 1., 299.52),
            (app_window::MIN_SIZE, 1.5, 182.),
            (vec2(848., 600.), 1.25, 208.),
            (vec2(1920., 1080.), 2., 308.),
        ] {
            window.resize(size * scale, scale, 1.);
            let expected =
                Rect::from_center_size(window.screen().center(), (size - vec2(48., 80.)).min(vec2(1360., 840.)));
            for language in Language::ALL {
                let draw = |ui: &mut Ui| assert!(!settings.show(ui.ctx(), view(&mut store, language)));
                let output = window.run(vec![], draw);
                let close = find(&output.widgets, language.text(Text::Close)).rect;
                let reset = find(&output.widgets, language.text(Text::ResetKeys)).rect;
                assert!((reset.center().y - close.center().y).abs() < 1.);
                assert!(reset.right() < close.left());
                assert!(expected.contains_rect(close));
                assert_eq!(close.size(), vec2(32., 32.));
                assert!((close.center() - (expected.right_top() + vec2(-28., 28.))).length() < 1.);
                let panels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        Shape::Rect(r)
                            if r.corner_radius.nw == 14 && r.fill != Color32::TRANSPARENT && r.blur_width == 0. =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(panels.len(), 2);
                assert_eq!(panels[0], expected);
                assert_eq!(panels[1].left_top(), expected.left_top());
                assert_eq!(panels[1].bottom(), expected.bottom());
                let docs = find(&output.widgets, language.text(Text::DocsAndTutorials)).rect;
                assert!(panels[1].contains_rect(docs));
                assert!((docs.center().y - expected.bottom() + 28.).abs() < 1.);
                assert!((panels[1].width() - sidebar_width).abs() < 0.01);
            }
        }
    }
}

#[test]
fn backdrop_blocks_the_editor_and_only_outside_clicks_dismiss() {
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let outside = pos2(10., 200.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut settings = Settings::open(window.context(), Id::unique("gear"));
    let mut draw = |events: Vec<Event>| {
        let mut closed = false;
        window.run(events, |ui| {
            let editor = ui.interact(window.screen(), Id::unique("editor"), egui::Sense::click());
            assert!(!editor.clicked());
            closed |= settings.show(ui.ctx(), view(&mut store, Language::English));
        });
        closed
    };
    assert!(!draw(vec![]));
    assert!(!draw(vec![]));
    for pos in [pos2(64., 100.), window.screen().center(), outside] {
        assert!(!draw(pointer(pos, None)));
        assert!(!draw(pointer(pos, Some(true))));
        assert!(!draw(pointer(pos, Some(false))));
        assert_eq!(draw(vec![]), pos == outside);
    }
}

struct Harness {
    dialog: Settings,
    window: Window,
    store: PreferenceStore,
    _folder: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let mut h = Self {
            dialog: Settings::open(window.context(), Id::unique("gear")),
            window,
            store: PreferenceStore::load_from(folder.path().join("settings.json")),
            _folder: folder,
        };
        h.draw(vec![]);
        h
    }

    fn draw(&mut self, events: Vec<Event>) -> Vec<app_window::test_support::Widget> {
        self.window.frame(events, |ui| {
            let mut v = view(&mut self.store, Language::English);
            v.profile = Some(crate::Profile {
                name: "Test",
                offline: true,
                saved: false,
                voice_download: None,
            });
            assert!(!self.dialog.show(ui.ctx(), v));
        })
    }

    fn click(&mut self, label: &str) {
        let widgets = self.draw(vec![]);
        let pos = widgets
            .iter()
            .filter(|w| w.text == label)
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .unwrap_or_else(|| panic!("missing {label}"))
            .rect
            .center();
        self.draw(pointer(pos, Some(true)));
        self.draw(pointer(pos, Some(false)));
        self.draw(vec![]);
    }
    fn click_wheel_shortcut(&mut self, name: &str) {
        let pos = self
            .draw(vec![])
            .into_iter()
            .find(|w| w.text == name && w.rect.height() >= 48.)
            .unwrap()
            .rect
            .center();
        self.draw(pointer(pos, Some(true)));
        self.draw(pointer(pos, Some(false)));
    }

    fn click_wheel_control(&mut self, name: &str) {
        let widgets = self.draw(vec![]);
        let tab = widgets
            .iter()
            .filter(|w| w.text == name)
            .min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .unwrap();
        let pos = tab.rect.center();
        self.draw(pointer(pos, Some(true)));
        self.draw(pointer(pos, Some(false)));
        self.draw(vec![]);
    }

    fn press(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        self.press_in_frame(&[key], modifiers);
    }

    fn press_in_frame(&mut self, keys: &[egui::Key], modifiers: egui::Modifiers) {
        let events = keys.iter().flat_map(|&key| {
            [true, false].map(|pressed| Event::Key {
                key,
                pressed,
                repeat: false,
                physical_key: None,
                modifiers,
            })
        });
        self.draw(events.collect());
    }
}

#[test]
fn agent_picker_filters_selects_and_clears_when_reopened() {
    let mut h = Harness::new();
    h.click("Codex");
    h.draw(vec![Event::Text("kIm".into())]);
    let results = h.draw(vec![]);
    find(&results, "Kimi");
    assert!(!results.iter().any(|item| item.text == "Claude Code"));
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(
        h.store.preferences().agent_shortcuts.selected,
        app_preferences::Agent::Kimi
    );
    h.click("Kimi");
    find(&h.draw(vec![]), "Claude Code");
    h.draw(vec![Event::Text("zzzz".into())]);
    find(&h.draw(vec![]), "No matches");
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!h.draw(vec![]).iter().any(|item| item.text == "No matches"));
}

#[test]
fn clearing_an_empty_agent_search_restores_six_visible_rows() {
    let mut h = Harness::new();
    h.click("Codex");
    h.draw(vec![Event::Text("z".into())]);
    find(&h.draw(vec![]), "No matches");
    h.press(egui::Key::Backspace, egui::Modifiers::NONE);
    h.click("Cursor");
    assert_eq!(
        h.store.preferences().agent_shortcuts.selected,
        app_preferences::Agent::Cursor
    );
}

#[test]
fn agent_picker_and_sharing_keep_six_fixed_slots() {
    let mut h = Harness::new();
    let last = "Shortcut 6";
    let share = Language::English.text(Text::ApplyToAllAgents);
    h.click(share);
    assert!(!h.store.preferences().agent_shortcuts.is_shared());
    let initial = h.draw(vec![]);
    assert!(!initial.iter().any(|item| item.text == "Claude Code"));
    h.click("Codex");
    let picker = h.draw(vec![]);
    let panel = Language::English.text(Text::ToggleLeft);
    assert_eq!(find(&picker, panel).rect, find(&initial, panel).rect);
    assert_eq!(find(&picker, last).rect, find(&initial, last).rect);
    h.click("Claude Code");
    assert_eq!(
        h.store.preferences().agent_shortcuts.selected,
        app_preferences::Agent::ClaudeCode
    );
    assert!(!h.store.preferences().agent_shortcuts.is_shared());
    h.click(share);
    assert!(h.store.preferences().agent_shortcuts.is_shared());
    h.click("Claude Code");
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    find(&h.draw(vec![]), last);
    h.click("Claude Code");
    h.click("Codex");
    let widgets = h.draw(vec![]);
    assert_eq!(find(&widgets, last).rect, find(&initial, last).rect);
    assert!(!widgets.iter().any(|item| item.text == "Shortcut 7"));
}

#[test]
fn agent_slot_dismisses_on_escape_blank_space_or_clear_without_removing_the_slot() {
    let mut h = Harness::new();
    let clear = Language::English.text(Text::ClearSlot);
    let initial = h.store.preferences().agent_shortcuts.clone();
    for action in 0..3 {
        h.click("Shortcut 1");
        let widgets = h.draw(vec![]);
        let rect = find(&widgets, "Shortcut 1").rect;
        assert!(rect.contains_rect(find(&widgets, clear).rect));
        match action {
            0 => h.press(egui::Key::Escape, egui::Modifiers::NONE),
            1 => {
                let gap = rect.center_bottom() + vec2(0., 6.);
                h.draw(pointer(gap, Some(true)));
                h.draw(pointer(gap, Some(false)));
            }
            _ => h.click(clear),
        }
        assert!(!h.dialog.closing);
        assert!(!h.draw(vec![]).iter().any(|widget| widget.text == clear));
        assert_eq!(h.store.preferences().agent_shortcuts, initial);
    }
}

#[test]
fn shortcut_search_shares_the_global_and_modes_heading_space() {
    let mut h = Harness::new();
    for theme in [Theme::Dark, Theme::Light] {
        h.window.set_theme(theme);
        for (size, scale) in [
            (app_window::MIN_SIZE, 1.5),
            (app_window::INITIAL_SIZE, 1.),
            (vec2(1920., 1080.), 2.),
        ] {
            h.window.resize(size * scale, scale, 1.);
            h.draw(vec![]);
            h.press(egui::Key::F, egui::Modifiers::CTRL);
            h.draw(vec![]);
            for lang in Language::ALL {
                let output = h.window.run(vec![], |ui| {
                    h.dialog.show(ui.ctx(), view(&mut h.store, lang));
                });
                let heading = output
                    .widgets
                    .iter()
                    .filter(|w| w.text == lang.text(Text::GlobalKeys))
                    .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
                    .unwrap()
                    .rect;
                let modes = find(&output.widgets, lang.text(Text::ShortcutModes)).rect;
                let row = find(&output.widgets, lang.text(Text::ToggleMode)).rect;
                let field = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        Shape::Rect(r) if r.corner_radius.nw == 7 && r.rect.left() > heading.right() => {
                            assert!(item.clip_rect.expand(1.).contains_rect(r.rect));
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(field.left() > modes.right());
                assert!((field.center().y - heading.union(modes).center().y).abs() < 2.);
                assert!(field.bottom() > modes.top() && field.bottom() < row.top());
                assert!(modes.top() - heading.bottom() >= 14.);
                assert!((field.right() - row.right() - 7.).abs() < 1.);
            }
        }
    }
}

#[test]
fn both_searches_clear_and_handle_escape_before_settings() {
    use egui::{Key, Modifiers};

    for sidebar in [true, false] {
        let mut h = Harness::new();
        let restored = if sidebar {
            "Appearance"
        } else {
            Language::English.text(Text::ToggleMode)
        };
        if sidebar {
            let field = h
                .draw(vec![])
                .into_iter()
                .filter(|w| w.role == egui::accesskit::Role::TextInput)
                .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
                .unwrap();
            h.draw(pointer(field.rect.center(), Some(true)));
            h.draw(pointer(field.rect.center(), Some(false)));
        } else {
            h.press(Key::F, Modifiers::COMMAND);
            h.draw(vec![]);
        }
        let clear = Language::English.text(Text::ClearSearch);
        for keyboard in [false, true] {
            assert!(h.window.context().text_edit_focused());
            h.draw(vec![Event::Text("zzzz".into())]);
            let filtered = h.draw(vec![]);
            find(&filtered, clear);
            assert!(!filtered.iter().any(|w| w.text == restored));
            if keyboard {
                h.press(Key::Escape, Modifiers::NONE);
            } else {
                h.click(clear);
            }
            let results = h.draw(vec![]);
            find(&results, restored);
            assert!(!results.iter().any(|w| w.text == clear));
            assert!(h.window.context().text_edit_focused());
        }
        h.press(Key::Escape, Modifiers::NONE);
        assert!(!h.dialog.closing);
        assert!(!h.window.context().text_edit_focused());
    }
}

#[test]
fn fixed_sidebar_link_jumps_to_the_list_and_search_keeps_one_heading() {
    let mut h = Harness::new();
    for (size, theme) in [
        (app_window::INITIAL_SIZE, Theme::Dark),
        (app_window::MIN_SIZE, Theme::Light),
    ] {
        h.window.resize(size, 1., 1.);
        h.window.set_theme(theme);
        h.click("Fixed");
        let widgets = h.draw(vec![]);
        assert_eq!(h.dialog.nav.group, Text::FixedKeys);
        let title = find(&widgets, "Fixed shortcuts").rect;
        let workspace = find(&widgets, "Workspace").rect;
        assert!(h.window.screen().contains_rect(title));
        assert!(workspace.top() - title.bottom() >= 14.);
        h.press(egui::Key::F, egui::Modifiers::CTRL);
        h.draw(vec![]);
        h.draw(vec![Event::Text("F2".into())]);
        let results = h.draw(vec![]);
        let headings: Vec<_> = results.iter().filter(|w| w.text == "Fixed shortcuts").collect();
        assert_eq!(
            headings.iter().filter(|w| w.role == egui::Role::Label).count(),
            1,
            "{headings:?}"
        );
        find(&results, "Explorer");
        h.click("Global");
        assert_eq!(h.dialog.nav.group, Text::GlobalKeys);
        find(&h.draw(vec![]), "Modes");
    }
}

#[test]
fn shortcut_search_filters_the_current_bindings_and_escape_restores_the_list() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let left = Language::English.text(Text::ToggleLeft);
    let code = Language::English.text(Text::ToggleMode);
    h.click("Global");
    h.press(Key::F, Modifiers::CTRL);
    let results = h.draw(vec![Event::Text("aLt + Q".into())]);
    find(&results, left);
    assert!(!results.iter().any(|w| w.text == code));
    h.click(left);
    h.press(Key::T, app_window::test_support::PRIMARY_MODIFIER);
    let results = h.draw(vec![]);
    find(&results, "No matches");
    assert_eq!(h.store.preferences().controls.panels[0].unwrap().key, 'T');
    h.press(Key::Escape, Modifiers::NONE);
    let results = h.draw(vec![]);
    find(&results, code);
    find(&results, "Codex");
    h.press(Key::F, Modifiers::COMMAND);
    let results = h.draw(vec![Event::Text("PaNel".into())]);
    find(&results, left);
    find(&results, Language::English.text(Text::ToggleRight));
    assert!(!results.iter().any(|w| w.text == code));
    h.click("AI agents");
    find(&h.draw(vec![]), "Codex");
    find(&h.draw(vec![]), code);
}

#[test]
fn shortcut_search_filters_custom_wheels_and_leaves_agents_alone() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let mut controls = h.store.preferences().controls.clone();
    controls.wheels.push(app_preferences::Wheel::empty("Desktop".into()));
    h.store.set_controls(controls);
    h.press(Key::F, Modifiers::CTRL);
    let results = h.draw(vec![Event::Text("codex".into())]);
    find(&results, "Codex");
    find(&results, "No matches");
    assert!(!results.iter().any(|w| w.text == "Desktop"));
    h.press(Key::Escape, Modifiers::NONE);
    h.press(Key::F, Modifiers::CTRL);
    let results = h.draw(vec![Event::Text("desk".into())]);
    find(&results, "Desktop");
    find(&results, "Codex");
    assert!(!results.iter().any(|w| w.text == "Default"));
}

#[test]
fn source_control_commit_can_be_rebound_and_reset() {
    use app_preferences::{Binding, GitCommand, Shortcut};
    use app_window::test_support::PRIMARY_MODIFIER;
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let label = Language::English.text(Text::GitLocalCommit);
    let binding = Binding::Git(GitCommand::Commit);
    h.click("Global");
    h.press(Key::F, PRIMARY_MODIFIER);
    find(&h.draw(vec![Event::Text(label.into())]), label);
    h.click(label);
    h.press(Key::Enter, PRIMARY_MODIFIER);
    let assigned = h.store.preferences().controls.shortcut(binding).unwrap();
    assert_eq!(assigned.key, Shortcut::ENTER);
    assert!(assigned.ctrl && !assigned.alt && !binding.is_global());
    h.click(label);
    h.press(Key::Backspace, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.shortcut(binding),
        binding.default_shortcut()
    );
}

#[test]
fn global_git_reset_is_searchable_and_editable() {
    use app_preferences::Controls;
    use app_window::test_support::PRIMARY_MODIFIER;
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let label = Language::English.text(Text::GitResetShortcut);
    h.click("Global");
    h.press(Key::F, PRIMARY_MODIFIER);
    find(
        &h.draw(vec![Event::Text("Ctrl + Shift + Alt + Backspace".into())]),
        label,
    );
    h.press(Key::Escape, Modifiers::NONE);
    h.press(Key::F, PRIMARY_MODIFIER);
    find(&h.draw(vec![Event::Text("Git Reset".into())]), label);
    h.click(label);
    h.press(Key::J, PRIMARY_MODIFIER);
    assert_eq!(h.store.preferences().controls.git_reset.unwrap().key, 'J');
    h.click(label);
    h.press(Key::Backspace, PRIMARY_MODIFIER | Modifiers::SHIFT | Modifiers::ALT);
    assert_eq!(
        h.store.preferences().controls.git_reset,
        Some(Controls::DEFAULT_GIT_RESET)
    );
}

#[test]
fn global_shortcuts_record_the_physical_backquote_and_keep_both_modifiers() {
    use app_preferences::Controls;
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let code = Language::English.text(Text::ToggleMode);
    let menu = Language::English.text(Text::ToggleStartMenu);
    h.click("Global");
    h.click(code);
    h.press(Key::Backtick, app_window::test_support::PRIMARY_MODIFIER);
    let ctrl = h.store.preferences().controls.toggle_mode.unwrap();
    assert_eq!(ctrl.to_string(), format!("{}+`", app_preferences::Shortcut::PRIMARY));

    let press = |key, physical_key, modifiers| {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: Some(physical_key),
                pressed,
                repeat: false,
                modifiers,
            })
            .to_vec()
    };
    h.click(code);
    h.draw(press(
        Key::Backtick,
        Key::Quote,
        app_window::test_support::PRIMARY_MODIFIER | Modifiers::SHIFT,
    ));
    assert_eq!(h.store.preferences().controls.toggle_mode, Some(ctrl));
    h.draw(press(
        Key::Pipe,
        Key::Backtick,
        app_window::test_support::PRIMARY_MODIFIER | Modifiers::SHIFT,
    ));
    assert_eq!(
        h.store.preferences().controls.toggle_mode.unwrap().to_string(),
        format!(
            "{}+{}+`",
            app_preferences::Shortcut::PRIMARY,
            app_preferences::Shortcut::SHIFT
        )
    );

    h.press(Key::F, app_window::test_support::PRIMARY_MODIFIER);
    let results = h.draw(vec![Event::Text(format!(
        "{} + Alt + `",
        app_preferences::Shortcut::PRIMARY
    ))]);
    find(&results, menu);
    assert!(!results.iter().any(|w| w.text == code));
    h.click(menu);
    h.click(Language::English.text(Text::ClearSlot));
    assert_eq!(h.store.preferences().controls.start_menu, None);
    h.click(Language::English.text(Text::ResetKeys));
    assert_eq!(h.store.preferences().controls, Controls::default());
    h.press(Key::Escape, Modifiers::NONE);
    h.click(code);
    h.draw(press(
        Key::Quote,
        Key::Backtick,
        app_window::test_support::PRIMARY_MODIFIER | Modifiers::ALT,
    ));
    let controls = &h.store.preferences().controls;
    assert_eq!(controls.start_menu, None);
    assert_eq!(controls.toggle_mode, Some(Controls::DEFAULT_START_MENU));
}

#[test]
fn mode_toggle_can_take_an_explorer_key_and_be_cleared_and_reset() {
    use egui::Key;
    let mut h = Harness::new();
    let toggle = Language::English.text(Text::ToggleMode);
    h.click(toggle);
    h.press(Key::Num1, app_window::test_support::PRIMARY_MODIFIER);
    let controls = &h.store.preferences().controls;
    assert_eq!(controls.toggle_mode, app_preferences::Controls::default_explorer()[0]);
    assert_eq!(controls.explorer[0], None);
    h.click(toggle);
    h.click(Language::English.text(Text::ClearSlot));
    assert_eq!(h.store.preferences().controls.toggle_mode, None);
    h.click(Language::English.text(Text::ResetKeys));
    assert_eq!(h.store.preferences().controls, app_preferences::Controls::default());
}

#[test]
fn shortcut_recording_transfers_keys_and_restores_defaults() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.click("Global");
    let left = Language::English.text(Text::ToggleLeft);
    assert!(h.dialog.allows_start_menu(h.window.context()));
    h.click(left);
    assert!(!h.dialog.allows_start_menu(h.window.context()));
    h.press(Key::D, Modifiers::NONE);
    h.press(Key::Num2, app_window::test_support::PRIMARY_MODIFIER);
    let combo = h.store.preferences().controls.panels[0].unwrap();
    assert!(combo.ctrl);
    assert_eq!(combo.key, '2');
    h.click(Language::English.text(Text::ToggleBottom));
    h.press(Key::Num2, app_window::test_support::PRIMARY_MODIFIER);
    assert_eq!(h.store.preferences().controls.panels[0], None);
    assert_eq!(h.store.preferences().controls.panels[1], Some(combo));
    h.click(left);
    h.press(Key::T, Modifiers::ALT | Modifiers::SHIFT);
    let replacement = h.store.preferences().controls.panels[0].unwrap();
    assert_eq!(replacement.key, 'T');
    assert!(replacement.shift);
    assert_eq!(h.store.preferences().controls.panels[1], Some(combo));
    h.click(Language::English.text(Text::ResetKeys));
    assert_eq!(h.store.preferences().controls, app_preferences::Controls::default());
}

#[test]
fn shortcut_recording_cancels_with_escape_or_empty_space() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let left = Language::English.text(Text::ToggleLeft);
    let row = find(&h.draw(vec![]), left).rect;
    for pos in [None, Some(row.center_top() - vec2(0., 4.))] {
        h.click(left);
        if let Some(pos) = pos {
            h.draw(pointer(pos, Some(true)));
            h.draw(pointer(pos, Some(false)));
        } else {
            h.press(Key::Escape, Modifiers::NONE);
        }
        h.press(Key::R, Modifiers::ALT);
        assert!(!h.dialog.closing);
        assert_eq!(h.store.preferences().controls, app_preferences::Controls::default());
    }
}

#[test]
fn shortcut_cross_clears_only_the_active_binding() {
    let mut h = Harness::new();
    let left = Language::English.text(Text::ToggleLeft);
    h.click(left);
    h.click(Language::English.text(Text::ClearSlot));
    h.press(egui::Key::R, egui::Modifiers::ALT);
    let mut expected = app_preferences::Controls::default();
    expected.panels[0] = None;
    assert_eq!(h.store.preferences().controls, expected);
    h.click(left);
    h.press(egui::Key::R, egui::Modifiers::ALT);
    assert_eq!(h.store.preferences().controls.panels[0].unwrap().key, 'R');
}

#[test]
fn collapsed_sidebar_spaces_categories_evenly_in_navigation_order() {
    let mut h = Harness::new();
    h.click("Keyboard shortcuts");
    let widgets = h.draw(vec![]);
    let rows = [
        Text::Shortcuts,
        Text::Wheel,
        Text::Appearance,
        Text::Audio,
        Text::Chat,
        Text::Companion,
        Text::General,
        Text::Account,
    ]
    .map(|key| find(&widgets, Language::English.text(key)).rect);
    let gap = rows[1].top() - rows[0].bottom();
    assert!(gap >= 0.);
    for pair in rows.windows(2) {
        assert_eq!(pair[1].top() - pair[0].bottom(), gap);
    }
}

#[test]
fn chat_send_shortcut_is_a_dialog_local_preview() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    let original = h.store.preferences().controls.clone();
    h.click("Chat");
    find(&h.draw(vec![]), "Press Shift+Enter to insert a line break.");
    let alt_enter = if cfg!(target_os = "macos") {
        "Option+Enter"
    } else {
        "Alt+Enter"
    };
    h.click(alt_enter);
    find(&h.draw(vec![]), "Press Enter to insert a line break.");
    h.click("Customize");
    h.press(Key::Escape, Modifiers::NONE);
    find(&h.draw(vec![]), "Press Enter to insert a line break.");
    h.click("Customize");
    h.press(Key::J, Modifiers::CTRL);
    find(&h.draw(vec![]), "Ctrl+J");
    h.click("Appearance");
    h.click("Chat");
    find(&h.draw(vec![]), "Ctrl+J");
    assert_eq!(h.store.preferences().controls, original);
    h.window.resize(app_window::MIN_SIZE, 1., 1.);
    for theme in [Theme::Light, Theme::Dark] {
        h.window.set_theme(theme);
        for language in Language::ALL {
            let widgets = h.window.frame(vec![], |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, language));
            });
            for label in ["Enter", alt_enter, "Ctrl+Enter", "Ctrl+J"] {
                assert!(h.window.screen().contains_rect(find(&widgets, label).rect));
            }
        }
    }
    h.window.resize(app_window::INITIAL_SIZE, 1., 1.);
    h.dialog = Settings::open(h.window.context(), Id::unique("gear"));
    h.draw(vec![]);
    h.click("Chat");
    find(&h.draw(vec![]), "Press Shift+Enter to insert a line break.");
}

#[test]
fn accent_dot_follows_the_active_content_heading() {
    use app_design::theme::Accent;
    let mut h = Harness::new();
    for (group, accent, theme) in [
        (Text::Agents, Accent::Blue, Theme::Dark),
        (Text::GlobalKeys, Accent::Orange, Theme::Light),
        (Text::Agents, Accent::Green, Theme::Dark),
    ] {
        h.window.set_theme(theme);
        let label = Language::English.text(group);
        h.click(label);
        let output = h.window.run(vec![], |ui| {
            accent.apply(ui.ctx());
            h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
        });
        let heading = output
            .widgets
            .iter()
            .filter(|widget| widget.text == label)
            .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .unwrap()
            .rect;
        let dots: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                Shape::Circle(c) if c.radius == 2.5 && c.fill == accent.color(theme) => Some(c.center),
                _ => None,
            })
            .collect();
        assert_eq!(dots.len(), 1);
        assert!(dots[0].distance(heading.right_center() + vec2(10.5, 0.)) < 1.);
    }
}

#[test]
fn subgroup_click_keeps_its_selection_at_the_bottom_and_search_jumps_by_label() {
    let mut h = Harness::new();
    h.click("Global");
    let widgets = h.draw(vec![]);
    assert_eq!(h.dialog.nav.group, Text::GlobalKeys);
    assert!(!widgets.iter().any(|w| matches!(w.text.as_str(), "CODE" | "ZEN")));
    let pos = pos2(106., 125.);
    h.draw(pointer(pos, Some(true)));
    h.draw(pointer(pos, Some(false)));
    h.draw(vec![Event::Text("fuchsia".to_owned())]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.draw(vec![]);
    assert_eq!(h.dialog.nav.group, Text::AccentColor);
    h.click("Fuchsia");
    assert_eq!(h.store.preferences().accent, app_preferences::AccentChoice::Fuchsia);
    let output = h.window.run(vec![], |ui| {
        h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
    });
    let button = find(&output.widgets, "Fuchsia").rect;
    assert!(output.shapes.iter().any(|item| matches!(&item.shape,
        egui::Shape::Rect(r) if r.rect == button && !r.stroke.is_empty())));
    let path = h._folder.path().join("settings.json");
    drop(h.store);
    assert_eq!(
        PreferenceStore::load_from(path).preferences().accent,
        app_preferences::AccentChoice::Fuchsia
    );
}

#[test]
fn global_groups_include_editable_custom_wheels_and_share_shortcut_conflicts() {
    let mut h = Harness::new();
    let mut controls = h.store.preferences().controls.clone();
    controls
        .wheels
        .push(app_preferences::Wheel::empty("Desktop".to_owned()));
    h.store.set_controls(controls);
    h.click("Global");
    let widgets = h.draw(vec![]);
    let mut bottom = 0.;
    for label in [
        "Modes",
        "Toggle CODE / ZEN",
        "Panels",
        "Toggle left panel",
        "Toggle bottom panel",
        "Toggle right panel",
        "Action wheels",
        "Default",
        "Desktop",
        "Explorer",
        "Files",
        "Source Control",
        "Search",
    ] {
        // The fixed shortcuts repeat the Explorer heading below the editable groups.
        let rect = widgets
            .iter()
            .filter(|widget| widget.text == label)
            .map(|widget| widget.rect)
            .min_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap_or_else(|| panic!("missing shortcut group or row {label}"));
        assert!(rect.top() >= bottom, "{label}");
        bottom = rect.bottom();
    }
    h.click("Desktop");
    h.press(egui::Key::R, egui::Modifiers::ALT);
    let wheels = &h.store.preferences().controls.wheels;
    assert_eq!(wheels[0].shortcut, None);
    assert_eq!(wheels[1].shortcut, app_preferences::Wheel::default().shortcut);
}

#[test]
fn wheel_edits_are_isolated_and_can_take_a_panel_key() {
    let mut h = Harness::new();
    h.click(Language::English.text(Text::Wheel));
    h.click(Language::English.text(Text::AddWheel));
    h.draw(vec![Event::Text("Mobile".into())]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.click("Terminal");
    h.click("cargo run");
    let controls = &h.store.preferences().controls;
    assert_eq!(
        controls.wheels[1].slots[0],
        Some(app_preferences::WheelAction::CargoRun)
    );
    assert_eq!(controls.wheels[0], app_preferences::Controls::default().wheels[0]);
    assert_eq!(h.dialog.take_action(), None);
    h.click_wheel_control("Default");
    h.click(Language::English.text(Text::WheelKey));
    h.click_wheel_shortcut("Mobile");
    h.press(egui::Key::Q, egui::Modifiers::ALT);
    assert_eq!(h.store.preferences().controls.panels[0], None);
    assert_eq!(h.store.preferences().controls.wheels[1].shortcut.unwrap().key, 'Q');
}

#[test]
fn pet_and_startup_preferences_apply_and_sign_out_requires_confirmation() {
    let mut h = Harness::new();
    let label = |key| Language::English.text(key);
    h.click(label(Text::Companion));
    h.click("Orbit");
    assert_eq!(h.store.preferences().pet.companion, app_preferences::Companion::Orbit);
    h.click(label(Text::General));
    h.click(label(Text::StartBottom));
    assert!(h.store.preferences().start_bottom);
    assert!(h.store.preferences().terminal_history);
    h.click(label(Text::TerminalHistory));
    assert!(!h.store.preferences().terminal_history);
    h.click(label(Text::Account));
    h.click(label(Text::SignOut));
    assert_eq!(h.dialog.take_action(), None);
    h.click(label(Text::Cancel));
    assert_eq!(h.dialog.take_action(), None);
    h.click(label(Text::SignOut));
    h.click(label(Text::SignOut));
    assert_eq!(h.dialog.take_action(), Some(crate::Action::SignOut));
}

#[test]
fn reset_highlights_only_when_shortcuts_differ() {
    use app_design::theme::{Accent, Palette};
    let mut h = Harness::new();
    let reset = Language::English.text(Text::ResetKeys);
    let button = find(&h.draw(vec![]), reset).rect;
    assert_eq!(button.width(), 136.);
    for theme in [Theme::Dark, Theme::Light] {
        h.window.set_theme(theme);
        let palette = Palette::for_theme(theme);
        let disabled = palette.muted.lerp_to_gamma(palette.background, 0.5);
        let check = |h: &mut Harness, hovered, color, highlighted: bool| {
            let pos = if hovered {
                button.center()
            } else {
                h.window.screen().center()
            };
            let output = h.window.run(pointer(pos, None), |ui| {
                Accent::Orange.apply(ui.ctx());
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            assert_eq!(output.cursor == egui::CursorIcon::PointingHand, highlighted);
            let background = output.shapes.iter().find_map(|item| match &item.shape {
                Shape::Rect(r) if r.rect == button => Some(r.fill),
                _ => None,
            });
            assert_eq!(
                background,
                highlighted.then(|| palette.control_hover.gamma_multiply(0.5))
            );
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Text(t) if t.galley.text() == reset && t.galley.job.sections[0].format.color == color
            )));
        };
        check(&mut h, false, disabled, false);
        check(&mut h, true, disabled, false);
        h.click(Language::English.text(Text::ToggleLeft));
        h.click(Language::English.text(Text::ClearSlot));
        check(&mut h, false, palette.foreground, false);
        check(&mut h, true, Accent::Orange.color(theme), true);
        h.click(reset);
        check(&mut h, true, disabled, false);
    }
}

#[test]
fn reset_shortcuts_responds_to_a_wheel_edit_in_the_action_wheel_section() {
    let mut h = Harness::new();
    let label = |key| Language::English.text(key);
    h.click(label(Text::Wheel));
    h.click(label(Text::WheelKey));
    h.click_wheel_shortcut("Default");
    h.press(egui::Key::D, egui::Modifiers::ALT);
    assert_eq!(
        h.store.preferences().controls.wheels[0].shortcut.unwrap().to_string(),
        format!("{}+D", app_preferences::Shortcut::ALT)
    );

    h.click(label(Text::Shortcuts));
    h.click(label(Text::ResetKeys));
    assert_eq!(h.store.preferences().controls, app_preferences::Controls::default());
}

#[test]
fn reset_shortcuts_clears_custom_wheel_keys_without_changing_the_wheels() {
    use app_preferences::{Controls, Wheel, WheelAction};
    let mut h = Harness::new();
    let mut expected = Controls::default();
    expected.wheels[0].slots[1] = Some(WheelAction::GitPull);
    let mut custom = Wheel::empty("Desktop".into());
    custom.slots[0] = Some(WheelAction::CargoRun);
    expected.wheels.push(custom);
    h.store.set_controls(expected.clone());
    h.click("Global");
    h.click("Desktop");
    h.press(egui::Key::J, egui::Modifiers::ALT);
    assert_eq!(h.store.preferences().controls.wheels[1].shortcut.unwrap().key, 'J');
    h.click(Language::English.text(Text::ResetKeys));
    assert_eq!(h.store.preferences().controls, expected);

    drop(h.store);
    let restored = PreferenceStore::load_from(h._folder.path().join("settings.json"));
    assert_eq!(restored.preferences().controls, expected);
}

#[test]
fn reset_reclaims_default_panel_keys_from_wheels() {
    use app_preferences::{Binding, Controls};
    let mut h = Harness::new();
    let mut controls = Controls::default();
    controls.set_shortcut(Binding::Wheel(0), controls.panels[0]);
    h.store.set_controls(controls);
    h.click(Language::English.text(Text::ResetKeys));
    assert_eq!(h.store.preferences().controls, Controls::default());
}

#[test]
fn named_wheels_are_created_with_no_shortcut_and_removal_needs_confirmation() {
    let mut h = Harness::new();
    let label = |key| Language::English.text(key);
    h.click(label(Text::Wheel));
    h.click(label(Text::AddWheel));
    h.draw(vec![Event::Text("Desktop".to_owned())]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    let controls = &h.store.preferences().controls;
    assert_eq!(controls.wheels.len(), 2);
    assert_eq!(controls.wheels[1].name, "Desktop");
    assert_eq!(controls.wheels[1].slots, [None; 8]);
    assert_eq!(controls.wheels[1].shortcut, None);
    assert!(!controls.can_add_wheel("desktop"));
    h.click(label(Text::RemoveWheel));
    h.click_wheel_control(label(Text::Cancel));
    assert_eq!(h.store.preferences().controls.wheels.len(), 2);
    h.click(label(Text::RemoveWheel));
    h.click(label(Text::RemoveWheel));
    assert_eq!(h.store.preferences().controls, app_preferences::Controls::default());
}

#[test]
fn theme_cards_preview_without_selecting_and_arrows_require_focus() {
    use app_preferences::ThemeChoice;
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.store.set_reduce_motion(true);
    h.click("Appearance");
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(h.store.preferences().theme, ThemeChoice::System);
    for (size, theme) in [
        (app_window::INITIAL_SIZE, Theme::Dark),
        (app_window::MIN_SIZE, Theme::Light),
    ] {
        h.window.resize(size, 1., 1.);
        h.window.set_theme(theme);
        let widgets = h.draw(vec![]);
        let [system, light, dark] = ["System", "Light", "Dark"].map(|label| find(&widgets, label).rect);
        assert!(system.right() < light.left() && light.right() < dark.left());
        assert!(dark.right() < size.x - 24.);
        for card in [light, dark, system] {
            let output = h.window.run(pointer(card.center(), None), |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            let samples = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) if system.union(dark).contains(t.pos) && t.galley.text().contains("fn main()") => {
                        Some(t.pos)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            if card == system {
                assert!(samples.is_empty());
            } else {
                assert_eq!(samples.len(), 1);
                assert!(card.contains(samples[0]));
            }
            assert_eq!(h.store.preferences().theme, ThemeChoice::System);
        }
        h.click("Light");
        assert_eq!(h.store.preferences().theme, ThemeChoice::Light);
        h.press(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(h.store.preferences().theme, ThemeChoice::Dark);
        h.press(Key::ArrowRight, Modifiers::NONE);
        assert_eq!(h.store.preferences().theme, ThemeChoice::System);
    }
}

#[test]
fn theme_and_typography_samples_follow_live_accent_changes() {
    use app_design::theme::{Accent, syntax::Syntax};
    let mut h = Harness::new();
    h.store.set_reduce_motion(true);
    h.click("Appearance");
    for (theme, label) in [(Theme::Dark, "Dark"), (Theme::Light, "Light")] {
        h.window.set_theme(theme);
        let card = find(&h.draw(vec![]), label).rect;
        for accent in Accent::ALL {
            accent.apply(h.window.context());
            let out = h.window.run(pointer(card.center(), None), |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            let syntax = Syntax::get(theme, accent);
            for sample in ["dbg!", "println!"] {
                let job = out
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        Shape::Text(t) if t.galley.text().contains(sample) => Some(&t.galley.job),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {sample} preview"));
                for (token, role) in [
                    ("fn", "keyword"),
                    ("main", "function"),
                    ("7", "number"),
                    (sample, "function.macro"),
                ] {
                    let at = job.text.find(token).unwrap();
                    let section = job
                        .sections
                        .iter()
                        .find(|s| s.byte_range.start.0 <= at && at < s.byte_range.end.0)
                        .unwrap();
                    assert_eq!(section.format.color, syntax.ink("rust", role).color);
                }
            }
        }
    }
}

#[test]
fn accent_button_includes_dot_and_padding_and_keeps_pet_color_separate() {
    use app_preferences::AccentChoice;
    let mut h = Harness::new();
    h.click("Appearance");
    for (theme, label, choice, offset) in [
        (Theme::Light, "Blue", AccentChoice::Blue, 19.),
        (Theme::Light, "Fuchsia", AccentChoice::Fuchsia, 5.),
        (Theme::Dark, "Green", AccentChoice::Green, 5.),
    ] {
        h.window.set_theme(theme);
        let rect = find(&h.draw(vec![]), label).rect;
        assert_eq!(rect.height(), 32.);
        let pos = rect.left_center() + vec2(offset, 0.);
        let output = h.window.run(pointer(pos, None), |ui| {
            h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
        });
        assert_eq!(output.cursor, egui::CursorIcon::PointingHand);
        assert_ne!(h.store.preferences().accent, choice);
        h.draw(pointer(pos, Some(true)));
        h.draw(pointer(pos, Some(false)));
        assert_eq!(h.store.preferences().accent, choice);
    }
    h.click("Pet");
    h.click("Orange");
    assert_eq!(h.store.preferences().pet.color, AccentChoice::Blue);
    h.click("Pixel");
    h.click("Orange");
    assert_eq!(h.store.preferences().pet.color, AccentChoice::Orange);
    h.click("Fuchsia");
    assert_eq!(h.store.preferences().pet.color, AccentChoice::Fuchsia);
    assert_eq!(h.store.preferences().accent, AccentChoice::Green);
}

#[test]
fn typography_previews_are_temporary_and_reset_only_affects_the_active_tab() {
    use app_preferences::{FontChoice, FontWeight, Typeface, Typography};
    let mut h = Harness::new();
    h.window.run(vec![], |ui| {
        app_design::theme::fonts::install(ui.ctx(), Typography::default())
    });
    h.click("Appearance");
    h.click("Interface");
    h.click("Default");
    let option = find(&h.draw(vec![]), "Tide Sans").rect;
    let widgets = h.draw(pointer(option.center(), None));
    assert!(
        widgets
            .iter()
            .any(|w| w.text == "Tide Sans" && w.rect.left() > option.right())
    );
    assert_eq!(h.store.preferences().typography, Typography::default());
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!h.draw(vec![]).iter().any(|w| w.text == "Tide Sans"));
    h.click("Default");
    h.click("Reef Sans");
    h.click("Regular");
    h.click("Medium");
    h.click("Increase font size");
    let interface = h.store.preferences().typography.interface;
    assert_eq!(
        interface,
        FontChoice {
            family: Typeface::Geist,
            size: 15,
            weight: FontWeight::Medium
        }
    );
    h.click("Code");
    h.click("Default");
    h.click("JetOcean");
    h.click("Regular");
    h.click("Medium");
    h.click("JetOcean");
    h.click("Space Atún");
    h.click("Decrease font size");
    assert_eq!(
        h.store.preferences().typography.code,
        FontChoice {
            family: Typeface::SpaceMono,
            size: 13,
            weight: FontWeight::Regular
        }
    );
    h.click("Reset");
    assert_eq!(
        h.store.preferences().typography,
        Typography {
            interface,
            code: FontChoice::CODE,
            ..Default::default()
        }
    );
    h.click("Interface");
    h.click("Reset");
    assert_eq!(h.store.preferences().typography, Typography::default());
}

#[test]
fn terminal_typography_changes_and_resets_only_its_size() {
    let mut h = Harness::new();
    h.window.run(vec![], |ui| {
        app_design::theme::fonts::install(ui.ctx(), Default::default())
    });
    h.click("Appearance");
    h.click("Increase font size");
    let before = h.store.preferences().typography;
    h.click("Terminal");
    h.click("Decrease font size");
    let after = h.store.preferences().typography;
    assert_eq!(after.terminal_size, before.terminal_size - 1);
    assert_eq!(after.code, before.code);
    h.click("Reset");
    assert_eq!(h.store.preferences().typography, before);
}

#[test]
fn typography_fits_narrow_and_wide_windows() {
    use app_preferences::{FontChoice, FontWeight, Typeface, Typography};
    let mut h = Harness::new();
    let fonts = Typography {
        terminal_size: 20,
        interface: FontChoice {
            family: Typeface::PlexSans,
            weight: FontWeight::Bold,
            size: 20,
        },
        code: FontChoice {
            family: Typeface::JetBrainsMonoNl,
            weight: FontWeight::SemiBold,
            size: 20,
        },
    };
    h.store.set_typography(fonts);
    h.window
        .run(vec![], |ui| app_design::theme::fonts::install(ui.ctx(), fonts));
    h.click("Appearance");
    let sizes = [
        (app_window::INITIAL_SIZE, 1., Theme::Dark),
        (app_window::MIN_SIZE, 1.5, Theme::Light),
    ];
    for (size, scale, theme) in sizes {
        h.window.resize(size * scale, scale, 1.);
        h.window.set_theme(theme);
        for lang in Language::ALL {
            let widgets = h.window.frame(vec![], |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, lang));
            });
            let rect = |key| find(&widgets, lang.text(key)).rect;
            let family = widgets
                .iter()
                .find(|w| w.text == "JetOcean NL" && w.rect.height() >= 35.)
                .unwrap()
                .rect;
            let weight = rect(Text::FontSemiBold);
            assert!(family.right() < weight.left() && weight.right() <= size.x - 24.);
            assert!(rect(Text::FontIncrease).right() <= size.x - 24.);
            let preview = rect(Text::FontSample);
            assert!(preview.left() > weight.right() || preview.top() > rect(Text::FontIncrease).bottom());
        }
    }
    h.window.resize(app_window::INITIAL_SIZE, 1., 1.);
    h.draw(vec![]);
    h.click("Terminal");
    for (size, scale, theme) in sizes {
        h.window.resize(size * scale, scale, 1.);
        h.window.set_theme(theme);
        for lang in Language::ALL {
            let widgets = h.window.frame(vec![], |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, lang));
            });
            let rect = |key| find(&widgets, lang.text(key)).rect;
            assert!(rect(Text::FontTerminal).right() < rect(Text::FontReset).left());
            assert!(rect(Text::TerminalTypeface).bottom() < rect(Text::FontIncrease).top());
            assert!(rect(Text::FontIncrease).right() <= size.x - 24.);
        }
    }
}

#[test]
fn typography_defaults_to_code_and_supports_keyboard_selection() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.window.run(vec![], |ui| {
        app_design::theme::fonts::install(ui.ctx(), Default::default())
    });
    h.click("Appearance");
    h.click("Default");
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.draw(vec![]);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().typography.code.family,
        app_preferences::Typeface::JetBrainsMono
    );
}

#[test]
fn default_reset_requires_confirmation_and_preserves_the_binding() {
    let mut h = Harness::new();
    let mut expected = app_preferences::Controls::default();
    expected.wheels[0].shortcut = None;
    h.store.set_controls(expected.clone());
    h.click("Action wheel");
    h.click("Terminal");
    h.click("cargo run");
    assert_ne!(h.store.preferences().controls, expected);
    h.click("Reset");
    h.click_wheel_control("Cancel");
    assert_ne!(h.store.preferences().controls, expected);
    h.click("Reset");
    h.click("Reset");
    assert_eq!(h.store.preferences().controls, expected);
}

#[test]
fn double_click_renames_a_custom_wheel_in_both_sections() {
    let mut h = Harness::new();
    h.click("Action wheel");
    h.click("Add wheel");
    h.draw(vec![Event::Text("Desktop".into())]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    // Separate the creation click from the double-click on the new tab.
    h.window.run_at(2., vec![], |ui| {
        h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
    });
    h.click_wheel_control("Desktop");
    h.click_wheel_control("Desktop");
    assert!(h.draw(vec![]).iter().any(|w| w.text == "Rename"));
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.draw(vec![Event::Text("Backend".into())]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(h.store.preferences().controls.wheels[1].name, "Backend");
    assert_eq!(h.draw(vec![]).iter().filter(|w| w.text == "Backend").count(), 2);
}

#[test]
fn wheel_creation_stays_inline_and_escape_only_closes_the_field() {
    for size in [app_window::INITIAL_SIZE, app_window::MIN_SIZE] {
        let mut h = Harness::new();
        h.click("Action wheel");
        h.window.resize(size, 1., 1.);
        h.draw(vec![]);
        h.click("Add wheel");
        let widgets = h.draw(vec![]);
        let reset = find(&widgets, "Reset").rect;
        let cancel = widgets
            .iter()
            .find(|w| w.text == "Cancel" && (w.rect.center().y - reset.center().y).abs() < 1.)
            .unwrap();
        let enter = widgets
            .iter()
            .find(|w| w.text == "Add wheel" && w.rect.height() < 40.)
            .unwrap();
        assert!((enter.rect.center().y - reset.center().y).abs() < 1.);
        assert!(enter.rect.right() <= cancel.rect.left());
        assert!(cancel.rect.right() <= reset.left());
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(!h.dialog.closing);
        assert_eq!(h.store.preferences().controls.wheels.len(), 1);
        assert_eq!(h.draw(vec![]).iter().filter(|w| w.text == "Cancel").count(), 1);
    }
}

#[test]
fn wheel_reset_tracks_slot_changes_and_uses_the_active_accent() {
    use app_design::theme::{Accent, Palette};
    for theme in [Theme::Dark, Theme::Light] {
        let mut h = Harness::new();
        h.window.set_theme(theme);
        h.click("Action wheel");
        let palette = Palette::for_theme(theme);
        let disabled = palette.muted.lerp_to_gamma(palette.background, 0.5);
        let button = find(&h.draw(vec![]), "Reset").rect;
        let check = |h: &mut Harness, hover, ink, hand| {
            let pos = if hover {
                button.center()
            } else {
                button.center() - vec2(100., 0.)
            };
            let output = h.window.run(pointer(pos, None), |ui| {
                Accent::Orange.apply(ui.ctx());
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            assert_eq!(output.cursor == egui::CursorIcon::PointingHand, hand);
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Text(t) if t.galley.text() == "Reset" && t.override_text_color == Some(ink)
            )));
            assert!(!output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Rect(r) if r.rect == button && r.fill != Color32::TRANSPARENT
            )));
        };
        check(&mut h, true, disabled, false);
        h.click("Reset");
        assert_eq!(h.draw(vec![]).iter().filter(|w| w.text == "Cancel").count(), 1);
        h.click("Terminal");
        h.click("cargo run");
        check(&mut h, false, palette.foreground, false);
        check(&mut h, true, Accent::Orange.color(theme), true);
        h.click("IDE");
        let widgets = h.draw(vec![]);
        let settings = widgets
            .iter()
            .filter(|w| w.text == "Settings" && w.rect.height() == 40.)
            .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .unwrap()
            .rect
            .center();
        h.draw(pointer(settings, Some(true)));
        h.draw(pointer(settings, Some(false)));
        h.draw(vec![]);
        assert_eq!(
            h.store.preferences().controls.wheels[0].slots,
            app_preferences::Wheel::DEFAULT_SLOTS
        );
        check(&mut h, true, Accent::Orange.color(theme), true);
        h.click("Reset");
        h.click("Reset");
        check(&mut h, true, disabled, false);
    }
}

#[test]
fn add_wheel_disappears_at_three_and_returns_after_removal() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut h = Harness::new();
        h.window.set_theme(theme);
        h.click("Action wheel");
        for name in ["Work", "Home"] {
            h.click("Add wheel");
            h.draw(vec![Event::Text(name.into())]);
            h.press(egui::Key::Enter, egui::Modifiers::NONE);
        }
        assert_eq!(h.store.preferences().controls.wheels.len(), 3);
        assert!(!h.store.preferences().controls.can_add_wheel("More"));
        assert!(!h.draw(vec![]).iter().any(|w| w.text == "Add wheel"));
        let remove = Language::English.text(Text::RemoveWheel);
        h.click(remove);
        h.click(remove);
        assert_eq!(h.store.preferences().controls.wheels.len(), 2);
        find(&h.draw(vec![]), "Add wheel");
    }
}

#[test]
fn unavailable_ids_can_be_replaced_or_cleared_by_the_user() {
    use app_preferences::{Panel, WheelAction};
    for (button, action) in [("Clear", None), ("Left panel", Some(WheelAction::Panel(Panel::Left)))] {
        let mut h = Harness::new();
        let path = h._folder.path().join("settings.json");
        std::fs::write(&path, r#"{"format":1,"controls":{"version":2,"wheels":[{"id":"default","name":"Default","slots":["retired.action",null,null,null,null,null,null,null]}]}}"#).unwrap();
        h.store = PreferenceStore::load_from(path.clone());
        h.click("Action wheel");
        assert_eq!(
            h.store.preferences().controls.wheels[0].slots[0],
            Some(WheelAction::Unavailable)
        );
        h.click(button);
        assert_eq!(h.store.preferences().controls.wheels[0].slots[0], action);
        drop(h.store);
        assert_eq!(
            PreferenceStore::load_from(path).preferences().controls.wheels[0].slots[0],
            action
        );
    }
}

#[test]
fn overflowing_wheel_tabs_scroll_with_keyboard_focus_and_keep_reset_in_place() {
    let mut h = Harness::new();
    // Profiles created before the creation limit can have more than three tabs.
    let mut wheels =
        String::from(r#"{"id":"default","name":"Default","slots":[null,null,null,null,null,null,null,null]}"#);
    for i in 1..12 {
        wheels.push_str(&format!(
            r#",{{"id":"w{i}","name":"Workspace {i}","slots":[null,null,null,null,null,null,null,null]}}"#
        ));
    }
    let path = h._folder.path().join("settings.json");
    std::fs::write(
        &path,
        format!(r#"{{"format":1,"controls":{{"version":2,"wheels":[{wheels}]}}}}"#),
    )
    .unwrap();
    h.store = PreferenceStore::load_from(path);
    h.click("Action wheel");
    h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert!(h.dialog.nav.in_content);
    h.window.resize(app_window::MIN_SIZE, 1., 1.);
    h.draw(vec![]);
    let widgets = h.draw(vec![]);
    let reset = find(&widgets, "Reset").rect;
    let tab = |widgets: &[app_window::test_support::Widget], name: &str| {
        widgets
            .iter()
            .find(|w| w.text == name && (w.rect.center().y - reset.center().y).abs() < 1.)
            .unwrap()
            .rect
    };
    let last = "Workspace 11";
    assert!(tab(&widgets, last).left() > reset.right());
    let mut reached = false;
    for _ in 0..48 {
        h.press(egui::Key::Tab, egui::Modifiers::NONE);
        let widgets = h.draw(vec![]);
        let current = find(&widgets, "Reset").rect;
        if tab(&widgets, last).right() <= current.left() {
            assert_eq!(current.right(), reset.right());
            reached = true;
            break;
        }
    }
    assert!(reached);
}

#[test]
fn selected_wheel_keeps_its_size_and_default_cursor_on_hover() {
    let mut h = Harness::new();
    let mut controls = app_preferences::Controls::default();
    controls.wheels.push(app_preferences::Wheel::empty("Desktop".into()));
    h.store.set_controls(controls);
    h.click("Action wheel");
    let widgets = h.draw(vec![]);
    let tab = |widgets: &[app_window::test_support::Widget], name: &str| {
        widgets
            .iter()
            .find(|w| w.text == name && w.rect.height() == 40.)
            .unwrap()
            .rect
    };
    let selected = tab(&widgets, "Default");
    let other = tab(&widgets, "Desktop");
    for (rect, cursor) in [
        (selected, egui::CursorIcon::Default),
        (other, egui::CursorIcon::PointingHand),
    ] {
        for _ in 0..2 {
            let output = h.window.run(pointer(rect.center(), None), |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            assert_eq!(output.cursor, cursor);
            assert_eq!(tab(&output.widgets, "Default"), selected);
            assert_eq!(tab(&output.widgets, "Desktop"), other);
        }
    }
}

#[test]
fn wheel_add_select_and_clear_follow_the_slot_and_category() {
    use app_preferences::{Wheel, WheelAction};
    let mut h = Harness::new();
    h.click("Action wheel");
    h.click("Add action to slot 2");
    h.click("Git");
    h.click("git pull");
    let mut expected = Wheel::DEFAULT_SLOTS;
    expected[1] = Some(WheelAction::GitPull);
    assert_eq!(h.store.preferences().controls.wheels[0].slots, expected);
    h.click("Right panel");
    assert!(
        h.draw(vec![])
            .iter()
            .any(|w| w.text == "Bottom panel" && w.rect.width() > 200.)
    );
    h.click("git pull");
    assert!(h.draw(vec![]).iter().any(|w| w.text == "git push"));
    h.click("Clear");
    assert_eq!(h.store.preferences().controls.wheels[0].slots, Wheel::DEFAULT_SLOTS);
    h.click("Cancel");
    h.click("git commit");
    assert_eq!(h.store.preferences().controls.wheels[0].slots, Wheel::DEFAULT_SLOTS);
}

#[test]
fn wheel_settings_targets_open_the_first_group_and_reveal_it_in_the_sidebar() {
    use app_preferences::SettingsCategory;

    let mut h = Harness::new();
    h.window.resize(app_window::MIN_SIZE, 1., 1.);
    for category in SettingsCategory::ALL.into_iter().rev() {
        h.dialog = Settings::open_at(h.window.context(), Id::unique("gear"), category);
        h.draw(vec![]);
        let widgets = h.draw(vec![]);
        let first = crate::sections::groups(category)[0];
        assert_eq!(h.dialog.nav.category, category);
        assert_eq!(h.dialog.nav.group, first);
        for key in [category.title(), first] {
            let row = widgets
                .iter()
                .filter(|w| w.text == Language::English.text(key))
                .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
                .unwrap();
            assert!(
                row.rect.top() >= 120. && row.rect.bottom() <= 360.,
                "{category:?} {row:?}"
            );
        }
    }
}

#[test]
fn wheel_settings_list_scrolls_with_focus_and_restores_the_assigned_destination() {
    use app_preferences::{SettingsCategory, WheelAction};
    use egui::{Key, Modifiers};

    let mut h = Harness::new();
    h.click("Action wheel");
    let settings_tab = |widgets: &[app_window::test_support::Widget]| {
        widgets
            .iter()
            .find(|w| w.text == "Settings" && w.rect.height() == 32.)
            .unwrap()
            .rect
    };
    let tab = settings_tab(&h.draw(vec![]));
    h.draw(pointer(tab.center(), Some(true)));
    h.draw(pointer(tab.center(), Some(false)));
    let row = |h: &mut Harness, label: &str| {
        h.draw(vec![])
            .into_iter()
            .find(|w| w.text == label && w.rect.height() == 40. && w.rect.width() > 250.)
            .unwrap()
            .rect
    };
    let appearance = row(&mut h, "Appearance");
    h.draw(pointer(appearance.center(), Some(true)));
    h.draw(pointer(appearance.center(), Some(false)));
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[0],
        Some(WheelAction::OpenSettings(SettingsCategory::Appearance))
    );

    h.draw(vec![
        Event::PointerMoved(appearance.center()),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -64.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
    ]);
    assert!(row(&mut h, "Appearance").top() < appearance.top());
    assert_eq!(settings_tab(&h.draw(vec![])), tab);

    h.click("Git");
    h.window.resize(app_window::MIN_SIZE, 1., 1.);
    h.draw(vec![]);
    let focused = (0..40).any(|_| {
        h.press(Key::Tab, Modifiers::NONE);
        let frame = h.window.run(vec![], |ui| {
            h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
        });
        let rect = settings_tab(&frame.widgets);
        frame
            .shapes
            .iter()
            .any(|item| matches!(&item.shape, Shape::Rect(r) if r.rect == rect && r.stroke.width == 1.))
    });
    assert!(focused);
    h.press(Key::Enter, Modifiers::NONE);
    for _ in 0..SettingsCategory::ALL.len() {
        h.press(Key::Tab, Modifiers::NONE);
    }
    let account = row(&mut h, "Account");
    let compact_tab = settings_tab(&h.draw(vec![]));
    assert!(
        account.top() > compact_tab.bottom() && account.bottom() <= 348.,
        "{compact_tab:?} {account:?}"
    );
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[0],
        Some(WheelAction::OpenSettings(SettingsCategory::Account))
    );
    h.window.resize(app_window::INITIAL_SIZE, 1., 1.);
    h.draw(vec![]);
    h.click("Right panel");
    let sector = h
        .draw(vec![])
        .into_iter()
        .find(|w| w.text == "Account" && w.rect.width() < 80.)
        .unwrap()
        .rect;
    h.draw(pointer(sector.center(), Some(true)));
    h.draw(pointer(sector.center(), Some(false)));
    let restored = row(&mut h, "Account");
    let tab = settings_tab(&h.draw(vec![]));
    assert!(
        (restored.bottom() - tab.bottom() - 184.).abs() < 1.,
        "{tab:?} {restored:?}"
    );
    h.click("Clear");
    assert_eq!(h.store.preferences().controls.wheels[0].slots[0], None);
}

#[test]
fn wheel_actions_and_selector_share_the_right_edge_at_every_layout_size() {
    let mut h = Harness::new();
    h.click("Action wheel");
    for size in [
        app_window::INITIAL_SIZE,
        vec2(1440., 960.),
        vec2(1082., 840.),
        app_window::MIN_SIZE,
    ] {
        h.window.resize(size, 1., 1.);
        h.draw(vec![]);
        let output = h.window.run(vec![], |ui| {
            h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
        });
        let reset = find(&output.widgets, "Reset").rect;
        let clear = find(&output.widgets, "Clear").rect;
        // Reset has 12 points of horizontal hit padding and Clear has 8.
        assert!(
            (reset.right() - 12. - (clear.right() - 8.)).abs() <= 1.,
            "{size:?} {reset:?} {clear:?}"
        );
        if size.x >= 1440. {
            let panel = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Rect(r) if r.corner_radius.nw == 17 && r.rect.height() == 292. => Some(r.rect),
                    _ => None,
                })
                .unwrap();
            assert!((panel.width() - 481.).abs() <= 1.);
            assert!((panel.right() - reset.right() - 7.).abs() <= 1.);
        }
    }
}

#[test]
fn wheel_editor_adapts_layout_cursors_and_search_across_sizes_and_themes() {
    use egui::CursorIcon;
    let mut h = Harness::new();
    h.draw(vec![]);
    let pos = pos2(106., 125.);
    h.draw(pointer(pos, Some(true)));
    h.draw(pointer(pos, Some(false)));
    h.draw(vec![Event::Text("terminal".to_owned())]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.draw(vec![]);
    assert_eq!(h.dialog.nav.group, Text::Wheels);

    for (size, stacked) in [(app_window::INITIAL_SIZE, false), (app_window::MIN_SIZE, true)] {
        h.window.resize(size, 1., 1.);
        for theme in [Theme::Dark, Theme::Light] {
            h.window.set_theme(theme);
            for lang in Language::ALL {
                let widgets = h.window.frame(vec![], |ui| {
                    h.dialog.show(ui.ctx(), view(&mut h.store, lang));
                });
                let cancel = find(&widgets, lang.text(Text::Cancel)).rect;
                let ide = find(&widgets, lang.text(Text::WheelIde)).rect;
                let clear = find(&widgets, lang.text(Text::ClearSlot)).rect;
                if stacked {
                    assert!(ide.top() > cancel.bottom(), "{size:?} {lang:?}");
                } else {
                    assert!(ide.left() > cancel.right(), "{size:?} {lang:?}");
                }
                assert!(clear.right() <= size.x - 24., "{size:?} {lang:?}");
            }
        }
    }

    h.window.resize(app_window::INITIAL_SIZE, 1., 1.);
    h.window.set_theme(Theme::Dark);
    let widgets = h.draw(vec![]);
    let action_row = |name: &str| {
        widgets
            .iter()
            .filter(|w| w.text == name && w.rect.height() == 40.)
            .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
            .unwrap()
            .rect
    };
    let cursor_at = |h: &mut Harness, pos| {
        h.window
            .run(pointer(pos, None), |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            })
            .cursor
    };
    assert_eq!(
        cursor_at(&mut h, find(&widgets, "IDE").rect.center()),
        CursorIcon::Default
    );
    assert_eq!(
        cursor_at(&mut h, find(&widgets, "Git").rect.center()),
        CursorIcon::PointingHand
    );
    assert_eq!(cursor_at(&mut h, action_row("Settings").center()), CursorIcon::Default);
    assert_eq!(
        cursor_at(&mut h, action_row("Left panel").center()),
        CursorIcon::PointingHand
    );
    assert_eq!(
        cursor_at(&mut h, find(&widgets, "Clear").rect.center()),
        CursorIcon::PointingHand
    );
    h.click("Cancel");
    let widgets = h.draw(vec![]);
    assert_eq!(
        cursor_at(&mut h, find(&widgets, "Clear").rect.center()),
        CursorIcon::Default
    );
    assert_eq!(
        cursor_at(&mut h, find(&widgets, "Cancel").rect.center()),
        CursorIcon::Default
    );
}

#[test]
fn wheel_editor_keyboard_navigation_skips_outer_surface_and_assigns_actions() {
    use app_design::theme::Accent;
    use app_preferences::WheelAction;
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.click("Action wheel");
    h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert!(h.dialog.nav.in_content);
    let default_tab = h
        .draw(vec![])
        .into_iter()
        .find(|w| w.text == "Default" && w.rect.height() == 40.)
        .unwrap()
        .rect;
    let bar_y = default_tab.bottom() - 4.;
    let accent = Accent::default().color(Theme::Dark);
    let mut on_default = false;
    for _ in 0..32 {
        h.press(Key::Tab, Modifiers::NONE);
        let output = h.window.run(vec![], |ui| {
            h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
        });
        if output.shapes.iter().any(|item| {
            matches!(&item.shape, Shape::LineSegment { points, stroke }
                if stroke.color == accent && (points[0].y - bar_y).abs() < 0.5 && (points[1].y - bar_y).abs() < 0.5)
        }) {
            on_default = true;
            break;
        }
    }
    assert!(on_default);
    // Tab past Add wheel directly onto slot 1 (Settings), then onto slot 2 (no ghost stop on outer wheel area).
    h.press(Key::Tab, Modifiers::NONE);
    h.press(Key::Tab, Modifiers::NONE);
    h.press(Key::Tab, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    // Slot 2 is empty; tab across slots 3..8, Cancel, IDE, Terminal, Git (Clear is disabled while slot 2 is empty).
    for _ in 0..10 {
        h.press(Key::Tab, Modifiers::NONE);
    }
    h.press(Key::Enter, Modifiers::NONE);
    // Tab past the Settings tab to the first Git action.
    h.press(Key::Tab, Modifiers::NONE);
    h.press(Key::Tab, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[1],
        Some(WheelAction::GitCommit)
    );
    // Picking another slot cancels an open Reset confirmation.
    h.click("Reset");
    assert_eq!(h.draw(vec![]).iter().filter(|w| w.text == "Cancel").count(), 2);
    h.click("Right panel");
    assert_eq!(h.draw(vec![]).iter().filter(|w| w.text == "Cancel").count(), 1);
}

#[test]
fn clearing_down_from_a_full_wheel_keeps_balanced_add_buttons_and_inserts_into_any_boundary() {
    use app_preferences::{Controls, Panel, Wheel, WheelAction};
    let mut h = Harness::new();
    let mut controls = Controls::default();
    let mut custom = Wheel::empty("Sara".into());
    custom.slots = [
        Some(WheelAction::Settings),
        Some(WheelAction::GitCommit),
        Some(WheelAction::Panel(Panel::Right)),
        Some(WheelAction::BunDev),
        Some(WheelAction::Panel(Panel::Bottom)),
        Some(WheelAction::CargoRun),
        Some(WheelAction::Panel(Panel::Left)),
        Some(WheelAction::GitPull),
    ];
    controls.wheels.push(custom);
    h.store.set_controls(controls);
    h.click("Action wheel");
    h.click_wheel_control("Sara");
    let plus_buttons = |h: &mut Harness| {
        h.draw(vec![])
            .into_iter()
            .filter(|w| w.text.starts_with("Add action to slot "))
            .collect::<Vec<_>>()
    };
    assert_eq!(plus_buttons(&mut h).len(), 0);
    for (label, expected_plus) in [
        ("git commit", 1),
        ("Right panel", 2),
        ("bun run dev", 3),
        ("Bottom panel", 4),
    ] {
        h.click(label);
        h.click("Clear");
        assert_eq!(plus_buttons(&mut h).len(), expected_plus);
    }
    // Click one of the '+' buttons between adjacent remaining actions and insert a 5th action.
    let fourth = plus_buttons(&mut h).pop().unwrap().rect.center();
    h.draw(pointer(fourth, Some(true)));
    h.draw(pointer(fourth, Some(false)));
    h.draw(vec![]);
    h.click("Git");
    h.click("git push");
    assert_eq!(
        h.store.preferences().controls.wheels[1].slots.iter().flatten().count(),
        5
    );
    assert_eq!(plus_buttons(&mut h).len(), 3);
}

#[test]
fn restoring_one_shortcut_preserves_other_changes_and_handles_a_transfer() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.click("Global");
    let left = Language::English.text(Text::ToggleLeft);
    let bottom = Language::English.text(Text::ToggleBottom);
    h.click(left);
    h.press(Key::R, Modifiers::ALT);
    let c = &h.store.preferences().controls;
    assert_eq!(c.wheels[0].shortcut, None);
    assert_eq!(c.panels[0].unwrap().key, 'R');
    assert_eq!(c.lookup(app_preferences::Controls::default_panels()[0].unwrap()), None);
    h.click(bottom);
    h.press(Key::Q, Modifiers::ALT);
    h.click(left);
    h.click(Language::English.text(Text::ResetShortcut));
    let c = &h.store.preferences().controls;
    assert_eq!(c.panels[0].unwrap().key, 'Q');
    assert_eq!(c.panels[1], None);
    assert_eq!(c.wheels[0].shortcut, None);
    h.click(bottom);
    h.press(Key::Backspace, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.panels,
        app_preferences::Controls::default_panels()
    );
}

#[test]
fn custom_tabs_keep_creation_order_and_have_no_move_buttons() {
    use app_preferences::{Binding, Controls, Wheel};
    let mut h = Harness::new();
    let mut c = Controls::default();
    c.wheels
        .extend(["First", "Second"].map(|name| Wheel::empty(name.into())));
    c.set_shortcut(Binding::Wheel(1), c.panels[0]);
    let saved = c.wheels[1].clone();
    h.store.set_controls(c);
    h.click("Action wheel");
    for name in ["First", "Second"] {
        h.click_wheel_control(name);
        let widgets = h.draw(vec![]);
        assert!(
            !widgets
                .iter()
                .any(|w| w.text.starts_with("Move wheel") || w.text == "←" || w.text == "→")
        );
        find(&widgets, Language::English.text(Text::RemoveWheel));
    }
    drop(h.store);
    let restored = PreferenceStore::load_from(h._folder.path().join("settings.json"));
    assert_eq!(restored.preferences().controls.wheels[1], saved);
}

#[test]
fn wheel_action_focus_marks_the_row_without_covering_the_assigned_color() {
    use app_design::theme::{Accent, Palette};
    use egui::{Key, Modifiers};
    for theme in [Theme::Dark, Theme::Light] {
        let mut h = Harness::new();
        h.window.set_theme(theme);
        h.click("Action wheel");
        h.press(Key::ArrowRight, Modifiers::NONE);
        let palette = Palette::for_theme(theme);
        let accent = Accent::default().color(theme);
        for (key, label, fill) in [
            (Key::ArrowDown, "Left panel", palette.control_pressed),
            (Key::ArrowUp, "Settings", palette.background.lerp_to_gamma(accent, 0.16)),
        ] {
            h.press(key, Modifiers::NONE);
            let output = h.window.run(vec![], |ui| {
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            let rects = output.shapes.iter().filter_map(|item| match &item.shape {
                Shape::Rect(r) => Some(r),
                _ => None,
            });
            let action = output
                .widgets
                .iter()
                .find(|w| w.text == label && w.rect.height() == 40.)
                .unwrap();
            assert!(
                rects
                    .clone()
                    .any(|r| r.rect.size() == vec2(3., 18.) && r.fill == accent && action.rect.contains_rect(r.rect))
            );
            let mut row = rects.filter(|r| r.rect == action.rect);
            assert_eq!(row.next().unwrap().fill, fill);
            assert!(row.next().is_none());
        }
    }
}

#[test]
fn arrows_browse_categories_and_rows_without_assigning_until_enter() {
    use app_preferences::{SettingsCategory, WheelAction};
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.click("Action wheel");
    h.press(Key::ArrowRight, Modifiers::NONE);
    let initial = h.store.preferences().controls.clone();
    h.press(Key::ArrowRight, Modifiers::NONE);
    find(&h.draw(vec![]), "cargo run");
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.store.preferences().controls, initial);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[0],
        Some(WheelAction::BunDev)
    );
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.press(Key::ArrowUp, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[0],
        Some(WheelAction::OpenSettings(SettingsCategory::Account))
    );
}

#[test]
fn sidebar_and_wheel_process_all_arrows_in_one_frame_in_order() {
    use crate::sections::Category;
    use app_preferences::{Panel, WheelAction};
    use egui::{Key::*, Modifiers};

    for size in [app_window::INITIAL_SIZE, app_window::MIN_SIZE] {
        let mut h = Harness::new();
        h.window.resize(size, 1., 1.);
        h.draw(vec![]);
        let initial = h.store.preferences().controls.clone();
        h.press_in_frame(&[ArrowDown, ArrowDown], Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Appearance);
        h.press_in_frame(&[ArrowUp, ArrowRight, ArrowDown, ArrowDown], Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Wheel);
        assert!(h.dialog.nav.in_content);
        h.draw(vec![]);
        assert_eq!(h.store.preferences().controls, initial);
        h.press(Enter, Modifiers::NONE);
        assert_eq!(
            h.store.preferences().controls.wheels[0].slots[0],
            Some(WheelAction::Panel(Panel::Bottom))
        );

        h.press_in_frame(&[ArrowRight, ArrowRight, ArrowUp], Modifiers::NONE);
        h.press(Enter, Modifiers::NONE);
        assert_eq!(
            h.store.preferences().controls.wheels[0].slots[0],
            Some(WheelAction::GitPush)
        );
    }
}

#[test]
fn returning_to_wheel_actions_keeps_the_unfinished_name_editable() {
    use egui::{Key, Modifiers};

    let mut h = Harness::new();
    h.click("Action wheel");
    h.click("Add wheel");
    h.draw(vec![Event::Text("Draft".into())]);
    h.click("Appearance");
    h.press(Key::ArrowUp, Modifiers::NONE);
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.press(Key::ArrowRight, Modifiers::NONE);
    find(&h.draw(vec![]), "cargo run");
    h.press(Key::Enter, Modifiers::NONE);
    let wheels = &h.store.preferences().controls.wheels;
    assert_eq!(wheels.len(), 1);
    assert_eq!(wheels[0].slots[0], Some(app_preferences::WheelAction::CargoRun));

    let field = h
        .draw(vec![])
        .into_iter()
        .filter(|w| w.role == egui::accesskit::Role::TextInput)
        .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .unwrap()
        .rect
        .center();
    h.draw(pointer(field, Some(true)));
    h.draw(pointer(field, Some(false)));
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(h.store.preferences().controls.wheels[1].name, "Draft");
}

#[test]
fn wheel_arrows_leave_name_edits_and_modified_keys_alone() {
    use egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.click("Action wheel");
    h.press(Key::ArrowRight, Modifiers::ALT);
    assert!(!h.draw(vec![]).iter().any(|w| w.text == "cargo run"));
    h.click("Add wheel");
    h.draw(vec![Event::Text("AC".into())]);
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.draw(vec![Event::Text("B".into())]);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(h.store.preferences().controls.wheels[1].name, "ABC");
}

#[test]
fn held_modifiers_preview_without_rejecting_or_assigning_a_shortcut() {
    use app_design::theme::Palette;
    use app_window::test_support::PRIMARY_MODIFIER;
    use egui::{Key, Modifiers};

    let event = |key, pressed, modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    };
    for theme in [Theme::Dark, Theme::Light] {
        let mut h = Harness::new();
        h.window.set_theme(theme);
        let left = Language::English.text(Text::ToggleLeft);
        let original = h.store.preferences().controls.clone();
        h.click("Global");
        h.click(left);
        h.press(Key::Q, PRIMARY_MODIFIER);
        assert!(find(&h.draw(vec![]), left).description.is_some());
        let muted = Palette::of(h.window.context()).muted;
        for (key, mods) in [
            (Key::AltLeft, Modifiers::ALT),
            (Key::AltRight, Modifiers::ALT),
            (Key::ControlLeft, Modifiers::CTRL),
            (Key::ControlRight, Modifiers::CTRL),
            (Key::ShiftLeft, Modifiers::SHIFT),
            (Key::ShiftRight, Modifiers::SHIFT),
            (Key::ShiftRight, Modifiers::CTRL | Modifiers::SHIFT),
        ] {
            let mut frame = |pressed, mods| {
                h.window
                    .run(vec![event(key, pressed, mods), Event::ModifiersChanged(mods)], |ui| {
                        assert!(!h.dialog.show(ui.ctx(), view(&mut h.store, Language::English)));
                    })
            };
            let held = frame(true, mods);
            let released = frame(false, Modifiers::NONE);
            let name = egui::ModifierNames::NAMES.format(&mods, cfg!(target_os = "macos"));
            for (out, label) in [(&held, name.as_str()), (&released, "…")] {
                let row = find(&out.widgets, left);
                assert!(row.description.is_none());
                assert!(
                    out.shapes.iter().any(|s| matches!(&s.shape,
                        Shape::Text(t) if row.rect.contains(t.pos) && t.galley.text() == label
                            && t.galley.job.sections[0].format.color == muted
                    )),
                    "{key:?} {label}"
                );
            }
            assert_eq!(h.store.preferences().controls, original);
        }
        h.draw(vec![
            event(Key::AltLeft, true, Modifiers::NONE),
            Event::ModifiersChanged(Modifiers::ALT),
            event(Key::D, true, Modifiers::ALT),
            event(Key::D, false, Modifiers::ALT),
            event(Key::AltLeft, false, Modifiers::ALT),
            Event::ModifiersChanged(Modifiers::NONE),
        ]);
        let saved = h.store.preferences().controls.panels[0].unwrap();
        assert!(saved.alt && saved.key == 'D');
        assert!(h.dialog.allows_start_menu(h.window.context()));
    }
}

#[test]
fn shortcut_warning_keeps_the_row_and_its_neighbor_in_place_until_the_next_attempt() {
    use app_preferences::Shortcut;
    use app_window::test_support::PRIMARY_MODIFIER;
    use egui::{Key, Modifiers, ViewportCommand};

    let mut h = Harness::new();
    let left = Language::English.text(Text::ToggleLeft);
    let next = Language::English.text(Text::ToggleBottom);
    let original = h.store.preferences().controls.clone();
    let chord = |key| {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: PRIMARY_MODIFIER | Modifiers::COMMAND,
            })
            .to_vec()
    };
    h.click("Global");
    h.click(left);
    let mut frame = |time, events| {
        h.window.run_at(time, events, |ui| {
            assert!(!h.dialog.show(ui.ctx(), view(&mut h.store, Language::English)));
        })
    };
    let before = frame(1., vec![]);
    let warning = frame(1.1, chord(Key::Q));
    let waiting = frame(3.5, vec![]);
    let after = frame(3.7, vec![]);
    let description = find(&warning.widgets, left).description.as_deref().unwrap();
    assert!(description.contains(&format!("{}+Q", Shortcut::PRIMARY)));
    assert_eq!(find(&waiting.widgets, left).description.as_deref(), Some(description));
    assert!(find(&after.widgets, left).description.is_none());
    assert!(!warning.commands.contains(&ViewportCommand::Close));
    for out in [&warning, &waiting, &after] {
        for name in [left, next] {
            assert_eq!(find(&before.widgets, name).rect, find(&out.widgets, name).rect);
        }
    }
    assert_eq!(h.store.preferences().controls, original);
    assert!(!h.dialog.allows_start_menu(h.window.context()));
    h.press(Key::F, PRIMARY_MODIFIER);
    assert_eq!(h.store.preferences().controls, original);
    h.press(Key::J, PRIMARY_MODIFIER);
    assert_eq!(h.store.preferences().controls.panels[0].unwrap().key, 'J');
    assert!(find(&h.draw(vec![]), left).description.is_none());

    h.click(left);
    for input in [Event::Copy, Event::Cut, Event::Paste("test".into())] {
        assert!(find(&h.draw(vec![input]), left).description.is_some());
    }
    h.press(Key::Escape, Modifiers::NONE);
    assert!(find(&h.draw(vec![]), left).description.is_none());
    assert_eq!(h.store.preferences().controls.panels[0].unwrap().key, 'J');
}

#[test]
fn sidebar_tab_selects_each_group_before_advancing_to_the_next_category() {
    use crate::sections::Category;
    use egui::{Key, Modifiers};
    for (theme, size) in [
        (Theme::Dark, app_window::INITIAL_SIZE),
        (Theme::Light, app_window::MIN_SIZE),
    ] {
        let mut h = Harness::new();
        h.window.set_theme(theme);
        h.window.resize(size, 1., 1.);
        h.draw(vec![]);
        for (category, group) in [
            (Category::Keys, Text::GlobalKeys),
            (Category::Keys, Text::FixedKeys),
            (Category::Wheel, Text::Wheels),
            (Category::Wheel, Text::WheelKey),
            (Category::Appearance, Text::SetupTheme),
            (Category::Appearance, Text::AccentColor),
            (Category::Appearance, Text::Typography),
            (Category::Appearance, Text::Motion),
            (Category::Audio, Text::Music),
            (Category::Audio, Text::Effects),
            (Category::Audio, Text::Voice),
            (Category::Chat, Text::SendMessage),
            (Category::Pet, Text::Gallery),
            (Category::Pet, Text::Customize),
            (Category::Pet, Text::Behavior),
            (Category::General, Text::SetupLanguage),
            (Category::General, Text::Startup),
            (Category::General, Text::Updates),
            (Category::Account, Text::Profile),
            (Category::Account, Text::SetupSession),
            (Category::Keys, Text::Agents),
        ] {
            h.press(Key::Tab, Modifiers::NONE);
            h.draw(vec![]);
            assert_eq!((h.dialog.nav.category, h.dialog.nav.group), (category, group));
            assert!(!h.dialog.nav.in_content);
        }
        h.press_in_frame(&[Key::ArrowDown, Key::ArrowDown, Key::ArrowLeft], Modifiers::NONE);
        h.press(Key::Tab, Modifiers::NONE);
        assert_eq!(h.dialog.nav.group, Text::SetupTheme);
        h.press_in_frame(&[Key::Tab, Key::Tab], Modifiers::NONE);
        assert_eq!(h.dialog.nav.group, Text::Typography);
        h.press(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(h.dialog.nav.group, Text::Music);
    }
}

#[test]
fn sidebar_arrows_switch_collapse_enter_content_and_escape_in_two_steps() {
    use crate::sections::Category;
    use app_design::theme::Accent;
    use egui::{Key, Modifiers};

    for theme in [Theme::Dark, Theme::Light] {
        let mut h = Harness::new();
        h.window.set_theme(theme);
        assert_eq!(h.dialog.nav.category, Category::Keys);
        assert!(!h.dialog.nav.in_content);

        // Two Down presses pass straight through Action wheel into Appearance without getting trapped.
        h.press(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Wheel);
        assert!(!h.dialog.nav.in_content);
        find(&h.draw(vec![]), Language::English.text(Text::WheelIde));
        h.press(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Appearance);
        assert!(!h.dialog.nav.in_content);
        find(&h.draw(vec![]), Language::English.text(Text::SystemTheme));

        // Up returns to Action wheel; Left collapses its subgroups; Right expands and enters Available actions.
        h.press(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Wheel);
        h.press(Key::ArrowLeft, Modifiers::NONE);
        assert!(!h.dialog.nav.in_content);
        assert!(
            !h.draw(vec![])
                .iter()
                .any(|w| w.role == egui::accesskit::Role::Button && w.text == "My wheels")
        );

        let accent = Accent::Blue.color(theme);
        let inspect = |h: &mut Harness| {
            let output = h.window.run(vec![], |ui| {
                Accent::Blue.apply(ui.ctx());
                h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
            });
            let row = output
                .widgets
                .iter()
                .filter(|w| w.text == "Action wheel")
                .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
                .unwrap()
                .rect;
            let action = output
                .widgets
                .iter()
                .find(|w| w.text == "Settings" && w.rect.height() == 40.)
                .unwrap()
                .rect;
            let sidebar_marker = output.shapes.iter().find_map(|item| match &item.shape {
                Shape::Rect(r) if r.rect.size() == vec2(3., 18.) && row.contains_rect(r.rect) => Some(r.fill),
                _ => None,
            });
            let action_marker = output.shapes.iter().find_map(|item| match &item.shape {
                Shape::Rect(r) if r.rect.size() == vec2(3., 18.) && action.contains_rect(r.rect) => Some(r.fill),
                _ => None,
            });
            let has_gradient = output.shapes.iter().any(|item| match &item.shape {
                Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() => mesh.calc_bounds() == row,
                _ => false,
            });
            (sidebar_marker, action_marker, has_gradient)
        };

        assert_eq!(inspect(&mut h), (Some(accent), None, true));

        h.press(Key::ArrowRight, Modifiers::NONE);
        assert!(h.dialog.nav.in_content);
        find(&h.draw(vec![]), "My wheels");
        assert_eq!(inspect(&mut h), (Some(accent.gamma_multiply(0.4)), Some(accent), true));

        // First Escape returns to the sidebar without closing Settings; second Escape closes Settings.
        h.press(Key::Escape, Modifiers::NONE);
        assert!(!h.dialog.closing);
        assert!(!h.dialog.nav.in_content);
        assert_eq!(inspect(&mut h), (Some(accent), None, true));

        // Up from Keys wraps to Account and Down wraps back to Keys.
        h.press(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Keys);
        h.press(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Account);
        h.press(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(h.dialog.nav.category, Category::Keys);

        h.press(Key::Escape, Modifiers::NONE);
        assert!(h.dialog.closing);
    }
}

#[test]
fn wheel_slot_clicks_tabs_clear_and_sidebar_clicks_keep_pane_focus_consistent() {
    use crate::sections::Category;
    use app_preferences::{Panel, WheelAction};
    use egui::{Key, Modifiers};

    let mut h = Harness::new();
    h.click("Action wheel");
    assert!(!h.dialog.nav.in_content);

    // Clicking a wheel position enters Available actions directly.
    h.click("Add action to slot 2");
    assert!(h.dialog.nav.in_content);
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[1],
        Some(WheelAction::CargoRun)
    );

    // Clicking a category tab leaves no focus ring on the tab and keeps arrow navigation active.
    h.click("Git");
    let frame = h.window.run(vec![], |ui| {
        h.dialog.show(ui.ctx(), view(&mut h.store, Language::English));
    });
    let git_tab = find(&frame.widgets, "Git").rect;
    assert!(
        !frame
            .shapes
            .iter()
            .any(|item| matches!(&item.shape, Shape::Rect(r) if r.rect == git_tab && r.stroke.width == 1.))
    );
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[1],
        Some(WheelAction::GitCommit)
    );

    // Clicking Clear keeps Available actions active for arrow navigation.
    h.click("Clear");
    assert!(h.dialog.nav.in_content);
    assert_eq!(h.store.preferences().controls.wheels[0].slots[1], None);
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[1],
        Some(WheelAction::GitCommit)
    );

    // Clicking back on the active sidebar category returns arrow focus to the sidebar without getting stuck.
    h.click("Action wheel");
    assert!(!h.dialog.nav.in_content);
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.dialog.nav.category, Category::Appearance);

    // Clicking sidebar search and then clicking in Action wheel content moves pane focus to content cleanly.
    h.click("Action wheel");
    let search_pos = h
        .draw(vec![])
        .into_iter()
        .find(|w| w.role == egui::accesskit::Role::TextInput)
        .unwrap()
        .rect
        .center();
    h.draw(pointer(search_pos, Some(true)));
    h.draw(pointer(search_pos, Some(false)));
    assert!(h.window.context().text_edit_focused());
    assert!(!h.dialog.nav.in_content);
    h.click("Right panel");
    assert!(h.dialog.nav.in_content);
    h.press(Key::ArrowUp, Modifiers::NONE);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.store.preferences().controls.wheels[0].slots[2],
        Some(WheelAction::Panel(Panel::Bottom))
    );
}

#[test]
fn settings_navigation_respects_text_fields_popups_theme_cards_and_disabled_groups() {
    use crate::sections::Category;
    use app_preferences::ThemeChoice;
    use egui::{Key, Modifiers};

    let mut h = Harness::new();
    h.draw(vec![]);

    // Sidebar search owns arrow keys while focused or filtering.
    let search_pos = h
        .draw(vec![])
        .into_iter()
        .filter(|w| w.role == egui::accesskit::Role::TextInput)
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .unwrap()
        .rect
        .center();
    h.draw(pointer(search_pos, Some(true)));
    h.draw(pointer(search_pos, Some(false)));
    assert!(h.window.context().text_edit_focused());
    h.draw(vec![Event::Text("tem".into())]);
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.draw(vec![Event::Text("r".into())]);
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(h.dialog.nav.category, Category::Keys);
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(h.dialog.nav.category, Category::Wheel);
    assert!(!h.dialog.nav.in_content);

    // Modified arrows inside Available actions are ignored, and Escape after Add wheel stays in content.
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert!(h.dialog.nav.in_content);
    h.press(Key::ArrowRight, Modifiers::ALT);
    assert!(!h.draw(vec![]).iter().any(|w| w.text == "cargo run"));
    h.click("Add wheel");
    h.press(Key::Escape, Modifiers::NONE);
    assert!(!h.dialog.closing);
    assert!(h.dialog.nav.in_content);
    h.press(Key::ArrowRight, Modifiers::NONE);
    find(&h.draw(vec![]), "cargo run");

    // Entering Appearance focuses Theme cards and keeps Left/Right cycling theme cards.
    h.press(Key::Escape, Modifiers::NONE);
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.dialog.nav.category, Category::Appearance);
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert!(h.dialog.nav.in_content);
    assert_eq!(h.store.preferences().theme, ThemeChoice::System);
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(h.store.preferences().theme, ThemeChoice::Light);

    // Opening a Typography ComboBox lets Escape dismiss only the popup before returning to sidebar.
    h.window.run(vec![], |ui| {
        app_design::theme::fonts::install(ui.ctx(), Default::default());
    });
    h.click("Default");
    find(&h.draw(vec![]), "JetOcean");
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.dialog.nav.category, Category::Appearance);
    h.press(Key::Escape, Modifiers::NONE);
    assert!(!h.dialog.closing);
    assert!(h.dialog.nav.in_content);
    assert!(!h.draw(vec![]).iter().any(|w| w.text == "JetOcean"));
    h.press(Key::Escape, Modifiers::NONE);
    assert!(!h.dialog.closing);
    assert!(!h.dialog.nav.in_content);

    // Entering a group with no enabled focusable controls does not leak focus onto the close button.
    h.click("Pet");
    h.click("Behavior");
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert!(h.dialog.nav.in_content);
    assert_eq!(h.window.context().memory(|m| m.focused()), None);
}
