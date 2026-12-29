mod review;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use app_account::{SyncClient, SyncError};
use app_preferences::{Controls, ControlsFile, ControlsReview, SaveState};
use eframe::egui;

use super::SyncProgress;
use crate::App;

const QUIET: Duration = Duration::from_secs(5);
const RETRIES: [u64; 4] = [10, 30, 120, 300];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Alert {
    Pending,
    Disk,
    Network,
    Service,
    Conflict,
    Invalid,
}

#[derive(Default)]
pub(in crate::app) struct ControlSync {
    schedule: Schedule,
    running: Option<Job>,
    ready: Option<(ControlsFile, Controls)>,
    review: Option<Box<ControlsReview>>,
    reviewing: bool,
    checked_disk: bool,
    alert: Option<Alert>,
}

#[derive(Default)]
struct Schedule {
    generation: Option<u64>,
    settings: bool,
    paused: bool,
    due: Option<Instant>,
    attempts: usize,
}

struct Job {
    result: mpsc::Receiver<Result<Outcome, Alert>>,
    cancelled: Arc<AtomicBool>,
    edited: Arc<AtomicBool>,
    generation: u64,
}

enum Outcome {
    Applied(ControlsFile, Controls),
    Review(Box<ControlsReview>),
    Rebased(ControlsFile, Controls),
    Changed,
    Offline,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

// ----------------------------- MARK: Scheduling

impl Schedule {
    fn observe(&mut self, now: Instant, generation: u64, settings: bool, paused: bool) -> bool {
        let first = self.generation.is_none();
        let edited = !first && self.generation != Some(generation);
        if first || (self.paused && !paused) {
            self.due = Some(now);
            self.attempts = 0;
        }
        if edited {
            self.due = Some(now + QUIET);
            self.attempts = 0;
        }
        if self.settings && !settings && self.due.is_some() {
            self.due = Some(now);
        }
        self.generation = Some(generation);
        self.settings = settings;
        self.paused = paused;
        edited
    }

    fn backoff(&mut self, now: Instant) {
        self.due = Some(now + Duration::from_secs(RETRIES[self.attempts]));
        self.attempts = (self.attempts + 1).min(RETRIES.len() - 1);
    }
}

impl ControlSync {
    pub(in crate::app) fn open_review(&mut self) {
        self.reviewing = self.review.is_some();
    }

    pub(in crate::app) fn retry(&mut self) {
        self.schedule.due = Some(Instant::now());
        self.schedule.attempts = 0;
    }

    fn progress(&self, paused: bool, save: SaveState) -> SyncProgress {
        if self.review.is_some() {
            SyncProgress::Review
        } else if paused || save == SaveState::Failed {
            SyncProgress::Failed
        } else if self.running.is_some() {
            SyncProgress::Working
        } else if self.alert.is_some_and(|alert| alert != Alert::Pending) {
            SyncProgress::Failed
        } else if self.schedule.due.is_some() || !self.checked_disk || self.ready.is_some() {
            SyncProgress::Working
        } else {
            SyncProgress::Ready
        }
    }

    fn poll(&mut self, now: Instant, generation: u64) {
        let Some(job) = self.running.as_ref() else { return };
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(Alert::Service),
        };
        let stale = job.generation != generation;
        self.running = None;
        if stale {
            return;
        }
        match result {
            Ok(Outcome::Applied(file, value)) => {
                self.ready = Some((file, value));
                self.alert = None;
                self.schedule.attempts = 0;
            }
            Ok(Outcome::Review(review)) => {
                self.review = Some(review);
                self.alert = Some(Alert::Conflict);
                self.schedule.due = None;
            }
            Ok(Outcome::Rebased(file, value)) => {
                self.ready = Some((file, value));
                self.alert = Some(Alert::Pending);
                self.schedule.due = Some(now);
                self.schedule.attempts = 0;
            }
            Ok(Outcome::Changed) => {
                // Another window committed while this request was in flight.
                self.schedule.due = Some(now + QUIET);
            }
            Ok(Outcome::Offline) => self.alert = None,
            Err(reason) => {
                self.alert = Some(reason);
                if matches!(reason, Alert::Network | Alert::Service | Alert::Disk) {
                    self.schedule.backoff(now);
                }
            }
        }
    }
}

impl App {
    pub(in crate::app) fn update_controls(&mut self, ctx: &egui::Context, os_offline: bool) -> SyncProgress {
        let Some(session) = self.account.session() else {
            return SyncProgress::Local;
        };
        let sync = &mut self.control_sync;
        let now = Instant::now();
        let generation = self.preference_store.controls_generation();
        let (settings, wheel, offline) = self.ide.controls_context();
        let paused = os_offline || offline || session.is_offline();
        if sync.schedule.observe(now, generation, settings, paused) {
            sync.ready = None;
            sync.review = None;
            sync.reviewing = false;
            if let Some(job) = &sync.running {
                job.edited.store(true, Ordering::Release);
            }
            sync.alert = Some(Alert::Pending);
        }
        sync.poll(now, generation);
        // Settings and the held wheel may still refer to an index in the old list.
        if !settings
            && !wheel
            && let Some((file, value)) = sync.ready.take()
        {
            self.preference_store.apply_synced_controls(&file, generation, value);
            ctx.request_repaint();
        }
        if sync.reviewing
            && let Some(review) = &sync.review
        {
            match review::show(ctx, self.language, review) {
                review::Action::Cancel => sync.reviewing = false,
                review::Action::Choose(local) => {
                    sync.reviewing = false;
                    let decision = sync.review.take().unwrap();
                    sync.running = Some(Job::start(ctx.clone(), generation, move |cancelled, edited| {
                        resolve(*decision, local, cancelled, edited)
                    }));
                    sync.alert = Some(Alert::Pending);
                }
                review::Action::Wait => {}
            }
        }
        if sync.running.is_none()
            && sync.review.is_none()
            && let Some(due) = sync.schedule.due
            && (!paused || !sync.checked_disk)
        {
            if due > now {
                ctx.request_repaint_after(due.duration_since(now));
            } else if self.preference_store.save_state() == SaveState::Pending {
                ctx.request_repaint_after(Duration::from_millis(100));
            } else if self.preference_store.save_state() == SaveState::Saved {
                sync.checked_disk = true;
                sync.schedule.due = None;
                if let Some(file) = self
                    .preference_store
                    .controls_file(self.account.origin(), session.user_id())
                {
                    let client = (!paused).then(|| session.sync_client());
                    sync.running = Some(Job::start(ctx.clone(), generation, move |cancelled, edited| {
                        exchange(file, client, cancelled, edited)
                    }));
                }
            }
        }
        if self.ide.set_controls_alert(sync.alert) {
            ctx.request_repaint();
        }
        sync.progress(paused, self.preference_store.save_state())
    }
}

// ----------------------------- MARK: One background exchange per profile

impl Job {
    fn start(
        ctx: egui::Context,
        generation: u64,
        task: impl FnOnce(&AtomicBool, &AtomicBool) -> Result<Outcome, Alert> + Send + 'static,
    ) -> Self {
        let (send, result) = mpsc::channel();
        let job = Self {
            generation,
            result,
            cancelled: Arc::default(),
            edited: Arc::default(),
        };
        let cancelled = job.cancelled.clone();
        let edited = job.edited.clone();
        let wake = ctx.clone();
        if std::thread::Builder::new()
            .name("sync-controls".into())
            .spawn(move || {
                let result = task(&cancelled, &edited);
                if send.send(result).is_ok() {
                    wake.request_repaint();
                }
            })
            .is_err()
        {
            ctx.request_repaint();
        }
        job
    }
}

fn exchange(
    file: ControlsFile,
    client: Option<SyncClient>,
    cancelled: &AtomicBool,
    edited: &AtomicBool,
) -> Result<Outcome, Alert> {
    let snapshot = file.read().map_err(|_| Alert::Disk)?;
    if cancelled.load(Ordering::Acquire) || edited.load(Ordering::Acquire) {
        return Ok(Outcome::Changed);
    }
    let Some(client) = client else {
        return if snapshot.upload().is_some() {
            Err(Alert::Pending)
        } else {
            Ok(Outcome::Offline)
        };
    };
    let saved = if let Some((base, controls)) = snapshot.upload() {
        let revision = match client.upload(base, controls) {
            Ok(revision) => revision,
            Err(SyncError::Conflict) => {
                if cancelled.load(Ordering::Acquire) || edited.load(Ordering::Acquire) {
                    return Ok(Outcome::Changed);
                }
                let (revision, remote) = client.download().map_err(Alert::from)?;
                let review = snapshot.reconcile(revision, remote).map_err(|_| Alert::Invalid)?;
                if review.needs_choice() {
                    return Ok(Outcome::Review(Box::new(review)));
                }
                return resolve(review, true, cancelled, edited);
            }
            Err(error) => return Err(error.into()),
        };
        if cancelled.load(Ordering::Acquire) {
            return Ok(Outcome::Changed);
        }
        snapshot.uploaded(revision).map_err(|_| Alert::Disk)?
    } else {
        let (revision, raw) = client.download().map_err(Alert::from)?;
        if cancelled.load(Ordering::Acquire) || edited.load(Ordering::Acquire) {
            return Ok(Outcome::Changed);
        }
        snapshot.downloaded(revision, raw).map_err(|e| {
            if e.kind() == std::io::ErrorKind::InvalidData {
                Alert::Invalid
            } else {
                Alert::Disk
            }
        })?
    };
    Ok(match saved {
        Some(controls) => Outcome::Applied(file, controls),
        None => Outcome::Changed,
    })
}

fn resolve(review: ControlsReview, local: bool, cancelled: &AtomicBool, edited: &AtomicBool) -> Result<Outcome, Alert> {
    if cancelled.load(Ordering::Acquire) || edited.load(Ordering::Acquire) {
        return Ok(Outcome::Changed);
    }
    Ok(match review.resolve(local).map_err(|_| Alert::Disk)? {
        None => Outcome::Changed,
        Some((file, value, true)) => Outcome::Rebased(file, value),
        Some((file, value, false)) => Outcome::Applied(file, value),
    })
}

impl From<SyncError> for Alert {
    fn from(error: SyncError) -> Self {
        match error {
            SyncError::Network => Self::Network,
            SyncError::Unavailable => Self::Service,
            SyncError::Conflict => Self::Conflict,
            SyncError::Invalid => Self::Invalid,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preparation_distinguishes_a_pending_exchange_a_failure_and_an_applied_snapshot() {
        let mut sync = ControlSync::default();
        let now = Instant::now();
        sync.schedule.observe(now, 0, false, false);
        assert_eq!(sync.progress(false, SaveState::Pending), SyncProgress::Working);
        assert_eq!(sync.progress(true, SaveState::Saved), SyncProgress::Failed);
        assert_eq!(sync.progress(false, SaveState::Failed), SyncProgress::Failed);
        let (send, result) = mpsc::channel();
        sync.schedule.due = None;
        sync.checked_disk = true;
        sync.running = Some(Job {
            result,
            cancelled: Arc::default(),
            edited: Arc::default(),
            generation: 0,
        });
        assert_eq!(sync.progress(false, SaveState::Saved), SyncProgress::Working);
        assert!(send.send(Err(Alert::Network)).is_ok());
        sync.poll(now, 0);
        assert_eq!(sync.progress(false, SaveState::Saved), SyncProgress::Failed);
        sync.retry();
        assert!(sync.schedule.due.is_some());
        sync.schedule.due = None;
        sync.alert = None;
        assert_eq!(sync.progress(false, SaveState::Saved), SyncProgress::Ready);
    }

    #[test]
    fn edits_wait_for_quiet_or_close_whichever_comes_first() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        schedule.observe(now, 0, false, false);
        assert_eq!(schedule.due.take(), Some(now));
        assert!(schedule.observe(now, 1, true, false));
        assert_eq!(schedule.due, Some(now + QUIET));
        let later = now + Duration::from_secs(3);
        assert!(schedule.observe(later, 2, true, false));
        assert_eq!(schedule.due, Some(now + Duration::from_secs(8)));
        assert!(!schedule.observe(later, 2, false, false));
        assert_eq!(schedule.due.take(), Some(later));
        schedule.observe(later, 2, true, false);
        schedule.observe(later, 2, false, false);
        assert!(schedule.due.is_none());
    }

    #[test]
    fn recovery_wakes_pending_work_and_service_retries_are_bounded() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.observe(now, 0, false, true);
        schedule.observe(now, 1, true, true);
        schedule.observe(now, 1, false, true);
        assert!(schedule.paused);
        let online = now + Duration::from_secs(1);
        schedule.observe(online, 1, false, false);
        assert_eq!(schedule.due.take(), Some(online));
        for delay in [10, 30, 120, 300, 300] {
            schedule.backoff(online);
            assert_eq!(schedule.due, Some(online + Duration::from_secs(delay)));
        }
        schedule.observe(online, 2, true, false);
        assert_eq!(schedule.due, Some(online + QUIET));
        assert_eq!(schedule.attempts, 0);
    }

    #[test]
    fn stale_failure_cannot_post_an_alert_or_replace_a_new_deadline() {
        let now = Instant::now();
        let (send, result) = mpsc::channel();
        let mut sync = ControlSync::default();
        sync.schedule.observe(now, 0, false, false);
        sync.running = Some(Job {
            result,
            cancelled: Arc::default(),
            edited: Arc::default(),
            generation: 0,
        });
        sync.schedule.observe(now, 1, true, false);
        assert!(send.send(Err(Alert::Conflict)).is_ok());
        sync.poll(now, 1);
        assert_eq!(sync.schedule.due, Some(now + QUIET));
        assert!(sync.running.is_none() && sync.alert.is_none());
    }

    #[test]
    fn leaving_a_profile_cancels_its_job_and_discards_late_replies() {
        let (send, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let sync = ControlSync {
            running: Some(Job {
                result,
                cancelled: cancelled.clone(),
                edited: Arc::default(),
                generation: 1,
            }),
            ..Default::default()
        };
        drop(sync);
        assert!(cancelled.load(Ordering::Acquire));
        assert!(send.send(Err(Alert::Conflict)).is_err());
    }
}
