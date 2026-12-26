//! The actor order kept between frames, which breaks a first pick's exact
//! equal-distance, equal-depth tie (reference record:
//! `docs/first-pick-equal-depth-order-observations-implement-d433-w47-20261225.json`).

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use kuluu_render::{ffxi_to_bevy, OperatorCamera, SceneState};
use kuluu_snapshot::Entity;

use super::nearest::view_depth;

/// The roster's actors in camera view-depth order, nearest first. Equal depths
/// keep their previous relative order. A newly appearing actor goes ahead of
/// those already at its depth, and actors that appear in one update go lower
/// entity index first.
///
/// Arrival is read from the roster: an actor appears when it is first listed,
/// or listed again after a removal. The record observed NPCs only.
#[derive(Resource, Debug, Default)]
pub struct ActorOrder {
    ids: Vec<u32>,
    zone_generation: u64,
}

impl ActorOrder {
    /// Takes one roster update. `depth` is the distance of a world point along
    /// the camera view axis; without a camera the depth order is left alone.
    pub fn update(
        &mut self,
        zone_generation: u64,
        entities: &[Entity],
        depth: Option<&dyn Fn(Vec3) -> f32>,
    ) {
        if self.zone_generation != zone_generation {
            self.clear();
            self.zone_generation = zone_generation;
        }
        let present: HashMap<u32, &Entity> = entities
            .iter()
            .filter(|e| !e.is_unspawned_dynamic())
            .map(|e| (e.id, e))
            .collect();
        self.ids.retain(|id| present.contains_key(id));
        let known: HashSet<u32> = self.ids.iter().copied().collect();
        let mut arrivals: Vec<&Entity> = present
            .values()
            .copied()
            .filter(|e| !known.contains(&e.id))
            .collect();
        arrivals.sort_unstable_by_key(|e| (e.act_index, e.id));
        self.ids.splice(0..0, arrivals.iter().map(|e| e.id));
        if let Some(depth) = depth {
            let of = |id: &u32| depth(ffxi_to_bevy(present[id].pos));
            self.ids.sort_by(|a, b| of(a).total_cmp(&of(b)));
        }
    }

    /// Where `id` stands, the winner of a tie being lowest. An unlisted actor
    /// stands last.
    pub(super) fn rank(&self, id: u32) -> usize {
        self.ids
            .iter()
            .position(|&listed| listed == id)
            .unwrap_or(usize::MAX)
    }

    pub(super) fn clear(&mut self) {
        self.ids.clear();
    }
}

/// Keeps [`ActorOrder`] current. It runs every frame, because a camera turn
/// reorders the actors even when no target key is pressed.
pub(crate) fn update_actor_order_system(
    state: Res<SceneState>,
    cam_q: Query<&Transform, With<OperatorCamera>>,
    mut order: ResMut<ActorOrder>,
) {
    let depth = cam_q.single().ok().map(view_depth);
    order.update(
        state.snapshot.zone_generation,
        &state.snapshot.entities,
        depth.as_ref().map(|depth| depth as &dyn Fn(Vec3) -> f32),
    );
}

#[cfg(test)]
mod tests {
    use kuluu_snapshot::{EntityKind, Vec3 as WireVec3};

    use super::super::nearest::{nearest_target, Candidates, Viewer};
    use super::*;

    const FULCHIA: (u32, u16) = (17719323, 27);
    const VARCHET: (u32, u16) = (17719392, 96);
    const RUMOIE: (u32, u16) = (17719605, 309);
    const LIAISON: (u32, u16) = (17720018, 722);

    /// The two recorded tie spots, at equal distance from the player.
    const LEFT: f32 = 164.0;
    const RIGHT: f32 = 160.0;

    /// The camera yaws of the record, in degrees from the player's heading.
    const AHEAD: f32 = 0.0;
    const LEFT_NEARER: f32 = 38.4;
    const RIGHT_NEARER: f32 = -38.4;

    fn npc((id, act_index): (u32, u16), z: f32) -> Entity {
        Entity {
            id,
            act_index,
            kind: EntityKind::Npc,
            name: None,
            pos: WireVec3 {
                x: 154.0,
                y: z,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    /// Updates the order with `roster` seen at `yaw`, then makes a first pick.
    fn frame(order: &mut ActorOrder, roster: &[Entity], yaw: f32) -> Option<u32> {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let look = Vec3::new(cos, 0.0, sin);
        let depth = move |p: Vec3| p.dot(look);
        order.update(0, roster, Some(&depth));
        let viewer = Viewer {
            pos: WireVec3 {
                x: 150.0,
                y: 162.0,
                z: 0.0,
            },
            heading: 0,
            self_id: Some(1),
        };
        nearest_target(
            roster,
            order,
            viewer,
            Candidates::Everyone,
            |_| Some(Vec3::new(0.0, 0.0, 0.5)),
            depth,
        )
    }

    /// One update per roster, all at equal depth; the pick after the last.
    fn after(rosters: &[&[Entity]]) -> Option<u32> {
        let mut order = ActorOrder::default();
        rosters
            .iter()
            .fold(None, |_, roster| frame(&mut order, roster, AHEAD))
    }

    fn fulchia() -> Entity {
        npc(FULCHIA, LEFT)
    }

    fn rumoie() -> Entity {
        npc(RUMOIE, RIGHT)
    }

    #[test]
    fn first_pick_a_then_b() {
        let picked = after(&[&[fulchia()], &[fulchia(), rumoie()]]);
        assert_eq!(picked, Some(RUMOIE.0));
    }

    #[test]
    fn first_pick_b_then_a() {
        let picked = after(&[&[rumoie()], &[rumoie(), fulchia()]]);
        assert_eq!(picked, Some(FULCHIA.0));
    }

    #[test]
    fn first_pick_respawn_fulchia() {
        let both = [rumoie(), fulchia()];
        let picked = after(&[&[fulchia()], &both, &[rumoie()], &both]);
        assert_eq!(picked, Some(FULCHIA.0));
    }

    #[test]
    fn first_pick_respawn_rumoie() {
        let both = [fulchia(), rumoie()];
        let picked = after(&[&[rumoie()], &both, &[fulchia()], &both]);
        assert_eq!(picked, Some(RUMOIE.0));
    }

    #[test]
    fn first_pick_same_update() {
        for roster in [[fulchia(), rumoie()], [rumoie(), fulchia()]] {
            assert_eq!(after(&[&roster]), Some(FULCHIA.0));
        }
    }

    #[test]
    fn first_pick_walk_in() {
        let picked = after(&[
            &[rumoie()],
            &[rumoie(), fulchia()],
            &[],
            &[rumoie(), fulchia()],
        ]);
        assert_eq!(picked, Some(FULCHIA.0));
    }

    #[test]
    fn first_pick_turn_back_fulchia() {
        let mut order = ActorOrder::default();
        frame(&mut order, &[fulchia()], AHEAD);
        let both = [fulchia(), rumoie()];
        assert_eq!(frame(&mut order, &both, AHEAD), Some(RUMOIE.0));
        assert_eq!(frame(&mut order, &both, LEFT_NEARER), Some(FULCHIA.0));
        assert_eq!(frame(&mut order, &both, AHEAD), Some(FULCHIA.0));
    }

    #[test]
    fn first_pick_turn_back_rumoie() {
        let mut order = ActorOrder::default();
        frame(&mut order, &[rumoie()], AHEAD);
        let both = [rumoie(), fulchia()];
        assert_eq!(frame(&mut order, &both, AHEAD), Some(FULCHIA.0));
        assert_eq!(frame(&mut order, &both, RIGHT_NEARER), Some(RUMOIE.0));
        assert_eq!(frame(&mut order, &both, AHEAD), Some(RUMOIE.0));
    }

    #[test]
    fn first_pick_index_varchet_rumoie() {
        let (varchet, rumoie) = (npc(VARCHET, LEFT), rumoie());
        for roster in [
            [varchet.clone(), rumoie.clone()],
            [rumoie.clone(), varchet.clone()],
        ] {
            assert_eq!(after(&[&roster]), Some(VARCHET.0));
        }
    }

    #[test]
    fn first_pick_index_rumoie_liaison() {
        for (rumoie_at, liaison_at) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
            let (rumoie, liaison) = (npc(RUMOIE, rumoie_at), npc(LIAISON, liaison_at));
            for roster in [
                [rumoie.clone(), liaison.clone()],
                [liaison.clone(), rumoie.clone()],
            ] {
                assert_eq!(after(&[&roster]), Some(RUMOIE.0));
            }
        }
    }

    #[test]
    fn a_zone_change_forgets_the_order() {
        let mut order = ActorOrder::default();
        order.update(1, &[fulchia()], None);
        order.update(1, &[fulchia(), rumoie()], None);
        assert_eq!(order.rank(RUMOIE.0), 0);
        order.update(2, &[fulchia(), rumoie()], None);
        assert_eq!(order.rank(FULCHIA.0), 0);
    }

    #[test]
    fn an_unspawned_dynamic_entry_arrives_when_it_spawns() {
        let mut dynamic = npc((5, kuluu_snapshot::DYNAMIC_INDEX_START), RIGHT);
        dynamic.status = kuluu_snapshot::status_type::DISAPPEAR;
        let mut order = ActorOrder::default();
        order.update(0, &[dynamic.clone(), fulchia()], None);
        assert_eq!(order.rank(5), usize::MAX);
        dynamic.status = 0;
        order.update(0, &[dynamic, fulchia()], None);
        assert_eq!(order.rank(5), 0);
    }
}
