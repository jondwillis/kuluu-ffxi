//! What the last drawn frame showed, for input rules that depend on it.

use bevy::prelude::*;
use kuluu_snapshot::Vec3 as WireVec3;

use crate::coords::ffxi_to_bevy;

/// Half the side of the world-aligned cube, centred on the entity position,
/// that stands for every door-look entity in the drawn test.
const DOOR_HALF_EXTENT: f32 = 0.6;

/// View depth of the reference near plane. Kuluu draws with an infinite
/// reversed depth range, so its own clip depth cannot stand in for this.
const REFERENCE_NEAR: f32 = 0.1;

/// The operator camera of one drawn frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnView {
    clip_from_world: Mat4,
}

impl DrawnView {
    /// The last frame `camera` drew. Read it before `PostUpdate`, which writes
    /// `eye` for the next frame.
    pub fn of_camera(camera: &Camera, eye: &GlobalTransform) -> Option<Self> {
        Self::new(eye, camera.clip_from_view())
    }

    /// `None` when `clip_from_view` is no perspective matrix, as on a camera
    /// that has not been sized to a target yet.
    pub fn new(eye: &GlobalTransform, clip_from_view: Mat4) -> Option<Self> {
        let perspective = clip_from_view.z_axis.w != 0.0 && clip_from_view.w_axis.w == 0.0;
        perspective.then(|| Self {
            clip_from_world: clip_from_view * eye.to_matrix().inverse(),
        })
    }

    /// Whether the reference would draw a door-look entity at `at`
    /// (`docs/target-enter-reach-live-reading-implement-084c-w732-20261226.json`).
    ///
    /// The camera often stands inside or just past the cube. There the
    /// reference drops the entity when a corner lies between the eye and the
    /// near plane, but keeps it when corners lie only behind the eye and
    /// beyond the near plane. A corner behind the eye then projects mirrored,
    /// which widens the screen rectangle.
    ///
    /// The reference also drops an entity that other geometry hides. This test
    /// does not cover that case.
    pub fn draws_door(&self, at: WireVec3) -> bool {
        let centre = ffxi_to_bevy(at);
        let mut low = Vec2::INFINITY;
        let mut high = Vec2::NEG_INFINITY;
        let mut ahead = false;
        for corner in 0..8_u8 {
            let side = |bit: u8| {
                if corner & bit == 0 {
                    -DOOR_HALF_EXTENT
                } else {
                    DOOR_HALF_EXTENT
                }
            };
            let point = centre + Vec3::new(side(1), side(2), side(4));
            let clip = self.clip_from_world * point.extend(1.0);
            let depth = clip.w;
            if (0.0..=REFERENCE_NEAR).contains(&depth) {
                return false;
            }
            ahead |= depth > 0.0;
            let screen = Vec2::new(clip.x, clip.y) / depth;
            low = low.min(screen);
            high = high.max(screen);
        }
        ahead && high.x > -1.0 && high.y > -1.0 && low.x < 1.0 && low.y < 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(x: f32, y: f32, z: f32) -> WireVec3 {
        WireVec3 { x, y, z }
    }

    /// The reference projection of the live reading, with Kuluu's reversed
    /// depth in place of its depth row.
    fn reference_clip() -> Mat4 {
        Mat4::from_cols(
            Vec4::new(1.0815, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 1.8229, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 0.0, -1.0),
            Vec4::new(0.0, 0.0, 0.1, 0.0),
        )
    }

    fn view(eye: WireVec3, look: WireVec3) -> DrawnView {
        let eye =
            Transform::from_translation(ffxi_to_bevy(eye)).looking_at(ffxi_to_bevy(look), Vec3::Y);
        DrawnView::new(&GlobalTransform::from(eye), reference_clip()).unwrap()
    }

    /// Eye and look points of the live reading at the Fort Ghelsba lever, with
    /// the reference result of Enter. Every distance is under 6 yalms.
    #[test]
    fn the_lever_is_drawn_where_the_reference_pulled_it() {
        let lever = wire(-0.652, 100.445, -28.996);
        let near = wire(2.688, 97.581, -29.147);
        let far = wire(3.143, 97.19, -29.147);
        for (case, eye, look, pulled) in [
            ("4.51, side on", wire(-1.312, 97.581, -30.646), near, false),
            ("5.10, side on", wire(-0.857, 97.19, -30.646), far, true),
            (
                "4.32, facing away",
                wire(0.012, 99.888, -30.191),
                wire(2.536, 97.711, -29.147),
                true,
            ),
            (
                "4.51, facing away",
                wire(0.048, 100.071, -30.506),
                near,
                false,
            ),
            ("5.10, facing away", wire(0.114, 99.803, -30.646), far, true),
            ("5.10, close seat", wire(0.143, 97.19, -29.512), far, false),
            (
                "4.51, close seat",
                wire(-0.312, 97.581, -29.408),
                near,
                true,
            ),
        ] {
            assert_eq!(view(eye, look).draws_door(lever), pulled, "{case}");
        }
    }

    #[test]
    fn a_door_beside_the_view_is_not_drawn() {
        let door = wire(-180.0, 155.992, 10.552);
        let ahead = view(wire(-180.001, 146.376, 9.36), wire(-180.0, 150.376, 10.86));
        assert!(ahead.draws_door(door));
        let beside = view(wire(-183.696, 152.738, 9.36), wire(-180.0, 151.207, 10.86));
        assert!(!beside.draws_door(door));
    }

    #[test]
    fn a_camera_without_a_projection_gives_no_view() {
        assert!(DrawnView::new(&GlobalTransform::IDENTITY, Mat4::IDENTITY).is_none());
        assert!(DrawnView::of_camera(&Camera::default(), &GlobalTransform::IDENTITY).is_none());
    }
}
