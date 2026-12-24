mod catalog;
mod install;

pub use catalog::{Voice, find, voices};
pub use install::{InstallError, InstalledVoice, VoiceInstall, installed};
