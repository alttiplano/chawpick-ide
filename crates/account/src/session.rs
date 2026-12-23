use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::api::{self, Grant, User};
use crate::avatar::Photo;
use crate::store::{self, NoKeychain, Saved};
use crate::{Error, Notify, profile_url};

// Renewal and retry intervals are in seconds.
const RENEW_EARLY: u64 = 60;
// Clock skew must not trigger a tight renewal loop.
const MIN_GAP: u64 = 30;
const FIRST_RETRY: u64 = 10;
const MAX_RETRY: u64 = 5 * 60;

// Recheck wall time periodically because the sleep timer can pause during suspend.
const NAP: Duration = Duration::from_secs(5 * 60);

// ----------------------------- MARK: Session handle

/// Dropping the session stops renewal without signing out. Tokens stay on the worker.
pub struct Session {
    origin: String,
    user: Box<User>,
    photo: Photo,
    profile: String,
    saved: bool,
    offline: bool,
    news: Receiver<News>,
    orders: Sender<Order>,
    renewal: Arc<AtomicBool>,
    signed_out: Arc<Mutex<bool>>,
}

enum News {
    Profile(User, Photo),
    Saved(bool),
    Offline(bool),
    Ended,
}

enum Order {
    SignOut,
}

/// A short reservation shared by the renewal worker and the desktop restart.
pub struct RenewalGuard(Arc<AtomicBool>);

impl RenewalGuard {
    fn acquire(flag: &Arc<AtomicBool>) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(flag.clone()))
    }
}

impl Drop for RenewalGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Session {
    pub fn renewal_in_progress(&self) -> bool {
        self.renewal.load(Ordering::Acquire)
    }

    pub fn pause_renewal(&self) -> Option<RenewalGuard> {
        RenewalGuard::acquire(&self.renewal)
    }

    /// Call off the UI thread because the initial keychain write may block.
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

    fn resume(origin: &str, saved: Saved, notify: Notify) -> Self {
        let user = User {
            id: saved.user_id,
            username: saved.username,
            display_name: None,
            avatar_url: None,
            login_provider: None,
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
        let mut photo = Photo::restore(origin, &user.id, saved);
        // A restored session has no profile response yet. Only the web can confirm removal.
        if !access_token.is_empty() {
            photo.refresh(&user, &notify);
        }
        let renewal = Arc::default();
        let keeper = Keeper {
            pending_from: None,
            renewal: Arc::clone(&renewal),
            origin: origin.to_owned(),
            user: user.clone(),
            photo: photo.clone(),
            refresh_token,
            access_token,
            expires_at,
            saved,
            offline: false,
            signed_out: Arc::clone(&signed_out),
            news: outbox,
            notify,
        };
        // A failed spawn disconnects the channel and ends the session.
        let _ = thread::Builder::new()
            .name("session".to_owned())
            .spawn(move || keeper.run(&inbox));
        Self {
            profile: profile_url(origin, &user.username),
            origin: origin.to_owned(),
            user: Box::new(user),
            photo,
            saved,
            offline: false,
            news,
            orders,
            renewal,
            signed_out,
        }
    }

    /// Current username without the leading `@`.
    pub fn username(&self) -> &str {
        &self.user.username
    }

    pub fn user_id(&self) -> &str {
        &self.user.id
    }

    pub fn display_name(&self) -> &str {
        self.user
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.username())
    }

    /// Opaque image key and a square PHOTO_SIDE × PHOTO_SIDE thumbnail in straight RGBA.
    pub fn photo(&self) -> Option<(&str, &[u8])> {
        self.photo.image()
    }

    /// Original web sign-in method, when known for this desktop session.
    pub fn login_provider(&self) -> Option<&str> {
        self.user.login_provider.as_deref()
    }

    pub fn profile_url(&self) -> &str {
        &self.profile
    }

    /// Whether the keychain has a session usable after restart.
    pub fn is_saved(&self) -> bool {
        self.saved
    }

    /// True while renewal is retrying. The account remains usable offline.
    pub fn is_offline(&self) -> bool {
        self.offline
    }

    /// Drains pending account changes and reports whether sign-in is required again.
    pub fn has_ended(&mut self) -> bool {
        loop {
            match self.news.try_recv() {
                Ok(News::Profile(user, photo)) => {
                    self.profile = profile_url(&self.origin, &user.username);
                    *self.user = user;
                    self.photo = photo;
                }
                Ok(News::Saved(saved)) => self.saved = saved,
                Ok(News::Offline(offline)) => self.offline = offline,
                Ok(News::Ended) | Err(TryRecvError::Disconnected) => return true,
                Err(TryRecvError::Empty) => return false,
            }
        }
    }

    /// Starts local and remote sign-out independently so an outage cannot block local cleanup.
    pub fn sign_out(self) {
        // Queue logout first so an in-flight renewal can distinguish sign-out from rejection.
        let _ = self.orders.send(Order::SignOut);
        let (origin, user_id, signed_out) = (self.origin, self.user.id, self.signed_out);
        let _ = thread::Builder::new()
            .name("sign-out".to_owned())
            .spawn(move || forget(&origin, &user_id, &signed_out));
    }
}

// Serialize deletion with this window's token writes and preserve a different account.
fn forget(origin: &str, user_id: &str, signed_out: &Mutex<bool>) {
    let mut signed_out = lock(signed_out);
    *signed_out = true;
    let _ = store::delete_if(origin, |saved| saved.user_id == user_id);
    Photo::forget(origin, user_id);
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("saved", &self.saved)
            .field("offline", &self.offline)
            .finish_non_exhaustive()
    }
}

// ----------------------------- MARK: Keychain restoration

/// Asynchronous lookup because the keychain may prompt for an unlock.
pub struct Restore {
    found: Receiver<Option<Session>>,
}

impl Restore {
    /// The callback wakes the UI for both restoration and later session changes.
    pub fn start(origin: &str, notify: impl Fn() + Send + Sync + 'static) -> Self {
        let notify: Notify = Arc::new(notify);
        let origin = origin.to_owned();
        let (send, found) = mpsc::channel();
        let _ = thread::Builder::new().name("restore".to_owned()).spawn(move || {
            let saved = store::load(&origin).ok().flatten();
            let session = saved.map(|saved| Session::resume(&origin, saved, Arc::clone(&notify)));
            if send.send(session).is_ok() {
                notify();
            }
        });
        Self { found }
    }

    /// `None` while pending, `Some(None)` when sign-in is required. Consume the result once.
    pub fn poll(&self) -> Option<Option<Session>> {
        match self.found.try_recv() {
            Ok(session) => Some(session),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

// ----------------------------- MARK: Renewal worker

struct Keeper {
    // A failed rotation must never replace the new in-memory token with its predecessor.
    pending_from: Option<String>,
    origin: String,
    user: User,
    photo: Photo,
    refresh_token: String,
    access_token: String,
    // Unix seconds, or zero until the first access token arrives.
    expires_at: u64,
    saved: bool,
    offline: bool,
    renewal: Arc<AtomicBool>,
    signed_out: Arc<Mutex<bool>>,
    news: Sender<News>,
    notify: Notify,
}

impl Keeper {
    fn run(mut self, orders: &Receiver<Order>) {
        // Restored sessions need an access token immediately.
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
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) if now() < due => continue,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let Some(_guard) = RenewalGuard::acquire(&self.renewal) else {
                due = now() + 1;
                continue;
            };
            due = match self.renew() {
                Ok(()) => {
                    retry = FIRST_RETRY;
                    self.set_offline(false);
                    renew_at(self.expires_at)
                }
                Err(Error::Rejected) => {
                    // Local sign-out can remove the keychain entry while renewal is in progress.
                    if let Ok(Order::SignOut) = orders.try_recv() {
                        let _ = self.logout();
                    } else {
                        self.tell(News::Ended);
                    }
                    return;
                }
                Err(_) => {
                    self.set_offline(true);
                    let due = now() + retry;
                    retry = (retry * 2).min(MAX_RETRY);
                    due
                }
            };
        }
    }

    // A rejection ends the session. Other errors keep it alive for retry.
    fn renew(&mut self) -> Result<(), Error> {
        if self.saved {
            // Another window may have rotated the token or signed out.
            match store::load(&self.origin) {
                Ok(Some(saved)) if saved.user_id == self.user.id => {
                    if self.pending_from.as_ref() != Some(&saved.refresh_token) {
                        self.refresh_token = saved.refresh_token;
                        self.set_pending(None);
                    }
                }
                Ok(_) => return Err(Error::Rejected),
                // A locked keychain leaves the in-memory token usable.
                Err(NoKeychain) => {}
            }
        }
        let from = self.refresh_token.clone();
        match api::refresh(&self.origin, &from) {
            Ok(grant) => self.apply_renewal(grant, from),
            Err(Error::Rejected) => {
                // Preserve any replacement token saved while the request was in flight.
                let expected = self.pending_from.as_ref().unwrap_or(&from);
                let _ = store::delete_if(&self.origin, |saved| &saved.refresh_token == expected);
                Err(Error::Rejected)
            }
            Err(error) => Err(error),
        }
    }

    fn apply_renewal(&mut self, grant: Grant, from: String) -> Result<(), Error> {
        if grant.user.id != self.user.id {
            return Err(Error::Unexpected);
        }
        let changed = grant.user != self.user;
        let reload =
            self.access_token.is_empty() || grant.user.avatar_url != self.user.avatar_url || self.photo.failed();
        self.take(grant);
        let expected = self.pending_from.as_ref().unwrap_or(&from);
        if self.save(expected)? {
            self.set_pending(None);
        } else if self.pending_from.is_none() {
            self.set_pending(Some(from));
        }
        if reload {
            let signed_out = lock(&self.signed_out);
            if *signed_out {
                return Ok(());
            }
            self.photo.refresh(&self.user, &self.notify);
        }
        if changed || reload {
            self.tell(News::Profile(self.user.clone(), self.photo.clone()));
        }
        Ok(())
    }

    // Refresh before expiry and retry logout once if the server rejects the access token.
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

    fn set_pending(&mut self, from: Option<String>) {
        if self.pending_from.is_some() != from.is_some() {
            self.tell(News::Saved(from.is_none()));
        }
        self.pending_from = from;
    }

    // Check the original token again to avoid overwriting another window's renewal.
    fn save(&self, from: &str) -> Result<bool, Error> {
        let signed_out = lock(&self.signed_out);
        if !self.saved || *signed_out {
            return Ok(true);
        }
        match store::load(&self.origin) {
            Ok(Some(saved)) if saved.user_id == self.user.id => {
                if saved.refresh_token == from {
                    let renewed = Saved {
                        user_id: self.user.id.clone(),
                        username: self.user.username.clone(),
                        refresh_token: self.refresh_token.clone(),
                    };
                    return Ok(store::save(&self.origin, &renewed).is_ok());
                }
                Ok(true)
            }
            Ok(_) => Err(Error::Rejected),
            Err(NoKeychain) => Ok(false),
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

// ----------------------------- MARK: Timing and synchronization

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

// ----------------------------- MARK: Session tests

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

    // Keep the next renewal outside the test window.
    const RENEWED: &str =
        r#"{"access_token":"a2","refresh_token":"r2","expires_at":4102444800,"user":{"id":"u","username":"renamed"}}"#;

    const REFRESH_R1: &str = r#"{"grant_type":"refresh_token","refresh_token":"r1"}"#;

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
                display_name: None,
                avatar_url: None,
                login_provider: None,
            },
        }
    }

    fn bearer(request: &str) -> &str {
        const HEADER: &str = "\r\nauthorization: bearer ";
        let start = request.to_ascii_lowercase().find(HEADER).unwrap() + HEADER.len();
        request[start..].split("\r\n").next().unwrap()
    }

    // Session updates can wake the test before the restore result arrives.
    fn found(restore: &Restore, news: &Receiver<()>) -> Option<Session> {
        loop {
            news.recv_timeout(PATIENCE).unwrap();
            if let Some(found) = restore.poll() {
                return found;
            }
        }
    }

    // Simulate another window changing the keychain during a pending renewal.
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
        assert!((now + MIN_GAP..=now + MIN_GAP + 1).contains(&renew_at(now)));
    }

    #[test]
    fn profile_changes_without_a_rename_reach_the_view() {
        let (notify, _) = notifier();
        let (news, changes) = std::sync::mpsc::channel();
        let mut keeper = super::Keeper {
            origin: "https://example.invalid".into(),
            user: grant(LATER).user,
            photo: Default::default(),
            refresh_token: "r1".into(),
            access_token: String::new(),
            expires_at: 0,
            saved: false,
            offline: false,
            pending_from: None,
            renewal: Default::default(),
            signed_out: Default::default(),
            news,
            notify,
        };
        for (name, url) in [
            (Some("Luna"), None),
            (Some("Luna"), Some("one")),
            (Some("Luna"), Some("two")),
            (Some("Luna"), None),
            (None, None),
        ] {
            let mut next = grant(LATER);
            next.user.display_name = name.map(str::to_owned);
            next.user.avatar_url = url.map(str::to_owned);
            keeper.apply_renewal(next, "r1".into()).unwrap();
            let super::News::Profile(updated, _) = changes.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(updated.display_name.as_deref(), name);
            assert_eq!(updated.avatar_url.as_deref(), url);
        }
        keeper.apply_renewal(grant(LATER), "r1".into()).unwrap();
        assert!(changes.try_recv().is_err());
        for provider in [Some("google"), Some("github"), Some("email"), None] {
            let mut next = grant(LATER);
            next.user.login_provider = provider.map(str::to_owned);
            keeper.apply_renewal(next, "r1".into()).unwrap();
            let super::News::Profile(updated, _) = changes.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(updated.login_provider.as_deref(), provider);
        }
    }

    #[test]
    fn optional_profile_fields_accept_legacy_and_blank_data() {
        for (fields, expected) in [
            ("", "demo"),
            (r#","display_name":null,"avatar_url":null"#, "demo"),
            (r#","display_name":"   ""#, "demo"),
            (r#","display_name":" Luna Pérez ""#, "Luna Pérez"),
        ] {
            let user: User = serde_json::from_str(&format!(r#"{{"id":"u","username":"demo"{fields}}}"#)).unwrap();
            let (notify, _) = notifier();
            let session = Session::start(
                "https://example.invalid",
                user,
                String::new(),
                Some(("a".into(), LATER)),
                false,
                notify,
            );
            assert_eq!(session.display_name(), expected);
            assert!(session.photo().is_none());
            assert_eq!(session.profile_url(), "https://example.invalid/@demo");
        }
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
        assert_eq!(session.profile_url(), format!("{origin}/@renamed"));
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
    fn a_failed_rotation_keeps_the_new_token_and_recovers_on_the_next_renewal() {
        let (origin, web) = fake_web(&[("200 OK", RENEWED), ("200 OK", &RENEWED.replace("r2", "r3"))]);
        store::save(&origin, &saved("r1")).unwrap();
        let (notify, _) = notifier();
        let (news, changes) = std::sync::mpsc::channel();
        let mut keeper = super::Keeper {
            origin: origin.clone(),
            user: grant(LATER).user,
            photo: Default::default(),
            refresh_token: "r1".into(),
            access_token: String::new(),
            expires_at: 0,
            saved: true,
            offline: false,
            pending_from: None,
            renewal: Default::default(),
            signed_out: Default::default(),
            news,
            notify,
        };
        keychain::fail_next_write(&origin);
        keeper.renew().unwrap();
        assert!(matches!(changes.try_recv(), Ok(super::News::Saved(false))));
        assert_eq!(store::load(&origin).unwrap().unwrap().refresh_token, "r1");
        keeper.renew().unwrap();
        assert!(
            changes
                .try_iter()
                .any(|event| matches!(event, super::News::Saved(true)))
        );
        assert_eq!(store::load(&origin).unwrap().unwrap().refresh_token, "r3");
        assert_eq!(body(&web.join().unwrap()[1]), REFRESH_R1.replace("r1", "r2"));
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
        // A local account change should end the session before any network request.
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

#[test]
fn renewal_and_restart_are_mutually_exclusive() {
    let flag = Arc::default();
    let guard = RenewalGuard::acquire(&flag).unwrap();
    assert!(RenewalGuard::acquire(&flag).is_none());
    drop(guard);
    assert!(RenewalGuard::acquire(&flag).is_some());
}
