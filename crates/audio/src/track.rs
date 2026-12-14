use std::io::Cursor;

use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::default::{codecs::VorbisDecoder, formats::OggReader};

const MUSIC: &[u8] = include_bytes!("../../../assets/audio/ambient/melody.ogg");
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

pub struct Track {
    stream: OggReader<'static>,
    decoder: VorbisDecoder,
    packet: Vec<f32>,
    offset: usize,
}

impl Track {
    pub fn open() -> Option<Self> {
        let source = MediaSourceStream::new(Box::new(Cursor::new(MUSIC)), Default::default());
        let stream = OggReader::try_new(source, Default::default()).ok()?;
        let params = stream.default_track(TrackType::Audio)?.codec_params.as_ref()?.audio()?;
        let decoder = VorbisDecoder::try_new(params, &Default::default()).ok()?;
        Some(Self {
            stream,
            decoder,
            packet: Vec::new(),
            offset: 0,
        })
    }

    // Fill across packet and loop boundaries without ever caching the entire decoded track.
    pub fn fill(&mut self, mut output: &mut [f32]) -> Option<()> {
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
