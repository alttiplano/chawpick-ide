use crate::markdown::Parsed;
use app_i18n::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalSave {
    Dirty,
    Writing,
    Saved,
    Temporary,
}

#[derive(Default)]
pub(crate) struct CloudSave {
    // Cached on edits and acknowledgements so drawing never hashes the document.
    pub matches_receipt: bool,
    pub receipt: Option<crate::cloud::Receipt>,
    pub issue: Option<Text>,
    pub confirmed_at: Option<std::time::Instant>,
    pub uploading: bool,
    pub failed: bool,
}

pub(crate) struct Note {
    pub cloud: CloudSave,
    pub save: LocalSave,
    pub id: String,
    // Undo history follows the open buffer when it becomes a conflict copy.
    pub buffer_id: u64,
    pub body: String,
    pub name: String,
    pub revision: u64,
    pub placeholder: bool,
    pub failure: Option<Text>,
    pub parsed: Parsed,
    pub cursor: Option<(usize, usize)>,
    pub scroll: f32,
    pub preview_scroll: f32,
}

impl Note {
    pub fn new(body: String) -> Self {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).expect("OS random source for note ID");
        Self::load(format!("{:032x}", u128::from_be_bytes(bytes)), body)
    }

    pub fn load(id: String, body: String) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            buffer_id: NEXT.fetch_add(1, Ordering::Relaxed),
            id,
            name: legacy_name(&body),
            parsed: Parsed::new(&body),
            body,
            revision: 0,
            save: LocalSave::Dirty,
            cloud: CloudSave::default(),
            cursor: None,
            scroll: 0.,
            preview_scroll: 0.,
            placeholder: false,
            failure: None,
        }
    }

    pub fn pending_upload(&self) -> bool {
        self.save != LocalSave::Temporary && (!self.cloud.matches_receipt || self.cloud.failed)
    }

    pub fn set_receipt(&mut self, receipt: crate::cloud::Receipt) {
        self.cloud.receipt = Some(receipt);
        self.refresh_cloud_match();
    }

    fn refresh_cloud_match(&mut self) {
        self.cloud.matches_receipt = self
            .cloud
            .receipt
            .as_ref()
            .is_some_and(|r| r.matches(&self.name, &self.body));
        // A failed receipt write leaves the server revision uncertain until retry.
        if self.cloud.matches_receipt && self.cloud.issue != Some(Text::NoteReceiptError) {
            self.cloud.issue = None;
            self.cloud.failed = false;
        }
    }

    pub fn toggle_task(&mut self, at: usize, done: bool) {
        self.body.replace_range(at + 1..at + 2, if done { " " } else { "x" });
        self.changed();
    }

    pub fn changed(&mut self) {
        self.update_parsed(Parsed::new(&self.body));
    }

    pub fn update_parsed(&mut self, parsed: Parsed) {
        self.placeholder = false;
        self.mark_edited();
        self.parsed = parsed;
    }

    pub fn mark_edited(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.refresh_cloud_match();
        if self.save != LocalSave::Temporary {
            self.save = LocalSave::Dirty;
        }
    }

    pub fn title<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.name.is_empty() { fallback } else { &self.name }
    }
}

// Older notes without a saved name derive one from the first nonempty line.
fn legacy_name(body: &str) -> String {
    body.lines()
        .find_map(|line| {
            let text = line.trim().trim_start_matches('#').trim();
            let text = ["- ", "* ", "+ "]
                .iter()
                .find_map(|p| text.strip_prefix(p))
                .unwrap_or(text);
            let text = ["[x]", "[X]", "[ ]"]
                .iter()
                .find_map(|p| text.strip_prefix(p))
                .unwrap_or(text)
                .trim();
            (!text.is_empty()).then(|| text.chars().take(80).collect())
        })
        .unwrap_or_default()
}

pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let a = a.trim();
    let b = b.trim();
    !a.is_empty() && a.to_lowercase() == b.to_lowercase()
}

pub(crate) fn has_duplicate_name(notes: &[Note], candidate: &str, ignore: Option<usize>) -> bool {
    notes
        .iter()
        .enumerate()
        .any(|(index, note)| !note.placeholder && ignore != Some(index) && same_name(&note.name, candidate))
}

pub(crate) fn unique_name(notes: &[Note], base: &str) -> String {
    const MAX_CHARS: usize = 100;
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let clean: String = trimmed.chars().take(MAX_CHARS).collect();
    if !has_duplicate_name(notes, &clean, None) {
        return clean;
    }
    for n in 2usize.. {
        let suffix = format!(" ({n})");
        let budget = MAX_CHARS.saturating_sub(suffix.chars().count());
        let prefix: String = clean.chars().take(budget).collect();
        let candidate = format!("{}{suffix}", prefix.trim_end());
        if !has_duplicate_name(notes, &candidate, None) {
            return candidate;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Note {
        let mut note = Note::new(String::new());
        note.name = name.to_owned();
        note
    }

    #[test]
    fn duplicate_detection_ignores_case_whitespace_placeholders_and_self() {
        let mut placeholder = Note::new(String::new());
        placeholder.placeholder = true;
        placeholder.name = "tukali".into();
        let notes = [placeholder, named("tukali"), named("Café")];
        assert!(has_duplicate_name(&notes, "  TUKALI ", None));
        assert!(has_duplicate_name(&notes, "café", None));
        assert!(!has_duplicate_name(&notes, "Tukali", Some(1)));
        assert!(has_duplicate_name(&notes, "café", Some(1)));
        assert!(!has_duplicate_name(&notes, "", None));
    }

    #[test]
    fn unique_name_appends_incrementing_suffix_within_char_limit() {
        let notes = [named("tukali"), named("Tukali (2)")];
        assert_eq!(unique_name(&notes, "tukali"), "tukali (3)");
        assert_eq!(unique_name(&notes, "sara"), "sara");

        let long = "á".repeat(100);
        let with_long = [named(&long)];
        let next = unique_name(&with_long, &long);
        assert_eq!(next.chars().count(), 100);
        assert!(next.ends_with(" (2)"));
    }
}
