use super::components::terminal_surface;
use app_i18n::{Language, Text};
use app_preferences::{Binding, Controls, Shortcut};
use app_project::EditKind;
use eframe::egui::{Context, Event, Key, Modifiers, Pos2, Ui};

// Delete is a fixed workspace command outside the character-based shortcut store.
pub(super) const CLOSE_PROJECT: &str = if cfg!(target_os = "macos") {
    "⌘+Delete"
} else {
    "Ctrl+Delete"
};

fn close_chord(key: Key, modifiers: Modifiers, mac: bool) -> bool {
    !modifiers.alt
        && !modifiers.shift
        && if mac {
            // The Mac key labelled Delete is Backspace (0x33), not Forward Delete (0x75).
            modifiers.mac_cmd && !modifiers.ctrl && key == Key::Backspace
        } else {
            modifiers.ctrl && !modifiers.mac_cmd && key == Key::Delete
        }
}

pub(super) enum Workspace {
    Close,
    Restart,
    Create(EditKind),
}

// winit can emit text immediately after an Alt keypress. Consume the pair
// only when the shortcut was handled, including automatic repeats.
pub(super) fn retain_unhandled(events: &mut Vec<Event>, mut keep: impl FnMut(&Event) -> bool) {
    let mut handled = None;
    events.retain(|event| {
        if let Some((key, layout_text)) = handled.take()
            && let Event::Text(text) = event
            && (layout_text || text.eq_ignore_ascii_case(key))
        {
            return false;
        }
        let retained = keep(event);
        if !retained
            && let Event::Key {
                key,
                modifiers,
                physical_key,
                pressed: true,
                ..
            } = event
        {
            let alt = modifiers.alt && !modifiers.ctrl && !modifiers.command && !modifiers.mac_cmd;
            if !matches!(key, Key::ArrowLeft | Key::ArrowRight) {
                // The physical backquote can produce a different character on each layout.
                let backquote = physical_key.unwrap_or(*key) == Key::Backtick;
                handled = Some((key.symbol_or_name(), alt || backquote));
            }
        }
        retained
    });
}

pub(super) fn workspace(ctx: &Context, project_open: bool) -> Option<Workspace> {
    if terminal_surface::focused(ctx) {
        return None;
    }
    ctx.input_mut(|input| {
        let mut action = None;
        retain_unhandled(&mut input.events, |event| {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let command = if project_open && close_chord(*key, *modifiers, cfg!(target_os = "macos")) {
                Workspace::Close
            } else if project_open && *modifiers == Modifiers::ALT && matches!(key, Key::C | Key::X) {
                Workspace::Create(if *key == Key::C {
                    EditKind::NewFolder
                } else {
                    EditKind::NewFile
                })
            } else if *key == Key::R && *modifiers == Modifiers::ALT | Modifiers::SHIFT {
                Workspace::Restart
            } else {
                return true;
            };
            if !repeat {
                action.get_or_insert(command);
            }
            false
        });
        action
    })
}

pub(super) fn tooltip(ui: &mut Ui, language: Language, action: &str, key: Option<Shortcut>) {
    if let Some(key) = key.filter(|key| key.issue().is_none()) {
        let shortcut = key.to_string();
        ui.label(language.text_with(Text::PanelTooltip, &[("action", action), ("shortcut", &shortcut)]));
    } else {
        ui.label(action);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Triggered {
    pub binding: Binding,
    pub key: Key,
    pub shortcut: Shortcut,
    pub pointer: Option<Pos2>,
}

pub(super) fn pressed(ctx: &Context, controls: &Controls, start_menu_open: bool) -> Option<Triggered> {
    if eframe::egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some()) {
        return None;
    }
    let scope = if start_menu_open {
        Scope::StartMenu
    } else {
        Scope::Workspace
    };
    take(ctx, controls, scope)
}

pub(super) fn start_menu_pressed(ctx: &Context, controls: &Controls) -> bool {
    take(ctx, controls, Scope::StartMenu).is_some()
}

pub(super) fn consume_held(ctx: &Context, controls: &Controls) {
    take(ctx, controls, Scope::HeldOnly);
}

enum Scope {
    Workspace,
    StartMenu,
    HeldOnly,
}

fn take(ctx: &Context, controls: &Controls, scope: Scope) -> Option<Triggered> {
    let terminal = terminal_surface::focused_target(ctx);
    let editing = ctx.text_edit_focused();
    let allowed = |binding| match scope {
        Scope::HeldOnly => false,
        Scope::StartMenu => binding == Binding::StartMenu,
        Scope::Workspace => match binding {
            Binding::Explorer(_) | Binding::ToggleMode | Binding::StartMenu | Binding::Wheel(_) => true,
            Binding::Panel(app_preferences::Panel::Bottom) if terminal == Some(app_terminal::Target::Shell) => true,
            Binding::Panel(_) => terminal.is_none() && !editing,
        },
    };
    // Track releases for terminal protocols and repeats while a wheel covers the focused field.
    let id = eframe::egui::Id::unique("held-global-keys");
    let mut held = ctx.data(|d| d.get_temp::<Vec<Key>>(id)).unwrap_or_default();
    let was_held = !held.is_empty();
    let result = ctx.input_mut(|input| {
        let mut triggered = None;
        // The pointer can already have moved between the shortcut and the end of this frame.
        let mut pointer = input.pointer.latest_pos().map(|pos| pos - input.pointer.delta());
        retain_unhandled(&mut input.events, |e| {
            match e {
                Event::PointerMoved(pos) | Event::PointerButton { pos, .. } => pointer = Some(*pos),
                Event::PointerGone => pointer = None,
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat,
                    ..
                } if !held.is_empty() => {
                    let code = physical_key.unwrap_or(*key);
                    if held.contains(&code) {
                        if !repeat {
                            held.retain(|k| *k != code);
                        }
                        if !pressed || *repeat {
                            return false;
                        }
                    }
                }
                _ => {}
            }
            if let Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } = e
                && let Some(shortcut) = app_settings::shortcut(*key, *physical_key, *modifiers)
                && let Some(binding) = controls.lookup(shortcut)
                && allowed(binding)
            {
                if terminal.is_some() || matches!(binding, Binding::Wheel(_)) {
                    held.push(physical_key.unwrap_or(*key));
                }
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
    });
    if was_held || !held.is_empty() {
        ctx.data_mut(|d| d.insert_temp(id, held));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use app_preferences::{ExplorerTab, Panel};

    #[test]
    fn close_project_matches_only_the_platform_delete_chord() {
        assert!(close_chord(Key::Delete, Modifiers::CTRL, false));
        assert!(close_chord(Key::Backspace, Modifiers::MAC_CMD, true));
        assert!(!close_chord(Key::Delete, Modifiers::MAC_CMD, true));
        assert!(!close_chord(Key::Backspace, Modifiers::CTRL, false));
        assert!(!close_chord(Key::Delete, Modifiers::CTRL, true));
        for extra in [Modifiers::ALT, Modifiers::SHIFT] {
            assert!(!close_chord(Key::Delete, Modifiers::CTRL | extra, false));
            assert!(!close_chord(Key::Backspace, Modifiers::MAC_CMD | extra, true));
        }
    }

    #[test]
    fn backquote_follows_the_binding_in_text_fields_and_only_the_launcher_runs_inside_the_menu() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut controls = Controls::default();
        let ctrl = Shortcut {
            alt: false,
            ..Controls::DEFAULT_START_MENU
        };
        controls.set_shortcut(Binding::Panel(Panel::Left), Some(ctrl));
        let event = |modifiers| {
            [true, false]
                .map(|pressed| Event::Key {
                    key: Key::Quote,
                    physical_key: Some(Key::Backtick),
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .to_vec()
        };
        window.frame(event(app_window::test_support::PRIMARY_MODIFIER), |ui| {
            assert_eq!(
                pressed(ui.ctx(), &controls, false).unwrap().binding,
                Binding::Panel(Panel::Left)
            );
        });
        window.frame(event(app_window::test_support::PRIMARY_MODIFIER), |ui| {
            assert!(pressed(ui.ctx(), &controls, true).is_none());
            ui.text_edit_singleline(&mut String::new()).request_focus();
        });
        let primary = app_window::test_support::PRIMARY_MODIFIER;
        let mut draft = String::from("draft");
        for (modifiers, bindings, expected) in [
            (primary, &controls, None),
            (primary, &Controls::default(), Some(Binding::ToggleMode)),
            (primary | Modifiers::ALT, &controls, Some(Binding::StartMenu)),
        ] {
            window.frame(event(modifiers), |ui| {
                assert!(ui.ctx().text_edit_focused());
                assert_eq!(pressed(ui.ctx(), bindings, false).map(|t| t.binding), expected);
                assert_eq!(ui.input(|i| i.key_pressed(Key::Quote)), expected.is_none());
                ui.text_edit_singleline(&mut draft);
            });
        }
        assert_eq!(draft, "draft");
    }

    #[test]
    fn alt_shortcuts_consume_only_their_own_text() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut controls = Controls::default();
        let press = |key, modifiers| Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        for (key, tab) in [Key::Num1, Key::Num2, Key::Num3].into_iter().zip(ExplorerTab::ALL) {
            controls.set_shortcut(
                Binding::Explorer(tab),
                app_settings::shortcut(key, None, Modifiers::ALT),
            );
            let events = vec![
                press(key, Modifiers::ALT),
                Event::Text(key.symbol_or_name().into()),
                press(key, Modifiers::ALT),
                Event::Text(key.symbol_or_name().into()),
                press(Key::A, Modifiers::NONE),
                Event::Text("a".into()),
                press(Key::Q, Modifiers::CTRL | Modifiers::ALT),
                Event::Text("@".into()),
            ];
            window.frame(events, |ui| {
                assert_eq!(
                    pressed(ui.ctx(), &controls, false).unwrap().binding,
                    Binding::Explorer(tab)
                );
                ui.input(|i| {
                    let text: String = i
                        .events
                        .iter()
                        .filter_map(|e| match e {
                            Event::Text(s) => Some(s.as_str()),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(text, "a@");
                });
            });
        }
        controls.set_shortcut(Binding::Explorer(ExplorerTab::Files), None);
        window.frame(vec![press(Key::Num1, Modifiers::ALT), Event::Text("1".into())], |ui| {
            assert!(pressed(ui.ctx(), &controls, false).is_none());
            assert!(ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Text(s) if s == "1"))));
        });
    }

    #[test]
    fn exact_non_repeating_mode_panel_and_wheel_keys() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut controls = Controls::default();
        controls.wheels.push(app_preferences::Wheel::empty("Desktop".into()));
        controls.wheels[1].shortcut = app_settings::shortcut(Key::B, None, Modifiers::ALT);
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
                result = pressed(ui.ctx(), &controls, false).map(|t| t.binding);
            });
            result
        };
        let primary = app_window::test_support::PRIMARY_MODIFIER;
        assert_eq!(draw(Key::Backtick, primary), Some(Binding::ToggleMode));
        assert_eq!(draw(Key::Backtick, primary), None);
        for (key, tab) in [Key::Num1, Key::Num2, Key::Num3].into_iter().zip(ExplorerTab::ALL) {
            assert_eq!(draw(key, primary), Some(Binding::Explorer(tab)));
            assert_eq!(draw(key, primary), None);
        }
        for (key, panel) in [Key::Q, Key::W, Key::E].into_iter().zip(Panel::ALL) {
            assert_eq!(draw(key, Modifiers::ALT), Some(Binding::Panel(panel)));
            assert_eq!(draw(key, Modifiers::ALT), None);
        }
        assert_eq!(draw(Key::R, Modifiers::ALT), Some(Binding::Wheel(0)));
        assert_eq!(draw(Key::B, Modifiers::ALT), Some(Binding::Wheel(1)));
        assert_eq!(
            draw(Key::C, app_window::test_support::PRIMARY_MODIFIER | Modifiers::ALT),
            None
        );
        assert_eq!(draw(Key::D, Modifiers::NONE), None);
    }
}
