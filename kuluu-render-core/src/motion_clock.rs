//! The shared motion clock publication and the system set that orders actor motion.

use bevy::prelude::*;
use ffxi_actor::motion_clock::{ClockError, MotionClockFrame};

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
    pub fn new(external: bool) -> Self {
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
    pub fn record_error(&mut self, error: ClockDriverError) {
        self.error = Some(error);
    }
    pub fn publish_external(&mut self, frame: MotionClockFrame) -> Result<(), PublicationError> {
        if !self.external {
            return Err(PublicationError::CappedDriverOwnsPublication);
        }
        self.publish(frame)
    }
    pub fn publish(&mut self, frame: MotionClockFrame) -> Result<(), PublicationError> {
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

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorMotionSystems {
    PrepareClock,
    Requests,
    Pose,
}
