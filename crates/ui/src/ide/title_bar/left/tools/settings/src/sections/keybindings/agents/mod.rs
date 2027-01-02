mod logo;
mod selector;
mod slots;

use app_assets::logo;
use app_i18n::Language;
use app_preferences::{Agent, PreferenceStore};
use egui::{Sense, Ui, vec2};

pub const AGENTS: [(Agent, &str, &str); 12] = [
    (Agent::Codex, "Codex", logo!("ai/codex.svg")),
    (Agent::ClaudeCode, "Claude Code", logo!("ai/claude-code.svg")),
    (Agent::OpenCode, "OpenCode", logo!("ai/opencode.svg")),
    (Agent::Antigravity, "Antigravity", logo!("ai/antigravity-cli.svg")),
    (Agent::GitHubCopilot, "GitHub Copilot", logo!("ai/github-copilot.svg")),
    (Agent::Cursor, "Cursor", logo!("ai/cursor.svg")),
    (Agent::Grok, "Grok", logo!("ai/grok.svg")),
    (Agent::Kiro, "Kiro", logo!("ai/kiro.svg")),
    (Agent::DeepSeek, "DeepSeek", logo!("ai/deepseek.svg")),
    (Agent::KiloCode, "Kilo Code", logo!("ai/kilocode.svg")),
    (Agent::Qwen, "Qwen", logo!("ai/qwen.svg")),
    (Agent::Kimi, "Kimi", logo!("ai/kimi.svg")),
];

pub fn agent_logo(agent: Agent, size: u16, ink: egui::Color32, available: bool) -> Option<egui::ColorImage> {
    let (_, _, source) = AGENTS.iter().find(|(id, _, _)| *id == agent)?;
    let mut image = logo::render(source, size.clamp(16, 384), ink)?;
    if !available {
        for pixel in image.pixels_mut() {
            let [r, g, b, a] = pixel.to_array();
            let gray = ((u16::from(r) * 3 + u16::from(g) * 6 + u16::from(b)) / 10) as u8;
            *pixel = egui::Color32::from_rgba_premultiplied(gray, gray, gray, a).gamma_multiply(0.65);
        }
    }
    Some(image)
}

#[derive(Default)]
pub(crate) struct Agents {
    pub(super) selected_slot: Option<usize>,
    query: String,
    logos: logo::Logos,
}

impl Agents {
    pub(crate) fn show(&mut self, ui: &mut Ui, lang: Language, store: &mut PreferenceStore) {
        if self.selected_slot.is_some()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.selected_slot = None;
        }
        let card_left = ui.available_rect_before_wrap().left();
        crate::components::card(ui).inner_margin(0).show(ui, |ui| {
            let width = ui.available_width();
            let compact = width < 540.;
            let height = if compact { 146. } else { 184. };
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            if !ui.is_rect_visible(rect) {
                if ui.input(|input| input.pointer.any_click()) {
                    self.selected_slot = None;
                }
                return;
            }
            crate::components::accent_gradient(ui, rect, 10., 0.08);
            let left = rect.with_max_x(rect.left() + if compact { 116. } else { height });
            let right = rect.with_min_x(left.right()).shrink(if compact { 10. } else { 14. });
            let selected = store.preferences().agent_shortcuts.selected;
            let index = AGENTS.iter().position(|item| item.0 == selected).unwrap_or_default();
            let trigger = selector::trigger(ui, &mut self.logos, left, index);
            if let Some(agent) = selector::popup(&trigger, card_left, &mut self.logos, &mut self.query, lang, selected)
            {
                if agent != selected {
                    self.selected_slot = None;
                }
                let mut layout = store.preferences().agent_shortcuts.clone();
                layout.selected = agent;
                store.set_agent_shortcuts(layout);
                ui.ctx().request_repaint();
            }
            slots::show(ui, right, lang, store, &mut self.selected_slot);
        });
    }
}

#[cfg(test)]
mod tests;
