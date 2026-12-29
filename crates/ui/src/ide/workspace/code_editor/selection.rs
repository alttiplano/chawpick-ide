use super::{Document, Key, Layout, Ui, Vec2, egui, vec2};

#[derive(Default, Clone, Copy)]
pub(super) struct Selection {
    anchor: usize,
    pub(super) caret: usize,
    goal_x: Option<f32>,
}

impl Selection {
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
        doc: &Document,
        layout: &Layout,
        offset: Vec2,
    ) -> Option<Vec2> {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                focus.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let mut actions = Vec::new();
        ui.input_mut(|input| {
            input.events.retain(|event| {
                if matches!(event, egui::Event::Copy) {
                    actions.push((Key::C, egui::Modifiers::NONE));
                    return false;
                }
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } = event
                else {
                    return true;
                };
                if m.alt {
                    return true;
                }
                let command = m.command || if cfg!(target_os = "macos") { m.mac_cmd } else { m.ctrl };
                match key {
                    Key::C | Key::A if command && !m.shift => actions.push((*key, *m)),
                    Key::ArrowUp
                    | Key::ArrowDown
                    | Key::ArrowLeft
                    | Key::ArrowRight
                    | Key::Home
                    | Key::End
                    | Key::PageDown
                    | Key::PageUp => actions.push((*key, *m)),
                    _ => return true,
                }
                false
            })
        });
        let mut moved = false;
        let mut copy = None;
        let page = ((focus.rect.height() / layout.stride) as usize)
            .saturating_sub(1)
            .max(1);
        for (key, m) in actions {
            if key == Key::C {
                let range = self.range();
                if !range.is_empty() {
                    copy = Some(range);
                }
                continue;
            }
            moved = true;
            self.navigate(ui, doc, layout, key, m, page)?;
        }
        if let Some(text) = copy.and_then(|range| doc.text_range(range)) {
            ui.ctx().copy_text(text);
        }
        if !moved {
            return None;
        }

        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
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
            Key::ArrowLeft => self.caret - 1,
            Key::ArrowRight => self.caret + 1,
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
