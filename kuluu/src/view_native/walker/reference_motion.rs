//! Frame motion specified by kuluu-next-0cy.1.2.
use super::reference_contact::{resolve_contact, ContactSource, ContactStatus, CONTACT_TRACE};
use bevy::prelude::*;

pub const FRAME_SECONDS: f64 = 1.0 / 30.0;
/// Requested movement at or below this length leaves a grounded actor unqueried.
const IDLE_DISTANCE: f32 = 1.0e-7;
/// Fall-speed growth per 1/60 s of update time, as recorded in kuluu-next-0cy.19.
pub(super) const FALL_GROWTH_PER_SIXTIETH: f32 = 0.040_833_335;
/// Update time of a steady 30 Hz terrain frame, in 1/60 s units.
pub(super) const STEADY_DT: f32 = 2.0;
/// An update interval longer than this runs as one hitch update, not several fixed ticks.
const HITCH_SECONDS: f64 = FRAME_SECONDS * 1.5;
/// A render frame longer than this runs its own single terrain update. A steady 30 Hz frame stays
/// below it (docs/charts/movement-step-and-wall-correction.md).
const LOW_RATE_SECONDS: f64 = FRAME_SECONDS + 0.0005;
/// The longest time one update moves the actor: 20/60 s
/// (docs/charts/movement-step-and-wall-correction.md).
pub const MAX_FRAME_SECONDS: f64 = 20.0 / 60.0;
/// Milliseconds of update interval that add one 1/60 s unit to the hitch frame delta.
const HITCH_MS_PER_UNIT: f64 = 72.0;
/// Actor updates, the hitch update included, that keep the elevated frame delta.
const HITCH_HOLD_UPDATES: u8 = 4;
/// Actor updates after a placement that still count as the placement settle. A stall that starts
/// inside it can leave the actor held up by an edge contact, and the hold-end probe then drops it.
/// A stall on a standing actor later on leaves it where it stands.
const PLACEMENT_SETTLE_UPDATES: u8 = 4;
/// Height above the feet the hold-end ground probe still counts as the floor under them.
const PROBE_CEILING: f32 = 0.01;

/// Rounds an update interval to whole milliseconds, as the reference's measured frame time is.
fn whole_ms(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

/// Owns terrain cadence and falling; dispatch owns input and final position.
#[derive(Debug)]
pub struct ReferenceMotion {
    pub(crate) elapsed: f64,
    fall_step: f32,
    grounded: bool,
    first_frame: bool,
    /// Forces the next frame's queries even when the actor is grounded and idle.
    refresh: bool,
    pub(crate) active: bool,
    pub(crate) advanced: bool,
    /// Seconds the latest terrain frame covered.
    pub(crate) span: f32,
    hold_updates: u8,
    hold_dt: f32,
    /// The next update is the first at the steady frame delta after an elevated hold.
    hold_over: bool,
    /// Actor updates run since the last reset, saturating.
    updates: u8,
    /// The elevated hold began inside the placement settle, so its end probes the floor.
    placement_stall: bool,
    /// Only an edge push during an elevated hold keeps the actor up. The hold's end queries it.
    pushed: bool,
    /// Position the next query starts from while the published height differs from it.
    stored: Option<Vec3>,
    clock: Option<FrameClock>,
    batch_key: Option<u128>,
    /// The next advance is the single update of a frame below 30 FPS that is no stall.
    low_rate_update: bool,
    /// Frame-clock key at the last terrain update, for the measured steady interval.
    last_span_key: Option<u128>,
    /// Horizontal distance still to travel, applied whole by the next terrain frame.
    owed: Vec3,
    /// A lift deck holds the feet: a frame moves them horizontally and keeps their height, and
    /// the deck's owner sets the height after the step.
    carried: bool,
}

/// The render frame a fixed tick runs inside, as the caller reads it from the app clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameClock {
    /// Identifies the frame: equal for every fixed tick the frame runs.
    pub key: u128,
    /// Seconds the frame advanced the app clock.
    pub delta: f64,
    /// Seconds of one fixed tick.
    pub step: f64,
}

/// Lets the app clock advance a whole capped frame, past Bevy's default of 0.25 s.
pub fn cap_frame_time(app: &mut App) {
    app.init_resource::<Time<Virtual>>();
    app.world_mut()
        .resource_mut::<Time<Virtual>>()
        .set_max_delta(std::time::Duration::from_secs_f64(MAX_FRAME_SECONDS));
}

/// What a fixed tick owes a frame that ran several of them back to back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CatchUp {
    /// An ordinary frame: the tick stands on its own.
    None,
    /// The first tick of a frame below 30 FPS carries the whole frame's time and displacement.
    Lead { ticks: f32, seconds: f64 },
    /// A later tick of the same frame: the lead tick already did its share.
    Follow,
}
impl Default for ReferenceMotion {
    fn default() -> Self {
        Self {
            elapsed: 0.0,
            fall_step: 0.0,
            grounded: true,
            first_frame: true,
            refresh: true,
            active: false,
            advanced: false,
            span: FRAME_SECONDS as f32,
            hold_updates: 0,
            hold_dt: STEADY_DT,
            hold_over: false,
            updates: 0,
            placement_stall: false,
            pushed: false,
            stored: None,
            clock: None,
            batch_key: None,
            low_rate_update: false,
            last_span_key: None,
            owed: Vec3::ZERO,
            carried: false,
        }
    }
}

impl ReferenceMotion {
    /// Frame delta in 1/60 s for this actor update: 2.0 at a steady 30 Hz, elevated after a hitch.
    /// An interval that rounds to the steady delta, such as each frame at 15 FPS, starts no hold
    /// and leaves a running one to end.
    fn update_dt(&mut self, hitch_interval: Option<f64>) -> (f32, bool, bool) {
        if let Some(interval) = hitch_interval {
            let dt = (1.0 + interval * 1000.0 / HITCH_MS_PER_UNIT).round() as f32;
            if dt > STEADY_DT {
                self.hold_dt = dt;
                self.hold_updates = HITCH_HOLD_UPDATES;
                self.placement_stall = self.first_frame || self.updates < PLACEMENT_SETTLE_UPDATES;
            }
        }
        if self.hold_updates > 0 {
            self.hold_updates -= 1;
            self.hold_over = self.hold_updates == 0;
            (self.hold_dt, false, true)
        } else {
            (STEADY_DT, std::mem::take(&mut self.hold_over), false)
        }
    }

    /// The feet the next idle query would publish when it leaves them at their height, else `None`.
    fn query_holds(&self, source: &impl ContactSource, feet: Vec3) -> Option<Vec3> {
        let horizontal = resolve_contact(source, feet, feet);
        if horizontal.status != ContactStatus::Resolved {
            return None;
        }
        if horizontal.grounded {
            return Some(horizontal.feet);
        }
        let step = FALL_GROWTH_PER_SIXTIETH * STEADY_DT;
        let vertical = resolve_contact(source, horizontal.feet, horizontal.feet - Vec3::Y * step);
        let seat = vertical.feet;
        (source.ground_gate(seat) && seat.y >= feet.y - 1.0e-3).then_some(seat)
    }

    /// Records the render frame the next tick runs inside; `None` when the caller has no frame clock.
    pub fn note_frame(&mut self, clock: Option<FrameClock>) {
        if let Some(clock) = clock {
            if self.last_span_key.is_none() {
                let delta_ns = (clock.delta.max(0.0) * 1e9).round() as u128;
                self.last_span_key = Some(clock.key.saturating_sub(delta_ns));
            }
        }
        self.clock = clock;
    }

    /// Seconds a steady terrain frame covered: the frame clock's measured interval since the last
    /// update, rounded to whole milliseconds. A caller without a paced clock keeps the nominal
    /// frame period.
    fn steady_span(&self) -> f64 {
        let Some(clock) = self.clock else {
            return FRAME_SECONDS;
        };
        let measured = match self.last_span_key {
            Some(previous) if clock.key > previous => (clock.key - previous) as f64 * 1e-9,
            _ => clock.delta,
        };
        if measured < FRAME_SECONDS * 0.5 {
            return FRAME_SECONDS;
        }
        whole_ms(measured).min(MAX_FRAME_SECONDS)
    }

    /// Splits the fixed ticks of a frame below 30 FPS: the reference runs one actor update for
    /// each rendered frame, with that frame's time, but a fixed-step loop runs the owed ticks back
    /// to back, each too short to read as a long frame. The first tick takes the frame's whole
    /// time instead.
    pub fn catch_up(&mut self) -> CatchUp {
        let Some(clock) = self.clock else {
            return CatchUp::None;
        };
        if clock.delta <= LOW_RATE_SECONDS || clock.step <= 0.0 || clock.delta < clock.step * 1.5 {
            self.batch_key = None;
            return CatchUp::None;
        }
        if self.batch_key == Some(clock.key) {
            self.active = true;
            self.advanced = false;
            return CatchUp::Follow;
        }
        self.batch_key = Some(clock.key);
        self.low_rate_update = clock.delta <= HITCH_SECONDS;
        let seconds = clock.delta.min(MAX_FRAME_SECONDS);
        CatchUp::Lead {
            ticks: (seconds / clock.step) as f32,
            seconds,
        }
    }

    /// Whether the current render frame runs one update for all of its fixed ticks, so the frame
    /// draws that update's pose.
    pub fn one_update_per_frame(&self) -> bool {
        self.batch_key.is_some()
    }

    /// Whether the next advance is the single update of a low-rate frame.
    pub fn low_rate_update(&self) -> bool {
        self.low_rate_update
    }

    /// Queues a move given as a distance, such as a knockback shove. The next terrain frame
    /// applies it whole, so the distance does not depend on how the calls divide the time: a call
    /// that closes no frame keeps it, and neither the frame's span nor a hitch scales it.
    pub fn owe(&mut self, amount: Vec3) {
        self.owed += amount;
    }

    pub fn owed(&self) -> Vec3 {
        self.owed
    }

    /// Hands the queued distance to an owner that moves in the same call.
    pub fn take_owed(&mut self) -> Vec3 {
        std::mem::take(&mut self.owed)
    }

    /// Marks the actor as carried by a lift deck, or released from one. A change of state ends
    /// any fall and makes the next uncarried frame query the floor. The terrain frame clock and
    /// any queued distance run on.
    pub fn set_carried(&mut self, carried: bool) {
        if self.carried == carried {
            return;
        }
        self.carried = carried;
        self.grounded = true;
        self.fall_step = 0.0;
        self.stored = None;
        self.placement_stall = false;
        self.pushed = false;
        self.refresh = true;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Consume time across terrain frames. Each frame moves at the rate of the call that closes it.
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
    /// A frame's move is this call's displacement rate times the frame's time, not a sum of the
    /// shares of the calls the frame spans, plus any distance queued with [`Self::owe`]. The pinned
    /// reference reads the movement input once per actor update (`f_100a6240`, kuluu-next-0cy.34),
    /// so a key released between two updates gives the next update a whole step or none.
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
        let low_rate = std::mem::take(&mut self.low_rate_update);
        while remaining > 1e-10 {
            // The reference runs one update with a large frame delta after a stall, so a long
            // interval is one update here, not a run of fixed ticks.
            let hitch_interval =
                (!low_rate && self.elapsed + remaining > HITCH_SECONDS && seconds > 0.0)
                    .then_some(self.elapsed + remaining);
            let whole = low_rate || hitch_interval.is_some();
            let slice = if whole {
                remaining
            } else {
                remaining.min(FRAME_SECONDS - self.elapsed)
            };
            let interval = self.elapsed + slice;
            self.elapsed += slice;
            remaining -= slice;
            if !whole && self.elapsed + 1e-9 < FRAME_SECONDS {
                break;
            }
            self.elapsed = if whole {
                0.0
            } else {
                (self.elapsed - FRAME_SECONDS).max(0.0)
            };
            let span = if whole {
                if interval >= MAX_FRAME_SECONDS {
                    MAX_FRAME_SECONDS
                } else {
                    whole_ms(interval)
                }
            } else {
                self.steady_span()
            };
            self.last_span_key = self.clock.map(|clock| clock.key);
            let (dt, hold_ended, in_hold) = self.update_dt(hitch_interval);
            self.advanced = true;
            self.span = span as f32;
            self.updates = self.updates.saturating_add(1);
            let mut requested = displacement * (span / seconds as f64) as f32 + self.take_owed();
            if actor_blocks(feet, requested) {
                // A blocked grounded frame ends below with no "frame" line.
                tracing::trace!(
                    target: CONTACT_TRACE,
                    phase = "actor_block",
                    x = feet.x,
                    y = feet.y,
                    z = feet.z,
                    request_x = requested.x,
                    request_z = requested.z,
                );
                requested = Vec3::ZERO;
            }
            // The deck is the floor, and it is not in the zone geometry: no fall, landing or
            // floor gate applies, only the walls stop the move.
            if self.carried {
                if requested.length() > IDLE_DISTANCE {
                    let horizontal = resolve_contact(source, feet, feet + requested);
                    wall |= horizontal.touched_wall;
                    if matches!(
                        horizontal.status,
                        ContactStatus::GeometryUnavailable | ContactStatus::InvalidInput
                    ) {
                        self.reset();
                        return (feet, false, wall);
                    }
                    feet = Vec3::new(horizontal.feet.x, feet.y, horizontal.feet.z);
                }
                continue;
            }
            // A grounded actor that has not moved keeps its height without a query. Re-querying
            // can alternate at a curb edge: the fall misses the edge and the next query lifts
            // the feet back onto it.
            if self.grounded && !self.refresh && requested.length() <= IDLE_DISTANCE {
                let push_ended = hold_ended && std::mem::take(&mut self.pushed);
                if hold_ended && (self.placement_stall || push_ended) {
                    // The first steady update after an elevated hold publishes the floor under
                    // the actor's centre and keeps the old height as the start of the next
                    // query. An actor held up only by an edge contact then drops through that
                    // query; over flat ground the probe equals the feet and nothing shows.
                    if let Some(floor) = source.ground_below(feet, PROBE_CEILING) {
                        if floor < feet.y - 1.0e-3 {
                            // Contact that still holds the feet at their height keeps them there:
                            // the next query would return to it, so publishing the lower centre
                            // floor first shows as a dip on every stall (the centre floor sits
                            // below the contact seat near a seam).
                            let held = self.query_holds(source, feet);
                            if let Some(seat) = held {
                                feet = seat;
                            } else {
                                self.stored = Some(feet);
                                self.refresh = true;
                                feet.y = floor;
                            }
                        }
                    } else if push_ended {
                        // A steep face carries no floor for the probe, so the fall resumes.
                        self.refresh = true;
                    }
                }
                continue;
            }
            self.refresh = false;
            if self.grounded {
                self.fall_step = 0.0;
            }
            let probed = self.stored.take();
            let horizontal = resolve_contact(source, probed.unwrap_or(feet), feet + requested);
            wall |= horizontal.touched_wall;
            if matches!(
                horizontal.status,
                ContactStatus::GeometryUnavailable | ContactStatus::InvalidInput
            ) {
                self.reset();
                return (feet, false, wall);
            }
            // When the floor at the stored height holds against the probe drop, the actor stays.
            // The reference rows hold that height with no further change; a fall step from here
            // would leave the edge and bounce back.
            if probed.is_some()
                && horizontal.grounded
                && horizontal.status == ContactStatus::Resolved
            {
                feet = horizontal.feet;
                self.grounded = true;
                continue;
            }
            let distance =
                Vec2::new(horizontal.feet.x - feet.x, horizontal.feet.z - feet.z).length();
            let mut growth: f32 = FALL_GROWTH_PER_SIXTIETH * dt;
            if distance > 0.01 {
                growth = growth.min(distance);
            }
            let start = feet;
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
            // The reference commits a frame only when a face lies under the resolved feet.
            // Otherwise the actor keeps its frame-start position and its fall speed returns
            // to zero, so an actor over a floor hole stands still (kuluu-next-0cy.16).
            if !source.ground_gate(feet) {
                feet = start;
                self.fall_step = 0.0;
            }
            // An idle actor that an edge push moved while it fell is not queried again for the rest
            // of an elevated hold, though it is still above the floor. The hold-end probe then
            // drops it, as the rows after a dt 4 or longer placement stall show. The push that
            // lifts the actor at placement does not start this.
            self.pushed = !vertical.grounded
                && in_hold
                && requested.length() <= IDLE_DISTANCE
                && Vec2::new(feet.x - start.x, feet.z - start.z).length() > 0.01
                && feet.y < start.y - 0.01;
            self.grounded = vertical.grounded || self.pushed;
            wall |= vertical.touched_wall;
            tracing::trace!(
                target: CONTACT_TRACE,
                phase = "frame",
                wall = horizontal.touched_wall || vertical.touched_wall,
                status = ?horizontal.status,
                from_x = start.x,
                from_y = start.y,
                from_z = start.z,
                request_x = requested.x,
                request_z = requested.z,
                x = feet.x,
                y = feet.y,
                z = feet.z,
            );
        }
        (feet, self.grounded, wall)
    }
}

#[cfg(test)]
mod tests {
    use super::super::reference_contact::ContactFace;
    use super::*;
    use kuluu_render::frame_clock::ROUTINE_FPS;
    use kuluu_render::knockback_shove::KnockbackShove;
    struct Empty;
    impl ContactSource for Empty {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(vec![])
        }
    }
    fn clock(frame: u128, delta: f64) -> FrameClock {
        FrameClock {
            key: frame,
            delta,
            step: 1.0 / 60.0,
        }
    }

    #[test]
    fn a_frame_between_30_and_20_fps_is_one_update_with_its_own_time() {
        for delta in [0.034, 0.040, 0.049] {
            let mut motion = ReferenceMotion::default();
            for frame in 0..10 {
                motion.note_frame(Some(clock(frame, delta)));
                let CatchUp::Lead { ticks, seconds } = motion.catch_up() else {
                    panic!("{delta}: no lead");
                };
                assert!((f64::from(ticks) * (1.0 / 60.0) - delta).abs() < 1e-6);
                let (feet, _, _) = motion.advance(
                    &Empty,
                    Vec3::ZERO,
                    Vec3::X * 5.0 * seconds as f32,
                    seconds as f32,
                );
                assert!(motion.advanced && motion.elapsed == 0.0);
                assert!((f64::from(motion.span) - delta).abs() < 1e-6, "{delta}");
                assert!((f64::from(feet.x) - 5.0 * delta).abs() < 1e-5, "{delta}");
                assert_eq!(motion.catch_up(), CatchUp::Follow);
            }
        }
    }

    #[test]
    fn a_long_frame_moves_a_third_of_a_second() {
        let mut motion = ReferenceMotion::default();
        motion.note_frame(Some(clock(1, 0.5)));
        let CatchUp::Lead { seconds, .. } = motion.catch_up() else {
            panic!("no lead");
        };
        assert!((seconds - MAX_FRAME_SECONDS).abs() < 1e-9);
    }

    /// A paced frame clock gives each steady terrain update the measured interval between updates,
    /// rounded to whole milliseconds.
    #[test]
    fn steady_updates_take_the_measured_interval_rounded_to_whole_ms() {
        let tick = 1.0 / 60.0;
        for hz in [30_u32, 60, 144] {
            let delta = std::time::Duration::from_secs_f64(1.0 / f64::from(hz)).as_secs_f64();
            let mut motion = ReferenceMotion::default();
            let mut feet = Vec3::ZERO;
            let mut acc = 0.0_f64;
            let mut previous_key: Option<u128> = None;
            let mut updates = 0;
            for frame in 0..hz as u128 * 2 {
                let key = (frame as f64 * delta * 1e9).round() as u128;
                acc += delta;
                while acc >= tick {
                    acc -= tick;
                    motion.note_frame(Some(clock(key, delta)));
                    assert_eq!(motion.catch_up(), CatchUp::None, "{hz}");
                    let before = feet;
                    feet = motion
                        .advance(&Empty, feet, Vec3::X * (5.0 * tick as f32), tick as f32)
                        .0;
                    if motion.advanced {
                        updates += 1;
                        if let Some(previous) = previous_key {
                            let measured = (key - previous) as f64 * 1e-9;
                            let want = whole_ms(measured);
                            assert!(
                                (f64::from(motion.span) - want).abs() < 1e-6,
                                "{hz} frame {frame}: {} != {want}",
                                motion.span
                            );
                            assert!(
                                (f64::from(feet.x - before.x) - 5.0 * want).abs() < 1e-4,
                                "{hz} frame {frame}"
                            );
                        }
                        previous_key = Some(key);
                    }
                }
            }
            assert!(updates > 0, "{hz}");
        }
    }

    /// The reference measured 34 or 35 ms per frame: each update moves 5.0 x that interval, one
    /// update per frame, with no hitch.
    #[test]
    fn steady_updates_move_speed_times_the_measured_interval() {
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::ZERO;
        let mut key = 0_u128;
        for millis in [34_u64, 35, 34, 35, 35] {
            let delta = millis as f64 / 1000.0;
            motion.note_frame(Some(clock(key, delta)));
            key += millis as u128 * 1_000_000;
            let CatchUp::Lead { seconds, .. } = motion.catch_up() else {
                panic!("{millis} ms: no lead");
            };
            assert!((seconds - delta).abs() < 1e-12);
            let (next, _, _) = motion.advance(
                &Empty,
                feet,
                Vec3::X * (5.0 * seconds as f32),
                seconds as f32,
            );
            assert!(motion.advanced);
            assert_eq!(motion.hold_updates, 0, "{millis} ms: no hitch");
            assert!(
                (f64::from(motion.span) - delta).abs() < 1e-6,
                "{millis} ms: span {}",
                motion.span
            );
            let moved = next.x - feet.x;
            assert!(
                (moved - 5.0 * delta as f32).abs() < 1e-5,
                "{millis} ms: moved {moved}"
            );
            assert_eq!(motion.catch_up(), CatchUp::Follow);
            feet = next;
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
    /// Fall step after each of `updates` calls, one call per entry of `seconds`.
    fn fall_steps(seconds: &[f32], per_second: f32) -> (Vec<f32>, Vec<f32>) {
        let mut motion = ReferenceMotion::default();
        let (mut y, mut x) = (0.0_f32, 0.0_f32);
        let (mut drops, mut moves) = (vec![], vec![]);
        for &s in seconds {
            let before = Vec3::new(x, y, 0.0);
            let feet = motion
                .advance(&Empty, before, Vec3::X * per_second * s, s)
                .0;
            drops.push(before.y - feet.y);
            moves.push(feet.x - before.x);
            (x, y) = (feet.x, feet.y);
        }
        (drops, moves)
    }
    #[test]
    fn steady_cadence_grows_the_fall_step_at_dt_two() {
        let (drops, _) = fall_steps(&[1.0 / 30.0; 3], 0.0);
        for (got, want) in drops.iter().zip([0.0827, 0.1643, 0.2460]) {
            assert!((got - want).abs() < 0.0002, "{drops:?}");
        }
    }
    #[test]
    fn a_stall_runs_one_update_and_holds_the_elevated_delta() {
        let mut seconds = vec![1.0 / 30.0];
        seconds.push(0.2);
        seconds.extend([1.0 / 30.0; 5]);
        let (drops, moves) = fall_steps(&seconds, 5.2);
        // The hitch update moves about six frames of walking in one call.
        assert!((moves[1] - 1.04).abs() < 0.01, "{moves:?}");
        assert!((moves[2] - 5.2 / 30.0).abs() < 0.001, "{moves:?}");
        // Growth is 0.0408 x 4 per update for four updates, then returns to 0.0817 per update.
        // The first four steps include the hitch update itself.
        let steps = drops;
        for pair in steps[..5].windows(2) {
            assert!((pair[1] - pair[0] - 0.1633).abs() < 0.0002, "{steps:?}");
        }
        assert!((steps[6] - steps[5] - 0.0817).abs() < 0.0002, "{steps:?}");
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
    /// Contact seat at 0.03 whose centre probe reads a lower floor, as at a seam.
    struct SeamFloor;
    impl ContactSource for SeamFloor {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(vec![ContactFace {
                vertices: [
                    Vec3::new(-20.0, 0.03, -20.0),
                    Vec3::new(20.0, 0.03, -20.0),
                    Vec3::new(0.0, 0.03, 20.0),
                ],
                normal: Vec3::Y,
            }])
        }
        fn ground_below(&self, _: Vec3, _: f32) -> Option<f32> {
            Some(0.0)
        }
    }
    #[test]
    fn a_stall_does_not_dip_an_actor_the_contact_still_holds() {
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::new(0.0, 0.03, 0.0);
        let mut heights = vec![];
        let mut seconds = vec![1.0 / 30.0; 4];
        seconds.push(0.2);
        seconds.extend([1.0 / 30.0; 12]);
        for s in seconds {
            feet = motion.advance(&SeamFloor, feet, Vec3::ZERO, s).0;
            heights.push(feet.y);
        }
        assert!(
            heights.iter().all(|&y| (y - 0.03).abs() < 1e-5),
            "{heights:?}"
        );
    }
    /// Contact seat at the feet until `open` is set, then no contact. The centre probe reads 0.0 as
    /// at a seam, so only the held contact keeps the feet at their height.
    struct LoosePerch {
        open: std::cell::Cell<bool>,
        y: f32,
    }
    impl ContactSource for LoosePerch {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(if self.open.get() {
                vec![]
            } else {
                vec![ContactFace {
                    vertices: [
                        Vec3::new(100.0, self.y, -140.0),
                        Vec3::new(160.0, self.y, -140.0),
                        Vec3::new(130.0, self.y, -90.0),
                    ],
                    normal: Vec3::Y,
                }]
            })
        }
        fn ground_below(&self, _: Vec3, _: f32) -> Option<f32> {
            Some(0.0)
        }
    }
    /// Steady updates, one stall, then steady updates. Returns the feet after each.
    fn stall_series(source: &LoosePerch, steady_before: usize) -> Vec<Vec3> {
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::new(135.7, source.y, -115.4);
        let mut out = vec![];
        let mut seconds = vec![1.0 / 30.0; steady_before];
        seconds.push(0.15);
        seconds.extend([1.0 / 30.0; 8]);
        for (i, s) in seconds.into_iter().enumerate() {
            if i == 1 {
                source.open.set(true);
            }
            feet = motion
                .advance_gated(source, feet, Vec3::ZERO, s, |_, _| false)
                .0;
            out.push(feet);
        }
        out
    }
    #[test]
    fn a_stall_on_a_standing_actor_keeps_its_height() {
        let source = LoosePerch {
            open: Default::default(),
            y: 49.9862,
        };
        let series = stall_series(&source, 12);
        assert!(
            series.iter().all(|f| (f.y - 49.9862).abs() < 1e-5),
            "{series:?}"
        );
    }
    #[test]
    fn a_stall_during_placement_publishes_the_floor_once() {
        let source = LoosePerch {
            open: Default::default(),
            y: 0.03,
        };
        let series = stall_series(&source, 1);
        assert!(series.iter().any(|f| f.y.abs() < 1e-5), "{series:?}");
    }
    /// A steep face with its foot on a floor. The floor probe finds nothing, as on a rock wall.
    struct SteepFace;
    impl ContactSource for SteepFace {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            // The face rises 4 for each 1 toward -x.
            let face = |a: [f32; 3], b: [f32; 3], c: [f32; 3], normal: Vec3| ContactFace {
                vertices: [a.into(), b.into(), c.into()],
                normal: normal.normalize(),
            };
            let steep = Vec3::new(4.0, 1.0, 0.0);
            Some(vec![
                face(
                    [0.0, 0.0, -40.0],
                    [0.0, 0.0, 40.0],
                    [-10.0, 40.0, 0.0],
                    steep,
                ),
                face(
                    [-9.0, 0.0, -40.0],
                    [40.0, 0.0, 0.0],
                    [-9.0, 0.0, 40.0],
                    Vec3::Y,
                ),
            ])
        }
    }
    /// Rest of an idle actor that starts on the steep face, for one call per entry of `seconds`.
    fn rest_on_steep_face(seconds: impl IntoIterator<Item = f32>) -> Vec3 {
        let mut motion = ReferenceMotion::default();
        seconds
            .into_iter()
            .fold(Vec3::new(-1.6, 6.6, 0.0), |feet, s| {
                motion.advance(&SteepFace, feet, Vec3::ZERO, s).0
            })
    }
    #[test]
    fn an_idle_actor_slides_down_a_steep_face_at_any_frame_rate() {
        for fps in [15.0, 30.0, 60.0] {
            let rest = rest_on_steep_face(std::iter::repeat_n(1.0 / fps, 240));
            assert!(rest.y.abs() < 0.05, "{fps}: {rest}");
        }
    }
    #[test]
    fn a_push_during_a_stall_holds_the_actor_only_until_the_hold_ends() {
        for (stall, after) in [(0.2, 30.0), (0.72, 30.0), (0.72, 15.0)] {
            let stalled = std::iter::once(stall);
            let rest = rest_on_steep_face(stalled.chain(std::iter::repeat_n(1.0 / after, 240)));
            assert!(rest.y.abs() < 0.05, "{stall} then {after}: {rest}");
        }
    }
    /// Contacts like [`Empty`], with ground under the feet only while `x` is below the edge.
    struct HoleBeyond(f32);
    impl ContactSource for HoleBeyond {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(vec![])
        }
        fn ground_gate(&self, feet: Vec3) -> bool {
            feet.x < self.0
        }
    }
    #[test]
    fn a_frame_without_ground_under_the_feet_keeps_the_frame_start() {
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::ZERO;
        for _ in 0..60 {
            feet = motion
                .advance(&HoleBeyond(1.0), feet, Vec3::X * (5.0 / 30.0), 1.0 / 30.0)
                .0;
        }
        assert!(feet.x < 1.0 && feet.x > 1.0 - 5.0 / 30.0, "{feet:?}");
        let held = feet;
        let next = motion
            .advance(&HoleBeyond(1.0), feet, Vec3::X * (5.0 / 30.0), 1.0 / 30.0)
            .0;
        assert_eq!(
            next, held,
            "each rejected frame leaves the actor where it stood"
        );
        let start = Vec3::new(5.0, 12.0, 0.0);
        let mut motion = ReferenceMotion::default();
        let (frozen, _, _) = motion.advance(&HoleBeyond(1.0), start, Vec3::NEG_Z, 1.0 / 30.0);
        assert_eq!(
            frozen, start,
            "an actor placed over a hole neither falls nor walks"
        );
    }
    #[test]
    fn a_release_between_sixtieth_ticks_moves_a_whole_frame_step_or_none() {
        let step = 5.0 / 30.0;
        for held_ticks in 1..=9 {
            let mut motion = ReferenceMotion::default();
            let mut feet = Vec3::ZERO;
            let mut moves = vec![];
            for tick in 0..12 {
                let request = if tick < held_ticks {
                    Vec3::X * (step / 2.0)
                } else {
                    Vec3::ZERO
                };
                let (next, _, _) = motion.advance(&Empty, feet, request, 1.0 / 60.0);
                if motion.advanced {
                    moves.push(next.x - feet.x);
                }
                feet = next;
            }
            assert!(
                moves
                    .iter()
                    .all(|m| m.abs() < 1e-6 || (m - step).abs() < 1e-5),
                "{held_ticks}: {moves:?}"
            );
            // The frame closes on every second tick and takes that tick's input.
            let whole = (held_ticks / 2) as f32;
            assert!(
                (feet.x - whole * step).abs() < 1e-5,
                "{held_ticks}: {feet:?}"
            );
        }
    }
    /// Distance a level 1 knockback carries an actor when the calls take `intervals` in turn.
    fn shoved_distance(intervals: &[f32]) -> f32 {
        let floor = CountedFloor(Default::default());
        let mut motion = ReferenceMotion::default();
        let mut shove = KnockbackShove::new(None, 1, Vec3::ZERO, Vec3::X).expect("a level 1 shove");
        let mut feet = Vec3::ZERO;
        for &seconds in intervals.iter().cycle().take(100) {
            let step = shove.step(None, seconds * ROUTINE_FPS);
            motion.owe(Vec3::new(step.x, 0.0, -step.y));
            feet = motion.advance(&floor, feet, Vec3::ZERO, seconds).0;
        }
        assert!(!shove.active() && motion.owed() == Vec3::ZERO);
        feet.x
    }

    /// The level 1 total of the reference table (docs/knockback-event-door-trigger-map-static-
    /// research-20261202.md, dwfc.7.7).
    const LEVEL_ONE_YALMS: f32 = 1.41;

    #[test]
    fn a_shove_travels_its_amount_at_any_call_interval() {
        for seconds in [0.030, 0.037, 0.07] {
            let moved = shoved_distance(&[seconds]);
            assert!(
                (moved - LEVEL_ONE_YALMS).abs() < 0.01,
                "{seconds} s a call: {moved}"
            );
        }
    }

    #[test]
    fn a_shove_travels_its_amount_over_mixed_call_intervals() {
        let moved = shoved_distance(&[0.030, 0.07, 0.008, 0.037, 0.004, 0.2, 0.045]);
        assert!((moved - LEVEL_ONE_YALMS).abs() < 0.01, "{moved}");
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

    #[test]
    fn a_carried_actor_walks_a_full_step_each_frame_and_keeps_its_height() {
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::ZERO;
        let mut steps = Vec::new();
        for _ in 0..60 {
            motion.set_carried(true);
            let before = feet;
            feet = motion
                .advance(&Empty, feet, Vec3::X * (5.0 / 60.0), 1.0 / 60.0)
                .0;
            if motion.advanced {
                steps.push(feet.x - before.x);
            }
        }
        assert_eq!(steps.len(), 30);
        assert!(
            steps.iter().all(|step| (step - 5.0 / 30.0).abs() < 1e-5),
            "{steps:?}"
        );
        assert_eq!(feet.y, 0.0);
    }

    #[test]
    fn a_released_actor_queries_the_floor_again() {
        let mut motion = ReferenceMotion::default();
        motion.set_carried(true);
        motion.advance(&Empty, Vec3::ZERO, Vec3::ZERO, 1.0 / 30.0);
        motion.set_carried(false);
        let (feet, _, _) = motion.advance(&Empty, Vec3::ZERO, Vec3::ZERO, 1.0 / 30.0);
        assert!(feet.y < 0.0, "{feet:?}");
    }
}
