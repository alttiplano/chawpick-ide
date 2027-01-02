use super::super::cli_updates::Control;
use super::{AgentAction, Logos};
use app_agents_cli::Unavailable;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Agent;
use eframe::egui::{self, PointerButton, Ui, vec2};
use std::collections::BTreeMap;

const LAUNCHER_AGENTS: [Agent; 9] = [
    Agent::Codex,
    Agent::ClaudeCode,
    Agent::OpenCode,
    Agent::Antigravity,
    Agent::GitHubCopilot,
    Agent::Qwen,
    Agent::Grok,
    Agent::Kiro,
    Agent::Kimi,
];

fn description(status: Option<&Result<(), Unavailable>>) -> Text {
    match status {
        None => Text::AgentChecking,
        Some(Ok(())) => Text::AgentAvailable,
        Some(Err(Unavailable::Missing)) => Text::AgentMissing,
        Some(Err(Unavailable::Unverified)) => Text::AgentUnknown,
        Some(Err(Unavailable::InspectionFailed)) => Text::AgentCheckFailed,
    }
}

fn add_placeholder(ui: &mut Ui, size: egui::Vec2) {
    let button = ui.add_enabled(
        false,
        egui::Button::new(egui::RichText::new("+").size(size.y * 0.52))
            .frame(false)
            .min_size(size),
    );
    let color = Palette::of(ui.ctx()).muted;
    let mut path = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(
        &mut path,
        egui::epaint::RoundedRect::new(button.rect.shrink(1.2), 7.),
    );
    path.push(path[0]);
    let length: f32 = path.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    ui.painter().extend(egui::Shape::dotted_line(
        &path,
        color,
        length / (length / 5.).round(),
        1.1,
    ));
}

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    logos: &mut Logos,
    availability: &BTreeMap<Agent, Result<(), Unavailable>>,
    project: bool,
    updates: &mut Control,
) -> Option<AgentAction> {
    let mut action = None;
    let height = ui.available_height();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let width = ui.available_width();
        let columns = ((width / 53.).floor() as usize).clamp(2, 5);
        let mut agents = LAUNCHER_AGENTS.iter().map(|id| {
            app_settings::AGENTS
                .iter()
                .find(|(agent, _, _)| agent == id)
                .expect("launcher agent in settings catalog")
        });
        let tiles = agents.len() + 1;
        let rows = tiles.div_ceil(columns);
        let gap = 6.;
        let available = (width - 8.) / columns as f32 - gap;
        let size = vec2(available.clamp(32., 72.), available.clamp(32., 58.));
        let group_height = rows as f32 * (size.y + gap) - gap;
        ui.add_space(((height - group_height) * 0.5).max(0.));
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in 0..rows {
            let count = columns.min(tiles - row * columns);
            ui.horizontal(|ui| {
                let row_width = count as f32 * (size.x + gap) - gap;
                ui.add_space(((width - row_width) * 0.5).max(0.));
                for &(agent, name, _) in agents.by_ref().take(count) {
                    let status = availability.get(&agent);
                    let available = matches!(status, Some(Ok(())));
                    let enabled = status.is_some();
                    let hint = lang.text_with(description(status), &[("name", name)]);
                    let palette = Palette::of(ui.ctx());
                    let r = ui.add_enabled(
                        enabled,
                        egui::Button::new("")
                            .min_size(size)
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
                        egui::Rect::from_center_size(r.rect.center(), egui::Vec2::splat((size.y * 0.52).min(30.)));
                    logos.paint(ui, agent, icon, available);
                    if !available {
                        let color = match status {
                            Some(Err(Unavailable::InspectionFailed)) => palette.danger,
                            _ => palette.muted,
                        };
                        ui.painter()
                            .circle_filled(r.rect.right_bottom() - vec2(7., 7.), 2.3, color);
                    }
                    if !available && enabled {
                        updates.installation(&r, lang, agent);
                    } else if available && r.clicked() {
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
                if row + 1 == rows {
                    add_placeholder(ui, size);
                }
            });
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    use egui::Key;

    #[test]
    fn add_tile_stays_visible_after_resize() {
        let mut window = Window::new(vec2(476., 500.), 1., 1.);
        let mut logos = Logos::default();
        let mut updates = Control::default();
        let lang = Language::English;
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            for width in [476., 180., 320.] {
                window.resize(vec2(width, 500.), 1., 1.);
                let widgets = window.frame(vec![], |ui| {
                    show(ui, lang, &mut logos, &BTreeMap::new(), true, &mut updates);
                });
                let tile = find(&widgets, "+").rect;
                assert!(window.screen().contains_rect(tile));
                if width == 476. {
                    assert_eq!(tile.size(), vec2(72., 58.));
                }
                assert_eq!(tile.size(), find(&widgets, "Codex").rect.size());
            }
        }
    }

    #[test]
    fn missing_cli_checks_on_click_without_opening_a_project_or_starting_a_session() {
        use super::super::super::cli_updates::CliAction;
        let window = Window::new(vec2(380., 500.), 1., 1.);
        let mut logos = Logos::default();
        let mut updates = Control::default();
        let states = BTreeMap::from([(Agent::Kimi, Err(Unavailable::Missing))]);
        let mut draw = |updates: &mut Control, events| {
            window.frame(events, |ui| {
                assert_eq!(show(ui, Language::English, &mut logos, &states, false, updates), None);
            })
        };
        let pos = find(&draw(&mut updates, vec![]), "Kimi").rect.center();
        for down in [true, false] {
            draw(&mut updates, pointer(pos, Some(down)));
        }
        assert!(matches!(updates.action.take(), Some(CliAction::Check(Agent::Kimi))));
        updates.reports.insert(
            Agent::Kimi,
            app_agents_cli::updates::Report::failed(app_agents_cli::updates::Error::Runtime),
        );
        let widgets = draw(&mut updates, vec![]);
        find(&widgets, Language::English.text(Text::DocsAndTutorials));
        draw(&mut updates, press(Key::Escape));
        draw(&mut updates, vec![]);
        assert!(!egui::Popup::is_any_open(window.context()));
        assert!(updates.action.is_none());
    }

    #[test]
    fn launcher_describes_each_state_and_only_returns_explicit_actions() {
        let lang = Language::English;
        let window = Window::new(vec2(380., 500.), 1., 1.);
        let mut updates = Control::default();
        let mut logos = Logos::default();
        let states = BTreeMap::from([
            (Agent::Codex, Ok(())),
            (Agent::ClaudeCode, Err(Unavailable::Missing)),
            (Agent::Grok, Err(Unavailable::Unverified)),
            (Agent::Kimi, Err(Unavailable::InspectionFailed)),
        ]);
        let mut draw = |events, project| {
            let mut action = None;
            let widgets = window.frame(events, |ui| {
                action = show(ui, lang, &mut logos, &states, project, &mut updates).or(action.take());
            });
            (widgets, action)
        };
        let (widgets, action) = draw(vec![], true);
        assert!(action.is_none());
        for (agent, name, _) in app_settings::AGENTS {
            if matches!(name, "DeepSeek" | "Kilo Code" | "Cursor") {
                assert!(!widgets.iter().any(|w| w.text == name));
                continue;
            }
            let widget = find(&widgets, name);
            assert!(window.screen().contains_rect(widget.rect));
            let hint = lang.text_with(description(states.get(&agent)), &[("name", name)]);
            assert_eq!(widget.description.as_deref(), Some(hint.as_str()));
        }
        for (name, project, expected) in [
            ("Grok", true, None),
            ("Codex", false, Some(AgentAction::Folder)),
            ("Codex", true, Some(AgentAction::Known(Agent::Codex))),
        ] {
            let pos = find(&widgets, name).rect.center();
            draw(pointer(pos, Some(true)), project);
            assert_eq!(draw(pointer(pos, Some(false)), project).1, expected);
            if name == "Grok" {
                draw(vec![], project);
                assert!(egui::Popup::is_any_open(window.context()));
                draw(press(Key::Escape), project);
                draw(vec![], project);
            }
        }
        let tile = find(&widgets, "+").rect;
        let qwen = find(&widgets, "Qwen").rect;
        assert_eq!(qwen.left(), find(&widgets, "Codex").rect.left());
        assert_eq!(qwen.top(), tile.top());
        let kimi = find(&widgets, "Kimi").rect;
        assert_eq!(tile.size(), kimi.size());
        assert_eq!(tile.top(), kimi.top());
        assert!(tile.left() > kimi.right());
        let pos = tile.center();
        for down in [true, false] {
            assert!(draw(pointer(pos, Some(down)), true).1.is_none());
        }
        let (widgets, _) = draw(vec![], true);
        assert!(
            !widgets
                .iter()
                .any(|w| w.text == lang.text(Text::AgentProgram) || w.text == lang.text(Text::AgentCustom))
        );
    }
}
