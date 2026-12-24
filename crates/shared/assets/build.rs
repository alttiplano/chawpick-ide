use std::{env, fs, path::PathBuf};

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    // Track the absolute path so Cargo regenerates root.rs when a temporary
    // checkout disappears and the next installer build reuses its target directory.
    println!("cargo:rerun-if-changed={}", manifest.join("build.rs").display());

    // An env! call inside an exported macro would resolve against the caller's manifest.
    let root = manifest.ancestors().nth(3).unwrap().join("assets");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("root.rs"),
        format!(
            "#[doc(hidden)] #[macro_export] macro_rules! __asset_root {{ () => {{ {:?} }}; }}",
            root.to_str().expect("The asset path must be UTF-8")
        ),
    )
    .unwrap();
}
