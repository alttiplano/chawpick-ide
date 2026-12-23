use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Theme};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

use app_design::motion::MotionPreference;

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

// Bound startup latency while letting a slow portal settle without flashing motion first.
const FIRST_ANSWER: Duration = Duration::from_millis(100);
const MAX_PENDING: Duration = Duration::from_secs(2);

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
    motion: MotionPreference,
    pending_since: Option<Instant>,
}

impl SystemAppearance {
    pub fn follow(ctx: &egui::Context) -> Self {
        let (sender, updates) = mpsc::channel();
        let repaint = ctx.clone();
        let spawned = thread::Builder::new()
            .name("system appearance".to_owned())
            .spawn(move || {
                let _ = listen(&sender, &|| repaint.request_repaint());
            })
            .is_ok();
        let mut appearance = Self {
            updates,
            motion: if spawned {
                MotionPreference::Pending
            } else {
                MotionPreference::Normal
            },
            pending_since: spawned.then(Instant::now),
        };
        if spawned && needs_initial_theme(ctx) {
            match appearance.updates.recv_timeout(FIRST_ANSWER) {
                Ok(update) => appearance.apply(ctx, update),
                Err(RecvTimeoutError::Disconnected) => appearance.resolve_motion(false),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        appearance
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        loop {
            match self.updates.try_recv() {
                Ok(update) => self.apply(ctx, update),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.motion == MotionPreference::Pending {
                        self.resolve_motion(false);
                    }
                    break;
                }
            }
        }
        if let Some(started) = self.pending_since {
            let elapsed = started.elapsed();
            if elapsed >= MAX_PENDING {
                self.resolve_motion(false);
            } else {
                // Schedule a single fallback wakeup in case a portal hangs without replying.
                ctx.request_repaint_after(MAX_PENDING - elapsed);
            }
        }
    }

    pub fn motion_preference(&self) -> MotionPreference {
        self.motion
    }

    fn apply(&mut self, ctx: &egui::Context, update: Update) {
        match update {
            Update::Initial { theme, reduced_motion } => {
                if let Some(theme) = theme {
                    apply_theme(ctx, theme);
                }
                self.resolve_motion(reduced_motion.unwrap_or(false));
            }
            Update::Theme(theme) => apply_theme(ctx, theme),
            Update::ReducedMotion(reduced) => self.resolve_motion(reduced),
        }
    }

    fn resolve_motion(&mut self, reduced: bool) {
        self.motion = if reduced {
            MotionPreference::Reduced
        } else {
            MotionPreference::Normal
        };
        self.pending_since = None;
    }
}

// Only a missing system theme can require a portal answer before the first frame.
fn needs_initial_theme(ctx: &egui::Context) -> bool {
    ctx.options(|options| options.theme_preference == egui::ThemePreference::System) && ctx.system_theme().is_none()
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
    notify();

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
    fn an_explicit_theme_never_waits_for_the_portal() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::ThemePreference::System);
        assert!(needs_initial_theme(&ctx));
        for theme in [Theme::Light, Theme::Dark] {
            ctx.set_theme(theme);
            assert!(!needs_initial_theme(&ctx));
        }
    }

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

    #[test]
    fn delayed_portal_stays_pending_then_resolves_without_losing_updates() {
        let ctx = egui::Context::default();
        let (sender, updates) = mpsc::channel();
        let mut appearance = SystemAppearance {
            updates,
            motion: MotionPreference::Pending,
            pending_since: Some(Instant::now()),
        };

        appearance.update(&ctx);
        assert_eq!(appearance.motion_preference(), MotionPreference::Pending);

        sender
            .send(Update::Initial {
                theme: Some(Theme::Light),
                reduced_motion: Some(true),
            })
            .unwrap();
        appearance.update(&ctx);
        assert_eq!(appearance.motion_preference(), MotionPreference::Reduced);

        sender.send(Update::ReducedMotion(false)).unwrap();
        appearance.update(&ctx);
        assert_eq!(appearance.motion_preference(), MotionPreference::Normal);
    }

    #[test]
    fn disconnected_portal_resolves_pending_to_normal() {
        let ctx = egui::Context::default();
        let (sender, updates) = mpsc::channel();
        let mut appearance = SystemAppearance {
            updates,
            motion: MotionPreference::Pending,
            pending_since: Some(Instant::now()),
        };
        drop(sender);
        appearance.update(&ctx);
        assert_eq!(appearance.motion_preference(), MotionPreference::Normal);
    }

    #[test]
    fn hung_portal_falls_back_to_normal_after_pending_limit() {
        let ctx = egui::Context::default();
        let (_sender, updates) = mpsc::channel();
        let mut appearance = SystemAppearance {
            updates,
            motion: MotionPreference::Pending,
            pending_since: Some(Instant::now() - MAX_PENDING - Duration::from_millis(10)),
        };
        appearance.update(&ctx);
        assert_eq!(appearance.motion_preference(), MotionPreference::Normal);
        assert!(appearance.pending_since.is_none());
    }
}
