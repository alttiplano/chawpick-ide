use app_account::{Error, Restore, Session, SignIn};
use app_i18n::{Language, Text};
use eframe::egui;

const GAP: f32 = 8.0;
const BUTTON_WIDTH: f32 = 120.0;

// ----------------------------- MARK: Sign-in state

enum Step {
    Restoring(Restore),
    SignedOut,
    Expired,
    Waiting(SignIn),
    Failed(Failure),
    SignedIn(Session),
}

enum Failure {
    SignIn(Error),
    // The OS supplies this error in its own language.
    Start(String),
}

impl Failure {
    fn message(&self, language: Language) -> String {
        match self {
            Self::SignIn(error) => language
                .text(match error {
                    Error::TimedOut => Text::SignInTimedOut,
                    Error::Rejected => Text::SignInRejected,
                    Error::Unavailable => Text::WebsiteUnavailable,
                    Error::Network => Text::WebsiteUnreachable,
                    Error::Unexpected => Text::WebsiteUnexpected,
                })
                .to_owned(),
            Self::Start(reason) => language.text_with(Text::CouldNotStartSignIn, &[("error", reason)]),
        }
    }
}

// ----------------------------- MARK: Account

pub struct Account {
    web: String,
    step: Step,
}

impl Account {
    pub fn new(web: String, ctx: &egui::Context) -> Self {
        let step = Step::Restoring(Restore::start(&web, repaint(ctx)));
        Self { web, step }
    }

    /// Poll before drawing, even while the sign-in screen is hidden.
    pub fn update(&mut self) {
        let next = match &mut self.step {
            Step::Restoring(restore) => restore.poll().map(|found| match found {
                Some(session) => Step::SignedIn(session),
                None => Step::SignedOut,
            }),
            Step::Waiting(sign_in) => sign_in.poll().map(|outcome| match outcome {
                Ok(session) => Step::SignedIn(session),
                Err(error) => Step::Failed(Failure::SignIn(error)),
            }),
            Step::SignedIn(session) => session.has_ended().then_some(Step::Expired),
            Step::SignedOut | Step::Expired | Step::Failed(_) => None,
        };
        if let Some(step) = next {
            self.step = step;
        }
    }

    pub fn needs_onboarding(&self) -> bool {
        matches!(self.step, Step::SignedOut | Step::Expired)
    }

    pub fn session_ended(&self) -> bool {
        matches!(self.step, Step::Expired)
    }

    pub fn start_sign_in(&mut self, ctx: &egui::Context) {
        if self.needs_onboarding() || matches!(self.step, Step::Failed(_)) {
            self.step = start(&self.web, ctx);
            ctx.request_repaint();
        }
    }

    pub fn session(&self) -> Option<&Session> {
        match &self.step {
            Step::SignedIn(session) => Some(session),
            _ => None,
        }
    }

    pub fn sign_out(&mut self) {
        if let Step::SignedIn(session) = std::mem::replace(&mut self.step, Step::SignedOut) {
            session.sign_out();
        }
    }

    pub fn waiting(&self) -> bool {
        matches!(self.step, Step::Waiting(_))
    }

    /// Reopens the active sign-in URL in the browser without restarting the callback listener.
    pub fn reopen_browser(&self, ctx: &egui::Context) {
        if let Step::Waiting(sign_in) = &self.step {
            ctx.open_url(egui::OpenUrl::new_tab(sign_in.url()));
        }
    }

    /// Cancels an active browser sign-in and returns to onboarding.
    pub fn cancel_sign_in(&mut self, ctx: &egui::Context) {
        if matches!(self.step, Step::Waiting(_)) {
            self.step = Step::SignedOut;
            ctx.request_repaint();
        }
    }

    /// Handle the browser shortcuts here so the URL stays inside account.
    pub fn waiting_input(&mut self, ctx: &egui::Context) -> bool {
        let Step::Waiting(sign_in) = &self.step else {
            return false;
        };
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.cancel_sign_in(ctx);
        } else if ctx.input(|i| i.events.contains(&egui::Event::Copy)) {
            ctx.copy_text(sign_in.url().to_owned());
            return true;
        }
        false
    }

    pub fn show_pending(&mut self, ui: &mut egui::Ui, language: Language) {
        let mut cancel = false;
        let mut retry = false;
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            match &mut self.step {
                Step::Restoring(_) => {}
                Step::Failed(failure) => {
                    ui.colored_label(ui.visuals().error_fg_color, failure.message(language));
                    ui.add_space(GAP);
                    match buttons(ui, &[language.text(Text::Cancel), language.text(Text::TryAgain)]) {
                        Some(0) => cancel = true,
                        Some(_) => retry = true,
                        None => {}
                    }
                }
                Step::SignedOut | Step::Expired | Step::SignedIn(_) | Step::Waiting(_) => {}
            }
        });
        if cancel {
            self.step = Step::SignedOut;
            ui.ctx().request_repaint();
        } else if retry {
            self.start_sign_in(ui.ctx());
        }
    }
}

// ----------------------------- MARK: Browser and UI helpers

fn start(web: &str, ctx: &egui::Context) -> Step {
    match SignIn::start(web, repaint(ctx)) {
        Ok(sign_in) => {
            ctx.open_url(egui::OpenUrl::new_tab(sign_in.url()));
            Step::Waiting(sign_in)
        }
        Err(error) => Step::Failed(Failure::Start(error.to_string())),
    }
}

fn repaint(ctx: &egui::Context) -> impl Fn() + Send + Sync + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

fn buttons(ui: &mut egui::Ui, labels: &[&str]) -> Option<usize> {
    let size = egui::vec2(BUTTON_WIDTH, ui.spacing().interact_size.y);
    let gap = ui.spacing().item_spacing.x;
    let row = egui::vec2(labels.len() as f32 * (size.x + gap) - gap, size.y);

    ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let mut clicked = None;
        for (index, label) in labels.iter().enumerate() {
            if ui.add_sized(size, egui::Button::new(*label)).clicked() {
                clicked = Some(index);
            }
        }
        clicked
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};
    use egui::{Event, Modifiers, PointerButton, vec2};

    #[test]
    fn one_browser_request_per_attempt_and_cancel_allows_retry() {
        let mut account = Account {
            web: "http://127.0.0.1".into(),
            step: Step::SignedOut,
        };
        let ctx = egui::Context::default();
        let launch = |account: &mut Account| {
            // Inspect commands without invoking the desktop browser or recording the URL.
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                account.start_sign_in(ui.ctx());
                account.start_sign_in(ui.ctx());
            });
            let requests = out
                .platform_output
                .commands
                .iter()
                .filter(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
                .count();
            out.drop_without_applying_deltas();
            assert_eq!(requests, 1);
            assert!(matches!(account.step, Step::Waiting(_)));
        };
        launch(&mut account);
        // Reopening while waiting reuses the active URL without starting a new attempt.
        let reopen_urls = |account: &Account| {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                account.reopen_browser(ui.ctx());
            });
            let urls: Vec<String> = out
                .platform_output
                .commands
                .iter()
                .filter_map(|command| match command {
                    egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
                    _ => None,
                })
                .collect();
            out.drop_without_applying_deltas();
            urls
        };
        let active_url = match &account.step {
            Step::Waiting(sign_in) => sign_in.url().to_owned(),
            _ => panic!("expected waiting attempt"),
        };
        assert_eq!(reopen_urls(&account), [active_url]);

        let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
        let click = |account: &mut Account, key| {
            let mut draw = |events| {
                window.frame(events, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| account.show_pending(ui, Language::English));
                })
            };
            let widgets = draw(Vec::new());
            let pos = find(&widgets, Language::English.text(key)).rect.center();
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            draw(vec![Event::PointerMoved(pos), button(true)]);
            draw(vec![button(false)]);
        };
        window.frame(vec![Event::Copy], |ui| {
            assert!(account.waiting_input(ui.ctx()));
        });
        assert!(account.waiting());
        window.frame(crate::test_support::press(egui::Key::Escape), |ui| {
            account.waiting_input(ui.ctx());
        });
        assert!(account.needs_onboarding());
        assert!(reopen_urls(&account).is_empty());
        launch(&mut account);
        window.frame(Vec::new(), |ui| {
            account.cancel_sign_in(ui.ctx());
        });
        assert!(account.needs_onboarding());
        launch(&mut account);
        account.step = Step::Failed(Failure::SignIn(Error::Network));
        assert!(reopen_urls(&account).is_empty());
        click(&mut account, Text::TryAgain);
        assert!(matches!(account.step, Step::Waiting(_)));
        account.step = Step::Failed(Failure::SignIn(Error::TimedOut));
        click(&mut account, Text::Cancel);
        assert!(account.needs_onboarding());
    }
}
