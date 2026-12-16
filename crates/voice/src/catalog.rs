use app_i18n::Language;

/// A voice the person can choose. The preview is only a sample, apart from any installed model.
pub struct Voice {
    /// Saved in preferences, so never change or reuse it. The number is a serial, not a position.
    pub id: &'static str,
    pub language: Language,
    /// A proper name, the same in every language.
    pub name: &'static str,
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
        id: "en-2",
        language: Language::English,
        name: "Marlin",
        preview: include_bytes!("../../../assets/audio/previews/en/marlin.ogg"),
    },
    Voice {
        id: "en-1",
        language: Language::English,
        name: "Perla",
        preview: include_bytes!("../../../assets/audio/previews/en/perla.ogg"),
    },
    Voice {
        id: "en-4",
        language: Language::English,
        name: "Kai",
        preview: include_bytes!("../../../assets/audio/previews/en/kai.ogg"),
    },
    Voice {
        id: "en-3",
        language: Language::English,
        name: "Shelly",
        preview: include_bytes!("../../../assets/audio/previews/en/shelly.ogg"),
    },
];

static SPANISH: [Voice; 4] = [
    Voice {
        id: "es-2",
        language: Language::Spanish,
        name: "Caspio",
        preview: include_bytes!("../../../assets/audio/previews/es/caspio.ogg"),
    },
    Voice {
        id: "es-1",
        language: Language::Spanish,
        name: "Coral",
        preview: include_bytes!("../../../assets/audio/previews/es/coral.ogg"),
    },
    Voice {
        id: "es-4",
        language: Language::Spanish,
        name: "Nereo",
        preview: include_bytes!("../../../assets/audio/previews/es/nereo.ogg"),
    },
    Voice {
        id: "es-3",
        language: Language::Spanish,
        name: "Marina",
        preview: include_bytes!("../../../assets/audio/previews/es/marina.ogg"),
    },
];

static SIMPLIFIED_CHINESE: [Voice; 4] = [
    Voice {
        id: "zh-1",
        language: Language::SimplifiedChinese,
        name: "海月",
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/haiyue.ogg"),
    },
    Voice {
        id: "zh-2",
        language: Language::SimplifiedChinese,
        name: "沧海",
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/canghai.ogg"),
    },
    Voice {
        id: "zh-3",
        language: Language::SimplifiedChinese,
        name: "听澜",
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/tinglan.ogg"),
    },
    Voice {
        id: "zh-4",
        language: Language::SimplifiedChinese,
        name: "潮生",
        preview: include_bytes!("../../../assets/audio/previews/zh-CN/chaosheng.ogg"),
    },
];

// ----------------------------- MARK: Catalog tests

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;

    use super::*;

    // ID, name and preview file, in presentation order.
    type Row = (&'static str, &'static str, &'static str);

    #[rustfmt::skip]
    const APPROVED: [(Language, [Row; 4]); 3] = [
        (Language::Spanish, [
            ("es-2", "Caspio", "caspio.ogg"),
            ("es-1", "Coral",  "coral.ogg"),
            ("es-4", "Nereo",  "nereo.ogg"),
            ("es-3", "Marina", "marina.ogg"),
        ]),
        (Language::English, [
            ("en-2", "Marlin", "marlin.ogg"),
            ("en-1", "Perla",  "perla.ogg"),
            ("en-4", "Kai",    "kai.ogg"),
            ("en-3", "Shelly", "shelly.ogg"),
        ]),
        (Language::SimplifiedChinese, [
            ("zh-1", "海月", "haiyue.ogg"),
            ("zh-2", "沧海", "canghai.ogg"),
            ("zh-3", "听澜", "tinglan.ogg"),
            ("zh-4", "潮生", "chaosheng.ogg"),
        ]),
    ];

    #[test]
    fn every_language_offers_its_approved_voices_in_order() {
        for (language, rows) in APPROVED {
            let shown: Vec<_> = voices(language).iter().map(|voice| (voice.id, voice.name)).collect();
            assert_eq!(shown, rows.map(|(id, name, _)| (id, name)), "{language:?}");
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
        for unknown in ["", "es", "es-5", "ES-1", " es-1", "es-es-1", "Coral", "coral.ogg"] {
            assert!(find(unknown).is_none(), "{unknown:?}");
        }
    }

    #[test]
    fn each_preview_is_its_own_file_and_no_file_is_left_out() {
        let previews = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/previews");
        for (language, rows) in APPROVED {
            let folder = previews.join(language.tag());
            assert_eq!(fs::read_dir(&folder).unwrap().count(), rows.len(), "{language:?}");
            for (voice, (id, _, file)) in voices(language).iter().zip(rows) {
                assert!(fs::read(folder.join(file)).unwrap() == voice.preview, "{id}");
            }
        }
    }
}
