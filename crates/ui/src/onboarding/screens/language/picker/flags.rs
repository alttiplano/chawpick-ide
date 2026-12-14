use app_i18n::Language;
use eframe::egui::{Color32, Painter, Rect, pos2};

pub(super) fn paint(painter: &Painter, rect: Rect, language: Language, weight: f32) {
    let mut painter = painter.clone();
    painter.multiply_opacity(0.7 + 0.3 * weight);
    let at = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    let fill = |x, y, w, h, color| {
        painter.rect_filled(Rect::from_min_max(at(x, y), at(x + w, y + h)), 0.0, color);
    };
    let gold = Color32::from_rgb(255, 206, 34);
    match language {
        Language::English => {
            fill(0.0, 0.0, 1.0, 1.0, Color32::WHITE);
            for stripe in 0..7 {
                fill(
                    0.0,
                    (2 * stripe) as f32 / 13.0,
                    1.0,
                    1.0 / 13.0,
                    Color32::from_rgb(190, 37, 59),
                );
            }
            fill(0.0, 0.0, 0.45, 7.0 / 13.0, Color32::from_rgb(49, 64, 127));
            for y in 0..3 {
                for x in 0..4 {
                    painter.circle_filled(at(0.06 + x as f32 * 0.11, 0.1 + y as f32 * 0.17), 0.55, Color32::WHITE);
                }
            }
        }
        Language::Spanish => {
            fill(0.0, 0.0, 1.0, 1.0, Color32::from_rgb(192, 18, 42));
            fill(0.0, 0.25, 1.0, 0.5, gold);
            fill(0.24, 0.38, 0.11, 0.25, Color32::from_rgb(165, 56, 32));
        }
        Language::SimplifiedChinese => {
            fill(0.0, 0.0, 1.0, 1.0, Color32::from_rgb(218, 39, 29));
            painter.circle_filled(at(0.18, 0.30), rect.height() * 0.14, gold);
            for (x, y) in [(0.35, 0.1), (0.43, 0.24), (0.43, 0.4), (0.35, 0.54)] {
                painter.circle_filled(at(x, y), rect.height() * 0.05, gold);
            }
        }
    }
}
