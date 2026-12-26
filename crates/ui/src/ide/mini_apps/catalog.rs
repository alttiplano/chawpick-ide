use app_i18n::{Language, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::ide) enum MiniApp {
    PhotoPick,
    CompareCode,
    CordPick,
    ShareCode,
}

impl MiniApp {
    pub(in crate::ide) const ALL: [Self; 4] = [Self::PhotoPick, Self::CompareCode, Self::CordPick, Self::ShareCode];

    pub(in crate::ide) fn name(self, language: Language) -> &'static str {
        language.text(match self {
            Self::PhotoPick => Text::PhotoPick,
            Self::CompareCode => Text::CompareCode,
            Self::CordPick => Text::CordPick,
            Self::ShareCode => Text::ShareCode,
        })
    }

    pub(in crate::ide) fn logo(self) -> &'static str {
        match self {
            Self::PhotoPick => app_assets::icon!("mini-apps-logos/photopick.svg"),
            Self::CompareCode => app_assets::icon!("mini-apps-logos/compare-code.svg"),
            Self::CordPick => app_assets::icon!("mini-apps-logos/cordpick.svg"),
            Self::ShareCode => app_assets::icon!("mini-apps-logos/share-code.svg"),
        }
    }
}
