use crate::Reading;
use starship_battery::Manager;
use starship_battery::units::ratio::percent;

#[derive(Default)]
pub(super) struct Battery(Option<Manager>);

impl Battery {
    pub(super) fn read(&mut self) -> Option<Reading> {
        if self.0.is_none() {
            self.0 = Manager::new().ok();
        }
        let batteries = self.0.as_ref()?.batteries().ok()?;
        let mut energy = 0.;
        let mut capacity = 0.;
        let mut charge = None;
        for battery in batteries.flatten() {
            let level = battery.state_of_charge().get::<percent>();
            if level.is_finite() {
                charge = Some(level);
                let full = battery.energy_full().value;
                if full.is_finite() && full > 0. {
                    energy += level * full;
                    capacity += full;
                }
            }
        }
        let level = if capacity > 0. { energy / capacity } else { charge? };
        Some(Reading::Percent(level.clamp(0., 100.)))
    }
}
