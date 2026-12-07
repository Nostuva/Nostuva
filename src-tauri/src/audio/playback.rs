use std::io::Cursor;

use audiopus::coder::Decoder;
use audiopus::packet::Packet;
use audiopus::{Channels, MutSignals, SampleRate};
use ogg::PacketReader;

const OPUS_RATE: u32 = 48_000;
const MAX_FRAME_SAMPLES_PER_CHANNEL: usize = 5760;
const HEADER_MAGIC: [&[u8]; 2] = [b"OpusHead", b"OpusTags"];

pub fn ogg_opus_to_wav(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = PacketReader::new(Cursor::new(bytes));
    let mut channels = 1u16;
    let mut pre_skip = 0usize;
    let mut decoder: Option<Decoder> = None;
    let mut pcm: Vec<i16> = Vec::new();
    let mut frame = vec![0i16; MAX_FRAME_SAMPLES_PER_CHANNEL * 2];

    while let Some(packet) = reader
        .read_packet()
        .map_err(|e| format!("Invalid Ogg stream: {e}"))?
    {
        if packet.data.starts_with(HEADER_MAGIC[0]) {
            if packet.data.len() < 12 {
                return Err("Truncated OpusHead".to_string());
            }
            channels = packet.data[9].max(1).min(2) as u16;
            pre_skip = u16::from_le_bytes([packet.data[10], packet.data[11]]) as usize;
            decoder = Some(
                Decoder::new(
                    SampleRate::Hz48000,
                    if channels == 1 {
                        Channels::Mono
                    } else {
                        Channels::Stereo
                    },
                )
                .map_err(|e| format!("Failed to create Opus decoder: {e}"))?,
            );
            continue;
        }
        if packet.data.starts_with(HEADER_MAGIC[1]) {
            continue;
        }
        let decoder = decoder
            .as_mut()
            .ok_or_else(|| "Opus packet before OpusHead".to_string())?;
        let opus_packet =
            Packet::try_from(&packet.data[..]).map_err(|e| format!("Invalid Opus packet: {e}"))?;
        let output = MutSignals::try_from(&mut frame[..])
            .map_err(|e| format!("Invalid decode buffer: {e}"))?;
        let decoded = decoder
            .decode(Some(opus_packet), output, false)
            .map_err(|e| format!("Opus decode failed: {e}"))?;
        pcm.extend_from_slice(&frame[..decoded * channels as usize]);
    }

    if decoder.is_none() {
        return Err("Not an Ogg Opus file".to_string());
    }
    let skipped = (pre_skip * channels as usize).min(pcm.len());
    Ok(wav_container(&pcm[skipped..], channels))
}

fn wav_container(pcm: &[i16], channels: u16) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let block_align = channels * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&OPUS_RATE.to_le_bytes());
    wav.extend_from_slice(&(OPUS_RATE * block_align as u32).to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in pcm {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::encoder::OpusOggEncoder;
    use crate::audio::source::PcmFrame;

    fn wav_samples(wav: &[u8]) -> usize {
        u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize / 2
    }

    #[test]
    fn the_dev_fixture_decodes_to_its_recorded_length() {
        let wav =
            ogg_opus_to_wav(include_bytes!("../../../src/lib/dev/fixtures/voice.ogg")).unwrap();
        assert_eq!(&wav[0..4], b"RIFF");
        let seconds = wav_samples(&wav) as f64 / OPUS_RATE as f64;
        assert!((seconds - 5.962).abs() < 0.1, "decoded {seconds}s");
    }

    #[test]
    fn encoder_output_round_trips_through_the_decoder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.opus");
        let tone: Vec<i16> = (0..OPUS_RATE as usize * 2)
            .map(|i| {
                ((i as f32 * 440.0 * std::f32::consts::TAU / OPUS_RATE as f32).sin() * 12_000.0)
                    as i16
            })
            .collect();
        let mut encoder = OpusOggEncoder::create(&path, 1, OPUS_RATE, None, None).unwrap();
        encoder
            .encode_frames(&[PcmFrame {
                samples: tone.clone(),
                channels: 1,
                sample_rate: OPUS_RATE,
            }])
            .unwrap();
        encoder.finalize().unwrap();

        let wav = ogg_opus_to_wav(&std::fs::read(&path).unwrap()).unwrap();
        let decoded = wav_samples(&wav);
        assert!(
            decoded.abs_diff(tone.len()) < 2_000,
            "decoded {decoded} of {}",
            tone.len()
        );
        let peak = wav[44..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(peak > 6_000);
    }

    #[test]
    fn a_protected_recording_is_encoded_in_memory_and_decodes() {
        let tone: Vec<i16> = (0..OPUS_RATE as usize)
            .map(|i| ((i as f32 * 0.05).sin() * 9_000.0) as i16)
            .collect();
        let mut encoder =
            OpusOggEncoder::with_writer(Vec::new(), 1, OPUS_RATE, None, None).unwrap();
        encoder
            .encode_frames(&[PcmFrame {
                samples: tone.clone(),
                channels: 1,
                sample_rate: OPUS_RATE,
            }])
            .unwrap();
        let bytes = encoder.finish_stream().unwrap();

        assert_eq!(&bytes[0..4], b"OggS");
        let wav = ogg_opus_to_wav(&bytes).unwrap();
        assert!(wav_samples(&wav).abs_diff(tone.len()) < 2_000);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(ogg_opus_to_wav(b"not an ogg file").is_err());
    }
}
