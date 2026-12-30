use super::*;
use std::io::Cursor;
use std::sync::atomic::AtomicBool;

struct Payload(Vec<u8>);

impl Source for Payload {
    fn get(&self, _: &str, _: u64) -> Result<Box<dyn Read>> {
        Ok(Box::new(Cursor::new(self.0.clone())))
    }
}

fn bytes(version: u8) -> Vec<u8> {
    let mut data = vec![version; 100_000];
    data[..6].copy_from_slice(b"\x7fELF\x02\x01");
    data[8..11].copy_from_slice(b"AI\x02");
    data[18..20].copy_from_slice(&[if cfg!(target_arch = "aarch64") { 183 } else { 62 }, 0]);
    data
}

#[test]
fn reject_other_cpu_even_with_valid_appimage_magic() {
    let mut other = bytes(1);
    other[18] = if cfg!(target_arch = "aarch64") { 62 } else { 183 };
    let mut file = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut file, &other).unwrap();
    assert_eq!(image(&file), Err(Error::Invalid));
}

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    fs::set_permissions(dir.path(), Permissions::from_mode(0o700)).unwrap();
    let path = dir.path().join("My IDE.AppImage");
    fs::write(&path, bytes(1)).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o751)).unwrap();
    (dir, path)
}

fn offer(data: &[u8]) -> Offer {
    Offer {
        proof: vec![],
        version: "0.0.2".into(),
        url: String::new(),
        notes: String::new(),
        size: data.len() as u64,
        hash: Sha256::digest(data).into(),
    }
}

fn stage(path: &Path) -> Staged {
    let payload = Payload(bytes(2));
    Target::open(path)
        .unwrap()
        .stage(&payload, &offer(&payload.0), &AtomicBool::new(false), |_| {})
        .unwrap()
}

#[test]
fn exchange_preserves_launcher_and_restore_consumes_backup() {
    let (_dir, path) = fixture();
    let running = File::open(&path).unwrap();
    let staged = stage(&path);
    assert_eq!(fs::read(&path).unwrap(), bytes(1));
    let recovery = staged.install(&AtomicBool::new(false)).unwrap();
    let backup = recovery.backup.clone();
    assert_eq!(fs::read(&path).unwrap(), bytes(2));
    assert_eq!(fs::read(&backup).unwrap(), bytes(1));
    assert!(same(&running.metadata().unwrap(), &fs::metadata(&backup).unwrap()));
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o751);
    recovery.restore().unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes(1));
    assert!(!backup.exists());
}

#[test]
fn interrupted_or_canceled_transfers_leave_only_the_original() {
    let (dir, path) = fixture();
    let stop = AtomicBool::new(false);
    let payload = Payload(bytes(2));
    let result = Target::open(&path)
        .unwrap()
        .stage(&payload, &offer(&payload.0), &stop, |_| {
            stop.store(true, Ordering::Release)
        });
    assert!(matches!(result, Err(Error::Canceled)));
    let partial = stage(&path);
    drop(partial);
    assert!(matches!(stage(&path).install(&stop), Err(Error::Canceled)));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(fs::read(&path).unwrap(), bytes(1));
}

#[test]
fn read_only_or_shared_locations_and_links_are_rejected() {
    let (dir, path) = fixture();
    let link = dir.path().join("alias");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(matches!(
        Target::open(&link),
        Err(Error::AppImage(AppImageIssue::Location))
    ));
    fs::hard_link(&path, dir.path().join("copy")).unwrap();
    assert!(matches!(
        Target::open(&path),
        Err(Error::AppImage(AppImageIssue::Location))
    ));
    fs::remove_file(dir.path().join("copy")).unwrap();
    for mode in [0o555, 0o644, 0o4775, 0o775, 0o777] {
        fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
        assert!(matches!(
            Target::open(&path),
            Err(Error::AppImage(AppImageIssue::Permissions))
        ));
    }
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    for mode in [0o555, 0o775, 0o777] {
        fs::set_permissions(dir.path(), Permissions::from_mode(mode)).unwrap();
        assert!(matches!(
            Target::open(&path),
            Err(Error::AppImage(AppImageIssue::Permissions))
        ));
    }
    fs::set_permissions(dir.path(), Permissions::from_mode(0o700)).unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes(1));
}

#[test]
fn no_space_or_competing_install_cannot_change_the_file() {
    let (_dir, path) = fixture();
    let mut huge = offer(&bytes(2));
    huge.size = u64::MAX;
    let run = || {
        Target::open(&path)
            .unwrap()
            .stage(&Payload(vec![]), &huge, &AtomicBool::new(false), |_| {})
    };
    assert!(matches!(run(), Err(Error::AppImage(AppImageIssue::Space))));
    let _pending = stage(&path);
    assert!(matches!(run(), Err(Error::Busy)));
    assert_eq!(fs::read(path).unwrap(), bytes(1));
}

#[test]
fn swapped_target_damaged_stage_and_modified_backup_stop_safely() {
    let (dir, path) = fixture();
    let pending = stage(&path);
    fs::write(pending.file.path(), bytes(3)).unwrap();
    assert!(matches!(pending.install(&AtomicBool::new(false)), Err(Error::Invalid)));
    assert_eq!(fs::read(&path).unwrap(), bytes(1));
    let pending = stage(&path);
    fs::rename(&path, dir.path().join("moved")).unwrap();
    fs::write(&path, bytes(3)).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    assert!(pending.install(&AtomicBool::new(false)).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes(3));
    let receipt = stage(&path).install(&AtomicBool::new(false)).unwrap();
    fs::write(&receipt.backup, bytes(4)).unwrap();
    assert!(receipt.restore().is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes(2));
}

fn round_trip(path: &Path, source: &dyn Source, offered: Offer, check: impl Fn(bool)) {
    use crate::{Client, Event, Status};
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime};

    let (tx, rx) = mpsc::channel();
    let mut client = Client::new(Some(crate::Format::AppImage), move || {
        let _ = tx.send(());
    });
    let settle = |client: &mut Client| {
        while client.task.is_some() {
            rx.recv_timeout(Duration::from_secs(30)).unwrap();
            client.poll(SystemTime::now());
        }
    };
    check(false);
    let pending = Target::open(path)
        .unwrap()
        .stage(source, &offered, &AtomicBool::new(false), |_| {})
        .unwrap();
    client.state_dir = Some(path.parent().unwrap().join("state"));
    client.offer = Some(offered);
    client.spawn(move |_, _| Event::Staged(Box::new(pending)));
    client.set_can_install(false);
    settle(&mut client);
    assert_eq!(client.status(), Status::Verifying);
    check(false);
    client.set_can_install(true);
    settle(&mut client);
    assert_eq!(client.status(), Status::Installed);
    check(true);
    client.restart(|_| Err(std::io::Error::other("launch failed")));
    client.restart(|_| Err(std::io::Error::other("launch failed")));
    settle(&mut client);
    assert_eq!(client.status(), Status::Restored);
    check(false);
    client.restart(|_| Err(std::io::Error::other("launch failed")));
    assert!(client.task.is_none());
}

#[test]
fn client_restores_a_failed_launch_only_once() {
    let (_dir, path) = fixture();
    round_trip(&path, &Payload(bytes(2)), offer(&bytes(2)), |installed| {
        assert_eq!(fs::read(&path).unwrap(), bytes(if installed { 2 } else { 1 }))
    });
}

#[test]
#[ignore = "requires two packaged AppImages from the disposable CI runner"]
fn packaged_appimages() {
    let (_dir, path) = fixture();
    let original = std::env::var_os("TEST_ORIGINAL_IMAGE").unwrap();
    let release = std::sync::Arc::new(crate::rehearsal::Release::load(crate::Format::AppImage));
    let offered = transfer::discover(
        &release,
        &[release.key],
        app_brand::VERSION,
        crate::Format::AppImage.request(),
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap();
    assert_eq!(offered.version, release.version);
    assert_eq!(release.requests.load(Ordering::Relaxed), 0);
    fs::copy(original, &path).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    round_trip(&path, &release, offered, |installed| {
        let version = if installed {
            release.version.as_str()
        } else {
            app_brand::VERSION
        };
        let output = std::process::Command::new(&path)
            .env("APPIMAGE_EXTRACT_AND_RUN", "1")
            .arg("--version")
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            format!("{} {version} (appimage)", app_brand::DISPLAY_NAME)
        );
        if installed {
            let script =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/tests/integration/test-appimage-window.sh");
            assert!(
                std::process::Command::new("bash")
                    .arg(script)
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    });
    assert_eq!(release.requests.load(Ordering::Relaxed), 1);
}

#[test]
fn only_the_target_can_confirm_once_and_retire_its_backup() {
    use crate::restart;
    let (dir, path) = fixture();
    let receipt = stage(&path).install(&AtomicBool::new(false)).unwrap();
    let backup = receipt.backup.clone();
    let state = dir.path().join("state");
    let pending = restart::Install::begin(Some(state.clone()))
        .unwrap()
        .finish("0.0.2".into(), Some(receipt))
        .unwrap();
    let marker = fs::read_dir(state)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "pending"))
        .unwrap();
    assert!(!pending.confirmed());
    assert!(matches!(
        stage(&path).install(&AtomicBool::new(false)),
        Err(Error::Busy)
    ));
    assert!(restart::consume(&marker, "0.0.1", &path).is_none());
    assert!(backup.exists());
    assert!(restart::consume(&marker, "0.0.2", &path).is_some());
    assert!(pending.confirmed());
    assert_eq!(
        pending.restart(|_| panic!("duplicate launch"), &AtomicBool::new(false)),
        Err(Error::Unconfirmed)
    );
    assert!(!backup.exists());
    assert!(restart::consume(&marker, "0.0.2", &path).is_none());
    assert_eq!(fs::read(path).unwrap(), bytes(2));
}

#[test]
fn a_replaced_launcher_is_never_executed() {
    let (dir, path) = fixture();
    let receipt = stage(&path).install(&AtomicBool::new(false)).unwrap();
    let pending = crate::restart::Install::begin(Some(dir.path().join("state")))
        .unwrap()
        .finish("0.0.2".into(), Some(receipt))
        .unwrap();
    fs::write(&path, bytes(3)).unwrap();
    assert_eq!(
        pending.restart(|_| panic!("unexpected launch"), &AtomicBool::new(false)),
        Err(Error::Recovery)
    );
    assert_eq!(fs::read(path).unwrap(), bytes(3));
}
