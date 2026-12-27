use app_i18n::{Language, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::ide) enum MiniApp {
    Notes,
    PhotoPick,
    CompareCode,
    CordPick,
    ShareCode,
}

impl MiniApp {
    pub(super) const ALL: [Self; 5] = [
        Self::Notes,
        Self::PhotoPick,
        Self::CompareCode,
        Self::CordPick,
        Self::ShareCode,
    ];

    pub(super) fn available(self) -> bool {
        self == Self::Notes
    }

    pub(super) fn name(self, language: Language) -> &'static str {
        language.text(match self {
            Self::Notes => Text::Notes,
            Self::PhotoPick => Text::PhotoPick,
            Self::CompareCode => Text::CompareCode,
            Self::CordPick => Text::CordPick,
            Self::ShareCode => Text::ShareCode,
        })
    }

    pub(super) fn logo(self) -> &'static str {
        match self {
            Self::Notes => app_assets::icon!("mini-apps-logos/notes.svg"),
            Self::PhotoPick => app_assets::icon!("mini-apps-logos/photopick.svg"),
            Self::CompareCode => app_assets::icon!("mini-apps-logos/compare-code.svg"),
            Self::CordPick => app_assets::icon!("mini-apps-logos/cordpick.svg"),
            Self::ShareCode => app_assets::icon!("mini-apps-logos/share-code.svg"),
        }
    }
}
