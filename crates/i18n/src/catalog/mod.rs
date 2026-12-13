//! The messages in each language. A catalog that lacks a key doesn't compile.

mod en;
mod es;
mod zh_cn;

use crate::{Language, Text};

pub fn text(language: Language, text: Text) -> &'static str {
    match language {
        Language::English => en::text(text),
        Language::Spanish => es::text(text),
        Language::SimplifiedChinese => zh_cn::text(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `{name}`s in a message, sorted.
    fn names(message: &str) -> Vec<&str> {
        let mut names: Vec<_> = message
            .split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}'))
            .map(|(name, _)| name)
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn every_message_keeps_the_english_named_values() {
        for &key in Text::ALL {
            let english = names(text(Language::English, key));
            for language in Language::ALL {
                assert_eq!(names(text(language, key)), english, "{language:?} {key:?}");
            }
        }
    }

    #[test]
    fn no_message_is_empty() {
        for language in Language::ALL {
            for &key in Text::ALL {
                assert!(!text(language, key).trim().is_empty(), "{language:?} {key:?}");
            }
        }
    }
}
