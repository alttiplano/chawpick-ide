use std::{env, fs, path::PathBuf};

use sha2::{Digest, Sha256};

// Only embed the catalog for Cargo's target, even when the host CPU differs.
fn main() {
    println!("cargo:rerun-if-env-changed=CHAWPICK_VOICE_CATALOGS");
    let target = env::var("TARGET").unwrap();
    let (platform, hash) = match target.as_str() {
        "x86_64-unknown-linux-gnu" => ("linux-x86_64-gnu", ""),
        "aarch64-unknown-linux-gnu" => (
            "linux-aarch64-gnu",
            "cc805943938946a39710ea160b22563129fd002016cf1a5f19f1eeb4be881cb9",
        ),
        "x86_64-pc-windows-msvc" => (
            "windows-x86_64-msvc",
            "93006d267c240756f37a01fa14e43719e99600a6ef22e3dab13d9d10b94e12dc",
        ),
        "aarch64-pc-windows-msvc" => (
            "windows-aarch64-msvc",
            "696f26d6380a9a3b87e0d138c2ddc4b9b0b45e613754a1220d7471b11f119522",
        ),
        "x86_64-apple-darwin" => (
            "macos-x86_64",
            "40bd9cb2ce16725041747e2209ab1ef4b8cd21145f55c19fb593d3cb9d733f76",
        ),
        "aarch64-apple-darwin" => (
            "macos-aarch64",
            "865fa40e876ce6b3a815e9c8f634dfbd9d74ffd622fbe0babb208329f39f6695",
        ),
        _ => ("", ""),
    };
    println!("cargo:rustc-env=VOICE_PLATFORM={platform}");
    let source = match platform {
        "linux-x86_64-gnu" => Some(PathBuf::from("src/install/catalog.json")),
        "" => None,
        _ => env::var_os("CHAWPICK_VOICE_CATALOGS").map(|root| PathBuf::from(root).join(platform).join("catalog.json")),
    };
    let bytes = match source {
        Some(path) => {
            println!("cargo:rerun-if-changed={}", path.display());
            let data = fs::read(&path).unwrap_or_else(|err| panic!("Cannot read {}: {err}", path.display()));
            if !hash.is_empty() {
                assert_eq!(
                    Sha256::digest(&data)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>(),
                    hash,
                    "Unreviewed {platform} catalog"
                );
            }
            data
        }
        None => {
            if !platform.is_empty() {
                println!("cargo:warning=Set CHAWPICK_VOICE_CATALOGS to enable voice installation for {platform}");
            }
            Vec::new()
        }
    };
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("catalog.json"),
        bytes,
    )
    .unwrap();
}
