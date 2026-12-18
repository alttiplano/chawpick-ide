use super::state::Scenario;
use super::*;
use crate::test_support::{Window, find, press};
use egui::{Event, Key, Theme};

fn offer(scenario: Scenario) -> Preview {
    let mut model = Preview::default();
    model.scenario = scenario;
    model.tick(0.0);
    model.tick(1.0);
    model
}

#[test]
fn silent_checks_and_later_never_start_a_transfer() {
    let mut p = offer(Scenario::AppImage);
    assert!(!p.open);
    assert_eq!(p.title_action(), Some(Text::Update));
    p.act(Action::Open, 2.0);
    p.act(Action::Hide, 3.0);
    assert_eq!(p.tick(3.0), Some(21600.0));
    assert_eq!(p.tick(21600.0), Some(21600.8));
    assert_eq!(p.step, Step::Checking);
    assert_eq!(p.title_action(), Some(Text::Update));
    p.tick(21601.0);
    assert_eq!(p.title_action(), Some(Text::Update));
    assert!(!p.open);
    p.act(Action::Check, 22000.0);
    assert_eq!(p.step, Step::Checking);
    p.tick(22001.0);
    assert!(p.open);
    assert_eq!(p.step, Step::Available);
}

#[test]
fn slow_download_can_be_hidden_reopened_and_cancelled() {
    let mut p = offer(Scenario::Slow);
    p.act(Action::Open, 1.0);
    p.act(Action::Start, 2.0);
    p.act(Action::Start, 3.0);
    p.act(Action::Hide, 4.0);
    assert_eq!(p.tick(17.0), Some(32.0));
    assert_eq!(p.progress(17.0), 0.5);
    p.act(Action::Open, 17.0);
    p.act(Action::Cancel, 18.0);
    p.tick(39.0);
    assert_eq!(p.step, Step::Available);
}

#[test]
fn deb_requires_explicit_approval_and_can_be_declined() {
    let mut p = offer(Scenario::Deb);
    p.act(Action::Open, 1.0);
    for start in [2.0, 22.0] {
        p.act(Action::Start, start);
        p.tick(start + 4.0);
        assert_eq!(p.step, Step::Verifying);
        p.tick(start + 6.0);
        assert_eq!(p.step, Step::Authorization);
        assert_eq!(p.tick(start + 12.0), None);
        if start == 2.0 {
            p.act(Action::Cancel, 16.0);
            assert_eq!(p.step, Step::Available);
        }
    }
    p.act(Action::Allow, 35.0);
    assert_eq!(p.step, Step::Installing);
    p.tick(37.0);
    assert_eq!(p.step, Step::Restarting);
    p.tick(39.0);
    assert!(!p.open);
    assert!(p.notice_until.is_some());
    p.tick(45.0);
    assert!(p.notice_until.is_none());
    assert_eq!(p.step, Step::Current);
}

#[test]
fn busy_work_defers_restart_and_failed_download_can_retry() {
    let mut p = offer(Scenario::Failure);
    p.act(Action::Start, 2.0);
    p.tick(7.0);
    assert_eq!(p.step, Step::Failed);
    p.act(Action::Start, 8.0);
    p.tick(13.0);
    assert_eq!(p.step, Step::Verifying);
    let mut p = offer(Scenario::Busy);
    p.act(Action::Open, 1.0);
    p.act(Action::Start, 2.0);
    for now in [7.0, 9.0, 11.0] {
        p.tick(now);
    }
    assert_eq!(p.step, Step::Busy);
    p.act(Action::Defer, 12.0);
    assert!(!p.open);
    p.tick(100.0);
    assert_eq!(p.title_action(), Some(Text::Restart));
    p.act(Action::Open, 100.0);
    p.act(Action::Restart, 101.0);
    p.tick(103.0);
    assert_eq!(p.step, Step::Current);
}

#[test]
fn offline_and_current_are_distinct_manual_results() {
    for (scenario, step) in [(Scenario::Offline, Step::Offline), (Scenario::Current, Step::Current)] {
        let mut p = offer(scenario);
        assert_eq!(p.title_action(), None);
        assert!(!p.open);
        p.act(Action::Check, 2.0);
        p.tick(3.0);
        assert!(p.open);
        assert_eq!(p.step, step);
    }
}

#[test]
fn offer_fits_in_both_themes_and_all_languages() {
    for language in Language::ALL {
        for theme in [Theme::Dark, Theme::Light] {
            for (size, scale, zoom) in [(vec2(640.0, 400.0), 1.0, 1.0), (vec2(1200.0, 760.0), 1.5, 1.5)] {
                let window = Window::new(size, scale, zoom);
                window.set_theme(theme);
                let mut updates = Updates::new();
                updates.preview = offer(Scenario::AppImage);
                updates.preview.act(Action::Open, 2.0);
                let mut render = |events| {
                    window.run_at(2.0, events, |ui| {
                        updates.overlay(ui, None, language, MotionPreference::Reduced, true);
                    })
                };
                render(vec![]);
                render(vec![]);
                let out = render(vec![]);
                let buttons = [Text::Later, Text::UpdateAndRestart, Text::WhatsNew]
                    .map(|key| find(&out.widgets, language.text(key)).rect);
                for (i, rect) in buttons.iter().enumerate() {
                    assert!(window.screen().contains_rect(*rect), "{language:?} {buttons:?}");
                    assert!(buttons[..i].iter().all(|b| !b.intersects(*rect)), "{buttons:?}");
                }
                render(press(Key::Escape));
                assert!(!updates.is_open());
                assert_eq!(updates.preview.title_action(), Some(Text::Update));
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn title_click_opens_offer_without_dragging_the_window() {
    let window = Window::new(vec2(640., 400.), 1., 1.);
    let mut updates = Updates::new();
    updates.preview = offer(Scenario::AppImage);
    let mut render = |events| {
        window.run_at(2., events, |ui| {
            let bar = window_frame::editor_bar(ui, Language::English, updates.is_open(), |ui| {
                updates.title(ui, Language::English)
            });
            egui::CentralPanel::default().show(ui, |_| {});
            updates.overlay(ui, bar, Language::English, MotionPreference::Normal, false);
        })
    };
    let widgets = render(vec![]).widgets;
    let rect = find(&widgets, "Update").rect;
    assert!(rect.right() < find(&widgets, "Minimize").rect.left());
    let pos = rect.center();
    render(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let out = render(vec![Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(out.commands.is_empty());
    }
    render(vec![]);
    assert!(updates.is_open());
}

#[test]
fn keyboard_can_reach_notes_and_the_primary_action() {
    let window = Window::new(vec2(640., 400.), 1., 1.);
    let mut updates = Updates::new();
    updates.preview = offer(Scenario::AppImage);
    updates.preview.act(Action::Open, 1.);
    let mut render = |time, events| {
        window.run_at(time, events, |ui| {
            updates.tick(ui, MotionPreference::Reduced);
            egui::CentralPanel::default().show(ui, |_| {});
            updates.overlay(ui, None, Language::English, MotionPreference::Reduced, false);
        })
    };
    render(1., vec![]);
    render(1., vec![]);
    render(1.1, press(Key::Tab));
    render(1.2, press(Key::Enter));
    let out = render(1.3, vec![]);
    find(&out.widgets, Language::English.text(Text::UpdateNotes));
    render(1.4, press(Key::Tab));
    render(1.5, press(Key::Enter));
    let out = render(3.5, vec![]);
    find(&out.widgets, "Downloading · 50%");
    for (time, label) in [
        (5.6, "Verifying update…"),
        (7.0, "Installing update…"),
        (9.0, "Restarting…"),
        (10.1, "Simulation complete · 0.0.2"),
    ] {
        render(time, vec![]);
        let out = render(time, vec![]);
        find(&out.widgets, label);
        assert!(out.commands.is_empty());
    }
    assert!(!updates.is_open());
}
