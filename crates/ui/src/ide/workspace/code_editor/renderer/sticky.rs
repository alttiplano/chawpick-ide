use super::{Document, Layout, Palette, Rect, Ui, egui, pos2, vec2};
use app_design::theme::Accent;
use app_i18n::{Language, Text};

impl Layout {
    fn header_limit(&self, height: f32) -> usize {
        if self.sticky {
            ((height / self.stride) as usize).saturating_sub(2).min(2)
        } else {
            0
        }
    }

    pub(in crate::ide::workspace::code_editor) fn reveal_top(&self, doc: &Document, line: usize, height: f32) -> f32 {
        let count = doc.scope_lines(line, self.header_limit(height)).len();
        ((line - count) as f64 * self.stride as f64) as f32
    }

    pub(in crate::ide::workspace::code_editor) fn sticky_rows(
        &self,
        ui: &Ui,
        language: Language,
        doc: &Document,
        area: Rect,
        viewport: Rect,
        blocked: bool,
    ) -> Option<usize> {
        let first = (viewport.top() / self.stride) as usize;
        let limit = self.header_limit(viewport.height());
        if first == 0 || limit == 0 {
            return None;
        }
        // Follow the content below the overlay so a new section displaces its predecessor.
        let mut lines = doc.scope_lines(first + limit, limit);
        if let Some(slot) = lines.iter().enumerate().position(|(slot, &line)| line >= first + slot) {
            lines.truncate(slot);
        }
        if lines.is_empty() {
            return None;
        }
        let palette = Palette::of(ui.ctx());
        let width = viewport.width().min(area.width());
        let mut row = Rect::from_min_size(area.min, vec2(width, self.stride));
        let painter = ui.painter_at(area);
        let theme = ui.ctx().theme();
        let block = row.with_max_y(row.top() + self.stride * lines.len() as f32);
        let gradient = |rect: Rect, top, bottom| {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.left_top(), top);
            mesh.colored_vertex(rect.right_top(), top);
            mesh.colored_vertex(rect.right_bottom(), bottom);
            mesh.colored_vertex(rect.left_bottom(), bottom);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(mesh);
        };
        gradient(block, Palette::surface_gradient(theme)[0], self.syntax.trail);
        let shadow = Rect::from_min_size(block.left_bottom(), vec2(width, 7.));
        let opacity = if theme == egui::Theme::Dark { 90 } else { 24 };
        gradient(
            shadow,
            egui::Color32::from_black_alpha(opacity),
            egui::Color32::TRANSPARENT,
        );
        let mut jump = None;
        for line in lines {
            let response = ui.interact(
                row,
                ui.scope_id().with(("sticky", doc.id(), doc.revision(), line)),
                if blocked {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                },
            );
            let run = self.run(ui, doc, line, 0..(width / self.advance).ceil() as usize + 2, 0..0);
            if !blocked {
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        language.text_with(Text::JumpToSymbol, &[("name", run.galley.text().trim())]),
                    )
                });
                if response.clicked() {
                    response.surrender_focus();
                    jump = Some(line);
                }
            }
            if response.hovered() && !blocked {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                painter.rect_filled(row, 0., palette.control_hover);
            }
            let left = row.left() + self.gutter;
            self.line_number(&painter, left, row.center().y, line, false);
            self.divider(&painter, left, row);
            let header = ui.painter_at(row.with_min_x(left));
            self.whitespace(&header, &run, left, row);
            header.galley(
                pos2(left, row.center().y - run.galley.size().y / 2.),
                run.galley,
                self.syntax.text,
            );
            if response.has_focus() {
                painter.rect_stroke(row, 0., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
            }
            row = row.translate(vec2(0., self.stride));
        }
        painter.hline(block.x_range(), block.bottom() - 0.5, (1., self.gutter_line));
        jump
    }
}
