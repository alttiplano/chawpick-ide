use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};

pub fn paint_pin_icon(p: &Painter, center: Pos2, size: f32, color: Color32, pinned: bool) {
    let scale = size / 14.;
    let at = |x, y| center + vec2(x, y) * scale;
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
    p.add(Shape::closed_line(outline, (1.4 * scale, color)));
    p.line_segment([at(0., 2.), at(0., 7.)], (1.5 * scale, color));
}
