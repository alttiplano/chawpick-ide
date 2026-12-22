#[cfg(target_os = "linux")]
mod appimage;
#[cfg(target_os = "linux")]
mod deb;
#[cfg(all(target_os = "linux", feature = "deb-helper"))]
pub use deb::helper::run_deb_helper;
mod installation;
mod manifest;
#[cfg(all(test, target_os = "linux"))]
mod rehearsal;
#[cfg(target_os = "linux")]
mod restart;
mod transfer;

pub type Launcher = fn(&std::path::Path) -> std::io::Result<std::process::Child>;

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
const KEY_BYTES: &[u8] = include_bytes!("trusted-keys.bin");
const _: () = assert!(KEY_BYTES.len().is_multiple_of(32));
static TRUSTED_KEYS: &[[u8; 32]] = KEY_BYTES.as_chunks::<32>().0;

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
    Busy,
    Recovery,
    Canceled,
    Authorization,
    PackageBusy,
    Dependencies,
    Repair,
    Unconfirmed,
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
    Installing,
    Installed,
    Restarting,
    Reopened,
    Restored,
    Failed(Error),
}

enum Event {
    Checked(Result<Option<Offer>>),
    Progress(u8),
    Finished(Result<std::fs::File>),
    #[cfg(target_os = "linux")]
    Relaunched(Result<Status>),
    #[cfg(target_os = "linux")]
    Staged(Box<appimage::Staged>),
    #[cfg(target_os = "linux")]
    Installed(Result<Box<restart::Pending>>),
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
    #[cfg(target_os = "linux")]
    pending: Option<Box<restart::Pending>>,
    #[cfg(target_os = "linux")]
    state_dir: Option<std::path::PathBuf>,
    #[cfg(target_os = "linux")]
    staged: Option<Box<appimage::Staged>>,
    can_install: bool,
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
            #[cfg(target_os = "linux")]
            pending: None,
            #[cfg(target_os = "linux")]
            state_dir: restart::directory(),
            #[cfg(target_os = "linux")]
            staged: None,
            can_install: true,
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

    pub fn installs_appimage(&self) -> bool {
        self.format == Some(Format::AppImage)
    }

    fn blocked(&self) -> bool {
        self.task.is_some()
            || matches!(self.status, Status::Verifying)
            || self.verified.is_some()
            || matches!(
                self.status,
                Status::Installed
                    | Status::Restored
                    | Status::Reopened
                    | Status::Restarting
                    | Status::Failed(Error::Recovery | Error::Repair | Error::Unconfirmed)
            )
    }

    pub fn set_can_install(&mut self, ready: bool) {
        self.can_install = ready;
        #[cfg(target_os = "linux")]
        if ready && let Some(stage) = self.staged.take() {
            self.install_image(stage);
        }
    }

    #[cfg(target_os = "linux")]
    fn install_image(&mut self, stage: Box<appimage::Staged>) {
        let dir = self.state_dir.clone();
        let Some(version) = self.version().map(str::to_owned) else {
            self.status = Status::Failed(Error::Invalid);
            return;
        };
        self.status = Status::Installing;
        self.spawn(move |stop, _| {
            Event::Installed(
                restart::Install::begin(dir).and_then(|lock| lock.finish(version, Some(stage.install(stop)?))),
            )
        });
    }

    pub fn restart(&mut self, launch: Launcher) {
        #[cfg(target_os = "linux")]
        if self.can_install
            && self.status == Status::Installed
            && let Some(pending) = self.pending.take()
        {
            self.status = Status::Restarting;
            self.spawn(move |stop, _| Event::Relaunched(pending.restart(launch, stop)));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = launch;
    }

    /// Only the owner of a validated offer can start its transfer.
    pub fn accept(&mut self) {
        if !self.can_install || self.blocked() {
            return;
        }
        if let (Some(format), Some(offer)) = (self.format, self.offer.clone()) {
            self.status = Status::Downloading(0);
            let backend = self.backend.clone();
            self.spawn(move |stop, send| {
                if !(backend.eligible)(format) {
                    return Event::Checked(Err(Error::Unsupported));
                }
                let progress = |p| send(Event::Progress(p));
                match format {
                    Format::Deb => {
                        Event::Finished(transfer::download_deb(backend.source.as_ref(), &offer, stop, progress))
                    }
                    #[cfg(target_os = "linux")]
                    Format::AppImage => match appimage::Target::current()
                        .and_then(|target| target.stage(backend.source.as_ref(), &offer, stop, progress))
                    {
                        Ok(stage) => Event::Staged(Box::new(stage)),
                        Err(error) => Event::Finished(Err(error)),
                    },
                    #[cfg(not(target_os = "linux"))]
                    Format::AppImage => Event::Checked(Err(Error::Unsupported)),
                }
            });
        }
    }

    /// A verified download still needs explicit consent for the system dialog.
    pub fn authorize(&mut self) {
        #[cfg(target_os = "linux")]
        if self.can_install
            && self.format == Some(Format::Deb)
            && self.status == Status::Verified
            && let Some(offer) = self.offer.clone()
            && let Some(file) = self.verified.take()
        {
            self.status = Status::Installing;
            let dir = self.state_dir.clone();
            self.spawn(move |stop, _| {
                Event::Installed(restart::Install::begin(dir).and_then(|lock| {
                    deb::authorize(file, &offer, stop)?;
                    lock.finish(offer.version, None)
                }))
            });
        }
    }

    pub fn cancel(&mut self) {
        if self.status == Status::Verified {
            self.verified = None;
            self.status = Status::Available;
        }
        if matches!(self.status, Status::Downloading(_) | Status::Verifying) {
            #[cfg(target_os = "linux")]
            {
                self.staged = None;
            }
            self.task = None;
            self.status = Status::Available;
        }
    }

    pub fn check(&mut self, now: SystemTime) {
        if self.blocked() {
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
                format.request(),
                stop,
            ))
        });
    }

    /// A wall-clock deadline includes suspend time. Schedule from the wake, never replay missed checks.
    pub fn poll(&mut self, now: SystemTime) -> Option<Duration> {
        self.drain();
        if self.blocked() || self.format.is_none() || self.backend.keys.is_empty() {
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
            self.status = if self.status == Status::Restarting {
                Status::Failed(Error::Unconfirmed)
            } else {
                Status::Failed(Error::Storage)
            };
        }
    }

    fn drain(&mut self) {
        while let Some(task) = &self.task {
            let event = match task.events.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => return,
                #[cfg(target_os = "linux")]
                Err(TryRecvError::Disconnected)
                    if self.format == Some(Format::Deb) && self.status == Status::Installing =>
                {
                    Event::Installed(Err(Error::Repair))
                }
                #[cfg(target_os = "linux")]
                Err(TryRecvError::Disconnected) if self.status == Status::Restarting => {
                    Event::Relaunched(Err(Error::Unconfirmed))
                }
                #[cfg(target_os = "linux")]
                Err(TryRecvError::Disconnected) if self.status == Status::Installing => {
                    Event::Installed(Err(Error::Recovery))
                }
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
                #[cfg(target_os = "linux")]
                Event::Staged(stage) => {
                    if self.can_install {
                        self.install_image(stage);
                        return;
                    }
                    self.staged = Some(stage);
                    self.status = Status::Verifying;
                }
                #[cfg(target_os = "linux")]
                Event::Installed(Ok(receipt)) => {
                    self.pending = Some(receipt);
                    self.status = Status::Installed;
                }
                #[cfg(target_os = "linux")]
                Event::Installed(Err(Error::Canceled)) => self.status = Status::Available,
                #[cfg(target_os = "linux")]
                Event::Installed(Err(error)) => self.status = Status::Failed(error),
                #[cfg(target_os = "linux")]
                Event::Relaunched(result) => self.status = result.unwrap_or_else(Status::Failed),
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

/// Call once after the first usable frame, independently of release discovery.
pub fn confirm_startup(format: Format, notify: impl FnOnce() + Send + 'static) {
    #[cfg(target_os = "linux")]
    let _ = std::thread::Builder::new()
        .name("update-confirm".into())
        .spawn(move || {
            if restart::confirm(format).is_some() {
                notify();
            }
        });
    #[cfg(not(target_os = "linux"))]
    let _ = (format, notify);
}

#[cfg(test)]
mod tests;
