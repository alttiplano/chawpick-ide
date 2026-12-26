use crate::{History, Metric, Reading, sensors::Sensors};
use app_preferences::RadarPreferences;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Demand {
    metrics: [bool; Metric::ALL.len()],
    interval: Duration,
}

impl Demand {
    fn new(open: bool, preferences: &RadarPreferences) -> Self {
        Self {
            metrics: Metric::ALL.map(|metric| open || preferences.pinned.contains(&metric)),
            interval: Duration::from_secs(preferences.interval.seconds()),
        }
    }

    pub(super) fn wants(self, metric: Metric) -> bool {
        self.metrics[metric as usize]
    }
}

struct Sample {
    demand: Demand,
    at: Instant,
    readings: Vec<(Metric, Reading)>,
}

struct Worker {
    demand: Demand,
    requests: Sender<Demand>,
    samples: Receiver<Sample>,
}

#[derive(Default)]
pub struct Monitor {
    worker: Option<Worker>,
    history: History,
    failed: Option<Demand>,
}

impl Monitor {
    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn failed(&self) -> bool {
        self.failed.is_some()
    }

    /// Disconnecting both channels wakes a waiting worker and discards any late result.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// Start or retarget a single worker. Only the wake callback passed at startup is retained.
    /// Call on each visible frame to drain samples without blocking the UI.
    pub fn watch(&mut self, open: bool, preferences: &RadarPreferences, wake: impl Fn() + Send + 'static) {
        if !open && preferences.pinned.is_empty() {
            self.stop();
            return;
        }
        let demand = Demand::new(open, preferences);
        if self.failed == Some(demand) {
            return;
        }
        self.failed = None;
        if let Some(worker) = &mut self.worker {
            if worker.demand != demand {
                worker.demand = demand;
                let _ = worker.requests.send(demand);
            }
            loop {
                match worker.samples.try_recv() {
                    Ok(sample) if sample.demand == demand => self.history.record(sample.at, sample.readings),
                    Ok(_) => continue,
                    Err(mpsc::TryRecvError::Empty) => return,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
            self.stop();
            self.failed = Some(demand);
        } else {
            self.worker = Worker::start(demand, wake);
            if self.worker.is_none() {
                self.failed = Some(demand);
            }
        }
    }
}

impl Worker {
    fn start(mut demand: Demand, wake: impl Fn() + Send + 'static) -> Option<Self> {
        let (requests, changes) = mpsc::channel();
        let (send, samples) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("radar".into())
            .spawn(move || {
                let mut sensors = Sensors::default();
                loop {
                    let readings = sensors.read(demand);
                    let sample = Sample {
                        demand,
                        at: Instant::now(),
                        readings,
                    };
                    if send.send(sample).is_err() {
                        break;
                    }
                    wake();
                    match changes.recv_timeout(demand.interval) {
                        Ok(next) => demand = changes.try_iter().last().unwrap_or(next),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .ok()?;
        Some(Self {
            demand,
            requests,
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_preferences::RadarInterval;

    fn preferences(pins: &[Metric]) -> RadarPreferences {
        RadarPreferences {
            pinned: pins.iter().copied().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn pins_only_when_closed_and_no_worker_without_consumers() {
        let mut monitor = Monitor::default();
        monitor.watch(false, &preferences(&[]), || panic!());
        assert!(monitor.worker.is_none());
        let prefs = preferences(&[Metric::Ram]);
        assert!(Demand::new(true, &prefs).wants(Metric::Battery));
        assert!(!Demand::new(false, &prefs).wants(Metric::Battery));
        assert!(Demand::new(false, &prefs).wants(Metric::Ram));
    }

    #[test]
    fn changing_demand_ignores_late_samples_and_disconnects_on_stop() {
        let (requests, changes) = mpsc::channel();
        let (send, samples) = mpsc::channel();
        let prefs = preferences(&[Metric::Ram]);
        let demand = Demand::new(true, &prefs);
        let mut monitor = Monitor {
            worker: Some(Worker {
                demand,
                requests,
                samples,
            }),
            ..Default::default()
        };
        send.send(Sample {
            demand,
            at: Instant::now(),
            readings: vec![(Metric::Gpu, Reading::Percent(35.))],
        })
        .unwrap();
        monitor.watch(false, &prefs, || panic!());
        assert!(monitor.history().latest(Metric::Gpu).is_none());
        let requested = changes.try_recv().unwrap();
        assert_eq!(requested, Demand::new(false, &prefs));
        let sample = || Sample {
            demand: requested,
            at: Instant::now(),
            readings: vec![(Metric::Ram, Reading::Percent(62.))],
        };
        send.send(sample()).unwrap();
        monitor.watch(false, &prefs, || panic!());
        assert_eq!(monitor.history().latest(Metric::Ram), Some(Reading::Percent(62.)));
        assert!(changes.try_recv().is_err());
        let mut updated = prefs;
        for interval in RadarInterval::ALL {
            updated.interval = interval;
            monitor.watch(false, &updated, || panic!());
            let request = changes.try_recv().unwrap();
            assert_eq!(request.interval, Duration::from_secs(interval.seconds()));
            assert!(request.wants(Metric::Ram));
            assert_eq!(monitor.history().latest(Metric::Ram), Some(Reading::Percent(62.)));
        }
        monitor.stop();
        assert!(send.send(sample()).is_err());
        assert!(monitor.history().latest(Metric::Ram).is_none());
    }

    #[test]
    fn worker_wakes_the_caller_and_stops_after_last_pin() {
        let mut monitor = Monitor::default();
        let (tx, rx) = mpsc::channel();
        let prefs = preferences(&[Metric::Ram]);
        monitor.watch(false, &prefs, move || {
            let _ = tx.send(());
        });
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        monitor.watch(false, &prefs, || panic!());
        assert_eq!(monitor.history().latest(Metric::AppMemory), None);
        monitor.watch(false, &preferences(&[]), || panic!());
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        assert!(monitor.history().latest(Metric::Ram).is_none());
    }
}
