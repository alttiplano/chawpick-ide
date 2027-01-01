use crate::{Error, ReadGit, Result};
use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIMIT: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

pub(super) struct Git<'a> {
    executable: PathBuf,
    cancelled: &'a dyn Fn() -> bool,
}

fn executable(project: &Path, dirs: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
    let project = project.canonicalize().map_err(|_| Error::Failed)?;
    dirs.filter(|p| p.is_absolute())
        .filter_map(|dir| {
            dir.join(if cfg!(windows) { "git.exe" } else { "git" })
                .canonicalize()
                .ok()
        })
        .find(|path| {
            if path.starts_with(&project) || !path.is_file() {
                return false;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            true
        })
        .ok_or(Error::MissingGit)
}

impl<'a> Git<'a> {
    pub(super) fn new(project: &Path, cancelled: &'a dyn Fn() -> bool) -> Result<Self> {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let path = env::var_os("PATH").ok_or(Error::MissingGit)?;
        Ok(Self {
            executable: executable(project, env::split_paths(&path))?,
            cancelled,
        })
    }
}

impl ReadGit for Git<'_> {
    fn read(&self, dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
        if (self.cancelled)() {
            return Err(Error::Cancelled);
        }
        let mut cmd = Command::new(&self.executable);
        // Never inherit a hook's alternate index, repository or trace destination.
        for (key, _) in env::vars_os() {
            if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                cmd.env_remove(key);
            }
        }
        cmd.current_dir(dir)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .args([
                "--no-optional-locks",
                "--literal-pathspecs",
                "-c",
                "core.fsmonitor=false",
            ])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
        let mut child = cmd.spawn().map_err(|_| Error::Failed)?;
        let start = Instant::now();
        let stdout = drain(child.stdout.take().unwrap(), LIMIT);
        let stderr = drain(child.stderr.take().unwrap(), 4096);
        loop {
            let status = child.try_wait();
            let error = if (self.cancelled)() {
                Error::Cancelled
            } else if start.elapsed() >= TIMEOUT {
                Error::TimedOut
            } else if stdout.is_err() || stderr.is_err() || status.is_err() {
                Error::Failed
            } else if let Ok(Some(status)) = status
                && stdout.as_ref().is_ok_and(thread::JoinHandle::is_finished)
                && stderr.as_ref().is_ok_and(thread::JoinHandle::is_finished)
            {
                let out = stdout?.join().map_err(|_| Error::Failed)??;
                let err = stderr?.join().map_err(|_| Error::Failed)??;
                return if status.success() {
                    Ok(out)
                } else if err.starts_with(b"fatal: not a git repository")
                    || err.starts_with(b"fatal: this operation must be run in a work tree")
                {
                    Err(Error::NoRepository)
                } else {
                    Err(Error::Failed)
                };
            } else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            if !matches!(status, Ok(Some(_))) {
                #[cfg(unix)]
                if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
                    let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
                }
                let _ = child.kill();
            }
            let _ = child.wait();
            return Err(error);
        }
    }
}

// Drain both pipes concurrently. Never expose raw stderr or truncate a status record.
fn drain(pipe: impl Read + Send + 'static, limit: u64) -> Result<thread::JoinHandle<Result<Vec<u8>>>> {
    thread::Builder::new()
        .name("git-pipe".into())
        .spawn(move || {
            let mut data = Vec::new();
            pipe.take(limit + 1).read_to_end(&mut data).map_err(|_| Error::Failed)?;
            if data.len() as u64 > limit {
                Err(Error::TooLarge)
            } else {
                Ok(data)
            }
        })
        .map_err(|_| Error::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn cancellation_stops_a_running_child() {
        let dir = tempfile::tempdir().unwrap();
        let polls = std::cell::Cell::new(0);
        let cancel = || {
            polls.set(polls.get() + 1);
            polls.get() > 2
        };
        // A stand-in for Git that ignores the arguments and stays alive until cancelled.
        use std::os::unix::fs::PermissionsExt;
        let executable = dir.path().join("slow");
        std::fs::write(&executable, "#!/bin/sh\nexec sleep 10\n").unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        let git = Git {
            executable,
            cancelled: &cancel,
        };
        let start = Instant::now();
        assert_eq!(git.read(dir.path(), &[]), Err(Error::Cancelled));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn ignores_missing_and_project_local_binaries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(if cfg!(windows) { "git.exe" } else { "git" }), b"").unwrap();
        assert_eq!(
            executable(dir.path(), [dir.path().to_owned(), ".".into()].into_iter()),
            Err(Error::MissingGit)
        );
        assert!(matches!(Git::new(dir.path(), &|| true), Err(Error::Cancelled)));
    }
}
