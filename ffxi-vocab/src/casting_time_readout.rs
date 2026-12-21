//! The Casting Time readout that the event VM's window opcode case 9 reads.
//!
//! The reference keeps one Casting Time pane for the whole client. Case 9
//! writes its remaining game-clock units (60 per second, truncated) for any
//! pane kind, or 0 when the pane is closed
//! (docs/event-casting-gauge-observations.json, opcode 0xB4 sub 0x09).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// The value a closed pane stores. No gauge budget reaches it.
const CLOSED: u32 = u32::MAX;

/// A shared, read-only view of the Casting Time pane for event VMs.
///
/// The gauge owner publishes into one handle, and every VM that holds a
/// clone reads the same value at the step that executes case 9.
#[derive(Clone, Debug)]
pub struct CastingTimeReadout(Arc<AtomicU32>);

impl Default for CastingTimeReadout {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(CLOSED)))
    }
}

impl CastingTimeReadout {
    /// Publish the open pane's remaining units, or `None` when it is closed.
    pub fn publish(&self, remaining: Option<u32>) {
        let value = remaining.map_or(CLOSED, |units| units.min(CLOSED - 1));
        self.0.store(value, Ordering::Relaxed);
    }

    /// The open pane's remaining units, or `None` when it is closed.
    pub fn remaining(&self) -> Option<u32> {
        Some(self.0.load(Ordering::Relaxed)).filter(|&units| units != CLOSED)
    }
}
