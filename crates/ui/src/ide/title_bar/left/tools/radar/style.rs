use app_design::theme::{Accent, Palette, fonts};
use app_preferences::{FontChoice, FontWeight, Typeface};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Ui, pos2, vec2};

pub(super) const WIDTH: f32 = 348.;
pub(super) const HEADER: f32 = 52.;

pub(super) fn frame(ui: &Ui) -> egui::Frame {
    let palette = Palette::of(ui.ctx());
    egui::Frame::popup(ui.style())
        .fill(palette.background)
        .corner_radius(7)
        .stroke((1., palette.muted.gamma_multiply(0.32)))
        .inner_margin(0)
}

pub(super) fn heading_font(ui: &Ui, size: u8) -> FontId {
    let font = fonts::preview(FontChoice {
        family: Typeface::Geist,
        weight: FontWeight::SemiBold,
        size,
    });
    if ui.fonts(|f| f.definitions().families.contains_key(&font.family)) {
        font
    } else {
        FontId::proportional(size.into())
    }
}

pub(super) fn heading(ui: &Ui, rect: Rect, title: &str) {
    let p = ui.painter();
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let center = rect.left_center() + vec2(27., 0.);
    for radius in [5., 10., 14.] {
        p.circle_stroke(center, radius, (0.9, accent));
    }
    for axis in [vec2(1., 0.), vec2(0., 1.)] {
        p.line_segment([center - axis * 16., center + axis * 16.], (0.75, accent));
    }
    p.circle_filled(center, 2.5, accent);
    p.line_segment([center, center + vec2(9., -9.)], (2., accent));
    p.circle_filled(center + vec2(7., 5.), 1.5, accent);
    p.text(
        center + vec2(24., 0.),
        Align2::LEFT_CENTER,
        title,
        heading_font(ui, 19),
        palette.foreground,
    );

    // Depth contours are confined to the gap between the title and the controls.
    let map = Rect::from_min_max(rect.min + vec2(132., 0.), rect.max - vec2(48., 0.));
    if map.width() < 100. {
        return;
    }
    let p = p.with_clip_rect(map.intersect(ui.clip_rect()));
    for (n, depth) in ["−200", "−1 000", "−2 000"].into_iter().enumerate() {
        let x = map.left() + n as f32 * 23.;
        let y = map.top() + n as f32 * 14.;
        let path = egui::epaint::CubicBezierShape::from_points_stroke(
            [
                pos2(x, map.bottom() + 8.),
                pos2(x + 30., y - 6.),
                pos2(x + 48., y + 48.),
                pos2(x + 80., map.top() - 16.),
            ],
            false,
            Color32::TRANSPARENT,
            Stroke::new(0.8, accent.gamma_multiply(0.28)),
        );
        p.add(path);
        p.text(
            pos2(x + 62., y + 10.),
            Align2::LEFT_CENTER,
            depth,
            FontId::proportional(8.),
            accent.gamma_multiply(0.66),
        );
    }
}

pub(super) fn navigation(p: &Painter, center: Pos2, color: Color32, back: bool) {
    if back {
        let tip = center - vec2(7., 0.);
        p.line_segment([tip, center + vec2(7., 0.)], (2., color));
        p.add(Shape::line(
            vec![tip + vec2(6., -6.), tip, tip + vec2(6., 6.)],
            (2., color),
        ));
    } else {
        for x in [-6., 0., 6.] {
            p.circle_filled(center + vec2(x, 0.), 1.9, color);
        }
    }
}

pub(super) fn pin(p: &Painter, center: Pos2, color: Color32, pinned: bool) {
    let at = |x, y| center + vec2(x, y);
    let outline = vec![
        at(-4., -5.),
        at(-4., -7.),
        at(4., -7.),
        at(4., -5.),
        at(2.6, -5.),
        at(2.6, -1.),
        at(5., 1.),
        at(5., 2.),
        at(-5., 2.),
        at(-5., 1.),
        at(-2.6, -1.),
        at(-2.6, -5.),
    ];
    if pinned {
        p.rect_filled(Rect::from_min_max(at(-4., -7.), at(4., -5.)), 1., color);
        p.rect_filled(Rect::from_min_max(at(-3., -6.), at(3., 1.)), 1., color);
        p.add(Shape::convex_polygon(
            vec![at(-3., -1.), at(3., -1.), at(5., 2.), at(-5., 2.)],
            color,
            Stroke::NONE,
        ));
    }
    p.add(Shape::closed_line(outline, (1.4, color)));
    p.line_segment([at(0., 2.), at(0., 7.)], (1.5, color));
}

pub(super) fn divider(ui: &Ui, rect: Rect, inset: f32) {
    let color = Palette::of(ui.ctx()).muted.gamma_multiply(0.23);
    ui.painter()
        .hline(rect.shrink(inset).x_range(), rect.bottom(), (1., color));
}
