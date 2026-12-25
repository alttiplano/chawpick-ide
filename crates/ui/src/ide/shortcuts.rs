use app_preferences::{Binding, Controls};
use eframe::egui::{Context, Event};

pub(super) fn pressed(ctx: &Context, controls: &Controls) -> Option<Binding> {
    if ctx.text_edit_focused() || ctx.memory(|m| m.top_modal_layer().is_some()) {
        return None;
    }
    ctx.input_mut(|input| {
        let mut binding = None;
        input.events.retain(|e| {
            if let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = e
                && let Some(combo) = app_settings::shortcut(*key, *modifiers)
                && let Some(action) = controls.lookup(combo)
            {
                if !repeat {
                    binding.get_or_insert(action);
                }
                return false;
            }
            true
        });
        binding
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use app_preferences::Panel;
    use eframe::egui::{Key, Modifiers};
    #[test]
    fn exact_non_repeating_panel_and_wheel_keys() {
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
            window.frame(vec![event], |ui| result = pressed(ui.ctx(), &controls));
            result
        };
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
