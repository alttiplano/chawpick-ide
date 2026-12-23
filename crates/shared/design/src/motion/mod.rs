/// System reduced-motion status reported asynchronously at startup and on live OS changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionPreference {
    /// Startup query is still in flight. Hold a settled static frame until it resolves.
    Pending,
    Normal,
    Reduced,
}

/// Ease a normalized animation progress value towards its endpoint.
pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

#[cfg(test)]
#[test]
fn cubic_easing_settles_at_the_target() {
    assert_eq!(ease_out_cubic(0.0), 0.0);
    assert_eq!(ease_out_cubic(0.5), 0.875);
    assert_eq!(ease_out_cubic(1.0), 1.0);
}
