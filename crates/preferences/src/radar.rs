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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RadarPreferences {
    pub pinned: BTreeSet<RadarMetric>,
    pub charts: bool,
}

impl Default for RadarPreferences {
    fn default() -> Self {
        Self {
            pinned: BTreeSet::from([RadarMetric::Cpu, RadarMetric::Ram]),
            charts: true,
        }
    }
}
