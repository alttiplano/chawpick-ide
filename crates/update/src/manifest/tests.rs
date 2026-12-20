use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::tests::metadata;
use crate::transfer::{self, Source};

const DEB: Request = Request::V2 {
    os: "linux",
    arch: "x86_64",
    format: "deb",
};

#[test]
fn schema_and_target_are_bound_to_the_request() {
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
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
                        "https://github.com/alttiplano/chawpick-ide/releases/download/v0.1.0/{}",
                        self.package
                    )
                );
                self.package
            }
        };
        let file = std::fs::File::open(self.folder.join(name)).unwrap();
        assert!(file.metadata().unwrap().len() <= limit);
        Ok(Box::new(file))
    }
}

#[test]
#[ignore = "requires Python and OpenSSL 3"]
fn openssl_joint_rehearsal() {
    use sha2::{Digest, Sha256};
    let folder = tempfile::tempdir().unwrap();
    let targets = targets().unwrap();
    let filename = |t: &Target| format!("chawpick-ide-0.1.0-{}-{}.{}", t.os, t.arch, t.extension);
    for target in &targets {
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
sys.path.insert(0, "scripts")
import release_assets
sys.stdout.buffer.write(release_assets.rehearse_both(Path(sys.argv[1]), "0.1.0"))
"#,
        ])
        .arg(folder.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout.len(), 44);
    let key = output.stdout[12..].try_into().unwrap();
    let stop = AtomicBool::new(false);
    let mut compared = 0;
    for target in &targets {
        let request = Request::V2 {
            os: target.os,
            arch: target.arch,
            format: target.format,
        };
        let name = filename(target);
        let source = LocalRelease {
            folder: folder.path(),
            package: &name,
        };
        let offer = transfer::discover(&source, &[key], "0.0.1", request, &stop)
            .unwrap()
            .unwrap();
        assert_eq!(offer.version, "0.1.0");
        assert_eq!(offer.size, name.len() as u64);
        assert_eq!(offer.hash.as_slice(), Sha256::digest(name.as_bytes()).as_slice());
        let mut bytes = Vec::new();
        transfer::download_into(&source, &offer, &stop, |_| {}, &mut bytes).unwrap();
        assert_eq!(bytes, name.as_bytes());

        let format = match target.identity() {
            ("linux", "x86_64", "deb") => Format::Deb,
            ("linux", "x86_64", "appimage") => Format::AppImage,
            _ => continue,
        };
        crate::tests::assert_published_offer(folder.path(), key, format, &offer);
        compared += 1;
    }
    assert_eq!(compared, 2);
}
