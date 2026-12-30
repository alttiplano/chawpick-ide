use super::{CONFIRM_FILL, Dialog};
use app_design::{
    components::notice::{NoticeIcon, paint_notice_icon},
    theme::{Accent, Palette},
};
use eframe::egui::{self, Color32, Stroke, Ui, vec2};

pub(super) fn paint(ui: &mut Ui, dialog: Dialog<'_>, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(36.), egui::Sense::hover());
    let color = match dialog {
        Dialog::Save { .. } | Dialog::Recover(_) => match ui.ctx().theme() {
            egui::Theme::Dark => CONFIRM_FILL,
            egui::Theme::Light => Color32::from_rgb(22, 115, 82),
        },
        Dialog::Waiting => palette.info,
        Dialog::Changed(_) | Dialog::Unavailable(_) => Accent::Orange.color(ui.ctx().theme()),
        _ => palette.danger,
    };
    let painter = ui.painter();
    let at = |x, y| rect.center() + vec2(x, y);
    let stroke = Stroke::new(1.6, color);
    painter.circle_filled(rect.center(), 18., color.gamma_multiply(0.10));
    match dialog {
        Dialog::Save { .. } => {
            painter.add(egui::Shape::closed_line(
                vec![at(-8., -8.), at(4., -8.), at(8., -4.), at(8., 8.), at(-8., 8.)],
                stroke,
            ));
            for (edge, inner) in [(-8., -3.), (8., 2.)] {
                painter.add(egui::Shape::line(
                    vec![at(-4., edge), at(-4., inner), at(4., inner), at(4., edge)],
                    stroke,
                ));
            }
        }
        Dialog::Waiting | Dialog::Recover(_) => {
            painter.circle_stroke(rect.center(), 8., stroke);
            painter.add(egui::Shape::line(vec![at(0., -5.), rect.center(), at(4., 2.)], stroke));
        }
        Dialog::Replace(_) => {
            painter.add(egui::Shape::closed_line(
                vec![at(0., -9.), at(9., 7.), at(-9., 7.)],
                stroke,
            ));
            painter.line_segment([at(0., -3.), at(0., 1.)], stroke);
            painter.circle_filled(at(0., 4.), 1., color);
        }
        Dialog::Changed(_) => paint_notice_icon(ui, NoticeIcon::Reconnect, rect.shrink(7.), color),
        _ => paint_notice_icon(ui, NoticeIcon::Error, rect.shrink(8.), color),
    }
}
