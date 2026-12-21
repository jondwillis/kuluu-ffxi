pub mod adpcm;
pub mod atrac3;
pub mod header;
pub mod music_catalog;
pub mod path;
pub mod pcm;
pub mod stream;

pub use header::{parse_any, parse_bgw, parse_spw, Atrac3Layout, AudioHeader, SampleFormat};
pub use path::{find_audio, AudioKind};

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("io error reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("file too short for header: need {need} bytes, have {have}")]
    HeaderTooShort { need: usize, have: usize },

    #[error("unknown audio magic: {0:?}")]
    UnknownMagic([u8; 8]),

    #[error("unknown SampleFormat value: {0}")]
    UnknownFormat(u32),

    #[error("ATRAC3 codec mode {0} not supported")]
    Atrac3UnsupportedMode(u8),

    #[error("malformed ATRAC3 frame {frame} channel {channel}: {reason}")]
    Atrac3Frame {
        frame: usize,
        channel: usize,
        reason: &'static str,
    },

    #[error("truncated audio block at byte {offset}: need {need}, have {have}")]
    TruncatedBlock {
        offset: usize,
        need: usize,
        have: usize,
    },

    #[error("invalid channel count {0}")]
    InvalidChannels(u8),

    #[error("invalid block size {0}")]
    InvalidBlockSize(u32),
}

pub type Result<T> = std::result::Result<T, AudioError>;

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub samples: Vec<f32>,
    pub channels: u8,
    pub sample_rate: f32,

    pub loop_start_sample: Option<u32>,
}

impl DecodedAudio {
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / self.channels as usize
        }
    }
}

pub fn decode_file(path: impl AsRef<Path>) -> Result<DecodedAudio> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|e| AudioError::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    decode_bytes(&bytes)
}

pub fn decode_bytes(bytes: &[u8]) -> Result<DecodedAudio> {
    let (header, data_offset) = parse_any(bytes)?;
    let data = &bytes[data_offset..];

    let samples = match header.format {
        SampleFormat::Adpcm => {
            if header.is_streaming {
                adpcm::decode_interleaved(data, &header)?
            } else {
                adpcm::decode_channel_major_then_interleave(data, &header)?
            }
        }
        SampleFormat::Pcm => pcm::decode_interleaved(data, &header)?,
        SampleFormat::Atrac3 => {
            let layout = header.atrac3.ok_or(AudioError::UnknownFormat(3))?;
            atrac3::decode_stereo(data, layout)?
        }
    };

    let loop_start_sample = match header.format {
        // ATRAC3 loop starts count samples from zero; -1 means no loop.
        SampleFormat::Atrac3 => u32::try_from(header.loop_start).ok(),
        _ if header.loop_start > 0 => {
            let zero_indexed = (header.loop_start - 1) as u32;
            Some(match header.format {
                SampleFormat::Adpcm => zero_indexed.saturating_mul(header.block_size),
                _ => zero_indexed,
            })
        }
        _ => None,
    };

    Ok(DecodedAudio {
        samples,
        channels: header.channels,
        sample_rate: header.sample_rate,
        loop_start_sample,
    })
}
