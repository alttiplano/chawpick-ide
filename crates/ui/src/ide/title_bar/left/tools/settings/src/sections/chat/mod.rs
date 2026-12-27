use super::keybindings::take_key;
use crate::components::card;
use app_i18n::{Language, Text};
use egui::{Context, Key, KeyboardShortcut, ModifierNames, Modifiers, RichText, Ui};

const ENTER: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Enter);
const PRESETS: [KeyboardShortcut; 3] = [
    ENTER,
    KeyboardShortcut::new(Modifiers::ALT, Key::Enter),
    KeyboardShortcut::new(Modifiers::CTRL, Key::Enter),
];

pub(crate) struct Chat {
    send: KeyboardShortcut,
    recording: bool,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            send: ENTER,
            recording: false,
        }
    }
}

impl Chat {
    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn cancel(&mut self) {
        self.recording = false;
    }

    pub fn listen(&mut self, ctx: &Context) {
        if !self.recording {
            return;
        }
        let Some((key, _, mut modifiers)) = take_key(ctx) else {
            return;
        };
        if key == Key::Escape {
            self.cancel();
        } else if key == Key::Enter || modifiers.ctrl || modifiers.alt || modifiers.mac_cmd {
            // egui also sets the platform-independent command flag for Ctrl or Cmd.
            modifiers.command = false;
            self.send = KeyboardShortcut::new(modifiers, key);
            self.cancel();
        }
    }

    pub fn show(&mut self, ui: &mut Ui, lang: Language) {
        card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for shortcut in PRESETS {
                    let label = shortcut.format(&ModifierNames::NAMES, cfg!(target_os = "macos"));
                    if ui
                        .selectable_value(&mut self.send, shortcut, RichText::new(label).monospace())
                        .clicked()
                    {
                        self.cancel();
                    }
                }
                let custom = !PRESETS.contains(&self.send);
                let label = if custom {
                    self.send.format(&ModifierNames::NAMES, cfg!(target_os = "macos"))
                } else {
                    lang.text(Text::Customize).to_owned()
                };
                if ui.selectable_label(custom || self.recording, label).clicked() {
                    self.recording = !self.recording;
                }
            });
            ui.add_space(6.);
            if self.recording {
                ui.horizontal_wrapped(|ui| {
                    ui.label(lang.text(Text::ChatShortcutHint));
                    if ui.button(lang.text(Text::Cancel)).clicked() {
                        self.cancel();
                    }
                });
            } else {
                let newline = if self.send == ENTER { "Shift+Enter" } else { "Enter" };
                ui.label(lang.text_with(Text::ChatNewline, &[("keys", newline)]));
            }
        });
        ui.add_space(4.);
        ui.weak(lang.text(Text::ChatPreview));
    }
}
