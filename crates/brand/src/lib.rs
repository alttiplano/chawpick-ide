//! The product's name, identifiers, version and website.
//! This is the only place in the code where the name is written.

/// Shown to people: window title, dock and app menu, About, update dialog.
/// After changing it, run `scripts/install-desktop.sh` so the Linux dock shows it too.
pub const DISPLAY_NAME: &str = "Chawpick IDE";

/// Used by machines: binary, package and .desktop file name.
pub const MACHINE_NAME: &str = "chawpick-ide";

/// Where releases are published, as `owner/repo` on GitHub.
pub const GITHUB_REPO: &str = "alttiplano/chawpick-ide";

/// The version from the workspace `Cargo.toml`, filled in at compile time.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where people sign in and have their profile. Read it through [`web_origin`].
const WEB_ORIGIN: &str = "https://chawpick.com";

/// The website the app signs in with, without a trailing slash.
/// Debug builds can use a local copy of the web: `APP_WEB_URL=http://localhost:3000 cargo run`.
/// Release builds never read that variable.
pub fn web_origin() -> String {
    if cfg!(debug_assertions)
        && let Ok(origin) = std::env::var("APP_WEB_URL")
        && !origin.trim().is_empty()
    {
        return origin.trim().trim_end_matches('/').to_owned();
    }
    WEB_ORIGIN.to_owned()
}
