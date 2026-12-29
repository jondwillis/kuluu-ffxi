//! The drawn point of an actor that a running event walks.
//!
//! The event VM moves its actor to a new point on each update. The reference draws the actor at a
//! low-pass of that point, with the filter that also draws NPC arrivals
//! ([`crate::npc_presentation_motion::filter_fraction`]). So a walk speeds up from rest and closes
//! its last gap after the script has arrived. A placement moves both points at once and leaves
//! the filtered velocity to decay, so a placement during a run keeps the run clip and its rate.
//! The recorded steps are in docs/event-walk-drawn-point-implement-084c-w605-20261226.json.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::npc_presentation_motion::filter_fraction;
use kuluu_render_core::components::WorldEntity;

/// Seconds between two steps of an event walk: the session's `EVENT_TICK_PERIOD`.
const EVENT_STEP_SECS: f32 = 0.034;

/// How long the last step's speed stands for the scripted speed. A frame that receives no step
/// between two steps then shows no dip in the drawn speed.
const STEP_HOLD_SECS: f32 = 2.0 * EVENT_STEP_SECS;

/// The longest scripted step that is travel, in yalms. A longer one is a jump to another spot.
const LONGEST_STEP_YALMS: f32 = 2.0;

/// The gap and the speed below which a finished walk is at rest.
const SETTLED_YALMS: f32 = 1e-3;

const GAME_TICKS_PER_SEC: f32 = 60.0;

/// One actor's scripted point and the drawn point that follows it, in Bevy space.
#[derive(Debug, Clone, Copy)]
struct EventWalk {
    goal: Vec3,
    goal_velocity: Vec3,
    drawn: Vec3,
    velocity: Vec3,
    since_step: f32,
    step_pending: bool,
    stepped: bool,
    /// The last movement of the script was a placement, not a walk step.
    placed: bool,
}

impl EventWalk {
    fn at_rest(point: Vec3) -> Self {
        Self {
            goal: point,
            goal_velocity: Vec3::ZERO,
            drawn: point,
            velocity: Vec3::ZERO,
            since_step: STEP_HOLD_SECS,
            step_pending: false,
            stepped: false,
            placed: false,
        }
    }

    /// Moves the walk to a placement: both points take the new spot at once, the scripted speed
    /// is zero, and the filtered velocity carries on from its last value.
    fn place(&mut self, point: Vec3) {
        self.goal = point;
        self.drawn = point;
        self.goal_velocity = Vec3::ZERO;
        self.since_step = 0.0;
        self.step_pending = false;
        self.placed = true;
    }

    fn step(&mut self, goal: Vec3) {
        let step = goal - self.goal;
        if step.length() > LONGEST_STEP_YALMS {
            // A walk at rest would end before its new point is drawn; a placement keeps the
            // velocity filter of a walk in progress.
            self.place(goal);
            return;
        }
        self.placed = false;
        self.goal = goal;
        if step != Vec3::ZERO {
            self.goal_velocity = step / EVENT_STEP_SECS;
            self.since_step = 0.0;
            self.step_pending = true;
        }
    }

    fn advance(&mut self, dt: f32) {
        let share = filter_fraction(dt * GAME_TICKS_PER_SEC);
        let scripted = if self.since_step < STEP_HOLD_SECS {
            self.goal_velocity
        } else {
            Vec3::ZERO
        };
        self.drawn = self.drawn.lerp(self.goal, share);
        self.velocity = self.velocity.lerp(scripted, share);
        self.since_step += dt;
        self.stepped = std::mem::take(&mut self.step_pending);
    }

    fn settled(&self) -> bool {
        self.since_step >= STEP_HOLD_SECS
            && self.drawn.distance(self.goal) < SETTLED_YALMS
            && self.velocity.length() < SETTLED_YALMS
    }
}

/// How a walked actor moves in this frame, for the motion sampler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventWalkMotion {
    /// The drawn velocity, in yalms per second.
    pub velocity: Vec3,
    /// The script moved the actor in this frame.
    pub stepped: bool,
    /// The script placed the actor and has sent no walk step since.
    pub placed: bool,
}

/// The actors that an event walks, by server id.
#[derive(Debug, Default)]
pub struct EventWalks {
    by_id: HashMap<u32, EventWalk>,
}

impl EventWalks {
    /// Moves the scripted point of `id` to `goal`. An actor with no walk starts at rest at `from`.
    pub fn step(&mut self, id: u32, from: Vec3, goal: Vec3) {
        self.by_id
            .entry(id)
            .or_insert_with(|| EventWalk::at_rest(from))
            .step(goal);
    }

    /// Ends the walk of `id`.
    pub fn end(&mut self, id: u32) {
        self.by_id.remove(&id);
    }

    /// Moves the walk of `id`, when it has one, to a placement at `point`. The walk keeps its
    /// velocity filter so a placement during a run holds the run clip and its rate.
    pub fn place(&mut self, id: u32, point: Vec3) {
        if let Some(walk) = self.by_id.get_mut(&id) {
            walk.place(point);
        }
    }

    /// The scripted point of `id` while its walk runs.
    pub fn goal(&self, id: u32) -> Option<Vec3> {
        self.by_id.get(&id).map(|walk| walk.goal)
    }

    pub fn motion(&self, id: u32) -> Option<EventWalkMotion> {
        self.by_id.get(&id).map(|walk| EventWalkMotion {
            velocity: walk.velocity,
            stepped: walk.stepped,
            placed: walk.placed,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn clear(&mut self) {
        self.by_id.clear();
    }

    /// Advances every walk by `dt` seconds and returns the drawn points. A walk at rest ends one
    /// frame after its last point is drawn.
    fn advance(&mut self, dt: f32) -> Vec<(u32, Vec3)> {
        self.by_id.retain(|_, walk| !walk.settled());
        self.by_id
            .iter_mut()
            .map(|(&id, walk)| {
                walk.advance(dt);
                let drawn = if walk.settled() {
                    walk.goal
                } else {
                    walk.drawn
                };
                (id, drawn)
            })
            .collect()
    }
}

/// Draws each actor that an event walks at its filtered point.
///
/// Runs after the event cues, which write the scripted point, and before the motion sampler.
pub fn ease_event_walks(
    time: Res<Time>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut state: ResMut<crate::cutscene_actor_state::CutsceneActorState>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
) {
    if state.walks().is_empty() {
        return;
    }
    let mut lost = Vec::new();
    for (id, drawn) in state.walks_mut().advance(time.delta_secs()) {
        match tracked
            .by_id
            .get(&id)
            .and_then(|&entity| q_xform.get_mut(entity).ok())
        {
            Some(mut transform) => transform.translation = drawn,
            None => lost.push(id),
        }
    }
    for id in lost {
        state.walks_mut().end(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTOR: u32 = 9;
    /// The share of a gap that stays after one 2-tick update.
    const KEPT: f32 = 0.765_625;
    const TWO_TICKS: f32 = 2.0 / GAME_TICKS_PER_SEC;

    /// Walks `updates` steps of `cruise` yalms and returns the drawn steps.
    fn walk(walks: &mut EventWalks, from: f32, cruise: f32, updates: usize) -> Vec<f32> {
        let mut drawn = from;
        (1..=updates)
            .map(|n| {
                let goal = Vec3::X * (from + cruise * n as f32);
                walks.step(ACTOR, Vec3::X * from, goal);
                let next = walks.advance(TWO_TICKS)[0].1.x;
                let step = next - drawn;
                drawn = next;
                step
            })
            .collect()
    }

    /// 17846782 at 384.26 s of the Ceizak event 36 trace.
    #[test]
    fn a_walk_from_rest_draws_the_recorded_steps() {
        let steps = walk(&mut EventWalks::default(), 0.0, 0.1335, 8);
        let recorded = [0.031, 0.055, 0.073, 0.088, 0.098, 0.106, 0.113, 0.118];
        for (step, recorded) in steps.iter().zip(recorded) {
            assert!((step - recorded).abs() < 0.0015, "{steps:?}");
        }
    }

    #[test]
    fn the_drawn_velocity_ramps_as_the_drawn_steps_do() {
        let mut walks = EventWalks::default();
        walk(&mut walks, 0.0, 0.3, 1);
        let first = walks.motion(ACTOR).unwrap();
        assert!(first.stepped);
        let cruise = 0.3 / EVENT_STEP_SECS;
        assert!((first.velocity.x - cruise * (1.0 - KEPT)).abs() < 1e-3);
    }

    #[test]
    fn the_gap_closes_after_the_script_arrives_and_the_walk_ends() {
        let mut walks = EventWalks::default();
        walk(&mut walks, 0.0, 0.1335, 60);
        let goal = walks.goal(ACTOR).unwrap();
        let drawn = walks.advance(TWO_TICKS)[0].1;
        assert!(!walks.motion(ACTOR).unwrap().stepped);
        assert!(drawn.x < goal.x - 0.2);
        let mut last = drawn;
        for _ in 0..60 {
            if let Some(&(_, point)) = walks.advance(TWO_TICKS).first() {
                last = point;
            }
        }
        assert_eq!(last, goal);
        assert_eq!(walks.motion(ACTOR), None);
    }

    #[test]
    fn a_walk_after_a_placement_starts_from_rest() {
        let mut walks = EventWalks::default();
        let first = walk(&mut walks, 0.0, 0.3, 30);
        assert!(first[29] > 0.299);
        walks.end(ACTOR);
        let next = walk(&mut walks, 50.0, 0.3, 1);
        assert!((next[0] - 0.3 * (1.0 - KEPT)).abs() < 1e-3);
    }

    #[test]
    fn a_step_longer_than_travel_is_drawn_at_once() {
        let mut walks = EventWalks::default();
        walks.step(ACTOR, Vec3::ZERO, Vec3::X * 5.0);
        assert_eq!(walks.advance(TWO_TICKS), [(ACTOR, Vec3::X * 5.0)]);
        assert_eq!(walks.motion(ACTOR).unwrap().velocity, Vec3::ZERO);
    }

    /// Zone 261 event 36, actor 17846785 at 169.62 s: a placement during a run moves both points
    /// at once, keeps the filtered velocity decaying, and sends no walk step.
    #[test]
    fn a_placement_keeps_the_walk_velocity_and_moves_both_points() {
        let mut walks = EventWalks::default();
        walk(&mut walks, 0.0, 0.14, 30);
        let before = walks.motion(ACTOR).unwrap();
        assert!(before.velocity.x > 4.0);
        assert!(!before.placed);
        walks.place(ACTOR, Vec3::new(50.0, 0.0, 20.0));
        let (_, drawn) = walks.advance(TWO_TICKS)[0];
        assert_eq!(drawn, Vec3::new(50.0, 0.0, 20.0));
        let after = walks.motion(ACTOR).unwrap();
        assert!(!after.stepped);
        assert!(after.placed);
        assert!((after.velocity.x - before.velocity.x * KEPT).abs() < 1e-3);
        // A walk step from the place carries on with the decayed velocity.
        walks.step(
            ACTOR,
            Vec3::new(50.0, 0.0, 20.0),
            Vec3::new(50.14, 0.0, 20.0),
        );
        walks.advance(TWO_TICKS);
        let resumed = walks.motion(ACTOR).unwrap();
        assert!(resumed.stepped);
        assert!(!resumed.placed);
        assert!(resumed.velocity.x > after.velocity.x);
    }

    #[test]
    fn a_placement_of_an_actor_without_a_walk_starts_none() {
        let mut walks = EventWalks::default();
        walks.place(ACTOR, Vec3::X * 3.0);
        assert_eq!(walks.motion(ACTOR), None);
        assert!(walks.advance(TWO_TICKS).is_empty());
    }
}
