//! Resolved motion execution and shared publications, independent of native clip selection.

use bevy::prelude::*;
use ffxi_actor::motion_admission::MotionAdmission;
use ffxi_actor::motion_clock::{
    CappedClockSettings, CappedMotionClock, ClockError, ClockReadings, MotionClockFrame,
    MotionTimestamp,
};
use ffxi_actor::motion_frame::{InvalidMotionNode, MotionFrame};
use ffxi_actor::motion_queue::{MotionQueue, QueueError};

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
