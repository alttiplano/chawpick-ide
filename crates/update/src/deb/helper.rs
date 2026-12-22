use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

use super::{DEPENDENCIES, INVALID, LOCKED, REPAIR, STORAGE, command, installed};
use crate::{Format, installation::DEB_ARCH, manifest};
use sha2::{Digest, Sha256};

fn protected_copy(mut input: impl Read, path: &Path, keys: &[[u8; 32]], current: &str) -> Result<String, i32> {
    let mut len = [0; 4];
    input.read_exact(&mut len).map_err(|_| INVALID)?;
    let len = u32::from_be_bytes(len);
    if len == 0 || u64::from(len) > manifest::MAX_METADATA {
        return Err(INVALID);
    }
    let mut data = vec![0; len as usize];
    let mut signature = [0; 64];
    input.read_exact(&mut data).map_err(|_| INVALID)?;
    input.read_exact(&mut signature).map_err(|_| INVALID)?;
    let offer = manifest::verify(&data, &signature, keys, current, Format::Deb.request())
        .map_err(|_| INVALID)?
        .ok_or(INVALID)?;
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .read(true)
        .open(path)
        .map_err(|_| STORAGE)?;
    if std::io::copy(&mut input.take(offer.size + 1), &mut file).map_err(|_| STORAGE)? != offer.size {
        return Err(INVALID);
    }
    file.sync_all().map_err(|_| STORAGE)?;
    file.rewind().map_err(|_| STORAGE)?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|_| STORAGE)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if hash.finalize().as_slice() != offer.hash {
        return Err(INVALID);
    }
    drop(file);
    for (field, expected) in [
        ("Package", app_brand::MACHINE_NAME),
        ("Version", &offer.version),
        ("Architecture", DEB_ARCH),
    ] {
        let out = command("/usr/bin/dpkg-deb")
            .arg("--field")
            .arg(path)
            .arg(field)
            .output()
            .map_err(|_| INVALID)?;
        if !out.status.success() || out.stdout != format!("{expected}\n").as_bytes() {
            return Err(INVALID);
        }
    }
    Ok(offer.version)
}

fn transaction() -> Result<(), i32> {
    if !rustix::process::geteuid().is_root()
        || std::env::args_os().len() != 1
        || !super::owned_files()
        || !installed(app_brand::VERSION)
    {
        return Err(REPAIR);
    }
    let stdin = std::io::stdin();
    let stat = rustix::fs::fstat(&stdin).map_err(|_| INVALID)?;
    if !rustix::fs::FileType::from_raw_mode(stat.st_mode).is_file() {
        return Err(INVALID);
    }
    let dir = tempfile::Builder::new()
        .prefix("chawpick-")
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in("/var/cache")
        .map_err(|_| STORAGE)?;
    let path = dir.path().join("update.deb");
    let target = protected_copy(stdin.lock(), &path, crate::TRUSTED_KEYS, app_brand::VERSION)?;
    if !installed(app_brand::VERSION) {
        return Err(REPAIR);
    }
    let output = command("/usr/bin/apt-get")
        .args([
            "-y",
            "--no-remove",
            "--only-upgrade",
            "--no-install-recommends",
            "-o",
            "DPkg::Lock::Timeout=0",
            "-o",
            "Dir::Etc::sourcelist=/dev/null",
            "-o",
            "Dir::Etc::sourceparts=-",
            "install",
        ])
        .arg(&path)
        .output()
        .map_err(|_| REPAIR)?;
    if output.status.success() && installed(&target) {
        return Ok(());
    }
    if !installed(app_brand::VERSION) {
        return Err(REPAIR);
    }
    let message = String::from_utf8_lossy(&output.stderr);
    if message.contains("Could not get lock") || message.contains("Unable to acquire") {
        Err(LOCKED)
    } else if message.contains("dependencies") || message.contains("Depends:") {
        Err(DEPENDENCIES)
    } else {
        Err(REPAIR)
    }
}

pub fn run_deb_helper() -> std::process::ExitCode {
    std::process::ExitCode::from(transaction().err().unwrap_or(0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
    use std::fs;

    fn request(name: &str, version: &str, arch: &str) -> (Vec<u8>, [u8; 32]) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("DEBIAN")).unwrap();
        fs::write(root.join("DEBIAN/control"), format!("Package: {name}\nVersion: {version}\nArchitecture: {arch}\nMaintainer: Test <test@example.org>\nDescription: fixture\n")).unwrap();
        let path = dir.path().join("test.deb");
        assert!(
            command("/usr/bin/dpkg-deb")
                .args(["--build", "--root-owner-group"])
                .arg(root)
                .arg(&path)
                .output()
                .unwrap()
                .status
                .success()
        );
        let package = fs::read(path).unwrap();
        let mut data = crate::tests::native_metadata("0.0.2");
        let hash = Sha256::digest(&package)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let deb = data["packages"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["arch"] == std::env::consts::ARCH && p["format"] == "deb")
            .unwrap();
        deb["sha256"] = hash.into();
        deb["size"] = package.len().into();
        let data = data.to_string();
        let key = Ed25519KeyPair::generate().unwrap();
        let signature = key.sign(data.as_bytes());
        let input = [
            &(data.len() as u32).to_be_bytes()[..],
            data.as_bytes(),
            signature.as_ref(),
            &package,
        ]
        .concat();
        (input, key.public_key().as_ref().try_into().unwrap())
    }

    fn verify(input: &[u8], key: [u8; 32], current: &str) -> Result<String, i32> {
        let dir = tempfile::tempdir().unwrap();
        protected_copy(input, &dir.path().join("copy.deb"), &[key], current)
    }

    #[test]
    fn only_accepts_the_complete_signed_upgrade() {
        let (mut bytes, key) = request("chawpick-ide", "0.0.2", DEB_ARCH);
        assert_eq!(verify(&bytes, key, "0.0.1").as_deref(), Ok("0.0.2"));
        assert_eq!(verify(&bytes, key, "0.0.2"), Err(INVALID));
        assert_eq!(verify(&bytes, [0; 32], "0.0.1"), Err(INVALID));
        assert_eq!(verify(&bytes[..bytes.len() - 1], key, "0.0.1"), Err(INVALID));
        bytes.push(0);
        assert_eq!(verify(&bytes, key, "0.0.1"), Err(INVALID));
        bytes.pop();
        *bytes.last_mut().unwrap() ^= 1;
        assert_eq!(verify(&bytes, key, "0.0.1"), Err(INVALID));
    }

    #[test]
    fn signed_packages_must_match_the_manifest() {
        for (name, version, arch) in [
            ("other", "0.0.2", DEB_ARCH),
            ("chawpick-ide", "0.0.3", DEB_ARCH),
            (
                "chawpick-ide",
                "0.0.2",
                if DEB_ARCH == "arm64" { "amd64" } else { "arm64" },
            ),
        ] {
            let (bytes, key) = request(name, version, arch);
            assert_eq!(verify(&bytes, key, "0.0.1"), Err(INVALID));
        }
    }

    #[test]
    #[ignore = "requires an isolated signed DEB release"]
    fn packaged_deb() {
        use crate::{Backend, Client, Status, rehearsal::Release};
        use std::sync::{Arc, atomic::Ordering, mpsc};
        use std::time::{Duration, SystemTime};
        let release = Arc::new(Release::load(Format::Deb));
        let (tx, rx) = mpsc::channel();
        let mut client = Client::new(Some(Format::Deb), move || {
            let _ = tx.send(());
        });
        client.backend = Arc::new(Backend {
            source: Box::new(release.clone()),
            keys: vec![release.key],
            eligible: |format| format == Format::Deb,
            installed: app_brand::VERSION,
        });
        let settle = |client: &mut Client| {
            while client.task.is_some() {
                rx.recv_timeout(Duration::from_secs(30)).unwrap();
                client.poll(SystemTime::now());
            }
        };
        client.check(SystemTime::now());
        settle(&mut client);
        assert_eq!(client.status(), Status::Available);
        assert_eq!(client.version(), Some(release.version.as_str()));
        assert_eq!(release.requests.load(Ordering::Relaxed), 0);
        client.accept();
        client.accept();
        settle(&mut client);
        assert_eq!(client.status(), Status::Verified);
        assert_eq!(release.requests.load(Ordering::Relaxed), 1);
        let mut input = client.verified.take().unwrap();
        input.rewind().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let version = protected_copy(
            &mut input,
            &dir.path().join("verified.deb"),
            &[release.key],
            app_brand::VERSION,
        )
        .unwrap();
        assert_eq!(version, release.version);
        input.rewind().unwrap();
        let mut output = File::create_new(release.folder.join("request")).unwrap();
        std::io::copy(&mut input, &mut output).unwrap();
    }
}
