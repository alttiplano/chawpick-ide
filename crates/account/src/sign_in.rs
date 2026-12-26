use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crate::callback::{self, Waited};
use crate::pkce::Pkce;
use crate::{Error, Notify, Session, api, profile_url};

// The timeout starts when the attempt is created, before the browser opens.
const WAIT: Duration = Duration::from_secs(10 * 60);

// ----------------------------- MARK: Sign-in attempt

/// Dropping this handle requests cancellation of the pending sign-in.
pub struct SignIn {
    url: String,
    outcome: Receiver<Result<Session, Error>>,
    cancel: Arc<AtomicBool>,
}

impl SignIn {
    /// Starts the listener. The callback signals a result and subsequent session changes.
    pub fn start(origin: &str, notify: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Self::start_with_wait(origin, WAIT, Arc::new(notify))
    }

    fn start_with_wait(origin: &str, wait: Duration, notify: Notify) -> io::Result<Self> {
        // Restrict callbacks to the local machine.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let pkce = Pkce::new()?;
        let url = format!(
            "{origin}/api/v1/auth/authorize?port={port}&state={}&challenge={}",
            pkce.state, pkce.challenge
        );

        let cancel = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&cancel);
        let (send, outcome) = mpsc::channel();
        let deadline = Instant::now() + wait;
        let origin = origin.to_owned();
        thread::Builder::new().name("sign-in".to_owned()).spawn(move || {
            if let Some(result) = finish(listener, &origin, &pkce, deadline, &cancelled, &notify)
                && send.send(result).is_ok()
            {
                notify();
            }
        })?;
        Ok(Self { url, outcome, cancel })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// Returns `None` while pending. Stop polling after the first result.
    pub fn poll(&self) -> Option<Result<Session, Error>> {
        match self.outcome.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Error::Unexpected)),
        }
    }
}

impl Drop for SignIn {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// Cancellation discards the result even if the exchange has already started.
fn finish(
    listener: TcpListener,
    origin: &str,
    pkce: &Pkce,
    deadline: Instant,
    cancel: &AtomicBool,
    notify: &Notify,
) -> Option<Result<Session, Error>> {
    let (browser, code) = match callback::wait(&listener, &pkce.state, deadline, cancel) {
        Waited::Code { browser, code } => (browser, code),
        Waited::Cancelled => return None,
        Waited::TimedOut => return Some(Err(Error::TimedOut)),
    };
    // Accept only one code per attempt.
    drop(listener);

    let grant = match api::exchange(origin, &code, &pkce.verifier) {
        Ok(grant) => grant,
        Err(error) => {
            callback::failure_page(browser);
            return Some(Err(error));
        }
    };
    if cancel.load(Ordering::Relaxed) {
        // Revoke the new session if cancellation arrived during the exchange.
        callback::failure_page(browser);
        let _ = api::logout(origin, &grant.access_token);
        return None;
    }
    let profile = profile_url(origin, &grant.user.username);
    callback::redirect(browser, &format!("{profile}?from=ide"));
    Some(Ok(Session::begin(origin, grant, Arc::clone(notify))))
}

// ----------------------------- MARK: Browser sign-in tests

#[cfg(test)]
mod tests {
    use std::net::TcpStream;
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::Duration;

    use super::{SignIn, WAIT};
    use crate::store::{self, keychain};
    use crate::test_support::{
        PATIENCE, answer, body, browse, closed_origin, fake_web, hand_web, notifier, read_request,
    };
    use crate::{Error, pkce};

    const SESSION: &str = r#"{"access_token":"access-1","refresh_token":"refresh-1","expires_at":1,"user":{"id":"u","username":"zorin_1"}}"#;

    fn start(origin: &str, wait: Duration) -> (SignIn, Receiver<()>) {
        let (notify, news) = notifier();
        (SignIn::start_with_wait(origin, wait, notify).unwrap(), news)
    }

    fn params(sign_in: &SignIn) -> (u16, String, String) {
        let query = sign_in.url().split_once('?').unwrap().1;
        let value = |key: &str| {
            let pair = query.split('&').find(|pair| pair.starts_with(&format!("{key}=")));
            pair.unwrap()[key.len() + 1..].to_owned()
        };
        (value("port").parse().unwrap(), value("state"), value("challenge"))
    }

    fn is_closed(port: u16) -> bool {
        TcpStream::connect(("127.0.0.1", port)).is_err()
    }

    #[test]
    fn signs_in_saves_the_session_and_sends_the_browser_to_the_profile() {
        let (origin, web) = fake_web(&[("200 OK", SESSION)]);
        let (sign_in, news) = start(&origin, WAIT);
        let (port, state, challenge) = params(&sign_in);
        assert!(
            sign_in
                .url()
                .starts_with(&format!("{origin}/api/v1/auth/authorize?port={port}&state="))
        );

        let reply = browse(port, &format!("/callback?code=the-code&state={state}"));
        assert!(reply.starts_with("HTTP/1.1 303 See Other\r\n"), "{reply}");
        assert!(
            reply.contains(&format!("\r\nLocation: {origin}/@zorin_1?from=ide\r\n")),
            "{reply}"
        );

        news.recv_timeout(PATIENCE).unwrap();
        let session = sign_in.poll().unwrap().unwrap();
        assert_eq!(session.username(), "zorin_1");
        assert_eq!(session.profile_url(), format!("{origin}/@zorin_1"));
        assert!(session.is_saved());
        let debug = format!("{session:?}");
        for private in ["zorin_1", "access-1", "refresh-1", &origin] {
            assert!(!debug.contains(private));
        }
        let saved = store::load(&origin).unwrap().unwrap();
        assert_ne!(saved.login, [0; 16]);
        assert_eq!(saved.user_id, "u");
        assert_eq!(saved.username, "zorin_1");
        assert_eq!(saved.refresh_token, "refresh-1");

        let requests = web.join().unwrap();
        assert!(
            requests[0].starts_with("POST /api/v1/auth/token HTTP/1.1\r\n"),
            "{requests:?}"
        );
        let body = body(&requests[0]);
        let verifier = body
            .split(r#""code_verifier":""#)
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(
            body,
            format!(r#"{{"grant_type":"authorization_code","code":"the-code","code_verifier":"{verifier}"}}"#)
        );
        assert_eq!(pkce::challenge(verifier), challenge);
    }

    #[test]
    fn without_a_keychain_the_session_lives_in_memory_only() {
        let (origin, web) = fake_web(&[("200 OK", SESSION)]);
        keychain::remove_for(&origin);
        let (sign_in, news) = start(&origin, WAIT);
        let (port, state, _) = params(&sign_in);

        assert!(browse(port, &format!("/callback?code=c&state={state}")).starts_with("HTTP/1.1 303 "));
        news.recv_timeout(PATIENCE).unwrap();
        let session = sign_in.poll().unwrap().unwrap();
        assert!(!session.is_saved());
        web.join().unwrap();
    }

    #[test]
    fn ignores_other_requests_until_its_browser_comes_back() {
        let (origin, web) = fake_web(&[("200 OK", SESSION)]);
        let (sign_in, news) = start(&origin, WAIT);
        let (port, state, _) = params(&sign_in);

        assert!(browse(port, "/favicon.ico").starts_with("HTTP/1.1 404 "));
        assert!(browse(port, "/callback?code=c&state=someone-else").starts_with("HTTP/1.1 400 "));
        assert!(browse(port, &format!("/callback?state={state}")).starts_with("HTTP/1.1 400 "));
        assert!(sign_in.poll().is_none());

        assert!(browse(port, &format!("/callback?code=c&state={state}")).starts_with("HTTP/1.1 303 "));
        news.recv_timeout(PATIENCE).unwrap();
        assert!(sign_in.poll().unwrap().is_ok());
        web.join().unwrap();
    }

    #[test]
    fn a_refused_code_ends_the_attempt_and_tells_the_browser() {
        let (origin, web) = fake_web(&[("400 Bad Request", r#"{"error":"invalid_grant"}"#)]);
        let (sign_in, news) = start(&origin, WAIT);
        let (port, state, _) = params(&sign_in);

        let reply = browse(port, &format!("/callback?code=c&state={state}"));
        assert!(reply.starts_with("HTTP/1.1 502 "), "{reply}");
        assert!(reply.contains(app_brand::DISPLAY_NAME), "{reply}");

        news.recv_timeout(PATIENCE).unwrap();
        assert_eq!(sign_in.poll().unwrap().unwrap_err(), Error::Rejected);
        assert_eq!(store::load(&origin).unwrap(), None);
        web.join().unwrap();
        assert!(is_closed(port));
    }

    #[test]
    fn cancelling_while_the_website_answers_keeps_no_session() {
        // Hold the response until the client has cancelled the attempt.
        let (website, origin) = hand_web();
        let (sign_in, news) = start(&origin, WAIT);
        let (port, state, _) = params(&sign_in);
        let browser = thread::spawn(move || browse(port, &format!("/callback?code=c&state={state}")));

        let (exchange, _) = website.accept().unwrap();
        read_request(&exchange);
        drop(sign_in);
        answer(&exchange, "200 OK", SESSION);

        let (logout, _) = website.accept().unwrap();
        let request = read_request(&logout).to_ascii_lowercase();
        assert!(request.contains("\r\nauthorization: bearer access-1\r\n"), "{request}");
        answer(&logout, "200 OK", r#"{"ok":true}"#);
        assert!(browser.join().unwrap().starts_with("HTTP/1.1 502 "));
        assert_eq!(news.recv_timeout(PATIENCE), Err(mpsc::RecvTimeoutError::Disconnected));
        assert_eq!(store::load(&origin).unwrap(), None);
    }

    #[test]
    fn an_incomplete_callback_cannot_extend_the_attempt_deadline() {
        let (sign_in, news) = start(&closed_origin(), Duration::from_millis(300));
        let (port, _, _) = params(&sign_in);
        let _idle_browser = TcpStream::connect(("127.0.0.1", port)).unwrap();
        news.recv_timeout(Duration::from_millis(1500)).unwrap();
        assert_eq!(sign_in.poll().unwrap().unwrap_err(), Error::TimedOut);
    }

    #[test]
    fn gives_up_when_the_browser_never_comes_back() {
        let (sign_in, news) = start(&closed_origin(), Duration::from_millis(200));
        let (port, _, _) = params(&sign_in);

        news.recv_timeout(PATIENCE).unwrap();
        assert_eq!(sign_in.poll().unwrap().unwrap_err(), Error::TimedOut);
        assert!(is_closed(port));
    }

    #[test]
    fn dropping_the_attempt_cancels_it() {
        let (sign_in, news) = start(&closed_origin(), WAIT);
        let (port, _, _) = params(&sign_in);
        drop(sign_in);

        // Disconnection confirms the worker exited without notifying the UI.
        assert_eq!(news.recv_timeout(PATIENCE), Err(mpsc::RecvTimeoutError::Disconnected));
        assert!(is_closed(port));
    }

    #[test]
    fn every_attempt_gets_its_own_port_and_secrets() {
        let (first, _) = start(&closed_origin(), WAIT);
        let (second, _) = start(&closed_origin(), WAIT);
        let ((port_1, state_1, challenge_1), (port_2, state_2, challenge_2)) = (params(&first), params(&second));
        assert_ne!(port_1, port_2);
        assert_ne!(state_1, state_2);
        assert_ne!(challenge_1, challenge_2);
    }
}
