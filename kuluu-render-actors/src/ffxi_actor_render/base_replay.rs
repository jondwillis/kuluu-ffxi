//! When the base motion plays again although its pick did not change.
//!
//! The reference replays the base pick after the newest body clip plays out
//! (docs/base-pick-replay-implement-1462-w91-20261223.json).

use ffxi_actor::motion_queue::{MotionNodeId, MotionQueue, MotionRole};

/// The body, upper-body and waist roles. A face clip that ends does not replay the base.
const REPLAY_ROLES: usize = 3;

/// Whether a replay of the base pick is due.
#[derive(Debug, Default)]
pub(super) struct BaseReplay {
    body: Option<MotionNodeId>,
    ended: [Option<MotionNodeId>; REPLAY_ROLES],
    due: bool,
}

impl BaseReplay {
    /// Reads the queue once per frame, before the frame's selection. A new body clip cancels a
    /// due replay. The newest clip of a role that has played its last loop makes one due.
    pub(super) fn observe(&mut self, queue: &MotionQueue) {
        for (index, ended) in self.ended.iter_mut().enumerate() {
            let Ok(role) = MotionRole::try_from(index) else {
                continue;
            };
            let newest = queue.nodes(role).last();
            if index == 0 {
                let body = newest.map(|node| node.id);
                self.due &= body == self.body;
                self.body = body;
            }
            let played_out = newest
                .filter(|node| node.remaining_loops < 0)
                .map(|node| node.id);
            self.due |= played_out.is_some() && played_out != *ended;
            *ended = played_out;
        }
    }

    pub(super) fn is_due(&self) -> bool {
        self.due
    }
}
