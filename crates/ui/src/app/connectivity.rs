//! Debounced connectivity tracking that separates confirmed general outages from service errors.

use app_window::OsConnectivity;

pub(crate) const OFFLINE_DEBOUNCE: f64 = 1.5;
pub(crate) const ONLINE_DEBOUNCE: f64 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConfirmedConnectivity {
    #[default]
    Unknown,
    Online,
    Offline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ConnectivityOutcome {
    pub no_internet: bool,
    pub back_online: bool,
    pub retry_services: bool,
    pub next_check_in: Option<f64>,
}

/// Stabilizes OS connectivity signals per active account session.
#[derive(Default)]
pub(crate) struct ConnectivityTracker {
    owner: Option<String>,
    confirmed: ConfirmedConnectivity,
    was_confirmed_offline: bool,
    pending: Option<(OsConnectivity, f64)>,
}

impl ConnectivityTracker {
    pub(crate) fn sync_owner(&mut self, user_id: Option<&str>) {
        if self.owner.as_deref() != user_id {
            *self = Self {
                owner: user_id.map(str::to_owned),
                ..Self::default()
            };
        }
    }

    pub(crate) fn update(&mut self, raw: OsConnectivity, now: f64) -> ConnectivityOutcome {
        if self.confirmed == ConfirmedConnectivity::Unknown {
            match raw {
                OsConnectivity::Unknown => return ConnectivityOutcome::default(),
                OsConnectivity::Online => {
                    self.confirmed = ConfirmedConnectivity::Online;
                    self.was_confirmed_offline = false;
                    return ConnectivityOutcome::default();
                }
                OsConnectivity::Offline => {
                    // Confirm an initial offline startup immediately without waiting through a debounce window.
                    self.confirmed = ConfirmedConnectivity::Offline;
                    self.was_confirmed_offline = true;
                    return ConnectivityOutcome {
                        no_internet: true,
                        ..ConnectivityOutcome::default()
                    };
                }
            }
        }

        let current_matches = matches!(
            (self.confirmed, raw),
            (ConfirmedConnectivity::Online, OsConnectivity::Online)
                | (ConfirmedConnectivity::Offline, OsConnectivity::Offline)
        );
        if raw == OsConnectivity::Unknown || current_matches {
            self.pending = None;
            return ConnectivityOutcome {
                no_internet: self.confirmed == ConfirmedConnectivity::Offline,
                ..ConnectivityOutcome::default()
            };
        }

        let mut retry_services = false;
        let started = match self.pending {
            Some((target, since)) if target == raw => since,
            _ => {
                self.pending = Some((raw, now));
                if self.confirmed == ConfirmedConnectivity::Offline && raw == OsConnectivity::Online {
                    // Let background services start recovering during the stability window.
                    retry_services = true;
                }
                now
            }
        };

        let delay = match raw {
            OsConnectivity::Offline => OFFLINE_DEBOUNCE,
            OsConnectivity::Online => ONLINE_DEBOUNCE,
            OsConnectivity::Unknown => unreachable!(),
        };
        let elapsed = (now - started).max(0.0);
        if elapsed < delay {
            return ConnectivityOutcome {
                no_internet: self.confirmed == ConfirmedConnectivity::Offline,
                back_online: false,
                retry_services,
                next_check_in: Some(delay - elapsed),
            };
        }

        let recovered = self.confirmed == ConfirmedConnectivity::Offline
            && raw == OsConnectivity::Online
            && self.was_confirmed_offline;
        self.confirmed = match raw {
            OsConnectivity::Online => ConfirmedConnectivity::Online,
            OsConnectivity::Offline => {
                self.was_confirmed_offline = true;
                ConfirmedConnectivity::Offline
            }
            OsConnectivity::Unknown => unreachable!(),
        };
        self.pending = None;

        ConnectivityOutcome {
            no_internet: self.confirmed == ConfirmedConnectivity::Offline,
            back_online: recovered,
            retry_services,
            next_check_in: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_online_startup_never_triggers_back_online() {
        let mut tracker = ConnectivityTracker::default();
        tracker.sync_owner(Some("u1"));
        for time in [0.0, 1.0, 5.0, 10.0] {
            let out = tracker.update(OsConnectivity::Online, time);
            assert!(!out.no_internet);
            assert!(!out.back_online);
            assert!(out.next_check_in.is_none());
        }
    }

    #[test]
    fn offline_startup_confirms_immediately_and_recovers_once() {
        let mut tracker = ConnectivityTracker::default();
        tracker.sync_owner(Some("u1"));
        let start = tracker.update(OsConnectivity::Offline, 0.0);
        assert!(start.no_internet && !start.back_online);

        let rising = tracker.update(OsConnectivity::Online, 5.0);
        assert!(rising.no_internet && !rising.back_online && rising.retry_services);
        assert!(rising.next_check_in.is_some());

        let settled = tracker.update(OsConnectivity::Online, 5.0 + ONLINE_DEBOUNCE);
        assert!(!settled.no_internet && settled.back_online);
        assert!(settled.next_check_in.is_none());

        // Subsequent polls and repaints must never repeat Back online.
        for time in [7.0, 8.0, 20.0] {
            let later = tracker.update(OsConnectivity::Online, time);
            assert!(!later.no_internet && !later.back_online);
        }
    }

    #[test]
    fn unstable_flapping_is_absorbed_without_spam() {
        let mut tracker = ConnectivityTracker::default();
        tracker.sync_owner(Some("u1"));
        tracker.update(OsConnectivity::Online, 0.0);

        // Rapid oscillations shorter than the debounce window never trigger No internet or Back online.
        for cycle in 0..5 {
            let base = f64::from(cycle) * 1.0;
            let drop = tracker.update(OsConnectivity::Offline, base + 0.1);
            assert!(!drop.no_internet && !drop.back_online);
            let mid = tracker.update(OsConnectivity::Offline, base + 0.6);
            assert!(!mid.no_internet && !mid.back_online);
            let back = tracker.update(OsConnectivity::Online, base + 0.8);
            assert!(!back.no_internet && !back.back_online);
        }
    }

    #[test]
    fn switching_accounts_resets_connectivity_history() {
        let mut tracker = ConnectivityTracker::default();
        tracker.sync_owner(Some("user-a"));
        assert!(tracker.update(OsConnectivity::Offline, 0.0).no_internet);
        // Account B signs in while online: must NOT receive Account A's Back online toast.
        tracker.sync_owner(Some("user-b"));
        let out = tracker.update(OsConnectivity::Online, 10.0);
        assert!(!out.no_internet && !out.back_online);
    }
}
