//! The close view of one furnishing: the gardening view of a flowerpot and the
//! dress view of a mannequin.
//!
//! The reference builds both the same way (`FFXiMain.dll` 30261102_0 VA
//! 0x101D5AD0 and 0x101D5D30). The eye stands off the look point toward the
//! room's origin, which is not the player and not the furnishing's facing. The
//! paired record
//! docs/mog-house-layout-leftovers-paired-implement-d433-w124-20261226.json
//! confirmed one pot and one mannequin on the ground floor.

use bevy::prelude::*;

/// Half the height of the reference's frame, the unit of its focal lengths.
const HALF_FRAME: f32 = 192.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloseView {
    /// The look point.
    pub target: Vec3,
    /// The rise of the eye's direction, beside its two parts toward the origin,
    /// which are the whole offset from the origin and not a unit vector. A far
    /// furnishing is therefore looked at more level than a near one.
    pub lift: f32,
    pub distance: f32,
    pub focal: f32,
}

impl CloseView {
    /// The camera of this view. `None` when the direction is empty, which is
    /// a level view of a furnishing on the origin: the reference then leaves
    /// the camera where it is.
    pub fn pose(self) -> Option<Transform> {
        let toward = Vec3::new(-self.target.x, self.lift, -self.target.z).try_normalize()?;
        Some(
            Transform::from_translation(self.target + toward * self.distance)
                .looking_at(self.target, Vec3::Y),
        )
    }

    /// The vertical field of view, in radians.
    pub fn fov(self) -> f32 {
        2.0 * (HALF_FRAME / self.focal).atan()
    }
}

/// Gives the camera `fov`. The camera owner writes its own field of view every
/// frame, so it restores the view when the close view ends.
pub(crate) fn set_fov(projection: &mut Mut<Projection>, fov: f32) {
    if let Projection::Perspective(perspective) = &mut **projection {
        if perspective.fov != fov {
            perspective.fov = fov;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(target: Vec3, lift: f32) -> CloseView {
        CloseView {
            target,
            lift,
            distance: 2.0,
            focal: 300.0,
        }
    }

    #[test]
    fn a_level_view_of_the_origin_has_no_direction() {
        assert_eq!(view(Vec3::Y, 0.0).pose(), None);
    }

    #[test]
    fn a_lifted_view_of_the_origin_looks_straight_down() {
        let pose = view(Vec3::Y, 0.3).pose().expect("a pose");
        assert!(
            pose.translation.distance(Vec3::new(0.0, 3.0, 0.0)) < 1e-5,
            "{pose:?}"
        );
        assert!(pose.forward().distance(Vec3::NEG_Y) < 1e-5, "{pose:?}");
    }

    #[test]
    fn the_focal_length_gives_the_field_of_view() {
        assert!((view(Vec3::X, 0.0).fov().to_degrees() - 65.24).abs() < 0.01);
    }
}
