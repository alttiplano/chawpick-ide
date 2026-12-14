use crate::catalog;
use crate::text::{self, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Spanish,
    SimplifiedChinese,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Spanish, Self::SimplifiedChinese];

    /// Uses the first supported system preference, falling back to English.
    pub fn detect() -> Self {
        preferred(sys_locale::get_locales())
    }

    /// Stable BCP 47 tag stored in preferences.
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

    pub fn text(self, text: Text) -> &'static str {
        catalog::text(self, text)
    }

    /// Substitutes named values in the translated message.
    pub fn text_with(self, text: Text, values: &[(&str, &str)]) -> String {
        text::fill(self.text(text), values)
    }
}

// ----------------------------- MARK: System locale matching

fn preferred(locales: impl IntoIterator<Item = impl AsRef<str>>) -> Language {
    locales
        .into_iter()
        .find_map(|locale| from_locale(locale.as_ref()))
        .unwrap_or(Language::English)
}

fn from_locale(locale: &str) -> Option<Language> {
    // Strip POSIX encodings and modifiers such as `.UTF-8` and `@valencia`.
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

// Treat plain zh as Simplified Chinese. An explicit script takes precedence over the region.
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
