use std::f32::consts::TAU as TAU_F32;
use std::sync::LazyLock;

use crate::onboarding::style;

use super::assets::{HeightGrid, LogoAssets, StaticAssets};
use super::math::{Rng, smoothstep};
use super::swimmer::{Swimmer, TAIL_NODES};

// ----------------------------- MARK: Constants

pub(super) const FIXED_STEP: f64 = 1.0 / 60.0;
pub(super) const MAX_STEPS: u32 = 6;
const MAX_DT: f64 = 0.1;
const SETTLE_SECONDS: f64 = 2.0;
const SETTLE_STEPS: u32 = 120;

pub(super) const CONTOUR_STEP: f32 = 4.0;
pub(super) const LIFT_IN_SPACINGS: f32 = 1.7;

const RIPPLE_EVERY: f64 = 1.1;
const RIPPLE_SPEED: f32 = 46.0;
const RIPPLE_LIFE: f32 = 5.0;
const RIPPLE_WAVELENGTH: f32 = 30.0;
const INV_RIPPLE_WAVELENGTH: f32 = 1.0 / RIPPLE_WAVELENGTH;
const RIPPLE_REACH_RATIOS: f32 = 1.5;
const RIPPLE_REACH: f32 = RIPPLE_WAVELENGTH * RIPPLE_REACH_RATIOS;
const MAX_RIPPLES: usize = 6;
const RIPPLE_LUT_LEN: usize = 256;
const RIPPLE_LUT_SCALE: f32 = RIPPLE_LUT_LEN as f32 / RIPPLE_REACH_RATIOS;

static RIPPLE_WAVE_LUT: LazyLock<[f32; RIPPLE_LUT_LEN + 1]> = LazyLock::new(|| {
    let mut table = [0.0f32; RIPPLE_LUT_LEN + 1];
    for (i, slot) in table.iter_mut().enumerate() {
        let r = (i as f32 / RIPPLE_LUT_LEN as f32) * RIPPLE_REACH_RATIOS;
        *slot = 0.16 * (-r * r * 1.5).exp() * (r * TAU_F32).cos();
    }
    table
});

const LABEL_LINES: f32 = 7.0;
const LABEL_BOTTOM: f32 = 2.0;
const LABEL_LIFT: f32 = 0.3;

// ----------------------------- MARK: Types

/// Per-row feature bitflags returned alongside active X intervals to avoid redundant checks per column.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RowMask {
    pub waves: u8,
    pub pulse: bool,
    pub body: bool,
    pub tail_segments: u16,
    pub label: bool,
}

/// Temporary outward contour wave triggered during the Get Started entrance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EntrancePulse {
    pub x: f32,
    pub y: f32,
    pub front: f32,
    pub half_width: f32,
    pub strength: f32,
    pub inner_sq: f32,
    pub outer_sq: f32,
}

impl EntrancePulse {
    pub(super) fn for_progress(width: f32, height: f32, progress: f32) -> Option<Self> {
        if !(0.0..1.0).contains(&progress) || width < 1.0 || height < 1.0 {
            return None;
        }
        let inv = 1.0 - progress;
        let travel = 1.0 - inv * inv;
        let max_r = 0.5 * width.hypot(height) * 1.04;
        let front = travel * max_r;
        let half_width = (width.min(height) * 0.13).clamp(48.0, 104.0);
        let envelope = smoothstep(0.0, 0.18, progress as f64) * (1.0 - smoothstep(0.45, 1.0, progress as f64));
        let strength = 0.38 * envelope as f32;
        if strength <= 1e-4 {
            return None;
        }
        let inner = (front - half_width).max(0.0);
        let outer = front + half_width;
        Some(Self {
            x: width * 0.5,
            y: height * 0.5,
            front,
            half_width,
            strength,
            inner_sq: inner * inner,
            outer_sq: outer * outer,
        })
    }
}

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

#[derive(Clone, Copy, Debug, Default)]
struct TailSegment {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    inv_len_sq: f32,
    s0: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MotionMode {
    Playing,
    /// Explicit user pause: freezes the exact current pose without altering fade-in presence.
    Paused,
    /// System reduced-motion override or pending startup probe: guarantees a settled, visible still pose.
    ReducedMotion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UpdateResult {
    Hidden,
    Visible { changed: bool },
}

// ----------------------------- MARK: Simulation

/// Pure manta scene simulation decoupled from painting and egui widgets.
pub(super) struct Simulation {
    logo: Option<&'static LogoAssets>,
    label: Option<&'static HeightGrid>,
    show_label: bool,
    ripple_lut: &'static [f32; RIPPLE_LUT_LEN + 1],
    rng: Rng,
    swimmer: Option<Swimmer>,
    ripples: Vec<Ripple>,
    waves: Vec<ActiveWave>,
    pulse: Option<EntrancePulse>,
    pending_left_shift: f64,
    tail_segments: [TailSegment; TAIL_NODES - 1],
    swell: Vec<f32>,
    width: f64,
    height: f64,
    sim_time: f64,
    ambient_time: f64,
    pending: f64,
    last_tick: Option<f64>,
    posed: bool,
    next_ripple: f64,

    // Frame-prepared pose values derived once per simulation update.
    cos: f32,
    sin: f32,
    unit: f32,
    inverse_unit: f32,
    reach: f32,
    reach_sq: f32,
    presence: f32,
    swimmer_x: f32,
    swimmer_y: f32,
    flap: f32,
    amplitude: f32,
    roll: f32,
    nose: f32,
    pivot: f32,
    core: f32,
    inv_wing_span: f32,
    wing_wave_k: f32,
    tail_box: [f32; 4],
    label_box: [f32; 4],
    label_scale: f32,
}

impl Simulation {
    pub(super) fn new() -> Self {
        let assets = StaticAssets::shared();
        Self::from_parts(assets.logo.as_ref(), assets.label_map.as_ref(), Rng::from_entropy())
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn with_seed(seed: u64) -> Self {
        let assets = StaticAssets::shared();
        Self::from_parts(assets.logo.as_ref(), assets.label_map.as_ref(), Rng::new(seed))
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn without_logo(seed: u64) -> Self {
        let assets = StaticAssets::shared();
        Self::from_parts(None, assets.label_map.as_ref(), Rng::new(seed))
    }

    fn from_parts(logo: Option<&'static LogoAssets>, label: Option<&'static HeightGrid>, rng: Rng) -> Self {
        Self {
            logo,
            label,
            show_label: true,
            ripple_lut: &RIPPLE_WAVE_LUT,
            rng,
            swimmer: None,
            ripples: Vec::with_capacity(MAX_RIPPLES),
            waves: Vec::with_capacity(MAX_RIPPLES),
            pulse: None,
            pending_left_shift: 0.0,
            tail_segments: [TailSegment::default(); TAIL_NODES - 1],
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
            flap: 0.0,
            amplitude: 0.0,
            roll: 0.0,
            nose: 0.0,
            pivot: 0.0,
            core: 0.0,
            inv_wing_span: 1.0,
            wing_wave_k: 0.0,
            tail_box: [0.0; 4],
            label_box: [0.0; 4],
            label_scale: 1.0,
        }
    }

    pub(super) fn set_show_label(&mut self, show: bool) {
        self.show_label = show;
    }

    /// Preserves the swimmer's screen X coordinate on the next leftward expansion from the split layout.
    pub(super) fn shift_origin_left(&mut self, delta_x: f64) {
        self.pending_left_shift = delta_x.max(0.0);
    }

    pub(super) fn set_pulse(&mut self, pulse: Option<EntrancePulse>) -> bool {
        if self.pulse == pulse {
            return false;
        }
        self.pulse = pulse;
        true
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn has_pulse(&self) -> bool {
        self.pulse.is_some()
    }

    pub(super) fn sim_time(&self) -> f64 {
        self.sim_time
    }

    pub(super) fn ambient_time(&self) -> f64 {
        self.ambient_time
    }

    pub(super) fn height(&self) -> f32 {
        self.height as f32
    }

    pub(super) fn spacing(&self) -> f32 {
        (self.height as f32 * style::CONTOUR_SPACING_SHARE)
            .clamp(style::CONTOUR_SPACING_MIN, style::CONTOUR_SPACING_MAX)
    }

    pub(super) fn swell(&self) -> &[f32] {
        &self.swell
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn swimmer_pos(&self) -> Option<(f64, f64)> {
        self.swimmer.as_ref().map(|s| (s.x, s.y))
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn swimmer_span(&self) -> Option<f64> {
        self.swimmer.as_ref().map(|s| s.span)
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn swimmer_presence(&self) -> f64 {
        self.swimmer.as_ref().map_or(0.0, |s| s.presence)
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn label_box(&self) -> [f32; 4] {
        self.label_box
    }

    /// Clears the real-time clock so resuming after pause, hide or minimize never jumps.
    pub(super) fn suspend(&mut self) {
        self.last_tick = None;
        self.pending = 0.0;
    }

    /// Advances or settles the simulation according to `mode`.
    pub(super) fn update(&mut self, width: f32, height: f32, now: f64, mode: MotionMode) -> UpdateResult {
        if width < 1.0 || height < 1.0 {
            self.suspend();
            return UpdateResult::Hidden;
        }

        let w = width as f64;
        let h = height as f64;
        let mut changed = false;
        let needs_init = self.swell.is_empty() || (self.logo.is_some() && self.swimmer.is_none());
        if needs_init || (self.width - w).abs() > 1e-3 || (self.height - h).abs() > 1e-3 {
            self.resize(w, h);
            changed = true;
        }

        match mode {
            MotionMode::Playing => {
                if let Some(previous) = self.last_tick {
                    let elapsed = (now - previous).clamp(0.0, MAX_DT);
                    self.pending += elapsed;
                } else {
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
            }
            MotionMode::Paused => {
                self.suspend();
                if !self.posed {
                    self.settle_to_visible(SETTLE_STEPS);
                    changed = true;
                }
            }
            MotionMode::ReducedMotion => {
                self.suspend();
                if !self.posed {
                    self.settle_to_visible(SETTLE_STEPS);
                    changed = true;
                } else if self.swimmer.as_ref().is_some_and(|s| s.presence < 1.0) {
                    // Late reduced-motion arrival during initial fade-in finishes settling into a visible pose.
                    let remaining = ((SETTLE_SECONDS - self.sim_time) / FIXED_STEP).ceil().max(0.0) as u32;
                    self.settle_to_visible(remaining.min(SETTLE_STEPS));
                    changed = true;
                }
            }
        }

        if changed {
            self.prepare_frame();
        }
        UpdateResult::Visible { changed }
    }

    fn settle_to_visible(&mut self, steps: u32) {
        for _ in 0..steps {
            self.advance(FIXED_STEP, false);
        }
        if let Some(swimmer) = &mut self.swimmer {
            swimmer.presence = 1.0;
        }
        self.posed = true;
    }

    fn resize(&mut self, width: f64, height: f64) {
        let shift = std::mem::take(&mut self.pending_left_shift);
        if let Some(swimmer) = &mut self.swimmer {
            if shift > 0.0 && width > self.width && self.width >= 1.0 && self.height >= 1.0 {
                let sy = height / self.height;
                swimmer.shift_origin_left(shift, self.height, height);
                for ripple in &mut self.ripples {
                    ripple.x += shift;
                    ripple.y *= sy;
                }
            } else {
                swimmer.resize(self.width, self.height, width, height);
                if self.width >= 1.0 && self.height >= 1.0 {
                    let sx = width / self.width;
                    let sy = height / self.height;
                    for ripple in &mut self.ripples {
                        ripple.x *= sx;
                        ripple.y *= sy;
                    }
                }
            }
        } else if let Some(logo) = self.logo {
            self.swimmer = Some(Swimmer::new(logo.outline, width, height, self.sim_time, &mut self.rng));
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
        let Some(label) = self.label else {
            self.label_box = [0.0; 4];
            self.label_scale = 1.0;
            return;
        };
        let spacing = self.spacing();
        let aspect = label.width as f32 / label.height as f32;
        let mut height = spacing * LABEL_LINES;
        let mut width = aspect * height;

        // Scale down cleanly in narrow or short water panels to prevent cropping the version edges.
        let max_width = (self.width as f32 - spacing * 2.0).max(0.0);
        if width > max_width {
            width = max_width;
            height = width / aspect;
        }
        let max_height = (self.height as f32 - spacing * LABEL_BOTTOM).max(0.0);
        if height > max_height {
            height = max_height;
            width = height * aspect;
        }
        if width < 1.0 || height < 1.0 {
            self.label_box = [0.0; 4];
            self.label_scale = 1.0;
            return;
        }

        let left = (self.width as f32 - width) * 0.5;
        let top = (self.height as f32 - spacing * LABEL_BOTTOM - height).max(0.0);
        self.label_box = [left, top, left + width, top + height];
        self.label_scale = label.height as f32 / height;
    }

    fn prepare_frame(&mut self) {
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

        let Some(swimmer) = &mut self.swimmer else {
            self.reach = 0.0;
            self.reach_sq = 0.0;
            self.presence = 0.0;
            self.tail_box = [0.0; 4];
            return;
        };
        swimmer.sway_whip(self.sim_time);

        let o = swimmer.outline;
        self.cos = swimmer.heading.cos() as f32;
        self.sin = swimmer.heading.sin() as f32;
        self.unit = swimmer.unit() as f32;
        self.inverse_unit = 1.0 / self.unit;
        self.reach = (swimmer.span * 0.62) as f32;
        self.reach_sq = self.reach * self.reach;
        self.presence = smoothstep(0.0, 1.0, swimmer.presence) as f32;
        self.swimmer_x = swimmer.x as f32;
        self.swimmer_y = swimmer.y as f32;
        self.flap = swimmer.flap as f32;
        self.amplitude = swimmer.amplitude as f32;
        self.roll = swimmer.roll as f32;
        self.nose = o.nose as f32;
        self.pivot = o.pivot as f32;
        self.core = o.core as f32;
        self.inv_wing_span = 1.0 / (o.half_span - o.core) as f32;
        self.wing_wave_k = (1.1 / o.half_span) as f32;

        // Precompute per-segment bounds and inverse lengths so tail sampling skips distant segments.
        let mut box_bounds = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        let seg_count = (TAIL_NODES - 1) as f32;
        for (n, seg) in self.tail_segments.iter_mut().enumerate() {
            let ax = swimmer.whip[n][0] as f32;
            let ay = swimmer.whip[n][1] as f32;
            let ex = swimmer.whip[n + 1][0] as f32;
            let ey = swimmer.whip[n + 1][1] as f32;
            let bx = ex - ax;
            let by = ey - ay;
            let len_sq = bx * bx + by * by;
            let s0 = n as f32 / seg_count;
            let max_margin = self.unit * (3.2 - 2.4 * s0) * 2.5;
            let min_x = ax.min(ex) - max_margin;
            let max_x = ax.max(ex) + max_margin;
            let min_y = ay.min(ey) - max_margin;
            let max_y = ay.max(ey) + max_margin;
            *seg = TailSegment {
                ax,
                ay,
                bx,
                by,
                inv_len_sq: if len_sq > 0.0 { 1.0 / len_sq } else { 1.0 },
                s0,
                min_x,
                max_x,
                min_y,
                max_y,
            };
            box_bounds[0] = box_bounds[0].min(min_x);
            box_bounds[1] = box_bounds[1].min(min_y);
            box_bounds[2] = box_bounds[2].max(max_x);
            box_bounds[3] = box_bounds[3].max(max_y);
        }
        self.tail_box = box_bounds;
    }

    /// Populates merged `[x_min, x_max]` intervals where `height_at` differs from plain swell,
    /// returning which features and ripple indices intersect `base_y`.
    pub(super) fn row_active_intervals(&self, base_y: f32, out: &mut Vec<(f32, f32)>) -> RowMask {
        out.clear();
        let pad = CONTOUR_STEP;
        let mut mask = RowMask::default();

        if self.logo.is_some() && self.swimmer.is_some() {
            let dy_body = (base_y - self.swimmer_y).abs();
            if dy_body < self.reach {
                mask.body = true;
                let rx = (self.reach_sq - dy_body * dy_body).max(0.0).sqrt();
                out.push((self.swimmer_x - rx - pad, self.swimmer_x + rx + pad));
            }
            if base_y > self.tail_box[1] && base_y < self.tail_box[3] {
                // The tail can span many rows. Only a few segments cross any given row.
                const _: () = assert!(TAIL_NODES - 1 <= u16::BITS as usize);
                for (i, seg) in self.tail_segments.iter().enumerate() {
                    if base_y >= seg.min_y && base_y <= seg.max_y {
                        mask.tail_segments |= 1 << i;
                    }
                }
                out.push((self.tail_box[0] - pad, self.tail_box[2] + pad));
            }
        }

        if self.show_label && self.label.is_some() && base_y > self.label_box[1] && base_y < self.label_box[3] {
            mask.label = true;
            out.push((self.label_box[0] - pad, self.label_box[2] + pad));
        }

        for (idx, wave) in self.waves.iter().enumerate() {
            let dy = base_y - wave.y;
            let dy_sq = dy * dy;
            if dy_sq >= wave.outer_sq {
                continue;
            }
            mask.waves |= 1u8 << idx;
            let rx_out = (wave.outer_sq - dy_sq).sqrt();
            // Emit only the two annular ring arcs when the scanline crosses the empty ring interior.
            if wave.inner_sq > 0.0 && dy_sq < wave.inner_sq {
                let rx_in = (wave.inner_sq - dy_sq).sqrt();
                out.push((wave.x - rx_out - pad, wave.x - rx_in + pad));
                out.push((wave.x + rx_in - pad, wave.x + rx_out + pad));
            } else {
                out.push((wave.x - rx_out - pad, wave.x + rx_out + pad));
            }
        }

        if let Some(pulse) = self.pulse {
            let dy = base_y - pulse.y;
            let dy_sq = dy * dy;
            if dy_sq < pulse.outer_sq {
                mask.pulse = true;
                let rx_out = (pulse.outer_sq - dy_sq).sqrt();
                if pulse.inner_sq > 0.0 && dy_sq < pulse.inner_sq {
                    let rx_in = (pulse.inner_sq - dy_sq).sqrt();
                    out.push((pulse.x - rx_out - pad, pulse.x - rx_in + pad));
                    out.push((pulse.x + rx_in - pad, pulse.x + rx_out + pad));
                } else {
                    out.push((pulse.x - rx_out - pad, pulse.x + rx_out + pad));
                }
            }
        }

        if out.len() <= 1 {
            return mask;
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
        mask
    }

    /// Evaluates the contour elevation at panel-local `(px, py)` using the row's active feature mask.
    #[inline]
    pub(super) fn height_at(&self, px: f32, py: f32, swell: f32, mask: RowMask) -> f32 {
        let mut h = swell;

        if mask.body
            && let Some(logo) = self.logo
        {
            let dx = px - self.swimmer_x;
            let dy = py - self.swimmer_y;
            if dx * dx + dy * dy < self.reach_sq {
                let forward = dx * self.cos + dy * self.sin;
                let lateral = dy * self.cos - dx * self.sin;
                let y = self.pivot - forward * self.inverse_unit;
                let across = lateral.abs() * self.inverse_unit;
                let mut body = logo.height_map.sample(50.0 + lateral * self.inverse_unit, y);
                if body > 0.0 && across > self.core {
                    let bend = ((across - self.core) * self.inv_wing_span).min(1.0);
                    let side = if lateral < 0.0 { -1.0f32 } else { 1.0f32 };
                    let lift = self.amplitude * (self.flap - self.wing_wave_k * (y - self.nose)).sin() + 0.05;
                    body *= (1.0 + 1.6 * lift * bend + 1.2 * side * self.roll * bend).clamp(0.2, 2.0);
                }
                h += body * self.presence;
            }
        }

        if mask.tail_segments != 0 && px > self.tail_box[0] && px < self.tail_box[2] {
            h += self.tail_height(px, py, mask.tail_segments);
        }

        if mask.label
            && let Some(label) = self.label
            && px > self.label_box[0]
            && px < self.label_box[2]
        {
            let lx = (px - self.label_box[0]) * self.label_scale;
            let ly = (py - self.label_box[1]) * self.label_scale;
            h += LABEL_LIFT * label.sample(lx, ly);
        }

        if mask.waves != 0 {
            let mut bits = mask.waves;
            while bits != 0 {
                let idx = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let wave = &self.waves[idx];
                let rx = px - wave.x;
                let ry = py - wave.y;
                let dist_sq = rx * rx + ry * ry;
                if dist_sq < wave.inner_sq || dist_sq > wave.outer_sq {
                    continue;
                }
                let abs_ratio = (dist_sq.sqrt() - wave.front).abs() * INV_RIPPLE_WAVELENGTH;
                let pos = abs_ratio * RIPPLE_LUT_SCALE;
                let i = pos as usize;
                if i < RIPPLE_LUT_LEN {
                    let frac = pos - i as f32;
                    let sample = self.ripple_lut[i] + (self.ripple_lut[i + 1] - self.ripple_lut[i]) * frac;
                    h += wave.strength * sample;
                }
            }
        }

        if mask.pulse
            && let Some(pulse) = self.pulse
        {
            let rx = px - pulse.x;
            let ry = py - pulse.y;
            let dist_sq = rx * rx + ry * ry;
            if dist_sq >= pulse.inner_sq && dist_sq <= pulse.outer_sq {
                let rel = (dist_sq.sqrt() - pulse.front) / pulse.half_width;
                if rel.abs() < 1.0 {
                    let crest = 0.5 * (1.0 + (rel * std::f32::consts::PI).cos());
                    h += pulse.strength * crest;
                }
            }
        }
        h
    }

    #[inline]
    fn tail_height(&self, px: f32, py: f32, mut segments: u16) -> f32 {
        let mut best = 0.0f32;
        let inv_seg_count = 1.0 / (TAIL_NODES - 1) as f32;
        while segments != 0 {
            let seg = &self.tail_segments[segments.trailing_zeros() as usize];
            segments &= segments - 1;
            if px < seg.min_x || px > seg.max_x {
                continue;
            }
            let t = (((px - seg.ax) * seg.bx + (py - seg.ay) * seg.by) * seg.inv_len_sq).clamp(0.0, 1.0);
            let ex = px - seg.ax - seg.bx * t;
            let ey = py - seg.ay - seg.by * t;
            let s = seg.s0 + t * inv_seg_count;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_startup_settles_with_two_simulated_seconds_and_full_presence() {
        for mode in [MotionMode::Paused, MotionMode::ReducedMotion] {
            let mut sim = Simulation::with_seed(7);
            let result = sim.update(640.0, 704.0, 0.0, mode);
            assert_eq!(result, UpdateResult::Visible { changed: true });
            assert!((sim.sim_time() - 2.0).abs() < 1e-6);
            assert_eq!(sim.ambient_time(), 0.0);
            assert_eq!(sim.swimmer_presence(), 1.0);

            let again = sim.update(640.0, 704.0, 5.0, mode);
            assert_eq!(again, UpdateResult::Visible { changed: false });
            assert!((sim.sim_time() - 2.0).abs() < 1e-6);
        }
    }

    #[test]
    fn late_reduced_motion_during_fade_in_settles_to_full_visibility() {
        let mut sim = Simulation::with_seed(9);
        sim.update(640.0, 704.0, 0.0, MotionMode::Playing);
        for frame in 1..=20 {
            sim.update(640.0, 704.0, frame as f64 * FIXED_STEP, MotionMode::Playing);
        }
        assert!(sim.swimmer_presence() < 0.3, "expected partial fade-in");
        let ambient_before = sim.ambient_time();

        let res = sim.update(640.0, 704.0, 0.65, MotionMode::ReducedMotion);
        assert_eq!(res, UpdateResult::Visible { changed: true });
        assert_eq!(sim.swimmer_presence(), 1.0);
        assert!(sim.sim_time() >= SETTLE_SECONDS - 1e-6);
        // Ambient layers stay frozen at the pose where reduced motion took effect.
        assert_eq!(sim.ambient_time(), ambient_before);

        // Subsequent reduced-motion frames stay frozen.
        let frozen_time = sim.sim_time();
        assert_eq!(
            sim.update(640.0, 704.0, 4.0, MotionMode::ReducedMotion),
            UpdateResult::Visible { changed: false }
        );
        assert_eq!(sim.sim_time(), frozen_time);
    }

    #[test]
    fn reduced_motion_after_fade_in_preserves_settled_pose_without_reset() {
        let mut sim = Simulation::with_seed(10);
        sim.update(640.0, 704.0, 0.0, MotionMode::Playing);
        for frame in 1..=180 {
            sim.update(640.0, 704.0, frame as f64 * FIXED_STEP, MotionMode::Playing);
        }
        assert_eq!(sim.swimmer_presence(), 1.0);
        let settled_time = sim.sim_time();
        let settled_pos = sim.swimmer_pos().unwrap();

        let res = sim.update(640.0, 704.0, 3.5, MotionMode::ReducedMotion);
        assert_eq!(res, UpdateResult::Visible { changed: false });
        assert_eq!(sim.sim_time(), settled_time);
        assert_eq!(sim.swimmer_pos().unwrap(), settled_pos);
    }

    #[test]
    fn explicit_pause_freezes_exact_fade_in_pose_and_resumes_without_jump() {
        let mut sim = Simulation::with_seed(11);
        sim.update(640.0, 704.0, 0.0, MotionMode::Playing);
        for frame in 1..=30 {
            sim.update(640.0, 704.0, frame as f64 * FIXED_STEP, MotionMode::Playing);
        }
        let paused_time = sim.sim_time();
        let paused_ambient = sim.ambient_time();
        let paused_presence = sim.swimmer_presence();
        let paused_pos = sim.swimmer_pos().unwrap();
        assert!(paused_presence < 0.5);

        sim.update(640.0, 704.0, 1.0, MotionMode::Paused);
        sim.update(640.0, 704.0, 20.0, MotionMode::Paused);
        assert_eq!(sim.sim_time(), paused_time);
        assert_eq!(sim.ambient_time(), paused_ambient);
        assert_eq!(sim.swimmer_presence(), paused_presence);
        assert_eq!(sim.swimmer_pos().unwrap(), paused_pos);

        sim.update(640.0, 704.0, 20.0, MotionMode::Playing);
        assert_eq!(sim.sim_time(), paused_time);
        sim.update(640.0, 704.0, 20.0 + FIXED_STEP, MotionMode::Playing);
        assert!((sim.sim_time() - (paused_time + FIXED_STEP)).abs() < 1e-6);
        assert!((sim.ambient_time() - (paused_ambient + FIXED_STEP)).abs() < 1e-6);
    }

    #[test]
    fn large_stalls_are_bounded_to_max_steps() {
        let mut sim = Simulation::with_seed(19);
        sim.update(640.0, 704.0, 0.0, MotionMode::Playing);
        sim.update(640.0, 704.0, 12.0, MotionMode::Playing);
        assert!(sim.sim_time() <= MAX_STEPS as f64 * FIXED_STEP + 1e-6);
        assert!(sim.sim_time() >= (MAX_STEPS - 1) as f64 * FIXED_STEP - 1e-6);
    }

    #[test]
    fn resize_scales_swimmer_and_version_label_within_narrow_panels() {
        let mut sim = Simulation::with_seed(23);
        sim.update(634.0, 704.0, 0.0, MotionMode::Paused);
        let wide_span = sim.swimmer_span().unwrap();
        let before = sim.swimmer_pos().unwrap();

        let res = sim.update(160.0, 220.0, 1.0, MotionMode::Paused);
        assert_eq!(res, UpdateResult::Visible { changed: true });
        let narrow_span = sim.swimmer_span().unwrap();
        let after = sim.swimmer_pos().unwrap();
        assert!(narrow_span < wide_span && narrow_span <= 160.0 * 0.65 + 1e-6);
        assert!((after.0 / 160.0 - before.0 / 634.0).abs() < 1e-6);
        assert!((after.1 / 220.0 - before.1 / 704.0).abs() < 1e-6);

        let label = sim.label_box();
        assert!(
            label[0] >= 0.0 && label[2] <= 160.0,
            "label overflowed narrow width: {label:?}"
        );
        assert!(
            label[1] >= 0.0 && label[3] <= 220.0,
            "label overflowed narrow height: {label:?}"
        );
    }

    #[test]
    fn row_masks_keep_every_tail_segment_that_can_lift_a_point() {
        let mut sim = Simulation::with_seed(31);
        let mut intervals = Vec::new();
        let mut lifted = 0;
        for frame in 0..120 {
            sim.update(640.0, 704.0, frame as f64 * FIXED_STEP, MotionMode::Playing);
            for segment in &sim.tail_segments {
                let (x, y) = (segment.ax + 0.5 * segment.bx, segment.ay + 0.5 * segment.by);
                let mask = sim.row_active_intervals(y, &mut intervals);
                let all = (1 << sim.tail_segments.len()) - 1;
                let expected = sim.tail_height(x, y, all);
                lifted += usize::from(expected > 0.0);
                assert_eq!(sim.tail_height(x, y, mask.tail_segments), expected);
            }
        }
        assert!(lifted > 0);
    }

    #[test]
    fn points_outside_active_intervals_match_pure_swell() {
        let mut sim = Simulation::with_seed(31);
        sim.update(640.0, 704.0, 0.0, MotionMode::Playing);
        // Advance past ripple expansion so hollow annular rings are exercised.
        for frame in 1..=260 {
            sim.update(640.0, 704.0, frame as f64 * FIXED_STEP, MotionMode::Playing);
        }
        let spacing = sim.spacing();
        let mut intervals = Vec::new();
        for n in 0..72 {
            let y = (n as f32 + 0.5) * spacing;
            let wave_mask = sim.row_active_intervals(y, &mut intervals);
            for i in 0..sim.swell().len() {
                let x = (i as f32 - 1.0) * CONTOUR_STEP;
                let active = intervals.iter().any(|&(a, b)| x >= a && x <= b);
                if !active {
                    let h = sim.height_at(x, y, 0.025, wave_mask);
                    assert!((h - 0.025).abs() < 1e-6, "non-swell height {h} at ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn missing_logo_keeps_water_swell_and_version_label_working() {
        let mut sim = Simulation::without_logo(37);
        let res = sim.update(640.0, 704.0, 0.0, MotionMode::Paused);
        assert_eq!(res, UpdateResult::Visible { changed: true });
        assert!(sim.swimmer_pos().is_none());
        let label = sim.label_box();
        assert!(label[2] > label[0] && label[3] > label[1]);
        assert!((sim.height_at(10.0, 10.0, 0.02, RowMask::default()) - 0.02).abs() < 1e-6);
    }

    #[test]
    fn ripple_lut_matches_exact_wave_formula() {
        let lut = &*RIPPLE_WAVE_LUT;
        for step in 0..=1000 {
            let ratio = -RIPPLE_REACH_RATIOS + (2.0 * RIPPLE_REACH_RATIOS) * (step as f32 / 1000.0);
            let exact = 0.16 * (-ratio * ratio * 1.5).exp() * (ratio * TAU_F32).cos();
            let pos = ratio.abs() * RIPPLE_LUT_SCALE;
            let i = (pos as usize).min(RIPPLE_LUT_LEN - 1);
            let frac = pos - i as f32;
            let approx = lut[i] + (lut[i + 1] - lut[i]) * frac;
            assert!(
                (exact - approx).abs() < 1e-4,
                "ratio={ratio}: exact={exact}, approx={approx}"
            );
        }
    }
}
