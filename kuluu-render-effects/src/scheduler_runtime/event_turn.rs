//! The turn an event look-at gives a standing NPC, and its turn back at the event end.
//!
//! The drawn yaw eases to the new heading, and a turn of more than 32 heading steps (256 a circle)
//! plays the turn routine of [`super::npc_turn`]. The event end does the same back to the server
//! heading. Reference observation of opcode 0x1E at 15 FPS:
//! docs/npc-talk-turn-observations-implement-084c-w314-20261224.json.
//!
//! The rule reads the exact angle. A talk from behind can turn an NPC by 127.55 steps, and the
//! rounded heading bytes then name the other direction.
//!
//! Opcode 0x4A shares the look-at cue, so its NPC turns ease too; the reference yaw of such a turn
//! is not observed. An event heading that names no target (0x39, 0x4B) is still set at once.

use super::*;
use kuluu_render_actors::combat_stance::{heading_to_rad, EntityPrediction, TurnDirection};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// The share of the remaining angle that one 1/60 s tick leaves.
const TURN_LEFT_PER_TICK: f32 = 0.875;

/// The largest turn that plays no step: 32 heading steps.
const STEPLESS_TURN: f32 = FRAC_PI_4;

/// The remaining angle at which a turn is complete, far below a visible change.
const SETTLED_ANGLE: f32 = 1e-4;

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

/// The NPCs that a running event turned with a look-at, and those on their way back.
///
/// During the event an entry owns the drawn yaw until another cue sets it. On the way back the
/// entry also writes the heading of [`EntityPrediction`], which owns the yaw after the return.
#[derive(Resource, Debug, Default)]
pub struct EventActorTurns {
    by_id: HashMap<u32, EventTurn>,
}

impl EventActorTurns {
    /// Turns NPC `id` from the `drawn` heading to `target`. The step compares the target with the
    /// heading that an unfinished turn goes to, so a repeated look-at starts no second step.
    fn turn(&mut self, id: u32, drawn: f32, target: f32) {
        let from = self.by_id.get(&id).map_or(drawn, |turn| turn.target);
        self.by_id.insert(
            id,
            EventTurn {
                drawn,
                target,
                phase: TurnPhase::Event,
                step: step_for_turn(from, target),
            },
        );
    }

    /// Follows the events that end a turn, in the order of the event log. A cue that sets a heading
    /// takes the yaw of its NPC over.
    fn observe(&mut self, event: &kuluu_snapshot::ViewerEvent) {
        match event {
            kuluu_snapshot::ViewerEvent::CutsceneEnded => {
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
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => self.by_id.clear(),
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

/// Turns actor `id`, drawn at `transform`, to `rotation`. An actor of a kind that plays turn
/// routines eases there through `turns`; any other actor faces there at once.
pub(super) fn look(
    turns: Option<&mut EventActorTurns>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    id: u32,
    transform: &mut Transform,
    rotation: Quat,
) {
    let eases = snapshot
        .and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
        .is_some_and(|entity| npc_turn::plays_turn_routines(entity.kind));
    match turns.filter(|_| eases) {
        Some(turns) => turns.turn(
            id,
            drawn_heading(transform.rotation),
            drawn_heading(rotation),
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
    time: Res<Time>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    global: Option<Res<GlobalEffectDir>>,
    mut turns: ResMut<EventActorTurns>,
    mut prediction: ResMut<EntityPrediction>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
) {
    if turns.by_id.is_empty() {
        return;
    }
    let ticks = time.delta_secs() * kuluu_render_core::frame_clock::ROUTINE_FPS;
    let share_left = TURN_LEFT_PER_TICK.powf(ticks);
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
            let left = short_turn(turn.drawn, turn.target) * share_left;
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
    for (id, entity, step) in steps {
        let flagged = scene
            .snapshot
            .entities
            .iter()
            .any(|wire| wire.id == id && wire.char_flags.no_turn_routine);
        if flagged {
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
