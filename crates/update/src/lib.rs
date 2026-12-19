mod installation;
mod manifest;
mod transfer;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::{Duration, SystemTime};

use manifest::Offer;
use transfer::Github;

const INTERVAL: Duration = Duration::from_secs(6 * 3600);
// Provision reviewed production public keys here. Never accept rehearsal keys at runtime.
static TRUSTED_KEYS: &[[u8; 32]] = &[];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    AppImage,
    Deb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported,
    Unconfigured,
    Network,
    Invalid,
    Signature,
    Storage,
    Canceled,
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Checking,
    Current,
    Available,
    Downloading(u8),
    Verifying,
    Verified,
    Failed(Error),
}

enum Event {
    Checked(Result<Option<Offer>>),
    Progress(u8),
    Finished(Result<std::fs::File>),
}

struct Task {
    stop: Arc<AtomicBool>,
    events: Receiver<Event>,
}

impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct Backend {
    source: Box<dyn transfer::Source + Send + Sync>,
    keys: Vec<[u8; 32]>,
    eligible: fn(Format) -> bool,
    installed: &'static str,
}

pub struct Client {
    backend: Arc<Backend>,
    format: Option<Format>,
    notify: Arc<dyn Fn() + Send + Sync>,
    status: Status,
    next: Option<SystemTime>,
    offer: Option<Offer>,
    task: Option<Task>,
    verified: Option<std::fs::File>,
}

impl Client {
    pub fn new(format: Option<Format>, notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            backend: Arc::new(Backend {
                source: Box::new(Github),
                keys: TRUSTED_KEYS.to_vec(),
                eligible: installation::matches,
                installed: app_brand::VERSION,
            }),
            format,
            notify: Arc::new(notify),
            status: Status::Idle,
            next: None,
            offer: None,
            task: None,
            verified: None,
        }
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn version(&self) -> Option<&str> {
        self.offer.as_ref().map(|o| o.version.as_str())
    }

    pub fn notes(&self) -> Option<&str> {
        self.offer.as_ref().map(|o| o.notes.as_str())
    }

    /// Only the owner of a validated offer can start its transfer.
    pub fn accept(&mut self) {
        if self.task.is_some() || self.verified.is_some() {
            return;
        }
        if let (Some(format), Some(offer)) = (self.format, self.offer.clone()) {
            self.status = Status::Downloading(0);
            let backend = self.backend.clone();
            self.spawn(move |stop, send| {
                if !(backend.eligible)(format) {
                    return Event::Checked(Err(Error::Unsupported));
                }
                Event::Finished(transfer::download(backend.source.as_ref(), &offer, stop, |p| {
                    send(Event::Progress(p))
                }))
            });
        }
    }

    pub fn cancel(&mut self) {
        if matches!(self.status, Status::Downloading(_) | Status::Verifying) {
            self.task = None;
            self.status = Status::Available;
        }
    }

    pub fn check(&mut self, now: SystemTime) {
        if self.task.is_some() || self.verified.is_some() {
            return;
        }
        let Some(format) = self.format else {
            self.status = Status::Failed(Error::Unsupported);
            return;
        };
        if self.backend.keys.is_empty() {
            self.status = Status::Failed(Error::Unconfigured);
            return;
        }
        self.next = Some(now + INTERVAL);
        self.status = Status::Checking;
        let backend = self.backend.clone();
        self.spawn(move |stop, _| {
            if !(backend.eligible)(format) {
                return Event::Checked(Err(Error::Unsupported));
            }
            Event::Checked(transfer::discover(
                backend.source.as_ref(),
                &backend.keys,
                backend.installed,
                format,
                stop,
            ))
        });
    }

    /// A wall-clock deadline includes suspend time. Schedule from the wake, never replay missed checks.
    pub fn poll(&mut self, now: SystemTime) -> Option<Duration> {
        self.drain();
        if self.task.is_some() || self.verified.is_some() || self.format.is_none() || self.backend.keys.is_empty() {
            return None;
        }
        if let Some(next) = self.next
            && let Ok(wait) = next.duration_since(now)
            && !wait.is_zero()
            && wait <= INTERVAL
        {
            return Some(wait);
        }
        self.check(now);
        None
    }

    fn spawn(&mut self, work: impl FnOnce(&AtomicBool, &dyn Fn(Event)) -> Event + Send + 'static) {
        let (tx, events) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.task = Some(Task {
            stop: stop.clone(),
            events,
        });
        let notify = self.notify.clone();
        if std::thread::Builder::new()
            .name("app-update".into())
            .spawn(move || {
                let send = |event| {
                    if !stop.load(Ordering::Acquire) && tx.send(event).is_ok() {
                        notify();
                    }
                };
                send(work(&stop, &send));
            })
            .is_err()
        {
            self.task = None;
            self.status = Status::Failed(Error::Storage);
        }
    }

    fn drain(&mut self) {
        while let Some(task) = &self.task {
            let event = match task.events.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Event::Checked(Err(Error::Network)),
            };
            match event {
                Event::Progress(p) => {
                    self.status = if p == 100 {
                        Status::Verifying
                    } else {
                        Status::Downloading(p)
                    };
                    continue;
                }
                Event::Checked(result) => {
                    self.offer = None;
                    self.status = match result {
                        Ok(Some(offer)) => {
                            self.offer = Some(offer);
                            Status::Available
                        }
                        Ok(None) => Status::Current,
                        Err(error) => Status::Failed(error),
                    };
                }
                Event::Finished(Ok(file)) => {
                    self.verified = Some(file);
                    self.status = Status::Verified;
                }
                Event::Finished(Err(error)) => self.status = Status::Failed(error),
            }
            self.task = None;
        }
    }
}

#[cfg(test)]
mod tests;
