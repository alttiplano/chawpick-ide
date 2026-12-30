#[cfg(target_os = "linux")]
mod appimage;
#[cfg(target_os = "linux")]
pub use appimage::running_appimage;
#[cfg(target_os = "linux")]
mod deb;
#[cfg(all(target_os = "linux", feature = "deb-helper"))]
pub use deb::helper::run_deb_helper;
mod installation;
mod manifest;
#[cfg(any(not(target_os = "linux"), test))]
mod native;
#[cfg(not(target_os = "linux"))]
use native::{Pending, Staged};
#[cfg(target_os = "linux")]
use {appimage::Staged, restart::Pending};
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
    Exe,
    Dmg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppImageIssue {
    Location,
    Permissions,
    Mount,
    Filesystem,
    Space,
    Storage,
    Exchange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    AppImage(AppImageIssue),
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
    ManualDownload(AppImageIssue),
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
    #[cfg(target_os = "linux")]
    ManualDownload(Offer, AppImageIssue),
    Progress(u8),
    Finished(Result<std::fs::File>),
    Relaunched(Result<Status>),
    Staged(Box<Staged>),
    Installed(Result<Box<Pending>>),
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
    pending: Option<Box<Pending>>,
    #[cfg(target_os = "linux")]
    state_dir: Option<std::path::PathBuf>,
    staged: Option<Box<Staged>>,
    can_install: bool,
}

impl Client {
    pub fn new(format: Option<Format>, notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            backend: Arc::new(Backend {
                source: Box::new(Github),
                keys: TRUSTED_KEYS.to_vec(),
                eligible: installation::can_check,
                installed: app_brand::VERSION,
            }),
            format,
            notify: Arc::new(notify),
            status: Status::Idle,
            next: None,
            offer: None,
            task: None,
            verified: None,
            pending: None,
            #[cfg(target_os = "linux")]
            state_dir: restart::directory(),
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

    /// Only expose the signed package selection while the manual offer is active.
    pub fn manual_download_url(&self) -> Option<&str> {
        if matches!(self.status, Status::ManualDownload(_)) {
            return self.offer.as_ref().map(|offer| offer.url.as_str());
        }
        None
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
        if ready && let Some(stage) = self.staged.take() {
            self.install_staged(stage);
        }
    }

    fn install_staged(&mut self, stage: Box<Staged>) {
        #[cfg(target_os = "linux")]
        let dir = self.state_dir.clone();
        let Some(version) = self.version().map(str::to_owned) else {
            self.status = Status::Failed(Error::Invalid);
            return;
        };
        self.status = Status::Installing;
        self.spawn(move |stop, _| {
            #[cfg(target_os = "linux")]
            let result = restart::Install::begin(dir).and_then(|lock| lock.finish(version, Some(stage.install(stop)?)));
            #[cfg(not(target_os = "linux"))]
            let result = stage.install(&version, stop);
            Event::Installed(result)
        });
    }

    pub fn restart(&mut self, launch: Launcher) {
        if self.can_install
            && self.status == Status::Installed
            && let Some(pending) = self.pending.take()
        {
            self.status = Status::Restarting;
            self.spawn(move |stop, _| Event::Relaunched(pending.restart(launch, stop)));
        }
    }

    /// Only the owner of a validated offer can start its transfer.
    pub fn accept(&mut self) {
        if !self.can_install || self.blocked() || matches!(self.status, Status::ManualDownload(_)) {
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
                let source = backend.source.as_ref();
                let result = match format {
                    Format::Deb => return Event::Finished(transfer::download_deb(source, &offer, stop, progress)),
                    #[cfg(target_os = "linux")]
                    Format::AppImage => {
                        appimage::Target::current().and_then(|target| target.stage(source, &offer, stop, progress))
                    }
                    #[cfg(not(target_os = "linux"))]
                    Format::Exe | Format::Dmg => native::stage(source, format, &offer, stop, progress),
                    _ => Err(Error::Unsupported),
                };
                match result {
                    Ok(stage) => Event::Staged(Box::new(stage)),
                    Err(error) => Event::Finished(Err(error)),
                }
            });
        }
    }

    /// Only an accepted, verified DEB may reach the system authorization dialog.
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
            self.staged = None;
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
            let result = transfer::discover(
                backend.source.as_ref(),
                &backend.keys,
                backend.installed,
                format.request(),
                stop,
            );
            #[cfg(target_os = "linux")]
            if format == Format::AppImage
                && let Ok(Some(offer)) = result
            {
                if let Err(issue) = appimage::Target::check_update(offer.size) {
                    return Event::ManualDownload(offer, issue);
                }
                return Event::Checked(Ok(Some(offer)));
            }
            Event::Checked(result)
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
                Err(TryRecvError::Disconnected)
                    if self.format == Some(Format::Deb) && self.status == Status::Installing =>
                {
                    Event::Installed(Err(Error::Repair))
                }
                Err(TryRecvError::Disconnected) if self.status == Status::Restarting => {
                    Event::Relaunched(Err(Error::Unconfirmed))
                }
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
                Event::ManualDownload(offer, issue) => {
                    self.offer = Some(offer);
                    self.status = Status::ManualDownload(issue);
                }
                Event::Staged(stage) => {
                    if self.can_install {
                        self.install_staged(stage);
                        return;
                    }
                    self.staged = Some(stage);
                    self.status = Status::Verifying;
                }
                Event::Installed(Ok(receipt)) => {
                    self.pending = Some(receipt);
                    self.status = Status::Installed;
                }
                Event::Installed(Err(Error::Canceled)) => self.status = Status::Available,
                Event::Installed(Err(error)) | Event::Finished(Err(error)) => {
                    self.status = match (self.format, error) {
                        (Some(Format::AppImage), Error::AppImage(issue)) => Status::ManualDownload(issue),
                        (Some(Format::AppImage), Error::Storage) => Status::ManualDownload(AppImageIssue::Storage),
                        _ => Status::Failed(error),
                    };
                }
                Event::Relaunched(result) => self.status = result.unwrap_or_else(Status::Failed),
                Event::Finished(Ok(file)) => {
                    self.verified = Some(file);
                    self.status = Status::Verified;
                }
            }
            self.task = None;
        }
    }
}

/// Call once after the first usable frame, independently of release discovery.
pub fn confirm_startup(format: Format, notify: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_os = "linux"))]
    use native as restart;
    let _ = std::thread::Builder::new()
        .name("update-confirm".into())
        .spawn(move || {
            if restart::confirm(format).is_some() {
                notify();
            }
        });
}

#[cfg(test)]
mod tests;
