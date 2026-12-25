//! The byte-space colour target of blended material pipelines.
//!
//! The reference blends into an 8-bit, non-sRGB target, so its fixed-function blend mixes stored
//! bytes. An HDR view blends linear light instead. A material that must match the stored-byte
//! blend converts its pipeline with [`retarget_to_byte_space`] while its specializer runs.
//!
//! Owner and contract: `byte_space_particles::ByteSpaceParticlePlugin` in `kuluu-render-effects`
//! owns the scratch texture and draws every converted pipeline into it, in the `Transparent3d`
//! sort order. A converted pipeline cannot draw in the stock pass, so only that plugin may set
//! the flag that makes a material ask for the conversion.

use bevy::pbr::MeshPipelineKey;
use bevy::render::render_resource::{
    BlendComponent, BlendFactor, BlendOperation, RenderPipelineDescriptor, TextureFormat,
};

/// The colour format a byte-space pipeline draws into. UNORM without sRGB: the blend unit
/// mixes the stored bytes themselves.
pub const SCRATCH_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// Bevy's main texture format for an `Hdr` camera.
pub const HDR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Fragment shader def of a converted pipeline: write stored bytes, with coverage in alpha.
pub const BYTE_SPACE_SHADER_DEF: &str = "BYTE_SPACE_TARGET";
const BYTE_SPACE_PIPELINE_LABEL: &str = "ffxi_byte_space";

/// The alpha channel of the scratch accumulates coverage, `a' = a + a_dst * (1 - a)`. The
/// seed writes zero, so a restore reads zero only where no fragment had alpha.
const COVERAGE_ALPHA: BlendComponent = BlendComponent {
    src_factor: BlendFactor::One,
    dst_factor: BlendFactor::OneMinusSrcAlpha,
    operation: BlendOperation::Add,
};

/// The colour blend of an additive element on the scratch: SRCALPHA / ONE, as the reference
/// stores it. The fragment premultiplies, so the factors are ONE / ONE.
const ADDITIVE_COLOR: BlendComponent = BlendComponent {
    src_factor: BlendFactor::One,
    dst_factor: BlendFactor::One,
    operation: BlendOperation::Add,
};

/// Converts a material pipeline to the byte-space target. Returns false, and leaves the
/// descriptor unchanged, unless the view is HDR, single-sample and without OIT, and the
/// pipeline blends. The runner draws a converted pipeline only into the scratch texture.
///
/// Bevy draws `AlphaMode::Add` with its premultiplied blend key: ONE / ONE_MINUS_SRC_ALPHA,
/// with the fragment alpha written as zero. On the scratch, the alpha channel carries
/// coverage instead, so an additive pipeline gets [`ADDITIVE_COLOR`] and the coverage alpha.
pub fn retarget_to_byte_space(
    descriptor: &mut RenderPipelineDescriptor,
    mesh_key: MeshPipelineKey,
) -> bool {
    if mesh_key.msaa_samples() != 1 || mesh_key.contains(MeshPipelineKey::OIT_ENABLED) {
        return false;
    }
    let Some(fragment) = descriptor.fragment.as_mut() else {
        return false;
    };
    let Some(Some(target)) = fragment.targets.first_mut() else {
        return false;
    };
    if target.format != HDR_FORMAT {
        return false;
    }
    let Some(blend) = target.blend.as_mut() else {
        return false;
    };
    blend.alpha = COVERAGE_ALPHA;
    if mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS)
        == MeshPipelineKey::BLEND_PREMULTIPLIED_ALPHA
    {
        blend.color = ADDITIVE_COLOR;
    }
    target.format = SCRATCH_FORMAT;
    fragment.shader_defs.push(BYTE_SPACE_SHADER_DEF.into());
    descriptor.label = Some(BYTE_SPACE_PIPELINE_LABEL.into());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::default;
    use bevy::render::render_resource::{BlendState, ColorTargetState, ColorWrites, FragmentState};

    fn hdr_descriptor(blend: Option<BlendState>) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("ffxi_particle".into()),
            fragment: Some(FragmentState {
                targets: vec![Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }

    fn single_sample() -> MeshPipelineKey {
        MeshPipelineKey::from_msaa_samples(1)
    }

    #[test]
    fn a_blended_hdr_pipeline_moves_to_the_scratch_format_with_coverage_alpha() {
        let mut descriptor = hdr_descriptor(Some(BlendState::ALPHA_BLENDING));
        assert!(retarget_to_byte_space(&mut descriptor, single_sample()));
        let fragment = descriptor.fragment.as_ref().unwrap();
        let target = fragment.targets[0].as_ref().unwrap();
        assert_eq!(target.format, SCRATCH_FORMAT);
        let blend = target.blend.unwrap();
        assert_eq!(blend.color, BlendState::ALPHA_BLENDING.color);
        assert_eq!(blend.alpha, COVERAGE_ALPHA);
        assert!(fragment.shader_defs.contains(&BYTE_SPACE_SHADER_DEF.into()));
    }

    #[test]
    fn other_views_and_unblended_pipelines_stay_linear() {
        let unchanged = |mut descriptor: RenderPipelineDescriptor, key| {
            let before = format!("{descriptor:?}");
            assert!(!retarget_to_byte_space(&mut descriptor, key));
            assert_eq!(format!("{descriptor:?}"), before);
        };
        let blended = || hdr_descriptor(Some(BlendState::ALPHA_BLENDING));
        unchanged(blended(), MeshPipelineKey::from_msaa_samples(4));
        unchanged(blended(), single_sample() | MeshPipelineKey::OIT_ENABLED);
        unchanged(hdr_descriptor(None), single_sample());
        let mut ldr = blended();
        ldr.fragment.as_mut().unwrap().targets[0]
            .as_mut()
            .unwrap()
            .format = TextureFormat::Rgba8UnormSrgb;
        unchanged(ldr, single_sample());
    }

    #[test]
    fn an_additive_pipeline_adds_one_to_one_on_the_scratch() {
        let mut descriptor = hdr_descriptor(Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let additive = single_sample() | MeshPipelineKey::BLEND_PREMULTIPLIED_ALPHA;
        assert!(retarget_to_byte_space(&mut descriptor, additive));
        let target = descriptor.fragment.as_ref().unwrap().targets[0]
            .as_ref()
            .unwrap();
        assert_eq!(target.format, SCRATCH_FORMAT);
        let blend = target.blend.unwrap();
        assert_eq!(blend.color, ADDITIVE_COLOR);
        assert_eq!(blend.alpha, COVERAGE_ALPHA);
    }

    #[test]
    fn a_reverse_subtract_pipeline_keeps_its_colour_blend_on_the_scratch() {
        let reverse_subtract = BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::ReverseSubtract,
            },
            alpha: BlendComponent::REPLACE,
        };
        let mut descriptor = hdr_descriptor(Some(reverse_subtract));
        let multiply = single_sample() | MeshPipelineKey::BLEND_MULTIPLY;
        assert!(retarget_to_byte_space(&mut descriptor, multiply));
        let target = descriptor.fragment.as_ref().unwrap().targets[0]
            .as_ref()
            .unwrap();
        let blend = target.blend.unwrap();
        assert_eq!(blend.color, reverse_subtract.color);
        assert_eq!(blend.alpha, COVERAGE_ALPHA);
    }
}
