use app_account::github::{Error, Update};
use app_design::{components::confirmation, theme::Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Id, Ui};

fn heading(ui: &mut Ui, icon: &mut Option<egui::TextureHandle>, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.), egui::Sense::hover());
        crate::ide::svg::paint_icon(
            ui,
            icon,
            app_assets::icon!("layout/panels/explorer/github.svg"),
            20.,
            rect,
            Palette::of(ui.ctx()).foreground,
        );
        ui.heading(title);
    });
}

enum Step {
    Consent,
    Checking,
    Waiting(String),
    Verified(String),
    #[cfg(debug_assertions)]
    Forgotten,
    Failed(Error),
}

pub(crate) struct Dialog {
    step: Step,
    trigger: Option<Id>,
    keyboard: bool,
    focus: bool,
    start: bool,
    #[cfg(debug_assertions)]
    pub(crate) forget: bool,
    open: bool,
    copy: crate::ide::components::device_code::DeviceCode,
    icon: Option<egui::TextureHandle>,
}

impl Dialog {
    pub(super) fn new(trigger: Option<Id>) -> Self {
        Self {
            step: Step::Consent,
            trigger,
            keyboard: trigger.is_some(),
            focus: trigger.is_some(),
            start: false,
            #[cfg(debug_assertions)]
            forget: false,
            open: false,
            copy: Default::default(),
            icon: None,
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn forget(trigger: Option<Id>) -> Self {
        Self {
            forget: true,
            ..Self::new(trigger)
        }
    }

    pub(crate) fn take_start(&mut self) -> bool {
        std::mem::take(&mut self.start)
    }

    pub(crate) fn take_open(&mut self) -> bool {
        std::mem::take(&mut self.open)
    }

    pub(crate) fn update(&mut self, update: Update) {
        self.focus = self.keyboard;
        self.open = matches!(update, Update::UserCode(_));
        self.step = match update {
            #[cfg(debug_assertions)]
            Update::Forgotten => Step::Forgotten,
            Update::Setup(_) | Update::Authorized(_) => Step::Failed(Error::Malformed),
            Update::UserCode(code) => {
                self.copy = Default::default();
                Step::Waiting(code)
            }
            Update::Finished(Ok(login)) => Step::Verified(login),
            Update::Finished(Err(error)) => Step::Failed(error),
        };
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, lang: Language) -> bool {
        let modal = egui::Modal::new(Id::unique("github-connection"))
            .frame(confirmation::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(360_f32.min(ctx.content_rect().width() - 56.));
                let title = match self.step {
                    Step::Verified(_) => Text::GithubVerified,
                    Step::Waiting(_) => Text::GithubSignIn,
                    #[cfg(debug_assertions)]
                    _ if self.forget => Text::GithubForget,
                    _ => Text::GithubConnect,
                };
                heading(ui, &mut self.icon, lang.text(title));
                ui.add_space(10.);
                self.controls(ui, lang)
            });
        #[cfg(debug_assertions)]
        if self.forget && matches!(self.step, Step::Checking) {
            return false;
        }
        let close = modal.should_close() || modal.inner;
        if close
            && let Some(id) = self.trigger
            && !ctx.input(|i| i.pointer.any_click())
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        close
    }

    fn controls(&mut self, ui: &mut Ui, lang: Language) -> bool {
        let primary = match &self.step {
            #[cfg(debug_assertions)]
            Step::Consent if self.forget => {
                ui.label(lang.text(Text::GithubForgetConsent));
                Some(Text::GithubForgetAction)
            }
            #[cfg(debug_assertions)]
            Step::Checking if self.forget => {
                ui.label(lang.text(Text::GithubForgetting));
                return false;
            }
            #[cfg(debug_assertions)]
            Step::Forgotten => {
                ui.label(lang.text(Text::GithubForgotten));
                None
            }
            Step::Consent => {
                ui.label(lang.text_with(Text::GithubConsent, &[("app", app_brand::DISPLAY_NAME)]));
                Some(Text::GithubAllow)
            }
            Step::Checking => {
                ui.label(lang.text(Text::GithubChecking));
                None
            }
            Step::Waiting(code) => {
                ui.label(lang.text(Text::GithubCode));
                ui.add_space(6.);
                ui.horizontal(|ui| self.copy.show(ui, lang, code));
                Some(Text::GithubOpen)
            }
            Step::Verified(login) => {
                ui.monospace(format!("@{login}"));
                None
            }
            Step::Failed(error) => {
                ui.label(lang.text_with(crate::app::github_message(*error), &[("app", app_brand::DISPLAY_NAME)]));
                Some(if *error == Error::Reauthorize {
                    Text::GithubAllow
                } else {
                    Text::GitRetry
                })
            }
        };
        let action = if let Some(label) = primary {
            let [dismiss, action] = confirmation::accent_actions(ui, lang.text(Text::Cancel), lang.text(label));
            confirmation::focus_ring(ui, &dismiss);
            if super::confirmed(ui, &dismiss) {
                return true;
            }
            action
        } else {
            ui.add_space(16.);
            ui.button(lang.text(if matches!(self.step, Step::Checking) {
                Text::Cancel
            } else {
                Text::Close
            }))
        };
        if self.focus && !ui.is_sizing_pass() {
            action.request_focus();
            self.focus = false;
        }
        confirmation::focus_ring(ui, &action);
        if !super::confirmed(ui, &action) {
            return false;
        }
        self.keyboard = !action.clicked_by(egui::PointerButton::Primary);
        match primary {
            None => return true,
            Some(Text::GithubOpen) => self.open = true,
            Some(_) => {
                self.start = true;
                self.focus = self.keyboard;
                self.step = Step::Checking;
            }
        }
        ui.ctx().request_repaint();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Remote, *};
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    use egui::{Key, Theme};

    fn click(window: &Window, remote: &mut Remote, lang: Language, text: Text) {
        let time = window.context().input(|i| i.time) + 0.6;
        window.run_at(time, vec![], |ui| remote.dialog(ui, lang, None));
        let mut draw = |events| window.frame(events, |ui| remote.dialog(ui, lang, None));
        draw(vec![]);
        let rect = find(&draw(vec![]), lang.text(text)).rect;
        assert!(window.screen().contains_rect(rect));
        for down in [true, false] {
            draw(pointer(rect.center(), Some(down)));
        }
    }

    #[test]
    fn github_consent_reopen_retry_and_verified_account_never_publish() {
        for lang in Language::ALL {
            for theme in [Theme::Light, Theme::Dark] {
                let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
                window.set_theme(theme);
                let mut remote = Remote::default();
                remote.connect_github(None);
                let dialog = remote.connection.as_mut().unwrap();
                assert!(!dialog.take_start() && !dialog.take_open());
                click(&window, &mut remote, lang, Text::GithubAllow);
                let dialog = remote.connection.as_mut().unwrap();
                assert!(dialog.take_start() && !dialog.take_start());
                assert!(!dialog.take_open());
                dialog.update(Update::UserCode("DEMO-ONLY".into()));
                assert!(dialog.take_open() && !dialog.take_open());
                window.resize(app_window::MIN_SIZE, 1., 1.);
                for _ in 0..2 {
                    click(&window, &mut remote, lang, Text::GithubOpen);
                    let dialog = remote.connection.as_mut().unwrap();
                    assert!(dialog.take_open() && !dialog.take_start());
                }
                remote
                    .connection
                    .as_mut()
                    .unwrap()
                    .update(Update::Finished(Err(Error::Network)));
                click(&window, &mut remote, lang, Text::GitRetry);
                let dialog = remote.connection.as_mut().unwrap();
                assert!(dialog.take_start());
                dialog.update(Update::Finished(Ok("demo".into())));
                assert!(!dialog.take_open());
                let widgets = window.frame(vec![], |ui| remote.dialog(ui, lang, None));
                find(&widgets, "@demo");
                assert!(!widgets.iter().any(|w| w.text == "DEMO-ONLY"));
                click(&window, &mut remote, lang, Text::Close);
                assert!(remote.connection.is_none() && remote.job.is_none());
                assert!(window.context().memory(|m| m.focused().is_none()));
                remote.connect_github(None);
                click(&window, &mut remote, lang, Text::Cancel);
                assert!(remote.connection.is_none() && remote.job.is_none());
                assert!(window.context().memory(|m| m.focused().is_none()));
            }
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn github_forget_requires_confirmation_without_browser_or_git() {
        for lang in Language::ALL {
            for theme in [Theme::Light, Theme::Dark] {
                let window = Window::new(app_window::MIN_SIZE, 1., 1.);
                window.set_theme(theme);
                let mut remote = Remote::default();
                remote.forget_github(None);
                let dialog = remote.connection.as_mut().unwrap();
                assert!(dialog.forget && !dialog.take_start() && !dialog.take_open());
                click(&window, &mut remote, lang, Text::Cancel);
                assert!(remote.connection.is_none());
                remote.forget_github(None);
                click(&window, &mut remote, lang, Text::GithubForgetAction);
                let dialog = remote.connection.as_mut().unwrap();
                assert!(dialog.forget && dialog.take_start() && !dialog.take_start());
                dialog.update(Update::Finished(Err(Error::Storage)));
                click(&window, &mut remote, lang, Text::GitRetry);
                let dialog = remote.connection.as_mut().unwrap();
                assert!(dialog.forget && dialog.take_start());
                dialog.update(Update::Forgotten);
                assert!(!dialog.take_open());
                click(&window, &mut remote, lang, Text::Close);
                assert!(remote.connection.is_none() && remote.job.is_none());
                assert!(window.context().memory(|m| m.focused().is_none()));
            }
        }
    }

    #[test]
    fn github_keyboard_cancellation_restores_trigger() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let trigger = Id::unique("connect-trigger");
        let mut remote = Remote::default();
        remote.connect_github(Some(trigger));
        let draw = |remote: &mut Remote, events| {
            window.frame(events, |ui| {
                ui.interact(ui.available_rect_before_wrap(), trigger, egui::Sense::click());
                remote.dialog(ui, Language::English, None);
            })
        };
        draw(&mut remote, vec![]);
        draw(&mut remote, vec![]);
        draw(&mut remote, press(Key::Enter));
        assert!(remote.connection.as_mut().unwrap().take_start());
        draw(&mut remote, vec![]);
        draw(&mut remote, press(Key::Escape));
        assert!(window.context().memory(|m| m.has_focus(trigger)));
        assert!(remote.connection.is_none() && remote.job.is_none());
    }
}
