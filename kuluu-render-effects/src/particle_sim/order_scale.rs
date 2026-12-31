//! The order offset of an effect on a target of another size
//! (docs/charts/effects-stages-and-commands-ignored.md, "Order offset on a large target").

use super::*;

/// The order offset of `def`, scaled by the height of its target. Without creation 0x72, or on a
/// target without a skeleton, the authored offset stays.
pub(super) fn offset(
    def: &ParticleGeneratorDef,
    owner: Entity,
    target: AttachTarget,
    q: &AttachQueries<'_, '_>,
) -> f32 {
    let Some([offset, share]) = def.projection_bias else {
        return def.sort_offset;
    };
    let Some(target) = q
        .attach_caster(owner, target.scope)
        .map(|caster| q.attach_target(target, owner, caster))
        .filter(|target| target.pose.is_some())
    else {
        return offset;
    };
    let share = if share == 0.0 { 1.0 } else { share };
    offset * (1.0 + (actor_fit_scales(&target).height - 1.0) * share)
}
