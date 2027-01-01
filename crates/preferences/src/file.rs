pub(crate) mod control_sync;
mod merge;
pub(crate) mod profile;
mod shortcuts;
use merge::Batch;
pub(crate) use merge::Edit;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use app_i18n::Language;

use crate::{
    AccentChoice, AgentShortcuts, Controls, ExplorerSide, OnboardingStep, PanelSizes, Pet, Preferences,
    RadarPreferences, ThemeChoice, Typography,
};

// ----------------------------- MARK: File format

// Bump the format for changes in meaning. Unknown fields survive a save.
const FORMAT: u64 = 1;

const MAX_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Language(Language),
    Voice(String),
    VoicePending(bool),
    Theme(ThemeChoice),
    Accent(AccentChoice),
    ExplorerSide(ExplorerSide),
    MinimapHidden(bool),
    StickyScrollHidden(bool),
    PanelSizes(PanelSizes),
    OnboardingStep(OnboardingStep),
    AnimationPaused(bool),
    Controls(Box<Controls>),
    Radar(RadarPreferences),
    AgentShortcuts(AgentShortcuts),
    Pet(Pet),
    Typography(Typography),
    ReduceMotion(bool),
    EffectsMuted(bool),
    StartBottom(bool),
    TerminalHistory(bool),
    MusicPaused(bool),
}

impl Change {
    pub(super) fn apply(&self, preferences: &mut Preferences) -> bool {
        fn replace<T: PartialEq>(field: &mut T, value: T) -> bool {
            if *field == value {
                return false;
            }
            *field = value;
            true
        }

        match self {
            Self::Language(language) => replace(&mut preferences.language, Some(*language)),
            Self::VoicePending(value) => replace(&mut preferences.voice_pending, *value),
            Self::Voice(id) => replace(&mut preferences.voice, Some(id.clone())),
            Self::Accent(accent) => replace(&mut preferences.accent, *accent),
            Self::ExplorerSide(side) => replace(&mut preferences.explorer_side, *side),
            Self::MinimapHidden(hidden) => replace(&mut preferences.minimap_hidden, *hidden),
            Self::StickyScrollHidden(hidden) => replace(&mut preferences.sticky_scroll_hidden, *hidden),
            Self::PanelSizes(sizes) => replace(&mut preferences.panel_sizes, *sizes),
            Self::Theme(theme) => replace(&mut preferences.theme, *theme),
            Self::OnboardingStep(step) => replace(&mut preferences.onboarding_step, *step),
            Self::AnimationPaused(paused) => replace(&mut preferences.animation_paused, *paused),
            Self::Radar(value) => replace(&mut preferences.radar, value.clone()),
            Self::Controls(value) => replace(&mut preferences.controls, value.as_ref().clone()),
            Self::AgentShortcuts(value) => replace(&mut preferences.agent_shortcuts, value.clone()),
            Self::Pet(value) => replace(&mut preferences.pet, value.clone()),
            Self::Typography(value) => replace(&mut preferences.typography, *value),
            Self::ReduceMotion(value) => replace(&mut preferences.reduce_motion, *value),
            Self::EffectsMuted(value) => replace(&mut preferences.effects_muted, *value),
            Self::TerminalHistory(value) => replace(&mut preferences.terminal_history, *value),
            Self::StartBottom(value) => replace(&mut preferences.start_bottom, *value),
            Self::MusicPaused(paused) => replace(&mut preferences.music_paused, *paused),
        }
    }

    // These keys are part of the on-disk format.
    fn field(&self) -> (&'static str, Value) {
        match self {
            Self::Language(language) => ("language", language.tag().into()),
            Self::VoicePending(value) => ("voice_pending", (*value).into()),
            Self::Voice(id) => ("voice", id.as_str().into()),
            Self::Accent(accent) => ("accent", serde_json::json!(accent)),
            Self::ExplorerSide(side) => ("explorer_side", serde_json::json!(side)),
            Self::MinimapHidden(hidden) => ("minimap_hidden", (*hidden).into()),
            Self::StickyScrollHidden(hidden) => ("sticky_scroll_hidden", (*hidden).into()),
            Self::PanelSizes(sizes) => ("panel_sizes", serde_json::json!(sizes)),
            Self::Theme(theme) => ("theme", serde_json::json!(theme)),
            Self::OnboardingStep(step) => ("onboarding_step", serde_json::json!(step)),
            Self::AnimationPaused(paused) => ("animation_paused", (*paused).into()),
            Self::Radar(value) => ("radar", serde_json::json!(value)),
            Self::Controls(value) => ("controls", shortcuts::encode(value)),
            Self::AgentShortcuts(value) => ("agent_shortcuts", serde_json::json!(value)),
            Self::Pet(value) => ("pet", serde_json::json!(value)),
            Self::Typography(value) => ("typography", serde_json::json!(value)),
            Self::ReduceMotion(value) => ("reduce_motion", serde_json::json!(value)),
            Self::EffectsMuted(value) => ("effects_muted", serde_json::json!(value)),
            Self::TerminalHistory(value) => ("terminal_history", serde_json::json!(value)),
            Self::StartBottom(value) => ("start_bottom", serde_json::json!(value)),
            Self::MusicPaused(paused) => ("music_paused", (*paused).into()),
        }
    }
}

// ----------------------------- MARK: Loading preferences

/// Only a missing file returns `None`. Unreadable files count as found with defaults.
pub(super) fn read(path: &Path) -> Option<Preferences> {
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
    parse_fields(&fields)
}

impl Default for Preferences {
    fn default() -> Self {
        parse_fields(&Map::new())
    }
}

fn parse_fields(fields: &Map<String, Value>) -> Preferences {
    let panel_size = |name: &str| {
        let value = fields.get("panel_sizes")?.get(name)?.as_u64()?;
        u16::try_from(value).ok().filter(|&size| size > 0)
    };
    let flag = |name: &str| fields.get(name).and_then(Value::as_bool).unwrap_or_default();
    Preferences {
        language: fields
            .get("language")
            .and_then(Value::as_str)
            .and_then(Language::from_tag),
        voice_pending: flag("voice_pending"),
        voice: fields.get("voice").and_then(Value::as_str).map(str::to_owned),
        accent: fields
            .get("accent")
            .and_then(|value| AccentChoice::deserialize(value).ok())
            .unwrap_or_default(),
        panel_sizes: PanelSizes {
            agents_width: panel_size("agents_width"),
            explorer_width: panel_size("explorer_width"),
            bottom_height: panel_size("bottom_height"),
        },
        explorer_side: fields
            .get("explorer_side")
            .and_then(|value| ExplorerSide::deserialize(value).ok())
            .unwrap_or_default(),
        theme: fields
            .get("theme")
            .and_then(|value| ThemeChoice::deserialize(value).ok())
            .unwrap_or_default(),
        onboarding_step: fields
            .get("onboarding_step")
            .and_then(|value| OnboardingStep::deserialize(value).ok())
            .unwrap_or_default(),
        animation_paused: flag("animation_paused"),
        radar: fields
            .get("radar")
            .and_then(|v| RadarPreferences::deserialize(v).ok())
            .unwrap_or_default(),
        controls: fields.get("controls").and_then(shortcuts::decode).unwrap_or_default(),
        agent_shortcuts: fields
            .get("agent_shortcuts")
            .and_then(|v| AgentShortcuts::deserialize(v).ok())
            .unwrap_or_default(),
        pet: fields
            .get("pet")
            .and_then(|v| Pet::deserialize(v).ok())
            .filter(|value| value.name.chars().count() <= 24 && !value.name.chars().any(char::is_control))
            .unwrap_or_default(),
        typography: fields.get("typography").map(Typography::read).unwrap_or_default(),
        reduce_motion: flag("reduce_motion"),
        effects_muted: flag("effects_muted"),
        minimap_hidden: flag("minimap_hidden"),
        sticky_scroll_hidden: flag("sticky_scroll_hidden"),
        start_bottom: flag("start_bottom"),
        terminal_history: !fields.contains_key("terminal_history") || flag("terminal_history"),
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

// Drop joins the writer. Give slow saves time to finish without waiting indefinitely.
const CONTENTION_LIMIT: Duration = Duration::from_secs(1);

fn save(path: &Path, changes: &Batch) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    retry_contention(|| try_save(path, changes))
}

fn retry_contention<T>(mut operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let deadline = Instant::now() + CONTENTION_LIMIT;
    let mut delay = Duration::from_millis(5);
    loop {
        let error = match operation() {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || !is_contention(&error) {
            #[cfg(test)]
            eprintln!(
                "Preferences file access failed: {:?} (OS code {:?})",
                error.kind(),
                error.raw_os_error()
            );
            return Err(error);
        }
        thread::sleep(delay.min(remaining));
        delay = (delay * 2).min(Duration::from_millis(40));
    }
}

fn is_contention(error: &io::Error) -> bool {
    #[cfg(windows)]
    {
        const ERROR_SHARING_VIOLATION: i32 = 32;
        const ERROR_LOCK_VIOLATION: i32 = 33;
        if matches!(
            error.raw_os_error(),
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
        ) {
            return true;
        }
    }
    error.kind() == io::ErrorKind::WouldBlock
}

fn try_save(path: &Path, changes: &Batch) -> io::Result<()> {
    locked(path, || merge_and_replace(path, changes))
}

fn locked<T>(path: &Path, operation: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    // Keep the lock file in place. Recreating it could let two writers lock different files.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.try_lock()?;
    let result = operation();
    // Release explicitly before another writer tries, even when the merge failed.
    let _ = lock.unlock();
    result
}

// Another writer may have committed during backoff. Always merge against the latest file.
fn merge_and_replace(path: &Path, changes: &Batch) -> io::Result<()> {
    // A read error must never cause existing preferences to be overwritten.
    let text = read_text(path)?;
    let Some(mut fields) = fields_to_keep(text.as_deref()) else {
        return Err(io::Error::other("Unsupported settings format"));
    };
    changes.apply(&mut fields)?;
    replace(path, &fields)
}

fn replace(path: &Path, fields: &Map<String, Value>) -> io::Result<()> {
    let mut saved = to_text(fields).map_err(io::Error::other)?;
    // A large legacy profile can still sync using its digest and explicit conflict resolution.
    if saved.len() as u64 > MAX_BYTES && fields.get("controls_sync").and_then(|s| s.get("base")).is_some() {
        let mut compact = fields.clone();
        compact["controls_sync"].as_object_mut().unwrap().remove("base");
        saved = to_text(&compact).map_err(io::Error::other)?;
    }
    // Preserved fields and pretty-printing can push a valid file past the read limit.
    check_size(&saved)?;
    write_temp(path, saved.as_bytes())?.persist(path).map_err(|e| e.error)?;
    Ok(())
}

// Write beside the destination so readers never see a partial file.
fn write_temp(path: &Path, bytes: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

// ----------------------------- MARK: Background writer

enum Request {
    Save(Edit),
    Retry,
}

pub(super) struct Writer {
    failed: Arc<AtomicBool>,
    outstanding: Arc<AtomicUsize>,
    changes: Option<Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub(super) fn start(path: PathBuf) -> Self {
        let outstanding = Arc::new(AtomicUsize::new(0));
        let worker = outstanding.clone();
        let failed = Arc::new(AtomicBool::new(false));
        let failure = failed.clone();
        let (changes, inbox) = mpsc::channel();
        // If the worker cannot start, preferences remain in memory.
        let thread = thread::Builder::new()
            .name("settings".to_owned())
            .spawn(move || {
                // Keep only the latest local value per field across failed batches.
                let mut pending = Batch::default();
                while let Ok(first) = inbox.recv() {
                    let mut count = 0;
                    for request in std::iter::once(first).chain(inbox.try_iter()) {
                        if let Request::Save(change) = request {
                            pending.push(change);
                        }
                        count += 1;
                    }
                    let saved = pending.is_empty() || save(&path, &pending).is_ok();
                    if saved {
                        pending = Batch::default();
                    }
                    failure.store(!saved, Ordering::Release);
                    worker.fetch_sub(count, Ordering::Release);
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

    pub(super) fn state(&self) -> crate::SaveState {
        let pending = self.outstanding.load(Ordering::Acquire);
        if pending > 0 {
            crate::SaveState::Pending
        } else if self.failed.load(Ordering::Acquire) {
            crate::SaveState::Failed
        } else {
            crate::SaveState::Saved
        }
    }

    pub(super) fn save(&self, change: Edit) {
        self.enqueue(Request::Save(change));
    }

    pub(super) fn retry_failed(&self) {
        if self.state() == crate::SaveState::Failed {
            self.enqueue(Request::Retry);
        }
    }

    fn enqueue(&self, request: Request) {
        self.outstanding.fetch_add(1, Ordering::Relaxed);
        if self
            .changes
            .as_ref()
            .is_none_or(|changes| changes.send(request).is_err())
        {
            self.failed.store(true, Ordering::Release);
            self.outstanding.fetch_sub(1, Ordering::Release);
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

// ----------------------------- MARK: File tests

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn an_exclusive_reader_causes_retryable_contention() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        fs::write(&path, r#"{"language":"es"}"#).unwrap();
        let reader = File::options().read(true).share_mode(0).open(&path).unwrap();
        let changes = Batch::single(Change::MusicPaused(true));
        let error = try_save(&path, &changes).unwrap_err();
        assert!(is_contention(&error), "{error:?}");
        drop(reader);
        save(&path, &changes).unwrap();
        let saved = read(&path).unwrap();
        assert_eq!(saved.language, Some(Language::Spanish));
        assert!(saved.music_paused);
    }

    fn saved_over(text: Option<&str>, changes: &[Change]) -> Option<String> {
        let mut fields = fields_to_keep(text)?;
        for change in changes {
            let (name, value) = change.field();
            fields.insert(name.to_owned(), value);
        }
        Some(to_text(&fields).unwrap())
    }

    #[test]
    fn explorer_position_defaults_to_right_and_round_trips_both_sides() {
        for raw in [r#"{"format":1}"#, r#"{"format":1,"explorer_side":"unknown"}"#] {
            assert_eq!(parse(raw).explorer_side, ExplorerSide::Right);
        }
        for (side, name) in [(ExplorerSide::Left, "left"), (ExplorerSide::Right, "right")] {
            let json = saved_over(None, &[Change::ExplorerSide(side)]).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&json).unwrap()["explorer_side"], name);
            assert_eq!(parse(&json).explorer_side, side);
        }
    }

    #[test]
    fn missing_or_invalid_panel_sizes_only_reset_the_affected_dimensions() {
        assert!(!parse(r#"{"format":1}"#).minimap_hidden);
        assert!(!parse(r#"{"format":1}"#).sticky_scroll_hidden);
        assert_eq!(parse(r#"{"format":1}"#).panel_sizes, PanelSizes::default());
        let saved =
            parse(r#"{"format":1,"panel_sizes":{"agents_width":-10,"explorer_width":381,"bottom_height":90000}}"#);
        assert_eq!(
            saved.panel_sizes,
            PanelSizes {
                explorer_width: Some(381),
                ..Default::default()
            }
        );
    }

    #[test]
    fn accent_keys_round_trip_without_replacing_other_fields() {
        for (choice, key) in [
            (AccentChoice::Orange, "orange"),
            (AccentChoice::Green, "green"),
            (AccentChoice::Blue, "blue"),
            (AccentChoice::Fuchsia, "fuchsia"),
        ] {
            let json = saved_over(Some(r#"{"format":1,"theme":"dark"}"#), &[Change::Accent(choice)]).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&json).unwrap()["accent"], key);
            assert_eq!(parse(&json).accent, choice);
            assert_eq!(parse(&json).theme, ThemeChoice::Dark);
        }
    }

    #[test]
    fn saved_choices_read_back() {
        let changes = [
            Change::Language(Language::SimplifiedChinese),
            Change::Voice("zh-2".to_owned()),
            Change::Theme(ThemeChoice::Dark),
            Change::Accent(AccentChoice::Green),
            Change::OnboardingStep(OnboardingStep::Appearance),
            Change::AnimationPaused(true),
            Change::MusicPaused(false),
        ];
        let expected = Preferences {
            voice_pending: false,
            language: Some(Language::SimplifiedChinese),
            voice: Some("zh-2".to_owned()),
            theme: ThemeChoice::Dark,
            accent: AccentChoice::Green,
            onboarding_step: OnboardingStep::Appearance,
            animation_paused: true,
            music_paused: false,
            ..Preferences::default()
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
