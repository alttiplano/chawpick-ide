use crate::Reading;
use sysinfo::Gpus;

#[derive(Default)]
pub(super) struct Gpu(Option<Gpus>);

impl Gpu {
    pub(super) fn read(&mut self) -> Option<Reading> {
        if self.0.is_none() {
            self.0 = Gpus::new().ok();
        }
        let gpus = self.0.as_mut()?;
        gpus.refresh(true);
        // Report the busiest adapter on systems with both integrated and discrete graphics.
        gpus.iter()
            .filter_map(|gpu| gpu.usage())
            .filter(|v| (0.0..=100.0).contains(v))
            .reduce(f32::max)
            .map(Reading::Percent)
    }
}
