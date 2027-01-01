use super::FileVersion;
use serde::{Deserialize, Serialize};
use std::time::{Duration, UNIX_EPOCH};

/// Compact JSON for large indexes. Editor recovery keeps the original FileVersion format.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "Stored", try_from = "Stored")]
pub struct CachedFileVersion(pub FileVersion);

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    Compact((u64, u64), u64, u64, u32, [u64; 4]),
    Original(FileVersion),
}

impl From<CachedFileVersion> for Stored {
    fn from(CachedFileVersion(v): CachedFileVersion) -> Self {
        let Ok(time) = v.modified.duration_since(UNIX_EPOCH) else {
            return Self::Original(v);
        };
        // Keep all 32 bytes in a fixed byte order, with four JSON numbers instead of 32.
        let words = std::array::from_fn(|i| u64::from_be_bytes(v.digest.as_chunks::<8>().0[i]));
        Self::Compact(v.identity, v.bytes, time.as_secs(), time.subsec_nanos(), words)
    }
}

impl TryFrom<Stored> for CachedFileVersion {
    type Error = &'static str;

    fn try_from(value: Stored) -> Result<Self, Self::Error> {
        match value {
            Stored::Original(version) => Ok(Self(version)),
            Stored::Compact(identity, bytes, seconds, nanos, words) => {
                if nanos >= 1_000_000_000 {
                    return Err("invalid subsecond component");
                }
                let modified = UNIX_EPOCH
                    .checked_add(Duration::new(seconds, nanos))
                    .ok_or("invalid timestamp")?;
                let mut digest = [0; 32];
                digest.copy_from_slice(words.map(u64::to_be_bytes).as_flattened());
                Ok(Self(FileVersion {
                    identity,
                    bytes,
                    modified,
                    digest,
                }))
            }
        }
    }
}
