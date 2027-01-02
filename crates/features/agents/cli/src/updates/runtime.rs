use super::{Detector, Error, Path, PathBuf, Read, Result, Version, inside, stable};
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Runtime {
    pub node: PathBuf,
    pub npm: PathBuf,
    pub(super) version: Version,
}

impl Runtime {
    // Only probe a standard Node installation, never an arbitrary project or PATH shim.
    pub fn detect(d: &Detector, cancel: &dyn Fn() -> bool) -> Result<Self> {
        let node = d.resolve("node", &[]).map_err(|_| Error::Runtime)?.executable;
        let dir = node.parent().ok_or(Error::Runtime)?;
        if !["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
            .iter()
            .any(|p| dir == Path::new(p))
        {
            return Err(Error::Runtime);
        }
        let npm = dir.join("npm").canonicalize().map_err(|_| Error::Runtime)?;
        let node = node.canonicalize().map_err(|_| Error::Runtime)?;
        if !npm.ends_with("npm/bin/npm-cli.js")
            || inside(&d.root, &npm)
            || [&node, &npm]
                .iter()
                .any(|p| !p.starts_with("/usr") && !p.starts_with("/opt/homebrew"))
        {
            return Err(Error::Runtime);
        }
        let mut cmd = Command::new(&node);
        cmd.env_clear().current_dir("/").arg("--version").stdout(Stdio::piped());
        let output = run(&mut cmd, Duration::from_secs(3), cancel)?;
        let text = std::str::from_utf8(&output).map_err(|_| Error::Runtime)?;
        let version = stable(text.trim().strip_prefix('v').ok_or(Error::Runtime)?)?;
        if version.major < 22 {
            return Err(Error::Runtime);
        }
        Ok(Self { node, npm, version })
    }
}

pub(super) fn run(cmd: &mut Command, timeout: Duration, cancel: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    let start = Instant::now();
    let mut retries = 0;
    let mut child = loop {
        if cancel() {
            return Err(Error::Cancelled);
        }
        match cmd.spawn() {
            Ok(child) => break child,
            // A concurrent fork may briefly inherit a writer to the staged executable.
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy && retries < 3 => {
                let delay = Duration::from_millis(10);
                if start.elapsed() + delay >= timeout {
                    return Err(Error::Runtime);
                }
                retries += 1;
                std::thread::sleep(delay);
            }
            Err(_) => return Err(Error::Runtime),
        }
    };
    loop {
        let cancelled = cancel();
        let status = child.try_wait();
        match status {
            Ok(Some(status)) if status.success() && !cancelled => {
                let mut bytes = Vec::new();
                if let Some(out) = child.stdout.take() {
                    // A provider helper can inherit the pipe and outlive the version command.
                    #[cfg(unix)]
                    rustix::fs::fcntl_setfl(&out, rustix::fs::OFlags::NONBLOCK).map_err(|_| Error::Runtime)?;
                    if let Err(err) = out.take(128).read_to_end(&mut bytes)
                        && (bytes.is_empty() || err.kind() != std::io::ErrorKind::WouldBlock)
                    {
                        return Err(Error::Runtime);
                    }
                }
                return Ok(bytes);
            }
            Ok(None) if !cancelled && start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(40)),
            Ok(Some(_)) => return Err(if cancelled { Error::Cancelled } else { Error::Install }),
            _ => {
                #[cfg(unix)]
                if matches!(status, Ok(None))
                    && let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32)
                {
                    let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(if cancelled { Error::Cancelled } else { Error::Install });
            }
        }
    }
}

pub(super) fn verify(mut cmd: Command, dir: &Path, version: &Version, cancel: &dyn Fn() -> bool) -> Result<()> {
    let temp = tempfile::tempdir_in(dir).map_err(|_| Error::Storage)?;
    let work = temp.path();
    cmd.arg("--version")
        .current_dir(work)
        .env_clear()
        .env("HOME", work)
        .env("USERPROFILE", work)
        .env("NO_COLOR", "1")
        .env("COPILOT_AUTO_UPDATE", "false")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1");
    #[cfg(unix)]
    cmd.env("PATH", "/usr/bin:/bin");
    #[cfg(windows)]
    cmd.env("SystemRoot", std::env::var_os("SystemRoot").ok_or(Error::Runtime)?)
        .env("TEMP", work)
        .env("APPDATA", work)
        .env("LOCALAPPDATA", work);

    // A descendant holding a pipe open must not defeat the verification deadline.
    let output = work.join("version");
    cmd.stdout(std::fs::File::create_new(&output).map_err(|_| Error::Storage)?);
    run(&mut cmd, Duration::from_secs(30), cancel).map_err(|e| if e == Error::Runtime { Error::Install } else { e })?;
    let mut bytes = Vec::new();
    std::fs::File::open(output)
        .and_then(|f| f.take(512).read_to_end(&mut bytes))
        .map_err(|_| Error::Storage)?;
    let line = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| s.lines().next())
        .ok_or(Error::Invalid)?;
    let found = line
        .split_whitespace()
        .find_map(|v| stable(v.trim_start_matches('v').trim_end_matches('.')).ok());
    if found.as_ref() != Some(version) {
        return Err(Error::Invalid);
    }
    Ok(())
}
