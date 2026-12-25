use crate::theme::{Accent, Palette};
use app_preferences::{Panel, WheelAction};
use egui::{Color32, Context, FontId, Mesh, Painter, Pos2, Rect, Shape, StrokeKind, Vec2, vec2};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, TAU};

pub const INNER_RADIUS: f32 = 0.36;
pub const OUTER_RADIUS: f32 = 0.956;
pub const ITEM_RADIUS: f32 = 0.69;
pub const CENTER_RADIUS: f32 = 0.315;
const GAP: f32 = 0.016;

pub fn angle(i: usize) -> f32 {
    i as f32 * FRAC_PI_4 - FRAC_PI_2
}

/// Anchors equal-proportion sectors to the circular mean of occupied slots, snapping 2-, 3- and
/// 4-slot wheels to clean axes so layouts stay balanced as slots change.
pub fn equal_origin(filled: &[usize]) -> f32 {
    let n = filled.len();
    let span = TAU / n as f32;
    let (sx, sy) = filled.iter().enumerate().fold((0., 0.), |(x, y), (k, &slot)| {
        let delta = angle(slot) - k as f32 * span;
        (x + delta.cos(), y + delta.sin())
    });
    let origin = sy.atan2(sx);
    if matches!(n, 2 | 4) {
        (origin / FRAC_PI_2).round() * FRAC_PI_2
    } else if n == 3 {
        (origin / FRAC_PI_6).round() * FRAC_PI_6
    } else {
        origin
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sector {
    pub slot: usize,
    pub center: f32,
    pub start: f32,
    pub end: f32,
}

impl Sector {
    pub fn equal(slot: usize, center: f32, span: f32) -> Self {
        Self {
            slot,
            center,
            start: center - span * 0.5,
            end: center + span * 0.5,
        }
    }

    pub fn full(&self) -> bool {
        self.end - self.start >= TAU - 1e-4
    }

    pub fn contains(&self, offset: Vec2) -> bool {
        if self.full() {
            return true;
        }
        let delta = (offset.angle() - self.start).rem_euclid(TAU);
        let gap = (GAP / offset.length()).clamp(-1., 1.).asin();
        delta > gap && delta < self.end - self.start - gap
    }

    pub fn angular_distance(&self, angle: f32) -> f32 {
        ((angle - self.center + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI).abs()
    }

    pub fn content_offset(&self, count: usize) -> Vec2 {
        let mut offset = Vec2::angled(self.center) * ITEM_RADIUS;
        if count >= 5 && self.center.sin() > 0.25 {
            offset.y -= 0.03 * self.center.sin();
        }
        offset
    }

    /// Computes the widest single-line label width (in normalized radius units) that fits inside the
    /// sector while staying clear of any circular cutouts (`center_offset`, `cutout_radius`).
    pub fn label_limit(&self, label_center: Vec2, cutouts: &[(Vec2, f32)]) -> f32 {
        let ok = |point: Vec2| {
            let r = point.length();
            if !(INNER_RADIUS + 0.015..=OUTER_RADIUS - 0.021).contains(&r) {
                return false;
            }
            if !self.full() {
                let delta = (point.angle() - self.start).rem_euclid(TAU);
                let margin = (GAP / r).clamp(-1., 1.).asin() + 0.016 / r;
                if !(margin < delta && delta < self.end - self.start - margin) {
                    return false;
                }
            }
            cutouts
                .iter()
                .all(|&(pos, cutout)| (point - pos).length() >= cutout + 0.014)
        };
        let (mut lo, mut hi) = (0.0_f32, 0.27_f32);
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            let fits = [-1., 0., 1.].into_iter().all(|sx| {
                [-1., 1.]
                    .into_iter()
                    .all(|sy| ok(label_center + vec2(sx * mid, sy * 0.042)))
            });
            if fits {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo * 2.).max(0.18)
    }

    pub fn paint(&self, painter: &Painter, center: Pos2, radius: f32, fill: Color32, edge: Color32) {
        if self.full() {
            let steps = (TAU * 34.).ceil() as usize;
            let mut mesh = Mesh::default();
            mesh.reserve_vertices((steps + 1) * 2);
            mesh.reserve_triangles(steps * 2);
            for i in 0..=steps {
                let dir = Vec2::angled(self.start + TAU * i as f32 / steps as f32) * radius;
                mesh.colored_vertex(center + dir * INNER_RADIUS, fill);
                mesh.colored_vertex(center + dir * OUTER_RADIUS, fill);
                let v = i as u32 * 2;
                if i > 0 {
                    mesh.add_triangle(v - 2, v - 1, v);
                    mesh.add_triangle(v - 1, v, v + 1);
                }
            }
            painter.add(mesh);
            painter.circle_stroke(center, radius * OUTER_RADIUS, (1., edge));
            painter.circle_stroke(center, radius * INNER_RADIUS, (1., edge));
            return;
        }
        let steps = ((self.end - self.start) * 34.).ceil() as usize;
        let mut inner = Vec::with_capacity(steps + 13);
        let mut outer = Vec::with_capacity(steps + 13);
        for (r, sign, path) in [(INNER_RADIUS, 1., &mut inner), (OUTER_RADIUS, -1., &mut outer)] {
            let begin = self.start + (GAP / r).asin();
            let end = self.end - (GAP / r).asin();
            let corner = 0.105_f32.min((end - begin) * r * 0.32);
            let arc = corner / r;
            let side = r + sign * corner;
            let begin_side = self.start + (GAP / side).asin();
            let end_side = self.end - (GAP / side).asin();
            let point = |a: f32, d: f32| center + Vec2::angled(a) * radius * d;
            let curve = |a: Pos2, b: Pos2, c: Pos2, t: f32| a.lerp(b, t).lerp(b.lerp(c, t), t);
            for j in 0..6 {
                path.push(curve(
                    point(begin_side, side),
                    point(begin, r),
                    point(begin + arc, r),
                    j as f32 / 6.,
                ));
            }
            for j in 0..=steps {
                path.push(point(
                    begin + arc + (end - begin - 2. * arc) * j as f32 / steps as f32,
                    r,
                ));
            }
            for j in 1..=6 {
                path.push(curve(
                    point(end - arc, r),
                    point(end, r),
                    point(end_side, side),
                    j as f32 / 6.,
                ));
            }
        }
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(inner.len() * 2);
        mesh.reserve_triangles((inner.len() - 1) * 2);
        for (i, (&a, &b)) in inner.iter().zip(&outer).enumerate() {
            mesh.colored_vertex(a, fill);
            mesh.colored_vertex(b, fill);
            let v = i as u32 * 2;
            if i > 0 {
                mesh.add_triangle(v - 2, v - 1, v);
                mesh.add_triangle(v - 1, v, v + 1);
            }
        }
        painter.add(mesh);
        outer.extend(inner.into_iter().rev());
        painter.add(Shape::closed_line(outer, (1., edge)));
    }
}

pub fn base_fill(p: &Palette) -> Color32 {
    p.background.lerp_to_gamma(p.foreground, 0.034)
}

pub fn edge_stroke(p: &Palette) -> Color32 {
    p.background.lerp_to_gamma(p.foreground, 0.14)
}

pub fn paint_housing(painter: &Painter, center: Pos2, radius: f32, p: &Palette) {
    painter.circle(center, radius - 0.5, base_fill(p), (1., edge_stroke(p)));
}

pub fn sector_colors(ctx: &Context, active: bool, hovered: bool, focused: bool) -> (Color32, Color32) {
    let p = Palette::of(ctx);
    let accent = Accent::of(ctx);
    let base = base_fill(p);
    let fill = if active {
        p.background.lerp_to_gamma(accent, 0.27)
    } else {
        p.background
            .lerp_to_gamma(p.foreground, if hovered || focused { 0.18 } else { 0.113 })
    };
    let outline = if active || focused {
        base.lerp_to_gamma(accent, 0.68)
    } else {
        fill
    };
    (fill, outline)
}

pub fn paint_sector_label(painter: &Painter, pos: Pos2, radius: f32, label: &str, limit: f32, ink: Color32) {
    let size = (radius * 0.075).clamp(11., 14.);
    let text = painter.layout_no_wrap(label.into(), FontId::proportional(size), ink);
    let text = if text.size().x > limit {
        painter.layout_no_wrap(label.into(), FontId::proportional(size * limit / text.size().x), ink)
    } else {
        text
    };
    painter.galley(pos + vec2(0., radius * 0.073) - text.size() / 2., text, ink);
}

pub fn paint_action_icon(p: &Painter, center: Pos2, action: WheelAction, ink: Color32, size: f32) {
    let scale = size / 22.;
    let at = |x, y| center + vec2(x, y) * scale;
    let stroke = (1.7 * scale, ink);
    match action {
        WheelAction::Panel(panel) => {
            // Match the 16-point title bar panel icons, including their half-point outer inset.
            let unit = size / 16.;
            let bounds = Rect::from_center_size(center, Vec2::splat(14. * unit));
            let radius = 4. * unit;
            let outline = (unit, ink);
            p.rect_stroke(bounds, radius, outline, StrokeKind::Middle);
            match panel {
                Panel::Bottom => {
                    let y = center.y + 3. * unit;
                    p.line_segment([egui::pos2(bounds.left(), y), egui::pos2(bounds.right(), y)], outline);
                }
                Panel::Left | Panel::Right => {
                    let side = if panel == Panel::Left {
                        bounds.with_max_x(center.x - 2. * unit)
                    } else {
                        bounds.with_min_x(center.x + 2. * unit)
                    };
                    p.with_clip_rect(side).rect_filled(bounds, radius, ink);
                }
            }
        }
        WheelAction::Settings => {
            let points = (0..8)
                .flat_map(|i| {
                    [(-0.5, 8.4), (-0.29, 8.4), (-0.18, 11.), (0.18, 11.), (0.29, 8.4)]
                        .map(|(step, r)| center + Vec2::angled((i as f32 + step) * FRAC_PI_4) * scale * r)
                })
                .collect();
            p.add(Shape::closed_line(points, stroke));
            p.circle_stroke(center, 3.5 * scale, stroke);
        }
        WheelAction::CargoRun => {
            p.add(Shape::line(vec![at(-9., -6.), at(-3., 0.), at(-9., 6.)], stroke));
            p.line_segment([at(0., 6.), at(9., 6.)], stroke);
        }
        WheelAction::BunDev => {
            p.add(Shape::closed_line(vec![at(-6., -9.), at(9., 0.), at(-6., 9.)], stroke));
        }
        WheelAction::GitCommit => {
            p.circle_stroke(center, 4. * scale, stroke);
            for x in [-1., 1.] {
                p.line_segment([at(4. * x, 0.), at(11. * x, 0.)], stroke);
            }
        }
        WheelAction::GitPull | WheelAction::GitPush => {
            let sign = if action == WheelAction::GitPull { 1. } else { -1. };
            p.line_segment([at(0., -10.), at(0., 5.)], stroke);
            let y = -2.5 + sign * 7.5;
            p.add(Shape::line(
                vec![at(-5., y - 5. * sign), at(0., y), at(5., y - 5. * sign)],
                stroke,
            ));
            p.add(Shape::line(
                vec![at(-9., 5.), at(-9., 10.), at(9., 10.), at(9., 5.)],
                stroke,
            ));
        }
    }
}

pub fn nearest_sector(sectors: &[Sector], angle: f32) -> Option<usize> {
    sectors
        .iter()
        .min_by(|a, b| a.angular_distance(angle).total_cmp(&b.angular_distance(angle)))
        .map(|sector| sector.slot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_sectors_cover_the_ring_without_angular_gaps() {
        for n in 1..=8 {
            let filled: Vec<usize> = (0..n).collect();
            let origin = equal_origin(&filled);
            let span = TAU / n as f32;
            let sectors: Vec<_> = filled
                .iter()
                .enumerate()
                .map(|(k, &slot)| Sector::equal(slot, origin + k as f32 * span, span))
                .collect();
            for step in 0..360 {
                let theta = step as f32 * TAU / 360. - std::f32::consts::PI;
                let picked = nearest_sector(&sectors, theta);
                assert!(picked.is_some(), "n={n} step={step}");
            }
            for sector in &sectors {
                assert_eq!(nearest_sector(&sectors, sector.center), Some(sector.slot));
            }
        }
    }
}
