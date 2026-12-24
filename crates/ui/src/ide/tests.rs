use super::*;
use crate::test_support::{Window, find};
use egui::{Event, Modifiers, PointerButton, Theme};

#[test]
fn selection_reaches_the_workspace_and_right_panel_and_survives_resize() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let initial = window.frame(vec![], |ui| ide.show_workspace(ui, Language::English));
    let pos = find(&initial, "Second item").rect.center();
    window.frame(vec![Event::PointerMoved(pos)], |ui| {
        ide.show_workspace(ui, Language::English)
    });
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        window.frame(vec![event], |ui| ide.show_workspace(ui, Language::English));
    }
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        window.resize(size, 1., 1.);
        let widgets = window.frame(vec![], |ui| ide.show_workspace(ui, Language::English));
        let left = find(&widgets, "Second item").rect;
        let center = find(&widgets, "Second item is open").rect;
        let right = find(&widgets, "Selected: Second item").rect;
        assert!(left.right() <= center.left() && center.right() <= right.left());
    }
}

#[test]
fn status_bar_only_offers_update_checks_when_available() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let language = Language::English;
    let label = language.text(Text::CheckForUpdates);
    let mut ide = Ide::default();
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        for enabled in [false, true] {
            let mut updates = enabled.then(Updates::new);
            let widgets = window.frame(vec![], |ui| {
                ide.show(ui, None, updates.as_mut(), language, MotionPreference::Reduced);
            });
            assert_eq!(widgets.iter().any(|widget| widget.text == label), enabled);
        }
    }
}
