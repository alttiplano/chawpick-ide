use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::manifest::{self, MAX_METADATA, Offer};
use super::{Error, Result};

pub(super) trait Source {
    fn get(&self, url: &str, limit: u64) -> Result<Box<dyn Read>>;
}

pub(super) struct Github;

impl Source for Github {
    fn get(&self, url: &str, limit: u64) -> Result<Box<dyn Read>> {
        let timeout = Some(Duration::from_secs(8));
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .timeout_resolve(timeout)
            .timeout_connect(timeout)
            .timeout_recv_response(timeout)
            .timeout_per_read(timeout)
            .timeout_global(Some(Duration::from_secs(if limit <= MAX_METADATA { 25 } else { 600 })))
            .build()
            .into();
        let response = agent.get(url).call().map_err(|_| Error::Network)?;
        if response.status() != 200 || response.body().content_length().is_some_and(|n| n > limit) {
            return Err(Error::Invalid);
        }
        Ok(Box::new(response.into_body().into_reader()))
    }
}

fn read(source: &dyn Source, url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    source
        .get(url, limit)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Network)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Invalid);
    }
    Ok(bytes)
}

pub(super) fn discover(
    source: &dyn Source,
    keys: &[[u8; 32]],
    installed: &str,
    request: impl Into<manifest::Request>,
    stop: &AtomicBool,
) -> Result<Option<Offer>> {
    let request = request.into();
    let base = format!(
        "https://github.com/{}/releases/latest/download/{}",
        app_brand::GITHUB_REPO,
        request.filename()
    );
    let attempt = || {
        active(stop)?;
        let data = read(source, &base, MAX_METADATA)?;
        active(stop)?;
        let signature = read(source, &format!("{base}.sig"), 64)?;
        manifest::verify(&data, &signature, keys, installed, request)
    };
    // A release can change between the two latest links. Never mix attempts.
    match attempt() {
        Err(Error::Signature | Error::Network) => attempt(),
        result => result,
    }
}

fn active(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        Err(Error::Canceled)
    } else {
        Ok(())
    }
}

pub(super) fn download_deb(
    source: &dyn Source,
    offer: &Offer,
    stop: &AtomicBool,
    progress: impl Fn(u8),
) -> Result<std::fs::File> {
    active(stop)?;
    let mut file = tempfile::tempfile().map_err(|_| Error::Storage)?;
    file.write_all(&offer.proof).map_err(|_| Error::Storage)?;
    download_into(source, offer, stop, progress, &mut file)?;
    Ok(file)
}

pub(super) fn download_into(
    source: &dyn Source,
    offer: &Offer,
    stop: &AtomicBool,
    progress: impl Fn(u8),
    file: &mut impl Write,
) -> Result<()> {
    active(stop)?;
    let mut input = source.get(&offer.url, offer.size)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut total = 0;
    let mut last = 0;
    loop {
        active(stop)?;
        let max = (offer.size - total + 1).min(buffer.len() as u64) as usize;
        let len = input.read(&mut buffer[..max]).map_err(|_| Error::Network)?;
        if len == 0 {
            break;
        }
        total += len as u64;
        if total > offer.size {
            return Err(Error::Invalid);
        }
        file.write_all(&buffer[..len]).map_err(|_| Error::Storage)?;
        hasher.update(&buffer[..len]);
        let percent = (100 * total / offer.size) as u8;
        if percent != last {
            progress(percent);
            last = percent;
        }
    }
    active(stop)?;
    if total != offer.size || hasher.finalize().as_slice() != offer.hash {
        return Err(Error::Invalid);
    }
    Ok(())
}
