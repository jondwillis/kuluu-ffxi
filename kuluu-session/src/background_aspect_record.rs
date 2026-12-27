//! The Background Aspect Ratio step that event opcode 0xDA reads.
//!
//! The opcode reads entry 67 of the reference's option table. A static reading
//! of the Misc. 2 config page puts its three sliders on entries 62, 64 and 67,
//! and only Background Aspect Ratio has the six steps 0 to 5
//! (docs/config-page-observations.md). Kuluu has no such setting: it draws the
//! scene at the window's aspect, so the nearest step to the window is read.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Width over height of each step, in step order: 4:3, 15:9, 15:10, 16:9,
/// 16:10 and 5:4.
const STEP_ASPECTS: [f32; 6] = [
    4.0 / 3.0,
    15.0 / 9.0,
    15.0 / 10.0,
    16.0 / 9.0,
    16.0 / 10.0,
    5.0 / 4.0,
];

/// Clones share the record. The host publishes its window size and the session
/// reads the step when an event starts. It holds the step plus one, and zero
/// until a size is published.
#[derive(Clone, Debug, Default)]
pub struct BackgroundAspectRecord(Arc<AtomicU32>);

impl BackgroundAspectRecord {
    /// An empty size, as a minimised window has, keeps the last step.
    pub fn publish(&self, width: f32, height: f32) {
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let aspect = width / height;
        let nearest = (0u32..)
            .zip(STEP_ASPECTS)
            .min_by(|(_, a), (_, b)| (a - aspect).abs().total_cmp(&(b - aspect).abs()));
        if let Some((step, _)) = nearest {
            self.0.store(step + 1, Ordering::Relaxed);
        }
    }

    pub fn step(&self) -> Option<u32> {
        self.0.load(Ordering::Relaxed).checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_takes_the_nearest_step_and_clones_share_it() {
        let record = BackgroundAspectRecord::default();
        assert_eq!(record.step(), None);
        let shared = record.clone();
        for (width, height, step) in [
            (1024.0, 768.0, 0),
            (1500.0, 900.0, 1),
            (1280.0, 720.0, 3),
            (1920.0, 1200.0, 4),
            (1280.0, 1024.0, 5),
            (2560.0, 1080.0, 3),
        ] {
            shared.publish(width, height);
            assert_eq!(record.step(), Some(step), "{width}x{height}");
        }
        shared.publish(0.0, 0.0);
        assert_eq!(record.step(), Some(3));
    }
}
