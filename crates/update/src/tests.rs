use std::io::{Cursor, Read};
use std::sync::Mutex;

use super::*;
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use transfer::Source;

// Unmodified crates/update/src/manifest.rs from v0.0.1 (f895b2aa).
// Keep the published reader independent of future schema changes.
mod manifest_v001;

const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

pub(super) fn metadata(version: &str) -> Value {
    let entry = |format: &str, ext: &str| {
        json!({
            "os":"linux","arch":"x86_64","format":format,"size":3,"sha256":HASH,
            "filename":format!("chawpick-ide-{version}-linux-x86_64.{ext}")
        })
    };
    json!({"schema":1,"product":"chawpick-ide","channel":"stable","version":version,
        "tag":format!("v{version}"), "packages":[entry("deb","deb"),entry("appimage","AppImage")]})
}

pub(super) fn metadata_v2(version: &str) -> Value {
    let mut data = metadata(version);
    data["schema"] = 2.into();
    data["packages"].as_array_mut().unwrap().push(json!({
        "os": "windows", "arch": "aarch64", "format": "exe", "size": 3, "sha256": HASH,
        "filename": format!("chawpick-ide-{version}-windows-aarch64.exe")
    }));
    data
}

pub(super) fn native_metadata(version: &str) -> Value {
    let mut data = metadata_v2(version);
    for (format, ext) in [("deb", "deb"), ("appimage", "AppImage")] {
        data["packages"].as_array_mut().unwrap().push(json!({
            "os":"linux","arch":"aarch64","format":format,"size":3,"sha256":HASH,
            "filename":format!("chawpick-ide-{version}-linux-aarch64.{ext}")
        }));
    }
    data
}

struct Fixture {
    requests: Mutex<Vec<String>>,
    key: Ed25519KeyPair,
    data: Vec<u8>,
    package: Vec<u8>,
    race: bool,
}

impl Fixture {
    fn new() -> Self {
        Self {
            requests: Mutex::default(),
            key: Ed25519KeyPair::generate().unwrap(),
            data: metadata("0.0.10").to_string().into_bytes(),
            package: b"abc".to_vec(),
            race: false,
        }
    }
    fn public(&self) -> [u8; 32] {
        self.key.public_key().as_ref().try_into().unwrap()
    }
    fn offer(&self, format: Format, installed: &str) -> Result<Option<Offer>> {
        manifest::verify(
            &self.data,
            self.key.sign(&self.data).as_ref(),
            &[self.public()],
            installed,
            format,
        )
    }
}

impl Source for Arc<Fixture> {
    fn get(&self, url: &str, _: u64) -> Result<Box<dyn Read>> {
        let mut requests = self.requests.lock().unwrap();
        requests.push(url.to_owned());
        let data = if url.ends_with("update.json") || url.ends_with("update-v2.json") {
            self.data.clone()
        } else if url.ends_with("update.json.sig") || url.ends_with("update-v2.json.sig") {
            if self.race && requests.len() == 2 {
                vec![0; 64]
            } else {
                self.key.sign(&self.data).as_ref().to_vec()
            }
        } else {
            self.package.clone()
        };
        Ok(Box::new(Cursor::new(data)))
    }
}

#[test]
fn schedule_wake_manual_coalescing_and_consent() {
    let fixture = Arc::new(Fixture {
        data: native_metadata("0.0.10").to_string().into_bytes(),
        ..Fixture::new()
    });
    let (tx, rx) = mpsc::channel();
    let mut client = Client::new(Some(Format::Deb), move || {
        let _ = tx.send(());
    });
    client.backend = Arc::new(Backend {
        source: Box::new(fixture.clone()),
        keys: vec![fixture.public()],
        eligible: |_| true,
        installed: "0.0.1",
    });
    let settle = |client: &mut Client, now| {
        while client.task.is_some() {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            client.poll(now);
        }
    };
    let count = || fixture.requests.lock().unwrap().len();
    let start = SystemTime::UNIX_EPOCH;
    assert_eq!(client.poll(start), None);
    client.check(start);
    client.accept();
    settle(&mut client, start);
    assert_eq!(client.status(), Status::Available);
    assert_eq!(client.version(), Some("0.0.10"));
    assert_eq!(client.poll(start), Some(INTERVAL));
    assert_eq!(
        client.poll(start + INTERVAL - Duration::from_secs(1)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(count(), 2);
    for (i, now) in [start + INTERVAL, start + INTERVAL * 6].into_iter().enumerate() {
        client.poll(now);
        settle(&mut client, now);
        assert_eq!(client.poll(now), Some(INTERVAL));
        assert_eq!(count(), 4 + i * 2);
    }
    let manual = start + INTERVAL * 6 + Duration::from_secs(42);
    client.check(manual);
    client.check(manual);
    settle(&mut client, manual);
    assert_eq!(client.poll(manual), Some(INTERVAL));
    assert_eq!(count(), 8);
    assert!(
        fixture
            .requests
            .lock()
            .unwrap()
            .iter()
            .all(|url| url.contains("/latest/download/update-v2.json"))
    );
    client.accept();
    client.accept();
    client.check(manual);
    settle(&mut client, manual);
    assert_eq!(count(), 9);
    assert!(fixture.requests.lock().unwrap().last().unwrap().ends_with(&format!(
        "/v0.0.10/chawpick-ide-0.0.10-linux-{}.deb",
        std::env::consts::ARCH
    )));
    assert_eq!(client.status(), Status::Verified);
    assert_eq!(client.poll(manual), None);
    client.cancel();
    assert_eq!(client.status(), Status::Available);
    assert!(client.verified.is_none());
    client.authorize();
    assert!(client.task.is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn appimage_without_a_live_mount_checks_for_updates_and_only_offers_signed_downloads() {
    let fixture = Arc::new(Fixture {
        data: native_metadata("0.0.10").to_string().into_bytes(),
        ..Fixture::new()
    });
    let backend = |installed, key| {
        Arc::new(Backend {
            source: Box::new(fixture.clone()),
            keys: vec![key],
            eligible: |format| cfg!(debug_assertions) || installation::can_check(format),
            installed,
        })
    };
    let (tx, rx) = mpsc::channel();
    let mut client = Client::new(Some(Format::AppImage), move || tx.send(()).unwrap());
    client.backend = backend("0.0.2", fixture.public());
    let settle = |client: &mut Client, now| {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(client.poll(now), Some(INTERVAL));
    };
    let url = format!(
        "https://github.com/{}/releases/download/v0.0.10/chawpick-ide-0.0.10-linux-{}.AppImage",
        app_brand::GITHUB_REPO,
        std::env::consts::ARCH
    );
    let start = SystemTime::UNIX_EPOCH;
    client.poll(start);
    settle(&mut client, start);
    assert!(matches!(client.status(), Status::ManualDownload(_)));
    assert_eq!(client.manual_download_url(), Some(url.as_str()));
    client.accept();
    assert!(client.task.is_none());

    client.poll(start + INTERVAL);
    assert_eq!(client.manual_download_url(), None);
    settle(&mut client, start + INTERVAL);
    assert_eq!(client.manual_download_url(), Some(url.as_str()));
    client.check(start + INTERVAL);
    settle(&mut client, start + INTERVAL);
    assert_eq!(client.version(), Some("0.0.10"));
    assert_eq!(client.manual_download_url(), Some(url.as_str()));
    assert_eq!(fixture.requests.lock().unwrap().len(), 6);

    client.backend = backend("0.0.10", fixture.public());
    client.check(start + INTERVAL);
    settle(&mut client, start + INTERVAL);
    assert_eq!(client.status(), Status::Current);
    assert_eq!(client.manual_download_url(), None);
    client.backend = backend("0.0.2", Fixture::new().public());
    client.check(start + INTERVAL);
    settle(&mut client, start + INTERVAL);
    assert_eq!(client.status(), Status::Failed(Error::Signature));
    assert_eq!(client.manual_download_url(), None);
    assert!(
        fixture
            .requests
            .lock()
            .unwrap()
            .iter()
            .all(|url| url.contains("/latest/download/update-v2.json"))
    );
}

#[cfg(target_os = "linux")]
#[test]
fn appimage_losing_eligibility_before_install_keeps_the_verified_offer() {
    let fixture = Arc::new(Fixture::new());
    let (tx, rx) = mpsc::channel();
    let mut client = Client::new(Some(Format::AppImage), move || tx.send(()).unwrap());
    client.backend = Arc::new(Backend {
        source: Box::new(fixture.clone()),
        keys: vec![fixture.public()],
        eligible: |_| true,
        installed: "0.0.2",
    });
    client.offer = fixture.offer(Format::AppImage, "0.0.2").unwrap();
    client.status = Status::Available;
    client.next = Some(SystemTime::UNIX_EPOCH + INTERVAL);
    assert_eq!(client.manual_download_url(), None);
    client.accept();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    client.poll(SystemTime::UNIX_EPOCH);
    assert!(matches!(client.status(), Status::ManualDownload(_)));
    assert!(client.manual_download_url().unwrap().ends_with(".AppImage"));
    assert!(fixture.requests.lock().unwrap().is_empty());
}

#[test]
fn only_compatible_signed_newer_releases_are_offered() {
    let mut fixture = Fixture::new();
    let offer = fixture.offer(Format::AppImage, "0.0.9").unwrap().unwrap();
    assert!(offer.url.ends_with(".AppImage"));
    assert!(offer.notes.ends_with("/tag/v0.0.10"));
    assert!(fixture.offer(Format::Deb, "0.0.10").unwrap().is_none());
    assert!(fixture.offer(Format::Deb, "0.1.0").is_err());
    let signature = fixture.key.sign(&fixture.data);
    fixture.data.push(b' ');
    assert!(matches!(
        manifest::verify(
            &fixture.data,
            signature.as_ref(),
            &[fixture.public()],
            "0.0.1",
            Format::Deb
        ),
        Err(Error::Signature)
    ));
    for (pointer, value) in [
        ("/schema", json!(2)),
        ("/product", json!("other")),
        ("/channel", json!("beta")),
        ("/tag", json!("v1.0.0")),
        ("/packages/0/arch", json!("arm64")),
        ("/packages/1/os", json!("other")),
        ("/packages/0/size", json!(0)),
        ("/packages/1/size", json!(536870913)),
        ("/packages/1/filename", json!("../other")),
        ("/packages/1/sha256", json!("bad")),
        ("/packages/1", metadata("0.0.10")["packages"][0].clone()),
    ] {
        let mut invalid = metadata("0.0.10");
        *invalid.pointer_mut(pointer).unwrap() = value;
        fixture.data = invalid.to_string().into_bytes();
        assert!(fixture.offer(Format::Deb, "0.0.1").is_err(), "{pointer}");
    }
    for version in ["0.0.2-beta", "0.1.0+build", "0.0.02", "2.0"] {
        fixture.data = metadata(version).to_string().into_bytes();
        assert!(fixture.offer(Format::Deb, "0.0.1").is_err());
    }
}

#[test]
fn change_between_latest_links_retries_the_whole_pair_once() {
    let fixture = Arc::new(Fixture {
        race: true,
        ..Fixture::new()
    });
    let check = |key| transfer::discover(&fixture, &[key], "0.0.1", Format::Deb, &AtomicBool::new(false));
    assert!(check(fixture.public()).unwrap().is_some());
    assert_eq!(fixture.requests.lock().unwrap().len(), 4);
    assert!(matches!(check([0; 32]), Err(Error::Signature)));
    assert_eq!(fixture.requests.lock().unwrap().len(), 8);
}

#[test]
fn canceled_short_long_or_modified_packages_do_not_survive() {
    let offer = Fixture::new().offer(Format::Deb, "0.0.1").unwrap().unwrap();
    for payload in ["ab", "abcd", "abd"] {
        let fixture = Arc::new(Fixture {
            package: payload.as_bytes().to_vec(),
            ..Fixture::new()
        });
        assert!(matches!(
            transfer::download_deb(&fixture, &offer, &AtomicBool::new(false), |_| {}),
            Err(Error::Invalid)
        ));
    }
    let fixture = Arc::new(Fixture::new());
    let stop = AtomicBool::new(true);
    assert!(matches!(
        transfer::download_deb(&fixture, &offer, &stop, |_| {}),
        Err(Error::Canceled)
    ));
    assert!(fixture.requests.lock().unwrap().is_empty());
    stop.store(false, Ordering::Release);
    assert!(matches!(
        transfer::download_deb(&fixture, &offer, &stop, |p| {
            assert_eq!(p, 100);
            stop.store(true, Ordering::Release)
        }),
        Err(Error::Canceled)
    ));
}

#[test]
fn no_network_or_idle_deadline_without_trust_or_package_identity() {
    for (format, reason) in [(None, Error::Unsupported), (Some(Format::Deb), Error::Unconfigured)] {
        let mut client = Client::new(format, || panic!("unexpected wake"));
        Arc::get_mut(&mut client.backend).unwrap().keys.clear();
        assert_eq!(client.poll(SystemTime::now()), None);
        client.check(SystemTime::now());
        assert_eq!(client.status(), Status::Failed(reason));
        assert!(client.task.is_none());
    }
}

pub(super) fn assert_published_offer(
    folder: &std::path::Path,
    key: [u8; 32],
    format: Format,
    expected: &Offer,
    installed: &str,
) {
    let data = std::fs::read(folder.join("update.json")).unwrap();
    let signature = std::fs::read(folder.join("update.json.sig")).unwrap();
    let legacy = manifest_v001::verify(&data, &signature, &[key], installed, format)
        .unwrap()
        .unwrap();
    assert_eq!(legacy.version, expected.version);
    assert_eq!(legacy.notes, expected.notes);
    assert_eq!(legacy.url, expected.url);
    assert_eq!(legacy.size, expected.size);
    assert_eq!(legacy.hash, expected.hash);
}

#[test]
fn published_reader_rejects_a_signed_third_package() {
    let fixture = Fixture::new();
    let verify = |data: &[u8]| {
        manifest_v001::verify(
            data,
            fixture.key.sign(data).as_ref(),
            &[fixture.public()],
            "0.0.1",
            Format::Deb,
        )
    };
    assert!(matches!(verify(&fixture.data), Ok(Some(_))));
    let mut expanded = metadata("0.0.10");
    let mut extra = expanded["packages"][0].clone();
    extra["arch"] = json!("aarch64");
    extra["filename"] = json!("chawpick-ide-0.0.10-linux-aarch64.deb");
    expanded["packages"].as_array_mut().unwrap().push(extra);
    assert!(matches!(
        verify(&expanded.to_string().into_bytes()),
        Err(Error::Invalid)
    ));
}

#[test]
#[ignore = "requires the Linux release toolchain; run explicitly in CI"]
fn openssl_rehearsal_matches_rust_client() {
    let folder = tempfile::tempdir().unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = std::process::Command::new("python3")
        .current_dir(root)
        .args([
            "-B",
            "-c",
            r#"
import sys
from pathlib import Path
from scripts.release import release_assets as release

folder = Path(sys.argv[1])
for extension in ("AppImage", "deb"):
    (folder / f"chawpick-ide-0.0.10-linux-x86_64.{extension}").write_bytes(extension.encode())
sums, data = release.expected(folder, "0.0.10")
(folder / release.SUMS).write_bytes(sums)
(folder / release.MANIFEST).write_bytes(data)
public = release.sign_test(folder, "0.0.10")
release.verify(folder, "0.0.10", public, "0.0.1")
(folder / "public.der").write_bytes(public)
"#,
        ])
        .arg(folder.path())
        .status()
        .unwrap();
    assert!(status.success());
    let read = |name: &str| std::fs::read(folder.path().join(name)).unwrap();
    let der = read("public.der");
    // SubjectPublicKeyInfo for an Ed25519 key ends with the raw 32-byte key.
    assert_eq!(der.len(), 44);
    let key = der[12..].try_into().unwrap();
    let data = read("update.json");
    let signature = read("update.json.sig");
    let base = "https://github.com/alttiplano/chawpick-ide/releases";
    for (format, extension) in [(Format::Deb, "deb"), (Format::AppImage, "AppImage")] {
        let legacy = manifest_v001::verify(&data, &signature, &[key], "0.0.1", format)
            .unwrap()
            .unwrap();
        let filename = format!("chawpick-ide-0.0.10-linux-x86_64.{extension}");
        let package = read(&filename);
        assert_eq!(legacy.version, "0.0.10");
        assert_eq!(legacy.notes, format!("{base}/tag/v0.0.10"));
        assert_eq!(legacy.url, format!("{base}/download/v0.0.10/{filename}"));
        assert_eq!(legacy.size, package.len() as u64);

        let offer = manifest::verify(&data, &signature, &[key], "0.0.1", format)
            .unwrap()
            .unwrap();
        assert_eq!(legacy.url, offer.url);
        assert_eq!(legacy.hash, offer.hash);
        assert_eq!(legacy.proof, offer.proof);
        let fixture = Arc::new(Fixture {
            package,
            ..Fixture::new()
        });
        let file = transfer::download_deb(&fixture, &offer, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(file.metadata().unwrap().len(), offer.proof.len() as u64 + legacy.size);
    }
}

#[test]
fn interrupted_metadata_never_reports_current_or_retries_forever() {
    struct Offline(std::cell::Cell<usize>);
    impl Source for Offline {
        fn get(&self, _: &str, _: u64) -> Result<Box<dyn Read>> {
            self.0.set(self.0.get() + 1);
            Err(Error::Network)
        }
    }
    let source = Offline(std::cell::Cell::new(0));
    let stop = AtomicBool::new(false);
    let result = transfer::discover(&source, &[], "0.0.1", Format::Deb, &stop);
    assert!(matches!(result, Err(Error::Network)));
    assert_eq!(source.0.get(), 2);
    stop.store(true, Ordering::Release);
    assert!(matches!(
        transfer::discover(&source, &[], "0.0.1", Format::Deb, &stop),
        Err(Error::Canceled)
    ));
    assert_eq!(source.0.get(), 2);
}

#[test]
fn neither_format_falls_back_or_fetches_a_rejected_release() {
    let stop = AtomicBool::new(false);
    for (format, index) in [(Format::Deb, 0), (Format::AppImage, 1)] {
        let mut other = metadata("0.0.11");
        other["packages"].as_array_mut().unwrap().remove(index);
        let mut wrong_arch = metadata("0.0.11");
        wrong_arch["packages"][index]["arch"] = json!("arm64");
        for data in [
            other,
            wrong_arch,
            metadata("0.0.11-rc.1"),
            metadata("0.0.9"),
            metadata("0.0.10"),
        ] {
            let source = Arc::new(Fixture {
                data: data.to_string().into_bytes(),
                ..Fixture::new()
            });
            let result = transfer::discover(&source, &[source.public()], "0.0.10", format, &stop);
            assert!(!matches!(result, Ok(Some(_))));
            assert_eq!(source.requests.lock().unwrap().len(), 2);
        }
    }
}

#[test]
fn transfer_interruptions_and_full_storage_allow_a_clean_retry() {
    use std::io::{self, Write};

    struct Interrupted;
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::ConnectionReset.into())
        }
    }
    impl Source for Interrupted {
        fn get(&self, _: &str, _: u64) -> Result<Box<dyn Read>> {
            Ok(Box::new(Cursor::new(b"a").chain(Interrupted)))
        }
    }
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let stop = AtomicBool::new(false);
    let source = Arc::new(Fixture::new());
    let data = metadata_v2("0.0.10").to_string().into_bytes();
    let request = manifest::Request::V2 {
        os: "windows",
        arch: "aarch64",
        format: "exe",
    };
    let windows = manifest::verify(
        &data,
        source.key.sign(&data).as_ref(),
        &[source.public()],
        "0.0.1",
        request,
    )
    .unwrap()
    .unwrap();
    for offer in [
        source.offer(Format::AppImage, "0.0.1").unwrap().unwrap(),
        source.offer(Format::Deb, "0.0.1").unwrap().unwrap(),
        windows,
    ] {
        let mut partial = Vec::new();
        assert_eq!(
            transfer::download_into(&Interrupted, &offer, &stop, |_| {}, &mut partial),
            Err(Error::Network)
        );
        assert_eq!(partial, b"a");
        assert_eq!(
            transfer::download_into(&source, &offer, &stop, |_| {}, &mut Full),
            Err(Error::Storage)
        );
        let mut fresh = Vec::new();
        transfer::download_into(&source, &offer, &stop, |_| {}, &mut fresh).unwrap();
        assert_eq!(fresh, b"abc");
    }
}
