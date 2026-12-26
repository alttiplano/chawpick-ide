mod platforms;
mod reader;

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::Mutex,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::manifest::{Object, Pin};
use super::*;

struct Server {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Server {
    fn new(mut respond: impl FnMut(&str, &mut TcpStream) + Send + 'static) -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", socket.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let calls = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::spawn(move || {
            for result in socket.incoming() {
                let mut stream = result.unwrap();
                if flag.load(Ordering::Acquire) {
                    break;
                }
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut request = String::new();
                for line in BufReader::new(&stream).lines() {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    request.push_str(&line);
                    request.push('\n');
                }
                let headers = request.to_ascii_lowercase();
                assert!(!headers.contains("authorization:") && !headers.contains("cookie:"));
                let key = request.split_whitespace().nth(1).unwrap().trim_start_matches('/');
                assert!(key.starts_with("ide/voices/") && !key.contains(".."));
                calls.lock().unwrap().push(request.clone());
                respond(key, &mut stream);
            }
        });
        Self {
            origin,
            requests,
            stop,
            handle: Some(handle),
        }
    }
    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.origin.trim_start_matches("http://"));
        let result = self.handle.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn reply(stream: &mut TcpStream, status: u16, headers: &str, body: &[u8]) {
    write!(
        stream,
        "HTTP/1.1 {status} Test\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .unwrap();
    let _ = stream.write_all(body);
}
fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn item(path: &str, content: &[u8], compressed: bool) -> Value {
    let wire = if compressed {
        zstd::encode_all(content, 1).unwrap()
    } else {
        content.to_vec()
    };
    json!({"path":path,"key":format!("ide/voices/runtime/linux-x86_64-gnu-test/1/{path}{}",if compressed{".zst"}else{""}),
        "bytes":wire.len(),"sha256":sha(&wire),"installedBytes":content.len(),"installedSha256":sha(content),
        "encoding":if compressed{"zstd"}else{"identity"},"executable":path=="reader"})
}

fn sample() -> Value {
    json!({"schema":1,"id":"en-1","language":"en-US","speaker":"serena","platform":"linux-x86_64-gnu","engine":"kitten-nano",
    "version":"1.0.0","entrypoint":"reader","runtime":{"onnxruntime":"1.32.0"},
    "audio":{"sampleRate":24000,"channels":1,"format":"f32le"},
    "files":[item("reader",b"reader",true),item("libonnxruntime.so.1",b"runtime",false)]})
}
fn pin(value: &Value) -> Pin {
    let mut pin = manifest::select(include_str!("catalog.json"), runtime::LEGACY, "en-1").unwrap();
    pin.version = value["version"].as_str().unwrap().to_owned();
    let bytes = value.to_string().into_bytes();
    pin.manifest = Object {
        key: format!("ide/voices/manifests/en-1/{}/manifest.json", pin.version),
        bytes: bytes.len() as u64,
        sha256: sha(&bytes),
    };
    pin
}
fn fixture(value: Value) -> Server {
    Server::new(move |key, s| {
        let bytes = if key.ends_with(".json") {
            value.to_string().into_bytes()
        } else if key.ends_with(".zst") {
            zstd::encode_all(b"reader".as_slice(), 1).unwrap()
        } else {
            b"runtime".to_vec()
        };
        reply(s, 200, "", &bytes)
    })
}
fn run(root: &Path, server: &Server, pin: &Pin) -> Result<InstalledVoice> {
    store::install(
        &Context::new(root.into(), server.origin.clone(), &AtomicBool::new(false)),
        pin,
    )
}

#[test]
fn picker_skips_missing_and_incomplete_installations_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let pin = pin(&sample());
    assert!(!store::present(tmp.path(), &pin).unwrap());
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    let installed = run(tmp.path(), &fixture(sample()), &pin).unwrap();
    assert!(store::present(tmp.path(), &pin).unwrap());
    fs::remove_file(installed.directory.join("reader")).unwrap();
    assert!(!store::present(tmp.path(), &pin).unwrap());
}

#[test]
fn catalog_covers_only_known_voices() {
    for v in app_i18n::Language::ALL.into_iter().flat_map(crate::voices) {
        if manifest::EMBEDDED.is_empty() {
            assert!(matches!(manifest::lookup(v.id), Err(InstallError::UnsupportedPlatform)));
        } else {
            manifest::lookup(v.id).unwrap();
        }
    }
    assert!(matches!(
        VoiceInstall::start("../id", || {}),
        Err(InstallError::UnknownVoice)
    ));
}

#[test]
fn untrusted_paths_sizes_and_runtimes_fail_before_transfer() {
    for (field, bad) in [
        ("path", json!("../outside")),
        ("path", json!("/reader")),
        ("key", json!("https://example.invalid")),
        ("key", json!("ide/voices/runtime/%2e%2e/secret")),
        ("installedBytes", json!(9999999999u64)),
        ("executable", json!(false)),
    ] {
        let mut m = sample();
        m["files"][0][field] = bad;
        assert!(matches!(
            pin(&m).parse(m.to_string().as_bytes()),
            Err(InstallError::InvalidManifest)
        ));
    }
    let mut m = sample();
    let trusted = pin(&m);
    m["runtime"]["onnxruntime"] = json!("9.99.9");
    assert!(matches!(
        trusted.parse(m.to_string().as_bytes()),
        Err(InstallError::Integrity)
    ));
    assert!(matches!(
        pin(&m).parse(m.to_string().as_bytes()),
        Err(InstallError::InvalidManifest)
    ));
}

#[test]
fn concurrent_installs_share_blobs_and_restart_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let server = fixture(sample());
    let (tx, rx) = mpsc::channel();
    let mut jobs: Vec<_> = (0..2)
        .map(|_| {
            let tx = tx.clone();
            VoiceInstall::spawn(tmp.path().into(), server.origin.clone(), pin(&sample()), move || {
                tx.send(()).unwrap();
            })
            .unwrap()
        })
        .collect();
    let mut results = [None, None];
    while results.iter().any(Option::is_none) {
        rx.recv_timeout(Duration::from_secs(8)).unwrap();
        for (job, result) in jobs.iter_mut().zip(&mut results) {
            if let Some(outcome) = job.poll() {
                *result = Some(outcome.unwrap());
            }
        }
    }
    assert_eq!(jobs.iter().map(VoiceInstall::percent).max(), Some(99));
    let [first, second] = results;
    let a = first.unwrap();
    assert_eq!(second.unwrap(), a);
    assert!(jobs[0].poll().is_none());
    assert_eq!(server.count(), 3);
    fs::remove_file(a.directory.join("reader")).unwrap();
    assert_eq!(run(tmp.path(), &server, &pin(&sample())).unwrap(), a);
    assert_eq!(server.count(), 3);
    let origin = server.origin.clone();
    drop(server);
    assert_eq!(
        store::install(
            &Context::new(tmp.path().into(), origin, &AtomicBool::new(false)),
            &pin(&sample())
        )
        .unwrap(),
        a
    );
}

#[test]
fn bad_update_preserves_old_and_new_version_reuses_verified_files() {
    let tmp = tempfile::tempdir().unwrap();
    let v1 = fixture(sample());
    let old = run(tmp.path(), &v1, &pin(&sample())).unwrap();
    let mut update = sample();
    update["version"] = json!("1.0.1");
    let mut bad = update.clone();
    bad["files"][0]["installedSha256"] = json!(sha(b"wrong!"));
    let broken = fixture(bad.clone());
    assert_eq!(run(tmp.path(), &broken, &pin(&bad)), Err(InstallError::Integrity));
    assert!(!tmp.path().join("installed/en-1/1.0.1").exists());
    assert_eq!(fs::read(old.directory.join("reader")).unwrap(), b"reader");
    let next = fixture(update.clone());
    let new = run(tmp.path(), &next, &pin(&update)).unwrap();
    assert_eq!(next.count(), 1);
    assert_ne!(old.directory, new.directory);
    assert_eq!(run(tmp.path(), &v1, &pin(&sample())).unwrap(), old);
}

fn fetch_test(root: &Path, server: &Server) -> Result<PathBuf> {
    fs::create_dir_all(root.join("tmp")).unwrap();
    transfer::fetch(
        &Context::new(root.into(), server.origin.clone(), &AtomicBool::new(false)),
        &Object {
            key: "ide/voices/models/test".into(),
            bytes: 6,
            sha256: sha(b"abcdef"),
        },
    )
}

#[test]
fn interrupted_download_requires_a_matching_strong_validator_and_exact_range() {
    for mode in ["resume", "changed", "malformed", "full"] {
        let tmp = tempfile::tempdir().unwrap();
        let mut i = 0;
        let server = Server::new(move |_, s| {
            i += 1;
            match (i, mode) {
                (1, _) => s
                    .write_all(b"HTTP/1.1 200 OK\r\nETag: \"one\"\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc")
                    .unwrap(),
                (2, "resume") => reply(s, 206, "ETag: \"one\"\r\nContent-Range: bytes 3-5/6\r\n", b"def"),
                (2, "changed") => reply(s, 206, "ETag: \"two\"\r\nContent-Range: bytes 3-5/6\r\n", b"xxx"),
                (2, "malformed") => reply(s, 206, "ETag: \"one\"\r\nContent-Range: bytes 2-4/6\r\n", b"xxx"),
                _ => reply(s, 200, "ETag: \"two\"\r\n", b"abcdef"),
            }
        });
        let path = fetch_test(tmp.path(), &server).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"abcdef");
        let calls = server.requests.lock().unwrap();
        let resumed = calls[1].to_ascii_lowercase();
        assert!(
            resumed.contains("range: bytes=3-") && resumed.contains("if-range: \"one\""),
            "{mode}"
        );
        if matches!(mode, "changed" | "malformed") {
            assert!(!calls[2].to_ascii_lowercase().contains("range:"));
        }
    }
}

#[test]
fn resuming_also_checks_the_bytes_already_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("tmp");
    fs::create_dir(&dir).unwrap();
    let part = dir.join(format!("{}.part", sha(b"abcdef")));
    let tag = part.with_extension("etag");
    fs::write(&part, b"xyz").unwrap();
    fs::write(&tag, b"\"one\"").unwrap();
    let server = Server::new(|_, stream| reply(stream, 206, "ETag: \"one\"\r\nContent-Range: bytes 3-5/6\r\n", b"def"));
    assert_eq!(fetch_test(tmp.path(), &server), Err(InstallError::Integrity));
    assert!(!part.exists() && !tag.exists());
}

#[test]
fn voice_service_recovers_from_a_temporary_outage() {
    let tmp = tempfile::tempdir().unwrap();
    let mut failed = false;
    let server = Server::new(move |_, stream| {
        if failed {
            reply(stream, 200, "", b"abcdef");
        } else {
            failed = true;
            reply(stream, 503, "", b"");
        }
    });
    assert!(fetch_test(tmp.path(), &server).is_ok());
    assert_eq!(server.count(), 2);
}

#[test]
fn redirects_and_corruption_are_rejected_and_retries_stop() {
    for (status, body, error, count) in [
        (302, &b""[..], InstallError::InvalidResponse, 1),
        (200, b"badbad", InstallError::Integrity, 1),
        (200, b"abcdefg", InstallError::InvalidResponse, 1),
        (503, b"", InstallError::Http(503), 3),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let server = Server::new(move |_, s| reply(s, status, "Location: /ide/voices/other\r\n", body));
        assert_eq!(fetch_test(tmp.path(), &server), Err(error));
        assert_eq!(server.count(), count);
    }
}

#[test]
fn cancel_while_waiting_for_lock_never_publishes() {
    let tmp = tempfile::tempdir().unwrap();
    let lock = fs::File::create(tmp.path().join("install.lock")).unwrap();
    lock.lock().unwrap();
    let server = fixture(sample());
    let (tx, rx) = mpsc::channel();
    let mut job = VoiceInstall::spawn(tmp.path().into(), server.origin.clone(), pin(&sample()), move || {
        tx.send(()).unwrap()
    })
    .unwrap();
    job.cancel();
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(job.poll(), Some(Err(InstallError::Canceled)));
    assert_eq!(server.count(), 0);
    assert!(!tmp.path().join("installed").exists());
}

#[test]
fn output_limit_prevents_activation() {
    let mut m = sample();
    m["files"][0]["installedBytes"] = json!(3);
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(
        run(tmp.path(), &fixture(m.clone()), &pin(&m)),
        Err(InstallError::Integrity)
    );
    assert!(!tmp.path().join("installed/en-1/1.0.0").exists());
}

#[test]
#[ignore = "runs pinned native readers from a local distribution root in VOICE_FIXTURE"]
fn install_published_layout_from_loopback() {
    assert!(
        !manifest::EMBEDDED.is_empty(),
        "build with a reviewed catalog for the test target"
    );
    let path = PathBuf::from(std::env::var_os("VOICE_FIXTURE").unwrap());
    let server = Server::new(move |key, stream| reply(stream, 200, "", &fs::read(path.join(key)).unwrap()));
    let tmp = tempfile::tempdir().unwrap();
    for id in [
        "es-2", "es-3", "es-1", "es-4", "zh-1", "zh-2", "zh-3", "zh-4", "en-1", "en-2", "en-3", "en-4",
    ] {
        let prev = server.count();
        let installed = run(tmp.path(), &server, &manifest::lookup(id).unwrap()).unwrap();
        assert!(installed.directory.join("manifest.json").is_file());
        if id == "es-3" {
            assert_eq!(server.count() - prev, 2)
        }
    }
    if env!("VOICE_PLATFORM") == runtime::LEGACY {
        assert_eq!(server.count(), 63);
    }
    let origin = server.origin.clone();
    drop(server);
    let stop = AtomicBool::new(false);
    let ctx = Context::new(tmp.path().into(), origin, &stop);
    for lang in app_i18n::Language::ALL {
        for v in crate::voices(lang) {
            let installed = store::install(&ctx, &manifest::lookup(v.id).unwrap()).unwrap();
            assert_eq!(installed.id, v.id);
            reader::probe(&installed, lang);
        }
    }
}

#[test]
fn dropping_a_running_job_cancels_before_publication_and_allows_retry() {
    let tmp = tempfile::tempdir().unwrap();
    let (started, ready) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (wake, woken) = mpsc::channel();
    let server = Server::new(move |_, s| {
        started.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(3)).unwrap();
        reply(s, 200, "", sample().to_string().as_bytes());
    });
    let job = VoiceInstall::spawn(tmp.path().into(), server.origin.clone(), pin(&sample()), move || {
        wake.send(()).unwrap()
    })
    .unwrap();
    ready.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(job);
    release.send(()).unwrap();
    assert_eq!(
        woken.recv_timeout(Duration::from_secs(3)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert!(!tmp.path().join("installed/en-1/1.0.0").exists());
    run(tmp.path(), &fixture(sample()), &pin(&sample())).unwrap();
}

#[test]
fn corrupted_cached_bytes_are_replaced_and_not_trusted_by_length() {
    let tmp = tempfile::tempdir().unwrap();
    let server = fixture(sample());
    let installed = run(tmp.path(), &server, &pin(&sample())).unwrap();
    let path = installed.directory.join("reader");
    let bad = tmp.path().join("bad");
    fs::write(&bad, b"broken").unwrap();
    fs::rename(bad, &path).unwrap();
    let blob = tmp.path().join("blobs").join(sha(b"reader"));
    fs::remove_file(blob).unwrap();
    run(tmp.path(), &server, &pin(&sample())).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"reader");
    assert_eq!(server.count(), 4);
}

#[test]
fn weak_validator_discards_partial_on_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("tmp");
    fs::create_dir(&dir).unwrap();
    let partial = dir.join(sha(b"abcdef"));
    fs::write(partial.with_extension("part"), b"xyz").unwrap();
    fs::write(partial.with_extension("etag"), "W/\"weak\"").unwrap();
    let server = Server::new(|_, s| reply(s, 200, "", b"abcdef"));
    let path = fetch_test(tmp.path(), &server).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"abcdef");
    assert!(!server.requests.lock().unwrap()[0].to_lowercase().contains("range:"));
}

#[cfg(unix)]
#[test]
fn refuses_a_redirected_cache_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), tmp.path().join("blobs")).unwrap();
    let server = fixture(sample());
    assert!(matches!(
        run(tmp.path(), &server, &pin(&sample())),
        Err(InstallError::Storage(_))
    ));
    assert_eq!(server.count(), 0);
    assert!(elsewhere.path().read_dir().unwrap().next().is_none());
}

#[test]
fn percentage_counts_only_missing_compressed_payloads() {
    let tmp = tempfile::tempdir().unwrap();
    let manifest = sample();
    let server = fixture(manifest.clone());
    let pin = pin(&manifest);
    let values = std::cell::RefCell::new(Vec::new());
    let record = |percent| values.borrow_mut().push(percent);
    let cancel = AtomicBool::new(false);
    let mut ctx = Context::new(tmp.path().into(), server.origin.clone(), &cancel);
    ctx.report = &record;
    let first = store::install(&ctx, &pin).unwrap();
    let compressed = manifest["files"][0]["bytes"].as_u64().unwrap();
    let expected = (100 * compressed / (compressed + 7)) as u8;
    let reports = values.take();
    assert!(reports.contains(&expected));
    assert_eq!(reports.last(), Some(&99));
    fs::remove_file(first.directory.join("reader")).unwrap();
    fs::remove_file(tmp.path().join("blobs").join(sha(b"reader"))).unwrap();
    let mut next = Context::new(tmp.path().into(), server.origin.clone(), &cancel);
    next.report = &record;
    assert_eq!(store::install(&next, &pin).unwrap(), first);
    assert_eq!(server.count(), 4);
    assert_eq!(values.take().last(), Some(&99));
    assert_eq!(store::install(&next, &pin).unwrap(), first);
    assert!(values.take().is_empty());
}

#[test]
#[ignore = "downloads the official target's voice assets and runs each native reader"]
fn release_offline_readers() {
    assert!(!manifest::EMBEDDED.is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let stop = AtomicBool::new(false);
    let online = Context::new(tmp.path().into(), app_brand::ASSET_ORIGIN.to_owned(), &stop);
    let offline = Context::new(tmp.path().into(), "http://127.0.0.1:0".into(), &stop);
    let mut checked = std::collections::HashSet::new();
    for lang in app_i18n::Language::ALL {
        for voice in crate::voices(lang) {
            let pin = manifest::lookup(voice.id).unwrap();
            store::install(&online, &pin).unwrap();
            let installed = store::install(&offline, &pin).unwrap();
            assert_eq!(installed.id, voice.id);
            reader::probe(&installed, lang);
            assert!(checked.insert(voice.id));
        }
    }
    assert_eq!(checked.len(), 12);
}
