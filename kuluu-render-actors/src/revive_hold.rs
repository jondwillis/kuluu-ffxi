//! Steps [`LiveDead`]: how long a revived actor still acts as defeated.
//!
//! The busy stage of the Raise action holds its target from the start of the routine, so the
//! defeat ends when that stage does. For the four Raise effects that is 230 to 320 routine
//! frames, at or after the end of the `stnd` get-up clip
//! (docs/charts/audio-battle-music-return.md, "Defeat slot"). No separate timer runs here: the
//! hold is the stage itself, behind the [`BattleStatusGate`] that also holds a battle's end.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use kuluu_render_core::live_dead::LiveDead;
use kuluu_render_core::snapshot::{defeated_status, self_knocked_out, SceneState};
use kuluu_snapshot::{EntityKind, SceneSnapshot};

use crate::routine_timeline::ActiveSchedulers;
use crate::scene::TrackedEntities;
use crate::self_battle_status::{stage_busy_counts, BattleStatusGate};

/// The gate of each actor whose live status is defeated, by world id. An actor that leaves the
/// snapshot loses its gate, and a zone change drops them all.
#[derive(Default)]
pub struct DeadGates {
    zone_generation: u64,
    by_id: HashMap<u32, BattleStatusGate>,
}

/// Every actor that can be defeated, with whether the server shows it defeated now.
///
/// The local player's HP returns when it accepts a Raise, about 2 s before its status byte
/// changes, so a defeat that already started also lasts while the byte stays (`was_dead`).
fn server_defeats(
    snap: &SceneSnapshot,
    was_dead: impl Fn(u32) -> bool,
) -> impl Iterator<Item = (u32, bool)> + '_ {
    let own = snap.self_char_id.map(|id| {
        let dead =
            self_knocked_out(snap) || was_dead(id) && defeated_status(snap.self_server_status);
        (id, dead)
    });
    let others = snap
        .entities
        .iter()
        .filter(move |entity| snap.self_char_id != Some(entity.id))
        .filter(|entity| {
            matches!(
                entity.kind,
                EntityKind::Pc | EntityKind::Mob | EntityKind::Pet
            )
        })
        .map(|entity| {
            let dead = entity.is_dead() || defeated_status(entity.animation);
            (entity.id, dead)
        });
    own.into_iter().chain(others)
}

/// Runs in [`crate::self_battle_status::SelfBattleStatusSet`], after the action dispatchers and
/// before the music selector.
pub fn update_live_dead(
    state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    q_scheds: Query<(Entity, &ActiveSchedulers)>,
    time: Res<Time>,
    mut gates: Local<DeadGates>,
    mut live: ResMut<LiveDead>,
) {
    let snap = &state.snapshot;
    if gates.zone_generation != snap.zone_generation {
        gates.zone_generation = snap.zone_generation;
        gates.by_id.clear();
    }
    let mut held = std::mem::take(&mut gates.by_id);
    let candidates: Vec<(u32, bool)> = server_defeats(snap, |id| held.contains_key(&id))
        .filter(|(id, dead)| *dead || held.contains_key(id))
        .collect();
    if !candidates.is_empty() {
        let busy = stage_busy_counts(q_scheds.iter());
        for (id, dead) in candidates {
            let count = tracked
                .by_id
                .get(&id)
                .and_then(|entity| busy.get(entity))
                .copied()
                .unwrap_or(0);
            let mut gate = held.remove(&id).unwrap_or_default();
            if gate.step(dead, count, false, time.delta_secs()) {
                gates.by_id.insert(id, gate);
            } else {
                debug!(target: "live_dead", id, "live status left the defeat");
            }
        }
    }
    let ids: HashSet<u32> = gates.by_id.keys().copied().collect();
    if live.0 != ids {
        live.0 = ids;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routine_timeline::ActiveScheduler;
    use ffxi_dat::scheduler::{Scheduler, StageKind};
    use kuluu_render_core::frame_clock::ROUTINE_FPS;

    const SELF_ID: u32 = 1;
    const OTHER_ID: u32 = 2;
    const TARGET_BUSY_FOR: u8 = 0x20;
    /// The target hold of the Raise III effect, and its last record.
    const RAISE_HOLD_FRAMES: i16 = 268;
    const RAISE_END_FRAME: u32 = 320;

    fn raise_on(target: Entity, frame: f32) -> ActiveSchedulers {
        let mut raise = ActiveScheduler::from_scheduler(&Scheduler {
            name: *b"main",
            stages: vec![
                crate::self_battle_status::tests::stage(
                    0,
                    StageKind::TargetBusyFor,
                    TARGET_BUSY_FOR,
                    RAISE_HOLD_FRAMES,
                ),
                crate::self_battle_status::tests::stage(
                    RAISE_END_FRAME,
                    StageKind::SubRoutine,
                    0x03,
                    0,
                ),
            ],
        })
        .with_target(Some(target))
        .holding_busy();
        raise.elapsed = frame / ROUTINE_FPS;
        ActiveSchedulers::one(raise)
    }

    fn other_player(animation: u8, hp: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: OTHER_ID,
            act_index: OTHER_ID as u16,
            kind: EntityKind::Pc,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(hp),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    struct Fixture {
        app: App,
        own: Entity,
        other: Entity,
    }

    impl Fixture {
        fn new() -> Self {
            let mut app = App::new();
            app.init_resource::<SceneState>()
                .init_resource::<TrackedEntities>()
                .init_resource::<LiveDead>()
                .init_resource::<Time>()
                .add_systems(Update, update_live_dead);
            let own = app.world_mut().spawn_empty().id();
            let other = app.world_mut().spawn_empty().id();
            let mut tracked = app.world_mut().resource_mut::<TrackedEntities>();
            tracked.by_id.insert(SELF_ID, own);
            tracked.by_id.insert(OTHER_ID, other);
            let mut fixture = Self { app, own, other };
            fixture.edit(|snap| {
                snap.self_char_id = Some(SELF_ID);
                snap.zone_generation = 1;
            });
            fixture
        }

        fn edit(&mut self, edit: impl FnOnce(&mut SceneSnapshot)) {
            edit(&mut self.app.world_mut().resource_mut::<SceneState>().snapshot);
        }

        fn knock_out_self(&mut self) {
            self.edit(|snap| {
                snap.death_homepoint_secs = Some(3600);
                snap.self_server_status = ffxi_proto::decode::animation::DEATH;
            });
        }

        fn run_raise(&mut self, target: Entity, frame: f32) {
            self.app
                .world_mut()
                .entity_mut(target)
                .insert(raise_on(target, frame));
        }

        fn live(&mut self, id: u32) -> bool {
            self.app.update();
            self.app.world().resource::<LiveDead>().contains(id)
        }
    }

    #[test]
    fn a_raise_ends_the_own_defeat_when_its_target_hold_ends() {
        let mut fixture = Fixture::new();
        fixture.knock_out_self();
        assert!(fixture.live(SELF_ID));
        let own = fixture.own;
        fixture.run_raise(own, 10.0);
        fixture.edit(|snap| snap.death_homepoint_secs = None);
        assert!(fixture.live(SELF_ID), "the status byte still shows death");
        fixture.run_raise(own, 150.0);
        fixture.edit(|snap| snap.self_server_status = ffxi_proto::decode::animation::NONE);
        assert!(fixture.live(SELF_ID), "the Raise still holds its target");
        fixture.run_raise(own, 267.0);
        assert!(fixture.live(SELF_ID));
        fixture.run_raise(own, 269.0);
        assert!(
            !fixture.live(SELF_ID),
            "the hold ends before the Raise routine does"
        );
        fixture.run_raise(own, 10.0);
        assert!(!fixture.live(SELF_ID), "a later hold starts no defeat");
    }

    #[test]
    fn the_status_byte_keeps_the_own_defeat_after_the_hold() {
        let mut fixture = Fixture::new();
        fixture.knock_out_self();
        assert!(fixture.live(SELF_ID));
        fixture.edit(|snap| snap.death_homepoint_secs = None);
        assert!(fixture.live(SELF_ID));
        fixture.edit(|snap| snap.self_server_status = ffxi_proto::decode::animation::NONE);
        assert!(!fixture.live(SELF_ID), "nothing holds the player");
    }

    #[test]
    fn a_home_point_return_ends_the_own_defeat_at_the_zone_change() {
        let mut fixture = Fixture::new();
        fixture.knock_out_self();
        assert!(fixture.live(SELF_ID));
        let own = fixture.own;
        fixture.run_raise(own, 10.0);
        fixture.edit(|snap| {
            snap.zone_generation = 2;
            snap.death_homepoint_secs = None;
        });
        assert!(
            !fixture.live(SELF_ID),
            "neither the old byte nor an old routine carries the defeat over"
        );
    }

    #[test]
    fn another_player_waits_for_its_own_raise_and_loses_the_defeat_on_a_despawn() {
        let mut fixture = Fixture::new();
        let dead = ffxi_proto::decode::animation::DEATH;
        let idle = ffxi_proto::decode::animation::NONE;
        fixture.edit(|snap| snap.entities = vec![other_player(dead, 0)]);
        assert!(fixture.live(OTHER_ID));
        let other = fixture.other;
        fixture.run_raise(other, 150.0);
        fixture.edit(|snap| snap.entities = vec![other_player(idle, 50)]);
        assert!(fixture.live(OTHER_ID));
        assert!(!fixture.live(SELF_ID), "the hold is the raised actor's");

        fixture.edit(|snap| snap.entities.clear());
        assert!(!fixture.live(OTHER_ID), "the corpse despawned");
        fixture.edit(|snap| snap.entities = vec![other_player(idle, 100)]);
        assert!(!fixture.live(OTHER_ID), "it returned alive");
    }
}
