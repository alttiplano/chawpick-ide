use std::sync::Arc;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, ColorImage, Pos2, Rect, Shape, TextureId, Ui, pos2, vec2};

use crate::theme::{self, Palette};

use super::math::ease_in_out;
use super::simulation::{CONTOUR_STEP, LIFT_IN_SPACINGS, Simulation};

// ----------------------------- MARK: Constants

/// Dimensions of the shared half-ellipse radial falloff texture (centered peak at col 64, row 0).
const GLOW_TEX_W: usize = 129;
const GLOW_TEX_H: usize = 65;

/// Three swaying surface light shafts matching `manta-panel.tsx`.
struct LightShaft {
    left: f32,
    width: f32,
    tilt_deg: f64,
    duration: f64,
}

const LIGHT_SHAFTS: [LightShaft; 3] = [
    LightShaft {
        left: 0.12,
        width: 0.22,
        tilt_deg: 7.0,
        duration: 13.0,
    },
    LightShaft {
        left: 0.40,
        width: 0.16,
        tilt_deg: -5.0,
        duration: 17.0,
    },
    LightShaft {
        left: 0.64,
        width: 0.26,
        tilt_deg: 6.0,
        duration: 11.0,
    },
];

/// Drifting speck tile layers matching `manta-panel.tsx` (360 pt / 24 s = 15 pt/s).
const SPECK_SPEED: f64 = 15.0;

struct SpeckGrid {
    tile_x: f32,
    tile_y: f32,
    phase_x: f32,
    phase_y: f32,
    outer_radius: f32,
}

const SPECK_GRIDS: [SpeckGrid; 2] = [
    SpeckGrid {
        tile_x: 120.0,
        tile_y: 120.0,
        phase_x: 60.0,
        phase_y: 60.0,
        outer_radius: 1.6,
    },
    SpeckGrid {
        tile_x: 72.0,
        tile_y: 90.0,
        phase_x: 0.0,
        phase_y: 0.0,
        outer_radius: 1.3,
    },
];

/// Precomputed 6-gon unit directions for soft anti-aliased speck discs.
const HEXAGON: [(f32, f32); 6] = [
    (1.0, 0.0),
    (0.5, 0.866_025_4),
    (-0.5, 0.866_025_4),
    (-1.0, 0.0),
    (-0.5, -0.866_025_4),
    (0.5, -0.866_025_4),
];

/// Flat water swell sampling stride in multiples of `CONTOUR_STEP` (chord error ~0.02 pt).
const FLAT_STRIDE: usize = 8;

// ----------------------------- MARK: Radial glow texture

/// Generates the shared radial falloff image (`alpha = clamp(1 - r, 0, 1)`) for glow and light shafts.
pub fn radial_glow_image() -> ColorImage {
    let mut pixels = Vec::with_capacity(GLOW_TEX_W * GLOW_TEX_H);
    let half_w = (GLOW_TEX_W - 1) as f32 * 0.5;
    let max_h = (GLOW_TEX_H - 1) as f32;
    for row in 0..GLOW_TEX_H {
        let dy = row as f32 / max_h;
        for col in 0..GLOW_TEX_W {
            let dx = (col as f32 - half_w) / half_w;
            let r = (dx * dx + dy * dy).sqrt();
            let alpha = ((1.0 - r).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels.push(Color32::from_white_alpha(alpha));
        }
    }
    ColorImage::new([GLOW_TEX_W, GLOW_TEX_H], pixels)
}

// ----------------------------- MARK: Reusable geometry buffers

#[derive(Clone, Copy)]
struct RowPoint {
    pos: Pos2,
    height: f32,
    strength: f32,
    color: Color32,
}

/// Reusable scratch and mesh buffers kept across frames to avoid per-segment allocations.
pub struct PaintBuffers {
    glow_mesh: Arc<Mesh>,
    foreground_mesh: Arc<Mesh>,
    intervals: Vec<(f32, f32)>,
    row_points: Vec<RowPoint>,
}

impl PaintBuffers {
    pub fn new() -> Self {
        Self {
            glow_mesh: Arc::new(Mesh::default()),
            foreground_mesh: Arc::new(Mesh::default()),
            intervals: Vec::with_capacity(12),
            row_points: Vec::with_capacity(256),
        }
    }

    /// Rebuilds the glow/shafts and specks/contours meshes for the current simulation pose.
    pub fn rebuild(&mut self, sim: &Simulation, water: Rect, palette: &Palette, glow_texture: TextureId, ppp: f32) {
        let glow = Arc::make_mut(&mut self.glow_mesh);
        // Clear lengths directly; `Mesh::clear()` replaces `vertices` and drops its allocation.
        glow.vertices.clear();
        glow.indices.clear();
        glow.texture_id = glow_texture;
        build_light_layers(glow, water, palette, sim.ambient_time());

        let fg = Arc::make_mut(&mut self.foreground_mesh);
        fg.vertices.clear();
        fg.indices.clear();
        fg.texture_id = TextureId::default();
        build_specks(fg, water, palette.water_speck, sim.ambient_time());
        build_contours(fg, sim, water, palette, ppp, &mut self.intervals, &mut self.row_points);
    }

    /// Submits the cached water fill, ambient light, specks and contour meshes clipped to `water`.
    pub fn paint(&self, ui: &Ui, water: Rect, palette: &Palette) {
        let painter = ui.painter().with_clip_rect(water);
        painter.rect_filled(water, 0.0, palette.water);
        if !self.glow_mesh.is_empty() {
            painter.add(Shape::Mesh(Arc::clone(&self.glow_mesh)));
        }
        if !self.foreground_mesh.is_empty() {
            painter.add(Shape::Mesh(Arc::clone(&self.foreground_mesh)));
        }
    }

    #[cfg(test)]
    pub fn meshes(&self) -> (&Mesh, &Mesh) {
        (&self.glow_mesh, &self.foreground_mesh)
    }
}

// ----------------------------- MARK: Ambient water light

fn build_light_layers(mesh: &mut Mesh, water: Rect, palette: &Palette, ambient_time: f64) {
    let w = water.width();
    let h = water.height();

    // Wide surface glow: ellipse 80% × 65% of the top 75% band, anchored at top center.
    let glow_origin = pos2(water.left() + 0.5 * w, water.top());
    push_glow_quad(mesh, glow_origin, 0.80 * w, 0.4875 * h, 0.0, palette.water_glow);

    // Three slowly swaying light shafts anchored above the top edge (`-top-[10%] h-[85%]`).
    for shaft in &LIGHT_SHAFTS {
        let origin = pos2(
            water.left() + (shaft.left + shaft.width * 0.5) * w,
            water.top() - 0.10 * h,
        );
        let cycle = (ambient_time / shaft.duration).rem_euclid(2.0);
        let progress = if cycle <= 1.0 { cycle } else { 2.0 - cycle };
        let eased = ease_in_out(progress);
        let angle = shaft.tilt_deg.to_radians() * (1.0 - 2.0 * eased);
        push_glow_quad(
            mesh,
            origin,
            0.5 * shaft.width * w,
            0.85 * h,
            angle as f32,
            palette.water_shaft,
        );
    }
}

fn push_glow_quad(mesh: &mut Mesh, origin: Pos2, rx: f32, ry: f32, angle: f32, color: Color32) {
    let (sin_a, cos_a) = angle.sin_cos();
    let place = |lx: f32, ly: f32| origin + vec2(lx * cos_a - ly * sin_a, lx * sin_a + ly * cos_a);

    let u_min = 0.5 / GLOW_TEX_W as f32;
    let u_max = 1.0 - u_min;
    let v_min = 0.5 / GLOW_TEX_H as f32;
    let v_max = 1.0 - v_min;

    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&[
        Vertex {
            pos: place(-rx, 0.0),
            uv: pos2(u_min, v_min),
            color,
        },
        Vertex {
            pos: place(rx, 0.0),
            uv: pos2(u_max, v_min),
            color,
        },
        Vertex {
            pos: place(rx, ry),
            uv: pos2(u_max, v_max),
            color,
        },
        Vertex {
            pos: place(-rx, ry),
            uv: pos2(u_min, v_max),
            color,
        },
    ]);
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

// ----------------------------- MARK: Drifting specks

fn build_specks(mesh: &mut Mesh, water: Rect, color: Color32, ambient_time: f64) {
    let drift = (ambient_time * SPECK_SPEED) as f32;
    for grid in &SPECK_GRIDS {
        let shift_y = (grid.phase_y + drift).rem_euclid(grid.tile_y);
        let mut y = water.top() + shift_y;
        if y - grid.outer_radius > water.top() {
            y -= grid.tile_y;
        }
        while y - grid.outer_radius <= water.bottom() {
            let mut x = water.left() + grid.phase_x;
            while x - grid.outer_radius <= water.right() {
                if x + grid.outer_radius >= water.left() && y + grid.outer_radius >= water.top() {
                    push_feathered_disc(mesh, pos2(x, y), grid.outer_radius, color);
                }
                x += grid.tile_x;
            }
            y += grid.tile_y;
        }
    }
}

fn push_feathered_disc(mesh: &mut Mesh, center: Pos2, radius: f32, color: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex::untextured(center, color));
    for &(cx, sy) in &HEXAGON {
        mesh.vertices.push(Vertex::untextured(
            center + vec2(cx * radius, sy * radius),
            Color32::TRANSPARENT,
        ));
    }
    for i in 0..6u32 {
        let next = (i + 1) % 6;
        mesh.indices.extend_from_slice(&[base, base + 1 + i, base + 1 + next]);
    }
}

// ----------------------------- MARK: Contour sheet

fn build_contours(
    mesh: &mut Mesh,
    sim: &Simulation,
    water: Rect,
    palette: &Palette,
    ppp: f32,
    intervals: &mut Vec<(f32, f32)>,
    row_points: &mut Vec<RowPoint>,
) {
    let swell = sim.swell();
    let cols = swell.len();
    if cols < 2 {
        return;
    }

    let color_lut = build_contour_lut(palette);
    let spacing = sim.spacing();
    let lift = spacing * LIFT_IN_SPACINGS;
    let lines = (sim.height() / spacing).ceil() as i32 + 4;
    let time_f32 = sim.sim_time() as f32;
    let origin = water.min;

    let feather = 1.0 / ppp.max(0.5);
    let stroke_width = theme::CONTOUR_LINE_WIDTH;
    let inner_rad = 0.5 * (stroke_width - feather);
    let outer_rad = 0.5 * (stroke_width + feather);

    for n in -1..lines {
        let base_y = (n as f32 + 0.5) * spacing;
        sim.row_active_intervals(base_y, intervals);
        // Skip rows that stay strictly outside the clipped water band.
        if intervals.is_empty() && (base_y < -1.0 || base_y > sim.height() + 2.0) {
            continue;
        }
        let swell_down = (base_y * 0.013 - time_f32 * 0.35).sin();

        sample_row(sim, base_y, swell_down, lift, origin, intervals, row_points);
        if row_points.len() < 2 {
            continue;
        }
        shade_row(row_points, &color_lut);
        emit_ribbon(mesh, row_points, inner_rad, outer_rad, feather, stroke_width);
    }
}

fn build_contour_lut(palette: &Palette) -> [Color32; 256] {
    let [r, g, b, _] = palette.contour.to_srgba_unmultiplied();
    let rest = palette.contour_rest_alpha;
    let span = palette.contour_lifted_alpha - rest;
    let mut lut = [Color32::TRANSPARENT; 256];
    for (idx, slot) in lut.iter_mut().enumerate() {
        let s = idx as f32 / 255.0;
        // Keep the faint background swell on the calm resting alpha, matching the reference's bottom bucket.
        let shaped = ((s - 0.04) / 0.96).clamp(0.0, 1.0);
        let alpha = ((rest + span * shaped) * 255.0).round().clamp(0.0, 255.0) as u8;
        *slot = Color32::from_rgba_unmultiplied(r, g, b, alpha);
    }
    lut
}

fn sample_row(
    sim: &Simulation,
    base_y: f32,
    swell_down: f32,
    lift: f32,
    origin: Pos2,
    intervals: &[(f32, f32)],
    out: &mut Vec<RowPoint>,
) {
    out.clear();
    let swell = sim.swell();
    let last_col = swell.len() - 1;
    let mut interval_idx = 0usize;

    let mut i = 0usize;
    while i <= last_col {
        let x = (i as f32 - 1.0) * CONTOUR_STEP;
        while interval_idx < intervals.len() && x > intervals[interval_idx].1 {
            interval_idx += 1;
        }
        let in_active = interval_idx < intervals.len() && x >= intervals[interval_idx].0;
        let base_swell = swell[i] * swell_down;
        let h = if in_active {
            sim.height_at(x, base_y, base_swell)
        } else {
            base_swell
        };
        out.push(RowPoint {
            pos: pos2(origin.x + x, origin.y + base_y - h * lift),
            height: h,
            strength: 0.0,
            color: Color32::TRANSPARENT,
        });

        if i == last_col {
            break;
        }
        if in_active {
            i += 1;
        } else {
            // Advance up to FLAT_STRIDE columns in flat water, stopping at the exact flat column before
            // the next active interval and then stepping straight into its first active column.
            let mut next = (i + FLAT_STRIDE).min(last_col);
            if interval_idx < intervals.len() {
                let first_active = ((intervals[interval_idx].0 / CONTOUR_STEP).ceil() as isize + 1).max(0) as usize;
                let pre_entry = first_active.saturating_sub(1);
                if pre_entry > i && pre_entry < next {
                    next = pre_entry;
                } else if first_active > i && first_active < next {
                    next = first_active;
                }
            }
            i = next;
        }
    }
}

fn shade_row(points: &mut [RowPoint], lut: &[Color32; 256]) {
    for k in 1..points.len() {
        let dx = (points[k].pos.x - points[k - 1].pos.x).max(1e-3);
        let h0 = points[k - 1].height;
        let h1 = points[k].height;
        let slope = (h1 - h0) / dx;
        let strength = (h0.max(h1) * 1.1 + slope.abs() * 6.0).clamp(0.0, 1.0);
        points[k - 1].strength = points[k - 1].strength.max(strength);
        points[k].strength = points[k].strength.max(strength);
    }
    for point in points {
        let idx = (point.strength * 255.0).round().clamp(0.0, 255.0) as usize;
        point.color = lut[idx];
    }
}

/// Tessellates one monotonically increasing horizontal contour line directly into `mesh`.
fn emit_ribbon(mesh: &mut Mesh, points: &[RowPoint], inner_rad: f32, outer_rad: f32, feather: f32, stroke_width: f32) {
    let n = points.len();
    let thin = inner_rad <= 0.01;
    let thin_opacity = (stroke_width / feather).min(1.0);

    let stride = if thin { 3u32 } else { 4u32 };
    let base = mesh.vertices.len() as u32;
    mesh.vertices.reserve(n * stride as usize);
    mesh.indices.reserve((n - 1) * if thin { 12 } else { 18 });

    let mut prev_normal = segment_normal(points[0].pos, points[1].pos);

    for k in 0..n {
        let normal = if k == 0 || k == n - 1 {
            prev_normal
        } else {
            let next_normal = segment_normal(points[k].pos, points[k + 1].pos);
            let miter = miter_normal(prev_normal, next_normal);
            prev_normal = next_normal;
            miter
        };

        let p = points[k].pos;
        let color = points[k].color;
        if thin {
            let mid_color = if thin_opacity < 0.999 {
                color.gamma_multiply(thin_opacity)
            } else {
                color
            };
            mesh.vertices
                .push(Vertex::untextured(p + normal * outer_rad, Color32::TRANSPARENT));
            mesh.vertices.push(Vertex::untextured(p, mid_color));
            mesh.vertices
                .push(Vertex::untextured(p - normal * outer_rad, Color32::TRANSPARENT));
        } else {
            mesh.vertices
                .push(Vertex::untextured(p + normal * outer_rad, Color32::TRANSPARENT));
            mesh.vertices.push(Vertex::untextured(p + normal * inner_rad, color));
            mesh.vertices.push(Vertex::untextured(p - normal * inner_rad, color));
            mesh.vertices
                .push(Vertex::untextured(p - normal * outer_rad, Color32::TRANSPARENT));
        }

        if k > 0 {
            let b0 = base + (k as u32 - 1) * stride;
            let b1 = base + (k as u32) * stride;
            if thin {
                mesh.indices.extend_from_slice(&[
                    b0,
                    b0 + 1,
                    b1,
                    b0 + 1,
                    b1,
                    b1 + 1,
                    b0 + 1,
                    b0 + 2,
                    b1 + 1,
                    b0 + 2,
                    b1 + 1,
                    b1 + 2,
                ]);
            } else {
                mesh.indices.extend_from_slice(&[
                    b0,
                    b0 + 1,
                    b1,
                    b0 + 1,
                    b1,
                    b1 + 1,
                    b0 + 1,
                    b0 + 2,
                    b1 + 1,
                    b0 + 2,
                    b1 + 1,
                    b1 + 2,
                    b0 + 2,
                    b0 + 3,
                    b1 + 2,
                    b0 + 3,
                    b1 + 2,
                    b1 + 3,
                ]);
            }
        }
    }
}

#[inline]
fn segment_normal(a: Pos2, b: Pos2) -> eframe::egui::Vec2 {
    let delta = b - a;
    let len = delta.length().max(1e-6);
    vec2(-delta.y / len, delta.x / len)
}

#[inline]
fn miter_normal(n0: eframe::egui::Vec2, n1: eframe::egui::Vec2) -> eframe::egui::Vec2 {
    let sum = n0 + n1;
    let len = sum.length();
    if len < 1e-6 {
        return n0;
    }
    let unit = sum / len;
    let cos_half = unit.dot(n0).max(0.5);
    unit / cos_half
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_row_visits_every_active_column_regardless_of_fractional_interval_edges() {
        for width in [633.3f32, 634.0, 635.7, 637.1] {
            let mut sim = Simulation::with_seed(41);
            sim.update(width, 704.0, 0.0, false);
            let spacing = sim.spacing();
            let lift = spacing * LIFT_IN_SPACINGS;
            let lines = (sim.height() / spacing).ceil() as i32 + 4;
            let mut intervals = Vec::new();
            let mut sampled = Vec::new();

            for n in 0..lines {
                let base_y = (n as f32 + 0.5) * spacing;
                let swell_down = (base_y * 0.013 - sim.sim_time() as f32 * 0.35).sin();
                sim.row_active_intervals(base_y, &mut intervals);
                sample_row(&sim, base_y, swell_down, lift, Pos2::ZERO, &intervals, &mut sampled);

                for i in 0..sim.swell().len() {
                    let x = (i as f32 - 1.0) * CONTOUR_STEP;
                    let active = intervals.iter().any(|&(a, b)| x >= a && x <= b);
                    if active {
                        let found = sampled.iter().find(|p| (p.pos.x - x).abs() < 1e-4);
                        assert!(
                            found.is_some(),
                            "missed active column x={x} at row {n} (base_y={base_y}) for width={width}, intervals={intervals:?}"
                        );
                    }
                }
            }
        }
    }
}
