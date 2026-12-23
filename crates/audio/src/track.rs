use std::io::Cursor;

use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::default::{codecs::VorbisDecoder, formats::OggReader};

const MUSIC: &[u8] = include_bytes!("../../../assets/audio/ambient/melody.ogg");
pub(super) const RATE: u32 = 48_000;
pub(super) const CHANNELS: usize = 2;

pub(super) struct Track {
    stream: OggReader<'static>,
    decoder: VorbisDecoder,
    packet: Vec<f32>,
    offset: usize,
}

fn reader(bytes: &'static [u8]) -> Option<(OggReader<'static>, VorbisDecoder)> {
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let stream = OggReader::try_new(source, Default::default()).ok()?;
    let params = stream.default_track(TrackType::Audio)?.codec_params.as_ref()?.audio()?;
    let decoder = VorbisDecoder::try_new(params, &Default::default()).ok()?;
    Some((stream, decoder))
}

/// Decodes a short mono sound whole, so it can play many times without decoding again.
pub(super) fn decode_mono(bytes: &'static [u8]) -> Option<Box<[f32]>> {
    let (mut stream, mut decoder) = reader(bytes)?;
    let mut samples = Vec::new();
    while let Some(packet) = stream.next_packet().ok()? {
        let audio = decoder.decode(&packet).ok()?;
        if audio.spec().rate() != RATE || audio.spec().channels().count() != 1 {
            return None;
        }
        let start = samples.len();
        samples.resize(start + audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut samples[start..]);
    }
    Some(samples.into())
}

impl Track {
    pub(super) fn open() -> Option<Self> {
        let (stream, decoder) = reader(MUSIC)?;
        Some(Self {
            stream,
            decoder,
            packet: Vec::new(),
            offset: 0,
        })
    }

    // Fill across packet and loop boundaries without ever caching the entire decoded track.
    pub(super) fn fill(&mut self, mut output: &mut [f32]) -> Option<()> {
        let mut restarted = false;
        while !output.is_empty() {
            if self.offset == self.packet.len() {
                let Some(packet) = self.stream.next_packet().ok()? else {
                    if restarted {
                        return None;
                    }
                    *self = Self::open()?;
                    restarted = true;
                    continue;
                };
                let audio = self.decoder.decode(&packet).ok()?;
                if audio.spec().rate() != RATE || audio.spec().channels().count() != CHANNELS {
                    return None;
                }
                self.packet.resize(audio.samples_interleaved(), 0.0);
                audio.copy_to_slice_interleaved(&mut self.packet);
                self.offset = 0;
            }
            let len = output.len().min(self.packet.len() - self.offset);
            output[..len].copy_from_slice(&self.packet[self.offset..self.offset + len]);
            self.offset += len;
            output = &mut output[len..];
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_effect_decodes_once_into_a_short_mono_sound() {
        let samples = decode_mono(crate::effect::LANGUAGE).unwrap();
        let frames = RATE as usize / 10..RATE as usize / 4;
        assert!(frames.contains(&samples.len()), "{}", samples.len());
        assert!(samples.iter().any(|s| s.abs() > 0.1));
        assert_eq!(decode_mono(MUSIC), None);
    }

    // app-voice owns the list, so this only checks that whatever is bundled can play.
    #[test]
    fn every_voice_preview_decodes_to_audible_mono() {
        let previews = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/audio/previews");
        let mut decoded = 0;
        for folder in std::fs::read_dir(previews).unwrap() {
            for file in std::fs::read_dir(folder.unwrap().path()).unwrap() {
                let path = file.unwrap().path();
                let samples = decode_mono(std::fs::read(&path).unwrap().leak());
                assert!(
                    samples.is_some_and(|samples| samples.iter().any(|s| s.abs() > 0.1)),
                    "{path:?}"
                );
                decoded += 1;
            }
        }
        assert!(decoded > 0);
    }

    #[test]
    fn bundled_music_loops_in_the_middle_of_a_buffer_after_two_minutes() {
        let mut track = Track::open().unwrap();
        let mut first = [0.0; 960];
        track.fill(&mut first).unwrap();
        assert!(first.iter().any(|s| s.abs() > 0.001));
        let mut left = RATE as usize * CHANNELS * 120 - first.len() - 128;
        let mut buffer = [0.0; 8192];
        while left > 0 {
            let n = left.min(buffer.len());
            track.fill(&mut buffer[..n]).unwrap();
            left -= n;
        }
        track.fill(&mut buffer[..128 + first.len()]).unwrap();
        assert!(buffer[..128].iter().any(|s| s.abs() > 0.001));
        assert!(buffer[128..128 + first.len()] == first);
    }
}
