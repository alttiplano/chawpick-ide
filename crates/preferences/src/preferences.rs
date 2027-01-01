use crate::{Controls, RadarPreferences, Typography};
use app_i18n::Language;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentChoice {
    Blue,
    #[default]
    Orange,
    Green,
    Fuchsia,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExplorerSide {
    Left,
    #[default]
    Right,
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

/// Logical points per panel, independent of screen scale and explorer position.
/// An unset dimension follows the current layout's default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PanelSizes {
    pub agents_width: Option<u16>,
    pub explorer_width: Option<u16>,
    pub bottom_height: Option<u16>,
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
    pub explorer_side: ExplorerSide,
    pub minimap_hidden: bool,
    pub sticky_scroll_hidden: bool,
    pub panel_sizes: PanelSizes,
    pub onboarding_step: OnboardingStep,
    pub animation_paused: bool,
    pub controls: Controls,
    pub radar: RadarPreferences,
    pub agent_shortcuts: AgentShortcuts,
    pub pet: Pet,
    pub typography: Typography,
    pub reduce_motion: bool,
    pub effects_muted: bool,
    pub start_bottom: bool,
    pub terminal_history: bool,
    pub music_paused: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    #[default]
    Codex,
    ClaudeCode,
    OpenCode,
    Antigravity,
    GitHubCopilot,
    Cursor,
    Grok,
    Kiro,
    DeepSeek,
    KiloCode,
    Qwen,
    Kimi,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentShortcuts {
    pub selected: Agent,
    #[serde(deserialize_with = "deserialize_sharing")]
    shared: bool,
}

// Older profiles stored the shared slot count, or null when sharing was off.
fn deserialize_sharing<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Sharing {
        Enabled(bool),
        Legacy(Option<u16>),
    }
    Ok(match Sharing::deserialize(deserializer)? {
        Sharing::Enabled(enabled) => enabled,
        Sharing::Legacy(count) => count.is_some(),
    })
}

impl Default for AgentShortcuts {
    fn default() -> Self {
        Self {
            selected: Agent::default(),
            shared: true,
        }
    }
}

impl AgentShortcuts {
    pub fn is_shared(&self) -> bool {
        self.shared
    }

    pub fn toggle_shared(&mut self) {
        self.shared = !self.shared;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Companion {
    #[default]
    None,
    Pixel,
    Orbit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pet {
    pub companion: Companion,
    pub name: String,
    pub color: AccentChoice,
    pub follow: bool,
}

impl Default for Pet {
    fn default() -> Self {
        Self {
            companion: Companion::None,
            name: String::new(),
            color: AccentChoice::Blue,
            follow: false,
        }
    }
}
