type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;

mod history;
mod operations;
mod persistence;
mod session;
mod storage;
mod tasks;
mod tree;
mod watch;

pub use operations::{EditError, EditKind, Transfer, TransferError, TransferResult};
pub use persistence::{ExplorerState, SessionSave};
pub use session::{OpenError, OpenStatus, Session};
pub use tree::{Children, Node, NodeId, NodeKind, Tree};
