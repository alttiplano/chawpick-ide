use crate::{Error, ReadGit, Result};
use std::{
    env,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIMIT: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

pub(super) struct Git<'a> {
    pub(super) executable: PathBuf,
    cancelled: &'a dyn Fn() -> bool,
}

fn executable(project: &Path, dirs: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
    let project = project.canonicalize().map_err(|_| Error::Failed)?;
    let mut unavailable = Error::MissingGit;
    for dir in dirs.filter(|p| p.is_absolute()) {
        let candidate = dir.join(if cfg!(windows) { "git.exe" } else { "git" });
        let path = match candidate.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                unavailable = Error::Failed;
                continue;
            }
        };
        if path.starts_with(&project) || !path.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if !path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0) {
                unavailable = Error::Failed;
                continue;
            }
        }
        return Ok(path);
    }
    Err(unavailable)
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
        self.run(dir, args, &[], None)
    }
}

impl Git<'_> {
    pub(super) fn run(&self, dir: &Path, args: &[&str], paths: &[&Path], message: Option<String>) -> Result<Vec<u8>> {
        self.configured(dir, args, paths, message, &|_| {})
    }

    pub(super) fn configured(
        &self,
        dir: &Path,
        args: &[&str],
        paths: &[&Path],
        message: Option<String>,
        configure: &dyn Fn(&mut Command),
    ) -> Result<Vec<u8>> {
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
        let input = if args.contains(&"--pathspec-from-file=-") {
            let mut bytes = Vec::new();
            for path in paths {
                bytes.extend_from_slice(path.as_os_str().as_encoded_bytes());
                bytes.push(0);
            }
            Some(Input::Paths(bytes))
        } else {
            message.map(Input::Message)
        };
        cmd.current_dir(dir)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .args([
                "--no-optional-locks",
                "--literal-pathspecs",
                "-c",
                "core.fsmonitor=false",
            ]);
        configure(&mut cmd);
        cmd.args(args)
            .args(if matches!(input, Some(Input::Paths(_))) {
                &[][..]
            } else {
                paths
            })
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let timeout = if matches!(input, Some(Input::Message(_))) {
            Duration::from_secs(120)
        } else {
            TIMEOUT
        };
        let remote = matches!(args, ["ls-remote" | "fetch" | "push", ..] | ["-c", _, "push", ..]);
        run_child(cmd, input, self.cancelled, timeout, remote)
    }
}

pub(super) enum Input {
    Message(String),
    Paths(Vec<u8>),
}

pub(super) fn supervise(
    cmd: Command,
    input: Option<Input>,
    cancelled: &dyn Fn() -> bool,
    timeout: Duration,
) -> Result<Vec<u8>> {
    run_child(cmd, input, cancelled, timeout, false)
}

fn run_child(
    mut cmd: Command,
    input: Option<Input>,
    cancelled: &dyn Fn() -> bool,
    timeout: Duration,
    remote: bool,
) -> Result<Vec<u8>> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
    let mut child = cmd.spawn().map_err(|_| Error::Failed)?;
    let start = Instant::now();
    // Large input must not block the supervisor or either output pipe.
    let committing = matches!(input, Some(Input::Message(_)));
    let input = input.map(|input| {
        let bytes = match input {
            Input::Message(text) => text.into_bytes(),
            Input::Paths(bytes) => bytes,
        };
        let mut pipe = child.stdin.take().unwrap();
        thread::Builder::new()
            .name("git-stdin".into())
            .spawn(move || pipe.write_all(&bytes))
    });
    let stdout = drain(child.stdout.take().unwrap(), LIMIT, committing);
    let stderr = drain(child.stderr.take().unwrap(), 4096, true);
    loop {
        let status = child.try_wait();
        let error = if cancelled() {
            Error::Cancelled
        } else if start.elapsed() >= timeout {
            Error::TimedOut
        } else if input.as_ref().is_some_and(|job| job.is_err())
            || stdout.is_err()
            || stderr.is_err()
            || status.is_err()
        {
            Error::Failed
        } else if let Ok(Some(status)) = status
            && input
                .as_ref()
                .is_none_or(|job| job.as_ref().is_ok_and(thread::JoinHandle::is_finished))
            && stdout.as_ref().is_ok_and(thread::JoinHandle::is_finished)
            && stderr.as_ref().is_ok_and(thread::JoinHandle::is_finished)
        {
            let out = stdout?.join().map_err(|_| Error::Failed)??;
            let err = stderr?.join().map_err(|_| Error::Failed)??;
            return if status.success() {
                if let Some(Ok(job)) = input {
                    job.join().map_err(|_| Error::Failed)?.map_err(|_| Error::Failed)?;
                }
                Ok(out)
            } else if committing
                && (err.starts_with(b"Author identity unknown")
                    || err.starts_with(b"Committer identity unknown")
                    || err.starts_with(b"fatal: unable to auto-detect email address"))
            {
                Err(Error::Identity)
            } else if err.starts_with(b"fatal: not a git repository (or any of the parent directories):")
                || err.starts_with(b"fatal: not a git repository (or any parent up to mount point ")
            {
                Err(Error::NoRepository)
            } else if remote {
                Err(remote_error(&err))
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

// LC_ALL=C stabilizes Git diagnostics. Only a category may leave the worker.
fn remote_error(stderr: &[u8]) -> Error {
    use crate::remotes::Failure;
    let message = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    let has = |patterns: &[&str]| patterns.iter().any(|p| message.contains(p));
    let reason = if has(&["host key verification failed", "remote host identification has changed"]) {
        Failure::HostKey
    } else if has(&[
        "authentication failed",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "permission denied (publickey",
        "invalid username or token",
        "returned error: 401",
    ]) {
        Failure::Authentication
    } else if has(&[
        "repository not found",
        "returned error: 404",
        "does not appear to be a git repository",
    ]) || (has(&["fatal: repository "]) && has(&[" not found"]))
    {
        Failure::NotFound
    } else if has(&[
        "protected branch",
        "repository rule violations",
        "pre-receive hook declined",
        "gh006:",
        "gh013:",
        "prohibited by gerrit",
    ]) {
        Failure::Rejected
    } else if has(&[
        "write access to repository not granted",
        "returned error: 403",
        "not allowed to push",
        "access denied",
    ]) || (has(&["permission to "]) && has(&[" denied to "]))
    {
        Failure::Permission
    } else if has(&[
        "could not resolve host",
        "could not resolve hostname",
        "could not resolve proxy",
        "failed to connect",
        "network is unreachable",
        "connection refused",
        "connection timed out",
    ]) {
        Failure::Network
    } else {
        return Error::Failed;
    };
    Error::Remote(reason)
}

// Drain both pipes concurrently. Never expose raw stderr or truncate a status record.
fn drain(
    mut pipe: impl Read + Send + 'static,
    limit: u64,
    discard_excess: bool,
) -> Result<thread::JoinHandle<Result<Vec<u8>>>> {
    thread::Builder::new()
        .name("git-pipe".into())
        .spawn(move || {
            let mut data = Vec::new();
            pipe.by_ref()
                .take(limit + 1)
                .read_to_end(&mut data)
                .map_err(|_| Error::Failed)?;
            if discard_excess && data.len() as u64 > limit {
                // A verbose hook must not receive a broken pipe or turn success into a retry.
                data.truncate(limit as usize);
                std::io::copy(&mut pipe, &mut std::io::sink()).map_err(|_| Error::Failed)?;
            }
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

    #[test]
    fn diagnoses_remote_errors_without_returning_the_diagnostic() {
        use crate::remotes::Failure;
        for (stderr, category) in [
            (
                "fatal: could not read Username for host: terminal prompts disabled",
                Failure::Authentication,
            ),
            ("Permission denied (publickey).", Failure::Authentication),
            ("remote: Permission to project denied to user.", Failure::Permission),
            ("remote: Repository not found.", Failure::NotFound),
            ("fatal: unable to access host: Could not resolve host", Failure::Network),
            ("remote: GH013: Repository rule violations", Failure::Rejected),
            ("Host key verification failed.", Failure::HostKey),
        ] {
            assert_eq!(remote_error(stderr.as_bytes()), Error::Remote(category));
        }
        assert_eq!(remote_error(b"error: failed to push some refs"), Error::Failed);
    }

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
        #[cfg(unix)]
        {
            let project = tempfile::tempdir().unwrap();
            assert_eq!(
                executable(project.path(), [dir.path().to_owned()].into_iter()),
                Err(Error::Failed)
            );
        }
        assert!(matches!(Git::new(dir.path(), &|| true), Err(Error::Cancelled)));
    }
}

#[cfg(all(test, unix))]
mod write_tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn synthetic_commit_respects_stdin_hook_result_and_identity() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("stand-in");
        let git = Git {
            executable: executable.clone(),
            cancelled: &|| false,
        };
        for (script, expected) in [
            (
                "cat >/dev/null; echo 'Author identity unknown' >&2; exit 128",
                Err(Error::Identity),
            ),
            ("cat >/dev/null; exit 1", Err(Error::Failed)),
            ("cat; head -c 8192 /dev/zero >&2", Ok(())),
        ] {
            fs::write(&executable, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
            let text = "🌱 中文\n".repeat(10000);
            let result = git.run(dir.path(), &["commit", "-F", "-"], &[], Some(text.clone()));
            if let Ok(out) = &result {
                assert!(out == text.as_bytes());
            }
            assert_eq!(result.map(drop), expected);
        }
    }

    #[test]
    fn batch_sends_literal_native_paths_only_on_stdin() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("stand-in");
        fs::write(
            &executable,
            b"#!/bin/sh\n[ \"$#\" = 7 ] && [ \"$2\" = --literal-pathspecs ] && cat\n",
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let git = Git {
            executable,
            cancelled: &|| false,
        };
        let paths = [Path::new(OsStr::from_bytes(b"-a\\b\n\xff")), Path::new(":(glob)* 中")];
        let output = git
            .run(
                dir.path(),
                &["add", "--pathspec-from-file=-", "--pathspec-file-nul"],
                &paths,
                None,
            )
            .unwrap();
        assert_eq!(
            output,
            [b"-a\\b\n\xff\0".as_slice(), ":(glob)* 中\0".as_bytes()].concat()
        );
    }
}
