use super::{Layout, Rect, egui, pos2};

const NUMBER_PADDING: f32 = 12.;
const CODE_INSET: f32 = 16.;

pub(super) fn width(lines: usize, advance: f32) -> f32 {
    (lines.ilog10() + 1) as f32 * advance + 2. * NUMBER_PADDING + CODE_INSET
}

impl Layout {
    pub(super) fn divider(&self, painter: &egui::Painter, left: f32, clip: Rect) {
        painter.vline(left - CODE_INSET, clip.y_range(), (1., self.gutter_line));
    }

    pub(super) fn line_number(&self, painter: &egui::Painter, left: f32, y: f32, index: usize, current: bool) {
        painter.text(
            pos2(left - CODE_INSET - NUMBER_PADDING, y),
            egui::Align2::RIGHT_CENTER,
            index + 1,
            self.font.clone(),
            if current {
                self.syntax.active_number.lerp_to_gamma(self.secondary_accent, 0.5)
            } else {
                self.syntax.line_number
            },
        );
    }
}
