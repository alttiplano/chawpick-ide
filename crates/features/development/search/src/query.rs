use regex::{Regex, RegexBuilder};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum QueryError {
    /// Clear existing results and cancel the active request.
    Empty,
    Invalid,
}

pub struct Query(pub(crate) Regex);

impl Query {
    pub fn compile(text: &str, options: Options) -> Result<Self, QueryError> {
        if text.is_empty() {
            return Err(QueryError::Empty);
        }
        if text.len() > 8 * 1024 || text.contains(['\r', '\n']) {
            return Err(QueryError::Invalid);
        }
        let mut pattern = if options.regex {
            text.to_owned()
        } else {
            regex::escape(text)
        };
        if options.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!options.case_sensitive)
            .size_limit(2 * 1024 * 1024)
            .build()
            .map(Self)
            .map_err(|_| QueryError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_combine_with_unicode_and_literal_metacharacters() {
        for (case_sensitive, whole_word, count) in
            [(false, false, 4), (true, false, 3), (false, true, 3), (true, true, 2)]
        {
            let query = Query::compile(
                "cache",
                Options {
                    case_sensitive,
                    whole_word,
                    regex: false,
                },
            )
            .unwrap();
            assert_eq!(query.0.find_iter("cache Cache cached cache").count(), count);
        }
        let word = Query::compile(
            "é",
            Options {
                whole_word: true,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(word.0.find_iter("É xé é中 é").count(), 2);
        assert!(Query::compile("[", Options::default()).unwrap().0.is_match("["));
        let regex = Options {
            regex: true,
            ..Options::default()
        };
        let combined = Query::compile(
            "cach[eE]",
            Options {
                case_sensitive: true,
                whole_word: true,
                regex: true,
            },
        )
        .unwrap();
        assert_eq!(combined.0.find_iter("cache Cache cached cachE").count(), 2);
        assert_eq!(Query::compile("a\nb", regex).err(), Some(QueryError::Invalid));
        assert_eq!(Query::compile("[", regex).err(), Some(QueryError::Invalid));
        assert_eq!(Query::compile("", regex).err(), Some(QueryError::Empty));
        assert_eq!(
            Query::compile("^cache", regex)
                .unwrap()
                .0
                .find_iter("cache cache")
                .count(),
            1
        );
    }
}
