//! The computer's light or dark mode on Linux. winit doesn't report it there, so egui would always
//! fall back to dark. The desktop portal publishes it: this reads it at start, then listens for
//! changes on a thread that lives as long as the app and only waits for the desktop's messages.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Theme};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// How long the first frame may wait for the portal, which usually answers within milliseconds. A
/// later answer still applies, one frame late.
const FIRST_ANSWER: Duration = Duration::from_millis(100);

/// Keeps egui on the computer's light or dark mode.
pub struct SystemTheme {
    /// The portal's answers, oldest first.
    answers: Receiver<Theme>,
}

impl SystemTheme {
    /// Starts listening, and waits up to [`FIRST_ANSWER`] for the current mode so that the first
    /// frame already has the right colors: eframe keeps the window hidden until that frame.
    pub fn follow(ctx: &egui::Context) -> Self {
        let (sender, answers) = mpsc::channel();
        let repaint = ctx.clone();
        // Without a session bus or a portal the thread ends at once, and egui keeps its default.
        let _ = thread::Builder::new().name("system theme".to_owned()).spawn(move || {
            let _ = listen(&sender, &|| repaint.request_repaint());
        });
        if let Ok(theme) = answers.recv_timeout(FIRST_ANSWER) {
            apply(ctx, theme);
        }
        Self { answers }
    }

    /// Applies the latest mode, if it changed. Call it every frame.
    pub fn update(&self, ctx: &egui::Context) {
        if let Some(theme) = self.answers.try_iter().last() {
            apply(ctx, theme);
        }
    }
}

/// egui uses its fallback when the window system reports no mode, which is always the case here.
fn apply(ctx: &egui::Context, theme: Theme) {
    ctx.options_mut(|options| options.fallback_theme = theme);
}

/// Sends the current mode, then every change, until the bus closes or the app is gone.
fn listen(answers: &Sender<Theme>, notify: &dyn Fn()) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let settings = Proxy::new(&connection, DESTINATION, PATH, INTERFACE)?;
    // Subscribe before reading, so that a change in between isn't lost.
    let changes = settings.receive_signal("SettingChanged")?;
    // `ReadOne` is the current method. Portals from before 2023 only have `Read`.
    let current: zbus::Result<OwnedValue> = settings
        .call("ReadOne", &(NAMESPACE, KEY))
        .or_else(|_| settings.call("Read", &(NAMESPACE, KEY)));
    if let Some(theme) = current.ok().as_deref().and_then(theme_of) {
        if answers.send(theme).is_err() {
            return Ok(());
        }
        notify();
    }
    for change in changes {
        let (namespace, key, value): (String, String, OwnedValue) = change.body().deserialize()?;
        if namespace == NAMESPACE
            && key == KEY
            && let Some(theme) = theme_of(&value)
        {
            if answers.send(theme).is_err() {
                break;
            }
            notify();
        }
    }
    Ok(())
}

/// The portal's `color-scheme`: 1 prefers dark, 2 prefers light, and 0 states no preference, which
/// desktops show as light. `Read` wraps the number in one more variant.
fn theme_of(value: &Value<'_>) -> Option<Theme> {
    match value {
        Value::Value(inner) => theme_of(inner),
        Value::U32(1) => Some(Theme::Dark),
        Value::U32(0 | 2) => Some(Theme::Light),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_schemes_map_to_themes() {
        assert_eq!(theme_of(&Value::U32(0)), Some(Theme::Light));
        assert_eq!(theme_of(&Value::U32(1)), Some(Theme::Dark));
        assert_eq!(theme_of(&Value::U32(2)), Some(Theme::Light));
    }

    #[test]
    fn the_older_answer_is_unwrapped() {
        let wrapped = Value::Value(Box::new(Value::Value(Box::new(Value::U32(1)))));
        assert_eq!(theme_of(&wrapped), Some(Theme::Dark));
    }

    #[test]
    fn unknown_answers_change_nothing() {
        assert_eq!(theme_of(&Value::U32(3)), None);
        assert_eq!(theme_of(&Value::Str("dark".into())), None);
        assert_eq!(theme_of(&Value::I32(1)), None);
    }
}
