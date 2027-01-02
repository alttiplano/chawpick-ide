mod controls;
mod file;
mod location;
mod preferences;
mod profiles;
mod radar;
mod typography;

use std::path::PathBuf;

use app_i18n::Language;

pub use controls::{
    Binding, Controls, ExplorerTab, GitCommand, Mode, Panel, SettingsCategory, Shortcut, ShortcutIssue, Wheel,
    WheelAction,
};
use file::Change;
pub use file::control_sync::{ControlsFile, ControlsReview, ControlsSnapshot};
pub use preferences::{
    AccentChoice, Agent, AgentShortcuts, Companion, ExplorerSide, OnboardingStep, PanelSizes, Pet, Preferences,
    ThemeChoice,
};
pub use profiles::ProfileState;
pub use radar::{RadarInterval, RadarMetric, RadarPreferences};
pub use typography::{FontChoice, FontWeight, Typeface, Typography};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    Saved,
    Pending,
    Failed,
}

/// Local preferences. Dropping the handle waits for pending writes.
pub struct PreferenceStore {
    preferences: Preferences,
    controls_generation: u64,
    #[cfg(test)]
    found: bool,
    profiles: Option<Box<profiles::Profiles>>,
    volatile: bool,
    // Without a settings directory, changes last only for this run.
    path: Option<PathBuf>,
    writer: Option<file::Writer>,
}

impl PreferenceStore {
    /// Only device settings and the onboarding draft are visible before sign-in.
    pub fn load(app_id: &str) -> Self {
        Self::device(location::settings_file(app_id))
    }

    /// Loads preferences from a specific file path, useful for isolated profiles and tests.
    pub fn load_from(path: PathBuf) -> Self {
        Self::open(Some(path))
    }

    fn open(path: Option<PathBuf>) -> Self {
        let saved = path.as_deref().and_then(file::read);
        Self {
            #[cfg(test)]
            found: saved.is_some(),
            profiles: None,
            controls_generation: 0,
            volatile: false,
            preferences: saved.unwrap_or_default(),
            path,
            writer: None,
        }
    }

    pub fn save_state(&self) -> SaveState {
        if self.volatile {
            return SaveState::Failed;
        }
        let device = self.writer.as_ref().map_or(SaveState::Saved, file::Writer::state);
        let profile = self.profiles.as_ref().map_or(SaveState::Saved, |p| p.active_save());
        match (device, profile) {
            (SaveState::Failed, _) | (_, SaveState::Failed) => SaveState::Failed,
            (SaveState::Pending, _) | (_, SaveState::Pending) => SaveState::Pending,
            _ => SaveState::Saved,
        }
    }

    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Retry only unsaved fields, without blocking the caller or making a clean profile dirty.
    pub fn retry_failed_save(&self) {
        if let Some(profiles) = &self.profiles {
            profiles.retry();
        }
        if let Some(writer) = &self.writer {
            writer.retry_failed();
        }
    }

    /// Reports whether a file existed at startup, including a damaged file.
    #[cfg(test)]
    fn was_found(&self) -> bool {
        self.found
    }

    pub fn set_language(&mut self, language: Language) {
        self.change(Change::Language(language));
    }

    pub fn set_voice(&mut self, id: &str) {
        self.change(Change::Voice(id.to_owned()));
    }

    pub fn set_voice_pending(&mut self, pending: bool) {
        self.change(Change::VoicePending(pending));
    }

    pub fn set_accent(&mut self, accent: AccentChoice) {
        self.change(Change::Accent(accent));
    }

    pub fn set_explorer_side(&mut self, side: ExplorerSide) {
        self.change(Change::ExplorerSide(side));
    }

    pub fn set_minimap_hidden(&mut self, hidden: bool) {
        self.change(Change::MinimapHidden(hidden));
    }

    pub fn set_sticky_scroll_hidden(&mut self, hidden: bool) {
        self.change(Change::StickyScrollHidden(hidden));
    }

    pub fn set_panel_sizes(&mut self, sizes: PanelSizes) {
        self.change(Change::PanelSizes(sizes));
    }

    pub fn set_theme(&mut self, theme: ThemeChoice) {
        self.change(Change::Theme(theme));
    }

    pub fn set_onboarding_step(&mut self, step: OnboardingStep) {
        self.change(Change::OnboardingStep(step));
    }

    pub fn set_animation_paused(&mut self, paused: bool) {
        self.change(Change::AnimationPaused(paused));
    }

    pub fn set_music_paused(&mut self, paused: bool) {
        self.change(Change::MusicPaused(paused));
    }

    pub fn set_radar(&mut self, value: RadarPreferences) {
        self.change(Change::Radar(value));
    }

    /// Changes only on a confirmed local controls edit.
    pub fn controls_generation(&self) -> u64 {
        self.controls_generation
    }

    pub fn set_controls(&mut self, value: Controls) {
        if value == self.preferences.controls || !value.valid() || !value.can_replace(&self.preferences.controls) {
            return;
        }
        self.controls_generation = self.controls_generation.wrapping_add(1);
        self.change(Change::Controls(Box::new(value)));
    }

    pub fn set_agent_shortcuts(&mut self, value: AgentShortcuts) {
        self.change(Change::AgentShortcuts(value));
    }

    pub fn set_pet(&mut self, value: Pet) {
        if !(value.name.chars().count() <= 24 && !value.name.chars().any(char::is_control)) {
            return;
        }
        self.change(Change::Pet(value));
    }

    pub fn set_typography(&mut self, value: Typography) {
        if !value.valid() {
            return;
        }
        self.change(Change::Typography(value));
    }

    pub fn set_reduce_motion(&mut self, value: bool) {
        self.change(Change::ReduceMotion(value));
    }

    pub fn set_effects_muted(&mut self, value: bool) {
        self.change(Change::EffectsMuted(value));
    }

    pub fn set_terminal_history(&mut self, value: bool) {
        self.change(Change::TerminalHistory(value));
    }

    pub fn set_start_bottom(&mut self, value: bool) {
        self.change(Change::StartBottom(value));
    }

    fn change(&mut self, change: Change) {
        let edit = file::Edit::new(change, &self.preferences);
        if !edit.change.apply(&mut self.preferences) {
            return;
        }
        let edit = if let Some(profiles) = &mut self.profiles {
            let Some(edit) = profiles.route(edit) else {
                return;
            };
            edit
        } else {
            edit
        };
        if let Some(path) = &self.path {
            let writer = self.writer.get_or_insert_with(|| file::Writer::start(path.clone()));
            writer.save(edit);
        } else {
            self.volatile = true;
        }
    }
}

// ----------------------------- MARK: Persistence tests

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;

    // The directory must stay absent until the first write.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "app-preferences-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            Self(std::env::temp_dir().join(name))
        }

        fn file(&self) -> PathBuf {
            self.0.join("settings.json")
        }

        fn open(&self) -> PreferenceStore {
            PreferenceStore::open(Some(self.file()))
        }

        fn write(&self, text: &str) {
            fs::create_dir_all(&self.0).unwrap();
            fs::write(self.file(), text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(super) fn settle(store: &PreferenceStore) -> SaveState {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while store.save_state() == SaveState::Pending {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(std::time::Duration::from_millis(5));
        }
        store.save_state()
    }

    #[test]
    fn previous_radar_profiles_keep_pins_and_charts_with_a_two_second_interval() {
        let folder = Folder::new();
        folder.write(r#"{"radar":{"pinned":["gpu"],"charts":false}}"#);
        let store = folder.open();
        let radar = &store.preferences().radar;
        assert_eq!(radar.pinned, [RadarMetric::Gpu].into());
        assert!(!radar.charts);
        assert_eq!(radar.interval.seconds(), 2);
    }

    #[test]
    fn existing_profiles_get_default_pins_and_can_persist_an_empty_selection() {
        let folder = Folder::new();
        folder.write(r#"{"language":"es","theme":"dark","other":42}"#);
        let mut store = folder.open();
        let mut radar = store.preferences().radar.clone();
        assert_eq!(radar.pinned, [RadarMetric::Cpu, RadarMetric::Ram].into());
        radar.pinned.clear();
        radar.charts = false;
        radar.interval = RadarInterval::FiveSeconds;
        store.set_radar(radar.clone());
        drop(store);
        let reopened = folder.open();
        assert_eq!(reopened.preferences().radar, radar);
        assert_eq!(reopened.preferences().theme, ThemeChoice::Dark);
        let file: serde_json::Value = serde_json::from_slice(&fs::read(folder.file()).unwrap()).unwrap();
        assert_eq!(file["other"], 42);
    }

    #[test]
    fn agent_sharing_starts_enabled_and_remembers_opt_out() {
        let folder = Folder::new();
        let mut store = folder.open();
        let mut layout = store.preferences().agent_shortcuts.clone();
        assert!(layout.is_shared());
        layout.toggle_shared();
        store.set_agent_shortcuts(layout);
        drop(store);
        assert!(!folder.open().preferences().agent_shortcuts.is_shared());
    }

    #[test]
    fn legacy_agent_counts_preserve_selection_and_sharing() {
        let folder = Folder::new();
        folder.write(r#"{"format":1,"language":"es"}"#);
        assert_eq!(folder.open().preferences().agent_shortcuts, AgentShortcuts::default());
        for (shared, expected) in [("65535", true), ("null", false)] {
            folder.write(&format!(r#"{{"format":1,"agent_shortcuts":{{"selected":"claude_code","individual":{{"codex":8}},"shared":{shared}}}}}"#));
            let mut store = folder.open();
            let mut layout = store.preferences().agent_shortcuts.clone();
            assert_eq!(layout.selected, Agent::ClaudeCode);
            assert_eq!(layout.is_shared(), expected);
            layout.toggle_shared();
            store.set_agent_shortcuts(layout.clone());
            drop(store);
            assert_eq!(folder.open().preferences().agent_shortcuts, layout);
        }
    }

    #[test]
    fn a_failed_save_retries_local_fields_and_preserves_another_windows_edits() {
        let folder = Folder::new();
        let mut store = folder.open();
        let lock = folder.file().with_extension("lock");
        fs::create_dir_all(&lock).unwrap();
        store.set_theme(ThemeChoice::Dark);
        store.set_accent(AccentChoice::Fuchsia);
        store.set_voice("es-1");
        assert_eq!(settle(&store), SaveState::Failed);

        fs::remove_dir(lock).unwrap();
        folder.write(r#"{"language":"es"}"#);
        store.set_voice("es-2");
        assert_eq!(settle(&store), SaveState::Saved);
        let disk = folder.open();
        assert_eq!(disk.preferences().accent, AccentChoice::Fuchsia);
        assert_eq!(disk.preferences().theme, ThemeChoice::Dark);
        assert_eq!(disk.preferences().voice.as_deref(), Some("es-2"));
        assert_eq!(disk.preferences().language, Some(Language::Spanish));
    }

    #[test]
    fn retry_does_not_require_changing_another_preference() {
        let folder = Folder::new();
        let mut store = folder.open();
        store.retry_failed_save();
        assert!(!folder.0.exists());
        folder.write(r#"{"format":999}"#);
        store.set_music_paused(true);
        assert_eq!(settle(&store), SaveState::Failed);
        store.retry_failed_save();
        assert_eq!(settle(&store), SaveState::Failed);
        assert_eq!(fs::read_to_string(folder.file()).unwrap(), r#"{"format":999}"#);
        folder.write("{}");
        store.retry_failed_save();
        assert_eq!(settle(&store), SaveState::Saved);
        assert!(folder.open().preferences().music_paused);
    }

    #[test]
    fn closing_during_a_slow_save_preserves_both_edits() {
        let folder = Folder::new();
        folder.write(r#"{"language":"zh-CN"}"#);
        let lock = fs::File::create(folder.file().with_extension("lock")).unwrap();
        lock.lock().unwrap();
        let mut store = folder.open();
        store.set_animation_paused(true);

        // Another window finishes a slow save while this one is closing.
        thread::scope(|scope| {
            scope.spawn(move || drop(store));
            thread::sleep(std::time::Duration::from_millis(450));
            folder.write(r#"{"language":"zh-CN","music_paused":true}"#);
            lock.unlock().unwrap();
        });

        let expected = Preferences {
            language: Some(Language::SimplifiedChinese),
            animation_paused: true,
            music_paused: true,
            ..Preferences::default()
        };
        assert_eq!(folder.open().preferences(), &expected);
    }

    #[test]
    fn a_held_lock_cannot_block_shutdown_indefinitely() {
        let folder = Folder::new();
        folder.write("{}");
        let lock = fs::File::create(folder.file().with_extension("lock")).unwrap();
        lock.lock().unwrap();
        let mut store = folder.open();
        store.set_music_paused(true);
        let (send, receive) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            drop(store);
            send.send(()).unwrap();
        });
        let result = receive.recv_timeout(std::time::Duration::from_secs(2));
        drop(lock);
        worker.join().unwrap();
        result.unwrap();
        assert_eq!(fs::read_to_string(folder.file()).unwrap(), "{}");
    }

    #[test]
    fn pending_saves_and_read_only_formats_block_restart() {
        let folder = Folder::new();
        let mut store = folder.open();
        store.set_language(Language::Spanish);
        assert_eq!(settle(&store), SaveState::Saved);
        folder.write(r#"{"format":999}"#);
        store.set_language(Language::English);
        assert_eq!(settle(&store), SaveState::Failed);
    }

    #[test]
    fn unsaved_settings_block_restart() {
        let mut store = PreferenceStore::open(None);
        assert_eq!(store.save_state(), SaveState::Saved);
        store.set_language(Language::Spanish);
        assert_eq!(store.save_state(), SaveState::Failed);
    }

    #[test]
    fn missing_or_unknown_accent_preserves_the_profile() {
        let folder = Folder::new();
        for json in [r#"{"theme":"dark"}"#, r#"{"theme":"dark","accent":"future"}"#] {
            folder.write(json);
            let store = folder.open();
            assert_eq!(store.preferences().accent, AccentChoice::Orange);
            assert_eq!(store.preferences().theme, ThemeChoice::Dark);
        }
    }

    #[test]
    fn choices_survive_a_restart() {
        let folder = Folder::new();
        let mut store = folder.open();
        assert!(!store.was_found());
        store.set_language(Language::Spanish);
        store.set_voice("es-3");
        store.set_theme(ThemeChoice::Light);
        store.set_accent(AccentChoice::Blue);
        store.set_onboarding_step(OnboardingStep::Appearance);
        store.set_animation_paused(true);
        store.set_music_paused(true);
        drop(store);

        let store = folder.open();
        assert!(store.was_found());
        let expected = Preferences {
            language: Some(Language::Spanish),
            voice: Some("es-3".to_owned()),
            voice_pending: false,
            theme: ThemeChoice::Light,
            accent: AccentChoice::Blue,
            onboarding_step: OnboardingStep::Appearance,
            animation_paused: true,
            music_paused: true,
            ..Preferences::default()
        };
        assert_eq!(store.preferences(), &expected);
    }

    #[test]
    fn a_new_language_replaces_the_old_one() {
        let folder = Folder::new();
        let mut store = folder.open();
        store.set_music_paused(true);
        store.set_language(Language::English);
        store.set_language(Language::SimplifiedChinese);
        drop(store);

        let store = folder.open();
        assert_eq!(store.preferences().language, Some(Language::SimplifiedChinese));
        assert!(store.preferences().music_paused);
    }

    #[test]
    fn nothing_is_written_until_something_changes() {
        let folder = Folder::new();
        let mut store = folder.open();
        store.set_animation_paused(false);
        store.set_music_paused(false);
        drop(store);
        assert!(!folder.0.exists());
    }

    #[test]
    fn saving_leaves_the_file_and_its_lock() {
        let folder = Folder::new();
        let mut store = folder.open();
        store.set_language(Language::Spanish);
        drop(store);

        let mut names: Vec<_> = fs::read_dir(&folder.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["settings.json", "settings.lock"]);
    }

    #[test]
    fn windows_keep_each_others_choices() {
        let folder = Folder::new();
        let mut first = folder.open();
        let mut second = folder.open();
        first.set_language(Language::Spanish);
        drop(first);
        // This window opened before the language changed.
        second.set_animation_paused(true);
        drop(second);

        let expected = Preferences {
            language: Some(Language::Spanish),
            animation_paused: true,
            ..Preferences::default()
        };
        assert_eq!(folder.open().preferences(), &expected);
    }

    #[test]
    fn simultaneous_saves_lose_nothing() {
        for _ in 0..25 {
            let folder = Folder::new();
            let windows: Vec<PreferenceStore> = (0..3).map(|_| folder.open()).collect();
            let start = Barrier::new(windows.len());
            thread::scope(|scope| {
                for (index, mut window) in windows.into_iter().enumerate() {
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        match index {
                            0 => window.set_language(Language::SimplifiedChinese),
                            1 => window.set_animation_paused(true),
                            _ => window.set_music_paused(true),
                        }
                    });
                }
            });

            let expected = Preferences {
                language: Some(Language::SimplifiedChinese),
                animation_paused: true,
                music_paused: true,
                ..Preferences::default()
            };
            assert_eq!(folder.open().preferences(), &expected);
        }
    }

    #[test]
    fn a_newer_format_is_left_as_it_is() {
        let folder = Folder::new();
        let newer = r#"{"format": 2, "language": "es", "added_later": [1, 2]}"#;
        folder.write(newer);
        let mut store = folder.open();
        assert_eq!(store.preferences().language, Some(Language::Spanish));
        store.set_music_paused(true);
        assert!(store.preferences().music_paused);
        drop(store);
        assert_eq!(fs::read_to_string(folder.file()).unwrap(), newer);
    }

    #[test]
    fn unknown_fields_survive_a_save() {
        let folder = Folder::new();
        folder.write(r#"{"format": 1, "language": "es", "added_later": true}"#);
        let mut store = folder.open();
        store.set_animation_paused(true);
        drop(store);

        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(folder.file()).unwrap()).unwrap();
        let expected = serde_json::json!({
            "format": 1,
            "language": "es",
            "animation_paused": true,
            "added_later": true,
        });
        assert_eq!(saved, expected);
    }

    #[test]
    fn a_damaged_file_counts_as_found_with_nothing_chosen() {
        let folder = Folder::new();
        folder.write(r#"{"language": "es""#);
        let store = folder.open();
        assert!(store.was_found());
        assert_eq!(store.preferences(), &Preferences::default());
    }

    #[test]
    fn an_oversized_file_is_neither_loaded_nor_replaced() {
        let folder = Folder::new();
        let json = r#"{"format":2,"language":"es"}"#;
        let oversized = format!("{json}{}", " ".repeat(64 * 1024 + 1 - json.len()));
        folder.write(&oversized);
        let mut store = folder.open();
        assert_eq!(store.preferences(), &Preferences::default());
        store.set_music_paused(true);
        drop(store);
        assert!(fs::read_to_string(folder.file()).unwrap() == oversized);
    }

    #[test]
    fn a_save_cannot_make_the_file_too_large_to_read() {
        let folder = Folder::new();
        let original = format!(r#"{{"language":"es","extra":"{}"}}"#, "x".repeat(64 * 1024 - 40));
        folder.write(&original);
        let mut store = folder.open();
        assert_eq!(store.preferences().language, Some(Language::Spanish));
        store.set_music_paused(true);
        drop(store);
        assert!(fs::read_to_string(folder.file()).unwrap() == original);
    }

    #[test]
    fn without_a_settings_folder_choices_last_for_the_run() {
        let mut store = PreferenceStore::open(None);
        store.set_language(Language::English);
        assert!(!store.was_found());
        assert_eq!(store.preferences().language, Some(Language::English));
    }
}

#[cfg(test)]
mod editor_tests {
    use super::*;

    #[test]
    fn wheel_settings_destinations_round_trip_alongside_the_original_action() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let mut store = PreferenceStore::load_from(path.clone());
        let mut controls = Controls::default();
        let original: WheelAction = serde_json::from_str(r#""settings""#).unwrap();
        assert_eq!(controls.wheels[0].slots[0], Some(original));
        let mut wheel = Wheel::empty("Preferences".into());
        wheel.slots = SettingsCategory::ALL.map(|category| {
            let action = WheelAction::OpenSettings(category);
            assert!(action.runnable());
            Some(action)
        });
        controls.wheels.push(wheel);
        store.set_controls(controls.clone());
        drop(store);
        let restored = PreferenceStore::load_from(path);
        assert_eq!(restored.preferences().controls, controls);
    }

    #[test]
    fn existing_profile_accepts_new_settings_and_restores_them() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        std::fs::write(&path, r#"{"format":1,"language":"es","accent":"orange","unknown":54}"#).unwrap();
        let mut store = PreferenceStore::load_from(path.clone());
        let mut controls = Controls::default();
        assert_eq!(store.preferences().controls, controls);
        let old = controls.panels[0];
        controls.panels[0].as_mut().unwrap().key = 'D';
        controls.wheels[0].shortcut = old;
        controls.wheels.push(Wheel::empty("Desktop".into()));
        controls.wheels[1].slots[1] = Some(WheelAction::BunDev);
        store.set_controls(controls.clone());
        store.set_pet(Pet {
            companion: Companion::Orbit,
            ..Pet::default()
        });
        let typography = Typography {
            terminal_size: 19,
            interface: FontChoice {
                family: Typeface::Inter,
                size: 17,
                weight: FontWeight::Medium,
            },
            code: FontChoice {
                family: Typeface::SpaceMono,
                size: 15,
                weight: FontWeight::Bold,
            },
        };
        store.set_typography(typography);
        assert!(store.preferences().terminal_history);
        store.set_terminal_history(false);
        store.set_start_bottom(true);
        store.set_effects_muted(true);
        store.set_reduce_motion(true);
        drop(store);
        let store = PreferenceStore::load_from(path.clone());
        let p = store.preferences();
        assert_eq!(p.language, Some(Language::Spanish));
        assert_eq!(p.accent, AccentChoice::Orange);
        assert_eq!(p.controls, controls);
        assert_eq!(p.pet.companion, Companion::Orbit);
        assert!(!p.terminal_history);
        assert!(p.start_bottom && p.effects_muted && p.reduce_motion);
        assert_eq!(p.typography, typography);
        assert!(std::fs::read_to_string(path).unwrap().contains("unknown"));
    }

    #[test]
    fn old_typography_survives_a_code_change_and_invalid_choices_are_isolated() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        std::fs::write(&path, r#"{"typography":{"monospace":true,"size":17}}"#).unwrap();
        let mut store = PreferenceStore::load_from(path.clone());
        let mut fonts = store.preferences().typography;
        assert_eq!(fonts.interface.family, Typeface::Monospace);
        assert_eq!(fonts.interface.size, 17);
        assert_eq!(fonts.code, FontChoice::CODE);
        assert_eq!(fonts.terminal_size, FontChoice::CODE.size);
        fonts.code.family = Typeface::JetBrainsMono;
        store.set_typography(fonts);
        drop(store);
        assert_eq!(PreferenceStore::load_from(path.clone()).preferences().typography, fonts);
        for invalid in [
            r#"{"family":"future"}"#,
            r#"{"family":"inter"}"#,
            r#"{"family":"space_mono","weight":"medium"}"#,
            r#"{"family":"fira_code","size":99}"#,
        ] {
            let raw = format!(r#"{{"typography":{{"interface":{{"family":"geist"}},"code":{invalid}}}}}"#);
            std::fs::write(&path, raw).unwrap();
            let store = PreferenceStore::load_from(path.clone());
            assert_eq!(store.preferences().typography.interface.family, Typeface::Geist);
            assert_eq!(store.preferences().typography.code, FontChoice::CODE);
        }
    }

    #[test]
    fn terminal_size_migrates_without_changing_the_code_font() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        for extra in ["", r#","terminal_size":100"#, r#","terminal_size":"bad""#] {
            let old = format!(r#"{{"typography":{{"code":{{"family":"monospace","size":19}}{extra}}}}}"#);
            std::fs::write(&path, old).unwrap();
            let mut store = PreferenceStore::load_from(path.clone());
            let mut fonts = store.preferences().typography;
            assert_eq!(fonts.code.size, 19);
            assert_eq!(fonts.terminal_size, FontChoice::CODE.size);
            fonts.terminal_size = 12;
            store.set_typography(fonts);
            drop(store);
            assert_eq!(PreferenceStore::load_from(path.clone()).preferences().typography, fonts);
        }
    }

    #[test]
    fn start_menu_migration_and_backquote_reassignment_survive_reload() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let mut controls = Controls::default();
        controls.panels.swap(0, 1);
        let mut legacy = serde_json::json!({"format":1,"controls":controls});
        legacy["controls"].as_object_mut().unwrap().remove("start_menu");
        std::fs::write(&path, legacy.to_string()).unwrap();
        let mut store = PreferenceStore::load_from(path.clone());
        assert_eq!(store.preferences().controls, controls);

        let menu = Controls::DEFAULT_START_MENU;
        let ctrl = Shortcut { alt: false, ..menu };
        controls.set_shortcut(Binding::ToggleMode, Some(ctrl));
        controls.set_shortcut(Binding::Panel(Panel::Left), Some(Shortcut { shift: true, ..ctrl }));
        controls.set_shortcut(Binding::Wheel(0), Some(menu));
        assert_eq!(controls.start_menu, None);
        store.set_controls(controls.clone());
        drop(store);
        assert_eq!(PreferenceStore::load_from(path).preferences().controls, controls);
    }

    #[test]
    fn explorer_defaults_respect_legacy_bindings_and_explicitly_cleared_keys() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        let [files, git, _] = Controls::default_explorer();
        for owner in [Binding::Panel(Panel::Left), Binding::Wheel(0)] {
            let mut controls = Controls::default();
            controls.set_shortcut(owner, files);
            let mut legacy = serde_json::json!({"format":1,"controls":controls});
            legacy["controls"].as_object_mut().unwrap().remove("explorer");
            legacy["controls"]["modes"] = serde_json::json!([null, git]);
            std::fs::write(&path, legacy.to_string()).unwrap();
            let mut store = PreferenceStore::load_from(path.clone());
            assert_eq!(store.preferences().controls, controls);
            controls.set_shortcut(Binding::Explorer(ExplorerTab::Files), git);
            store.set_controls(controls.clone());
            drop(store);
            assert_eq!(
                PreferenceStore::load_from(path.clone()).preferences().controls,
                controls
            );
        }
    }

    #[test]
    fn transferred_shortcuts_survive_restart_and_load_legacy_panels() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"format":1,"controls":{"panels":[
            {"key":"2","alt":false,"ctrl":true,"shift":false},
            {"key":"W","alt":true,"ctrl":false,"shift":false},
            {"key":"E","alt":true,"ctrl":false,"shift":false}],
            "wheels":[{"name":"Web","shortcut":null,"slots":[null,null,null,null,null,null,null,null]}]}}"#,
        )
        .unwrap();
        let mut store = PreferenceStore::load_from(path.clone());
        let mut controls = store.preferences().controls.clone();
        let key = controls.panels[0].unwrap();
        assert_eq!(key.key, '2');
        assert_eq!(controls.wheels[0], Wheel::default());
        assert_eq!(controls.wheels[1].name, "Web");
        assert_eq!(controls.wheels[1].slots, [None; 8]);
        assert_eq!(controls.wheels[1].shortcut, None);
        controls.set_shortcut(Binding::Wheel(0), Some(key));
        store.set_controls(controls);
        drop(store);
        let restored = PreferenceStore::load_from(path);
        let controls = &restored.preferences().controls;
        assert_eq!(controls.panels[0], None);
        assert_eq!(controls.lookup(key), Some(Binding::Wheel(0)));
        assert_eq!(controls.wheels.len(), 2);
    }

    #[test]
    fn rejects_ambiguous_bindings_or_missing_wheels() {
        let mut controls = Controls::default();
        controls.wheels[0].shortcut = controls.panels[0];
        assert!(!controls.valid());
        controls.wheels.clear();
        assert!(!controls.valid());
        let mut controls = Controls::default();
        controls.panels[0] = controls.panels[1];
        assert!(!controls.valid());
    }
}
