use eframe::egui::{Event, Id, ImeEvent, Key, Modifiers, Popup, Ui};

#[derive(Default)]
pub(super) struct Shortcut {
    composing: bool,
    pub(super) review: bool,
}

impl Shortcut {
    pub(super) fn pressed(&mut self, ui: &Ui, id: Id) -> bool {
        self.review = false;
        if !ui.is_enabled()
            || !ui.memory(|m| m.has_focus(id) && m.top_modal_layer().is_none())
            || Popup::is_any_open(ui.ctx())
        {
            self.composing = false;
            return false;
        }
        ui.input_mut(|input| {
            let mut ime = false;
            for event in &input.events {
                if let Event::Ime(event) = event {
                    ime = true;
                    self.composing = matches!(event,ImeEvent::Preedit{text,..} if !text.is_empty());
                }
            }
            if ime || self.composing || !input.focused {
                return false;
            }
            let mut submit = false;
            crate::ide::shortcuts::retain_unhandled(&mut input.events, |event| {
                if let Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } = event
                {
                    if *modifiers == Modifiers::ALT {
                        submit |= !*repeat;
                        return false;
                    }
                    let primary = if cfg!(target_os = "macos") {
                        modifiers.mac_cmd && !modifiers.ctrl
                    } else {
                        modifiers.ctrl && !modifiers.mac_cmd
                    };
                    if primary && modifiers.alt && !modifiers.shift {
                        self.review |= !*repeat;
                        return false;
                    }
                }
                true
            });
            submit
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::vec2;

    #[test]
    fn only_plain_alt_enter_in_the_message_field_submits_once() {
        let window = Window::new(vec2(320., 240.), 1., 1.);
        let id = Id::unique("message");
        let mut shortcut = Shortcut::default();
        let mut frame = |events, focused| {
            let mut result = false;
            window.frame(events, |ui| {
                let other = ui.button("other");
                if focused {
                    ui.memory_mut(|m| m.request_focus(id));
                } else {
                    other.request_focus();
                }
                result |= shortcut.pressed(ui, id);
                ui.add(eframe::egui::TextEdit::singleline(&mut String::new()).id(id));
            });
            result
        };
        let key = |modifiers, repeat| Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        };
        for mods in [
            Modifiers::NONE,
            Modifiers::CTRL,
            Modifiers::ALT | Modifiers::CTRL,
            Modifiers::ALT | Modifiers::SHIFT,
        ] {
            assert!(!frame(vec![key(mods, false)], true));
        }
        assert!(!frame(vec![key(Modifiers::ALT, false)], false));
        assert!(!frame(
            vec![Event::Ime(ImeEvent::Preedit {
                text: "ni".into(),
                active_range_chars: None
            })],
            true
        ));
        assert!(!frame(vec![key(Modifiers::ALT, false)], true));
        assert!(!frame(vec![Event::Ime(ImeEvent::Commit("你".into()))], true));
        assert!(!frame(vec![key(Modifiers::ALT, true)], true));
        let release = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        frame(vec![release], true);
        assert!(frame(vec![key(Modifiers::ALT, false)], true));
    }
}

#[cfg(test)]
#[test]
fn push_chord_only_reviews_once_inside_the_message() {
    use crate::test_support::Window;
    let w = Window::new(eframe::egui::vec2(320., 220.), 1., 1.);
    let id = Id::unique("commit-push");
    let mut shortcut = Shortcut::default();
    let mods = Modifiers::ALT
        | Modifiers::COMMAND
        | if cfg!(target_os = "macos") {
            Modifiers::MAC_CMD
        } else {
            Modifiers::CTRL
        };
    for (focused, pressed, expected) in [
        (false, true, false),
        (false, false, false),
        (true, true, true),
        (true, true, false),
    ] {
        let event = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: mods,
        };
        w.frame(vec![event], |ui| {
            if focused {
                ui.memory_mut(|m| m.request_focus(id))
            }
            assert!(!shortcut.pressed(ui, id));
            ui.add(eframe::egui::TextEdit::singleline(&mut String::new()).id(id));
        });
        assert_eq!(shortcut.review, expected);
    }
}
