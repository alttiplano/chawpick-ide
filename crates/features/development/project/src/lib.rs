type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;

mod files;
mod history;
mod operations;
mod persistence;
mod session;
mod storage;
mod tasks;
mod tree;
mod watch;

pub use files::{
    CachedFileVersion, FileContents, FileRequest, FileVersion, ProjectFiles, ReadError, SaveError, inspect, save,
};
pub use operations::{EditError, EditKind, Transfer, TransferError, TransferResult};
pub use persistence::{ExplorerState, SessionSave};
pub use session::{OpenError, OpenStatus, Session};
pub use tree::{Children, DirectoryId, Node, NodeId, NodeKind, Tree};
pub use watch::FileWatch;
