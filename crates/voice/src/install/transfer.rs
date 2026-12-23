use super::{
    Context,
    InstallError::{self, Integrity, InvalidResponse, Network},
    Result,
    manifest::Object,
    store::{regular, verified},
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use ureq::http::HeaderMap;

const ATTEMPTS: usize = 3;

fn strong(tag: &str) -> bool {
    tag.len() >= 2
        && tag.len() <= 256
        && tag.starts_with('"')
        && tag.ends_with('"')
        && tag.as_bytes()[1..tag.len() - 1]
            .iter()
            .all(|&b| b.is_ascii_graphic() && b != b'"')
}

pub(super) fn fetch(ctx: &Context<'_>, obj: &Object) -> Result<PathBuf> {
    let dir = ctx.root.join("tmp");
    let part = dir.join(format!("{}.part", obj.sha256));
    let tag = part.with_extension("etag");
    for attempt in 1..=ATTEMPTS {
        ctx.check()?;
        let size = regular(&part)?.map_or(0, |m| m.len());
        if size == obj.bytes && verified(ctx, &part, obj.bytes, &obj.sha256)? {
            clear(&tag)?;
            return Ok(part);
        }
        let validator = if size > 0 && size < obj.bytes && regular(&tag)?.is_some_and(|m| m.len() <= 256) {
            fs::read_to_string(&tag).ok().filter(|s| strong(s))
        } else {
            None
        };
        let resume = validator.as_deref().map(|v| (size, v));
        let result = request(ctx, obj, &part, &tag, resume);
        match result {
            Ok(()) => {
                clear(&tag)?;
                return Ok(part);
            }
            Err(Integrity) => {
                clear(&tag)?;
                clear(&part)?;
                return Err(Integrity);
            }
            Err(InvalidResponse | InstallError::Http(416)) if resume.is_some() && attempt < ATTEMPTS => {
                clear(&tag)?;
                clear(&part)?;
            }
            Err(Network | InstallError::Http(500..=599)) if attempt < ATTEMPTS => {
                for _ in 0..attempt * 4 {
                    ctx.check()?;
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            Err(err) => return Err(err),
        }
    }
    Err(Network)
}

fn clear(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn request(ctx: &Context<'_>, obj: &Object, part: &Path, tag: &Path, resume: Option<(u64, &str)>) -> Result<()> {
    let mut req = ctx
        .agent
        .get(format!("{}/{}", ctx.origin, obj.key))
        .header("Accept-Encoding", "identity");
    if let Some((offset, etag)) = resume {
        req = req.header("Range", format!("bytes={offset}-")).header("If-Range", etag);
    }
    let mut response = req.call().map_err(|_| Network)?;
    ctx.check()?;
    let headers = response.headers();
    let offset = offset(response.status().as_u16(), headers, obj.bytes, resume)?;
    let mut file = if offset == 0 {
        // Invalidate the old validator before switching representations, even after a crash.
        clear(tag)?;
        clear(part)?;
        let file = File::create_new(part)?;
        if let Some(etag) = headers.get("etag").and_then(|h| h.to_str().ok()).filter(|s| strong(s)) {
            File::create_new(tag)?.write_all(etag.as_bytes())?;
        }
        file
    } else {
        File::options().append(true).open(part)?
    };
    let mut body = response.body_mut().as_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut remaining = obj.bytes - offset;
    // Fresh transfers can be checked as they arrive. A resumed transfer also needs its prefix.
    let mut digest = (offset == 0).then(Sha256::new);
    loop {
        ctx.check()?;
        let count = body.read(&mut buf).map_err(|_| Network)?;
        if count == 0 {
            break;
        }
        remaining = remaining.checked_sub(count as u64).ok_or(InvalidResponse)?;
        file.write_all(&buf[..count])?;
        if let Some(digest) = &mut digest {
            digest.update(&buf[..count]);
        }
        let (done, total) = ctx.payload.get();
        let received = done + obj.bytes - remaining;
        if let Some(percent) = (received * 100).checked_div(total) {
            (ctx.report)(percent.min(99) as u8);
        }
    }
    if remaining != 0 {
        return Err(Network);
    }
    drop(file);
    ctx.check()?;
    let valid = match digest {
        Some(digest) => {
            regular(part)?.is_some_and(|m| m.len() == obj.bytes) && super::hex(&digest.finalize()) == obj.sha256
        }
        None => verified(ctx, part, obj.bytes, &obj.sha256)?,
    };
    if !valid {
        return Err(Integrity);
    }
    Ok(())
}

fn offset(status: u16, headers: &HeaderMap, size: u64, resume: Option<(u64, &str)>) -> Result<u64> {
    let start = match status {
        200 if !headers.contains_key("content-range") => 0,
        206 => {
            let (start, tag) = resume.ok_or(InvalidResponse)?;
            let expected = format!("bytes {start}-{}/{size}", size - 1);
            if headers.get("etag").is_none_or(|v| v != tag)
                || headers.get("content-range").is_none_or(|v| v != expected.as_str())
            {
                return Err(InvalidResponse);
            }
            start
        }
        400..=599 => return Err(InstallError::Http(status)),
        _ => return Err(InvalidResponse),
    };
    if headers.get("content-encoding").is_some_and(|v| v != "identity")
        || headers
            .get("content-length")
            .is_some_and(|v| v.to_str().ok().and_then(|s| s.parse().ok()) != Some(size - start))
    {
        return Err(InvalidResponse);
    }
    Ok(start)
}
