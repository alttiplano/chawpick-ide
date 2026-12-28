use super::{Order, Session, local, lock};
use crate::api;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, mpsc};
use ureq::{Body, http::Response};

const CONTROLS: &str = "/api/v1/settings/ide/controls";
const LIMIT: u64 = 64 * 1024;
pub(super) const MAX_REVISION: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncError {
    Network,
    Unavailable,
    Conflict,
    Invalid,
}

/// Each request obtains fresh access from the same login and origin.
pub struct SyncClient {
    origin: String,
    login: Option<local::Login>,
    signed_out: Arc<Mutex<bool>>,
    orders: mpsc::Sender<Order>,
}

impl Session {
    pub fn sync_client(&self) -> SyncClient {
        SyncClient {
            origin: self.origin.clone(),
            login: self.login,
            signed_out: self.signed_out.clone(),
            orders: self.orders.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Snapshot {
    revision: u64,
    controls: Value,
}

#[derive(Deserialize)]
pub(super) struct Saved {
    pub(super) revision: u64,
}

impl SyncClient {
    /// Blocking. The caller owns the worker, never the credentials.
    pub fn download(&self) -> Result<(u64, Value), SyncError> {
        let response: Snapshot = self.request(CONTROLS, None, LIMIT)?;
        match (response.revision, &response.controls) {
            (0, Value::Null) | (1..=MAX_REVISION, Value::Object(_)) => Ok((response.revision, response.controls)),
            _ => Err(SyncError::Invalid),
        }
    }

    pub fn upload(&self, base: u64, controls: &Value) -> Result<u64, SyncError> {
        let mut payload = json!({"controls": controls});
        if base > 0 {
            payload["base_revision"] = base.into();
        }
        let bytes = serde_json::to_vec(&payload).map_err(|_| SyncError::Invalid)?;
        if bytes.len() as u64 > LIMIT || base >= MAX_REVISION {
            return Err(SyncError::Invalid);
        }
        let saved: Saved = self.request(CONTROLS, Some(bytes), LIMIT)?;
        if saved.revision <= base || saved.revision > MAX_REVISION {
            return Err(SyncError::Invalid);
        }
        Ok(saved.revision)
    }

    fn active(&self) -> bool {
        !*lock(&self.signed_out) && self.login.is_none_or(|id| local::current(&self.origin, id))
    }

    pub(super) fn request<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
        limit: u64,
    ) -> Result<T, SyncError> {
        let (reply, access) = mpsc::channel();
        self.orders
            .send(Order::Access(reply))
            .map_err(|_| SyncError::Unavailable)?;
        let token = access.recv().map_err(|_| SyncError::Unavailable)?;
        if !self.active() {
            return Err(SyncError::Unavailable);
        }
        let url = format!("{}{path}", self.origin);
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
        .map_err(|_| SyncError::Network)?;
        if !self.active() {
            return Err(SyncError::Unavailable);
        }
        match response.status().as_u16() {
            200 => response
                .body_mut()
                .with_config()
                .limit(limit + 1024)
                .read_json()
                .map_err(|_| SyncError::Invalid),
            409 => {
                let error = response.body_mut().with_config().limit(1024).read_json::<Value>().ok();
                if error.is_some_and(|v| v["error"] == "incompatible_controls") {
                    Err(SyncError::Invalid)
                } else {
                    Err(SyncError::Conflict)
                }
            }
            400 | 413 => Err(SyncError::Invalid),
            _ => Err(SyncError::Unavailable),
        }
    }
}
