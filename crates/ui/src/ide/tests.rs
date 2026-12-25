use super::*;
use crate::test_support::{Window, find};
use egui::{Event, Modifiers, PointerButton, Theme};

#[test]
fn selection_reaches_the_workspace_and_right_panel_and_survives_resize() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let initial = window.frame(vec![], |ui| {
        ide.show_workspace(ui, Language::English);
    });
    let pos = find(&initial, "Second item").rect.center();
    window.frame(vec![Event::PointerMoved(pos)], |ui| {
        ide.show_workspace(ui, Language::English);
    });
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        window.frame(vec![event], |ui| {
            ide.show_workspace(ui, Language::English);
        });
    }
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        window.resize(size, 1., 1.);
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(ui, Language::English);
        });
        let left = find(&widgets, "Second item").rect;
        let center = find(&widgets, "Second item is open").rect;
        let right = find(&widgets, "Selected: Second item").rect;
        assert!(left.right() <= center.left() && center.right() <= right.left());
    }
}

#[test]
fn closed_menu_keeps_update_checks_out_of_the_workspace() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let language = Language::English;
    let label = language.text(Text::CheckForUpdates);
    let folder = tempfile::tempdir().unwrap();
    let mut store = app_preferences::PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut ide = Ide::default();
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        for enabled in [false, true] {
            let mut updates = enabled.then(Updates::new);
            let widgets = window.frame(vec![], |ui| {
                ide.show(
                    ui,
                    None,
                    updates.as_mut(),
                    language,
                    MotionPreference::Reduced,
                    &mut store,
                );
            });
            assert!(!widgets.iter().any(|widget| widget.text == label));
        }
    }
}

#[test]
fn workspace_wheel_switches_tabs_ignores_unavailable_actions_and_dispatches_a_panel() {
    use app_action_wheel::Outcome;
    use app_preferences::{Controls, Panel, WheelAction};
    use app_window::test_support::pointer;
    let language = Language::Spanish;
    let mut controls = Controls::default();
    controls.wheels.push(app_preferences::Wheel {
        slots: controls.wheels[0].slots,
        ..app_preferences::Wheel::empty("Mobile".into())
    });
    controls.wheels[1].slots[0] = Some(WheelAction::BunDev);
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let window = Window::new(size, 1., 1.);
        let mut index = 0;
        let mut draw = |events| {
            let mut result = Outcome::Open;
            let widgets = window.frame(events, |ui| {
                result = app_action_wheel::show(ui.ctx(), language, &controls.wheels, &mut index);
            });
            (widgets, result)
        };
        draw(vec![]);
        draw(vec![]);
        let mut click = |label: &str| {
            let widgets = draw(vec![]).0;
            let rect = find(&widgets, label).rect;
            assert!(window.screen().contains_rect(rect), "{size:?} {label} {rect:?}");
            draw(pointer(rect.center(), Some(true)));
            draw(pointer(rect.center(), Some(false))).1
        };
        assert_eq!(click("Mobile"), Outcome::Open);
        assert_eq!(click("bun run dev"), Outcome::Open);
        assert_eq!(
            click(language.text(Text::LeftPanel)),
            Outcome::Run(WheelAction::Panel(Panel::Left))
        );
    }
}
