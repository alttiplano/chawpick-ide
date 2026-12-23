use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::assets::Outline;
use super::math::{Rng, angle_diff, damp};

// ----------------------------- MARK: Constants

pub(super) const TAIL_NODES: usize = 14;
const SPAN_SHARE: f64 = 0.52;
const SPAN_MIN: f64 = 220.0;
const SPAN_MAX: f64 = 420.0;
// Cap the minimum wingspan in compact rectangles so the wings stay framed inside the water.
const NARROW_SPAN_SHARE: f64 = 0.65;
const ABSOLUTE_SPAN_MIN: f64 = 72.0;

// Whip length in nose-to-tail-root body lengths.
const TAIL_LENGTH: f64 = 1.2;
const FADE_SECONDS: f64 = 1.6;
// Fastest turn in rad/s and cruising speed in wingspans/s.
const MAX_TURN: f64 = 0.6;
const CRUISE: f64 = 0.16;

// ----------------------------- MARK: Swimmer

/// Manta body state: slow figure roaming, alternating wingbeats and glides, banking and trailing whip.
#[derive(Clone, Debug)]
pub(super) struct Swimmer {
    pub outline: Outline,
    pub presence: f64,
    pub x: f64,
    pub y: f64,
    pub heading: f64,
    pub span: f64,
    pub flap: f64,
    pub beat: f64,
    pub amplitude: f64,
    pub turn: f64,
    pub roll: f64,
    pub phase: f64,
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
    pub(super) fn new(outline: Outline, width: f64, height: f64, time: f64, rng: &mut Rng) -> Self {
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
    pub(super) fn unit(&self) -> f64 {
        self.span / (2.0 * self.outline.half_span)
    }

    /// Scales position and tail proportionally across panel resizes without sudden jumps.
    pub(super) fn resize(&mut self, previous_width: f64, previous_height: f64, width: f64, height: f64) {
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

    /// Shifts the swimmer rightward without teleporting when the split panel expands left into the full frame.
    pub(super) fn shift_origin_left(&mut self, shift_x: f64, previous_height: f64, height: f64) {
        let sy = if previous_height >= 1.0 {
            height / previous_height
        } else {
            1.0
        };
        self.x += shift_x;
        self.y *= sy;
        for joint in &mut self.tail {
            joint[0] += shift_x;
            joint[1] *= sy;
        }
        for joint in &mut self.whip {
            joint[0] += shift_x;
            joint[1] *= sy;
        }
        self.pose();
    }

    pub(super) fn step(&mut self, dt: f64, time: f64, width: f64, height: f64, rng: &mut Rng) {
        self.presence = (self.presence + dt / FADE_SECONDS).min(1.0);
        let target_span = span_for(width, height);
        if (self.span - target_span).abs() > 0.01 {
            self.span += (target_span - self.span) * damp(2.2, dt);
        } else {
            self.span = target_span;
        }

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

    pub(super) fn sway_whip(&mut self, time: f64) {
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

    fn roam(&mut self, dt: f64, time: f64, width: f64, height: f64) -> f64 {
        let t = time + self.phase;
        let (range_x, range_y) = roam_bounds(width, height, self.span);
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

/// Effective wingspan in logical points: matches normal desktop proportions while scaling down in narrow water.
pub(super) fn span_for(width: f64, height: f64) -> f64 {
    let min_side = width.min(height).max(0.0);
    let floor = (min_side * NARROW_SPAN_SHARE).clamp(ABSOLUTE_SPAN_MIN.min(min_side), SPAN_MIN);
    (min_side * SPAN_SHARE).clamp(floor, SPAN_MAX)
}

fn roam_bounds(width: f64, height: f64, span: f64) -> (f64, f64) {
    let range_x = (width * 0.5 - span * 0.55).clamp(0.0, width * 0.2);
    let range_y = (height * 0.5 - span * 0.45).clamp(0.0, height * 0.26);
    (range_x, range_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_desktop_sizes_preserve_original_wingspan_and_max_cap() {
        // 1200×760 water panel (576×704) and 900×600 (426×544) stay at 52% of min side.
        assert!((span_for(576.0, 704.0) - 576.0 * 0.52).abs() < 1e-6);
        assert!((span_for(426.0, 544.0) - 426.0 * 0.52).abs() < 1e-6);
        // Very large monitors respect SPAN_MAX = 420.
        assert_eq!(span_for(1600.0, 1200.0), SPAN_MAX);
    }

    #[test]
    fn narrow_and_zoomed_panels_scale_wingspan_continuously_without_overflow() {
        // 640×400 at 100%, 125%, 150% zoom and minimum visible 160 pt water panel.
        for (w, h) in [
            (296.0, 344.0),
            (232.0, 264.0),
            (189.0, 211.0),
            (160.0, 240.0),
            (320.0, 160.0),
        ] {
            let span = span_for(w, h);
            let min_side = w.min(h);
            assert!(span <= min_side * NARROW_SPAN_SHARE + 1e-6, "{w}×{h}: span={span}");
            assert!(span >= ABSOLUTE_SPAN_MIN, "{w}×{h}: span={span}");
            let (rx, ry) = roam_bounds(w, h, span);
            assert!(rx > 0.0 && ry > 0.0, "{w}×{h}: span={span}, roam=({rx}, {ry})");
            assert!(rx + span * 0.5 <= w * 0.5, "{w}×{h}: horizontal wings fit");
        }

        // Continuity check: resizing 1 pt at a time never causes a sudden jump.
        let mut prev = span_for(120.0, 240.0);
        for w in 121..=900 {
            let next = span_for(w as f64, 700.0);
            assert!(next >= prev && next - prev <= 1.0, "jump at w={w}: {prev} -> {next}");
            prev = next;
        }
    }
}
