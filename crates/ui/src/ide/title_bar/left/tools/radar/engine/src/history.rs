use crate::{Metric, Reading};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct History {
    samples: VecDeque<(Instant, [Option<Reading>; Metric::ALL.len()])>,
}

impl History {
    pub fn record(&mut self, at: Instant, readings: impl IntoIterator<Item = (Metric, Reading)>) {
        while self
            .samples
            .front()
            .is_some_and(|(time, _)| at.duration_since(*time) > WINDOW)
        {
            self.samples.pop_front();
        }
        let mut values = [None; Metric::ALL.len()];
        for (metric, reading) in readings {
            values[metric as usize] = Some(reading);
        }
        self.samples.push_back((at, values));
    }

    pub fn latest(&self, metric: Metric) -> Option<Reading> {
        self.samples.back()?.1[metric as usize]
    }

    /// Contiguous samples newest first, with their age relative to the newest reading.
    pub fn series(&self, metric: Metric) -> impl Iterator<Item = (Duration, f64)> + '_ {
        self.samples.iter().rev().map_while(move |(time, values)| {
            let reading = values[metric as usize]?;
            Some((self.samples.back()?.0.duration_since(*time), reading.magnitude()))
        })
    }
}

#[test]
fn history_expires_and_does_not_connect_missing_data() {
    let mut history = History::default();
    let now = Instant::now();
    let point = [(Metric::Cpu, Reading::Percent(42.))];
    for second in [0, 2, 62] {
        history.record(now + Duration::from_secs(second), point);
    }
    assert_eq!(history.series(Metric::Cpu).count(), 2);
    history.record(now + Duration::from_secs(64), []);
    assert_eq!(history.latest(Metric::Cpu), None);
    history.record(now + Duration::from_secs(66), point);
    assert_eq!(history.series(Metric::Cpu).count(), 1);
}
