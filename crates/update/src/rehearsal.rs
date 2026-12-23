//! A sealed local source for packaged tests. No network fallback or runtime key override.
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Error, Format, Result, transfer::Source};

pub(crate) struct Release {
    pub folder: PathBuf,
    pub version: String,
    pub key: [u8; 32],
    pub requests: AtomicUsize,
    filename: String,
}

impl Release {
    pub(crate) fn load(format: Format) -> Self {
        let folder = PathBuf::from(std::env::var_os("TEST_RELEASE_DIR").unwrap());
        let version = std::env::var("TEST_REPLACEMENT_VERSION").unwrap();
        let ext = match format {
            Format::Deb => "deb",
            Format::AppImage => "AppImage",
            _ => panic!("Expected a Linux package"),
        };
        let filename = format!(
            "{}-{version}-linux-{}.{ext}",
            app_brand::MACHINE_NAME,
            std::env::consts::ARCH
        );
        let public = fs::read(folder.join("public.der")).unwrap();
        assert_eq!(public.len(), 44);
        let key = public[12..].try_into().unwrap();
        assert!(!super::TRUSTED_KEYS.contains(&key));
        Self {
            folder,
            version,
            key,
            filename,
            requests: AtomicUsize::new(0),
        }
    }
}

impl Source for std::sync::Arc<Release> {
    fn get(&self, url: &str, limit: u64) -> Result<Box<dyn Read>> {
        let base = format!("https://github.com/{}/releases", app_brand::GITHUB_REPO);
        let name = if url == format!("{base}/latest/download/update-v2.json") {
            "update-v2.json"
        } else if url == format!("{base}/latest/download/update-v2.json.sig") {
            "update-v2.json.sig"
        } else {
            assert_eq!(url, format!("{base}/download/v{}/{}", self.version, self.filename));
            self.requests.fetch_add(1, Ordering::Relaxed);
            &self.filename
        };
        let file = File::open(self.folder.join(name)).map_err(|_| Error::Network)?;
        assert!(file.metadata().unwrap().len() <= limit);
        Ok(Box::new(file))
    }
}
