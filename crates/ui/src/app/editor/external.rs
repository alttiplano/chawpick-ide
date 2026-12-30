use super::{Buffer, DocumentId, Editor, FileRequest, FileVersion, Reply};
use app_i18n::{Language, Text};
use app_project::FileWatch;
use eframe::egui;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

struct Change {
    base: FileVersion,
    target: Option<PathBuf>,
    result: Reply,
}
type Changes = HashMap<PathBuf, Change>;

#[derive(Default)]
pub(super) struct External {
    watcher: Option<FileWatch>,
    observed: Vec<(DocumentId, PathBuf, FileVersion)>,
    changes: Arc<Mutex<Changes>>,
    pub(super) conflicts: Vec<(DocumentId, Reply)>,
}

impl Editor {
    pub(super) fn poll_external(&mut self) {
        let Some(root) = self.project.filter(|_| self.watching) else {
            return;
        };
        if self.documents.iter().len() == 0 {
            if self.external.watcher.is_some() {
                self.external = Default::default();
            }
            return;
        }
        let state = &mut self.external;
        if state.watcher.is_none() {
            let changes = state.changes.clone();
            let wake = self.wake.clone();
            state.watcher = FileWatch::start(move |file, base, target, data| {
                let result = data.and_then(|data| {
                    let buffer = Buffer::build(data.blocks, data.bom, || Arc::strong_count(&changes) == 1)
                        .ok_or(app_project::ReadError::Cancelled)?;
                    Ok((buffer, data.version))
                });
                changes
                    .lock()
                    .unwrap()
                    .insert(file.path().to_owned(), Change { base, target, result });
                wake();
            })
            .ok();
        }
        if !state
            .observed
            .iter()
            .map(|(id, path, v)| (*id, path.as_path(), *v))
            .eq(self.documents.entries().map(|(doc, v)| (doc.id(), doc.path(), *v)))
        {
            state.conflicts.retain(|(id, _)| {
                state.observed.iter().any(|(old, path, v)| {
                    old == id
                        && self.documents.get(*id).is_some_and(|d| d.path() == path)
                        && self.documents.version(*id) == Some(v)
                })
            });
            state.observed = self
                .documents
                .entries()
                .map(|(d, v)| (d.id(), d.path().to_owned(), *v))
                .collect();

            if let Some(watcher) = &state.watcher {
                watcher.observe(
                    state
                        .observed
                        .iter()
                        .filter_map(|(_, path, v)| Some((FileRequest::at(root, path.clone())?, *v)))
                        .collect(),
                );
            }
        }
        if self.saving() || self.closing.is_some() {
            return;
        }
        let state = &mut self.external;
        let changes = std::mem::take(&mut *state.changes.lock().unwrap());
        for (path, Change { base, target, result }) in changes {
            let Some((id, _, _)) = state.observed.iter().find(|(_, p, v)| *p == path && *v == base) else {
                continue;
            };
            let id = *id;
            state.conflicts.retain(|(other, _)| *other != id);
            if let Some(path) = target
                && !self.documents.iter().any(|d| d.path() == path)
                && !self.pending.iter().any(|p| p.file.path() == path)
            {
                self.documents.get_mut(id).unwrap().relocate(path);
                (self.wake)();
                continue;
            }
            let Some(doc) = self.documents.get_mut(id) else {
                continue;
            };
            match result {
                Ok((_, version)) if version == base => {}
                Ok((buffer, version)) if doc.is_saved() => {
                    self.documents.reload(id, buffer, version);
                    (self.wake)();
                }
                result => {
                    if result.is_err() {
                        doc.detach();
                    }
                    if self.preview == Some(id) {
                        self.preview = None;
                    }
                    state.conflicts.push((id, result));
                }
            }
        }
    }

    pub(super) fn external_dialog(&mut self, ctx: &egui::Context, lang: Language) {
        let Some((id, reply)) = self.external.conflicts.last() else {
            return;
        };
        let Some(doc) = self.documents.get(*id) else { return };
        let modal = egui::Modal::new(egui::Id::unique("external_change")).show(ctx, |ui| {
            ui.set_max_width(400.);
            ui.add(egui::Label::new(doc.path().to_string_lossy()).wrap());
            ui.label(lang.text(if reply.is_ok() {
                Text::EditorChanged
            } else {
                Text::EditorLost
            }));
            ui.horizontal_wrapped(|ui| {
                [Text::EditorReload, Text::EditorSaveAs, Text::Cancel]
                    .into_iter()
                    .find(|key| (*key != Text::EditorReload || reply.is_ok()) && ui.button(lang.text(*key)).clicked())
            })
            .inner
        });
        if let Some(choice) = modal.inner.or_else(|| modal.should_close().then_some(Text::Cancel)) {
            let (id, reply) = self.external.conflicts.pop().unwrap();
            match choice {
                Text::EditorReload => {
                    if let Ok((buffer, version)) = reply {
                        self.documents.reload(id, buffer, version);
                    }
                }
                Text::EditorSaveAs => self.request_save(id, true),
                _ => {}
            }
            ctx.request_repaint();
        }
    }
}

fn destination(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(from).ok()?;
    Some(if rest.as_os_str().is_empty() {
        to.to_owned()
    } else {
        to.join(rest)
    })
}

impl Editor {
    pub(in crate::app) fn moved(&mut self, from: &Path, to: &Path) {
        let affected: Vec<_> = self
            .documents
            .iter()
            .filter_map(|doc| Some((doc.id(), destination(doc.path(), from, to)?)))
            .collect();
        for (id, target) in affected {
            let occupied = self.documents.iter().any(|d| d.id() != id && d.path() == target);
            let doc = self.documents.get_mut(id).unwrap();
            if occupied {
                doc.detach();
                self.external.conflicts.push((id, Err(app_project::ReadError::Changed)));
                self.preview = self.preview.filter(|other| *other != id);
            } else {
                doc.relocate(target);
            }
        }
        // A reply from the old path may already be queued, even after a successful rename.
        let moved: Vec<_> = self
            .pending
            .extract_if(.., |p| p.file.path().starts_with(from))
            .collect();
        for request in moved {
            if let Some(path) = destination(request.file.path(), from, to)
                && !self.documents.iter().any(|d| d.path() == path)
                && !self.pending.iter().any(|p| p.file.path() == path)
                && let Some(file) = FileRequest::at(request.file.project(), path)
            {
                self.read(file, request.mode, request.foreground);
            }
        }
    }
}
