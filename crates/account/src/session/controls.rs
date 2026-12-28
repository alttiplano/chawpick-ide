use super::{Order, Session, local, lock};
use crate::api;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, mpsc};
use ureq::{Body, http::Response};

const LIMIT: u64 = 64 * 1024;
const MAX_REVISION: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlsError {
    Network,
    Unavailable,
    Conflict,
    Invalid,
}

/// A single request bound to the same login and origin as the profile.
pub struct ControlsClient {
    origin: String,
    login: Option<local::Login>,
    signed_out: Arc<Mutex<bool>>,
    access: mpsc::Receiver<String>,
}

impl Session {
    pub fn controls_client(&self) -> ControlsClient {
        let (reply, access) = mpsc::channel();
        let _ = self.orders.send(Order::Controls(reply));
        ControlsClient {
            origin: self.origin.clone(),
            login: self.login,
            signed_out: self.signed_out.clone(),
            access,
        }
    }
}

#[derive(Deserialize)]
struct Snapshot {
    revision: u64,
    controls: Value,
}

#[derive(Deserialize)]
struct Saved {
    revision: u64,
}

impl ControlsClient {
    /// Blocking. The caller owns the worker, never the credentials.
    pub fn download(self) -> Result<(u64, Value), ControlsError> {
        let response: Snapshot = self.request(None)?;
        match (response.revision, &response.controls) {
            (0, Value::Null) | (1..=MAX_REVISION, Value::Object(_)) => Ok((response.revision, response.controls)),
            _ => Err(ControlsError::Invalid),
        }
    }

    pub fn upload(self, base: u64, controls: &Value) -> Result<u64, ControlsError> {
        let mut payload = json!({"controls": controls});
        if base > 0 {
            payload["base_revision"] = base.into();
        }
        let bytes = serde_json::to_vec(&payload).map_err(|_| ControlsError::Invalid)?;
        if bytes.len() as u64 > LIMIT || base >= MAX_REVISION {
            return Err(ControlsError::Invalid);
        }
        let saved: Saved = self.request(Some(bytes))?;
        if saved.revision <= base || saved.revision > MAX_REVISION {
            return Err(ControlsError::Invalid);
        }
        Ok(saved.revision)
    }

    fn active(&self) -> bool {
        !*lock(&self.signed_out) && self.login.is_none_or(|id| local::current(&self.origin, id))
    }

    fn request<T: serde::de::DeserializeOwned>(&self, body: Option<Vec<u8>>) -> Result<T, ControlsError> {
        let token = self.access.recv().map_err(|_| ControlsError::Unavailable)?;
        if !self.active() {
            return Err(ControlsError::Unavailable);
        }
        let url = format!("{}/api/v1/settings/ide/controls", self.origin);
        let auth = format!("Bearer {token}");
        let agent = api::agent();
        let mut response: Response<Body> = match body {
            Some(bytes) => agent
                .put(url)
                .header("Authorization", auth)
                .header("Content-Type", "application/json")
                .send(bytes),
            None => agent.get(url).header("Authorization", auth).call(),
        }
        .map_err(|_| ControlsError::Network)?;
        if !self.active() {
            return Err(ControlsError::Unavailable);
        }
        match response.status().as_u16() {
            200 => response
                .body_mut()
                .with_config()
                .limit(LIMIT + 1024)
                .read_json()
                .map_err(|_| ControlsError::Invalid),
            409 => {
                let error = response.body_mut().with_config().limit(1024).read_json::<Value>().ok();
                if error.is_some_and(|v| v["error"] == "incompatible_controls") {
                    Err(ControlsError::Invalid)
                } else {
                    Err(ControlsError::Conflict)
                }
            }
            400 | 413 => Err(ControlsError::Invalid),
            _ => Err(ControlsError::Unavailable),
        }
    }
}
