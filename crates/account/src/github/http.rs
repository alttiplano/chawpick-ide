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
        match self.cancel.recv_timeout(duration) {
            Err(RecvTimeoutError::Timeout) => Ok(()),
            _ => Err(Error::Cancelled),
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
            Request::User(token) => self
                .agent
                .get(USER)
                .header("User-Agent", app_brand::MACHINE_NAME)
                .header("Accept", "application/vnd.github+json")
                .header("Authorization", format!("Bearer {token}"))
                .call(),
        }
        .map_err(transport)?;
        let status = response.status().as_u16();
        match status {
            200 => (),
            401 if matches!(request, Request::User(_)) => return Err(Error::Reauthorize),
            400 | 401 | 422 if !matches!(request, Request::User(_)) => (),
            403 | 429 | 500..=599 => return Err(Error::Unavailable),
            _ => return Err(Error::Malformed),
        }
        let bytes = response
            .into_body()
            .into_with_config()
            .limit(64 * 1024)
            .read_to_vec()
            .map_err(transport)?;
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
