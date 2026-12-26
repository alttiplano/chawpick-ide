mod history;
mod monitor;
mod platform;
mod sensors;

pub use app_preferences::RadarMetric as Metric;
pub use history::History;
pub use monitor::Monitor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    Percent(f32),
    Bytes(u64),
    Celsius(f32),
    /// Bytes per second since the previous sample.
    Network {
        down: f64,
        up: f64,
    },
}

impl Reading {
    fn magnitude(self) -> f64 {
        match self {
            Self::Percent(n) | Self::Celsius(n) => f64::from(n),
            Self::Bytes(n) => n as f64,
            Self::Network { down, up } => down + up,
        }
    }
}
