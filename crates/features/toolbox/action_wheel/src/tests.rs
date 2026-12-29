use super::*;
use app_preferences::Panel;
use app_window::test_support::{Window, pointer};
use egui::{Shape, pos2, vec2};

fn draw(ui: &Ui, wheels: &[Wheel], session: &mut Session) -> Outcome {
    show(ui.ctx(), Language::English, MotionPreference::Normal, wheels, session)
}

fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        pressed,
        repeat: false,
        physical_key: None,
        modifiers,
    }
}

fn start_wheel(index: usize, origin: Pos2) -> (Session, Vec<Event>) {
    let shortcut = Wheel::default().shortcut.unwrap();
    let session = Session::hold(index, Key::R, shortcut, Some(origin));
    let events = vec![
        Event::ModifiersChanged(Modifiers::ALT),
        key_event(Key::R, true, Modifiers::ALT),
        Event::PointerMoved(origin),
    ];
    (session, events)
}

#[test]
fn hold_without_moving_cancels_and_move_then_release_runs_hovered_action() {
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let wheels = vec![Wheel::default()];
    let origin = pos2(600., 380.);

    // Holding and releasing Alt+R without moving the mouse cancels (nothing runs).
    let (mut session, start) = start_wheel(0, origin);
    let mut result = Outcome::Open;
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    assert_eq!(result, Outcome::Open);
    window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);

    // Holding Alt+R, sweeping upward onto Settings, then releasing Alt executes Settings.
    let (mut session, start) = start_wheel(0, origin);
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    assert_eq!(result, Outcome::Open);
    window.run(vec![Event::PointerMoved(origin + vec2(0., -140.))], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Open);
    window.run(vec![Event::ModifiersChanged(Modifiers::NONE)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Run(WheelAction::Settings));

    // Even when opened with the cursor in a corner, the wheel stays centered and unmoved release cancels.
    let corner = pos2(40., 40.);
    let (mut session, start) = start_wheel(0, corner);
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    let output = window.run(vec![], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    let center_widget = output
        .widgets
        .iter()
        .find(|w| w.text == "Default" && w.role == egui::accesskit::Role::Button)
        .unwrap();
    assert!(center_widget.rect.center().distance(window.screen().center()) < 1.);
    window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);
}

#[test]
fn returning_to_center_or_losing_focus_or_hovering_unavailable_cancels_on_release() {
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let mut wheel = Wheel::default();
    wheel.slots[2] = Some(WheelAction::BunDev);
    let wheels = vec![wheel];
    let origin = pos2(600., 380.);

    // Move to Left panel then back to center -> release cancels.
    let (mut session, start) = start_wheel(0, origin);
    let mut result = Outcome::Open;
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    window.run(vec![Event::PointerMoved(origin + vec2(-130., 0.))], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    window.run(vec![Event::PointerMoved(origin)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);

    // Move onto unavailable BunDev -> release cancels.
    let (mut session, start) = start_wheel(0, origin);
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    window.run(vec![Event::PointerMoved(origin + vec2(130., 0.))], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);

    // Move onto Left panel, then lose window focus (e.g., Alt+Tab) -> cancels instead of running.
    let (mut session, start) = start_wheel(0, origin);
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    window.run(vec![Event::PointerMoved(origin + vec2(-130., 0.))], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    window.run(vec![Event::WindowFocused(false)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);
}

#[test]
fn overlay_has_no_square_frame_no_wheel_switcher_and_shows_active_name_in_center() {
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let mut wheels = vec![Wheel::default()];
    let mut custom = Wheel::empty("Workspace".into());
    custom.slots[0] = Some(WheelAction::Panel(Panel::Left));
    wheels.push(custom);
    let (mut session, start) = start_wheel(1, window.screen().center());
    window.run(start, |ui| {
        draw(ui, &wheels, &mut session);
    });
    let output = window.run(vec![], |ui| {
        draw(ui, &wheels, &mut session);
    });
    // No "Default" tab from another wheel appears; the active wheel's name is in the center.
    assert!(!output.widgets.iter().any(|w| w.text == "Default"));
    let center_widget = output
        .widgets
        .iter()
        .find(|w| w.text == "Workspace" && w.role == egui::accesskit::Role::Button)
        .unwrap();
    assert!(center_widget.rect.center().distance(window.screen().center()) < 1.);
    // No opaque square panel rect surrounds the wheel (only the full-screen backdrop rect is allowed).
    assert!(!output.shapes.iter().any(|item| matches!(&item.shape,
        Shape::Rect(r) if r.rect != window.screen() && r.fill != Color32::TRANSPARENT && r.rect.width() > 100.
    )));
    let mut result = Outcome::Open;
    window.run(pointer(center_widget.rect.center(), Some(true)), |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    window.run(pointer(center_widget.rect.center(), Some(false)), |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);
}

#[test]
fn release_uses_the_pointer_at_that_event_and_cancellation_still_wins() {
    let wheels = [Wheel::default()];
    let shortcut = wheels[0].shortcut.unwrap();
    for release in [
        key_event(Key::R, false, Modifiers::ALT),
        Event::ModifiersChanged(Modifiers::NONE),
    ] {
        for cancel in [
            None,
            Some(key_event(Key::Escape, true, Modifiers::NONE)),
            Some(Event::WindowFocused(false)),
        ] {
            let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
            let origin = window.screen().center();
            let mut session = Session::hold(0, Key::R, shortcut, Some(origin));
            window.run(
                vec![
                    Event::ModifiersChanged(Modifiers::ALT),
                    key_event(Key::R, true, Modifiers::ALT),
                    Event::PointerMoved(origin),
                ],
                |ui| assert_eq!(draw(ui, &wheels, &mut session), Outcome::Open),
            );
            let mut events = vec![
                Event::PointerMoved(origin + vec2(300., 0.)),
                release.clone(),
                Event::PointerMoved(origin - vec2(300., 0.)),
            ];
            let expected = if let Some(event) = cancel {
                events.push(event);
                Outcome::Cancel
            } else {
                Outcome::Run(WheelAction::Panel(Panel::Right))
            };
            window.run(events, |ui| assert_eq!(draw(ui, &wheels, &mut session), expected));
        }
    }
}

fn right_edge(output: &app_window::test_support::Output) -> f32 {
    output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Mesh(mesh) => Some(mesh.calc_bounds().right()),
            _ => None,
        })
        .reduce(f32::max)
        .unwrap()
}

#[test]
fn selection_grows_then_rests_and_never_carries_over_to_a_new_session() {
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let center = window.screen().center();
    let wheels = [Wheel::default()];
    let (mut session, start) = start_wheel(0, center);
    let frame = |time, events, session: &mut Session| {
        window.run_at(time, events, |ui| assert_eq!(draw(ui, &wheels, session), Outcome::Open))
    };
    frame(0., start, &mut session);
    let rest = frame(0.02, vec![], &mut session);
    let growing = frame(0.04, pointer(center + vec2(120., 0.), None), &mut session);
    let settled = frame(0.2, vec![], &mut session);
    assert!(right_edge(&rest) < right_edge(&growing));
    assert!(right_edge(&growing) < right_edge(&settled));
    assert!(right_edge(&settled) < center.x + 192.);
    assert!(growing.repaint_delay.is_zero());
    frame(0.22, vec![], &mut session);
    let idle = frame(0.24, vec![], &mut session);
    assert!(!idle.repaint_delay.is_zero());

    let (mut reopened, start) = start_wheel(0, center);
    let reset = frame(0.26, start, &mut reopened);
    assert_eq!(right_edge(&reset), right_edge(&rest));
    assert_eq!(reset.cursor, rest.cursor);
}

#[test]
fn reduced_motion_and_hidden_windows_settle_without_intermediate_frames() {
    for (motion, hidden) in [
        (MotionPreference::Reduced, false),
        (MotionPreference::Pending, false),
        (MotionPreference::Normal, true),
    ] {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let center = window.screen().center();
        let wheels = [Wheel::default()];
        let (mut session, start) = start_wheel(0, center);
        let mut frame = |events| {
            window.run(events, |ui| {
                show(ui.ctx(), Language::English, motion, &wheels, &mut session);
            })
        };
        frame(start);
        let rest = frame(vec![]);
        window.set_occluded(hidden);
        let moved = frame(pointer(center + vec2(110., 0.), None));
        assert!(right_edge(&moved) > right_edge(&rest) + 3.);
        window.set_occluded(false);
        assert_eq!(right_edge(&moved), right_edge(&frame(vec![])));
    }
}

#[test]
fn expanded_edge_is_clickable_during_motion_and_after_resize() {
    let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let wheels = [Wheel::default()];
    for (size, scale, radius) in [(app_window::INITIAL_SIZE, 1., 192.), (app_window::MIN_SIZE, 1.5, 160.)] {
        window.resize(size * scale, scale, 1.);
        let center = window.screen().center();
        let (mut session, start) = start_wheel(0, center);
        let mut frame = |events| {
            let mut result = Outcome::Open;
            window.run(events, |ui| result = draw(ui, &wheels, &mut session));
            result
        };
        frame(start);
        frame(vec![]);
        let rim = center + vec2(radius * (radial::OUTER_RADIUS + HIT_OUTER_RADIUS) * 0.5, 0.);
        assert_eq!(frame(pointer(rim, Some(true))), Outcome::Open);
        assert_eq!(
            frame(pointer(rim, Some(false))),
            Outcome::Run(WheelAction::Panel(Panel::Right))
        );
    }
}

#[test]
fn future_action_does_not_run_on_click_or_release() {
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let mut wheel = Wheel::default();
    wheel.slots[2] = Some(WheelAction::Unavailable);
    let sectors = build_sectors(wheel.slots.map(|slot| slot.is_some()));
    assert_eq!(click_outcome(&wheel, &sectors, vec2(0.7, 0.)), Outcome::Open);
    let origin = window.screen().center();
    let (mut session, start) = start_wheel(0, origin);
    let wheels = [wheel];
    let mut result = Outcome::Open;
    window.run(start, |ui| result = draw(ui, &wheels, &mut session));
    window.run(vec![Event::PointerMoved(origin + vec2(130., 0.))], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
        result = draw(ui, &wheels, &mut session);
    });
    assert_eq!(result, Outcome::Cancel);
}
