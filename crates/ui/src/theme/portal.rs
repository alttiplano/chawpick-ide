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

// Bound startup latency. Late replies still trigger a repaint.
const FIRST_ANSWER: Duration = Duration::from_millis(100);

// ----------------------------- MARK: System theme

pub struct SystemTheme {
    answers: Receiver<Theme>,
}

impl SystemTheme {
    pub fn follow(ctx: &egui::Context) -> Self {
        let (sender, answers) = mpsc::channel();
        let repaint = ctx.clone();
        let _ = thread::Builder::new().name("system theme".to_owned()).spawn(move || {
            let _ = listen(&sender, &|| repaint.request_repaint());
        });
        if let Ok(theme) = answers.recv_timeout(FIRST_ANSWER) {
            apply(ctx, theme);
        }
        Self { answers }
    }

    pub fn update(&self, ctx: &egui::Context) {
        if let Some(theme) = self.answers.try_iter().last() {
            apply(ctx, theme);
        }
    }
}

// On Linux, egui uses the fallback when the window system reports no theme.
fn apply(ctx: &egui::Context, theme: Theme) {
    ctx.options_mut(|options| options.fallback_theme = theme);
}

// ----------------------------- MARK: Desktop portal

fn listen(answers: &Sender<Theme>, notify: &dyn Fn()) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let settings = Proxy::new(&connection, DESTINATION, PATH, INTERFACE)?;
    // Subscribe first so a change during the initial read cannot be lost.
    let changes = settings.receive_signal("SettingChanged")?;
    // Older portals only support `Read`, which adds a variant wrapper.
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

// Treat 0 (no preference) as light. Ignore unknown values to keep the current theme.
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
