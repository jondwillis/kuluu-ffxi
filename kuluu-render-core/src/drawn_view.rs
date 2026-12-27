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
    /// The least view depth at which a corner of an actor's box is projected.
    /// The reference takes the vertical scale of its projection for it, about
    /// 1.8 yalms at the usual field of view.
    body_near: f32,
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
            body_near: clip_from_view.y_axis.y,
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
    pub fn draws_door(&self, at: WireVec3) -> bool {
        let centre = ffxi_to_bevy(at);
        let corners = std::array::from_fn(|corner| {
            let side = |bit: usize| {
                if corner & bit == 0 {
                    -DOOR_HALF_EXTENT
                } else {
                    DOOR_HALF_EXTENT
                }
            };
            centre + Vec3::new(side(1), side(2), side(4))
        });
        let clips = self.clips(corners);
        let near = clips
            .iter()
            .any(|clip| (0.0..=REFERENCE_NEAR).contains(&clip.w));
        !near
            && clips.iter().any(|clip| clip.w > 0.0)
            && on_screen(clips.map(|clip| Vec2::new(clip.x, clip.y) / clip.w))
    }

    /// Whether the reference would draw an actor whose model box has these
    /// world corners
    /// (`docs/target-enter-reach-live-reading-implement-084c-w732-20261226.json`,
    /// `npc_rule`). It drops the actor when the whole box is behind the eye, or
    /// when the box's screen rectangle misses the screen.
    pub fn draws_body(&self, corners: [Vec3; 8]) -> bool {
        let clips = self.clips(corners);
        clips.iter().any(|clip| clip.w >= 0.0)
            && on_screen(clips.map(|clip| Vec2::new(clip.x, clip.y) / clip.w.max(self.body_near)))
    }

    fn clips(&self, corners: [Vec3; 8]) -> [Vec4; 8] {
        corners.map(|corner| self.clip_from_world * corner.extend(1.0))
    }
}

/// Whether the rectangle around `points` overlaps the screen.
fn on_screen(points: [Vec2; 8]) -> bool {
    let low = points.into_iter().fold(Vec2::INFINITY, Vec2::min);
    let high = points.into_iter().fold(Vec2::NEG_INFINITY, Vec2::max);
    high.x > -1.0 && high.y > -1.0 && low.x < 1.0 && low.y < 1.0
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

    /// The seats around the smith Greubaque, with the hide byte of the live
    /// reading. His model box is 1.6 yalms wide and deep and 2.26 high.
    #[test]
    fn an_npc_is_drawn_where_the_reference_drew_it() {
        let feet = Transform::from_translation(ffxi_to_bevy(wire(-179.4, 150.0, 12.0)))
            .with_rotation(Quat::from_rotation_y(0.049));
        let corners = std::array::from_fn(|corner| {
            let side = |bit: usize, low: f32, high: f32| if corner & bit == 0 { low } else { high };
            feet.transform_point(Vec3::new(
                side(1, -0.8, 0.8),
                side(2, 0.0, 2.26),
                side(4, -0.8, 0.8),
            ))
        });
        let ahead = wire(-179.4, 145.0, 10.86);
        for (case, eye, look, drawn) in [
            ("ahead at 5.0", wire(-179.401, 141.475, 9.694), ahead, true),
            (
                "to the side at 5.0",
                wire(-183.096, 146.531, 9.36),
                ahead,
                false,
            ),
            (
                "beside the eye at 5.0",
                wire(-179.4, 149.0, 9.36),
                ahead,
                true,
            ),
            (
                "behind the eye at 5.8",
                wire(-179.4, 148.2, 9.36),
                wire(-179.4, 144.2, 10.86),
                true,
            ),
            (
                "behind the eye at 5.9",
                wire(-179.4, 148.1, 9.36),
                wire(-179.4, 144.1, 10.86),
                false,
            ),
        ] {
            assert_eq!(view(eye, look).draws_body(corners), drawn, "{case}");
        }
    }

    #[test]
    fn a_camera_without_a_projection_gives_no_view() {
        assert!(DrawnView::new(&GlobalTransform::IDENTITY, Mat4::IDENTITY).is_none());
        assert!(DrawnView::of_camera(&Camera::default(), &GlobalTransform::IDENTITY).is_none());
    }
}
