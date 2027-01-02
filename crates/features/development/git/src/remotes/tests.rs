use super::*;
struct Fake(&'static str, &'static str);
impl ReadGit for Fake {
    fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
        match args[0] {
            "remote" => Ok(self.0.as_bytes().to_vec()),
            "for-each-ref" => Ok(format!("refs/heads/topic\0abc\0{}\n", self.1).into_bytes()),
            _ => Err(Error::Failed),
        }
    }
}
#[test]
fn tracking_is_explicit_and_never_guesses_origin() {
    let data = crate::changes::tests::sample('.', '.');
    let target = Target {
        operation: Operation::Pull,
        source: Branch {
            name: "topic".into(),
            oid: "abc".into(),
            occupied: false,
        },
    };
    for (names, upstream, expected, dest) in [
        ("", "", "", "topic"),
        ("origin\nteam", "\0", "", "topic"),
        ("team", "\0", "team", "topic"),
        ("origin\nteam", "team\0refs/heads/other", "team", "other"),
    ] {
        let git = Fake(names, if upstream.is_empty() { "\0" } else { upstream });
        let choice = options(&git, &data, target.clone()).unwrap();
        assert_eq!((choice.remote.as_str(), choice.destination.as_str()), (expected, dest));
        assert_eq!(text(&git, Path::new("."), &["ls-remote"]), Err(Error::Failed));
    }
}
use std::cell::RefCell;

struct Log {
    calls: RefCell<Vec<Vec<String>>>,
    base: &'static str,
    offline: bool,
}
impl ReadGit for Log {
    fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
        self.calls
            .borrow_mut()
            .push(args.iter().map(|s| s.to_string()).collect());
        match args[0] {
            "ls-remote" if self.offline => Err(Error::Failed),
            "ls-remote" => Ok(format!("{}\t{}\n", "a".repeat(40), args[3]).into_bytes()),
            "fetch" | "merge" => Ok(vec![]),
            "merge-base" => Ok(self.base.as_bytes().to_vec()),
            _ => Err(Error::Failed),
        }
    }
}

fn sample() -> Snapshot {
    let mut data = crate::changes::tests::sample('.', '.');
    data.head = Some("abc".into());
    data.branch = Some("topic".into());
    data
}
fn choice() -> Options {
    let data = sample();
    options(
        &Fake("team", "\0"),
        &data,
        Target::active(&data, Operation::Pull).unwrap(),
    )
    .unwrap()
}
#[test]
fn pull_stops_on_failed_switch_conflict_divergence_and_offline() {
    for scenario in ["ok", "switch", "wrong", "conflict", "diverge", "offline"] {
        let log = Log {
            calls: Default::default(),
            base: if scenario == "diverge" { "other" } else { "abc" },
            offline: scenario == "offline",
        };
        let mut data = sample();
        if scenario == "switch" {
            data.branch = Some("old".into())
        }
        let result = pull(
            &log,
            &data,
            &choice(),
            |_| Err(Error::BranchOccupied),
            || {
                let mut now = sample();
                if scenario == "wrong" {
                    now.branch = Some("other".into())
                }
                if scenario == "conflict" {
                    now.operation_pending = true
                }
                Ok(now)
            },
        );
        let calls = log.calls.borrow();
        assert_eq!(result.is_ok(), scenario == "ok");
        assert_eq!(
            calls.iter().filter(|a| a[0] == "merge").count(),
            usize::from(scenario == "ok")
        );
        if matches!(scenario, "switch" | "wrong" | "conflict") {
            assert!(calls.is_empty())
        }
        if scenario == "ok" {
            assert_eq!(calls.last().unwrap()[1], "--ff-only")
        }
    }
}

#[derive(Default)]
struct Server {
    writes: RefCell<Vec<Vec<String>>>,
    reject: bool,
    existing: bool,
    ignore_tracking: bool,
}
impl ReadGit for Server {
    fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
        let output = match args[0] {
            "remote" if args.len() == 1 => "team\nother\n".into(),
            "remote" => format!("{}\n", args.last().unwrap()),
            "for-each-ref" if !self.ignore_tracking && self.writes.borrow().iter().any(|args| args[0] == "branch") => {
                "refs/heads/topic\0abc\0team\0refs/heads/topic\n".into()
            }
            "for-each-ref" => "refs/heads/topic\0abc\0\0\n".into(),
            "check-ref-format" => format!("{}\n", args[2]),
            "ls-remote" if !self.existing => String::new(),
            "ls-remote" => format!("{}\t{}\n", "a".repeat(40), args[3]),
            "merge-base" => "a".repeat(40),
            "rev-list" => "4\n".into(),
            "-c" | "branch" => {
                self.writes
                    .borrow_mut()
                    .push(args.iter().map(|s| s.to_string()).collect());
                if self.reject {
                    return Err(Error::Failed);
                }
                String::new()
            }
            _ => return Err(Error::Failed),
        };
        Ok(output.into_bytes())
    }
}
fn push() -> Options {
    let mut choice = choice();
    choice.target.operation = Operation::Push;
    choice
}
#[test]
fn publication_requires_fresh_confirmation_and_tracks_only_after_success() {
    for case in ["cancel", "head", "remote", "reject", "ok", "existing", "unverified"] {
        let server = Server {
            reject: case == "reject",
            existing: case == "existing",
            ignore_tracking: case == "unverified",
            ..Default::default()
        };
        let mut plan = prepare(&server, &sample(), push()).unwrap();
        assert_eq!(plan.outgoing(), 4);
        assert!(server.writes.borrow().is_empty());
        if case == "cancel" {
            continue;
        }
        if case == "remote" {
            plan.choice.remote = "other".into()
        }
        let result = confirm(&server, &sample(), plan, || {
            let mut data = sample();
            if case == "head" {
                data.head = Some("def".into())
            }
            Ok(data)
        });
        let writes = server.writes.borrow();
        if matches!(case, "remote" | "head") {
            assert!(result.is_err() && writes.is_empty());
            continue;
        }
        match case {
            "reject" => assert!(matches!(result, Ok(Reply::PushFailed(None)))),
            "unverified" => assert!(matches!(result, Err(Error::Tracking))),
            "existing" => assert!(matches!(result, Ok(Reply::Pushed))),
            _ => assert!(matches!(result, Ok(Reply::Published))),
        }
        assert_eq!(writes[0].last().unwrap(), "abc:refs/heads/topic");
        assert_eq!(writes[0][2], "push");
        let expected = if server.existing { "a".repeat(40) } else { String::new() };
        assert!(writes[0].contains(&format!("--force-with-lease=refs/heads/topic:{expected}")));
        assert!(!writes[0].iter().any(|a| a == "--force" || a.starts_with('+')));
        assert_eq!(writes.len(), if server.reject { 1 } else { 2 });
        if !server.reject {
            assert_eq!(writes[1][1], "--set-upstream-to=refs/remotes/team/topic")
        }
    }
}

struct Delete {
    server: Server,
    scenario: &'static str,
}
impl ReadGit for Delete {
    fn read(&self, root: &Path, args: &[&str]) -> Result<Vec<u8>> {
        match args {
            ["for-each-ref", "--format=%(symref)", ..] => Ok(Vec::new()),
            ["for-each-ref", "--sort=refname", ..] => Ok(b"refs/heads/topic\0abc\x000\n".to_vec()),
            ["ls-remote", "--symref", ..] => Ok(format!(
                "ref: refs/heads/{}\tHEAD\n{}\tHEAD\n",
                if self.scenario == "protected" { "topic" } else { "main" },
                "b".repeat(40)
            )
            .into_bytes()),
            ["merge-base", "--is-ancestor", ..] if self.scenario == "unmerged" => Err(Error::Failed),
            ["branch", "-d", ..] if self.scenario == "partial" => Err(Error::Failed),
            _ => self.server.read(root, args),
        }
    }
}
fn active() -> Snapshot {
    let mut data = sample();
    data.branch = Some("main".into());
    data
}
#[test]
fn deletion_guards_and_partial_results() {
    for case in [
        "active",
        "busy",
        "protected",
        "unmerged",
        "moved",
        "reject",
        "partial",
        "local",
        "remote",
        "both",
    ] {
        let server = Delete {
            server: Server {
                existing: true,
                reject: case == "reject",
                ..Default::default()
            },
            scenario: case,
        };
        let mut options = choice();
        options.active = active().branch;
        options.target.source.occupied = case == "busy";
        options.target.operation = Operation::Delete(match case {
            "local" => Scope::Local,
            "remote" => Scope::Remote,
            _ => Scope::Both,
        });
        let mut data = active();
        if case == "active" {
            data.branch = sample().branch
        }
        let result = prepare(&server, &data, options);
        if matches!(case, "active" | "busy" | "protected" | "unmerged") {
            assert!(result.is_err());
            assert!(server.server.writes.borrow().is_empty());
            continue;
        }
        let mut plan = result.unwrap();
        if case == "moved" {
            plan.previous = Some("c".repeat(40))
        }
        let result = confirm(&server, &data, plan, || Ok(active()));
        let writes = server.server.writes.borrow();
        assert_eq!(result.is_ok(), matches!(case, "local" | "remote" | "both"));
        assert_eq!(matches!(result, Err(Error::PartialDelete)), case == "partial");
        assert_eq!(
            writes.len(),
            match case {
                "moved" => 0,
                "both" => 2,
                _ => 1,
            }
        );
        for args in writes.iter() {
            if args[0] == "branch" {
                assert_eq!(args, &["branch", "-d", "--", "topic"])
            } else {
                assert!(args.contains(&format!("--force-with-lease=refs/heads/topic:{}", "a".repeat(40))));
                assert_eq!(args.last().unwrap(), ":refs/heads/topic")
            }
        }
    }
}
#[test]
fn two_cached_candidates_exclude_symbolic_heads_and_never_contact_server() {
    struct Refs;
    impl ReadGit for Refs {
        fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
            assert_eq!(args[0], "for-each-ref");
            Ok(b"refs/remotes/team/HEAD\0aaa\0refs/remotes/team/main\nrefs/remotes/team/a/b\0abc\0\nrefs/remotes/fork/a/b\0def\0\n".to_vec())
        }
    }
    let rows = cached(&Refs, Path::new(".")).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.name == "a/b"));
    assert_ne!(rows[0].reference, rows[1].reference);
}

#[test]
fn manual_fetch_is_scoped_to_the_reviewed_tracking_ref() {
    struct Fetch(RefCell<Vec<Vec<String>>>);
    impl ReadGit for Fetch {
        fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
            if args[0] == "for-each-ref" {
                return Ok(b"refs/heads/topic\0abc\x001\0refs/remotes/team/base\0team\0refs/heads/base\0ahead 2, behind 3\nrefs/heads/other\0def\x000\0refs/remotes/team/other\0team\0refs/heads/other\0gone\nrefs/heads/local\0abc\x000\0\0\0\0\n".to_vec());
            }
            self.0.borrow_mut().push(args.iter().map(|s| s.to_string()).collect());
            Ok(vec![])
        }
    }
    let git = Fetch(Default::default());
    let data = sample();
    let list = crate::branches::listing(&git, &data.repository.root, "refs/heads/").unwrap();
    assert_eq!(list.upstreams["other"].counts, None);
    assert!(!list.upstreams.contains_key("local"));
    let mut upstream = list.upstreams["topic"].clone();
    assert_eq!(upstream.counts, Some((2, 3)));
    assert!(matches!(
        fetch(&git, &data, &list.rows[0], &upstream),
        Ok(Reply::Fetched)
    ));
    upstream.remote = "other".into();
    assert!(matches!(
        fetch(&git, &data, &list.rows[0], &upstream),
        Err(Error::Changed)
    ));
    let log = git.0.borrow();
    assert_eq!(log.len(), 1);
    assert_eq!(
        log[0],
        [
            "fetch",
            "--no-prune",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--refmap=",
            "team",
            "refs/heads/base:refs/remotes/team/base"
        ]
    );
}

#[test]
fn publication_stops_when_repository_upstream_or_tip_changes() {
    let server = Server::default();
    let mut other = sample();
    other.repository.root = "other".into();
    assert_eq!(verify(&server, &other, &push()), Err(Error::Changed));
    let changed = Fake("team", "team\0refs/heads/topic");
    assert_eq!(verify(&changed, &sample(), &push()), Err(Error::Destination));
    let plan = prepare(&server, &sample(), push()).unwrap();
    let moved = Server {
        existing: true,
        ..Default::default()
    };
    assert!(matches!(
        confirm(&moved, &sample(), plan, || Ok(sample())),
        Err(Error::Destination)
    ));
    assert!(moved.writes.borrow().is_empty());
}

struct Publication {
    server: Server,
    scenario: &'static str,
}

impl ReadGit for Publication {
    fn read(&self, root: &Path, args: &[&str]) -> Result<Vec<u8>> {
        let sent = self.server.writes.borrow().iter().any(|args| args[0] == "-c");
        match args[0] {
            "remote" if args.len() == 1 && self.scenario == "missing" => Ok(Vec::new()),
            "remote" if args.len() == 1 && self.scenario == "single" => Ok(b"team\n".to_vec()),
            "for-each-ref" => {
                let configured = self.server.writes.borrow().iter().any(|args| args[0] == "branch");
                let upstream = if configured
                    || matches!(
                        self.scenario,
                        "tracked" | "ahead" | "empty-upstream" | "blocked-history" | "denied" | "interrupted"
                    ) {
                    "team\0refs/heads/topic"
                } else {
                    "\0"
                };
                Ok(format!("refs/heads/topic\0{}\0{upstream}\n", "b".repeat(40)).into_bytes())
            }
            "ls-remote" if matches!(self.scenario, "auth" | "denied") => Err(Error::Failed),
            "ls-remote" if sent || self.scenario == "tracked" => {
                Ok(format!("{}\t{}\n", "b".repeat(40), args[3]).into_bytes())
            }
            "merge-base" if matches!(self.scenario, "diverged" | "blocked-history") => Err(Error::Failed),
            "merge-base" if sent || self.scenario == "tracked" => Ok("b".repeat(40).into_bytes()),
            "rev-list" if sent || self.scenario == "tracked" => Ok(b"0\n".to_vec()),
            "-c" if matches!(self.scenario, "timeout" | "interrupted") => {
                self.server.read(root, args)?;
                Err(Error::TimedOut)
            }
            _ => self.server.read(root, args),
        }
    }
}

#[test]
fn interrupted_push_is_reviewed_again_without_resending_the_commit() {
    let mut data = sample();
    data.head = Some("b".repeat(40));
    for scenario in ["auth", "diverged", "timeout", "tracked"] {
        let git = Publication {
            server: Server {
                existing: true,
                ..Default::default()
            },
            scenario,
        };
        let review = || {
            let target = Target::active(&data, Operation::Push).unwrap();
            let mut choice = options(&git, &data, target)?;
            if !choice.tracked {
                assert!(choice.remote.is_empty());
                choice.remote = "team".into();
            }
            prepare(&git, &data, choice)
        };
        let reread = || {
            let mut current = sample();
            current.head.clone_from(&data.head);
            Ok(current)
        };
        match scenario {
            "auth" => assert!(matches!(review(), Err(Error::Failed))),
            "diverged" => assert!(matches!(review(), Err(Error::Diverged))),
            "timeout" => {
                assert!(matches!(
                    confirm(&git, &data, review().unwrap(), reread),
                    Ok(Reply::PushUnknown)
                ));
                let plan = review().unwrap();
                assert!(plan.already_published() && !plan.choice().tracked);
                assert_eq!(plan.outgoing(), 0);
                assert!(matches!(confirm(&git, &data, plan, reread), Ok(Reply::Tracked)));
                let writes = git.server.writes.borrow();
                assert_eq!(writes.len(), 2);
                assert_eq!(writes[0][2], "push");
                assert_eq!(writes[1][0], "branch");
                continue;
            }
            _ => {
                let plan = review().unwrap();
                assert!(plan.already_published() && plan.choice().tracked);
            }
        }
        assert!(git.server.writes.borrow().is_empty());
    }
}

#[test]
fn direct_push_uses_the_active_upstream_or_only_remote_and_never_guesses_between_remotes() {
    for scenario in [
        "ahead",
        "empty-upstream",
        "single",
        "multiple",
        "missing",
        "tracked",
        "blocked-history",
        "denied",
        "interrupted",
        "changed",
    ] {
        let git = Publication {
            server: Server {
                existing: !matches!(scenario, "single" | "empty-upstream"),
                ..Default::default()
            },
            scenario,
        };
        let snapshot = || {
            let mut data = sample();
            data.head = Some("b".repeat(40));
            if !matches!(scenario, "single" | "missing" | "multiple") {
                data.upstream = Some("team/topic".into());
            }
            data
        };
        let result = push_active(&git, &snapshot(), None, || Ok(snapshot()));
        let writes = git.server.writes.borrow();
        match scenario {
            "ahead" | "single" | "empty-upstream" => {
                assert!(matches!(
                    (scenario, result),
                    ("single" | "empty-upstream", Ok(Reply::Published)) | ("ahead", Ok(Reply::Pushed))
                ));
                assert_eq!(writes.len(), if scenario == "single" { 2 } else { 1 });
                if scenario == "empty-upstream" {
                    assert!(
                        writes[0]
                            .iter()
                            .any(|arg| arg == "--force-with-lease=refs/heads/topic:")
                    );
                }
                assert_eq!(writes[0][2], "push");
                assert_eq!(writes[0][writes[0].len() - 2], "team");
                assert_eq!(
                    writes[0].last().unwrap(),
                    &format!("{}:refs/heads/topic", "b".repeat(40))
                );
                continue;
            }
            "interrupted" => {
                assert!(matches!(result, Ok(Reply::PushUnknown)));
                assert_eq!(writes.len(), 1);
                continue;
            }
            "multiple" => assert!(matches!(result, Ok(Reply::Options(_)))),
            "missing" => assert!(matches!(result, Ok(Reply::NeedsOrigin(_, branch)) if branch.name == "topic")),
            "tracked" => assert!(matches!(result, Ok(Reply::UpToDate))),
            "blocked-history" => assert!(matches!(result, Err(Error::Diverged))),
            "denied" => assert!(matches!(result, Err(Error::Failed))),
            _ => assert!(matches!(result, Err(Error::Destination))),
        }
        assert!(writes.is_empty());
    }
}

#[derive(Default)]
struct FirstPush {
    saved: std::cell::Cell<bool>,
    offline: std::cell::Cell<bool>,
    rewritten: bool,
    server: Server,
}

const REPOSITORY_URL: &str = "https://code.example/group/project.git";

impl ReadGit for FirstPush {
    fn read(&self, root: &Path, args: &[&str]) -> Result<Vec<u8>> {
        let saved = self.saved.get();
        match args {
            ["remote"] => Ok(if saved { b"origin\n".to_vec() } else { vec![] }),
            ["remote", "add", "--", "origin", REPOSITORY_URL] => {
                assert!(!self.saved.replace(true));
                Ok(vec![])
            }
            ["config", "--local", "--null", "--get-all", "remote.origin.url"] => {
                Ok(format!("{REPOSITORY_URL}\0").into_bytes())
            }
            ["remote", "get-url", .., "origin"] if saved => {
                let url = if self.rewritten {
                    "https://other.example/project"
                } else {
                    REPOSITORY_URL
                };
                Ok(format!("{url}\n").into_bytes())
            }
            ["for-each-ref", ..] if self.server.writes.borrow().iter().any(|args| args[0] == "branch") => {
                Ok(b"refs/heads/topic\0abc\0origin\0refs/heads/topic\n".to_vec())
            }
            ["ls-remote", ..] => {
                assert!(saved && !self.rewritten);
                if self.offline.get() {
                    Err(Error::Failed)
                } else {
                    Ok(vec![])
                }
            }
            _ => self.server.read(root, args),
        }
    }
}

fn publication_request(git: &FirstPush) -> (Branch, Addition) {
    let Ok(Reply::NeedsOrigin(repo, branch)) = push_active(git, &sample(), None, || unreachable!()) else {
        panic!("expected an offline request for a repository URL")
    };
    assert!(!git.saved.get() && git.server.writes.borrow().is_empty());
    (branch, Addition::new(&repo, "origin", REPOSITORY_URL).unwrap())
}

#[test]
fn first_publication_adds_origin_pushes_the_selected_commit_and_tracks_once() {
    for offline in [false, true] {
        let git = FirstPush::default();
        git.offline.set(offline);
        let request = publication_request(&git);
        let mut result = push_active(&git, &sample(), Some(request), || Ok(sample()));
        assert!(git.saved.get());
        if offline {
            assert!(matches!(result, Err(Error::Failed)));
            assert!(git.server.writes.borrow().is_empty());
            git.offline.set(false);
            result = push_active(&git, &sample(), None, || Ok(sample()));
        }
        assert!(matches!(result, Ok(Reply::Published)));
        let writes = git.server.writes.borrow();
        assert_eq!(writes.len(), 2);
        assert_eq!(
            &writes[0][writes[0].len() - 3..],
            ["--force-with-lease=refs/heads/topic:", "origin", "abc:refs/heads/topic"]
        );
        assert_eq!(
            writes[1],
            ["branch", "--set-upstream-to=refs/remotes/origin/topic", "--", "topic"]
        );
    }
}

#[test]
fn publication_rejects_a_stale_dialog_or_changed_destination() {
    for case in ["branch", "commit", "repository", "remote", "rewrite", "conflict"] {
        let git = FirstPush {
            rewritten: case == "rewrite",
            ..Default::default()
        };
        let (mut source, addition) = publication_request(&git);
        let mut data = sample();
        match case {
            "branch" => source.name = "other".into(),
            "commit" => source.oid = "def".into(),
            "repository" => data.repository.root = "elsewhere".into(),
            "remote" => git.saved.set(true),
            "conflict" => data.changes[0].conflict = true,
            _ => {}
        }
        let result = push_active(&git, &data, Some((source, addition)), || unreachable!());
        assert!(matches!(result, Err(Error::Changed | Error::Destination)), "{case}");
        assert_eq!(git.saved.get(), matches!(case, "remote" | "rewrite"));
        assert!(git.server.writes.borrow().is_empty());
    }
}

struct Recovery<'a> {
    config: Git<'a>,
    server: Server,
    reason: Option<Failure>,
    queries: std::cell::Cell<usize>,
}

impl ReadGit for Recovery<'_> {
    fn read(&self, root: &Path, args: &[&str]) -> Result<Vec<u8>> {
        match args {
            // Only local configuration commands run against the temporary repository.
            ["remote" | "config", ..] => self.config.read(root, args),
            ["for-each-ref", ..] => Ok(b"refs/heads/topic\0abc\0team\0refs/heads/target\n".to_vec()),
            ["ls-remote", ..] => {
                self.queries.set(self.queries.get() + 1);
                self.server.read(root, args)
            }
            ["-c", ..] if self.reason.is_some() => {
                self.server.read(root, args)?;
                Err(Error::Remote(self.reason.unwrap()))
            }
            _ => self.server.read(root, args),
        }
    }
}

#[test]
fn recover_a_tracked_branch_without_recreating_the_commit() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let admin = root.join(".git");
    fs::create_dir_all(admin.join("refs")).unwrap();
    fs::create_dir_all(admin.join("objects")).unwrap();
    fs::write(admin.join("HEAD"), "ref: refs/heads/topic\n").unwrap();
    let mut data = sample();
    data.repository = crate::Repository {
        root: root.into(),
        git_dir: admin.clone(),
        common_dir: admin.clone(),
    };
    data.upstream = Some("team/target".into());
    let config = Git::new(root, &|| false);
    if matches!(config, Err(Error::MissingGit)) {
        return;
    }
    let mut git = Recovery {
        config: config.unwrap(),
        server: Server::default(),
        reason: None,
        queries: Default::default(),
    };
    let wrong = "https://code.example/org/wrong.git";
    let write_url = |url: &str| fs::write(admin.join("config"), format!("[remote \"team\"]\nurl = {url}\n")).unwrap();
    for case in [
        "correct",
        "retry",
        "stale",
        "multiple",
        "changed_head",
        "rejected",
        "hidden",
    ] {
        git.queries.set(0);
        git.server.writes.borrow_mut().clear();
        git.reason = (case == "rejected").then_some(Failure::Permission);
        write_url(if case == "hidden" {
            "https://user@code.example/org/repo.git"
        } else {
            wrong
        });
        let Reply::Destination(destination) = destination::inspect(&git, &data).unwrap() else {
            panic!("expected the active destination")
        };
        assert_eq!(destination.url(), (case != "hidden").then_some(wrong));
        assert_eq!(destination.choice().destination, "target");
        assert_eq!(git.queries.get(), 0);
        let plan = Addition::new(&data.repository, "team", REPOSITORY_URL);
        match case {
            "stale" => write_url("https://code.example/org/other.git"),
            "multiple" => write_url(&format!("{wrong}\npushurl = {wrong}")),
            "changed_head" => data.head = Some("other".into()),
            _ => {}
        }
        let replace = !matches!(case, "retry" | "rejected");
        let result = destination.retry(&git, &data, if replace { plan } else { None }, || Ok(sample_in(&data)));
        data.head = Some("abc".into());
        let writes = git.server.writes.borrow();
        if matches!(case, "stale" | "multiple" | "changed_head") {
            assert!(matches!(result, Err(Error::Destination | Error::Changed)), "{case}");
            assert!(writes.is_empty());
            assert_eq!(git.queries.get(), 0);
            assert!(
                !fs::read_to_string(admin.join("config"))
                    .unwrap()
                    .contains(REPOSITORY_URL)
            );
            continue;
        }
        if case == "rejected" {
            assert!(matches!(result, Ok(Reply::PushFailed(Some(Failure::Permission)))));
        } else {
            assert!(matches!(result, Ok(Reply::Published)), "{case}");
        }
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].last().unwrap(), "abc:refs/heads/target");
        assert_eq!(
            endpoint_url(&git, root, "team").unwrap(),
            if replace { REPOSITORY_URL } else { wrong }.as_bytes()
        );
    }
}

fn sample_in(data: &Snapshot) -> Snapshot {
    let mut current = sample();
    current.repository = data.repository.clone();
    current.upstream.clone_from(&data.upstream);
    current
}

struct Challenge<'a> {
    git: &'a Publication,
    url: &'a str,
    fail: &'a str,
}

impl ReadGit for Challenge<'_> {
    fn read(&self, root: &Path, args: &[&str]) -> Result<Vec<u8>> {
        match args {
            ["remote", "get-url", ..] => Ok(format!("{}\n", self.url).into_bytes()),
            ["ls-remote", ..] if self.fail == "read" => Err(Error::Remote(Failure::Authentication)),
            ["-c", _, "push", ..] if self.fail == "send" => Err(Error::Remote(Failure::Authentication)),
            ["-c", _, "push", ..] if self.fail == "unknown" => Err(Error::TimedOut),
            ["ls-remote", ..] if self.fail == "permission" => Err(Error::Remote(Failure::Permission)),
            ["ls-remote", ..] if self.fail == "moved" => Ok(format!("{}\t{}\n", "a".repeat(40), args[3]).into_bytes()),
            _ => self.git.read(root, args),
        }
    }
}

#[test]
fn github_resumes_only_the_exact_failed_push_once() {
    let snapshot = || {
        let mut data = sample();
        data.head = Some("b".repeat(40));
        data
    };
    for case in [
        "read",
        "send",
        "unknown",
        "permission",
        "head",
        "upstream",
        "url",
        "moved",
        "repeat",
        "ssh",
        "other",
    ] {
        let server = Publication {
            server: Server::default(),
            scenario: "single",
        };
        let url = match case {
            "ssh" => "git@github.com:team/project.git",
            "other" => "https://example.com/team/project.git",
            _ => "https://github.com/team/project.git",
        };
        let fail = match case {
            "send" | "moved" => "send",
            "unknown" | "permission" => case,
            _ => "read",
        };
        let git = Challenge {
            git: &server,
            url,
            fail,
        };
        let result = push_active(&git, &snapshot(), None, || Ok(snapshot()));
        match case {
            "unknown" => assert!(matches!(result, Ok(Reply::PushUnknown))),
            "permission" => assert!(matches!(result, Err(Error::Remote(Failure::Permission)))),
            "ssh" | "other" => assert!(matches!(result, Err(Error::Remote(Failure::Authentication)))),
            _ => {
                let Ok(Reply::Authorize(plan)) = result else {
                    panic!("missing plan for {case}")
                };
                assert_eq!(plan.destination(), "topic → team/topic");
                let mut data = snapshot();
                let mut retry = Challenge { fail: "", ..git };
                match case {
                    "head" => data.head = Some("c".repeat(40)),
                    "url" => retry.url = "https://github.com/team/elsewhere.git",
                    "upstream" => data.upstream = Some("elsewhere/topic".into()),
                    "moved" => retry.fail = "moved",
                    "repeat" => retry.fail = "read",
                    _ => (),
                }
                let result = plan.retry(&retry, &data, || Ok(snapshot()));
                if matches!(case, "read" | "send") {
                    assert!(matches!(result, Ok(Reply::Published)));
                    assert_eq!(server.server.writes.borrow().len(), 2);
                    continue;
                }
                assert!(result.is_err());
            }
        }
        assert!(server.server.writes.borrow().is_empty());
    }
}
