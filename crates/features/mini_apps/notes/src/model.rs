use crate::markdown::Parsed;

pub(crate) struct Note {
    pub id: String,
    pub body: String,
    pub revision: u64,
    pub placeholder: bool,
    pub failure: Option<app_i18n::Text>,
    pub parsed: Parsed,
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
            parsed: Parsed::new(&body),
            body,
            revision: 0,
            placeholder: false,
            failure: None,
        }
    }

    pub fn changed(&mut self) {
        self.placeholder = false;
        self.revision += 1;
        self.parsed = Parsed::new(&self.body);
    }

    pub fn title<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.body
            .lines()
            .next()
            .map(|s| s.trim().trim_start_matches('#').trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    }
}
