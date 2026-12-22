use std::cmp::Ordering;

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;

use super::{Error, Format, Result};

pub(super) const MAX_METADATA: u64 = 64 * 1024;
const MAX_PACKAGE: u64 = 512 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u8,
    product: String,
    channel: String,
    tag: String,
    version: String,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    os: String,
    arch: String,
    format: String,
    filename: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Target<'a> {
    os: &'a str,
    arch: &'a str,
    format: &'a str,
    extension: &'a str,
}

fn targets() -> Result<[Target<'static>; 8]> {
    serde_json::from_str(include_str!("../../../packaging/targets.json")).map_err(|_| Error::Invalid)
}

impl Target<'_> {
    fn identity(&self) -> (&str, &str, &str) {
        (self.os, self.arch, self.format)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Request {
    #[cfg(test)]
    Legacy(Format),
    V2 {
        os: &'static str,
        arch: &'static str,
        format: &'static str,
    },
}

#[cfg(test)]
impl From<Format> for Request {
    fn from(format: Format) -> Self {
        Self::Legacy(format)
    }
}

impl Format {
    pub(super) fn request(self) -> Request {
        let (os, format) = match self {
            Self::Deb => ("linux", "deb"),
            Self::AppImage => ("linux", "appimage"),
            Self::Exe => ("windows", "exe"),
            Self::Dmg => ("macos", "dmg"),
        };
        Request::V2 {
            os,
            arch: std::env::consts::ARCH,
            format,
        }
    }
}

impl Request {
    pub(super) fn filename(self) -> &'static str {
        match self {
            #[cfg(test)]
            Self::Legacy(_) => "update.json",
            Self::V2 { .. } => "update-v2.json",
        }
    }
}

#[derive(Clone)]
pub(super) struct Offer {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub size: u64,
    pub hash: [u8; 32],
    pub proof: Vec<u8>,
}

// The stable channel accepts exactly three unsigned, canonical decimal components.
fn version(value: &str) -> Result<[u64; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next().ok_or(Error::Invalid)?;
        *number = part.parse().map_err(|_| Error::Invalid)?;
        if part != number.to_string() {
            return Err(Error::Invalid);
        }
    }
    if parts.next().is_some() {
        return Err(Error::Invalid);
    }
    Ok(numbers)
}

pub(super) fn verify(
    bytes: &[u8],
    signature: &[u8],
    keys: &[[u8; 32]],
    installed: &str,
    request: impl Into<Request>,
) -> Result<Option<Offer>> {
    if bytes.len() > MAX_METADATA as usize
        || signature.len() != 64
        || !keys
            .iter()
            .any(|key| UnparsedPublicKey::new(&ED25519, key).verify(bytes, signature).is_ok())
    {
        return Err(Error::Signature);
    }
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let (schema, wanted) = match request.into() {
        #[cfg(test)]
        Request::Legacy(Format::Deb) => (1, ("linux", "x86_64", "deb")),
        #[cfg(test)]
        Request::Legacy(Format::AppImage) => (1, ("linux", "x86_64", "appimage")),
        #[cfg(test)]
        Request::Legacy(Format::Exe | Format::Dmg) => return Err(Error::Unsupported),
        Request::V2 { os, arch, format } => (2, (os, arch, format)),
    };
    if manifest.schema != schema
        || manifest.product != app_brand::MACHINE_NAME
        || manifest.channel != "stable"
        || manifest.tag != format!("v{}", manifest.version)
        || (schema == 1 && manifest.packages.len() != 2)
    {
        return Err(Error::Invalid);
    }
    let order = version(&manifest.version)?.cmp(&version(installed)?);
    let targets = targets()?;
    let mut seen = [false; 8];
    let mut selected = None;
    for package in manifest.packages {
        let identity = (package.os.as_str(), package.arch.as_str(), package.format.as_str());
        let index = targets
            .iter()
            .position(|t| t.identity() == identity)
            .ok_or(Error::Invalid)?;
        let target = &targets[index];
        let name = format!(
            "{}-{}-{}-{}.{}",
            manifest.product, manifest.version, target.os, target.arch, target.extension
        );
        if seen[index]
            || package.filename != name
            || !(1..=MAX_PACKAGE).contains(&package.size)
            || package.sha256.len() != 64
            || !package
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error::Invalid);
        }
        seen[index] = true;
        if identity == wanted {
            selected = Some(package);
        }
    }
    for required in ["deb", "appimage"] {
        if !targets
            .iter()
            .zip(seen)
            .any(|(t, present)| present && t.identity() == ("linux", "x86_64", required))
        {
            return Err(Error::Invalid);
        }
    }
    if order == Ordering::Less {
        return Err(Error::Invalid);
    }
    let package = selected.ok_or(Error::Unsupported)?;
    if order == Ordering::Equal {
        return Ok(None);
    }
    let base = format!("https://github.com/{}/releases", app_brand::GITHUB_REPO);
    let mut hash = [0; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&package.sha256[2 * i..2 * i + 2], 16).map_err(|_| Error::Invalid)?;
    }
    Ok(Some(Offer {
        version: manifest.version,
        notes: format!("{base}/tag/{}", manifest.tag),
        url: format!("{base}/download/{}/{}", manifest.tag, package.filename),
        size: package.size,
        hash,
        proof: [(bytes.len() as u32).to_be_bytes().as_slice(), bytes, signature].concat(),
    }))
}

#[cfg(test)]
mod tests;
