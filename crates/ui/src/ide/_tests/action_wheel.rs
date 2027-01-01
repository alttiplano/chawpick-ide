use super::*;
use crate::ide::shortcuts;

#[test]
fn assigned_wheels_open_from_a_text_field_without_typing_the_trigger() {
    let mut controls = Controls::default();
    controls.wheels.push(Wheel::empty("Custom".into()));
    controls.set_shortcut(Binding::Wheel(1), app_settings::shortcut(Key::B, None, Modifiers::ALT));

    for (key, name) in [(Key::R, "Default"), (Key::B, "Custom")] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut ide = Ide::default();
        let mut draft = String::from("draft");
        window.frame(vec![], |ui| {
            ui.text_edit_singleline(&mut draft).request_focus();
        });
        assert!(window.context().text_edit_focused());
        let mut draw = |events| {
            window.frame(events, |ui| {
                ide.handle_shortcuts(ui.ctx(), &controls, &mut Default::default());
                ui.text_edit_singleline(&mut draft);
                ide.show_wheel(ui.ctx(), Language::English, MotionPreference::Reduced, &controls.wheels);
            })
        };
        let mut events = alt_press(key);
        events.push(Event::Text(key.name().to_lowercase()));
        draw(events.clone());
        find(&draw(events), name);
        draw(vec![Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::ALT,
        }]);
        assert!(ide.wheel.is_none());
        assert_eq!(draft, "draft");
    }
}

#[test]
fn wheel_opens_appearance_at_theme_and_keeps_the_original_settings_entry() {
    use app_preferences::SettingsCategory;
    use app_window::test_support::pointer;
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let language = Language::English;
    let motion = MotionPreference::Reduced;
    for (action, expected) in [
        (
            WheelAction::OpenSettings(SettingsCategory::Appearance),
            Text::SystemTheme,
        ),
        (WheelAction::Settings, Text::ResetKeys),
    ] {
        let mut wheel = Wheel::default();
        let mut ide = Ide {
            wheel: Some(app_action_wheel::Session::hold(
                0,
                Key::R,
                wheel.shortcut.unwrap(),
                None,
            )),
            ..Default::default()
        };
        wheel.slots[0] = Some(action);
        let mut draw = |events| {
            window.frame(events, |ui| {
                ide.show_wheel(ui.ctx(), language, motion, std::slice::from_ref(&wheel));
                ide.show_settings(
                    ui.ctx(),
                    None,
                    app_settings::View {
                        language,
                        motion,
                        store: &mut store,
                        profile: None,
                        updates: false,
                    },
                );
            })
        };
        draw(alt_press(Key::R));
        let target = find(&draw(vec![]), action.label(language)).rect.center();
        draw(pointer(target, Some(true)));
        draw(pointer(target, Some(false)));
        let widgets = draw(vec![]);
        assert!(
            window
                .screen()
                .contains_rect(find(&widgets, language.text(expected)).rect)
        );
        assert!(ide.wheel.is_none());
    }
}

#[test]
fn workspace_wheel_shows_active_name_in_center_ignores_unavailable_and_dispatches_on_click_and_release() {
    use app_action_wheel::{Outcome, Session};
    use app_preferences::{Controls, Panel, WheelAction};
    use app_window::test_support::pointer;
    use egui::{pos2, vec2};
    let language = Language::Spanish;
    let motion = MotionPreference::Normal;
    let mut controls = Controls::default();
    let mut mobile = app_preferences::Wheel::empty("Mobile".into());
    mobile.slots = controls.wheels[0].slots;
    controls.wheels.push(mobile);
    controls.wheels[1].slots[0] = Some(WheelAction::BunDev);
    controls.wheels[1].shortcut = app_settings::shortcut(Key::B, None, Modifiers::ALT);
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let window = Window::new(size, 1., 1.);
        let shortcut = controls.wheels[1].shortcut.unwrap();
        let mut session = Session::hold(1, Key::B, shortcut, None);
        let mut draw = |events| {
            let mut result = Outcome::Open;
            let widgets = window.frame(events, |ui| {
                result = app_action_wheel::show(ui.ctx(), language, motion, &controls.wheels, &mut session);
            });
            (widgets, result)
        };
        draw(alt_press(Key::B));
        let (widgets, _) = draw(vec![]);
        assert!(widgets.iter().any(|w| w.text == "Mobile"));
        assert!(!widgets.iter().any(|w| w.text == "Default"));
        let mut click = |label: &str| {
            let widgets = draw(vec![]).0;
            let rect = find(&widgets, label).rect;
            assert!(window.screen().contains_rect(rect), "{size:?} {label} {rect:?}");
            draw(pointer(rect.center(), Some(true)));
            draw(pointer(rect.center(), Some(false))).1
        };
        assert_eq!(click("bun run dev"), Outcome::Open);
        assert_eq!(
            click(language.text(Text::LeftPanel)),
            Outcome::Run(WheelAction::Panel(Panel::Left))
        );

        // Hold Alt+B, move left toward Left panel, release B -> dispatches Left panel.
        let origin = pos2(size.x * 0.5, size.y * 0.5);
        let mut held = Session::hold(1, Key::B, shortcut, Some(origin));
        let mut result = Outcome::Open;
        let mut events = alt_press(Key::B);
        events.push(Event::PointerMoved(origin));
        window.frame(events, |ui| {
            result = app_action_wheel::show(ui.ctx(), language, motion, &controls.wheels, &mut held)
        });
        assert_eq!(result, Outcome::Open);
        window.frame(vec![Event::PointerMoved(origin + vec2(-90., 0.))], |ui| {
            result = app_action_wheel::show(ui.ctx(), language, motion, &controls.wheels, &mut held);
        });
        assert_eq!(result, Outcome::Open);
        window.frame(
            vec![Event::Key {
                key: Key::B,
                pressed: false,
                repeat: false,
                physical_key: None,
                modifiers: Modifiers::ALT,
            }],
            |ui| result = app_action_wheel::show(ui.ctx(), language, motion, &controls.wheels, &mut held),
        );
        assert_eq!(result, Outcome::Run(WheelAction::Panel(Panel::Left)));
    }
}

#[test]
fn a_wheel_sweep_can_start_and_finish_between_two_frames() {
    use app_action_wheel::{Outcome, Session};
    use app_preferences::{Controls, Panel};
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut controls = Controls::default();
    let modifiers = Modifiers::ALT | Modifiers::SHIFT;
    controls.wheels[0].shortcut = app_settings::shortcut(egui::Key::T, None, modifiers);
    let origin = window.screen().center();
    window.frame(vec![Event::PointerMoved(origin)], |_| {});
    let key = |pressed| Event::Key {
        key: egui::Key::T,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    let events = vec![
        Event::ModifiersChanged(Modifiers::ALT),
        Event::ModifiersChanged(modifiers),
        key(true),
        Event::PointerMoved(origin - egui::vec2(130., 0.)),
        Event::ModifiersChanged(Modifiers::ALT),
        key(false),
    ];
    window.frame(events, |ui| {
        let trigger = shortcuts::pressed(ui.ctx(), &controls, false).unwrap();
        let mut session = Session::hold(0, trigger.key, trigger.shortcut, trigger.pointer);
        let result = app_action_wheel::show(
            ui.ctx(),
            Language::English,
            MotionPreference::Normal,
            &controls.wheels,
            &mut session,
        );
        assert_eq!(result, Outcome::Run(WheelAction::Panel(Panel::Left)));
    });
}
