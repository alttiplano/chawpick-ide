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
            "8b0a89c84b89ee299b9397406afb6a4354cd7055fd5b2eb76ecf13c36ba17c51",
        ),
        "x86_64-pc-windows-msvc" => (
            "windows-x86_64-msvc",
            "93006d267c240756f37a01fa14e43719e99600a6ef22e3dab13d9d10b94e12dc",
        ),
        "aarch64-pc-windows-msvc" => (
            "windows-aarch64-msvc",
            "36fc8ba6026514e73efb98b23189a163b4e8dac530d9cc0c2c1312f257f6c99d",
        ),
        "x86_64-apple-darwin" => (
            "macos-x86_64",
            "e0f2f91dfe7d8f4a4582263b63a9b97263a3d46c25f04742e53c8a5fab027da2",
        ),
        "aarch64-apple-darwin" => (
            "macos-aarch64",
            "d988111251ec80df234bb78d4cbebdb6d71e7d707d27667113567d9a114fc758",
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
