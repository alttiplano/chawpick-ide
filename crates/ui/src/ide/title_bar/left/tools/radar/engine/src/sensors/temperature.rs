use crate::Reading;
use sysinfo::Components;

#[derive(Default)]
pub(super) struct Temperature(Option<Components>);

fn is_cpu(label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    [
        "cpu",
        "coretemp",
        "k10temp",
        "zenpower",
        "package id",
        "p-core",
        "e-core",
    ]
    .iter()
    .any(|sensor| label.contains(sensor))
}

impl Temperature {
    pub(super) fn read(&mut self) -> Option<Reading> {
        if self.0.is_none() {
            self.0 = Components::new().ok();
        }
        let components = self.0.as_mut()?;
        components.refresh(true);
        components
            .iter()
            .filter(|c| is_cpu(c.label()))
            .filter_map(|c| c.temperature())
            .filter(|n| n.is_finite() && *n > 0.)
            .reduce(f32::max)
            .map(Reading::Celsius)
    }
}

#[test]
fn excludes_unrelated_thermal_zones() {
    assert!(is_cpu("k10temp Tctl"));
    assert!(is_cpu("coretemp Package id 0"));
    assert!(!is_cpu("nvme Composite"));
    assert!(!is_cpu("amdgpu junction"));
}
