use super::*;
use crate::store::keychain;
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Default)]
struct Fake {
    replies: VecDeque<Result<Value, Error>>,
    calls: Vec<&'static str>,
    waits: Vec<u64>,
    time: u64,
    cancel_after: Option<usize>,
}

impl Fake {
    fn new(replies: impl IntoIterator<Item = Value>) -> Self {
        Self {
            replies: replies.into_iter().map(Ok).collect(),
            ..Self::default()
        }
    }
    fn run(&mut self, key: &str) -> Result<String, Error> {
        connect(self, key, |code| {
            assert_eq!(code, "DEMO-ONLY");
            Ok(())
        })
        .map(|user| user.login)
    }
}

impl Runtime for Fake {
    fn elapsed(&self) -> Duration {
        Duration::from_secs(self.time)
    }
    fn now(&self) -> u64 {
        self.time
    }
    fn wait(&mut self, duration: Duration) -> Result<(), Error> {
        if self.cancel_after == Some(self.calls.len()) {
            return Err(Error::Cancelled);
        }
        if !duration.is_zero() {
            self.waits.push(duration.as_secs());
            self.time += duration.as_secs();
        }
        Ok(())
    }
    fn request<T: DeserializeOwned>(&mut self, request: Request<'_>) -> Result<T, Error> {
        self.calls.push(match request {
            Request::Installations("original", 1) => "installations",
            Request::Installations("original", 2) => "more installations",
            Request::Repositories("original", 7, 1) => "repositories",
            Request::Repositories("original", 7, 2) => "more repositories",
            Request::Device => "device",
            Request::Poll("fake") => "poll",
            Request::Refresh("second") => "rotate again",
            Request::Refresh("first") => "rotate",
            Request::User("original") => "user",
            Request::User("rotated") => "renewed user",
            _ => panic!("unexpected request"),
        });
        serde_json::from_value(self.replies.pop_front().expect("unexpected request")?).map_err(|_| Error::Malformed)
    }
}

fn device() -> Value {
    json!({"device_code":"fake","user_code":"DEMO-ONLY","expires_in":90,"interval":5})
}
fn grant() -> Value {
    json!({"access_token":"original","refresh_token":"first","expires_in":100,"refresh_token_expires_in":500})
}
fn rotated() -> Value {
    json!({"access_token":"rotated","refresh_token":"second","expires_in":100,"refresh_token_expires_in":500})
}
fn user() -> Value {
    json!({"id":42,"login":"demo"})
}
fn seed(key: &str) {
    assert_eq!(Fake::new([device(), grant(), user()]).run(key).unwrap(), "demo");
}

#[test]
fn waits_for_consent_then_honors_each_slowdown_and_verifies_identity() {
    let mut fake = Fake::new([
        device(),
        json!({"error":"authorization_pending"}),
        json!({"error":"slow_down"}),
        json!({"error":"slow_down","interval":18}),
        grant(),
        user(),
    ]);
    assert_eq!(fake.run("github-wait").unwrap(), "demo");
    assert_eq!(fake.waits, [5, 5, 10, 18]);
    assert_eq!(fake.calls, ["device", "poll", "poll", "poll", "poll", "user"]);
}

#[test]
fn errors_and_cancellation_leave_no_new_account() {
    for (reply, expected) in [
        (json!({"error":"access_denied"}), Error::Denied),
        (json!({"error":"expired_token"}), Error::Expired),
        (json!({"error":"incorrect_client_credentials"}), Error::Configuration),
        (json!({}), Error::Malformed),
    ] {
        assert_eq!(Fake::new([device(), reply]).run("github-fail"), Err(expected));
    }
    let mut short = device();
    short["expires_in"] = json!(3);
    let mut fake = Fake::new([short]);
    assert_eq!(fake.run("github-fail"), Err(Error::Expired));
    assert_eq!(fake.waits, [3]);
    for n in 1..=3 {
        let mut fake = Fake::new([device(), grant(), user()]);
        fake.cancel_after = Some(n);
        assert_eq!(fake.run("github-fail"), Err(Error::Cancelled));
        assert!(keychain::get("github-fail").unwrap().is_none());
    }
    let mut fake = Fake::new([device()]);
    assert_eq!(
        connect(&mut fake, "github-fail", |_| Err(Error::Cancelled)).map(|_| ()),
        Err(Error::Cancelled)
    );
}

#[test]
fn offline_and_timeout_can_retry_without_reusing_an_old_code() {
    let mut fake = Fake::new([device()]);
    fake.replies.extend([Err(Error::Network), Err(Error::Timeout)]);
    assert_eq!(fake.run("github-retry"), Err(Error::Network));
    assert_eq!(fake.run("github-retry"), Err(Error::Timeout));
    fake.replies.extend([device(), grant(), user()].map(Ok));
    assert!(fake.run("github-retry").is_ok());
    assert_eq!(fake.calls, ["device", "poll", "device", "device", "poll", "user"]);
}

#[test]
fn restart_and_rotation_keep_both_tokens_and_profiles_isolated() {
    let origin = "https://github-profile.test";
    let key = storage::key(origin, "one");
    keychain::set(origin, "untouched").unwrap();
    seed(&key);
    assert!(keychain::get(&storage::key(origin, "two")).unwrap().is_none());
    assert_eq!(keychain::get(origin).unwrap().unwrap(), "untouched");
    let mut fake = Fake::new([user(), rotated(), user(), user(), rotated(), user()]);
    for time in [10, 50, 55, 100] {
        fake.time = time;
        assert_eq!(fake.run(&key).unwrap(), "demo");
    }
    assert_eq!(
        fake.calls,
        [
            "user",
            "rotate",
            "renewed user",
            "renewed user",
            "rotate again",
            "renewed user"
        ]
    );
}

#[test]
fn interrupted_rotation_persists_new_pair_before_retry() {
    let key = "github-interrupted";
    seed(key);
    let mut fake = Fake::new([rotated(), user()]);
    fake.time = 100;
    fake.cancel_after = Some(1);
    assert_eq!(fake.run(key), Err(Error::Cancelled));
    fake.cancel_after = None;
    assert!(fake.run(key).is_ok());
    assert_eq!(fake.calls, ["rotate", "renewed user"]);
}

#[test]
fn rejected_expired_or_mismatched_grants_require_new_consent() {
    let key = "github-rejected";
    for (time, reply) in [
        (100, json!({"error":"bad_refresh_token"})),
        (600, json!({})),
        (15, json!({"id":99,"login":"other"})),
    ] {
        seed(key);
        let mut fake = Fake::new([reply]);
        fake.time = time;
        assert_eq!(fake.run(key), Err(Error::Reauthorize));
        assert!(keychain::get(key).unwrap().is_none());
    }
}

#[test]
fn storage_failures_are_explicit() {
    let key = "github-locked";
    keychain::remove_for(key);
    assert_eq!(Fake::default().run(key), Err(Error::Storage));
    keychain::unlock(key);
    keychain::fail_next_write(key);
    assert_eq!(Fake::new([device(), grant(), user()]).run(key), Err(Error::Storage));
    assert!(keychain::get(key).unwrap().is_none());
}

#[test]
fn two_windows_renew_only_once() {
    let key = "github-windows";
    seed(key);
    let windows = [(); 2].map(|_| {
        std::thread::spawn(move || {
            let mut fake = Fake::new([
                json!({
                    "access_token":"rotated","refresh_token":"second","expires_in":100,
                    "refresh_token_expires_in":500,"id":42,"login":"demo"
                }),
                user(),
            ]);
            fake.time = 100;
            assert_eq!(fake.run(key).unwrap(), "demo");
            fake.calls
        })
    });
    let calls = windows.map(|thread| thread.join().unwrap()).concat();
    assert_eq!(calls.iter().filter(|&&call| call == "rotate").count(), 1);
    assert_eq!(calls.iter().filter(|&&call| call == "renewed user").count(), 2);
}

#[test]
fn github_access_is_bound_to_verified_identity_expiry_and_destination() {
    let key = "github-publication";
    let url = "https://github.com/demo/project.git";
    let access = || GitAccess::new(key.into(), 42, url.into());
    seed(key);
    assert_eq!(access().run(url, |_| ()), Err(Error::Reauthorize));
    let mut current = Fake::new([device(), grant(), user()]);
    current.time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    keychain::delete(key).unwrap();
    current.run(key).unwrap();
    assert_eq!(
        access().run("https://github.com/demo/other.git", |_| ()),
        Err(Error::Configuration)
    );
    assert_eq!(
        GitAccess::new(key.into(), 7, url.into()).run(url, |_| ()),
        Err(Error::Reauthorize)
    );
    access()
        .run(url, |authorize| {
            let mut cmd = std::process::Command::new("git");
            authorize(&mut cmd);
            assert_eq!(cmd.get_args().count(), 0);
            let vars = cmd.get_envs().collect::<std::collections::HashMap<_, _>>();
            let value = |name: &str| {
                vars.get(std::ffi::OsStr::new(name))
                    .copied()
                    .flatten()
                    .unwrap()
                    .to_str()
                    .unwrap()
            };
            assert_eq!(value("GIT_CONFIG_KEY_1"), format!("http.{url}.extraHeader"));
            assert!(value("GIT_CONFIG_VALUE_0").is_empty());
            assert!(value("GIT_CONFIG_VALUE_1").starts_with("Authorization: Basic "));
        })
        .unwrap();
}

fn installation_list(selection: &str) -> Value {
    json!({"total_count":1,"installations":[{
        "id":7,"account":{"login":"Demo","id":42},"target_type":"User",
        "permissions":{"contents":"write"},"repository_selection":selection,
        "html_url":"https://untrusted.invalid/"
    }]})
}

fn repos(name: &str, write: bool) -> Value {
    json!({"total_count":1,"repositories":[{"full_name":name,"permissions":{"push":write}}]})
}

fn check_setup(fake: &mut Fake, key: &str, shown: &mut Vec<String>) -> Result<(), Error> {
    installation::wait(
        fake,
        key,
        &User {
            login: "demo".into(),
            id: 42,
        },
        "https://github.com/demo/project.git",
        |setup| {
            assert_eq!(setup.repository(), "demo/project");
            shown.push(setup.url().to_owned());
            Ok(())
        },
    )
}

#[test]
fn github_missing_installation_opens_once_then_resumes_after_selection() {
    let key = "github-install";
    seed(key);
    let missing = json!({"total_count":0,"installations":[]});
    let mut fake = Fake::new([
        missing.clone(),
        missing,
        installation_list("selected"),
        repos("DEMO/Project", true),
    ]);
    let mut shown = vec![];
    check_setup(&mut fake, key, &mut shown).unwrap();
    assert_eq!(shown, ["https://github.com/apps/chawpick/installations/new"]);
    assert_eq!(fake.waits, [5, 10]);
}

#[test]
fn github_new_repo_opens_existing_settings_and_checks_paginated_results() {
    let key = "github-selection";
    seed(key);
    let mut first = installation_list("selected");
    first["total_count"] = json!(2);
    first["installations"][0]["account"]["login"] = json!("other");
    let mut others = repos("demo/previous", true);
    others["total_count"] = json!(2);
    let mut fake = Fake::new([
        first,
        installation_list("selected"),
        repos("demo/previous", true),
        installation_list("selected"),
        others,
        repos("demo/project", true),
    ]);
    let mut shown = vec![];
    check_setup(&mut fake, key, &mut shown).unwrap();
    assert_eq!(shown, ["https://github.com/settings/installations/7"]);
    assert!(fake.calls.contains(&"more installations") && fake.calls.contains(&"more repositories"));
}

#[test]
fn github_granted_or_denied_access_does_not_prompt_again() {
    let key = "github-permissions";
    seed(key);
    let mut shown = vec![];
    let mut suspended = installation_list("all");
    suspended["installations"][0]["suspended_at"] = json!("suspended");
    let mut readonly = installation_list("all");
    readonly["installations"][0]["permissions"]["contents"] = json!("read");
    for (replies, expected) in [
        (vec![installation_list("all")], Ok(())),
        (vec![installation_list("selected"), repos("demo/project", true)], Ok(())),
        (
            vec![installation_list("selected"), repos("demo/project", false)],
            Err(Error::WriteDenied),
        ),
        (vec![suspended], Err(Error::Suspended)),
        (vec![readonly], Err(Error::WriteDenied)),
        (vec![json!({"installations":[],"total_count":1})], Err(Error::Malformed)),
    ] {
        assert_eq!(check_setup(&mut Fake::new(replies), key, &mut shown), expected);
        assert!(shown.is_empty());
    }
}

#[test]
fn github_setup_stops_on_cancel_timeout_or_network_error() {
    let key = "github-stop";
    seed(key);
    let mut shown = vec![];
    let missing = json!({"total_count":0,"installations":[]});
    let mut fake = Fake::new([missing.clone()]);
    fake.cancel_after = Some(1);
    assert_eq!(check_setup(&mut fake, key, &mut shown), Err(Error::Cancelled));
    assert!(shown.is_empty());
    let mut fake = Fake::new(std::iter::repeat_n(missing, 24));
    assert_eq!(check_setup(&mut fake, key, &mut shown), Err(Error::SetupTimeout));
    assert_eq!(shown.len(), 1);
    assert_eq!(fake.time, 300);
    let mut fake = Fake::default();
    fake.replies.push_back(Err(Error::Network));
    assert_eq!(check_setup(&mut fake, key, &mut shown), Err(Error::Network));
    assert_eq!(shown.len(), 1);
}

#[cfg(debug_assertions)]
#[test]
fn github_forget_is_local_and_profile_specific() {
    let origin = "https://github-forget.test";
    let key = storage::key(origin, "first");
    let other = storage::key(origin, "other");
    seed(&key);
    seed(&other);
    keychain::set(origin, "untouched").unwrap();
    let mut fake = Fake::default();
    keychain::fail_next_write(&key);
    assert_eq!(storage::forget(&mut fake, &key), Err(Error::Storage));
    assert!(keychain::get(&key).unwrap().is_some());
    storage::forget(&mut fake, &key).unwrap();
    assert!(keychain::get(&key).unwrap().is_none());
    assert!(keychain::get(&other).unwrap().is_some());
    assert_eq!(keychain::get(origin).unwrap().unwrap(), "untouched");
    assert!(fake.calls.is_empty());
    seed(&key);
}

#[test]
fn github_setup_uses_the_organization_settings_after_installation() {
    let key = "github-org";
    seed(key);
    let mut org = installation_list("selected");
    org["installations"][0]["target_type"] = json!("Organization");
    org["installations"][0]["account"]["id"] = json!(99);
    let mut fake = Fake::new([
        json!({"total_count":0,"installations":[]}),
        org.clone(),
        repos("demo/previous", true),
        org,
        repos("demo/project", true),
    ]);
    let mut shown = vec![];
    check_setup(&mut fake, key, &mut shown).unwrap();
    assert_eq!(
        shown,
        [
            "https://github.com/apps/chawpick/installations/new",
            "https://github.com/organizations/demo/settings/installations/7"
        ]
    );
}
