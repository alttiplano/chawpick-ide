use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use app_i18n::Language;

use crate::{OnboardingStep, Preferences, ThemeChoice};

// ----------------------------- MARK: File format

// Bump the format for changes in meaning. Unknown fields survive a save.
const FORMAT: u64 = 1;

const MAX_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Language(Language),
    Voice(String),
    VoicePending(bool),
    Theme(ThemeChoice),
    OnboardingStep(OnboardingStep),
    AnimationPaused(bool),
    MusicPaused(bool),
}

impl Change {
    pub fn apply(&self, preferences: &mut Preferences) -> bool {
        let before = preferences.clone();
        match self {
            Self::Language(language) => preferences.language = Some(*language),
            Self::VoicePending(value) => preferences.voice_pending = *value,
            Self::Voice(id) => preferences.voice = Some(id.clone()),
            Self::Theme(theme) => preferences.theme = *theme,
            Self::OnboardingStep(step) => preferences.onboarding_step = *step,
            Self::AnimationPaused(paused) => preferences.animation_paused = *paused,
            Self::MusicPaused(paused) => preferences.music_paused = *paused,
        }
        *preferences != before
    }

    // These keys are part of the on-disk format.
    fn field(&self) -> (&'static str, Value) {
        match self {
            Self::Language(language) => ("language", language.tag().into()),
            Self::VoicePending(value) => ("voice_pending", (*value).into()),
            Self::Voice(id) => ("voice", id.as_str().into()),
            Self::Theme(theme) => ("theme", serde_json::json!(theme)),
            Self::OnboardingStep(step) => ("onboarding_step", serde_json::json!(step)),
            Self::AnimationPaused(paused) => ("animation_paused", (*paused).into()),
            Self::MusicPaused(paused) => ("music_paused", (*paused).into()),
        }
    }
}

// ----------------------------- MARK: Loading preferences

/// Only a missing file returns `None`. Unreadable files count as found with defaults.
pub fn read(path: &Path) -> Option<Preferences> {
    match read_text(path) {
        Ok(Some(text)) => Some(parse(&text)),
        Ok(None) => None,
        Err(_) => Some(Preferences::default()),
    }
}

fn read_text(path: &Path) -> io::Result<Option<String>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    check_size(&text)?;
    Ok(Some(text))
}

fn check_size(text: &str) -> io::Result<()> {
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "too big for a preferences file",
        ));
    }
    Ok(())
}

// Recover known fields independently, even when the format version differs.
fn parse(text: &str) -> Preferences {
    let Ok(Value::Object(fields)) = serde_json::from_str(text) else {
        return Preferences::default();
    };
    let flag = |name: &str| fields.get(name).and_then(Value::as_bool).unwrap_or_default();
    Preferences {
        language: fields
            .get("language")
            .and_then(Value::as_str)
            .and_then(Language::from_tag),
        voice_pending: flag("voice_pending"),
        voice: fields.get("voice").and_then(Value::as_str).map(str::to_owned),
        theme: fields
            .get("theme")
            .and_then(|value| ThemeChoice::deserialize(value).ok())
            .unwrap_or_default(),
        onboarding_step: fields
            .get("onboarding_step")
            .and_then(|value| OnboardingStep::deserialize(value).ok())
            .unwrap_or_default(),
        animation_paused: flag("animation_paused"),
        music_paused: flag("music_paused"),
    }
}

// ----------------------------- MARK: Merging and saving

// A newer or unrecognized format is read-only for this version.
fn fields_to_keep(text: Option<&str>) -> Option<Map<String, Value>> {
    let Some(Ok(Value::Object(mut fields))) = text.map(serde_json::from_str) else {
        return Some(Map::new());
    };
    match fields.remove("format") {
        None => Some(fields),
        Some(format) if format.as_u64().is_some_and(|format| format <= FORMAT) => Some(fields),
        Some(_) => None,
    }
}

fn to_text(fields: &Map<String, Value>) -> serde_json::Result<String> {
    #[derive(Serialize)]
    struct Saved<'a> {
        format: u64,
        #[serde(flatten)]
        fields: &'a Map<String, Value>,
    }
    serde_json::to_string_pretty(&Saved { format: FORMAT, fields }).map(|text| text + "\n")
}

// Merge only local changes into the latest file so concurrent windows keep each other's edits.
fn save(path: &Path, changes: &[Change]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Keep the lock file in place. Recreating it could let two writers lock different files.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;

    // A read error must never cause existing preferences to be overwritten.
    let text = read_text(path)?;
    let Some(mut fields) = fields_to_keep(text.as_deref()) else {
        return Err(io::Error::other("Unsupported settings format"));
    };
    for change in changes {
        let (name, value) = change.field();
        fields.insert(name.to_owned(), value);
    }
    let saved = to_text(&fields).map_err(io::Error::other)?;
    // Preserved fields and pretty-printing can push a valid file past the read limit.
    check_size(&saved)?;
    replace(path, saved.as_bytes())
}

// Rename a complete file so readers never see a partial write.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", process::id()));
    let written = write_new(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    // Flush the contents before publishing the new file.
    file.sync_all()
}

// ----------------------------- MARK: Background writer

pub struct Writer {
    failed: Arc<AtomicBool>,
    outstanding: Arc<AtomicUsize>,
    changes: Option<Sender<Change>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(path: PathBuf) -> Self {
        let outstanding = Arc::new(AtomicUsize::new(0));
        let worker = outstanding.clone();
        let failed = Arc::new(AtomicBool::new(false));
        let failure = failed.clone();
        let (changes, inbox) = mpsc::channel::<Change>();
        // If the worker cannot start, preferences remain in memory.
        let thread = thread::Builder::new()
            .name("settings".to_owned())
            .spawn(move || {
                while let Ok(first) = inbox.recv() {
                    let changes: Vec<Change> = std::iter::once(first).chain(inbox.try_iter()).collect();
                    // A failed write leaves the UI unchanged. Later saves only include new changes.
                    if save(&path, &changes).is_err() {
                        failure.store(true, Ordering::Release);
                    }
                    worker.fetch_sub(changes.len(), Ordering::Release);
                }
            })
            .ok();
        Self {
            failed,
            outstanding,
            changes: Some(changes),
            thread,
        }
    }

    pub fn state(&self) -> crate::SaveState {
        let pending = self.outstanding.load(Ordering::Acquire);
        if self.failed.load(Ordering::Acquire) {
            crate::SaveState::Failed
        } else if pending > 0 {
            crate::SaveState::Pending
        } else {
            crate::SaveState::Saved
        }
    }

    pub fn save(&self, change: Change) {
        self.outstanding.fetch_add(1, Ordering::Relaxed);
        if let Some(changes) = &self.changes
            && changes.send(change).is_err()
        {
            self.failed.store(true, Ordering::Release);
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.changes = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ----------------------------- MARK: File format tests

#[cfg(test)]
mod tests {
    use super::*;

    fn saved_over(text: Option<&str>, changes: &[Change]) -> Option<String> {
        let mut fields = fields_to_keep(text)?;
        for change in changes {
            let (name, value) = change.field();
            fields.insert(name.to_owned(), value);
        }
        Some(to_text(&fields).unwrap())
    }

    #[test]
    fn saved_choices_read_back() {
        let changes = [
            Change::Language(Language::SimplifiedChinese),
            Change::Voice("zh-2".to_owned()),
            Change::Theme(ThemeChoice::Dark),
            Change::OnboardingStep(OnboardingStep::Appearance),
            Change::AnimationPaused(true),
            Change::MusicPaused(false),
        ];
        let expected = Preferences {
            voice_pending: false,
            language: Some(Language::SimplifiedChinese),
            voice: Some("zh-2".to_owned()),
            theme: ThemeChoice::Dark,
            onboarding_step: OnboardingStep::Appearance,
            animation_paused: true,
            music_paused: false,
        };
        assert_eq!(parse(&saved_over(None, &changes).unwrap()), expected);
    }

    #[test]
    fn the_file_starts_with_its_format() {
        let text = saved_over(None, &[Change::MusicPaused(true)]).unwrap();
        assert!(text.starts_with("{\n  \"format\": 1,"), "{text}");
    }

    #[test]
    fn a_save_keeps_the_fields_it_did_not_change() {
        let text = r#"{"format": 1, "language": "es", "music_paused": true, "added_later": {"a": [1]}}"#;
        let saved: Value =
            serde_json::from_str(&saved_over(Some(text), &[Change::AnimationPaused(true)]).unwrap()).unwrap();
        let expected: Value = serde_json::json!({
            "format": 1,
            "language": "es",
            "music_paused": true,
            "animation_paused": true,
            "added_later": {"a": [1]},
        });
        assert_eq!(saved, expected);
    }

    #[test]
    fn later_changes_win_within_a_save() {
        let changes = [Change::Language(Language::English), Change::Language(Language::Spanish)];
        assert_eq!(
            parse(&saved_over(None, &changes).unwrap()).language,
            Some(Language::Spanish)
        );
    }

    #[test]
    fn a_file_from_before_formats_gets_one() {
        let saved = saved_over(Some(r#"{"language": "es"}"#), &[Change::MusicPaused(true)]).unwrap();
        assert!(saved.starts_with("{\n  \"format\": 1,"), "{saved}");
        assert_eq!(parse(&saved).language, Some(Language::Spanish));
    }

    #[test]
    fn a_newer_or_unknown_format_is_left_alone() {
        for text in [
            r#"{"format": 2, "language": "es", "added_later": [1, 2]}"#,
            r#"{"format": "two", "language": "es"}"#,
            r#"{"format": -1}"#,
            r#"{"format": 1.5}"#,
        ] {
            assert_eq!(saved_over(Some(text), &[Change::MusicPaused(true)]), None, "{text}");
        }
    }

    #[test]
    fn a_damaged_file_is_saved_afresh() {
        for text in ["", "{", "[]", "null", "\"es\""] {
            let saved = saved_over(Some(text), &[Change::MusicPaused(true)]).unwrap();
            assert!(parse(&saved).music_paused, "{text:?}");
        }
    }

    #[test]
    fn a_damaged_field_keeps_the_others() {
        let text = r#"{"format": 1, "language": "fr", "voice": 3, "theme": "blue", "onboarding_step": 99, "animation_paused": true, "music_paused": "yes"}"#;
        let expected = Preferences {
            animation_paused: true,
            ..Preferences::default()
        };
        assert_eq!(parse(text), expected);
    }

    #[test]
    fn missing_fields_take_their_defaults() {
        let expected = Preferences {
            music_paused: true,
            ..Preferences::default()
        };
        assert_eq!(parse(r#"{"format": 1, "music_paused": true}"#), expected);
    }

    #[test]
    fn older_and_newer_formats_keep_what_this_version_knows() {
        let expected = Preferences {
            language: Some(Language::Spanish),
            ..Preferences::default()
        };
        assert_eq!(parse(r#"{"language": "es"}"#), expected);
        assert_eq!(
            parse(r#"{"format": 2, "language": "es", "added_later": [1, 2]}"#),
            expected
        );
    }

    #[test]
    fn damaged_text_reads_as_nothing_chosen() {
        for text in ["", "{", "[]", "null", "\"es\"", "1"] {
            assert_eq!(parse(text), Preferences::default(), "{text:?}");
        }
    }

    #[test]
    fn a_change_reports_whether_it_changed_anything() {
        let mut preferences = Preferences::default();
        assert!(Change::Language(Language::Spanish).apply(&mut preferences));
        assert!(!Change::Language(Language::Spanish).apply(&mut preferences));
        assert!(!Change::MusicPaused(false).apply(&mut preferences));
        assert!(Change::MusicPaused(true).apply(&mut preferences));
    }
}
