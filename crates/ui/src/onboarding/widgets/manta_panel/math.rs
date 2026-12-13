use std::collections::hash_map::RandomState;
use std::f64::consts::{PI, TAU};
use std::hash::BuildHasher;
use std::time::SystemTime;

// ----------------------------- MARK: Numeric helpers

/// Share of the way to a target covered in `dt` seconds at rate `k`, independent of frame rate.
#[inline]
pub fn damp(k: f64, dt: f64) -> f64 {
    1.0 - (-k * dt).exp()
}

#[inline]
pub fn smoothstep(low: f64, high: f64, value: f64) -> f64 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Signed shortest turn from angle `a` to angle `b`, in radians.
#[inline]
pub fn angle_diff(a: f64, b: f64) -> f64 {
    let mut delta = (b - a) % TAU;
    if delta > PI {
        delta -= TAU;
    } else if delta < -PI {
        delta += TAU;
    }
    delta
}

/// Evaluates CSS `ease-in-out` (`cubic-bezier(0.42, 0, 0.58, 1)`) for `x` in `[0, 1]`.
pub fn ease_in_out(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    // Solve B_x(t) = x with Newton-Raphson; B_x is strictly monotonic on [0, 1].
    let mut t = x;
    for _ in 0..5 {
        let u = 1.0 - t;
        let bx = 3.0 * u * u * t * 0.42 + 3.0 * u * t * t * 0.58 + t * t * t;
        let dx = 3.0 * u * u * 0.42 + 6.0 * u * t * (0.58 - 0.42) + 3.0 * t * t * (1.0 - 0.58);
        if dx.abs() < 1e-6 {
            break;
        }
        t = (t - (bx - x) / dx).clamp(0.0, 1.0);
    }
    let u = 1.0 - t;
    3.0 * u * t * t + t * t * t
}

// ----------------------------- MARK: Deterministic PRNG

/// Small SplitMix64 generator so runtime visits vary while tests stay repeatable.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn from_entropy() -> Self {
        let seed = RandomState::new().hash_one(SystemTime::now());
        Self::new(seed)
    }

    pub fn new(seed: u64) -> Self {
        // Avoid the degenerate zero state.
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform value in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        // 53 bits of precision match IEEE-754 f64 significand.
        (self.next_u64() >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
    }

    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        low + self.unit() * (high - low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_diff_takes_the_shortest_turn() {
        assert!((angle_diff(0.0, PI / 2.0) - PI / 2.0).abs() < 1e-12);
        assert!((angle_diff(PI - 0.1, -PI + 0.1) - 0.2).abs() < 1e-12);
        assert!((angle_diff(-PI + 0.1, PI - 0.1) + 0.2).abs() < 1e-12);
    }

    #[test]
    fn ease_in_out_is_symmetric_and_bounded() {
        assert_eq!(ease_in_out(0.0), 0.0);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(ease_in_out(1.0), 1.0);
        assert!((ease_in_out(0.25) + ease_in_out(0.75) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn seeded_rng_is_repeatable() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..32 {
            let va = a.range(-1.0, 5.0);
            let vb = b.range(-1.0, 5.0);
            assert_eq!(va, vb);
            assert!((-1.0..5.0).contains(&va));
        }
    }
}
