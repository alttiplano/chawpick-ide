use app_update::Format;

pub(super) fn current() -> Option<Format> {
    detect(
        option_env!("CHAWPICK_PACKAGE"),
        std::env::consts::OS,
        !cfg!(debug_assertions),
    )
}

fn detect(marker: Option<&str>, os: &str, release: bool) -> Option<Format> {
    match (release, os, marker) {
        (true, "linux", Some("appimage")) => Some(Format::AppImage),
        (true, "linux", Some("deb")) => Some(Format::Deb),
        (true, "windows", Some("exe")) => Some(Format::Exe),
        (true, "macos", Some("dmg")) => Some(Format::Dmg),
        _ => None,
    }
}

// Packaging scripts check this label in the executable's --version output.
pub(super) fn label(format: Option<Format>) -> &'static str {
    match format {
        Some(Format::AppImage) => "appimage",
        Some(Format::Deb) => "deb",
        Some(Format::Exe) => "exe",
        Some(Format::Dmg) => "dmg",
        None => "unpackaged",
    }
}

pub(super) fn for_updates(format: Option<Format>, arch: &str) -> Option<Format> {
    format.filter(|_| matches!(arch, "x86_64" | "aarch64"))
}

#[cfg(test)]
mod tests {
    use super::{Format, detect, for_updates, label};

    #[test]
    fn release_packages_keep_their_label_and_select_updates_on_supported_cpus() {
        for (os, marker, expected) in [
            ("linux", "appimage", Format::AppImage),
            ("linux", "deb", Format::Deb),
            ("windows", "exe", Format::Exe),
            ("macos", "dmg", Format::Dmg),
        ] {
            let format = detect(Some(marker), os, true);
            assert_eq!(format, Some(expected));
            assert_eq!(label(format), marker);
            for arch in ["x86_64", "aarch64"] {
                assert_eq!(for_updates(format, arch), Some(expected));
            }
            assert_eq!(for_updates(format, "arm"), None);
        }
    }

    #[test]
    fn debug_builds_and_mismatched_platforms_ignore_package_markers() {
        for os in ["linux", "windows", "macos"] {
            for marker in ["appimage", "deb", "exe", "dmg"] {
                assert_eq!(detect(Some(marker), os, false), None);
                if !matches!(
                    (os, marker),
                    ("linux", "appimage" | "deb") | ("windows", "exe") | ("macos", "dmg")
                ) {
                    assert_eq!(detect(Some(marker), os, true), None);
                }
            }
        }
    }

    #[test]
    fn unmarked_and_unknown_builds_have_no_update_format() {
        for marker in [None, Some("unknown")] {
            let format = detect(marker, "linux", true);
            assert_eq!(label(format), "unpackaged");
            assert_eq!(for_updates(format, "x86_64"), None);
        }
    }
}
