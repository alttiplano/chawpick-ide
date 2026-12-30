use super::Snapshot;

impl Snapshot {
    /// Non-overlapping character positions across rope chunks, excluding the BOM.
    pub fn find_literal(&self, query: &str, cancelled: impl Fn() -> bool) -> Option<Vec<usize>> {
        let needle: Vec<_> = query.chars().collect();
        let mut hits = Vec::new();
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
    assert_eq!(
        snap.find_literal(&("中".repeat(1200) + "🍓"), || false),
        Some(vec![800])
    );
    assert_eq!(snap.find_literal("🍓", || false), Some(vec![2000, 2002]));
    assert_eq!(snap.find_literal(".*", || false), Some(vec![]));
    assert!(snap.find_literal("a", || true).is_none());
}
