use super::menu::Command;
use super::{Document, Key, Layout, Ui, Vec2, egui, vec2};

#[derive(Default, Clone, Copy)]
pub(super) struct Selection {
    pub(super) anchor: usize,
    pub(super) caret: usize,
    goal_x: Option<f32>,
}

pub(super) fn primary(m: egui::Modifiers) -> bool {
    !m.alt
        && if cfg!(target_os = "macos") {
            !m.ctrl && (m.mac_cmd || m.command)
        } else {
            !m.mac_cmd && (m.ctrl || m.command)
        }
}

impl Selection {
    pub(super) fn at(caret: usize) -> Self {
        Self {
            anchor: caret,
            caret,
            goal_x: None,
        }
    }

    pub(super) fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub(super) fn pointer(
        &mut self,
        ui: &Ui,
        focus: &egui::Response,
        doc: &Document,
        layout: &Layout,
        offset: Vec2,
    ) -> Option<Vec2> {
        let (pressed, down, shift) =
            ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.shift));
        if !(focus.is_pointer_button_down_on() && down
            || focus.clicked_by(egui::PointerButton::Primary)
            || focus.drag_stopped_by(egui::PointerButton::Primary))
        {
            return None;
        }
        let pos = focus.interact_pointer_pos()?;
        focus.request_focus();
        let local = pos - focus.rect.min;
        let line = (((local.y as f64 + offset.y as f64) / layout.stride as f64) as usize).min(doc.line_count() - 1);
        self.caret = if local.x < layout.gutter {
            doc.line_to_char(line)?
        } else {
            layout.hit(ui, doc, line, local.x - layout.gutter + offset.x)
        };
        self.goal_x = None;
        if pressed && !shift {
            self.anchor = self.caret;
        }
        if focus.dragged() && !focus.rect.contains(pos) {
            let delta = pos - focus.rect.clamp(pos);
            let updated = (offset + delta.clamp(Vec2::splat(-40.), Vec2::splat(40.)))
                .clamp(Vec2::ZERO, (layout.extent - focus.rect.size()).max(Vec2::ZERO));
            if updated != offset {
                ui.ctx().request_repaint();
            }
            return Some(updated);
        }
        None
    }

    pub(super) fn keyboard(
        &mut self,
        ui: &Ui,
        focus: &egui::Response,
        doc: &mut Document,
        layout: &Layout,
        offset: Vec2,
        state: &mut super::Input,
    ) -> Option<Vec2> {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                focus.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    tab: true,
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });

        use egui::{Event, ImeEvent};
        let mut actions = Vec::new();
        ui.input_mut(|input| {
            input.events.retain_mut(|event| {
                let take = match event {
                    Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_) => true,
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers: m,
                        ..
                    } if !m.alt => {
                        Command::shortcut(*key, *m).is_some()
                            || matches!(
                                *key,
                                Key::Backspace
                                    | Key::Delete
                                    | Key::Enter
                                    | Key::ArrowUp
                                    | Key::ArrowDown
                                    | Key::ArrowLeft
                                    | Key::ArrowRight
                                    | Key::Home
                                    | Key::End
                                    | Key::PageUp
                                    | Key::PageDown
                            )
                    }
                    _ => false,
                };
                if take {
                    actions.push(std::mem::replace(event, Event::Copy));
                }
                !take
            })
        });
        let page = ((focus.rect.height() / layout.stride) as usize)
            .saturating_sub(1)
            .max(1);
        let mut moved = false;
        for event in actions {
            let range = self.range();
            let next = match event {
                Event::Ime(ImeEvent::Preedit { text, .. }) => {
                    state.preedit = text;
                    continue;
                }
                Event::Ime(ImeEvent::Commit(value)) => {
                    state.preedit.clear();
                    if value.is_empty() {
                        continue;
                    }
                    doc.replace(range, &value)
                }
                Event::Ime(ImeEvent::DeleteSurrounding {
                    before_chars,
                    after_chars,
                }) => doc.replace(
                    self.caret.saturating_sub(before_chars)
                        ..self.caret.saturating_add(after_chars).min(doc.char_count()),
                    "",
                ),
                Event::Ime(_) => {
                    state.preedit.clear();
                    continue;
                }
                _ if !state.preedit.is_empty() => continue,
                Event::Text(value) => {
                    moved |= self.update(doc.type_text(self.anchor, self.caret, &value));
                    continue;
                }
                Event::Paste(value) => doc.replace(range, &value),
                Event::Copy | Event::Cut => {
                    let cmd = if matches!(event, Event::Copy) {
                        Command::Copy
                    } else {
                        Command::Cut
                    };
                    moved |= cmd.apply(ui, doc, self, state);
                    continue;
                }
                Event::Key {
                    key,
                    modifiers: m,
                    repeat,
                    ..
                } => {
                    if let Some(command) = Command::shortcut(key, m) {
                        if !repeat || key != Key::S {
                            moved |= command.apply(ui, doc, self, state);
                        }
                        continue;
                    }
                    match key {
                        Key::Backspace | Key::Delete if !range.is_empty() => doc.replace(range, ""),
                        Key::Backspace | Key::Delete => doc.delete(self.caret, key == Key::Delete),
                        Key::Enter => doc.newline(range),
                        _ => {
                            self.navigate(ui, doc, layout, key, m, page)?;
                            moved = true;
                            continue;
                        }
                    }
                }
                _ => continue,
            };
            if let Some(at) = next {
                self.caret = at;
                self.anchor = at;
                self.goal_x = None;
                moved = true;
            }
        }
        if !moved {
            return None;
        }
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        self.reveal(ui, focus, doc, layout, offset)
    }

    pub(super) fn update(&mut self, result: Option<(usize, usize)>) -> bool {
        let Some((anchor, caret)) = result else { return false };
        *self = Self::at(caret);
        self.anchor = anchor;
        true
    }

    pub(super) fn reveal(
        &self,
        ui: &Ui,
        focus: &egui::Response,
        doc: &Document,
        layout: &Layout,
        offset: Vec2,
    ) -> Option<Vec2> {
        let x = layout.x(ui, doc, self.caret);
        let line = doc.char_to_line(self.caret)?;
        let y = (line as f64 * layout.stride as f64) as f32;
        let size = focus.rect.size();
        let visible = vec2(
            (size.x - layout.gutter - 12.).max(0.),
            (size.y - layout.stride - 4.).max(0.),
        );
        let caret = vec2(x, y);
        Some(
            offset
                .min(vec2(x, layout.reveal_top(doc, line, size.y)))
                .max(caret - visible)
                .clamp(Vec2::ZERO, (layout.extent - size).max(Vec2::ZERO)),
        )
    }

    fn navigate(
        &mut self,
        ui: &Ui,
        doc: &Document,
        layout: &Layout,
        key: Key,
        m: egui::Modifiers,
        page: usize,
    ) -> Option<()> {
        let line = doc.char_to_line(self.caret)?;
        let range = doc.line_range(line)?;
        let selection = self.range();
        let command = m.command || m.ctrl || m.mac_cmd;
        let goal = self.goal_x.take();
        self.caret = match key {
            Key::Home if command => 0,
            Key::End if command => doc.char_count(),
            Key::Home => range.start,
            Key::End => range.end,
            Key::ArrowLeft if !m.shift && !selection.is_empty() => selection.start,
            Key::ArrowRight if !m.shift && !selection.is_empty() => selection.end,
            Key::ArrowLeft if self.caret == range.start => doc.line_range(line.saturating_sub(1))?.end.min(self.caret),
            Key::ArrowRight if self.caret == range.end => doc.line_to_char(line + 1).unwrap_or(doc.char_count()),
            Key::ArrowLeft => doc.boundary(self.caret, false),
            Key::ArrowRight => doc.boundary(self.caret, true),
            _ => {
                let x = goal.unwrap_or_else(|| layout.x(ui, doc, self.caret));
                self.goal_x = Some(x);
                let count = if matches!(key, Key::PageDown | Key::PageUp) {
                    page
                } else {
                    1
                };
                let target = if matches!(key, Key::ArrowUp | Key::PageUp) {
                    line.saturating_sub(count)
                } else {
                    (line + count).min(doc.line_count() - 1)
                };
                layout.hit(ui, doc, target, x)
            }
        };
        if !m.shift {
            self.anchor = self.caret;
        }
        Some(())
    }
}
