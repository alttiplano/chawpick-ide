use crate::Error;
use portable_pty::CommandBuilder;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::Arc;

const CHILD: &str = "--chawpick-pty-child";
const IDENTITY: &str = "CHAWPICK_PTY_DIRECTORY_ID";

/// A native executable with literal arguments and environment overrides.
/// Use an absolute path or a single name on PATH. The default selects the
/// preferred available shell. The session owner supplies the project directory.
#[derive(Default)]
pub struct Program {
    executable: Option<PathBuf>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) cached: Option<crate::cache::CachedTab>,
    pub(crate) history: Option<(String, String)>,
    args: Vec<OsString>,
    environment: Vec<(OsString, OsString)>,
}

impl Program {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: Some(executable.into()),
            ..Self::default()
        }
    }

    pub fn arg(mut self, value: impl Into<OsString>) -> Self {
        self.args.push(value.into());
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.environment.push((key.into(), value.into()));
        self
    }
}

fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else { return false };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok()
    }
    #[cfg(windows)]
    {
        path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    }
}

fn resolve(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() {
        return executable(path).then(|| path.to_owned());
    }
    // Never search an implicit project directory for a trusted CLI.
    if path.file_name()? != path.as_os_str() {
        return None;
    }
    env::split_paths(&env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(path))
        .find_map(|candidate| {
            #[cfg(windows)]
            let candidate = if candidate.extension().is_none() {
                candidate.with_extension("exe")
            } else {
                candidate
            };
            executable(&candidate).then_some(candidate)
        })
}

/// Blocking discovery for a finite background job. The preferred shell is first.
pub fn shells() -> Vec<PathBuf> {
    #[cfg(unix)]
    let (preferred, names) = (
        Some(OsString::from(CommandBuilder::new_default_prog().get_shell())),
        ["bash", "zsh", "fish", "sh"],
    );
    #[cfg(windows)]
    let (preferred, names) = (env::var_os("COMSPEC"), ["pwsh.exe", "powershell.exe", "cmd.exe"]);
    let mut result = Vec::new();
    let mut seen = Vec::new();
    let mut add = |path: PathBuf| {
        if let Some(path) = resolve(&path)
            && let Ok(real) = path.canonicalize()
            && !seen.contains(&real)
        {
            seen.push(real);
            result.push(path);
        }
    };
    if let Some(shell) = preferred {
        add(shell.into());
    }
    for name in names {
        add(name.into());
    }
    #[cfg(unix)]
    if let Ok(config) = std::fs::read_to_string("/etc/shells") {
        for line in config.lines().map(str::trim).filter(|s| s.starts_with('/')) {
            add(line.into());
        }
    }
    result
}

fn open_dir(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::DIRECTORY.bits() as i32);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000); // FILE_FLAG_BACKUP_SEMANTICS opens directories.
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(file)
}

fn identity(file: &File) -> io::Result<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata()?;
        Ok(format!("{}:{}", meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        let info = winapi_util::file::information(file)?;
        Ok(format!("{}:{}", info.volume_serial_number(), info.file_index()))
    }
}

pub(crate) struct Launch {
    pub command: CommandBuilder,
    // Keep the inode allocated until the child has checked its effective cwd.
    pub directory: Arc<File>,
}

pub(crate) fn prepare(root: &Path, directory: Arc<File>, program: Program) -> Result<Launch, Error> {
    if !root.is_absolute() {
        return Err(Error::Directory);
    }
    let id = identity(&directory).map_err(|_| Error::Directory)?;
    let actual = open_dir(root)
        .and_then(|dir| identity(&dir))
        .map_err(|_| Error::Directory)?;
    if id != actual {
        return Err(Error::Directory);
    }
    // Check the original project handle first, then pin the restored working directory
    // for the same child-side identity check. Missing folders fall back to the project.
    let restored = program
        .cwd
        .as_deref()
        .filter(|path| path.is_absolute())
        .and_then(|path| {
            let file = open_dir(path).ok()?;
            let id = identity(&file).ok()?;
            Some((path, Arc::new(file), id))
        });
    let (root, directory, id) = restored.unwrap_or((root, directory, id));
    let executable = match program.executable {
        Some(path) => resolve(&path),
        None => shells().into_iter().next(),
    }
    .ok_or(Error::Program)?;
    if program.args.iter().any(|arg| arg.as_encoded_bytes().contains(&0)) {
        return Err(Error::Program);
    }
    let mut cmd = CommandBuilder::new(env::current_exe().map_err(|_| Error::Spawn)?);
    cmd.cwd(root);
    cmd.arg(CHILD);
    cmd.arg(root);
    cmd.arg(executable);
    cmd.args(program.args);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    for (key, value) in program.environment {
        if key.is_empty()
            || key.as_encoded_bytes().iter().any(|c| matches!(c, 0 | b'='))
            || value.as_encoded_bytes().contains(&0)
        {
            return Err(Error::Environment);
        }
        cmd.env(key, value);
    }
    cmd.env(IDENTITY, id);
    Ok(Launch {
        command: cmd,
        directory,
    })
}

fn verify(root: &Path, expected: &OsStr) -> io::Result<()> {
    for path in [Path::new("."), root] {
        if OsStr::new(&identity(&open_dir(path)?)?) != expected {
            return Err(io::ErrorKind::NotFound.into());
        }
    }
    Ok(())
}

/// Call at the very beginning of the desktop entry point, before creating a window.
/// portable-pty can fall back to HOME on invalid cwd. Verify in the child and
/// inherit its checked directory, without a second path lookup during exec.
pub fn run_pty_child() {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new(CHILD)) {
        return;
    }
    let (Some(root), Some(exe), Some(id)) = (args.next(), args.next(), env::var_os(IDENTITY)) else {
        process::exit(126);
    };
    if !io::stdin().is_terminal() || !Path::new(&exe).is_absolute() || verify(Path::new(&root), &id).is_err() {
        process::exit(126);
    }
    let mut cmd = Command::new(exe);
    cmd.args(args).env_remove(IDENTITY).env("PWD", root);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let _ = cmd.exec();
        process::exit(127);
    }
    #[cfg(windows)]
    process::exit(cmd.status().ok().and_then(|s| s.code()).unwrap_or(127));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepare(root: &Path, program: Program) -> Result<Launch, Error> {
        let dir = Arc::new(open_dir(root).map_err(|_| Error::Directory)?);
        super::prepare(root, dir, program)
    }

    #[test]
    fn replacing_a_project_after_preparation_invalidates_the_launch() {
        let parent = tempfile::tempdir().unwrap();
        let project = parent.path().join("project with spaces");
        std::fs::create_dir(&project).unwrap();
        let launch = prepare(&project, Program::new(env::current_exe().unwrap())).unwrap();
        let original = identity(&launch.directory).unwrap();
        std::fs::rename(&project, parent.path().join("moved")).unwrap();
        std::fs::create_dir(&project).unwrap();
        assert_ne!(original, identity(&open_dir(&project).unwrap()).unwrap());
        assert!(matches!(
            super::prepare(&project, launch.directory, Program::new(env::current_exe().unwrap())),
            Err(Error::Directory)
        ));
        assert!(verify(&project, OsStr::new(&original)).is_err());
    }

    #[test]
    fn both_the_effective_directory_and_the_project_path_must_still_match() {
        let cwd = env::current_dir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let original = identity(&open_dir(project.path()).unwrap()).unwrap();
        let effective = identity(&open_dir(&cwd).unwrap()).unwrap();
        verify(&cwd, OsStr::new(&effective)).unwrap();
        assert!(verify(project.path(), OsStr::new(&original)).is_err());
        assert!(verify(project.path(), OsStr::new(&effective)).is_err());
    }

    #[test]
    fn default_uses_the_first_distinct_executable_shell() {
        let root = tempfile::tempdir().unwrap();
        let choices = shells();
        let mut seen = std::collections::HashSet::new();
        for path in &choices {
            assert!(path.is_absolute() && executable(path));
            assert!(seen.insert(path.canonicalize().unwrap()));
        }
        let launch = prepare(root.path(), Program::default()).unwrap();
        assert_eq!(launch.command.get_argv()[3], choices[0].as_os_str());
    }

    #[test]
    fn refuses_missing_or_relative_program_and_invalid_directory() {
        let root = tempfile::tempdir().unwrap();
        for path in [root.path().join("missing"), PathBuf::from("./agent")] {
            assert!(matches!(prepare(root.path(), Program::new(path)), Err(Error::Program)));
        }
        assert!(matches!(
            prepare(&root.path().join("missing"), Program::default()),
            Err(Error::Directory)
        ));
        assert!(matches!(
            prepare(
                root.path(),
                Program::new(env::current_exe().unwrap()).env("BAD=KEY", "a")
            ),
            Err(Error::Environment)
        ));
    }
}
