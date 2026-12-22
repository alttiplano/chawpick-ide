use super::*;
use std::io::Cursor;
use std::sync::atomic::AtomicBool;

struct Bytes;

impl transfer::Source for Bytes {
    fn get(&self, url: &str, limit: u64) -> Result<Box<dyn Read>> {
        assert_eq!((url, limit), ("fixture", 3));
        Ok(Box::new(Cursor::new(b"abc")))
    }
}

#[test]
fn raw_packages_are_rechecked_after_waiting_for_a_safe_install() {
    let offer = Offer {
        version: "0.0.2".to_owned(),
        notes: String::new(),
        url: "fixture".to_owned(),
        size: 3,
        hash: Sha256::digest(b"abc").into(),
        proof: vec![42],
    };
    let stop = AtomicBool::new(false);
    for format in [Format::Exe, Format::Dmg] {
        let work = tempfile::tempdir().unwrap();
        let staged = Staged::download(work, &Bytes, format, &offer, &stop, |_| {}).unwrap();
        let path = staged.package.clone();
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        drop(staged.verified().unwrap());
        fs::write(&path, b"abc!").unwrap();
        assert_eq!(staged.verified().unwrap_err(), Error::Invalid);
        fs::write(&path, b"abd").unwrap();
        assert_eq!(staged.verified().unwrap_err(), Error::Invalid);
        assert!(matches!(
            staged.install(&offer.version, &AtomicBool::new(true)),
            Err(Error::Canceled)
        ));
        assert!(!path.exists());
    }
}

#[test]
fn receipt_binds_new_binary_to_one_launch_and_one_installer() {
    let work = tempfile::tempdir().unwrap();
    let dir = work.path();
    let path = dir.join("editor");
    fs::write(&path, b"installed").unwrap();
    let installed = Installed {
        #[cfg(windows)]
        recovery: None,
        path: path.clone(),
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        backup: None,
    };
    let mut pending = Pending::new(dir, lock(dir).unwrap(), installed, "0.0.2").unwrap();
    assert!(matches!(lock(dir), Err(Error::Busy)));
    fs::write(&path, b"stale").unwrap();
    assert!(consume(&pending.marker, &path).is_none());
    assert!(!pending.confirmed());
    fs::write(&path, b"installed").unwrap();
    assert!(consume(&pending.marker, &path).is_some());
    assert!(pending.confirmed());
    assert!(consume(&pending.marker, &path).is_none());
    assert_eq!(
        pending.restart(|_| panic!("second launch"), &AtomicBool::new(false)),
        Err(Error::Unconfirmed)
    );
    assert!(lock(dir).is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn foreign_installers_are_never_invoked_on_linux() {
    assert!(!matches(Format::Exe, Path::new("fake.exe")));
    assert!(!matches(Format::Dmg, Path::new("fake.app")));
    assert!(confirm(Format::Exe).is_none());
    assert!(matches!(
        stage(
            &Bytes,
            Format::Deb,
            &Offer {
                version: String::new(),
                notes: String::new(),
                url: String::new(),
                size: 0,
                hash: [0; 32],
                proof: vec![]
            },
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(Error::Unsupported)
    ));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "installs a newer package on a disposable native runner"]
fn packaged_upgrade() {
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
    use std::env;

    assert_eq!(env::var("GITHUB_ACTIONS").unwrap(), "true");
    assert_eq!(env::var("UPGRADE_RUNNER").unwrap(), "github-hosted");
    let version = env::var("TEST_REPLACEMENT_VERSION").unwrap();
    let package = PathBuf::from(env::var_os("TEST_REPLACEMENT").unwrap());
    let (format, ext) = if cfg!(windows) {
        (Format::Exe, "exe")
    } else {
        (Format::Dmg, "dmg")
    };
    let bytes = fs::metadata(&package).unwrap().len();
    let hash = digest(&mut File::open(&package).unwrap()).unwrap();
    let mut data = crate::tests::metadata(&version);
    data["schema"] = 2.into();
    data["packages"].as_array_mut().unwrap().push(serde_json::json!({
        "os": env::consts::OS, "arch": env::consts::ARCH, "format": ext, "size": bytes,
        "sha256": hash.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        "filename": package.file_name().unwrap().to_str().unwrap(),
    }));
    let key = Ed25519KeyPair::generate().unwrap();
    let public: [u8; 32] = key.public_key().as_ref().try_into().unwrap();
    let data = data.to_string().into_bytes();
    let offer = crate::manifest::verify(
        &data,
        key.sign(&data).as_ref(),
        &[public],
        app_brand::VERSION,
        format.request(),
    )
    .unwrap()
    .unwrap();
    struct Local(PathBuf);
    impl transfer::Source for Local {
        fn get(&self, url: &str, _: u64) -> Result<Box<dyn Read>> {
            assert!(url.ends_with(self.0.file_name().unwrap().to_str().unwrap()));
            Ok(Box::new(File::open(&self.0).unwrap()))
        }
    }
    let stop = AtomicBool::new(false);
    let staged = Staged::download(
        tempfile::tempdir().unwrap(),
        &Local(package),
        format,
        &offer,
        &stop,
        |_| {},
    )
    .unwrap();
    let _verified = staged.verified().unwrap();
    let dir = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let installed = {
        let root = PathBuf::from(env::var_os("TEST_INSTALL_ROOT").unwrap());
        let exe = root
            .join("versions")
            .join(app_brand::VERSION)
            .join(format!("{}.exe", app_brand::MACHINE_NAME));
        assert_eq!(windows::current(&exe).unwrap(), root);
        let _running = read_only(&exe).unwrap();
        let result = windows::install(&staged.package, &root, &version).unwrap();
        assert_eq!(windows::current(&exe), Err(Error::Unsupported));
        if env::var_os("TEST_FAILED_LAUNCH").is_some() {
            let pending = Pending::new(dir.path(), lock(dir.path()).unwrap(), result, &version).unwrap();
            assert_eq!(
                pending.restart(|_| Err(std::io::Error::other("simulated launch failure")), &stop),
                Ok(Status::Restored)
            );
            assert_eq!(windows::current(&exe).unwrap(), root);
            return;
        }
        result
    };
    #[cfg(target_os = "macos")]
    let installed = {
        let app = dir.path().join(format!("{}.app", app_brand::DISPLAY_NAME));
        let original = dir.path().join("original.dmg");
        fs::copy(env::var_os("TEST_ORIGINAL").unwrap(), &original).unwrap();
        macos::copy_image(&original, &app, app_brand::VERSION).unwrap();
        let result = macos::install(&staged.package, &app, &version).unwrap();
        let pending = Pending::new(dir.path(), lock(dir.path()).unwrap(), result, &version).unwrap();
        assert_eq!(
            pending.restart(|_| Err(std::io::Error::other("launch failed")), &stop),
            Ok(Status::Restored)
        );
        macos::check_bundle(&app, app_brand::VERSION).unwrap();
        macos::install(&staged.package, &app, &version).unwrap()
    };
    let output = std::process::Command::new(&installed.path)
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("{} {version} ({ext})", app_brand::DISPLAY_NAME)
    );
    let mut pending = Pending::new(dir.path(), lock(dir.path()).unwrap(), installed, &version).unwrap();
    assert!(consume(&pending.marker, &pending.installed.path).is_some());
    assert!(pending.confirmed());
}
