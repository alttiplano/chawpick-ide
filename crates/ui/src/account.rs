use app_account::{Error, Restore, Session, SignIn};
use app_i18n::{Language, Text};
use eframe::egui;

const GAP: f32 = 8.0;
const BUTTON_WIDTH: f32 = 120.0;

// ----------------------------- MARK: Sign-in state

enum Step {
    Restoring(Restore),
    SignedOut(Why),
    Waiting { sign_in: SignIn, copied: bool },
    // Restored sessions skip the welcome screen.
    SignedIn { session: Session, started: bool },
}

enum Why {
    // Initial state, cancellation and explicit sign-out share the same prompt.
    Nothing,
    Ended,
    Failed(Failure),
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
                Some(session) => Step::SignedIn { session, started: true },
                None => Step::SignedOut(Why::Nothing),
            }),
            Step::Waiting { sign_in, .. } => sign_in.poll().map(|outcome| match outcome {
                Ok(session) => Step::SignedIn {
                    session,
                    started: false,
                },
                Err(error) => Step::SignedOut(Why::Failed(Failure::SignIn(error))),
            }),
            Step::SignedIn { session, .. } => session.has_ended().then_some(Step::SignedOut(Why::Ended)),
            Step::SignedOut(_) => None,
        };
        if let Some(step) = next {
            self.step = step;
        }
    }

    /// A new session becomes available to the editor after Get started.
    pub fn session(&self) -> Option<&Session> {
        match &self.step {
            Step::SignedIn { session, started: true } => Some(session),
            _ => None,
        }
    }

    pub fn sign_out(&mut self) {
        if let Step::SignedIn { session, .. } = std::mem::replace(&mut self.step, Step::SignedOut(Why::Nothing)) {
            session.sign_out();
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, language: Language) {
        let mut next = None;

        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            match &mut self.step {
                Step::Restoring(_) => {}
                Step::SignedOut(why) => {
                    ui.heading(app_brand::DISPLAY_NAME);
                    ui.add_space(GAP);
                    match why {
                        Why::Nothing => {}
                        Why::Ended => {
                            ui.label(language.text(Text::SessionEnded));
                            ui.add_space(GAP);
                        }
                        Why::Failed(failure) => {
                            ui.colored_label(ui.visuals().error_fg_color, failure.message(language));
                            ui.add_space(GAP);
                        }
                    }
                    let label = if matches!(why, Why::Failed(_)) {
                        Text::TryAgain
                    } else {
                        Text::SignIn
                    };
                    if buttons(ui, &[language.text(label)]).is_some() {
                        next = Some(start(&self.web, ui.ctx()));
                    }
                }
                Step::Waiting { sign_in, copied } => {
                    ui.spinner();
                    ui.heading(language.text(Text::WaitingForBrowser));
                    ui.label(language.text(Text::FinishInBrowser));
                    ui.add_space(GAP);
                    match buttons(ui, &[language.text(Text::Cancel), language.text(Text::CopyLink)]) {
                        Some(0) => next = Some(Step::SignedOut(Why::Nothing)),
                        Some(_) => {
                            ui.ctx().copy_text(sign_in.url().to_owned());
                            *copied = true;
                        }
                        None => {}
                    }
                    if *copied {
                        ui.add_space(GAP);
                        ui.weak(language.text(Text::LinkCopied));
                    }
                }
                Step::SignedIn { session, started } => {
                    ui.heading(language.text_with(Text::Welcome, &[("username", session.username())]));
                    ui.add_space(GAP);
                    if !session.is_saved() {
                        ui.weak(language.text(Text::SessionNotSaved));
                        ui.add_space(GAP);
                    }
                    if buttons(ui, &[language.text(Text::GetStarted)]).is_some() {
                        *started = true;
                    }
                }
            }
        });

        if let Some(step) = next {
            self.step = step;
        }
    }
}

// ----------------------------- MARK: Browser and UI helpers

fn start(web: &str, ctx: &egui::Context) -> Step {
    match SignIn::start(web, repaint(ctx)) {
        Ok(sign_in) => {
            ctx.open_url(egui::OpenUrl::new_tab(sign_in.url()));
            Step::Waiting { sign_in, copied: false }
        }
        Err(error) => Step::SignedOut(Why::Failed(Failure::Start(error.to_string()))),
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
