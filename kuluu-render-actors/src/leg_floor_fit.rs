//! The floor normal of a Large model that stands on two leg pairs.
//!
//! The rule is in `docs/leg-pair-floor-normal-reference-implement-084c-w690-20261226.json`.

use bevy::prelude::*;
use ffxi_actor::ground_tilt;
use kuluu_render_gfx::dat_mzb::{MzbCollisionGeometry, RemoteGroundWindow};

use crate::ffxi_actor_render::FfxiRenderActor;

/// The ground that the leg-pair casts read.
pub(crate) struct LegFloor<'a> {
    pub collision: &'a MzbCollisionGeometry,
    /// [`RemoteGroundWindow::for_leg_pair`] of the zone.
    pub window: RemoteGroundWindow,
}

impl LegFloor<'_> {
    /// The normal in Bevy axes, from the last published pose. `None` for a model that aligns to
    /// the triangle under its root, before the first pose, and when a leg pair has no floor.
    pub fn normal_under(
        &self,
        actor: &FfxiRenderActor,
        to_world: &GlobalTransform,
    ) -> Option<Vec3> {
        let (_, footstep_size) = actor.primary_footstep()?;
        if !ground_tilt::stands_on_leg_pairs(actor.movement_type(), footstep_size) {
            return None;
        }
        self.normal_between(|slot| {
            actor
                .standard_point(slot)
                .map(|point| to_world.transform_point(point))
        })
    }

    fn normal_between(&self, leg_point: impl Fn(usize) -> Option<Vec3>) -> Option<Vec3> {
        let floor_under = |[left, right]: [usize; 2]| {
            let middle = leg_point(left)?.midpoint(leg_point(right)?);
            let height = self
                .collision
                .ground_remote_down(middle.xz(), middle.y, self.window)?;
            Some(middle.with_y(height))
        };
        let [from, to] = ground_tilt::LEG_PAIRS;
        ground_tilt::leg_line_normal(floor_under(from)?, floor_under(to)?, Vec3::Y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_gfx::dat_mzb::ground_tests::slab_block_at;
    use kuluu_render_gfx::dat_mzb::{ZONE_SLOT_MAIN, ZONE_SLOT_SUB_AREA};

    /// Two level slabs side by side, the one at +x a yalm higher.
    fn step() -> MzbCollisionGeometry {
        let mut ground = MzbCollisionGeometry::default();
        ground.set_block(ZONE_SLOT_MAIN, slab_block_at(Vec2::new(-5.0, 0.0), 1.0));
        ground.set_block(ZONE_SLOT_SUB_AREA, slab_block_at(Vec2::new(5.0, 0.0), 2.0));
        ground
    }

    fn normal(ground: &MzbCollisionGeometry, hind_x: f32) -> Option<Vec3> {
        let legs = LegFloor {
            collision: ground,
            window: RemoteGroundWindow::for_leg_pair(None),
        };
        legs.normal_between(|slot| {
            Some(match slot {
                10 => Vec3::new(-5.0, 1.3, -2.0),
                11 => Vec3::new(-5.0, 1.1, 2.0),
                8 => Vec3::new(hind_x, 2.4, -1.0),
                9 => Vec3::new(hind_x, 2.0, 1.0),
                _ => return None,
            })
        })
    }

    /// Each slab is level, so only the line between the two floor points can lean the normal.
    #[test]
    fn the_normal_is_square_to_the_line_between_the_leg_pairs() {
        let got = normal(&step(), 5.0).expect("both pairs stand on a slab");
        let want = Vec3::new(-1.0, 10.0, 0.0).normalize();
        assert!(got.abs_diff_eq(want, 1e-4), "{got} != {want}");
    }

    #[test]
    fn a_leg_pair_without_a_floor_gives_no_normal() {
        assert_eq!(normal(&step(), 50.0), None);
    }
}
