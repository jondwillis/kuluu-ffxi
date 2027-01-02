//! The order offset of an effect on a target of another size
//! (docs/charts/effects-stages-and-commands-ignored.md, "Order offset on a large target").

use super::*;

/// The height of the target actor of a generator, where a person has about 1. `None` for a
/// generator without a target, or on a target without a skeleton.
pub(super) fn target_size(
    owner: Entity,
    target: AttachTarget,
    q: &AttachQueries<'_, '_>,
) -> Option<f32> {
    q.attach_caster(owner, target.scope)
        .map(|caster| q.attach_target(target, owner, caster))
        .filter(|target| target.pose.is_some())
        .map(|target| actor_fit_scales(&target).height)
}

/// `def` with the order offset that its elements take on a target of `size`. Without creation
/// 0x72 or a size, the authored offset stays.
pub(super) fn scaled(def: &ParticleGeneratorDef, size: Option<f32>) -> ParticleGeneratorDef {
    let sort_offset = match (def.projection_bias, size) {
        (Some([offset, share]), Some(size)) => {
            let share = if share == 0.0 { 1.0 } else { share };
            offset * (1.0 + (size - 1.0) * share)
        }
        (Some([offset, _]), None) => offset,
        (None, _) => def.sort_offset,
    };
    ParticleGeneratorDef {
        sort_offset,
        ..*def
    }
}

/// The target size of a generator that runs in place for the elements of its parent: a sec2 0x3C
/// link or an expiry generator. It has a target only when creation 0x45 copies that of the
/// parent. A generator that a parent element clones always takes the target.
pub(super) fn copied_size(def: &ParticleGeneratorDef, size: Option<f32>) -> Option<f32> {
    size.filter(|_| def.parent_position_copy)
}
