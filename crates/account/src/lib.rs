//! The account on the website: signing in from the app, and keeping that session between runs.
//!
//! The app listens on `127.0.0.1`, the browser signs in on the website and comes back there with a
//! one-time code, and the app trades that code for a session of its own. The browser then lands on
//! the person's profile. The session's refresh token goes to the system keychain, and a thread per
//! session renews it before it expires. Nothing here draws: the UI opens [`SignIn::url`], polls
//! [`SignIn`], [`Restore`] and [`Session`], and repaints when their threads notify it.

mod api;
mod callback;
mod pkce;
mod session;
mod sign_in;
mod store;
#[cfg(test)]
mod test_support;

use std::sync::Arc;

pub use session::{Restore, Session};
pub use sign_in::SignIn;

/// Wakes the UI when a background thread has news for it.
type Notify = Arc<dyn Fn() + Send + Sync>;

/// The person's public profile on the website.
fn profile_url(origin: &str, username: &str) -> String {
    format!("{origin}/@{username}")
}

/// Why signing in failed. Every case is solved by trying again. The UI words it in the person's language.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The browser didn't come back in time.
    TimedOut,
    /// The website refused the code or the session: expired, already used or ended.
    Rejected,
    /// The website is busy or down.
    Unavailable,
    /// The website couldn't be reached.
    Network,
    /// The website answered something this version doesn't understand.
    Unexpected,
}
