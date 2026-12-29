use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write,
    fs,
    path::PathBuf,
};

const MANIFEST: &str = "../../assets/icons/explorer-icons/manifest.json";

fn is_kebab_case(name: &str) -> bool {
    name.split('-')
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

fn main() {
    println!("cargo:rerun-if-changed={MANIFEST}");
    let theme: Value = serde_json::from_slice(&fs::read(MANIFEST).unwrap()).unwrap();
    let definitions = theme["iconDefinitions"].as_object().unwrap();
    for id in definitions.keys() {
        assert!(is_kebab_case(id), "Expected a kebab-case explorer icon ID: {id}");
    }
    let paths: BTreeSet<_> = definitions.values().map(|v| v.as_str().unwrap()).collect();
    let indices: BTreeMap<_, _> = paths.iter().copied().enumerate().map(|(i, path)| (path, i)).collect();
    let index = |id: &Value| indices[definitions[id.as_str().unwrap()].as_str().unwrap()];

    let mut code = String::from("pub(super) static SVG: &[&str] = &[\n");
    for path in &paths {
        assert!(
            matches!(path.split_once('/'), Some(("files" | "folders", name)) if name.strip_suffix(".svg").is_some_and(is_kebab_case)),
            "Invalid explorer icon path: {path}"
        );
        writeln!(code, "app_assets::icon!(\"explorer-icons/{path}\"),").unwrap();
    }
    code.push_str("];\n#[cfg(test)] pub(super) static IDS: &[(&str, usize)] = &[\n");
    for (id, path) in definitions {
        writeln!(code, "({id:?}, {}),", indices[path.as_str().unwrap()]).unwrap();
    }
    code.push_str("];\n");
    writeln!(
        code,
        "#[cfg(test)] pub(super) static PATHS: &[&str] = &{:?};",
        paths.into_iter().collect::<Vec<_>>()
    )
    .unwrap();
    for (name, key) in [
        ("FILE", "file"),
        ("FOLDER", "folder"),
        ("OPEN", "folderExpanded"),
        ("ROOT", "rootFolder"),
        ("ROOT_OPEN", "rootFolderExpanded"),
    ] {
        writeln!(code, "pub(super) const {name}: usize = {};", index(&theme[key])).unwrap();
    }
    // Keep case variants adjacent so exact spellings win and ambiguous fallbacks are detectable.
    for (name, key) in [
        ("FILES", "fileNames"),
        ("EXTENSIONS", "fileExtensions"),
        ("LANGUAGES", "languageIds"),
        ("FOLDERS", "folderNames"),
        ("EXPANDED", "folderNamesExpanded"),
        ("ROOTS", "rootFolderNames"),
        ("ROOTS_EXPANDED", "rootFolderNamesExpanded"),
    ] {
        let base = theme[key].as_object().unwrap();
        let light = theme["light"][key].as_object().unwrap();
        assert!(theme["highContrast"][key].as_object().is_none_or(|v| v.is_empty()));
        let keys: BTreeSet<_> = base.keys().chain(light.keys()).map(|s| (s.to_lowercase(), s)).collect();
        writeln!(code, "pub(super) static {name}: &[Entry] = &[").unwrap();
        for (folded, original) in keys {
            let dark = base.get(original).unwrap_or(&theme["file"]);
            let bright = light.get(original).unwrap_or(dark);
            writeln!(
                code,
                "({folded:?}, {original:?}, [{}, {}]),",
                index(dark),
                index(bright)
            )
            .unwrap();
        }
        code.push_str("];\n");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("explorer_icons.rs"), code).unwrap();
}
