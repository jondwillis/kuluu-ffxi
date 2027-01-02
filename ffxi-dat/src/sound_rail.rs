//! The rail of a sound: a line through a zone, such as a river bank, along which the sound
//! follows the listener (chunk kind 0x4A, docs/charts/effects-sound-rail-and-height.md).

use crate::{DatError, Result};

const POINTS_OFFSET: usize = 0x10;
const SEGMENTS_OFFSET: usize = 0x14;
const HEADER_LEN: usize = SEGMENTS_OFFSET + 4;
/// Both tables start with their entry count, padded to this length.
const TABLE_HEADER_LEN: usize = 0x10;
const POINT_LEN: usize = 0x20;
const SEGMENT_LEN: usize = 8;
/// The high byte of a segment's point index holds flags.
const POINT_INDEX_MASK: u32 = 0x00FF_FFFF;

#[derive(Debug, Clone, Copy, PartialEq)]
struct RailPoint {
    position: [f32; 3],
    /// A listener closer than this hears the sound at full volume.
    radius: f32,
}

/// The segments of a rail, in the coordinates of its zone file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundRail {
    segments: Vec<[RailPoint; 2]>,
}

impl SoundRail {
    /// Reads the body of a 0x4A chunk. A segment that names a point outside the table is left out.
    pub fn parse(body: &[u8]) -> Result<Self> {
        need(body, HEADER_LEN)?;
        let points: Vec<RailPoint> = table(body, u32_le(body, POINTS_OFFSET), POINT_LEN)?
            .as_chunks::<POINT_LEN>()
            .0
            .iter()
            .map(|point| RailPoint {
                position: [f32_le(point, 0), f32_le(point, 4), f32_le(point, 8)],
                radius: f32_le(point, 12),
            })
            .collect();
        let point = |record: &[u8], at: usize| {
            let index = (u32_le(record, at) & POINT_INDEX_MASK) as usize;
            points.get(index).copied()
        };
        let segments = table(body, u32_le(body, SEGMENTS_OFFSET), SEGMENT_LEN)?
            .as_chunks::<SEGMENT_LEN>()
            .0
            .iter()
            .filter_map(|segment| Some([point(segment, 0)?, point(segment, 4)?]))
            .collect();
        Ok(Self { segments })
    }

    /// Where the sound is for a listener at `eye`: on the nearest segment, moved to the listener
    /// by the radius there. Inside the radius it is at the listener. `None` without segments.
    pub fn nearest(&self, eye: [f32; 3]) -> Option<[f32; 3]> {
        self.segments
            .iter()
            .map(|segment| offset_to(segment, eye))
            .min_by(|a, b| length(*a).total_cmp(&length(*b)))
            .map(|offset| [0, 1, 2].map(|i| eye[i] + offset[i]))
    }
}

/// The way from the eye to the sound on one segment.
fn offset_to([start, end]: &[RailPoint; 2], eye: [f32; 3]) -> [f32; 3] {
    let along = [0, 1, 2].map(|i| end.position[i] - start.position[i]);
    let from_start = [0, 1, 2].map(|i| eye[i] - start.position[i]);
    let length_squared = dot(along, along);
    if length_squared == 0.0 {
        // The reference applies no radius to a segment without a length.
        return from_start.map(|component| -component);
    }
    let share = (dot(from_start, along) / length_squared).clamp(0.0, 1.0);
    let radius = start.radius + (end.radius - start.radius) * share;
    let offset = [0, 1, 2].map(|i| along[i] * share - from_start[i]);
    let distance = length(offset);
    if distance <= radius {
        return [0.0; 3];
    }
    offset.map(|component| component * ((distance - radius) / distance))
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(v: [f32; 3]) -> f32 {
    dot(v, v).sqrt()
}

fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn f32_le(b: &[u8], off: usize) -> f32 {
    f32::from_bits(u32_le(b, off))
}

/// The entries of the table at `offset`.
fn table(body: &[u8], offset: u32, entry_len: usize) -> Result<&[u8]> {
    let start = (offset as usize).saturating_add(TABLE_HEADER_LEN);
    need(body, start)?;
    let count = u32_le(body, offset as usize) as usize;
    let end = start.saturating_add(count.saturating_mul(entry_len));
    need(body, end)?;
    Ok(&body[start..end])
}

fn need(body: &[u8], needed: usize) -> Result<()> {
    if body.len() < needed {
        return Err(DatError::TruncatedChunk {
            offset: 0,
            needed,
            available: body.len(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(points: &[[f32; 4]], segments: &[[u32; 2]]) -> Vec<u8> {
        const TABLES: usize = 0x20;
        let segments_at = TABLES + TABLE_HEADER_LEN + points.len() * POINT_LEN;
        let mut body = vec![0u8; TABLES];
        body[POINTS_OFFSET..][..4].copy_from_slice(&(TABLES as u32).to_le_bytes());
        body[SEGMENTS_OFFSET..][..4].copy_from_slice(&(segments_at as u32).to_le_bytes());
        body.extend_from_slice(&(points.len() as u32).to_le_bytes());
        body.extend_from_slice(&[0; 12]);
        for point in points {
            for value in point {
                body.extend_from_slice(&value.to_le_bytes());
            }
            body.extend_from_slice(&[0; 16]);
        }
        body.extend_from_slice(&(segments.len() as u32).to_le_bytes());
        body.extend_from_slice(&[0; 12]);
        for segment in segments {
            for index in segment {
                body.extend_from_slice(&index.to_le_bytes());
            }
        }
        body
    }

    fn rail(points: &[[f32; 4]], segments: &[[u32; 2]]) -> SoundRail {
        SoundRail::parse(&body(points, segments)).unwrap()
    }

    #[test]
    fn the_sound_follows_the_listener_along_the_rail_and_stops_at_its_ends() {
        let rail = rail(&[[0.0, 0.0, 0.0, 0.0], [100.0, 0.0, 0.0, 0.0]], &[[0, 1]]);
        let [x, y, z] = rail.nearest([30.0, 0.0, 8.0]).unwrap();
        assert!((x - 30.0).abs() < 1e-4, "{x}");
        assert_eq!([y, z], [0.0, 0.0]);
        assert_eq!(rail.nearest([-20.0, 0.0, 8.0]), Some([0.0, 0.0, 0.0]));
        assert_eq!(rail.nearest([130.0, 5.0, 0.0]), Some([100.0, 0.0, 0.0]));
    }

    #[test]
    fn the_radius_runs_between_the_points_and_brings_the_sound_nearer() {
        let rail = rail(&[[0.0, 0.0, 0.0, 0.0], [100.0, 0.0, 0.0, 20.0]], &[[0, 1]]);
        // Halfway the radius is 10, so 30 yalms away the sound is 20 yalms away.
        assert_eq!(rail.nearest([50.0, 0.0, 30.0]), Some([50.0, 0.0, 10.0]));
        let inside = [50.0, 0.0, 9.0];
        assert_eq!(rail.nearest(inside), Some(inside));
    }

    #[test]
    fn the_nearest_segment_is_the_one_whose_radius_leaves_the_least_distance() {
        let rail = rail(
            &[
                [0.0, 0.0, 10.0, 0.0],
                [100.0, 0.0, 10.0, 0.0],
                [0.0, 0.0, -20.0, 15.0],
                [100.0, 0.0, -20.0, 15.0],
            ],
            &[[0, 1], [2, 3]],
        );
        assert_eq!(rail.nearest([50.0, 0.0, 0.0]), Some([50.0, 0.0, -5.0]));
    }

    #[test]
    fn a_segment_without_a_length_is_its_point() {
        let rail = rail(&[[1.0, 2.0, 3.0, 50.0]], &[[0, 0]]);
        assert_eq!(rail.nearest([1.0, 2.0, 9.0]), Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn the_flags_of_an_index_are_ignored_and_a_wrong_index_drops_its_segment() {
        let points = [[0.0, 0.0, 0.0, 0.0], [10.0, 0.0, 0.0, 0.0]];
        let flagged = rail(&points, &[[0, 0x0100_0001]]);
        assert_eq!(flagged, rail(&points, &[[0, 1], [1, 2]]));
        assert_eq!(rail(&points, &[]).nearest([0.0; 3]), None);
    }

    #[test]
    fn a_table_past_the_end_of_the_chunk_is_an_error() {
        let whole = body(&[[0.0, 0.0, 0.0, 0.0], [10.0, 0.0, 0.0, 0.0]], &[[0, 1]]);
        for len in 0..whole.len() {
            assert!(SoundRail::parse(&whole[..len]).is_err(), "{len} bytes");
        }
        let mut huge = whole;
        huge[POINTS_OFFSET..][..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(SoundRail::parse(&huge).is_err());
    }
}
