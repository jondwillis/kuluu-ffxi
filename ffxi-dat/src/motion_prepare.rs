//! The two rewrites the client applies to a motion file as it loads it, chosen
//! by the file id (docs/charts/world-render-motion-variants.md, "Motion file
//! rewrite pose").

use std::collections::HashSet;
use std::ops::RangeInclusive;

use crate::datid::DatId;
use crate::kind::ChunkKind;
use crate::le_read::{read_u16_le_zero_fill, read_u32_le_zero_fill};
use crate::skel_anim::SkeletonAnimation;

/// The elemental model files, models 8-15 and 436-443 and models 8-15 of the
/// second bank. Their layered clips mark the joints they do not move.
pub const MARKED_MODEL_FILES: [RangeInclusive<u32>; 3] =
    [1308..=1315, 1736..=1743, 39_283..=39_290];

/// The Megalith Throw and Crag Throw motion files.
pub const RESCALED_FILES: [u32; 3] = [49_442, 49_449, 50_189];

const AUTHORED_SCALE: f32 = 10.5;
const DRAWN_SCALE: f32 = -5.5;
/// The clips the marker rewrite reads, by the last two characters of the name.
const MARKED_CLIP_ENDS: [[u8; 2]; 3] = [*b"l1", *b"m1", *b"p1"];

const JOINTS_AT: usize = 2;
const FRAMES_AT: usize = 4;
const POOL_START: usize = 10;
const RECORD_LEN: usize = 84;
const ROTATION_AT: usize = 4;
const TRANSLATION_AT: usize = 36;
const SCALE_AT: usize = 60;
const OFFSET_MASK: u32 = 0x7fff_ffff;

/// Whether the client rewrites any clip of this file.
pub fn rewrites_file(file_id: u32) -> bool {
    RESCALED_FILES.contains(&file_id) || MARKED_MODEL_FILES.iter().any(|r| r.contains(&file_id))
}

/// Rewrite the clips decoded from the file `file_id`, whose bytes are `dat`.
/// Each clip is read against the first motion chunk of its name. A second call
/// changes nothing.
pub fn prepare_clips(file_id: u32, dat: &[u8], clips: &mut [SkeletonAnimation]) {
    if !rewrites_file(file_id) {
        return;
    }
    let mut seen = HashSet::new();
    for chunk in crate::chunk::walk(dat).flatten() {
        if chunk.kind != ChunkKind::AnimMo2 as u8 {
            continue;
        }
        let id = DatId::from_name(&chunk.name);
        if !seen.insert(id) {
            continue;
        }
        for clip in clips.iter_mut().filter(|clip| clip.id == id) {
            prepare(file_id, chunk.data, clip);
        }
    }
}

/// One channel of a joint record as the file stores it.
struct Channel<'a> {
    data: &'a [u8],
    offset: u32,
    constant: f32,
}

impl<'a> Channel<'a> {
    /// Channel `axis` of the `width` channels whose offset words start at `at`.
    fn read(data: &'a [u8], at: usize, width: usize, axis: usize) -> Self {
        Self {
            data,
            offset: read_u32_le_zero_fill(data, at + axis * 4) & OFFSET_MASK,
            constant: f32::from_bits(read_u32_le_zero_fill(data, at + (width + axis) * 4)),
        }
    }

    /// The stored key values the client reads, which leave out the last key.
    /// `None` for a constant channel.
    fn keys(&self, frames: usize) -> Option<impl Iterator<Item = f32> + use<'a>> {
        let data = self.data;
        let base = (self.offset != 0)
            .then(|| POOL_START.saturating_add((self.offset as usize).saturating_mul(4)))?;
        Some(
            (0..frames.saturating_sub(1)).map(move |f| {
                f32::from_bits(read_u32_le_zero_fill(data, base.saturating_add(f * 4)))
            }),
        )
    }
}

/// Rewrite one clip from its motion chunk payload.
pub fn prepare(file_id: u32, data: &[u8], clip: &mut SkeletonAnimation) {
    let rescaled = RESCALED_FILES.contains(&file_id);
    let marked = MARKED_MODEL_FILES.iter().any(|r| r.contains(&file_id))
        && MARKED_CLIP_ENDS.contains(&[clip.id.0[2], clip.id.0[3]]);
    if !rescaled && !marked {
        return;
    }
    let joints = usize::from(read_u16_le_zero_fill(data, JOINTS_AT));
    let frames = usize::from(read_u16_le_zero_fill(data, FRAMES_AT));
    for record in 0..joints {
        let at = POOL_START + record * RECORD_LEN;
        if at + RECORD_LEN > data.len() {
            break;
        }
        let joint = read_u32_le_zero_fill(data, at);
        if !clip.key_frame_sets.contains_key(&joint) {
            continue;
        }
        if rescaled {
            rescale(data, at, frames, joint, clip);
        } else if stays_put(data, at, frames) {
            clip.channel_markers.entry(joint).or_default().translation[0] = true;
        }
    }
}

/// Every scale value of 10.5 becomes -5.5. A keyed channel keeps its last key.
fn rescale(data: &[u8], at: usize, frames: usize, joint: u32, clip: &mut SkeletonAnimation) {
    let Some(set) = clip.key_frame_sets.get_mut(&joint) else {
        return;
    };
    for axis in 0..3 {
        let channel = Channel::read(data, at + SCALE_AT, 3, axis);
        let rewritten = if channel.offset == 0 {
            set.len()
        } else {
            frames.saturating_sub(1)
        };
        for frame in set.iter_mut().take(rewritten) {
            if frame.scale[axis] == AUTHORED_SCALE {
                frame.scale[axis] = DRAWN_SCALE;
            }
        }
    }
}

/// Whether the joint has no x, y or z rotation and no keyed translation. A
/// constant translation is not read.
fn stays_put(data: &[u8], at: usize, frames: usize) -> bool {
    let unrotated = (0..3).all(|axis| {
        let channel = Channel::read(data, at + ROTATION_AT, 4, axis);
        match channel.keys(frames) {
            Some(mut keys) => keys.all(|v| v == 0.0),
            None => channel.constant == 0.0,
        }
    });
    unrotated
        && (0..3).all(|axis| {
            Channel::read(data, at + TRANSLATION_AT, 3, axis)
                .keys(frames)
                .is_none_or(|mut keys| keys.all(|v| v == 0.0))
        })
}

#[cfg(test)]
mod tests;
