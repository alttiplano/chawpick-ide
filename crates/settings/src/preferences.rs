//! What the person chooses.

use app_i18n::Language;

/// The person's choices. Anything missing or damaged in the file takes its default here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// Picked on the language screen. `None` until then, so that screen comes first.
    pub language: Option<Language>,
    /// The pause button of the onboarding's stingray animation.
    pub animation_paused: bool,
    /// The pause button of the onboarding's background music.
    pub music_paused: bool,
}
