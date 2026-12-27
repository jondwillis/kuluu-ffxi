//! A bounded ring of the instructions the event VM dispatches, for pairing with
//! `scripts/reference_event_trace.py`. It is off until [`start`] and never changes the VM.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// Entries kept when `start` names no capacity.
pub const DEFAULT_CAPACITY: usize = 4096;
pub const MAX_CAPACITY: usize = 65536;

/// One instruction a task moved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpEntry {
    pub at: Instant,
    /// The server id of the task's actor, 0 without a scene.
    pub actor: u32,
    /// The task's slot in its actor's queue.
    pub thread: usize,
    /// The offset of the instruction in the actor's event data.
    pub pc: usize,
    pub op: u8,
}

#[derive(Default)]
struct Ring {
    capacity: usize,
    entries: VecDeque<OpEntry>,
    /// The last offset of each task, so a task that waits on one instruction records it once.
    last: HashMap<(u32, usize), usize>,
    dropped: u64,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static RING: Mutex<Option<Ring>> = Mutex::new(None);

fn ring() -> MutexGuard<'static, Option<Ring>> {
    RING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Clears the ring and records from the next instruction.
pub fn start(capacity: Option<usize>) {
    *ring() = Some(Ring {
        capacity: capacity.unwrap_or(DEFAULT_CAPACITY).clamp(1, MAX_CAPACITY),
        ..Ring::default()
    });
    ACTIVE.store(true, Ordering::Relaxed);
}

/// Stops recording. Recorded entries stay readable.
pub fn stop() {
    ACTIVE.store(false, Ordering::Relaxed);
}

/// The recorded entries, the capacity and the entries lost to a full ring since [`start`].
/// `keep` leaves the entries in the ring.
pub fn read(keep: bool) -> (Vec<OpEntry>, usize, u64) {
    let mut guard = ring();
    let Some(ring) = guard.as_mut() else {
        return (Vec::new(), 0, 0);
    };
    let entries = if keep {
        ring.entries.iter().copied().collect()
    } else {
        ring.entries.drain(..).collect()
    };
    (entries, ring.capacity, ring.dropped)
}

pub(crate) fn record(actor: u32, thread: usize, pc: usize, op: u8) {
    if !active() {
        return;
    }
    let mut guard = ring();
    let Some(ring) = guard.as_mut() else {
        return;
    };
    if ring.last.insert((actor, thread), pc) == Some(pc) {
        return;
    }
    if ring.entries.len() >= ring.capacity {
        ring.entries.pop_front();
        ring.dropped += 1;
    }
    ring.entries.push_back(OpEntry {
        at: Instant::now(),
        actor,
        thread,
        pc,
        op,
    });
}
