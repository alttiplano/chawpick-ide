use super::{Action, Event, Grid, Input, Ui, modifiers};
use crate::ide::components::terminal_surface::Selection;
use app_terminal::{MouseAction, MouseButton};
use eframe::egui::{self, PointerButton, Pos2, Response};

impl Input {
    pub fn mouse(
        &mut self,
        ui: &Ui,
        response: &Response,
        grid: &Grid,
        mouse_tracking: bool,
        selection: &mut Selection,
    ) -> bool {
        let mods = ui.input(|i| i.modifiers);
        if !mouse_tracking {
            self.button = None;
        }
        let tracking = mouse_tracking && (!mods.shift || self.button.is_some());
        if tracking && (response.contains_pointer() || self.button.is_some()) {
            ui.input(|i| {
                for event in &i.events {
                    match event {
                        egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers,
                        } => {
                            let button = match button {
                                PointerButton::Primary => MouseButton::Left,
                                PointerButton::Secondary => MouseButton::Right,
                                PointerButton::Middle => MouseButton::Middle,
                                _ => continue,
                            };
                            let action = if *pressed && grid.rect.contains(*pos) {
                                self.button = Some(button);
                                selection.clear();
                                MouseAction::Press(button)
                            } else if !*pressed && self.button == Some(button) {
                                self.button = None;
                                MouseAction::Release(button)
                            } else {
                                continue;
                            };
                            self.report(grid, action, *pos, *modifiers);
                        }
                        egui::Event::PointerMoved(pos) => {
                            self.report(grid, MouseAction::Motion(self.button), *pos, mods)
                        }
                        _ => {}
                    }
                }
            });
        }
        if response.hovered()
            && let Some(pos) = response.hover_pos()
        {
            self.wheel += ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y)) / grid.cell.y;
            let lines = self.wheel.trunc() as isize;
            if lines != 0 {
                self.wheel -= lines as f32;
                if tracking {
                    let button = if lines > 0 {
                        MouseButton::WheelUp
                    } else {
                        MouseButton::WheelDown
                    };
                    for _ in 0..lines.unsigned_abs().min(32) {
                        self.report(grid, MouseAction::Press(button), pos, mods);
                    }
                } else {
                    selection.clear();
                    self.scroll(lines.saturating_neg());
                }
            }
        }
        tracking
    }

    fn report(&mut self, grid: &Grid, action: MouseAction, pos: Pos2, mods: egui::Modifiers) {
        let size = grid.size;
        let coords = (pos - grid.rect.min) / grid.cell;
        self.queue(Action::Event(Event::Mouse {
            action,
            modifiers: modifiers(mods),
            x: ((coords.x * f32::from(size.cell_width)) as u16).min(size.columns * size.cell_width - 1),
            y: ((coords.y * f32::from(size.cell_height)) as u16).min(size.rows * size.cell_height - 1),
        }));
    }
}
