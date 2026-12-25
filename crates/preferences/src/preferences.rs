use crate::Controls;
use app_i18n::Language;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    pub agent_shortcuts: AgentShortcuts,
    pub pet: Pet,
    pub typography: Typography,
    pub reduce_motion: bool,
    pub effects_muted: bool,
    pub start_bottom: bool,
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
    individual: BTreeMap<Agent, u16>,
    shared: Option<u16>,
}

impl Default for AgentShortcuts {
    fn default() -> Self {
        Self {
            selected: Agent::default(),
            individual: BTreeMap::new(),
            shared: Some(Self::DEFAULT_SLOTS),
        }
    }
}

impl AgentShortcuts {
    pub const DEFAULT_SLOTS: u16 = 5;

    pub fn slots(&self) -> u16 {
        self.shared
            .or_else(|| self.individual.get(&self.selected).copied())
            .unwrap_or_default()
            .max(Self::DEFAULT_SLOTS)
    }

    pub fn is_shared(&self) -> bool {
        self.shared.is_some()
    }

    pub fn toggle_shared(&mut self) {
        // Sharing starts with a copy so each agent can recover its original layout.
        self.shared = if self.is_shared() { None } else { Some(self.slots()) };
    }

    pub fn add_slot(&mut self) {
        let count = self.slots().saturating_add(1);
        if let Some(shared) = &mut self.shared {
            *shared = count;
        } else {
            self.individual.insert(self.selected, count);
        }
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
