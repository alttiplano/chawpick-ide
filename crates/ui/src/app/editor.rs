mod closing;
pub(super) use closing::Exit;
mod saving;
use crate::ide::OpenMode;
use app_editor::{Buffer, DocumentId, Session};
use app_project::{FileRequest, FileVersion, NodeId, ReadError};
use app_tasks::{Executor, Group, Priority};
use std::sync::{Arc, mpsc};

type Reply = Result<(Buffer, FileVersion), ReadError>;

const MAX_PENDING: usize = 16;

struct Pending {
    file: FileRequest,
    result: mpsc::Receiver<Reply>,
    _task: Group,
    mode: OpenMode,
    foreground: bool,
}

pub(super) struct Editor {
    documents: Session<FileVersion>,
    saves: saving::Saves,
    closing: Option<closing::Closing>,
    project: Option<NodeId>,
    executor: Executor,
    pending: Vec<Pending>,
    failed: Option<(FileRequest, ReadError, OpenMode)>,
    preview: Option<DocumentId>,
    focus: bool,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Editor {
    pub(super) fn new(executor: &Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            documents: Session::default(),
            saves: Default::default(),
            closing: None,
            project: None,
            executor: executor.clone(),
            pending: vec![],
            failed: None,
            preview: None,
            focus: false,
            wake: Arc::new(wake),
        }
    }

    pub(super) fn view(&mut self, code_size: u8) -> crate::ide::EditorView<'_> {
        let blocked = self.closing.is_some() || self.save_prompt();
        crate::ide::EditorView {
            documents: Some(&mut self.documents),
            preview: self.preview,
            focus: std::mem::take(&mut self.focus),
            loading: self.pending.iter().any(|p| p.foreground),
            failure: self.failed.as_ref().map(|(file, error, mode)| (file, *error, *mode)),
            blocked,
            code_size,
        }
    }

    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.failed = None;
        self.preview = None;
        self.focus = false;
        self.project = None;
        self.documents.clear();
        self.saves = Default::default();
        self.closing = None;
    }

    pub(super) fn cancel(&mut self) {
        self.pending.retain(|p| !p.foreground);
        self.failed = None;
    }

    fn supersede(&mut self) {
        self.failed = None;
        self.focus = false;
        self.pending.retain_mut(|p| {
            p.foreground = false;
            p.mode == OpenMode::Pin
        });
    }

    pub(super) fn activate(&mut self, id: DocumentId, pin: bool) {
        if self.documents.get(id).is_none() {
            return;
        }
        self.supersede();
        if pin && self.preview == Some(id) {
            self.preview = None;
        }
        self.documents.activate(id);
        self.focus = true;
    }

    pub(super) fn close(&mut self, id: DocumentId, next: Option<DocumentId>) {
        if self.preview == Some(id) {
            self.preview = None;
        }
        if self.documents.active().is_some_and(|d| d.id() == id) {
            self.supersede();
            self.focus = true;
        }
        self.documents.close(id);
        if let Some(next) = next {
            self.documents.activate(next);
        }
    }

    pub(super) fn open(&mut self, file: FileRequest, mode: OpenMode) {
        if self.project != Some(file.project()) {
            return;
        }
        // Promote in place even if the worker has posted a result since the first click.
        let existing = self
            .pending
            .iter()
            .position(|p| p.file.path() == file.path())
            .map(|i| self.pending.remove(i));
        self.supersede();
        if let Some(mut request) = existing {
            if mode == OpenMode::Pin {
                request.mode = mode;
            }
            request.foreground = true;
            self.pending.push(request);
            return;
        }
        let existing = self.documents.iter().find(|d| d.path() == file.path()).map(|d| d.id());
        if let Some(doc) = existing {
            self.documents.activate(doc);
            self.focus = mode == OpenMode::Pin;
            if self.focus && self.preview == Some(doc) {
                self.preview = None;
            }
            return;
        }
        if self.pending.len() >= MAX_PENDING || self.reserved(file.path()) {
            self.failed = Some((file, ReadError::Unavailable, mode));
            return;
        }
        let (send, result) = mpsc::channel();
        let wake = self.wake.clone();
        let request = file.clone();
        let task = self.executor.group(Priority::Interactive, 1);
        let started = task.submit(move |token| {
            let result = request.read(|| token.cancelled()).and_then(|data| {
                let buffer = Buffer::build(data.blocks, data.bom, || token.cancelled()).ok_or(ReadError::Cancelled)?;
                Ok((buffer, data.version))
            });
            if !token.cancelled() && send.send(result).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            self.pending.push(Pending {
                file,
                result,
                _task: task,
                mode,
                foreground: true,
            });
        } else {
            self.failed = Some((file, ReadError::Unavailable, mode));
        }
    }

    pub(super) fn poll(&mut self, project: &app_project::Session) {
        if self
            .preview
            .and_then(|id| self.documents.get(id))
            .is_some_and(|d| d.revision() != 0)
        {
            self.preview = None;
        }
        self.poll_saves();
        let root = project.tree().map(|tree| tree.root().id());
        if self.project != root {
            self.clear();
            self.project = root;
        }
        self.pending.retain(|pending| {
            let reply = match pending.result.try_recv() {
                Ok(reply) => reply,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err(ReadError::Unavailable),
            };
            match reply {
                Ok((buffer, version)) => {
                    let id = self.documents.insert(pending.file.path().into(), buffer, version);
                    if pending.foreground {
                        self.documents.activate(id);
                        self.focus = pending.mode == OpenMode::Pin;
                        if pending.mode == OpenMode::Preview
                            && let Some(old) = self.preview.replace(id)
                            && old != id
                        {
                            self.documents.close(old);
                        }
                    }
                }
                Err(error) if pending.foreground => self.failed = Some((pending.file.clone(), error, pending.mode)),
                Err(_) => {}
            }
            false
        });
    }
}

#[cfg(test)]
mod tests;
