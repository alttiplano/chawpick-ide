mod logo;
mod selector;
mod slots;

use app_assets::icon;
use app_design::theme::Accent;
use app_i18n::Language;
use app_preferences::{Agent, PreferenceStore};
use egui::{Key, Mesh, Modifiers, Rect, Sense, Ui, epaint, vec2};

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
    choosing: bool,
    logos: logo::Logos,
}

impl Agents {
    pub(crate) fn show(&mut self, ui: &mut Ui, lang: Language, store: &mut PreferenceStore) {
        crate::components::card(ui).inner_margin(0).show(ui, |ui| {
            let width = ui.available_width();
            let compact = width < 540.;
            let height = if compact { 146. } else { 184. };
            let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            if self.choosing && response.clicked_elsewhere() {
                self.choosing = false;
            }
            if !ui.is_rect_visible(rect) {
                return;
            }
            background(ui, rect);
            let body = rect.shrink(if compact { 10. } else { 14. });
            let left = body.with_max_x(body.left() + if compact { 108. } else { 168. });
            let right = body.with_min_x(left.right() + if compact { 8. } else { 16. });
            let selected = store.preferences().agent_shortcuts.selected;
            let index = AGENTS.iter().position(|item| item.0 == selected).unwrap_or_default();
            let trigger = selector::trigger(ui, &mut self.logos, left, index, self.choosing);
            if trigger.clicked() {
                self.choosing = !self.choosing;
                ui.ctx().request_repaint();
            }
            if self.choosing {
                let cancel = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
                let choice = selector::grid(ui, &mut self.logos, right, index);
                if let Some(agent) = choice {
                    let mut layout = store.preferences().agent_shortcuts.clone();
                    layout.selected = agent;
                    store.set_agent_shortcuts(layout);
                }
                if cancel || choice.is_some() {
                    self.choosing = false;
                    if !ui.input(|input| input.pointer.primary_clicked()) {
                        trigger.request_focus();
                    }
                    ui.ctx().request_repaint();
                }
            } else {
                slots::show(ui, right, lang, store);
            }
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
