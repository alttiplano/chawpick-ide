use app_git::history::Commit;

#[derive(Default)]
pub(super) struct Lanes {
    waiting: Vec<Option<String>>,
    pub(super) width: usize,
}

#[derive(Debug, PartialEq)]
pub(super) struct Row {
    pub(super) node: usize,
    pub(super) incoming: bool,
    pub(super) through: Vec<usize>,
    pub(super) parents: Vec<usize>,
}

impl Lanes {
    fn find(&self, id: &str) -> Option<usize> {
        self.waiting.iter().position(|target| target.as_deref() == Some(id))
    }

    fn free(&self) -> usize {
        self.waiting
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.waiting.len())
    }

    pub(super) fn push(&mut self, commit: &Commit) -> Row {
        let incoming = self.find(&commit.id);
        let node = incoming.unwrap_or_else(|| self.free());
        if node == self.waiting.len() {
            self.waiting.push(None);
        }
        self.waiting[node] = None;
        let through = self
            .waiting
            .iter()
            .enumerate()
            .filter_map(|(i, id)| id.as_ref().map(|_| i))
            .collect();
        let mut parents = Vec::new();
        for (index, id) in commit.parents.iter().enumerate() {
            // Keep the first parent on the same rail unless another child already leads to it.
            let target = self.find(id).unwrap_or_else(|| {
                let slot = if index == 0 { node } else { self.free() };
                if slot == self.waiting.len() {
                    self.waiting.push(None);
                }
                self.waiting[slot] = Some(id.clone());
                slot
            });
            parents.push(target);
        }
        self.width = self.width.max(self.waiting.len());
        while self.waiting.last() == Some(&None) {
            self.waiting.pop();
        }
        Row {
            node,
            incoming: incoming.is_some(),
            through,
            parents,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_lanes_join_the_same_root_across_page_boundaries() {
        let commits = [
            ("merge", vec!["a", "b", "c"]),
            ("c", vec!["root"]),
            ("b", vec!["root"]),
            ("a", vec!["root"]),
            ("root", vec![]),
        ]
        .map(|(id, parents)| Commit {
            id: id.into(),
            parents: parents.into_iter().map(String::from).collect(),
            author: String::new(),
            date: String::new(),
            labels: vec![],
            subject: String::new(),
        });
        let layout = |size| {
            let mut lanes = Lanes::default();
            let mut rows = vec![];
            for page in commits.chunks(size) {
                rows.extend(page.iter().map(|c| lanes.push(c)));
            }
            assert!(lanes.waiting.is_empty());
            rows
        };
        let rows = layout(5);
        for size in 1..5 {
            assert_eq!(rows, layout(size));
        }
        assert_eq!(rows[0].parents, [0, 1, 2]);
        assert_eq!(rows[1].through, [0, 1]);
        assert_eq!(rows[2].parents, [2]);
        assert_eq!(rows[3].parents, [2]);
        assert_eq!(rows[4].node, 2);
        assert!(rows[4].parents.is_empty());
    }
}
