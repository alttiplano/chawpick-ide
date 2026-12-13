//! The first-run screens. They come before signing in and fill the whole window: the status bar
//! belongs to the editor.

mod layout;
mod screens;

use app_i18n::Language;
use eframe::egui;

use crate::theme::Palette;

/// Draws the current screen over all of `ui`. Returns whether the person finished the onboarding.
pub fn show(ui: &mut egui::Ui, language: Language) -> bool {
    let palette = Palette::of(ui.ctx());
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(palette.background))
        .show(ui, |ui| {
            let needs = screens::language::needs(ui, palette, language);
            layout::split(ui, palette, language, needs, |ui| {
                screens::language::show(ui, palette, language)
            })
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Widget, Window, find, press};
    use crate::theme;
    use app_i18n::Text;
    use eframe::egui::{Key, Vec2, vec2};

    /// The minimum window, in pixels on a display at 100 %.
    const SMALLEST: Vec2 = vec2(640.0, 400.0);

    fn continue_label(language: Language) -> &'static str {
        language.text(app_i18n::Text::Continue)
    }

    #[test]
    fn it_waits_for_the_person() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        for _ in 0..3 {
            window.frame(Vec::new(), |ui| assert!(!show(ui, Language::English)));
        }
        // Enter needs a focused button first.
        window.frame(press(Key::Enter), |ui| assert!(!show(ui, Language::English)));
    }

    #[test]
    fn tab_then_enter_or_space_moves_on() {
        for key in [Key::Enter, Key::Space] {
            let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
            window.frame(Vec::new(), |ui| assert!(!show(ui, Language::English)));
            window.frame(press(Key::Tab), |ui| assert!(!show(ui, Language::English)));
            let mut finished = false;
            window.frame(press(key), |ui| finished = show(ui, Language::English));
            assert!(finished, "{key:?}");
        }
    }

    /// One frame of the screen; returns the widgets, the room the screen needs, and whether it finished.
    fn frame(window: &Window, language: Language, events: Vec<egui::Event>) -> (Vec<Widget>, Vec2, bool) {
        let (mut needs, mut finished) = (Vec2::ZERO, false);
        let widgets = window.frame(events, |ui| {
            needs = screens::language::needs(ui, Palette::of(ui.ctx()), language);
            finished = show(ui, language);
        });
        (widgets, needs, finished)
    }

    #[test]
    fn continue_stays_whole_and_on_screen_in_small_or_zoomed_windows() {
        for language in Language::ALL {
            for (scale, zoom) in [(1.0, 1.0), (1.0, 1.5), (1.0, 2.0), (1.0, 3.0), (2.0, 1.0), (1.25, 2.0)] {
                let window = Window::new(SMALLEST * scale, scale, zoom);
                let (widgets, needs, _) = frame(&window, language, Vec::new());
                let button = find(&widgets, continue_label(language));
                let at = format!("{language:?} at scale {scale}, zoom {zoom}: {button:?}");
                assert!(window.screen().contains_rect(button.rect), "{at}");
                assert!(button.rect.width() >= needs.x - 0.01, "{at} needs {needs:?}");
                // The window's buttons too, clear of the content.
                for control in window_buttons(&widgets, language) {
                    assert!(window.screen().contains_rect(control.rect), "{at}: {control:?}");
                    assert!(!control.rect.intersects(button.rect), "{at}: {control:?}");
                }
            }
        }
    }

    /// Minimize, maximize and close, where the app draws them.
    fn window_buttons(widgets: &[Widget], language: Language) -> Vec<&Widget> {
        if crate::components::window_frame::NATIVE_TITLE_BAR {
            return Vec::new();
        }
        [Text::Minimize, Text::Maximize, Text::Close]
            .map(|text| find(widgets, language.text(text)))
            .into()
    }

    #[test]
    fn the_close_icon_lines_up_with_the_corner_above_the_frame() {
        for size in [vec2(1200.0, 760.0), SMALLEST] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let window = Window::new(size * scale, scale, 1.0);
                let (widgets, _, _) = frame(&window, Language::English, Vec::new());
                let buttons = window_buttons(&widgets, Language::English);
                for button in &buttons {
                    assert_eq!(button.rect.center().y, theme::WINDOW_BAR_HEIGHT / 2.0);
                    assert!(button.rect.bottom() < theme::WINDOW_BAR_HEIGHT);
                }
                if let Some(close) = buttons.last() {
                    // At 125% a 45-pixel target has its center between pixels.
                    let offset = close.rect.center().x - (size.x - theme::FRAME_MARGIN);
                    assert!(offset.abs() * scale <= 0.501);
                    assert!(close.rect.right() <= size.x - theme::RESIZE_EDGE);
                }
            }
        }
    }

    #[test]
    fn tab_reaches_continue_before_the_window_buttons() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        frame(&window, Language::English, Vec::new());
        frame(&window, Language::English, press(Key::Tab));
        frame(&window, Language::English, press(Key::Tab));
        let mut finished = false;
        let output = window.run(press(Key::Enter), |ui| finished = show(ui, Language::English));
        assert!(!finished);
        if !crate::components::window_frame::NATIVE_TITLE_BAR {
            assert_eq!(output.commands, [egui::ViewportCommand::Minimized(true)]);
        }
    }

    #[test]
    fn the_keyboard_reaches_continue_when_the_screen_must_scroll() {
        for language in Language::ALL {
            // The smallest window at egui's largest zoom: 128 × 80 points.
            let window = Window::new(SMALLEST, 1.0, 5.0);
            frame(&window, language, Vec::new());
            frame(&window, language, press(Key::Tab));
            // The scroll lands on the frame after the one that asks for it.
            frame(&window, language, Vec::new());
            let (widgets, needs, _) = frame(&window, language, Vec::new());
            let button = find(&widgets, continue_label(language));
            assert!(window.screen().contains_rect(button.rect), "{language:?}: {button:?}");
            assert!(button.rect.width() >= needs.x - 0.01, "{language:?}: {button:?}");
            assert!(frame(&window, language, press(Key::Enter)).2, "{language:?}");
        }
    }
}
