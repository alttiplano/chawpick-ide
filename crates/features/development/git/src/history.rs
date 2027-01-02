use crate::{Error, ReadGit, Result, Snapshot, process::Git};
use std::collections::{HashMap, HashSet};

const PAGE: usize = 128;

#[derive(Debug)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub labels: Vec<String>,
}

#[derive(Default)]
pub struct Cursor {
    refs: Option<Vec<u8>>,
    offset: usize,
    seen: HashSet<String>,
}

pub struct Page {
    pub commits: Vec<Commit>,
    pub more: bool,
    pub restart: bool,
}

fn references(git: &impl ReadGit, data: &Snapshot) -> Result<Vec<u8>> {
    git.read(
        &data.repository.root,
        &[
            "for-each-ref",
            "--sort=refname",
            "--format=%(objectname)%00%(*objectname)%00%(refname)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )
}

impl Cursor {
    /// Verify the previous page on status changes, or advance by one page on demand.
    pub fn read(&mut self, data: &Snapshot, verify_only: bool, cancel: &dyn Fn() -> bool) -> Result<Option<Page>> {
        let git = Git::new(&data.repository.root, cancel)?;
        self.load(&git, data, verify_only)
    }

    fn load(&mut self, git: &impl ReadGit, data: &Snapshot, verify_only: bool) -> Result<Option<Page>> {
        // A concurrent fetch may move a tip mid-page. Retry once, never spin on a busy repository.
        match self.read_once(git, data, verify_only) {
            Err(Error::Changed) => self.read_once(git, data, verify_only),
            result => result,
        }
    }

    fn read_once(&mut self, git: &impl ReadGit, data: &Snapshot, verify_only: bool) -> Result<Option<Page>> {
        let refs = references(git, data)?;
        let restart = self.refs.as_ref() != Some(&refs);
        if verify_only && !restart {
            return Ok(None);
        }
        let skip = if restart { 0 } else { self.offset };
        let offset = format!("--skip={skip}");
        let count = format!("--max-count={}", PAGE + 1);
        let mut args = vec![
            "log",
            "--topo-order",
            "--no-color",
            "--no-show-signature",
            "--no-patch",
            "--no-notes",
            "--encoding=UTF-8",
            "--format=%H%x00%P%x00%an%x00%ai%x00%s",
            "-z",
            &offset,
            &count,
            "--branches",
            "--remotes",
            "--tags",
        ];
        if let Some(head) = &data.head {
            check_id(head)?;
            args.push(head);
        }
        args.push("--");
        let bytes = git.read(&data.repository.root, &args)?;
        if references(git, data)? != refs {
            return Err(Error::Changed);
        }
        let mut commits = parse(&bytes, &refs, data.head.as_deref())?;
        if let (Some(head), Some(branch)) = (&data.head, &data.branch)
            && let Some(tip) = commits.iter_mut().find(|c| c.id == *head)
            && let Some(index) = tip.labels.iter().position(|name| name == branch)
        {
            tip.labels.swap(0, index);
        }
        let more = commits.len() > PAGE;
        commits.truncate(PAGE);
        if restart {
            self.seen.clear();
        }
        self.offset = skip + commits.len();
        self.refs = Some(refs);
        commits.retain(|c| self.seen.insert(c.id.clone()));
        Ok(Some(Page { commits, more, restart }))
    }
}

fn check_id(id: &str) -> Result<()> {
    if matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(Error::InvalidOutput)
    }
}

fn parse(bytes: &[u8], refs: &[u8], head: Option<&str>) -> Result<Vec<Commit>> {
    let mut labels: HashMap<&str, Vec<String>> = HashMap::new();
    if let Some(id) = head {
        labels.entry(id).or_default().push("HEAD".into());
    }
    let names = String::from_utf8_lossy(refs);
    for line in names.lines() {
        let mut parts = line.splitn(3, '\0');
        let id = parts.next().ok_or(Error::InvalidOutput)?;
        let peeled = parts.next().ok_or(Error::InvalidOutput)?;
        let name = parts.next().ok_or(Error::InvalidOutput)?;
        let label = name
            .strip_prefix("refs/heads/")
            .or_else(|| name.strip_prefix("refs/remotes/"))
            .unwrap_or_else(|| name.trim_start_matches("refs/"));
        labels
            .entry(if peeled.is_empty() { id } else { peeled })
            .or_default()
            .push(label.into());
    }
    if bytes.is_empty() {
        return Ok(vec![]);
    }
    let text = String::from_utf8_lossy(bytes.strip_suffix(&[0]).ok_or(Error::InvalidOutput)?);
    let mut fields = text.split('\0');
    let mut rows = vec![];
    while let Some(id) = fields.next() {
        check_id(id)?;
        let mut field = || fields.next().ok_or(Error::InvalidOutput);
        let mut parents = vec![];
        for parent in field()?.split_ascii_whitespace() {
            check_id(parent)?;
            parents.push(parent.into());
        }
        rows.push(Commit {
            id: id.into(),
            parents,
            author: field()?.into(),
            date: field()?.into(),
            subject: field()?.into(),
            labels: labels.remove(id).unwrap_or_default(),
        });
    }
    Ok(rows)
}

#[derive(Default, Debug, PartialEq)]
pub struct Stats {
    pub files: usize,
    pub added: u64,
    pub removed: u64,
}

/// Counts relative to the first parent. Binary files contribute only to the file count.
pub fn stats(data: &Snapshot, id: &str, cancel: &dyn Fn() -> bool) -> Result<Stats> {
    check_id(id)?;
    let git = Git::new(&data.repository.root, cancel)?;
    let bytes = git.read(
        &data.repository.root,
        &[
            "show",
            "--no-show-signature",
            "--no-notes",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--format=",
            "--numstat",
            "-z",
            "--first-parent",
            "-1",
            id,
            "--",
        ],
    )?;
    parse_stats(&bytes)
}

fn parse_stats(bytes: &[u8]) -> Result<Stats> {
    let mut stats = Stats::default();
    for record in bytes.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let mut fields = record.splitn(3, |b| *b == b'\t');
        for count in [&mut stats.added, &mut stats.removed] {
            let value = fields.next().ok_or(Error::InvalidOutput)?;
            if value != b"-" {
                let n = std::str::from_utf8(value)
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or(Error::InvalidOutput)?;
                *count = count.checked_add(n).ok_or(Error::InvalidOutput)?;
            }
        }
        fields.next().ok_or(Error::InvalidOutput)?;
        stats.files += 1;
    }
    Ok(stats)
}

#[cfg(test)]
mod tests;
