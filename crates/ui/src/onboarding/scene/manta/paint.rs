use std::sync::Arc;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, ColorImage, Pos2, Rect, Shape, TextureId, Theme, Ui, pos2, vec2};

use crate::onboarding::palette::Palette;
use crate::onboarding::style;

use super::math::ease_in_out;
use super::simulation::{CONTOUR_STEP, LIFT_IN_SPACINGS, RowMask, Simulation};

// ----------------------------- MARK: Constants

// Half-ellipse radial falloff texture with peak centered at col 64, row 0.
const GLOW_TEX_W: usize = 129;
const GLOW_TEX_H: usize = 65;

struct LightShaft {
    left: f32,
    width: f32,
    tilt_deg: f64,
    duration: f64,
}

#[rustfmt::skip]
const LIGHT_SHAFTS: [LightShaft; 3] = [
    LightShaft { left: 0.12, width: 0.22, tilt_deg:  7.0, duration: 13.0 },
    LightShaft { left: 0.40, width: 0.16, tilt_deg: -5.0, duration: 17.0 },
    LightShaft { left: 0.64, width: 0.26, tilt_deg:  6.0, duration: 11.0 },
];

// Specks drift downward by 360 pt every 24 s (a common multiple of both tile heights).
const SPECK_SPEED: f64 = 15.0;

struct SpeckGrid {
    tile_x: f32,
    tile_y: f32,
    phase_x: f32,
    phase_y: f32,
    outer_radius: f32,
}

#[rustfmt::skip]
const SPECK_GRIDS: [SpeckGrid; 2] = [
    SpeckGrid { tile_x: 120.0, tile_y: 120.0, phase_x: 60.0, phase_y: 60.0, outer_radius: 1.6 },
    SpeckGrid { tile_x:  72.0, tile_y:  90.0, phase_x:  0.0, phase_y:  0.0, outer_radius: 1.3 },
];

#[rustfmt::skip]
const HEXAGON: [(f32, f32); 6] = [
    ( 1.0,  0.0),
    ( 0.5,  0.866_025_4),
    (-0.5,  0.866_025_4),
    (-1.0,  0.0),
    (-0.5, -0.866_025_4),
    ( 0.5, -0.866_025_4),
];

// Flat water swell stride in multiples of CONTOUR_STEP (chord error ~0.02 pt).
const FLAT_STRIDE: usize = 8;
const COMPACT_MAX_SPAN: f32 = CONTOUR_STEP * FLAT_STRIDE as f32;
const COMPACT_Y_TOLERANCE: f32 = 0.03;

// ----------------------------- MARK: Radial glow texture

/// Generates the shared radial falloff image (`alpha = clamp(1 - r, 0, 1)`) for surface glow and shafts.
pub(super) fn radial_glow_image() -> ColorImage {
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

/// Reusable scratch and mesh buffers kept across frames to avoid per-frame allocations.
pub(super) struct PaintBuffers {
    glow_mesh: Arc<Mesh>,
    foreground_mesh: Arc<Mesh>,
    intervals: Vec<(f32, f32)>,
    row_points: Vec<RowPoint>,
    lut_theme: Option<Theme>,
    contour_lut: [Color32; 256],
}

impl PaintBuffers {
    pub(super) fn new() -> Self {
        Self {
            glow_mesh: Arc::new(Mesh::default()),
            foreground_mesh: Arc::new(Mesh::default()),
            intervals: Vec::with_capacity(16),
            row_points: Vec::with_capacity(256),
            lut_theme: None,
            contour_lut: [Color32::TRANSPARENT; 256],
        }
    }

    pub(super) fn rebuild(
        &mut self,
        sim: &Simulation,
        water: Rect,
        theme: Theme,
        palette: &Palette,
        glow_texture: TextureId,
        ppp: f32,
    ) {
        if self.lut_theme != Some(theme) {
            self.contour_lut = build_contour_lut(palette);
            self.lut_theme = Some(theme);
        }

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
        build_contours(
            fg,
            sim,
            water,
            &self.contour_lut,
            ppp,
            &mut self.intervals,
            &mut self.row_points,
        );
    }

    pub(super) fn paint_clipped(&self, ui: &Ui, water: Rect, clip: Rect, palette: &Palette) {
        let clip = clip.intersect(water);
        if !clip.is_positive() {
            return;
        }
        let painter = ui.painter().with_clip_rect(clip);
        painter.rect_filled(clip, 0.0, palette.water);
        if !self.glow_mesh.is_empty() {
            painter.add(Shape::Mesh(Arc::clone(&self.glow_mesh)));
        }
        if !self.foreground_mesh.is_empty() {
            painter.add(Shape::Mesh(Arc::clone(&self.foreground_mesh)));
        }
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn meshes(&self) -> (&Mesh, &Mesh) {
        (&self.glow_mesh, &self.foreground_mesh)
    }
}

// ----------------------------- MARK: Ambient water light

fn build_light_layers(mesh: &mut Mesh, water: Rect, palette: &Palette, ambient_time: f64) {
    let w = water.width();
    let h = water.height();

    let glow_origin = pos2(water.left() + 0.5 * w, water.top());
    push_glow_quad(mesh, glow_origin, 0.80 * w, 0.4875 * h, 0.0, palette.water_glow);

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

// ----------------------------- MARK: Contour rendering

struct RowContext<'a> {
    sim: &'a Simulation,
    base_y: f32,
    swell_down: f32,
    lift: f32,
    origin: Pos2,
    intervals: &'a [(f32, f32)],
    row_mask: RowMask,
    rest_color: Color32,
}

#[derive(Clone, Copy)]
struct RibbonStyle {
    inner_rad: f32,
    outer_rad: f32,
    thin: bool,
    thin_opacity: f32,
}

impl RibbonStyle {
    fn for_ppp(ppp: f32) -> Self {
        let feather = 1.0 / ppp.max(0.5);
        let stroke_width = style::CONTOUR_LINE_WIDTH;
        let inner_rad = 0.5 * (stroke_width - feather);
        let outer_rad = 0.5 * (stroke_width + feather);
        Self {
            inner_rad,
            outer_rad,
            thin: inner_rad <= 0.01,
            thin_opacity: (stroke_width / feather).min(1.0),
        }
    }
}

fn build_contours(
    mesh: &mut Mesh,
    sim: &Simulation,
    water: Rect,
    color_lut: &[Color32; 256],
    ppp: f32,
    intervals: &mut Vec<(f32, f32)>,
    row_points: &mut Vec<RowPoint>,
) {
    if sim.swell().len() < 2 {
        return;
    }

    let spacing = sim.spacing();
    let lift = spacing * LIFT_IN_SPACINGS;
    let lines = (sim.height() / spacing).ceil() as i32 + 4;
    let time_f32 = sim.sim_time() as f32;
    let origin = water.min;
    let ribbon = RibbonStyle::for_ppp(ppp);

    for n in -1..lines {
        let base_y = (n as f32 + 0.5) * spacing;
        let row_mask = sim.row_active_intervals(base_y, intervals);
        if intervals.is_empty() && (base_y < -1.0 || base_y > sim.height() + 2.0) {
            continue;
        }
        let swell_down = (base_y * 0.013 - time_f32 * 0.35).sin();

        sample_row(
            RowContext {
                sim,
                base_y,
                swell_down,
                lift,
                origin,
                intervals,
                row_mask,
                rest_color: color_lut[0],
            },
            row_points,
        );
        if row_points.len() < 2 {
            continue;
        }
        // Pure swell stays below 0.04 strength and already uses the longest allowed stride.
        if !intervals.is_empty() {
            shade_row(row_points, color_lut);
            compact_row(row_points);
        }
        emit_ribbon(mesh, row_points, ribbon);
    }
}

fn build_contour_lut(palette: &Palette) -> [Color32; 256] {
    let [r, g, b, _] = palette.contour.to_srgba_unmultiplied();
    let rest = palette.contour_rest_alpha;
    let span = palette.contour_lifted_alpha - rest;
    let mut lut = [Color32::TRANSPARENT; 256];
    for (idx, slot) in lut.iter_mut().enumerate() {
        let s = idx as f32 / 255.0;
        // Hold the faint background swell on the resting opacity while smoothly lifting slopes and body.
        let shaped = ((s - 0.04) / 0.96).clamp(0.0, 1.0);
        let alpha = ((rest + span * shaped) * 255.0).round().clamp(0.0, 255.0) as u8;
        *slot = Color32::from_rgba_unmultiplied(r, g, b, alpha);
    }
    lut
}

fn sample_row(row: RowContext<'_>, out: &mut Vec<RowPoint>) {
    out.clear();
    let swell = row.sim.swell();
    let last_col = swell.len() - 1;
    let mut interval_idx = 0usize;

    let mut i = 0usize;
    while i <= last_col {
        let x = (i as f32 - 1.0) * CONTOUR_STEP;
        while interval_idx < row.intervals.len() && x > row.intervals[interval_idx].1 {
            interval_idx += 1;
        }
        let in_active = interval_idx < row.intervals.len() && x >= row.intervals[interval_idx].0;
        let base_swell = swell[i] * row.swell_down;
        let h = if in_active {
            row.sim.height_at(x, row.base_y, base_swell, row.row_mask)
        } else {
            base_swell
        };
        out.push(RowPoint {
            pos: pos2(row.origin.x + x, row.origin.y + row.base_y - h * row.lift),
            height: h,
            strength: 0.0,
            color: row.rest_color,
        });

        if i == last_col {
            break;
        }
        if in_active {
            i += 1;
        } else {
            // Step across flat swell by FLAT_STRIDE, landing on the flat column right before any active interval.
            let mut next = (i + FLAT_STRIDE).min(last_col);
            if interval_idx < row.intervals.len() {
                let first_active = ((row.intervals[interval_idx].0 / CONTOUR_STEP).ceil() as isize + 1).max(0) as usize;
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
    let mut incoming = 0.0_f32;
    for i in 0..points.len() {
        let point = points[i];
        let outgoing = if let Some(next) = points.get(i + 1) {
            let dx = (next.pos.x - point.pos.x).max(1e-3);
            let slope = (next.height - point.height) / dx;
            point.height.max(next.height) * 1.1 + slope.abs() * 6.0
        } else {
            0.0
        };
        let strength = incoming.max(outgoing).clamp(0.0, 1.0);
        points[i].strength = strength;
        points[i].color = lut[(strength * 255.0 + 0.5) as usize];
        incoming = outgoing;
    }
}

// Drop interior vertices on flat, uniformly-shaded segments whose skipped points all stay within COMPACT_Y_TOLERANCE.
fn compact_row(points: &mut Vec<RowPoint>) {
    let len = points.len();
    if len <= 2 {
        return;
    }
    let mut write = 1usize;
    let mut anchor = 0usize;
    for read in 1..len - 1 {
        let prev = points[write - 1];
        let cur = points[read];
        let next = points[read + 1];
        let span = next.pos.x - prev.pos.x;
        let collinear = span <= COMPACT_MAX_SPAN
            && span > 1e-4
            && cur.color == prev.color
            && cur.color == next.color
            && ((prev.strength <= 0.04 && cur.strength <= 0.04 && next.strength <= 0.04)
                || ((cur.strength - prev.strength).abs() < 1e-4 && (cur.strength - next.strength).abs() < 1e-4))
            && {
                let slope = (next.pos.y - prev.pos.y) / span;
                points[anchor + 1..=read].iter().all(|pt| {
                    let interp_y = prev.pos.y + (pt.pos.x - prev.pos.x) * slope;
                    (pt.pos.y - interp_y).abs() <= COMPACT_Y_TOLERANCE
                })
            };
        if !collinear {
            points[write] = cur;
            write += 1;
            anchor = read;
        }
    }
    points[write] = points[len - 1];
    points.truncate(write + 1);
}

fn emit_ribbon(mesh: &mut Mesh, points: &[RowPoint], ribbon: RibbonStyle) {
    let n = points.len();
    let stride = if ribbon.thin { 3u32 } else { 4u32 };
    let base = mesh.vertices.len() as u32;
    mesh.vertices.reserve(n * stride as usize);
    mesh.indices.reserve((n - 1) * if ribbon.thin { 12 } else { 18 });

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
        if ribbon.thin {
            let mid_color = if ribbon.thin_opacity < 0.999 {
                color.gamma_multiply(ribbon.thin_opacity)
            } else {
                color
            };
            let outer = normal * ribbon.outer_rad;
            mesh.vertices.extend_from_slice(&[
                Vertex::untextured(p + outer, Color32::TRANSPARENT),
                Vertex::untextured(p, mid_color),
                Vertex::untextured(p - outer, Color32::TRANSPARENT),
            ]);
        } else {
            let outer = normal * ribbon.outer_rad;
            let inner = normal * ribbon.inner_rad;
            mesh.vertices.extend_from_slice(&[
                Vertex::untextured(p + outer, Color32::TRANSPARENT),
                Vertex::untextured(p + inner, color),
                Vertex::untextured(p - inner, color),
                Vertex::untextured(p - outer, Color32::TRANSPARENT),
            ]);
        }

        if k > 0 {
            let b0 = base + (k as u32 - 1) * stride;
            let b1 = base + (k as u32) * stride;
            if ribbon.thin {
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
    let dy = b.y - a.y;
    if dy.abs() < 1e-4 {
        return vec2(0.0, 1.0);
    }
    let dx = b.x - a.x;
    let inv_len = 1.0 / (dx * dx + dy * dy).sqrt().max(1e-6);
    vec2(-dy * inv_len, dx * inv_len)
}

#[inline]
fn miter_normal(n0: eframe::egui::Vec2, n1: eframe::egui::Vec2) -> eframe::egui::Vec2 {
    if (n0.x - n1.x).abs() < 1e-4 {
        return n0;
    }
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
    use crate::onboarding::scene::manta::simulation::MotionMode;

    #[test]
    fn sample_row_visits_every_active_column_regardless_of_fractional_interval_edges() {
        for width in [633.3f32, 634.0, 635.7, 637.1] {
            let mut sim = Simulation::with_seed(41);
            sim.update(width, 704.0, 0.0, MotionMode::Paused);
            let spacing = sim.spacing();
            let lift = spacing * LIFT_IN_SPACINGS;
            let lines = (sim.height() / spacing).ceil() as i32 + 4;
            let mut intervals = Vec::new();
            let mut sampled = Vec::new();

            for n in 0..lines {
                let base_y = (n as f32 + 0.5) * spacing;
                let swell_down = (base_y * 0.013 - sim.sim_time() as f32 * 0.35).sin();
                let row_mask = sim.row_active_intervals(base_y, &mut intervals);
                sample_row(
                    RowContext {
                        sim: &sim,
                        base_y,
                        swell_down,
                        lift,
                        origin: Pos2::ZERO,
                        intervals: &intervals,
                        row_mask,
                        rest_color: Color32::TRANSPARENT,
                    },
                    &mut sampled,
                );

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

    #[test]
    fn plain_swell_needs_neither_shading_nor_compaction() {
        let lut = build_contour_lut(Palette::of(&eframe::egui::Context::default()));
        let mut sim = Simulation::with_seed(41);
        let mut points = Vec::new();
        for width in [310.0, 634.0, 1000.0] {
            sim.update(width, 704.0, 0.0, MotionMode::Paused);
            for swell_down in [-1.0, 0.0, 1.0] {
                sample_row(
                    RowContext {
                        sim: &sim,
                        base_y: 0.0,
                        swell_down,
                        lift: sim.spacing() * LIFT_IN_SPACINGS,
                        origin: Pos2::ZERO,
                        intervals: &[],
                        row_mask: RowMask::default(),
                        rest_color: lut[0],
                    },
                    &mut points,
                );
                let count = points.len();
                assert!(points.iter().all(|p| p.color == lut[0]));
                shade_row(&mut points, &lut);
                compact_row(&mut points);
                assert_eq!(points.len(), count);
                assert!(points.iter().all(|p| p.color == lut[0]));
            }
        }
    }

    #[test]
    fn compact_row_preserves_color_boundaries_and_subpixel_geometry() {
        let ctx = eframe::egui::Context::default();
        let lut = build_contour_lut(Palette::of(&ctx));
        let mut sim = Simulation::with_seed(42);
        for frame in 0..200 {
            sim.update(
                634.0,
                704.0,
                frame as f64 * super::super::simulation::FIXED_STEP,
                MotionMode::Playing,
            );
        }
        let spacing = sim.spacing();
        let lift = spacing * LIFT_IN_SPACINGS;
        let lines = (sim.height() / spacing).ceil() as i32 + 4;
        let mut intervals = Vec::new();
        let mut original = Vec::new();

        for n in 0..lines {
            let base_y = (n as f32 + 0.5) * spacing;
            let swell_down = (base_y * 0.013 - sim.sim_time() as f32 * 0.35).sin();
            let row_mask = sim.row_active_intervals(base_y, &mut intervals);
            sample_row(
                RowContext {
                    sim: &sim,
                    base_y,
                    swell_down,
                    lift,
                    origin: Pos2::ZERO,
                    intervals: &intervals,
                    row_mask,
                    rest_color: lut[0],
                },
                &mut original,
            );
            if original.len() < 2 {
                continue;
            }
            shade_row(&mut original, &lut);
            let mut compacted = original.clone();
            compact_row(&mut compacted);

            assert_eq!(compacted.first().unwrap().pos, original.first().unwrap().pos);
            assert_eq!(compacted.last().unwrap().pos, original.last().unwrap().pos);
            assert!(compacted.len() <= original.len());

            let mut seg = 0usize;
            for pt in &original {
                while seg + 1 < compacted.len() && compacted[seg + 1].pos.x < pt.pos.x {
                    seg += 1;
                }
                let a = compacted[seg];
                let b = compacted[(seg + 1).min(compacted.len() - 1)];
                if (pt.pos.x - a.pos.x).abs() < 1e-4 {
                    assert_eq!(pt.pos.y, a.pos.y);
                    assert_eq!(pt.color, a.color);
                } else if (pt.pos.x - b.pos.x).abs() < 1e-4 {
                    assert_eq!(pt.pos.y, b.pos.y);
                    assert_eq!(pt.color, b.color);
                } else {
                    let t = (pt.pos.x - a.pos.x) / (b.pos.x - a.pos.x);
                    let interp_y = a.pos.y + (b.pos.y - a.pos.y) * t;
                    assert!(
                        (pt.pos.y - interp_y).abs() <= COMPACT_Y_TOLERANCE + 1e-4,
                        "row {n}: deviation {} exceeded {COMPACT_Y_TOLERANCE} pt",
                        (pt.pos.y - interp_y).abs()
                    );
                    assert_eq!(pt.color, a.color);
                    assert_eq!(pt.color, b.color);
                }
            }
        }
    }
}
