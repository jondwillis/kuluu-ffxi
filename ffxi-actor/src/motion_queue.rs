//! Owned seven-role motion queues, independent of presentation and entity movement.

use std::sync::Arc;

use ffxi_dat::datid::DatId;
use ffxi_dat::skel_anim::SkeletonAnimation;

use crate::channel_sampling::SamplingClock;
use crate::motion_admission::MotionAdmission;
use crate::motion_frame::{FrameInput, FrameNode, InvalidMotionNode, MotionFrame};

pub const MOTION_ROLE_COUNT: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionRole(u8);

impl MotionRole {
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

impl TryFrom<usize> for MotionRole {
    type Error = QueueError;
    fn try_from(value: usize) -> Result<Self, Self::Error> {
        if value < MOTION_ROLE_COUNT {
            Ok(Self(value as u8))
        } else {
            Err(QueueError::InvalidRole(value))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionNodeId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeightPhase {
    Steady,
    Ramping,
    Retiring,
    RampingAndRetiring,
}

/// Logical input to the observed original getter, before its minimum-one clamp.
/// This type does not convert host seconds or select a reference-port frame mode.
#[derive(Debug, Clone, Copy)]
pub struct OriginalMotionDelta(f32);

impl OriginalMotionDelta {
    pub fn new(supplied: f32) -> Result<Self, QueueError> {
        if supplied.is_finite() && supplied >= 0.0 {
            Ok(Self(supplied.max(1.0)))
        } else {
            Err(QueueError::InvalidInput("delta"))
        }
    }
    pub fn effective(self) -> f32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MotionStart {
    KeyClock(f32),
    Aligned,
}

/// Resolved registration after caller admission and resource lookup.
/// Durations use logical delta units; starts and limits use key coordinates.
pub struct MotionRequest {
    pub role: MotionRole,
    pub clip: Arc<SkeletonAnimation>,
    pub start: MotionStart,
    /// Converted through the low signed byte, independently of node retirement.
    pub loops: i32,
    pub speed: f32,
    pub incoming_duration: f32,
    pub outgoing_duration: f32,
    pub influence: f32,
    pub clock_limit: f32,
    pub ready: bool,
}

impl MotionRequest {
    pub fn new(role: MotionRole, clip: Arc<SkeletonAnimation>) -> Self {
        Self {
            role,
            clip,
            start: MotionStart::KeyClock(0.0),
            loops: 0,
            speed: 1.0,
            incoming_duration: 1.0,
            outgoing_duration: 1.0,
            influence: 1.0,
            clock_limit: 0.0,
            ready: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueError {
    InvalidRole(usize),
    InvalidInput(&'static str),
    UnsupportedAlignment,
    NodeIdExhausted,
    ClockOverflow(MotionNodeId),
}

impl std::fmt::Display for QueueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsupported motion queue input: {self:?}")
    }
}
impl std::error::Error for QueueError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionQueueEvent {
    BodyStarted {
        node: MotionNodeId,
    },
    BodyCompleted {
        role: MotionRole,
        node: MotionNodeId,
    },
    NodeRemoved {
        role: MotionRole,
        node: MotionNodeId,
        clip: DatId,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct MotionNodeState {
    pub id: MotionNodeId,
    pub clip: DatId,
    pub phase: WeightPhase,
    pub sample_weight: f32,
    pub influence: f32,
    pub key_clock: f32,
    pub speed: f32,
    pub remaining_loops: i32,
    /// The registered loop count after the low signed byte conversion; it never changes.
    pub requested_loops: i32,
    pub retirement_remaining: f32,
    pub ramp_remaining: f32,
    pub slope: f32,
    pub outgoing_duration: f32,
    pub clock_limit: f32,
    pub ready: bool,
}

struct QueuedMotion {
    state: MotionNodeState,
    clip: Arc<SkeletonAnimation>,
}

impl FrameNode for QueuedMotion {
    fn input(&self) -> FrameInput<'_> {
        FrameInput {
            clip: self.state.ready.then_some(self.clip.as_ref()),
            clock: SamplingClock::Key(self.state.key_clock),
            sample_weight: self.state.sample_weight,
            influence: self.state.influence,
        }
    }
}

impl QueuedMotion {
    fn schedule_retirement(&mut self, duration: f32) {
        let state = &mut self.state;
        match state.phase {
            WeightPhase::Steady => {
                state.phase = WeightPhase::Retiring;
                state.retirement_remaining = duration;
            }
            WeightPhase::Ramping => {
                state.phase = WeightPhase::RampingAndRetiring;
                state.retirement_remaining = duration;
                state.ramp_remaining = duration;
            }
            WeightPhase::Retiring | WeightPhase::RampingAndRetiring if duration <= 1.0 => {
                state.phase = WeightPhase::Retiring;
                state.retirement_remaining = 0.0;
            }
            _ => {}
        }
    }

    fn advance_weight(&mut self, delta: f32) -> bool {
        let state = &mut self.state;
        let ramping = matches!(
            state.phase,
            WeightPhase::Ramping | WeightPhase::RampingAndRetiring
        );
        let retiring = matches!(
            state.phase,
            WeightPhase::Retiring | WeightPhase::RampingAndRetiring
        );
        if ramping {
            state.sample_weight =
                (f64::from(state.sample_weight) + f64::from(delta) * f64::from(state.slope)) as f32;
            state.ramp_remaining -= delta;
        }
        if retiring {
            state.retirement_remaining -= delta;
            if state.retirement_remaining <= 0.0 {
                state.phase = WeightPhase::Retiring;
                state.sample_weight = state.sample_weight.min(1.0);
                return false;
            }
        }
        if ramping && state.ramp_remaining <= 0.0 {
            state.phase = if retiring {
                WeightPhase::Retiring
            } else {
                WeightPhase::Steady
            };
        }
        state.sample_weight = state.sample_weight.clamp(0.0, 1.0);
        true
    }

    fn begin_outgoing(&mut self) {
        let state = &mut self.state;
        if matches!(state.phase, WeightPhase::Steady | WeightPhase::Ramping) {
            state.phase = WeightPhase::RampingAndRetiring;
            state.ramp_remaining = state.outgoing_duration;
            state.retirement_remaining = state.outgoing_duration;
            state.slope = if state.outgoing_duration > 0.0 {
                -state.sample_weight / state.outgoing_duration
            } else {
                0.0
            };
        }
    }

    /// The key clock where the node wraps or completes.
    fn extent(&self) -> f32 {
        if self.state.clock_limit > 0.0 {
            self.state.clock_limit
        } else {
            (self.clip.num_frames - 1) as f32
        }
    }

    fn advance_clock(&mut self, delta: f32) -> Result<bool, QueueError> {
        let extent = self.extent();
        let state = &mut self.state;
        if !state.ready || state.remaining_loops < 0 {
            return Ok(false);
        }
        let increment = if extent == 2.0 && self.clip.key_frame_duration == 1.0 {
            1.0
        } else {
            f64::from(
                (f64::from(self.clip.key_frame_duration) * 0.5 * f64::from(state.speed)) as f32,
            ) * f64::from(delta)
        };
        let candidate = (f64::from(state.key_clock) + increment) as f32;
        if !candidate.is_finite() {
            return Err(QueueError::ClockOverflow(state.id));
        }
        if candidate >= extent || candidate < 0.0 {
            // A crossing consumes one count per update, regardless of how many cycles the step traverses.
            if state.remaining_loops > 0 {
                state.remaining_loops -= 1;
                if state.remaining_loops == 0 {
                    state.remaining_loops = -1;
                    state.speed = 0.0;
                    return Ok(true);
                }
            }
            state.key_clock = f64::from(candidate).rem_euclid(f64::from(extent)) as f32;
        } else {
            state.key_clock = candidate;
        }
        Ok(false)
    }
}

/// Owns clip references and logical queue state, but never publishes entity transforms or advances host time.
#[derive(Default)]
pub struct MotionQueue {
    roles: [Vec<QueuedMotion>; MOTION_ROLE_COUNT],
    next_id: u64,
    events: Vec<MotionQueueEvent>,
}

impl MotionQueue {
    pub fn nodes(&self, role: MotionRole) -> impl ExactSizeIterator<Item = MotionNodeState> + '_ {
        self.roles[role.index()].iter().map(|node| node.state)
    }

    /// Each node of `role` in registration order, with the key clock where it wraps or completes.
    pub fn node_extents(
        &self,
        role: MotionRole,
    ) -> impl ExactSizeIterator<Item = (MotionNodeState, f32)> + '_ {
        self.roles[role.index()]
            .iter()
            .map(|node| (node.state, node.extent()))
    }

    pub fn drain_events(&mut self) -> impl Iterator<Item = MotionQueueEvent> + '_ {
        self.events.drain(..)
    }

    pub fn register(&mut self, request: MotionRequest) -> Result<MotionNodeId, QueueError> {
        validate_request(&request)?;
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(QueueError::NodeIdExhausted)?;
        let id = MotionNodeId(self.next_id);
        let duration = if request.incoming_duration == 0.0 {
            1.0
        } else {
            request.incoming_duration
        };
        let slope = 1.0 / duration;
        if !slope.is_finite() {
            return Err(QueueError::InvalidInput("incoming duration"));
        }
        let nodes = &mut self.roles[request.role.index()];
        let start = match request.start {
            MotionStart::KeyClock(value) => value,
            MotionStart::Aligned => aligned_start(
                nodes.last().ok_or(QueueError::UnsupportedAlignment)?,
                &request,
                duration,
            )?,
        };
        if let Some(outgoing) = nodes.last_mut() {
            outgoing.schedule_retirement(duration);
        }
        nodes.push(QueuedMotion {
            state: MotionNodeState {
                id,
                clip: request.clip.id,
                phase: WeightPhase::Ramping,
                sample_weight: if nodes.is_empty() { 1.0 } else { 0.0 },
                influence: request.influence,
                key_clock: start,
                speed: request.speed,
                remaining_loops: i32::from(request.loops as i8),
                requested_loops: i32::from(request.loops as i8),
                retirement_remaining: 0.0,
                ramp_remaining: duration,
                slope,
                outgoing_duration: request.outgoing_duration,
                clock_limit: request.clock_limit,
                ready: request.ready,
            },
            clip: request.clip,
        });
        let first_retained = nodes.len().saturating_sub(3);
        for node in &mut nodes[..first_retained] {
            node.schedule_retirement(1.0);
        }
        nodes[first_retained].state.sample_weight = 1.0;
        self.next_id = next_id;
        if request.role.index() == 0 {
            self.events.push(MotionQueueEvent::BodyStarted { node: id });
        }
        Ok(id)
    }

    pub fn set_ready(&mut self, id: MotionNodeId, ready: bool) -> bool {
        if let Some(node) = self
            .roles
            .iter_mut()
            .flatten()
            .find(|node| node.state.id == id)
        {
            node.state.ready = ready;
            true
        } else {
            false
        }
    }

    pub fn set_speed(&mut self, id: MotionNodeId, speed: f32) -> Result<bool, QueueError> {
        if !speed.is_finite() {
            return Err(QueueError::InvalidInput("speed"));
        }
        if let Some(node) = self
            .roles
            .iter_mut()
            .flatten()
            .find(|node| node.state.id == id)
        {
            node.state.speed = speed;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Replaces the blend that `id` leaves over when a later request covers its role.
    pub fn set_outgoing_duration(&mut self, id: MotionNodeId, duration: f32) {
        if let Some(node) = self
            .roles
            .iter_mut()
            .flatten()
            .find(|node| node.state.id == id)
        {
            node.state.outgoing_duration = duration.max(0.0);
        }
    }

    /// Makes an endless node end at its next wrap and hold its last key, as a finite pass does.
    /// A node with a loop count keeps it.
    pub fn end_after_current_loop(&mut self, id: MotionNodeId) {
        if let Some(node) = self
            .roles
            .iter_mut()
            .flatten()
            .find(|node| node.state.id == id && node.state.remaining_loops == 0)
        {
            node.state.remaining_loops = 1;
            node.state.requested_loops = 1;
        }
    }

    /// Updates weights and cleanup before clocks within each descending role.
    /// Readiness is a caller-owned snapshot; unavailable nodes retain their chain position until retirement.
    /// Unsupported clock arithmetic retains that clock and returns an error after the preceding weight updates.
    pub fn update(
        &mut self,
        delta: OriginalMotionDelta,
        clocks_allowed: bool,
    ) -> Result<(), QueueError> {
        for index in (0..MOTION_ROLE_COUNT).rev() {
            let role = MotionRole(index as u8);
            let nodes = &mut self.roles[index];
            let tail = nodes.last().map(|node| node.state.id);
            nodes.retain_mut(|node| {
                if node.advance_weight(delta.effective()) {
                    return true;
                }
                if index < 3 && Some(node.state.id) == tail {
                    self.events.push(MotionQueueEvent::BodyCompleted {
                        role,
                        node: node.state.id,
                    });
                    true
                } else {
                    self.events.push(MotionQueueEvent::NodeRemoved {
                        role,
                        node: node.state.id,
                        clip: node.clip.id,
                    });
                    false
                }
            });
            if !clocks_allowed {
                continue;
            }
            let len = nodes.len();
            for (ordinal, node) in nodes.iter_mut().enumerate() {
                if node.advance_clock(delta.effective())? {
                    if index >= 3 {
                        node.begin_outgoing();
                    } else if ordinal + 1 == len {
                        self.events.push(MotionQueueEvent::BodyCompleted {
                            role,
                            node: node.state.id,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    pub fn clear_role(&mut self, role: MotionRole) {
        for node in self.roles[role.index()].drain(..) {
            self.events.push(MotionQueueEvent::NodeRemoved {
                role,
                node: node.state.id,
                clip: node.clip.id,
            });
        }
    }

    pub fn clear(&mut self) {
        for role in (0..MOTION_ROLE_COUNT).rev() {
            self.clear_role(MotionRole(role as u8));
        }
    }

    /// Releases every node and discards notifications belonging to the previous actor or model generation.
    /// Node identifiers remain monotonic so stale identifiers cannot address replacement nodes.
    pub fn reset(&mut self) {
        for role in &mut self.roles {
            role.clear();
        }
        self.events.clear();
    }

    /// Samples raw frame records without allocating intermediary node lists or filtering unavailable nodes.
    pub fn sample(
        &self,
        admission: &MotionAdmission,
        frame: &mut MotionFrame,
    ) -> Result<(), InvalidMotionNode> {
        frame.sample_inputs(
            admission,
            std::array::from_fn(|role| self.roles[role].as_slice()),
        )
    }
}

fn validate_request(request: &MotionRequest) -> Result<(), QueueError> {
    let clip = &request.clip;
    if !(2..=usize::from(u16::MAX)).contains(&clip.num_frames)
        || !clip.key_frame_duration.is_finite()
        || clip.key_frame_duration <= 0.0
        || clip
            .key_frame_sets
            .values()
            .any(|keys| keys.len() < clip.num_frames)
    {
        return Err(QueueError::InvalidInput("clip"));
    }
    for (name, value) in [
        ("speed", request.speed),
        ("influence", request.influence),
        ("incoming duration", request.incoming_duration),
        ("outgoing duration", request.outgoing_duration),
        ("clock limit", request.clock_limit),
    ] {
        if !value.is_finite() {
            return Err(QueueError::InvalidInput(name));
        }
    }
    if request.incoming_duration < 0.0
        || request.outgoing_duration < 0.0
        || !(0.0..=1.0).contains(&request.influence)
    {
        return Err(QueueError::InvalidInput("duration or influence"));
    }
    match request.start {
        MotionStart::KeyClock(clock) if !clock.is_finite() || clock < 0.0 => {
            Err(QueueError::InvalidInput("start clock"))
        }
        MotionStart::Aligned if request.speed < 0.0 || request.clock_limit > 0.0 => {
            Err(QueueError::UnsupportedAlignment)
        }
        _ => Ok(()),
    }
}

fn aligned_start(
    old: &QueuedMotion,
    request: &MotionRequest,
    duration: f32,
) -> Result<f32, QueueError> {
    let old_span = (old.clip.num_frames - 1) as f64 / f64::from(old.clip.key_frame_duration);
    let incoming_span =
        (request.clip.num_frames - 1) as f64 / f64::from(request.clip.key_frame_duration);
    let lead = 0.5
        * f64::from(request.clip.key_frame_duration)
        * f64::from(request.speed)
        * f64::from(duration);
    let span_clock = ((f64::from(old.state.key_clock) + lead) * incoming_span / old_span)
        .rem_euclid(incoming_span);
    let clock = (span_clock * f64::from(request.clip.key_frame_duration)) as f32;
    if clock.is_finite() {
        Ok(clock)
    } else {
        Err(QueueError::UnsupportedAlignment)
    }
}

#[cfg(test)]
mod tests;
