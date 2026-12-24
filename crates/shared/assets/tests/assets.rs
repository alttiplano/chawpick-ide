use std::{fs, path::Path};

use app_assets::{app_icon, audio, icon, image_asset};

fn source(path: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
    fs::read(root.join(path)).unwrap()
}

#[test]
fn ui_icons_are_text_and_desktop_icons_are_bytes() {
    const LOGO: &str = icon!("chawpick.svg");
    const WORDMARK: &str = icon!(concat!("layout/icons-title-bar/", "chawpick-txt.svg"));
    const DESKTOP: &[u8] = app_icon!("app-icon.svg");
    assert_eq!(LOGO.as_bytes(), source("icons/chawpick.svg"));
    assert_eq!(
        WORDMARK.as_bytes(),
        source("icons/layout/icons-title-bar/chawpick-txt.svg")
    );
    assert_eq!(DESKTOP, source("app-icon/app-icon.svg"));
}

#[test]
fn binary_assets_preserve_the_encoded_files() {
    const PNG: &[u8] = app_icon!("hicolor/64x64/apps/chawpick-ide.png");
    const MODELS: &[u8] = image_asset!("get-started/models.png");
    const PREVIEW: &[u8] = audio!("previews/zh-CN/haiyue.ogg");
    assert_eq!(PNG, source("app-icon/hicolor/64x64/apps/chawpick-ide.png"));
    assert_eq!(MODELS, source("images/get-started/models.png"));
    assert_eq!(PREVIEW, source("audio/previews/zh-CN/haiyue.ogg"));
}
