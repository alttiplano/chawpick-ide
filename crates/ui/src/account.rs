//! Signing in: the screen shown until the editor opens, and the session after that.
//! Provisional: the onboarding replaces this screen later.

use app_account::{Session, SignIn};
use eframe::egui;

/// Space between the lines of the screen.
const GAP: f32 = 8.0;

/// Width of every button on the screen.
const BUTTON_WIDTH: f32 = 120.0;

/// Where the person is in signing in.
enum Step {
    /// "Sign in", with the last attempt's error, if any.
    SignedOut { error: Option<String> },
    /// The browser is open on the website.
    Waiting { sign_in: SignIn, copied: bool },
    /// "Welcome, @username" until "Get started" opens the editor.
    SignedIn { session: Session, started: bool },
}

pub struct Account {
    /// The website to sign in with.
    web: String,
    step: Step,
}

impl Account {
    pub fn new(web: String) -> Self {
        Self {
            web,
            step: Step::SignedOut { error: None },
        }
    }

    /// The session, once the editor is open.
    pub fn session(&self) -> Option<&Session> {
        match &self.step {
            Step::SignedIn { session, started: true } => Some(session),
            _ => None,
        }
    }

    /// Back to the sign-in screen. The website ends the session in the background.
    pub fn sign_out(&mut self) {
        if let Step::SignedIn { session, .. } = std::mem::replace(&mut self.step, Step::SignedOut { error: None }) {
            session.sign_out();
        }
    }

    /// Draws the sign-in screen in the middle of `ui`.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.check_attempt();
        let mut next = None;

        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            match &mut self.step {
                Step::SignedOut { error } => {
                    ui.heading(app_brand::DISPLAY_NAME);
                    ui.add_space(GAP);
                    if let Some(error) = error {
                        ui.colored_label(ui.visuals().error_fg_color, error.as_str());
                        ui.add_space(GAP);
                    }
                    let label = if error.is_some() { "Try again" } else { "Sign in" };
                    if buttons(ui, &[label]).is_some() {
                        next = Some(start(&self.web, ui.ctx()));
                    }
                }
                Step::Waiting { sign_in, copied } => {
                    ui.spinner();
                    ui.heading("Waiting for the browser…");
                    ui.label("Finish signing in on the page that opened, then come back here.");
                    ui.add_space(GAP);
                    match buttons(ui, &["Cancel", "Copy link"]) {
                        // Dropping the attempt closes its listener.
                        Some(0) => next = Some(Step::SignedOut { error: None }),
                        Some(_) => {
                            ui.ctx().copy_text(sign_in.url().to_owned());
                            *copied = true;
                        }
                        None => {}
                    }
                    if *copied {
                        ui.add_space(GAP);
                        ui.weak("Link copied. Open it in the browser you sign in with.");
                    }
                }
                Step::SignedIn { session, started } => {
                    ui.heading(format!("Welcome, @{}", session.username()));
                    ui.add_space(GAP);
                    if buttons(ui, &["Get started"]).is_some() {
                        *started = true;
                    }
                }
            }
        });

        if let Some(step) = next {
            self.step = step;
        }
    }

    /// Moves on once the attempt has an outcome.
    fn check_attempt(&mut self) {
        if let Step::Waiting { sign_in, .. } = &self.step
            && let Some(outcome) = sign_in.poll()
        {
            self.step = match outcome {
                Ok(session) => Step::SignedIn {
                    session,
                    started: false,
                },
                Err(error) => Step::SignedOut {
                    error: Some(error.to_string()),
                },
            };
        }
    }
}

/// Starts an attempt and opens its page in the default browser.
fn start(web: &str, ctx: &egui::Context) -> Step {
    let repaint = ctx.clone();
    match SignIn::start(web, move || repaint.request_repaint()) {
        Ok(sign_in) => {
            ctx.open_url(egui::OpenUrl::new_tab(sign_in.url()));
            Step::Waiting { sign_in, copied: false }
        }
        Err(error) => Step::SignedOut {
            error: Some(format!("Couldn't start signing in: {error}")),
        },
    }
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
