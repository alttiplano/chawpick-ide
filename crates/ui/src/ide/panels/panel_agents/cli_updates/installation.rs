use super::{AgentAction, CliAction, Control, clicked, message};
use app_agents_cli::{Unavailable, updates::documentation};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_preferences::Agent;
use eframe::egui::{self, Key, PointerButton, Ui};

impl Control {
    pub(in crate::ide::panels::panel_agents) fn installation(
        &mut self,
        trigger: &egui::Response,
        lang: Language,
        agent: Agent,
        reason: Unavailable,
    ) {
        let ctx = &trigger.ctx;
        let popup = egui::Popup::menu(trigger).id(trigger.id.with(agent));
        let opened = clicked(trigger) && !popup.is_open();
        let failed = self.show_failure == Some(agent)
            && !egui::Popup::is_any_open(ctx)
            && trigger.enabled()
            && trigger.interact_rect.is_positive()
            && ctx.memory(|m| m.top_modal_layer().is_none());
        if opened || failed {
            self.notice = None;
            self.confirm = None;
            self.keyboard_prompt = opened && !trigger.clicked_by(PointerButton::Primary);
            self.focus_first = self.keyboard_prompt;
            self.prompt = self
                .failures
                .get(&agent)
                .map(|(request, _)| *request)
                .or_else(|| self.options.request(agent));
            if failed && !opened {
                egui::Popup::open_id(ctx, popup.get_id());
            }
        }
        if self.show_failure == Some(agent) {
            self.show_failure = None;
        }
        let width = 300_f32.min(ctx.content_rect().width() - 32.);
        let shown = popup
            .width(width)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(width);
                ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
                if self.installation_content(ui, lang, agent, reason) {
                    if !ctx.input(|i| i.pointer.any_click()) {
                        trigger.request_focus();
                    }
                    ui.close();
                }
            });
        if shown.is_some() {
            if ctx.input(|i| i.pointer.any_click()) {
                self.keyboard_prompt = false;
                trigger.surrender_focus();
            } else if self.keyboard_prompt && ctx.input(|i| i.key_pressed(Key::Escape)) {
                trigger.request_focus();
            }
        }
    }

    fn installation_content(&mut self, ui: &mut Ui, lang: Language, agent: Agent, reason: Unavailable) -> bool {
        if let Some((other, key)) = self.progress {
            if other == agent {
                ui.label(lang.text(key));
                if Self::action_button(&mut self.focus_first, ui, lang.text(Text::Cancel)) {
                    self.action = Some(CliAction::Cancel);
                    return true;
                }
            } else {
                ui.label(lang.text_with(Text::CliBusy, &[("name", AgentAction::Known(other).name())]));
            }
            return false;
        }

        let known = AgentAction::Known(agent);
        let name = known.name();
        let request = self
            .prompt
            .filter(|r| r.agent() == agent && reason == Unavailable::Missing);
        let retry = self.failures.get(&agent);
        if let Some(request) = request {
            ui.label(lang.text_with(Text::CliInstallPrompt, &[("name", name), ("source", &request.source())]));
            if let Some((_, error)) = retry {
                ui.colored_label(Palette::of(ui.ctx()).danger, lang.text(message(*error)));
            }
        } else {
            let key = match reason {
                Unavailable::Missing => Text::CliManualInstall,
                Unavailable::Unverified => Text::AgentUnknown,
                Unavailable::InspectionFailed => Text::AgentCheckFailed,
            };
            ui.label(lang.text_with(key, &[("name", name)]));
        }
        if request.is_none() || retry.is_some() {
            ui.hyperlink_to(lang.text(Text::DocsAndTutorials), documentation(agent));
        }
        ui.horizontal_wrapped(|ui| {
            let key = if request.is_some() && retry.is_none() {
                Text::CliInstall
            } else {
                Text::TryAgain
            };
            let accept = Self::action_button(&mut self.focus_first, ui, lang.text(key));
            let cancel = clicked(&ui.button(lang.text(Text::Cancel)));
            if accept {
                self.action = Some(request.map_or(CliAction::Inspect(agent), CliAction::Install));
            }
            accept || cancel
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_agents_cli::updates::Error;
    use app_window::test_support::pointer;

    #[test]
    fn only_missing_can_authorize_installation_and_retry_keeps_the_source() {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let agent = Agent::GitHubCopilot;
        for (lang, scale, theme) in [
            (Language::English, 1., egui::Theme::Light),
            (Language::Spanish, 1.5, egui::Theme::Dark),
            (Language::SimplifiedChinese, 1., egui::Theme::Light),
        ] {
            window.resize(crate::MIN_SIZE * scale, scale, 1.);
            window.set_theme(theme);
            let mut c = Control::default();
            let request = c.options.request(agent).unwrap();
            let draw = |c: &mut Control, reason, events| {
                window.frame(events, |ui| {
                    let trigger = ui.button("trigger");
                    c.installation(&trigger, lang, agent, reason);
                })
            };
            let click = |c: &mut Control, reason, text: &str| {
                draw(c, reason, vec![]);
                let pos = find(&draw(c, reason, vec![]), text).rect.center();
                for down in [true, false] {
                    draw(c, reason, pointer(pos, Some(down)));
                }
            };
            for reason in [Unavailable::InspectionFailed, Unavailable::Unverified] {
                click(&mut c, reason, "trigger");
                let widgets = draw(&mut c, reason, vec![]);
                assert!(widgets.iter().all(|w| w.text != lang.text(Text::CliInstall)));
                click(&mut c, reason, lang.text(Text::TryAgain));
                assert!(matches!(c.action.take(), Some(CliAction::Inspect(a)) if a == agent));
            }
            let missing = Unavailable::Missing;
            click(&mut c, missing, "trigger");
            let widgets = draw(&mut c, missing, vec![]);
            let text = lang.text_with(
                Text::CliInstallPrompt,
                &[
                    ("name", AgentAction::Known(agent).name()),
                    ("source", &request.source()),
                ],
            );
            for label in [&text, lang.text(Text::CliInstall), lang.text(Text::Cancel)] {
                assert!(window.screen().contains_rect(find(&widgets, label).rect));
            }
            for down in [true, false] {
                draw(
                    &mut c,
                    missing,
                    pointer(window.screen().right_bottom() - egui::vec2(3., 3.), Some(down)),
                );
            }
            draw(&mut c, missing, vec![]);
            assert!(c.action.is_none() && !egui::Popup::is_any_open(window.context()));
            assert!(window.context().memory(|m| m.focused().is_none()));
            click(&mut c, missing, "trigger");
            draw(&mut c, missing, press(Key::Escape));
            draw(&mut c, missing, vec![]);
            assert!(window.context().memory(|m| m.focused().is_none()));
            c.failures.insert(agent, (request, Error::Network));
            c.show_failure = Some(agent);
            draw(&mut c, missing, vec![]);
            let widgets = draw(&mut c, missing, vec![]);
            find(&widgets, lang.text(Text::CliNetwork));
            find(&widgets, lang.text(Text::DocsAndTutorials));
            click(&mut c, missing, lang.text(Text::TryAgain));
            assert!(matches!(c.action.take(), Some(CliAction::Install(r)) if r == request));
        }
    }
}
