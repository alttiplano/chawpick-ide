use app_i18n::{Language, Text};
use egui::Ui;

pub(super) fn show(ui: &mut Ui, lang: Language, query: &mut String) -> bool {
    let search = crate::components::search(ui, query, lang, Text::SearchSettings);
    search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

pub(super) fn matches(lang: Language, group: Text, query: &str) -> bool {
    if group == Text::Agents && crate::sections::keybindings::matches_agent(query) {
        return true;
    }
    if group == Text::Typography && crate::sections::appearance::matches_font(lang, query) {
        return true;
    }
    if group == Text::Wheels
        && app_preferences::WheelAction::COMMANDS
            .iter()
            .any(|action| action.label(lang).to_lowercase().contains(query))
    {
        return true;
    }
    let extra: &[Text] = match group {
        Text::Agents => &[Text::ApplyToAllAgents, Text::Shortcuts],
        Text::FixedKeys => &[Text::FixedShortcuts],
        Text::GlobalKeys => &[
            Text::ShortcutModes,
            Text::ToggleMode,
            Text::Explorer,
            Text::ExplorerFiles,
            Text::ExplorerSourceControl,
            Text::ExplorerSearch,
            Text::ShortcutPanels,
            Text::ToggleLeft,
            Text::ToggleBottom,
            Text::ToggleRight,
            Text::MiniApps,
            Text::ToggleStartMenu,
            Text::ShortcutWheels,
        ],
        Text::Wheels => &[
            Text::WheelActions,
            Text::WheelIde,
            Text::WheelTerminal,
            Text::WheelGit,
            Text::AddWheel,
            Text::ResetWheel,
        ],
        Text::SendMessage => &[Text::Shortcuts, Text::ChatShortcutHint, Text::Customize],
        Text::SetupTheme => &[Text::SystemTheme, Text::LightTheme, Text::DarkTheme],
        Text::AccentColor => &[
            Text::AccentOrange,
            Text::AccentGreen,
            Text::AccentBlue,
            Text::AccentFuchsia,
        ],
        Text::SetupSession => &[Text::SignOut],
        Text::Startup => &[Text::StartBottom, Text::TerminalHistory],
        Text::Motion => &[Text::ReduceMotion],
        Text::Updates => &[Text::CheckForUpdates],
        Text::Music => &[Text::MusicIntro],
        Text::Profile => &[Text::ViewProfile],
        Text::Typography => &[
            Text::FontMono,
            Text::FontDefault,
            Text::FontInterface,
            Text::FontCode,
            Text::FontTerminal,
            Text::FontFamily,
            Text::FontWeight,
            Text::FontSize,
        ],
        Text::Effects => &[Text::EffectsLanguage],
        Text::Behavior => &[Text::PetReact],
        Text::Customize => &[Text::PetName],
        _ => &[],
    };
    std::iter::once(&group)
        .chain(extra)
        .any(|key| lang.text(*key).to_lowercase().contains(query))
}
