mod catalog;
mod install;
mod list;

pub use catalog::{Voice, find, voices};
pub use install::{InstallError, InstalledVoice, VoiceInstall, installed};
pub use list::{InstalledChoices, InstalledList};
