use crate::Controls;
use app_i18n::Language;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentChoice {
    #[default]
    Blue,
    Orange,
    Green,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnboardingStep {
    #[default]
    Language,
    Voice,
    Appearance,
    #[serde(rename = "get_started")]
    GetStarted,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// `None` until the user explicitly chooses a language.
    pub language: Option<Language>,
    /// A voice's permanent ID, as it was saved. Whoever uses it checks that the voice still exists.
    pub voice: Option<String>,
    /// Only first installs that haven't reached the editor need recovery.
    pub voice_pending: bool,
    pub theme: ThemeChoice,
    pub accent: AccentChoice,
    pub onboarding_step: OnboardingStep,
    pub animation_paused: bool,
    pub controls: Controls,
    pub pet: Pet,
    pub typography: Typography,
    pub reduce_motion: bool,
    pub effects_muted: bool,
    pub start_bottom: bool,
    pub music_paused: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Companion {
    #[default]
    None,
    Pixel,
    Orbit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pet {
    pub companion: Companion,
    pub name: String,
    pub color: AccentChoice,
    pub follow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Typography {
    pub monospace: bool,
    pub size: u8,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            monospace: false,
            size: 14,
        }
    }
}
