use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};

use super::*;
use crate::tests::{metadata, metadata_v2};
use crate::transfer::{self, Source};

const DEB: Request = Request::V2 {
    os: "linux",
    arch: "x86_64",
    format: "deb",
};

#[test]
fn schema_and_target_are_bound_to_the_request() {
    let key = Ed25519KeyPair::generate().unwrap();
    let public = key.public_key().as_ref().try_into().unwrap();
    let check = |data: &[u8], request| verify(data, key.sign(data).as_ref(), &[public], "0.0.1", request);
    let mut manifest = metadata("0.1.0");
    assert!(matches!(
        check(&manifest.to_string().into_bytes(), DEB),
        Err(Error::Invalid)
    ));
    manifest["schema"] = 2.into();
    let data = manifest.to_string().into_bytes();
    assert!(matches!(check(&data, DEB), Ok(Some(_))));
    assert!(matches!(check(&data, Format::Deb.into()), Err(Error::Invalid)));
    let arm = Request::V2 {
        os: "linux",
        arch: "aarch64",
        format: "deb",
    };
    assert!(matches!(check(&data, arm), Err(Error::Unsupported)));
    let mut altered = data.clone();
    altered.push(b' ');
    assert!(matches!(
        verify(&altered, key.sign(&data).as_ref(), &[public], "0.0.1", DEB),
        Err(Error::Signature)
    ));
    let duplicate = manifest["packages"][1].clone();
    manifest["packages"].as_array_mut().unwrap().push(duplicate);
    assert!(matches!(
        check(&manifest.to_string().into_bytes(), DEB),
        Err(Error::Invalid)
    ));
}

struct LocalRelease<'a> {
    version: &'a str,
    folder: &'a Path,
    package: &'a str,
}

impl Source for LocalRelease<'_> {
    fn get(&self, url: &str, limit: u64) -> Result<Box<dyn Read>> {
        let name = match url {
            "https://github.com/alttiplano/chawpick-ide/releases/latest/download/update-v2.json" => "update-v2.json",
            "https://github.com/alttiplano/chawpick-ide/releases/latest/download/update-v2.json.sig" => {
                "update-v2.json.sig"
            }
            _ => {
                assert_eq!(
                    url,
                    format!(
                        "https://github.com/alttiplano/chawpick-ide/releases/download/v{}/{}",
                        self.version, self.package
                    )
                );
                self.package
            }
        };
        let file = std::fs::File::open(self.folder.join(name)).map_err(|_| Error::Network)?;
        assert!(file.metadata().unwrap().len() <= limit);
        Ok(Box::new(file))
    }
}

#[test]
fn signed_v2_requires_both_legacy_formats_and_a_newer_version() {
    let key = Ed25519KeyPair::generate().unwrap();
    let public = key.public_key().as_ref().try_into().unwrap();
    let manifest = metadata_v2("0.0.10");
    let check = |value: &serde_json::Value, installed: &str| {
        let data = value.to_string().into_bytes();
        verify(&data, key.sign(&data).as_ref(), &[public], installed, DEB)
    };
    assert_eq!(check(&manifest, "0.0.9").unwrap().unwrap().version, "0.0.10");
    assert!(check(&manifest, "0.0.10").unwrap().is_none());
    assert!(matches!(check(&manifest, "0.1.0"), Err(Error::Invalid)));
    for index in 0..2 {
        let mut incomplete = manifest.clone();
        incomplete["packages"].as_array_mut().unwrap().remove(index);
        assert!(matches!(check(&incomplete, "0.0.1"), Err(Error::Invalid)));
    }
}

#[test]
fn v2_never_falls_back_after_missing_or_invalid_signatures() {
    let folder = tempfile::tempdir().unwrap();
    let source = LocalRelease {
        version: "0.1.0",
        folder: folder.path(),
        package: "unexpected",
    };
    let key = Ed25519KeyPair::generate().unwrap();
    let public = key.public_key().as_ref().try_into().unwrap();
    let data = metadata_v2("0.1.0").to_string().into_bytes();
    let signature = folder.path().join("update-v2.json.sig");
    std::fs::write(folder.path().join("update-v2.json"), &data).unwrap();
    let check = || transfer::discover(&source, &[public], "0.0.1", DEB, &AtomicBool::new(false));
    assert!(matches!(check(), Err(Error::Network)));
    let other = Ed25519KeyPair::generate().unwrap();
    std::fs::write(&signature, other.sign(&data).as_ref()).unwrap();
    assert!(matches!(check(), Err(Error::Signature)));
    std::fs::write(&signature, key.sign(&data).as_ref()).unwrap();
    assert!(matches!(check(), Ok(Some(_))));
}

#[test]
fn v2_failed_downloads_return_no_installable_file_and_can_retry() {
    let folder = tempfile::tempdir().unwrap();
    let source = LocalRelease {
        version: "0.1.0",
        folder: folder.path(),
        package: "chawpick-ide-0.1.0-linux-x86_64.deb",
    };
    let key = Ed25519KeyPair::generate().unwrap();
    let public = key.public_key().as_ref().try_into().unwrap();
    let data = metadata_v2("0.1.0").to_string().into_bytes();
    let offer = verify(&data, key.sign(&data).as_ref(), &[public], "0.0.1", DEB)
        .unwrap()
        .unwrap();
    let stop = AtomicBool::new(false);
    let download = || transfer::download_deb(&source, &offer, &stop, |_| {});
    let path = folder.path().join(source.package);
    assert_eq!(download().unwrap_err(), Error::Network);
    for payload in ["ab", "abd"] {
        std::fs::write(&path, payload).unwrap();
        assert_eq!(download().unwrap_err(), Error::Invalid);
    }
    std::fs::write(&path, b"abc").unwrap();
    assert_eq!(
        download().unwrap().metadata().unwrap().len(),
        offer.proof.len() as u64 + offer.size
    );
}

#[test]
#[ignore = "requires Python and OpenSSL 3"]
fn openssl_joint_rehearsal() {
    rehearse("linux-x64", "0.0.1", "0.0.2", |t| t.os == "linux" && t.arch == "x86_64");
    let x64 = |t: &Target| matches!(t.os, "linux" | "windows") && t.arch == "x86_64";
    rehearse("linux-windows-x64", "0.0.1", "0.0.2", x64);
    rehearse("linux-windows-x64", "0.0.2", "0.0.3", x64);
    for (installed, version) in [("0.0.1", "0.0.2"), ("0.0.2", "0.0.3")] {
        rehearse("linux-windows", installed, version, |t| t.os != "macos");
        rehearse("all", installed, version, |_| true);
    }
    for installed in ["0.0.1", "0.0.2", "0.0.3"] {
        rehearse("linux-windows", installed, "0.1.0", |t| {
            matches!(t.os, "linux" | "windows")
        });
        rehearse("all", installed, "0.1.0", |_| true);
    }
}

fn rehearse(profile: &str, installed: &str, version: &str, enabled: fn(&Target) -> bool) {
    let folder = tempfile::tempdir().unwrap();
    let targets = targets().unwrap();
    let filename = |t: &Target| format!("chawpick-ide-{version}-{}-{}.{}", t.os, t.arch, t.extension);
    for target in targets.iter().filter(|t| enabled(t)) {
        let name = filename(target);
        std::fs::write(folder.path().join(&name), name.as_bytes()).unwrap();
    }
    let output = std::process::Command::new("python3")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args([
            "-B",
            "-c",
            r#"
import sys
from pathlib import Path
from scripts.release import release_assets
sys.stdout.buffer.write(release_assets.rehearse_both(Path(sys.argv[1]), sys.argv[3], sys.argv[2]))
"#,
        ])
        .arg(folder.path())
        .arg(profile)
        .arg(version)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    verify_set(folder.path(), &output.stdout, installed, version, enabled, true);
}

#[test]
#[ignore = "requires native packages and a disposable public key"]
fn combined_native_packages() {
    let path = std::env::var_os("REHEARSAL_FOLDER").unwrap();
    let folder = Path::new(&path);
    let public = std::fs::read(folder.join("public.der")).unwrap();
    let enabled: fn(&Target) -> bool = match std::env::var("PROFILE").unwrap().as_str() {
        "linux-windows-x64" => |t| matches!(t.os, "linux" | "windows") && t.arch == "x86_64",
        "linux-windows" => |t| t.os != "macos",
        "all" => |_| true,
        _ => panic!("Invalid rehearsal profile"),
    };
    // The current workspace may still be v0.0.1. Never relabel a real installer.
    let version = env!("CARGO_PKG_VERSION");
    let installed = if version == "0.0.1" { "0.0.0" } else { "0.0.1" };
    verify_set(folder, &public, installed, version, enabled, false);
}

fn verify_set(
    folder: &Path,
    public: &[u8],
    installed: &str,
    version: &str,
    enabled: fn(&Target) -> bool,
    fixture: bool,
) {
    assert_eq!(public.len(), 44);
    let key = public[12..].try_into().unwrap();
    let targets = targets().unwrap();
    let stop = AtomicBool::new(false);
    let mut compared = 0;
    for target in &targets {
        let request = Request::V2 {
            os: target.os,
            arch: target.arch,
            format: target.format,
        };
        let name = format!(
            "chawpick-ide-{version}-{}-{}.{}",
            target.os, target.arch, target.extension
        );
        let source = LocalRelease {
            version,
            folder,
            package: &name,
        };
        let result = transfer::discover(&source, &[key], installed, request, &stop);
        if !enabled(target) {
            assert!(matches!(result, Err(Error::Unsupported)), "{name}");
            continue;
        }
        let offer = result.unwrap().unwrap();
        assert_eq!(offer.version, version);
        assert!(
            transfer::discover(&source, &[key], version, request, &stop)
                .unwrap()
                .is_none()
        );
        assert_eq!(offer.size, std::fs::metadata(folder.join(&name)).unwrap().len());
        if fixture {
            use sha2::{Digest, Sha256};
            assert_eq!(offer.hash.as_slice(), Sha256::digest(name.as_bytes()).as_slice());
            let mut bytes = Vec::new();
            transfer::download_into(&source, &offer, &stop, |_| {}, &mut bytes).unwrap();
            assert_eq!(bytes, name.as_bytes());
        } else {
            // Stream large native installers through the real size and SHA-256 checks.
            transfer::download_into(&source, &offer, &stop, |_| {}, &mut std::io::sink()).unwrap();
        }

        let format = match target.identity() {
            ("linux", "x86_64", "deb") => Format::Deb,
            ("linux", "x86_64", "appimage") => Format::AppImage,
            _ => continue,
        };
        crate::tests::assert_published_offer(folder, key, format, &offer, installed);
        compared += 1;
    }
    assert_eq!(compared, 2);
}

#[test]
fn native_requests_select_only_the_installed_cpu_and_format() {
    let key = Ed25519KeyPair::generate().unwrap();
    let public = key.public_key().as_ref().try_into().unwrap();
    let arch = std::env::consts::ARCH;
    let mut data = metadata("0.0.3");
    data["schema"] = 2.into();
    for target in targets().unwrap().iter().filter(|t| t.os != "linux") {
        let mut item = data["packages"][0].clone();
        item["os"] = target.os.into();
        item["arch"] = target.arch.into();
        item["format"] = target.format.into();
        item["filename"] = format!("chawpick-ide-0.0.3-{}-{}.{}", target.os, target.arch, target.extension).into();
        data["packages"].as_array_mut().unwrap().push(item);
    }
    for (format, os, ext) in [(Format::Exe, "windows", "exe"), (Format::Dmg, "macos", "dmg")] {
        let check = |value: &serde_json::Value| {
            let bytes = value.to_string().into_bytes();
            verify(&bytes, key.sign(&bytes).as_ref(), &[public], "0.0.2", format.request())
        };
        assert_eq!(format.request().filename(), "update-v2.json");
        assert!(
            check(&data)
                .unwrap()
                .unwrap()
                .url
                .ends_with(&format!("-{os}-{arch}.{ext}"))
        );
        let mut wrong_cpu = data.clone();
        wrong_cpu["packages"]
            .as_array_mut()
            .unwrap()
            .retain(|p| p["os"] != os || p["arch"] != arch);
        assert!(matches!(check(&wrong_cpu), Err(Error::Unsupported)));
    }
}
