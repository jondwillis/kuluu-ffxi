//! Attach frames that stand upright at one point of an actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Attach frames of the rare modes").

use super::*;

/// How far under the nameplate point the frame of mode 19 stands.
const NAMEPLATE_DROP: f32 = 0.18;

/// Turns X to the horizontal bearing of the Z axis of reference `eid`, so a frame at that reference
/// follows the turn of its joint without the tilt. A vertical Z axis has no bearing and leaves the
/// frame unturned.
pub(super) fn turn(actor: &AttachActor<'_>, eid: u8) -> Quat {
    let (_, matrix) = reference_matrix_frame(Some(actor), eid);
    let axis = matrix * (Vec3::Z * WORLD_PARTICLE_VEL_BASIS);
    let bearing = Vec3::new(axis.x, 0.0, axis.z);
    bearing
        .try_normalize()
        .map_or(Quat::IDENTITY, |x| Quat::from_rotation_y((-x.z).atan2(x.x)))
}

pub(super) fn under_nameplate(target: &AttachActor<'_>) -> Vec3 {
    let nameplate = ffxi_dat::skel::standard_position::ABOVE_HEAD as u8;
    reference_point(target, nameplate, None, None) - Vec3::Y * NAMEPLATE_DROP
}
