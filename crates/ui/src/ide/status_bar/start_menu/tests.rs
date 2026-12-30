use super::*;
use crate::ide::{
    Ide,
    status_bar::{MenuShortcut, StatusBar},
};
use crate::test_support::{Output, Window, find, press};
use app_window::test_support::pointer;
use egui::{Event, Modifiers, Pos2, Theme, vec2};

#[test]
fn logo_stays_white_and_centered_on_the_selected_accent() {
    use app_design::theme::Accent;
    let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
        window.resize(size * scale, scale, 1.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            let output = window.run(vec![], |ui| {
                Accent::Green.apply(ui.ctx());
                bar.show(ui, None, Language::English, None, Default::default());
            });
            assert!(
                !output
                    .widgets
                    .iter()
                    .any(|w| w.text == Language::English.text(Text::Wheel))
            );
            let id = bar.start_menu.logo.as_ref().unwrap().id();
            let logo = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Mesh(mesh) if mesh.texture_id == id => {
                        assert!(mesh.vertices.iter().all(|v| v.color == egui::Color32::WHITE));
                        Some(mesh.calc_bounds())
                    }
                    _ => None,
                })
                .unwrap();
            let square = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Rect(r) if r.rect.width() == r.rect.height() && r.rect.contains_rect(logo) => {
                        assert_eq!(
                            r.fill,
                            Accent::Green.color(theme).lerp_to_gamma(egui::Color32::BLACK, 0.18)
                        );
                        Some(r.rect)
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(square.left_bottom(), window.screen().left_bottom());
            assert_eq!(square.center(), logo.center());
        }
    }
}

#[derive(Default)]
struct Harness {
    ide: Ide,
    controls: app_preferences::Controls,
}

impl Harness {
    fn draw(&mut self, window: &Window, language: Language, events: Vec<Event>) -> Output {
        window.run(events, |ui| {
            let mut menu = MenuShortcut {
                key: self.controls.start_menu,
                pressed: false,
            };
            self.ide.handle_shortcuts(ui.ctx(), &self.controls, &mut menu);
            self.ide.status_bar.show(ui, None, language, None, menu);
            self.ide
                .show_mini_apps(ui, language, None, app_design::motion::MotionPreference::Reduced);
        })
    }

    fn click(&mut self, window: &Window, pos: Pos2) -> Output {
        for down in [true, false] {
            self.draw(window, Language::English, pointer(pos, Some(down)));
        }
        self.draw(window, Language::English, vec![])
    }
}

#[test]
fn launch_from_list_pin_and_recent_returns_to_the_closed_start_menu() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut h = Harness::default();
    let first = h.draw(&window, Language::English, vec![]);
    let logo = find(&first.widgets, "Mini Apps").rect.center();
    let opened = h.click(&window, logo);
    let pin = find(&opened.widgets, "Pin Notes").rect.center();
    let mut menu = h.click(&window, pin);
    find(&menu.widgets, "Unpin Notes");
    assert!(h.ide.mini_app.is_none());
    for app in MiniApp::ALL.into_iter().filter(|a| !a.available()) {
        let name = app.name(Language::English);
        let point = find(&menu.widgets, &format!("{name} · Coming soon")).rect.center();
        menu = h.click(&window, point);
        assert!(h.ide.mini_app.is_none());
        assert!(h.ide.status_bar.start_menu_open());
        assert!(!menu.widgets.iter().any(|w| w.text == format!("Pin {name}")));
    }
    for (name, occurrence) in [("Notes", 0), ("Notes", 1), ("Notes", 2)] {
        let target = menu
            .widgets
            .iter()
            .filter(|w| w.text == name)
            .nth(occurrence)
            .unwrap()
            .rect;
        let modal = h.click(&window, target.center());
        assert!(h.ide.mini_app.is_some(), "{name}");
        assert!(!h.ide.status_bar.start_menu_open());
        let close = find(&modal.widgets, "Close").rect;
        assert!(close.center().x > window.screen().width() * 0.9);
        h.click(&window, logo);
        assert!(h.ide.mini_app.is_some());
        assert!(!h.ide.status_bar.start_menu_open());
        h.click(&window, close.center());
        let closed = h.draw(&window, Language::English, vec![]);
        assert!(!logo_has_ring(&closed, logo));
        assert!(h.ide.mini_app.is_none());
        assert!(!h.ide.status_bar.start_menu_open());
        menu = h.click(&window, logo);
    }
    let lists = &h.ide.status_bar.start_menu.lists;
    assert_eq!(lists.pinned, [MiniApp::Notes]);
    assert_eq!(lists.recent, [MiniApp::Notes]);
    h.click(&window, pin);
    assert!(h.ide.status_bar.start_menu.lists.pinned.is_empty());
    assert!(h.ide.status_bar.start_menu_open());
}

#[test]
fn start_menu_fits_and_tracks_the_status_bar_during_resize() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut h = Harness::default();
    let first = h.draw(&window, Language::English, vec![]);
    h.click(&window, find(&first.widgets, "Mini Apps").rect.center());
    for app in MiniApp::ALL {
        h.ide.status_bar.start_menu.lists.opened(app);
        h.ide.status_bar.start_menu.lists.toggle_pin(app);
    }
    for language in Language::ALL {
        for theme in [Theme::Light, Theme::Dark] {
            window.set_theme(theme);
            for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
                window.resize(size * scale, scale, 1.);
                let output = h.draw(&window, language, vec![]);
                let rect = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Rect(r)
                            if r.corner_radius.nw == 14 && r.fill != Color32::TRANSPARENT && r.blur_width == 0. =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(window.screen().contains_rect(rect));
                assert!((rect.left_bottom() - (window.screen().left_bottom() + vec2(8., -32.))).length() < 1.);
                for app in MiniApp::ALL {
                    let buttons: Vec<_> = output
                        .widgets
                        .iter()
                        .filter(|w| w.text.starts_with(app.name(language)))
                        .collect();
                    assert_eq!(buttons.len(), if app.available() { 3 } else { 1 });
                    for button in buttons {
                        assert!(rect.contains_rect(button.rect), "{:?} {:?}", rect, button.rect);
                    }
                }
            }
        }
    }
}

fn logo_has_ring(output: &Output, logo: Pos2) -> bool {
    output.shapes.iter().any(|item| {
        matches!(&item.shape,
            egui::Shape::Rect(r) if r.rect.center() == logo && r.stroke.color == Color32::WHITE
        )
    })
}

#[test]
fn physical_backquote_toggles_once_per_press_and_focuses_the_first_app() {
    let event = |pressed| Event::Key {
        key: Key::Pipe,
        physical_key: Some(Key::Backtick),
        pressed,
        repeat: false,
        modifiers: app_window::test_support::PRIMARY_MODIFIER | Modifiers::ALT,
    };
    for (size, theme) in [(crate::MIN_SIZE, Theme::Light), (crate::INITIAL_SIZE, Theme::Dark)] {
        let window = Window::new(size, 1., 1.);
        window.set_theme(theme);
        let mut h = Harness::default();
        let lang = Language::English;
        let initial = h.draw(&window, lang, vec![]);
        let logo = find(&initial.widgets, "Mini Apps").rect.center();
        h.draw(&window, lang, vec![event(true)]);
        let held = h.draw(&window, lang, vec![event(true), event(false)]);
        let check_highlight = |output: &Output, name: &str| {
            let row = find(&output.widgets, name).rect;
            let fill = app_design::theme::Palette::for_theme(theme).control_hover;
            let mut highlighted = false;
            for item in &output.shapes {
                if let egui::Shape::Rect(r) = &item.shape
                    && r.rect == row
                {
                    assert_eq!(r.stroke.width, 0., "{name}");
                    highlighted |= r.fill == fill;
                }
            }
            assert!(highlighted, "{name}");
        };
        check_highlight(&held, "Notes");
        h.draw(&window, lang, press(Key::ArrowDown));
        assert!(h.ide.mini_app.is_none());
        assert!(h.ide.status_bar.start_menu_open());
        h.draw(&window, lang, vec![event(true), event(false)]);
        assert!(!h.ide.status_bar.start_menu_open());
        assert!(!logo_has_ring(&h.draw(&window, lang, vec![]), logo));

        h.draw(&window, lang, vec![event(true), event(false)]);
        h.draw(&window, lang, vec![]);
        h.draw(&window, lang, press(Key::Enter));
        assert!(h.ide.mini_app.is_some());
        let dialog = h.draw(&window, lang, vec![event(true), event(false)]);
        assert!(!h.ide.status_bar.start_menu_open());
        h.click(&window, find(&dialog.widgets, "Close").rect.center());
        assert!(h.ide.mini_app.is_none());
        h.controls.start_menu = None;
        h.draw(&window, lang, vec![event(true), event(false)]);
        assert!(!h.ide.status_bar.start_menu_open());
    }
}

#[test]
fn start_menu_dismissal_and_keyboard_activation() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut h = Harness::default();
    let first = h.draw(&window, Language::English, vec![]);
    let logo = find(&first.widgets, "Mini Apps").rect.center();
    h.draw(&window, Language::English, press(Key::Tab));
    let focused = h.draw(&window, Language::English, press(Key::Tab));
    assert!(logo_has_ring(&focused, logo));
    for pos in [logo, window.screen().right_top() + vec2(-60., 60.)] {
        h.click(&window, logo);
        assert!(h.ide.status_bar.start_menu_open());
        h.click(&window, pos);
        assert!(!h.ide.status_bar.start_menu_open());
    }
    let opened = h.click(&window, logo);
    let opener = h.ide.status_bar.start_menu.trigger.as_ref().unwrap().id;
    let dismissed = h.click(&window, find(&opened.widgets, "Close").rect.center());
    assert!(!logo_has_ring(&dismissed, logo));
    assert!(!h.ide.status_bar.start_menu_open());
    let mut key = |key| {
        h.draw(&window, Language::English, press(key));
        h.draw(&window, Language::English, vec![])
    };
    find(&key(Key::Enter).widgets, "Notes");
    let closed = key(Key::Escape);
    assert!(!logo_has_ring(&closed, logo));
    assert!(!closed.widgets.iter().any(|w| w.text == "Notes"));
    find(&key(Key::Enter).widgets, "Notes");
    let dialog = key(Key::Enter);
    assert!(find(&dialog.widgets, "Close").rect.center().x > 1000.);
    key(Key::Escape);
    assert!(window.context().memory(|m| m.has_focus(opener)));
    assert!(h.ide.mini_app.is_none());
    assert!(!h.ide.status_bar.start_menu_open());
}

#[test]
fn notes_accepts_typing_switches_notes_and_dismisses_inner_menus_first() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut h = Harness::default();
    let lang = Language::English;
    let initial = h.draw(&window, lang, vec![]);
    let opened = h.click(&window, find(&initial.widgets, "Mini Apps").rect.center());
    let empty = h.click(&window, find(&opened.widgets, "Notes").rect.center());
    h.click(&window, find(&empty.widgets, "New note").rect.center());
    h.draw(&window, lang, vec![Event::Text("First".into())]);
    h.draw(&window, lang, press(Key::Enter));
    h.draw(&window, lang, vec![]);
    let written = h.draw(&window, lang, vec![Event::Text("# First".into())]);
    find(&written.widgets, "First");
    h.click(&window, find(&written.widgets, "New note").rect.center());
    let form = h.draw(&window, lang, vec![Event::Text("Second".into())]);
    let second = h.click(&window, find(&form.widgets, "Create").rect.center());
    let title = second
        .widgets
        .iter()
        .find(|w| w.description.as_deref() == Some("My notes"))
        .unwrap();
    let list = h.click(&window, title.rect.center());
    let original = h.click(&window, find(&list.widgets, "First").rect.center());
    find(&original.widgets, "# First");
    let actions = h.click(&window, find(&original.widgets, "File actions").rect.center());
    find(&actions.widgets, "Delete");
    h.draw(&window, lang, press(Key::Escape));
    let closed = h.draw(&window, lang, vec![]);
    assert!(h.ide.mini_app.is_some());
    assert!(!closed.widgets.iter().any(|w| w.text == "Delete"));
    h.draw(&window, lang, press(Key::Escape));
    h.draw(&window, lang, vec![]);
    assert!(h.ide.mini_app.is_none());
}

#[test]
fn closing_notes_by_pointer_or_escape_starts_a_new_undo_history() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut h = Harness::default();
    let lang = Language::English;
    let initial = h.draw(&window, lang, vec![]);
    let logo = find(&initial.widgets, "Mini Apps").rect.center();
    let open = |h: &mut Harness| {
        let menu = h.click(&window, logo);
        h.click(&window, find(&menu.widgets, "Notes").rect.center())
    };
    let empty = open(&mut h);
    h.click(&window, find(&empty.widgets, "New note").rect.center());
    h.draw(&window, lang, vec![Event::Text("Example".into())]);
    h.draw(&window, lang, press(Key::Enter));
    h.draw(&window, lang, vec![]);

    for (escape, expected) in [(false, "a"), (true, "aa")] {
        let edited = h.draw(&window, lang, vec![Event::Text("a".into())]);
        find(&edited.widgets, expected);
        if escape {
            h.draw(&window, lang, press(Key::Escape));
        } else {
            h.click(&window, find(&edited.widgets, "Close").rect.center());
        }
        h.draw(&window, lang, vec![]);
        assert!(h.ide.mini_app.is_none());
        open(&mut h);
        let mut undo = press(Key::Z);
        if let Event::Key { modifiers, .. } = &mut undo[0] {
            *modifiers = Modifiers::COMMAND;
        }
        h.draw(&window, lang, undo);
        find(&h.draw(&window, lang, vec![]).widgets, expected);
    }
}

#[test]
fn reopening_notes_from_the_keyboard_does_not_edit_the_document() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut h = Harness::default();
    let lang = Language::English;
    let initial = h.draw(&window, lang, vec![]);
    let logo = find(&initial.widgets, "Mini Apps").rect.center();
    let menu = h.click(&window, logo);
    let empty = h.click(&window, find(&menu.widgets, "Notes").rect.center());
    h.click(&window, find(&empty.widgets, "New note").rect.center());
    h.draw(&window, lang, vec![Event::Text("Example".into())]);
    let release = |key| Event::Key {
        key,
        physical_key: None,
        modifiers: Modifiers::NONE,
        pressed: false,
        repeat: false,
    };
    h.draw(&window, lang, press(Key::Enter));
    h.draw(&window, lang, vec![release(Key::Enter)]);
    h.draw(&window, lang, vec![]);
    let body = "# Heading\nText";
    h.draw(&window, lang, vec![Event::Text(body.into())]);
    h.draw(&window, lang, press(Key::ArrowLeft));
    let shortcut = |pressed| Event::Key {
        key: Key::Backtick,
        physical_key: Some(Key::Backtick),
        modifiers: app_window::test_support::PRIMARY_MODIFIER | Modifiers::ALT,
        pressed,
        repeat: false,
    };
    for key in [Key::Enter, Key::Space, Key::Enter] {
        let dialog = h.draw(&window, lang, vec![]);
        h.click(&window, find(&dialog.widgets, "Close").rect.center());
        assert!(h.ide.mini_app.is_none());
        h.draw(&window, lang, vec![shortcut(true), shortcut(false)]);
        h.draw(&window, lang, vec![]);
        assert!(h.ide.status_bar.start_menu_open());
        let mut activate = press(key);
        if key == Key::Space {
            activate.push(Event::Text(" ".into()));
        }
        h.draw(&window, lang, activate.clone());
        assert!(h.ide.mini_app.is_some());
        h.draw(&window, lang, activate);
        let opened = h.draw(&window, lang, vec![release(key)]);
        let editor = opened
            .widgets
            .iter()
            .find(|w| w.role == egui::accesskit::Role::MultilineTextInput)
            .unwrap();
        assert_eq!(editor.text, body, "{key:?}");
    }
    let typed = h.draw(&window, lang, vec![Event::Text("!".into())]);
    find(&typed.widgets, "# Heading\nTex!t");
    h.draw(&window, lang, press(Key::Enter));
    let mut space = press(Key::Space);
    space.push(Event::Text(" ".into()));
    let edited = h.draw(&window, lang, space);
    find(&edited.widgets, "# Heading\nTex!\n t");
}

#[test]
fn ctrl_delete_reaches_notes_instead_of_closing_the_project() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut h = Harness::default();
    let lang = Language::English;
    let initial = h.draw(&window, lang, vec![]);
    let opened = h.click(&window, find(&initial.widgets, "Mini Apps").rect.center());
    let empty = h.click(&window, find(&opened.widgets, "Notes").rect.center());
    h.click(&window, find(&empty.widgets, "New note").rect.center());
    h.draw(&window, lang, vec![Event::Text("Example".into())]);
    h.draw(&window, lang, press(Key::Enter));
    h.draw(&window, lang, vec![]);
    h.draw(&window, lang, vec![Event::Text("one two".into())]);
    h.draw(&window, lang, press(Key::Home));
    let mut delete = press(Key::Delete);
    if let Event::Key { modifiers, .. } = &mut delete[0] {
        *modifiers = Modifiers::CTRL;
    }
    let (_dir, project) = crate::ide::tests::active_project();
    window.frame(delete, |ui| {
        assert!(h.ide.workspace_shortcut(ui.ctx(), &project).is_none());
        assert!(ui.input(|i| i.key_pressed(Key::Delete)));
        h.ide
            .show_mini_apps(ui, lang, None, app_design::motion::MotionPreference::Reduced);
    });
    let edited = h.draw(&window, lang, vec![]);
    assert!(h.ide.mini_app.is_some());
    find(&edited.widgets, " two");
}
