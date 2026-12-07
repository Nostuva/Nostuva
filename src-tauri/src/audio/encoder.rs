use std::fs::File;
use std::io::Write;
use std::path::Path;

use audiopus::coder::Encoder;
use audiopus::{Application, Bitrate, Channels, SampleRate};
use ogg::{PacketWriteEndInfo, PacketWriter};

use super::source::PcmFrame;

const OPUS_FRAME_SAMPLES: usize = 960;
const TARGET_SAMPLE_RATE: u32 = 48_000;

pub struct OpusOggEncoder<W: Write = File> {
    encoder: Encoder,
    channels: Channels,
    writer: PacketWriter<'static, W>,
    serial: u32,
    granule: u64,
    held_packet: Option<Vec<u8>>,
    input_samples: u64,
    pending_pcm: Vec<i16>,
    input_sample_rate: u32,
}

impl OpusOggEncoder<File> {
    pub fn create(
        path: &Path,
        channels: u16,
        sample_rate: u32,
        title: Option<&str>,
        artist: Option<&str>,
    ) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("Failed to create opus file: {e}"))?;
        Self::with_writer(file, channels, sample_rate, title, artist)
    }

    pub fn finalize(self) -> Result<(), String> {
        self.finish_stream()?
            .sync_all()
            .map_err(|e| format!("Failed to flush opus file: {e}"))
    }
}

impl<W: Write> OpusOggEncoder<W> {
    pub fn with_writer(
        sink: W,
        channels: u16,
        sample_rate: u32,
        title: Option<&str>,
        artist: Option<&str>,
    ) -> Result<Self, String> {
        let serial = rand::random::<u32>();

        let opus_channels = if channels <= 1 {
            Channels::Mono
        } else {
            Channels::Stereo
        };
        let opus_rate = SampleRate::Hz48000;
        let mut encoder = Encoder::new(opus_rate, opus_channels, Application::Audio)
            .map_err(|e| format!("Failed to create Opus encoder: {e}"))?;
        encoder
            .set_bitrate(Bitrate::BitsPerSecond(64_000))
            .map_err(|e| format!("Failed to set Opus bitrate: {e}"))?;

        let mut this = Self {
            encoder,
            channels: opus_channels,
            writer: PacketWriter::new(sink),
            serial,
            granule: 0,
            held_packet: None,
            input_samples: 0,
            pending_pcm: Vec::new(),
            input_sample_rate: sample_rate,
        };

        this.write_id_header(opus_channels)?;
        this.write_comment_header(title, artist)?;
        Ok(this)
    }

    fn write_packet(&mut self, data: Vec<u8>, end_page: bool) -> Result<(), String> {
        let info = if end_page {
            PacketWriteEndInfo::EndPage
        } else {
            PacketWriteEndInfo::NormalPacket
        };
        self.writer
            .write_packet(data, self.serial, info, self.granule)
            .map_err(|e| format!("Failed to write Ogg packet: {e}"))
    }

    fn write_audio_packet(&mut self, data: Vec<u8>) -> Result<(), String> {
        if let Some(previous) = self.held_packet.replace(data) {
            self.write_packet(previous, true)?;
        }
        Ok(())
    }

    fn write_id_header(&mut self, channels: Channels) -> Result<(), String> {
        let channel_count = match channels {
            Channels::Mono => 1u8,
            Channels::Stereo => 2u8,
            _ => 1u8,
        };
        let mut header = vec![
            b'O',
            b'p',
            b'u',
            b's',
            b'H',
            b'e',
            b'a',
            b'd',
            1,
            channel_count,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        header[12..16].copy_from_slice(&TARGET_SAMPLE_RATE.to_le_bytes());
        self.write_packet(header, true)
    }

    fn write_comment_header(
        &mut self,
        title: Option<&str>,
        artist: Option<&str>,
    ) -> Result<(), String> {
        let mut comments = Vec::new();
        comments.push("ENCODER=Nostuva".to_string());
        if let Some(artist) = artist {
            comments.push(format!("ARTIST={artist}"));
        }
        if let Some(title) = title {
            comments.push(format!("TITLE={title}"));
        }

        let vendor = b"Nostuva";
        let mut body: Vec<u8> = Vec::new();
        body.extend(&(vendor.len() as u32).to_le_bytes());
        body.extend(vendor);
        body.extend(&(comments.len() as u32).to_le_bytes());
        for comment in comments {
            body.extend(&(comment.len() as u32).to_le_bytes());
            body.extend(comment.as_bytes());
        }

        let mut packet = vec![b'O', b'p', b'u', b's', b'T', b'a', b'g', b's'];
        packet.extend(body);
        self.write_packet(packet, true)
    }

    fn resample_frame(&self, samples: &[i16]) -> Vec<i16> {
        if self.input_sample_rate == TARGET_SAMPLE_RATE {
            return samples.to_vec();
        }

        #[cfg(feature = "audio-resample")]
        {
            use rubato::{
                Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType,
                WindowFunction,
            };

            let ratio = TARGET_SAMPLE_RATE as f64 / self.input_sample_rate as f64;
            let channel_count = match self.channels {
                Channels::Mono => 1,
                Channels::Stereo => 2,
                _ => 1,
            };
            let params = SincInterpolationParameters {
                sinc_len: 256,
                f_cutoff: 0.95,
                interpolation: SincInterpolationType::Linear,
                oversampling_factor: 256,
                window: WindowFunction::BlackmanHarris2,
            };
            if let Ok(mut resampler) = SincFixedIn::<f64>::new(
                ratio,
                2.0,
                params,
                samples.len() / channel_count.max(1),
                channel_count,
            ) {
                let floats: Vec<f64> = samples
                    .iter()
                    .map(|&s| s as f64 / i16::MAX as f64)
                    .collect();
                let frames: Vec<Vec<f64>> = (0..channel_count)
                    .map(|ch| {
                        floats
                            .iter()
                            .skip(ch)
                            .step_by(channel_count)
                            .copied()
                            .collect()
                    })
                    .collect();
                if let Ok(out) = resampler.process(&frames, None) {
                    let mut result = Vec::with_capacity(out[0].len() * channel_count);
                    for i in 0..out[0].len() {
                        for ch in 0..channel_count {
                            let sample = out[ch][i].clamp(-1.0, 1.0);
                            result.push((sample * i16::MAX as f32) as i16);
                        }
                    }
                    return result;
                }
            }
        }

        let step = self.input_sample_rate as f64 / TARGET_SAMPLE_RATE as f64;
        if step <= 0.0 {
            return samples.to_vec();
        }
        let mut out = Vec::new();
        let mut pos = 0.0;
        while (pos as usize) < samples.len() {
            out.push(samples[pos as usize]);
            pos += step;
        }
        out
    }

    pub fn encode_frames(&mut self, frames: &[PcmFrame]) -> Result<(), String> {
        for frame in frames {
            let resampled = self.resample_frame(&frame.samples);
            self.input_samples += resampled.len() as u64;
            self.pending_pcm.extend(resampled);
        }

        let channel_count = match self.channels {
            Channels::Mono => 1,
            Channels::Stereo => 2,
            _ => 1,
        };
        let frame_size = OPUS_FRAME_SAMPLES * channel_count;

        while self.pending_pcm.len() >= frame_size {
            let chunk: Vec<i16> = self.pending_pcm.drain(..frame_size).collect();
            let mut output = vec![0u8; 4000];
            let len = self
                .encoder
                .encode(&chunk, &mut output)
                .map_err(|e| format!("Opus encode failed: {e}"))?;
            output.truncate(len);
            self.granule += OPUS_FRAME_SAMPLES as u64;
            self.write_audio_packet(output)?;
        }
        Ok(())
    }

    pub fn finish_stream(mut self) -> Result<W, String> {
        let channel_count = match self.channels {
            Channels::Mono => 1,
            Channels::Stereo => 2,
            _ => 1,
        };
        if !self.pending_pcm.is_empty() {
            let pad_len = OPUS_FRAME_SAMPLES * channel_count;
            self.pending_pcm.resize(pad_len, 0);
            let mut output = vec![0u8; 4000];
            let len = self
                .encoder
                .encode(&self.pending_pcm, &mut output)
                .map_err(|e| format!("Opus final encode failed: {e}"))?;
            output.truncate(len);
            self.granule += OPUS_FRAME_SAMPLES as u64;
            self.write_audio_packet(output)?;
        }

        if let Some(last) = self.held_packet.take() {
            let end = self.input_samples / channel_count as u64;
            self.granule = end.min(self.granule);
            self.writer
                .write_packet(
                    last,
                    self.serial,
                    PacketWriteEndInfo::EndStream,
                    self.granule,
                )
                .map_err(|e| format!("Failed to write final Ogg packet: {e}"))?;
        }
        self.writer
            .inner_mut()
            .flush()
            .map_err(|e| format!("Failed to flush opus stream: {e}"))?;
        Ok(self.writer.into_inner())
    }
}
