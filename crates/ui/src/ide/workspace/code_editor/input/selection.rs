use super::{Document, Layout, Ui, Vec2, egui, vec2};

#[derive(Default, Clone, Copy)]
pub(in crate::ide::workspace::code_editor) struct Selection {
    pub(in crate::ide::workspace::code_editor) anchor: usize,
    pub(in crate::ide::workspace::code_editor) caret: usize,
    pub(super) goal_x: Option<f32>,
}

impl Selection {
    pub(in crate::ide::workspace::code_editor) fn at(caret: usize) -> Self {
        Self {
            anchor: caret,
            caret,
            goal_x: None,
        }
    }

    pub(in crate::ide::workspace::code_editor) fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub(super) fn update(&mut self, result: Option<(usize, usize)>) -> bool {
        let Some((anchor, caret)) = result else { return false };
        *self = Self::at(caret);
        self.anchor = anchor;
        true
    }

    pub(in crate::ide::workspace::code_editor) fn reveal(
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
}
