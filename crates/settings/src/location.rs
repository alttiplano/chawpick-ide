//! Where the preferences file lives: the system's folder for each user's app settings.

#[cfg(not(target_os = "macos"))]
use std::ffi::OsString;
use std::path::PathBuf;

/// `<settings folder>/<app_id>/settings.json`, or `None` when the system names no such folder.
pub fn settings_file(app_id: &str) -> Option<PathBuf> {
    settings_folder().map(|folder| folder.join(app_id).join("settings.json"))
}

/// Linux and other Unix systems: `$XDG_CONFIG_HOME`, or else `~/.config`.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn settings_folder() -> Option<PathBuf> {
    absolute(std::env::var_os("XDG_CONFIG_HOME")).or_else(|| std::env::home_dir().map(|home| home.join(".config")))
}

/// macOS: `~/Library/Application Support`.
#[cfg(target_os = "macos")]
fn settings_folder() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join("Library").join("Application Support"))
}

/// Windows: `%LOCALAPPDATA%`, which stays on this computer.
#[cfg(target_os = "windows")]
fn settings_folder() -> Option<PathBuf> {
    absolute(std::env::var_os("LOCALAPPDATA"))
}

/// A folder from an environment variable, if it's absolute: the XDG rules say to ignore relative ones.
#[cfg(not(target_os = "macos"))]
fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn only_absolute_folders_count() {
        assert_eq!(absolute(None), None);
        assert_eq!(absolute(Some("relative/config".into())), None);
        let folder = std::env::temp_dir();
        assert_eq!(absolute(Some(folder.clone().into_os_string())), Some(folder));
    }
}
