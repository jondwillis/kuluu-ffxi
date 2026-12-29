use std::collections::HashMap;

use bevy::prelude::*;

use crate::combat_stance::{EntityMotion, MotionSample, NPC_ARRIVAL_WARP_YALMS};

/// Upper bound on an actor motion speed; faster movement plays the run clip at most three times its
/// authored rate.
pub const MAX_MOTION_SPEED: f32 = 3.0;

/// The fastest motion speed that plays the walk clip.
pub const WALK_MOTION_SPEED_LIMIT: f32 = 0.5;

/// Upper bound on the motion speed of an actor that carries monstrosity flags.
pub const MONSTROSITY_MOTION_SPEED_LIMIT: f32 = 1.0;

/// What the server says about one actor that bounds its motion speed
/// (docs/charts/movement-patrol-npc-gait.md). The default bounds it by the measured travel alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GaitSpeedRule {
    /// The current speed is 0, so travel counts as no speed and the value decays.
    pub server_stopped: bool,
    /// The monstrosity flags word is not 0.
    pub monstrosity: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorMotionIdentity {
    pub world_id: u32,
    pub incarnation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocomotionGait {
    Idle,
    Walk,
    Run,
}

/// Locomotion clip and nominal playback rate for one actor motion speed.
///
/// Motion speed is ground speed over the actor's animation base speed (`SpeedBase * 0.1` yalms per
/// second), so 1.0 is the pace the run clip is authored for. At or below 0.0001 the actor idles at
/// the authored rate. Up to 0.5 it walks at three times the motion speed; above that it runs at the
/// motion speed. The walk clip's authored pace is one third of a run, so both clips stay in step
/// with the ground at every speed.
pub fn locomotion_for_motion_speed(motion_speed: f32) -> (LocomotionGait, f32) {
    if motion_speed <= 0.0001 {
        (LocomotionGait::Idle, 1.0)
    } else if motion_speed <= WALK_MOTION_SPEED_LIMIT {
        (LocomotionGait::Walk, 3.0 * motion_speed)
    } else {
        (LocomotionGait::Run, motion_speed)
    }
}

/// Render placement and nominal animation-frame rate share one locomotion decision.
/// DAT key rates remain the animation sampler's responsibility.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActorMotionPresentation {
    pub render_position: Vec3,
    /// The arrival point that the next gameplay frame moves `render_position` toward.
    pub arrival_position: Vec3,
    pub normalized_speed: f32,
    pub gait: LocomotionGait,
    pub playback_rate: f32,
}

impl ActorMotionPresentation {
    /// This sample with its gait and rate picked from at most `limit`.
    pub(crate) fn limited(self, limit: Option<f32>) -> Self {
        match limit {
            Some(limit) if self.normalized_speed > limit => {
                let (gait, playback_rate) = locomotion_for_motion_speed(limit);
                Self {
                    normalized_speed: limit,
                    gait,
                    playback_rate,
                    ..self
                }
            }
            _ => self,
        }
    }

    /// The filtered point `game_ticks` after this gameplay frame. The next frame's step is already
    /// fixed, so a host that renders between two frames moves the actor without a stair step.
    pub(crate) fn render_position_after(&self, game_ticks: f32) -> Vec3 {
        self.render_position
            .lerp(self.arrival_position, filter_fraction(game_ticks))
    }
}

/// Share of the gap to the arrival point that the filter closes in `game_ticks`.
pub(crate) fn filter_fraction(game_ticks: f32) -> f32 {
    1.0 - 0.875_f32.powf(game_ticks)
}

/// Ordered inputs from the owner of actor lifetime and gameplay-frame sampling.
/// Frames belong to one zone generation and one actor incarnation.
#[derive(Message, Debug, Clone, Copy)]
pub enum NpcMotionInput {
    Reset {
        zone_generation: u64,
    },
    Remove {
        actor: ActorMotionIdentity,
    },
    /// Moves the filter value that `from` gathered without a body to the body `to`.
    Adopt {
        from: ActorMotionIdentity,
        to: ActorMotionIdentity,
    },
    Frame {
        zone_generation: u64,
        actor: ActorMotionIdentity,
        arrival_position: Vec3,
        game_ticks: f32,
        animation_base_speed: f32,
        speed_rule: GaitSpeedRule,
        heading_radians: f32,
    },
    /// Ends the pose frames of an actor that stays in the filter, so its drawn point does not jump.
    ReleasePose {
        actor: ActorMotionIdentity,
    },
    /// A frame for an actor that keeps its own pose clock. It feeds the same filter and publishes
    /// only [`ActorMotionPresentations::gait`].
    Gait {
        zone_generation: u64,
        actor: ActorMotionIdentity,
        arrival_position: Vec3,
        game_ticks: f32,
        animation_base_speed: f32,
        speed_rule: GaitSpeedRule,
    },
}

/// One gameplay-frame pose input. Nominal pose time is independent of host rendering.
#[derive(Debug, Clone, Copy)]
pub struct ActorPoseFrame {
    pub presentation: ActorMotionPresentation,
    pub motion: MotionSample,
    /// Nominal skeleton frames; the observed logical tick rate is twice the skeleton rate.
    pub elapsed_frames: f32,
}

#[derive(Default)]
pub struct ActorMotionPresentations {
    by_world_id: HashMap<u32, (ActorMotionIdentity, ActorMotionPresentation)>,
    pose_frames: HashMap<u32, Vec<ActorPoseFrame>>,
    gaits: HashMap<u32, (ActorMotionIdentity, ActorMotionPresentation)>,
}

impl ActorMotionPresentations {
    pub fn get(&self, actor: ActorMotionIdentity) -> Option<&ActorMotionPresentation> {
        self.by_world_id
            .get(&actor.world_id)
            .filter(|(identity, _)| *identity == actor)
            .map(|(_, sample)| sample)
    }

    /// The filter output of an actor that keeps its own pose clock.
    pub fn gait(&self, actor: ActorMotionIdentity) -> Option<&ActorMotionPresentation> {
        self.gaits
            .get(&actor.world_id)
            .filter(|(identity, _)| *identity == actor)
            .map(|(_, sample)| sample)
    }

    /// The gait of another world id, for a mount that takes its rider's.
    pub(crate) fn gait_of(&self, world_id: u32) -> Option<&ActorMotionPresentation> {
        self.gaits.get(&world_id).map(|(_, sample)| sample)
    }

    /// The filter output of an actor, whoever owns its pose clock.
    pub(crate) fn filtered(&self, actor: ActorMotionIdentity) -> Option<&ActorMotionPresentation> {
        self.get(actor).or_else(|| self.gait(actor))
    }

    pub fn clear(&mut self) {
        self.by_world_id.clear();
        self.pose_frames.clear();
        self.gaits.clear();
    }

    /// Frames published in this update for the matching actor; empty means hold the previous pose.
    /// Absence means the caller must use its fallback owner.
    pub fn pose_frames(&self, actor: ActorMotionIdentity) -> Option<&[ActorPoseFrame]> {
        self.get(actor)?;
        Some(
            self.pose_frames
                .get(&actor.world_id)
                .map_or(&[], Vec::as_slice),
        )
    }

    pub fn for_world_id(&self, id: u32) -> Option<&ActorMotionPresentation> {
        self.by_world_id.get(&id).map(|(_, sample)| sample)
    }
}

#[derive(Debug, Clone, Copy)]
struct RenderMotionState {
    previous_arrival: Vec3,
    render_position: Vec3,
    normalized_speed: f32,
}

impl RenderMotionState {
    fn seed(position: Vec3) -> Self {
        Self {
            previous_arrival: position,
            render_position: position,
            normalized_speed: 0.0,
        }
    }

    fn advance(
        &mut self,
        arrival_position: Vec3,
        game_ticks: f32,
        animation_base_speed: f32,
        speed_rule: GaitSpeedRule,
    ) -> ActorMotionPresentation {
        // A warp places the filtered point too, so the actor stands still after it.
        if arrival_position.distance(self.previous_arrival) > NPC_ARRIVAL_WARP_YALMS {
            *self = Self::seed(arrival_position);
            return self.presentation();
        }
        let previous_render = self.render_position;
        self.render_position =
            previous_render.lerp(self.previous_arrival, filter_fraction(game_ticks));
        self.previous_arrival = arrival_position;
        let distance = self.render_position.distance(previous_render);
        self.normalized_speed = if distance <= 0.01 {
            0.0
        } else {
            let speed = if speed_rule.server_stopped {
                0.0
            } else {
                distance / (animation_base_speed * game_ticks / 60.0)
            };
            let limit = if speed_rule.monstrosity {
                MONSTROSITY_MOTION_SPEED_LIMIT
            } else {
                MAX_MOTION_SPEED
            };
            (0.75 * self.normalized_speed + 0.25 * speed).min(limit)
        };
        self.presentation()
    }

    fn presentation(&self) -> ActorMotionPresentation {
        let (gait, playback_rate) = locomotion_for_motion_speed(self.normalized_speed);
        ActorMotionPresentation {
            render_position: self.render_position,
            arrival_position: self.previous_arrival,
            normalized_speed: self.normalized_speed,
            gait,
            playback_rate,
        }
    }
}

#[derive(Resource, Default)]
struct PresentationHistory {
    zone_generation: Option<u64>,
    actors: HashMap<u32, (ActorMotionIdentity, RenderMotionState)>,
}

impl PresentationHistory {
    /// Steps one actor's filter. `None` rejects the frame: a stale zone generation or an input the
    /// filter cannot take. The first frame of an incarnation seeds it at rest.
    fn advance(
        &mut self,
        zone_generation: u64,
        actor: ActorMotionIdentity,
        arrival_position: Vec3,
        game_ticks: f32,
        animation_base_speed: f32,
        speed_rule: GaitSpeedRule,
    ) -> Option<(Vec3, ActorMotionPresentation)> {
        if self.zone_generation != Some(zone_generation)
            || !arrival_position.is_finite()
            || !game_ticks.is_finite()
            || game_ticks <= 0.0
            || !animation_base_speed.is_finite()
            || animation_base_speed <= 0.0
        {
            return None;
        }
        let entry = self
            .actors
            .entry(actor.world_id)
            .or_insert_with(|| (actor, RenderMotionState::seed(arrival_position)));
        if entry.0 != actor {
            *entry = (actor, RenderMotionState::seed(arrival_position));
        }
        let previous_position = entry.1.render_position;
        let sample = entry.1.advance(
            arrival_position,
            game_ticks,
            animation_base_speed,
            speed_rule,
        );
        Some((previous_position, sample))
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NpcPresentationMotionSet {
    Collect,
    Publish,
    Apply,
}

/// Owns filtered NPC presentation for explicitly supplied gameplay frames.
/// The caller supplies lifecycle boundaries before publishing actor frames.
pub struct NpcPresentationMotionPlugin;

impl Plugin for NpcPresentationMotionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EntityMotion>()
            .init_resource::<PresentationHistory>()
            .add_message::<NpcMotionInput>()
            .add_systems(
                Update,
                publish_motion.in_set(NpcPresentationMotionSet::Publish),
            );
    }
}

fn publish_motion(
    mut inputs: MessageReader<NpcMotionInput>,
    mut history: ResMut<PresentationHistory>,
    mut motion: ResMut<EntityMotion>,
) {
    for frames in motion.presentations.pose_frames.values_mut() {
        frames.clear();
    }
    for input in inputs.read() {
        match *input {
            NpcMotionInput::Reset { zone_generation } => {
                history.zone_generation = Some(zone_generation);
                for id in motion
                    .presentations
                    .by_world_id
                    .keys()
                    .copied()
                    .collect::<Vec<_>>()
                {
                    motion.by_id.remove(&id);
                }
                history.actors.clear();
                motion.presentations.clear();
            }
            NpcMotionInput::Remove { actor } => {
                if history
                    .actors
                    .get(&actor.world_id)
                    .is_some_and(|(identity, _)| *identity == actor)
                {
                    history.actors.remove(&actor.world_id);
                    motion.presentations.gaits.remove(&actor.world_id);
                    motion.presentations.pose_frames.remove(&actor.world_id);
                    if motion
                        .presentations
                        .by_world_id
                        .remove(&actor.world_id)
                        .is_some()
                    {
                        motion.by_id.remove(&actor.world_id);
                    }
                }
            }
            NpcMotionInput::Adopt { from, to } => {
                if let Some(entry) = history
                    .actors
                    .get_mut(&from.world_id)
                    .filter(|(identity, _)| *identity == from)
                {
                    entry.0 = to;
                }
                if let Some(entry) = motion
                    .presentations
                    .gaits
                    .get_mut(&from.world_id)
                    .filter(|(identity, _)| *identity == from)
                {
                    entry.0 = to;
                }
            }
            NpcMotionInput::ReleasePose { actor } => {
                let Some(sample) = motion.presentations.get(actor).copied() else {
                    continue;
                };
                motion.presentations.by_world_id.remove(&actor.world_id);
                motion.presentations.pose_frames.remove(&actor.world_id);
                motion.by_id.remove(&actor.world_id);
                motion
                    .presentations
                    .gaits
                    .insert(actor.world_id, (actor, sample));
            }
            NpcMotionInput::Gait {
                zone_generation,
                actor,
                arrival_position,
                game_ticks,
                animation_base_speed,
                speed_rule,
            } => {
                if let Some((_, sample)) = history.advance(
                    zone_generation,
                    actor,
                    arrival_position,
                    game_ticks,
                    animation_base_speed,
                    speed_rule,
                ) {
                    motion
                        .presentations
                        .gaits
                        .insert(actor.world_id, (actor, sample));
                    tracing::trace!(target: "motion", "ACTOR_GAIT id={:#x} normalized={:.6} gait={:?} playback={:.6}", actor.world_id, sample.normalized_speed, sample.gait, sample.playback_rate);
                }
            }
            NpcMotionInput::Frame {
                zone_generation,
                actor,
                arrival_position,
                game_ticks,
                animation_base_speed,
                speed_rule,
                heading_radians,
            } => {
                if !heading_radians.is_finite() {
                    continue;
                }
                if history
                    .actors
                    .get(&actor.world_id)
                    .is_some_and(|(identity, _)| *identity != actor)
                {
                    motion.presentations.pose_frames.remove(&actor.world_id);
                }
                let Some((previous_position, sample)) = history.advance(
                    zone_generation,
                    actor,
                    arrival_position,
                    game_ticks,
                    animation_base_speed,
                    speed_rule,
                ) else {
                    continue;
                };
                let seconds = game_ticks / 60.0;
                let velocity = (sample.render_position - previous_position) / seconds;
                let forward = Vec3::new(heading_radians.cos(), 0.0, heading_radians.sin());
                let right = Vec3::new(-forward.z, 0.0, forward.x);
                let previous_heading = motion
                    .by_id
                    .get(&actor.world_id)
                    .map_or(heading_radians, |previous| previous.last_heading_rad);
                let turn = (heading_radians - previous_heading + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                let motion_sample = MotionSample {
                    last_pos: sample.render_position,
                    speed: velocity.length(),
                    forward_component: velocity.dot(forward),
                    strafe_component: velocity.dot(right),
                    last_heading_rad: heading_radians,
                    heading_rate: turn / seconds,
                    smooth_vx: velocity.x,
                    smooth_vz: velocity.z,
                    moving: sample.gait != LocomotionGait::Idle,
                };
                motion.by_id.insert(actor.world_id, motion_sample);
                motion
                    .presentations
                    .pose_frames
                    .entry(actor.world_id)
                    .or_default()
                    .push(ActorPoseFrame {
                        presentation: sample,
                        motion: motion_sample,
                        elapsed_frames: game_ticks * 0.5,
                    });
                motion.presentations.gaits.remove(&actor.world_id);
                motion
                    .presentations
                    .by_world_id
                    .insert(actor.world_id, (actor, sample));
                tracing::trace!(target: "motion", "NPC_PRESENT id={:#x} pos=({:.6},{:.6},{:.6}) normalized={:.6} gait={:?} playback={:.6}", actor.world_id, sample.render_position.x, sample.render_position.y, sample.render_position.z, sample.normalized_speed, sample.gait, sample.playback_rate);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        initial_arrival: [f32; 3],
        initial_render: [f32; 3],
        initial_speed: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        arrival: [f32; 3],
        ticks: f32,
        base_speed: f32,
        expected_render: [f32; 3],
        expected_speed: f32,
        expected_key_step: Option<f32>,
        key_rate: Option<f32>,
    }

    #[test]
    fn recorded_render_points_speed_and_cadence_match() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("testdata/recorded_npc_presentation.json")).unwrap();
        let mut checked_steps = 0;
        for case in fixture.cases {
            let mut state = RenderMotionState {
                previous_arrival: Vec3::from_array(case.initial_arrival),
                render_position: Vec3::from_array(case.initial_render),
                normalized_speed: case.initial_speed,
            };
            for frame in case.frames {
                let sample = state.advance(
                    Vec3::from_array(frame.arrival),
                    frame.ticks,
                    frame.base_speed,
                    GaitSpeedRule::default(),
                );
                assert!(
                    sample
                        .render_position
                        .distance(Vec3::from_array(frame.expected_render))
                        < 0.002
                );
                assert!((sample.normalized_speed - frame.expected_speed).abs() < 0.0001);
                if let Some(step) = frame.expected_key_step {
                    let expected = sample.playback_rate * frame.key_rate.unwrap();
                    assert!((step - expected).abs() < 0.0001);
                    checked_steps += 1;
                }
            }
        }
        assert_eq!(checked_steps, 45);
    }

    /// Steps a filter at a steady 0.3 yalm per update, a run at base speed 5.
    fn walk_on(
        state: &mut RenderMotionState,
        updates: usize,
        speed_rule: GaitSpeedRule,
    ) -> ActorMotionPresentation {
        let mut sample = state.presentation();
        for _ in 0..updates {
            let arrival = state.previous_arrival + Vec3::X * 0.3;
            sample = state.advance(arrival, 2.0, 5.0, speed_rule);
        }
        sample
    }

    #[test]
    fn a_stopped_server_speed_gives_a_ratio_of_zero_that_is_smoothed() {
        let stopped = GaitSpeedRule {
            server_stopped: true,
            ..Default::default()
        };
        let mut resting = RenderMotionState::seed(Vec3::ZERO);
        assert_eq!(walk_on(&mut resting, 30, stopped).normalized_speed, 0.0);

        let mut moving = RenderMotionState::seed(Vec3::ZERO);
        let before = walk_on(&mut moving, 30, GaitSpeedRule::default()).normalized_speed;
        let after = walk_on(&mut moving, 1, stopped);
        assert!(before > WALK_MOTION_SPEED_LIMIT);
        assert!((after.normalized_speed - 0.75 * before).abs() < 1e-6);
    }

    #[test]
    fn monstrosity_flags_hold_the_motion_speed_at_one() {
        let mut plain = RenderMotionState::seed(Vec3::ZERO);
        let unbounded = walk_on(&mut plain, 30, GaitSpeedRule::default()).normalized_speed;
        assert!(unbounded > MONSTROSITY_MOTION_SPEED_LIMIT);

        let mut monipulator = RenderMotionState::seed(Vec3::ZERO);
        let rule = GaitSpeedRule {
            monstrosity: true,
            ..Default::default()
        };
        let sample = walk_on(&mut monipulator, 30, rule);
        assert_eq!(sample.normalized_speed, MONSTROSITY_MOTION_SPEED_LIMIT);
        assert_eq!(sample.gait, LocomotionGait::Run);
        assert_eq!(sample.playback_rate, MONSTROSITY_MOTION_SPEED_LIMIT);
    }

    fn input(actor: ActorMotionIdentity, generation: u64, x: f32) -> NpcMotionInput {
        NpcMotionInput::Frame {
            zone_generation: generation,
            actor,
            arrival_position: Vec3::new(x, 0.0, 0.0),
            game_ticks: 2.0,
            animation_base_speed: 5.0,
            speed_rule: GaitSpeedRule::default(),
            heading_radians: 0.0,
        }
    }

    fn send(app: &mut App, inputs: impl IntoIterator<Item = NpcMotionInput>) {
        for input in inputs {
            app.world_mut().write_message(input);
        }
        app.update();
    }

    #[test]
    fn lifecycle_messages_release_state_and_reject_stale_frames() {
        let mut app = App::new();
        app.add_plugins(NpcPresentationMotionPlugin);
        let actor = ActorMotionIdentity {
            world_id: 7,
            incarnation: 1,
        };
        send(&mut app, [input(actor, 1, 0.0)]);
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .get(actor)
            .is_none());
        send(
            &mut app,
            [
                NpcMotionInput::Reset { zone_generation: 1 },
                input(actor, 1, 0.0),
                input(actor, 1, 0.3),
            ],
        );
        send(&mut app, [input(actor, 1, 0.6)]);
        assert!(
            app.world()
                .resource::<EntityMotion>()
                .presentations
                .get(actor)
                .unwrap()
                .normalized_speed
                > 0.0
        );
        send(&mut app, [NpcMotionInput::Remove { actor }]);
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .get(actor)
            .is_none());
        send(&mut app, [input(actor, 1, 3.0)]);
        assert_eq!(
            app.world()
                .resource::<EntityMotion>()
                .presentations
                .get(actor)
                .unwrap()
                .render_position
                .x,
            3.0
        );
        send(
            &mut app,
            [
                NpcMotionInput::Reset { zone_generation: 2 },
                input(actor, 1, 100.0),
            ],
        );
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .get(actor)
            .is_none());
        let replacement = ActorMotionIdentity {
            incarnation: 2,
            ..actor
        };
        send(&mut app, [input(replacement, 2, 5.0)]);
        assert_eq!(
            app.world()
                .resource::<EntityMotion>()
                .presentations
                .get(replacement)
                .unwrap()
                .normalized_speed,
            0.0
        );
    }

    #[test]
    fn pose_frames_keep_catchup_order_and_release_on_host_gaps_and_lifecycle_boundaries() {
        let mut app = App::new();
        app.add_plugins(NpcPresentationMotionPlugin);
        let actor = ActorMotionIdentity {
            world_id: 7,
            incarnation: 1,
        };
        send(
            &mut app,
            [
                NpcMotionInput::Reset { zone_generation: 1 },
                input(actor, 1, 0.0),
                input(actor, 1, 0.6),
                input(actor, 1, 1.2),
            ],
        );
        {
            let motion = app.world().resource::<EntityMotion>();
            let frames = motion.presentations.pose_frames(actor).unwrap();
            assert_eq!(frames.len(), 3);
            assert_eq!(frames[0].presentation.gait, LocomotionGait::Idle);
            assert_eq!(frames[2].presentation.gait, LocomotionGait::Walk);
            assert!(frames.iter().all(|frame| frame.elapsed_frames == 1.0));
            assert!(frames[2].motion.moving);
            assert_eq!(
                frames[2].motion.last_pos,
                frames[2].presentation.render_position
            );
        }
        app.update();
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .pose_frames(actor)
            .unwrap()
            .is_empty());
        let replacement = ActorMotionIdentity {
            incarnation: 2,
            ..actor
        };
        send(
            &mut app,
            [
                input(actor, 1, 2.0),
                input(replacement, 1, 5.0),
                NpcMotionInput::Remove { actor },
            ],
        );
        {
            let motion = app.world().resource::<EntityMotion>();
            assert!(motion.presentations.pose_frames(actor).is_none());
            let frames = motion.presentations.pose_frames(replacement).unwrap();
            assert_eq!(frames.len(), 1);
            assert_eq!(
                frames[0].presentation.render_position,
                Vec3::new(5.0, 0.0, 0.0)
            );
        }
        send(
            &mut app,
            [
                NpcMotionInput::Reset { zone_generation: 2 },
                input(replacement, 1, 6.0),
            ],
        );
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .pose_frames(replacement)
            .is_none());
        send(
            &mut app,
            [
                input(replacement, 2, 7.0),
                NpcMotionInput::Remove { actor: replacement },
            ],
        );
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .pose_frames(replacement)
            .is_none());
    }

    #[test]
    fn invalid_samples_do_not_poison_a_live_actor() {
        let mut app = App::new();
        app.add_plugins(NpcPresentationMotionPlugin);
        let actor = ActorMotionIdentity {
            world_id: 7,
            incarnation: 1,
        };
        send(
            &mut app,
            [
                NpcMotionInput::Reset { zone_generation: 1 },
                input(actor, 1, 0.0),
            ],
        );
        let original = *app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .get(actor)
            .unwrap();
        for (position, ticks, speed) in [
            (f32::NAN, 2.0, 5.0),
            (1.0, 0.0, 5.0),
            (1.0, 2.0, 0.0),
            (1.0, f32::INFINITY, 5.0),
        ] {
            send(
                &mut app,
                [NpcMotionInput::Frame {
                    zone_generation: 1,
                    actor,
                    arrival_position: Vec3::new(position, 0.0, 0.0),
                    game_ticks: ticks,
                    animation_base_speed: speed,
                    speed_rule: GaitSpeedRule::default(),
                    heading_radians: 0.0,
                }],
            );
            assert_eq!(
                *app.world()
                    .resource::<EntityMotion>()
                    .presentations
                    .get(actor)
                    .unwrap(),
                original
            );
        }
    }
}
