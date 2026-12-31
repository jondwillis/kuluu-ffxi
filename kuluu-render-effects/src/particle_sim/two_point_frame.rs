//! The attach frame that joins a point of the source actor to one of the target actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Beam end points").

use super::*;
use ffxi_dat::particle_gen::attach_mode as mode;

/// The world offset of an end point: `vector` in DAT axes, turned by the facing of its actor.
pub(super) fn offset(actor: &AttachActor<'_>, vector: [f32; 3]) -> Vec3 {
    actor.yaw * (Vec3::from_array(vector) * WORLD_PARTICLE_VEL_BASIS)
}

/// The place, the turn and, for a stretched beam, the length of the frame between the source point
/// and the target point.
pub(super) fn place(
    def: &ParticleGeneratorDef,
    source: Vec3,
    target: Vec3,
) -> (Vec3, Quat, Option<f32>) {
    let from_target = matches!(
        def.attach_mode,
        mode::TARGET_TO_SOURCE | mode::TARGET_TO_SOURCE_UNSCALED
    );
    let (start, end) = if from_target {
        (target, source)
    } else {
        (source, target)
    };
    let stretched = matches!(
        def.attach_mode,
        mode::SOURCE_TO_TARGET | mode::TARGET_TO_SOURCE | mode::SOURCE_TO_SOURCE
    );
    let span = end - start;
    (start, rotation(span), stretched.then_some(span.length()))
}

/// X along `span`, pitch and yaw taken from it and no roll, so Z stays horizontal. A zero span
/// has no direction and leaves the frame unturned.
fn rotation(span: Vec3) -> Quat {
    let Some(x) = span.try_normalize() else {
        return Quat::IDENTITY;
    };
    let z = x.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
    let y = z.cross(x);
    Quat::from_mat3(&Mat3::from_cols(x, y, z))
}
