//! The turn an event look-at or yaw gives a standing NPC, and its turn back at the event end.
//!
//! The drawn yaw eases to the new heading, and a turn of more than 32 heading steps (256 a circle)
//! plays the turn routine of [`super::npc_turn`]. The event end does the same back to the server
//! heading. Reference observation of opcode 0x1E at 15 FPS:
//! docs/npc-talk-turn-observations-implement-084c-w314-20261224.json.
//!
//! The rule reads the exact angle. A talk from behind can turn an NPC by 127.55 steps, and the
//! rounded heading bytes then name the other direction.
//!
//! Opcode 0x4A shares the look-at cue, so its NPC turns ease too, but they play no step. In event 36
//! of zone 261 the reference eased four such turns of 54 to 133 degrees and ran no turn routine,
//! while the local player's 0x4A turns in the same event played one
//! (docs/event36-op4a-turn-step-reference-implement-084c-w759-20261226.json). Whether the event end
//! turns such an NPC back with a step is not observed. A 0x4B yaw eases the same way
//! (docs/event-758-pause-causes-static-implement-d433-w7-20261225.json). The 0x39 facing is still
//! set at once.
//!
//! An actor whose model is not ready when a step would start plays none, and the step is not
//! played later; the yaw still eases. Identified binary 30261102_0: the turn selector
//! (0x1008AF60) returns while the model-ready bit (+0x120 bit 0x200, cleared by the teardown
//! 0x10092900) is clear, and its caller (0x1008CDF0 block) records the new heading regardless.
//! So the turn back of an actor that 0x96 rebuilds at the event end has no step: zone 252 event
//! 189 (docs/event-model-variant-end-and-motion-paired-implement-d433-w111-20261226.json).
//!
//! Opcode 0x59 cases 0 and 1 scale the share of the angle that a tick closes, until the event end.
//! The turn back runs at the usual rate (docs/charts/npc-event-opcodes-stepped-over.md).
//!
//! The event script waits at 0x70 or 0x76 for a turn. Each turn cue gets one report, when the drawn
//! heading is within [`TURN_DONE_ANGLE`] of the event heading or nothing eases it.

use super::*;
use kuluu_render_actors::combat_stance::{heading_to_rad, EntityPrediction, TurnDirection};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// The share of the remaining angle that one 1/60 s tick closes at the usual rate.
const TURN_CLOSED_PER_TICK: f32 = 0.125;

/// The largest turn that plays no step: 32 heading steps.
const STEPLESS_TURN: f32 = FRAC_PI_4;

/// The remaining angle at which a turn is complete, far below a visible change.
const SETTLED_ANGLE: f32 = 1e-4;

/// The difference from the event heading at or below which 0x70 and 0x76 no longer wait: 16 of 4096.
const TURN_DONE_ANGLE: f32 = 16.0 * TAU / 4096.0;

/// How long an actor has no model after an event asks for a rebuild: 15 updates at the 30 a second
/// of the baseline. A measured value; sites took 12 to 15 updates
/// (docs/event36-loadwait-hold-reference-implement-084c-w306-20261225.json).
const MODEL_LOAD_SECS: f32 = 15.0 / 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TurnPhase {
    /// The event holds the NPC at the turn's target.
    Event,
    /// The event ended and the way back is not set yet.
    Ended,
    /// The NPC eases back to its server heading.
    Return,
}

/// Headings are in radians, in the basis of [`heading_to_rad`].
#[derive(Debug, Clone, Copy)]
struct EventTurn {
    drawn: f32,
    target: f32,
    phase: TurnPhase,
    /// The turn routine that waits to start.
    step: Option<[u8; 4]>,
}

/// The NPCs that a running event turned, and those on their way back.
///
/// During the event an entry owns the drawn yaw until another cue sets it. On the way back the
/// entry also writes the heading of [`EntityPrediction`], which owns the yaw after the return.
#[derive(Resource, Debug, Default)]
pub struct EventActorTurns {
    by_id: HashMap<u32, EventTurn>,
    /// Turn cues with no report yet: the actor as the cue names it, and its id where it has one.
    awaiting: Vec<(kuluu_snapshot::CutsceneActor, Option<u32>)>,
    /// The seconds until the reference has a model again, for each NPC that a model cue rebuilds.
    /// The renderer can publish the new model within an update, so its build mark alone does not
    /// show the rebuild.
    rebuilt: HashMap<u32, f32>,
}

impl EventActorTurns {
    /// Turns NPC `id` from the `drawn` heading to `target`. The step compares the target with the
    /// heading that an unfinished turn goes to, so a repeated look-at starts no second step.
    /// `plays_step` false starts none at all.
    fn turn(&mut self, id: u32, drawn: f32, target: f32, plays_step: bool) {
        let from = self.by_id.get(&id).map_or(drawn, |turn| turn.target);
        self.by_id.insert(
            id,
            EventTurn {
                drawn,
                target,
                phase: TurnPhase::Event,
                step: step_for_turn(from, target).filter(|_| plays_step),
            },
        );
    }

    /// Follows the events that end a turn, in the order of the event log. A cue that sets a heading
    /// takes the yaw of its NPC over.
    fn observe(&mut self, event: &kuluu_snapshot::ViewerEvent) {
        match event {
            kuluu_snapshot::ViewerEvent::CutsceneEnded => {
                self.awaiting.clear();
                for turn in self.by_id.values_mut() {
                    if turn.phase == TurnPhase::Event {
                        turn.phase = TurnPhase::Ended;
                    }
                }
            }
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::ActorTransform { actor, .. }
                    | CutsceneCue::ActorPlace { actor, .. }
                    | CutsceneCue::ActorFace { actor, .. },
            } => {
                if let kuluu_snapshot::CutsceneActor::Entity { server_id } = actor {
                    self.by_id.remove(server_id);
                }
            }
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::ActorFlag {
                        target: kuluu_snapshot::CutsceneActor::Entity { server_id },
                        flag:
                            kuluu_snapshot::EventActorFlag::ModelMode
                            | kuluu_snapshot::EventActorFlag::ModelVariantLow
                            | kuluu_snapshot::EventActorFlag::ModelVariantHigh,
                        ..
                    },
            } => {
                self.rebuilt.insert(*server_id, MODEL_LOAD_SECS);
            }
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => {
                self.by_id.clear();
                self.awaiting.clear();
                self.rebuilt.clear();
            }
            _ => {}
        }
    }
}

/// Passes one event-log entry to the turns, where the profile has them.
pub(super) fn observe(turns: Option<&mut EventActorTurns>, event: &kuluu_snapshot::ViewerEvent) {
    if let Some(turns) = turns {
        turns.observe(event);
    }
}

/// Asks for the report of one turn cue.
pub(super) fn await_turn(
    turns: Option<&mut EventActorTurns>,
    actor: kuluu_snapshot::CutsceneActor,
    id: Option<u32>,
) {
    if let Some(turns) = turns {
        turns.awaiting.push((actor, id));
    }
}

/// Turns actor `id`, drawn at `transform`, to `rotation`. An actor of a kind that plays turn
/// routines eases there through `turns`; any other actor faces there at once.
pub(super) fn look(
    turns: Option<&mut EventActorTurns>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    id: u32,
    transform: &mut Transform,
    rotation: Quat,
    plays_step: bool,
) {
    let eases = snapshot
        .and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
        .is_some_and(|entity| npc_turn::plays_turn_routines(entity.kind));
    match turns.filter(|_| eases) {
        Some(turns) => turns.turn(
            id,
            drawn_heading(transform.rotation),
            drawn_heading(rotation),
            plays_step,
        ),
        None => transform.rotation = rotation,
    }
}

/// The heading of a drawn rotation, in the basis of [`heading_to_rad`].
fn drawn_heading(rotation: Quat) -> f32 {
    -rotation.to_euler(EulerRot::YXZ).0
}

/// The short way from `from` to `to`, positive for an increasing heading. An exact half turn
/// decreases it, as `heading_turn_direction` has it for server turns.
fn short_turn(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

fn step_for_turn(from: f32, to: f32) -> Option<[u8; 4]> {
    let turn = short_turn(from, to);
    (turn.abs() > STEPLESS_TURN).then(|| {
        npc_turn::routine_of(if turn > 0.0 {
            TurnDirection::Right
        } else {
            TurnDirection::Left
        })
    })
}

/// Eases the yaw of each turning NPC and starts its turn step.
///
/// Runs after the prediction and the event end wrote the frame's transforms, because it replaces
/// their yaw, and before the NPC presentation reads the predicted heading.
pub fn drive_event_actor_turns(
    (time, routine_clock): (Res<Time>, Option<Res<RoutineClock>>),
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    global: Option<Res<GlobalEffectDir>>,
    cutscene: Option<Res<CutsceneActorState>>,
    mut turns: ResMut<EventActorTurns>,
    mut prediction: ResMut<EntityPrediction>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    q_building: Query<(), With<kuluu_render_actors::routine_timeline::ActorBuildPending>>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
) {
    // A cue of this update holds its whole load time, so the check comes before the countdown.
    let rebuilt: HashSet<u32> = turns.rebuilt.keys().copied().collect();
    let elapsed = time.delta_secs();
    turns.rebuilt.retain(|_, left| {
        *left -= elapsed;
        *left > 0.0
    });
    if turns.by_id.is_empty() && turns.awaiting.is_empty() {
        return;
    }
    // The reference's actor update runs one easing step for each routine frame of the update
    // (docs/charts/combat-low-frame-rate-clocks.md).
    let ticks = routine_delta_secs(&time, routine_clock.as_deref())
        * kuluu_render_core::frame_clock::ROUTINE_FPS;
    let share_left = |id: u32| {
        let rate = cutscene
            .as_ref()
            .and_then(|cutscene| cutscene.event_flags_of(id))
            .map_or(1.0, |flags| flags.turn_rate());
        (1.0 - TURN_CLOSED_PER_TICK * rate)
            .clamp(0.0, 1.0)
            .powf(ticks)
    };
    let mut steps = Vec::new();
    turns.by_id.retain(|&id, turn| {
        let Some(&entity) = tracked.by_id.get(&id) else {
            return false;
        };
        let returning = turn.phase != TurnPhase::Event;
        if returning {
            // An NPC that walks off faces its travel, which the prediction draws.
            let Some(sample) = prediction.by_id.get(&id).filter(|s| !s.is_chasing()) else {
                return false;
            };
            let home = heading_to_rad(sample.target_heading);
            if turn.phase == TurnPhase::Ended {
                turn.step = step_for_turn(turn.target, home);
                turn.phase = TurnPhase::Return;
            }
            turn.target = home;
        }
        if let Some(step) = turn.step.take() {
            steps.push((id, entity, step));
        }
        if turn.drawn != turn.target {
            let left = short_turn(turn.drawn, turn.target) * share_left(id);
            turn.drawn = if left.abs() < SETTLED_ANGLE {
                turn.target
            } else {
                turn.target - left
            };
            if let Ok(mut transform) = q_xform.get_mut(entity) {
                transform.rotation = Quat::from_rotation_y(-turn.drawn);
            }
        }
        if returning {
            if let Some(sample) = prediction.by_id.get_mut(&id) {
                sample.rendered_heading_rad = turn.drawn;
            }
        }
        !returning || turn.drawn != turn.target
    });
    let EventActorTurns {
        by_id, awaiting, ..
    } = &mut *turns;
    awaiting.retain(|&(actor, id)| {
        let turning = id.and_then(|id| by_id.get(&id)).is_some_and(|turn| {
            turn.phase == TurnPhase::Event
                && short_turn(turn.drawn, turn.target).abs() > TURN_DONE_ANGLE
        });
        if !turning {
            motion_done.write(CutsceneMotionDone {
                actor,
                key: ffxi_event::TURN_HOLD_KEY,
            });
        }
        turning
    });
    for (id, entity, step) in steps {
        let flagged = scene.snapshot.entities.iter().any(|wire| {
            wire.id == id
                && (wire.char_flags.no_turn_routine || !npc_turn::pose_allows_turn_routine(wire))
        });
        let turns_stepless = cutscene
            .as_ref()
            .and_then(|cutscene| cutscene.event_flags_of(id))
            .is_some_and(|flags| flags.op_86);
        let rebuilding = rebuilt.contains(&id) || q_building.contains(entity);
        if flagged || turns_stepless || rebuilding {
            continue;
        }
        run_routine_on(
            entity,
            &step,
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
