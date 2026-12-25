mod logo;
mod selector;
mod slots;

use app_assets::icon;
use app_design::theme::Accent;
use app_i18n::Language;
use app_preferences::{Agent, PreferenceStore};
use egui::{Mesh, Rect, Sense, Ui, epaint, vec2};

pub(super) const AGENTS: [(Agent, &str, &str); 12] = [
    (Agent::Codex, "Codex", icon!("ai-logos/codex.svg")),
    (Agent::ClaudeCode, "Claude Code", icon!("ai-logos/claude-code.svg")),
    (Agent::OpenCode, "OpenCode", icon!("ai-logos/opencode.svg")),
    (Agent::Antigravity, "Antigravity", icon!("ai-logos/antigravity-cli.svg")),
    (
        Agent::GitHubCopilot,
        "GitHub Copilot",
        icon!("ai-logos/github-copilot.svg"),
    ),
    (Agent::Cursor, "Cursor", icon!("ai-logos/cursor.svg")),
    (Agent::Grok, "Grok", icon!("ai-logos/grok.svg")),
    (Agent::Kiro, "Kiro", icon!("ai-logos/kiro.svg")),
    (Agent::DeepSeek, "DeepSeek", icon!("ai-logos/deepseek.svg")),
    (Agent::KiloCode, "Kilo Code", icon!("ai-logos/kilocode.svg")),
    (Agent::Qwen, "Qwen", icon!("ai-logos/qwen.svg")),
    (Agent::Kimi, "Kimi", icon!("ai-logos/kimi.svg")),
];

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
            background(ui, rect);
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

fn background(ui: &Ui, rect: Rect) {
    let accent = Accent::of(ui.ctx());
    let mut points = Vec::new();
    epaint::tessellator::path::rounded_rectangle(&mut points, epaint::RoundedRect::new(rect, 10.));
    let mut mesh = Mesh::default();
    for point in points {
        let fade = (rect.right() - point.x) / rect.width();
        mesh.colored_vertex(point, accent.gamma_multiply(0.15 * fade));
    }
    for i in 2..mesh.vertices.len() as u32 {
        mesh.add_triangle(0, i - 1, i);
    }
    ui.painter().add(mesh);
}

#[cfg(test)]
mod tests;
