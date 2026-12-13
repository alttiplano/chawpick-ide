use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::mask::Outline;
use super::math::{Rng, angle_diff, damp};

// ----------------------------- MARK: Constants

pub const TAIL_NODES: usize = 14;
/// Wingspan as a share of the panel's shorter side, clamped in logical points.
const SPAN_SHARE: f64 = 0.52;
const SPAN_MIN: f64 = 220.0;
const SPAN_MAX: f64 = 420.0;
/// Whip length in body lengths from nose to tail root.
const TAIL_LENGTH: f64 = 1.2;
/// Seconds the ray takes to emerge when arriving.
const FADE_SECONDS: f64 = 1.6;
/// Fastest turn in radians per second: wide wings bank slowly.
const MAX_TURN: f64 = 0.6;
/// Cruising speed in wingspans per second.
const CRUISE: f64 = 0.16;

// ----------------------------- MARK: Swimmer

/// The ray's body swimming slow loops: wave-like wingbeats alternating with glides,
/// banking into turns and trailing a multi-joint whip tail.
#[derive(Clone, Debug)]
pub struct Swimmer {
    pub outline: Outline,
    /// Rises 0 -> 1 while the ray arrives.
    pub presence: f64,
    /// Pivot position in panel-local logical points, and nose heading in radians.
    pub x: f64,
    pub y: f64,
    pub heading: f64,
    /// Wingspan in logical points.
    pub span: f64,
    /// Wingbeat phase and intensity (1 flapping, 0 gliding).
    pub flap: f64,
    pub beat: f64,
    /// Wing swing amplitude in radians at the tip.
    pub amplitude: f64,
    /// Smoothed turn rate (rad/s) and bank roll.
    pub turn: f64,
    pub roll: f64,
    /// Per-visit roam phase offset.
    pub phase: f64,
    /// Tail joints `(x, y)` in logical points, and their swaying rendered positions.
    pub tail: [[f64; 2]; TAIL_NODES],
    pub whip: [[f64; 2]; TAIL_NODES],

    flapping: bool,
    next_switch: f64,
    fx: f64,
    fy: f64,
    unit_px: f64,
    roll_cos: f64,
    roll_sin: f64,
    depth: f64,
    root_x: f64,
    root_y: f64,
}

impl Swimmer {
    pub fn new(outline: Outline, width: f64, height: f64, time: f64, rng: &mut Rng) -> Self {
        let span = span_for(width, height);
        let mut swimmer = Self {
            outline,
            presence: 0.0,
            x: width * rng.range(0.4, 0.6),
            y: height * rng.range(0.45, 0.6),
            heading: -FRAC_PI_2 + rng.range(-0.5, 0.5),
            span,
            flap: rng.range(0.0, TAU),
            beat: 1.0,
            amplitude: 0.0,
            turn: 0.0,
            roll: 0.0,
            phase: rng.range(0.0, 100.0),
            tail: [[0.0; 2]; TAIL_NODES],
            whip: [[0.0; 2]; TAIL_NODES],
            flapping: true,
            next_switch: time + rng.range(4.0, 7.0),
            fx: 0.0,
            fy: -1.0,
            unit_px: 1.0,
            roll_cos: 1.0,
            roll_sin: 0.0,
            depth: 1.0,
            root_x: 0.0,
            root_y: 0.0,
        };
        swimmer.pose();
        swimmer.lay_tail();
        swimmer.sway_whip(time);
        swimmer
    }

    /// Logical points per logo unit.
    #[inline]
    pub fn unit(&self) -> f64 {
        self.span / (2.0 * self.outline.half_span)
    }

    /// Scales position and tail proportionally when the water panel resizes.
    pub fn resize(&mut self, previous_width: f64, previous_height: f64, width: f64, height: f64) {
        if previous_width < 1.0 || previous_height < 1.0 || self.span <= 0.0 {
            return;
        }
        let k = span_for(width, height) / self.span;
        let next_x = (self.x * width) / previous_width;
        let next_y = (self.y * height) / previous_height;
        for joint in &mut self.tail {
            joint[0] = next_x + (joint[0] - self.x) * k;
            joint[1] = next_y + (joint[1] - self.y) * k;
        }
        self.x = next_x;
        self.y = next_y;
        self.span *= k;
        self.pose();
    }

    pub fn step(&mut self, dt: f64, time: f64, width: f64, height: f64, rng: &mut Rng) {
        self.presence = (self.presence + dt / FADE_SECONDS).min(1.0);

        // Alternate slow wingbeat bouts with extended glides.
        if time > self.next_switch {
            self.flapping = !self.flapping;
            let duration = if self.flapping {
                rng.range(4.0, 7.0)
            } else {
                rng.range(3.0, 6.0)
            };
            self.next_switch = time + duration;
        }
        let target_beat = if self.flapping { 1.0 } else { 0.0 };
        self.beat += (target_beat - self.beat) * damp(0.9, dt);
        self.flap += dt * (TAU / 3.2) * (0.4 + 0.6 * self.beat);

        let turned = self.roam(dt, time, width, height);
        self.turn += (turned / dt - self.turn) * damp(3.0, dt);
        self.roll += (-(self.turn * 1.1).clamp(-0.32, 0.32) - self.roll) * damp(2.5, dt);
        self.pose();
        self.trail_tail();
    }

    /// Wing angle at its tip on logo row `y`: a traveling wave from leading edge back.
    #[inline]
    pub fn lift_at(&self, y: f64) -> f64 {
        let o = self.outline;
        self.amplitude * (self.flap - (1.1 * (y - o.nose)) / o.half_span).sin() + 0.05
    }

    /// Computes swaying whip joints from the trailed tail nodes.
    pub fn sway_whip(&mut self, time: f64) {
        let unit = self.unit_px;
        for n in 0..TAIL_NODES {
            let a = n.saturating_sub(1);
            let b = (n + 1).min(TAIL_NODES - 1);
            let dx = self.tail[b][0] - self.tail[a][0];
            let dy = self.tail[b][1] - self.tail[a][1];
            let hypot = dx.hypot(dy);
            let length = if hypot > 0.0 { hypot } else { 1.0 };
            let s = n as f64 / (TAIL_NODES - 1) as f64;
            let sway = (time * 1.7 - s * 5.0 + self.phase).sin() * s * unit * 2.2;
            self.whip[n][0] = self.tail[n][0] - (dy / length) * sway;
            self.whip[n][1] = self.tail[n][1] + (dx / length) * sway;
        }
    }

    /// Follows a slow figure inside the panel, keeping margin from edges for the wings.
    fn roam(&mut self, dt: f64, time: f64, width: f64, height: f64) -> f64 {
        let t = time + self.phase;
        let range_x = (width * 0.5 - self.span * 0.55).clamp(0.0, width * 0.2);
        let range_y = (height * 0.5 - self.span * 0.45).clamp(0.0, height * 0.26);
        let dx = width * 0.5 + range_x * (t * 0.13).sin() - self.x;
        let dy = height * 0.5 + range_y * (t * 0.087 + 1.3).sin() - self.y;
        let limit = MAX_TURN * dt;
        let error = angle_diff(self.heading, dy.atan2(dx));
        let turned = (error * 1.2 * dt).clamp(-limit, limit);
        self.heading += turned;

        let cruise = self.span * CRUISE * (0.75 + 0.35 * self.beat);
        let pace = ((dx.hypot(dy) * 0.8) / cruise).min(0.3 + 0.7 * error.cos().max(0.0));
        let speed = cruise * pace.clamp(0.3, 1.0);
        self.x += self.heading.cos() * speed * dt;
        self.y += self.heading.sin() * speed * dt;
        turned
    }

    fn pose(&mut self) {
        self.fx = self.heading.cos();
        self.fy = self.heading.sin();
        self.unit_px = self.unit();
        self.amplitude = 0.06 + 0.46 * self.beat;
        self.roll_cos = self.roll.cos();
        self.roll_sin = self.roll.sin();
        self.depth = self.span * 2.4;
    }

    fn segment(&self) -> f64 {
        let o = self.outline;
        (self.unit_px * TAIL_LENGTH * (o.tail_root - o.nose)) / (TAIL_NODES - 1) as f64
    }

    fn place_root(&mut self) {
        let o = self.outline;
        let unit = self.unit_px;
        let rise = 0.05 * o.half_span * unit;
        let lateral = -rise * self.roll_sin;
        let height = rise * self.roll_cos;
        let forward = (o.pivot - o.tail_root) * unit;
        let perspective = self.depth / (self.depth - height);
        self.root_x = self.x + (forward * self.fx + lateral * -self.fy) * perspective;
        self.root_y = self.y + (forward * self.fy + lateral * self.fx) * perspective;
    }

    fn lay_tail(&mut self) {
        self.place_root();
        let segment = self.segment();
        for n in 0..TAIL_NODES {
            self.tail[n][0] = self.root_x - self.fx * segment * n as f64;
            self.tail[n][1] = self.root_y - self.fy * segment * n as f64;
        }
    }

    fn trail_tail(&mut self) {
        self.place_root();
        self.tail[0] = [self.root_x, self.root_y];
        let segment = self.segment();
        let mut previous_angle = self.heading + PI;
        for n in 1..TAIL_NODES {
            let x = self.tail[n - 1][0];
            let y = self.tail[n - 1][1];
            let desired = (self.tail[n][1] - y).atan2(self.tail[n][0] - x);
            let angle = previous_angle + angle_diff(previous_angle, desired).clamp(-0.22, 0.22);
            self.tail[n][0] = x + angle.cos() * segment;
            self.tail[n][1] = y + angle.sin() * segment;
            previous_angle = angle;
        }
    }
}

fn span_for(width: f64, height: f64) -> f64 {
    (width.min(height) * SPAN_SHARE).clamp(SPAN_MIN, SPAN_MAX)
}
