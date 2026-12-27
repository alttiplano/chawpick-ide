use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

use super::{local, lock};
use crate::{Notify, avatar::Photo};

/// Retain the local request for retry. The renewal worker handles the independent web request.
pub struct SignOut {
    request: Arc<Request>,
    pending: Option<Receiver<bool>>,
    failed: bool,
}

struct Request {
    origin: String,
    user_id: String,
    login: Option<local::Login>,
    signed_out: Arc<Mutex<bool>>,
    notify: Notify,
}

impl SignOut {
    pub(super) fn start(session: super::Session) -> Self {
        let mut task = Self {
            request: Arc::new(Request {
                origin: session.origin,
                user_id: session.user.id,
                login: session.login,
                signed_out: session.signed_out,
                notify: session.notify,
            }),
            pending: None,
            failed: false,
        };
        task.retry();
        task
    }

    pub fn retry(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let request = self.request.clone();
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        self.failed = false;
        let _ = thread::Builder::new().name("sign-out".to_owned()).spawn(move || {
            let recorded = match request.login {
                None => true,
                Some(id) => local::close(&request.origin, id).is_ok(),
            };
            // If the marker cannot be written, require confirmed removal instead.
            let safe = recorded
                || request
                    .login
                    .is_some_and(|id| local::delete(&request.origin, &request.user_id, id));
            let _ = send.send(safe);
            (request.notify)();

            *lock(&request.signed_out) = true;
            if recorded && let Some(id) = request.login {
                local::delete(&request.origin, &request.user_id, id);
            }
            Photo::forget(&request.origin, &request.user_id);
        });
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// None while working. False means the caller must offer a retry.
    pub fn poll(&mut self) -> Option<bool> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Disconnected) => false,
            Err(TryRecvError::Empty) => return None,
        };
        self.pending = None;
        self.failed = !result;
        Some(result)
    }
}

impl Drop for SignOut {
    fn drop(&mut self) {
        // During shutdown wait only for the local decision, never the web request.
        if let Some(pending) = self.pending.take() {
            let _ = pending.recv();
        }
    }
}
