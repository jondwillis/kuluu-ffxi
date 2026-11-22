//! Resolved motion execution and shared publications, independent of native clip selection.

use bevy::prelude::*;
use ffxi_actor::motion_admission::MotionAdmission;
use ffxi_actor::motion_clock::{
    CappedClockSettings, CappedMotionClock, ClockError, ClockReadings, MotionClockFrame,
    MotionTimestamp,
};
use ffxi_actor::motion_frame::{InvalidMotionNode, MotionFrame};
use ffxi_actor::motion_queue::{MotionQueue, QueueError};

use crate::npc_presentation_motion::LocomotionGait;

#[derive(Debug, Clone, Copy)]
pub struct MotionPublication {
    pub sequence: u64,
    pub frame: MotionClockFrame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationError {
    CappedDriverOwnsPublication,
    SequenceExhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockDriverError {
    Timing(ClockError),
    Publication(PublicationError),
}

#[derive(Resource)]
pub struct SharedMotionClock {
    publication: Option<MotionPublication>,
    sequence: u64,
    external: bool,
    error: Option<ClockDriverError>,
}

impl SharedMotionClock {
    fn new(external: bool) -> Self {
        Self {
            publication: None,
            sequence: 0,
            external,
            error: None,
        }
    }
    pub fn publication(&self) -> Option<MotionPublication> {
        self.publication
    }
    pub fn error(&self) -> Option<ClockDriverError> {
        self.error
    }
    pub fn publish_external(&mut self, frame: MotionClockFrame) -> Result<(), PublicationError> {
        if !self.external {
            return Err(PublicationError::CappedDriverOwnsPublication);
        }
        self.publish(frame)
    }
    fn publish(&mut self, frame: MotionClockFrame) -> Result<(), PublicationError> {
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or(PublicationError::SequenceExhausted)?;
        self.publication = Some(MotionPublication { sequence, frame });
        self.sequence = sequence;
        self.error = None;
        Ok(())
    }
}

#[derive(Resource, Default)]
pub struct MotionClockReadings {
    pending: Option<ClockReadings>,
}

impl MotionClockReadings {
    /// Keeps an unconsumed boundary set intact when another provider submits too early.
    pub fn submit(&mut self, readings: ClockReadings) -> Result<(), ClockReadings> {
        if self.pending.is_some() {
            return Err(readings);
        }
        self.pending = Some(readings);
        Ok(())
    }
}

#[derive(Resource)]
struct CappedClockDriver {
    clock: CappedMotionClock,
    settings: CappedClockSettings,
}

/// `None` selects external publications. A capped driver requires explicit timestamp readings.
/// Platform pacing and sleep remain outside the render schedule.
#[derive(Default)]
pub struct ActorMotionClockPlugin {
    pub capped: Option<CappedClockSettings>,
    pub initial_timestamp: u32,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorMotionSystems {
    PrepareClock,
    Requests,
    Pose,
}

impl Plugin for ActorMotionClockPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SharedMotionClock::new(self.capped.is_none()))
            .configure_sets(
                Update,
                (
                    ActorMotionSystems::PrepareClock,
                    ActorMotionSystems::Requests,
                    ActorMotionSystems::Pose,
                )
                    .chain(),
            );
        if let Some(settings) = self.capped {
            app.insert_resource(CappedClockDriver {
                clock: CappedMotionClock::new(MotionTimestamp(self.initial_timestamp)),
                settings,
            })
            .init_resource::<MotionClockReadings>()
            .add_systems(
                Update,
                prepare_clock
                    .in_set(ActorMotionSystems::PrepareClock)
                    .before(crate::ffxi_actor_render::tick_ffxi_render_actors)
                    .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
            );
        }
    }
}

fn prepare_clock(
    mut driver: ResMut<CappedClockDriver>,
    mut input: ResMut<MotionClockReadings>,
    mut shared: ResMut<SharedMotionClock>,
) {
    let Some(readings) = input.pending.take() else {
        return;
    };
    let settings = driver.settings;
    match driver.clock.publish(readings, settings) {
        Ok(frame) => {
            if let Err(error) = shared.publish(frame) {
                shared.error = Some(ClockDriverError::Publication(error));
            }
        }
        Err(error) => shared.error = Some(ClockDriverError::Timing(error)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedMotionError {
    MissingClock,
    Queue(QueueError),
    Frame(InvalidMotionNode),
}

pub(crate) struct PreparedActorMotion {
    pub(crate) queue: MotionQueue,
    pub(crate) frame: MotionFrame,
    admission: MotionAdmission,
    last_publication: Option<u64>,
    pub(crate) clocks_allowed: bool,
}

impl PreparedActorMotion {
    pub(crate) fn new(admission: MotionAdmission) -> Self {
        Self {
            queue: MotionQueue::default(),
            frame: MotionFrame::default(),
            admission,
            last_publication: None,
            clocks_allowed: true,
        }
    }
    pub(crate) fn reset(&mut self) {
        self.queue.reset();
        self.frame = MotionFrame::default();
        self.last_publication = None;
        self.clocks_allowed = true;
    }
    pub(crate) fn prepare(
        &mut self,
        publication: Option<MotionPublication>,
    ) -> Result<(), PreparedMotionError> {
        let result = match publication {
            Some(publication) if self.last_publication != Some(publication.sequence) => {
                self.last_publication = Some(publication.sequence);
                self.queue
                    .update(publication.frame.delta, self.clocks_allowed)
                    .map_err(PreparedMotionError::Queue)
            }
            Some(_) => Ok(()),
            None => Err(PreparedMotionError::MissingClock),
        };
        self.queue
            .sample(&self.admission, &mut self.frame)
            .map_err(PreparedMotionError::Frame)?;
        result
    }
}

/// Upper bound on an actor motion speed; faster movement plays the run clip at most three times its
/// authored rate.
pub const MAX_MOTION_SPEED: f32 = 3.0;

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
    } else if motion_speed <= 0.5 {
        (LocomotionGait::Walk, 3.0 * motion_speed)
    } else {
        (LocomotionGait::Run, motion_speed)
    }
}

/// Motion speed of the input-driven local player, who moves at its packet speed.
///
/// A held move input contributes one full run, or one third under the walk toggle. A positive
/// packet speed scales that by `speed / speed_base`, so a speed effect changes the stride rate with
/// the ground speed. A zero packet speed, such as Bind, leaves the input's motion speed unscaled; the
/// legs keep cycling at the authored rate while the actor stays in place. A zero base carries no
/// authored rate, so it leaves the speed unscaled too.
pub fn self_motion_speed(packet_speed: u8, speed_base: u8, walking: bool) -> f32 {
    let input = if walking {
        kuluu_snapshot::speed::WALK_SPEED_SCALE
    } else {
        1.0
    };
    let ratio = if packet_speed == 0 || speed_base == 0 {
        1.0
    } else {
        f32::from(packet_speed) / f32::from(speed_base)
    };
    (input * ratio).min(MAX_MOTION_SPEED)
}

/// Motion speed of an actor seen moving, from its measured ground speed in yalms per second.
/// `None` for a zero base, which carries no authored rate.
pub fn observed_motion_speed(ground_speed_yps: f32, speed_base: u8) -> Option<f32> {
    (speed_base != 0).then(|| {
        let base_yps = f32::from(speed_base) * kuluu_snapshot::speed::SPEED_TO_YPS;
        (ground_speed_yps.max(0.0) / base_yps).min(MAX_MOTION_SPEED)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_speed_runs_at_the_authored_rate() {
        let speed = self_motion_speed(50, 50, false);
        assert_eq!(speed, 1.0);
        assert_eq!(
            locomotion_for_motion_speed(speed),
            (LocomotionGait::Run, 1.0)
        );
    }

    #[test]
    fn faster_packet_speed_raises_the_run_rate() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(75, 50, false));
        assert_eq!(gait, LocomotionGait::Run);
        assert!((rate - 1.5).abs() < 1e-6);
    }

    #[test]
    fn half_speed_switches_to_a_fast_walk() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(25, 50, false));
        assert_eq!(gait, LocomotionGait::Walk);
        assert!((rate - 1.5).abs() < 1e-6);
    }

    #[test]
    fn just_above_half_speed_runs() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(26, 50, false));
        assert_eq!(gait, LocomotionGait::Run);
        assert!((rate - 0.52).abs() < 1e-6);
    }

    #[test]
    fn walk_toggle_walks_at_the_speed_ratio() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(50, 50, true));
        assert_eq!(gait, LocomotionGait::Walk);
        assert!((rate - 1.0).abs() < 1e-6);
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(75, 50, true));
        assert_eq!(gait, LocomotionGait::Walk);
        assert!((rate - 1.5).abs() < 1e-6);
    }

    #[test]
    fn zero_packet_speed_keeps_the_input_rate() {
        assert_eq!(self_motion_speed(0, 50, false), 1.0);
        assert_eq!(self_motion_speed(50, 0, false), 1.0);
    }

    #[test]
    fn motion_speed_is_capped() {
        assert_eq!(self_motion_speed(255, 50, false), MAX_MOTION_SPEED);
        assert_eq!(observed_motion_speed(40.0, 50), Some(MAX_MOTION_SPEED));
    }

    #[test]
    fn observed_speed_is_relative_to_the_base() {
        assert_eq!(observed_motion_speed(5.0, 50), Some(1.0));
        assert_eq!(observed_motion_speed(7.5, 50), Some(1.5));
        assert_eq!(observed_motion_speed(5.0, 0), None);
        assert_eq!(observed_motion_speed(-1.0, 50), Some(0.0));
    }

    #[test]
    fn stopped_actor_idles_at_the_authored_rate() {
        assert_eq!(
            locomotion_for_motion_speed(0.0),
            (LocomotionGait::Idle, 1.0)
        );
        assert_eq!(
            locomotion_for_motion_speed(0.0001),
            (LocomotionGait::Idle, 1.0)
        );
    }
}
