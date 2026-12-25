use app_preferences::Wheel;
use egui::{Color32, Mesh, Painter, Pos2, Shape, Vec2};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

pub(super) fn angle(i: usize) -> f32 {
    i as f32 * FRAC_PI_4 - FRAC_PI_2
}

// Each assigned slot expands halfway toward the nearest assigned neighbor on each side.
pub(super) struct Sector {
    start: f32,
    end: f32,
}

impl Sector {
    pub(super) fn new(wheel: &Wheel, i: usize) -> Self {
        let extent = |step: usize| {
            let distance = (1..8).find(|n| wheel.slots[(i + n * step) % 8].is_some()).unwrap_or(8);
            distance as f32 * FRAC_PI_4 * 0.5
        };
        Self {
            start: angle(i) - extent(7),
            end: angle(i) + extent(1),
        }
    }

    fn full(&self) -> bool {
        self.end - self.start >= TAU - 1e-4
    }

    pub(super) fn contains(&self, offset: Vec2) -> bool {
        if self.full() {
            return true;
        }
        let delta = (offset.angle() - self.start).rem_euclid(TAU);
        let gap = 0.016 / offset.length();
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
                mesh.colored_vertex(center + dir * 0.36, fill);
                mesh.colored_vertex(center + dir * 0.956, fill);
                let v = i as u32 * 2;
                if i > 0 {
                    mesh.add_triangle(v - 2, v - 1, v);
                    mesh.add_triangle(v - 1, v, v + 1);
                }
            }
            painter.add(mesh);
            painter.circle_stroke(center, radius * 0.956, (1., edge));
            painter.circle_stroke(center, radius * 0.36, (1., edge));
            return;
        }
        let steps = ((self.end - self.start) * 34.).ceil() as usize;
        let mut inner = Vec::with_capacity(steps + 13);
        let mut outer = Vec::with_capacity(steps + 13);
        for (r, sign, path) in [(0.36, 1., &mut inner), (0.956, -1., &mut outer)] {
            let corner = 0.105_f32.min((self.end - self.start) * r * 0.25);
            let gap = 0.016 / r;
            let begin = self.start + gap;
            let end = self.end - gap;
            let arc = corner / r;
            let point = |a: f32, d: f32| center + Vec2::angled(a) * radius * d;
            let curve = |a: Pos2, b: Pos2, c: Pos2, t: f32| a.lerp(b, t).lerp(b.lerp(c, t), t);
            let side = r + sign * corner;
            for j in 0..6 {
                path.push(curve(
                    point(begin, side),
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
                    point(end, side),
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
