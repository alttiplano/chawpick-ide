use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Theme};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";

const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
const COLOR_SCHEME_KEY: &str = "color-scheme";
const REDUCED_MOTION_KEY: &str = "reduced-motion";

const GNOME_NAMESPACE: &str = "org.gnome.desktop.interface";
const GNOME_ANIMATIONS_KEY: &str = "enable-animations";

const KDE_NAMESPACE: &str = "org.kde.kdeglobals.KDE";
const KDE_ANIMATION_FACTOR_KEY: &str = "AnimationDurationFactor";

// Bound startup latency. Late replies still trigger a repaint.
const FIRST_ANSWER: Duration = Duration::from_millis(100);

// ----------------------------- MARK: System appearance

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Update {
    Initial {
        theme: Option<Theme>,
        reduced_motion: Option<bool>,
    },
    Theme(Theme),
    ReducedMotion(bool),
}

pub struct SystemAppearance {
    updates: Receiver<Update>,
    reduced_motion: bool,
}

impl SystemAppearance {
    pub fn follow(ctx: &egui::Context) -> Self {
        let (sender, updates) = mpsc::channel();
        let repaint = ctx.clone();
        let _ = thread::Builder::new()
            .name("system appearance".to_owned())
            .spawn(move || {
                let _ = listen(&sender, &|| repaint.request_repaint());
            });
        let mut appearance = Self {
            updates,
            reduced_motion: false,
        };
        if let Ok(update) = appearance.updates.recv_timeout(FIRST_ANSWER) {
            appearance.apply(ctx, update);
        }
        appearance
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        while let Ok(update) = self.updates.try_recv() {
            self.apply(ctx, update);
        }
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    fn apply(&mut self, ctx: &egui::Context, update: Update) {
        match update {
            Update::Initial { theme, reduced_motion } => {
                if let Some(theme) = theme {
                    apply_theme(ctx, theme);
                }
                if let Some(reduced) = reduced_motion {
                    self.reduced_motion = reduced;
                }
            }
            Update::Theme(theme) => apply_theme(ctx, theme),
            Update::ReducedMotion(reduced) => self.reduced_motion = reduced,
        }
    }
}

// On Linux, egui uses the fallback when the window system reports no theme.
fn apply_theme(ctx: &egui::Context, theme: Theme) {
    ctx.options_mut(|options| options.fallback_theme = theme);
}

// ----------------------------- MARK: Desktop portal

fn read_setting(settings: &Proxy<'_>, namespace: &str, key: &str) -> Option<OwnedValue> {
    // Older portals only support `Read`, which adds a variant wrapper.
    settings
        .call("ReadOne", &(namespace, key))
        .or_else(|_| settings.call("Read", &(namespace, key)))
        .ok()
}

fn listen(updates: &Sender<Update>, notify: &dyn Fn()) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let settings = Proxy::new(&connection, DESTINATION, PATH, INTERFACE)?;
    // Subscribe first so a change during the initial read cannot be lost.
    let changes = settings.receive_signal("SettingChanged")?;

    let theme = read_setting(&settings, APPEARANCE_NAMESPACE, COLOR_SCHEME_KEY)
        .as_deref()
        .and_then(theme_of);
    let standard_motion = read_setting(&settings, APPEARANCE_NAMESPACE, REDUCED_MOTION_KEY)
        .as_deref()
        .and_then(reduced_motion_of);
    let mut has_standard_motion = standard_motion.is_some();
    let reduced_motion = standard_motion
        .or_else(|| {
            read_setting(&settings, GNOME_NAMESPACE, GNOME_ANIMATIONS_KEY)
                .as_deref()
                .and_then(gnome_reduced_motion_of)
        })
        .or_else(|| {
            read_setting(&settings, KDE_NAMESPACE, KDE_ANIMATION_FACTOR_KEY)
                .as_deref()
                .and_then(kde_reduced_motion_of)
        });

    if updates.send(Update::Initial { theme, reduced_motion }).is_err() {
        return Ok(());
    }
    if theme.is_some() || reduced_motion.is_some() {
        notify();
    }

    for change in changes {
        let (namespace, key, value): (String, String, OwnedValue) = change.body().deserialize()?;
        let next = match (namespace.as_str(), key.as_str()) {
            (APPEARANCE_NAMESPACE, COLOR_SCHEME_KEY) => theme_of(&value).map(Update::Theme),
            (APPEARANCE_NAMESPACE, REDUCED_MOTION_KEY) => reduced_motion_of(&value).map(|reduced| {
                has_standard_motion = true;
                Update::ReducedMotion(reduced)
            }),
            (GNOME_NAMESPACE, GNOME_ANIMATIONS_KEY) if !has_standard_motion => {
                gnome_reduced_motion_of(&value).map(Update::ReducedMotion)
            }
            (KDE_NAMESPACE, KDE_ANIMATION_FACTOR_KEY) if !has_standard_motion => {
                kde_reduced_motion_of(&value).map(Update::ReducedMotion)
            }
            _ => None,
        };
        if let Some(update) = next {
            if updates.send(update).is_err() {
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

// XDG portal spec: 0 = no preference, 1 = reduced motion.
fn reduced_motion_of(value: &Value<'_>) -> Option<bool> {
    match value {
        Value::Value(inner) => reduced_motion_of(inner),
        Value::U32(0) => Some(false),
        Value::U32(1) => Some(true),
        _ => None,
    }
}

fn gnome_reduced_motion_of(value: &Value<'_>) -> Option<bool> {
    match value {
        Value::Value(inner) => gnome_reduced_motion_of(inner),
        Value::Bool(enabled) => Some(!enabled),
        _ => None,
    }
}

fn kde_reduced_motion_of(value: &Value<'_>) -> Option<bool> {
    match value {
        Value::Value(inner) => kde_reduced_motion_of(inner),
        Value::F64(factor) if factor.is_finite() => Some(*factor <= 0.0),
        Value::Str(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|factor| factor.is_finite())
            .map(|factor| factor <= 0.0),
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
        assert_eq!(reduced_motion_of(&wrapped), Some(true));
    }

    #[test]
    fn unknown_answers_change_nothing() {
        assert_eq!(theme_of(&Value::U32(3)), None);
        assert_eq!(theme_of(&Value::Str("dark".into())), None);
        assert_eq!(theme_of(&Value::I32(1)), None);
        assert_eq!(reduced_motion_of(&Value::U32(2)), None);
        assert_eq!(reduced_motion_of(&Value::Bool(true)), None);
    }

    #[test]
    fn reduced_motion_sources_map_consistently() {
        assert_eq!(reduced_motion_of(&Value::U32(0)), Some(false));
        assert_eq!(reduced_motion_of(&Value::U32(1)), Some(true));

        let gnome_off = Value::Value(Box::new(Value::Bool(false)));
        assert_eq!(gnome_reduced_motion_of(&gnome_off), Some(true));
        assert_eq!(gnome_reduced_motion_of(&Value::Bool(true)), Some(false));

        assert_eq!(kde_reduced_motion_of(&Value::F64(0.0)), Some(true));
        assert_eq!(kde_reduced_motion_of(&Value::F64(1.0)), Some(false));
        assert_eq!(kde_reduced_motion_of(&Value::Str("0".into())), Some(true));
        assert_eq!(kde_reduced_motion_of(&Value::Str("0.5".into())), Some(false));
        assert_eq!(kde_reduced_motion_of(&Value::Str("invalid".into())), None);
    }
}
