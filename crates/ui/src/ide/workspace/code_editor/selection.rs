use super::{Document, Key, Layout, Ui, Vec2, egui, vec2};

#[derive(Default, Clone, Copy)]
pub(super) struct Selection {
    pub(super) anchor: usize,
    pub(super) caret: usize,
    goal_x: Option<f32>,
}

pub(super) fn primary(m: egui::Modifiers) -> bool {
    !m.alt && (m.command || if cfg!(target_os = "macos") { m.mac_cmd } else { m.ctrl })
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
        let line = (((local.y + offset.y) / layout.stride) as usize).min(doc.line_count() - 1);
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
        let preedit = &mut state.preedit;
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
                        let command = primary(*m);
                        match key {
                            Key::A | Key::C | Key::X => command && !m.shift,
                            Key::Z | Key::S => command,
                            Key::Tab => !command && !m.shift,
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
                            | Key::PageDown => true,
                            _ => false,
                        }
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
                    *preedit = text;
                    continue;
                }
                Event::Ime(ImeEvent::Commit(value)) => {
                    preedit.clear();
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
                    preedit.clear();
                    continue;
                }
                _ if !preedit.is_empty() => continue,
                Event::Text(value) | Event::Paste(value) => doc.replace(range, &value),
                Event::Copy
                | Event::Cut
                | Event::Key {
                    key: Key::C | Key::X, ..
                } => {
                    if range.is_empty() {
                        continue;
                    }
                    ui.ctx().copy_text(doc.text_range(range.clone())?);
                    if matches!(event, Event::Copy | Event::Key { key: Key::C, .. }) {
                        continue;
                    }
                    doc.replace(range, "")
                }
                Event::Key {
                    key: Key::S,
                    modifiers,
                    repeat,
                    ..
                } => {
                    if !repeat {
                        state.save = Some(super::ProjectAction::SaveFile(doc.snapshot(), modifiers.shift));
                    }
                    continue;
                }
                Event::Key { key, modifiers: m, .. } => match key {
                    Key::Z if m.shift => doc.redo(),
                    Key::Z => doc.undo(),
                    Key::Backspace | Key::Delete if !range.is_empty() => doc.replace(range, ""),
                    Key::Backspace | Key::Delete => doc.delete(self.caret, key == Key::Delete),
                    Key::Enter => {
                        let line = doc.char_to_line(range.start)?;
                        let end = doc.line_range(line)?.end;
                        let crlf = doc.line_to_char(line + 1) == Some(end + 2)
                            || (line > 0
                                && line + 1 == doc.line_count()
                                && doc.line_range(line - 1)?.end + 2 == doc.line_to_char(line)?);
                        doc.replace(range, if crlf { "\r\n" } else { "\n" })
                    }
                    Key::Tab => doc.replace(range, "\t"),
                    _ => {
                        self.navigate(ui, doc, layout, key, m, page)?;
                        moved = true;
                        continue;
                    }
                },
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

    pub(super) fn reveal(
        &self,
        ui: &Ui,
        focus: &egui::Response,
        doc: &Document,
        layout: &Layout,
        offset: Vec2,
    ) -> Option<Vec2> {
        let x = layout.x(ui, doc, self.caret);
        let y = doc.char_to_line(self.caret)? as f32 * layout.stride;
        let size = focus.rect.size();
        let visible = vec2(
            (size.x - layout.gutter - 12.).max(0.),
            (size.y - layout.stride - 4.).max(0.),
        );
        let caret = vec2(x, y);
        Some(
            offset
                .min(caret)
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
            Key::A => {
                self.anchor = 0;
                self.caret = doc.char_count();
                return Some(());
            }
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
