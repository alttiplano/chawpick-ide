use app_i18n::{Language, Text};
use app_preferences::{Binding, Controls, PreferenceStore, Shortcut};
use egui::{Context, Event, Key, Modifiers, Ui};

/// The recorder and the workspace use the same rules. Exclude Ctrl+Alt
/// combinations so typing with AltGr cannot toggle a panel.
pub fn shortcut(key: Key, modifiers: Modifiers) -> Option<Shortcut> {
    let [letter] = key.name().as_bytes() else { return None };
    let key = Shortcut {
        key: char::from(*letter),
        alt: modifiers.alt,
        ctrl: modifiers.ctrl,
        shift: modifiers.shift,
    };
    (key.valid() && !modifiers.mac_cmd).then_some(key)
}

pub(crate) fn take_key(ctx: &Context) -> Option<(Key, Modifiers)> {
    ctx.input_mut(|input| {
        let mut pressed = None;
        input.events.retain(|event| match event {
            Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } => {
                if !repeat && pressed.is_none() {
                    pressed = Some((*key, *modifiers));
                }
                false
            }
            Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_) => false,
            _ => true,
        });
        pressed
    })
}

#[derive(Default)]
pub(crate) struct Recorder {
    target: Option<Binding>,
    pub(crate) error: Option<Text>,
}

impl Recorder {
    pub(super) fn is_recording(&self) -> bool {
        self.target.is_some()
    }

    pub fn reset(&mut self, store: &mut PreferenceStore) {
        self.cancel();
        let mut controls = store.preferences().controls.clone();
        controls.panels = Controls::default().panels;
        if controls.valid() {
            store.set_controls(controls);
        } else {
            self.error = Some(Text::ResetBlocked);
        }
    }
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
    pub fn listen(&mut self, ctx: &Context, store: &mut PreferenceStore) {
        let Some(target) = self.target else { return };
        if let Some((key, mods)) = take_key(ctx) {
            if key == Key::Escape {
                self.cancel();
                return;
            }
            let Some(value) = shortcut(key, mods) else {
                self.error = Some(Text::InvalidKeys);
                return;
            };
            let mut controls = store.preferences().controls.clone();
            if controls.lookup(value).is_some_and(|existing| existing != target) {
                self.error = Some(Text::DuplicateKeys);
                return;
            }
            match target {
                Binding::Panel(panel) => controls.panels[panel as usize] = value,
                Binding::Wheel(i) => controls.wheels[i].shortcut = Some(value),
            }
            store.set_controls(controls);
            self.cancel();
        }
    }
    pub fn hint(&mut self, ui: &mut Ui, language: Language) {
        if let Some(error) = self.error {
            ui.colored_label(ui.visuals().error_fg_color, language.text(error));
        }
        if self.target.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.label(language.text(Text::CaptureKeys));
                if ui.button(language.text(Text::Cancel)).clicked() {
                    self.cancel();
                }
            });
        }
    }
    pub fn row(&mut self, ui: &mut Ui, lang: Language, binding: Binding, value: Option<Shortcut>, label: Text) {
        let recording = self.target == Some(binding);
        if super::shortcut_row::show(ui, lang, label, value, recording) {
            self.cancel();
            if !recording {
                self.target = Some(binding);
            }
            ui.ctx().request_repaint();
        }
    }
}
