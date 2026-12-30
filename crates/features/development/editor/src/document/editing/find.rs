use super::Snapshot;

// A common one-character query must not allocate a machine word per character.
const PAGE: usize = 1024;
struct Page {
    start: usize,
    first: usize,
    bits: [u64; PAGE / 64],
}

#[derive(Default)]
pub struct Matches {
    pages: Vec<Page>,
    count: usize,
}

impl Matches {
    fn push(&mut self, position: usize) {
        let start = position / PAGE * PAGE;
        if self.pages.last().is_none_or(|p| p.start != start) {
            self.pages.push(Page {
                start,
                first: self.count,
                bits: [0; PAGE / 64],
            });
        }
        self.pages.last_mut().unwrap().bits[(position - start) / 64] |= 1 << (position % 64);
        self.count += 1;
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn position(&self, index: usize) -> Option<usize> {
        if index >= self.count {
            return None;
        }
        let page = &self.pages[self.pages.partition_point(|p| p.first <= index) - 1];
        let mut skip = index - page.first;
        for (i, mut bits) in page.bits.into_iter().enumerate() {
            let count = bits.count_ones() as usize;
            if skip < count {
                for _ in 0..skip {
                    bits &= bits - 1;
                }
                return Some(page.start + i * 64 + bits.trailing_zeros() as usize);
            }
            skip -= count;
        }
        None
    }

    pub fn count_before(&self, position: usize) -> usize {
        let index = self.pages.partition_point(|p| p.start + PAGE <= position);
        let Some(page) = self.pages.get(index) else {
            return self.count;
        };
        let offset = position.saturating_sub(page.start);
        let whole = page.bits[..offset / 64]
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum::<usize>();
        let mask = (1u64 << (offset % 64)) - 1;
        page.first + whole + (page.bits[offset / 64] & mask).count_ones() as usize
    }
}

impl Snapshot {
    /// Non-overlapping character positions across rope chunks, excluding the BOM.
    pub fn find_literal(&self, query: &str, cancelled: impl Fn() -> bool) -> Option<Matches> {
        let needle: Vec<_> = query.chars().collect();
        let mut hits = Matches::default();
        if needle.is_empty() {
            return Some(hits);
        }
        // KMP retains the matched prefix across chunks without flattening the buffer.
        let mut prefix = vec![0; needle.len()];
        let mut matched = 0;
        for i in 1..needle.len() {
            while matched > 0 && needle[matched] != needle[i] {
                matched = prefix[matched - 1]
            }
            if needle[matched] == needle[i] {
                matched += 1
            }
            prefix[i] = matched;
        }
        matched = 0;
        for (i, ch) in self.text.chars().enumerate() {
            if i % 1024 == 0 && cancelled() {
                return None;
            }
            while matched > 0 && needle[matched] != ch {
                matched = prefix[matched - 1]
            }
            if needle[matched] == ch {
                matched += 1
            }
            if matched == needle.len() {
                hits.push(i + 1 - matched);
                matched = 0;
            }
        }
        Some(hits)
    }
}

#[test]
fn searches_across_chunks_and_cancels() {
    let text = "中".repeat(2000) + "🍓中🍓";
    let d = crate::Document::new("a".into(), crate::Buffer::build([text], true, || false).unwrap());
    let snap = d.snapshot();
    assert!(snap.blocks().count() > 3);
    let positions = |q: &str| {
        let hits = snap.find_literal(q, || false).unwrap();
        (0..hits.len()).map(|i| hits.position(i).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(positions(&("中".repeat(1200) + "🍓")), vec![800]);
    assert_eq!(positions("🍓"), vec![2000, 2002]);
    assert!(positions(".*").is_empty());
    assert!(snap.find_literal("a", || true).is_none());
}

#[test]
fn dense_and_sparse_matches_preserve_rank_and_positions() {
    let mut matches = Matches::default();
    let values = (0..4096).chain([8200, 9000]).collect::<Vec<_>>();
    for &at in &values {
        matches.push(at);
    }
    assert_eq!(matches.pages.len(), 5);
    for (i, &at) in values.iter().enumerate() {
        assert_eq!(matches.position(i), Some(at));
        assert_eq!(matches.count_before(at), i);
    }
    assert_eq!(matches.count_before(8000), 4096);
    assert_eq!(matches.count_before(12000), values.len());
    assert_eq!(matches.position(values.len()), None);
}
