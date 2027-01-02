use std::time::Duration;

use app_design::{
    components::confirmation,
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Id, Response, Ui};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Consent,
    Accounts,
    Waiting(f64),
    Publishing(&'static str, f64),
    Done(&'static str),
}

impl Step {
    fn allow(saved: Option<&str>, now: f64) -> Self {
        if saved.is_some() {
            Self::Accounts
        } else {
            Self::Waiting(now + 5.)
        }
    }

    fn tick(self, now: f64) -> Self {
        match self {
            Self::Waiting(end) if now >= end => Self::Publishing("demo-new", now + 1.),
            Self::Publishing(name, end) if now >= end => Self::Done(name),
            _ => self,
        }
    }
}

pub(super) struct Dialog {
    step: Step,
    saved: Option<&'static str>,
    trigger: Option<Id>,
    focus: bool,
    icon: Option<egui::TextureHandle>,
}

impl Dialog {
    pub(super) fn new(trigger: Option<Id>) -> Self {
        Self {
            step: Step::Consent,
            saved: Some("demo-dev"),
            trigger,
            focus: trigger.is_some(),
            icon: None,
        }
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, lang: Language) -> bool {
        let now = ctx.input(|i| i.time);
        self.step = self.step.tick(now);
        let modal = egui::Modal::new(Id::unique("git-github-preview"))
            .frame(confirmation::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(360_f32.min(ctx.content_rect().width() - 56.));
                let palette = Palette::of(ctx);
                let title = match self.step {
                    Step::Consent => Text::GithubConnect,
                    Step::Accounts => Text::GithubSelect,
                    Step::Waiting(_) => Text::GithubSignIn,
                    Step::Publishing(..) => Text::GitPublishing,
                    Step::Done(_) => Text::GithubDone,
                };
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.), egui::Sense::hover());
                    crate::ide::svg::paint_icon(
                        ui,
                        &mut self.icon,
                        app_assets::icon!("layout/panels/explorer/github.svg"),
                        20.,
                        rect,
                        palette.foreground,
                    );
                    ui.heading(lang.text(title));
                });
                ui.add_space(4.);
                ui.colored_label(palette.muted, lang.text(Text::GithubSimulated));
                ui.add_space(10.);
                ui.monospace("demo-org/sample-project  ·  main");
                ui.add_space(8.);
                self.controls(ui, lang, now)
            });
        if modal.should_close() || modal.inner {
            if let Some(trigger) = self.trigger
                && !ctx.input(|i| i.pointer.any_click())
            {
                ctx.memory_mut(|m| m.request_focus(trigger));
            }
            return true;
        }
        if let Step::Waiting(end) | Step::Publishing(_, end) = self.step {
            ctx.request_repaint_after(Duration::from_secs_f64((end - now).max(0.)));
        }
        false
    }

    fn controls(&mut self, ui: &mut Ui, lang: Language, now: f64) -> bool {
        let cancel = lang.text(Text::Cancel);
        let (primary, next) = match self.step {
            Step::Consent => {
                ui.label(lang.text_with(Text::GithubAccess, &[("app", app_brand::DISPLAY_NAME)]));
                (Text::GithubAllow, Step::allow(self.saved, now))
            }
            Step::Accounts => {
                if let Some(name) = self.saved {
                    let accent = Accent::current(ui.ctx());
                    let theme = ui.ctx().theme();
                    let row = ui.add_sized([ui.available_width(), 40.], egui::Button::new(name));
                    let center = row.rect.left_center() + egui::vec2(22., 0.);
                    ui.painter().circle_filled(center, 12., accent.color(theme));
                    ui.painter().text(
                        center,
                        egui::Align2::CENTER_CENTER,
                        "D",
                        egui::TextStyle::Button.resolve(ui.style()),
                        accent.on_color(theme),
                    );
                    if self.activate(ui, &row, Step::Publishing(name, now + 1.)) {
                        return false;
                    }
                }
                (Text::GithubAnother, Step::Waiting(now + 5.))
            }
            Step::Waiting(_) => {
                ui.strong(lang.text(Text::GithubWaiting));
                ui.label(lang.text(Text::GithubBrowser));
                (Text::GithubOpen, Step::Waiting(now + 1.))
            }
            Step::Publishing(..) => return false,
            Step::Done(name) => {
                ui.label(lang.text_with(Text::GithubResult, &[("account", name)]));
                ui.add_space(16.);
                let close = ui.button(lang.text(Text::Close));
                self.focus_once(ui, &close);
                return super::confirmed(ui, &close);
            }
        };
        let [dismiss, action] = confirmation::accent_actions(ui, cancel, lang.text(primary));
        confirmation::focus_ring(ui, &dismiss);
        self.activate(ui, &action, next);
        super::confirmed(ui, &dismiss)
    }

    fn focus_once(&mut self, ui: &Ui, response: &Response) {
        if self.focus && !ui.is_sizing_pass() {
            response.request_focus();
            self.focus = false;
        }
        confirmation::focus_ring(ui, response);
    }

    fn activate(&mut self, ui: &Ui, response: &Response, next: Step) -> bool {
        self.focus_once(ui, response);
        if !super::confirmed(ui, response) {
            return false;
        }
        self.focus = !response.clicked_by(egui::PointerButton::Primary);
        self.step = next;
        ui.ctx().request_repaint();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Remote, *};
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    use egui::{Key, Theme};

    #[test]
    fn github_preview_switches_accounts_and_never_queues_git() {
        for lang in Language::ALL {
            for theme in [Theme::Light, Theme::Dark] {
                let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
                window.set_theme(theme);
                let mut remote = Remote::default();
                for another in [false, true] {
                    remote.preview_github(None);
                    let click = |window: &Window, remote: &mut Remote, label: &str| {
                        // Separate deliberate actions from double-clicks on the same modal.
                        let time = window.context().input(|i| i.time) + 0.6;
                        window.run_at(time, vec![], |ui| remote.dialog(ui, lang, None));
                        let mut draw = |events| window.frame(events, |ui| remote.dialog(ui, lang, None));
                        draw(vec![]);
                        draw(vec![]);
                        let pos = find(&draw(vec![]), label).rect.center();
                        assert!(window.screen().contains(pos));
                        for down in [true, false] {
                            draw(pointer(pos, Some(down)));
                        }
                    };
                    click(&window, &mut remote, lang.text(Text::GithubAllow));
                    window.resize(app_window::MIN_SIZE, 1., 1.);
                    if another {
                        click(&window, &mut remote, lang.text(Text::GithubAnother));
                        click(&window, &mut remote, lang.text(Text::GithubOpen));
                    } else {
                        click(&window, &mut remote, "demo-dev");
                    }
                    let now = window.context().input(|i| i.time);
                    for time in [now + 2., now + 4.] {
                        window.run_at(time, vec![], |ui| remote.dialog(ui, lang, None));
                    }
                    let name = if another { "demo-new" } else { "demo-dev" };
                    assert_eq!(remote.github.as_ref().unwrap().step, Step::Done(name));
                    assert!(remote.github.as_ref().unwrap().icon.is_some());
                    click(&window, &mut remote, lang.text(Text::Close));
                    assert!(remote.github.is_none() && remote.job.is_none());
                    assert!(window.context().memory(|m| m.focused().is_none()));
                }
            }
        }
    }

    #[test]
    fn github_preview_without_accounts_skips_selection_and_escape_cancels() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let mut remote = Remote::default();
        let trigger = Id::unique("preview-trigger");
        remote.preview_github(Some(trigger));
        remote.github.as_mut().unwrap().saved = None;
        let mut draw = |events| {
            window.frame(events, |ui| {
                ui.interact(ui.available_rect_before_wrap(), trigger, egui::Sense::click());
                remote.dialog(ui, Language::English, None);
            })
        };
        draw(vec![]);
        draw(vec![]);
        draw(press(Key::Enter));
        find(&draw(vec![]), Language::English.text(Text::GithubWaiting));
        draw(press(Key::Escape));
        assert!(window.context().memory(|m| m.has_focus(trigger)));
        assert!(remote.github.is_none() && remote.job.is_none());
    }
}
