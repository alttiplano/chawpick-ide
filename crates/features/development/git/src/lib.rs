mod branches;
mod initialize;
pub use initialize::{initial_branch, initialize};
pub mod history;
pub mod remotes;
pub use branches::{Branch, BranchListing, Switch, Upstream, branches};
mod changes;
mod commits;
pub use changes::{Action, apply};
mod process;
mod repository;
pub mod reset;
pub mod setup;
mod watch;
pub use watch::Monitor;

pub use repository::{Change, Repository, Snapshot, inspect};

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Remote(remotes::Failure),
    Diverged,
    Destination,
    Protected,
    PartialDelete,
    Tracking,
    Identity,
    InvalidBranch,
    BranchExists,
    BranchOccupied,
    Changed,
    MissingGit,
    NoRepository,
    Failed,
    InvalidOutput,
    TooLarge,
    TimedOut,
    Cancelled,
}

type Result<T> = std::result::Result<T, Error>;

trait ReadGit {
    fn read(&self, dir: &Path, args: &[&str]) -> Result<Vec<u8>>;
}

fn native_path(bytes: &[u8]) -> Result<PathBuf> {
    if bytes.is_empty() || bytes.contains(&0) {
        return Err(Error::InvalidOutput);
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(std::ffi::OsStr::from_bytes(bytes).into())
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes)
            .map(PathBuf::from)
            .map_err(|_| Error::InvalidOutput)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absence_is_distinct_from_a_failed_command() {
        struct Fake(Error);
        impl ReadGit for Fake {
            fn read(&self, _: &Path, _: &[&str]) -> Result<Vec<u8>> {
                Err(self.0)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        for error in [Error::MissingGit, Error::NoRepository, Error::Failed] {
            assert_eq!(repository::locate(&Fake(error), dir.path()), Err(error));
        }
    }

    #[test]
    fn real_git_outside_repository() {
        let folder = tempfile::tempdir().unwrap();
        assert!(matches!(
            inspect(folder.path(), &|| false, |_| {}),
            Err(Error::MissingGit | Error::NoRepository)
        ));
    }
}
