use std::f32::consts::TAU as TAU_F32;

use crate::theme;

use super::mask::{HeightGrid, StaticAssets};
use super::math::{Rng, smoothstep};
use super::swimmer::{Swimmer, TAIL_NODES};

// ----------------------------- MARK: Constants

/// Fixed simulation step matching `bg-manta/engine/engine.ts`.
pub const FIXED_STEP: f64 = 1.0 / 60.0;
/// Bound catch-up work after stalls to six fixed steps.
pub const MAX_STEPS: u32 = 6;
/// Maximum real-time delta consumed in a single frame.
const MAX_DT: f64 = 0.1;
/// Two simulated seconds settle the body and tail for an initial still pose.
const SETTLE_STEPS: u32 = 120;

/// Contour sampling step in logical points, and vertical lift multiplier in line spacings.
pub const CONTOUR_STEP: f32 = 4.0;
pub const LIFT_IN_SPACINGS: f32 = 1.7;

/// Ripple cadence and falloff matching `bg-manta/engine/scene.ts`.
const RIPPLE_EVERY: f64 = 1.1;
const RIPPLE_SPEED: f32 = 46.0;
const RIPPLE_LIFE: f32 = 5.0;
const RIPPLE_WAVELENGTH: f32 = 30.0;
const RIPPLE_REACH: f32 = RIPPLE_WAVELENGTH * 1.5;
const MAX_RIPPLES: usize = 6;

/// Version label relief placement in line spacings.
const LABEL_LINES: f32 = 7.0;
const LABEL_BOTTOM: f32 = 2.0;
const LABEL_LIFT: f32 = 0.3;

// ----------------------------- MARK: Types

#[derive(Clone, Copy, Debug)]
struct Ripple {
    x: f64,
    y: f64,
    born: f64,
}

#[derive(Clone, Copy, Debug)]
struct ActiveWave {
    x: f32,
    y: f32,
    front: f32,
    strength: f32,
    inner_sq: f32,
    outer_sq: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateResult {
    /// Panel has no visible area; nothing to draw or schedule.
    Hidden,
    /// Panel is visible; `changed` indicates whether pose or layout updated since last frame.
    Visible { changed: bool },
}

// ----------------------------- MARK: Simulation

/// Pure simulation state for the manta scene, decoupled from painting and egui widgets.
pub struct Simulation {
    assets: &'static StaticAssets,
    rng: Rng,
    swimmer: Option<Swimmer>,
    ripples: Vec<Ripple>,
    waves: Vec<ActiveWave>,
    swell: Vec<f32>,
    width: f64,
    height: f64,
    sim_time: f64,
    ambient_time: f64,
    pending: f64,
    last_tick: Option<f64>,
    posed: bool,
    next_ripple: f64,

    // Frame-prepared pose values derived once before tracing contour lines.
    cos: f32,
    sin: f32,
    unit: f32,
    inverse_unit: f32,
    reach: f32,
    reach_sq: f32,
    presence: f32,
    swimmer_x: f32,
    swimmer_y: f32,
    tail_box: [f32; 4],
    label_box: [f32; 4],
    label_scale: f32,
}

impl Simulation {
    pub fn new() -> Self {
        Self::with_seed_rng(Rng::from_entropy())
    }

    #[cfg(test)]
    pub fn with_seed(seed: u64) -> Self {
        Self::with_seed_rng(Rng::new(seed))
    }

    fn with_seed_rng(rng: Rng) -> Self {
        Self {
            assets: StaticAssets::shared(),
            rng,
            swimmer: None,
            ripples: Vec::with_capacity(MAX_RIPPLES),
            waves: Vec::with_capacity(MAX_RIPPLES),
            swell: Vec::new(),
            width: 0.0,
            height: 0.0,
            sim_time: 0.0,
            ambient_time: 0.0,
            pending: 0.0,
            last_tick: None,
            posed: false,
            next_ripple: 0.0,
            cos: 0.0,
            sin: -1.0,
            unit: 1.0,
            inverse_unit: 1.0,
            reach: 0.0,
            reach_sq: 0.0,
            presence: 0.0,
            swimmer_x: 0.0,
            swimmer_y: 0.0,
            tail_box: [0.0; 4],
            label_box: [0.0; 4],
            label_scale: 1.0,
        }
    }

    pub fn sim_time(&self) -> f64 {
        self.sim_time
    }

    pub fn ambient_time(&self) -> f64 {
        self.ambient_time
    }

    pub fn height(&self) -> f32 {
        self.height as f32
    }

    pub fn spacing(&self) -> f32 {
        (self.height as f32 * theme::CONTOUR_SPACING_SHARE)
            .clamp(theme::CONTOUR_SPACING_MIN, theme::CONTOUR_SPACING_MAX)
    }

    pub fn swell(&self) -> &[f32] {
        &self.swell
    }

    #[cfg(test)]
    pub fn swimmer_pos(&self) -> Option<(f64, f64)> {
        self.swimmer.as_ref().map(|s| (s.x, s.y))
    }

    #[cfg(test)]
    pub fn swimmer_presence(&self) -> f64 {
        self.swimmer.as_ref().map_or(0.0, |s| s.presence)
    }

    /// Suspends simulation clock while hidden, collapsed or minimized so resumption never jumps.
    pub fn suspend(&mut self) {
        self.last_tick = None;
        self.pending = 0.0;
    }

    /// Advances or settles the simulation for the current frame.
    pub fn update(&mut self, width: f32, height: f32, now: f64, animating: bool) -> UpdateResult {
        if width < 1.0 || height < 1.0 {
            self.suspend();
            return UpdateResult::Hidden;
        }

        let w = width as f64;
        let h = height as f64;
        let mut changed = false;
        if self.swimmer.is_none() || (self.width - w).abs() > 1e-3 || (self.height - h).abs() > 1e-3 {
            self.resize(w, h);
            changed = true;
        }

        if animating {
            if let Some(previous) = self.last_tick {
                let elapsed = (now - previous).clamp(0.0, MAX_DT);
                self.pending += elapsed;
            } else {
                // First live frame or resume after pause/hide: start clock cleanly without catch-up.
                self.pending = 0.0;
                changed = true;
            }
            self.last_tick = Some(now);

            let mut steps = 0u32;
            while self.pending + 1e-9 >= FIXED_STEP && steps < MAX_STEPS {
                self.advance(FIXED_STEP, true);
                self.pending = (self.pending - FIXED_STEP).max(0.0);
                steps += 1;
            }
            if steps == MAX_STEPS {
                self.pending = 0.0;
            }
            if steps > 0 {
                changed = true;
            }
            self.posed = true;
        } else {
            self.suspend();
            if !self.posed {
                for _ in 0..SETTLE_STEPS {
                    self.advance(FIXED_STEP, false);
                }
                if let Some(swimmer) = &mut self.swimmer {
                    swimmer.presence = 1.0;
                }
                self.posed = true;
                changed = true;
            }
        }

        if changed {
            self.prepare_frame();
        }
        UpdateResult::Visible { changed }
    }

    fn resize(&mut self, width: f64, height: f64) {
        if let Some(swimmer) = &mut self.swimmer {
            swimmer.resize(self.width, self.height, width, height);
            if self.width >= 1.0 && self.height >= 1.0 {
                let sx = width / self.width;
                let sy = height / self.height;
                for ripple in &mut self.ripples {
                    ripple.x *= sx;
                    ripple.y *= sy;
                }
            }
        } else {
            self.swimmer = Some(Swimmer::new(
                self.assets.outline,
                width,
                height,
                self.sim_time,
                &mut self.rng,
            ));
        }
        self.width = width;
        self.height = height;
        let columns = (width as f32 / CONTOUR_STEP).floor() as usize + 3;
        self.swell.resize(columns, 0.0);
        self.place_label();
    }

    fn advance(&mut self, dt: f64, advance_ambient: bool) {
        self.sim_time += dt;
        if advance_ambient {
            self.ambient_time += dt;
        }
        let Some(swimmer) = &mut self.swimmer else {
            return;
        };
        swimmer.step(dt, self.sim_time, self.width, self.height, &mut self.rng);
        if self.sim_time >= self.next_ripple {
            self.next_ripple = self.sim_time + RIPPLE_EVERY * self.rng.range(0.8, 1.2);
            self.ripples.push(Ripple {
                x: swimmer.tail[0][0],
                y: swimmer.tail[0][1],
                born: self.sim_time,
            });
            if self.ripples.len() > MAX_RIPPLES {
                self.ripples.remove(0);
            }
        }
    }

    fn place_label(&mut self) {
        let Some(label) = &self.assets.label_map else {
            self.label_box = [0.0; 4];
            return;
        };
        let spacing = self.spacing();
        let height = spacing * LABEL_LINES;
        let width = (label.width as f32 / label.height as f32) * height;
        let left = (self.width as f32 - width) * 0.5;
        let top = self.height as f32 - spacing * LABEL_BOTTOM - height;
        self.label_box = [left, top, left + width, top + height];
        self.label_scale = label.height as f32 / height;
    }

    fn prepare_frame(&mut self) {
        let Some(swimmer) = &mut self.swimmer else {
            return;
        };
        swimmer.sway_whip(self.sim_time);

        self.cos = swimmer.heading.cos() as f32;
        self.sin = swimmer.heading.sin() as f32;
        self.unit = swimmer.unit() as f32;
        self.inverse_unit = 1.0 / self.unit;
        self.reach = (swimmer.span * 0.62) as f32;
        self.reach_sq = self.reach * self.reach;
        self.presence = smoothstep(0.0, 1.0, swimmer.presence) as f32;
        self.swimmer_x = swimmer.x as f32;
        self.swimmer_y = swimmer.y as f32;

        // Bounding box around the swaying tail whip widened by its ridge falloff.
        let margin = self.unit * 3.2 * 2.5;
        let mut box_bounds = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for joint in &swimmer.whip {
            let jx = joint[0] as f32;
            let jy = joint[1] as f32;
            box_bounds[0] = box_bounds[0].min(jx - margin);
            box_bounds[1] = box_bounds[1].min(jy - margin);
            box_bounds[2] = box_bounds[2].max(jx + margin);
            box_bounds[3] = box_bounds[3].max(jy + margin);
        }
        self.tail_box = box_bounds;

        let time_f32 = self.sim_time as f32;
        for (i, slot) in self.swell.iter_mut().enumerate() {
            let x = (i as f32 - 1.0) * CONTOUR_STEP;
            *slot = 0.03 * (x * 0.018 + time_f32 * 0.5).sin();
        }

        self.waves.clear();
        for ripple in &self.ripples {
            let age = (self.sim_time - ripple.born) as f32;
            if !(0.0..=RIPPLE_LIFE).contains(&age) {
                continue;
            }
            let front = age * RIPPLE_SPEED;
            let remaining = 1.0 - age / RIPPLE_LIFE;
            let inner = (front - RIPPLE_REACH).max(0.0);
            let outer = front + RIPPLE_REACH;
            self.waves.push(ActiveWave {
                x: ripple.x as f32,
                y: ripple.y as f32,
                front,
                strength: remaining * remaining,
                inner_sq: inner * inner,
                outer_sq: outer * outer,
            });
        }
    }

    /// Populates merged `[x_min, x_max]` intervals where `height_at` differs from plain background swell.
    pub fn row_active_intervals(&self, base_y: f32, out: &mut Vec<(f32, f32)>) {
        out.clear();
        let pad = CONTOUR_STEP;

        let dy_body = (base_y - self.swimmer_y).abs();
        if dy_body < self.reach {
            let rx = (self.reach_sq - dy_body * dy_body).max(0.0).sqrt();
            out.push((self.swimmer_x - rx - pad, self.swimmer_x + rx + pad));
        }

        if base_y > self.tail_box[1] && base_y < self.tail_box[3] {
            out.push((self.tail_box[0] - pad, self.tail_box[2] + pad));
        }

        if self.assets.label_map.is_some() && base_y > self.label_box[1] && base_y < self.label_box[3] {
            out.push((self.label_box[0] - pad, self.label_box[2] + pad));
        }

        for wave in &self.waves {
            let dy = (base_y - wave.y).abs();
            let outer_r = wave.front + RIPPLE_REACH;
            if dy < outer_r {
                let rx = (wave.outer_sq - dy * dy).max(0.0).sqrt();
                out.push((wave.x - rx - pad, wave.x + rx + pad));
            }
        }

        if out.len() <= 1 {
            return;
        }
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut write = 0;
        for read in 1..out.len() {
            if out[read].0 <= out[write].1 + CONTOUR_STEP {
                out[write].1 = out[write].1.max(out[read].1);
            } else {
                write += 1;
                out[write] = out[read];
            }
        }
        out.truncate(write + 1);
    }

    /// Evaluates the contour sheet elevation at panel-local `(px, py)` given precomputed background swell.
    #[inline]
    pub fn height_at(&self, px: f32, py: f32, swell: f32) -> f32 {
        let Some(swimmer) = &self.swimmer else {
            return swell;
        };
        let o = self.assets.outline;
        let mut h = swell;

        // Body relief sampled in the ray's local frame, modulated by wingbeat and turn banking.
        let dx = px - self.swimmer_x;
        let dy = py - self.swimmer_y;
        if dx * dx + dy * dy < self.reach_sq {
            let forward = dx * self.cos + dy * self.sin;
            let lateral = dy * self.cos - dx * self.sin;
            let y = o.pivot as f32 - forward * self.inverse_unit;
            let across = lateral.abs() * self.inverse_unit;
            let mut body = self.assets.logo_map.sample(50.0 + lateral * self.inverse_unit, y);
            let core = o.core as f32;
            if body > 0.0 && across > core {
                let bend = ((across - core) / (o.half_span as f32 - core)).min(1.0);
                let side = if lateral < 0.0 { -1.0f32 } else { 1.0f32 };
                let lift = swimmer.lift_at(y as f64) as f32;
                let roll = swimmer.roll as f32;
                body *= (1.0 + 1.6 * lift * bend + 1.2 * side * roll * bend).clamp(0.2, 2.0);
            }
            h += body * self.presence;
        }

        if px > self.tail_box[0] && px < self.tail_box[2] && py > self.tail_box[1] && py < self.tail_box[3] {
            h += self.tail_height(swimmer, px, py);
        }

        if let Some(label) = &self.assets.label_map
            && px > self.label_box[0]
            && px < self.label_box[2]
            && py > self.label_box[1]
            && py < self.label_box[3]
        {
            let lx = (px - self.label_box[0]) * self.label_scale;
            let ly = (py - self.label_box[1]) * self.label_scale;
            h += LABEL_LIFT * sample_label(label, lx, ly);
        }

        for wave in &self.waves {
            let rx = px - wave.x;
            let ry = py - wave.y;
            let dist_sq = rx * rx + ry * ry;
            if dist_sq < wave.inner_sq || dist_sq > wave.outer_sq {
                continue;
            }
            let d = dist_sq.sqrt() - wave.front;
            let ratio = d / RIPPLE_WAVELENGTH;
            let fade = wave.strength * (-ratio * ratio * 1.5).exp();
            h += 0.16 * fade * (ratio * TAU_F32).cos();
        }
        h
    }

    #[inline]
    fn tail_height(&self, swimmer: &Swimmer, px: f32, py: f32) -> f32 {
        let mut best = 0.0f32;
        for n in 0..(TAIL_NODES - 1) {
            let ax = swimmer.whip[n][0] as f32;
            let ay = swimmer.whip[n][1] as f32;
            let bx = swimmer.whip[n + 1][0] as f32 - ax;
            let by = swimmer.whip[n + 1][1] as f32 - ay;
            let len_sq = bx * bx + by * by;
            let denom = if len_sq > 0.0 { len_sq } else { 1.0 };
            let t = (((px - ax) * bx + (py - ay) * by) / denom).clamp(0.0, 1.0);
            let ex = px - ax - bx * t;
            let ey = py - ay - by * t;
            let s = (n as f32 + t) / (TAIL_NODES - 1) as f32;
            let width = self.unit * (3.2 - 2.4 * s);
            let dist_sq = ex * ex + ey * ey;
            let width_sq = width * width;
            if dist_sq > width_sq * 6.25 {
                continue;
            }
            best = best.max((0.55 - 0.4 * s) * (-dist_sq / width_sq).exp());
        }
        best * self.presence
    }
}

#[inline]
fn sample_label(label: &HeightGrid, x: f32, y: f32) -> f32 {
    label.sample(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_startup_settles_with_two_simulated_seconds_and_full_presence() {
        let mut sim = Simulation::with_seed(7);
        let result = sim.update(640.0, 704.0, 0.0, false);
        assert_eq!(result, UpdateResult::Visible { changed: true });
        assert!((sim.sim_time() - 2.0).abs() < 1e-6);
        assert_eq!(sim.ambient_time(), 0.0);
        assert_eq!(sim.swimmer_presence(), 1.0);

        // Subsequent still frames do not advance time or re-settle.
        let again = sim.update(640.0, 704.0, 5.0, false);
        assert_eq!(again, UpdateResult::Visible { changed: false });
        assert!((sim.sim_time() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn pause_freezes_pose_and_resume_has_no_catch_up_jump() {
        let mut sim = Simulation::with_seed(11);
        sim.update(640.0, 704.0, 0.0, true);
        for frame in 1..=30 {
            sim.update(640.0, 704.0, frame as f64 * FIXED_STEP, true);
        }
        let paused_time = sim.sim_time();
        let paused_ambient = sim.ambient_time();
        let paused_pos = sim.swimmer_pos().unwrap();

        // Pause for 20 real seconds.
        sim.update(640.0, 704.0, 1.0, false);
        sim.update(640.0, 704.0, 20.0, false);
        assert_eq!(sim.sim_time(), paused_time);
        assert_eq!(sim.ambient_time(), paused_ambient);
        assert_eq!(sim.swimmer_pos().unwrap(), paused_pos);

        // Resume at t = 20.0, then step one 1/60 s frame.
        sim.update(640.0, 704.0, 20.0, true);
        assert_eq!(sim.sim_time(), paused_time);
        sim.update(640.0, 704.0, 20.0 + FIXED_STEP, true);
        assert!((sim.sim_time() - (paused_time + FIXED_STEP)).abs() < 1e-6);
        assert!((sim.ambient_time() - (paused_ambient + FIXED_STEP)).abs() < 1e-6);
    }

    #[test]
    fn large_stalls_are_bounded_to_max_steps() {
        let mut sim = Simulation::with_seed(19);
        sim.update(640.0, 704.0, 0.0, true);
        sim.update(640.0, 704.0, 12.0, true);
        assert!(sim.sim_time() <= MAX_STEPS as f64 * FIXED_STEP + 1e-6);
        assert!(sim.sim_time() >= (MAX_STEPS - 1) as f64 * FIXED_STEP - 1e-6);
    }

    #[test]
    fn resize_scales_swimmer_proportionally_without_reset() {
        let mut sim = Simulation::with_seed(23);
        sim.update(600.0, 700.0, 0.0, false);
        let before = sim.swimmer_pos().unwrap();
        let res = sim.update(900.0, 525.0, 1.0, false);
        assert_eq!(res, UpdateResult::Visible { changed: true });
        let after = sim.swimmer_pos().unwrap();
        assert!((after.0 / 900.0 - before.0 / 600.0).abs() < 1e-6);
        assert!((after.1 / 525.0 - before.1 / 700.0).abs() < 1e-6);
    }

    #[test]
    fn points_outside_active_intervals_match_pure_swell() {
        let mut sim = Simulation::with_seed(31);
        sim.update(640.0, 704.0, 0.0, false);
        let spacing = sim.spacing();
        let mut intervals = Vec::new();
        for n in 0..70 {
            let y = (n as f32 + 0.5) * spacing;
            sim.row_active_intervals(y, &mut intervals);
            for i in 0..sim.swell().len() {
                let x = (i as f32 - 1.0) * CONTOUR_STEP;
                let active = intervals.iter().any(|&(a, b)| x >= a && x <= b);
                if !active {
                    let h = sim.height_at(x, y, 0.025);
                    assert!((h - 0.025).abs() < 1e-6, "non-swell height {h} at ({x}, {y})");
                }
            }
        }
    }
}
