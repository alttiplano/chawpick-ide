use crate::{Metric, Reading};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);

pub(super) enum Readings {
    Snapshot([Option<Reading>; Metric::ALL.len()]),
    FirstNetwork(Reading),
}

impl FromIterator<(Metric, Reading)> for Readings {
    fn from_iter<T: IntoIterator<Item = (Metric, Reading)>>(readings: T) -> Self {
        let mut values = [None; Metric::ALL.len()];
        for (metric, reading) in readings {
            values[metric as usize] = Some(reading);
        }
        Self::Snapshot(values)
    }
}

#[derive(Default)]
pub struct History {
    samples: VecDeque<(Instant, Readings)>,
}

impl History {
    pub fn record(&mut self, at: Instant, readings: impl IntoIterator<Item = (Metric, Reading)>) {
        self.push(at, readings.into_iter().collect());
    }

    pub(super) fn push(&mut self, at: Instant, readings: Readings) {
        while self
            .samples
            .front()
            .is_some_and(|(time, _)| at.duration_since(*time) > WINDOW)
        {
            self.samples.pop_front();
        }
        self.samples.push_back((at, readings));
    }

    // An early network rate is neither a new point nor a gap for the other charts.
    fn samples_for(&self, metric: Metric) -> impl Iterator<Item = (Instant, Option<Reading>)> + '_ {
        self.samples
            .iter()
            .rev()
            .filter_map(move |(at, readings)| match readings {
                Readings::Snapshot(values) => Some((*at, values[metric as usize])),
                Readings::FirstNetwork(rate) if metric == Metric::Network => Some((*at, Some(*rate))),
                Readings::FirstNetwork(_) => None,
            })
    }

    pub fn latest(&self, metric: Metric) -> Option<Reading> {
        self.samples_for(metric).next()?.1
    }

    /// Contiguous samples newest first, with their age relative to the newest reading.
    pub fn series(&self, metric: Metric) -> impl Iterator<Item = (Duration, f64)> + '_ {
        let mut newest = None;
        self.samples_for(metric).map_while(move |(at, value)| {
            let reading = value?;
            Some((newest.get_or_insert(at).duration_since(at), reading.magnitude()))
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

#[test]
fn first_network_rate_keeps_other_series_intact_and_uses_its_own_time() {
    let start = Instant::now();
    let mut history = History::default();
    let ram = (Metric::Ram, Reading::Percent(42.));
    let rate = Reading::Network { down: 40., up: 10. };
    history.record(start, [ram]);
    history.record(start + Duration::from_secs(2), [ram]);
    let before = history.series(Metric::Ram).collect::<Vec<_>>();
    history.push(start + Duration::from_millis(2250), Readings::FirstNetwork(rate));
    assert_eq!(history.latest(Metric::Network), Some(rate));
    assert_eq!(history.latest(Metric::Ram), Some(ram.1));
    assert_eq!(history.series(Metric::Ram).collect::<Vec<_>>(), before);
    history.record(start + Duration::from_secs(4), [ram, (Metric::Network, rate)]);
    assert_eq!(history.series(Metric::Ram).count(), 3);
    assert_eq!(
        history.series(Metric::Network).collect::<Vec<_>>(),
        [(Duration::ZERO, 50.), (Duration::from_millis(1750), 50.)]
    );
    history.record(start + Duration::from_secs(6), [ram]);
    assert_eq!(history.latest(Metric::Network), None);
    assert_eq!(history.series(Metric::Network).count(), 0);
}
