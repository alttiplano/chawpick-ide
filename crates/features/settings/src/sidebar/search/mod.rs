use app_design::theme::Palette;
use app_i18n::{Language, Text};
use egui::{Frame, TextEdit, Ui, vec2};

pub(super) fn show(ui: &mut Ui, lang: Language, query: &mut String) -> bool {
    let p = Palette::of(ui.ctx());
    Frame::new()
        .fill(p.control_hover)
        .stroke((1., p.control_pressed))
        .corner_radius(7)
        .inner_margin(7)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16., 18.), egui::Sense::hover());
                crate::components::icon(ui.painter(), rect.center(), Text::SearchSettings, p.muted, 15.);
                let search = ui.add(
                    TextEdit::singleline(query)
                        .desired_width(ui.available_width())
                        .frame(Frame::NONE)
                        .hint_text(lang.text(Text::SearchSettings))
                        .char_limit(80),
                );
                search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            })
            .inner
        })
        .inner
}

pub(super) fn matches(lang: Language, group: Text, query: &str) -> bool {
    if group == Text::Agents && crate::sections::keybindings::matches_agent(query) {
        return true;
    }
    if group == Text::Wheels
        && app_preferences::WheelAction::ALL
            .iter()
            .any(|action| action.label(lang).to_lowercase().contains(query))
    {
        return true;
    }
    let extra: &[Text] = match group {
        Text::Agents => &[Text::ApplyToAllAgents, Text::AddAgentShortcut],
        Text::GlobalKeys => &[Text::ToggleLeft, Text::ToggleBottom, Text::ToggleRight],
        Text::SendMessage => &[Text::Shortcuts, Text::ChatShortcutHint, Text::Customize],
        Text::SetupTheme => &[Text::SystemTheme, Text::LightTheme, Text::DarkTheme],
        Text::AccentColor => &[Text::AccentBlue, Text::AccentOrange, Text::AccentGreen],
        Text::SetupSession => &[Text::SignOut],
        Text::Startup => &[Text::StartBottom],
        Text::Motion => &[Text::ReduceMotion],
        Text::Updates => &[Text::CheckForUpdates],
        Text::Music => &[Text::MusicIntro],
        Text::Profile => &[Text::ViewProfile],
        Text::Typography => &[Text::FontMono, Text::FontDefault],
        Text::Effects => &[Text::EffectsLanguage],
        Text::Behavior => &[Text::PetReact],
        Text::Customize => &[Text::PetName],
        _ => &[],
    };
    std::iter::once(&group)
        .chain(extra)
        .any(|key| lang.text(*key).to_lowercase().contains(query))
}
