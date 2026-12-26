use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadarMetric {
    Cpu,
    Ram,
    AppMemory,
    Gpu,
    CpuTemperature,
    Disk,
    Network,
    Battery,
}

impl RadarMetric {
    pub const ALL: [Self; 8] = [
        Self::Cpu,
        Self::Ram,
        Self::AppMemory,
        Self::Gpu,
        Self::CpuTemperature,
        Self::Disk,
        Self::Network,
        Self::Battery,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RadarInterval {
    #[serde(rename = "1s")]
    OneSecond = 1,
    #[default]
    #[serde(rename = "2s")]
    TwoSeconds = 2,
    #[serde(rename = "5s")]
    FiveSeconds = 5,
}

impl RadarInterval {
    pub const ALL: [Self; 3] = [Self::OneSecond, Self::TwoSeconds, Self::FiveSeconds];
    pub fn seconds(self) -> u64 {
        self as u64
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RadarPreferences {
    pub pinned: BTreeSet<RadarMetric>,
    pub charts: bool,
    pub interval: RadarInterval,
}

impl Default for RadarPreferences {
    fn default() -> Self {
        Self {
            pinned: BTreeSet::from([RadarMetric::Cpu, RadarMetric::Ram]),
            charts: true,
            interval: RadarInterval::default(),
        }
    }
}
