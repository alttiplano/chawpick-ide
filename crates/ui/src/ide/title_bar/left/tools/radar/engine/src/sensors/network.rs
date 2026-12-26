use crate::Reading;
use std::time::Instant;
use sysinfo::Networks;

#[derive(Default)]
pub(super) struct Network {
    interfaces: Option<Networks>,
    previous: Option<Instant>,
    last: Option<Reading>,
}

impl Network {
    pub(super) fn read(&mut self) -> Option<Reading> {
        if self.previous.is_some_and(|time| time.elapsed().as_millis() < 200) {
            return self.last;
        }
        if self.interfaces.is_none() {
            self.interfaces = Networks::new().ok();
        }
        let interfaces = self.interfaces.as_mut()?;
        interfaces.refresh(true);
        let now = Instant::now();
        let seconds = now.duration_since(self.previous.replace(now)?).as_secs_f64();
        let mut down = 0.;
        let mut up = 0.;
        for (name, data) in interfaces.iter() {
            let name = name.to_string_lossy();
            if matches!(name.as_ref(), "lo" | "lo0") || name.starts_with("Loopback") {
                continue;
            }
            down += data.received() as f64 / seconds;
            up += data.transmitted() as f64 / seconds;
        }
        self.last = (!interfaces.is_empty()).then_some(Reading::Network { down, up });
        self.last
    }
}
