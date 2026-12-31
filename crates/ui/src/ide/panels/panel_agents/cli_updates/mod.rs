use app_agents_cli::updates::{Error, Offer, Report};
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
    pub reports: BTreeMap<Agent, Report>,
    pub action: Option<CliAction>,
    pub progress: Option<(Agent, Text)>,
    confirm: Option<Offer>,
    focus_first: bool,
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

    pub(super) fn show(&mut self, ui: &mut Ui, lang: Language) {
        let count = self.count();
        let label = if count == 0 {
            lang.text(Text::CliManage).to_owned()
        } else {
            lang.text_with(Text::CliCount, &[("count", &count.to_string())])
        };
        let trigger = ui.add(egui::Button::new(&label).truncate()).on_hover_text(&label);
        if clicked(&trigger) {
            self.focus_first = !trigger.clicked_by(PointerButton::Primary);
        }
        let width = 310_f32.min(ui.ctx().content_rect().width() - 32.);
        let popup = egui::Popup::menu(&trigger)
            .width(width)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(width);
                let height = 360_f32.min(ui.ctx().content_rect().height() * 0.62);
                egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                    for (agent, name, _) in app_settings::AGENTS {
                        ui.push_id(agent, |ui| {
                            ui.strong(name);
                            self.row(ui, lang, agent);
                            ui.separator();
                        });
                    }
                });
            });
        if popup.is_none() {
            self.confirm = None;
        } else if ui.input(|i| i.key_pressed(Key::Escape)) {
            trigger.request_focus();
            self.confirm = None;
        } else if ui.input(|i| i.pointer.any_click()) {
            trigger.surrender_focus();
        }
    }

    fn row(&mut self, ui: &mut Ui, lang: Language, agent: Agent) {
        let report = self.reports.get(&agent);
        if let Some(r) = report {
            for (key, v) in [(Text::CliCurrent, &r.current), (Text::CliLatest, &r.latest)] {
                if let Some(version) = v {
                    ui.label(lang.text_with(key, &[("version", &version.to_string())]));
                }
            }
            if let Some(age) = r.checked.and_then(|time| time.elapsed().ok()) {
                ui.small(lang.text_with(Text::CliAge, &[("minutes", &(age.as_secs() / 60).to_string())]));
            }
            if let Some(error) = r.error {
                ui.label(lang.text(message(error)));
                if matches!(error, Error::External | Error::Unsupported | Error::Runtime) {
                    ui.hyperlink_to(
                        lang.text(Text::DocsAndTutorials),
                        app_agents_cli::updates::documentation(agent),
                    );
                }
            }
        }
        if let Some((id, key)) = self.progress
            && id == agent
        {
            ui.label(lang.text(key));
            let cancel = ui.button(lang.text(Text::Cancel));
            if self.focus_first && !ui.is_sizing_pass() {
                self.focus_first = false;
                cancel.request_focus();
            }
            if clicked(&cancel) {
                self.action = Some(CliAction::Cancel);
            }
            return;
        }
        let check = if report.is_some_and(|r| r.error.is_some()) {
            Text::TryAgain
        } else {
            Text::CliCheck
        };
        let r = ui.add_enabled(self.progress.is_none(), egui::Button::new(lang.text(check)));
        if self.focus_first && r.enabled() && !ui.is_sizing_pass() {
            self.focus_first = false;
            r.request_focus();
        }
        if clicked(&r) {
            self.confirm = None;
            self.action = Some(CliAction::Check(agent));
        }
        let Some(offer) = report
            .and_then(|r| r.offer.as_ref())
            .filter(|_| self.progress.is_none())
        else {
            return;
        };
        let key = if report.is_some_and(Report::update) {
            Text::Update
        } else {
            Text::CliInstall
        };
        if self.confirm.as_ref() == Some(offer) {
            let package = format!("{}@{}", offer.package(), offer.version());
            ui.label(lang.text_with(Text::CliConfirm, &[("package", &package)]));
            ui.horizontal_wrapped(|ui| {
                if clicked(&ui.button(lang.text(Text::CliAccept))) {
                    self.action = Some(CliAction::Apply(Box::new(offer.clone())));
                    self.confirm = None;
                }
                if clicked(&ui.button(lang.text(Text::Cancel))) {
                    self.confirm = None;
                }
            });
        } else if clicked(&ui.button(lang.text(key))) {
            self.confirm = Some(offer.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    #[test]
    fn update_requires_individual_confirmation_and_dismissal_forgets_it() {
        let mut control = Control::default();
        control
            .reports
            .insert(Agent::Codex, app_agents_cli::updates::simulated_update());
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let draw = |control: &mut Control, events| window.frame(events, |ui| control.show(ui, Language::English));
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
            let draw = |c: &mut Control, events| window.frame(events, |ui| c.show(ui, lang));
            control.reports.clear();
            control.progress = None;
            let widgets = draw(&mut control, vec![]);
            find(&widgets, lang.text(Text::CliManage));
            assert_eq!(control.count(), 0);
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
