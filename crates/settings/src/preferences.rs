use app_i18n::Language;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// `None` until the user explicitly chooses a language.
    pub language: Option<Language>,
    pub animation_paused: bool,
    pub music_paused: bool,
}
