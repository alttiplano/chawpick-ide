use app_design::theme::Palette;
use egui::{Color32, CornerRadius, Painter, Rect, Shadow, StrokeKind, Theme};

const RADIUS: u8 = 14;

pub(super) fn backdrop(theme: Theme) -> Color32 {
    Color32::from_black_alpha(if theme == Theme::Dark { 155 } else { 90 })
}

pub(super) fn paint_panels(painter: &Painter, bounds: Rect, sidebar: Rect, theme: Theme) {
    let palette = Palette::for_theme(theme);
    let shadow = Shadow {
        offset: [0, 12],
        blur: 40,
        spread: 0,
        color: Color32::from_black_alpha(if theme == Theme::Dark { 140 } else { 48 }),
    };
    painter.add(shadow.as_shape(bounds, RADIUS));
    painter.rect_filled(bounds, RADIUS, palette.background);
    let radius = CornerRadius {
        nw: RADIUS,
        sw: RADIUS,
        ..CornerRadius::ZERO
    };
    let fill = palette.background.lerp_to_gamma(palette.foreground, 0.035);
    painter.rect_filled(sidebar, radius, fill);
    painter.vline(
        sidebar.right(),
        bounds.y_range(),
        (1., palette.muted.gamma_multiply(0.22)),
    );
    painter.rect_stroke(
        bounds,
        RADIUS,
        (1., palette.muted.gamma_multiply(0.38)),
        StrokeKind::Inside,
    );
}
