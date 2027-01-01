mod analysis;
mod closing;
mod external;
mod local;
mod prompt;
pub(super) use closing::Exit;
mod saving;
use crate::ide::{FileLoad, OpenMode, SearchTarget, Version};
use app_editor::{Buffer, DocumentId, Session};
use app_project::{FileRequest, FileVersion, NodeId, ReadError};
use app_tasks::{Executor, Group, Priority};
use std::sync::{Arc, mpsc};

type Reply = Result<(Buffer, FileVersion), ReadError>;

const MAX_PENDING: usize = 16;

// Small previews cost less to drop inline than to start a worker.
const DEFER_RELEASE_CHARS: usize = 32 * 1024;

fn release(group: &Group, chars: usize, retired: impl Send + 'static) {
    if chars >= DEFER_RELEASE_CHARS {
        // A full queue or a failed thread start drops the closure here, bounding retention.
        let _ = group.submit(move |_| drop(retired));
    }
}

struct Pending {
    file: FileRequest,
    result: mpsc::Receiver<Reply>,
    _task: Group,
    mode: OpenMode,
    foreground: bool,
}

pub(super) struct Editor {
    syntax: analysis::Syntax,
    pub(super) documents: Session<FileVersion>,
    pub(super) profile: Option<std::path::PathBuf>,
    local: Option<local::Local>,
    external: external::External,
    pub(super) watching: bool,
    pub(super) deferred: Option<crate::ide::ProjectAction>,
    pub(super) mutating: bool,
    pub(super) switching: bool,
    pub(super) branch_switch: bool,
    saves: saving::Saves,
    closing: Option<closing::Closing>,
    pub(super) window_close_approved: bool,
    project: Option<NodeId>,
    executor: Executor,
    cleanup: Group,
    pending: Vec<Pending>,
    delayed: Option<(FileRequest, OpenMode)>,
    target: Option<Box<SearchTarget>>,
    failed: Option<(FileRequest, ReadError, OpenMode)>,
    preview: Option<DocumentId>,
    focus: bool,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Editor {
    pub(super) fn new(executor: &Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            syntax: Default::default(),
            documents: Session::default(),
            profile: None,
            local: None,
            external: Default::default(),
            watching: false,
            deferred: None,
            mutating: false,
            switching: false,
            branch_switch: false,
            saves: Default::default(),
            closing: None,
            window_close_approved: false,
            project: None,
            executor: executor.clone(),
            cleanup: executor.group(Priority::Background, 1),
            pending: vec![],
            delayed: None,
            target: None,
            failed: None,
            preview: None,
            focus: false,
            wake: Arc::new(wake),
        }
    }

    pub(super) fn branch_blocked(&self) -> bool {
        self.opening_files()
            || self.saving()
            || self.switching
            || self.closing.is_some()
            || self.deferred.is_some()
            || !self.external.conflicts.is_empty()
    }

    pub(super) fn checkout_changed(&mut self) {
        // Drop notifications from intermediate states and reread even same-stamp files.
        self.external = Default::default();
        self.poll_external();
    }

    pub(super) fn opening_files(&self) -> bool {
        !self.pending.is_empty() || self.delayed.is_some() || self.restoring_tabs()
    }

    pub(super) fn view(&mut self, code_size: u8) -> crate::ide::EditorView<'_> {
        let blocked = self.window_close_approved
            || self.closing.is_some()
            || self.save_prompt()
            || self.switching
            || self.branch_switch
            || self.local.as_ref().is_some_and(local::Local::awaiting);
        crate::ide::EditorView {
            controls: None,
            executor: Some(&self.executor),
            loading: if self.pending.iter().any(|p| p.foreground) {
                FileLoad::Foreground
            } else if self.opening_files() {
                FileLoad::Background
            } else {
                FileLoad::Idle
            },
            documents: Some(&mut self.documents),
            jump: None,
            preview: self.preview,
            focus: std::mem::take(&mut self.focus),
            failure: self.failed.as_ref().map(|(file, error, mode)| (file, *error, *mode)),
            blocked,
            code_size,
        }
    }

    pub(super) fn leave_profile(&mut self) {
        self.clear();
        self.syntax = Default::default();
        self.profile = None;
    }

    pub(super) fn clear(&mut self) {
        self.branch_switch = false;
        self.pending.clear();
        self.delayed = None;
        self.target = None;
        self.failed = None;
        self.preview = None;
        self.focus = false;
        self.project = None;
        let documents = std::mem::take(&mut self.documents);
        let chars = documents
            .iter()
            .fold(0usize, |total, doc| total.saturating_add(doc.char_count()));
        release(&self.cleanup, chars, (documents, self.syntax.reset()));
        self.local = None;
        self.deferred = None;
        self.mutating = false;
        self.switching = false;
        self.external = Default::default();
        self.saves = Default::default();
        self.closing = None;
    }

    pub(super) fn cancel(&mut self) {
        self.delayed = None;
        self.target = None;
        self.pending.retain(|p| !p.foreground);
        self.failed = None;
    }

    fn supersede(&mut self) {
        self.target = None;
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
        if let Some(doc) = self.documents.close(id) {
            release(&self.cleanup, doc.char_count(), (doc, self.syntax.detach(id)));
        }
        if let Some(next) = next {
            self.documents.activate(next);
        }
    }

    pub(super) fn open_match(&mut self, file: FileRequest, mode: OpenMode, target: Box<SearchTarget>) {
        if self.project != Some(file.project()) || self.switching {
            return;
        }
        let existing = self.documents.entries().find(|(d, _)| d.path() == file.path());
        let current = match (target.version, existing) {
            (Version::Disk(expected), Some((doc, version))) => doc.is_saved() && *version == expected,
            (Version::Disk(_), None) => true,
            (Version::Editor(id, revision), Some((doc, _))) => doc.id() == id && doc.revision() == revision,
            (Version::Editor(..), None) => false,
        };
        if current {
            self.open(file, mode);
        } else {
            self.supersede();
            self.delayed = None;
        }
        self.target = Some(target);
    }

    /// Consume a destination only after restoration, asynchronous reads and
    /// external reloads have settled. A stale match requests a new search.
    pub(super) fn take_match(
        &mut self,
        tree: Option<&app_project::Tree>,
    ) -> Result<Option<std::ops::Range<usize>>, crate::ide::SearchChannel> {
        if self.target.is_none() || self.delayed.is_some() || self.pending.iter().any(|p| p.foreground) {
            return Ok(None);
        }
        let target = self.target.take().unwrap();
        let tree = tree.ok_or(target.channel)?;
        let doc = self.documents.active().ok_or(target.channel)?;
        if self.switching
            || self.failed.is_some()
            || target.project != tree.root().id()
            || doc.path().strip_prefix(tree.root_path()) != Ok(target.relative.as_path())
            || target.range.start > target.range.end
            || target.range.end > doc.char_count()
        {
            return Err(target.channel);
        }
        let current = match target.version {
            Version::Disk(version) => doc.is_saved() && self.documents.disk_version() == Some(&version),
            Version::Editor(id, revision) => doc.id() == id && doc.revision() == revision,
        };
        current.then_some(Some(target.range)).ok_or(target.channel)
    }

    pub(super) fn open(&mut self, file: FileRequest, mode: OpenMode) {
        self.target = None;
        if self.local.as_ref().is_some_and(local::Local::awaiting) {
            self.delayed = Some((file, mode));
            return;
        }
        if self.project != Some(file.project()) || self.switching {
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
        self.read(file, mode, true);
    }

    fn read(&mut self, file: FileRequest, mode: OpenMode, foreground: bool) {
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
                foreground,
            });
        } else if foreground {
            self.failed = Some((file, ReadError::Unavailable, mode));
        } else {
            // There will be no worker callback to advance the restore queue.
            (self.wake)();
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
            if let (Some(profile), Some(path)) = (&self.profile, project.root()) {
                self.local = Some(local::Local::start(
                    self,
                    app_editor::persistence::Store::new(profile, path),
                ));
            }
        }
        // Reconcile any confirmed move before consuming reads from the old paths.
        if self.mutating {
            return;
        }
        let mut replaced_preview = None;
        self.pending.retain(|pending| {
            let reply = match pending.result.try_recv() {
                Ok(reply) => reply,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err(ReadError::Unavailable),
            };
            match reply {
                Ok((buffer, version)) => {
                    // A stale disk result must not replace the current preview.
                    if pending.foreground
                        && let Some(target) = &self.target
                        && target.version != Version::Disk(version)
                    {
                        return false;
                    }
                    let id = self.documents.insert(pending.file.path().into(), buffer, version);
                    if let Some(state) = &mut self.local {
                        state.restore_view(self.documents.get_mut(id).unwrap());
                    }
                    if pending.foreground {
                        self.documents.activate(id);
                        self.focus = pending.mode == OpenMode::Pin;
                        if pending.mode == OpenMode::Preview {
                            replaced_preview = self.preview.replace(id).filter(|&old| old != id);
                        }
                    }
                }
                Err(error) if pending.foreground => self.failed = Some((pending.file.clone(), error, pending.mode)),
                Err(_) => {}
            }
            false
        });
        if let Some(old) = replaced_preview {
            self.close(old, None);
        }
        self.poll_local();
        if !self.local.as_ref().is_some_and(local::Local::awaiting)
            && let Some((file, mode)) = self.delayed.take()
        {
            if let Some(target) = self.target.take() {
                self.open_match(file, mode, target);
            } else {
                self.open(file, mode);
            }
        }
        if !self.switching && !self.branch_switch {
            self.poll_external();
        }
    }
}

#[cfg(test)]
mod tests;
