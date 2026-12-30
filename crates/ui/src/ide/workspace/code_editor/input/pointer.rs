use super::{Document, Layout, Selection, Ui, Vec2, egui};

impl Selection {
    pub(in crate::ide::workspace::code_editor) fn pointer(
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
}
