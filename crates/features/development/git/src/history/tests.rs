use super::*;
use crate::Repository;
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    refs: Vec<u8>,
    pages: RefCell<Vec<Vec<u8>>>,
}
impl ReadGit for Fake {
    fn read(&self, _: &std::path::Path, args: &[&str]) -> Result<Vec<u8>> {
        match args[0] {
            "for-each-ref" => Ok(self.refs.clone()),
            "log" => {
                assert!(args.contains(&"--topo-order"));
                assert!(args.contains(&"--max-count=129"));
                if self.pages.borrow().len() == 1 && !self.refs.is_empty() {
                    assert!(args.contains(&"--skip=128"));
                }
                Ok(self.pages.borrow_mut().remove(0))
            }
            _ => panic!(),
        }
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        repository: Repository {
            root: "repo".into(),
            git_dir: "repo/.git".into(),
            common_dir: "repo/.git".into(),
        },
        head: None,
        branch: None,
        upstream: None,
        ahead_behind: None,
        changes: vec![],
        operation_pending: false,
    }
}

fn row(n: usize, parents: &[usize]) -> String {
    let ids = parents
        .iter()
        .map(|p| format!("{p:040x}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!("{n:040x}\0{ids}\0Test\x002026-05-01 00:00:00 +0000\0✨ 变更\0")
}

#[test]
fn pagination_deduplicates_and_restarts_on_moved_refs() {
    let mut fake = Fake::default();
    let data = snapshot();
    let mut cursor = Cursor::default();
    fake.pages.borrow_mut().push(vec![]);
    assert!(cursor.load(&fake, &data, false).unwrap().unwrap().commits.is_empty());
    fake.refs = format!(
        "{:040x}\0\0refs/heads/main\n{:040x}\0\0refs/remotes/origin/main\n",
        129, 129
    )
    .into_bytes();
    let first = (1..=129).rev().map(|n| row(n, &[n - 1])).collect::<String>();
    fake.pages
        .borrow_mut()
        .extend([first.into_bytes(), (row(2, &[1]) + &row(1, &[])).into_bytes()]);
    let page = cursor.load(&fake, &data, true).unwrap().unwrap();
    assert!(page.restart && page.more);
    assert_eq!(page.commits.len(), PAGE);
    assert_eq!(page.commits[0].labels, ["main", "origin/main"]);
    assert!(cursor.load(&fake, &data, true).unwrap().is_none());
    let next = cursor.load(&fake, &data, false).unwrap().unwrap();
    assert!(!next.restart && !next.more);
    assert_eq!(next.commits.len(), 1);
    assert!(next.commits[0].parents.is_empty());
}

#[test]
fn merge_and_shallow_boundary_preserve_only_reported_parents() {
    let bytes = row(9, &[8, 7, 6]) + &row(8, &[]);
    let rows = parse(bytes.as_bytes(), &[], None).unwrap();
    assert_eq!(rows[0].parents.len(), 3);
    assert_eq!(rows[0].subject, "✨ 变更");
    assert!(rows[1].parents.is_empty());
    assert!(parse(b"partial", &[], None).is_err());
}

#[test]
#[ignore = "requires a synthetic repository with at least two pages"]
fn measure_history_pages() {
    let path = std::path::PathBuf::from(std::env::var_os("CHAWPICK_TEST_HISTORY").unwrap());
    let data = crate::inspect(&path, &|| false, |_| {}).unwrap();
    let mut cursor = Cursor::default();
    let mut ids = HashSet::new();
    for index in 0..2 {
        let start = std::time::Instant::now();
        let page = cursor.read(&data, false, &|| false).unwrap().unwrap();
        eprintln!("page {index} {:?}", start.elapsed());
        assert_eq!(page.commits.len(), PAGE);
        assert!(page.commits.into_iter().all(|c| ids.insert(c.id)));
    }
}

#[test]
fn stats_count_binary_and_non_utf8_paths_without_displaying_them() {
    assert_eq!(
        parse_stats(b"3\t7\tfile\n\t\xff\0-\t-\timage\0").unwrap(),
        Stats {
            files: 2,
            added: 3,
            removed: 7
        }
    );
    assert!(parse_stats(b"1\tbad\tfile\0").is_err());
}

#[test]
fn moving_tip_during_read_discards_the_first_result() {
    struct Moving(std::cell::Cell<usize>);
    impl ReadGit for Moving {
        fn read(&self, _: &std::path::Path, args: &[&str]) -> Result<Vec<u8>> {
            let n = self.0.get();
            self.0.set(n + 1);
            Ok(match n {
                0 => vec![],
                1 => row(1, &[]).into_bytes(),
                2 | 3 | 5 => format!("{:040x}\0\0refs/heads/dev\n{:040x}\0\0refs/heads/main\n", 2, 2).into_bytes(),
                4 => {
                    assert!(args.contains(&"--skip=0"));
                    row(2, &[]).into_bytes()
                }
                _ => panic!(),
            })
        }
    }
    let mut data = snapshot();
    data.branch = Some("main".into());
    data.head = Some(format!("{:040x}", 2));
    let mut cursor = Cursor::default();
    let page = cursor
        .load(&Moving(std::cell::Cell::new(0)), &data, false)
        .unwrap()
        .unwrap();
    assert_eq!(page.commits.len(), 1);
    assert_eq!(page.commits[0].labels[0], "main");
    assert_eq!(cursor.seen.len(), 1);
}
