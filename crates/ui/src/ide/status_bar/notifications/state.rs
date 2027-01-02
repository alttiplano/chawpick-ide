use std::collections::HashSet;

use app_design::components::notice::{NoticeIcon, NoticeTone};
use app_i18n::{Language, Text};

use crate::app::ControlAlert as Alert;
use crate::app::voice::VoiceAlert;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NotificationId {
    NoInternet,
    AccountReconnecting,
    VoiceDownload,
    VoiceError,
    SaveFailed,
    Note(String, Text),
    NotesDownload,
    ControlsPending,
    ControlsError,
    ControlsConflict,
    /// Stable namespace for future features (Notes, Mini Apps, sync, agents) and tests.
    #[cfg(test)]
    Custom(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NotificationContent {
    Text(Text),
    VoiceDownloading(u8),
    Publication(Text, String),
    NoteError(String),
    #[cfg(test)]
    Custom(String),
}

impl NotificationContent {
    pub(crate) fn resolve(&self, language: Language) -> String {
        match self {
            Self::NoteError(name) => {
                let name = if name.is_empty() {
                    language.text(Text::NoteUntitled)
                } else {
                    name
                };
                language.text_with(Text::NoteErrorTitle, &[("name", name)])
            }
            Self::Publication(key, destination) => language.text_with(*key, &[("destination", destination)]),
            Self::Text(key) => language.text(*key).to_owned(),
            Self::VoiceDownloading(0) => language.text(Text::VoiceDownloadingStart).to_owned(),
            Self::VoiceDownloading(percent) => {
                language.text_with(Text::VoiceDownloadingNotice, &[("percent", &percent.to_string())])
            }
            #[cfg(test)]
            Self::Custom(text) => text.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationAction {
    RetrySave,
    RetryControls,
    RetryNotes,
    ReviewControls,
}

impl NotificationAction {
    pub(crate) fn label(self, language: Language) -> &'static str {
        match self {
            Self::ReviewControls => language.text(Text::ReviewControls),
            Self::RetrySave | Self::RetryNotes | Self::RetryControls => language.text(Text::TryAgain),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NotificationEntry {
    pub id: NotificationId,
    pub tone: NoticeTone,
    pub icon: NoticeIcon,
    pub content: NotificationContent,
    pub detail: Option<Text>,
    pub action: Option<NotificationAction>,
    pub progress: Option<f32>,
}

impl NotificationEntry {
    pub(crate) fn new(id: NotificationId, tone: NoticeTone, icon: NoticeIcon, content: NotificationContent) -> Self {
        Self {
            id,
            tone,
            icon,
            content,
            detail: None,
            action: None,
            progress: None,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Alerts {
    pub no_internet: bool,
    pub account_reconnecting: bool,
    pub save_failed: bool,
    pub controls: Option<Alert>,
    pub notes_failed: bool,
    pub voice: Option<VoiceAlert>,
}

/// Manages active notifications, dismissal state and per-account isolation.
#[derive(Default)]
pub(crate) struct NotificationStore {
    owner: Option<String>,
    entries: Vec<NotificationEntry>,
    dismissed: HashSet<NotificationId>,
}

impl NotificationStore {
    /// Clears all state when signing out or switching to another account.
    /// Returns true if the owner changed.
    pub(crate) fn sync_owner(&mut self, user_id: Option<&str>) -> bool {
        if self.owner.as_deref() != user_id {
            self.owner = user_id.map(str::to_owned);
            self.entries.clear();
            self.dismissed.clear();
            return true;
        }
        false
    }

    pub(crate) fn entries(&self) -> &[NotificationEntry] {
        &self.entries
    }

    pub(crate) fn visible_count(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub(crate) fn is_dismissed(&self, id: &NotificationId) -> bool {
        self.dismissed.contains(id)
    }

    /// Inserts a new active incident or updates an existing one in place without creating duplicates.
    pub(crate) fn upsert_incident(&mut self, incoming: NotificationEntry) {
        if self.dismissed.contains(&incoming.id) {
            return;
        }
        if let Some(existing) = self.entries.iter_mut().find(|entry| entry.id == incoming.id) {
            existing.tone = incoming.tone;
            existing.icon = incoming.icon;
            existing.content = incoming.content;
            existing.detail = incoming.detail;
            existing.action = incoming.action;
            existing.progress = incoming.progress;
        } else {
            self.entries.push(incoming);
        }
    }

    /// Clears a resolved incident and forgets its dismissed flag so future recurrences notify again.
    pub(crate) fn resolve_incident(&mut self, id: &NotificationId) {
        self.entries.retain(|entry| &entry.id != id);
        self.dismissed.remove(id);
    }

    /// Hides a single incident without stopping its underlying service or clearing its resolution tracking.
    pub(crate) fn dismiss(&mut self, id: &NotificationId) {
        self.entries.retain(|entry| &entry.id != id);
        self.dismissed.insert(id.clone());
    }

    /// Synchronizes live IDE service states into stable, deduplicated notifications.
    pub(crate) fn sync_alerts(&mut self, alerts: Alerts) {
        if alerts.no_internet {
            self.upsert_incident(NotificationEntry::new(
                NotificationId::NoInternet,
                NoticeTone::Error,
                NoticeIcon::WifiOff,
                NotificationContent::Text(Text::NoInternet),
            ));
        } else {
            self.resolve_incident(&NotificationId::NoInternet);
        }

        // Suppress redundant account-reconnection noise while general internet loss is confirmed.
        if alerts.account_reconnecting && !alerts.no_internet {
            self.upsert_incident(NotificationEntry::new(
                NotificationId::AccountReconnecting,
                NoticeTone::Info,
                NoticeIcon::Reconnect,
                NotificationContent::Text(Text::AccountReconnecting),
            ));
        } else if !alerts.account_reconnecting {
            self.resolve_incident(&NotificationId::AccountReconnecting);
        } else {
            // Keep dismissal state while hidden under NoInternet; only remove the visible card.
            self.entries
                .retain(|entry| entry.id != NotificationId::AccountReconnecting);
        }

        if alerts.save_failed {
            let mut entry = NotificationEntry::new(
                NotificationId::SaveFailed,
                NoticeTone::Error,
                NoticeIcon::Error,
                NotificationContent::Text(Text::SaveChangesFailed),
            );
            entry.action = Some(NotificationAction::RetrySave);
            self.upsert_incident(entry);
        } else {
            self.resolve_incident(&NotificationId::SaveFailed);
        }

        if alerts.notes_failed && !alerts.no_internet && !alerts.account_reconnecting {
            let mut entry = NotificationEntry::new(
                NotificationId::NotesDownload,
                NoticeTone::Error,
                NoticeIcon::Error,
                NotificationContent::Text(Text::NotesDownloadFailed),
            );
            entry.action = Some(NotificationAction::RetryNotes);
            self.upsert_incident(entry);
        } else {
            self.resolve_incident(&NotificationId::NotesDownload);
        }
        self.sync_controls(alerts);
        self.sync_voice(alerts.voice, alerts.no_internet);
    }

    pub(super) fn sync_notes(&mut self, notices: Vec<app_notes::Notice>) {
        let current: HashSet<_> = notices
            .iter()
            .map(|n| NotificationId::Note(n.id.clone(), n.issue))
            .collect();
        let keep = |id: &NotificationId| !matches!(id, NotificationId::Note(..)) || current.contains(id);
        self.entries.retain(|e| keep(&e.id));
        self.dismissed.retain(keep);
        for notice in notices {
            let mut entry = NotificationEntry::new(
                NotificationId::Note(notice.id, notice.issue),
                NoticeTone::Error,
                NoticeIcon::Error,
                NotificationContent::NoteError(notice.name),
            );
            entry.detail = Some(notice.issue);
            self.upsert_incident(entry);
        }
    }

    fn sync_controls(&mut self, alerts: Alerts) {
        let pending = NotificationId::ControlsPending;
        // A dismissed transient failure must never hide the only conflict review action.
        let error = if alerts.controls == Some(Alert::Conflict) {
            self.resolve_incident(&NotificationId::ControlsError);
            NotificationId::ControlsConflict
        } else {
            self.resolve_incident(&NotificationId::ControlsConflict);
            NotificationId::ControlsError
        };
        let Some(alert) = alerts.controls else {
            self.resolve_incident(&pending);
            self.resolve_incident(&error);
            return;
        };
        if alerts.save_failed {
            self.entries.retain(|e| e.id != pending && e.id != error);
            return;
        }
        if alert == Alert::Pending || (alert == Alert::Network && alerts.no_internet) {
            self.resolve_incident(&error);
            self.upsert_incident(NotificationEntry::new(
                pending,
                NoticeTone::Info,
                NoticeIcon::Info,
                NotificationContent::Text(Text::ControlsPending),
            ));
            return;
        }
        self.resolve_incident(&pending);
        let text = match alert {
            Alert::Disk => Text::ControlsDiskError,
            Alert::Network => Text::ControlsNetworkError,
            Alert::Conflict => Text::ControlsConflict,
            Alert::Invalid => Text::ControlsInvalid,
            Alert::Service => Text::ControlsSyncError,
            Alert::Pending => return,
        };
        let mut entry = NotificationEntry::new(
            error,
            NoticeTone::Error,
            NoticeIcon::Error,
            NotificationContent::Text(text),
        );
        if alert == Alert::Conflict {
            entry.action = Some(NotificationAction::ReviewControls);
        } else if alert != Alert::Invalid {
            entry.action = Some(NotificationAction::RetryControls);
        }
        self.upsert_incident(entry);
    }

    fn sync_voice(&mut self, voice: Option<VoiceAlert>, no_internet: bool) {
        match voice {
            None => {
                self.resolve_incident(&NotificationId::VoiceDownload);
                self.resolve_incident(&NotificationId::VoiceError);
            }
            Some(VoiceAlert::Downloading { percent, auto_retry }) => {
                if !auto_retry {
                    // An explicit download is a distinct operation; if it fails later, notify fresh.
                    self.resolve_incident(&NotificationId::VoiceError);
                } else if self.dismissed.contains(&NotificationId::VoiceError) {
                    // Do not disturb the user during automatic background retries of a dismissed failure.
                    return;
                } else {
                    self.entries.retain(|entry| entry.id != NotificationId::VoiceError);
                }
                self.upsert_incident(NotificationEntry::new(
                    NotificationId::VoiceDownload,
                    NoticeTone::Info,
                    NoticeIcon::Download,
                    NotificationContent::VoiceDownloading(percent),
                ));
            }
            Some(VoiceAlert::Failed { reason, network }) => {
                self.resolve_incident(&NotificationId::VoiceDownload);
                if no_internet && network {
                    // Avoid stacking network-caused voice errors beneath a confirmed general outage.
                    self.entries.retain(|entry| entry.id != NotificationId::VoiceError);
                    return;
                }
                let mut entry = NotificationEntry::new(
                    NotificationId::VoiceError,
                    NoticeTone::Error,
                    NoticeIcon::Error,
                    NotificationContent::Text(Text::VoiceDownloadFailed),
                );
                if !matches!(reason, Text::VoiceFailed | Text::VoiceNetwork) {
                    entry.detail = Some(reason);
                }
                self.upsert_incident(entry);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_updates_modify_in_place_without_duplicating_or_reopening_dismissed_incidents() {
        let mut store = NotificationStore::default();
        store.sync_alerts(Alerts {
            voice: Some(VoiceAlert::Downloading {
                percent: 20,
                auto_retry: false,
            }),
            ..Default::default()
        });
        assert_eq!(store.visible_count(), 1);

        for percent in [40, 80, 95] {
            store.sync_alerts(Alerts {
                voice: Some(VoiceAlert::Downloading {
                    percent,
                    auto_retry: false,
                }),
                ..Default::default()
            });
            assert_eq!(store.visible_count(), 1);
            assert_eq!(
                store.entries()[0].content,
                NotificationContent::VoiceDownloading(percent)
            );
        }

        store.dismiss(&NotificationId::VoiceDownload);
        store.sync_alerts(Alerts {
            voice: Some(VoiceAlert::Downloading {
                percent: 99,
                auto_retry: false,
            }),
            ..Default::default()
        });
        assert_eq!(store.visible_count(), 0);

        // Transitioning from active download to failed download is a distinct new event.
        store.sync_alerts(Alerts {
            voice: Some(VoiceAlert::Failed {
                reason: Text::VoiceNetwork,
                network: true,
            }),
            ..Default::default()
        });
        assert_eq!(store.visible_count(), 1);
        assert_eq!(store.entries()[0].id, NotificationId::VoiceError);
    }

    #[test]
    fn dismissed_incident_stays_dismissed_across_retries_and_reappears_after_resolution() {
        let mut store = NotificationStore::default();
        let offline = Alerts {
            no_internet: true,
            ..Default::default()
        };
        store.sync_alerts(offline);
        assert_eq!(store.visible_count(), 1);
        store.dismiss(&NotificationId::NoInternet);
        assert!(store.is_dismissed(&NotificationId::NoInternet));
        for _ in 0..3 {
            store.sync_alerts(offline);
            assert_eq!(store.visible_count(), 0);
        }
        // Recovery resolves the incident and clears dismissed state.
        store.sync_alerts(Alerts::default());
        assert!(!store.is_dismissed(&NotificationId::NoInternet));
        // A later independent outage appears as a fresh notification.
        store.sync_alerts(offline);
        assert_eq!(store.visible_count(), 1);
    }

    #[test]
    fn dismissed_voice_failure_stays_quiet_during_automatic_retries_until_resolved() {
        let mut store = NotificationStore::default();
        let failed = Alerts {
            voice: Some(VoiceAlert::Failed {
                reason: Text::VoiceNetwork,
                network: true,
            }),
            ..Default::default()
        };
        store.sync_alerts(failed);
        store.dismiss(&NotificationId::VoiceError);
        // Automatic background retry starts and fails again.
        store.sync_alerts(Alerts {
            voice: Some(VoiceAlert::Downloading {
                percent: 50,
                auto_retry: true,
            }),
            ..Default::default()
        });
        assert_eq!(store.visible_count(), 0);
        store.sync_alerts(failed);
        assert_eq!(store.visible_count(), 0);
        // Explicit manual download restarts the episode.
        store.sync_alerts(Alerts {
            voice: Some(VoiceAlert::Downloading {
                percent: 10,
                auto_retry: false,
            }),
            ..Default::default()
        });
        assert_eq!(store.visible_count(), 1);
        assert_eq!(store.entries()[0].id, NotificationId::VoiceDownload);
    }

    #[test]
    fn switching_accounts_clears_entries_and_dismissed_incidents() {
        let mut store = NotificationStore::default();
        store.sync_owner(Some("user-a"));
        store.sync_alerts(Alerts {
            save_failed: true,
            account_reconnecting: true,
            ..Default::default()
        });
        store.dismiss(&NotificationId::AccountReconnecting);
        assert_eq!(store.visible_count(), 1);

        store.sync_owner(Some("user-b"));
        assert_eq!(store.visible_count(), 0);
        assert!(!store.is_dismissed(&NotificationId::AccountReconnecting));

        store.sync_alerts(Alerts {
            account_reconnecting: true,
            ..Default::default()
        });
        assert_eq!(store.visible_count(), 1);
    }

    #[test]
    fn note_errors_are_scoped_to_their_id_issue_and_owner() {
        let mut store = NotificationStore::default();
        store.sync_owner(Some("a"));
        let notice = |id: &str, issue| app_notes::Notice {
            id: id.to_owned(),
            name: "Same".into(),
            issue,
        };
        let failed = Text::NoteSaveError;
        store.sync_notes(vec![notice("a", failed), notice("b", failed)]);
        assert_eq!(store.visible_count(), 2);
        let entry = &store.entries()[0];
        assert_eq!(entry.tone, NoticeTone::Error);
        assert_eq!(entry.content.resolve(Language::English), "Note · Same");
        assert_eq!(entry.detail, Some(failed));
        store.dismiss(&NotificationId::Note("a".into(), failed));
        store.sync_notes(vec![notice("a", failed)]);
        assert_eq!(store.visible_count(), 0);
        store.sync_notes(vec![notice("a", Text::NoteCloudOffline)]);
        assert_eq!(store.entries()[0].detail, Some(Text::NoteCloudOffline));
        store.sync_notes(vec![]);
        assert_eq!(store.visible_count(), 0);
        store.sync_notes(vec![notice("a", failed)]);
        assert_eq!(store.visible_count(), 1);
        store.sync_owner(Some("b"));
        assert_eq!(store.visible_count(), 0);
    }

    #[test]
    fn controls_pending_and_errors_are_distinct_and_resolve_without_duplicates() {
        let mut store = NotificationStore::default();
        for (reason, id, retry) in [
            (Alert::Pending, NotificationId::ControlsPending, false),
            (Alert::Service, NotificationId::ControlsError, true),
            (Alert::Network, NotificationId::ControlsError, true),
            (Alert::Disk, NotificationId::ControlsError, true),
            (Alert::Conflict, NotificationId::ControlsConflict, false),
        ] {
            for _ in 0..2 {
                store.sync_alerts(Alerts {
                    controls: Some(reason),
                    ..Default::default()
                });
                assert_eq!(store.visible_count(), 1);
                assert_eq!(store.entries()[0].id, id);
                assert_eq!(
                    store.entries()[0].action,
                    if reason == Alert::Conflict {
                        Some(NotificationAction::ReviewControls)
                    } else {
                        retry.then_some(NotificationAction::RetryControls)
                    }
                );
            }
        }
        store.sync_alerts(Alerts::default());
        assert_eq!(store.visible_count(), 0);
    }

    #[test]
    fn download_failure_has_an_independent_retry_and_never_requests_an_upload() {
        let mut store = NotificationStore::default();
        let alerts = Alerts {
            notes_failed: true,
            ..Default::default()
        };
        store.sync_alerts(alerts);
        store.sync_alerts(alerts);
        assert_eq!(store.visible_count(), 1);
        assert_eq!(store.entries()[0].action, Some(NotificationAction::RetryNotes));
        store.sync_alerts(Alerts::default());
        assert_eq!(store.visible_count(), 0);
    }

    #[test]
    fn general_outage_suppresses_redundant_network_alerts_but_keeps_local_save_failures() {
        let mut store = NotificationStore::default();
        store.sync_alerts(Alerts {
            no_internet: true,
            account_reconnecting: true,
            save_failed: true,
            notes_failed: true,
            controls: Some(Alert::Pending),
            voice: Some(VoiceAlert::Failed {
                reason: Text::VoiceNetwork,
                network: true,
            }),
        });
        let ids: Vec<_> = store.entries().iter().map(|e| &e.id).collect();
        assert_eq!(ids, vec![&NotificationId::NoInternet, &NotificationId::SaveFailed]);

        // Once internet returns, if the account service is still down, AccountReconnecting appears.
        store.sync_alerts(Alerts {
            no_internet: false,
            account_reconnecting: true,
            save_failed: true,
            notes_failed: true,
            controls: Some(Alert::Pending),
            voice: None,
        });
        let ids: Vec<_> = store.entries().iter().map(|e| &e.id).collect();
        assert_eq!(
            ids,
            vec![&NotificationId::SaveFailed, &NotificationId::AccountReconnecting]
        );
    }
}
