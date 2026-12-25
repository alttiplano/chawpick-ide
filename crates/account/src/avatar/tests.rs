use super::*;
use crate::test_support::{PATIENCE, notifier};
use tempfile::TempDir;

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
    let (notify, news) = notifier();
    let (release, wait) = std::sync::mpsc::channel();
    let mut old = Photo::default();
    old.update(Some("old"), &notify, move |_| wait.recv().ok());
    assert!(old.image().is_none());
    let mut current = Photo::default();
    current.update(Some("new"), &notify, |_| Some(vec![2]));
    news.recv_timeout(PATIENCE).unwrap();
    release.send(vec![1]).unwrap();
    news.recv_timeout(PATIENCE).unwrap();
    assert_eq!(current.image().unwrap().1, &[2]);
    let mut failed = Photo::default();
    failed.update(Some("failed"), &notify, |_| None);
    news.recv_timeout(PATIENCE).unwrap();
    assert!(failed.failed());
    assert!(failed.image().is_none());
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

fn thumbnail(value: u8) -> Vec<u8> {
    vec![value; PHOTO_SIDE * PHOTO_SIDE * 4]
}

fn restored(dir: &TempDir) -> Photo {
    Photo::from_cache(Some(Cache::new(dir.path(), "https://example.invalid", "a")))
}

fn seed(dir: &TempDir) -> Photo {
    let (notify, news) = notifier();
    let mut photo = restored(dir);
    photo.update(Some("one"), &notify, |_| Some(thumbnail(1)));
    news.recv_timeout(PATIENCE).unwrap();
    drop(photo);
    let restored = restored(dir);
    assert_eq!(restored.image().unwrap().1, thumbnail(1));
    restored
}

#[test]
fn restart_has_pixels_before_renewal_and_skips_an_unchanged_download() {
    let dir = tempfile::tempdir().unwrap();
    let mut photo = seed(&dir);
    let key = photo.image().unwrap().0.to_owned();
    let (notify, _) = notifier();
    photo.update(Some("one"), &notify, |_| panic!("unexpected download"));
    assert!(photo.pending.is_none());
    assert_eq!(photo.image().unwrap().0, key);
    for (origin, id) in [("https://other.invalid", "a"), ("https://example.invalid", "b")] {
        assert!(Cache::new(dir.path(), origin, id).read().is_none());
    }
}

#[test]
fn failed_replacement_keeps_the_last_good_picture_until_retry_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let mut photo = seed(&dir);
    let (notify, news) = notifier();
    photo.update(Some("two"), &notify, |_| None);
    news.recv_timeout(PATIENCE).unwrap();
    assert!(photo.failed());
    assert_eq!(photo.image().unwrap().1, thumbnail(1));
    assert_eq!(restored(&dir).image().unwrap().1, thumbnail(1));

    let (release, wait) = std::sync::mpsc::channel();
    photo.update(Some("two"), &notify, move |_| wait.recv().ok());
    assert_eq!(photo.image().unwrap().1, thumbnail(1));
    release.send(thumbnail(2)).unwrap();
    news.recv_timeout(PATIENCE).unwrap();
    assert_eq!(photo.image().unwrap().1, thumbnail(2));
    assert_eq!(restored(&dir).image().unwrap().1, thumbnail(2));
}

#[test]
fn removing_the_photo_or_signing_out_invalidates_late_writes() {
    for logout in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut photo = seed(&dir);
        let (notify, news) = notifier();
        let (release, wait) = std::sync::mpsc::channel();
        photo.update(Some("two"), &notify, move |_| wait.recv().ok());
        // Keep another view alive until the earlier download finishes.
        let _old = photo.clone();
        if logout {
            photo.cache.as_ref().unwrap().cancel(true);
        } else {
            photo.update(None, &notify, |_| panic!("unexpected download"));
            assert!(photo.image().is_none());
        }
        release.send(thumbnail(2)).unwrap();
        news.recv_timeout(PATIENCE).unwrap();
        assert!(restored(&dir).image().is_none());
    }
}

#[test]
fn a_late_download_cannot_replace_a_newer_photo_from_another_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = seed(&dir);
    let mut second = restored(&dir);
    let (notify, news) = notifier();
    let (release, wait) = std::sync::mpsc::channel();
    first.update(Some("two"), &notify, move |_| wait.recv().ok());
    second.update(Some("three"), &notify, |_| Some(thumbnail(3)));
    news.recv_timeout(PATIENCE).unwrap();
    release.send(thumbnail(2)).unwrap();
    news.recv_timeout(PATIENCE).unwrap();
    assert_eq!(restored(&dir).image().unwrap().1, thumbnail(3));
}

#[test]
fn corrupted_cache_is_ignored_and_repaired() {
    let dir = tempfile::tempdir().unwrap();
    seed(&dir);
    let path = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "rgba"))
        .unwrap();
    let mut data = std::fs::read(&path).unwrap();
    data[100] ^= 1;
    std::fs::write(&path, &data).unwrap();
    assert!(restored(&dir).image().is_none());
    std::fs::write(&path, &data[..32]).unwrap();
    assert!(restored(&dir).image().is_none());
    seed(&dir);
}

#[test]
fn unwritable_cache_does_not_block_the_avatar() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut photo = Photo::from_cache(Some(Cache::new(file.path(), "web", "a")));
    let (notify, news) = notifier();
    photo.update(Some("one"), &notify, |_| Some(thumbnail(1)));
    news.recv_timeout(PATIENCE).unwrap();
    assert_eq!(photo.image().unwrap().1, thumbnail(1));
}
