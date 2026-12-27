use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::{EntityKind, EntityLook, Stage};

use crate::combat_stance::{predict_entities_system, EntityPrediction, PredictSample};
use crate::scene::{ffxi_to_bevy, sync_entities_system};
use kuluu_render_core::snapshot::SceneState;

/// Times the arrival of every NPC, mob and pet from its position packet counters. The reference has
/// one placement rule for them (docs/npc-arrival-placement-implement-b978-w30-20261222.json).
/// Omission retains the existing arrival policy; both policies share one transform writer.
pub struct NpcArrivalTimingPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NpcArrivalTimingSet {
    Ingest,
}

/// Installed by the plugin so entity sync transfers only its supported inputs.
#[derive(Resource)]
pub struct NpcArrivalTiming {
    _private: (),
}

impl NpcArrivalTiming {
    pub(crate) fn handles(&self, entity: &kuluu_snapshot::Entity) -> bool {
        matches!(
            entity.kind,
            EntityKind::Npc | EntityKind::Mob | EntityKind::Pet
        ) && entity.position_update.is_some()
    }

    /// Whether the filter's gameplay frames also drive the pose. Only the recorded equipped race-5
    /// NPC branch has this; every handled actor is drawn at the filtered point.
    pub(crate) fn paces_pose(&self, entity: &kuluu_snapshot::Entity) -> bool {
        self.handles(entity)
            && entity.kind == EntityKind::Npc
            && entity.mount.is_none()
            && matches!(entity.look, Some(EntityLook::Equipped { race: 5, .. }))
    }
}

/// Host-update trajectories captured before the sole arrival transform writer runs.
/// Grounding supplies its existing surface policy after prediction; presentation only reads it.
#[derive(Resource, Default)]
pub struct NpcArrivalTrajectories {
    pub(crate) by_id: HashMap<u32, NpcArrivalTrajectory>,
}

pub(crate) struct NpcArrivalTrajectory {
    pub(crate) sample: PredictSample,
    pub(crate) ground_reference: Option<f32>,
}

fn capture_npc_trajectories(
    state: Res<SceneState>,
    prediction: Res<EntityPrediction>,
    mut trajectories: ResMut<NpcArrivalTrajectories>,
) {
    trajectories.by_id.clear();
    if state.snapshot.stage == Stage::InZone {
        trajectories.by_id.extend(
            prediction
                .by_id
                .iter()
                .filter(|(_, sample)| sample.has_authored_npc_timing())
                .map(|(&id, &sample)| {
                    (
                        id,
                        NpcArrivalTrajectory {
                            sample,
                            ground_reference: None,
                        },
                    )
                }),
        );
    }
}

impl Plugin for NpcArrivalTimingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EntityPrediction>()
            .init_resource::<NpcArrivalTrajectories>()
            .insert_resource(NpcArrivalTiming { _private: () })
            .add_systems(
                Update,
                (ingest_npc_arrivals, capture_npc_trajectories)
                    .chain()
                    .in_set(NpcArrivalTimingSet::Ingest)
                    .after(sync_entities_system)
                    .before(predict_entities_system),
            );
    }
}

fn ingest_npc_arrivals(
    state: Res<SceneState>,
    policy: Res<NpcArrivalTiming>,
    mut prediction: ResMut<EntityPrediction>,
    mut generation: Local<Option<u64>>,
) {
    if state.snapshot.stage != Stage::InZone {
        prediction.clear_counter_timed_npcs();
        *generation = None;
        return;
    }
    if generation.is_some_and(|previous| previous != state.snapshot.zone_generation) {
        prediction.clear_counter_timed_npcs();
    }
    *generation = Some(state.snapshot.zone_generation);
    if !state.dirty {
        return;
    }
    for entity in &state.snapshot.entities {
        if Some(entity.id) == state.snapshot.self_char_id || !policy.handles(entity) {
            continue;
        }
        if let Some(stamp) = entity.position_update {
            prediction.observe_counter_timed_npc(
                entity.id,
                ffxi_to_bevy(entity.pos),
                entity.heading,
                entity.speed,
                entity.speed_base,
                stamp,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat_stance::{AnimationBlends, EntityMotion, MotionProbe};
    use crate::cutscene_actor_state::CutsceneActorState;
    use crate::scene::{EntityMaterials, EntityMesh, TrackedEntities};
    use kuluu_render_core::components::WorldEntity;
    use kuluu_render_core::entity_table::EntityTable;
    use kuluu_snapshot::{Entity, PositionUpdate};
    use serde::Deserialize;
    use std::time::Duration;

    fn npc() -> Entity {
        Entity {
            id: 1,
            act_index: 1,
            kind: EntityKind::Npc,
            name: Some("Patrol".into()),
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: Some(PositionUpdate {
                counter: 0,
                previous_counter: None,
                revision: 1,
                keeps_server_height: false,
            }),
            claim_id: 0,
            speed: 13,
            speed_base: 50,
            look: Some(EntityLook::Equipped {
                face: 1,
                race: 5,
                head: 0,
                body: 0,
                hands: 0,
                legs: 0,
                feet: 0,
                main: 0,
                sub: 0,
                ranged: 0,
            }),
            animation: 0,
            animationsub: 5,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn wire_position(position: [f32; 3]) -> kuluu_snapshot::Vec3 {
        kuluu_snapshot::Vec3 {
            x: position[0],
            y: -position[2],
            z: -position[1],
        }
    }

    fn app(with_policy: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<EntityPrediction>()
            .init_resource::<EntityMotion>()
            .init_resource::<AnimationBlends>()
            .init_resource::<CutsceneActorState>()
            .insert_resource(MotionProbe::init())
            .insert_resource(EntityMesh)
            .insert_resource(EntityMaterials {
                pc: Handle::default(),
                self_pc: Handle::default(),
                npc: Handle::default(),
                mob: Handle::default(),
                pet: Handle::default(),
                other: Handle::default(),
                aggro: Handle::default(),
                mob_claimed_self: Handle::default(),
                mob_claimed_other: Handle::default(),
                invis_orb: Handle::default(),
            })
            .add_systems(
                Update,
                (sync_entities_system, predict_entities_system).chain(),
            );
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>();
        if with_policy {
            app.add_plugins(NpcArrivalTimingPlugin);
        }
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        let entity = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind: EntityKind::Npc,
                },
                Transform::default(),
                Visibility::Visible,
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(1, entity);
        app
    }

    fn publish(app: &mut App, entity: &Entity, ticks: f32) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities = vec![entity.clone()];
        state.dirty = true;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(ticks / 60.0));
        app.update();
    }

    #[derive(Deserialize)]
    struct Trace {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        initial_counter: u16,
        confirmed_position: [f32; 3],
        rendered_position: [f32; 3],
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        ticks: f32,
        expected_remaining: i32,
        expected_position: [f32; 3],
        update: Option<Update>,
    }
    #[derive(Deserialize)]
    struct Update {
        stamp: PositionUpdate,
        position: [f32; 3],
    }

    #[test]
    fn every_stamped_server_mover_is_timed_and_only_race_5_npcs_pace_their_pose() {
        let policy = NpcArrivalTiming { _private: () };
        for race in 1..=8 {
            let mut entity = npc();
            if let Some(EntityLook::Equipped { race: current, .. }) = entity.look.as_mut() {
                *current = race;
            }
            assert!(policy.handles(&entity));
            assert_eq!(policy.paces_pose(&entity), race == 5);
        }
        for kind in [EntityKind::Mob, EntityKind::Pet] {
            let mut entity = npc();
            entity.kind = kind;
            assert!(policy.handles(&entity));
            assert!(!policy.paces_pose(&entity));
        }
        let mut entity = npc();
        entity.kind = EntityKind::Pc;
        assert!(!policy.handles(&entity));
        entity.kind = EntityKind::Npc;
        entity.position_update = None;
        assert!(!policy.handles(&entity));
    }

    #[test]
    fn recorded_npc_arrival_trace_matches_countdowns_and_actor_positions() {
        let trace: Trace =
            serde_json::from_str(include_str!("testdata/recorded_npc_arrivals.json")).unwrap();
        for case in trace.cases {
            let mut app = app(true);
            let mut entity = npc();
            entity.pos = wire_position(case.confirmed_position);
            entity.position_update.as_mut().unwrap().counter = case.initial_counter;
            publish(&mut app, &entity, 0.0);
            app.world_mut()
                .resource_mut::<EntityPrediction>()
                .by_id
                .get_mut(&1)
                .unwrap()
                .rendered_pos = Vec3::from_array(case.rendered_position);
            for (frame, expected) in case.frames.into_iter().enumerate() {
                if let Some(update) = expected.update {
                    entity.position_update = Some(update.stamp);
                    entity.pos = wire_position(update.position);
                }
                publish(&mut app, &entity, expected.ticks);
                let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
                assert_eq!(
                    sample.npc_arrival_remaining_ticks(),
                    Some(expected.expected_remaining),
                    "frame {frame}"
                );
                let error = sample
                    .rendered_pos
                    .distance(Vec3::from_array(expected.expected_position));
                assert!(error < 0.002, "frame {frame}: actor point error {error}");
            }
        }
    }

    #[test]
    fn omission_players_and_missing_stamps_keep_legacy_timing() {
        for (enabled, kind, stamp) in [
            (false, EntityKind::Npc, true),
            (true, EntityKind::Pc, true),
            (true, EntityKind::Npc, false),
        ] {
            let mut app = app(enabled);
            let mut entity = npc();
            entity.kind = kind;
            if !stamp {
                entity.position_update = None;
            }
            publish(&mut app, &entity, 0.0);
            entity.pos.x = 0.3;
            if let Some(update) = entity.position_update.as_mut() {
                update.counter = 53;
                update.previous_counter = Some(0);
                update.revision += 1;
            }
            publish(&mut app, &entity, 2.0);
            let drawn = |app: &App| {
                let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
                assert_eq!(sample.npc_arrival_remaining_ticks(), None);
                sample.rendered_pos.x
            };
            // A relayed player follows its report one reference frame late.
            if kind == EntityKind::Pc {
                assert_eq!(drawn(&app), 0.0);
                publish(&mut app, &entity, 2.0);
            }
            assert!(drawn(&app) > 0.0);
        }
    }

    #[test]
    fn zone_disconnect_and_removal_drop_owned_arrival_history() {
        let mut app = app(true);
        let mut entity = npc();
        publish(&mut app, &entity, 0.0);
        entity.pos.x = 0.3;
        entity.position_update = Some(PositionUpdate {
            counter: 53,
            previous_counter: Some(0),
            revision: 2,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        assert_eq!(
            app.world().resource::<EntityPrediction>().by_id[&1].npc_arrival_remaining_ticks(),
            Some(59)
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        publish(&mut app, &entity, 2.0);
        let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
        assert_eq!(sample.rendered_pos, sample.server_pos);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        assert!(!app
            .world()
            .resource::<EntityPrediction>()
            .by_id
            .contains_key(&1));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        publish(&mut app, &entity, 2.0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .clear();
        app.world_mut().resource_mut::<SceneState>().dirty = true;
        app.update();
        assert!(!app
            .world()
            .resource::<EntityPrediction>()
            .by_id
            .contains_key(&1));
    }

    #[test]
    fn coalescing_repeated_snapshots_and_fresh_stop_packets_keep_distinct_timing() {
        let mut app = app(true);
        let mut entity = npc();
        publish(&mut app, &entity, 0.0);
        entity.pos.x = 0.3;
        entity.position_update = Some(PositionUpdate {
            counter: 106,
            previous_counter: Some(53),
            revision: 3,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        assert_eq!(
            app.world().resource::<EntityPrediction>().by_id[&1].npc_arrival_remaining_ticks(),
            Some(59)
        );
        publish(&mut app, &entity, 2.0);
        assert_eq!(
            app.world().resource::<EntityPrediction>().by_id[&1].npc_arrival_remaining_ticks(),
            Some(57)
        );
        entity.position_update = Some(PositionUpdate {
            counter: 106,
            previous_counter: Some(106),
            revision: 4,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        assert_eq!(
            app.world().resource::<EntityPrediction>().by_id[&1].npc_arrival_remaining_ticks(),
            Some(6)
        );
        for _ in 0..3 {
            publish(&mut app, &entity, 2.0);
        }
        let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
        assert_eq!(sample.npc_arrival_remaining_ticks(), Some(0));
        assert!((sample.rendered_pos.x - 0.3).abs() < 0.00001);
        assert!(!sample.is_chasing());
    }

    #[test]
    fn decreasing_and_zero_counters_use_the_recorded_reset_budget() {
        let mut app = app(true);
        let mut entity = npc();
        publish(&mut app, &entity, 0.0);
        entity.pos.x = 0.3;
        entity.position_update = Some(PositionUpdate {
            counter: 5,
            previous_counter: Some(8190),
            revision: 2,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        assert_eq!(
            app.world().resource::<EntityPrediction>().by_id[&1].npc_arrival_remaining_ticks(),
            Some(11)
        );
        entity.pos.x = 0.6;
        entity.position_update = Some(PositionUpdate {
            counter: 0,
            previous_counter: Some(5),
            revision: 3,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        assert_eq!(
            app.world().resource::<EntityPrediction>().by_id[&1].npc_arrival_remaining_ticks(),
            Some(6)
        );
    }

    #[test]
    fn a_climb_spreads_over_the_countdown_and_a_gap_over_twelve_yalms_warps() {
        let share = 2.0 / 61.0;
        for (position, expected) in [
            ([0.0, 2.0, 0.0], [0.0, 2.0 * share, 0.0]),
            ([11.9, 0.0, 0.0], [11.9 * share, 0.0, 0.0]),
            ([12.1, 0.0, 0.0], [12.1, 0.0, 0.0]),
        ] {
            let mut app = app(true);
            let mut entity = npc();
            publish(&mut app, &entity, 0.0);
            entity.pos = wire_position(position);
            entity.position_update = Some(PositionUpdate {
                counter: 53,
                previous_counter: Some(0),
                revision: 2,
                keeps_server_height: false,
            });
            publish(&mut app, &entity, 2.0);
            let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
            assert_eq!(sample.npc_arrival_remaining_ticks(), Some(59));
            let error = sample.rendered_pos.distance(Vec3::from_array(expected));
            assert!(error < 0.0001, "{position:?}: {:?}", sample.rendered_pos);
        }
    }

    #[test]
    fn a_turn_waits_for_the_countdown_and_measures_from_the_last_rest() {
        let mut app = app(true);
        let mut entity = npc();
        let turn = |app: &mut App| {
            app.world_mut()
                .resource_mut::<EntityPrediction>()
                .take_turn_at_rest(1)
        };
        publish(&mut app, &entity, 0.0);
        for _ in 0..5 {
            publish(&mut app, &entity, 2.0);
        }
        assert_eq!(turn(&mut app), None);
        let mut packet = |app: &mut App, heading, revision| {
            entity.heading = heading;
            entity.pos.x += 0.3;
            entity.position_update = Some(PositionUpdate {
                counter: 0,
                previous_counter: Some(0),
                revision,
                keeps_server_height: false,
            });
            publish(app, &entity, 2.0);
            entity.clone()
        };
        packet(&mut app, 40, 2);
        assert_eq!(
            turn(&mut app),
            Some((0, 40)),
            "a packet at rest turns at once"
        );
        packet(&mut app, 60, 3);
        let last = packet(&mut app, 80, 4);
        assert_eq!(turn(&mut app), None, "the countdown defers the check");
        for _ in 0..3 {
            publish(&mut app, &last, 2.0);
        }
        assert_eq!(turn(&mut app), None);
        publish(&mut app, &last, 2.0);
        assert_eq!(turn(&mut app), Some((40, 80)));
        publish(&mut app, &last, 2.0);
        assert_eq!(turn(&mut app), None);
    }

    #[test]
    fn a_held_facing_still_turns_and_catches_up_at_the_release() {
        let mut app = app(true);
        let mut entity = npc();
        publish(&mut app, &entity, 0.0);
        for _ in 0..5 {
            publish(&mut app, &entity, 2.0);
        }
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .by_id
            .get_mut(&1)
            .unwrap()
            .orientation_hold_frames = 6.0;
        entity.heading = 40;
        entity.pos.x += 0.3;
        entity.position_update = Some(PositionUpdate {
            counter: 0,
            previous_counter: Some(0),
            revision: 2,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        let mut prediction = app.world_mut().resource_mut::<EntityPrediction>();
        assert_eq!(prediction.take_turn_at_rest(1), Some((0, 40)));
        assert_eq!(prediction.by_id[&1].target_heading, 0, "the drawn facing");
        for _ in 0..5 {
            publish(&mut app, &entity, 2.0);
        }
        let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
        assert_eq!(sample.target_heading, 40, "no further packet is needed");
    }

    #[test]
    fn logical_arrival_clock_is_independent_of_render_frequency() {
        for fps in [30, 60, 120] {
            let mut app = app(true);
            let mut entity = npc();
            publish(&mut app, &entity, 0.0);
            entity.pos.x = 0.3;
            entity.position_update = Some(PositionUpdate {
                counter: 53,
                previous_counter: Some(0),
                revision: 2,
                keeps_server_height: false,
            });
            for _ in 0..fps {
                publish(&mut app, &entity, 60.0 / fps as f32);
            }
            let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
            assert_eq!(sample.npc_arrival_remaining_ticks(), Some(1), "{fps} FPS");
            assert!((sample.rendered_pos.x - 0.3 * 60.0 / 61.0).abs() < 0.00001);
        }
    }

    #[test]
    fn pose_selection_does_not_transfer_arrival_ownership() {
        let mut app = app(true);
        let mut entity = npc();
        publish(&mut app, &entity, 0.0);
        entity.pos.x = 0.3;
        entity.position_update = Some(PositionUpdate {
            counter: 53,
            previous_counter: Some(0),
            revision: 2,
            keeps_server_height: false,
        });
        publish(&mut app, &entity, 2.0);
        let mut remaining = 59;
        for sub in [0, 1, 2, 3, 4, 5, 6, 7] {
            entity.animationsub = sub;
            publish(&mut app, &entity, 2.0);
            remaining -= 2;
            let sample = &app.world().resource::<EntityPrediction>().by_id[&1];
            assert_eq!(sample.npc_arrival_remaining_ticks(), Some(remaining));
            assert!(sample.is_chasing());
        }
    }

    /// The server pose and the walked pose of NPC 17924184 in Mog Garden event 2044
    /// (docs/event-keep-flag-paired-retrial-implement-084c-w296-20261225.json).
    #[cfg(not(target_arch = "wasm32"))]
    const KEPT_NPC_SERVER: ([f32; 3], u8) = ([10.779, 0.274, 0.101], 142);
    #[cfg(not(target_arch = "wasm32"))]
    const KEPT_NPC_WALKED: ([f32; 3], u8) = ([-1.695, -2.106, 0.379], 188);

    #[cfg(not(target_arch = "wasm32"))]
    fn pose_npc(entity: &mut Entity, ([x, y, z], heading): ([f32; 3], u8)) {
        entity.pos = kuluu_snapshot::Vec3 { x, y, z };
        entity.heading = heading;
    }

    /// An NPC at rest on its `server` pose, whose root a running event then moved to `event`.
    #[cfg(not(target_arch = "wasm32"))]
    fn event_moved_npc(server: ([f32; 3], u8), event: ([f32; 3], u8)) -> (App, Entity) {
        let mut app = app(true);
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_systems(
                Update,
                crate::cutscene_actor_state::release_cutscene_actors.after(predict_entities_system),
            );
        let mut entity = npc();
        pose_npc(&mut entity, server);
        for _ in 0..6 {
            publish(&mut app, &entity, 2.0);
        }
        app.world_mut()
            .resource_mut::<CutsceneActorState>()
            .touch(entity.id);
        let mut moved = entity.clone();
        pose_npc(&mut moved, event);
        let root = app.world().resource::<TrackedEntities>().by_id[&entity.id];
        *app.world_mut().get_mut::<Transform>(root).unwrap() =
            Transform::from_translation(ffxi_to_bevy(moved.pos))
                .with_rotation(kuluu_render_core::coords::heading_to_quat(moved.heading));
        publish(&mut app, &entity, 2.0);
        (app, entity)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn end_event(app: &mut App) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_root_at(app: &App, entity: &Entity, context: &str) {
        let root = app.world().resource::<TrackedEntities>().by_id[&entity.id];
        let drawn = app.world().get::<Transform>(root).unwrap();
        let position = ffxi_to_bevy(entity.pos);
        assert!(
            drawn.translation.distance(position) < 1e-3,
            "{context}: drawn at {:?}, not {position:?}",
            drawn.translation
        );
        let turn = drawn
            .rotation
            .angle_between(kuluu_render_core::coords::heading_to_quat(entity.heading));
        assert!(turn < 0.01, "{context}: {turn} rad off the heading");
    }

    /// The snapshot with the kept pose shares no order with the event end, so it can arrive on
    /// the frame of the end or after it. Both place the root at once and start no turn routine.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_kept_npc_stays_at_the_event_pose_that_arrives_with_or_after_the_event_end() {
        let turned = (KEPT_NPC_SERVER.0, KEPT_NPC_WALKED.1);
        for (event_pose, late) in [
            (KEPT_NPC_WALKED, true),
            (KEPT_NPC_WALKED, false),
            (turned, true),
        ] {
            let (mut app, mut entity) = event_moved_npc(KEPT_NPC_SERVER, event_pose);
            end_event(&mut app);
            if late {
                publish(&mut app, &entity, 2.0);
            }
            pose_npc(&mut entity, event_pose);
            for frame in 0..4 {
                publish(&mut app, &entity, 2.0);
                let context = format!("pose {event_pose:?}, late {late}, frame {frame}");
                assert_root_at(&app, &entity, &context);
            }
            assert_eq!(
                app.world_mut()
                    .resource_mut::<EntityPrediction>()
                    .take_turn_at_rest(entity.id),
                None
            );
        }
    }

    /// Bastok Mines event 1 moves NPC 17735682 and sets no keep flag, so no new pose arrives
    /// (docs/event-keep-flag-paired-retrial-implement-084c-w296-20261225.json, `case_control`).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_npc_without_the_keep_flag_returns_to_its_server_pose_at_the_event_end() {
        let server = ([-26.116, -88.075, 0.0], 197);
        let (mut app, entity) = event_moved_npc(server, ([-46.102, 26.419, 0.0], 102));
        end_event(&mut app);
        for frame in 0..4 {
            publish(&mut app, &entity, 2.0);
            assert_root_at(&app, &entity, &format!("frame {frame}"));
        }
    }
}
