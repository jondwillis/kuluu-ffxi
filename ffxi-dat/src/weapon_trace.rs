//! The weapon trace resource (kind `0x54`): the two edges of the ribbon that follows a blade.
//!
//! The layout is in docs/charts/effects-stages-and-commands-ignored.md. All 4857 trace
//! resources of game 30261102_0 follow it.

use crate::le_read::{read_u16_le, read_u32_le};

const SAMPLE_COUNT_OFFSET: usize = 0x00;
const SAMPLE_RATE_OFFSET: usize = 0x01;
const SCALE_OFFSET: usize = 0x04;
const START_FRAME_OFFSET: usize = 0x10;
const MOTION_FRAMES_OFFSET: usize = 0x12;
const EDGE_TABLE_OFFSET: usize = 0x14;
/// Four `i16` for each point. The reference does not read the fourth.
const POINT_LEN: usize = 8;

/// The point of each edge at one sample, in the axes of the skeleton reference it hangs from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceSample {
    /// The edge that takes the first colour of the stage. It lies toward the tip of the blade.
    pub outer: [f32; 3],
    pub inner: [f32; 3],
}

/// A blade path. Its frames count at 30 for each second of the authored motion.
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponTrace {
    samples_per_second: u8,
    start_frame: u8,
    motion_frames: u8,
    pub samples: Vec<TraceSample>,
}

impl WeaponTrace {
    const FRAMES_PER_SECOND: f32 = 30.0;

    /// Panics when `samples_per_second` is 0, which [`Self::parse`] refuses.
    pub fn new(
        samples_per_second: u8,
        start_frame: u8,
        motion_frames: u8,
        samples: Vec<TraceSample>,
    ) -> Self {
        assert_ne!(samples_per_second, 0, "a trace without a sample rate");
        Self {
            samples_per_second,
            start_frame,
            motion_frames,
            samples,
        }
    }

    /// `None` for a chunk that holds no whole trace.
    pub fn parse(body: &[u8]) -> Option<Self> {
        let count = usize::from(*body.get(SAMPLE_COUNT_OFFSET)?);
        let samples_per_second = *body.get(SAMPLE_RATE_OFFSET)?;
        if count == 0 || samples_per_second == 0 {
            return None;
        }
        let mut scale = [0.0; 3];
        for (axis, value) in scale.iter_mut().enumerate() {
            *value = f32::from_bits(read_u32_le(body, SCALE_OFFSET + axis * 4)?);
        }
        let edge = |slot: usize| {
            let start = read_u32_le(body, EDGE_TABLE_OFFSET + slot * 4)?;
            usize::try_from(start).ok()
        };
        let (outer, inner) = (edge(0)?, edge(1)?);
        let point = |edge: usize, sample: usize| {
            let start = edge.checked_add(sample * POINT_LEN)?;
            let mut at = [0.0; 3];
            for (axis, value) in at.iter_mut().enumerate() {
                let raw = read_u16_le(body, start.checked_add(axis * 2)?)?;
                *value = f32::from(raw.cast_signed()) * scale[axis];
            }
            at.iter().all(|value| value.is_finite()).then_some(at)
        };
        let samples = (0..count)
            .map(|sample| {
                Some(TraceSample {
                    outer: point(outer, sample)?,
                    inner: point(inner, sample)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self::new(
            samples_per_second,
            *body.get(START_FRAME_OFFSET)?,
            *body.get(MOTION_FRAMES_OFFSET)?,
            samples,
        ))
    }

    /// The motion frame of sample `index`. An index past the last sample continues the series.
    pub fn sample_frame(&self, index: usize) -> f32 {
        let step = Self::FRAMES_PER_SECOND / f32::from(self.samples_per_second);
        f32::from(self.start_frame) + index as f32 * step
    }

    /// The length of the motion that the path was taken from.
    pub fn motion_frames(&self) -> f32 {
        f32::from(self.motion_frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER_LEN: usize = 0x20;

    /// A synthetic chunk of the shipped layout with scale 0.5.
    fn chunk(rate: u8, outer: &[[i16; 3]], inner: &[[i16; 3]]) -> Vec<u8> {
        let mut body = vec![0u8; HEADER_LEN];
        body[SAMPLE_COUNT_OFFSET] = outer.len() as u8;
        body[SAMPLE_RATE_OFFSET] = rate;
        for axis in 0..3 {
            let at = SCALE_OFFSET + axis * 4;
            body[at..at + 4].copy_from_slice(&0.5f32.to_le_bytes());
        }
        body[START_FRAME_OFFSET] = 14;
        body[MOTION_FRAMES_OFFSET] = 45;
        let inner_start = (HEADER_LEN + outer.len() * POINT_LEN) as u32;
        body[EDGE_TABLE_OFFSET..EDGE_TABLE_OFFSET + 4]
            .copy_from_slice(&(HEADER_LEN as u32).to_le_bytes());
        body[EDGE_TABLE_OFFSET + 4..EDGE_TABLE_OFFSET + 8]
            .copy_from_slice(&inner_start.to_le_bytes());
        for point in outer.iter().chain(inner) {
            for value in point.iter().chain(&[128i16]) {
                body.extend(value.to_le_bytes());
            }
        }
        body
    }

    #[test]
    fn a_chunk_parses_to_its_scaled_edges_and_times() {
        let body = chunk(15, &[[2, -4, 6], [8, 0, 0]], &[[-2, 0, 1], [0, 0, 3]]);
        let trace = WeaponTrace::parse(&body).expect("the chunk parses");
        assert_eq!(
            trace.samples,
            [
                TraceSample {
                    outer: [1.0, -2.0, 3.0],
                    inner: [-1.0, 0.0, 0.5],
                },
                TraceSample {
                    outer: [4.0, 0.0, 0.0],
                    inner: [0.0, 0.0, 1.5],
                },
            ]
        );
        assert_eq!(trace.motion_frames(), 45.0);
        assert_eq!([0, 1, 2].map(|i| trace.sample_frame(i)), [14.0, 16.0, 18.0]);
    }

    #[test]
    fn a_chunk_that_ends_inside_a_point_is_refused() {
        let body = chunk(30, &[[1, 2, 3]], &[[4, 5, 6]]);
        assert!(WeaponTrace::parse(&body).is_some());
        // The fourth value of the last point is not read.
        for length in 0..body.len() - 2 {
            assert_eq!(WeaponTrace::parse(&body[..length]), None, "{length} bytes");
        }
    }

    #[test]
    fn a_chunk_without_samples_or_with_a_wild_offset_is_refused() {
        assert_eq!(WeaponTrace::parse(&chunk(30, &[], &[])), None);
        assert_eq!(WeaponTrace::parse(&chunk(0, &[[1; 3]], &[[2; 3]])), None);
        let mut wild = chunk(30, &[[1; 3]], &[[2; 3]]);
        wild[EDGE_TABLE_OFFSET + 4..EDGE_TABLE_OFFSET + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(WeaponTrace::parse(&wild), None);
        let mut not_finite = chunk(30, &[[1; 3]], &[[2; 3]]);
        not_finite[SCALE_OFFSET..SCALE_OFFSET + 4].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert_eq!(WeaponTrace::parse(&not_finite), None);
    }
}
