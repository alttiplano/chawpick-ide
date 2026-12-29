type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;

mod history;
mod operations;
mod session;
mod tasks;
mod tree;
mod watch;

pub use operations::{EditError, EditKind, Transfer, TransferError, TransferResult};
pub use session::{OpenError, OpenStatus, Session};
pub use tree::{Children, Node, NodeId, NodeKind, Tree};
