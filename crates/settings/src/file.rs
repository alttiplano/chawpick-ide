//! The preferences file: its format, read leniently, replaced in one step, and the thread that
//! writes it.
//!
//! ```json
//! {
//!   "format": 1,
//!   "language": "es",
//!   "animation_paused": false,
//!   "music_paused": false
//! }
//! ```

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use serde::Serialize;
use serde_json::Value;

use app_i18n::Language;

use crate::Preferences;

/// The file's layout. Raise it when a field changes meaning, and teach [`parse`] the older one.
const FORMAT: u32 = 1;

/// Far more than the file needs. A bigger one isn't ours, so it's never read whole.
const MAX_BYTES: u64 = 64 * 1024;

/// The file as written. Field names are part of the format.
#[derive(Serialize)]
struct Saved {
    format: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'static str>,
    animation_paused: bool,
    music_paused: bool,
}

/// The preferences in `path`, or `None` when there's no file. A file that can't be read counts as
/// one with nothing chosen.
pub fn read(path: &Path) -> Option<Preferences> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => return Some(Preferences::default()),
    };
    let mut text = String::new();
    match file.take(MAX_BYTES + 1).read_to_string(&mut text) {
        Ok(length) if length as u64 <= MAX_BYTES => Some(parse(&text)),
        _ => Some(Preferences::default()),
    }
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

fn to_text(preferences: &Preferences) -> serde_json::Result<String> {
    let saved = Saved {
        format: FORMAT,
        language: preferences.language.map(Language::tag),
        animation_paused: preferences.animation_paused,
        music_paused: preferences.music_paused,
    };
    serde_json::to_string_pretty(&saved).map(|text| text + "\n")
}

/// Replaces the file in one step, so a crash or a full disk leaves the old file or the new one,
/// never half of one.
fn write(path: &Path, preferences: &Preferences) -> io::Result<()> {
    let text = to_text(preferences).map_err(io::Error::other)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // One per process, so two windows saving at once never write into the same temporary file.
    let temporary = path.with_extension(format!("{}.tmp", process::id()));
    let written = write_new(&temporary, text.as_bytes()).and_then(|()| fs::rename(&temporary, path));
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

/// Saves on a thread of its own, so a slow disk never holds up the window. Dropping it waits for
/// the save in progress.
pub struct Writer {
    /// `None` while dropping: closing the channel lets the thread finish.
    changes: Option<Sender<Preferences>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(path: PathBuf) -> Self {
        let (changes, inbox) = mpsc::channel::<Preferences>();
        // If the thread can't start, saves go nowhere and the choices last for this run.
        let thread = thread::Builder::new()
            .name("settings".to_owned())
            .spawn(move || {
                while let Ok(oldest) = inbox.recv() {
                    // After several quick changes only the newest needs writing.
                    let latest = inbox.try_iter().last().unwrap_or(oldest);
                    // A failed save keeps the choices for this run, and the next change tries again.
                    let _ = write(&path, &latest);
                }
            })
            .ok();
        Self {
            changes: Some(changes),
            thread,
        }
    }

    pub fn save(&self, preferences: Preferences) {
        if let Some(changes) = &self.changes {
            let _ = changes.send(preferences);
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

    #[test]
    fn written_preferences_read_back() {
        let preferences = Preferences {
            language: Some(Language::SimplifiedChinese),
            animation_paused: true,
            music_paused: false,
        };
        assert_eq!(parse(&to_text(&preferences).unwrap()), preferences);
        assert_eq!(
            parse(&to_text(&Preferences::default()).unwrap()),
            Preferences::default()
        );
    }

    #[test]
    fn the_file_starts_with_its_format() {
        let text = to_text(&Preferences::default()).unwrap();
        assert!(text.starts_with("{\n  \"format\": 1,"), "{text}");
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
}
