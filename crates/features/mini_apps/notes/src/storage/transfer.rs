use egui::Context;
use rfd::FileDialog;
use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
    sync::mpsc,
    thread,
};

type Outcome = io::Result<Option<String>>;
pub(crate) struct Transfer(mpsc::Receiver<Outcome>);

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
        Ok(Some(body.trim_start_matches('\u{feff}').replace("\r\n", "\n")))
    }
}

impl Transfer {
    pub(crate) fn start(ctx: Context, body: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let dialog = FileDialog::new().add_filter("Markdown", &["md", "markdown"]);
            let path = if body.is_some() {
                dialog.set_file_name("note.md").save_file()
            } else {
                dialog.pick_file()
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
fn copies_markdown_without_changing_original() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source.MD");
    let dest = tmp.path().join("copy.markdown");
    fs::write(&source, "\u{feff}# Café\r\n").unwrap();
    let mut copy = markdown(&source, None).unwrap().unwrap();
    assert_eq!(copy, "# Café\n");
    copy.push_str("More");
    markdown(&dest, Some(copy.clone())).unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), copy);
    assert_eq!(fs::read_to_string(&source).unwrap(), "\u{feff}# Café\r\n");
    assert!(markdown(&source.with_extension("png"), Some(copy)).is_err());
}
