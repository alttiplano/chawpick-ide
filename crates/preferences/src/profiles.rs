use crate::file::{Change, Writer, profile};
use crate::{PreferenceStore, Preferences, SaveState};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ProfileState {
    SignedOut,
    Loading,
    Failed,
    Ready,
}

struct Account {
    key: String,
    path: Option<PathBuf>,
    writer: Option<Writer>,
}

impl Account {
    fn state(&self) -> SaveState {
        if self.path.is_none() {
            return SaveState::Failed;
        }
        self.writer.as_ref().map_or(SaveState::Saved, Writer::state)
    }
}

#[derive(Default)]
pub(super) struct Profiles {
    loading: Option<(Account, Receiver<std::io::Result<Preferences>>)>,
    active: Option<(Account, Preferences)>,
    // Keep unsaved edits and their original writer together until saved or reopened.
    pending: Vec<(Account, Preferences)>,
    failed: bool,
}

impl Profiles {
    pub(super) fn route(&mut self, edit: crate::file::Edit) -> Option<crate::file::Edit> {
        let change = &edit.change;
        if let Some((account, draft)) = &mut self.active {
            if change.device() {
                change.apply(draft);
                return Some(edit);
            }
            if let Some(path) = &account.path {
                account
                    .writer
                    .get_or_insert_with(|| Writer::start(path.clone()))
                    .save(edit);
            }
            return None;
        }
        // Signed-out changes outside onboarding are never allowed into device.json.
        (change.device() || matches!(change, Change::Language(_) | Change::Voice(_) | Change::Theme(_))).then_some(edit)
    }

    pub(super) fn active_save(&self) -> SaveState {
        self.active
            .as_ref()
            .map_or(SaveState::Saved, |(account, _)| account.state())
    }

    pub(super) fn retry(&self) {
        if let Some((account, _)) = &self.active
            && let Some(writer) = &account.writer
        {
            writer.retry_failed();
        }
    }
}

impl PreferenceStore {
    pub(super) fn device(path: Option<PathBuf>) -> Self {
        Self {
            profiles: Some(Box::default()),
            ..Self::open(path)
        }
    }

    pub fn profile_state(&self) -> ProfileState {
        let Some(profiles) = &self.profiles else {
            return ProfileState::SignedOut;
        };
        if profiles.active.is_some() {
            ProfileState::Ready
        } else if profiles.loading.is_some() {
            ProfileState::Loading
        } else if profiles.failed {
            ProfileState::Failed
        } else {
            ProfileState::SignedOut
        }
    }

    /// Run file access off the UI thread. Each attempt has its own reply channel.
    pub fn start_profile(&mut self, origin: &str, user_id: &str, notify: impl FnOnce() + Send + 'static) {
        let Some(profiles) = &mut self.profiles else { return };
        if profiles.active.is_some() {
            return;
        }
        profiles.failed = false;
        profiles.loading = None;
        if origin.is_empty() || user_id.is_empty() {
            profiles.failed = true;
            return;
        }
        profiles
            .pending
            .retain(|(account, _)| account.state() != SaveState::Saved);
        let key = profile::key(origin, user_id);
        if let Some(index) = profiles.pending.iter().position(|(account, _)| account.key == key) {
            let (account, preferences) = profiles.pending.swap_remove(index);
            self.activate(account, preferences);
            self.retry_failed_save();
            return;
        }
        let Some(root) = self.path.as_deref().and_then(|p| p.parent()) else {
            profiles.failed = true;
            return;
        };
        let path = profile::path(root, &key);
        let account = Account {
            path: Some(path.clone()),
            key,
            writer: None,
        };
        let draft = self.preferences.clone();
        let (send, recv) = mpsc::channel();
        if std::thread::Builder::new()
            .name("load-profile".to_owned())
            .spawn(move || {
                let result = profile::open(&path, &draft);
                if send.send(result).is_ok() {
                    notify();
                }
            })
            .is_ok()
        {
            profiles.loading = Some((account, recv));
        } else {
            profiles.failed = true;
        }
    }

    pub fn poll_profile(&mut self) -> ProfileState {
        if let Some(profiles) = &mut self.profiles
            && let Some((account, receiver)) = profiles.loading.take()
        {
            match receiver.try_recv() {
                Ok(Ok(saved)) => self.activate(account, saved),
                Err(TryRecvError::Empty) => profiles.loading = Some((account, receiver)),
                _ => profiles.failed = true,
            }
        }
        self.profile_state()
    }

    /// Keep the IDE usable if storage is unavailable without replacing a damaged profile.
    pub fn use_temporary_profile(&mut self, origin: &str, user_id: &str) {
        if self.profile_state() == ProfileState::Failed {
            self.activate(
                Account {
                    key: profile::key(origin, user_id),
                    path: None,
                    writer: None,
                },
                self.preferences.clone(),
            );
        }
    }

    fn activate(&mut self, account: Account, mut saved: Preferences) {
        if let Some(profiles) = &mut self.profiles {
            profile::apply_device(&self.preferences, &mut saved);
            let mut draft = std::mem::replace(&mut self.preferences, saved);
            draft.voice_pending = false;
            profiles.active = Some((account, draft));
            profiles.failed = false;
        }
    }

    /// Bind background work to a persisted profile, never the draft or a temporary login.
    pub fn controls_file(&self, origin: &str, user_id: &str) -> Option<crate::ControlsFile> {
        let (account, _) = self.profiles.as_ref()?.active.as_ref()?;
        if account.key != profile::key(origin, user_id) {
            return None;
        }
        Some(crate::ControlsFile(account.path.clone()?))
    }

    /// A download has already been persisted. Do not echo it back as an edit.
    pub fn apply_synced_controls(&mut self, file: &crate::ControlsFile, generation: u64, value: crate::Controls) {
        if self.controls_generation == generation
            && self
                .profiles
                .as_ref()
                .and_then(|p| p.active.as_ref())
                .and_then(|(a, _)| a.path.as_ref())
                == Some(&file.0)
            && value.valid()
        {
            self.preferences.controls = value;
        }
    }

    /// Reserved sibling of preferences.json, outside any workspace. Created on first use by Notes.
    pub fn notes_directory(&self) -> Option<PathBuf> {
        let (account, _) = self.profiles.as_ref()?.active.as_ref()?;
        Some(account.path.as_ref()?.with_file_name("notes"))
    }

    /// Local project data is unavailable when signed out or using a temporary profile.
    pub fn projects_directory(&self) -> Option<PathBuf> {
        let (account, _) = self.profiles.as_ref()?.active.as_ref()?;
        Some(account.path.as_ref()?.with_file_name("projects"))
    }

    pub fn close_profile(&mut self) {
        if let Some(profiles) = &mut self.profiles {
            profiles.loading = None;
            profiles.failed = false;
            if let Some((account, draft)) = profiles.active.take() {
                let saved = std::mem::replace(&mut self.preferences, draft);
                if account.path.is_some() && account.state() != SaveState::Saved {
                    profiles.pending.push((account, saved));
                }
            }
        }
    }

    /// A restart must also wait for writes from a previous sign-in.
    pub fn restart_save_state(&self) -> SaveState {
        if let Some(profiles) = &self.profiles {
            for (account, _) in &profiles.pending {
                let state = account.state();
                if state != SaveState::Saved {
                    return state;
                }
            }
        }
        self.save_state()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccentChoice, ExplorerSide, Pet, ThemeChoice};
    use app_i18n::Language;
    use std::fs;
    use std::time::{Duration, Instant};

    const WEB: &str = "https://example.org";
    const A: &str = "4caa97cb-6151-4c82-b94f-9df2a97556ea";
    const B: &str = "5eb9b635-fbfa-4363-9a08-9c31691b74be";

    fn await_state(store: &mut PreferenceStore) -> ProfileState {
        let deadline = Instant::now() + Duration::from_secs(5);
        while store.poll_profile() == ProfileState::Loading {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        store.profile_state()
    }

    fn enter(store: &mut PreferenceStore, origin: &str, user: &str) {
        store.start_profile(origin, user, || {});
        assert_eq!(await_state(store), ProfileState::Ready);
    }

    #[test]
    fn old_settings_are_ignored_on_first_launch_and_account_switch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let old = r#"{"theme":"dark","pet":{"name":"old"},"reduce_motion":true,"music_paused":true}"#;
        fs::write(root.join("settings.json"), old).unwrap();
        let device = root.join(profile::DEVICE);
        let mut store = PreferenceStore::device(Some(device.clone()));
        assert_eq!(store.preferences(), &Preferences::default());
        store.set_effects_muted(true);
        enter(&mut store, WEB, A);
        assert_eq!(store.preferences().theme, ThemeChoice::System);
        assert_eq!(store.preferences().pet.name, "");
        assert!(store.preferences().effects_muted);
        let mut controls = store.preferences().controls.clone();
        controls.set_shortcut(crate::Binding::Wheel(0), None);
        store.set_controls(controls.clone());
        store.close_profile();
        enter(&mut store, WEB, B);
        assert_eq!(store.preferences().controls, crate::Controls::default());
        assert_eq!(store.preferences().theme, ThemeChoice::System);
        drop(store);

        let mut restored = PreferenceStore::device(Some(device));
        assert!(restored.preferences().effects_muted);
        assert!(!restored.preferences().reduce_motion);
        assert!(!restored.preferences().music_paused);
        enter(&mut restored, WEB, A);
        assert_eq!(restored.preferences().controls, controls);
        assert_eq!(fs::read_to_string(root.join("settings.json")).unwrap(), old);
        assert!(!root.join("settings.owner").exists());
        assert!(!root.join("profiles.lock").exists());
    }

    #[test]
    fn explorer_side_belongs_to_the_local_profile_and_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let device = dir.path().join(profile::DEVICE);
        let mut store = PreferenceStore::device(Some(device.clone()));
        enter(&mut store, WEB, A);
        store.set_explorer_side(ExplorerSide::Left);
        assert_eq!(store.preferences().explorer_side, ExplorerSide::Left);
        store.close_profile();
        assert_eq!(store.preferences().explorer_side, ExplorerSide::Right);
        drop(store);

        let mut restored = PreferenceStore::device(Some(device));
        enter(&mut restored, WEB, B);
        assert_eq!(restored.preferences().explorer_side, ExplorerSide::Right);
        restored.close_profile();
        enter(&mut restored, WEB, A);
        assert_eq!(restored.preferences().explorer_side, ExplorerSide::Left);
    }

    #[test]
    fn editor_preferences_survive_restart_per_profile() {
        let dir = tempfile::tempdir().unwrap();
        let open = || PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
        let mut store = open();
        enter(&mut store, WEB, A);
        assert!(!store.preferences().minimap_hidden);
        assert!(!store.preferences().sticky_scroll_hidden);
        store.set_minimap_hidden(true);
        store.set_sticky_scroll_hidden(true);
        drop(store);
        let mut restored = open();
        enter(&mut restored, WEB, A);
        assert!(restored.preferences().minimap_hidden);
        assert!(restored.preferences().sticky_scroll_hidden);
        restored.close_profile();
        enter(&mut restored, WEB, B);
        assert!(!restored.preferences().minimap_hidden);
        assert!(!restored.preferences().sticky_scroll_hidden);
    }

    #[test]
    fn panel_sizes_merge_per_dimension_and_stay_in_the_local_profile() {
        use crate::PanelSizes;
        let dir = tempfile::tempdir().unwrap();
        let open = || {
            let mut store = PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
            enter(&mut store, WEB, A);
            store
        };
        let mut first = open();
        let mut second = open();
        first.set_panel_sizes(PanelSizes {
            agents_width: Some(226),
            bottom_height: Some(155),
            ..Default::default()
        });
        second.set_panel_sizes(PanelSizes {
            explorer_width: Some(365),
            ..Default::default()
        });
        drop(first);
        drop(second);
        let mut restored = open();
        assert_eq!(
            restored.preferences().panel_sizes,
            PanelSizes {
                agents_width: Some(226),
                explorer_width: Some(365),
                bottom_height: Some(155)
            }
        );
        restored.close_profile();
        assert_eq!(restored.preferences().panel_sizes, PanelSizes::default());
        enter(&mut restored, WEB, B);
        assert_eq!(restored.preferences().panel_sizes, PanelSizes::default());
    }

    #[test]
    fn switching_accounts_and_restarting_without_network_keeps_the_draft_separate() {
        let dir = tempfile::tempdir().unwrap();
        let device = dir.path().join(profile::DEVICE);
        let mut store = PreferenceStore::device(Some(device.clone()));
        store.set_language(Language::Spanish);
        store.set_voice("es-1");
        store.set_voice_pending(true);
        enter(&mut store, WEB, A);
        assert_eq!(store.preferences().language, Some(Language::Spanish));
        assert!(store.preferences().voice_pending);
        store.set_theme(ThemeChoice::Dark);
        store.set_accent(AccentChoice::Fuchsia);
        store.set_language(Language::English);
        store.set_voice("en-2");
        store.set_reduce_motion(true);
        store.set_pet(Pet {
            name: "private".into(),
            ..Pet::default()
        });
        store.close_profile();
        assert_eq!(store.preferences().pet.name, "");
        assert_eq!(store.preferences().language, Some(Language::Spanish));
        assert!(!store.preferences().voice_pending);
        enter(&mut store, WEB, B);
        assert_eq!(store.preferences().theme, ThemeChoice::System);
        assert_eq!(store.preferences().voice.as_deref(), Some("es-1"));
        assert!(store.preferences().reduce_motion);
        store.set_accent(AccentChoice::Green);
        store.close_profile();
        enter(&mut store, WEB, A);
        assert_eq!(store.preferences().pet.name, "private");
        assert_eq!(store.preferences().accent, AccentChoice::Fuchsia);
        store.close_profile();
        enter(&mut store, "http://localhost:3000", A);
        assert_eq!(store.preferences().pet.name, "");
        drop(store);
        assert!(!fs::read_to_string(&device).unwrap().contains("private"));
        let mut restored = PreferenceStore::device(Some(device));
        enter(&mut restored, WEB, A);
        assert_eq!(restored.preferences().theme, ThemeChoice::Dark);
        assert_eq!(restored.preferences().accent, AccentChoice::Fuchsia);
        assert_eq!(restored.preferences().voice.as_deref(), Some("en-2"));
        assert!(restored.preferences().voice_pending);
        restored.close_profile();
        enter(&mut restored, WEB, B);
        assert_eq!(restored.preferences().accent, AccentChoice::Green);
        assert!(!restored.preferences().voice_pending);
    }

    #[test]
    fn a_reply_queued_before_sign_out_cannot_activate_the_old_profile() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
        let (notify, rx) = mpsc::channel();
        store.start_profile(WEB, A, move || notify.send(()).unwrap());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        store.close_profile();
        assert_eq!(store.poll_profile(), ProfileState::SignedOut);
        enter(&mut store, WEB, B);
        store.set_theme(ThemeChoice::Light);
        drop(store);
        let saved = crate::file::read(&profile::path(dir.path(), &profile::key(WEB, A))).unwrap();
        assert_eq!(saved.theme, ThemeChoice::System);
    }

    #[test]
    fn failed_writes_stay_with_their_owner_and_retry_when_that_owner_returns() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
        enter(&mut store, WEB, A);
        let path = profile::path(dir.path(), &profile::key(WEB, A));
        let lock = path.with_extension("lock");
        fs::create_dir(&lock).unwrap();
        store.set_accent(AccentChoice::Blue);
        assert_eq!(crate::tests::settle(&store), SaveState::Failed);
        store.close_profile();
        enter(&mut store, WEB, B);
        assert_eq!(store.preferences().accent, AccentChoice::Orange);
        assert_eq!(store.save_state(), SaveState::Saved);
        assert_eq!(store.restart_save_state(), SaveState::Failed);
        store.close_profile();
        fs::remove_dir(&lock).unwrap();
        enter(&mut store, WEB, A);
        assert_eq!(store.preferences().accent, AccentChoice::Blue);
        assert_eq!(crate::tests::settle(&store), SaveState::Saved);
        assert_eq!(crate::file::read(&path).unwrap().accent, AccentChoice::Blue);
    }

    #[test]
    fn a_damaged_profile_can_be_bypassed_without_overwriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
        let path = profile::path(dir.path(), &profile::key(WEB, A));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "damaged").unwrap();
        store.start_profile(WEB, A, || {});
        assert_eq!(await_state(&mut store), ProfileState::Failed);
        store.use_temporary_profile(WEB, A);
        assert!(store.projects_directory().is_none());
        store.set_theme(ThemeChoice::Dark);
        assert_eq!(store.save_state(), SaveState::Failed);
        store.close_profile();
        assert_eq!(store.preferences().theme, ThemeChoice::System);
        assert_eq!(fs::read_to_string(&path).unwrap(), "damaged");
    }

    #[test]
    fn controls_sync_is_scoped_to_the_origin_account_and_edit_generation() {
        let dir = tempfile::tempdir().unwrap();
        let open = || PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
        let mut store = open();
        assert!(store.controls_file(WEB, A).is_none());
        enter(&mut store, WEB, A);
        let file = store.controls_file(WEB, A).unwrap();
        assert!(store.controls_file(WEB, B).is_none());
        assert!(store.controls_file("https://other.example.org", A).is_none());
        let local = crate::Controls {
            start_menu: None,
            ..Default::default()
        };
        let generation = store.controls_generation();
        store.set_controls(local.clone());
        store.apply_synced_controls(&file, generation, crate::Controls::default());
        assert_eq!(store.preferences().controls, local);
        drop(store);
        let mut store = open();
        enter(&mut store, WEB, B);
        let pending = file.read().unwrap();
        assert!(pending.upload().is_some());
        store.apply_synced_controls(
            &file,
            store.controls_generation(),
            pending.uploaded(1).unwrap().unwrap(),
        );
        assert_eq!(store.preferences().controls, crate::Controls::default());
        assert!(store.controls_file(WEB, B).unwrap().read().unwrap().upload().is_none());
        store.close_profile();
        enter(&mut store, WEB, A);
        assert_eq!(store.preferences().controls, local);
        assert!(file.read().unwrap().upload().is_none());
    }

    #[test]
    fn local_directories_require_an_active_profile_and_never_cross_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
        assert_eq!(store.notes_directory(), None);
        assert_eq!(store.projects_directory(), None);
        enter(&mut store, WEB, A);
        let a = store.notes_directory().unwrap();
        let projects = store.projects_directory().unwrap();
        assert_eq!(projects, a.with_file_name("projects"));
        assert!(!projects.exists());
        assert!(a.starts_with(dir.path().join("profiles")));
        assert!(!a.exists());
        store.close_profile();
        assert_eq!(store.notes_directory(), None);
        assert_eq!(store.projects_directory(), None);
        enter(&mut store, WEB, B);
        assert_ne!(store.notes_directory().unwrap(), a);
        assert_ne!(store.projects_directory().unwrap(), projects);
        store.close_profile();
        enter(&mut store, WEB, A);
        assert_eq!(store.notes_directory().unwrap(), a);
        assert_eq!(store.projects_directory().unwrap(), projects);
    }

    #[test]
    fn two_windows_merge_transfers_wheel_slots_and_other_changes_on_disk() {
        use crate::{Binding, Panel, Shortcut, WheelAction};
        let dir = tempfile::tempdir().unwrap();
        let open = || {
            let mut store = PreferenceStore::device(Some(dir.path().join(profile::DEVICE)));
            enter(&mut store, WEB, A);
            store
        };
        let mut a = open();
        let mut b = open();
        let mut first = a.preferences().controls.clone();
        let mut second = b.preferences().controls.clone();
        let left = Binding::Panel(Panel::Left);
        let bottom = Binding::Panel(Panel::Bottom);
        let wheel = Binding::Wheel(0);
        let r = first.shortcut(wheel).unwrap();
        let j = Shortcut { key: 'J', ..r };
        first.set_shortcut(left, Some(r));
        first.wheels[0].slots[1] = Some(WheelAction::GitPull);
        second.set_shortcut(bottom, Some(j));
        second.wheels[0].slots[3] = Some(WheelAction::Settings);
        a.set_controls(first);
        b.set_controls(second);
        a.set_pet(Pet {
            name: "my pet".into(),
            ..Pet::default()
        });
        b.set_pet(Pet {
            follow: true,
            ..Pet::default()
        });
        drop(a);
        drop(b);
        let saved = open();
        let p = saved.preferences();
        assert_eq!(p.pet.name, "my pet");
        assert!(p.pet.follow);
        let c = &p.controls;
        assert!(c.valid());
        assert_eq!(c.shortcut(left), Some(r));
        assert_eq!(c.shortcut(bottom), Some(j));
        assert_eq!(c.shortcut(wheel), None);
        assert_eq!(c.wheels[0].slots[1], Some(WheelAction::GitPull));
        assert_eq!(c.wheels[0].slots[3], Some(WheelAction::Settings));
    }
}
