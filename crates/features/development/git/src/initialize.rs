use crate::{Error, ReadGit, Result, process::Git};
use std::path::Path;

/// Read Git's configured preference without changing the user's configuration.
pub fn initial_branch(project: &Path, cancelled: &dyn Fn() -> bool) -> Result<String> {
    suggestion(&Git::new(project, cancelled)?, project)
}

fn suggestion(git: &impl ReadGit, project: &Path) -> Result<String> {
    let bytes = git.read(project, &["config", "--default", "main", "--get", "init.defaultBranch"])?;
    let name = std::str::from_utf8(&bytes).map_err(|_| Error::InvalidOutput)?;
    let name = name.strip_suffix('\n').ok_or(Error::InvalidOutput)?;
    if name.is_empty() || name.contains(char::is_control) {
        return Err(Error::InvalidBranch);
    }
    Ok(name.to_owned())
}

/// Blocking. Check the project identity again after discovery, immediately before the write.
pub fn initialize(
    project: &Path,
    branch: &str,
    current: &dyn Fn() -> bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let git = Git::new(project, cancelled)?;
    create(&git, project, branch, current, |args| {
        git.run(project, args, &[], None).map(drop)
    })
}

fn create(
    git: &impl ReadGit,
    project: &Path,
    branch: &str,
    current: &dyn Fn() -> bool,
    write: impl FnOnce(&[&str]) -> Result<()>,
) -> Result<()> {
    crate::branches::validate(git, project, branch)?;
    match crate::repository::locate(git, project) {
        Err(Error::NoRepository) => (),
        Ok(_) => return Err(Error::Changed),
        Err(error) => return Err(error),
    }
    if !current() {
        return Err(Error::Changed);
    }
    write(&["init", "--quiet", "--initial-branch", branch])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_requests_only_the_initial_branch_with_main_as_fallback() {
        struct Config;
        impl ReadGit for Config {
            fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
                assert_eq!(args, ["config", "--default", "main", "--get", "init.defaultBranch"]);
                Ok(b"trunk\n".to_vec())
            }
        }
        assert_eq!(suggestion(&Config, Path::new(".")).unwrap(), "trunk");
    }
}

#[cfg(test)]
mod writes {
    use super::*;
    struct Discovery(Option<Error>);
    impl ReadGit for Discovery {
        fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
            match args {
                ["check-ref-format", "--branch", "a..b"] => Err(Error::Failed),
                ["check-ref-format", "--branch", name] => Ok(format!("{name}\n").into_bytes()),
                ["rev-parse", "--path-format=absolute", _] => match self.0 {
                    Some(e) => Err(e),
                    None => Ok(format!("{}\n", std::env::temp_dir().display()).into_bytes()),
                },
                _ => panic!("unexpected read"),
            }
        }
    }

    #[test]
    fn only_one_init_after_name_discovery_and_directory_checks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new folder 中文");
        std::fs::create_dir(&path).unwrap();
        let absent = Discovery(Some(Error::NoRepository));
        for (result, expected) in [
            (None, Error::Changed),
            (Some(Error::Cancelled), Error::Cancelled),
            (Some(Error::Failed), Error::Failed),
            (Some(Error::TimedOut), Error::TimedOut),
        ] {
            assert_eq!(
                create(&Discovery(result), &path, "main", &|| true, |_| panic!()),
                Err(expected)
            );
        }
        for name in ["", "-x", "a..b"] {
            assert_eq!(
                create(&absent, &path, name, &|| true, |_| panic!()),
                Err(Error::InvalidBranch)
            );
        }
        assert_eq!(
            create(&absent, &path, "main", &|| false, |_| panic!()),
            Err(Error::Changed)
        );
        let mut calls = 0;
        create(&absent, &path, "feature/中文", &|| true, |args| {
            calls += 1;
            assert_eq!(args, ["init", "--quiet", "--initial-branch", "feature/中文"]);
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(
            create(&absent, &path, "main", &|| true, |_| Err(Error::Failed)),
            Err(Error::Failed)
        );
        assert_eq!(path.read_dir().unwrap().count(), 0);
    }
}
