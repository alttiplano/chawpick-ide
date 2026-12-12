//! A signed-in session, kept on its own thread: it renews the access token before it expires,
//! keeps the keychain up to date and notices when the website ends the session.

use std::fmt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::api::{self, Grant, User};
use crate::store::{self, NoKeychain, Saved};
use crate::{Error, Notify, profile_url};

// Times in seconds by the wall clock, like the website's `expires_at`.
/// The access token is renewed when this many seconds are left of it.
const RENEW_EARLY: u64 = 60;
/// At least this long between renewals, in case the computer's clock is off.
const MIN_GAP: u64 = 30;
/// The wait after a failed renewal. It doubles after each failure, up to `MAX_RETRY`.
const FIRST_RETRY: u64 = 10;
const MAX_RETRY: u64 = 5 * 60;
/// The longest the session's thread sleeps at once. Its timer stops while the computer is
/// suspended, so it wakes up now and then to look at the wall clock.
const NAP: Duration = Duration::from_secs(5 * 60);

/// The account signed in on this computer. Its tokens stay on its thread: the UI never sees them.
/// Dropping it stops that thread, and the keychain keeps the session for the next run.
pub struct Session {
    origin: String,
    /// Which account this is. Unlike the username, it never changes.
    user_id: String,
    username: String,
    saved: bool,
    offline: bool,
    news: Receiver<News>,
    orders: Sender<Order>,
    signed_out: Arc<Mutex<bool>>,
}

/// From the session's thread to the UI.
enum News {
    Username(String),
    Offline(bool),
    Ended,
}

/// From the UI to the session's thread.
enum Order {
    SignOut,
}

impl Session {
    /// A session fresh from the website, saved in the keychain if there is one. Waits for the
    /// keychain: call it off the UI thread.
    pub(crate) fn begin(origin: &str, grant: Grant, notify: Notify) -> Self {
        let saved = Saved {
            user_id: grant.user.id.clone(),
            username: grant.user.username.clone(),
            refresh_token: grant.refresh_token.clone(),
        };
        let saved = store::save(origin, &saved).is_ok();
        let access = Some((grant.access_token, grant.expires_at));
        Self::start(origin, grant.user, grant.refresh_token, access, saved, notify)
    }

    /// A session read from the keychain. It has no access token yet, so it renews at once.
    fn resume(origin: &str, saved: Saved, notify: Notify) -> Self {
        let user = User {
            id: saved.user_id,
            username: saved.username,
        };
        Self::start(origin, user, saved.refresh_token, None, true, notify)
    }

    fn start(
        origin: &str,
        user: User,
        refresh_token: String,
        access: Option<(String, u64)>,
        saved: bool,
        notify: Notify,
    ) -> Self {
        let (access_token, expires_at) = access.unwrap_or_default();
        let (orders, inbox) = mpsc::channel();
        let (outbox, news) = mpsc::channel();
        let signed_out = Arc::default();
        let (user_id, username) = (user.id.clone(), user.username.clone());
        let keeper = Keeper {
            origin: origin.to_owned(),
            user,
            refresh_token,
            access_token,
            expires_at,
            saved,
            offline: false,
            signed_out: Arc::clone(&signed_out),
            news: outbox,
            notify,
        };
        // If the thread can't start, `news` disconnects and the session reads as ended.
        let _ = thread::Builder::new()
            .name("session".to_owned())
            .spawn(move || keeper.run(&inbox));
        Self {
            origin: origin.to_owned(),
            user_id,
            username,
            saved,
            offline: false,
            news,
            orders,
            signed_out,
        }
    }

    /// The @username, without the `@`. It follows renames made on the website.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// The person's public profile on the website.
    pub fn profile_url(&self) -> String {
        profile_url(&self.origin, &self.username)
    }

    /// `false` when the keychain couldn't keep the session: the next run asks to sign in again.
    pub fn is_saved(&self) -> bool {
        self.saved
    }

    /// `true` while the website can't be reached. The session stays usable and keeps retrying.
    pub fn is_offline(&self) -> bool {
        self.offline
    }

    /// Takes in what the session's thread found. `true` once the website no longer accepts the
    /// session (revoked, account deleted) or it was signed out in another window: sign in again.
    pub fn has_ended(&mut self) -> bool {
        loop {
            match self.news.try_recv() {
                Ok(News::Username(username)) => self.username = username,
                Ok(News::Offline(offline)) => self.offline = offline,
                Ok(News::Ended) | Err(TryRecvError::Disconnected) => return true,
                Err(TryRecvError::Empty) => return false,
            }
        }
    }

    /// Forgets the session on this computer and ends it on the website, both in the background.
    /// The keychain entry goes even when the website can't be reached, unless another window has
    /// signed in to another account since: that session stays.
    pub fn sign_out(self) {
        // The order goes first: a renewal that then finds the keychain empty knows why.
        let _ = self.orders.send(Order::SignOut);
        let (origin, user_id, signed_out) = (self.origin, self.user_id, self.signed_out);
        let _ = thread::Builder::new()
            .name("sign-out".to_owned())
            .spawn(move || forget(&origin, &user_id, &signed_out));
    }
}

/// Signing out on this computer: the keychain forgets the session of `user_id`, unless another
/// window has signed in to another account since, and this window's renewals stop saving.
fn forget(origin: &str, user_id: &str, signed_out: &Mutex<bool>) {
    // Holding the lock keeps a renewal finishing right now from saving the session again.
    let mut signed_out = lock(signed_out);
    *signed_out = true;
    let _ = store::delete_if(origin, |saved| saved.user_id == user_id);
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("origin", &self.origin)
            .field("username", &self.username)
            .field("saved", &self.saved)
            .field("offline", &self.offline)
            .finish_non_exhaustive()
    }
}

/// Looks for a session saved on this computer, on its own thread: the keychain may be slow or
/// ask to be unlocked.
pub struct Restore {
    found: Receiver<Option<Session>>,
}

impl Restore {
    /// `notify` runs when the keychain has answered, and again whenever the session has news.
    pub fn start(origin: &str, notify: impl Fn() + Send + Sync + 'static) -> Self {
        let notify: Notify = Arc::new(notify);
        let origin = origin.to_owned();
        let (send, found) = mpsc::channel();
        let _ = thread::Builder::new().name("restore".to_owned()).spawn(move || {
            // Without a keychain, or with nothing saved, the person signs in.
            let saved = store::load(&origin).ok().flatten();
            let session = saved.map(|saved| Session::resume(&origin, saved, Arc::clone(&notify)));
            if send.send(session).is_ok() {
                notify();
            }
        });
        Self { found }
    }

    /// `Some` once the keychain has answered: the saved session, or `None` to sign in.
    pub fn poll(&self) -> Option<Option<Session>> {
        match self.found.try_recv() {
            Ok(session) => Some(session),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// The session's thread. It alone holds the tokens.
struct Keeper {
    origin: String,
    user: User,
    refresh_token: String,
    /// Empty until a restored session's first renewal.
    access_token: String,
    /// When `access_token` expires, in Unix seconds. 0 while there is none.
    expires_at: u64,
    /// Whether the keychain holds this session.
    saved: bool,
    offline: bool,
    signed_out: Arc<Mutex<bool>>,
    news: Sender<News>,
    notify: Notify,
}

impl Keeper {
    /// Renews the session when it's due, until the UI signs out or drops the session.
    fn run(mut self, orders: &Receiver<Order>) {
        // A restored session has no access token yet: it renews at once.
        let mut due = if self.access_token.is_empty() {
            now()
        } else {
            renew_at(self.expires_at)
        };
        let mut retry = FIRST_RETRY;
        loop {
            match orders.recv_timeout(Duration::from_secs(due.saturating_sub(now())).min(NAP)) {
                Ok(Order::SignOut) => {
                    let _ = self.logout();
                    return;
                }
                // The window closed. The keychain keeps the session for the next run.
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) if now() < due => continue,
                Err(RecvTimeoutError::Timeout) => {}
            }
            due = match self.renew() {
                Ok(()) => {
                    retry = FIRST_RETRY;
                    self.set_offline(false);
                    renew_at(self.expires_at)
                }
                Err(Error::Rejected) => {
                    // Signing out in this window also empties the keychain: then the website still
                    // has to hear about it.
                    if let Ok(Order::SignOut) = orders.try_recv() {
                        let _ = self.logout();
                    } else {
                        self.tell(News::Ended);
                    }
                    return;
                }
                Err(_) => {
                    // Offline or the website is down: keep the session and try again later.
                    self.set_offline(true);
                    let due = now() + retry;
                    retry = (retry * 2).min(MAX_RETRY);
                    due
                }
            };
        }
    }

    /// Renews the access token, starting from the newest refresh token in the keychain.
    /// `Err(Rejected)` means the session is over: refused by the website or signed out elsewhere.
    fn renew(&mut self) -> Result<(), Error> {
        if self.saved {
            // Another window may have renewed or signed out since: the keychain has the last word.
            match store::load(&self.origin) {
                Ok(Some(saved)) if saved.user_id == self.user.id => self.refresh_token = saved.refresh_token,
                // Signed out there, and maybe signed in to another account since.
                Ok(_) => return Err(Error::Rejected),
                // Locked or gone for now: carry on with the token in memory.
                Err(NoKeychain) => {}
            }
        }
        let from = self.refresh_token.clone();
        match api::refresh(&self.origin, &from) {
            Ok(grant) => {
                let renamed = grant.user.username != self.user.username;
                self.take(grant);
                self.save(&from)?;
                if renamed {
                    self.tell(News::Username(self.user.username.clone()));
                }
                Ok(())
            }
            Err(Error::Rejected) => {
                // Drop the refused token from the keychain, unless another window has saved a
                // session of its own there since.
                let _ = store::delete_if(&self.origin, |saved| saved.refresh_token == from);
                Err(Error::Rejected)
            }
            Err(error) => Err(error),
        }
    }

    /// Ends the session on the website. Renews the access token first if it's about to expire,
    /// and once more if the website refuses it (401).
    fn logout(&mut self) -> Result<(), Error> {
        if self.expires_at <= now() + RENEW_EARLY {
            self.take(api::refresh(&self.origin, &self.refresh_token)?);
        }
        match api::logout(&self.origin, &self.access_token) {
            Err(Error::Rejected) => {
                self.take(api::refresh(&self.origin, &self.refresh_token)?);
                api::logout(&self.origin, &self.access_token)
            }
            result => result,
        }
    }

    fn take(&mut self, grant: Grant) {
        self.user = grant.user;
        self.refresh_token = grant.refresh_token;
        self.access_token = grant.access_token;
        self.expires_at = grant.expires_at;
    }

    /// Saves the renewed session over `from`, the refresh token it was renewed from. The keychain
    /// may have changed while the website answered: another window renewed first (its token stays),
    /// or it signed out, maybe into another account. Then `Err(Rejected)`: this session is over too.
    fn save(&self, from: &str) -> Result<(), Error> {
        // Holding the lock keeps this window's own sign-out from passing in between.
        let signed_out = lock(&self.signed_out);
        if !self.saved || *signed_out {
            return Ok(());
        }
        match store::load(&self.origin) {
            Ok(Some(saved)) if saved.user_id == self.user.id => {
                if saved.refresh_token == from {
                    let renewed = Saved {
                        user_id: self.user.id.clone(),
                        username: self.user.username.clone(),
                        refresh_token: self.refresh_token.clone(),
                    };
                    let _ = store::save(&self.origin, &renewed);
                }
                Ok(())
            }
            Ok(_) => Err(Error::Rejected),
            // Locked or gone for now: the token stays in memory.
            Err(NoKeychain) => Ok(()),
        }
    }

    fn set_offline(&mut self, offline: bool) {
        if self.offline != offline {
            self.offline = offline;
            self.tell(News::Offline(offline));
        }
    }

    fn tell(&self, news: News) {
        if self.news.send(news).is_ok() {
            (self.notify)();
        }
    }
}

/// When to renew an access token that expires at `expires_at`, in Unix seconds.
fn renew_at(expires_at: u64) -> u64 {
    expires_at.saturating_sub(RENEW_EARLY).max(now() + MIN_GAP)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn lock(signed_out: &Mutex<bool>) -> MutexGuard<'_, bool> {
    signed_out.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::Receiver;

    use super::{MIN_GAP, Restore, Session, forget, now, renew_at};
    use crate::api::{Grant, User};
    use crate::store::{self, Saved, keychain};
    use crate::test_support::{
        PATIENCE, answer, body, closed_origin, eventually, fake_web, hand_web, notifier, read_request,
    };

    /// A renewal far from expiring: the session won't renew again during a test.
    const RENEWED: &str =
        r#"{"access_token":"a2","refresh_token":"r2","expires_at":4102444800,"user":{"id":"u","username":"renamed"}}"#;

    const REFRESH_R1: &str = r#"{"grant_type":"refresh_token","refresh_token":"r1"}"#;

    /// Far from expiring, or already expired.
    const LATER: u64 = 4102444800;
    const EXPIRED: u64 = 0;

    fn saved(refresh_token: &str) -> Saved {
        Saved {
            user_id: "u".to_owned(),
            username: "zorin".to_owned(),
            refresh_token: refresh_token.to_owned(),
        }
    }

    fn grant(expires_at: u64) -> Grant {
        Grant {
            access_token: "a1".to_owned(),
            refresh_token: "r1".to_owned(),
            expires_at,
            user: User {
                id: "u".to_owned(),
                username: "zorin".to_owned(),
            },
        }
    }

    /// The access token a request carries.
    fn bearer(request: &str) -> &str {
        const HEADER: &str = "\r\nauthorization: bearer ";
        let start = request.to_ascii_lowercase().find(HEADER).unwrap() + HEADER.len();
        request[start..].split("\r\n").next().unwrap()
    }

    /// What the restore found, once the keychain has answered. The session's first renewal may
    /// notify before the restore does.
    fn found(restore: &Restore, news: &Receiver<()>) -> Option<Session> {
        loop {
            news.recv_timeout(PATIENCE).unwrap();
            if let Some(found) = restore.poll() {
                return found;
            }
        }
    }

    /// Restores the session saved as "r1" and, while the website renews it, lets `meanwhile` change
    /// the keychain like another window would. Returns the session once it has news, and its origin.
    fn renew_while(meanwhile: impl FnOnce(&str)) -> (Session, String) {
        let (website, origin) = hand_web();
        store::save(&origin, &saved("r1")).unwrap();
        let (notify, news) = notifier();
        let session = Session::resume(&origin, saved("r1"), notify);

        let (refresh, _) = website.accept().unwrap();
        assert_eq!(body(&read_request(&refresh)), REFRESH_R1);
        meanwhile(&origin);
        answer(&refresh, "200 OK", RENEWED);
        news.recv_timeout(PATIENCE).unwrap();
        (session, origin)
    }

    fn other_account() -> Saved {
        Saved {
            user_id: "v".to_owned(),
            username: "other".to_owned(),
            refresh_token: "r9".to_owned(),
        }
    }

    #[test]
    fn renews_a_minute_before_expiry() {
        let now = now();
        assert_eq!(renew_at(now + 3600), now + 3540);
        // Never right away, even when the computer's clock is ahead of the website's.
        assert!((now + MIN_GAP..=now + MIN_GAP + 1).contains(&renew_at(now)));
    }

    #[test]
    fn a_new_session_goes_to_the_keychain_when_there_is_one() {
        let origin = closed_origin();
        let (notify, _news) = notifier();
        assert!(Session::begin(&origin, grant(LATER), notify).is_saved());
        assert_eq!(store::load(&origin).unwrap(), Some(saved("r1")));

        keychain::remove_for(&origin);
        let (notify, _news) = notifier();
        assert!(!Session::begin(&origin, grant(LATER), notify).is_saved());
    }

    #[test]
    fn a_restored_session_renews_from_the_newest_saved_token() {
        let (origin, web) = fake_web(&[("200 OK", RENEWED)]);
        // Another window renewed after this one read the keychain.
        store::save(&origin, &saved("r1-newer")).unwrap();
        let (notify, news) = notifier();
        let mut session = Session::resume(&origin, saved("r1"), notify);

        news.recv_timeout(PATIENCE).unwrap();
        assert!(!session.has_ended());
        assert_eq!(session.username(), "renamed");
        assert!(!session.is_offline());

        let requests = web.join().unwrap();
        assert_eq!(
            body(&requests[0]),
            r#"{"grant_type":"refresh_token","refresh_token":"r1-newer"}"#
        );
        let renewed = Saved {
            user_id: "u".to_owned(),
            username: "renamed".to_owned(),
            refresh_token: "r2".to_owned(),
        };
        assert_eq!(store::load(&origin).unwrap(), Some(renewed));
    }

    #[test]
    fn a_refused_renewal_ends_the_session_and_clears_the_keychain() {
        let (origin, web) = fake_web(&[("400 Bad Request", r#"{"error":"invalid_grant"}"#)]);
        store::save(&origin, &saved("r1")).unwrap();
        let (notify, news) = notifier();
        let mut session = Session::resume(&origin, saved("r1"), notify);

        news.recv_timeout(PATIENCE).unwrap();
        assert!(session.has_ended());
        assert_eq!(store::load(&origin).unwrap(), None);
        web.join().unwrap();
    }

    #[test]
    fn offline_keeps_the_session_and_its_keychain_entry() {
        let origin = closed_origin();
        store::save(&origin, &saved("r1")).unwrap();
        let (notify, news) = notifier();
        let mut session = Session::resume(&origin, saved("r1"), notify);

        news.recv_timeout(PATIENCE).unwrap();
        assert!(!session.has_ended());
        assert!(session.is_offline());
        assert_eq!(session.username(), "zorin");
        assert_eq!(store::load(&origin).unwrap(), Some(saved("r1")));
    }

    #[test]
    fn a_late_renewal_does_not_bring_back_a_session_signed_out_meanwhile() {
        let (mut session, origin) = renew_while(|origin| {
            store::delete_if(origin, |_| true).unwrap();
        });
        assert!(session.has_ended());
        assert_eq!(store::load(&origin).unwrap(), None);
    }

    #[test]
    fn a_late_renewal_does_not_overwrite_another_account_saved_meanwhile() {
        let (mut session, origin) = renew_while(|origin| store::save(origin, &other_account()).unwrap());
        assert!(session.has_ended());
        assert_eq!(store::load(&origin).unwrap(), Some(other_account()));
    }

    #[test]
    fn a_late_renewal_keeps_the_token_another_window_saved_meanwhile() {
        let (mut session, origin) = renew_while(|origin| store::save(origin, &saved("r2-other")).unwrap());
        assert!(!session.has_ended());
        assert_eq!(session.username(), "renamed");
        assert_eq!(store::load(&origin).unwrap(), Some(saved("r2-other")));
    }

    #[test]
    fn signing_out_in_another_window_ends_this_one_too() {
        // The other window emptied the keychain, and may have signed in to another account since.
        // No need to ask the website: nothing listens there.
        for keychain_now in [None, Some(other_account())] {
            let origin = closed_origin();
            if let Some(other) = &keychain_now {
                store::save(&origin, other).unwrap();
            }
            let (notify, news) = notifier();
            let mut session = Session::resume(&origin, saved("r1"), notify);

            news.recv_timeout(PATIENCE).unwrap();
            assert!(session.has_ended());
            assert_eq!(store::load(&origin).unwrap(), keychain_now);
        }
    }

    #[test]
    fn signing_out_leaves_another_accounts_session_alone() {
        // Another window signed out of "u" and into another account since.
        let origin = closed_origin();
        store::save(&origin, &other_account()).unwrap();
        forget(&origin, "u", &Mutex::new(false));
        assert_eq!(store::load(&origin).unwrap(), Some(other_account()));

        store::save(&origin, &saved("r1")).unwrap();
        forget(&origin, "u", &Mutex::new(false));
        assert_eq!(store::load(&origin).unwrap(), None);
    }

    #[test]
    fn signing_out_clears_the_keychain_and_renews_an_expired_token_first() {
        let (origin, web) = fake_web(&[("200 OK", RENEWED), ("200 OK", r#"{"ok":true}"#)]);
        let (notify, _news) = notifier();
        Session::begin(&origin, grant(EXPIRED), notify).sign_out();

        let requests = web.join().unwrap();
        assert_eq!(body(&requests[0]), REFRESH_R1);
        assert!(requests[1].starts_with("POST /api/v1/auth/logout "), "{requests:?}");
        assert_eq!(bearer(&requests[1]), "a2");
        assert!(eventually(|| store::load(&origin).unwrap().is_none()));
    }

    #[test]
    fn signing_out_retries_once_with_a_new_token_when_refused() {
        let (origin, web) = fake_web(&[
            ("401 Unauthorized", r#"{"error":"invalid_token"}"#),
            ("200 OK", RENEWED),
            ("200 OK", r#"{"ok":true}"#),
        ]);
        let (notify, _news) = notifier();
        Session::begin(&origin, grant(LATER), notify).sign_out();

        let requests = web.join().unwrap();
        assert_eq!(bearer(&requests[0]), "a1");
        assert_eq!(body(&requests[1]), REFRESH_R1);
        assert_eq!(bearer(&requests[2]), "a2");
        assert!(eventually(|| store::load(&origin).unwrap().is_none()));
    }

    #[test]
    fn signing_out_offline_still_clears_the_keychain() {
        let origin = closed_origin();
        let (notify, _news) = notifier();
        let session = Session::begin(&origin, grant(LATER), notify);
        assert_eq!(store::load(&origin).unwrap(), Some(saved("r1")));

        session.sign_out();
        assert!(eventually(|| store::load(&origin).unwrap().is_none()));
    }

    #[test]
    fn restore_finds_the_saved_session() {
        let (origin, web) = fake_web(&[("200 OK", RENEWED)]);
        store::save(&origin, &saved("r1")).unwrap();
        let (notify, news) = notifier();
        let restore = Restore::start(&origin, move || notify());

        let session = found(&restore, &news).unwrap();
        assert_eq!(session.username(), "zorin");
        assert!(session.is_saved());
        web.join().unwrap();
    }

    #[test]
    fn restore_without_a_saved_session_or_a_keychain_asks_to_sign_in() {
        keychain::remove_for("https://restore-no-keychain.test");
        for origin in ["https://restore-empty.test", "https://restore-no-keychain.test"] {
            let (notify, news) = notifier();
            let restore = Restore::start(origin, move || notify());
            assert!(found(&restore, &news).is_none(), "{origin}");
        }
    }
}
