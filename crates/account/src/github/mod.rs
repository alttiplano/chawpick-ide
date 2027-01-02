mod git;
pub use git::GitAccess;
mod http;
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
}

pub enum Update {
    Authorized(GitAccess),
    UserCode(String),
    Finished(Result<String, Error>),
}

/// Each dialog owns its reply channel. Dropping it interrupts the next wait.
pub struct Connection {
    updates: Receiver<Update>,
    _cancel: Sender<()>,
}

impl Connection {
    /// Restore or authorize one GitHub account after explicit consent.
    pub fn start(origin: &str, profile: &str, notify: impl Fn() + Send + 'static) -> Result<Self, Error> {
        Self::begin(origin, profile, None, notify)
    }

    /// Called only for a user-requested publication after Git rejected ordinary authentication.
    pub fn for_push(origin: &str, profile: &str, url: &str, notify: impl Fn() + Send + 'static) -> Result<Self, Error> {
        Self::begin(origin, profile, Some(url.to_owned()), notify)
    }

    fn begin(
        origin: &str,
        profile: &str,
        url: Option<String>,
        notify: impl Fn() + Send + 'static,
    ) -> Result<Self, Error> {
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
                let result = connect(&mut http::Live::new(stop), &key, |code| emit(Update::UserCode(code)));
                let update = match (result, url) {
                    (Ok(user), Some(url)) => Update::Authorized(GitAccess::new(key, user.id, url)),
                    (result, _) => Update::Finished(result.map(|user| user.login)),
                };
                let _ = emit(update);
            })
            .map_err(|_| Error::Unavailable)?;
        Ok(Self {
            updates,
            _cancel: cancel,
        })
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
}

trait Runtime {
    fn elapsed(&self) -> Duration;
    fn now(&self) -> u64;
    fn wait(&mut self, duration: Duration) -> Result<(), Error>;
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

fn connect(
    runtime: &mut impl Runtime,
    key: &str,
    show: impl FnOnce(String) -> Result<(), Error>,
) -> Result<User, Error> {
    if let Some(login) = storage::restore(runtime, key)? {
        return Ok(login);
    }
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
