//! Opcode 0x31 SMOVE: a walk that ends at arrival or when its task-local time
//! budget runs out, whichever comes first.
//!
//! Case 0 stores the goal and the signed budget word on the running task, then
//! falls through to the case-1 poll in the same update. The selected walk step
//! in `EventVm::tick_scene` moves the actor only while the budget is
//! positive, then subtracts the frame delay. The poll releases on arrival, or
//! on the first poll that finds the budget nonpositive. An exhausted walk
//! leaves the actor where it stopped: the goal is never snapped. See
//! `smove_budget` and `movement` in docs/event-motion-ownership-observations.json.

use ffxi_dat::event_dat::ZONE_PLAYER_ACTOR;

use super::{EventPosition, SceneAction, EVENT_HEADING_UNITS, MOVE_GOAL_OFS};
use crate::cue::EventCue;
use crate::vm::{ActorLookup, EventVm, StepResult};

/// Budget operand of case 0, after the x, z and y goal operands.
const SMOVE_BUDGET_OFS: usize = 8;
const SMOVE_START: u8 = 0;
const SMOVE_POLL: u8 = 1;

/// The budget after one movement poll that took `delay_units` frame-delay
/// units. The signed word is widened, the delay subtracted in floating point,
/// and the result truncated toward zero and stored back as a word, so a
/// fractional delay of 1.5 from 10 leaves 8.
pub(super) fn budget_after_delay(budget: i16, delay_units: f32) -> i16 {
    (f32::from(budget) - delay_units).trunc() as i32 as i16
}

impl EventVm {
    pub(super) fn smove_opcode(&mut self, op: u8) -> Option<StepResult> {
        match self.byte_at(1) {
            SMOVE_START => {
                self.start_smove();
                self.advance(op);
                None
            }
            SMOVE_POLL => self.poll_smove(op),
            _ => Some(StepResult::Unimplemented(op)),
        }
    }

    /// Store the goal and budget. The player walk is the session's scene lerp;
    /// another actor walks only from a known work position, and an unknown one
    /// stores no goal, so its poll releases without moving.
    fn start_smove(&mut self) {
        let goal = self.position_operands(MOVE_GOAL_OFS, false);
        // The operand is stored as a signed word, so 0x8000 and above is spent.
        let budget = self.getworkofs(SMOVE_BUDGET_OFS, 0) as i16;
        let player = self.scene.as_ref().unwrap().actor == ZONE_PLAYER_ACTOR;
        let motion = if player {
            Some(goal)
        } else {
            let known = self.seed_actor_work_position().is_some();
            self.actor_state.lock().unwrap().movement.walk_spatial = false;
            self.cues.push(EventCue::ActorMove {
                actor: ActorLookup::EVENT_ENTITY,
                goal,
                speed: self.movement_speed(),
                spatial: false,
            });
            known.then_some(goal)
        };
        let scene = self.scene.as_mut().unwrap();
        scene.motion = motion;
        scene.motion_spatial = false;
        scene.motion_settling = false;
        scene.smove_budget = Some(budget);
        scene.controls_position |= player;
    }

    /// Hold while the walk has budget left and has not arrived. An arrival
    /// found here was made by the previous walk step, so the following opcode
    /// runs in this update. An exhausted budget releases with a yield instead:
    /// the original poll that finds it spent advances and yields, one update
    /// after the last step.
    fn poll_smove(&mut self, op: u8) -> Option<StepResult> {
        let scene = self.scene.as_mut().unwrap();
        let exhausted = scene.smove_budget.is_some_and(|budget| budget <= 0);
        if scene.motion.is_some() && !exhausted {
            scene.held = true;
            return Some(StepResult::Waiting);
        }
        scene.held = false;
        scene.smove_budget = None;
        let goal = scene.motion.take();
        self.advance(op);
        if !exhausted {
            return None;
        }
        if let Some(goal) = goal {
            self.face_smove_goal(goal);
        }
        self.update_yielded = true;
        Some(StepResult::Waiting)
    }

    /// The releasing poll still turns the actor toward its goal without moving
    /// it, which shows only when no walk step ran, as with budget zero.
    fn face_smove_goal(&mut self, goal: EventPosition) {
        let player = self.scene.as_ref().unwrap().actor == ZONE_PLAYER_ACTOR;
        let position = {
            let mut actor = self.actor_state.lock().unwrap();
            let Some(current) = actor.movement.position.as_mut() else {
                return;
            };
            let dx = (goal.x - current.x) as f32;
            let dz = (goal.z - current.z) as f32;
            if dx == 0.0 && dz == 0.0 {
                return;
            }
            let heading = ((-dz).atan2(dx) / std::f32::consts::TAU * EVENT_HEADING_UNITS) as i32;
            if heading == current.heading {
                return;
            }
            current.heading = heading;
            *current
        };
        if player {
            self.scene_actions
                .push(SceneAction::PlayerPosition(position));
        } else {
            self.cues.push(EventCue::ActorTransform {
                actor: ActorLookup::EVENT_ENTITY,
                position,
            });
        }
    }
}
