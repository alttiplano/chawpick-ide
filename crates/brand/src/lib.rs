pub const DISPLAY_NAME: &str = "Chawpick IDE";

/// Keep the executable, desktop entry and icon filename in sync with this ID.
pub const MACHINE_NAME: &str = "chawpick-ide";

pub const GITHUB_REPO: &str = "alttiplano/chawpick-ide";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const ASSET_ORIGIN: &str = "https://assets.chawpick.com";

/// Public profile photos share the website's Supabase storage project.
pub const AVATAR_ORIGIN: &str = "https://ibibfgbdnacixcvfvhqu.supabase.co";

const WEB_ORIGIN: &str = "https://chawpick.com";

/// Sign-in origin without a trailing slash. Only debug builds honor `APP_WEB_URL`.
pub fn web_origin() -> String {
    if cfg!(debug_assertions)
        && let Ok(origin) = std::env::var("APP_WEB_URL")
        && !origin.trim().is_empty()
    {
        return origin.trim().trim_end_matches('/').to_owned();
    }
    WEB_ORIGIN.to_owned()
}
