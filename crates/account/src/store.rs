//! The session kept between runs, in the system keychain: the Secret Service on Linux (GNOME
//! Keyring, KWallet), Keychain on macOS and Credential Manager on Windows. One entry per website,
//! so signing in to a local copy of the web never replaces the real session.

use serde::{Deserialize, Serialize};

/// What survives a restart: enough to show the account offline and to renew the session.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// Tells this account from another one signed in later on the same computer.
    pub user_id: String,
    pub username: String,
    pub refresh_token: String,
}

/// The keychain is missing, locked or refused the request.
#[derive(Debug)]
pub struct NoKeychain;

/// The session saved for `origin`, if any. An entry that can't be read counts as nothing saved.
pub fn load(origin: &str) -> Result<Option<Saved>, NoKeychain> {
    Ok(keychain::get(origin)?.and_then(|json| serde_json::from_str(&json).ok()))
}

pub fn save(origin: &str, saved: &Saved) -> Result<(), NoKeychain> {
    let json = serde_json::to_string(saved).map_err(|_| NoKeychain)?;
    keychain::set(origin, &json)
}

/// Removes the session saved for `origin` if `matches` accepts it: another window may have saved
/// a session of its own since. Nothing saved is not an error. The keychain can't read and remove in
/// one step, so another window could still save in between, but only in that instant.
pub fn delete_if(origin: &str, matches: impl FnOnce(&Saved) -> bool) -> Result<(), NoKeychain> {
    match load(origin)? {
        Some(saved) if matches(&saved) => delete(origin),
        _ => Ok(()),
    }
}

fn delete(origin: &str) -> Result<(), NoKeychain> {
    keychain::delete(origin)
}

/// The operating system's keychain.
#[cfg(not(test))]
mod keychain {
    use super::NoKeychain;

    pub fn get(origin: &str) -> Result<Option<String>, NoKeychain> {
        match entry(origin)?.get_password() {
            Ok(json) => Ok(Some(json)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(NoKeychain),
        }
    }

    pub fn set(origin: &str, json: &str) -> Result<(), NoKeychain> {
        entry(origin)?.set_password(json).map_err(|_| NoKeychain)
    }

    pub fn delete(origin: &str) -> Result<(), NoKeychain> {
        match entry(origin)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(NoKeychain),
        }
    }

    /// The service names the app and the account names the website.
    fn entry(origin: &str) -> Result<keyring::Entry, NoKeychain> {
        keyring::Entry::new(app_brand::MACHINE_NAME, origin).map_err(|_| NoKeychain)
    }
}

/// A keychain in memory, so that tests never touch the real one.
#[cfg(test)]
pub mod keychain {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::NoKeychain;

    static ENTRIES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    static MISSING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

    /// From now on, `origin` behaves like a computer without a keychain.
    pub fn remove_for(origin: &str) {
        lock(&MISSING).insert(origin.to_owned());
    }

    pub fn get(origin: &str) -> Result<Option<String>, NoKeychain> {
        check(origin)?;
        Ok(lock(&ENTRIES).get(origin).cloned())
    }

    pub fn set(origin: &str, json: &str) -> Result<(), NoKeychain> {
        check(origin)?;
        lock(&ENTRIES).insert(origin.to_owned(), json.to_owned());
        Ok(())
    }

    pub fn delete(origin: &str) -> Result<(), NoKeychain> {
        check(origin)?;
        lock(&ENTRIES).remove(origin);
        Ok(())
    }

    fn check(origin: &str) -> Result<(), NoKeychain> {
        if lock(&MISSING).contains(origin) {
            Err(NoKeychain)
        } else {
            Ok(())
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::{Saved, delete, delete_if, keychain, load, save};

    fn saved(token: &str) -> Saved {
        Saved {
            user_id: "u".to_owned(),
            username: "zorin".to_owned(),
            refresh_token: token.to_owned(),
        }
    }

    #[test]
    fn keeps_one_session_per_website() {
        let (real, local) = ("https://store-a.test", "http://store-b.test");
        assert_eq!(load(real).unwrap(), None);

        save(real, &saved("r1")).unwrap();
        save(local, &saved("other")).unwrap();
        save(real, &saved("r2")).unwrap();
        assert_eq!(load(real).unwrap(), Some(saved("r2")));

        delete(real).unwrap();
        delete(real).unwrap();
        assert_eq!(load(real).unwrap(), None);
        assert_eq!(load(local).unwrap(), Some(saved("other")));
    }

    #[test]
    fn removes_only_the_session_it_is_asked_to() {
        let origin = "https://store-e.test";
        save(origin, &saved("r2")).unwrap();
        delete_if(origin, |saved| saved.refresh_token == "r1").unwrap();
        assert_eq!(load(origin).unwrap(), Some(saved("r2")));

        delete_if(origin, |saved| saved.refresh_token == "r2").unwrap();
        assert_eq!(load(origin).unwrap(), None);
        delete_if(origin, |_| true).unwrap();
    }

    #[test]
    fn an_unreadable_entry_counts_as_nothing_saved() {
        keychain::set("https://store-c.test", "not json").unwrap();
        assert_eq!(load("https://store-c.test").unwrap(), None);
    }

    #[test]
    fn reports_a_missing_keychain() {
        keychain::remove_for("https://store-d.test");
        assert!(load("https://store-d.test").is_err());
        assert!(save("https://store-d.test", &saved("r")).is_err());
    }
}
