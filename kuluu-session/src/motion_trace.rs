//! Per-actor motion playback trace for the agent socket `motion_trace` command.
//!
//! The window host pushes one sample per frame while a trace runs. The socket
//! decoder starts, reads, and stops the trace without waiting for a frame. The
//! recorder only stores samples; it never changes playback.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// Samples kept when `start` names no capacity: about 68 s at 60 frames per second.
pub const DEFAULT_CAPACITY: usize = 4096;
pub const MAX_CAPACITY: usize = 65536;

/// Seconds on this process's monotonic clock. Every sample and every `clock`
/// reply uses it, so a reader can align the trace with its own clock.
pub fn host_seconds() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionTraceOp {
    /// Clear the buffer and record from the next frame.
    Start,
    /// Return the buffered samples.
    Read,
    /// Stop recording. Buffered samples stay readable.
    Stop,
    /// Return only `host_s`, for clock alignment.
    Clock,
}

/// The completion motion that owns an actor's pose.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MotionTraceStage {
    pub clip: String,
    pub loop_limit: Option<u32>,
    pub unlimited: bool,
}

/// The newest clip in one coordinator slot.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MotionTraceLayer {
    pub slot: u8,
    pub clip: String,
    pub frame: f32,
    /// The frame where `frame` wraps or completes.
    pub extent: f32,
    /// An explicit key extent replaces the clip's authored extent.
    pub custom_extent: bool,
    pub loops_completed: u32,
    /// Clip plays before the layer completes. `None` loops without a limit.
    pub loop_limit: Option<u32>,
    pub finished: bool,
    /// A blend from the previous clip is still running.
    pub blending: bool,
}

/// Where a traced actor is and where its last position packet sends it, in Bevy axes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MotionTracePlace {
    /// The drawn model root.
    pub drawn: [f32; 3],
    /// The arrival point, before any drawing filter.
    pub arrival: [f32; 3],
    /// The last confirmed server position.
    pub target: [f32; 3],
    /// The last wire heading byte.
    pub heading: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MotionTraceActor {
    /// The server entity id.
    pub id: u32,
    pub place: Option<MotionTracePlace>,
    pub stage: Option<MotionTraceStage>,
    pub layers: Vec<MotionTraceLayer>,
}

/// Every traced actor after one pose update.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MotionTraceSample {
    pub host_s: f64,
    /// The Bevy frame count.
    pub frame: u32,
    pub actors: Vec<MotionTraceActor>,
}

/// One `{"type":"motion_trace",...}` socket line.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename = "motion_trace")]
pub struct MotionTraceReply {
    pub op: MotionTraceOp,
    pub host_s: f64,
    pub active: bool,
    pub ids: Option<Vec<u32>>,
    pub capacity: usize,
    /// Samples lost to a full buffer since `start`.
    pub dropped: u64,
    pub samples: Vec<MotionTraceSample>,
}

/// The shared trace buffer.
#[derive(Debug, Default)]
pub struct MotionTraceRecorder {
    active: bool,
    ids: Option<Vec<u32>>,
    capacity: usize,
    samples: VecDeque<MotionTraceSample>,
    dropped: u64,
}

impl MotionTraceRecorder {
    pub fn start(&mut self, ids: Option<Vec<u32>>, capacity: Option<usize>) {
        self.active = true;
        self.ids = ids;
        self.capacity = capacity.unwrap_or(DEFAULT_CAPACITY).clamp(1, MAX_CAPACITY);
        self.samples.clear();
        self.dropped = 0;
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Whether the trace includes actor `id`. No id list includes every actor.
    pub fn wants(&self, id: u32) -> bool {
        self.ids.as_ref().is_none_or(|ids| ids.contains(&id))
    }

    /// Store one sample while recording. A full buffer drops its oldest sample.
    pub fn push(&mut self, sample: MotionTraceSample) {
        if !self.active {
            return;
        }
        if self.samples.len() >= self.capacity {
            self.samples.pop_front();
            self.dropped += 1;
        }
        self.samples.push_back(sample);
    }

    /// Apply one socket op. `keep` leaves read samples in the buffer.
    pub fn apply(
        &mut self,
        op: MotionTraceOp,
        ids: Option<Vec<u32>>,
        capacity: Option<usize>,
        keep: bool,
    ) -> MotionTraceReply {
        let samples = match op {
            MotionTraceOp::Start => {
                self.start(ids, capacity);
                Vec::new()
            }
            MotionTraceOp::Stop => {
                self.stop();
                Vec::new()
            }
            MotionTraceOp::Read if keep => self.samples.iter().cloned().collect(),
            MotionTraceOp::Read => self.samples.drain(..).collect(),
            MotionTraceOp::Clock => Vec::new(),
        };
        MotionTraceReply {
            op,
            host_s: host_seconds(),
            active: self.active,
            ids: self.ids.clone(),
            capacity: self.capacity,
            dropped: self.dropped,
            samples,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(frame: u32) -> MotionTraceSample {
        MotionTraceSample {
            host_s: f64::from(frame) / 60.0,
            frame,
            actors: Vec::new(),
        }
    }

    #[test]
    fn nothing_is_stored_before_start() {
        let mut rec = MotionTraceRecorder::default();
        rec.push(sample(1));
        let reply = rec.apply(MotionTraceOp::Read, None, None, false);
        assert!(reply.samples.is_empty());
        assert!(!reply.active);
    }

    #[test]
    fn a_full_buffer_drops_the_oldest_sample() {
        let mut rec = MotionTraceRecorder::default();
        rec.apply(MotionTraceOp::Start, None, Some(2), false);
        for frame in 1..=3 {
            rec.push(sample(frame));
        }
        let reply = rec.apply(MotionTraceOp::Read, None, None, false);
        let frames: Vec<u32> = reply.samples.iter().map(|s| s.frame).collect();
        assert_eq!(frames, vec![2, 3]);
        assert_eq!(reply.dropped, 1);
    }

    #[test]
    fn read_drains_unless_keep_and_stop_keeps_the_buffer() {
        let mut rec = MotionTraceRecorder::default();
        rec.apply(MotionTraceOp::Start, Some(vec![9]), None, false);
        rec.push(sample(1));
        assert_eq!(
            rec.apply(MotionTraceOp::Read, None, None, true)
                .samples
                .len(),
            1
        );
        rec.apply(MotionTraceOp::Stop, None, None, false);
        rec.push(sample(2));
        assert_eq!(
            rec.apply(MotionTraceOp::Read, None, None, false)
                .samples
                .len(),
            1
        );
        assert!(rec
            .apply(MotionTraceOp::Read, None, None, false)
            .samples
            .is_empty());
    }

    #[test]
    fn an_id_list_selects_actors() {
        let mut rec = MotionTraceRecorder::default();
        rec.start(None, None);
        assert!(rec.wants(42));
        rec.start(Some(vec![7]), None);
        assert!(rec.wants(7));
        assert!(!rec.wants(42));
    }

    #[test]
    fn the_host_clock_does_not_run_backwards() {
        let first = host_seconds();
        assert!(host_seconds() >= first);
    }
}
