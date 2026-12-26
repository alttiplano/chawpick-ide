mod battery;
mod cpu;
mod gpu;
mod memory;
mod network;
mod storage;
mod temperature;

use crate::{Metric, history::Readings, monitor::Demand};
use std::time::Instant;
use sysinfo::System;

#[derive(Default)]
pub(super) struct Sensors {
    system: Option<System>,
    cpu: cpu::Cpu,
    network: network::Network,
    gpu: gpu::Gpu,
    temperature: temperature::Temperature,
    battery: battery::Battery,
}

impl Sensors {
    pub(super) fn first_network_at(&self) -> Option<Instant> {
        self.network.first_rate_at()
    }

    pub(super) fn read_network(&mut self) -> Option<Readings> {
        self.network.read().map(Readings::FirstNetwork)
    }

    // A baseline for a rate is not yet a measurement of that rate.
    pub(super) fn measured(&self, demand: Demand) -> [bool; Metric::ALL.len()] {
        Metric::ALL.map(|metric| {
            demand.wants(metric)
                && match metric {
                    Metric::Cpu => !self.cpu.warming_up,
                    Metric::Network => self.first_network_at().is_none(),
                    _ => true,
                }
        })
    }

    pub(super) fn read(&mut self, demand: Demand) -> Readings {
        // Start the rate window before probing potentially slow hardware.
        let network = if demand.wants(Metric::Network) {
            self.network.read()
        } else {
            self.network = network::Network::default();
            None
        };
        if !demand.wants(Metric::Gpu) {
            self.gpu = gpu::Gpu::default();
        }
        if !demand.wants(Metric::Cpu) {
            self.cpu = cpu::Cpu::default();
        }
        if !demand.wants(Metric::CpuTemperature) {
            self.temperature = temperature::Temperature::default();
        }
        if !demand.wants(Metric::Battery) {
            self.battery = battery::Battery::default();
        }
        let needs_system = [Metric::Cpu, Metric::Ram, Metric::AppMemory]
            .into_iter()
            .any(|m| demand.wants(m));
        if !needs_system {
            self.system = None;
        } else if self.system.is_none() {
            self.system = System::new().ok();
        }
        Metric::ALL
            .into_iter()
            .filter(|&m| demand.wants(m))
            .filter_map(|metric| {
                let value = match metric {
                    Metric::Cpu => self.cpu.read(self.system.as_mut()?),
                    Metric::Ram => memory::ram(self.system.as_mut()?),
                    Metric::AppMemory => memory::app(self.system.as_mut()?),
                    Metric::Gpu => self.gpu.read(),
                    Metric::CpuTemperature => self.temperature.read(),
                    Metric::Disk => storage::read(),
                    Metric::Network => network,
                    Metric::Battery => self.battery.read(),
                }?;
                Some((metric, value))
            })
            .collect()
    }
}
