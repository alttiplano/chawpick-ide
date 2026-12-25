use super::*;

const NEW_TARGETS: [&str; 5] = [
    "linux-aarch64-gnu",
    "windows-x86_64-msvc",
    "windows-aarch64-msvc",
    "macos-x86_64",
    "macos-aarch64",
];

#[test]
fn catalog_rejects_duplicates_missing_ids_and_wrong_target() {
    let data = include_str!("../catalog.json");
    assert!(manifest::select(data, "linux-aarch64-gnu", "en-2").is_err());
    let mut bad: Value = serde_json::from_str(data).unwrap();
    bad["voices"][0] = bad["voices"][1].clone();
    assert!(manifest::select(&bad.to_string(), runtime::LEGACY, "en-2").is_err());
    bad["voices"].as_array_mut().unwrap().remove(0);
    assert!(manifest::select(&bad.to_string(), runtime::LEGACY, "en-2").is_err());
}

#[test]
fn candidate_installs_and_reopens_without_network() {
    let tmp = tempfile::tempdir().unwrap();
    let mut seen = Vec::new();
    for platform in NEW_TARGETS {
        let (pin, value) = candidate(platform);
        let server = fixture(value);
        let installed = run(tmp.path(), &server, &pin).unwrap();
        assert_eq!(
            installed.directory,
            tmp.path().join("installed").join(platform).join("en-1/1.0.0")
        );
        seen.push((pin, installed));
    }
    let offline = Server::new(|_, _| panic!("offline install attempted a request"));
    for (pin, installed) in seen {
        assert!(store::present(tmp.path(), &pin).unwrap());
        assert_eq!(run(tmp.path(), &offline, &pin).unwrap(), installed);
    }
    assert_eq!(offline.count(), 0);
}

fn candidate(platform: &str) -> (Pin, Value) {
    let mut pin = pin(&sample());
    pin.platform = platform.to_owned();
    pin.manifest.key = format!("ide/voices/manifests/{platform}/en-1/1.0.0/manifest.json");
    let layout = runtime::Layout::new(platform, false).unwrap();
    let mut value = sample();
    value["platform"] = json!(platform);
    value["entrypoint"] = json!(layout.reader);
    value["runtime"]["onnxruntime"] = json!(layout.ort);
    for (idx, path, family) in [(0, layout.reader, "english"), (1, layout.library, "ort")] {
        let file = &mut value["files"][idx];
        file["path"] = json!(path);
        let ext = if file["encoding"] == "zstd" { ".zst" } else { "" };
        file["key"] = json!(format!(
            "ide/voices/runtime/{platform}/{family}/{}/{path}{ext}",
            file["sha256"].as_str().unwrap()
        ));
    }
    repin(&mut pin, &value);
    (pin, value)
}

fn repin(pin: &mut Pin, value: &Value) {
    let bytes = value.to_string();
    pin.manifest.bytes = bytes.len() as u64;
    pin.manifest.sha256 = sha(bytes.as_bytes());
}

#[test]
fn wrong_family_target_and_unsafe_names_fail_even_when_pinned() {
    let (mut pin, value) = candidate("windows-x86_64-msvc");
    let key = value["files"][1]["key"].as_str().unwrap();
    for modified in [key.replace("/ort/", "/kokoro/"), key.replace("x86_64", "aarch64")] {
        let mut bad = value.clone();
        bad["files"][1]["key"] = json!(modified);
        repin(&mut pin, &bad);
        assert!(matches!(
            pin.parse(bad.to_string().as_bytes()),
            Err(InstallError::InvalidManifest)
        ));
    }
    for path in [
        "licenses/CON.txt",
        "licenses/aux.md",
        "licenses/name.txt.",
        "licenses/a.TXT",
    ] {
        let mut bad = value.clone();
        for name in ["licenses/a.txt", path] {
            let mut file = item(name, b"license", false);
            file["key"] = json!(format!("ide/voices/licenses/{name}"));
            bad["files"].as_array_mut().unwrap().push(file);
        }
        repin(&mut pin, &bad);
        assert!(matches!(
            pin.parse(bad.to_string().as_bytes()),
            Err(InstallError::InvalidManifest)
        ));
    }
}

#[test]
#[ignore = "installs all six layouts from VOICE_HANDOFF via loopback without executing foreign readers"]
fn verify_handoff() {
    let root = PathBuf::from(std::env::var_os("VOICE_HANDOFF").unwrap());
    let candidate = root.join("candidate");
    let legacy: Value =
        serde_json::from_slice(&fs::read(root.join("referencias-x64/linux-x86_64-gnu/objects.json")).unwrap()).unwrap();
    let r2 = candidate.join("r2");
    let old_objects = root.join("referencias-x64/linux-x86_64-gnu/objects");
    let server = Server::new(move |key, stream| {
        let path = legacy[key]["path"]
            .as_str()
            .map_or_else(|| r2.join(key), |p| root.join(p));
        reply(stream, 200, "", &fs::read(path).unwrap());
    });
    let temp = tempfile::Builder::new().prefix("Voz café 漢 ").tempdir().unwrap();
    let mut completed = Vec::new();
    for platform in std::iter::once(runtime::LEGACY).chain(NEW_TARGETS) {
        let data = if platform == runtime::LEGACY {
            include_str!("../catalog.json").to_owned()
        } else {
            fs::read_to_string(candidate.join("ide-input/catalogs").join(platform).join("catalog.json")).unwrap()
        };
        let mut spanish = manifest::select(&data, platform, "es-1").unwrap();
        let raw = fs::read(candidate.join("r2").join(&spanish.manifest.key))
            .or_else(|_| fs::read(old_objects.join(&spanish.manifest.key)))
            .unwrap();
        let mut incomplete: Value = serde_json::from_slice(&raw).unwrap();
        incomplete["files"]
            .as_array_mut()
            .unwrap()
            .retain(|file| file["path"] != "espeak/espeak-ng-data/es_dict");
        repin(&mut spanish, &incomplete);
        assert!(matches!(
            spanish.parse(incomplete.to_string().as_bytes()),
            Err(InstallError::InvalidManifest)
        ));
        for voice in app_i18n::Language::ALL.into_iter().flat_map(crate::voices) {
            let pin = manifest::select(&data, platform, voice.id).unwrap();
            let installed =
                run(temp.path(), &server, &pin).unwrap_or_else(|e| panic!("{platform} {}: {e:?}", voice.id));
            let layout = runtime::Layout::new(platform, false).unwrap();
            assert!(installed.directory.join(layout.reader).is_file());
            if voice.id.starts_with("es-") {
                assert!(installed.directory.join(layout.helper).is_file());
            }
            completed.push((pin, installed));
        }
        eprintln!("{platform} installed");
    }
    let origin = server.origin.clone();
    drop(server);
    let stop = AtomicBool::new(false);
    let offline = Context::new(temp.path().to_owned(), origin, &stop);
    assert_eq!(completed.len(), 72);
    for (pin, installed) in completed {
        assert_eq!(store::install(&offline, &pin).unwrap(), installed);
    }
}

#[cfg(unix)]
#[test]
fn repairing_a_mode_never_changes_an_existing_hard_link() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (pin, value) = candidate("linux-aarch64-gnu");
    let server = fixture(value);
    let installed = run(tmp.path(), &server, &pin).unwrap();
    let reader = installed.directory.join("reader");
    let blob = tmp.path().join("blobs").join(sha(b"reader"));
    fs::set_permissions(&blob, fs::Permissions::from_mode(0o400)).unwrap();
    let requests = server.count();
    run(tmp.path(), &server, &pin).unwrap();
    assert_eq!(server.count(), requests);
    assert_eq!(reader.metadata().unwrap().permissions().mode() & 0o777, 0o500);
    assert_eq!(blob.metadata().unwrap().permissions().mode() & 0o777, 0o400);
}
