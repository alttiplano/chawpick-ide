use super::ProjectView;
use app_design::theme::{Accent, Palette};
use eframe::egui::{self, Rect, Stroke, Ui, pos2, vec2};

const INDENT: f32 = 15.;

pub(super) fn indent(rect: Rect, depth: usize) -> f32 {
    (depth as f32 * INDENT).min((rect.width() - 78.).max(0.))
}

impl ProjectView {
    pub(super) fn branches(&self, ui: &Ui, rect: Rect, index: usize, stride: f32) {
        let depth = self.rows[index].depth;
        let count = depth.min((indent(rect, depth) / INDENT).ceil() as usize);
        if count == 0 {
            return;
        }
        // Use the full tree so scrolling never creates a tip at the viewport edge.
        let next = self.rows.get(index + 1).map_or(0, |row| row.depth);
        let stroke = Stroke::new(1., Palette::of(ui.ctx()).muted.gamma_multiply(0.32));
        let top = rect.top();
        let bottom = top + stride;
        for level in 0..count {
            let mut x = rect.left() + 8. + level as f32 * INDENT;
            if next > level {
                ui.painter().vline(x, top..=bottom, stroke);
                continue;
            }
            stroke.round_center_to_pixel(ui.pixels_per_point(), &mut x);
            let fade_length = stride * 0.75;
            let fade = egui::epaint::PathStroke::new_uv(stroke.width, move |_, pos| {
                stroke
                    .color
                    .gamma_multiply(((bottom - pos.y) / fade_length).clamp(0., 1.))
            });
            ui.painter().add(egui::Shape::line(
                vec![pos2(x, top), pos2(x, bottom - fade_length), pos2(x, bottom)],
                fade,
            ));
        }
    }

    pub(super) fn active_guide(&self, ui: &Ui, first: usize, stride: f32, height: f32, tree: &app_project::Tree) {
        let (parent, selected, depth, folder) = if let Some(edit) = &self.edit {
            let slot = edit.slot;
            (slot.parent, slot.index, slot.depth, false)
        } else if let (Some(parent), Some(selected)) = (self.parent, self.selected) {
            let row = self.rows[selected];
            (parent, selected, row.depth, tree.children(row.id).is_some())
        } else {
            return;
        };
        let bounds = ui.max_rect();
        let center = |index: usize| bounds.top() + (index as f32 - first as f32) * stride + height * 0.5;
        let clip = ui.clip_rect();
        if center(selected) < clip.top() || center(parent) > clip.bottom() {
            return;
        }
        let x = bounds.left() + indent(bounds, self.rows[parent].depth) + 8.;
        let y = center(selected).min(clip.bottom() + 8.);
        let end = bounds.left() + indent(bounds, depth) + if folder { 1. } else { 17. };
        let mut line = vec![pos2(x, (center(parent) + height * 0.48).max(clip.top() - 8.))];
        let corner = pos2(x + 6., y - 6.);
        for step in 0..=6 {
            let angle = std::f32::consts::PI - step as f32 * std::f32::consts::FRAC_PI_2 / 6.;
            line.push(corner + vec2(angle.cos(), angle.sin()) * 6.);
        }
        line.push(pos2(end, y));
        ui.painter()
            .add(egui::Shape::line(line, Stroke::new(1.3, Accent::of(ui.ctx()))));
    }
}
