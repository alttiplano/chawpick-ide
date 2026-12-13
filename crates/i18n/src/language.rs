//! The languages the app speaks, and which one the computer prefers.

use crate::catalog;
use crate::text::{self, Text};

/// A language the app has every message in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Spanish,
    SimplifiedChinese,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Spanish, Self::SimplifiedChinese];

    /// The computer's language if the app speaks it, or else English. Later preferences count
    /// too, so a second language the app speaks wins over English.
    pub fn detect() -> Self {
        preferred(sys_locale::get_locales())
    }

    /// The BCP 47 tag kept in preferences. Display names may change; tags never do.
    pub fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.tag() == tag)
    }

    /// The message for `text` in this language.
    pub fn text(self, text: Text) -> &'static str {
        catalog::text(self, text)
    }

    /// The message for `text` with its named values filled in, such as `("username", "ana")`
    /// for `{username}`.
    pub fn text_with(self, text: Text, values: &[(&str, &str)]) -> String {
        text::fill(self.text(text), values)
    }
}

/// The first of `locales` the app speaks, or English.
fn preferred(locales: impl IntoIterator<Item = impl AsRef<str>>) -> Language {
    locales
        .into_iter()
        .find_map(|locale| from_locale(locale.as_ref()))
        .unwrap_or(Language::English)
}

/// The language of a locale such as `es-MX`, `zh-Hans-CN` or `es_ES.UTF-8`.
fn from_locale(locale: &str) -> Option<Language> {
    // POSIX locales may end in an encoding or a modifier: `es_ES.UTF-8`, `ca_ES@valencia`.
    let locale = locale.split(['.', '@']).next()?;
    let mut parts = locale.split(['-', '_']);
    let language = parts.next()?;
    if language.eq_ignore_ascii_case("en") {
        Some(Language::English)
    } else if language.eq_ignore_ascii_case("es") {
        Some(Language::Spanish)
    } else if language.eq_ignore_ascii_case("zh") {
        simplified(parts).then_some(Language::SimplifiedChinese)
    } else {
        None
    }
}

/// Whether the rest of a Chinese locale means Simplified Chinese: the `Hans` script, or neither
/// the `Hant` script nor a region that writes Traditional Chinese (Taiwan, Hong Kong and Macau).
fn simplified<'a>(parts: impl Iterator<Item = &'a str>) -> bool {
    for part in parts {
        if part.eq_ignore_ascii_case("hans") {
            return true;
        }
        if ["hant", "tw", "hk", "mo"]
            .iter()
            .any(|traditional| part.eq_ignore_ascii_case(traditional))
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_reads_back_from_its_tag() {
        for language in Language::ALL {
            assert_eq!(Language::from_tag(language.tag()), Some(language));
        }
        assert_eq!(Language::from_tag("fr"), None);
    }

    #[test]
    fn locales_match_their_language() {
        let cases = [
            ("en-US", Some(Language::English)),
            ("es_ES.UTF-8", Some(Language::Spanish)),
            ("es-419", Some(Language::Spanish)),
            ("ES", Some(Language::Spanish)),
            ("zh", Some(Language::SimplifiedChinese)),
            ("zh_CN.UTF-8", Some(Language::SimplifiedChinese)),
            ("zh-SG", Some(Language::SimplifiedChinese)),
            ("zh-Hans-HK", Some(Language::SimplifiedChinese)),
            ("zh-TW", None),
            ("zh_HK.UTF-8", None),
            ("zh-Hant", None),
            ("fr-FR", None),
            ("C", None),
            ("", None),
        ];
        for (locale, language) in cases {
            assert_eq!(from_locale(locale), language, "{locale}");
        }
    }

    #[test]
    fn the_first_language_the_app_speaks_wins() {
        assert_eq!(preferred(["fr-FR", "es-MX", "en-US"]), Language::Spanish);
        assert_eq!(preferred(["zh-TW", "de-DE"]), Language::English);
        assert_eq!(preferred(Vec::<String>::new()), Language::English);
    }
}
