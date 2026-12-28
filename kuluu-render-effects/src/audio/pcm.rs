//! Decoded PCM and the rodio source that plays it.

use std::num::NonZero;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use bevy::asset::Asset;
use bevy::audio::{Decodable, Source as RodioSource};
use bevy::reflect::TypePath;
use ffxi_audio::DecodedAudio;

use super::EarGains;

#[derive(Asset, Debug, Clone, TypePath)]
pub struct PcmAudio {
    pub samples: std::sync::Arc<[f32]>,
    pub sample_rate: u32,
    pub channels: u16,
    pub loop_start_sample: Option<usize>,

    pub loop_count: Option<Arc<AtomicU64>>,

    /// The sample index playback starts at.
    pub start_sample: usize,

    /// Where a playing source writes the index of the next sample it decodes.
    pub cursor: Option<Arc<AtomicUsize>>,

    /// Gains of a panned cue. A mono file plays as stereo when set.
    pub ear_gains: Option<EarGains>,
}

impl PcmAudio {
    pub fn from_decoded(d: DecodedAudio) -> Self {
        let channels = d.channels as usize;

        let loop_start_sample = d.loop_start_sample.map(|frame| frame as usize * channels);
        Self {
            samples: d.samples.into(),
            sample_rate: d.sample_rate as u32,
            channels: d.channels as u16,
            loop_start_sample,
            loop_count: None,
            start_sample: 0,
            cursor: None,
            ear_gains: None,
        }
    }

    /// Starts playback at a sample index a cursor reported, on its frame boundary.
    pub fn starting_at_sample(mut self, sample: usize) -> Self {
        let channels = usize::from(self.channels.max(1));
        self.start_sample = sample.min(self.samples.len()) / channels * channels;
        self
    }

    /// Makes every source of this sound write its position to `cursor`.
    pub fn with_cursor(mut self, cursor: Arc<AtomicUsize>) -> Self {
        cursor.store(self.start_sample, Ordering::Relaxed);
        self.cursor = Some(cursor);
        self
    }

    /// Starts playback `secs` past the start sample, with its loops counted in.
    pub fn starting_after(mut self, secs: f32) -> Self {
        let channels = usize::from(self.channels.max(1));
        let elapsed =
            self.start_sample + (secs.max(0.0) * self.sample_rate as f32) as usize * channels;
        self.start_sample = match self.loop_start_sample {
            Some(start) if elapsed >= self.samples.len() && start < self.samples.len() => {
                start + (elapsed - start) % (self.samples.len() - start)
            }
            _ => elapsed.min(self.samples.len()),
        };
        self
    }

    pub fn with_loop(mut self, loop_start_sample: Option<usize>) -> Self {
        self.loop_start_sample = loop_start_sample;
        self
    }

    pub fn with_loop_counter(mut self, counter: Arc<AtomicU64>) -> Self {
        self.loop_count = Some(counter);
        self
    }

    /// A copy that shares the samples and plays through the given per-ear gains.
    pub fn panned(&self, ear_gains: EarGains) -> Self {
        Self {
            ear_gains: Some(ear_gains),
            ..self.clone()
        }
    }
}

pub struct PcmSource {
    samples: std::sync::Arc<[f32]>,
    sample_rate: u32,
    channels: u16,
    pos: usize,
    loop_start_sample: Option<usize>,
    loop_count: Option<Arc<AtomicU64>>,
    cursor: Option<Arc<AtomicUsize>>,
    ear_gains: Option<EarGains>,
    // The right-ear sample of an upmixed mono frame, emitted after its left-ear sample.
    pending_right: Option<f32>,
}

impl PcmSource {
    fn upmixes_mono(&self) -> bool {
        self.ear_gains.is_some() && self.channels == 1
    }

    fn output_channels(&self) -> u16 {
        if self.upmixes_mono() {
            2
        } else {
            self.channels
        }
    }
}

impl Iterator for PcmSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.pending_right.take() {
            return Some(right);
        }
        let channel = if self.channels == 0 {
            0
        } else {
            self.pos % self.channels as usize
        };
        let s = self.next_source_sample()?;
        match self.ear_gains.as_ref().map(EarGains::get) {
            Some([left, right]) if self.channels == 1 => {
                self.pending_right = Some(s * right);
                Some(s * left)
            }
            Some(gains) if self.channels == 2 => Some(s * gains[channel]),
            _ => Some(s),
        }
    }
}

impl PcmSource {
    fn next_source_sample(&mut self) -> Option<f32> {
        if self.pos >= self.samples.len() {
            let loop_to = self.loop_start_sample?;

            if loop_to >= self.samples.len() {
                return None;
            }
            self.pos = loop_to;
            if let Some(c) = &self.loop_count {
                c.fetch_add(1, Ordering::Relaxed);
            }
        }
        let s = self.samples[self.pos];
        self.pos += 1;
        if let Some(cursor) = &self.cursor {
            cursor.store(self.pos, Ordering::Relaxed);
        }
        Some(s)
    }
}

impl RodioSource for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        let left = self.samples.len().saturating_sub(self.pos);
        let pending = usize::from(self.pending_right.is_some());
        Some(if self.upmixes_mono() {
            left * 2 + pending
        } else {
            left
        })
    }
    // rodio 0.22 requires NonZero channel/rate; ffxi-audio decoders can in
    // principle emit 0 for a corrupt container, so clamp rather than panic.
    fn channels(&self) -> NonZero<u16> {
        NonZero::new(self.output_channels()).unwrap_or(NonZero::<u16>::MIN)
    }
    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(self.sample_rate).unwrap_or(NonZero::<u32>::MIN)
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        if self.loop_start_sample.is_some() {
            return None;
        }
        if self.channels == 0 || self.sample_rate == 0 {
            return None;
        }
        let frames = self.samples.len() / self.channels as usize;
        Some(std::time::Duration::from_secs_f32(
            frames as f32 / self.sample_rate as f32,
        ))
    }
}

impl Decodable for PcmAudio {
    type Decoder = PcmSource;
    fn decoder(&self) -> Self::Decoder {
        PcmSource {
            samples: self.samples.clone(),
            sample_rate: self.sample_rate,
            channels: self.channels,
            pos: self.start_sample,
            loop_start_sample: self.loop_start_sample,
            loop_count: self.loop_count.clone(),
            cursor: self.cursor.clone(),
            ear_gains: self.ear_gains.clone(),
            pending_right: None,
        }
    }
}
