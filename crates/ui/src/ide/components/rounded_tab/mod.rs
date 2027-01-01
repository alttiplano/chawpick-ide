use app_design::theme::{Accent, Palette};
use eframe::egui::{
    CornerRadius, Painter, Pos2, Rect, Shape,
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
