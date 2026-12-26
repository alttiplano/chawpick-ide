use app_preferences::{Binding, Controls, Shortcut};
use eframe::egui::{Context, Event, Key, Pos2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Triggered {
    pub binding: Binding,
    pub key: Key,
    pub shortcut: Shortcut,
    pub pointer: Option<Pos2>,
}

pub(super) fn pressed(ctx: &Context, controls: &Controls) -> Option<Triggered> {
    if ctx.text_edit_focused() || ctx.memory(|m| m.top_modal_layer().is_some()) {
        return None;
    }
    ctx.input_mut(|input| {
        let mut triggered = None;
        // The pointer can already have moved between the shortcut and the end of this frame.
        let mut pointer = input.pointer.latest_pos().map(|pos| pos - input.pointer.delta());
        input.events.retain(|e| {
            match e {
                Event::PointerMoved(pos) | Event::PointerButton { pos, .. } => pointer = Some(*pos),
                Event::PointerGone => pointer = None,
                _ => {}
            }
            if let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = e
                && let Some(shortcut) = app_settings::shortcut(*key, *modifiers)
                && let Some(binding) = controls.lookup(shortcut)
            {
                if !repeat {
                    triggered.get_or_insert(Triggered {
                        binding,
                        key: *key,
                        shortcut,
                        pointer,
                    });
                }
                return false;
            }
            true
        });
        triggered
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use app_preferences::{Mode, Panel};
    use eframe::egui::Modifiers;
    #[test]
    fn exact_non_repeating_mode_panel_and_wheel_keys() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut controls = Controls::default();
        controls.wheels.push(app_preferences::Wheel::empty("Desktop".into()));
        controls.wheels[1].shortcut = app_settings::shortcut(Key::B, Modifiers::ALT);
        let draw = |key, modifiers| {
            let mut result = None;
            let event = Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                physical_key: None,
            };
            window.frame(vec![event], |ui| {
                result = pressed(ui.ctx(), &controls).map(|t| t.binding);
            });
            result
        };
        for (key, mode) in [(Key::Num1, Mode::Code), (Key::Num2, Mode::Zen)] {
            assert_eq!(draw(key, Modifiers::ALT), Some(Binding::Mode(mode)));
            assert_eq!(draw(key, Modifiers::ALT), None);
        }
        for (key, panel) in [Key::Q, Key::W, Key::E].into_iter().zip(Panel::ALL) {
            assert_eq!(draw(key, Modifiers::ALT), Some(Binding::Panel(panel)));
            assert_eq!(draw(key, Modifiers::ALT), None);
        }
        assert_eq!(draw(Key::R, Modifiers::ALT), Some(Binding::Wheel(0)));
        assert_eq!(draw(Key::B, Modifiers::ALT), Some(Binding::Wheel(1)));
        assert_eq!(draw(Key::C, Modifiers::CTRL | Modifiers::ALT), None);
        assert_eq!(draw(Key::D, Modifiers::NONE), None);
    }
}
