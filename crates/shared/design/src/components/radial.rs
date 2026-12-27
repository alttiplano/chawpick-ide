use crate::motion::{MotionPreference, ease_out_cubic};
use crate::theme::{Accent, Palette};
use app_preferences::{Panel, WheelAction};
use egui::{Color32, FontId, Mesh, Painter, Pos2, Rect, Response, Shape, StrokeKind, Ui, Vec2, vec2};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, TAU};

pub const INNER_RADIUS: f32 = 0.36;
pub const OUTER_RADIUS: f32 = 0.956;
pub const ITEM_RADIUS: f32 = 0.69;
pub const CENTER_RADIUS: f32 = 0.315;
const GAP: f32 = 0.016;
const EXPANSION: f32 = 0.020;
const LABEL_Y: f32 = 0.073;
// Keep the whole expanded edge clickable throughout the transition.
pub const HIT_OUTER_RADIUS: f32 = OUTER_RADIUS + EXPANSION;
pub const HIT_INNER_RADIUS: f32 = INNER_RADIUS - EXPANSION;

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

/// Geometry in units of wheel radius, independent of size, palette and pointer position.
#[derive(Debug)]
pub struct Sector {
    pub slot: usize,
    pub center: f32,
    pub start: f32,
    pub end: f32,
    pub offset: Vec2,
    label_width: f32,
    inner: Vec<Vec2>,
    outer: Vec<Vec2>,
}

impl Sector {
    pub fn equal(slot: usize, center: f32, count: usize, cutouts: &[(Vec2, f32)]) -> Self {
        let span = TAU / count as f32;
        let dir = Vec2::angled(center);
        let mut offset = dir * ITEM_RADIUS;
        if count >= 5 && dir.y > 0.25 {
            offset.y -= 0.03 * dir.y;
        }
        let start = center - span * 0.5;
        let end = center + span * 0.5;
        let mut sector = Self {
            slot,
            center,
            start,
            end,
            offset,
            label_width: 0.,
            inner: arc_path(start, end, INNER_RADIUS, 1.),
            outer: arc_path(start, end, OUTER_RADIUS, -1.),
        };
        sector.label_width = sector.label_limit(offset + vec2(0., LABEL_Y), cutouts);
        sector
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

    /// Computes the widest single-line label width (in normalized radius units) that fits inside the
    /// sector while staying clear of any circular cutouts (`center_offset`, `cutout_radius`).
    fn label_limit(&self, label_center: Vec2, cutouts: &[(Vec2, f32)]) -> f32 {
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

    pub fn paint(
        &self,
        painter: &Painter,
        center: Pos2,
        radius: f32,
        action: WheelAction,
        label: &str,
        state: SectorState,
    ) {
        let p = Palette::of(painter.ctx());
        let accent = Accent::of(painter.ctx());
        let (fill, edge) = state.colors(p, accent);
        let growth = EXPANSION * state.progress;
        let inner_radius = radius * (INNER_RADIUS - growth);
        let outer_radius = radius * (OUTER_RADIUS + growth);
        let inner_scale = inner_radius / INNER_RADIUS;
        let outer_scale = outer_radius / OUTER_RADIUS;
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(self.inner.len() * 2);
        mesh.reserve_triangles((self.inner.len() - 1) * 2);
        for (i, (&a, &b)) in self.inner.iter().zip(&self.outer).enumerate() {
            mesh.colored_vertex(center + a * inner_scale, fill);
            mesh.colored_vertex(center + b * outer_scale, fill);
            let v = i as u32 * 2;
            if i > 0 {
                mesh.add_triangle(v - 2, v - 1, v);
                mesh.add_triangle(v - 1, v, v + 1);
            }
        }
        if self.full() {
            painter.add(mesh);
            painter.circle_stroke(center, outer_radius, (1., edge));
            painter.circle_stroke(center, inner_radius, (1., edge));
        } else {
            let (pairs, _) = mesh.vertices.as_chunks::<2>();
            let outline = pairs
                .iter()
                .map(|[_, outer]| outer.pos)
                .chain(pairs.iter().rev().map(|[inner, _]| inner.pos))
                .collect();
            painter.add(mesh);
            painter.add(Shape::closed_line(outline, (1., edge)));
        }

        let pos = center + self.offset * radius;
        let ink = if !action.runnable() { p.muted } else { p.foreground };
        paint_action_icon(
            painter,
            pos - vec2(0., radius * 0.067),
            action,
            if state.active { accent } else { ink },
            radius * 0.116 * (1. + 0.10 * state.progress),
        );
        paint_sector_label(painter, pos, radius, label, self.label_width * radius, ink);
    }
}

fn arc_path(start: f32, end: f32, r: f32, sign: f32) -> Vec<Vec2> {
    let span = end - start;
    let steps = (span * 34.).ceil() as usize;
    let point = |a: f32, d: f32| Vec2::angled(a) * d;
    if span >= TAU - 1e-4 {
        return (0..=steps)
            .map(|i| point(start + TAU * i as f32 / steps as f32, r))
            .collect();
    }

    let begin = start + (GAP / r).asin();
    let finish = end - (GAP / r).asin();
    let corner = 0.105_f32.min((finish - begin) * r * 0.32);
    let arc = corner / r;
    let side = r + sign * corner;
    let begin_side = start + (GAP / side).asin();
    let end_side = end - (GAP / side).asin();
    let curve = |a: Vec2, b: Vec2, c: Vec2, t: f32| a * (1. - t).powi(2) + b * (2. * t * (1. - t)) + c * (t * t);
    let mut path = Vec::with_capacity(steps + 13);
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
            begin + arc + (finish - begin - 2. * arc) * j as f32 / steps as f32,
            r,
        ));
    }
    for j in 1..=6 {
        path.push(curve(
            point(finish - arc, r),
            point(finish, r),
            point(end_side, side),
            j as f32 / 6.,
        ));
    }
    path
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

pub fn animate_selection(ui: &Ui, motion: MotionPreference) -> bool {
    motion == MotionPreference::Normal
        && ui.is_visible()
        && ui.input(|input| {
            let viewport = input.viewport();
            viewport.minimized != Some(true) && viewport.occluded != Some(true)
        })
}

pub struct SectorState {
    active: bool,
    hovered: bool,
    focused: bool,
    progress: f32,
}

impl SectorState {
    pub fn new(button: &Response, active: bool, hovered: bool, animate: bool) -> Self {
        let duration = match (animate, active) {
            (false, _) => 0.,
            (true, true) => 0.105,
            (true, false) => 0.075,
        };
        let progress = button
            .ctx
            .animate_bool_with_time(button.id.with("selection"), active, duration);
        Self {
            active,
            hovered,
            focused: !active && button.has_focus(),
            progress: ease_out_cubic(progress),
        }
    }

    fn colors(&self, p: &Palette, accent: Color32) -> (Color32, Color32) {
        let rest = p
            .background
            .lerp_to_gamma(p.foreground, if self.hovered || self.focused { 0.18 } else { 0.113 });
        let selected = p.background.lerp_to_gamma(accent, 0.27);
        // The outline and icon identify the current action immediately, even during fast sweeps.
        let tint = if self.active {
            0.55 + 0.45 * self.progress
        } else {
            0.35 * self.progress
        };
        let fill = rest.lerp_to_gamma(selected, tint);
        let outline = if self.active || self.focused {
            base_fill(p).lerp_to_gamma(accent, 0.68)
        } else {
            fill
        };
        (fill, outline)
    }
}

fn paint_sector_label(painter: &Painter, pos: Pos2, radius: f32, label: &str, limit: f32, ink: Color32) {
    let size = (radius * 0.075).clamp(11., 14.);
    let text = painter.layout_no_wrap(label.into(), FontId::proportional(size), ink);
    let text = if text.size().x > limit {
        painter.layout_no_wrap(label.into(), FontId::proportional(size * limit / text.size().x), ink)
    } else {
        text
    };
    painter.galley(pos + vec2(0., radius * LABEL_Y) - text.size() / 2., text, ink);
}

pub fn paint_action_icon(p: &Painter, center: Pos2, action: WheelAction, ink: Color32, size: f32) {
    let scale = size / 22.;
    let at = |x, y| center + vec2(x, y) * scale;
    let stroke = (1.7 * scale, ink);
    match action {
        WheelAction::Unavailable => {
            p.circle_stroke(center, 8. * scale, stroke);
            p.line_segment([at(-5.6, 5.6), at(5.6, -5.6)], stroke);
        }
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
        WheelAction::OpenSettings(category) => {
            // Scale one mask throughout the hover animation instead of caching each frame's size.
            super::settings_icon::paint(p, center, category, ink, size, 24.);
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
                .map(|(k, &slot)| Sector::equal(slot, origin + k as f32 * span, n, &[]))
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
