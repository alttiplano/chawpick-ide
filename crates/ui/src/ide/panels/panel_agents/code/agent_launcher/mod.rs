use super::{AgentAction, Logos};
use app_agents_cli::{Custom, Unavailable};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Agent;
use eframe::egui::{self, Key, PointerButton, Ui, vec2};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Launcher {
    custom: Option<String>,
    invalid: bool,
    focus_input: bool,
}

fn description(status: Option<&Result<(), Unavailable>>) -> Text {
    match status {
        None => Text::AgentChecking,
        Some(Ok(())) => Text::AgentAvailable,
        Some(Err(Unavailable::Missing)) => Text::AgentMissing,
        Some(Err(Unavailable::Unverified)) => Text::AgentUnknown,
        Some(Err(Unavailable::InspectionFailed)) => Text::AgentCheckFailed,
    }
}

impl Launcher {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        logos: &mut Logos,
        availability: &BTreeMap<Agent, Result<(), Unavailable>>,
        project: bool,
    ) -> Option<AgentAction> {
        let mut action = None;
        let height = ui.available_height();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width();
            let columns = ((width / 53.).floor() as usize).clamp(2, 6);
            let rows = app_settings::AGENTS.len().div_ceil(columns);
            let side = ((width - 8.) / columns as f32 - 6.).clamp(32., 58.);
            let gap = 6.;
            let group_height = rows as f32 * (side + gap) + if self.custom.is_some() { 136. } else { 40. };
            ui.add_space(((height - group_height) * 0.5).max(0.));
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for row in app_settings::AGENTS.chunks(columns) {
                ui.horizontal(|ui| {
                    let row_width = row.len() as f32 * (side + gap) - gap;
                    ui.add_space(((width - row_width) * 0.5).max(0.));
                    for &(agent, name, _) in row {
                        let status = availability.get(&agent);
                        let available = matches!(status, Some(Ok(())));
                        let enabled = !matches!(status, Some(Err(Unavailable::Unverified)));
                        let hint = lang.text_with(description(status), &[("name", name)]);
                        let palette = Palette::of(ui.ctx());
                        let r = ui.add_enabled(
                            enabled,
                            egui::Button::new("")
                                .min_size(vec2(side, side))
                                .corner_radius(7.)
                                .fill(palette.control_hover),
                        );
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, r.enabled(), name));
                        ui.ctx()
                            .accesskit_node_builder(r.id, |node| node.set_description(hint.clone()));
                        if r.has_focus() || r.hovered() {
                            ui.painter()
                                .rect_stroke(r.rect, 7., (1.5, Accent::of(ui.ctx())), egui::StrokeKind::Inside);
                        }
                        let icon =
                            egui::Rect::from_center_size(r.rect.center(), egui::Vec2::splat((side * 0.52).min(30.)));
                        logos.paint(ui, agent, icon, available);
                        if !available {
                            let color = match status {
                                Some(Err(Unavailable::InspectionFailed)) => palette.danger,
                                _ => palette.muted,
                            };
                            ui.painter()
                                .circle_filled(r.rect.right_bottom() - vec2(7., 7.), 2.3, color);
                        }
                        if r.clicked() {
                            if r.clicked_by(PointerButton::Primary) {
                                r.surrender_focus();
                            }
                            action = Some(if project {
                                AgentAction::Known(agent)
                            } else {
                                AgentAction::Folder
                            });
                        }
                        r.on_hover_text(&hint).on_disabled_hover_text(hint);
                    }
                });
            }
            ui.add_space(4.);
            ui.vertical_centered(|ui| {
                let label = lang.text(Text::AgentCustom);
                let button = ui.add(egui::Button::new(format!("+  {label}")).frame(false).truncate());
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, button.enabled(), label));
                if button.clicked() {
                    self.focus_input = !button.clicked_by(PointerButton::Primary);
                    if !self.focus_input {
                        button.surrender_focus();
                    }
                    if project {
                        self.invalid = false;
                        self.custom = if self.custom.is_some() {
                            None
                        } else {
                            Some(String::new())
                        };
                    } else {
                        action = Some(AgentAction::Folder);
                    }
                }
                let Some(input) = &mut self.custom else { return };
                let field = ui.add(
                    egui::TextEdit::singleline(input)
                        .hint_text(lang.text(Text::AgentProgram))
                        .desired_width(220.),
                );
                ui.ctx()
                    .accesskit_node_builder(field.id, |node| node.set_label(lang.text(Text::AgentProgram)));
                if std::mem::take(&mut self.focus_input) {
                    field.request_focus();
                }
                if field.changed() {
                    self.invalid = false;
                }
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let escape = (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(Key::Escape));
                if self.invalid {
                    ui.colored_label(Palette::of(ui.ctx()).danger, lang.text(Text::AgentInvalid));
                }
                let open = ui.button(lang.text(Text::AgentOpen));
                if escape {
                    self.custom = None;
                    button.request_focus();
                } else if enter || open.clicked() {
                    if let Some(name) = Custom::parse(input) {
                        action = Some(AgentAction::Custom(name));
                        self.custom = None;
                    } else {
                        self.invalid = true;
                        if enter || !open.clicked_by(PointerButton::Primary) {
                            field.request_focus();
                        }
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    #[test]
    fn launcher_describes_each_state_and_only_returns_explicit_actions() {
        let lang = Language::English;
        let window = Window::new(vec2(380., 500.), 1., 1.);
        let mut launcher = Launcher::default();
        let mut logos = Logos::default();
        let states = BTreeMap::from([
            (Agent::Codex, Ok(())),
            (Agent::ClaudeCode, Err(Unavailable::Missing)),
            (Agent::DeepSeek, Err(Unavailable::Unverified)),
            (Agent::Kimi, Err(Unavailable::InspectionFailed)),
        ]);
        let mut draw = |events, project| {
            let mut action = None;
            let widgets = window.frame(events, |ui| {
                action = launcher.show(ui, lang, &mut logos, &states, project).or(action.take());
            });
            (widgets, action)
        };
        let (widgets, action) = draw(vec![], true);
        assert!(action.is_none());
        for (agent, name, _) in app_settings::AGENTS {
            let widget = find(&widgets, name);
            assert!(window.screen().contains_rect(widget.rect));
            let hint = lang.text_with(description(states.get(&agent)), &[("name", name)]);
            assert_eq!(widget.description.as_deref(), Some(hint.as_str()));
        }
        for (name, project, expected) in [
            ("DeepSeek", true, None),
            ("Codex", false, Some(AgentAction::Folder)),
            ("Codex", true, Some(AgentAction::Known(Agent::Codex))),
        ] {
            let pos = find(&widgets, name).rect.center();
            draw(pointer(pos, Some(true)), project);
            assert_eq!(draw(pointer(pos, Some(false)), project).1, expected);
        }
        let pos = find(&widgets, lang.text(Text::AgentCustom)).rect.center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)), true);
        }
        let (widgets, _) = draw(vec![], true);
        let field = widgets
            .iter()
            .find(|w| w.text == lang.text(Text::AgentProgram))
            .unwrap();
        for down in [true, false] {
            draw(pointer(field.rect.center(), Some(down)), true);
        }
        draw(vec![egui::Event::Text("my-cli".into())], true);
        assert_eq!(
            draw(press(Key::Enter), true).1,
            Some(AgentAction::Custom(Custom::parse("my-cli").unwrap()))
        );
    }
}
