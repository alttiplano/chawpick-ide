//! The account on the website: signing in from the app, and the session that gives.
//!
//! The app listens on `127.0.0.1`, the browser signs in on the website and comes back there with a
//! one-time code, and the app trades that code for a session of its own. The browser then lands on
//! the person's profile. Nothing here draws: the UI opens [`SignIn::url`] and polls [`SignIn`].

mod api;
mod callback;
mod pkce;
#[cfg(test)]
mod test_support;

use std::fmt;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use callback::Waited;
use pkce::Pkce;

/// How long the browser has to come back, counted from when it opens.
const WAIT: Duration = Duration::from_secs(10 * 60);

/// One attempt to sign in. Its thread waits for the browser and talks to the website.
/// Dropping it cancels the attempt and closes the local listener.
pub struct SignIn {
    url: String,
    outcome: Receiver<Result<Session, Error>>,
    cancel: Arc<AtomicBool>,
}

impl SignIn {
    /// Starts listening and returns at once. `on_done` runs on the attempt's thread when there is
    /// an outcome to [`poll`](Self::poll), for example to repaint the window.
    pub fn start(origin: &str, on_done: impl FnOnce() + Send + 'static) -> io::Result<Self> {
        Self::start_with_wait(origin, WAIT, on_done)
    }

    fn start_with_wait(origin: &str, wait: Duration, on_done: impl FnOnce() + Send + 'static) -> io::Result<Self> {
        // Loopback only: nothing else on the network can reach the listener.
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
            if let Some(result) = finish(listener, &origin, &pkce, deadline, &cancelled)
                && send.send(result).is_ok()
            {
                on_done();
            }
        })?;
        Ok(Self { url, outcome, cancel })
    }

    /// The website's sign-in page for this attempt. Open it in the browser.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// `Some` once the attempt is over; drop the `SignIn` then.
    pub fn poll(&self) -> Option<Result<Session, Error>> {
        match self.outcome.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            // The thread ended without an outcome, which only a panic does.
            Err(TryRecvError::Disconnected) => Some(Err(Error::Unexpected)),
        }
    }
}

impl Drop for SignIn {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Waits for the browser, trades its code for a session and answers the browser.
/// `None` when the attempt was cancelled.
fn finish(
    listener: TcpListener,
    origin: &str,
    pkce: &Pkce,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Option<Result<Session, Error>> {
    let (browser, code) = match callback::wait(&listener, &pkce.state, deadline, cancel) {
        Waited::Code { browser, code } => (browser, code),
        Waited::Cancelled => return None,
        Waited::TimedOut => return Some(Err(Error::TimedOut)),
    };
    // One code per attempt: stop listening before the exchange.
    drop(listener);

    let result = api::exchange(origin, &code, &pkce.verifier);
    match &result {
        Ok(session) => callback::redirect(browser, &format!("{}?from=ide", session.profile_url())),
        Err(_) => callback::failure_page(browser),
    }
    Some(result)
}

/// A signed-in account. Its token stays inside: the UI and the logs never see it.
pub struct Session {
    origin: String,
    username: String,
    access_token: String,
}

impl Session {
    /// The @username, without the `@`.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// The person's public profile on the website.
    pub fn profile_url(&self) -> String {
        format!("{}/@{}", self.origin, self.username)
    }

    /// Ends this session on the website, in the background. The browser stays signed in.
    /// The app forgets the session at once, even if the request fails.
    pub fn sign_out(self) {
        let _ = thread::Builder::new().name("sign-out".to_owned()).spawn(move || {
            // Nothing waits for the answer: if it fails, the session is simply never used again.
            let _ = api::logout(&self.origin, &self.access_token);
        });
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("origin", &self.origin)
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

/// Why signing in failed. Every case is solved by trying again.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The browser didn't come back in time.
    TimedOut,
    /// The website refused the code: it expired or was already used.
    Rejected,
    /// The website is busy or down.
    Unavailable,
    /// The website couldn't be reached.
    Network,
    /// The website answered something this version doesn't understand.
    Unexpected,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TimedOut => "The browser took too long to come back.",
            Self::Rejected => "The sign-in code expired or was already used.",
            Self::Unavailable => "The website is busy or down right now.",
            Self::Network => "Couldn't reach the website. Check your connection.",
            Self::Unexpected => "The website sent an answer this version doesn't understand.",
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpStream;
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    use super::{Error, SignIn, WAIT, pkce};
    use crate::test_support::{browse, closed_origin, fake_web};

    const SESSION: &str =
        r#"{"access_token":"a","refresh_token":"r","expires_at":1,"user":{"id":"u","username":"zorin_1"}}"#;

    /// Long enough for a slow machine; reached only when a test fails.
    const PATIENCE: Duration = Duration::from_secs(5);

    /// Starts an attempt whose `on_done` signals the returned channel.
    fn start(origin: &str, wait: Duration) -> (SignIn, Receiver<()>) {
        let (done, finished) = mpsc::channel();
        let sign_in = SignIn::start_with_wait(origin, wait, move || {
            let _ = done.send(());
        })
        .unwrap();
        (sign_in, finished)
    }

    /// The `port`, `state` and `challenge` the browser carries to the website.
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
    fn signs_in_and_sends_the_browser_to_the_profile() {
        let (origin, web) = fake_web("200 OK", SESSION);
        let (sign_in, finished) = start(&origin, WAIT);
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

        finished.recv_timeout(PATIENCE).unwrap();
        let session = sign_in.poll().unwrap().unwrap();
        assert_eq!(session.username(), "zorin_1");
        assert_eq!(session.profile_url(), format!("{origin}/@zorin_1"));
        assert!(!format!("{session:?}").contains("access_token"));

        // The website got the code and a verifier whose hash is the challenge the browser carried.
        let request = web.join().unwrap();
        assert!(request.starts_with("POST /api/v1/auth/token HTTP/1.1\r\n"), "{request}");
        let body: String = request.split_once("\r\n\r\n").unwrap().1.split_whitespace().collect();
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
    fn ignores_other_requests_until_its_browser_comes_back() {
        let (origin, web) = fake_web("200 OK", SESSION);
        let (sign_in, finished) = start(&origin, WAIT);
        let (port, state, _) = params(&sign_in);

        assert!(browse(port, "/favicon.ico").starts_with("HTTP/1.1 404 "));
        assert!(browse(port, "/callback?code=c&state=someone-else").starts_with("HTTP/1.1 400 "));
        assert!(browse(port, &format!("/callback?state={state}")).starts_with("HTTP/1.1 400 "));
        assert!(sign_in.poll().is_none());

        assert!(browse(port, &format!("/callback?code=c&state={state}")).starts_with("HTTP/1.1 303 "));
        finished.recv_timeout(PATIENCE).unwrap();
        assert!(sign_in.poll().unwrap().is_ok());
        web.join().unwrap();
    }

    #[test]
    fn a_refused_code_ends_the_attempt_and_tells_the_browser() {
        let (origin, web) = fake_web("400 Bad Request", r#"{"error":"invalid_grant"}"#);
        let (sign_in, finished) = start(&origin, WAIT);
        let (port, state, _) = params(&sign_in);

        let reply = browse(port, &format!("/callback?code=c&state={state}"));
        assert!(reply.starts_with("HTTP/1.1 502 "), "{reply}");
        assert!(reply.contains(app_brand::DISPLAY_NAME), "{reply}");

        finished.recv_timeout(PATIENCE).unwrap();
        assert_eq!(sign_in.poll().unwrap().unwrap_err(), Error::Rejected);
        web.join().unwrap();
        // The listener closed before the exchange: a second try needs a new attempt.
        assert!(is_closed(port));
    }

    #[test]
    fn gives_up_when_the_browser_never_comes_back() {
        let (sign_in, finished) = start(&closed_origin(), Duration::from_millis(200));
        let (port, _, _) = params(&sign_in);

        finished.recv_timeout(PATIENCE).unwrap();
        assert_eq!(sign_in.poll().unwrap().unwrap_err(), Error::TimedOut);
        assert!(is_closed(port));
    }

    #[test]
    fn dropping_the_attempt_cancels_it() {
        let (sign_in, finished) = start(&closed_origin(), WAIT);
        let (port, _, _) = params(&sign_in);
        drop(sign_in);

        // A cancelled attempt reports nothing: its `on_done` is dropped without running,
        // after the listener has closed.
        assert_eq!(
            finished.recv_timeout(PATIENCE),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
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
