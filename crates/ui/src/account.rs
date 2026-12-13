//! Signing in: the screen shown until the editor opens, and the session after that.
//! Provisional: the onboarding replaces this screen later.

use app_account::{Error, Restore, Session, SignIn};
use app_i18n::{Language, Text};
use eframe::egui;

/// Space between the lines of the screen.
const GAP: f32 = 8.0;

/// Width of every button on the screen.
const BUTTON_WIDTH: f32 = 120.0;

/// Where the person is in signing in.
enum Step {
    /// Looking for a session saved on this computer. Nothing is drawn meanwhile: it takes a
    /// moment, unless the keychain asks to be unlocked.
    Restoring(Restore),
    /// "Sign in", and why the person is signed out, when there's something to say.
    SignedOut(Why),
    /// The browser is open on the website.
    Waiting { sign_in: SignIn, copied: bool },
    /// "Welcome, @username" until "Get started" opens the editor. A restored session skips it.
    SignedIn { session: Session, started: bool },
}

/// Why the sign-in screen shows.
enum Why {
    /// Nobody signed in yet, the attempt was cancelled, or "Sign out" was clicked.
    Nothing,
    /// The website no longer accepts the session, or it was signed out in another window.
    Ended,
    /// The last attempt failed.
    Failed(Failure),
}

/// What went wrong, kept as data so that its message follows the language.
enum Failure {
    /// The browser or the website.
    SignIn(Error),
    /// The app couldn't start waiting for the browser. The system gives the reason, untranslated.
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

pub struct Account {
    /// The website to sign in with.
    web: String,
    step: Step,
}

impl Account {
    /// Starts looking for a saved session right away.
    pub fn new(web: String, ctx: &egui::Context) -> Self {
        let step = Step::Restoring(Restore::start(&web, repaint(ctx)));
        Self { web, step }
    }

    /// Takes in what the background threads found. Call it every frame, before drawing.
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

    /// The session, once the editor is open.
    pub fn session(&self) -> Option<&Session> {
        match &self.step {
            Step::SignedIn { session, started: true } => Some(session),
            _ => None,
        }
    }

    /// Back to the sign-in screen. The keychain entry and the website's session go in the background.
    pub fn sign_out(&mut self) {
        if let Step::SignedIn { session, .. } = std::mem::replace(&mut self.step, Step::SignedOut(Why::Nothing)) {
            session.sign_out();
        }
    }

    /// Draws the sign-in screen in the middle of `ui`, in `language`.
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
                        // Dropping the attempt closes its listener.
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

/// Starts an attempt and opens its page in the default browser.
fn start(web: &str, ctx: &egui::Context) -> Step {
    match SignIn::start(web, repaint(ctx)) {
        Ok(sign_in) => {
            ctx.open_url(egui::OpenUrl::new_tab(sign_in.url()));
            Step::Waiting { sign_in, copied: false }
        }
        Err(error) => Step::SignedOut(Why::Failed(Failure::Start(error.to_string()))),
    }
}

/// Wakes the window, for background threads with news.
fn repaint(ctx: &egui::Context) -> impl Fn() + Send + Sync + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// A centered row of buttons, all the same width. Returns the index of the one clicked.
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
