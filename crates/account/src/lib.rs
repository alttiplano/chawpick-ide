mod api;
mod avatar;
mod callback;
pub mod github;
mod pkce;
mod session;
mod sign_in;
mod store;
#[cfg(test)]
mod test_support;

use std::sync::Arc;

pub use avatar::PHOTO_SIDE;
pub use session::controls::{SyncClient, SyncError};
pub use session::notes::RemoteNote;
pub use session::{RenewalGuard, Restore, RestoreError, Session, SignOut};
pub use sign_in::SignIn;

type Notify = Arc<dyn Fn() + Send + Sync>;

fn profile_url(origin: &str, username: &str) -> String {
    format!("{origin}/@{username}")
}

/// Sign-in failures kept separate so the UI can localize each outcome.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TimedOut,
    /// The server rejected the code or session.
    Rejected,
    /// The server is busy or unavailable.
    Unavailable,
    /// The request failed before a response arrived.
    Network,
    /// An unexpected response or a worker that ended without a result.
    Unexpected,
}
