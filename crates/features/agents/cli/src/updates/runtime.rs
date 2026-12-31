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
    if cancel() {
        return Err(Error::Cancelled);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::Runtime)?;
    let start = Instant::now();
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
