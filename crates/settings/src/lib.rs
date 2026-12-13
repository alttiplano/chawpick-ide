//! The person's choices on this computer, kept between runs: the language and the onboarding's
//! pause buttons. They live in `settings.json`, in the system's folder for app settings, read once
//! at startup and saved on a background thread after each change. A save writes only what changed,
//! so windows open at the same time keep each other's choices. Nothing here draws: the UI reads
//! [`Settings::preferences`] and calls the setters.

mod file;
mod location;
mod preferences;

use std::path::PathBuf;

use app_i18n::Language;

use file::Change;
pub use preferences::Preferences;

/// This computer's preferences and the file that keeps them. Dropping it waits for the save in
/// progress, so a change made just before the window closes isn't lost.
pub struct Settings {
    /// As read at startup, with this window's changes. Another window's later changes show up at
    /// the next start.
    preferences: Preferences,
    /// Whether a file was there at startup.
    found: bool,
    /// `None` when the system names no settings folder: then the choices last for this run.
    path: Option<PathBuf>,
    /// Started by the first change, so a run that changes nothing writes nothing.
    writer: Option<file::Writer>,
}

impl Settings {
    /// The preferences saved for `app_id`, such as `app_brand::MACHINE_NAME`. Reads them on the
    /// calling thread: the file is tiny, and the first screen needs the language.
    pub fn load(app_id: &str) -> Self {
        Self::open(location::settings_file(app_id))
    }

    fn open(path: Option<PathBuf>) -> Self {
        let saved = path.as_deref().and_then(file::read);
        Self {
            found: saved.is_some(),
            preferences: saved.unwrap_or_default(),
            path,
            writer: None,
        }
    }

    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Whether a preferences file was there at startup, even a damaged one. If not, this is the
    /// first run, or only a version without preferences ran here before.
    pub fn was_found(&self) -> bool {
        self.found
    }

    pub fn set_language(&mut self, language: Language) {
        self.change(Change::Language(language));
    }

    pub fn set_animation_paused(&mut self, paused: bool) {
        self.change(Change::AnimationPaused(paused));
    }

    pub fn set_music_paused(&mut self, paused: bool) {
        self.change(Change::MusicPaused(paused));
    }

    /// Applies `change`, and saves it if it changed anything.
    fn change(&mut self, change: Change) {
        if !change.apply(&mut self.preferences) {
            return;
        }
        if let Some(path) = &self.path {
            let writer = self.writer.get_or_insert_with(|| file::Writer::start(path.clone()));
            writer.save(change);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;

    /// A folder for one test in the system's temporary folder, removed when the test ends. It
    /// doesn't exist until something saves into it.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "app-settings-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            Self(std::env::temp_dir().join(name))
        }

        fn file(&self) -> PathBuf {
            self.0.join("settings.json")
        }

        fn open(&self) -> Settings {
            Settings::open(Some(self.file()))
        }

        /// Puts `text` where the settings file goes.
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

    #[test]
    fn choices_survive_a_restart() {
        let folder = Folder::new();
        let mut settings = folder.open();
        assert!(!settings.was_found());
        settings.set_language(Language::Spanish);
        settings.set_animation_paused(true);
        settings.set_music_paused(true);
        drop(settings);

        let settings = folder.open();
        assert!(settings.was_found());
        let expected = Preferences {
            language: Some(Language::Spanish),
            animation_paused: true,
            music_paused: true,
        };
        assert_eq!(settings.preferences(), &expected);
    }

    #[test]
    fn a_new_language_replaces_the_old_one() {
        let folder = Folder::new();
        let mut settings = folder.open();
        settings.set_music_paused(true);
        settings.set_language(Language::English);
        settings.set_language(Language::SimplifiedChinese);
        drop(settings);

        let settings = folder.open();
        assert_eq!(settings.preferences().language, Some(Language::SimplifiedChinese));
        assert!(settings.preferences().music_paused);
    }

    #[test]
    fn nothing_is_written_until_something_changes() {
        let folder = Folder::new();
        let mut settings = folder.open();
        settings.set_animation_paused(false);
        settings.set_music_paused(false);
        drop(settings);
        assert!(!folder.0.exists());
    }

    #[test]
    fn saving_leaves_the_file_and_its_lock() {
        let folder = Folder::new();
        let mut settings = folder.open();
        settings.set_language(Language::Spanish);
        drop(settings);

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
        // The second window started before the first chose a language, and only pauses.
        second.set_animation_paused(true);
        drop(second);

        let expected = Preferences {
            language: Some(Language::Spanish),
            animation_paused: true,
            music_paused: false,
        };
        assert_eq!(folder.open().preferences(), &expected);
    }

    #[test]
    fn simultaneous_saves_lose_nothing() {
        // Without the lock, two of three windows saving at once often keep only one choice.
        for _ in 0..25 {
            let folder = Folder::new();
            let windows: Vec<Settings> = (0..3).map(|_| folder.open()).collect();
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
            };
            assert_eq!(folder.open().preferences(), &expected);
        }
    }

    #[test]
    fn a_newer_format_is_left_as_it_is() {
        let folder = Folder::new();
        let newer = r#"{"format": 2, "language": "es", "added_later": [1, 2]}"#;
        folder.write(newer);
        let mut settings = folder.open();
        assert_eq!(settings.preferences().language, Some(Language::Spanish));
        settings.set_music_paused(true);
        assert!(settings.preferences().music_paused);
        drop(settings);
        assert_eq!(fs::read_to_string(folder.file()).unwrap(), newer);
    }

    #[test]
    fn unknown_fields_survive_a_save() {
        let folder = Folder::new();
        folder.write(r#"{"format": 1, "language": "es", "added_later": true}"#);
        let mut settings = folder.open();
        settings.set_animation_paused(true);
        drop(settings);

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
        let settings = folder.open();
        assert!(settings.was_found());
        assert_eq!(settings.preferences(), &Preferences::default());
    }

    #[test]
    fn an_oversized_file_is_neither_loaded_nor_replaced() {
        let folder = Folder::new();
        let json = r#"{"format":2,"language":"es"}"#;
        let oversized = format!("{json}{}", " ".repeat(64 * 1024 + 1 - json.len()));
        folder.write(&oversized);
        let mut settings = folder.open();
        assert_eq!(settings.preferences(), &Preferences::default());
        settings.set_music_paused(true);
        drop(settings);
        assert!(fs::read_to_string(folder.file()).unwrap() == oversized);
    }

    #[test]
    fn a_save_cannot_make_the_file_too_large_to_read() {
        let folder = Folder::new();
        let original = format!(r#"{{"language":"es","extra":"{}"}}"#, "x".repeat(64 * 1024 - 40));
        folder.write(&original);
        let mut settings = folder.open();
        assert_eq!(settings.preferences().language, Some(Language::Spanish));
        settings.set_music_paused(true);
        drop(settings);
        assert!(fs::read_to_string(folder.file()).unwrap() == original);
    }

    #[test]
    fn without_a_settings_folder_choices_last_for_the_run() {
        let mut settings = Settings::open(None);
        settings.set_language(Language::English);
        assert!(!settings.was_found());
        assert_eq!(settings.preferences().language, Some(Language::English));
    }
}
