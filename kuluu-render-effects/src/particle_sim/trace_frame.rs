//! The frame that a weapon trace takes its points in
//! (docs/charts/effects-stages-and-commands-ignored.md).

use std::f32::consts::FRAC_PI_2;

use bevy::math::Affine3A;
use bevy::prelude::*;
use ffxi_dat::skel::JointReference;
use kuluu_render_gfx::action_assets::ActionAssets;

use super::{attach_pose, render_holder, AttachQueries};

/// The skeleton reference a trace hangs from.
const TRACE_REFERENCE: usize = 0;

impl AttachQueries<'_, '_> {
    /// The matrix from the points of a trace to the world, in the pose `actor` was last drawn
    /// in. `None` for an actor that has no pose.
    pub(crate) fn trace_frame(&self, actor: Entity) -> Option<Affine3A> {
        let pose = attach_pose(actor, self).filter(|pose| pose.posed && !pose.motionless)?;
        let reference = pose.skeleton.reference_at(TRACE_REFERENCE)?;
        let joint = pose.pose.get(reference.index)?;
        let frame = pose.root * Affine3A::from_mat4(*joint) * reference_from_trace(reference);
        frame.is_finite().then_some(frame)
    }

    /// The assets that the model of `actor` carries.
    pub(crate) fn model_assets(&self, actor: Entity) -> Option<&ActionAssets> {
        render_holder(actor, self).map(|(actor, _)| actor.action_assets())
    }
}

/// A trace point turns a quarter about y first, then takes the authored frame of the reference.
fn reference_from_trace(reference: &JointReference) -> Affine3A {
    let [x, y, z] = reference.rotation;
    let authored = Quat::from_rotation_z(z) * Quat::from_rotation_y(y) * Quat::from_rotation_x(x);
    Affine3A::from_rotation_translation(
        authored * Quat::from_rotation_y(FRAC_PI_2),
        Vec3::from(reference.position_offset),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(rotation: [f32; 3], point: Vec3) -> Vec3 {
        reference_from_trace(&JointReference {
            index: 0,
            rotation,
            position_offset: [10.0, 20.0, 30.0],
        })
        .transform_point3(point)
    }

    #[test]
    fn a_point_turns_a_quarter_before_the_reference_frame() {
        let point = Vec3::new(1.0, 2.0, 3.0);
        let still = placed([0.0; 3], point);
        assert!(still.abs_diff_eq(Vec3::new(13.0, 22.0, 29.0), 1e-5));
        // The authored turn about y undoes the quarter and leaves the offset where it is.
        let undone = placed([0.0, -FRAC_PI_2, 0.0], point);
        assert!(undone.abs_diff_eq(Vec3::new(11.0, 22.0, 33.0), 1e-5));
    }
}
