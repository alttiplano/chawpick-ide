mod components;
mod content;
mod modal;
mod sections;
mod sidebar;

pub use modal::Settings;
pub use sections::general::{language_name, prepare_language_font};
pub use sections::keybindings::{AGENTS, agent_logo, shortcut};

pub struct Profile<'a> {
    pub name: &'a str,
    pub offline: bool,
    pub saved: bool,
    pub voice_download: Option<Result<u8, app_i18n::Text>>,
}

pub struct View<'a> {
    pub language: app_i18n::Language,
    pub motion: app_design::motion::MotionPreference,
    pub store: &'a mut app_preferences::PreferenceStore,
    pub profile: Option<Profile<'a>>,
    pub updates: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    InstallVoice(&'static str),
    CheckForUpdates,
    ViewProfile,
    SignOut,
}
