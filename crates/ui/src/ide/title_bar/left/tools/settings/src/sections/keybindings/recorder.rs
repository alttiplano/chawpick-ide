use app_i18n::Text;
use app_preferences::{Binding, PreferenceStore, Shortcut, ShortcutIssue};
use egui::{Context, Event, Key, Modifiers, Ui};

const WARNING_SECONDS: f64 = 2.5;

pub(super) struct Rejection {
    pub issue: ShortcutIssue,
    pub label: String,
    pub since: f64,
}

/// Backquote follows the physical key left of 1. Letters and digits keep their layout.
pub fn shortcut(key: Key, physical_key: Option<Key>, modifiers: Modifiers) -> Option<Shortcut> {
    platform_shortcut(key, physical_key, modifiers, cfg!(target_os = "macos")).ok()
}

fn platform_shortcut(
    key: Key,
    physical_key: Option<Key>,
    modifiers: Modifiers,
    mac: bool,
) -> Result<Shortcut, ShortcutIssue> {
    if (mac && modifiers.ctrl) || (!mac && modifiers.mac_cmd) {
        return Err(ShortcutIssue::Unsupported);
    }
    let key = match physical_key {
        Some(Key::Backtick) => Key::Backtick,
        Some(_) if key == Key::Backtick => return Err(ShortcutIssue::Unsupported),
        _ => key,
    };
    let key = match key.symbol_or_name().as_bytes() {
        _ if key == Key::Enter => Shortcut::ENTER,
        _ if key == Key::Backspace => Shortcut::BACKSPACE,
        [letter] => char::from(*letter),
        _ => return Err(ShortcutIssue::Unsupported),
    };
    let shortcut = Shortcut {
        key,
        alt: modifiers.alt,
        ctrl: if mac { modifiers.mac_cmd } else { modifiers.ctrl },
        shift: modifiers.shift,
    };
    match shortcut.issue() {
        Some(issue) => Err(issue),
        None => Ok(shortcut),
    }
}

fn rejected_label(key: Key, mods: Modifiers) -> String {
    let mac = cfg!(target_os = "macos");
    let names = if mac {
        egui::ModifierNames {
            concat: "+",
            ..egui::ModifierNames::SYMBOLS
        }
    } else {
        egui::ModifierNames::NAMES
    };
    egui::KeyboardShortcut::new(mods, key).format(&names, mac)
}

pub(crate) fn take_key(ctx: &Context) -> Option<(Key, Option<Key>, Modifiers)> {
    capture(ctx, false)
}

fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight | Key::ShiftLeft | Key::ShiftRight
    ) || (cfg!(target_os = "macos") && matches!(key, Key::SuperLeft | Key::SuperRight))
}

fn capture(ctx: &Context, clipboard: bool) -> Option<(Key, Option<Key>, Modifiers)> {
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
                // The modifier and the main key can arrive in the same frame.
                if !repeat && !is_modifier(*key) && pressed.is_none() {
                    pressed = Some((*key, *physical_key, *modifiers));
                }
                false
            }
            // egui-winit can translate these keystrokes before the recorder sees them.
            Event::Copy | Event::Cut | Event::Paste(_) => {
                if clipboard && pressed.is_none() {
                    let key = match event {
                        Event::Copy => Key::C,
                        Event::Cut => Key::X,
                        _ => Key::V,
                    };
                    let primary = if cfg!(target_os = "macos") {
                        Modifiers::MAC_CMD
                    } else {
                        Modifiers::CTRL
                    };
                    pressed = Some((key, None, primary));
                }
                false
            }
            Event::Text(_) => false,
            _ => true,
        });
        pressed
    })
}

#[derive(Default)]
pub(crate) struct Recorder {
    target: Option<Binding>,
    rejected: Option<Rejection>,
}

impl Recorder {
    pub(crate) fn is_recording(&self) -> bool {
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
        let now = ctx.input(|i| i.time);
        if self.rejected.is_some()
            && ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::Key { key, pressed: true, repeat: false, .. } if is_modifier(*key)))
            })
        {
            self.rejected = None;
        }
        if let Some((key, physical_key, mods)) = capture(ctx, true) {
            if key == Key::Escape {
                self.cancel();
                return;
            }
            if mods == Modifiers::NONE && key == Key::Backspace {
                self.apply(store, target, target.default_shortcut());
                return;
            }
            match platform_shortcut(key, physical_key, mods, cfg!(target_os = "macos")) {
                Ok(value) if value.key == Shortcut::ENTER && !matches!(target, Binding::Git(_)) => {
                    self.rejected = Some(Rejection {
                        issue: ShortcutIssue::Ide,
                        label: rejected_label(key, mods),
                        since: now,
                    });
                }
                Ok(value) => self.apply(store, target, Some(value)),
                Err(issue) => {
                    self.rejected = Some(Rejection {
                        issue,
                        label: rejected_label(key, mods),
                        since: now,
                    });
                }
            }
        }
        if let Some(rejected) = &self.rejected {
            let remaining = rejected.since + WARNING_SECONDS - now;
            if remaining > 0. {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
            } else {
                self.rejected = None;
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
            binding,
            if recording {
                Some(super::shortcut_row::Capture {
                    customized: view.store.preferences().controls.is_customized(binding),
                    rejected: self.rejected.as_ref(),
                    motion: view.motion,
                })
            } else {
                None
            },
        );
        if reset {
            self.apply(view.store, binding, binding.default_shortcut());
            ui.ctx().request_repaint();
        } else if clear {
            self.apply(view.store, binding, None);
            ui.ctx().request_repaint();
        } else if row.clicked() || (recording && row.clicked_elsewhere()) {
            self.cancel();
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
    let read = |key, mods, mac| platform_shortcut(key, None, mods, mac).ok();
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

#[test]
fn primary_keys_round_trip_between_desktops() {
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    let cmd = Modifiers::MAC_CMD | Modifiers::COMMAND;
    for key in [Key::T, Key::J, Key::Num3, Key::Backtick] {
        for extra in [Modifiers::NONE, Modifiers::SHIFT] {
            let windows_linux = platform_shortcut(key, None, ctrl | extra, false).unwrap();
            let mac = platform_shortcut(key, None, cmd | extra, true).unwrap();
            assert_eq!(windows_linux, mac);
        }
    }
    for (primary, mac) in [(ctrl, false), (cmd, true)] {
        for (key, mods, action) in [
            (Key::Num1, Modifiers::ALT, app_preferences::GitCommand::StageAll),
            (Key::Num2, Modifiers::ALT, app_preferences::GitCommand::FocusMessage),
            (Key::Num3, Modifiers::ALT, app_preferences::GitCommand::UnstageAll),
            (Key::Enter, Modifiers::ALT, app_preferences::GitCommand::Commit),
            (
                Key::Enter,
                primary | Modifiers::ALT,
                app_preferences::GitCommand::ReviewPush,
            ),
        ] {
            assert_eq!(platform_shortcut(key, None, mods, mac), Ok(action.default_shortcut()));
        }
        assert!(platform_shortcut(Key::Enter, None, Modifiers::NONE, mac).is_err());
        let reset = primary | Modifiers::SHIFT | Modifiers::ALT;
        assert_eq!(
            platform_shortcut(Key::Backspace, None, reset, mac),
            Ok(app_preferences::Controls::DEFAULT_GIT_RESET)
        );
        for mods in [
            Modifiers::NONE,
            primary,
            primary | Modifiers::ALT,
            primary | Modifiers::SHIFT,
            Modifiers::ALT | Modifiers::SHIFT,
        ] {
            assert!(platform_shortcut(Key::Backspace, None, mods, mac).is_err());
        }
        for key in [Key::Q, Key::W, Key::M, Key::H, Key::F, Key::Num0] {
            assert!(platform_shortcut(key, None, primary, mac).is_err());
        }
        assert!(platform_shortcut(Key::Q, None, Modifiers::ALT, mac).is_ok());
        assert_eq!(
            platform_shortcut(Key::Quote, Some(Key::Backtick), primary | Modifiers::ALT, mac),
            Ok(app_preferences::Controls::DEFAULT_START_MENU)
        );
    }
}
