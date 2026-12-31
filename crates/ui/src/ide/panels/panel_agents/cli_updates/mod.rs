mod notice;
use super::code::{AgentAction, Logos};
use app_agents_cli::updates::{Error, Offer, Report};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Agent;
use eframe::egui::{self, Key, PointerButton, Ui};
use std::collections::BTreeMap;

pub(crate) enum CliAction {
    Check(Agent),
    Apply(Box<Offer>),
    Cancel,
}

#[derive(Default)]
pub(crate) struct Control {
    pub scanning: bool,
    pub shown: Vec<(Agent, app_agents_cli::updates::Version)>,
    notice: Option<notice::Card>,
    pub reports: BTreeMap<Agent, Report>,
    pub action: Option<CliAction>,
    pub progress: Option<(Agent, Text)>,
    confirm: Option<Offer>,
    focus_first: bool,
    popup: Option<egui::Id>,
    installation: Option<Agent>,
}

fn message(e: Error) -> Text {
    match e {
        Error::Unsupported => Text::CliUnsupported,
        Error::External => Text::CliExternal,
        Error::Runtime => Text::CliRuntime,
        Error::Storage => Text::CliPermission,
        Error::Network => Text::CliNetwork,
        Error::Cancelled => Text::CliCancelled,
        Error::Install => Text::CliInstallFailed,
        Error::Invalid | Error::Changed => Text::CliFailed,
    }
}

fn clicked(r: &egui::Response) -> bool {
    if r.clicked_by(PointerButton::Primary) {
        r.surrender_focus();
    }
    r.clicked()
}

impl Control {
    fn count(&self) -> usize {
        self.reports.values().filter(|r| r.update()).count()
    }

    pub(super) fn width(&self, ui: &Ui, lang: Language) -> f32 {
        if self.count() == 0 {
            return 0.;
        }
        let font = egui::FontId::proportional(13.);
        let text = ui
            .painter()
            .layout_no_wrap(lang.text(Text::Update).into(), font, Palette::of(ui.ctx()).muted);
        text.size().x.ceil() + 44.
    }

    pub(super) fn overlay(&mut self, ui: &mut Ui, bounds: egui::Rect, lang: Language, logos: &mut Logos) {
        let size = egui::vec2(self.width(ui, lang), 26.);
        let rect = egui::Align2::RIGHT_TOP.anchor_size(bounds.right_top() + egui::vec2(-8., 14.), size);
        let mut overlay = ui.new_child(egui::UiBuilder::new().id_salt("updates_overlay").max_rect(rect));
        self.show(&mut overlay, lang, logos);
    }

    pub(super) fn show(&mut self, ui: &mut Ui, lang: Language, logos: &mut Logos) {
        let count = self.count();
        if count == 0 {
            if let Some(id) = self.popup.take() {
                egui::Popup::close_id(ui.ctx(), id);
                self.confirm = None;
            }
            return;
        }
        let label = lang.text_with(Text::CliCount, &[("count", &count.to_string())]);
        let size = egui::vec2(self.width(ui, lang), 26.);
        let (rect, trigger) = ui.allocate_exact_size(size, egui::Sense::click());
        let trigger = trigger
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(&label);
        let palette = Palette::of(ui.ctx());
        let active = trigger.hovered() || trigger.has_focus();
        let ink = if active { palette.foreground } else { palette.muted };
        let border = if trigger.has_focus() {
            Accent::of(ui.ctx())
        } else if active {
            palette.muted
        } else {
            palette.muted.gamma_multiply(0.36)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 6., palette.background);
        if trigger.is_pointer_button_down_on() {
            painter.rect_filled(rect, 6., palette.control_pressed);
        } else if active {
            painter.rect_filled(rect, 6., palette.control_hover);
        }
        painter.rect_stroke(rect, 6., (1., border), egui::StrokeKind::Inside);
        let center = rect.left_center() + egui::vec2(18., 0.);
        painter.circle_stroke(center, 8.5, (1., ink));
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            count.to_string(),
            egui::FontId::proportional(if count < 10 { 12. } else { 10. }),
            ink,
        );
        painter.text(
            center + egui::vec2(15., 0.),
            egui::Align2::LEFT_CENTER,
            lang.text(Text::Update),
            egui::FontId::proportional(13.),
            ink,
        );
        trigger.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, trigger.enabled(), &label));
        if clicked(&trigger) {
            self.focus_first = !trigger.clicked_by(PointerButton::Primary);
            self.notice = None;
            self.confirm = None;
        }
        let width = 324_f32.min(ui.ctx().content_rect().width() - 32.);
        let id = ui.make_persistent_id("cli_updates");
        let popup = egui::Popup::menu(&trigger)
            .id(id)
            .width(width)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
                ui.set_width(width);
                ui.strong(&label);
                ui.separator();
                let height = 360_f32.min(ui.ctx().content_rect().height() * 0.62);
                // A confirmation can be taller than the popup measured on the previous frame.
                egui::ScrollArea::vertical()
                    .min_scrolled_height(height)
                    .max_height(height)
                    .show(ui, |ui| {
                        let mut first = true;
                        for (agent, name, _) in app_settings::AGENTS {
                            if !self.reports.get(&agent).is_some_and(Report::update) {
                                continue;
                            }
                            if !ui.is_sizing_pass() && !self.reports[&agent].announced {
                                let version = self.reports[&agent].latest.clone().unwrap();
                                self.acknowledge(agent, &version);
                            }
                            if !first {
                                ui.separator();
                            }
                            first = false;
                            ui.push_id(agent, |ui| {
                                ui.horizontal(|ui| {
                                    let (_, rect) = ui.allocate_space(egui::vec2(20., 20.));
                                    logos.paint(ui, agent, rect, true);
                                    ui.strong(name);
                                });
                                self.row(ui, lang, agent);
                            });
                        }
                    });
            });
        if popup.is_none() {
            if self.popup.take().is_some() {
                self.confirm = None;
            }
        } else {
            self.popup = Some(id);
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                trigger.request_focus();
                self.confirm = None;
            } else if ui.input(|i| i.pointer.any_click()) {
                trigger.surrender_focus();
            }
        }
    }

    pub(super) fn installation(&mut self, trigger: &egui::Response, lang: Language, agent: Agent) {
        let ctx = &trigger.ctx;
        let popup = egui::Popup::menu(trigger);
        let supported = app_agents_cli::updates::supported(agent);
        let opening = clicked(trigger) && !popup.is_open();
        if opening {
            self.notice = None;
            self.focus_first = !trigger.clicked_by(PointerButton::Primary);
            self.confirm = None;
            if supported && self.progress.is_none() {
                self.action = Some(CliAction::Check(agent));
            }
        }
        let width = 300_f32.min(ctx.content_rect().width() - 32.);
        let shown = popup
            .width(width)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
                ui.set_width(width);
                ui.strong(AgentAction::Known(agent).name());
                ui.separator();
                if !supported {
                    ui.label(lang.text_with(Text::AgentUnknown, &[("name", AgentAction::Known(agent).name())]));
                    let guide = ui.hyperlink_to(
                        lang.text(Text::DocsAndTutorials),
                        app_agents_cli::updates::documentation(agent),
                    );
                    if self.focus_first && !ui.is_sizing_pass() {
                        self.focus_first = false;
                        guide.request_focus();
                    }
                } else if let Some((other, _)) = self.progress
                    && other != agent
                {
                    ui.label(lang.text_with(Text::CliBusy, &[("name", AgentAction::Known(other).name())]));
                } else if opening && self.progress.is_none() {
                    ui.label(lang.text(Text::CliChecking));
                } else if self.progress.is_none() && !self.reports.contains_key(&agent) {
                    if Self::action_button(&mut self.focus_first, ui, lang.text(Text::TryAgain)) {
                        self.action = Some(CliAction::Check(agent));
                    }
                } else {
                    self.row(ui, lang, agent);
                }
            });
        if shown.is_some() {
            self.installation = Some(agent);
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                trigger.request_focus();
                self.confirm = None;
            } else if ctx.input(|i| i.pointer.any_click()) {
                trigger.surrender_focus();
            }
        } else if self.installation == Some(agent) {
            self.installation = None;
            self.confirm = None;
        }
    }

    fn row(&mut self, ui: &mut Ui, lang: Language, agent: Agent) {
        let report = self.reports.get(&agent);
        let updating = report.is_some_and(Report::update);
        if updating {
            ui.small(self.transition(agent));
        } else if let Some(v) = report.and_then(|r| r.latest.as_ref()) {
            ui.small(lang.text_with(Text::CliLatest, &[("version", &v.to_string())]));
        }
        if let Some((id, key)) = self.progress
            && id == agent
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(lang.text(key));
                if clicked(&ui.button(lang.text(Text::Cancel))) {
                    self.action = Some(CliAction::Cancel);
                }
            });
            return;
        }
        if let Some(r) = report
            && let Some(error) = r.error
        {
            ui.colored_label(Palette::of(ui.ctx()).muted, lang.text(message(error)));
            if let Some(age) = r.checked.and_then(|time| time.elapsed().ok()) {
                ui.small(lang.text_with(Text::CliAge, &[("minutes", &(age.as_secs() / 60).to_string())]));
            }
            if matches!(
                error,
                Error::External | Error::Unsupported | Error::Runtime | Error::Install
            ) {
                ui.hyperlink_to(
                    lang.text(Text::DocsAndTutorials),
                    app_agents_cli::updates::documentation(agent),
                );
            }
            if self.progress.is_none() && Self::action_button(&mut self.focus_first, ui, lang.text(Text::TryAgain)) {
                self.confirm = None;
                self.action = Some(CliAction::Check(agent));
            }
            return;
        }
        let Some(offer) = report
            .and_then(|r| r.offer.as_ref())
            .filter(|_| self.progress.is_none())
        else {
            return;
        };
        let key = if updating { Text::Update } else { Text::CliInstall };
        if self.confirm.as_ref() == Some(offer) {
            let question = if let Some(command) = offer.native_command() {
                lang.text_with(
                    Text::CliNativeConfirm,
                    &[("command", &command), ("name", AgentAction::Known(agent).name())],
                )
            } else {
                let package = format!("{}@{}", offer.package(), offer.version());
                lang.text_with(Text::CliConfirm, &[("package", &package)])
            };
            ui.label(question);
            ui.horizontal_wrapped(|ui| {
                if Self::action_button(&mut self.focus_first, ui, lang.text(Text::CliAccept)) {
                    self.action = Some(CliAction::Apply(Box::new(offer.clone())));
                    self.confirm = None;
                }
                if clicked(&ui.button(lang.text(Text::Cancel))) {
                    self.confirm = None;
                }
            });
        } else if Self::action_button(&mut self.focus_first, ui, lang.text(key)) {
            self.confirm = Some(offer.clone());
        }
    }

    fn action_button(focus_first: &mut bool, ui: &mut Ui, label: &str) -> bool {
        let r = ui.add(egui::Button::new(egui::RichText::new(label).color(Accent::of(ui.ctx()))).corner_radius(5.));
        if *focus_first && !ui.is_sizing_pass() {
            *focus_first = false;
            r.request_focus();
        }
        clicked(&r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    #[test]
    fn missing_agent_requires_a_separate_install_confirmation() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let draw = |control: &mut Control, events| {
            window.frame(events, |ui| {
                let trigger = ui.button("Codex");
                control.installation(&trigger, Language::English, Agent::Codex);
            })
        };
        let click = |control: &mut Control, label: &str| {
            draw(control, vec![]);
            let pos = find(&draw(control, vec![]), label).rect.center();
            for down in [true, false] {
                draw(control, pointer(pos, Some(down)));
            }
        };
        let mut c = Control::default();
        click(&mut c, "Codex");
        assert!(matches!(c.action.take(), Some(CliAction::Check(Agent::Codex))));
        let mut offer = app_agents_cli::updates::simulated_update();
        offer.current = None;
        c.reports.insert(Agent::Codex, offer);
        assert_eq!(c.count(), 0);
        click(&mut c, "Install");
        assert!(c.action.is_none());
        click(&mut c, "Confirm");
        assert!(matches!(c.action, Some(CliAction::Apply(ref o)) if o.agent() == Agent::Codex));
    }

    #[test]
    fn update_requires_individual_confirmation_and_dismissal_forgets_it() {
        let mut control = Control::default();
        control
            .reports
            .insert(Agent::Codex, app_agents_cli::updates::simulated_update());
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let draw = |control: &mut Control, events| {
            window.frame(events, |ui| control.show(ui, Language::English, &mut Logos::default()))
        };
        let click = |control: &mut Control, label: &str| {
            draw(control, vec![]);
            let pos = find(&draw(control, vec![]), label).rect.center();
            for down in [true, false] {
                draw(control, pointer(pos, Some(down)));
            }
        };
        for _ in 0..2 {
            click(&mut control, "CLI updates · 1");
            click(&mut control, "Update");
            assert!(control.action.is_none());
            assert!(control.confirm.is_some());
            draw(&mut control, press(Key::Escape));
            draw(&mut control, vec![]);
            assert!(control.confirm.is_none());
        }
        click(&mut control, "CLI updates · 1");
        click(&mut control, "Update");
        click(&mut control, "Confirm");
        assert!(matches!(control.action,Some(CliAction::Apply(ref offer)) if offer.agent()==Agent::Codex));
    }

    #[test]
    fn count_progress_and_focus_survive_repeated_popups() {
        let mut control = Control::default();
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        for (lang, theme, size, scale) in [
            (Language::English, egui::Theme::Light, crate::INITIAL_SIZE, 1.),
            (Language::Spanish, egui::Theme::Dark, crate::MIN_SIZE, 1.5),
            (Language::SimplifiedChinese, egui::Theme::Light, crate::MIN_SIZE, 1.),
        ] {
            window.resize(size * scale, scale, 1.);
            window.set_theme(theme);
            let draw = |c: &mut Control, events| window.frame(events, |ui| c.show(ui, lang, &mut Logos::default()));
            control.reports.clear();
            control.progress = None;
            let widgets = draw(&mut control, vec![]);
            assert!(widgets.iter().all(|w| !w.text.contains("CLI")));
            assert_eq!(control.count(), 0);
            control.reports.insert(Agent::Grok, Report::failed(Error::Network));
            for agent in [Agent::Codex, Agent::Qwen] {
                let mut r = Report::failed(Error::Network);
                r.current = Some("1.0.0".parse().unwrap());
                r.latest = Some("2.0.0".parse().unwrap());
                control.reports.insert(agent, r);
            }
            control.progress = Some((Agent::Codex, Text::CliDownloading));
            let title = lang.text_with(Text::CliCount, &[("count", "2")]);
            for _ in 0..2 {
                let pos = find(&draw(&mut control, vec![]), &title).rect.center();
                for down in [true, false] {
                    draw(&mut control, pointer(pos, Some(down)));
                }
                let widgets = draw(&mut control, vec![]);
                find(&widgets, lang.text(Text::CliDownloading));
                assert!(widgets.iter().all(|w| w.text != "Grok"));
                for down in [true, false] {
                    draw(
                        &mut control,
                        pointer(window.screen().right_bottom() - egui::vec2(5., 5.), Some(down)),
                    );
                }
                draw(&mut control, vec![]);
                assert!(!egui::Popup::is_any_open(window.context()));
                assert!(window.context().memory(|m| m.focused().is_none()));
                assert!(control.action.is_none());
            }
            control.progress = None;
            draw(&mut control, press(Key::Tab));
            draw(&mut control, vec![]);
            let id = window.context().memory(|m| m.focused()).unwrap();
            draw(&mut control, press(Key::Enter));
            draw(&mut control, vec![]);
            assert!(egui::Popup::is_any_open(window.context()));
            assert_ne!(window.context().memory(|m| m.focused()), Some(id));
            draw(&mut control, press(Key::Escape));
            draw(&mut control, vec![]);
            assert_eq!(window.context().memory(|m| m.focused()), Some(id));
            window.context().memory_mut(|m| m.surrender_focus(id));
        }
    }
}
