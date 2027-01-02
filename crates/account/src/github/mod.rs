mod git;
pub use git::GitAccess;
mod http;
mod installation;
pub use installation::Setup;
mod storage;
#[cfg(test)]
mod tests;

use serde::{Deserialize, de::DeserializeOwned};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

const CLIENT_ID: &str = "Iv23liji1t1d9TiyfeLw";
pub const VERIFICATION_URL: &str = "https://github.com/login/device";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    Denied,
    Expired,
    Configuration,
    Timeout,
    Network,
    Unavailable,
    Malformed,
    Storage,
    Reauthorize,
    WriteDenied,
    Suspended,
    SetupTimeout,
}

enum Purpose {
    Connect,
    Push(String),
    #[cfg(debug_assertions)]
    Forget,
}

pub enum Update {
    #[cfg(debug_assertions)]
    Forgotten,
    Authorized(GitAccess),
    Setup(Setup),
    UserCode(String),
    Finished(Result<String, Error>),
}

/// Each dialog owns its reply channel. Dropping it interrupts the next wait.
pub struct Connection {
    updates: Receiver<Update>,
    control: Sender<()>,
}

impl Connection {
    /// Restore or authorize one GitHub account after explicit consent.
    pub fn start(origin: &str, profile: &str, notify: impl Fn() + Send + 'static) -> Result<Self, Error> {
        Self::begin(origin, profile, Purpose::Connect, notify)
    }

    /// Called only for a user-requested publication after Git rejected ordinary authentication.
    pub fn for_push(origin: &str, profile: &str, url: &str, notify: impl Fn() + Send + 'static) -> Result<Self, Error> {
        Self::begin(origin, profile, Purpose::Push(url.to_owned()), notify)
    }

    #[cfg(debug_assertions)]
    pub fn forget(origin: &str, profile: &str, notify: impl Fn() + Send + 'static) -> Result<Self, Error> {
        Self::begin(origin, profile, Purpose::Forget, notify)
    }

    fn begin(origin: &str, profile: &str, purpose: Purpose, notify: impl Fn() + Send + 'static) -> Result<Self, Error> {
        let key = storage::key(origin, profile);
        let (send, updates) = mpsc::channel();
        let (cancel, stop) = mpsc::channel();
        std::thread::Builder::new()
            .name("github-sign-in".into())
            .spawn(move || {
                let emit = |update| {
                    send.send(update).map_err(|_| Error::Cancelled)?;
                    notify();
                    Ok(())
                };
                let result = run(&mut http::Live::new(stop), key, purpose, &emit);
                let _ = emit(result.unwrap_or_else(|error| Update::Finished(Err(error))));
            })
            .map_err(|_| Error::Unavailable)?;
        Ok(Self {
            updates,
            control: cancel,
        })
    }

    pub fn check_access(&self) {
        let _ = self.control.send(());
    }

    pub fn poll(&self) -> Option<Update> {
        match self.updates.try_recv() {
            Ok(update) => Some(update),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Update::Finished(Err(Error::Unavailable))),
        }
    }
}

enum Request<'a> {
    Device,
    Poll(&'a str),
    Refresh(&'a str),
    User(&'a str),
    Installations(&'a str, u32),
    Repositories(&'a str, u64, u32),
}

trait Runtime {
    fn elapsed(&self) -> Duration;
    fn now(&self) -> u64;
    fn wait(&mut self, duration: Duration) -> Result<(), Error>;
    fn wait_for_access(&mut self, duration: Duration) -> Result<(), Error> {
        self.wait(duration)
    }
    fn request<T: DeserializeOwned>(&mut self, request: Request<'_>) -> Result<T, Error>;
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply<T> {
    Refused { error: String, interval: Option<u32> },
    Granted(T),
}

fn refusal(reason: &str) -> Error {
    match reason {
        "access_denied" => Error::Denied,
        "expired_token" | "bad_verification_code" => Error::Expired,
        "incorrect_client_credentials" | "device_flow_disabled" | "unsupported_grant_type" => Error::Configuration,
        "bad_refresh_token" | "invalid_grant" | "invalid_refresh_token" => Error::Reauthorize,
        _ => Error::Malformed,
    }
}

#[derive(Deserialize)]
struct Device {
    device_code: String,
    user_code: String,
    expires_in: u32,
    interval: u32,
}

#[derive(Deserialize)]
struct Grant {
    access_token: String,
    refresh_token: String,
    expires_in: u32,
    refresh_token_expires_in: u32,
}

#[derive(Deserialize)]
struct User {
    id: u64,
    login: String,
}

fn verify(runtime: &mut impl Runtime, access: &str) -> Result<User, Error> {
    let user: User = runtime.request(Request::User(access))?;
    if user.id == 0
        || user.login.is_empty()
        || user.login.len() > 100
        || !user
            .login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(Error::Malformed);
    }
    Ok(user)
}

fn run(
    runtime: &mut impl Runtime,
    key: String,
    purpose: Purpose,
    mut emit: impl FnMut(Update) -> Result<(), Error>,
) -> Result<Update, Error> {
    #[cfg(debug_assertions)]
    if matches!(purpose, Purpose::Forget) {
        storage::forget(runtime, &key)?;
        return Ok(Update::Forgotten);
    }

    // Only a rejected saved grant can restart sign-in. Never retry a fresh grant or a push here.
    let saved = match storage::restore(runtime, &key) {
        Err(Error::Reauthorize) if matches!(purpose, Purpose::Push(_)) => None,
        result => result?,
    };
    let user = match saved {
        Some(user) => user,
        None => {
            runtime.wait(Duration::ZERO)?;
            request_grant(runtime, &key, |code| emit(Update::UserCode(code)))?
        }
    };
    if let Purpose::Push(url) = purpose {
        installation::wait(runtime, &key, &user, &url, |setup| emit(Update::Setup(setup)))?;
        Ok(Update::Authorized(GitAccess::new(key, user.id, url)))
    } else {
        Ok(Update::Finished(Ok(user.login)))
    }
}

fn request_grant(
    runtime: &mut impl Runtime,
    key: &str,
    show: impl FnOnce(String) -> Result<(), Error>,
) -> Result<User, Error> {
    let start = runtime.elapsed();
    let device = match runtime.request(Request::Device)? {
        Reply::Granted(device) => device,
        Reply::<Device>::Refused { error, .. } => return Err(refusal(&error)),
    };
    let deadline = start + Duration::from_secs(device.expires_in.into());
    if device.device_code.is_empty()
        || device.interval == 0
        || device.user_code.len() != 9
        || device.user_code.as_bytes()[4] != b'-'
        || !device
            .user_code
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || b.is_ascii_alphanumeric())
    {
        return Err(Error::Malformed);
    }
    runtime.wait(Duration::ZERO)?;
    if runtime.elapsed() >= deadline {
        return Err(Error::Expired);
    }
    show(device.user_code)?;
    let mut interval = device.interval;
    loop {
        let remaining = deadline.saturating_sub(runtime.elapsed());
        runtime.wait(remaining.min(Duration::from_secs(interval.into())))?;
        if runtime.elapsed() >= deadline {
            return Err(Error::Expired);
        }
        let issued = runtime.now();
        let reply = runtime.request(Request::Poll(&device.device_code))?;
        runtime.wait(Duration::ZERO)?;
        if runtime.elapsed() >= deadline {
            return Err(Error::Expired);
        }
        match reply {
            Reply::Granted(grant) => return storage::install(runtime, key, grant, issued),
            Reply::Refused { error, interval: next } => match error.as_str() {
                "authorization_pending" => (),
                "slow_down" => interval = interval.saturating_add(5).max(next.unwrap_or_default()),
                _ => return Err(refusal(&error)),
            },
        }
    }
}
