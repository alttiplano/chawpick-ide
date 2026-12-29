use app_editor::{Buffer, Session};
use app_project::{FileRequest, FileVersion, NodeId, ReadError};
use app_tasks::{Executor, Group, Priority};
use std::sync::{Arc, mpsc};

type Reply = Result<(Buffer, FileVersion), ReadError>;

struct Pending {
    file: FileRequest,
    result: mpsc::Receiver<Reply>,
}

pub(super) struct Editor {
    documents: Session<FileVersion>,
    project: Option<NodeId>,
    tasks: Group,
    pending: Option<Pending>,
    failed: Option<(FileRequest, ReadError)>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Editor {
    pub(super) fn new(executor: &Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            documents: Session::default(),
            project: None,
            tasks: executor.group(Priority::Interactive, 1),
            pending: None,
            failed: None,
            wake: Arc::new(wake),
        }
    }

    pub(super) fn view(&self, code_size: u8) -> crate::ide::EditorView<'_> {
        crate::ide::EditorView {
            document: self.documents.active(),
            loading: self.pending.is_some(),
            failure: self.failed.as_ref().map(|(file, error)| (file, *error)),
            code_size,
        }
    }

    pub(super) fn clear(&mut self) {
        self.cancel();
        self.project = None;
        self.documents.clear();
    }

    pub(super) fn cancel(&mut self) {
        self.tasks.cancel();
        self.pending = None;
        self.failed = None;
    }

    pub(super) fn open(&mut self, file: FileRequest) {
        if self.project != Some(file.project()) || self.pending.as_ref().is_some_and(|p| p.file.path() == file.path()) {
            return;
        }
        self.cancel();
        if self.documents.active().is_some_and(|doc| doc.path() == file.path()) {
            return;
        }
        // Replacing the receiver also invalidates results published just before cancellation.
        let (send, result) = mpsc::channel();
        let wake = self.wake.clone();
        let request = file.clone();
        let started = self.tasks.submit(move |token| {
            let result = request.read(|| token.cancelled()).and_then(|data| {
                let buffer = Buffer::build(data.blocks, data.bom, || token.cancelled()).ok_or(ReadError::Cancelled)?;
                Ok((buffer, data.version))
            });
            if !token.cancelled() && send.send(result).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            self.pending = Some(Pending { file, result });
        } else {
            self.failed = Some((file, ReadError::Unavailable));
        }
    }

    pub(super) fn poll(&mut self, project: &app_project::Session) {
        let root = project.tree().map(|tree| tree.root().id());
        if self.project != root {
            self.clear();
            self.project = root;
        }
        let Some(pending) = &self.pending else { return };
        let reply = match pending.result.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(ReadError::Unavailable),
        };
        let file = self.pending.take().expect("completed request").file;
        match reply {
            Ok((buffer, version)) => self.documents.open(file.path().into(), buffer, version),
            Err(error) => self.failed = Some((file, error)),
        }
    }
}

#[cfg(test)]
mod tests;
