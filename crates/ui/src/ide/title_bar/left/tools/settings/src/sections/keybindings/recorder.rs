use app_i18n::Text;
use app_preferences::{Binding, PreferenceStore, Shortcut};
use egui::{Context, Event, Key, Modifiers, Ui};

/// Backquote follows the physical key left of 1. Letters and digits keep their layout.
pub fn shortcut(key: Key, physical_key: Option<Key>, modifiers: Modifiers) -> Option<Shortcut> {
    platform_shortcut(key, physical_key, modifiers, cfg!(target_os = "macos"))
}

fn platform_shortcut(key: Key, physical_key: Option<Key>, modifiers: Modifiers, mac: bool) -> Option<Shortcut> {
    // Store the primary modifier once across platforms. Leave clipboard and OS commands to their owners.
    if (mac && modifiers.ctrl) || (!mac && modifiers.mac_cmd) {
        return None;
    }
    let primary = if mac { modifiers.mac_cmd } else { modifiers.ctrl };
    if primary
        && !modifiers.alt
        && ((!modifiers.shift && matches!(key, Key::C | Key::V | Key::X))
            || (mac && matches!(key, Key::Q | Key::H | Key::M | Key::W)))
    {
        return None;
    }
    let key = match physical_key {
        Some(Key::Backtick) => Key::Backtick,
        Some(_) if key == Key::Backtick => return None,
        _ => key,
    };
    let [letter] = key.symbol_or_name().as_bytes() else {
        return None;
    };
    let key = Shortcut {
        key: char::from(*letter),
        alt: modifiers.alt,
        ctrl: primary,
        shift: modifiers.shift,
    };
    key.valid().then_some(key)
}

pub(crate) fn take_key(ctx: &Context) -> Option<(Key, Option<Key>, Modifiers)> {
    ctx.input_mut(|input| {
        let mut pressed = None;
        input.events.retain(|event| match event {
            Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } => {
                if !repeat && pressed.is_none() {
                    pressed = Some((*key, *physical_key, *modifiers));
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
}

impl Recorder {
    pub(super) fn is_recording(&self) -> bool {
        self.target.is_some()
    }

    pub fn reset(&mut self, store: &mut PreferenceStore) {
        self.cancel();
        let mut controls = store.preferences().controls.clone();
        controls.reset_shortcuts();
        store.set_controls(controls);
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }
    pub fn listen(&mut self, ctx: &Context, store: &mut PreferenceStore) {
        let Some(target) = self.target else { return };
        if let Some((key, physical_key, mods)) = take_key(ctx) {
            if key == Key::Escape {
                self.cancel();
                return;
            }
            if mods == Modifiers::NONE && key == Key::Backspace {
                self.apply(store, target, target.default_shortcut());
                return;
            }
            if let Some(value) = shortcut(key, physical_key, mods) {
                self.apply(store, target, Some(value));
            }
        }
    }

    fn apply(&mut self, store: &mut PreferenceStore, target: Binding, value: Option<Shortcut>) {
        let mut controls = store.preferences().controls.clone();
        controls.set_shortcut(target, value);
        store.set_controls(controls);
        self.cancel();
    }

    pub fn row(&mut self, ui: &mut Ui, view: &mut crate::View<'_>, binding: Binding, label: Text) {
        let recording = self.target == Some(binding);
        let (title, value) = details(view, binding, label);
        let (row, clear, reset) = super::shortcut_row::show(
            ui,
            view.language,
            label,
            title,
            value,
            recording,
            value != binding.default_shortcut(),
        );
        if reset {
            self.apply(view.store, binding, binding.default_shortcut());
            ui.ctx().request_repaint();
        } else if clear {
            self.apply(view.store, binding, None);
            ui.ctx().request_repaint();
        } else if row.clicked() || (recording && row.clicked_elsewhere()) {
            self.target = (!recording).then_some(binding);
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn details<'a>(view: &'a crate::View<'_>, binding: Binding, label: Text) -> (&'a str, Option<Shortcut>) {
    let controls = &view.store.preferences().controls;
    let title = match binding {
        Binding::Wheel(index) => controls.wheels[index].name.as_str(),
        _ => view.language.text(label),
    };
    (title, controls.shortcut(binding))
}

#[test]
fn primary_modifier_is_portable_and_reserved_input_is_ignored() {
    let cmd = Modifiers {
        mac_cmd: true,
        command: true,
        ..Modifiers::NONE
    };
    let ctrl = Modifiers::CTRL;
    let read = |key, mods, mac| platform_shortcut(key, None, mods, mac);
    let saved = read(Key::J, ctrl, false).unwrap();
    assert_eq!(read(Key::J, cmd, true), Some(saved));
    assert_eq!(read(Key::J, ctrl, true), None);
    assert_eq!(read(Key::J, cmd, false), None);
    assert_eq!(read(Key::Q, cmd, true), None);
    assert_eq!(read(Key::C, ctrl, false), None);
    assert_eq!(read(Key::E, ctrl | Modifiers::ALT, false), None);
    assert_eq!(read(Key::F4, Modifiers::ALT, false), None);
    assert_eq!(
        read(Key::Backtick, cmd | Modifiers::ALT, true),
        Some(app_preferences::Controls::DEFAULT_START_MENU)
    );
}
