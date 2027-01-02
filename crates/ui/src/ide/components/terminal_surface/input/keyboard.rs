use super::{Action, Event, Input, Ui, modifiers};
use crate::ide::components::terminal_surface::Selection;
use app_terminal::{Key, KeyAction};
use eframe::egui::{self, Event as E, ImeEvent, Key as K};

impl Input {
    pub fn keyboard(&mut self, ui: &Ui, report_releases: bool, selection: &mut Selection, live: bool) {
        let (mods, events) = take_events(ui);
        let mut events = events.into_iter().peekable();
        while let Some(event) = events.next() {
            match event {
                E::Copy | E::Cut => {
                    let ctrl = mods.ctrl || !cfg!(target_os = "macos") && !mods.mac_cmd;
                    self.copy(ui, selection, matches!(event, E::Cut), live && ctrl);
                }
                E::Paste(text) if live => {
                    selection.clear();
                    if !text.is_empty() && self.paste(&text) {
                        break;
                    }
                }
                E::Ime(ime) if live => match ime {
                    ImeEvent::Preedit { text, .. } => self.preedit = text,
                    ImeEvent::Commit(value) => {
                        self.preedit.clear();
                        selection.clear();
                        if matches!(events.peek(),Some(E::Text(s)) if *s == value) {
                            events.next();
                        }
                        self.text(value);
                    }
                    _ => self.preedit.clear(),
                },
                E::Text(text) if live && self.preedit.is_empty() => {
                    selection.clear();
                    self.text(text);
                }
                E::Key {
                    key,
                    modifiers: mods,
                    pressed,
                    repeat,
                    ..
                } if self.preedit.is_empty() => {
                    if let Some(command) = clipboard(key, mods) {
                        // egui-winit normally substitutes a clipboard event for the key press.
                        if pressed && !matches!(events.peek(), Some(E::Copy | E::Cut | E::Paste(_))) {
                            match command {
                                Clipboard::Paste if live => {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste)
                                }
                                Clipboard::Paste => {}
                                Clipboard::Copy | Clipboard::Cut => self.copy(
                                    ui,
                                    selection,
                                    matches!(command, Clipboard::Cut),
                                    live && mods.ctrl && !mods.shift,
                                ),
                            }
                        }
                        continue;
                    }
                    if !live || !pressed && !report_releases {
                        continue;
                    }
                    let Some(key) = key_code(key) else {
                        continue;
                    };
                    let action = if !pressed {
                        KeyAction::Release
                    } else if repeat {
                        KeyAction::Repeat
                    } else {
                        KeyAction::Press
                    };
                    // Printable keys are followed by Text. Dead keys alone must never type a fallback.
                    let mut text = None;
                    if pressed && let Key::Character(c) = key {
                        if let Some(E::Text(s)) = events.peek() {
                            if s.chars().count() != 1 || mods.ctrl && mods.alt {
                                continue;
                            }
                            text = s.chars().next().filter(|c| !c.is_control());
                            events.next();
                        } else if !(mods.ctrl || mods.alt || mods.mac_cmd) {
                            continue;
                        } else if !mods.ctrl && mods.alt {
                            text = Some(c);
                        }
                    }
                    if pressed {
                        selection.clear();
                    }
                    self.queue(Action::Event(Event::Key {
                        key,
                        action,
                        modifiers: modifiers(mods),
                        text,
                    }));
                }
                _ => {}
            }
        }
    }

    fn copy(&mut self, ui: &Ui, selection: &Selection, cut: bool, control: bool) {
        if let Some(text) = selection.text() {
            ui.ctx().copy_text(text);
        } else if control {
            self.queue(Action::Event(Event::Key {
                key: Key::Character(if cut { 'x' } else { 'c' }),
                action: KeyAction::Press,
                modifiers: app_terminal::Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
                text: None,
            }));
        }
    }

    fn text(&mut self, text: String) {
        if text.len() > 16 * 1024 {
            self.overflow = true;
        } else if !text.is_empty() && !text.chars().any(char::is_control) {
            self.queue(Action::Text(text));
        }
    }
}

fn take_events(ui: &Ui) -> (egui::Modifiers, Vec<E>) {
    let mut events = Vec::new();
    let mods = ui.input_mut(|i| {
        i.events.retain_mut(|event| {
            if matches!(
                event,
                E::Key { .. } | E::Ime(_) | E::Text(_) | E::Copy | E::Cut | E::Paste(_) | E::PasteImage(_)
            ) {
                events.push(std::mem::replace(event, E::Copy));
                return false;
            }
            true
        });
        i.modifiers
    });
    (mods, events)
}

enum Clipboard {
    Copy,
    Cut,
    Paste,
}

fn clipboard(key: K, mods: egui::Modifiers) -> Option<Clipboard> {
    let chord = (mods.command || mods.ctrl || mods.mac_cmd) && !mods.alt;
    match key {
        K::C if chord => Some(Clipboard::Copy),
        K::X if chord => Some(Clipboard::Cut),
        K::V if chord => Some(Clipboard::Paste),
        K::Copy => Some(Clipboard::Copy),
        K::Cut => Some(Clipboard::Cut),
        K::Paste => Some(Clipboard::Paste),
        _ => None,
    }
}

fn key_code(key: K) -> Option<Key> {
    Some(match key {
        K::ArrowLeft => Key::ArrowLeft,
        K::ArrowRight => Key::ArrowRight,
        K::ArrowUp => Key::ArrowUp,
        K::ArrowDown => Key::ArrowDown,
        K::Tab => Key::Tab,
        K::Escape => Key::Escape,
        K::Enter => Key::Enter,
        K::Backspace => Key::Backspace,
        K::Delete => Key::Delete,
        K::Insert => Key::Insert,
        K::End => Key::End,
        K::Home => Key::Home,
        K::PageUp => Key::PageUp,
        K::PageDown => Key::PageDown,
        K::Space => Key::Character(' '),
        K::Minus => Key::Character('-'),
        K::Quote => Key::Character('\''),
        _ => {
            let symbol = key.symbol_or_name();
            if symbol.len() == 1 {
                Key::Character(symbol.chars().next()?.to_ascii_lowercase())
            } else {
                Key::Function(symbol.strip_prefix('F')?.parse().ok()?)
            }
        }
    })
}
