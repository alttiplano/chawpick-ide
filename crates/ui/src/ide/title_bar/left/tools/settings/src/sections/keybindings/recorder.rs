use app_i18n::Text;
use app_preferences::{Binding, Controls, Mode, Panel, PreferenceStore, Shortcut};
use egui::{Context, Event, Key, Modifiers, Ui};

/// Backquote follows the physical key left of 1. Letters and digits keep their layout.
pub fn shortcut(key: Key, physical_key: Option<Key>, modifiers: Modifiers) -> Option<Shortcut> {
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
        ctrl: modifiers.ctrl,
        shift: modifiers.shift,
    };
    (key.valid() && !modifiers.mac_cmd).then_some(key)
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
        for (mode, key) in Mode::ALL.into_iter().zip(Controls::default_modes()) {
            controls.set_shortcut(Binding::Mode(mode), key);
        }
        for (panel, key) in Panel::ALL.into_iter().zip(Controls::default_panels()) {
            controls.set_shortcut(Binding::Panel(panel), key);
        }
        controls.set_shortcut(Binding::StartMenu, Some(Controls::DEFAULT_START_MENU));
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
        let (row, clear) = super::shortcut_row::show(ui, view.language, label, title, value, recording);
        if clear {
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
    match binding {
        Binding::Mode(mode) => (view.language.text(label), controls.modes[mode as usize]),
        Binding::Panel(panel) => (view.language.text(label), controls.panels[panel as usize]),
        Binding::StartMenu => (view.language.text(label), controls.start_menu),
        Binding::Wheel(index) => {
            let wheel = &controls.wheels[index];
            (wheel.name.as_str(), wheel.shortcut)
        }
    }
}
