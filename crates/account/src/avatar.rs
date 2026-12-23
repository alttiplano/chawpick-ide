mod cache;

use std::io::Cursor;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};

use crate::{Notify, api::User};
use cache::Cache;

pub const PHOTO_SIDE: usize = 96;
const MAX_BYTES: u64 = 512 * 1024;
const MAX_SIDE: u32 = 400;

struct Thumbnail {
    key: String,
    pixels: Vec<u8>,
}

type Download = OnceLock<Option<Arc<Thumbnail>>>;

#[derive(Clone, Default)]
pub(super) struct Photo {
    cache: Option<Arc<Cache>>,
    previous: Option<Arc<Thumbnail>>,
    pending: Option<Arc<Download>>,
}

impl Photo {
    // Called on the sign-in or restore worker, before the first frame of the session.
    pub(super) fn restore(origin: &str, id: &str, saved: bool) -> Self {
        let cache = if saved && uuid(id) {
            Cache::for_account(origin, id)
        } else {
            None
        };
        Self::from_cache(cache)
    }

    fn from_cache(cache: Option<Cache>) -> Self {
        Self {
            previous: cache.as_ref().and_then(Cache::read).map(Arc::new),
            cache: cache.map(Arc::new),
            pending: None,
        }
    }

    pub(super) fn forget(origin: &str, id: &str) {
        if uuid(id)
            && let Some(cache) = Cache::for_account(origin, id)
        {
            cache.cancel(true);
        }
    }

    pub(super) fn refresh(&mut self, user: &User, notify: &Notify) {
        let url = user.avatar_url.as_deref().filter(|url| trusted_url(&user.id, url));
        self.update(url, notify, |url| download(url).and_then(|data| decode(&data)));
    }

    fn update(
        &mut self,
        url: Option<&str>,
        notify: &Notify,
        fetch: impl FnOnce(&str) -> Option<Vec<u8>> + Send + 'static,
    ) {
        let Some(url) = url else {
            self.pending = None;
            self.previous = None;
            if let Some(cache) = &self.cache {
                cache.cancel(true);
            }
            return;
        };

        let key = URL_SAFE_NO_PAD.encode(Sha256::digest(url));
        self.previous = self.current().cloned();
        self.pending = None;
        if self.previous.as_ref().is_some_and(|image| image.key == key) {
            if let Some(cache) = &self.cache {
                cache.cancel(false);
            }
            return;
        }

        let cache = self.cache.clone().filter(|cache| cache.begin(&key).is_ok());
        let url = url.to_owned();
        let slot = Arc::new(OnceLock::new());
        let target = Arc::downgrade(&slot);
        let notify = notify.clone();
        let worker = thread::Builder::new().name("profile-photo".into()).spawn(move || {
            let pixels = fetch(&url);
            if let Some(cache) = cache {
                let _ = cache.finish(&key, pixels.as_deref());
            }
            if let Some(target) = target.upgrade() {
                let _ = target.set(pixels.map(|pixels| Arc::new(Thumbnail { key, pixels })));
                notify();
            }
        });
        if worker.is_err() {
            let _ = slot.set(None);
        }
        self.pending = Some(slot);
    }

    fn current(&self) -> Option<&Arc<Thumbnail>> {
        self.pending
            .as_ref()
            .and_then(|slot| slot.get())
            .and_then(Option::as_ref)
            .or(self.previous.as_ref())
    }

    pub(super) fn image(&self) -> Option<(&str, &[u8])> {
        let image = self.current()?;
        Some((&image.key, &image.pixels))
    }

    pub(super) fn failed(&self) -> bool {
        matches!(self.pending.as_ref().and_then(|slot| slot.get()), Some(None))
    }
}

fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

fn trusted_url(id: &str, url: &str) -> bool {
    let Some((folder, name)) = url
        .strip_prefix(app_brand::AVATAR_ORIGIN)
        .and_then(|path| path.strip_prefix("/storage/v1/object/public/avatars/"))
        .and_then(|path| path.split_once('/'))
    else {
        return false;
    };
    folder == id
        && uuid(id)
        && name
            .strip_suffix(".webp")
            .or_else(|| name.strip_suffix(".jpg"))
            .is_some_and(uuid)
}

fn download(url: &str) -> Option<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut response = agent.get(url).call().ok()?;
    if response.status() != 200 {
        return None;
    }
    response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().ok()
}

fn decode(data: &[u8]) -> Option<Vec<u8>> {
    let format = image::guess_format(data).ok()?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::WebP) {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || w != h || w > MAX_SIDE {
        return None;
    }
    let image = DynamicImage::from_decoder(decoder).ok()?;
    Some(
        image
            .thumbnail_exact(PHOTO_SIDE as u32, PHOTO_SIDE as u32)
            .into_rgba8()
            .into_raw(),
    )
}

#[cfg(test)]
mod tests;
