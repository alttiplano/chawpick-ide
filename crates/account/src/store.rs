use serde::{Deserialize, Serialize};

/// Enough to restore the offline profile and renew without storing the access token.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Saved {
    #[serde(default)]
    pub login: [u8; 16],
    pub user_id: String,
    pub username: String,
    pub refresh_token: String,
}

impl std::fmt::Debug for Saved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Saved").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub(super) struct NoKeychain;

/// Malformed entries count as absent. Keychain failures remain distinguishable.
pub(super) fn load(origin: &str) -> Result<Option<Saved>, NoKeychain> {
    Ok(keychain::get(origin)?.and_then(|json| serde_json::from_str(&json).ok()))
}

pub(super) fn save(origin: &str, saved: &Saved) -> Result<(), NoKeychain> {
    let json = serde_json::to_string(saved).map_err(|_| NoKeychain)?;
    keychain::set(origin, &json)
}

/// Check the current entry before deletion. The keychain cannot perform both steps atomically.
pub(super) fn delete_if(origin: &str, matches: impl FnOnce(&Saved) -> bool) -> Result<(), NoKeychain> {
    match load(origin)? {
        Some(saved) if matches(&saved) => {
            if delete(origin).is_err() && load(origin)?.as_ref() == Some(&saved) {
                // Retry only if a concurrent login hasn't replaced this entry.
                delete(origin)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn delete(origin: &str) -> Result<(), NoKeychain> {
    keychain::delete(origin)
}

// ----------------------------- MARK: System keychain

#[cfg(not(test))]
pub(crate) mod keychain {
    use super::NoKeychain;

    pub(crate) fn get(origin: &str) -> Result<Option<String>, NoKeychain> {
        match entry(origin)?.get_password() {
            Ok(json) => Ok(Some(json)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(NoKeychain),
        }
    }

    pub(crate) fn set(origin: &str, json: &str) -> Result<(), NoKeychain> {
        entry(origin)?.set_password(json).map_err(|_| NoKeychain)
    }

    pub(crate) fn delete(origin: &str) -> Result<(), NoKeychain> {
        match entry(origin)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(NoKeychain),
        }
    }

    // Key by origin so a local sign-in cannot replace a production session.
    fn entry(origin: &str) -> Result<keyring::Entry, NoKeychain> {
        keyring::Entry::new(app_brand::MACHINE_NAME, origin).map_err(|_| NoKeychain)
    }
}

// ----------------------------- MARK: In-memory test keychain

#[cfg(test)]
pub(crate) mod keychain {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::NoKeychain;

    static ENTRIES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    static MISSING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    static FAIL_WRITE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

    pub(crate) fn fail_next_write(origin: &str) {
        lock(&FAIL_WRITE).insert(origin.to_owned());
    }

    fn check_write(origin: &str) -> Result<(), NoKeychain> {
        if lock(&FAIL_WRITE).remove(origin) {
            return Err(NoKeychain);
        }
        check(origin)
    }

    /// Simulates an unavailable keychain for this origin.
    pub(crate) fn remove_for(origin: &str) {
        lock(&MISSING).insert(origin.to_owned());
    }

    pub(crate) fn unlock(origin: &str) {
        lock(&MISSING).remove(origin);
    }

    pub(crate) fn get(origin: &str) -> Result<Option<String>, NoKeychain> {
        check(origin)?;
        Ok(lock(&ENTRIES).get(origin).cloned())
    }

    pub(crate) fn set(origin: &str, json: &str) -> Result<(), NoKeychain> {
        check_write(origin)?;
        lock(&ENTRIES).insert(origin.to_owned(), json.to_owned());
        Ok(())
    }

    pub(crate) fn delete(origin: &str) -> Result<(), NoKeychain> {
        check_write(origin)?;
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
            login: [0; 16],
            user_id: "u".to_owned(),
            username: "zorin".to_owned(),
            refresh_token: token.to_owned(),
        }
    }

    #[test]
    fn diagnostic_output_omits_credentials_and_identity() {
        assert_eq!(format!("{:?}", saved("test-secret")), "Saved { .. }");
    }

    #[test]
    fn retries_a_transient_deletion_failure() {
        let origin = "https://store-retry.test";
        save(origin, &saved("r1")).unwrap();
        keychain::fail_next_write(origin);
        delete_if(origin, |_| true).unwrap();
        assert_eq!(load(origin).unwrap(), None);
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
