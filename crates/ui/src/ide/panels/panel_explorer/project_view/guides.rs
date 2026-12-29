use super::ProjectView;
use app_design::theme::{Accent, Palette};
use eframe::egui::{self, Rect, Stroke, Ui, pos2, vec2};

const INDENT: f32 = 15.;

pub(super) fn indent(rect: Rect, depth: usize) -> f32 {
    (depth as f32 * INDENT).min((rect.width() - 78.).max(0.))
}

pub(super) fn branches(ui: &Ui, rect: Rect, depth: usize, stride: f32) {
    let stroke = Stroke::new(1., Palette::of(ui.ctx()).muted.gamma_multiply(0.32));
    let count = depth.min((indent(rect, depth) / INDENT).ceil() as usize);
    for level in 0..count {
        let x = rect.left() + 8. + level as f32 * INDENT;
        ui.painter().vline(x, rect.top()..=rect.top() + stride, stroke);
    }
}

impl ProjectView {
    pub(super) fn active_guide(&self, ui: &Ui, first: usize, stride: f32, height: f32, tree: &app_project::Tree) {
        let (Some(parent), Some(selected)) = (self.parent, self.selected) else {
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
        let row = self.rows[selected];
        let folder = tree.children(row.id).is_some();
        let end = bounds.left() + indent(bounds, row.depth) + if folder { 1. } else { 17. };
        let mut line = vec![pos2(x, (center(parent) + height * 0.48).max(clip.top() - 8.))];
        let corner = pos2(x + 6., y - 6.);
        for step in 0..=6 {
            let angle = std::f32::consts::PI - step as f32 * std::f32::consts::FRAC_PI_2 / 6.;
            line.push(corner + vec2(angle.cos(), angle.sin()) * 6.);
        }
        line.push(pos2(end, y));
        ui.painter()
            .add(egui::Shape::line(line, Stroke::new(1.6, Accent::of(ui.ctx()))));
    }
}
