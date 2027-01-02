use crate::Error;
use ghostty_vt::paste;

/// A bounded clipboard payload. The UI must confirm multiline input before dispatch.
#[derive(Clone)]
pub struct Paste(String);

impl Paste {
    pub fn new(text: &str) -> Option<Self> {
        if text.is_empty()
            || text.len() > 16 * 1024
            || text.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
        {
            return None;
        }
        // A literal tab can trigger shell completion. Keep line boundaries for review.
        let text = text
            .replace("\r\n", "\n")
            .replace(['\r', '\u{2028}', '\u{2029}'], "\n")
            .replace('\t', " ");
        Some(Self(text))
    }

    pub fn multiline(&self) -> bool {
        self.0.contains('\n')
    }

    pub(super) fn encode(self, bracketed: bool) -> Result<Vec<u8>, Error> {
        if !bracketed {
            return Ok(self.0.replace('\n', " ").into_bytes());
        }
        let mut data = self.0.into_bytes();
        let mut buf = vec![0; data.len() + 12];
        let len = paste::encode(&mut data, true, &mut buf)?;
        buf.truncate(len);
        Ok(buf)
    }
}
