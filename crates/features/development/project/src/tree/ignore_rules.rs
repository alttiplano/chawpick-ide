use ignore::gitignore::Gitignore;
use std::path::Path;

#[derive(Default)]
pub(crate) struct Rules {
    matchers: Vec<Gitignore>,
    excluded_parent: bool,
}

impl Rules {
    pub(crate) fn load(root: &Path, directory: &Path) -> Self {
        let mut rules = Self::default();
        let Ok(relative) = directory.strip_prefix(root) else {
            return rules;
        };
        let mut current = root.to_owned();
        rules.add(&current);
        for part in relative {
            current.push(part);
            // Git cannot re-include a child of an excluded directory.
            if rules.ignored(&current, true) {
                rules.excluded_parent = true;
                break;
            }
            rules.add(&current);
        }
        rules
    }

    fn add(&mut self, directory: &Path) {
        let path = directory.join(".gitignore");
        if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            let (matcher, _) = Gitignore::new(path);
            if !matcher.is_empty() {
                self.matchers.push(matcher);
            }
        }
    }

    pub(crate) fn ignored(&self, path: &Path, folder: bool) -> bool {
        self.excluded_parent
            || self
                .matchers
                .iter()
                .rev()
                .map(|matcher| matcher.matched(path, folder))
                .find(|result| !result.is_none())
                .is_some_and(|result| result.is_ignore())
    }
}
