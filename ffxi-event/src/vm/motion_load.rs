//! The 0x5B and 0x66 motion loads wait for the host loader.
//!
//! Reference observation (docs/event-wait-arm-after-scheduler-20261215.json
//! cold_talk.loader_wait): both opcodes request their motion files in the
//! update that runs them, and hold without advancing until every requested
//! file is resident. How long a request takes is the host loader's rule, not
//! the VM's. Event 821's 0x66 shows its request one update after the VM
//! reaches it only because a 0x1C expiry ends that update at the op.

use std::collections::HashSet;

use super::EventVm;
use crate::cue::ExtSchedulerMotion;

/// What the host loader reports for event motion resources in one update.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MotionResidency {
    /// The host models no loader, so every motion resource is resident.
    #[default]
    AllResident,
    /// The motion resources the host loader holds resident in this update.
    Resident(HashSet<ExtSchedulerMotion>),
}

impl MotionResidency {
    fn contains(&self, motion: ExtSchedulerMotion) -> bool {
        match self {
            Self::AllResident => true,
            Self::Resident(resident) => resident.contains(&motion),
        }
    }
}

impl EventVm {
    /// Supply the loader state that this update's 0x5B and 0x66 loads read.
    /// Every task of the event reads the same value.
    pub fn set_motion_residency(&mut self, residency: MotionResidency) {
        self.event_signals.lock().unwrap().motion_residency = residency;
    }

    /// Drain the motion resources that a load found not resident since the
    /// last drain. A held load asks again in each update until it advances.
    pub fn take_motion_requests(&mut self) -> Vec<ExtSchedulerMotion> {
        std::mem::take(&mut self.event_signals.lock().unwrap().motion_requests)
    }

    /// Whether the load at the exec pointer can advance in this update.
    /// `false` means the op holds: it stays at the exec pointer and yields.
    pub(super) fn motion_load_ready(&mut self, motion: ExtSchedulerMotion) -> bool {
        let mut signals = self.event_signals.lock().unwrap();
        if signals.motion_residency.contains(motion) {
            return true;
        }
        if !signals.motion_requests.contains(&motion) {
            signals.motion_requests.push(motion);
        }
        false
    }
}
