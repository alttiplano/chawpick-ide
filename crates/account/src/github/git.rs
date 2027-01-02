use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{Error, storage};

/// A verified identity and destination, with no credential in the UI or job queue.
pub struct GitAccess {
    key: String,
    id: u64,
    url: String,
}

impl GitAccess {
    pub(super) fn new(key: String, id: u64, url: String) -> Self {
        Self { key, id, url }
    }

    /// Consume on the publication worker. Only the scoped network commands receive this header.
    pub fn run<T>(self, url: &str, publish: impl FnOnce(&dyn Fn(&mut Command)) -> T) -> Result<T, Error> {
        if url != self.url || !url.starts_with("https://github.com/") {
            return Err(Error::Configuration);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Expired)?
            .as_secs();
        let access = storage::access(&self.key, self.id, now)?;
        let header = format!(
            "Authorization: Basic {}",
            STANDARD.encode(format!("x-access-token:{access}"))
        );
        Ok(publish(&|cmd| {
            cmd.env("GIT_CONFIG_COUNT", "2")
                .env("GIT_CONFIG_KEY_0", format!("http.{url}.extraHeader"))
                .env("GIT_CONFIG_VALUE_0", "")
                .env("GIT_CONFIG_KEY_1", format!("http.{url}.extraHeader"))
                .env("GIT_CONFIG_VALUE_1", &header);
        }))
    }
}
