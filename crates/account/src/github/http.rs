use serde::de::DeserializeOwned;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{CLIENT_ID, Error, Request, Runtime};

const DEVICE: &str = "https://github.com/login/device/code";
const TOKEN: &str = "https://github.com/login/oauth/access_token";
const USER: &str = "https://api.github.com/user";

pub(super) struct Live {
    agent: ureq::Agent,
    start: Instant,
    cancel: Receiver<()>,
}

impl Live {
    pub(super) fn new(cancel: Receiver<()>) -> Self {
        Self {
            agent: crate::api::agent(),
            start: Instant::now(),
            cancel,
        }
    }

    fn get(&self, url: &str, token: &str) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        self.agent
            .get(url)
            .header("User-Agent", app_brand::MACHINE_NAME)
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .call()
    }

    fn post(&self, url: &str, fields: &[(&str, &str)]) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        self.agent
            .post(url)
            .header("Accept", "application/json")
            .send_form(std::iter::once(("client_id", CLIENT_ID)).chain(fields.iter().copied()))
    }
}

impl Runtime for Live {
    fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }

    fn wait(&mut self, duration: Duration) -> Result<(), Error> {
        // A check requested during HTTP should neither cancel the job nor shorten device polling.
        let start = Instant::now();
        loop {
            match self.cancel.recv_timeout(duration.saturating_sub(start.elapsed())) {
                Ok(()) => continue,
                Err(RecvTimeoutError::Timeout) => return Ok(()),
                Err(RecvTimeoutError::Disconnected) => return Err(Error::Cancelled),
            }
        }
    }

    fn wait_for_access(&mut self, duration: Duration) -> Result<(), Error> {
        match self.cancel.recv_timeout(duration) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => Ok(()),
            Err(RecvTimeoutError::Disconnected) => Err(Error::Cancelled),
        }
    }

    fn request<T: DeserializeOwned>(&mut self, request: Request<'_>) -> Result<T, Error> {
        self.wait(Duration::ZERO)?;
        let response = match request {
            Request::Device => self.post(DEVICE, &[]),
            Request::Poll(code) => self.post(
                TOKEN,
                &[
                    ("device_code", code),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ],
            ),
            Request::Refresh(token) => self.post(TOKEN, &[("grant_type", "refresh_token"), ("refresh_token", token)]),
            Request::User(token) => self.get(USER, token),
            Request::Installations(token, page) => {
                self.get(&format!("{USER}/installations?per_page=100&page={page}"), token)
            }
            Request::Repositories(token, id, page) => self.get(
                &format!("{USER}/installations/{id}/repositories?per_page=100&page={page}"),
                token,
            ),
        }
        .map_err(transport)?;
        let status = response.status().as_u16();
        let listing = matches!(request, Request::Installations(..) | Request::Repositories(..));
        let api = listing || matches!(request, Request::User(_));
        match status {
            200 => (),
            401 if api => return Err(Error::Reauthorize),
            400 | 401 | 422 if !api => (),
            404 if listing => return Err(Error::Unavailable),
            403 | 429 | 500..=599 => return Err(Error::Unavailable),
            _ => return Err(Error::Malformed),
        }
        let bytes = response
            .into_body()
            .into_with_config()
            .limit(if listing { 4 * 1024 * 1024 } else { 64 * 1024 })
            .read_to_vec()
            .map_err(transport)?;
        if api {
            return serde_json::from_slice(&bytes).map_err(|_| Error::Malformed);
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Error::Malformed)?;
        if status != 200 && !value["error"].is_string() {
            return Err(Error::Malformed);
        }
        serde_json::from_value(value).map_err(|_| Error::Malformed)
    }
}

fn transport(error: ureq::Error) -> Error {
    match error {
        ureq::Error::Timeout(_) => Error::Timeout,
        ureq::Error::BodyExceedsLimit(_) => Error::Malformed,
        _ => Error::Network,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{body, fake_web};
    use std::sync::mpsc;

    #[test]
    fn github_done_wakes_the_permission_check_and_drop_still_cancels() {
        let (control, stop) = mpsc::channel();
        let mut live = Live::new(stop);
        control.send(()).unwrap();
        live.wait_for_access(Duration::ZERO).unwrap();
        control.send(()).unwrap();
        live.wait(Duration::ZERO).unwrap();
        drop(control);
        assert_eq!(live.wait_for_access(Duration::from_secs(5)), Err(Error::Cancelled));
    }

    #[test]
    fn github_form_uses_public_id_and_cancellation_interrupts_wait() {
        let (url, web) = fake_web(&[("200 OK", "{}")]);
        let (cancel, stop) = mpsc::channel();
        let mut live = Live::new(stop);
        live.post(&url, &[]).unwrap();
        let requests = web.join().unwrap();
        assert!(requests[0].starts_with("POST "));
        assert!(requests[0].to_ascii_lowercase().contains("accept: application/json"));
        assert_eq!(body(&requests[0]), format!("client_id={CLIENT_ID}"));
        drop(cancel);
        assert_eq!(live.wait(Duration::from_secs(5)), Err(Error::Cancelled));
    }
}
