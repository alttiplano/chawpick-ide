use std::io::Cursor;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::{Notify, api::User};

pub const PHOTO_SIDE: usize = 96;
const MAX_BYTES: u64 = 512 * 1024;
const MAX_SIDE: u32 = 400;

type Thumbnail = OnceLock<Option<Vec<u8>>>;

// A new URL gets a fresh slot. A late download cannot write into the next profile.
#[derive(Clone, Default)]
pub(super) struct Photo(Option<Arc<Thumbnail>>);

impl Photo {
    pub(super) fn load(user: &User, notify: &Notify) -> Self {
        let Some(url) = user.avatar_url.as_deref().filter(|url| trusted_url(&user.id, url)) else {
            return Self::default();
        };
        let url = url.to_owned();
        Self::start(notify, move || download(&url).and_then(|data| decode(&data)))
    }

    fn start(notify: &Notify, fetch: impl FnOnce() -> Option<Vec<u8>> + Send + 'static) -> Self {
        let slot = Arc::new(OnceLock::new());
        let target = Arc::downgrade(&slot);
        let notify = notify.clone();
        let worker = thread::Builder::new().name("profile-photo".into()).spawn(move || {
            let pixels = fetch();
            if let Some(target) = target.upgrade() {
                let _ = target.set(pixels);
                notify();
            }
        });
        if worker.is_err() {
            let _ = slot.set(None);
        }
        Self(Some(slot))
    }

    pub(super) fn pixels(&self) -> Option<&[u8]> {
        self.0.as_ref()?.get()?.as_deref()
    }

    pub(super) fn failed(&self) -> bool {
        matches!(self.0.as_ref().and_then(|slot| slot.get()), Some(None))
    }
}

fn trusted_url(id: &str, url: &str) -> bool {
    let Some((folder, name)) = url
        .strip_prefix(app_brand::AVATAR_ORIGIN)
        .and_then(|path| path.strip_prefix("/storage/v1/object/public/avatars/"))
        .and_then(|path| path.split_once('/'))
    else {
        return false;
    };
    let uuid = |s: &str| {
        s.len() == 36
            && s.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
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
mod tests {
    use super::*;

    #[test]
    fn only_the_public_photo_of_this_account_is_accepted() {
        let id = "aaaaaaaa-bbbb-4ccc-8ddd-000000000000";
        let name = "aaaaaaaa-bbbb-4ccc-8ddd-111111111111";
        let base = app_brand::AVATAR_ORIGIN;
        let url = format!("{base}/storage/v1/object/public/avatars/{id}/{name}.webp");
        assert!(trusted_url(id, &url));
        assert!(trusted_url(id, &url.replace(".webp", ".jpg")));
        assert!(!trusted_url(name, &url));
        for bad in [
            url.replace("https:", "http:"),
            url.replace(base, &format!("{base}.example.invalid")),
            url.replace(name, &format!("../{name}")),
            format!("{url}?query"),
            url.replace(".webp", ".svg"),
        ] {
            assert!(!trusted_url(id, &bad));
        }
    }

    #[test]
    fn late_and_failed_downloads_are_isolated() {
        use crate::test_support::{PATIENCE, notifier};
        let (notify, news) = notifier();
        let (release, wait) = std::sync::mpsc::channel();
        let old = Photo::start(&notify, move || wait.recv().ok());
        assert!(old.pixels().is_none());
        let current = Photo::start(&notify, || Some(vec![2]));
        news.recv_timeout(PATIENCE).unwrap();
        release.send(vec![1]).unwrap();
        news.recv_timeout(PATIENCE).unwrap();
        assert_eq!(current.pixels(), Some([2].as_slice()));
        let failed = Photo::start(&notify, || None);
        news.recv_timeout(PATIENCE).unwrap();
        assert!(failed.failed());
        assert!(failed.pixels().is_none());
    }

    #[test]
    fn webp_uploads_keep_transparency() {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(400, 400)
            .write_to(&mut bytes, ImageFormat::WebP)
            .unwrap();
        let rgba = decode(bytes.get_ref()).unwrap();
        assert_eq!(rgba.len(), PHOTO_SIDE * PHOTO_SIDE * 4);
        assert_eq!(rgba[3], 0);
    }

    #[test]
    fn square_jpegs_become_bounded_thumbnails() {
        let jpeg = |w, h| {
            let mut bytes = Cursor::new(Vec::new());
            DynamicImage::new_rgb8(w, h)
                .write_to(&mut bytes, ImageFormat::Jpeg)
                .unwrap();
            bytes.into_inner()
        };
        assert_eq!(decode(&jpeg(400, 400)).unwrap().len(), PHOTO_SIDE * PHOTO_SIDE * 4);
        assert!(decode(&jpeg(401, 401)).is_none());
        assert!(decode(&jpeg(24, 48)).is_none());
        assert!(decode(b"invalid").is_none());
    }
}
