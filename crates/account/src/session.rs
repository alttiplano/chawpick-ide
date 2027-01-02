pub(crate) mod controls;
pub(crate) mod local;
pub(crate) mod notes;
mod sign_out;

pub use local::RestoreError;
pub use sign_out::SignOut;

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

// Check for a local sign-out in other processes without polling the keychain or repainting.
const NAP: Duration = Duration::from_secs(2);

// ----------------------------- MARK: Session handle

/// Dropping the session stops renewal without signing out. Tokens stay on the worker.
pub struct Session {
    origin: String,
    user: Box<User>,
    photo: Photo,
    profile: String,
    saved: bool,
    login: Option<local::Login>,
    notify: Notify,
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
    Access(Sender<String>),
    SignOut,
    RetryNow,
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
        let mut saved = Saved {
            login: [0; 16],
            user_id: grant.user.id.clone(),
            username: grant.user.username.clone(),
            refresh_token: grant.refresh_token.clone(),
        };
        let login = local::begin(origin, &mut saved);
        let access = Some((grant.access_token, grant.expires_at));
        Self::start(origin, grant.user, grant.refresh_token, access, login, notify)
    }

    fn resume(origin: &str, saved: Saved, notify: Notify) -> Self {
        let user = User {
            id: saved.user_id,
            username: saved.username,
            display_name: None,
            avatar_url: None,
            login_provider: None,
        };
        Self::start(origin, user, saved.refresh_token, None, Some(saved.login), notify)
    }

    fn start(
        origin: &str,
        user: User,
        refresh_token: String,
        access: Option<(String, u64)>,
        login: Option<local::Login>,
        notify: Notify,
    ) -> Self {
        let saved = login.is_some();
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
            login,
            offline: false,
            signed_out: Arc::clone(&signed_out),
            news: outbox,
            notify: notify.clone(),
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
            login,
            notify,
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

    /// Wakes the renewal worker promptly when general connectivity returns.
    pub fn retry_now(&self) {
        if self.offline {
            let _ = self.orders.send(Order::RetryNow);
        }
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
    pub fn sign_out(self) -> SignOut {
        // Queue logout first so an in-flight renewal can distinguish sign-out from rejection.
        let _ = self.orders.send(Order::SignOut);
        SignOut::start(self)
    }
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
    found: Receiver<Result<Option<Session>, RestoreError>>,
}

impl Restore {
    /// The callback wakes the UI for both restoration and later session changes.
    pub fn start(origin: &str, notify: impl Fn() + Send + Sync + 'static) -> Self {
        let notify: Notify = Arc::new(notify);
        let origin = origin.to_owned();
        let (send, found) = mpsc::channel();
        let _ = thread::Builder::new().name("restore".to_owned()).spawn(move || {
            let result = local::restore(&origin);
            let cleanup = matches!(result, Ok(None));
            let session = result.map(|saved| saved.map(|saved| Session::resume(&origin, saved, Arc::clone(&notify))));
            if send.send(session).is_ok() {
                notify();
            }
            if cleanup {
                local::retry_cleanup(&origin);
            }
        });
        Self { found }
    }

    /// None while pending. Only a successful empty lookup means sign-in is required.
    pub fn poll(&self) -> Option<Result<Option<Session>, RestoreError>> {
        match self.found.try_recv() {
            Ok(session) => Some(session),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(RestoreError::Storage)),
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
    login: Option<local::Login>,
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
            let mut access = None;
            match orders.recv_timeout(Duration::from_secs(due.saturating_sub(now())).min(NAP)) {
                Ok(Order::Access(reply)) => access = Some(reply),
                Ok(Order::SignOut) => {
                    let _ = self.logout();
                    return;
                }
                Ok(Order::RetryNow) => {
                    if self.offline {
                        due = now();
                        retry = FIRST_RETRY;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.login.is_some_and(|id| !local::current(&self.origin, id)) {
                self.end(orders);
                return;
            }
            if now() < due {
                self.provide_access(access);
                continue;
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
                    self.end(orders);
                    return;
                }
                Err(_) => {
                    self.set_offline(true);
                    let due = now() + retry;
                    retry = (retry * 2).min(MAX_RETRY);
                    due
                }
            };
            self.provide_access(access);
        }
    }

    // A restored session must renew before the first request. Never wait for HTTP
    // on this thread outside the existing renewal and logout paths.
    fn provide_access(&self, reply: Option<Sender<String>>) {
        if let Some(reply) = reply
            && !self.offline
            && self.expires_at > now()
            && !self.access_token.is_empty()
        {
            let _ = reply.send(self.access_token.clone());
        }
    }

    // Local sign-out may have overtaken the worker during a renewal or a state check.
    fn end(&mut self, orders: &Receiver<Order>) {
        if orders.try_iter().any(|order| matches!(order, Order::SignOut)) {
            let _ = self.logout();
        } else {
            self.tell(News::Ended);
        }
    }

    // A rejection ends the session. Other errors keep it alive for retry.
    fn renew(&mut self) -> Result<(), Error> {
        if let Some(login) = self.login {
            // Another window may have rotated the token or signed out.
            match store::load(&self.origin) {
                Ok(Some(saved)) if saved.user_id == self.user.id && saved.login == login => {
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
                if let Some(login) = self.login {
                    local::reject(&self.origin, login, self.pending_from.as_ref().unwrap_or(&from));
                }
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
        let Some(login) = self.login else { return Ok(true) };
        if *signed_out {
            return Ok(true);
        }
        let Ok(_lock) = local::credentials(&self.origin) else {
            return Ok(false);
        };
        if !local::current(&self.origin, login) {
            return Err(Error::Rejected);
        }
        match store::load(&self.origin) {
            Ok(Some(saved)) if saved.user_id == self.user.id && saved.login == login => {
                if saved.refresh_token == from {
                    let renewed = Saved {
                        login,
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
    use std::sync::mpsc::Receiver;

    use super::{MIN_GAP, Restore, Session, local, now, renew_at};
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
            login: [0; 16],
            user_id: "u".to_owned(),
            username: "zorin".to_owned(),
            refresh_token: refresh_token.to_owned(),
        }
    }

    fn restored(origin: &str) -> Option<Session> {
        let (notify, news) = notifier();
        found(&Restore::start(origin, move || notify()), &news)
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
                return found.unwrap();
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
            login: [0; 16],
            user_id: "v".to_owned(),
            username: "other".to_owned(),
            refresh_token: "r9".to_owned(),
        }
    }

    #[test]
    fn note_index_uses_authenticated_pages_and_rejects_partial_or_looping_results() {
        let entries: Vec<_> = (1..=50)
            .map(|n| {
                serde_json::json!({
                    "note_id":format!("{n:032x}"),"name":"Title","version":1,"revision":n
                })
            })
            .collect();
        let cursor = format!("{:032x}", 50);
        let page = serde_json::json!({"notes":entries,"next":cursor}).to_string();
        let broken = serde_json::json!({"notes":entries,"next":entries[0]["note_id"]}).to_string();
        let (origin, server) = fake_web(&[
            ("200 OK", &page),
            ("200 OK", r#"{"notes":[],"next":null}"#),
            ("200 OK", &page),
            ("200 OK", &broken),
            ("200 OK", r#"{"notes":[]}"#),
            (
                "200 OK",
                r#"{"notes":[{"note_id":"../","name":"","version":1,"revision":1}],"next":null}"#,
            ),
            ("503 Unavailable", "{}"),
        ]);
        let session = Session::begin(&origin, grant(now() + 3600), notifier().0);
        let client = session.sync_client();
        assert!(matches!(client.note_page(Some("../")), Err(crate::SyncError::Invalid)));
        let first = client.note_page(None).unwrap();
        assert_eq!(first.notes.len(), 50);
        assert_eq!(first.next.as_deref(), Some(cursor.as_str()));
        let last = client.note_page(first.next.as_deref()).unwrap();
        assert!(last.notes.is_empty() && last.next.is_none());
        for after in [Some(cursor.as_str()), None, None, None] {
            assert!(matches!(client.note_page(after), Err(crate::SyncError::Invalid)));
        }
        assert!(matches!(client.note_page(None), Err(crate::SyncError::Unavailable)));
        let calls = server.join().unwrap();
        assert!(calls[0].starts_with("GET /api/v1/notes HTTP/1.1"));
        assert!(calls[1].starts_with(&format!("GET /api/v1/notes?after={cursor} HTTP/1.1")));
        assert!(calls.iter().all(|request| bearer(request) == "a1"));
    }

    #[test]
    fn login_download_streams_changes_across_pages_skipping_current_and_dirty_notes() {
        use std::sync::atomic::AtomicBool;
        let entry = |n| serde_json::json!({"note_id":format!("{n:032x}"),"version":1,"name":"Example","revision":2});
        let first = serde_json::json!({"notes":(1..=50).map(entry).collect::<Vec<_>>(),"next":format!("{:032x}",50)})
            .to_string();
        let second = serde_json::json!({"notes":[entry(51)],"next":null}).to_string();
        let body = |n| {
            let mut row = entry(n);
            row["body"] = serde_json::json!("text");
            row.to_string()
        };
        let (origin, server) = fake_web(&[
            ("200 OK", &first),
            ("200 OK", &body(50)),
            ("200 OK", &second),
            ("200 OK", &body(51)),
            ("200 OK", &second),
            ("503 Unavailable", "{}"),
            ("200 OK", r#"{"notes":[],"next":null}"#),
        ]);
        let session = Session::begin(&origin, grant(now() + 3600), notifier().0);
        let client = session.sync_client();
        let known = (1..=50)
            .map(|n| {
                (
                    format!("{n:032x}"),
                    match n {
                        1 => None,
                        50 => Some(1),
                        _ => Some(2),
                    },
                )
            })
            .collect();
        let mut received = Vec::new();
        let stop = AtomicBool::new(false);
        client
            .download_notes(&known, &stop, |note, base| {
                received.push((note.note_id, base));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            received,
            [(format!("{:032x}", 50), Some(1)), (format!("{:032x}", 51), None)]
        );
        assert_eq!(
            client.download_notes(&known, &stop, |_, _| panic!()),
            Err(crate::SyncError::Unavailable)
        );
        assert!(client.download_notes(&known, &stop, |_, _| panic!()).is_ok());
        assert!(
            client
                .download_notes(&known, &AtomicBool::new(true), |_, _| panic!())
                .is_err()
        );
        let calls = server.join().unwrap();
        assert_eq!(calls.len(), 7);
        assert!(
            calls
                .iter()
                .all(|request| request.starts_with("GET ") && bearer(request) == "a1")
        );
    }

    #[test]
    fn note_uploads_use_only_the_clicked_note_and_conditional_revision() {
        use crate::SyncError;
        let id = "0123456789abcdef0123456789abcdef";
        let (origin, server) = fake_web(&[
            ("200 OK", r#"{"revision":1}"#),
            ("200 OK", r#"{"revision":2}"#),
            ("409 Conflict", r#"{"error":"revision_conflict","revision":3}"#),
            (
                "200 OK",
                r#"{"note_id":"0123456789abcdef0123456789abcdef","version":1,"name":"A","body":"Remote","revision":3}"#,
            ),
            ("503 Unavailable", "{}"),
        ]);
        let session = Session::begin(&origin, grant(now() + 3600), notifier().0);
        let client = session.sync_client();
        assert_eq!(client.upload_note("../", 0, "A", ""), Err(SyncError::Invalid));
        assert_eq!(
            client.upload_note(id, 0, "A", &"\n".repeat(550_000)),
            Err(SyncError::Invalid)
        );
        assert_eq!(client.upload_note(id, 0, "A", "One"), Ok(1));
        assert_eq!(client.upload_note(id, 1, "A", "Two"), Ok(2));
        assert_eq!(client.upload_note(id, 2, "A", "Three"), Err(SyncError::Conflict));
        assert_eq!(client.download_note(id).unwrap().body, "Remote");
        assert_eq!(client.upload_note(id, 2, "A", "Three"), Err(SyncError::Unavailable));
        let requests = server.join().unwrap();
        for (index, request) in requests.iter().enumerate() {
            assert_eq!(bearer(request), "a1");
            let method = if index == 3 { "GET" } else { "PUT" };
            assert!(request.starts_with(&format!("{method} /api/v1/notes/{id} HTTP/1.1")));
        }
        let payload = |index: usize| serde_json::from_str::<serde_json::Value>(&body(&requests[index])).unwrap();
        assert_eq!(payload(0), serde_json::json!({"version":1,"name":"A","body":"One"}));
        assert_eq!(
            payload(1),
            serde_json::json!({"version":1,"name":"A","body":"Two","base_revision":1})
        );
    }

    #[test]
    fn controls_on_restore_wait_for_the_rotated_access_token() {
        let (origin, web) = fake_web(&[
            ("200 OK", RENEWED),
            ("200 OK", r#"{"revision":3,"controls":{"version":2}}"#),
        ]);
        store::save(&origin, &saved("r1")).unwrap();
        let session = Session::resume(&origin, saved("r1"), notifier().0);
        assert_eq!(session.sync_client().download().unwrap().0, 3);
        let requests = web.join().unwrap();
        assert_eq!(body(&requests[0]), REFRESH_R1);
        assert_eq!(bearer(&requests[1]), "a2");
    }

    #[test]
    fn controls_use_the_active_bearer_and_one_conditional_snapshot() {
        let (origin, server) = fake_web(&[
            ("200 OK", r#"{"revision":0,"controls":null}"#),
            ("200 OK", r#"{"revision":1}"#),
            ("200 OK", r#"{"revision":2}"#),
            ("409 Conflict", "{}"),
        ]);
        let session = Session::begin(&origin, grant(now() + 3600), notifier().0);
        let value = serde_json::json!({"version":2, "panel.left":null});
        assert_eq!(session.sync_client().download(), Ok((0, serde_json::Value::Null)));
        assert_eq!(session.sync_client().upload(0, &value), Ok(1));
        assert_eq!(session.sync_client().upload(1, &value), Ok(2));
        assert_eq!(session.sync_client().upload(1, &value), Err(crate::SyncError::Conflict));
        let requests = server.join().unwrap();
        for (i, request) in requests.iter().enumerate() {
            assert_eq!(bearer(request), "a1");
            let method = if i == 0 { "GET" } else { "PUT" };
            assert!(request.starts_with(&format!("{method} /api/v1/settings/ide/controls HTTP/1.1")));
            if i > 0 {
                let payload: serde_json::Value = serde_json::from_str(&body(request)).unwrap();
                assert_eq!(payload["controls"], value);
                assert_eq!(
                    payload.get("base_revision").and_then(|n| n.as_u64()),
                    (i > 1).then_some(1)
                );
                assert!(payload.get("user_id").is_none());
            }
        }
    }

    #[test]
    fn controls_do_not_treat_errors_as_an_empty_account_or_end_the_session() {
        use crate::SyncError::{Invalid, Unavailable};
        let (origin, server) = fake_web(&[
            ("404 Not Found", ""),
            ("401 Unauthorized", ""),
            ("200 OK", "{}"),
            ("200 OK", r#"{"revision":2,"controls":null}"#),
            ("200 OK", r#"{"revision":1}"#),
        ]);
        let mut session = Session::begin(&origin, grant(now() + 3600), notifier().0);
        for reason in [Unavailable, Unavailable, Invalid, Invalid] {
            assert_eq!(session.sync_client().download(), Err(reason));
        }
        assert_eq!(session.sync_client().upload(1, &serde_json::json!({})), Err(Invalid));
        assert!(!session.has_ended());
        assert!(!session.is_offline());
        server.join().unwrap();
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
            login: None,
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
                None,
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
        let session = Session::begin(&origin, grant(LATER), notify);
        assert!(session.is_saved());
        assert_eq!(
            store::load(&origin).unwrap(),
            Some(Saved {
                login: session.login.unwrap(),
                ..saved("r1")
            })
        );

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
            login: [0; 16],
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
    fn rejection_protects_rotated_tokens_and_blocks_restore_if_the_keychain_locks() {
        let origin = closed_origin();
        store::save(&origin, &saved("newer")).unwrap();
        local::reject(&origin, [0; 16], "old");
        assert_eq!(local::restore(&origin).unwrap(), Some(saved("newer")));
        keychain::remove_for(&origin);
        local::reject(&origin, [0; 16], "newer");
        keychain::unlock(&origin);
        assert!(restored(&origin).is_none());
    }

    #[test]
    fn restored_account_recovers_after_a_temporary_web_failure() {
        let (origin, web) = fake_web(&[("503 Service Unavailable", ""), ("200 OK", RENEWED)]);
        drop(Session::begin(&origin, grant(LATER), notifier().0));
        let mut session = restored(&origin).unwrap();
        assert!(eventually(|| !session.has_ended() && session.is_offline()));
        assert_eq!(session.username(), "zorin");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(super::FIRST_RETRY) + PATIENCE;
        while session.is_offline() {
            assert!(!session.has_ended());
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(session.username(), "renamed");
        assert_eq!(web.join().unwrap().len(), 2);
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
            login: Some([0; 16]),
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
        assert!(local::delete(&origin, "u", [0; 16]));
        assert_eq!(store::load(&origin).unwrap(), Some(other_account()));

        store::save(&origin, &saved("r1")).unwrap();
        assert!(local::delete(&origin, "u", [0; 16]));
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
        assert!(store::load(&origin).unwrap().is_some());

        session.sign_out();
        assert!(eventually(|| store::load(&origin).unwrap().is_none()));
    }

    #[test]
    fn closing_the_window_normally_keeps_the_login_for_offline_use() {
        let origin = closed_origin();
        drop(Session::begin(&origin, grant(LATER), notifier().0));
        let mut recovered = restored(&origin).unwrap();
        assert!(eventually(|| !recovered.has_ended() && recovered.is_offline()));
        assert_eq!(recovered.username(), "zorin");
    }

    #[test]
    fn immediate_exit_with_a_locked_keychain_blocks_restore_and_retries_cleanup() {
        let origin = closed_origin();
        let session = Session::begin(&origin, grant(LATER), notifier().0);
        keychain::remove_for(&origin);
        drop(session.sign_out());
        assert!(restored(&origin).is_none());
        keychain::unlock(&origin);
        assert!(restored(&origin).is_none());
        assert!(eventually(|| store::load(&origin).unwrap().is_none()));
    }

    #[test]
    fn marker_is_durable_before_keychain_cleanup_or_the_web_response() {
        let (web, origin) = hand_web();
        let session = Session::begin(&origin, grant(LATER), notifier().0);
        let guard = local::credentials(&origin).unwrap();
        let mut task = session.sign_out();
        let (request, _) = web.accept().unwrap();
        read_request(&request);
        assert!(eventually(|| task.poll() == Some(true)));
        assert!(store::load(&origin).unwrap().is_some());
        assert!(restored(&origin).is_none());
        drop(guard);
        answer(&request, "200 OK", r#"{"ok":true}"#);
        assert!(eventually(|| store::load(&origin).unwrap().is_none()));
    }

    #[test]
    fn offline_windows_notice_a_local_sign_out_even_when_the_keychain_is_locked() {
        let origin = closed_origin();
        let first = Session::begin(&origin, grant(LATER), notifier().0);
        let mut second = restored(&origin).unwrap();
        assert!(eventually(|| !second.has_ended() && second.is_offline()));
        keychain::remove_for(&origin);
        drop(first.sign_out());
        assert!(eventually(|| second.has_ended()));
        keychain::unlock(&origin);
        assert!(restored(&origin).is_none());
    }

    #[test]
    fn old_window_and_cleanup_cannot_remove_a_new_login_for_the_same_user() {
        let origin = closed_origin();
        let old = Session::begin(&origin, grant(LATER), notifier().0);
        let mut grant = grant(LATER);
        grant.refresh_token = "new-login".into();
        let new = Session::begin(&origin, grant, notifier().0);
        assert_ne!(old.login, new.login);
        let mut task = old.sign_out();
        assert!(eventually(|| task.poll() == Some(true)));
        local::retry_cleanup(&origin);
        assert_eq!(restored(&origin).unwrap().login, new.login);
        assert_eq!(store::load(&origin).unwrap().unwrap().refresh_token, "new-login");
    }

    #[test]
    fn a_late_renewal_cannot_undo_a_sign_out_when_deletion_failed() {
        let (mut session, origin) = renew_while(|origin| {
            keychain::remove_for(origin);
            local::close(origin, [0; 16]).unwrap();
        });
        assert!(session.has_ended());
        keychain::unlock(&origin);
        assert_eq!(store::load(&origin).unwrap(), Some(saved("r1")));
        assert!(restored(&origin).is_none());
    }

    #[test]
    fn explicit_login_after_sign_out_works_and_ignores_delayed_cleanup() {
        let origin = closed_origin();
        let first = Session::begin(&origin, grant(LATER), notifier().0);
        keychain::remove_for(&origin);
        drop(first.sign_out());
        keychain::unlock(&origin);
        let second = Session::begin(&origin, grant(LATER), notifier().0);
        local::retry_cleanup(&origin);
        assert_eq!(restored(&origin).unwrap().login, second.login);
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
    fn restore_distinguishes_a_missing_entry_from_a_locked_keychain() {
        keychain::remove_for("https://restore-no-keychain.test");
        for origin in ["https://restore-empty.test", "https://restore-no-keychain.test"] {
            let (notify, news) = notifier();
            let restore = Restore::start(origin, move || notify());
            news.recv_timeout(PATIENCE).unwrap();
            let result = restore.poll().unwrap();
            if origin == "https://restore-empty.test" {
                assert!(matches!(result, Ok(None)));
            } else {
                assert!(matches!(result, Err(super::RestoreError::Keychain)));
            }
        }
    }

    #[test]
    fn retry_now_wakes_an_offline_session_without_waiting_for_backoff() {
        let (origin, web) = fake_web(&[
            ("503 Service Unavailable", ""),
            ("503 Service Unavailable", ""),
            ("200 OK", RENEWED),
        ]);
        drop(Session::begin(&origin, grant(LATER), notifier().0));
        let mut session = restored(&origin).unwrap();
        assert!(eventually(|| !session.has_ended() && session.is_offline()));

        // A second 503 keeps the session in reconnecting state.
        session.retry_now();
        std::thread::sleep(std::time::Duration::from_millis(120));
        assert!(!session.has_ended() && session.is_offline());

        // Once the server recovers, retry_now completes promptly without waiting 10+ seconds.
        let started = std::time::Instant::now();
        session.retry_now();
        assert!(eventually(|| !session.has_ended() && !session.is_offline()));
        assert!(started.elapsed() < std::time::Duration::from_secs(super::FIRST_RETRY));
        assert_eq!(session.username(), "renamed");
        assert_eq!(web.join().unwrap().len(), 3);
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
