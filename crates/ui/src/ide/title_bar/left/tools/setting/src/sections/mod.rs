pub(crate) mod account;
pub(crate) mod action_wheel;
pub(crate) mod appearance;
pub(crate) mod audio;
pub(crate) mod chat;
pub(crate) mod general;
pub(crate) mod keybindings;
pub(crate) mod pet;
use app_i18n::Text;

pub(crate) use app_preferences::SettingsCategory as Category;

pub(crate) fn groups(category: Category) -> &'static [Text] {
    match category {
        Category::Keys => &[Text::Agents, Text::GlobalKeys, Text::CodeMode, Text::ZenMode],
        Category::Wheel => &[Text::Wheels, Text::WheelKey],
        Category::Pet => &[Text::Gallery, Text::Customize, Text::Behavior],
        Category::Appearance => &[Text::SetupTheme, Text::AccentColor, Text::Typography, Text::Motion],
        Category::Audio => &[Text::Music, Text::Effects, Text::Voice],
        Category::Chat => &[Text::SendMessage],
        Category::General => &[Text::SetupLanguage, Text::Startup, Text::Updates],
        Category::Account => &[Text::Profile, Text::SetupSession],
    }
}
