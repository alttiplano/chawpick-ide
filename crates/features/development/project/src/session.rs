use crate::tasks::FolderChecks;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    ChooseOneFolder,
    NotFound,
    PermissionDenied,
    Unavailable,
}

impl From<io::Error> for OpenError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotADirectory => Self::ChooseOneFolder,
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenStatus<'a> {
    Idle,
    Opening,
    Failed { error: OpenError, retry: Option<&'a Path> },
}

#[derive(Default)]
enum Request {
    #[default]
    Idle,
    Opening {
        path: PathBuf,
        result: Receiver<Result<(), OpenError>>,
    },
    Failed {
        error: OpenError,
        retry: Option<PathBuf>,
    },
}

/// One local project per window and profile.
#[derive(Default)]
pub struct Session {
    root: Option<PathBuf>,
    recent: Vec<PathBuf>,
    request: Request,
    checks: FolderChecks,
}

impl Session {
    /// The last successfully opened root remains active while validating its replacement.
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Successfully opened folders, newest first, for this profile only.
    pub fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    pub fn status(&self) -> OpenStatus<'_> {
        match &self.request {
            Request::Idle => OpenStatus::Idle,
            Request::Opening { .. } => OpenStatus::Opening,
            Request::Failed { error, retry } => OpenStatus::Failed {
                error: *error,
                retry: retry.as_deref(),
            },
        }
    }

    /// An empty selection cancels opening. Asynchronous completion wakes the owner
    /// after publishing the result, which the owner applies with poll().
    pub fn open(&mut self, paths: &[PathBuf], wake: impl FnOnce() + Send + 'static) {
        self.open_with(paths, wake, validate_folder);
    }

    /// Report a selection that could not be resolved to a local path.
    pub fn reject_selection(&mut self, error: OpenError) {
        self.cancel_open();
        self.request = Request::Failed { error, retry: None };
    }

    fn open_with(
        &mut self,
        paths: &[PathBuf],
        wake: impl FnOnce() + Send + 'static,
        validate: impl FnOnce(&Path) -> Result<(), OpenError> + Send + 'static,
    ) {
        let [path] = paths else {
            if paths.is_empty() {
                self.cancel_open();
            } else {
                self.reject_selection(OpenError::ChooseOneFolder);
            }
            return;
        };
        if matches!(&self.request, Request::Opening { path: current, .. } if current == path) {
            return;
        }

        // Replacing the receiver invalidates even an already queued reply from an older session.
        self.cancel_open();
        let (send, result) = mpsc::sync_channel(1);
        let candidate = path.clone();
        let started = self.checks.start(move || {
            if send.send(validate(&candidate)).is_ok() {
                wake();
            }
        });
        self.request = match started {
            Ok(()) => Request::Opening {
                path: path.clone(),
                result,
            },
            Err(_) => Request::Failed {
                error: OpenError::Unavailable,
                retry: Some(path.clone()),
            },
        };
    }

    pub fn poll(&mut self) {
        let Request::Opening { path, result } = &mut self.request else {
            return;
        };
        let outcome = match result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(OpenError::Unavailable),
        };
        self.request = match outcome {
            Ok(()) => {
                self.recent.retain(|previous| previous != path);
                self.recent.insert(0, path.clone());
                self.recent.truncate(16);
                self.root = Some(std::mem::take(path));
                Request::Idle
            }
            Err(error) => Request::Failed {
                error,
                retry: (error != OpenError::ChooseOneFolder).then(|| std::mem::take(path)),
            },
        };
    }

    pub fn cancel_open(&mut self) {
        self.request = Request::Idle;
        self.checks.cancel_queued();
    }

    pub fn close(&mut self) {
        self.cancel_open();
        self.root = None;
    }

    pub fn leave_profile(&mut self) {
        self.close();
        self.recent.clear();
    }
}

fn validate_folder(path: &Path) -> Result<(), OpenError> {
    if !path.metadata()?.is_dir() {
        return Err(OpenError::ChooseOneFolder);
    }
    // Test listing access without scanning the subtree or reading file contents.
    path.read_dir()?.next().transpose()?;
    Ok(())
}

#[cfg(test)]
mod tests;
