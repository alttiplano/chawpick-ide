//! What the person chooses, with the stable IDs the file keeps.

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

/// A language the app speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Spanish,
    SimplifiedChinese,
}

impl Language {
    /// The BCP 47 tag kept in the file. Display names may change; these never do.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        match id {
            "en" => Some(Self::English),
            "es" => Some(Self::Spanish),
            "zh-CN" => Some(Self::SimplifiedChinese),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_reads_back_from_its_id() {
        for language in [Language::English, Language::Spanish, Language::SimplifiedChinese] {
            assert_eq!(Language::from_id(language.id()), Some(language));
        }
        assert_eq!(Language::from_id("fr"), None);
    }
}
