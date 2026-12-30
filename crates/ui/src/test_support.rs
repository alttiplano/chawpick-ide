use app_audio::Loudness;
pub(crate) use app_window::test_support::{Output, Widget, Window, find, press};
use eframe::egui::{Color32, Rgba};

pub(crate) fn project_tempdir() -> tempfile::TempDir {
    // Use a real directory even when TMPDIR contains a symlink, as on macOS.
    let base = std::env::temp_dir();
    #[cfg(unix)]
    let base = base.canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}

/// Stands in for `app_audio::Sound`, so tests never open a device and can see what was asked.
pub(crate) struct Sound {
    pub music_paused: bool,
    pub language_changes: usize,
    /// Every preview asked for, in order.
    pub played: Vec<&'static [u8]>,
    /// How loud the preview sounds. The test sets it, and clears it when the voice ends.
    pub loudness: Option<Loudness>,
}

impl Sound {
    pub(crate) fn new(music_paused: bool) -> Self {
        Self {
            music_paused,
            language_changes: 0,
            played: Vec::new(),
            loudness: None,
        }
    }

    pub(crate) fn set_music_paused(&mut self, paused: bool) {
        self.music_paused = paused;
    }

    pub(crate) fn fade_out(&mut self) {
        self.music_paused = true;
    }

    pub(crate) fn play_language_change(&mut self) {
        self.language_changes += 1;
    }

    pub(crate) fn play_preview(&mut self, sound: &'static [u8]) {
        self.played.push(sound);
        self.loudness = Some(Loudness::default());
    }

    pub(crate) fn stop_preview(&mut self) {
        self.loudness = None;
    }

    pub(crate) fn preview(&self) -> Option<Loudness> {
        self.loudness
    }
}

// WCAG contrast ratio from relative luminance.
pub(crate) fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color: Color32| {
        let linear = Rgba::from(color);
        0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
