//! The turn routine an NPC or mob plays when its heading changes (kuluu-next-1wdz). The model's
//! `turn` directory holds `@tl0` (first half of `wlk?`, once, then `idl?`) and `@tr0` (second
//! half). The reference picks one from the heading change in 0x00E direction bytes
//! (256 per turn): a change of 33 to 127 steps plays `@tr0` (turning right), 128 to 223
//! steps plays `@tl0` (turning left), and a change of 32 or less either way plays none.
//! A paired live observation at the 128-step boundary shows the reference turns left
//! (`@tl0`) on a 0 to 128 jump.
//! Observed in docs/motion-trace-paired-observations-20261204-w22.json, `-w33.json`, and
//! Bead kuluu-next-4fpc.
//! The reference compares the heading with the last one at rest, and only while no arrival
//! countdown runs. Without [`kuluu_render_actors::npc_arrival_timing::NpcArrivalTimingPlugin`]
//! there is no countdown, and the predicted arrival segment stands in for it. An actor with [`kuluu_snapshot::CharFlags::no_turn_routine`] plays none.
//! A rider, an actor that holds a ranged attack and an actor that the running event moved start
//! none either. A server move does not stop a running routine; its gait clip replaces the turn
//! clip. An event move stops it.

use super::*;
use kuluu_render_actors::combat_stance::{heading_turn_direction, TurnDirection};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::combat_stance::{EntityPrediction, RemoteTransformSet};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::npc_arrival_timing::NpcArrivalTiming;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::npc_presentation_motion::NpcPresentationMotionSet;

/// The turn routine a heading change selects, `None` when the change is too small.
pub fn turn_routine_for(old: u8, new: u8) -> Option<[u8; 4]> {
    heading_turn_direction(old, new).map(routine_of)
}

pub(super) fn routine_of(direction: TurnDirection) -> [u8; 4] {
    match direction {
        TurnDirection::Right => *b"@tr0",
        TurnDirection::Left => *b"@tl0",
    }
}

/// Whether actors of `kind` play the turn routines.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn plays_turn_routines(kind: kuluu_snapshot::EntityKind) -> bool {
    matches!(
        kind,
        kuluu_snapshot::EntityKind::Npc
            | kuluu_snapshot::EntityKind::Mob
            | kuluu_snapshot::EntityKind::Pet
    )
}

/// Whether the pose of `wire` lets it play a turn routine: not mounted and not in the hold of a
/// ranged attack.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn pose_allows_turn_routine(wire: &kuluu_snapshot::Entity) -> bool {
    use ffxi_proto::decode::animation::{CHOCOBO, MOUNT, RANGED};
    !matches!(wire.animation, CHOCOBO | MOUNT | RANGED)
}

/// The routine for a turn at rest of one entity. `event_moved` says that the running event owns
/// its place.
#[cfg(not(target_arch = "wasm32"))]
fn turn_routine_of(
    wire: &kuluu_snapshot::Entity,
    event_moved: bool,
    turn: Option<(u8, u8)>,
) -> Option<[u8; 4]> {
    let (old, new) = turn?;
    if wire.char_flags.no_turn_routine || event_moved || !pose_allows_turn_routine(wire) {
        return None;
    }
    turn_routine_for(old, new)
}

/// Removes the turn routines that still run on actor `id`.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn stop_turn_routines(
    tracked: &kuluu_render_actors::scene::TrackedEntities,
    q_scheds: &mut Query<&mut ActiveSchedulers>,
    id: u32,
) {
    let Some(&entity) = tracked.by_id.get(&id) else {
        return;
    };
    if let Ok(mut scheds) = q_scheds.get_mut(entity) {
        scheds
            .routines
            .retain(|routine| !is_turn_routine(routine.name));
    }
}

/// The heading change of one entity between two rests, as `(old, new)`. `rests` holds the last
/// heading at rest of each entity.
#[cfg(not(target_arch = "wasm32"))]
fn turn_between_rests(
    rests: &mut HashMap<u32, u8>,
    id: u32,
    heading: u8,
    at_rest: bool,
) -> Option<(u8, u8)> {
    if !at_rest {
        return None;
    }
    let old = rests.insert(id, heading)?;
    (old != heading).then_some((old, heading))
}

/// Starts the turn routine of each tracked NPC, mob or pet that turned at rest, and turns the ones
/// that an event look-at turns (the `event_turn` module).
/// Needs [`SchedulerRuntimePlugin`]. The wasm build has no routine cache, so there the plugin
/// does nothing.
pub struct NpcTurnRoutinePlugin;

impl Plugin for NpcTurnRoutinePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<event_turn::EventActorTurns>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    event_turn::drive_event_actor_turns
                        .after(RemoteTransformSet)
                        .after(apply_cutscene_actor_cues)
                        .after(release_cutscene_actors)
                        .before(NpcPresentationMotionSet::Collect),
                    dispatch_npc_turn_routines
                        .after(dispatch_level_up)
                        .after(RemoteTransformSet)
                        .before(dispatch_cutscene_motion),
                    dispatch_self_turn_routines
                        .after(crate::cutscene_self_placement::hold_cutscene_self_placement),
                ),
            );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Whether `name` is one of the turn routines.
pub(super) fn is_turn_routine(name: [u8; 4]) -> bool {
    matches!(&name, b"@tl0" | b"@tr0")
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts the routine that each heading change at rest selects. A first sighting has no old heading
/// and starts nothing.
pub fn dispatch_npc_turn_routines(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    mut prediction: ResMut<EntityPrediction>,
    arrival_timing: Option<Res<NpcArrivalTiming>>,
    mut rests: Local<HashMap<u32, u8>>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    cutscene: Option<Res<CutsceneActorState>>,
    global: Option<Res<GlobalEffectDir>>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
) {
    if arrival_timing.is_some() {
        rests.clear();
    } else {
        rests.retain(|id, _| prediction.by_id.contains_key(id));
    }
    for wire in &scene.snapshot.entities {
        if !plays_turn_routines(wire.kind) {
            continue;
        }
        let turn = if arrival_timing.is_some() {
            prediction.take_turn_at_rest(wire.id)
        } else {
            prediction.by_id.get(&wire.id).and_then(|sample| {
                turn_between_rests(&mut rests, wire.id, wire.heading, !sample.is_chasing())
            })
        };
        let event_moved = cutscene
            .as_ref()
            .is_some_and(|cutscene| cutscene.is_touched(wire.id));
        let Some(routine) = turn_routine_of(wire, event_moved, turn) else {
            continue;
        };
        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        run_routine_on(
            entity,
            &routine,
            None,
            &q_children,
            &q_render,
            &mut q_scheds,
            &mut pending_inserts,
            global.as_deref(),
            &mut commands,
        );
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts the turn routines that an event look-at queued on the local player
/// ([`crate::cutscene_self_placement::CutsceneSelfPlacement`]).
pub fn dispatch_self_turn_routines(
    placement: Option<ResMut<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
    global: Option<Res<GlobalEffectDir>>,
    q_self: Query<Entity, With<IsSelf>>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
) {
    let Some(mut placement) = placement else {
        return;
    };
    let routines = placement.take_turn_routines();
    let Some(entity) = q_self.iter().next() else {
        return;
    };
    for routine in routines {
        let started = run_routine_on(
            entity,
            &routine,
            None,
            &q_children,
            &q_render,
            &mut q_scheds,
            &mut pending_inserts,
            global.as_deref(),
            &mut commands,
        );
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            routine = %fourcc(routine),
            ?started,
            "self turn routine"
        );
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn rule_table_matches_the_recorded_boundaries() {
        assert_eq!(turn_routine_for(0, 64), Some(*b"@tr0"));
        assert_eq!(turn_routine_for(64, 0), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(0, 192), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(192, 0), Some(*b"@tr0"));
        assert_eq!(turn_routine_for(0, 32), None);
        assert_eq!(turn_routine_for(0, 33), Some(*b"@tr0"));
        assert_eq!(turn_routine_for(0, 127), Some(*b"@tr0"));
        assert_eq!(turn_routine_for(0, 128), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(64, 192), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(192, 64), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(0, 129), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(0, 223), Some(*b"@tl0"));
        assert_eq!(turn_routine_for(0, 224), None);
        assert_eq!(turn_routine_for(10, 10), None);
        assert_eq!(turn_routine_for(250, 5), None);
    }

    #[test]
    fn without_a_countdown_a_turn_is_measured_between_rests() {
        const NPC: u32 = 7;
        let mut rests = HashMap::new();
        let mut turn = |heading, at_rest| turn_between_rests(&mut rests, NPC, heading, at_rest);
        assert_eq!(turn(0, true), None, "a first sighting turns nothing");
        assert_eq!(turn(64, false), None);
        assert_eq!(turn(64, true), Some((0, 64)));
        assert_eq!(turn(64, true), None);
    }

    pub(in crate::scheduler_runtime) fn npc() -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: 7,
            act_index: 7,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: Default::default(),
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
            animation: ffxi_proto::decode::animation::NONE,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn a_flagged_npc_starts_no_turn_routine() {
        let mut wire = npc();
        let half_turn = Some((0, 128));
        assert_eq!(turn_routine_of(&wire, false, half_turn), Some(*b"@tl0"));
        assert_eq!(turn_routine_of(&wire, false, None), None);
        wire.char_flags.no_turn_routine = true;
        assert_eq!(turn_routine_of(&wire, false, half_turn), None);
    }

    #[test]
    fn a_rider_a_ranged_attacker_and_an_event_moved_actor_start_no_turn_routine() {
        use ffxi_proto::decode::animation::{ATTACK, CHOCOBO, MOUNT, RANGED};
        let half_turn = Some((0, 128));
        let mut wire = npc();
        assert_eq!(turn_routine_of(&wire, true, half_turn), None);
        for animation in [CHOCOBO, MOUNT, RANGED] {
            wire.animation = animation;
            assert_eq!(turn_routine_of(&wire, false, half_turn), None);
        }
        wire.animation = ATTACK;
        assert_eq!(turn_routine_of(&wire, false, half_turn), Some(*b"@tl0"));
    }

    #[test]
    fn model_2712_turn_routines_play_one_half_of_wlk_then_idl() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loc = root.resolve(53007).expect("model 2712 resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("file reads");
        let schedulers =
            ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers();
        for (name, range) in [
            (*b"@tl0", ffxi_dat::scheduler::MotionClipRange::FirstHalf),
            (*b"@tr0", ffxi_dat::scheduler::MotionClipRange::SecondHalf),
        ] {
            let routine = schedulers
                .iter()
                .find(|s| s.name == name)
                .expect("turn routine");
            let motions: Vec<_> = routine
                .stages
                .iter()
                .filter(|t| t.stage.kind == StageKind::Motion)
                .map(|t| (t.stage.id, t.stage.motion_clip_range, t.stage.max_loops))
                .collect();
            assert_eq!(motions.len(), 2, "{name:?}");
            assert_eq!(motions[0], (*b"wlk?", range, 1), "{name:?}");
            assert_eq!(motions[1].0, *b"idl?", "{name:?}");
            assert_eq!(motions[1].2, 1);
        }
    }
}
