pub(crate) mod account;
pub(crate) mod action_wheel;
pub(crate) mod appearance;
pub(crate) mod audio;
pub(crate) mod chat;
pub(crate) mod general;
pub(crate) mod keybindings;
pub(crate) mod pet;
use app_i18n::Text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Category {
    #[default]
    Keys,
    Wheel,
    Pet,
    Appearance,
    Audio,
    Chat,
    General,
    Account,
}

impl Category {
    pub(crate) const ALL: [Self; 8] = [
        Self::Keys,
        Self::Appearance,
        Self::Wheel,
        Self::Audio,
        Self::Chat,
        Self::Pet,
        Self::General,
        Self::Account,
    ];

    pub(crate) fn title(self) -> Text {
        match self {
            Self::Keys => Text::Shortcuts,
            Self::Wheel => Text::Wheel,
            Self::Pet => Text::Companion,
            Self::Appearance => Text::Appearance,
            Self::Audio => Text::Audio,
            Self::Chat => Text::Chat,
            Self::General => Text::General,
            Self::Account => Text::Account,
        }
    }

    pub(crate) fn groups(self) -> &'static [Text] {
        match self {
            Self::Keys => &[Text::Agents, Text::GlobalKeys, Text::CodeMode, Text::ZenMode],
            Self::Wheel => &[Text::Wheels, Text::WheelKey],
            Self::Pet => &[Text::Gallery, Text::Customize, Text::Behavior],
            Self::Appearance => &[Text::SetupTheme, Text::AccentColor, Text::Typography, Text::Motion],
            Self::Audio => &[Text::Music, Text::Effects, Text::Voice],
            Self::Chat => &[Text::SendMessage],
            Self::General => &[Text::SetupLanguage, Text::Startup, Text::Updates],
            Self::Account => &[Text::Profile, Text::SetupSession],
        }
    }
}
