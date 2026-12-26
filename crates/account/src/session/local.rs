use std::fs::{self, File};
use std::io::{self, Read};
use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::store::{self, Saved};

/// Local login identity, independent of token rotation. All zeroes identify legacy sessions.
pub(super) type Login = [u8; 16];

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum State {
    Active(Login),
    Closed(Login),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreError {
    Keychain,
    Storage,
}

struct Files(PathBuf);

impl Files {
    fn new(origin: &str) -> io::Result<Self> {
        #[cfg(not(test))]
        let root = root().ok_or(io::ErrorKind::NotFound)?;
        #[cfg(test)]
        let root = crate::test_support::session_root();
        Ok(Self(root.join(URL_SAFE_NO_PAD.encode(Sha256::digest(origin)))))
    }

    fn lock(&self, name: &str) -> io::Result<File> {
        fs::create_dir_all(&self.0)?;
        let file = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.0.join(name))?;
        file.lock()?;
        Ok(file)
    }

    // A random local ID identifies the login even after rotation. Credentials stay in the keychain.
    fn read(&self) -> io::Result<State> {
        let file = match File::open(self.0.join("login.json")) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(State::Active([0; 16])),
            Err(e) => return Err(e),
        };
        let mut bytes = Vec::with_capacity(128);
        file.take(128).read_to_end(&mut bytes)?;
        serde_json::from_slice(&bytes).map_err(io::Error::other)
    }

    // Keep this lock independent of credential prompts. A stalled keychain must not delay sign-out.
    fn publish(&self, state: State) -> io::Result<()> {
        let _lock = self.lock("login.lock")?;
        if let State::Closed(id) = state
            && self.read()? != State::Active(id)
        {
            return Ok(());
        }
        let mut temp = NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer(&mut temp, &state).map_err(io::Error::other)?;
        temp.as_file().sync_all()?;
        temp.persist(self.0.join("login.json"))?;
        Ok(())
    }
}

pub(super) fn begin(origin: &str, saved: &mut Saved) -> Option<Login> {
    let mut id = [0; 16];
    getrandom::fill(&mut id).ok()?;
    let files = Files::new(origin).ok()?;
    let _lock = files.lock("credentials.lock").ok()?;
    saved.login = id;
    store::save(origin, saved).ok()?;
    if files.publish(State::Active(id)).is_err() {
        let _ = store::delete_if(origin, |entry| entry.login == id);
        return None;
    }
    Some(id)
}

pub(super) fn current(origin: &str, login: Login) -> bool {
    Files::new(origin)
        .and_then(|files| files.read())
        .is_ok_and(|state| state == State::Active(login))
}

pub(super) fn credentials(origin: &str) -> io::Result<File> {
    Files::new(origin)?.lock("credentials.lock")
}

pub(super) fn close(origin: &str, login: Login) -> io::Result<()> {
    Files::new(origin)?.publish(State::Closed(login))
}

pub(super) fn delete(origin: &str, user_id: &str, login: Login) -> bool {
    let Ok(_lock) = credentials(origin) else { return false };
    store::delete_if(origin, |entry| entry.login == login && entry.user_id == user_id).is_ok()
}

// Server rejection must not invalidate a token another window already rotated.
pub(super) fn reject(origin: &str, login: Login, expected: &str) {
    let Ok(_lock) = credentials(origin) else { return };
    match store::load(origin) {
        Ok(Some(saved)) if saved.login != login || saved.refresh_token != expected => return,
        Err(_) => {
            let _ = close(origin, login);
            return;
        }
        _ => {}
    }
    let _ = close(origin, login);
    let _ = store::delete_if(origin, |saved| saved.login == login && saved.refresh_token == expected);
}

pub(super) fn restore(origin: &str) -> Result<Option<Saved>, RestoreError> {
    let files = Files::new(origin).map_err(|_| RestoreError::Storage)?;
    let state = || files.read().map_err(|_| RestoreError::Storage);
    if matches!(state()?, State::Closed(_)) {
        return Ok(None);
    }
    // The keychain may have been waiting for the user while another window signed out.
    let saved = store::load(origin);
    let State::Active(login) = state()? else {
        return Ok(None);
    };
    Ok(saved
        .map_err(|_| RestoreError::Keychain)?
        .filter(|entry| entry.login == login))
}

// Recheck under the credential lock so an older cleanup cannot delete a fresh login.
pub(super) fn retry_cleanup(origin: &str) {
    let Ok(files) = Files::new(origin) else { return };
    if let Ok(State::Closed(login)) = files.read()
        && let Ok(_lock) = files.lock("credentials.lock")
        && files.read().is_ok_and(|state| state == State::Closed(login))
    {
        let _ = store::delete_if(origin, |saved| saved.login == login);
    }
}

#[cfg(all(not(test), target_os = "macos"))]
fn root() -> Option<PathBuf> {
    std::env::home_dir().map(|home| {
        home.join("Library/Application Support")
            .join(app_brand::MACHINE_NAME)
            .join("sessions")
    })
}

#[cfg(all(not(test), target_os = "windows"))]
fn root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(app_brand::MACHINE_NAME).join("sessions"))
}

#[cfg(all(not(test), not(any(target_os = "macos", target_os = "windows"))))]
fn root() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/state")))
        .map(|p| p.join(app_brand::MACHINE_NAME).join("sessions"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::keychain;
    use crate::test_support::closed_origin;

    #[test]
    fn older_entries_still_restore_and_are_protected_after_sign_out() {
        let origin = closed_origin();
        keychain::set(&origin, r#"{"username":"demo","user_id":"u","refresh_token":"test"}"#).unwrap();
        let entry = restore(&origin).unwrap().unwrap();
        assert_eq!(entry.login, [0; 16]);
        close(&origin, entry.login).unwrap();
        assert!(restore(&origin).unwrap().is_none());
    }

    #[test]
    fn a_damaged_marker_never_activates_a_session() {
        let origin = closed_origin();
        let files = Files::new(&origin).unwrap();
        fs::create_dir_all(&files.0).unwrap();
        fs::write(files.0.join("login.json"), b"broken").unwrap();
        assert_eq!(restore(&origin), Err(RestoreError::Storage));
    }

    #[test]
    fn a_failed_marker_write_requires_removal_or_an_explicit_retry() {
        use crate::test_support::{eventually, notifier};
        for locked in [false, true] {
            let origin = closed_origin();
            keychain::set(&origin, r#"{"username":"demo","user_id":"u","refresh_token":"test"}"#).unwrap();
            let session = super::super::Session::resume(&origin, restore(&origin).unwrap().unwrap(), notifier().0);
            let blocker = Files::new(&origin).unwrap().0.join("login.lock");
            fs::create_dir_all(&blocker).unwrap();
            if locked {
                keychain::remove_for(&origin);
            }
            let mut task = session.sign_out();
            if locked {
                assert!(eventually(|| task.poll() == Some(false)));
                fs::remove_dir(&blocker).unwrap();
                task.retry();
            }
            assert!(eventually(|| task.poll() == Some(true)));
            keychain::unlock(&origin);
            assert!(restore(&origin).unwrap().is_none());
        }
    }

    #[test]
    fn login_metadata_contains_only_the_local_id() {
        let origin = closed_origin();
        let mut saved = Saved {
            login: [0; 16],
            user_id: "u".to_owned(),
            username: "demo".to_owned(),
            refresh_token: "test".to_owned(),
        };
        let login = begin(&origin, &mut saved).unwrap();
        let path = Files::new(&origin).unwrap().0.join("login.json");
        assert_eq!(
            fs::read(&path).unwrap(),
            serde_json::to_vec(&State::Active(login)).unwrap()
        );
        close(&origin, login).unwrap();
        assert_eq!(
            fs::read(path).unwrap(),
            serde_json::to_vec(&State::Closed(login)).unwrap()
        );
    }
}
