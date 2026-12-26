//! The agent socket `event_trace` command: the instructions the event VM dispatches, with the
//! field names of `scripts/reference_event_trace.py`. The socket decoder answers it at once.

use ffxi_event::op_trace;
use serde::Serialize;

use crate::motion_trace::{host_seconds, MotionTraceOp};

/// One instruction a task moved to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EventTraceTransition {
    pub host_s: f64,
    pub event: &'static str,
    /// The target index of the task's actor, 0 when its id has none.
    pub index: u16,
    /// The server id of the task's actor.
    pub id: u32,
    pub pc: usize,
    pub thread: usize,
    pub op: u8,
}

/// One `{"type":"event_trace",...}` socket line.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename = "event_trace")]
pub struct EventTraceReply {
    pub op: MotionTraceOp,
    pub host_s: f64,
    pub active: bool,
    pub capacity: usize,
    /// Entries lost to a full buffer since `start`.
    pub dropped: u64,
    pub transitions: Vec<EventTraceTransition>,
}

/// Apply one socket op. `keep` leaves read entries in the buffer.
pub fn apply(op: MotionTraceOp, capacity: Option<usize>, keep: bool) -> EventTraceReply {
    match op {
        MotionTraceOp::Start => op_trace::start(capacity),
        MotionTraceOp::Stop => op_trace::stop(),
        MotionTraceOp::Read | MotionTraceOp::Clock => {}
    }
    let (entries, capacity, dropped) = match op {
        MotionTraceOp::Read => op_trace::read(keep),
        // Reading with `keep` reports the buffer state and returns no entries.
        _ => {
            let (_, capacity, dropped) = op_trace::read(true);
            (Vec::new(), capacity, dropped)
        }
    };
    let now = host_seconds();
    EventTraceReply {
        op,
        host_s: now,
        active: op_trace::active(),
        capacity,
        dropped,
        transitions: entries
            .into_iter()
            .map(|entry| EventTraceTransition {
                host_s: now - entry.at.elapsed().as_secs_f64(),
                event: "pc",
                index: ffxi_event::ActorLookup(entry.actor)
                    .target_index()
                    .unwrap_or(0),
                id: entry.actor,
                pc: entry.pc,
                thread: entry.thread,
                op: entry.op,
            })
            .collect(),
    }
}
