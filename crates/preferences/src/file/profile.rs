use super::{Change, Map, Preferences, Value, check_size, parse_fields, read_text, to_text, write_temp};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) const DEVICE: &str = "device.json";

impl Change {
    pub(crate) fn device(&self) -> bool {
        match self {
            Self::OnboardingStep(_)
            | Self::AnimationPaused(_)
            | Self::Radar(_)
            | Self::ReduceMotion(_)
            | Self::EffectsMuted(_)
            | Self::StartBottom(_)
            | Self::MusicPaused(_) => true,
            Self::Language(_)
            | Self::Voice(_)
            | Self::VoicePending(_)
            | Self::Theme(_)
            | Self::Accent(_)
            | Self::ExplorerSide(_)
            | Self::MinimapHidden(_)
            | Self::StickyScrollHidden(_)
            | Self::PanelSizes(_)
            | Self::Controls(_)
            | Self::AgentShortcuts(_)
            | Self::Pet(_)
            | Self::TerminalHistory(_)
            | Self::Typography(_) => false,
        }
    }
}

fn device_changes(p: &Preferences) -> [Change; 7] {
    [
        Change::OnboardingStep(p.onboarding_step),
        Change::AnimationPaused(p.animation_paused),
        Change::Radar(p.radar.clone()),
        Change::ReduceMotion(p.reduce_motion),
        Change::EffectsMuted(p.effects_muted),
        Change::StartBottom(p.start_bottom),
        Change::MusicPaused(p.music_paused),
    ]
}

pub(crate) fn apply_device(device: &Preferences, profile: &mut Preferences) {
    for change in device_changes(device) {
        change.apply(profile);
    }
}

pub(crate) fn key(origin: &str, user_id: &str) -> String {
    // Fixed-width directory name, also safe on case-insensitive file systems.
    let mut digest = Sha256::new();
    digest.update((origin.len() as u64).to_be_bytes());
    digest.update(origin);
    digest.update(user_id);
    hex(digest.finalize().into())
}

pub(super) fn hex(bytes: [u8; 32]) -> String {
    use std::fmt::Write;
    let mut name = String::with_capacity(64);
    for byte in bytes {
        let _ = write!(name, "{byte:02x}");
    }
    name
}

pub(crate) fn path(root: &Path, key: &str) -> PathBuf {
    root.join("profiles").join(key).join("preferences.json")
}

fn existing(path: &Path) -> io::Result<Option<Preferences>> {
    let Some(text) = read_text(path)? else { return Ok(None) };
    let fields: Map<String, Value> =
        serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if fields
        .get("format")
        .is_none_or(|version| version.as_u64() != Some(super::FORMAT))
    {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Unsupported profile format"));
    }
    Ok(Some(parse_fields(&fields)))
}

pub(crate) fn open(path: &Path, draft: &Preferences) -> io::Result<Preferences> {
    if let Some(saved) = existing(path)? {
        return Ok(saved);
    }

    let initial = [Change::Theme(draft.theme), Change::VoicePending(draft.voice_pending)]
        .into_iter()
        .chain(draft.language.map(Change::Language))
        .chain(draft.voice.clone().map(Change::Voice))
        .map(|change| {
            let (name, value) = change.field();
            (name.to_owned(), value)
        })
        .collect();
    let text = to_text(&initial).map_err(io::Error::other)?;
    check_size(&text)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Two windows can start the same profile together. Only the first publishes its draft.
    match write_temp(path, text.as_bytes())?.persist_noclobber(path) {
        Ok(_) => Ok(parse_fields(&initial)),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            existing(path)?.ok_or_else(|| io::Error::other("Profile disappeared during creation"))
        }
        Err(error) => Err(error.error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ThemeChoice;

    #[test]
    fn concurrent_first_logins_open_the_same_profile() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path(), "account");
        let barrier = std::sync::Barrier::new(2);
        let start = |theme| {
            let draft = Preferences {
                theme,
                ..Preferences::default()
            };
            barrier.wait();
            open(&file, &draft).unwrap()
        };
        std::thread::scope(|s| {
            let other = s.spawn(|| start(ThemeChoice::Dark));
            let first = start(ThemeChoice::Light);
            assert_eq!(first, other.join().unwrap());
            assert_ne!(first.theme, ThemeChoice::System);
            assert_eq!(Some(first), existing(&file).unwrap());
        });
    }
}
