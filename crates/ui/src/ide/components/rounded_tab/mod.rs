use app_design::theme::{Accent, Palette};
use eframe::egui::{
    Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape,
    emath::GuiRounding as _,
    epaint::{PathStroke, tessellator::path::add_circle_quadrant},
    pos2, vec2,
};

pub(in crate::ide) const HEIGHT: f32 = 32.;
pub(in crate::ide) const MARGIN: f32 = 5.;
const FADE: f32 = 14.;
const WIDTH: f32 = 1.2;
pub(in crate::ide) const CORNERS: CornerRadius = CornerRadius {
    nw: 7,
    ne: 7,
    sw: 0,
    se: 0,
};

pub(in crate::ide) fn glow(tab: Rect, accent: Color32) -> Mesh {
    let radius = f32::from(CORNERS.nw);
    let mut mesh = Mesh::default();
    // Each horizontal strip follows the rounded top corners.
    for i in 0..=FADE as u32 {
        let depth = i as f32;
        let dy = (radius - depth).max(0.);
        let inset = radius - (radius * radius - dy * dy).sqrt();
        let strength = 1. - depth / FADE;
        let color = accent.gamma_multiply(0.25 * strength * strength);
        mesh.colored_vertex(tab.left_top() + vec2(inset, depth), color);
        mesh.colored_vertex(tab.right_top() + vec2(-inset, depth), color);
        if i > 0 {
            let n = 2 * i;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    mesh
}

pub(in crate::ide) fn paint_bar(painter: &Painter, row: Rect, active: Option<Rect>) {
    paint(painter, row, active, 0.);
}

pub(in crate::ide) fn paint_fading_bar(painter: &Painter, row: Rect, tab: Rect) {
    let space = (tab.left() - row.left()).min(row.right() - tab.right());
    let fade = (row.width() * 0.25).min(64.).min((space - MARGIN).max(0.));
    paint(painter, row, Some(tab), fade);
}

fn paint(painter: &Painter, row: Rect, active: Option<Rect>, fade: f32) {
    let palette = Palette::of(painter.ctx());
    let edge = palette.background.blend(palette.control_pressed);
    let row = row.round_to_pixels(painter.pixels_per_point());
    let Some(tab) = active else {
        painter.hline(row.x_range(), row.bottom() - 0.5, (WIDTH, edge));
        return;
    };
    let rect = tab.round_to_pixels(painter.pixels_per_point()).shrink(0.5);
    let mut points = outline(rect);
    let left = points[0];
    let right = points[points.len() - 1];
    if row.left() < left.x {
        points.insert(0, pos2(row.left(), left.y));
    }
    if right.x < row.right() {
        points.push(pos2(row.right(), right.y));
    }
    if fade > 0. {
        points.insert(1, pos2(row.left() + fade, left.y));
        points.insert(points.len() - 1, pos2(row.right() - fade, right.y));
    }
    let accent = Accent::of(painter.ctx());
    let stroke = PathStroke::new_uv(WIDTH, move |_, pos| {
        let strength = (1. - (pos.y - rect.top()) / FADE).clamp(0., 1.);
        let color = edge.lerp_to_gamma(accent, strength * strength);
        if fade > 0. {
            let distance = (pos.x - row.left()).min(row.right() - pos.x);
            color.gamma_multiply((distance / fade).clamp(0., 1.))
        } else {
            color
        }
    });
    painter.add(Shape::line(points, stroke));
}

fn outline(rect: Rect) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(34);
    let foot = MARGIN - 0.5;
    add_circle_quadrant(&mut points, rect.left_bottom() - vec2(foot, foot), foot, 0.);
    points.reverse();
    points.push(rect.left_top() + vec2(0., FADE));
    let radius = f32::from(CORNERS.nw) - 0.5;
    add_circle_quadrant(&mut points, rect.left_top() + vec2(radius, radius), radius, 2.);
    // Mirror the entire left edge, including the outward curve into the divider.
    for i in (0..points.len()).rev() {
        let p = points[i];
        points.push(pos2(rect.right() - (p.x - rect.left()), p.y));
    }
    points
}

#[test]
fn glow_follows_both_corners_and_fades_before_the_middle() {
    for width in [36., 102., 254.] {
        let tab = Rect::from_min_size(pos2(5., 4.), vec2(width, 30.));
        let mesh = glow(tab, Color32::WHITE);
        assert!(mesh.is_valid());
        let mut alpha = 255;
        for [left, right] in mesh.vertices.as_chunks::<2>().0 {
            assert_eq!(left.color, right.color);
            assert!((left.pos.x - tab.left() - (tab.right() - right.pos.x)).abs() < 0.001);
            assert!(left.color.a() <= alpha);
            alpha = left.color.a();
        }
        assert!(mesh.vertices[0].color.a() > 0);
        assert_eq!(alpha, 0);
    }
}
