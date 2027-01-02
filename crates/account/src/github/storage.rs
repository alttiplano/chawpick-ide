use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;

use super::{CLIENT_ID, Error, Grant, Reply, Request, Runtime, User, refusal, verify};
use crate::{session::local::credentials, store::keychain};

pub(super) fn key(origin: &str, profile: &str) -> String {
    let scope = Sha256::digest(format!("{origin}\0{profile}"));
    format!("github:{CLIENT_ID}:{}", URL_SAFE_NO_PAD.encode(scope))
}

#[derive(Serialize, Deserialize)]
struct Saved {
    user_id: u64,
    access: String,
    refresh: String,
    expires: u64,
    refresh_expires: u64,
}

impl Saved {
    fn new(grant: Grant, issued: u64) -> Result<Self, Error> {
        if grant.expires_in == 0
            || grant.refresh_token_expires_in == 0
            || grant.access_token.is_empty()
            || grant.refresh_token.is_empty()
            || !grant
                .access_token
                .bytes()
                .chain(grant.refresh_token.bytes())
                .all(|b| b.is_ascii_graphic())
        {
            return Err(Error::Malformed);
        }
        Ok(Self {
            user_id: 0,
            access: grant.access_token,
            refresh: grant.refresh_token,
            expires: issued.saturating_add(grant.expires_in.into()),
            refresh_expires: issued.saturating_add(grant.refresh_token_expires_in.into()),
        })
    }

    fn save(&self, key: &str) -> Result<(), Error> {
        let json = serde_json::to_string(self).map_err(|_| Error::Storage)?;
        keychain::set(key, &json).map_err(|_| Error::Storage)
    }
}

pub(super) fn install(runtime: &mut impl Runtime, key: &str, grant: Grant, issued: u64) -> Result<User, Error> {
    let mut saved = Saved::new(grant, issued)?;
    let user = verify(runtime, &saved.access)?;
    saved.user_id = user.id;
    let _lock = credentials(key).map_err(|_| Error::Storage)?;
    runtime.wait(Duration::ZERO)?;
    saved.save(key)?;
    Ok(user)
}

pub(super) fn restore(runtime: &mut impl Runtime, key: &str) -> Result<Option<User>, Error> {
    // Serialize read, rotation and replacement across windows, never the browser wait.
    let _lock = credentials(key).map_err(|_| Error::Storage)?;
    runtime.wait(Duration::ZERO)?;
    let Some(json) = keychain::get(key).map_err(|_| Error::Storage)? else {
        return Ok(None);
    };
    let restored = match serde_json::from_str(&json) {
        Ok(saved) => resume(runtime, key, saved),
        Err(_) => Err(Error::Reauthorize),
    };
    if matches!(restored, Err(Error::Reauthorize)) {
        keychain::delete(key).map_err(|_| Error::Storage)?;
    }
    restored.map(Some)
}

fn resume(runtime: &mut impl Runtime, key: &str, mut saved: Saved) -> Result<User, Error> {
    let now = runtime.now();
    if saved.expires <= now.saturating_add(60) {
        if saved.refresh_expires <= now {
            return Err(Error::Reauthorize);
        }
        let reply = runtime.request(Request::Refresh(&saved.refresh))?;
        let grant = match reply {
            Reply::Granted(grant) => grant,
            Reply::Refused { error, .. } => {
                return Err(match refusal(&error) {
                    Error::Denied | Error::Expired => Error::Reauthorize,
                    other => other,
                });
            }
        };
        let mut rotated = Saved::new(grant, now)?;
        rotated.user_id = saved.user_id;
        // GitHub invalidates the previous pair. Finish this write even if the dialog closed.
        rotated.save(key)?;
        saved = rotated;
    }
    runtime.wait(Duration::ZERO)?;
    let user = verify(runtime, &saved.access)?;
    if user.id != saved.user_id {
        return Err(Error::Reauthorize);
    }
    Ok(user)
}

pub(super) fn access(key: &str, id: u64, now: u64) -> Result<String, Error> {
    let _lock = credentials(key).map_err(|_| Error::Storage)?;
    let json = keychain::get(key)
        .map_err(|_| Error::Storage)?
        .ok_or(Error::Reauthorize)?;
    let saved: Saved = serde_json::from_str(&json).map_err(|_| Error::Reauthorize)?;
    if saved.user_id != id || saved.expires <= now || saved.access.is_empty() {
        return Err(Error::Reauthorize);
    }
    Ok(saved.access)
}

#[cfg(debug_assertions)]
pub(super) fn forget(runtime: &mut impl Runtime, key: &str) -> Result<(), Error> {
    let _lock = credentials(key).map_err(|_| Error::Storage)?;
    runtime.wait(Duration::ZERO)?;
    keychain::delete(key).map_err(|_| Error::Storage)
}
