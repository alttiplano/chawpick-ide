//! Compile-time access to the workspace's bundled artwork and audio.

include!(concat!(env!("OUT_DIR"), "/root.rs"));

/// Embed an SVG under `assets/icons/` as UTF-8 text.
#[macro_export]
macro_rules! icon {
    ($path:expr) => {
        include_str!(concat!($crate::__asset_root!(), "/icons/", $path))
    };
}

/// Embed a file under `assets/app-icon/` as bytes, including SVGs used by desktop integration.
#[macro_export]
macro_rules! app_icon {
    ($path:literal) => {
        include_bytes!(concat!($crate::__asset_root!(), "/app-icon/", $path))
    };
}

/// Embed an encoded image under `assets/images/` as bytes.
#[macro_export]
macro_rules! image_asset {
    ($path:literal) => {
        include_bytes!(concat!($crate::__asset_root!(), "/images/", $path))
    };
}

/// Embed an encoded sound under `assets/audio/` as bytes.
#[macro_export]
macro_rules! audio {
    ($path:literal) => {
        include_bytes!(concat!($crate::__asset_root!(), "/audio/", $path))
    };
}
