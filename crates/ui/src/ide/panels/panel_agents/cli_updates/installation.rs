use super::{AgentAction, CliAction, Control, clicked, message};
use app_agents_cli::{Unavailable, updates::documentation};
use app_design::{
    components::confirmation,
    theme::{self, Palette},
};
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
        let popup = egui::Popup::from_toggle_button_response(trigger).id(trigger.id.with(agent));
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
        if !opened && !popup.is_open() {
            return;
        }
        let width = 300_f32.min(ctx.content_rect().width() - 56.);
        let shown = popup
            .frame(confirmation::frame(ctx))
            .gap(5.)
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
                ui.add_space(20.);
                let cancel = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().button_padding.x = theme::BUTTON_PADDING;
                        ui.add(
                            egui::Button::new(lang.text(Text::Cancel))
                                .min_size(egui::vec2(0., theme::BUTTON_HEIGHT))
                                .corner_radius(theme::BUTTON_RADIUS),
                        )
                    })
                    .inner;
                self.focus_action(ui, &cancel);
                if clicked(&cancel) {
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
            let palette = Palette::of(ui.ctx());
            let question = lang.text_with(Text::CliInstallPrompt, &[("name", name)]);
            let details = lang.text_with(Text::CliInstallDetails, &[("source", &request.source())]);
            ui.label(egui::RichText::new(question).heading().color(palette.foreground));
            ui.add_space(3.);
            ui.label(egui::RichText::new(details).color(palette.muted));
            if let Some((_, error)) = retry {
                ui.colored_label(palette.danger, lang.text(message(*error)));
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
        let key = if request.is_some() && retry.is_none() {
            Text::CliInstall
        } else {
            Text::TryAgain
        };
        let [cancel, accept] = confirmation::accent_actions(ui, lang.text(Text::Cancel), lang.text(key));
        self.focus_action(ui, &accept);
        confirmation::focus_ring(ui, &cancel);
        if clicked(&accept) {
            self.action = Some(request.map_or(CliAction::Inspect(agent), CliAction::Install));
            return true;
        }
        clicked(&cancel)
    }

    fn focus_action(&mut self, ui: &Ui, response: &egui::Response) {
        if self.focus_first && !ui.is_sizing_pass() {
            self.focus_first = false;
            response.request_focus();
        }
        confirmation::focus_ring(ui, response);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_agents_cli::updates::Error;
    use app_window::test_support::pointer;

    #[test]
    fn install_uses_the_selected_accent_and_cancel_has_a_neutral_background() {
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut c = Control::default();
        let mut time = 0.;
        let mut draw = |c: &mut Control, events| {
            // Sample the button fills after the popup has faded in.
            time += 0.5;
            window.run_at(time, events, |ui| {
                let trigger = ui.button("Codex");
                c.installation(&trigger, Language::Spanish, Agent::Codex, Unavailable::Missing);
            })
        };
        let pos = find(&draw(&mut c, vec![]).widgets, "Codex").rect.center();
        for down in [true, false] {
            draw(&mut c, pointer(pos, Some(down)));
        }
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            for accent in theme::Accent::ALL {
                accent.apply(window.context());
                let out = draw(&mut c, vec![]);
                find(&out.widgets, "¿Deseas instalar Codex?");
                let fill = |label| {
                    let button = find(&out.widgets, label).rect;
                    out.shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(r) if r.rect == button && r.fill != egui::Color32::TRANSPARENT => {
                                Some(r.fill)
                            }
                            _ => None,
                        })
                        .unwrap()
                };
                assert_eq!(fill("Instalar"), accent.color(theme));
                assert_ne!(fill("Cancelar"), accent.color(theme));
            }
        }
    }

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
            let title = lang.text_with(Text::CliInstallPrompt, &[("name", AgentAction::Known(agent).name())]);
            let details = lang.text_with(Text::CliInstallDetails, &[("source", &request.source())]);
            let install = find(&widgets, lang.text(Text::CliInstall)).rect;
            let cancel = find(&widgets, lang.text(Text::Cancel)).rect;
            let heading = find(&widgets, &title).rect;
            let subtitle = find(&widgets, &details).rect;
            for rect in [heading, subtitle, install, cancel] {
                assert!(window.screen().contains_rect(rect));
            }
            assert!(heading.bottom() < subtitle.top() && subtitle.bottom() + 16. <= install.top());
            assert!(cancel.left() > heading.left() && cancel.right() < install.left());
            assert!((install.right() - heading.left() - 300.).abs() < 2.);
            assert_eq!(install.top(), cancel.top());
            assert!(install.height() >= theme::BUTTON_HEIGHT && cancel.height() >= theme::BUTTON_HEIGHT);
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
