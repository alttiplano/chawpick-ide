#[cfg(not(target_os = "macos"))]
use std::ffi::OsString;
use std::path::PathBuf;

pub(super) fn settings_file(app_id: &str) -> Option<PathBuf> {
    settings_folder().map(|folder| folder.join(app_id).join(crate::file::profile::DEVICE))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn settings_folder() -> Option<PathBuf> {
    absolute(std::env::var_os("XDG_CONFIG_HOME")).or_else(|| std::env::home_dir().map(|home| home.join(".config")))
}

#[cfg(target_os = "macos")]
fn settings_folder() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join("Library").join("Application Support"))
}

#[cfg(target_os = "windows")]
fn settings_folder() -> Option<PathBuf> {
    absolute(std::env::var_os("LOCALAPPDATA"))
}

// XDG requires relative configuration paths to be ignored.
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
