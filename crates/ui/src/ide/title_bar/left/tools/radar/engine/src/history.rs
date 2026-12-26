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
    unavailable: [bool; Metric::ALL.len()],
}

impl History {
    /// Record a complete scan. Missing metrics were measured but unavailable.
    pub fn record(&mut self, at: Instant, readings: impl IntoIterator<Item = (Metric, Reading)>) {
        self.push(at, readings.into_iter().collect(), [true; Metric::ALL.len()]);
    }

    /// Unrequested sensors retain their last known availability, never their previous value.
    pub fn is_unavailable(&self, metric: Metric) -> bool {
        self.unavailable[metric as usize]
    }

    pub(super) fn clear_samples(&mut self) {
        self.samples = VecDeque::new();
    }

    pub(super) fn push(&mut self, at: Instant, readings: Readings, measured: [bool; Metric::ALL.len()]) {
        match &readings {
            Readings::Snapshot(values) => {
                for (i, checked) in measured.into_iter().enumerate() {
                    if checked {
                        self.unavailable[i] = values[i].is_none();
                    }
                }
            }
            Readings::FirstNetwork(_) => self.unavailable[Metric::Network as usize] = false,
        }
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
    history.push(
        start + Duration::from_millis(2250),
        Readings::FirstNetwork(rate),
        [false; Metric::ALL.len()],
    );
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

#[test]
fn partial_scans_remember_missing_hardware_without_reusing_old_values() {
    let mut history = History::default();
    let now = Instant::now();
    let pins = Metric::ALL.map(|m| matches!(m, Metric::Cpu | Metric::Ram));
    let ram = (Metric::Ram, Reading::Percent(40.));
    history.push(now, [ram].into_iter().collect(), pins);
    assert!(history.is_unavailable(Metric::Cpu));
    assert!(!history.is_unavailable(Metric::Battery));
    let battery = (Metric::Battery, Reading::Percent(80.));
    let measured = Metric::ALL.map(|m| !matches!(m, Metric::Cpu | Metric::Network));
    history.push(now, [ram, battery].into_iter().collect(), measured);
    assert!(!history.is_unavailable(Metric::Network));
    assert!(history.is_unavailable(Metric::Gpu));
    history.push(now, [ram].into_iter().collect(), pins);
    assert_eq!(history.latest(Metric::Battery), None);
    assert!(!history.is_unavailable(Metric::Battery));
    assert!(history.is_unavailable(Metric::Gpu));
    history.clear_samples();
    assert_eq!(history.latest(Metric::Ram), None);
    assert!(history.is_unavailable(Metric::Gpu));
    history.record(now, [(Metric::Gpu, Reading::Percent(12.))]);
    assert!(!history.is_unavailable(Metric::Gpu));
}
