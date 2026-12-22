use std::collections::HashSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{
    InstallError::{self, InvalidManifest},
    Result,
    runtime::{LEGACY, Layout},
};

#[derive(Deserialize)]
struct Catalog {
    schema: u32,
    voices: Vec<Pin>,
}

#[derive(Deserialize)]
pub(super) struct Pin {
    pub id: String,
    pub version: String,
    pub platform: String,
    name: String,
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

pub(super) const EMBEDDED: &str = include_str!(concat!(env!("OUT_DIR"), "/catalog.json"));

pub(super) fn lookup(id: &str) -> Result<Pin> {
    if crate::find(id).is_none() {
        return Err(InstallError::UnknownVoice);
    }
    if EMBEDDED.is_empty() {
        return Err(InstallError::UnsupportedPlatform);
    }
    select(EMBEDDED, env!("VOICE_PLATFORM"), id)
}

pub(super) fn select(data: &str, platform: &str, id: &str) -> Result<Pin> {
    let catalog: Catalog = serde_json::from_str(data).map_err(|_| InvalidManifest)?;
    let mut ids = HashSet::new();
    if catalog.schema != 1 || catalog.voices.len() != 12 {
        return Err(InvalidManifest);
    }
    for entry in &catalog.voices {
        if entry.platform != platform || !ids.insert(entry.id.as_str()) {
            return Err(InvalidManifest);
        }
        entry.validate()?;
    }
    catalog
        .voices
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or(InstallError::UnknownVoice)
}

fn safe(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 256
        && path.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && !p.ends_with('.')
                && !reserved(p)
                && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

fn reserved(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or_default().to_ascii_uppercase();
    matches!(stem.as_str(), "NUL" | "CON" | "PRN" | "AUX")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
}

fn hash_valid(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Pin {
    pub(super) fn legacy(&self) -> bool {
        self.platform == LEGACY
    }

    fn group(&self) -> Result<&'static str> {
        match (self.language.as_str(), self.engine.as_str()) {
            ("en-US", "kitten-nano") if self.id.starts_with("en-") => Ok("english"),
            ("es-419", "kitten-mini") if self.id.starts_with("es-") => Ok("mini"),
            ("es-419", "kitten-nano") if self.id.starts_with("es-") => Ok("nano"),
            ("zh-CN", "tiny-voca") if self.id == "zh-1" => Ok("haiyue"),
            ("zh-CN", "kokoro") if self.id.starts_with("zh-") && self.id != "zh-1" => Ok("kokoro"),
            _ => Err(InvalidManifest),
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let object = &self.manifest;
        let prefix = if self.legacy() {
            String::new()
        } else {
            format!("{}/", self.platform)
        };
        if crate::find(&self.id).is_none_or(|v| v.name != self.name)
            || Layout::new(&self.platform, self.group()? == "kokoro").is_none()
            || !safe(&self.version)
            || self.version.contains('/')
            || object.key
                != format!(
                    "ide/voices/manifests/{prefix}{}/{}/manifest.json",
                    self.id, self.version
                )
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
        let group = self.group()?;
        let layout = Layout::new(&self.platform, group == "kokoro").ok_or(InvalidManifest)?;
        if m.schema != 1
            || m.id != self.id
            || m.version != self.version
            || m.platform != self.platform
            || m.engine != self.engine
            || m.speaker != self.speaker
            || m.language != self.language
            || m.entrypoint != layout.reader
            || m.audio.format != "f32le"
            || m.audio.channels != 1
            || m.audio.sample_rate != 24000
            || m.files.len() > 40
        {
            return Err(InvalidManifest);
        }
        let mut paths = HashSet::from(["manifest.json".to_owned()]);
        let mut keys = HashSet::new();
        for asset in &m.files {
            if !asset.valid()
                || !paths.insert(asset.path.to_ascii_lowercase())
                || !keys.insert(asset.object.key.to_ascii_lowercase())
            {
                return Err(InvalidManifest);
            }
        }
        if paths
            .iter()
            .any(|p| p.match_indices('/').any(|(i, _)| paths.contains(&p[..i])))
            || m.runtime.onnxruntime != layout.ort
            || m.runtime.espeak.as_deref() != (self.language == "es-419").then_some("1.52.0")
            || m.runtime.sherpa.as_deref() != (group == "kokoro").then_some("2.0.4")
            || !layout.valid_files(&self.platform, group, &m.files)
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
            && (1..=128 * 1024 * 1024).contains(&obj.bytes)
            && (1..=128 * 1024 * 1024).contains(&self.installed_bytes)
            && hash_valid(&obj.sha256)
            && hash_valid(&self.installed_sha256)
            && (self.encoding == Encoding::Zstd) == obj.key.ends_with(".zst")
            && (self.encoding != Encoding::Identity
                || (obj.bytes == self.installed_bytes && obj.sha256 == self.installed_sha256))
    }
}
