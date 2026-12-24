mod logo;
mod selector;

use app_assets::icon;
use app_i18n::{Language, Text};
use egui::Ui;

pub(super) const AGENTS: [(&str, &str); 12] = [
    ("Codex", icon!("ai-logos/codex.svg")),
    ("Claude Code", icon!("ai-logos/claude-code.svg")),
    ("OpenCode", icon!("ai-logos/opencode.svg")),
    ("Antigravity", icon!("ai-logos/antigravity-cli.svg")),
    ("GitHub Copilot", icon!("ai-logos/github-copilot.svg")),
    ("Cursor", icon!("ai-logos/cursor.svg")),
    ("Grok", icon!("ai-logos/grok.svg")),
    ("Kiro", icon!("ai-logos/kiro.svg")),
    ("DeepSeek", icon!("ai-logos/deepseek.svg")),
    ("Kilo Code", icon!("ai-logos/kilocode.svg")),
    ("Qwen", icon!("ai-logos/qwen.svg")),
    ("Kimi", icon!("ai-logos/kimi.svg")),
];

#[derive(Default)]
pub(crate) struct Agents {
    selected: usize,
    logos: logo::Logos,
}

impl Agents {
    pub(crate) fn show(&mut self, ui: &mut Ui, lang: Language) {
        crate::components::card(ui).show(ui, |ui| selector::show(self, ui));
        ui.add_space(4.);
        ui.weak(lang.text(Text::AgentHint));
    }
}

#[cfg(test)]
mod tests;
