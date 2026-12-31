mod zen;

use super::*;
use crate::test_support::{Window, find, project_tempdir};
use egui::{Event, Key, Modifiers, PointerButton, Theme};

pub(super) fn active_project() -> (tempfile::TempDir, app_project::Session) {
    let dir = project_tempdir();
    let root = dir.path().join("example");
    std::fs::create_dir(&root).unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = std::sync::mpsc::channel();
    project.open(&[root], move || send.send(()).unwrap());
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();
    (dir, project)
}

#[test]
fn settled_workspace_stops_requesting_frames_with_and_without_a_project() {
    let (_dir, mut project) = active_project();
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut time = 0.;
    let mut check_idle = |ide: &mut Ide, project: &mut app_project::Session| {
        for frame in 0..8 {
            time += 0.1;
            let output = window.run_at(time, vec![], |ui| {
                ide.show_workspace(ui, Language::English, project, Default::default());
                ide.save_project(project);
            });
            if frame >= 5 {
                assert_eq!(output.repaint_delay, std::time::Duration::MAX);
            }
        }
    };
    check_idle(&mut ide, &mut project);
    ide.select_mode(window.context(), Mode::Zen);
    check_idle(&mut ide, &mut project);
    ide.select_mode(window.context(), Mode::Code);
    ide.panels.visibility.right = false;
    check_idle(&mut ide, &mut project);
    project.close();
    ide.panels.visibility.right = true;
    check_idle(&mut ide, &mut project);
}

#[test]
fn agent_selection_leaves_the_project_and_workspace_unchanged_on_resize() {
    let (_dir, project) = active_project();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let initial = window.frame(vec![], |ui| {
        ide.show_workspace(ui, Language::English, &project, Default::default());
    });
    let pos = find(&initial, "Second item").rect.center();
    window.frame(vec![Event::PointerMoved(pos)], |ui| {
        ide.show_workspace(ui, Language::English, &project, Default::default());
    });
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        window.frame(vec![event], |ui| {
            ide.show_workspace(ui, Language::English, &project, Default::default());
        });
    }
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        window.resize(size, 1., 1.);
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(ui, Language::English, &project, Default::default());
        });
        let left = find(&widgets, "Second item").rect;
        let center = find(&widgets, "No file open").rect;
        let right = find(&widgets, "example").rect;
        assert!(left.right() <= center.left() && center.right() <= right.left());
    }
}

#[test]
fn mode_changes_are_idempotent_and_obey_custom_and_disabled_shortcuts() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut controls = Controls::default();
    assert_eq!(ide.mode, Mode::Code);
    controls.set_shortcut(
        Binding::ToggleMode,
        app_settings::shortcut(Key::B, None, Modifiers::ALT),
    );
    let mut press = |controls: &Controls, repeat| {
        let event = Event::Key {
            key: Key::B,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::ALT,
        };
        window.frame(vec![event], |ui| {
            ide.handle_shortcuts(ui.ctx(), controls, &mut Default::default());
            ide.select_mode(ui.ctx(), ide.mode);
        });
        ide.mode
    };
    assert_eq!(press(&controls, false), Mode::Zen);
    assert_eq!(press(&controls, true), Mode::Zen);
    controls.set_shortcut(Binding::ToggleMode, None);
    assert_eq!(press(&controls, false), Mode::Zen);
}

#[test]
fn mode_toggle_and_explorer_shortcuts_are_independent_on_both_sides() {
    use app_preferences::ExplorerSide;
    use app_window::test_support::PRIMARY_MODIFIER;
    let (_dir, project) = active_project();
    let controls = Controls::default();
    for side in [ExplorerSide::Left, ExplorerSide::Right] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut ide = Ide::default();
        ide.panels.set_explorer_side(side);
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        let mut press = |key, modifiers| {
            let events = [true, false].map(|pressed| Event::Key {
                key,
                physical_key: Some(if key == Key::Pipe { Key::Backtick } else { key }),
                pressed,
                repeat: false,
                modifiers,
            });
            let widgets = window.frame(events.to_vec(), |ui| {
                ide.handle_shortcuts(ui.ctx(), &controls, &mut status_bar::MenuShortcut::default());
                ide.show_workspace(ui, Language::English, &project, Default::default());
            });
            (ide.mode == Mode::Code, widgets)
        };
        assert!(!press(Key::Pipe, PRIMARY_MODIFIER).0);
        for (key, title) in [
            (Key::Num3, "Search"),
            (Key::Num2, "Source Control"),
            (Key::Num1, "Explorer"),
        ] {
            let (code, widgets) = press(key, Modifiers::ALT);
            assert!(!code);
            let heading = widgets
                .iter()
                .find(|w| w.role == egui::Role::Label && w.text == title)
                .unwrap();
            assert_eq!(
                heading.rect.center().x < window.screen().center().x,
                side == ExplorerSide::Left
            );
            assert_eq!(widgets.iter().any(|w| w.text == "example"), key == Key::Num1);
        }
        assert!(press(Key::Pipe, PRIMARY_MODIFIER).0);
    }
}

#[test]
fn swapping_panels_keeps_widths_selection_and_visibility_but_shortcuts_follow_the_edge() {
    use app_preferences::ExplorerSide::{Left, Right};
    use app_window::test_support::pointer;

    let (_dir, project) = active_project();
    for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5)] {
        let window = Window::new(size * scale, scale, 1.);
        let mut ide = Ide::default();
        let controls = Controls::default();
        let mut draw = |side, events| {
            let mut space = egui::Rect::NOTHING;
            let widgets = window.frame(events, |ui| {
                ide.panels.set_explorer_side(side);
                ide.handle_shortcuts(ui.ctx(), &controls, &mut status_bar::MenuShortcut::default());
                space = ide
                    .show_workspace(ui, Language::English, &project, Default::default())
                    .0;
            });
            (widgets, space)
        };
        let (inverted, _) = draw(Left, vec![]);
        find(&inverted, "No file open");
        let (initial, original) = draw(Right, vec![]);
        find(&initial, "No file open");
        let start = original.left_center();
        let end = start - egui::vec2(44., 0.);
        draw(Right, pointer(start, Some(true)));
        draw(Right, pointer(end, None));
        let (resized, before) = draw(Right, pointer(end, Some(false)));
        assert!(before.left() < original.left());
        let item = find(&resized, "Second item").rect.center();
        draw(Right, pointer(item, Some(true)));
        draw(Right, pointer(item, Some(false)));

        let (swapped, after) = draw(Left, vec![]);
        assert!((after.left() - (size.x - before.right())).abs() < 1.);
        assert!((size.x - after.right() - before.left()).abs() < 1.);
        assert!(find(&swapped, "example").rect.right() <= after.left());
        assert!(find(&swapped, "Second item").rect.left() >= after.right());
        find(&swapped, "No file open");

        let (widgets, hidden) = draw(Left, alt_press(Key::Q));
        assert_eq!(hidden.left(), 0.);
        find(&widgets, "Second item");
        let (widgets, restored) = draw(Right, vec![]);
        assert_eq!(restored.right(), size.x);
        assert_eq!(restored.left(), before.left());
        assert!(!widgets.iter().any(|w| w.text == "example"));
        let (widgets, both) = draw(Right, alt_press(Key::E));
        assert_eq!(both, before);
        find(&widgets, "example");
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
                    Services {
                        terminal: &mut Default::default(),
                        editor: EditorView::default(),
                        project: &app_project::Session::default(),
                        frame: &eframe::Frame::_new_kittest(),
                        updates: updates.as_mut(),
                        radar: &mut app_radar::Monitor::default(),
                        connectivity: app_window::OsConnectivity::Online,
                    },
                    language,
                    MotionPreference::Reduced,
                    &mut store,
                );
            });
            assert!(!widgets.iter().any(|widget| widget.text == label));
        }
    }
}

fn alt_press(key: Key) -> Vec<Event> {
    vec![
        Event::ModifiersChanged(Modifiers::ALT),
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            physical_key: None,
            modifiers: Modifiers::ALT,
        },
    ]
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

#[test]
fn connectivity_lifecycle_separates_general_outage_service_outage_and_local_save_failure() {
    use crate::app::connectivity::{OFFLINE_DEBOUNCE, ONLINE_DEBOUNCE};
    use app_window::OsConnectivity;
    use app_window::test_support::pointer;
    use std::time::Duration;

    let window = Window::new(crate::INITIAL_SIZE, 1.0, 1.0);
    let mut ide = Ide::default();
    let bell = window.screen().right_bottom() - egui::vec2(13.0, 13.0);

    let step = |ide: &mut Ide,
                time: f64,
                owner: Option<&str>,
                session_offline: bool,
                os: OsConnectivity,
                save_failed: bool,
                events: Vec<Event>| {
        let mut retry_triggered = false;
        let out = window.run_at(time, events, |ui| {
            retry_triggered = ide.update_connectivity_and_alerts(ui, owner, session_offline, os, save_failed);
            let _ = ide
                .status_bar
                .show(ui, owner, Language::English, None, Default::default());
        });
        (out, retry_triggered)
    };

    // 1. Normal startup with internet: zero notifications, no false Back online, no idle repaint.
    let (out, retry) = step(
        &mut ide,
        0.0,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(!retry);
    assert!(!out.widgets.iter().any(|w| w.text == "Back online"));
    assert!(!out.widgets.iter().any(|w| w.text == "No internet connection"));
    // Let egui settle initial panel/texture frames, then verify steady-state frames remain idle.
    step(
        &mut ide,
        0.1,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    for time in [0.2, 0.3] {
        let (idle, _) = step(
            &mut ide,
            time,
            Some("user-a"),
            false,
            OsConnectivity::Online,
            false,
            vec![],
        );
        assert_eq!(idle.repaint_delay, Duration::MAX);
    }

    // 2. Isolated account service failure (HTTP 503) while internet works -> Reconnecting account (NOT No internet).
    step(
        &mut ide,
        1.0,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    // Open the notification center.
    for down in [true, false] {
        step(
            &mut ide,
            1.1,
            Some("user-a"),
            true,
            OsConnectivity::Online,
            false,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        1.2,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "Reconnecting account…");
    assert!(!out.widgets.iter().any(|w| w.text == "No internet connection"));

    // 3. Individual service recovers while internet stayed online -> clears without false Back online.
    let (out, _) = step(
        &mut ide,
        2.0,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "No notifications");
    // Close center.
    for down in [true, false] {
        step(
            &mut ide,
            2.1,
            Some("user-a"),
            false,
            OsConnectivity::Online,
            false,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        2.2,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(!out.widgets.iter().any(|w| w.text == "Back online"));

    // 4. Confirmed general internet loss + simultaneous local save failure -> two grouped cards!
    step(
        &mut ide,
        3.0,
        Some("user-a"),
        true,
        OsConnectivity::Offline,
        true,
        vec![],
    );
    step(
        &mut ide,
        3.0 + OFFLINE_DEBOUNCE + 0.1,
        Some("user-a"),
        true,
        OsConnectivity::Offline,
        true,
        vec![],
    );
    for down in [true, false] {
        step(
            &mut ide,
            5.0,
            Some("user-a"),
            true,
            OsConnectivity::Offline,
            true,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        5.1,
        Some("user-a"),
        true,
        OsConnectivity::Offline,
        true,
        vec![],
    );
    find(&out.widgets, "Close");
    find(&out.widgets, "No internet connection");
    find(&out.widgets, "Failed to save changes");
    // AccountReconnecting is suppressed beneath confirmed general outage.
    assert!(!out.widgets.iter().any(|w| w.text == "Reconnecting account…"));
    // Close center before recovery so Back online renders immediately.
    for down in [true, false] {
        step(
            &mut ide,
            5.2,
            Some("user-a"),
            true,
            OsConnectivity::Offline,
            true,
            pointer(bell, Some(down)),
        );
    }

    // 5. Internet returns while account service is STILL unavailable (HTTP 503):
    //    - Triggers service retry on rising edge
    //    - Removes No internet connection
    //    - Shows Back online once for ~3s
    //    - Preserves Reconnecting account… in the notification center!
    let (_, retry) = step(
        &mut ide,
        6.0,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(retry);
    let (out, _) = step(
        &mut ide,
        6.0 + ONLINE_DEBOUNCE + 0.1,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "Back online");

    // Back online disappears after 3 seconds and does not repeat.
    let (out, _) = step(
        &mut ide,
        11.0,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(!out.widgets.iter().any(|w| w.text == "Back online"));

    // Opening the center confirms No internet is gone while Reconnecting account… remains active.
    for down in [true, false] {
        step(
            &mut ide,
            11.1,
            Some("user-a"),
            true,
            OsConnectivity::Online,
            false,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        11.2,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "Reconnecting account…");
    assert!(!out.widgets.iter().any(|w| w.text == "No internet connection"));
}

#[test]
fn offline_saved_session_startup_and_account_switch_isolation() {
    use app_window::OsConnectivity;
    use app_window::test_support::pointer;

    let window = Window::new(crate::MIN_SIZE, 1.0, 1.0);
    let mut ide = Ide::default();
    let bell = window.screen().right_bottom() - egui::vec2(13.0, 13.0);

    // Startup with saved session and no internet confirms immediately (no false Back online).
    window.run_at(0.0, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, Some("user-a"), true, OsConnectivity::Offline, false);
        let _ = ide
            .status_bar
            .show(ui, Some("user-a"), Language::Spanish, None, Default::default());
    });
    for down in [true, false] {
        window.run_at(0.1, pointer(bell, Some(down)), |ui| {
            ide.update_connectivity_and_alerts(ui, Some("user-a"), true, OsConnectivity::Offline, false);
            let _ = ide
                .status_bar
                .show(ui, Some("user-a"), Language::Spanish, None, Default::default());
        });
    }
    let out = window.run_at(0.2, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, Some("user-a"), true, OsConnectivity::Offline, false);
        let _ = ide
            .status_bar
            .show(ui, Some("user-a"), Language::Spanish, None, Default::default());
    });
    find(&out.widgets, "Sin conexión a internet");

    // Sign out (owner -> None) and sign into user-b online: user-b sees no leftover notifications or Back online.
    window.run_at(1.0, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, None, false, OsConnectivity::Offline, false);
        let _ = ide
            .status_bar
            .show(ui, None, Language::Spanish, None, Default::default());
    });
    let out = window.run_at(2.0, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, Some("user-b"), false, OsConnectivity::Online, false);
        let _ = ide
            .status_bar
            .show(ui, Some("user-b"), Language::Spanish, None, Default::default());
    });
    find(&out.widgets, "No hay notificaciones");
    assert!(!out.widgets.iter().any(|w| w.text == "Conexión restablecida"));
}

const CLOSE_KEY: Key = if cfg!(target_os = "macos") {
    Key::Backspace
} else {
    Key::Delete
};

fn workspace_chord(key: Key) -> Vec<Event> {
    let mut events = vec![Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: if key == Key::R {
            Modifiers::SHIFT | Modifiers::ALT
        } else {
            app_window::test_support::PRIMARY_MODIFIER
        },
    }];
    if key == Key::R {
        events.push(Event::Text("R".into()));
    }
    events
}

#[test]
fn restart_works_without_a_project_and_ignores_key_repeat() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let project = app_project::Session::default();
    for repeat in [false, true] {
        window.frame(workspace_chord(Key::R), |ui| {
            let action = ide.workspace_shortcut(ui.ctx(), &project);
            assert_eq!(matches!(action, Some(Clicked::Restart)), !repeat);
            assert!(!ui.input(|i| i.key_pressed(Key::R) || i.events.iter().any(|e| matches!(e, Event::Text(_)))));
        });
    }
    window.frame(workspace_chord(CLOSE_KEY), |ui| {
        assert!(ide.workspace_shortcut(ui.ctx(), &project).is_none());
        assert!(ui.input(|i| i.key_pressed(CLOSE_KEY)));
    });
}

#[test]
fn workspace_shortcuts_consume_repeats_and_protect_filename_drafts() {
    let (_dir, project) = active_project();
    for key in [CLOSE_KEY, Key::R] {
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut ide = Ide::default();
        let mut text = "file".to_owned();
        window.frame(vec![], |ui| {
            ui.text_edit_singleline(&mut text).request_focus();
        });
        for repeat in [false, true] {
            window.frame(workspace_chord(key), |ui| {
                assert!(ui.ctx().text_edit_focused());
                let action = ide.workspace_shortcut(ui.ctx(), &project);
                assert_eq!(action.is_none(), repeat || key == Key::R);
                assert!(!ui.input(|i| i.key_pressed(key)));
                ui.text_edit_singleline(&mut text);
            });
            assert_eq!(text, "file");
        }
    }
}

#[test]
fn expanding_a_folder_requests_one_level_and_reveals_the_cached_rows_again() {
    use app_window::test_support::pointer;
    use std::sync::mpsc;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("example");
    std::fs::create_dir_all(root.join("src").join("项目")).unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = mpsc::channel();
    project.open(&[root], move || send.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    for (mode, theme) in [
        (Mode::Zen, Theme::Light),
        (Mode::Code, Theme::Light),
        (Mode::Zen, Theme::Dark),
        (Mode::Code, Theme::Dark),
    ] {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut ide = Ide::default();
        ide.select_mode(window.context(), mode);
        let draw = |window: &Window, ide: &mut Ide, project: &app_project::Session, events| {
            let mut load = None;
            let widgets = window.frame(events, |ui| {
                if let Some(ProjectAction::LoadChildren(id)) =
                    ide.show_workspace(ui, Language::English, project, Default::default()).1
                {
                    load = Some(id);
                }
            });
            (widgets, load)
        };
        let (initial, _) = draw(&window, &mut ide, &project, vec![]);
        assert!(!initial.iter().any(|w| w.text == "项目"));
        let child = find(&initial, "src").rect;
        assert!(child.left() > find(&initial, "example").rect.left());
        draw(&window, &mut ide, &project, pointer(child.center(), Some(true)));
        let (_, load) = draw(&window, &mut ide, &project, pointer(child.center(), Some(false)));
        assert_eq!(ide.mode, mode);
        if mode == Mode::Zen && theme == Theme::Light {
            let (wake, received) = mpsc::channel();
            project.load_children(load.unwrap(), move || wake.send(()).unwrap());
            find(&draw(&window, &mut ide, &project, vec![]).0, "Loading folder…");
            received.recv_timeout(Duration::from_secs(5)).unwrap();
            project.poll();
        } else {
            assert!(load.is_none());
        }
        window.resize(crate::MIN_SIZE, 1., 1.);
        for visible in [true, false, true] {
            let (widgets, load) = draw(&window, &mut ide, &project, vec![]);
            assert!(load.is_none());
            assert_eq!(widgets.iter().any(|w| w.text == "项目"), visible);
            let pos = find(&widgets, "src").rect.center();
            for pressed in [true, false] {
                assert!(
                    draw(&window, &mut ide, &project, pointer(pos, Some(pressed)))
                        .1
                        .is_none()
                );
            }
        }
    }
}

#[test]
fn explorer_shortcuts_leave_code_untouched_and_files_takes_keyboard_focus() {
    use crate::test_support::press;
    use app_preferences::ExplorerSide;
    let (_dir, mut project) = active_project();
    let file = project.root().unwrap().join("a.rs");
    std::fs::write(&file, "code").unwrap();
    let (send, ready) = std::sync::mpsc::channel();
    project.refresh(move || send.send(()).unwrap());
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();

    let alt = |key: Key| {
        let event = |pressed| Event::Key {
            key,
            pressed,
            physical_key: Some(key),
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        vec![event(true), Event::Text(key.symbol_or_name().into()), event(false)]
    };
    for (side, theme) in [(ExplorerSide::Left, Theme::Dark), (ExplorerSide::Right, Theme::Light)] {
        let mut documents = app_editor::Session::default();
        documents.open(
            file.clone(),
            app_editor::Buffer::build(["code"], false, || false).unwrap(),
            app_project::inspect(&file).unwrap().unwrap(),
        );
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let controls = Controls::default();
        let mut ide = Ide::default();
        ide.panels.set_explorer_side(side);
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        let mut draw = |events, focus| {
            let mut action = None;
            window.frame(events, |ui| {
                assert!(ide.workspace_shortcut(ui.ctx(), &project).is_none());
                ide.handle_shortcuts(ui.ctx(), &controls, &mut status_bar::MenuShortcut::default());
                let editor = EditorView {
                    documents: Some(&mut documents),
                    focus,
                    code_size: 14,
                    ..Default::default()
                };
                action = action
                    .take()
                    .or(ide.show_workspace(ui, Language::English, &project, editor).1);
            });
            let doc = documents.active().unwrap();
            assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "code");
            (ide.workspace.editor_focused(window.context()), action)
        };
        assert!(draw(vec![], true).0);
        for key in [Key::Num2, Key::Num3] {
            assert!(draw(alt(key), false).0);
        }
        assert!(matches!(draw(alt(Key::Num1), false), (false, None)));
        assert!(draw(press(Key::ArrowDown), false).1.is_none());
        assert!(draw(vec![], true).0);
        assert!(matches!(draw(alt(Key::Num1), false), (false, None)));
        assert!(matches!(draw(press(Key::Enter), false).1,
            Some(ProjectAction::OpenFile(request, OpenMode::Pin)) if request.path() == file));
    }
}

#[test]
fn focused_code_routes_workspace_shortcuts_and_stays_focused_during_explorer_refresh() {
    let (_dir, mut project) = active_project();
    let path = project.root().unwrap().join("x.rs");
    std::fs::write(&path, "x").unwrap();
    let mut documents = app_editor::Session::default();
    documents.open(
        path.clone(),
        app_editor::Buffer::build(["x"], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut draw = |project: &app_project::Session, events, focus: bool| {
        let mut action = None;
        let widgets = window.frame(events, |ui| {
            if !focus {
                assert!(ide.workspace.editor_focused(ui.ctx()));
            }
            action = action.take().or_else(|| ide.workspace_shortcut(ui.ctx(), project));
            ide.show_workspace(
                ui,
                Language::English,
                project,
                EditorView {
                    documents: Some(&mut documents),
                    focus,
                    code_size: 14,
                    ..Default::default()
                },
            );
        });
        find(&widgets, "Code editor");
        action
    };
    draw(&project, vec![], true);
    assert!(matches!(
        draw(&project, workspace_chord(Key::R), false),
        Some(Clicked::Restart)
    ));
    let (send, ready) = std::sync::mpsc::channel();
    project.refresh(move || send.send(()).unwrap());
    draw(&project, vec![], false);
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();
    draw(&project, vec![], false);
    assert!(matches!(
        draw(&project, workspace_chord(CLOSE_KEY), false),
        Some(Clicked::Project(ProjectAction::Close))
    ));
    let doc = documents.active().unwrap();
    assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "x");
}

#[test]
fn minimap_stays_on_the_code_side_after_swapping_panels() {
    use app_preferences::ExplorerSide::{Left, Right};
    let (_dir, project) = active_project();
    let path = project.root().unwrap().join("large.rs");
    let body = "x".repeat(1024 * 1024) + "尾";
    std::fs::write(&path, &body).unwrap();
    let mut docs = app_editor::Session::default();
    docs.open(
        path.clone(),
        app_editor::Buffer::build([&body], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    for side in [Left, Right, Left] {
        ide.panels.set_explorer_side(side);
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(
                ui,
                Language::English,
                &project,
                EditorView {
                    documents: Some(&mut docs),
                    code_size: 14,
                    ..Default::default()
                },
            );
        });
        let code = find(&widgets, "Code editor").rect;
        let map = find(&widgets, "Minimap").rect;
        assert!((code.right() - map.left()).abs() < 1.);
        assert!((72. ..=104.).contains(&map.width()));
    }
}

#[test]
fn creation_shortcuts_open_the_correct_panel_and_never_type_the_trigger() {
    use app_preferences::ExplorerSide;
    for side in [ExplorerSide::Left, ExplorerSide::Right] {
        let (_dir, mut project) = active_project();
        let root = project.root().unwrap().to_owned();
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut ide = Ide::default();
        ide.panels.set_explorer_side(side);
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        let mut draw = |project: &mut app_project::Session, events| {
            let mut action = None;
            let widgets = window.frame(events, |ui| {
                assert!(ide.workspace_shortcut(ui.ctx(), project).is_none());
                let (_, submitted) = ide.show_workspace(ui, Language::English, project, EditorView::default());
                action = action.take().or(submitted);
            });
            if let Some(ProjectAction::Edit { target, kind, name }) = action {
                let (tx, rx) = std::sync::mpsc::channel();
                project.edit(target, kind, name, move || tx.send(()).unwrap());
                rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                project.poll();
            } else {
                assert!(action.is_none());
            }
            widgets
        };
        draw(&mut project, vec![]);
        for (key, name) in [(Key::C, "src"), (Key::X, "main.rs")] {
            let chord = |key: Key| {
                vec![
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::ALT,
                    },
                    Event::Text(key.symbol_or_name().to_lowercase()),
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: false,
                        repeat: false,
                        modifiers: Modifiers::ALT,
                    },
                ]
            };
            let other = if key == Key::X { Key::C } else { Key::X };
            draw(&mut project, chord(other));
            assert!(window.context().text_edit_focused(), "initial {key:?}");
            draw(&mut project, vec![Event::Text(name[1..].into())]);
            draw(&mut project, app_window::test_support::press(Key::Home));
            let focus = window.context().memory(|m| m.focused());
            draw(&mut project, chord(key));
            draw(&mut project, chord(key));
            assert!(window.context().text_edit_focused());
            assert_eq!(window.context().memory(|m| m.focused()), focus);
            draw(&mut project, vec![Event::Text(name[..1].into())]);
            draw(&mut project, app_window::test_support::press(Key::Enter));
            let widgets = draw(&mut project, vec![]);
            assert_eq!(
                find(&widgets, name).rect.center().x < window.screen().center().x,
                side == ExplorerSide::Left
            );
        }
        assert!(root.join("src/main.rs").is_file());
    }
}
