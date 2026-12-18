use std::collections::HashSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{
    InstallError::{self, InvalidManifest},
    Result,
};

#[derive(Deserialize)]
struct Catalog {
    voices: Vec<Pin>,
}

#[derive(Deserialize)]
pub(super) struct Pin {
    pub id: String,
    pub version: String,
    platform: String,
    engine: String,
    speaker: String,
    language: String,
    pub manifest: Object,
}

#[derive(Deserialize)]
pub(super) struct Object {
    pub key: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
pub(super) struct Manifest {
    schema: u32,
    id: String,
    version: String,
    platform: String,
    engine: String,
    speaker: String,
    language: String,
    entrypoint: String,
    runtime: Runtime,
    audio: Audio,
    pub files: Vec<Asset>,
}

#[derive(Deserialize)]
struct Runtime {
    onnxruntime: String,
    #[serde(rename = "espeak-ng")]
    espeak: Option<String>,
    #[serde(rename = "sherpa-onnx")]
    sherpa: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Audio {
    format: String,
    channels: u8,
    sample_rate: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Asset {
    #[serde(flatten)]
    pub object: Object,
    pub path: String,
    pub executable: bool,
    pub encoding: Encoding,
    pub installed_bytes: u64,
    pub installed_sha256: String,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Encoding {
    Identity,
    Zstd,
}

pub(super) fn lookup(id: &str) -> Result<Pin> {
    let catalog: Catalog = serde_json::from_str(include_str!("catalog.json")).map_err(|_| InvalidManifest)?;
    let pin = catalog
        .voices
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or(InstallError::UnknownVoice)?;
    pin.validate()?;
    Ok(pin)
}

fn safe(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 256
        && path.split('/').all(|p| {
            !p.is_empty() && !p.starts_with('.') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

fn hash_valid(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Pin {
    pub(super) fn validate(&self) -> Result<()> {
        let object = &self.manifest;
        if crate::find(&self.id).is_none()
            || self.platform != "linux-x86_64-gnu"
            || !safe(&self.version)
            || self.version.contains('/')
            || object.key != format!("ide/voices/manifests/{}/{}/manifest.json", self.id, self.version)
            || !(1..=32768).contains(&object.bytes)
            || !hash_valid(&object.sha256)
        {
            return Err(InvalidManifest);
        }
        Ok(())
    }
    pub(super) fn parse(&self, bytes: &[u8]) -> Result<Manifest> {
        if bytes.len() as u64 != self.manifest.bytes || super::hex(&Sha256::digest(bytes)) != self.manifest.sha256 {
            return Err(InstallError::Integrity);
        }
        let m: Manifest = serde_json::from_slice(bytes).map_err(|_| InvalidManifest)?;
        if m.schema != 1
            || m.id != self.id
            || m.version != self.version
            || m.platform != self.platform
            || m.engine != self.engine
            || m.speaker != self.speaker
            || m.language != self.language
            || m.entrypoint != "reader"
            || m.audio.format != "f32le"
            || m.audio.channels != 1
            || m.audio.sample_rate != 24000
            || m.files.len() > 40
        {
            return Err(InvalidManifest);
        }
        let mut paths = HashSet::new();
        let mut keys = HashSet::new();
        for asset in &m.files {
            if !asset.valid() || !paths.insert(asset.path.as_str()) || !keys.insert(asset.object.key.as_str()) {
                return Err(InvalidManifest);
            }
        }
        let spanish = self.language == "es-419";
        let kokoro = self.engine == "kokoro";
        let ort = if kokoro { "1.28.2" } else { "1.32.0" };
        let lib = if kokoro {
            "libonnxruntime.so"
        } else {
            "libonnxruntime.so.1"
        };
        if m.runtime.onnxruntime != ort
            || m.runtime.espeak.as_deref() != spanish.then_some("1.52.0")
            || m.runtime.sherpa.as_deref() != kokoro.then_some("2.0.4")
            || !paths.contains(lib)
            || !paths.contains("reader")
            || paths.contains("espeak/espeak-ng") != spanish
            || paths.contains("libsherpa-onnx-c-api.so") != kokoro
        {
            return Err(InvalidManifest);
        }
        Ok(m)
    }
}

impl Asset {
    fn valid(&self) -> bool {
        let obj = &self.object;
        let Some(tail) = obj.key.strip_prefix("ide/voices/") else {
            return false;
        };
        safe(tail)
            && matches!(
                tail.split('/').next(),
                Some("models" | "runtime" | "speakers" | "licenses")
            )
            && safe(&self.path)
            && self.path != "manifest.json"
            && self.executable == matches!(self.path.as_str(), "reader" | "espeak/espeak-ng")
            && (1..=128 * 1024 * 1024).contains(&obj.bytes)
            && (1..=128 * 1024 * 1024).contains(&self.installed_bytes)
            && hash_valid(&obj.sha256)
            && hash_valid(&self.installed_sha256)
            && (self.encoding == Encoding::Zstd) == obj.key.ends_with(".zst")
            && (self.encoding != Encoding::Identity
                || (obj.bytes == self.installed_bytes && obj.sha256 == self.installed_sha256))
    }
}
