//! The preferences file: its format, read leniently, and the thread that saves changes into it.
//!
//! ```json
//! {
//!   "format": 1,
//!   "animation_paused": false,
//!   "language": "es",
//!   "music_paused": false
//! }
//! ```
//!
//! Several windows may share the file, so a save never writes a whole snapshot of one window's
//! choices. Holding a lock beside the file, it reads the file again, changes only the fields this
//! window changed, keeps every other field, even unknown ones, and replaces the file in one step.
//! A file from a newer format is left as it is: its fields may mean something this version doesn't
//! know, so changes made here then last for the run.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use serde::Serialize;
use serde_json::{Map, Value};

use app_i18n::Language;

use crate::Preferences;

/// The file's layout. Raise it when a field changes meaning, and teach [`parse`] the older one.
/// Adding a field doesn't need it: older versions keep fields they don't know.
const FORMAT: u64 = 1;

/// Far more than the file needs. A bigger one isn't ours, so it's never read whole.
const MAX_BYTES: u64 = 64 * 1024;

/// One choice the person made. Field names are part of the format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Language(Language),
    AnimationPaused(bool),
    MusicPaused(bool),
}

impl Change {
    /// Applies the change to `preferences`. Returns whether it changed anything.
    pub fn apply(self, preferences: &mut Preferences) -> bool {
        let before = preferences.clone();
        match self {
            Self::Language(language) => preferences.language = Some(language),
            Self::AnimationPaused(paused) => preferences.animation_paused = paused,
            Self::MusicPaused(paused) => preferences.music_paused = paused,
        }
        *preferences != before
    }

    /// The field it sets in the file, and its value there.
    fn field(self) -> (&'static str, Value) {
        match self {
            Self::Language(language) => ("language", language.tag().into()),
            Self::AnimationPaused(paused) => ("animation_paused", paused.into()),
            Self::MusicPaused(paused) => ("music_paused", paused.into()),
        }
    }
}

/// The preferences in `path`, or `None` when there's no file. A file that can't be read counts as
/// one with nothing chosen.
pub fn read(path: &Path) -> Option<Preferences> {
    match read_text(path) {
        Ok(Some(text)) => Some(parse(&text)),
        Ok(None) => None,
        Err(_) => Some(Preferences::default()),
    }
}

/// The file's text, `None` when there's no file, or an error when it can't be read or is too big.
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

/// Reads each field on its own: a damaged one takes its default and the rest still count. Fields
/// are found by name whatever `format` says, so a file from an older or newer version keeps every
/// choice this one understands.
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
        animation_paused: flag("animation_paused"),
        music_paused: flag("music_paused"),
    }
}

/// What a save starts from: the fields to keep, or `None` when the file is from a newer format, or
/// names its format in a way this version doesn't know, and must stay as it is.
fn fields_to_keep(text: Option<&str>) -> Option<Map<String, Value>> {
    let Some(Ok(Value::Object(mut fields))) = text.map(serde_json::from_str) else {
        // No file yet, or a damaged one: the save starts afresh.
        return Some(Map::new());
    };
    match fields.remove("format") {
        None => Some(fields),
        Some(format) if format.as_u64().is_some_and(|format| format <= FORMAT) => Some(fields),
        Some(_) => None,
    }
}

/// `fields` as the file's text, its format first.
fn to_text(fields: &Map<String, Value>) -> serde_json::Result<String> {
    #[derive(Serialize)]
    struct Saved<'a> {
        format: u64,
        #[serde(flatten)]
        fields: &'a Map<String, Value>,
    }
    serde_json::to_string_pretty(&Saved { format: FORMAT, fields }).map(|text| text + "\n")
}

/// Writes `changes` into the file at `path`, keeping everything else in it.
fn save(path: &Path, changes: &[Change]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Held until this returns, so another window can't save between the read and the write. The
    // lock file stays: removing it would let two windows lock two different files.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;

    // A file that can't be read isn't overwritten: what it holds is unknown.
    let text = read_text(path)?;
    let Some(mut fields) = fields_to_keep(text.as_deref()) else {
        return Ok(());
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

/// Replaces the file in one step, so a crash or a full disk leaves the old file or the new one,
/// never half of one.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // One per process, so two windows never write into the same temporary file.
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
    // On disk before the rename: after a power cut the name never points at an empty file.
    file.sync_all()
}

/// Saves on a thread of its own, so a slow disk or another window's save never holds up this
/// window. Dropping it waits for the save in progress.
pub struct Writer {
    /// `None` while dropping: closing the channel lets the thread finish.
    changes: Option<Sender<Change>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(path: PathBuf) -> Self {
        let (changes, inbox) = mpsc::channel::<Change>();
        // If the thread can't start, saves go nowhere and the choices last for this run.
        let thread = thread::Builder::new()
            .name("settings".to_owned())
            .spawn(move || {
                while let Ok(first) = inbox.recv() {
                    // Changes that queued up meanwhile go into the same save, in order.
                    let changes: Vec<Change> = std::iter::once(first).chain(inbox.try_iter()).collect();
                    // A failed save keeps the choices for this run, and the next change tries again.
                    let _ = save(&path, &changes);
                }
            })
            .ok();
        Self {
            changes: Some(changes),
            thread,
        }
    }

    pub fn save(&self, change: Change) {
        if let Some(changes) = &self.changes {
            let _ = changes.send(change);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The file a save of `changes` writes over `text`, or `None` when it leaves `text` alone.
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
            Change::AnimationPaused(true),
            Change::MusicPaused(false),
        ];
        let expected = Preferences {
            language: Some(Language::SimplifiedChinese),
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
        let text = r#"{"format": 1, "language": "fr", "animation_paused": true, "music_paused": "yes"}"#;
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
