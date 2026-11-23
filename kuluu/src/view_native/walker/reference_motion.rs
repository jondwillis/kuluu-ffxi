//! Frame motion specified by kuluu-next-0cy.1.2.
use super::reference_contact::{resolve_contact, ContactSource, ContactStatus};
use bevy::prelude::*;

pub const FRAME_SECONDS: f64 = 1.0 / 30.0;
/// Requested movement at or below this length leaves a grounded actor unqueried.
const IDLE_DISTANCE: f32 = 1.0e-7;

/// Owns terrain cadence and falling; dispatch owns input and final position.
#[derive(Debug)]
pub struct ReferenceMotion {
    pub(crate) elapsed: f64,
    pending: Vec3,
    fall_step: f32,
    grounded: bool,
    first_frame: bool,
    /// Forces the next frame's queries even when the actor is grounded and idle.
    refresh: bool,
    pub(crate) active: bool,
    pub(crate) advanced: bool,
}
impl Default for ReferenceMotion {
    fn default() -> Self {
        Self {
            elapsed: 0.0,
            pending: Vec3::ZERO,
            fall_step: 0.0,
            grounded: true,
            first_frame: true,
            refresh: true,
            active: false,
            advanced: false,
        }
    }
}

impl ReferenceMotion {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Consume time and displacement proportionally across terrain frames.
    pub fn advance(
        &mut self,
        source: &impl ContactSource,
        feet: Vec3,
        displacement: Vec3,
        seconds: f32,
    ) -> (Vec3, bool, bool) {
        self.advance_gated(source, feet, displacement, seconds, |_, _| false)
    }

    /// [`Self::advance`] with an actor gate asked once per terrain frame, idle frames included.
    ///
    /// The gate receives the frame's start position and its requested horizontal move, both in
    /// Bevy space. It returns true to drop that frame's horizontal move. The gate sees the move the
    /// frame applies, not one caller tick of it, so a blocked actor never ends inside the contact
    /// radius. Asking on idle frames lets the gate clear its contact when the actor stands clear.
    pub fn advance_gated(
        &mut self,
        source: &impl ContactSource,
        mut feet: Vec3,
        displacement: Vec3,
        seconds: f32,
        mut actor_blocks: impl FnMut(Vec3, Vec3) -> bool,
    ) -> (Vec3, bool, bool) {
        self.active = true;
        self.advanced = false;
        let mut remaining = seconds.max(0.0) as f64;
        let mut wall = false;
        while remaining > 1e-10 {
            let slice = remaining.min(FRAME_SECONDS - self.elapsed);
            self.pending += displacement * (slice / seconds as f64) as f32;
            self.elapsed += slice;
            remaining -= slice;
            if self.elapsed + 1e-9 < FRAME_SECONDS {
                break;
            }
            self.elapsed = (self.elapsed - FRAME_SECONDS).max(0.0);
            self.advanced = true;
            let mut requested = std::mem::take(&mut self.pending);
            if actor_blocks(feet, requested) {
                requested = Vec3::ZERO;
            }
            // A grounded actor that has not moved keeps its height without a query. Re-querying
            // can alternate at a curb edge: the fall misses the edge and the next query lifts
            // the feet back onto it.
            if self.grounded && !self.refresh && requested.length() <= IDLE_DISTANCE {
                continue;
            }
            self.refresh = false;
            if self.grounded {
                self.fall_step = 0.0;
            }
            let horizontal = resolve_contact(source, feet, feet + requested);
            wall |= horizontal.touched_wall;
            if matches!(
                horizontal.status,
                ContactStatus::GeometryUnavailable | ContactStatus::InvalidInput
            ) {
                self.reset();
                return (feet, false, wall);
            }
            let distance =
                Vec2::new(horizontal.feet.x - feet.x, horizontal.feet.z - feet.z).length();
            let mut growth: f32 = 0.040_833_335 * 2.0;
            if distance > 0.01 {
                growth = growth.min(distance);
            }
            self.fall_step = (self.fall_step + growth).min(1.0);
            if self.first_frame {
                self.fall_step = self.fall_step.min(0.4);
            }
            self.first_frame = false;
            let vertical = resolve_contact(
                source,
                horizontal.feet,
                horizontal.feet - Vec3::Y * self.fall_step,
            );
            feet = vertical.feet;
            self.grounded = vertical.grounded;
            wall |= vertical.touched_wall;
        }
        (feet, self.grounded, wall)
    }
}

#[cfg(test)]
mod tests {
    use super::super::reference_contact::ContactFace;
    use super::*;
    struct Empty;
    impl ContactSource for Empty {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(vec![])
        }
    }
    #[test]
    fn caller_cadence_preserves_displacement_and_fall() {
        let mut expected = None;
        for hz in [30, 60, 64, 120] {
            let mut motion = ReferenceMotion::default();
            let mut position = Vec3::ZERO;
            for _ in 0..hz {
                position = motion
                    .advance(
                        &Empty,
                        position,
                        Vec3::X * (5.1 / hz as f32),
                        1.0 / hz as f32,
                    )
                    .0;
            }
            assert!((position.x - 5.1).abs() < 0.0001, "{hz}: {position:?}");
            if let Some(expected) = expected {
                assert!(position.distance(expected) < 0.0001, "{hz}: {position:?}");
            }
            expected = Some(position);
        }
    }
    struct CountedFloor(std::cell::Cell<usize>);
    impl ContactSource for CountedFloor {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            self.0.set(self.0.get() + 1);
            Some(vec![ContactFace {
                vertices: [
                    Vec3::new(-20.0, 0.0, -20.0),
                    Vec3::new(20.0, 0.0, -20.0),
                    Vec3::new(0.0, 0.0, 20.0),
                ],
                normal: Vec3::Y,
            }])
        }
    }
    #[test]
    fn grounded_idle_frames_skip_queries_until_reset() {
        let floor = CountedFloor(Default::default());
        let mut motion = ReferenceMotion::default();
        let (feet, grounded, _) = motion.advance(&floor, Vec3::ZERO, Vec3::ZERO, 1.0 / 30.0);
        assert!(grounded && feet.y.abs() < 1e-6);
        let queried = floor.0.get();
        assert!(queried > 0, "the first frame refreshes");
        for _ in 0..30 {
            let (feet, grounded, _) = motion.advance(&floor, Vec3::ZERO, Vec3::ZERO, 1.0 / 30.0);
            assert!(grounded && feet == Vec3::ZERO);
        }
        assert_eq!(floor.0.get(), queried);
        motion.advance(&floor, Vec3::ZERO, Vec3::X * 0.01, 1.0 / 30.0);
        assert!(floor.0.get() > queried, "movement queries again");
        let moved = floor.0.get();
        motion.reset();
        motion.advance(&floor, Vec3::ZERO, Vec3::ZERO, 1.0 / 30.0);
        assert!(floor.0.get() > moved, "a reset refreshes");
    }
    #[test]
    fn reset_discards_pending_input_and_fall() {
        let mut motion = ReferenceMotion::default();
        motion.advance(&Empty, Vec3::ZERO, Vec3::X, 0.01);
        motion.reset();
        let (feet, _, _) = motion.advance(&Empty, Vec3::ZERO, Vec3::ZERO, 1.0 / 30.0);
        assert!(feet.x.abs() < 1e-6);
        assert!((feet.y + 0.08266667).abs() < 0.00001);
    }
}
