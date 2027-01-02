use app_preferences::{GitCommand, Shortcut};
use eframe::egui::{Event, Id, ImeEvent, Popup, Ui};

pub(super) struct Shortcuts {
    pub(super) keys: [Option<Shortcut>; GitCommand::ALL.len()],
    pub(super) blocked: bool,
    pub(super) active: bool,
    composing: bool,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            keys: GitCommand::ALL.map(|cmd| Some(cmd.default_shortcut())),
            blocked: false,
            active: false,
            composing: false,
        }
    }
}

impl Shortcuts {
    pub(super) fn pressed(&mut self, ui: &Ui, id: Id) -> Option<GitCommand> {
        if self.blocked
            || !ui.is_enabled()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || Popup::is_any_open(ui.ctx())
        {
            return None;
        }
        let message = ui.memory(|m| m.has_focus(id));
        if !message && !self.active {
            self.composing = false;
            return None;
        }
        ui.input_mut(|input| {
            let mut ime = false;
            for event in &input.events {
                if let Event::Ime(event) = event {
                    ime = true;
                    self.composing = matches!(event, ImeEvent::Preedit { text, .. } if !text.is_empty());
                }
            }
            if ime || self.composing || !input.focused {
                return None;
            }
            let mut command = None;
            crate::ide::shortcuts::retain_unhandled(&mut input.events, |event| {
                let Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    repeat,
                } = event
                else {
                    return true;
                };
                let Some(key) = app_settings::shortcut(*key, *physical_key, *modifiers) else {
                    return true;
                };
                let Some(action) = GitCommand::ALL
                    .into_iter()
                    .find(|&action| self.keys[action as usize] == Some(key))
                else {
                    return true;
                };
                if !message && matches!(action, GitCommand::Commit | GitCommand::ReviewPush) {
                    // egui otherwise activates the focused button even with modified Enter.
                    return key.key != Shortcut::ENTER;
                }
                if !repeat {
                    command.get_or_insert(action);
                }
                false
            });
            command
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::vec2;
    use eframe::egui::{Key, Modifiers};

    #[test]
    fn only_plain_alt_enter_in_the_message_field_submits_once() {
        let window = Window::new(vec2(320., 240.), 1., 1.);
        let id = Id::unique("message");
        let mut shortcut = Shortcuts::default();
        let mut frame = |events, focused| {
            let mut result = false;
            window.frame(events, |ui| {
                let other = ui.button("other");
                if focused {
                    ui.memory_mut(|m| m.request_focus(id));
                } else {
                    other.request_focus();
                }
                result |= shortcut.pressed(ui, id) == Some(GitCommand::Commit);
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
    use eframe::egui::{Key, Modifiers};
    let w = Window::new(eframe::egui::vec2(320., 220.), 1., 1.);
    let id = Id::unique("commit-push");
    let mut shortcut = Shortcuts::default();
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
            assert_eq!(shortcut.pressed(ui, id), expected.then_some(GitCommand::ReviewPush));
            ui.add(eframe::egui::TextEdit::singleline(&mut String::new()).id(id));
        });
    }
}

#[test]
fn panel_shortcuts_ignore_popups_repeats_and_disabled_keys() {
    use crate::test_support::Window;
    use eframe::egui::{Key, Modifiers, vec2};
    let window = Window::new(vec2(320., 240.), 1., 1.);
    let mut keys = Shortcuts {
        active: true,
        ..Default::default()
    };
    let id = Id::unique("panel-input");
    let frame = |keys: &mut Shortcuts, popup, release| {
        let mut result = None;
        let key = |pressed| Event::Key {
            key: Key::Num1,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        let mut events = vec![key(true)];
        if release {
            events.push(key(false));
        }
        window.frame(events, |ui| {
            if popup {
                Popup::open_id(ui.ctx(), id);
            }
            result = keys.pressed(ui, id);
            Popup::close_all(ui.ctx());
        });
        result
    };
    assert_eq!(frame(&mut keys, true, false), None);
    assert_eq!(frame(&mut keys, false, true), None);
    assert_eq!(frame(&mut keys, false, true), Some(GitCommand::StageAll));
    keys.keys[GitCommand::StageAll as usize] = None;
    assert_eq!(frame(&mut keys, false, false), None);
}
