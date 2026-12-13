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
            layout::split(ui, palette, |ui| screens::language::show(ui, palette, language))
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Key, Modifiers, RawInput, Rect, pos2, vec2};

    /// One frame of the onboarding in a 1200 × 760 window. Returns whether it finished.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> bool {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 760.0))),
            events,
            ..RawInput::default()
        };
        let mut finished = false;
        ctx.run_ui(input, |ui| finished = show(ui, Language::English))
            .drop_without_applying_deltas();
        finished
    }

    fn press(key: Key) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    }

    #[test]
    fn it_waits_for_the_person() {
        let ctx = egui::Context::default();
        for _ in 0..3 {
            assert!(!frame(&ctx, Vec::new()));
        }
        assert!(!frame(&ctx, press(Key::Enter)), "Enter needs a focused button first");
    }

    #[test]
    fn tab_then_enter_moves_on() {
        let ctx = egui::Context::default();
        frame(&ctx, Vec::new());
        assert!(!frame(&ctx, press(Key::Tab)));
        assert!(frame(&ctx, press(Key::Enter)));
    }

    #[test]
    fn tab_then_space_moves_on() {
        let ctx = egui::Context::default();
        frame(&ctx, Vec::new());
        assert!(!frame(&ctx, press(Key::Tab)));
        assert!(frame(&ctx, press(Key::Space)));
    }
}
