use app_i18n::Language;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// `None` until the user explicitly chooses a language.
    pub language: Option<Language>,
    /// A voice's permanent ID, as it was saved. Whoever uses it checks that the voice still exists.
    pub voice: Option<String>,
    pub animation_paused: bool,
    pub music_paused: bool,
}
