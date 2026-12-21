//! ATRAC3 decoding for format-3 BGW music streams.
//!
//! The codec structure follows FFmpeg's ATRAC3 decoder (LGPL-2.1-or-later),
//! recalled rather than copied; see the attribution in the format note. The container layout,
//! codec modes, and frame descrambling are recorded in
//! `docs/atrac3-bgw-format-20261220.md`.

mod bits;
mod synth;
mod tables;
mod unit;

use crate::header::Atrac3Layout;
use crate::{AudioError, Result};

pub(crate) const BANDS: usize = 4;
pub(crate) const BAND_LINES: usize = 256;
/// Samples per channel in one frame.
pub const FRAME_LINES: usize = BANDS * BAND_LINES;

/// Number of 32-bit words in the per-frame descramble key.
const KEY_WORDS: usize = 100;

/// A malformed channel unit; the message names the field that failed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UnitError(pub(crate) &'static str);

/// Bytes per frame for a dual-mono codec mode; `None` for joint stereo or an unknown mode.
pub fn frame_bytes(codec_mode: u8) -> Option<usize> {
    match codec_mode {
        0 => Some(384),
        1 => Some(304),
        _ => None,
    }
}

/// Builds the XOR key that every frame of a stream is scrambled with.
fn descramble_key(seed: u32) -> [u32; KEY_WORDS] {
    let mut key = [0u32; KEY_WORDS];
    let mut k = seed.rotate_left(11);
    for word in &mut key {
        *word = k;
        k = k.wrapping_add(k.rotate_left(3));
    }
    key
}

/// Copies `raw` into `frame`, descrambled unless `raw` is stored in the clear.
///
/// The last three frames of the non-looping tracks (`music069`, `music071`,
/// `music900`) are stored unscrambled. A frame whose channel units already
/// start with the unit id while the descrambled ones do not is taken as is.
fn load_frame(raw: &[u8], key: &[u32; KEY_WORDS], frame: &mut [u8]) {
    let words = frame.as_chunks_mut::<4>().0.iter_mut();
    for ((out, chunk), k) in words.zip(raw.as_chunks::<4>().0).zip(key) {
        *out = (u32::from_le_bytes(*chunk) ^ k).to_le_bytes();
    }
    let unit_len = frame.len() / 2;
    let starts_units = |bytes: &[u8]| {
        bytes[0] >> 2 == unit::UNIT_ID as u8 && bytes[unit_len] >> 2 == unit::UNIT_ID as u8
    };
    if !starts_units(frame) && starts_units(raw) {
        frame.copy_from_slice(raw);
    }
}

/// Decodes every whole frame of `data` into interleaved stereo samples in `[-1, 1]`.
///
/// `data` starts at the first frame. A trailing partial frame is ignored.
///
/// # Errors
///
/// [`AudioError::Atrac3UnsupportedMode`] for joint-stereo or unknown codec modes,
/// and [`AudioError::Atrac3Frame`] when a channel unit is malformed.
pub fn decode_stereo(data: &[u8], layout: Atrac3Layout) -> Result<Vec<f32>> {
    decode_frames(data, layout, usize::MAX)
}

/// Like [`decode_stereo`], but stops after `max_frames` frames.
pub fn decode_frames(data: &[u8], layout: Atrac3Layout, max_frames: usize) -> Result<Vec<f32>> {
    let frame_len = frame_bytes(layout.codec_mode)
        .ok_or(AudioError::Atrac3UnsupportedMode(layout.codec_mode))?;
    let unit_len = frame_len / 2;
    let key = descramble_key(layout.key_seed);
    let books = unit::Codebooks::new();
    let tables = synth::Tables::new();
    let mut units = [unit::Unit::new(), unit::Unit::new()];
    let mut channels = [synth::ChannelSynth::new(), synth::ChannelSynth::new()];
    let frames = (data.len() / frame_len).min(max_frames);
    let mut out = Vec::with_capacity(frames * FRAME_LINES * 2);
    let mut frame = vec![0u8; frame_len];
    let mut pcm = [[0.0f32; FRAME_LINES]; 2];
    for index in 0..frames {
        load_frame(
            &data[index * frame_len..(index + 1) * frame_len],
            &key,
            &mut frame,
        );
        for ch in 0..2 {
            let bytes = &frame[ch * unit_len..(ch + 1) * unit_len];
            units[ch]
                .parse(bytes, &books)
                .map_err(|UnitError(reason)| AudioError::Atrac3Frame {
                    frame: index,
                    channel: ch,
                    reason,
                })?;
            channels[ch].synthesize(&tables, &units[ch].spectrum, &units[ch].gains, &mut pcm[ch]);
        }
        for (l, r) in pcm[0].iter().zip(&pcm[1]) {
            out.push(l.clamp(-1.0, 1.0));
            out.push(r.clamp(-1.0, 1.0));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_schedule_follows_rotate_add() {
        let key = descramble_key(0x8000_0001);
        assert_eq!(key[0], 0x0000_0C00);
        assert_eq!(key[1], 0x0000_0C00u32.wrapping_add(0x0000_6000));
    }

    #[test]
    fn rejects_joint_stereo_mode() {
        let layout = Atrac3Layout {
            codec_mode: 2,
            key_seed: 0,
        };
        assert!(matches!(
            decode_stereo(&[0u8; 192], layout),
            Err(AudioError::Atrac3UnsupportedMode(2))
        ));
    }
}
