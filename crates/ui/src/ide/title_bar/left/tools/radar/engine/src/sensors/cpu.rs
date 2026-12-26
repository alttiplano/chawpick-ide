use crate::Reading;
use std::time::Instant;
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, System};

#[derive(Default)]
pub(super) struct Cpu {
    previous: Option<Instant>,
    last: Option<Reading>,
    pub(super) warming_up: bool,
}

impl Cpu {
    pub(super) fn read(&mut self, system: &mut System) -> Option<Reading> {
        if self
            .previous
            .is_some_and(|time| time.elapsed() < MINIMUM_CPU_UPDATE_INTERVAL)
        {
            return self.last;
        }
        system.refresh_cpu_usage();
        self.warming_up = self.previous.replace(Instant::now()).is_none();
        if self.warming_up {
            return None;
        }
        let usage = system.global_cpu_usage();
        self.last = (!system.cpus().is_empty() && usage.is_finite()).then(|| Reading::Percent(usage.clamp(0., 100.)));
        self.last
    }
}
