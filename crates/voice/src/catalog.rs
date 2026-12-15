use app_i18n::{Language, Text};

/// A voice the person can choose. The preview is only a sample, apart from any installed model.
pub struct Voice {
    /// Saved in preferences, so never change or reuse it. The number is a serial, not a position.
    pub id: &'static str,
    pub language: Language,
    /// A proper name, the same in every language.
    pub name: &'static str,
    pub accent: Text,
    /// Compressed Ogg Vorbis. Decode it only to play it.
    pub preview: &'static [u8],
}

impl Voice {
    pub fn speaks(&self, language: Language) -> bool {
        self.language == language
    }
}

/// The voices of a language in presentation order, which is deliberately not alphabetical.
pub fn voices(language: Language) -> &'static [Voice] {
    match language {
        Language::English => &ENGLISH,
        Language::Spanish => &SPANISH,
        Language::SimplifiedChinese => &SIMPLIFIED_CHINESE,
    }
}

pub fn find(id: &str) -> Option<&'static Voice> {
    Language::ALL.into_iter().flat_map(voices).find(|voice| voice.id == id)
}

// ----------------------------- MARK: Voices

static ENGLISH: [Voice; 4] = [
    Voice {
        id: "en-us-1",
        language: Language::English,
        name: "Guy",
        accent: Text::AccentUnitedStates,
        preview: include_bytes!("../../../assets/audio/previews/en/guy.ogg"),
    },
    Voice {
        id: "en-us-2",
        language: Language::English,
        name: "Jenny",
        accent: Text::AccentUnitedStates,
        preview: include_bytes!("../../../assets/audio/previews/en/jenny.ogg"),
    },
    Voice {
        id: "en-gb-1",
        language: Language::English,
        name: "Oliver",
        accent: Text::AccentUnitedKingdom,
        preview: include_bytes!("../../../assets/audio/previews/en/oliver.ogg"),
    },
    Voice {
        id: "en-ie-1",
        language: Language::English,
        name: "Emily",
        accent: Text::AccentIreland,
        preview: include_bytes!("../../../assets/audio/previews/en/emily.ogg"),
    },
];

static SPANISH: [Voice; 4] = [
    Voice {
        id: "es-es-1",
        language: Language::Spanish,
        name: "Álvaro",
        accent: Text::AccentSpain,
        preview: include_bytes!("../../../assets/audio/previews/es/alvaro.ogg"),
    },
    Voice {
        id: "es-co-1",
        language: Language::Spanish,
        name: "Salomé",
        accent: Text::AccentColombia,
        preview: include_bytes!("../../../assets/audio/previews/es/salome.ogg"),
    },
    Voice {
        id: "es-mx-1",
        language: Language::Spanish,
        name: "Jorge",
        accent: Text::AccentMexico,
        preview: include_bytes!("../../../assets/audio/previews/es/jorge.ogg"),
    },
    Voice {
        id: "es-pe-1",
        language: Language::Spanish,
        name: "Camila",
        accent: Text::AccentPeru,
        preview: include_bytes!("../../../assets/audio/previews/es/camila.ogg"),
    },
];

static SIMPLIFIED_CHINESE: [Voice; 4] = [
    Voice {
        id: "zh-cn-1",
        language: Language::SimplifiedChinese,
        name: "Xiaoxiao (晓晓)",
        accent: Text::AccentMandarin,
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/xiaoxiao.ogg"),
    },
    Voice {
        id: "zh-cn-2",
        language: Language::SimplifiedChinese,
        name: "Yunxi (云希)",
        accent: Text::AccentMandarin,
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/yunxi.ogg"),
    },
    Voice {
        id: "zh-cn-shaanxi-1",
        language: Language::SimplifiedChinese,
        name: "Xiaoni (晓妮)",
        accent: Text::AccentShaanxi,
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/xiaoni.ogg"),
    },
    Voice {
        id: "zh-cn-3",
        language: Language::SimplifiedChinese,
        name: "Yunjian (云健)",
        accent: Text::AccentMandarin,
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/yunjian.ogg"),
    },
];

// ----------------------------- MARK: Catalog tests

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;

    use super::*;

    // ID, name, English accent and preview file, in the approved order.
    type Row = (&'static str, &'static str, &'static str, &'static str);

    #[rustfmt::skip]
    const APPROVED: [(Language, [Row; 4]); 3] = [
        (Language::Spanish, [
            ("es-es-1", "Álvaro", "Spain",    "alvaro.ogg"),
            ("es-co-1", "Salomé", "Colombia", "salome.ogg"),
            ("es-mx-1", "Jorge",  "Mexico",   "jorge.ogg"),
            ("es-pe-1", "Camila", "Peru",     "camila.ogg"),
        ]),
        (Language::English, [
            ("en-us-1", "Guy",    "United States",  "guy.ogg"),
            ("en-us-2", "Jenny",  "United States",  "jenny.ogg"),
            ("en-gb-1", "Oliver", "United Kingdom", "oliver.ogg"),
            ("en-ie-1", "Emily",  "Ireland",        "emily.ogg"),
        ]),
        (Language::SimplifiedChinese, [
            ("zh-cn-1",         "Xiaoxiao (晓晓)", "Mandarin", "xiaoxiao.ogg"),
            ("zh-cn-2",         "Yunxi (云希)",    "Mandarin", "yunxi.ogg"),
            ("zh-cn-shaanxi-1", "Xiaoni (晓妮)",   "Shaanxi",  "xiaoni.ogg"),
            ("zh-cn-3",         "Yunjian (云健)",  "Mandarin", "yunjian.ogg"),
        ]),
    ];

    #[test]
    fn every_language_offers_its_approved_voices_in_order() {
        for (language, rows) in APPROVED {
            let shown: Vec<_> = voices(language)
                .iter()
                .map(|voice| (voice.id, voice.name, Language::English.text(voice.accent)))
                .collect();
            assert_eq!(
                shown,
                rows.map(|(id, name, accent, _)| (id, name, accent)),
                "{language:?}"
            );
        }
    }

    #[test]
    fn each_voice_speaks_only_the_language_that_lists_it() {
        for listed in Language::ALL {
            for voice in voices(listed) {
                for language in Language::ALL {
                    assert_eq!(voice.speaks(language), language == listed, "{} {language:?}", voice.id);
                }
            }
        }
    }

    #[test]
    fn twelve_unique_ids_find_their_own_voice_and_nothing_else_does() {
        let all: Vec<_> = Language::ALL.into_iter().flat_map(voices).collect();
        let ids: HashSet<_> = all.iter().map(|voice| voice.id).collect();
        assert_eq!((all.len(), ids.len()), (12, 12));
        for voice in all {
            assert!(
                find(voice.id).is_some_and(|found| std::ptr::eq(found, voice)),
                "{}",
                voice.id
            );
        }
        for unknown in ["", "es-es", "es-es-2", "ES-ES-1", " es-es-1", "Álvaro", "alvaro.ogg"] {
            assert!(find(unknown).is_none(), "{unknown:?}");
        }
    }

    #[test]
    fn each_preview_is_its_own_file_and_no_file_is_left_out() {
        let previews = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/previews");
        for (language, rows) in APPROVED {
            let folder = previews.join(language.tag());
            assert_eq!(fs::read_dir(&folder).unwrap().count(), rows.len(), "{language:?}");
            for (voice, (id, _, _, file)) in voices(language).iter().zip(rows) {
                assert!(fs::read(folder.join(file)).unwrap() == voice.preview, "{id}");
            }
        }
    }
}
