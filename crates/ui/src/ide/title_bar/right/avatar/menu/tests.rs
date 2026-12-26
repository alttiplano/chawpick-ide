use super::*;
use crate::test_support::{Window, find, press};
use app_window::test_support::pointer;
use egui::{Event, Theme};

#[test]
fn header_shows_only_known_login_methods() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    for (provider, expected) in [
        (None, "@demo"),
        (Some("other"), "@demo"),
        (Some("google"), "@demo (Google)"),
        (Some("github"), "@demo (GitHub)"),
        (Some("email"), "@demo (Correo)"),
    ] {
        let widgets = window.frame(vec![], |ui| header(ui, Language::Spanish, "demo", provider));
        find(&widgets, expected);
    }
}

fn click(pos: egui::Pos2) -> Vec<Event> {
    let mut events = pointer(pos, Some(true));
    events.extend(pointer(pos, Some(false)));
    events
}

fn draw(
    window: &Window,
    avatar: &mut Avatar,
    language: Language,
    events: Vec<Event>,
    blocked: bool,
) -> (crate::test_support::Output, bool, bool) {
    let mut signed_out = false;
    let mut opened = false;
    let out = window.run(events, |ui| {
        let response = egui::Panel::top("title")
            .exact_size(32.)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    avatar.draw(ui, "id", None, "Demo", "demo")
                })
                .inner
            })
            .inner;
        let details = Account {
            username: "abcdefghijklmnop",
            provider: Some("google"),
            profile_url: "https://example.invalid/@demo",
        };
        let action = avatar.panel(ui, &response, details, language, MotionPreference::Reduced, blocked);
        signed_out |= matches!(action, Some(Clicked::SignOut));
        opened |= ui.ctx().output(|out| out.commands.iter().any(|cmd| matches!(cmd, egui::OutputCommand::OpenUrl(url) if url.url == "https://example.invalid/@demo" && url.new_tab)));
    });
    (out, signed_out, opened)
}

#[test]
fn popup_fits_and_sign_out_only_fires_on_activation() {
    for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5)] {
        for language in Language::ALL {
            for theme in [Theme::Light, Theme::Dark] {
                let window = Window::new(size * scale, scale, 1.);
                window.set_theme(theme);
                let mut avatar = Avatar::default();
                let mut frame = |events| draw(&window, &mut avatar, language, events, false);
                let trigger = find(&frame(vec![]).0.widgets, "Demo").rect.center();
                assert!(!frame(click(trigger)).1);
                frame(vec![]);
                let widgets = frame(vec![]).0.widgets;
                let title = find(&widgets, "@abcdefghijklmnop (Google)").rect;
                let profile = find(&widgets, language.text(Text::ViewProfile)).rect;
                let logout = find(&widgets, language.text(Text::SignOut)).rect;
                assert!(window.screen().contains_rect(logout) && window.screen().contains_rect(title));
                assert!(title.bottom() < profile.top() && profile.bottom() < logout.top());
                assert!(frame(click(logout.center())).1);
                assert!(!avatar.is_open());
            }
        }
    }
}

#[test]
fn keyboard_opens_the_menu_and_reaches_both_actions() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut avatar = Avatar::default();
    let mut frame = |events| draw(&window, &mut avatar, Language::English, events, false);
    frame(vec![]);
    frame(press(Key::Tab));
    assert!(!frame(press(Key::Enter)).1);
    frame(vec![]);
    let (out, _, _) = frame(vec![]);
    find(&out.widgets, "View profile");
    frame(press(Key::ArrowDown));
    assert!(frame(press(Key::Enter)).1);
}

#[test]
fn repeated_click_escape_outside_and_updates_close_the_menu() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut avatar = Avatar::default();
    let trigger = find(
        &draw(&window, &mut avatar, Language::English, vec![], false).0.widgets,
        "Demo",
    )
    .rect
    .center();
    for (event, blocked) in [
        (click(trigger), false),
        (press(Key::Escape), false),
        (click(window.screen().center()), false),
        (vec![], true),
    ] {
        draw(&window, &mut avatar, Language::English, click(trigger), false);
        draw(&window, &mut avatar, Language::English, vec![], false);
        assert!(avatar.is_open());
        assert!(!draw(&window, &mut avatar, Language::English, event, blocked).1);
        assert!(!avatar.is_open());
    }
}

#[test]
fn view_profile_opens_the_account_url_without_signing_out() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut avatar = Avatar::default();
    let mut frame = |events| draw(&window, &mut avatar, Language::English, events, false);
    let trigger = find(&frame(vec![]).0.widgets, "Demo").rect.center();
    frame(click(trigger));
    frame(vec![]);
    let profile = find(&frame(vec![]).0.widgets, "View profile").rect.center();
    let (_, signed_out, opened) = frame(click(profile));
    assert!(opened && !signed_out);
    let out = frame(vec![]).0;
    assert!(
        !out.shapes.iter().any(|item| {
            matches!(&item.shape, egui::Shape::Circle(c) if c.center == trigger && !c.stroke.is_empty())
        })
    );
    assert!(!avatar.is_open());
}
