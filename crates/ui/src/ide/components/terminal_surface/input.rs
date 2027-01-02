mod keyboard;
mod mouse;
mod paste;

use super::{Grid, Screen, Ui};
use app_design::theme::Palette;
use app_terminal::{Error, Input as Event, MouseButton, SessionId, Sessions, Size};
use eframe::egui::{self, Rect, vec2};
use std::collections::VecDeque;

pub(super) enum Action {
    Resize(Size),
    Scroll(isize),
    Text(String),
    Event(Event),
    Paste(app_terminal::Paste),
}

#[derive(Default)]
pub(super) struct Input {
    pending: VecDeque<Action>,
    requested: Option<Size>,
    preedit: String,
    focus: bool,
    prompt: Option<paste::Prompt>,
    button: Option<MouseButton>,
    wheel: f32,
    overflow: bool,
}

impl Input {
    pub fn resize(&mut self, screen: &Screen, size: Size) {
        if self.requested.unwrap_or(screen.size) != size {
            if let Some(Action::Resize(last)) = self.pending.back_mut() {
                *last = size;
            } else {
                self.queue(Action::Resize(size));
                if self.overflow {
                    return;
                }
            }
        }
        self.requested = Some(size);
    }

    pub fn scroll(&mut self, lines: isize) {
        if let Some(Action::Scroll(last)) = self.pending.back_mut() {
            *last = last.saturating_add(lines);
        } else {
            self.queue(Action::Scroll(lines));
        }
    }

    fn queue(&mut self, action: Action) {
        if self.pending.len() < 256 {
            self.pending.push_back(action);
        } else {
            self.overflow = true;
        }
    }

    pub fn focus(&mut self, focused: bool) {
        if self.focus != focused {
            self.queue(Action::Event(Event::Focus(focused)));
            self.focus = focused;
        }
        if !focused {
            self.preedit.clear();
        }
    }

    pub fn composition(&self, ui: &Ui, grid: &Grid, screen: &Screen) {
        let (x, y) = screen.cursor.unwrap_or_default();
        let pos = grid.position(x.into(), y.into());
        ui.ctx().output_mut(|out| {
            out.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: grid.rect,
                cursor_rect: Rect::from_min_size(pos, vec2(1., grid.cell.y)),
                should_interrupt_composition: false,
            })
        });
        if !self.preedit.is_empty() {
            let colors = Palette::of(ui.ctx());
            let painter = ui.painter_at(grid.rect);
            let text = painter.layout_no_wrap(self.preedit.clone(), grid.font.clone(), colors.foreground);
            let rect = Rect::from_min_size(pos, text.size());
            painter.rect_filled(rect, 0., colors.background);
            painter.hline(rect.x_range(), rect.bottom(), (1., colors.info));
            painter.galley(pos, text, colors.foreground);
        }
    }

    pub fn flush(&mut self, sessions: &Sessions, id: SessionId) -> Result<(), Error> {
        while let Some(next) = self.pending.front() {
            match next {
                Action::Resize(size) => sessions.resize(id, *size)?,
                Action::Scroll(lines) => sessions.scroll(id, *lines)?,
                Action::Paste(paste) => sessions.paste(id, paste)?,
                Action::Event(event) => sessions.input(id, *event)?,
                Action::Text(text) => sessions.write(id, text.as_bytes())?,
            }
            self.pending.pop_front();
        }
        if std::mem::take(&mut self.overflow) {
            return Err(Error::InputTooLarge);
        }
        Ok(())
    }
}

fn modifiers(m: egui::Modifiers) -> app_terminal::Modifiers {
    app_terminal::Modifiers {
        ctrl: m.ctrl,
        alt: m.alt,
        shift: m.shift,
        super_key: m.mac_cmd,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::{
        components::terminal_surface::{Selection, focused, lock_focus},
        shortcuts,
    };
    use crate::test_support::{Window, press};
    use app_terminal::{Key, KeyAction, Target};
    use egui::{Event as E, Id, Key as K, Modifiers, Sense};

    fn chord(key: K, modifiers: Modifiers) -> E {
        E::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn release(key: K) -> E {
        E::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn source_control_shortcuts_stay_in_shell_and_agent_sessions() {
        use app_preferences::Controls;
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        for target in [Target::Shell, Target::Agent] {
            for key in [K::Num1, K::Num2, K::Num3, K::Enter] {
                window.frame(vec![chord(key, Modifiers::ALT), release(key)], |ui| {
                    let id = Id::unique("terminal-shortcuts");
                    ui.interact(ui.max_rect(), id, Sense::click()).request_focus();
                    lock_focus(ui.ctx(), id, target);
                    assert!(shortcuts::pressed(ui.ctx(), &Controls::default(), false).is_none());
                    assert!(ui.input(|i| i.key_pressed(key)));
                });
            }
        }
    }

    #[test]
    fn global_shortcuts_never_reach_shell_or_agent_input() {
        use app_preferences::{Binding, Controls, ExplorerTab, Wheel};
        use app_window::test_support::PRIMARY_MODIFIER;

        for target in [Target::Shell, Target::Agent] {
            let window = Window::new(vec2(620., 300.), 1., 1.);
            let id = Id::unique("global-shortcuts");
            let mut input = Input::default();
            let mut selection = Selection::default();
            let mut controls = Controls::default();
            controls.wheels.push(Wheel::empty("Custom".into()));
            controls.set_shortcut(Binding::Wheel(1), app_settings::shortcut(K::B, None, PRIMARY_MODIFIER));
            let mut draw = |ui: &mut Ui, expected| {
                let rect = ui.allocate_space(vec2(80., 80.)).1;
                ui.interact(rect, id, Sense::click_and_drag()).request_focus();
                lock_focus(ui.ctx(), id, target);
                let action = shortcuts::pressed(ui.ctx(), &controls, false);
                assert_eq!(action.map(|a| a.binding), expected);
                input.keyboard(ui, true, &mut selection, true);
                assert!(input.pending.is_empty());
            };
            let primary = PRIMARY_MODIFIER;
            for (key, modifiers, binding) in [
                (K::Num1, primary, Binding::Explorer(ExplorerTab::Files)),
                (K::Num2, primary, Binding::Explorer(ExplorerTab::SourceControl)),
                (K::Num3, primary, Binding::Explorer(ExplorerTab::Search)),
                (K::Backtick, primary, Binding::ToggleMode),
                (K::Backtick, primary | Modifiers::ALT, Binding::StartMenu),
                (
                    K::Backspace,
                    primary | Modifiers::SHIFT | Modifiers::ALT,
                    Binding::GitReset,
                ),
                (K::R, Modifiers::ALT, Binding::Wheel(0)),
                (K::B, primary, Binding::Wheel(1)),
            ] {
                let events = || vec![chord(key, modifiers), E::Text(key.symbol_or_name().to_lowercase())];
                window.frame(events(), |ui| draw(ui, Some(binding)));
                window.frame(events(), |ui| draw(ui, None));
                window.frame(vec![release(key)], |ui| draw(ui, None));
            }
            let physical = |key, pressed| E::Key {
                key,
                physical_key: Some(K::Backtick),
                pressed,
                repeat: false,
                modifiers: if pressed {
                    primary | Modifiers::ALT
                } else {
                    Modifiers::NONE
                },
            };
            window.frame(vec![physical(K::Pipe, true), E::Text("¬".into())], |ui| {
                draw(ui, Some(Binding::StartMenu));
            });
            window.frame(vec![physical(K::Quote, false)], |ui| draw(ui, None));
        }
    }

    #[test]
    fn bottom_shortcut_toggles_even_when_the_shell_has_keyboard_focus() {
        use crate::ide::Ide;
        use app_preferences::{Binding, Controls, Panel};

        let window = Window::new(vec2(620., 300.), 1., 1.);
        let id = Id::unique("bottom-shortcut");
        let mut ide = Ide::default();
        let mut controls = Controls::default();
        let mut press = |key: K, controls: &Controls, handled: bool| {
            let text = key.symbol_or_name().to_lowercase();
            window.frame(vec![chord(key, Modifiers::ALT), E::Text(text), release(key)], |ui| {
                ide.handle_shortcuts(ui.ctx(), controls, &mut Default::default());
                assert_eq!(ui.input(|i| i.key_pressed(key)), !handled);
                assert_eq!(ui.input(|i| i.events.iter().any(|e| matches!(e, E::Text(_)))), !handled);
                if ide.panels.visibility.bottom {
                    let rect = ui.allocate_space(vec2(80., 80.)).1;
                    ui.interact(rect, id, Sense::click_and_drag()).request_focus();
                    lock_focus(ui.ctx(), id, Target::Shell);
                } else {
                    ui.memory_mut(|m| m.surrender_focus(id));
                }
            });
            ide.panels.visibility.bottom
        };
        assert!(press(K::W, &controls, true));
        assert!(press(K::Q, &controls, false));
        assert!(!press(K::W, &controls, true));
        assert!(press(K::W, &controls, true));
        let bottom = Binding::Panel(Panel::Bottom);
        controls.set_shortcut(bottom, None);
        assert!(press(K::W, &controls, false));
        controls.set_shortcut(bottom, app_settings::shortcut(K::M, None, Modifiers::ALT));
        assert!(!press(K::M, &controls, true));
    }

    #[test]
    fn only_the_focused_terminal_consumes_editor_and_workspace_keys() {
        let window = Window::new(vec2(620., 300.), 1., 1.);
        let id = Id::unique("keyboard-test");
        let mut input = Input::default();
        let mut selection = Selection::default();
        let mut editor = String::new();
        let mut draw = |ui: &mut Ui| {
            let rect = ui.allocate_space(vec2(80., 80.)).1;
            let response = ui.interact(rect, id, Sense::click_and_drag());
            if response.has_focus() {
                assert!(shortcuts::workspace(ui.ctx(), true).is_none());
                lock_focus(ui.ctx(), id, Target::Agent);
                input.keyboard(ui, false, &mut selection, true);
                assert!(ui.input(|i| {
                    !i.events
                        .iter()
                        .any(|e| matches!(e, E::Text(_) | E::Key { .. } | E::Copy | E::Cut))
                }));
            }
            ui.text_edit_singleline(&mut editor);
        };
        window.frame(vec![], |ui| {
            draw(ui);
            ui.memory_mut(|m| m.request_focus(id));
        });
        window.frame(vec![], &mut draw);
        window.frame(vec![chord(K::W, Modifiers::ALT), release(K::W)], |ui| {
            assert_eq!(super::super::focused_target(ui.ctx()), Some(Target::Agent));
            assert!(shortcuts::pressed(ui.ctx(), &Default::default(), false).is_none());
            assert!(ui.input(|i| i.key_pressed(K::W)));
            draw(ui);
        });
        for k in [K::ArrowUp, K::ArrowDown, K::ArrowLeft, K::ArrowRight, K::Tab, K::Escape] {
            window.frame(press(k), &mut draw);
            assert!(focused(window.context()));
        }
        window.frame(
            vec![
                chord(K::Enter, Modifiers::SHIFT),
                chord(K::C, Modifiers::CTRL),
                E::Copy,
                release(K::C),
                chord(K::X, Modifiers::CTRL),
                E::Cut,
                chord(K::C, Modifiers::ALT),
                E::Text("c".into()),
                release(K::C),
                chord(K::F, Modifiers::CTRL),
            ],
            &mut draw,
        );
        let out = window.run(vec![chord(K::V, Modifiers::CTRL | Modifiers::SHIFT)], &mut draw);
        assert_eq!(
            out.commands
                .iter()
                .filter(|c| matches!(c, egui::ViewportCommand::RequestPaste))
                .count(),
            1
        );
        assert!(editor.is_empty());
        let mut expected = vec![
            Key::Character('w'),
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Tab,
            Key::Escape,
            Key::Enter,
        ];
        if !cfg!(target_os = "macos") {
            expected.extend([Key::Character('c'), Key::Character('x')]);
        }
        expected.extend([Key::Character('c'), Key::Character('f')]);
        assert_eq!(input.pending.len(), expected.len());
        for (event, expected) in input.pending.iter().zip(expected) {
            let Action::Event(Event::Key {
                key,
                action: KeyAction::Press,
                modifiers,
                ..
            }) = event
            else {
                panic!("missing key")
            };
            assert!(*key == expected);
            assert_eq!(modifiers.shift, expected == Key::Enter);
        }
        window.context().memory_mut(|m| m.surrender_focus(id));
        window.frame(vec![chord(K::C, Modifiers::ALT), E::Text("c".into())], |ui| {
            assert!(!focused(ui.ctx()));
            assert!(matches!(
                shortcuts::workspace(ui.ctx(), true),
                Some(shortcuts::Workspace::Create(_))
            ));
        });
    }

    #[test]
    fn mouse_reporting_stays_in_its_view_and_uses_physical_pixels() {
        use app_terminal::MouseAction;
        use app_window::test_support::pointer;
        let window = Window::new(vec2(600., 480.), 2., 1.);
        let mut input = Input::default();
        let mut selection = Selection::default();
        let mut draw = |ui: &mut Ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(140., 120.), Sense::click_and_drag());
            let grid = Grid::new(ui, rect, 14).unwrap();
            assert!(input.mouse(ui, &response, &grid, true, &mut selection));
        };
        window.frame(vec![], &mut draw);
        for x in [240., 20.] {
            for down in [true, false] {
                window.frame(pointer(egui::pos2(x, 25.), Some(down)), &mut draw);
            }
        }
        let buttons: Vec<_> = input
            .pending
            .iter()
            .filter_map(|a| match a {
                Action::Event(Event::Mouse { action, x, y, .. }) if !matches!(action, MouseAction::Motion(_)) => {
                    Some((*action, *x, *y))
                }
                _ => None,
            })
            .collect();
        assert!(
            buttons
                == [
                    (MouseAction::Press(MouseButton::Left), 40, 50),
                    (MouseAction::Release(MouseButton::Left), 40, 50)
                ]
        );
    }
}
