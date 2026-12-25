use app_preferences::Wheel;
use egui::{Color32, Mesh, Painter, Pos2, Shape, Vec2, vec2};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

pub(super) const INNER_RADIUS: f32 = 0.36;
pub(super) const OUTER_RADIUS: f32 = 0.956;
pub(super) const ITEM_RADIUS: f32 = 0.69;
const GAP: f32 = 0.016;

pub(super) fn angle(i: usize) -> f32 {
    i as f32 * FRAC_PI_4 - FRAC_PI_2
}

pub(super) struct Sector {
    pub(super) slot: usize,
    pub(super) center: f32,
    pub(super) start: f32,
    pub(super) end: f32,
    pub(super) trailing_empty: Option<usize>,
}

pub(super) struct EmptySlot {
    pub(super) slot: usize,
    pub(super) angle: f32,
}

impl EmptySlot {
    pub(super) fn offset(&self) -> Vec2 {
        Vec2::angled(self.angle) * ITEM_RADIUS
    }
}

/// Equal-proportion layout for the assigned actions, with one `+` button in each open gap.
pub(super) struct Layout {
    pub(super) sectors: Vec<Sector>,
    pub(super) empty: Vec<EmptySlot>,
    pub(super) plus_radius: f32,
    pub(super) cutout_radius: f32,
}

impl Layout {
    pub(super) fn new(wheel: &Wheel, selected: Option<usize>) -> Self {
        let filled: Vec<usize> = (0..8).filter(|&i| wheel.slots[i].is_some()).collect();
        if filled.is_empty() {
            return Self {
                sectors: Vec::new(),
                empty: (0..8)
                    .map(|slot| EmptySlot {
                        slot,
                        angle: angle(slot),
                    })
                    .collect(),
                plus_radius: 0.12,
                cutout_radius: 0.15,
            };
        }
        let n = filled.len();
        let span = TAU / n as f32;
        // Anchor the equal grid to the circular mean of the occupied slots so edits shift gently.
        let (sx, sy) = filled.iter().enumerate().fold((0., 0.), |(x, y), (k, &slot)| {
            let delta = angle(slot) - k as f32 * span;
            (x + delta.cos(), y + delta.sin())
        });
        let origin = sy.atan2(sx);
        let (plus_radius, cutout_radius) = match n {
            6 => (0.11, 0.138),
            7 => (0.102, 0.128),
            _ => (0.12, 0.15),
        };
        let mut sectors = Vec::with_capacity(n);
        let mut empty = Vec::new();
        for (k, &slot) in filled.iter().enumerate() {
            let center = origin + k as f32 * span;
            let next = filled[(k + 1) % n];
            let gap = if n == 1 { 7 } else { (next + 8 - slot - 1) % 8 };
            let trailing_empty = (gap > 0).then(|| {
                let target = selected
                    .filter(|&sel| (1..=gap).any(|step| (slot + step) % 8 == sel))
                    .unwrap_or_else(|| (slot + gap.div_ceil(2)) % 8);
                let index = empty.len();
                empty.push(EmptySlot {
                    slot: target,
                    angle: center + span * 0.5,
                });
                index
            });
            sectors.push(Sector {
                slot,
                center,
                start: center - span * 0.5,
                end: center + span * 0.5,
                trailing_empty,
            });
        }
        Self {
            sectors,
            empty,
            plus_radius,
            cutout_radius,
        }
    }

    pub(super) fn hit(&self, offset: Vec2) -> Option<Option<usize>> {
        let distance = offset.length();
        if distance <= 0.32 {
            return Some(None);
        }
        if !(INNER_RADIUS..=OUTER_RADIUS).contains(&distance) {
            return None;
        }
        for slot in &self.empty {
            if (offset - slot.offset()).length() <= self.cutout_radius {
                return Some(Some(slot.slot));
            }
        }
        self.sectors
            .iter()
            .find(|sector| sector.contains(offset))
            .map(|sector| Some(sector.slot))
    }
}

impl Sector {
    fn full(&self) -> bool {
        self.end - self.start >= TAU - 1e-4
    }

    pub(super) fn content_offset(&self, count: usize) -> Vec2 {
        let mut offset = Vec2::angled(self.center) * ITEM_RADIUS;
        if count >= 5 && self.center.sin() > 0.25 {
            offset.y -= 0.03 * self.center.sin();
        }
        offset
    }

    pub(super) fn label_limit(&self, label_center: Vec2, empty: &[EmptySlot], cutout_radius: f32) -> f32 {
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
            empty
                .iter()
                .all(|slot| (point - slot.offset()).length() >= cutout_radius + 0.014)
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

    pub(super) fn contains(&self, offset: Vec2) -> bool {
        if self.full() {
            return true;
        }
        let delta = (offset.angle() - self.start).rem_euclid(TAU);
        let gap = (GAP / offset.length()).clamp(-1., 1.).asin();
        delta > gap && delta < self.end - self.start - gap
    }

    pub(super) fn paint(&self, painter: &Painter, center: Pos2, radius: f32, fill: Color32, edge: Color32) {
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
