//! Creation and update commands that hold plain values rather than a track
//! (docs/charts/effects-stages-and-commands-ignored.md).

use super::f32_le;

pub(super) const SEC2_OPCODE_ATTACH_OFFSETS: u8 = 0x7B;

/// Lights the colour of the new element with the area of the attached actor.
pub(super) const SEC2_OPCODE_ACTOR_LIGHT: u8 = 0x8F;

/// Saves the start position of the element for [`SEC3_OPCODE_TURN_BANK`].
pub(super) const SEC2_OPCODE_TURN_BANK_STORE: u8 = 0x87;
pub(super) const SEC3_OPCODE_TURN_BANK: u8 = 0x64;

pub(super) const SEC3_OPCODE_OCCLUSION_BOX: u8 = 0x53;

/// Reads three consecutive floats at `at`.
pub(super) fn vec3_le(body: &[u8], at: usize) -> [f32; 3] {
    std::array::from_fn(|axis| f32_le(body, at + axis * size_of::<f32>()))
}

/// How far the end points of a two-point attach mode lie from their body points, in DAT axes
/// turned by the facing of each point's own actor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttachOffsets {
    /// For the point on the source actor, in both directions of the span.
    pub source: [f32; 3],
    pub target: [f32; 3],
}

impl AttachOffsets {
    pub(super) const LEN: usize = 2 * size_of::<[f32; 3]>();

    pub(super) fn read(body: &[u8], at: usize) -> Self {
        AttachOffsets {
            source: vec3_le(body, at),
            target: vec3_le(body, at + size_of::<[f32; 3]>()),
        }
    }
}

/// A cube around the centre of the element, with its faces parallel to the axes of the camera.
/// Its visible share sets the alpha of the element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcclusionBox {
    pub half_size: f32,
    /// 0 keeps the full alpha while any part of the cube is visible.
    pub gain: f32,
}

impl OcclusionBox {
    pub(super) const LEN: usize = 2 * size_of::<f32>();

    pub(super) fn read(body: &[u8], at: usize) -> Self {
        OcclusionBox {
            half_size: f32_le(body, at),
            gain: f32_le(body, at + size_of::<f32>()),
        }
    }

    /// The factor on the alpha of the element for a visible share of 0 to 1.
    pub fn alpha(&self, share: f32) -> f32 {
        if self.gain != 0.0 {
            share * self.gain
        } else if share > 0.0 {
            1.0
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::{LinkedDataKind, ParticleGeneratorDef};
    use super::{AttachOffsets, OcclusionBox};

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn parse(creation: &[Vec<u8>], updates: &[Vec<u8>]) -> ParticleGeneratorDef {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(creation.concat());
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3 = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3 + 0x10) as u32).to_le_bytes());
        body.extend(updates.concat());
        ParticleGeneratorDef::parse(&body).unwrap().unwrap()
    }

    #[test]
    fn op_0x8f_marks_the_generator_lit_by_its_actor() {
        let lit = parse(&[op(0x8F, 1, &[])], &[]);
        assert!(lit.actor_lit && !lit.environment_lit);
        assert!(!parse(&[], &[]).actor_lit);
    }

    #[test]
    fn op_0x7b_holds_the_source_offset_before_the_target_offset() {
        let offsets = op(0x7B, 7, &floats(&[1.4, 0.3, 0.0, 0.0, -2.6, 0.5]));
        assert_eq!(
            parse(&[offsets], &[]).attach_offsets,
            AttachOffsets {
                source: [1.4, 0.3, 0.0],
                target: [0.0, -2.6, 0.5],
            }
        );
        assert_eq!(parse(&[], &[]).attach_offsets, AttachOffsets::default());
    }

    #[test]
    fn update_0x53_holds_the_half_size_before_the_gain() {
        let glow = parse(&[], &[op(0x53, 3, &floats(&[0.3, 1.5]))]).occlusion_box;
        let expected = OcclusionBox {
            half_size: 0.3,
            gain: 1.5,
        };
        assert_eq!(glow, Some(expected));
        assert_eq!(parse(&[], &[]).occlusion_box, None);
    }

    #[test]
    fn a_gain_of_zero_switches_and_any_other_gain_scales() {
        let alpha = |gain, share| {
            OcclusionBox {
                half_size: 0.2,
                gain,
            }
            .alpha(share)
        };
        assert_eq!(
            [0.0, 0.25, 1.0].map(|share| alpha(0.0, share)),
            [0.0, 1.0, 1.0]
        );
        assert_eq!(
            [0.0, 0.25, 1.0].map(|share| alpha(2.0, share)),
            [0.0, 0.5, 2.0]
        );
    }

    #[test]
    fn op_0x64_needs_the_position_that_op_0x87_stores() {
        let store = op(0x87, 1, &[]);
        let bank = op(0x64, 4, &floats(&[-30.0, 0.0, 0.5]));
        let both = parse(std::slice::from_ref(&store), std::slice::from_ref(&bank));
        assert_eq!(both.turn_bank, Some([-30.0, 0.0, 0.5]));
        assert_eq!(parse(&[], &[bank]).turn_bank, None);
        assert_eq!(parse(&[store], &[]).turn_bank, None);
    }
}
