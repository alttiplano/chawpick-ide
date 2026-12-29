use egui::Context;
use rfd::FileDialog;
use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
    sync::mpsc,
    thread,
};

pub(crate) struct Export {
    pub file_name: String,
    pub body: String,
}

pub(crate) struct Imported {
    pub name: Option<String>,
    pub body: String,
}

type Outcome = io::Result<Option<Imported>>;
pub(crate) struct Transfer(mpsc::Receiver<Outcome>);

fn strip_markdown_extension(name: &str) -> &str {
    let trimmed = name.trim();
    if trimmed.eq_ignore_ascii_case(".md") || trimmed.eq_ignore_ascii_case(".markdown") {
        return "";
    }
    match trimmed.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty() && (ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")) =>
        {
            stem
        }
        _ => trimmed,
    }
}

fn is_windows_reserved(stem: &str) -> bool {
    matches!(
        stem,
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}

pub(crate) fn export_file_name(name: &str) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in strip_markdown_extension(name).chars() {
        if ch.is_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            for lower in ch.to_lowercase() {
                slug.push(lower);
            }
            pending_dash = false;
        } else {
            pending_dash = true;
        }
    }
    if slug.is_empty() || is_windows_reserved(&slug) {
        return "note.md".to_owned();
    }
    slug.push_str(".md");
    slug
}

fn import_note_name(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy();
    let clean: String = stem.chars().map(|ch| if ch.is_control() { ' ' } else { ch }).collect();
    let trimmed = clean.trim();
    (!trimmed.is_empty()).then(|| trimmed.chars().take(100).collect())
}

fn markdown(path: &Path, body: Option<String>) -> Outcome {
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    if let Some(text) = body {
        super::files::write(path, &text)?;
        Ok(None)
    } else {
        if !path.is_file() {
            return Err(ErrorKind::InvalidInput.into());
        }
        let body = fs::read_to_string(path)?;
        Ok(Some(Imported {
            name: import_note_name(path),
            body: body.trim_start_matches('\u{feff}').replace("\r\n", "\n"),
        }))
    }
}

impl Transfer {
    pub(crate) fn start(ctx: Context, export: Option<Export>) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let dialog = FileDialog::new().add_filter("Markdown", &["md", "markdown"]);
            let (path, body) = if let Some(export) = export {
                (dialog.set_file_name(&export.file_name).save_file(), Some(export.body))
            } else {
                (dialog.pick_file(), None)
            };
            let result = path
                .ok_or_else(|| ErrorKind::Interrupted.into())
                .and_then(|p| markdown(&p, body));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        Self(rx)
    }

    pub(crate) fn poll(&self) -> Option<Outcome> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(ErrorKind::Other.into())),
        }
    }
}

#[test]
fn export_file_name_slugifies_unicode_and_falls_back_safely() {
    for (input, expected) in [
        ("test-text", "test-text.md"),
        ("Text Test", "text-test.md"),
        ("  Plan   v1 / final! ", "plan-v1-final.md"),
        ("Café del día", "café-del-día.md"),
        ("工作 计划", "工作-计划.md"),
        ("README.md", "readme.md"),
        ("Borrador.MARKDOWN", "borrador.md"),
        ("", "note.md"),
        ("   ", "note.md"),
        ("!!! 🚀", "note.md"),
        (".md", "note.md"),
        ("CON", "note.md"),
        ("aux.md", "note.md"),
        ("LPT1", "note.md"),
    ] {
        assert_eq!(export_file_name(input), expected, "{input:?}");
    }
}

#[test]
fn copies_markdown_without_changing_original() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("Plan del IDE.MD");
    let dest = tmp.path().join("copy.markdown");
    fs::write(&source, "\u{feff}# Café\r\n").unwrap();
    let mut imported = markdown(&source, None).unwrap().unwrap();
    assert_eq!(imported.name.as_deref(), Some("Plan del IDE"));
    assert_eq!(imported.body, "# Café\n");
    imported.body.push_str("More");
    markdown(&dest, Some(imported.body.clone())).unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), imported.body);
    assert_eq!(fs::read_to_string(&source).unwrap(), "\u{feff}# Café\r\n");
    assert!(markdown(&source.with_extension("png"), Some(imported.body)).is_err());

    let blank_name = tmp.path().join("   .md");
    fs::write(&blank_name, "Contenido").unwrap();
    let unnamed = markdown(&blank_name, None).unwrap().unwrap();
    assert_eq!(unnamed.name, None);
    assert_eq!(unnamed.body, "Contenido");

    let long_stem = "á".repeat(120);
    let long_file = tmp.path().join(format!("{long_stem}.md"));
    fs::write(&long_file, "Texto").unwrap();
    let long = markdown(&long_file, None).unwrap().unwrap();
    assert_eq!(long.name.as_deref().map(|s| s.chars().count()), Some(100));
}
