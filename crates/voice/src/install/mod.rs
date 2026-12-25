mod manifest;
mod runtime;
mod store;
mod transfer;

#[cfg(test)]
mod tests;

use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum InstallError {
    UnknownVoice,
    UnsupportedPlatform,
    InvalidManifest,
    Network,
    Http(u16),
    InvalidResponse,
    Integrity,
    Storage(io::ErrorKind),
    Canceled,
    WorkerStopped,
}

impl From<io::Error> for InstallError {
    fn from(error: io::Error) -> Self {
        Self::Storage(error.kind())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct InstalledVoice {
    pub id: String,
    pub version: String,
    pub directory: PathBuf,
}

type Result<T> = std::result::Result<T, InstallError>;

/// One background installation. Dropping the handle requests cancellation without blocking the UI.
pub struct VoiceInstall {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<InstalledVoice>>,
    finished: bool,
    percent: Arc<AtomicU8>,
}

impl VoiceInstall {
    /// Starts only on explicit request. The callback wakes the caller on percentage changes and completion.
    pub fn start(id: &str, wake: impl Fn() + Send + 'static) -> Result<Self> {
        let pin = manifest::lookup(id)?;
        let root = data_directory().ok_or(InstallError::Storage(io::ErrorKind::NotFound))?;
        Self::spawn(root, app_brand::ASSET_ORIGIN.to_owned(), pin, wake)
    }

    fn spawn(root: PathBuf, origin: String, pin: manifest::Pin, wake: impl Fn() + Send + 'static) -> Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let percent = Arc::new(AtomicU8::new(0));
        let progress = percent.clone();
        let (sender, result) = mpsc::channel();
        thread::Builder::new()
            .name("voice-install".into())
            .spawn(move || {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let report = |value| {
                        if progress.swap(value, Ordering::Relaxed) != value && !token.load(Ordering::Acquire) {
                            wake();
                        }
                    };
                    let mut context = Context::new(root, origin, &token);
                    context.report = &report;
                    store::install(&context, &pin)
                }))
                .unwrap_or(Err(InstallError::WorkerStopped));
                if sender.send(outcome).is_ok() {
                    wake()
                }
            })
            .map_err(|_| InstallError::WorkerStopped)?;
        Ok(Self {
            cancel,
            result,
            finished: false,
            percent,
        })
    }

    /// Percentage of missing compressed payload. Only a successful poll confirms installation.
    pub fn percent(&self) -> u8 {
        self.percent.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Returns the terminal outcome at most once.
    pub fn poll(&mut self) -> Option<Result<InstalledVoice>> {
        if self.finished {
            return None;
        }
        let outcome = match self.result.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err(InstallError::WorkerStopped),
        };
        self.finished = true;
        Some(outcome)
    }
}

impl Drop for VoiceInstall {
    fn drop(&mut self) {
        self.cancel()
    }
}

/// List local choices in catalog order. Call off the UI thread. This reads
/// installation metadata only and does not authorize execution of a model.
pub fn installed(language: app_i18n::Language) -> Result<Vec<&'static crate::Voice>> {
    let root = data_directory().ok_or(InstallError::Storage(io::ErrorKind::NotFound))?;
    let mut available = Vec::new();
    for voice in crate::voices(language) {
        let pin = manifest::lookup(voice.id)?;
        if store::present(&root, &pin)? {
            available.push(voice);
        }
    }
    Ok(available)
}

fn data_directory() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir()?.join("Library/Application Support");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/share")))?;
    base.is_absolute()
        .then(|| base.join(app_brand::MACHINE_NAME).join("voices"))
}

struct Context<'a> {
    root: PathBuf,
    origin: String,
    cancel: &'a AtomicBool,
    agent: ureq::Agent,
    report: &'a dyn Fn(u8),
    // Already fetched bytes and total missing bytes, excluding the manifest.
    payload: std::cell::Cell<(u64, u64)>,
}

impl<'a> Context<'a> {
    fn new(root: PathBuf, origin: String, cancel: &'a AtomicBool) -> Self {
        let timeout = Some(Duration::from_secs(8));
        let agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_resolve(timeout)
            .timeout_connect(timeout)
            .timeout_recv_response(timeout)
            .timeout_per_read(timeout)
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .into();
        Self {
            root,
            origin,
            cancel,
            agent,
            report: &|_| {},
            payload: std::cell::Cell::default(),
        }
    }

    fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            Err(InstallError::Canceled)
        } else {
            Ok(())
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(DIGITS[usize::from(b >> 4)] as char);
        s.push(DIGITS[usize::from(b & 15)] as char);
    }
    s
}
