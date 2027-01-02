use super::{AgentAction, Code};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use eframe::egui::{self, Key, PointerButton, Ui, vec2};

pub(super) fn show(ui: &mut Ui, lang: Language, view: &mut Code) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let active = view
            .sessions
            .tabs
            .iter()
            .find(|t| Some(t.update.id) == view.sessions.selected);
        if let Some(tab) = active {
            if let Some(AgentAction::Known(agent)) = view.sources.get(&tab.update.id) {
                let (_, rect) = ui.allocate_space(vec2(22., 22.));
                view.logos.paint(ui, *agent, rect, true);
            } else {
                ui.monospace(">_");
            }
        }
        let title = active.map_or(lang.text(Text::AgentSessions), |t| &t.name);
        let updates = view.updates.width(ui, lang);
        let gap = if updates > 0. { ui.spacing().item_spacing.x } else { 0. };
        let width = (ui.available_width() - updates - gap - if active.is_some() { 30. } else { 0. }).max(32.);
        let selector = ui.add_sized(vec2(width, 26.), egui::Button::new(title).truncate().right_text("▾"));
        selector.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, selector.enabled(), title));
        selector
            .ctx
            .accesskit_node_builder(selector.id, |n| n.set_description(lang.text(Text::AgentSessions)));
        let pointer = selector.clicked_by(PointerButton::Primary);
        if selector.clicked() {
            view.focus_menu = !pointer;
        }
        let mut escape = false;
        let mut select = None;
        let mut close = None;
        egui::Popup::menu(&selector).width(224.).show(|ui| {
            ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
            ui.set_width(224.);
            escape = ui.input(|i| i.key_pressed(Key::Escape));
            egui::ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                let mut first = true;
                for tab in view.sessions.tabs.iter().filter(|t| !t.closing) {
                    let id = tab.update.id;
                    ui.push_id(id, |ui| {
                        ui.horizontal(|ui| {
                            let selected = Some(id) == view.sessions.selected;
                            let item = ui
                                .add_sized(
                                    vec2(ui.available_width() - 34., 24.),
                                    egui::Button::new(&tab.name).selected(selected).truncate(),
                                )
                                .on_hover_text(&tab.name);
                            if view.focus_menu && !ui.is_sizing_pass() && (selected || (first && active.is_none())) {
                                view.focus_menu = false;
                                item.request_focus();
                            }
                            if item.clicked() {
                                select = Some(id);
                                ui.close();
                            }
                            let label = lang.text_with(Text::AgentClose, &[("name", &tab.name)]);
                            let remove = ui
                                .add(egui::Button::new("×").frame(false).min_size(vec2(22., 22.)))
                                .on_hover_text(&label);
                            remove.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, remove.enabled(), &label)
                            });
                            if remove.clicked() {
                                if remove.clicked_by(PointerButton::Primary) {
                                    remove.surrender_focus();
                                }
                                close = Some(id);
                                ui.close();
                            }
                        });
                    });
                    first = false;
                }
            });
        });
        if pointer || ui.input(|i| i.pointer.any_click()) && (select.is_some() || close.is_some()) {
            selector.surrender_focus();
        } else if escape || close.is_some() {
            selector.request_focus();
        }
        if let Some(id) = close {
            view.close_request = Some(id);
        }
        if let Some(id) = select {
            view.sessions.select(id);
            view.sessions.error = None;
            view.retry = None;
        }
        view.updates.show(ui, lang, &mut view.logos);
        if view.sessions.selected.is_some() {
            let label = lang.text(Text::AgentNew);
            let add = ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("+")
                            .size(19.)
                            .color(Palette::of(ui.ctx()).foreground),
                    )
                    .frame(false)
                    .min_size(vec2(24., 24.)),
                )
                .on_hover_text(label);
            add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, add.enabled(), label));
            if add.clicked() {
                if add.clicked_by(PointerButton::Primary) {
                    add.surrender_focus();
                }
                view.sessions.selected = None;
                ui.ctx().request_repaint();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_preferences::Agent;
    use app_terminal::{Program, Sessions, State, Target, Update};
    use app_window::test_support::pointer;

    #[test]
    fn reopen_select_and_close_by_identity() {
        let root = tempfile::tempdir().unwrap();
        let mut options = std::fs::File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x02000000);
        }
        let mut sessions = Sessions::new(&app_tasks::Executor::default(), || {});
        sessions.bind_project(
            root.path(),
            std::sync::Arc::new(options.read(true).open(root.path()).unwrap()),
        );
        let mut view = Code::default();
        let [first, second, last] = [Agent::Codex, Agent::Codex, Agent::ClaudeCode].map(|agent| {
            let id = sessions
                .open(Target::Agent, Program::new("./missing"), Default::default())
                .unwrap();
            view.add(
                Update {
                    id,
                    target: Target::Agent,
                    state: State::Starting,
                    screen: None,
                },
                AgentAction::Known(agent),
            );
            id
        });
        assert!(view.busy(Agent::Codex));
        assert!(!view.busy(Agent::Qwen));
        let window = Window::new(vec2(310., 480.), 1., 1.);
        let draw = |view: &mut Code, events| {
            window.frame(events, |ui| {
                view.show(
                    ui,
                    Language::English,
                    Some("project".as_ref()),
                    true,
                    Default::default(),
                )
            })
        };
        let click = |view: &mut Code, label: &str| {
            draw(view, vec![]);
            let pos = find(&draw(view, vec![]), label).rect.center();
            for down in [true, false] {
                draw(view, pointer(pos, Some(down)));
            }
        };
        assert_eq!(view.sessions.selected, Some(last));
        click(&mut view, "Choose an agent");
        assert!(view.sessions.selected.is_none());
        assert_eq!(view.sessions.tabs.len(), 3);
        click(&mut view, "Agent sessions");
        click(&mut view, "Codex 2");
        assert_eq!(view.sessions.selected, Some(second));
        click(&mut view, "Codex 2");
        click(&mut view, "Close Codex");
        assert_eq!(view.close_request.take(), Some(first));
        assert!(window.context().memory(|m| m.focused().is_none()));
        view.close(first);
        assert_eq!(view.sessions.selected, Some(second));
        for _ in 0..2 {
            draw(&mut view, press(Key::Tab));
            draw(&mut view, vec![]);
            let trigger = window.context().memory(|m| m.focused()).unwrap();
            draw(&mut view, press(Key::Enter));
            draw(&mut view, vec![]);
            assert!(egui::Popup::is_any_open(window.context()));
            assert_ne!(window.context().memory(|m| m.focused()), Some(trigger));
            draw(&mut view, press(Key::Escape));
            draw(&mut view, vec![]);
            assert!(!egui::Popup::is_any_open(window.context()));
            assert_eq!(window.context().memory(|m| m.focused()), Some(trigger));
            window.context().memory_mut(|m| m.surrender_focus(trigger));
        }
        view.close(second);
        assert_eq!(view.sessions.selected, Some(last));
        view.close(last);
        assert!(view.sessions.selected.is_none());
        find(&draw(&mut view, vec![]), "Codex");
        assert!(view.action.is_none());
    }
}
