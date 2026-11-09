use std::collections::HashMap;

use crate::datid::DatId;

const POOL_START: usize = 10;

#[derive(Debug, Clone, Copy)]
pub struct KeyFrameTransform {
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for KeyFrameTransform {
    fn default() -> Self {
        KeyFrameTransform {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

/// Per-component sampling markers, independent of decoded channel values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JointChannelMarkers {
    pub rotation: [bool; 4],
    pub translation: [bool; 3],
    pub scale: [bool; 3],
}

#[derive(Debug, Clone)]
pub struct SkeletonAnimation {
    pub id: DatId,
    pub num_joints: usize,
    pub num_frames: usize,
    pub key_frame_duration: f32,
    pub key_frame_sets: HashMap<u32, Vec<KeyFrameTransform>>,
    pub channel_markers: HashMap<u32, JointChannelMarkers>,
}

impl SkeletonAnimation {
    pub fn joint_markers(&self, joint: u32) -> JointChannelMarkers {
        self.channel_markers
            .get(&joint)
            .copied()
            .unwrap_or_default()
    }

    pub fn get_joint_transform(&self, joint: u32, frame: f32) -> Option<KeyFrameTransform> {
        self.get_joint_transform_at_key(joint, frame * self.key_frame_duration)
    }

    /// Samples an existing key clock without converting through context time.
    /// Terminal clamping remains the same as context-time sampling.
    /// Returns `None` when the declared key storage is empty or incomplete.
    pub fn get_joint_transform_at_key(&self, joint: u32, scaled: f32) -> Option<KeyFrameTransform> {
        let set = self.key_frame_sets.get(&joint)?;
        let last_index = self.num_frames.checked_sub(1)?;
        let last = set.get(last_index)?;
        if scaled >= (self.num_frames as f32) - 1.0 {
            return Some(*last);
        }

        let lower = scaled.floor() as usize;
        let delta = scaled - lower as f32;
        Some(interpolate(
            set.get(lower)?,
            set.get(lower.checked_add(1)?)?,
            delta,
        ))
    }

    pub fn length_in_frames(&self) -> f32 {
        let n = (self.num_frames as i64 - 1).max(1) as f32;
        n / self.key_frame_duration
    }
}

/// Interpolates raw quaternion records along the shortest side without normalizing their magnitude.
///
/// Full weight copies the incoming record, including its sign. Pose consumers normalize after layer composition.
pub fn interpolate_rotation_raw(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    if t == 1.0 {
        return b;
    }
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let r = if dot < 0.0 { b.map(|c| -c) } else { b };
    let inv = 1.0 - t;
    [
        a[0] * inv + r[0] * t,
        a[1] * inv + r[1] * t,
        a[2] * inv + r[2] * t,
        a[3] * inv + r[3] * t,
    ]
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let inv = 1.0 - t;
    [
        a[0] * inv + b[0] * t,
        a[1] * inv + b[1] * t,
        a[2] * inv + b[2] * t,
    ]
}

fn interpolate(a: &KeyFrameTransform, b: &KeyFrameTransform, delta: f32) -> KeyFrameTransform {
    KeyFrameTransform {
        rotation: interpolate_rotation_raw(a.rotation, b.rotation, delta),
        translation: lerp3(a.translation, b.translation, delta),
        scale: lerp3(a.scale, b.scale, delta),
    }
}

fn read_u16(data: &[u8], off: usize) -> u16 {
    let b = |i: usize| data.get(off + i).copied().unwrap_or(0);
    u16::from_le_bytes([b(0), b(1)])
}

fn read_i32(data: &[u8], off: usize) -> i32 {
    let b = |i: usize| data.get(off + i).copied().unwrap_or(0);
    i32::from_le_bytes([b(0), b(1), b(2), b(3)])
}

fn read_u32(data: &[u8], off: usize) -> u32 {
    let b = |i: usize| data.get(off + i).copied().unwrap_or(0);
    u32::from_le_bytes([b(0), b(1), b(2), b(3)])
}

fn read_f32(data: &[u8], off: usize) -> f32 {
    f32::from_bits(read_u32(data, off))
}

enum Sequence {
    Const(f32),
    Frames(Vec<f32>),
}

impl Sequence {
    fn value(&self, frame: usize) -> f32 {
        match self {
            Sequence::Const(v) => *v,
            Sequence::Frames(v) => v[frame],
        }
    }
}

#[derive(Clone, Copy)]
enum MarkedZero {
    Constant,
    Pool,
}

fn read_sequences(
    data: &[u8],
    pos: &mut usize,
    amount: usize,
    num_frames: usize,
    marked_zero: MarkedZero,
) -> Option<(Vec<Sequence>, Vec<bool>)> {
    let mut offsets = Vec::with_capacity(amount);
    for _ in 0..amount {
        offsets.push(read_i32(data, *pos) as u32);
        *pos += 4;
    }
    let mut consts = Vec::with_capacity(amount);
    for _ in 0..amount {
        consts.push(read_f32(data, *pos) % 10_000.0);
        *pos += 4;
    }

    let markers: Vec<_> = offsets
        .iter()
        .map(|offset| offset & 0x80000000 != 0)
        .collect();
    let mut seqs = Vec::with_capacity(amount);
    for i in 0..amount {
        let index = (offsets[i] & 0x7fffffff) as usize;
        let inline = offsets[i] == 0 || (index == 0 && matches!(marked_zero, MarkedZero::Constant));
        if inline {
            seqs.push(Sequence::Const(consts[i]));
        } else {
            let base = index.checked_mul(4)?.checked_add(POOL_START)?;
            // Preserve rejection of malformed marked references instead of manufacturing missing samples.
            if markers[i]
                && base
                    .checked_add(num_frames * 4)
                    .is_none_or(|end| end > data.len())
            {
                return None;
            }
            let mut frames = Vec::with_capacity(num_frames);
            for f in 0..num_frames {
                frames.push(read_f32(data, base + f * 4));
            }
            seqs.push(Sequence::Frames(frames));
        }
    }
    Some((seqs, markers))
}

pub fn parse(id: DatId, data: &[u8]) -> SkeletonAnimation {
    if data.len() < POOL_START {
        return SkeletonAnimation {
            id,
            num_joints: 0,
            num_frames: 0,
            key_frame_duration: 0.0,
            channel_markers: Default::default(),
            key_frame_sets: HashMap::new(),
        };
    }

    let _unk0 = read_u16(data, 0);
    let num_joints = read_u16(data, 2) as usize;
    let num_frames = read_u16(data, 4) as usize;
    let key_frame_duration = read_f32(data, 6);

    let mut pos = POOL_START;
    let mut key_frame_sets: HashMap<u32, Vec<KeyFrameTransform>> = HashMap::new();
    let mut channel_markers = HashMap::new();

    for _ in 0..num_joints {
        let joint_index = read_u32(data, pos);
        pos += 4;

        let rotation = read_sequences(data, &mut pos, 4, num_frames, MarkedZero::Constant);
        let translation = read_sequences(data, &mut pos, 3, num_frames, MarkedZero::Constant);
        let scale = read_sequences(data, &mut pos, 3, num_frames, MarkedZero::Pool).map(
            |(mut channels, markers)| {
                // Retain the native constant-zero scale fallback until installed admission and composition are qualified.
                // Removing it previously collapsed Hume joint 89 and its descendants during locomotion.
                // Original zero-scale sampling differs; see kuluu-next-djvk for the remaining runtime comparison.
                // Animated scales retain their authored values.
                for channel in &mut channels {
                    if let Sequence::Const(value) = channel {
                        if *value == 0.0 {
                            *value = 1.0;
                        }
                    }
                }
                (channels, markers)
            },
        );

        let (Some((rotation, rmarkers)), Some((translation, tmarkers)), Some((scale, smarkers))) =
            (rotation, translation, scale)
        else {
            continue;
        };

        let markers = JointChannelMarkers {
            rotation: rmarkers.try_into().unwrap(),
            translation: tmarkers.try_into().unwrap(),
            scale: smarkers.try_into().unwrap(),
        };
        if markers != JointChannelMarkers::default() {
            channel_markers.insert(joint_index, markers);
        } else {
            channel_markers.remove(&joint_index);
        }
        let mut frames = Vec::with_capacity(num_frames);
        for f in 0..num_frames {
            frames.push(KeyFrameTransform {
                rotation: [
                    rotation[0].value(f),
                    rotation[1].value(f),
                    rotation[2].value(f),
                    rotation[3].value(f),
                ],
                translation: [
                    translation[0].value(f),
                    translation[1].value(f),
                    translation[2].value(f),
                ],
                scale: [scale[0].value(f), scale[1].value(f), scale[2].value(f)],
            });
        }
        key_frame_sets.insert(joint_index, frames);
    }

    SkeletonAnimation {
        id,
        num_joints,
        num_frames,
        key_frame_duration,
        key_frame_sets,
        channel_markers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pi32(buf: &mut Vec<u8>, v: i32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn pf(buf: &mut Vec<u8>, v: f32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn pu16(buf: &mut Vec<u8>, v: u16) {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn pu32(buf: &mut Vec<u8>, v: u32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn build_anim(num_frames: u16, duration: f32) -> Vec<u8> {
        let mut b = Vec::new();
        pu16(&mut b, 0);
        pu16(&mut b, 1);
        pu16(&mut b, num_frames);
        pf(&mut b, duration);

        pu32(&mut b, 0);

        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 1.0);

        let pool_byte = 94usize;
        let pool_index = ((pool_byte - POOL_START) / 4) as i32;
        pi32(&mut b, pool_index);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pf(&mut b, 0.0);
        pf(&mut b, 5.0);
        pf(&mut b, 7.0);

        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pf(&mut b, 1.0);
        pf(&mut b, 1.0);
        pf(&mut b, 1.0);

        b.resize(pool_byte, 0);

        for f in 0..num_frames {
            pf(&mut b, f as f32 * 10.0);
        }
        b
    }

    #[test]
    fn sampling_rejects_zero_declared_frames() {
        let mut anim = parse(DatId::from_str("idl0"), &build_anim(3, 2.0));
        anim.num_frames = 0;
        assert!(anim.get_joint_transform_at_key(0, 0.0).is_none());
        assert!(anim.get_joint_transform(0, 0.0).is_none());
    }

    #[test]
    fn sampling_rejects_truncated_declared_keys() {
        for declared in [1, 2, 3] {
            for stored in 0..declared {
                let mut anim = parse(DatId::from_str("idl0"), &build_anim(3, 2.0));
                anim.num_frames = declared;
                anim.key_frame_sets.get_mut(&0).unwrap().truncate(stored);
                for key in [0.0, 0.5, 1.0, 2.0, 100.0] {
                    assert!(anim.get_joint_transform_at_key(0, key).is_none());
                    assert!(anim.get_joint_transform(0, key / 2.0).is_none());
                }
            }
        }
    }

    #[test]
    fn sampling_preserves_complete_single_and_multiple_key_storage() {
        for count in [1, 3] {
            let anim = parse(DatId::from_str("idl0"), &build_anim(count, 2.0));
            for (key, x) in [(0.0, 0.0), (0.5, 5.0), (1.5, 15.0), (100.0, 20.0)] {
                let expected = if count == 1 { 0.0 } else { x };
                for sample in [
                    anim.get_joint_transform_at_key(0, key),
                    anim.get_joint_transform(0, key / 2.0),
                ] {
                    let sample = sample.unwrap();
                    assert_eq!(sample.translation, [expected, 5.0, 7.0]);
                    assert_eq!(sample.rotation, [0.0, 0.0, 0.0, 1.0]);
                    assert_eq!(sample.scale, [1.0; 3]);
                }
            }
            assert!(anim.get_joint_transform_at_key(1, 0.0).is_none());
        }
    }

    #[test]
    fn const_and_sequence_channels() {
        let b = build_anim(3, 1.0);
        let anim = parse(DatId::from_str("idl0"), &b);
        assert_eq!(anim.num_frames, 3);
        let set = anim.key_frame_sets.get(&0).unwrap();
        assert_eq!(set.len(), 3);

        assert_eq!(set[0].rotation, [0.0, 0.0, 0.0, 1.0]);

        assert_eq!(set[0].translation, [0.0, 5.0, 7.0]);
        assert_eq!(set[1].translation, [10.0, 5.0, 7.0]);
        assert_eq!(set[2].translation, [20.0, 5.0, 7.0]);

        assert_eq!(set[0].scale, [1.0, 1.0, 1.0]);
    }

    /// One joint, translation as constants (so the layout is fixed at 94 bytes), and a caller-chosen scale
    /// channel setup; an optional two-frame array for X sits in the pool right after the entry.
    fn anim_scale_case(
        scale_offsets: [i32; 3],
        scale_consts: [f32; 3],
        x_array: Option<[f32; 2]>,
    ) -> Vec<u8> {
        let mut b = Vec::new();
        pu16(&mut b, 0);
        pu16(&mut b, 1);
        pu16(&mut b, 2); // num_frames
        pf(&mut b, 1.0); // key_frame_duration

        pu32(&mut b, 7); // joint index

        for _ in 0..4 {
            pi32(&mut b, 0); // rotation: constant-only
        }
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 1.0);

        for _ in 0..3 {
            pi32(&mut b, 0); // translation: constant-only
        }
        pf(&mut b, 0.0); // authored zero — must stay zero (the rule is scale-only)
        pf(&mut b, 5.0);
        pf(&mut b, 7.0);

        for o in scale_offsets {
            pi32(&mut b, o);
        }
        for c in scale_consts {
            pf(&mut b, c);
        }
        assert_eq!(b.len(), POOL_START + 4 + 32 + 24 + 24);
        if let Some([a, c]) = x_array {
            pf(&mut b, a);
            pf(&mut b, c);
        } else {
            b.resize(b.len() + 8, 0);
        }
        b
    }

    /// A scale channel that is constant-only and zero is an unwritten channel: the shipped Hume skeleton's
    /// joint 89 is keyed that way by `idl1`/`wlk1`/`mvl1`/`mvr1`, and applying the literal zeros collapsed that
    /// bone's basis to nothing (upper body vanishing whenever a locomotion clip owned it). Other clips carry
    /// constant (1,1,1), so this is about reading "unused" correctly, not about missing data.
    #[test]
    fn zero_scale_constants_read_as_identity() {
        let anim = parse(
            DatId::from_str("wlk1"),
            &anim_scale_case([0, 0, 0], [0.0, 0.0, 0.0], None),
        );
        let set = anim.key_frame_sets.get(&7).unwrap();
        assert_eq!(set[0].scale, [1.0, 1.0, 1.0]);
        // Scoped to scale: an authored zero translation constant is real data and stays zero.
        assert_eq!(set[0].translation, [0.0, 5.0, 7.0]);

        let ones = parse(
            DatId::from_str("cm00"),
            &anim_scale_case([0, 0, 0], [1.0, 1.0, 1.0], None),
        );
        assert_eq!(
            ones.key_frame_sets.get(&7).unwrap()[0].scale,
            [1.0, 1.0, 1.0]
        );
    }

    /// Only constant-only channels get that treatment: a key array is authored motion, whatever it contains
    /// (shipped clips animate scale from -0.033 to 1.31).
    #[test]
    fn animated_scale_channels_keep_their_values() {
        let pool_index = ((POOL_START + 4 + 32 + 24 + 24 - POOL_START) / 4) as i32;
        let anim = parse(
            DatId::from_str("gh01"),
            &anim_scale_case([pool_index, 0, 0], [0.0, 0.0, 0.0], Some([-0.5, 2.0])),
        );
        let set = anim.key_frame_sets.get(&7).unwrap();
        assert_eq!((set[0].scale[0], set[1].scale[0]), (-0.5, 2.0));
        assert_eq!(set[0].scale[1], 1.0);
        assert_eq!(set[1].scale[2], 1.0);
    }

    #[test]
    fn out_of_range_marked_reference_skips_joint() {
        let mut b = Vec::new();
        pu16(&mut b, 0);
        pu16(&mut b, 1);
        pu16(&mut b, 2);
        pf(&mut b, 1.0);
        pu32(&mut b, 0);

        pi32(&mut b, -1);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 1.0);

        for _ in 0..6 {
            pi32(&mut b, 0);
        }
        for _ in 0..6 {
            pf(&mut b, 0.0);
        }
        let anim = parse(DatId::from_str("idl0"), &b);
        assert!(anim.key_frame_sets.is_empty());
    }

    #[test]
    fn const_value_modulo_10000() {
        let mut b = Vec::new();
        pu16(&mut b, 0);
        pu16(&mut b, 1);
        pu16(&mut b, 1);
        pf(&mut b, 1.0);
        pu32(&mut b, 0);

        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pi32(&mut b, 0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 0.0);
        pf(&mut b, 10005.0);
        for _ in 0..6 {
            pi32(&mut b, 0);
        }
        for _ in 0..6 {
            pf(&mut b, 0.0);
        }
        let anim = parse(DatId::from_str("idl0"), &b);
        let set = anim.key_frame_sets.get(&0).unwrap();
        assert!((set[0].rotation[3] - 5.0).abs() < 1e-4);
    }

    #[test]
    fn interpolate_endpoints_and_midpoint() {
        let a = KeyFrameTransform {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        };
        let b = KeyFrameTransform {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [10.0, 0.0, 0.0],
            scale: [3.0, 1.0, 1.0],
        };
        let at0 = interpolate(&a, &b, 0.0);
        assert_eq!(at0.translation, [0.0, 0.0, 0.0]);
        let at1 = interpolate(&a, &b, 1.0);
        assert!((at1.translation[0] - 10.0).abs() < 1e-5);
        let mid = interpolate(&a, &b, 0.5);
        assert!((mid.translation[0] - 5.0).abs() < 1e-5);
        assert!((mid.scale[0] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn authored_quaternion_sampling_preserves_raw_records() {
        let mut anim = SkeletonAnimation {
            id: DatId::from_str("raw0"),
            num_joints: 1,
            num_frames: 2,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: HashMap::from([(
                0,
                vec![
                    KeyFrameTransform::default(),
                    KeyFrameTransform {
                        rotation: [1.0, 0.0, 0.0, 0.0],
                        ..Default::default()
                    },
                ],
            )]),
        };
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert_eq!(
                anim.get_joint_transform(0, t).unwrap().rotation,
                [t, 0.0, 0.0, 1.0 - t]
            );
        }
        anim.key_frame_sets.get_mut(&0).unwrap()[1].rotation = [0.0, 0.0, 0.0, -1.0];
        for t in [0.0, 0.25, 0.5, 0.75] {
            assert_eq!(
                anim.get_joint_transform(0, t).unwrap().rotation,
                [0.0, 0.0, 0.0, 1.0]
            );
        }
        assert_eq!(
            anim.get_joint_transform(0, 1.0).unwrap().rotation,
            [0.0, 0.0, 0.0, -1.0]
        );
    }

    #[test]
    fn raw_rotation_does_not_invent_validity_for_invalid_records() {
        assert_eq!(interpolate_rotation_raw([0.0; 4], [0.0; 4], 0.5), [0.0; 4]);
        let invalid =
            interpolate_rotation_raw([f32::NAN, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0], 0.5);
        assert!(invalid[0].is_nan());
        assert_eq!(
            interpolate_rotation_raw([f32::NAN; 4], [1.0, 0.0, 0.0, 0.0], 1.0),
            [1.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn clamps_at_and_after_last_frame() {
        let b = build_anim(3, 1.0);
        let anim = parse(DatId::from_str("idl0"), &b);

        let t = anim.get_joint_transform(0, 5.0).unwrap();
        assert_eq!(t.translation[0], 20.0);

        let t2 = anim.get_joint_transform(0, 2.0).unwrap();
        assert_eq!(t2.translation[0], 20.0);

        let t3 = anim.get_joint_transform(0, 0.5).unwrap();
        assert!((t3.translation[0] - 5.0).abs() < 1e-4);

        assert!(anim.get_joint_transform(99, 0.0).is_none());
    }

    #[test]
    fn length_in_frames() {
        let b = build_anim(5, 2.0);
        let anim = parse(DatId::from_str("idl0"), &b);

        assert!((anim.length_in_frames() - 2.0).abs() < 1e-5);
    }
    #[test]
    fn signed_rotation_records_survive_until_role_selection() {
        let mut bytes = build_anim(2, 1.0);
        bytes[14..18].copy_from_slice(&0x80000000u32.to_le_bytes());
        let clip = parse(DatId::from_str("idl0"), &bytes);
        assert!(clip.key_frame_sets.contains_key(&0));
    }
}
