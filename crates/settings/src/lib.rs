//! The person's choices on this computer, kept between runs: the language and the onboarding's
//! pause buttons. They live in `settings.json`, in the system's folder for app settings, read once
//! at startup and saved on a background thread after each change. Nothing here draws: the UI reads
//! [`Settings::preferences`] and calls the setters.

mod file;
mod location;
mod preferences;

use std::path::PathBuf;

use app_i18n::Language;

pub use preferences::Preferences;

/// This computer's preferences and the file that keeps them. Dropping it waits for the save in
/// progress, so a change made just before the window closes isn't lost.
pub struct Settings {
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
        self.change(|preferences| preferences.language = Some(language));
    }

    pub fn set_animation_paused(&mut self, paused: bool) {
        self.change(|preferences| preferences.animation_paused = paused);
    }

    pub fn set_music_paused(&mut self, paused: bool) {
        self.change(|preferences| preferences.music_paused = paused);
    }

    /// Applies `edit`, and saves if it changed anything.
    fn change(&mut self, edit: impl FnOnce(&mut Preferences)) {
        let before = self.preferences.clone();
        edit(&mut self.preferences);
        if self.preferences == before {
            return;
        }
        if let Some(path) = &self.path {
            let writer = self.writer.get_or_insert_with(|| file::Writer::start(path.clone()));
            writer.save(self.preferences.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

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
    fn saving_leaves_only_the_file() {
        let folder = Folder::new();
        let mut settings = folder.open();
        settings.set_language(Language::Spanish);
        drop(settings);

        let names: Vec<_> = fs::read_dir(&folder.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["settings.json"]);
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
    fn an_oversized_file_is_not_read() {
        let folder = Folder::new();
        folder.write(&format!(r#"{{"language": "es"{}}}"#, " ".repeat(70 * 1024)));
        assert_eq!(folder.open().preferences(), &Preferences::default());
    }

    #[test]
    fn without_a_settings_folder_choices_last_for_the_run() {
        let mut settings = Settings::open(None);
        settings.set_language(Language::English);
        assert!(!settings.was_found());
        assert_eq!(settings.preferences().language, Some(Language::English));
    }
}
