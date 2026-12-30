use super::{Command, Document, Input, Key, Layout, Selection, Ui, Vec2, egui};

impl Selection {
    pub(in crate::ide::workspace::code_editor) fn keyboard(
        &mut self,
        ui: &Ui,
        focus: &egui::Response,
        doc: &mut Document,
        layout: &Layout,
        offset: Vec2,
        state: &mut Input,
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
