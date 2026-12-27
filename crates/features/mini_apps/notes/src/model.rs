use crate::markdown::Parsed;

pub(crate) struct Note {
    pub id: String,
    pub body: String,
    pub name: String,
    pub revision: u64,
    pub placeholder: bool,
    pub failure: Option<app_i18n::Text>,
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
        Self {
            id,
            name: legacy_name(&body),
            parsed: Parsed::new(&body),
            body,
            revision: 0,
            cursor: None,
            scroll: 0.,
            preview_scroll: 0.,
            placeholder: false,
            failure: None,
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
        self.revision += 1;
        self.parsed = parsed;
    }

    pub fn title<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.name.is_empty() { fallback } else { &self.name }
    }
}

// Older notes and imports have no explicit name. Derive one only when opening them.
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
