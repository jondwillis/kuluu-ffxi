//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-walker-contracts.json` maps the audited ones to evidence or an open question.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use kuluu_render::camera::{chase_swing_step, CameraView};
use kuluu_render::components::{CurrRenderPos, IsSelf};
use kuluu_render::dat_mzb::{CameraCollisionSource, DrawDistance, ZoneGeomMode};
use kuluu_render::mog_house::PlacedFurniture;
use kuluu_render::scene::{BakedActor, SelfMotionCadence, SelfTerrainFacingSystems};
use kuluu_render::snapshot::SceneState;
use kuluu_render::{
    third_person_anchor_y, yaw_for_server_heading, CameraMode, ChaseCamera, OperatorCamera,
};

use kuluu_render::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot};
use kuluu_render::lock_target_anchor::{lock_point, own_lock_share, CameraPoint, LockPoint};
use kuluu_render::mouse::{
    camera_height_pitch_rate_rad_per_sec, camera_orbit_yaw_rate_rad_per_sec,
    CAMERA_EYE_RISE_YALMS_PER_SEC,
};

use kuluu_render::cutscene_camera::{CameraFrame, CutsceneCameraOverride, FreeCameraSeed};

use super::client_options::{ClientOptions, Switch};
use super::collision_bvh::{CameraDoorBoxes, CollisionBvh, ZoneCollisionBvh};
use super::locked_camera::{
    follow_share, lock_focal, short_of_wall, LockedCamera, LockedWorld, PLAYER_POINT_SLOT,
    WALL_RAY_RISE,
};

/// The Q/E catch: the rig turns after an owed turn at this rate
/// (framerate-independent exponential) once the gap is inside
/// super::input::LOCK_CAM_ARRIVAL_GAP_RAD; wider gaps turn at
/// super::input::LOCK_CAM_MAX_TURN_RAD_PER_SEC. A deliberate tuning: no
/// reference number fixes this rate. The spring-back consumer in FFXiMain.dll
/// retail-2026-09 (engage, RVA 0xA6998, orbiting by -ref x 6/max(dist, .01) at
/// applier 0x1EBB0) is an identified binary. Unverified lead (untracked note
/// 2026-10-07-camera-orbit-channels.md): that channel is gated separately from
/// direct camera actions, so this build does not apply it to manual orbit input.
const LOCK_TURN_RATE: f32 = 12.0;

/// After a camera turn or tilt the Chase Cam swing waits for this many ticks on which the first
/// follow stage is more than [`SWING_GATE_YALMS`] from where the input left it
/// (docs/chase-cam-follow-law-implement-d433-w16-20261225.json).
const SWING_GATE_TICKS: f32 = 4.0;
const SWING_GATE_YALMS: f32 = 0.5;

// The reference's free-eye distance band, per 60 Hz tick: past the outer distance the eye moves
// toward the focus by this share per yalm of excess, and far past it by half the excess. Inside the
// inner distance it moves away by this share per yalm of shortfall. Replayed against
// testdata/reference_eye_band.json.
const FREE_INNER_DISTANCE: f32 = 3.0;
const FREE_INNER_PUSH: f32 = 0.125;
/// The pivot height change, in yalms, below which a seated placement counts the look as still.
const STILL_LOOK_YALMS: f32 = 1e-4;
const FREE_OUTER_DISTANCE: f32 = 6.0;
const FREE_OUTER_PULL: f32 = 0.012;
const FREE_FAR_DISTANCE: f32 = 100.0;
/// Ticks of one reference frame at the baseline 30 FPS.
const REFERENCE_FRAME_TICKS: f32 = 2.0;
/// How far above a whole tick count a frame's ticks may sit and still run that count.
const WHOLE_TICK_TOLERANCE: f32 = 1e-3;
/// How far below a whole tick count the render clock may leave a frame and still run that count.
/// Kuluu's frame times jitter around the 30 FPS frame; the reference runs two whole ticks a frame.
const FRAME_TICK_TOLERANCE: f32 = 0.1;
/// Ticks after an inner push or a tilt before the eye's height gap is held again.
const FREE_HEIGHT_HOLDOFF_TICKS: f32 = 10.0;
/// Ticks the focus still follows the seed's anchor after a seat on a seed above the floor, before it
/// follows the body down. A fit, not a decoded mechanism: the reference eye ends 1.98 to 2.28 above
/// seeds 0.5 to 3.0 yalms over the Port San d'Oria seabed. With the drop 1.5 ticks in, the follow
/// below lands within 0.1 of each at 30 FPS.
const SEAT_HOLD_TICKS: f32 = 1.5;
/// Reference frames after which a seat's look point rests on the body: less than a millionth of
/// its drop is left by then.
const SEAT_SETTLE_FRAMES: u32 = 60;
/// Ticks the free eye holds still after first person ends, before the band moves it.
const FIRST_PERSON_RETURN_FREEZE_TICKS: f32 = 8.0;
/// A freeze with less than this left counts as spent, so rounding in a frame's tick count does not
/// hold the eye a frame longer.
const FREEZE_SPENT_TICKS: f32 = 1e-3;

/// Drag `point` toward `anchor` until it is no farther than `max` and no nearer
/// than `min`; inside the band it does not move. `fallback` is the direction
/// used when the two coincide. Instant: a clamp to a distance, never a rate.
pub fn leash(point: Vec2, anchor: Vec2, min: f32, max: f32, fallback: Vec2) -> Vec2 {
    let v = point - anchor;
    let d = v.length();
    if d < 1e-5 {
        return anchor + fallback * min;
    }
    let clamped = d.clamp(min, max);
    if clamped == d {
        point
    } else {
        anchor + v / d * clamped
    }
}

/// `next` as a yaw continuous with `yaw`: step by the wrapped difference, so
/// the accumulated chase yaw never jumps a full turn.
pub(crate) fn continuous_yaw(yaw: f32, next: f32) -> f32 {
    yaw + ((next - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI)
}

/// One step of the catch closing `gap` radians of turn: a wide gap turns at the
/// constant max rate, the exponential settles in inside the arrival gap.
fn catch_step(gap: f32, dt: f32) -> f32 {
    if gap.abs() > super::input::LOCK_CAM_ARRIVAL_GAP_RAD {
        let step = super::input::LOCK_CAM_MAX_TURN_RAD_PER_SEC * dt;
        gap.signum() * step.min(gap.abs())
    } else {
        let alpha = 1.0 - (-LOCK_TURN_RATE * dt).exp();
        gap * alpha
    }
}

/// Where the camera's focus and eye sit in the world, carried frame
/// to frame; `yaw` is the chase yaw this system last wrote, so a different
/// value next frame means the player turned the camera.
#[derive(Default)]
pub struct LeashState {
    /// The first of the focus's two easing stages; `focus` follows it.
    lead_focus: Option<Vec3>,
    focus: Option<Vec3>,
    eye: Option<Vec3>,
    /// The free eye's height hold, measured from the eye this frame settled on.
    eye_height: Option<EyeHeight>,
    /// The anchor's rise over the feet last frame, from the body estimate then available.
    anchor_rise: Option<f32>,
    /// The anchor's rise last frame was that of the body's own [`CameraPoint`].
    on_camera_point: bool,
    /// The standoff last asked for, so a different value now is a zoom the player made.
    distance: Option<f32>,
    yaw: Option<f32>,
    /// The chase pitch at the end of last frame, so a different value now is a tilt the player made.
    pitch: Option<f32>,
    /// The last solve was a terrain frame inside a held tilt, which covered its own time.
    tilt_held: bool,
    /// How far below the pivot the free camera looks while the player sits on a chair, eased
    /// from 0 toward [`SEATED_LOOK_DROP`] of the pivot's rise. The eye does not move.
    seat_drop: f32,
    /// The point the camera looked at last frame: a lock begins from it.
    look: Option<Vec3>,
    /// The previous frame was locked on: the release frame seeds the free eye and starts the handoff.
    was_locked: bool,
    /// Retail's locked camera ([`super::locked_camera`]) and the target it is locked on, while a lock
    /// holds.
    locked: Option<Lock>,
    /// The locked target and the height of its camera point, read once per lock as retail does
    /// (identified binary, see [`super::locked_camera`]).
    target_rise: Option<(u32, f32)>,
    /// How far the rendered view still sits from the chase rig's after a lock released.
    handoff: Option<Handoff>,
    /// The look points the free eye last saw clearly, and whether it is walking back along them.
    trail: EyeTrail,
    /// The previous frame was first person: the return frame seeds the free camera from its view.
    first_person: bool,
    /// Ticks left before the free eye moves again after first person ends.
    freeze: f32,
    /// Clock ticks of short frames that the band has not run yet, less than one reference frame.
    band_carry: f32,
    /// The Chase Cam swing's wait after camera input.
    swing_gate: SwingGate,
    /// Ticks the focus still follows the seed's anchor rather than the body ([`SEAT_HOLD_TICKS`]).
    seat_hold: f32,
    /// The seat whose look point still settles on a dropped body.
    seat_settle: Option<SeatSettle>,
    /// The player's feet last frame, so a lift deck's carry since then is known.
    feet: Option<Vec3>,
    /// The placement pose of the latest seat, still to be tested against the zone collision.
    placement: Option<Placement>,
    /// The pose an event's camera lock kept, until the released player stands at home.
    event_return: Option<EventReturn>,
}

/// How long after a camera lock ends the player's return still restores the locked pose.
const EVENT_RETURN_WAIT_SECS: f32 = 1.0;

/// The ground distance from the player's own position at which the drawn player counts as home.
const EVENT_RETURN_HOME_YALMS: f32 = 1.0;

/// The chase pose an event's camera lock kept. A script can release the lock shortly before the
/// event ends, while the player is still drawn at the scene spot. The free eye would then be
/// dragged by the player's return, but the reference shows the view from before the event
/// (docs/cutscene-timing-specs-implement-8d80-w9-20261223.json, `dwfc_5_49`).
#[derive(Clone, Copy)]
struct EventReturn {
    yaw: f32,
    pitch: f32,
    distance: f32,
    seconds_left: f32,
    /// The player was drawn away from home after the release.
    away: bool,
}

impl EventReturn {
    fn kept_by(chase: &ChaseCamera) -> Self {
        Self {
            yaw: chase.yaw,
            pitch: chase.pitch,
            distance: chase.distance,
            seconds_left: EVENT_RETURN_WAIT_SECS,
            away: false,
        }
    }

    fn restore(self, chase: &mut ChaseCamera) {
        chase.yaw = self.yaw;
        chase.pitch = self.pitch;
        chase.distance = self.distance;
        chase.turn_owed = 0.0;
    }

    /// Whether the player came home this frame, and the pose to keep waiting with otherwise.
    fn advance(self, off_home: f32, dt: f32) -> (bool, Option<Self>) {
        if off_home <= EVENT_RETURN_HOME_YALMS {
            return (self.away, None);
        }
        let seconds_left = self.seconds_left - dt;
        let waiting = (seconds_left > 0.0).then_some(Self {
            seconds_left,
            away: true,
            ..self
        });
        (false, waiting)
    }
}

/// The pose a seat placed the camera in: the player's feet (the seed, on a seed above the floor)
/// and the eye's offset from the look point.
#[derive(Clone, Copy)]
struct Placement {
    base: Vec3,
    offset: Vec3,
}

/// The reference's last four look points with a clear line to the free eye, newest first. An eye
/// that loses its line while the camera is idle walks back toward the oldest instead of snapping.
#[derive(Clone, Copy, Default)]
struct EyeTrail {
    points: [Vec3; 4],
    /// Points pushed since the trail was last cleared, as the reference's wrapping byte.
    count: u8,
    recovering: bool,
}

impl EyeTrail {
    fn push(&mut self, look: Vec3) {
        if look.distance(self.points[0]) < EYE_TRAIL_SPACING {
            return;
        }
        self.points.copy_within(0..3, 1);
        self.points[0] = look;
        self.count = self.count.wrapping_add(1);
    }

    /// Whether the trail can start a recovery. The reference compares its count as a signed byte,
    /// so only 4 through 127 pushes since the last clear qualify. A longer clear run snaps instead.
    fn is_long(&self) -> bool {
        self.count as i8 >= 4
    }

    fn clear(&mut self) {
        self.count = 0;
        self.recovering = false;
    }

    /// One frame of recovery: the eye eases toward the oldest point and stops close to it, or once
    /// the look point has moved too far from it.
    fn recover(&mut self, mut eye: Vec3, look: Vec3, dt: f32) -> Vec3 {
        let oldest = self.points[3];
        let ticks = dt.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC;
        let steps = ticks.ceil().clamp(0.0, 240.0);
        let share = if steps > 0.0 { ticks / steps } else { 0.0 };
        for _ in 0..steps as usize {
            let gap = oldest - eye;
            if gap.length() <= EYE_RECOVERY_SETTLED {
                self.clear();
                break;
            }
            eye += gap * EYE_RECOVERY_SHARE * share;
        }
        if oldest.distance(look) > EYE_RECOVERY_REACH {
            self.clear();
        }
        eye
    }
}

/// One frame of the reference's focus follow: two cascaded easing stages that
/// both settle on the player, so the focus has no permanent dead zone. The lead stage keeps
/// 0.875 of its gap to the anchor each tick and the focus keeps 0.75 of its gap to the lead.
/// The stages commute while both follow the player. The order matters on the return from first
/// person: the focus restarts from the first-person look point and keeps 0.75 per tick.
fn follow_focus(lead: Vec3, focus: Vec3, anchor: Vec3, dt: f32) -> (Vec3, Vec3) {
    let ticks = dt.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let lead = lead.lerp(anchor, 1.0 - 0.875_f32.powf(ticks));
    let focus = focus.lerp(lead, 1.0 - 0.75_f32.powf(ticks));
    (lead, focus)
}

/// The first follow stage, the look point and the highest the look point has been, as heights over
/// the sent point, `frames` reference frames after the seat's own frame. The body dropped `drop`
/// from the sent point [`SEAT_HOLD_TICKS`] into that frame.
fn seat_look(anchor: f32, drop: f32, frames: u32) -> (f32, f32, f32) {
    let ticks = |ticks: f32| ticks / super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let seed = Vec3::Y * anchor;
    let body = Vec3::Y * (anchor - drop);
    let (lead, focus) = follow_focus(seed, Vec3::ZERO, seed, ticks(SEAT_HOLD_TICKS));
    let mut peak = focus.y;
    let rest = ticks(REFERENCE_FRAME_TICKS - SEAT_HOLD_TICKS);
    let (mut lead, mut focus) = follow_focus(lead, focus, body, rest);
    peak = peak.max(focus.y);
    for _ in 0..frames {
        (lead, focus) = follow_focus(lead, focus, body, ticks(REFERENCE_FRAME_TICKS));
        peak = peak.max(focus.y);
    }
    (lead.y, focus.y, peak)
}

/// The look point of a seat on a sent point, from the seat until it rests on a body that dropped
/// from that point. The reference seats in one frame of its own, with the body on its floor by the
/// next (docs/charts/zone-arrival-floor.md, "The look point after the seat"). Kuluu waits for the
/// zone's collision over any number of frames of any length, so the look point waits with it and
/// then runs whole reference frames ([`seat_look`]). The rest then depends on the drop alone.
#[derive(Clone, Copy, Default)]
struct SeatSettle {
    /// Where the body stands on the ground.
    ground: Vec2,
    /// Clock ticks not yet run as a reference frame.
    carry: f32,
    /// Reference frames run since the body left the sent point.
    frames: u32,
    /// The highest look point of the last solve. The eye rides its rises and ignores its drops.
    peak: f32,
}

impl SeatSettle {
    /// Counts the whole reference frames that `seconds` completes.
    fn advance(&mut self, seconds: f32) {
        let ticks = seconds.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC + self.carry;
        let whole = ((ticks + FRAME_TICK_TOLERANCE) / REFERENCE_FRAME_TICKS).floor();
        self.carry = (ticks - whole * REFERENCE_FRAME_TICKS).max(0.0);
        self.frames = self
            .frames
            .saturating_add(whole as u32)
            .min(SEAT_SETTLE_FRAMES);
    }
}

/// The lead stage before this frame's follow. On a lift ride its height is the anchor's, so only the
/// focus stage trails the deck; the lead keeps its ground position. The reference's look point
/// trails a ride by one stage's distance
/// (docs/lift-free-eye-carry-paired-implement-d433-w188-20261226.json).
fn lead_on_ride(lead: Vec3, anchor: Vec3, riding: bool) -> Vec3 {
    if riding {
        lead.with_y(anchor.y)
    } else {
        lead
    }
}

/// One frame of the follow after a seat: `held` ticks toward the sent point, `seat` over the `goal`,
/// then `rest` ticks toward the goal itself. The seat outlives its hold, so a rider's lead takes the
/// sent height only while the hold runs.
fn follow_after_seat(
    (lead, focus): (Vec3, Vec3),
    goal: Vec3,
    seat: Vec3,
    (held, rest): (f32, f32),
    riding: bool,
) -> (Vec3, Vec3) {
    let tick = 1.0 / super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let (lead, focus) = if held > 0.0 {
        let lead = lead_on_ride(lead, goal + seat, riding);
        follow_focus(lead, focus, goal + seat, held * tick)
    } else {
        (lead, focus)
    };
    follow_focus(lead_on_ride(lead, goal, riding), focus, goal, rest * tick)
}

/// Holds the Chase Cam swing off after a camera turn or tilt until the player leaves the spot. The
/// default is open, as after a placement.
#[derive(Clone, Copy, Default)]
struct SwingGate {
    /// The first follow stage's ground position at the last camera input.
    at: Vec2,
    /// Ticks still to spend away from `at`.
    ticks: f32,
}

impl SwingGate {
    /// The gate closed by camera input while the first follow stage is at `lead`.
    fn closed(lead: Vec3) -> Self {
        Self {
            at: Vec2::new(lead.x, lead.z),
            ticks: SWING_GATE_TICKS,
        }
    }

    /// Spends one step of `ticks` with the first follow stage at `lead`. Returns whether the swing
    /// runs on this step.
    fn step(&mut self, lead: Vec3, ticks: f32) -> bool {
        if self.ticks > 0.0 && Vec2::new(lead.x, lead.z).distance(self.at) > SWING_GATE_YALMS {
            self.ticks -= ticks;
            if self.ticks <= FREEZE_SPENT_TICKS {
                self.ticks = 0.0;
            }
        }
        self.ticks <= 0.0
    }
}

/// The counters that the free eye's ticks spend.
struct EyeTicks<'a> {
    /// Ticks left before the eye moves again.
    freeze: &'a mut f32,
    swing: Option<ChaseSwing<'a>>,
}

impl<'a> EyeTicks<'a> {
    /// The ticks of a frame on which no swing runs.
    fn unswung(freeze: &'a mut f32) -> Self {
        Self {
            freeze,
            swing: None,
        }
    }
}

/// What the Chase Cam swing reads inside the free eye's tick loop.
struct ChaseSwing<'a> {
    /// The unit horizontal direction behind the body.
    behind: Vec2,
    /// The first follow stage after this frame's follow.
    lead: Vec3,
    gate: &'a mut SwingGate,
}

/// The free eye's height gap above the focus at the end of last frame, and the ticks left before
/// it is held again.
#[derive(Clone, Copy, Default)]
struct EyeHeight {
    gap: f32,
    holdoff: f32,
}

/// The band time of this frame, in whole ticks of at least one reference frame.
///
/// Reference observation: the reference moves its free eye once a frame, by that frame's whole
/// ticks, two at the baseline 30 FPS. A one-tick step can stop the eye short of a wall that two
/// ticks reach, and the side test then shifts it. The reference eye at 60 FPS leaves the axis in
/// the Zeruhn Mines crack this way; at 30 FPS it stays on the axis
/// (docs/camera-crack-frame-ticks-implement-ad37-w43-20261216.json). A render frame shorter than a
/// reference frame runs no band and carries its time to the next frame. A longer frame drops its
/// part tick, as the reference's whole-tick count does.
fn band_seconds(dt: f32, carry: &mut f32) -> f32 {
    let ticks = dt.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC + *carry;
    if ticks < REFERENCE_FRAME_TICKS - FRAME_TICK_TOLERANCE {
        *carry = ticks;
        return 0.0;
    }
    *carry = 0.0;
    (ticks + FRAME_TICK_TOLERANCE).floor() / super::input::RETAIL_MOVE_TICKS_PER_SEC
}

/// How far over the player's feet the rig seats: on the sent height, also far under the floor, as
/// in [`settle_placement`]. A placement in the zone spends a seed under the floor at once.
fn placement_seat_rise(chase: &mut ChaseCamera, in_zone: bool) -> f32 {
    let rise = chase.seat_rise;
    if in_zone {
        chase.seat_rise = rise.max(0.0);
    }
    rise
}

/// The height holdoff across a placement in the zone: whether the eye's height is held on the
/// placement's own frame, and the ticks left after it.
///
/// The reference's placement does not clear the count, so it runs on from the spot before
/// (docs/charts/camera-mounted-settle.md, "The height holdoff outlives the placement"). An eye at
/// rest at the inner distance never quite reaches it, so there the count is always full. The
/// reference's look point stays for one frame after its first risen one. Kuluu's does not, so that
/// frame's ticks are spent here.
fn holdoff_over_placement(last: Option<EyeHeight>, dt: f32) -> (bool, f32) {
    const PLACEMENT_FRAMES: f32 = 2.0;
    let ticks = (dt.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC + FRAME_TICK_TOLERANCE)
        .floor()
        .max(REFERENCE_FRAME_TICKS);
    let holdoff = last.map_or(0.0, |height| height.holdoff);
    let held = holdoff <= ticks;
    let left = (holdoff - ticks * PLACEMENT_FRAMES).max(0.0);
    tracing::trace!(
        target: "chase_cam",
        holdoff,
        ticks,
        held,
        left,
        "Chase camera placement count"
    );
    (held, left)
}

/// One frame of the reference's free eye. It keeps its spot while the focus moves inside the
/// distance band. Past 6.0 yalms it is drawn toward the focus in proportion to the excess. Inside
/// 3.0 it is pushed away, in 3D and then horizontally. The eye has no height follow of its own.
/// Above the focus, it is held at least as high over the focus as at the end of last frame. So it
/// rides focus rises, ignores drops, and keeps its height through an outer pull. Below the focus
/// nothing holds it, so the outer pull lifts it toward the focus. An inner push or a tilt
/// (`tilted`) suspends the hold for [`FREE_HEIGHT_HOLDOFF_TICKS`]. While `freeze` ticks remain,
/// the eye holds still and its height hold waits; each tick spends one.
#[cfg(test)]
fn follow_free_eye(
    eye: Vec3,
    focus: Vec3,
    dt: f32,
    fallback: Vec3,
    height: Option<EyeHeight>,
    tilted: bool,
    freeze: &mut f32,
) -> (Vec3, EyeHeight) {
    let band = FreeBand {
        tilted,
        outer_pull: true,
    };
    follow_free_eye_band(
        eye,
        focus,
        dt,
        fallback,
        height,
        band,
        EyeTicks::unswung(freeze),
    )
}

/// Which parts of the free eye's band run this frame.
#[derive(Clone, Copy)]
struct FreeBand {
    /// The player tilted the camera: the height hold waits [`FREE_HEIGHT_HOLDOFF_TICKS`].
    tilted: bool,
    /// The pull toward [`FREE_OUTER_DISTANCE`] runs. Reference observation
    /// (docs/event-route-free-camera-cs15-observations-20261220.json): in an event that holds the
    /// player, the eye stayed 100.00 yalms from the look point for 93 s, and the clipped route eyes
    /// kept their distance. So the outer pull does not run then.
    outer_pull: bool,
}

/// [`follow_free_eye`] with the band parts that `band` selects. With a swing, each tick that its
/// gate passes also swings the eye ([`chase_swing_step`]), before the band and with the band's reach.
fn follow_free_eye_band(
    mut eye: Vec3,
    focus: Vec3,
    dt: f32,
    fallback: Vec3,
    height: Option<EyeHeight>,
    band: FreeBand,
    counters: EyeTicks,
) -> (Vec3, EyeHeight) {
    let EyeTicks { freeze, mut swing } = counters;
    let FreeBand { tilted, outer_pull } = band;
    let ticks = dt.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let mut holdoff = height.map_or(0.0, |h| (h.holdoff - ticks).max(0.0));
    if tilted {
        holdoff = FREE_HEIGHT_HOLDOFF_TICKS;
    }
    // Whole ticks run as the reference runs them; a fractional frame splits into equal sub-steps.
    // The tolerance keeps a whole count that float time leaves a hair above it.
    let steps = (ticks - WHOLE_TICK_TOLERANCE).ceil().clamp(0.0, 240.0);
    let share = if steps > 0.0 { ticks / steps } else { 0.0 };
    for _ in 0..steps as usize {
        if *freeze > 0.0 {
            *freeze -= share;
            if *freeze > FREEZE_SPENT_TICKS {
                continue;
            }
            *freeze = 0.0;
        }
        let to_focus = focus - eye;
        let reach = to_focus.length();
        if let Some(swing) = swing.as_mut() {
            if swing.gate.step(swing.lead, share) {
                if let Some(step) = chase_swing_step(eye, focus, swing.behind, reach, share) {
                    eye.x += step.x;
                    eye.z += step.y;
                }
            }
        }
        if reach > FREE_FAR_DISTANCE {
            eye += to_focus / reach * (reach - FREE_FAR_DISTANCE) * 0.5 * share;
        } else if outer_pull && reach > FREE_OUTER_DISTANCE {
            eye += to_focus * (reach - FREE_OUTER_DISTANCE) * FREE_OUTER_PULL * share;
        }
        if reach < FREE_INNER_DISTANCE {
            eye -= to_focus * (FREE_INNER_DISTANCE - reach) * FREE_INNER_PUSH * share;
            holdoff = FREE_HEIGHT_HOLDOFF_TICKS;
        }
        let ground = Vec2::new(eye.x - focus.x, eye.z - focus.z);
        let span = ground.length();
        if span < FREE_INNER_DISTANCE {
            let direction = ground
                .try_normalize()
                .unwrap_or_else(|| Vec2::new(fallback.x, fallback.z).normalize_or_zero());
            let push = direction * (FREE_INNER_DISTANCE - span) * FREE_INNER_PUSH * share;
            eye.x += push.x;
            eye.z += push.y;
            holdoff = FREE_HEIGHT_HOLDOFF_TICKS;
        }
    }
    if let Some(last) = height.filter(|_| holdoff <= 0.0 && *freeze <= 0.0) {
        let gap = eye.y - focus.y;
        if gap > 0.0 && gap < last.gap {
            eye.y = focus.y + last.gap;
        }
    }
    (
        eye,
        EyeHeight {
            gap: (eye.y - focus.y).abs(),
            holdoff,
        },
    )
}

/// The rise of a rider's feet since last frame, or `None` when they are not on a lift.
/// Positions are Bevy translations; the lift lookup takes wire coordinates, where z grows down.
fn lift_carry(
    elevators: &kuluu_render::elevators::ZoneElevators,
    last: Vec3,
    now: Vec3,
) -> Option<f32> {
    let wire = |p: Vec3| [p.x, -p.z, -p.y];
    (elevators.in_shaft(wire(now)) && elevators.in_shaft(wire(last))).then_some(now.y - last.y)
}

/// Moves the eye with the deck under a rider. The pinned reference adds the deck's step to the eye
/// alone and restarts the height holdoff on each frame that has one. The look point follows the
/// player as on any ground. While the holdoff runs, the eye keeps its offset instead of its height
/// over the look point, and an eye that a gate hides moves in front of it instead of walking back
/// along the trail (docs/lift-deck-owner-and-camera-carry-implement-084c-w675-20261226.json).
/// A rising eye stops under a ceiling ([`rise_under_ceiling`]). Returns the step the eye took.
fn carry_on_deck(
    state: &mut LeashState,
    rise: f32,
    dt: f32,
    world: Option<&impl CameraGeometry>,
) -> f32 {
    if rise == 0.0 {
        return 0.0;
    }
    if let Some(height) = &mut state.eye_height {
        // The frame's own ticks come off the count before the eye uses it.
        height.holdoff = FREE_HEIGHT_HOLDOFF_TICKS + dt * super::input::RETAIL_MOVE_TICKS_PER_SEC;
    }
    let Some(eye) = &mut state.eye else {
        return rise;
    };
    let taken = world.map_or(rise, |world| rise_under_ceiling(*eye, rise, world));
    eye.y += taken;
    taken
}

/// The part of a deck's `rise` that leaves `eye` [`EYE_CLEARANCE`] under a ceiling. A slow frame
/// carries a rider the rise of several reference frames at once. [`keep_clearance`] looks up from
/// where the eye lands, so it misses a surface that such a step passes.
fn rise_under_ceiling(eye: Vec3, rise: f32, world: &impl CameraGeometry) -> f32 {
    if rise <= 0.0 {
        return rise;
    }
    match world.ray_cast(eye, Vec3::Y, rise + EYE_CLEARANCE) {
        Some(hit) => (hit - EYE_CLEARANCE).min(rise),
        None => rise,
    }
}

/// A lock in play: the target and the locked camera.
#[derive(Clone, Copy)]
struct Lock {
    target: u32,
    /// The camera the next frame carries on from.
    view: LockedCamera,
    /// The camera on screen: `view` run on by the part frame in `carry`.
    drawn: LockedCamera,
    carry: f32,
}

/// The rendered eye and look point minus the chase rig's. Retail runs one camera, so its free camera
/// starts wherever the lock left the eye, and the released rig starts there too. The look point eases
/// from the locked one to the focus at the share per tick retail's look point follows its goal with
/// ([`super::locked_camera::follow_share`]).
/// Identified binary for the follow share: see [`super::locked_camera`].
#[derive(Clone, Copy, Default)]
struct Handoff {
    eye: Vec3,
    look: Vec3,
}

impl Handoff {
    fn eased(self, dt: f32) -> Option<Self> {
        let keep = 1.0 - follow_share(dt);
        let next = Self {
            eye: self.eye * keep,
            look: self.look * keep,
        };
        (next.eye.length() > HANDOFF_SETTLED_YALMS || next.look.length() > HANDOFF_SETTLED_YALMS)
            .then_some(next)
    }
}

/// Whether the chase camera should collide with zone MMB static placements (Mog
/// House furniture and the exit-door model). Inside a Mog House this is always
/// on — the "furniture camera collision" (an unverified retail claim) — because the
/// interior is sealed
/// only by ~two dozen MMB placements and the closed door is one of them; without
/// this the camera slips through the doorway gap in the MZB wall and escapes the
/// room. Enabling it zone-wide would raycast thousands of city placements every
/// frame, so outside a Mog House it stays gated on the explicit source setting.
/// The BVH-build gate ([`super::collision_bvh::build_collision_bvh_system`]) and
/// the camera raycast MUST use this same predicate or they disagree on coverage.
///
/// The gap is real and still open: `mh_391_doorway_is_a_gap_in_mzb_collision`
/// finds MZB walls on 23 of 24 headings from the spawn anchor and nothing at all
/// on the 24th. So this is not made redundant by kuluu-0nnl putting every MZB
/// submesh into the collision set — MMB placements are a separate set entirely.
///
/// Note the two camera sources now differ in *policy*, not just coverage: MZB
/// triangles are filtered by retail's `DoubleSidedSkipPolicy`
/// ([`ffxi_dat::mzb::double_sided_skip`]) while MMB models carry no
/// `CollisionMeshHeader.Flags` and are raycast whole.
/// The retail skip policy is unverified implementation history (research/XIClient).
pub fn camera_collides_with_mmb(source: CameraCollisionSource, in_mog_house: bool) -> bool {
    source.uses_mmb() || in_mog_house
}

/// Geometry a camera segment test can hit. `ray_cast` takes a unit `dir` and returns the distance
/// to the nearest two-sided hit short of `max_t`.
trait CameraGeometry {
    fn ray_cast(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<f32>;
}

impl CameraGeometry for CollisionBvh {
    fn ray_cast(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<f32> {
        CollisionBvh::ray_cast(self, origin, dir, max_t)
    }
}

/// The placed Mog House furnishings' meshes while the Furniture Camera Collision switch is on,
/// else nothing. The reference collides every furnishing by its own mesh, whatever its item
/// (docs/furniture-camera-collision-solidity-observations-20261222.json). Only the mesh's
/// [`CameraFaces`](kuluu_render::components::CameraFaces) stop it, so the eye can pass one face of
/// a post and stop at another.
fn camera_furniture<'a>(
    on: bool,
    furniture: &Query<Entity, With<PlacedFurniture>>,
    children: &Query<&Children>,
    bvhs: &'a Query<&CollisionBvh>,
) -> Vec<&'a CollisionBvh> {
    if !on {
        return Vec::new();
    }
    furniture
        .iter()
        .flat_map(|root| std::iter::once(root).chain(children.iter_descendants(root)))
        .filter_map(|entity| bvhs.get(entity).ok())
        .collect()
}

/// Everything the free and locked camera tests hit: the zone's collision mesh, the closed RID
/// door boxes ([`CameraDoorBoxes`]) and the [`camera_furniture`] meshes.
#[derive(Clone, Copy)]
struct CameraWorld<'a> {
    zone: &'a CollisionBvh,
    doors: Option<&'a CollisionBvh>,
    furniture: &'a [&'a CollisionBvh],
}

impl CameraGeometry for CameraWorld<'_> {
    fn ray_cast(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<f32> {
        let zone = self.zone.ray_cast(origin, dir, max_t);
        let door = self
            .doors
            .and_then(|doors| doors.ray_cast(origin, dir, zone.unwrap_or(max_t)));
        let nearest = door.or(zone);
        self.furniture.iter().fold(nearest, |nearest, mesh| {
            mesh.ray_cast(origin, dir, nearest.unwrap_or(max_t))
                .or(nearest)
        })
    }
}

// An eye that hits a wall stops this far short of it, but never closer than
// CAMERA_MIN_DISTANCE to the anchor (tiny interiors like the Mog House would otherwise
// collapse it inside the character model). Both values are unverified against the
// reference, and the reference's free camera has no such step. So they shape only the locked
// rig and frames without the free terrain test; a free eye that passed that test is drawn where
// the test left it, however close to the look point.
const WALL_PAD: f32 = 0.25;

const CAMERA_MIN_DISTANCE: f32 = 0.5;

/// How far below the pivot the eye may sit when tilted up, yalms: the reference's eye floor. The
/// zone BVH raycast cannot see unauthored floor gaps, so the boom is cut short here too, not just
/// by [`ChaseCamera::orbit_radius`].
const EYE_FLOOR_BELOW_PIVOT: f32 = ChaseCamera::EYE_FLOOR_BELOW_ANCHOR;

/// A free eye that the look point's ray finds behind geometry moves to the first hit, then this
/// much further toward the look point, yalms.
const EYE_HIT_STANDOFF: f32 = 0.5;

/// The last terrain test of a free frame leaves a hidden eye this far in front of the hit, toward
/// the look point, yalms.
const EYE_FINAL_STANDOFF: f32 = 0.2;

/// A moved free eye stays this far above the floor, below the ceiling and from geometry at its
/// sides, yalms.
const EYE_CLEARANCE: f32 = 0.17;

/// Two side hits closer together than this are one surface, which the side test skips, yalms.
const EYE_SIDE_SAME_HIT: f32 = 1e-4;

/// A free frame that ends with the eye nearer than this to where it started puts it back there,
/// yalms.
const EYE_STILL: f32 = 1e-4;

/// How far above and below the eye the clearance looks for a floor or ceiling, yalms.
const EYE_CLEARANCE_REACH: f32 = 10.0;

/// The clearance runs only on frames that move the eye further than this, yalms.
const EYE_CLEARANCE_MOVED: f32 = 0.01;

/// The placement pose looks this far above the player's feet, yalms. Reference observation
/// (kuluu-next-f6s0.31.12): its first frame after `!pos` shows the look point there, before the
/// focus rises toward the body.
const PLACEMENT_LOOK_RISE: f32 = 0.5;

/// Clock ticks of each frame of a rise from a placement, the lead stage's own frame first.
type PlacementTicks = [f32; 9];

/// The frames of Kuluu's rise from a placement.
///
/// The reference counts a frame as the whole part of the mean of its last four frame times, from 2 to
/// 20 ticks. The zone's load is one long frame, so the four frames after it share one count, and the
/// load time sets it: 3 to 11 in the recorded runs. Kuluu loads a zone over many short frames and has
/// no such frame, so it takes one count from that range for every host. Of the counts from 2 to 20,
/// only 4 gives every recorded rest (docs/charts/camera-ceiling-collision.md, "The ticks of a
/// placement's first frames").
const PLACEMENT_RISE_TICKS: PlacementTicks = [4.0, 4.0, 4.0, 4.0, 2.0, 2.0, 2.0, 2.0, 2.0];

/// The least clock ticks that the look point of a placement inside the zone moves on its first frame,
/// when the body drops from the sent point on that frame. The first terrain test runs from there, so
/// a render frame near two ticks can meet geometry beside the sent point that the next count clears.
///
/// A fit, not a decoded rule: the reference eye ends 2.34 to 2.35 over points sent 3 yalms above the
/// ground at 30 FPS. Three ticks give 2.37 and two give 2.28. In the Metalworks lift shaft only
/// three or more keep the eye 4.0 back (docs/charts/movement-lift-boarding.md, "The camera after a
/// placement over a deck").
const PLACEMENT_DROP_TICKS: f32 = 3.0;

/// A player who walked this far from a placement has left it, so its terrain test is dropped, yalms.
const PLACEMENT_LEFT_YALMS: f32 = 0.5;

/// A tilt's time past this share of a frame over the last whole frame starts another step.
const TILT_STEP_SLACK: f32 = 0.25;

/// The most steps one tilt runs, each at most one reference frame.
const TILT_MAX_STEPS: f32 = 64.0;

/// The most one solve's tilt may move the eye, yalms: the rise [`TILT_MAX_STEPS`] reference frames
/// cover at the held key's rate. A longer rise would stretch each step past a reference frame,
/// where the band overshoots further on every tick until the eye is not finite.
const TILT_MAX_RISE: f32 = TILT_MAX_STEPS * REFERENCE_FRAME_TICKS
    / super::input::RETAIL_MOVE_TICKS_PER_SEC
    * CAMERA_EYE_RISE_YALMS_PER_SEC;

/// A clear look point joins the eye's trail once it lies further than this from the newest, yalms.
const EYE_TRAIL_SPACING: f32 = 0.1;

/// Each tick, a recovering eye covers this share of its gap to the oldest trail point.
const EYE_RECOVERY_SHARE: f32 = 0.05;

/// Recovery ends when the eye comes within this of the oldest trail point, yalms.
const EYE_RECOVERY_SETTLED: f32 = 0.05;

/// Recovery ends when the oldest trail point lies further than this from the look point, yalms.
const EYE_RECOVERY_REACH: f32 = 10.0;

const OUTWARD_LERP: f32 = 0.18;

const INWARD_LERP: f32 = 0.45;

/// The share of the pivot's rise the look point drops on a chair, and the share of the gap to
/// it each 60 Hz tick keeps. The reference looked 1.14 yalms up standing and 0.57 seated, with
/// an unchanged eye, closing 44 percent of the gap per 30 fps frame
/// (docs/sitchair-camera-observations-20261222.json).
const SEATED_LOOK_DROP: f32 = 0.5;
const SEATED_LOOK_KEEP: f32 = 0.75;

/// The released view counts as back on the chase rig once both offsets are this short.
const HANDOFF_SETTLED_YALMS: f32 = 1e-3;

/// A Q/E turn the camera owes lands outright once the catch leaves less than this of it.
const TURN_OWED_SETTLED_RAD: f32 = 1e-3;

/// Everything the camera solve reads and writes, apart from the state it carries.
#[derive(SystemParam)]
pub struct CameraInputs<'w, 's> {
    mode: Res<'w, CameraMode>,
    view: Option<Res<'w, CameraView>>,
    settings: Res<'w, kuluu_render::GraphicsSettings>,
    preferences: Res<'w, kuluu_render::CameraPreferences>,
    chase: ResMut<'w, ChaseCamera>,
    step: Res<'w, kuluu_render::camera::CameraStepSmoothing>,
    time: Res<'w, Time>,
    fixed_time: Option<Res<'w, Time<Fixed>>>,
    cadence: Option<Res<'w, SelfMotionCadence>>,
    scene_state: Res<'w, SceneState>,
    cutscene: Res<'w, kuluu_render::cutscene::CutsceneMode>,
    route_seed: Option<Res<'w, CutsceneCameraOverride>>,
    zone_bvh: Res<'w, ZoneCollisionBvh>,
    door_boxes: Option<Res<'w, CameraDoorBoxes>>,
    elevators: Option<Res<'w, kuluu_render::elevators::ZoneElevators>>,
    options: Option<Res<'w, ClientOptions>>,
    placed: Query<'w, 's, Entity, With<PlacedFurniture>>,
    descendants: Query<'w, 's, &'static Children>,
    meshes: Query<'w, 's, &'static CollisionBvh>,
    self_q: Query<
        'w,
        's,
        (
            &'static Transform,
            Option<&'static BakedActor>,
            Option<&'static Children>,
            Option<&'static CurrRenderPos>,
            Option<(&'static CameraPoint, &'static FfxiRenderRoot)>,
        ),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
    cam_q: Query<'w, 's, &'static mut Transform, (With<OperatorCamera>, Without<IsSelf>)>,
    lock_on: Res<'w, kuluu_render::lock_on::LockOn>,
    target_q: Query<
        'w,
        's,
        (
            &'static kuluu_render::components::WorldEntity,
            &'static Transform,
            Option<&'static BakedActor>,
            Option<&'static Children>,
            Option<(&'static LockPoint, &'static FfxiRenderRoot)>,
        ),
        (Without<IsSelf>, Without<OperatorCamera>),
    >,
    view_fov: Res<'w, kuluu_render::ViewFov>,
    render_q: Query<'w, 's, (&'static FfxiRenderActor, &'static GlobalTransform)>,
}

impl CameraInputs<'_, '_> {
    /// Whether the terrain frames drive the camera this frame. The reference moves the actor and
    /// then its camera once per 30 Hz frame, so a plain follow advances only on those frames and
    /// the render frames between them draw its two latest poses. A lock, a scripted view, first
    /// person and a re-seat run on the render frame instead (reference observation:
    /// docs/camera-crack-frame-ticks-implement-ad37-w43-20261216.json).
    fn follows_terrain_frames(&self, rig: &CameraRig) -> bool {
        self.cadence.as_ref().is_some_and(|cadence| cadence.enabled)
            && matches!(*self.mode, CameraMode::Chase)
            && !self.cutscene.camera_locked
            && self.chase.synced_initial
            && !self.chase.snap_to_anchor
            && self.lock_on.held_target().is_none()
            && self.route_seed.as_ref().is_none_or(|seed| seed.0.is_none())
            && !rig.leash.was_locked
            && !rig.leash.first_person
            && rig.leash.handoff.is_none()
            && rig.drawn.is_some()
    }
}

/// The camera state carried between solves. A shared resource when the terrain frames drive the
/// camera, so both schedules advance the same rig.
#[derive(Resource, Default)]
pub struct CameraRig {
    leash: LeashState,
    /// The eased wall pull-in distance.
    smoothed_effective: Option<f32>,
    /// The poses of the two latest solves, the older first.
    drawn: Option<[Transform; 2]>,
}

/// Advances the camera rig on the player's terrain frames, after the fixed movement step
/// has published them and the body has turned for them ([`SelfTerrainFacingSystems`]). Without it
/// [`resolve_camera`] solves every render frame.
pub struct CameraTerrainFramePlugin;

impl Plugin for CameraTerrainFramePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraRig>()
            .configure_sets(
                FixedUpdate,
                SelfTerrainFacingSystems.after(super::input::LocalMovementSet::Predict),
            )
            .add_systems(
                FixedUpdate,
                step_camera_on_terrain_frame
                    .after(super::input::LocalMovementSet::Capture)
                    .after(SelfTerrainFacingSystems)
                    .run_if(in_state(super::AppPhase::InGame)),
            );
    }
}

/// One 30 Hz terrain frame, as the camera follows it.
#[derive(Clone, Copy)]
struct TerrainFrame {
    seconds: f32,
    position: Vec3,
}

/// Draws the camera each render frame, and solves it unless the terrain frames drive it
/// ([`step_camera_on_terrain_frame`]).
pub fn resolve_camera(
    mut inputs: CameraInputs,
    shared: Option<ResMut<CameraRig>>,
    mut local: Local<CameraRig>,
) {
    let mut shared = shared;
    let rig: &mut CameraRig = match shared.as_deref_mut() {
        Some(rig) => rig,
        None => &mut local,
    };
    if !inputs.follows_terrain_frames(rig) {
        solve_camera(&mut inputs, rig, None);
        return;
    }
    let (Some([older, newer]), Some(cadence)) = (rig.drawn, inputs.cadence.as_ref()) else {
        return;
    };
    // The same blend as the player's Transform, so the camera holds its place beside them.
    let overstep = inputs
        .fixed_time
        .as_ref()
        .map_or(0.0, |time| time.overstep().as_secs_f32());
    let alpha = ((cadence.elapsed + overstep) / cadence.period).clamp(0.0, 1.0);
    if let Ok(mut cam_t) = inputs.cam_q.single_mut() {
        cam_t.translation = older.translation.lerp(newer.translation, alpha);
        cam_t.rotation = older.rotation.slerp(newer.rotation, alpha);
    }
}

/// Solves the camera on each terrain frame, between the actor's move and the next one, so the held
/// run reads a follow yaw that does not depend on the render frame timing.
pub fn step_camera_on_terrain_frame(mut inputs: CameraInputs, mut rig: ResMut<CameraRig>) {
    let Some(seconds) = inputs
        .cadence
        .as_ref()
        .filter(|cadence| cadence.advanced)
        .map(|cadence| cadence.span)
    else {
        return;
    };
    if !inputs.follows_terrain_frames(&rig) {
        return;
    }
    let Ok((_, _, _, Some(position), _)) = inputs.self_q.single() else {
        return;
    };
    let frame = TerrainFrame {
        seconds,
        position: position.0,
    };
    solve_camera(&mut inputs, &mut rig, Some(frame));
}

/// The single chase-camera authority: a leash with slack at both ends, the
/// camera spring that decides how fast the eye reaches the leash's goal, the
/// locked-on camera, and the wall pull-in against the zone MZB BVH, with one
/// transform write at the end.
///
/// While a running event holds the camera (CutsceneMode::camera_locked) this
/// system writes nothing: the cutscene camera route (kuluu-render's
/// advance_cutscene_camera_task) owns the operator camera, and a chase write
/// would pull the scripted view back behind the player every frame. The leash
/// resets while held, so on release the chase starts from a clean state with its
/// kept yaw, pitch and distance. A player who returns from the scene spot just
/// after the release starts it from that state again ([`EventReturn`]). The events that instead seat it behind the
/// player do so through [`ChaseCamera`] (kuluu-render's
/// apply_cutscene_camera_seats).
///
/// An event without that lock leaves this camera running. Reference observation
/// (docs/event-route-free-camera-cs15-observations-20261220.json): a route frame
/// or a MAPLOAD only re-seats the eye and look point at the start of the frame
/// ([`CutsceneCameraOverride`], filled by advance_cutscene_camera_task before
/// this system). The normal free step then runs from there: the look point eases
/// toward the player, the eye keeps its band and is clipped against the active
/// map collision. While the event holds the player, the band's outer pull does
/// not run: the reference eye stayed 100.00 yalms out for 93 s with the player
/// still. While a route frame is pending, the drawn view is that frame itself:
/// the free step is not drawn until the route stops seeding it.
///
/// The camera is a world point (the eye) on a leash from a focus point. The
/// focus is what the camera looks at: it eases after the player's anchor
/// through the reference's two follow stages ([`follow_focus`]). The Debug
/// menu Camera_leash row, off by default, adds a dead zone the player moves in
/// without the focus reacting. The eye keeps its spot while the focus moves
/// inside the reference's distance band and is eased back into the band
/// outside it ([`follow_free_eye`]); the chase pitch and yaw then follow the
/// eye. A tilt or a zoom re-seats the eye at the current standoff.
/// `CameraPreferences::spring` eases only the boom's wall pull-in, never the bearing. The yaw
/// is the direction from the focus to the eye; a frame where something else wrote
/// chase.yaw (the mouse, the yaw keys, a stair warp) swings the eye around the focus to that yaw at
/// once, whatever `CameraPreferences::spring` says. A Q/E turn
/// is paid separately (ChaseCamera::turn_owed): the rig swings round the
/// player after it at the catch rate ([`catch_step`]), with the spring on or off.
///
/// Locked on, retail's locked camera renders the view instead
/// ([`super::locked_camera`]): it looks at the point midway between the player
/// and the target and holds the eye inside a cone round the line from the
/// target through the player. An eye outside the cone turns in to its edge, one
/// inside it stays put, and a side step carries the player a few yalms before
/// the camera follows. The mouse and the pad stick still turn and tilt that eye
/// inside the cone. The chase rig runs on underneath on the
/// locked view's bearing. On release the free eye starts at the locked eye and
/// stays there until the follow moves it, as the reference's does. The look
/// point eases from the locked one to the focus (LeashState::handoff).
///
/// The return from first person works the same way: the free eye starts at the first-person eye
/// and the focus at the first-person look point. The eye holds still for a few ticks while the
/// focus eases back to the player, and then the band carries it out.
///
/// Init sync aligns yaw behind the player on the first frame.
/// snap_to_anchor (zone/warp) resets the leash to the exact position.
///
/// The collision pull-in: a ray from the pivot along the boom, where walls
/// block and mobs do not. Closed RID door boxes block it as the zone mesh does,
/// the boxes the walker sweeps too; door leaves without a RID box do not. A free
/// eye that passed the reference's terrain test skips it. The nearest hit
/// shortens the boom so the camera does not clip through geometry; cast from
/// the pivot (the player), not the glide origin, so wall pull-in is measured
/// from where the camera is actually looking. The BVH rebuilds ~1 s after
/// zone geometry goes quiet; until then there is no ray and the boom runs
/// unclipped. A placement seated meanwhile is settled against it when it
/// arrives ([`settle_placement`]).
///
/// Boom-length easing (not position) snaps in fast when a wall appears and
/// eases out slow when it clears, so the camera does not jitter at wall
/// edges; the camera spring moves the eye, this only smooths the pull-in
/// distance. The single write places the eye along the boom from the focus
/// while the camera looks at the focus, so however the rig moves the player
/// stays centered and rotation orbits the focus; with the spring off the eye
/// sits on the leash's goal and this reduces to the plain centered behavior.
fn solve_camera(inputs: &mut CameraInputs, rig: &mut CameraRig, frame: Option<TerrainFrame>) {
    let CameraInputs {
        mode,
        view,
        settings,
        preferences,
        chase,
        step,
        time,
        scene_state,
        cutscene,
        route_seed,
        zone_bvh,
        door_boxes,
        elevators,
        options,
        placed,
        descendants,
        meshes,
        self_q,
        cam_q,
        lock_on,
        target_q,
        view_fov,
        render_q,
        ..
    } = inputs;
    let chase = &mut **chase;
    let mut previous_pose = rig.drawn.take().map(|[_, newer]| newer);
    let CameraRig {
        leash: leash_state,
        smoothed_effective,
        ..
    } = rig;
    if !matches!(**mode, CameraMode::Chase) {
        *smoothed_effective = None;
        *leash_state = LeashState {
            first_person: true,
            ..Default::default()
        };
        chase.turn_owed = 0.0;
        return;
    }
    // A running event holding the camera owns the operator camera (the
    // cutscene camera route advances or freezes it after this system): the
    // chase must not attach to the player while the script owns the view.
    if cutscene.camera_locked {
        *smoothed_effective = None;
        *leash_state = LeashState {
            event_return: Some(EventReturn::kept_by(chase)),
            ..Default::default()
        };
        chase.turn_owed = 0.0;
        return;
    }
    let Ok((self_t, baked, self_children, _, camera_point)) = self_q.single() else {
        *smoothed_effective = None;
        *leash_state = LeashState::default();
        chase.turn_owed = 0.0;
        return;
    };
    let Ok(mut cam_t) = cam_q.single_mut() else {
        return;
    };

    if !chase.synced_initial {
        // A freshly spawned camera owns no history: the resolver-local leash and eased boom distance
        // belong to whatever session last ran, so a same-zone reentry would otherwise rebuild on them.
        *smoothed_effective = None;
        *leash_state = LeashState::default();
        chase.yaw = yaw_for_server_heading(scene_state.snapshot.self_pos.heading);
        // The self actor can exist before the zone-in placement lands, so the
        // yaw follows the heading while the session is still entering the zone.
        chase.synced_initial = !matches!(
            scene_state.snapshot.stage,
            kuluu_snapshot::Stage::MapBootstrap | kuluu_snapshot::Stage::Zoning
        );
    }

    // Without zone collision there is no camera terrain at all, door boxes included.
    let furniture = camera_furniture(
        options
            .as_ref()
            .is_some_and(|o| o.get(Switch::FurnishingCameraCollision)),
        placed,
        descendants,
        meshes,
    );
    // The tree of the zone the player left must not settle a placement in the new one: it finds
    // nothing there, and the placement would be spent before the new zone's collision arrives.
    let zone_file = kuluu_render::snapshot::effective_zone_file_id(&scene_state.snapshot);
    let terrain = zone_bvh.of_zone(zone_file).map(|zone| CameraWorld {
        zone,
        doors: door_boxes.as_deref().and_then(CameraDoorBoxes::bvh),
        furniture: &furniture,
    });
    let player_pos = frame.map_or(self_t.translation, |frame| frame.position);
    let routed = route_seed.as_deref().is_some_and(|seed| seed.0.is_some());
    let mut event_return = None;
    if let Some(kept) = leash_state
        .event_return
        .take()
        .filter(|_| !chase.snap_to_anchor && !routed)
    {
        let home = kuluu_render::ffxi_to_bevy(scene_state.snapshot.self_pos.pos);
        let seconds = frame.map_or_else(|| time.delta_secs(), |frame| frame.seconds);
        let (returned, waiting) = kept.advance(player_pos.xz().distance(home.xz()), seconds);
        event_return = waiting;
        if returned {
            kept.restore(chase);
            *leash_state = LeashState::default();
            *smoothed_effective = None;
            previous_pose = None;
        }
    }
    // The reference reads the posed point of the body each frame, and its look point eases to it.
    let point_rise_now = camera_point
        .and_then(|(point, root)| point.on(root))
        .and_then(|slot| point_rise(self_children, render_q, slot, player_pos));
    let anchor_rise = point_rise_now.unwrap_or_else(|| third_person_anchor_y(baked));
    // A new anchor rise is a better estimate of the body, usually its skeleton arriving after a
    // zone-in. The reference has no such estimate. So the focus and eye move with it at once,
    // instead of the follow treating it as player motion that the eye's height hold ignores.
    let ride = elevators
        .as_deref()
        .zip(leash_state.feet)
        .and_then(|(elevators, last)| lift_carry(elevators, last, player_pos));
    let on_camera_point = point_rise_now.is_some();
    let reseat = leash_state
        .anchor_rise
        .filter(|_| !(on_camera_point && leash_state.on_camera_point))
        .map_or(0.0, |last| anchor_rise - last);
    let state = &mut *leash_state;
    for point in [
        &mut state.lead_focus,
        &mut state.focus,
        &mut state.eye,
        &mut state.look,
    ]
    .into_iter()
    .flatten()
    {
        *point += Vec3::Y * reseat;
    }
    let anchor_y = Vec3::Y * (anchor_rise - step.offset);
    let player_anchor = player_pos + anchor_y;
    let pivot_xz = Vec2::new(player_pos.x, player_pos.z);
    let mut dt = frame
        .map_or_else(|| time.delta_secs(), |frame| frame.seconds)
        .max(1e-4);
    let carried = carry_on_deck(leash_state, ride.unwrap_or(0.0), dt, terrain.as_ref());

    // A zone-in waiting for its floor seats again on each solve: the load time must not move it.
    let awaiting = chase.awaiting_floor && !chase.snap_in_zone && lock_on.held_target().is_none();
    chase.snap_to_anchor |= awaiting;

    // The return from first person hands the free camera that view: the eye stays where first
    // person put it, and the focus restarts from the first-person look point. The eye then holds
    // still for FIRST_PERSON_RETURN_FREEZE_TICKS while the focus eases back to the player.
    if std::mem::take(&mut leash_state.first_person) && !chase.snap_to_anchor {
        let eye = cam_t.translation;
        let look = eye + cam_t.forward() * kuluu_render::camera::FIRST_PERSON_LOOK_AHEAD;
        *leash_state = LeashState {
            lead_focus: Some(player_anchor),
            focus: Some(look),
            eye: Some(eye),
            eye_height: Some(EyeHeight {
                gap: (eye.y - look.y).abs(),
                holdoff: 0.0,
            }),
            anchor_rise: Some(anchor_rise),
            on_camera_point,
            distance: Some(chase.distance),
            yaw: Some(chase.yaw),
            pitch: Some(chase.pitch),
            look: Some(look),
            freeze: FIRST_PERSON_RETURN_FREEZE_TICKS,
            ..Default::default()
        };
    }

    let seed = route_seed
        .as_deref()
        .and_then(|seed| seed.0)
        .filter(|_| !chase.snap_to_anchor);
    let route_frame = seed.and_then(FreeCameraSeed::drawn);
    if let Some(frame) = seed.map(FreeCameraSeed::frame) {
        seed_route_frame(leash_state, chase, frame, player_anchor, anchor_rise);
        // A seeded frame starts again from the route, so the free state is one frame's step.
        // Reference observation (docs/event-route-free-camera-cs15-observations-20261220.json,
        // scene_640): the free eye holds 68 to 73 yalms behind the route eye, the two-tick step of
        // a baseline 30 FPS frame. Every seeded frame runs exactly those ticks: a frame that a scene
        // load slowed would pull the free state toward the player, and a short frame would leave it
        // on the route.
        dt = REFERENCE_FRAME_TICKS / super::input::RETAIL_MOVE_TICKS_PER_SEC;
    }
    let outer_pull = !cutscene.holds_player();

    let yaw_dir = |yaw: f32| Vec2::new(yaw.sin(), yaw.cos());
    let boom_dir = |yaw: f32, pitch: f32| {
        Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        )
    };

    // Debug menu Camera_leash row: a pause box in yalms the player moves in
    // without the focus reacting. 0, the default, turns it off.
    let follow_goal = match leash_state.lead_focus {
        Some(f) if preferences.leash_yalms > 0.0 => {
            let held = leash(
                Vec2::new(f.x, f.z),
                pivot_xz,
                0.0,
                preferences.leash_yalms,
                Vec2::ZERO,
            );
            Vec3::new(held.x, player_anchor.y, held.y)
        }
        _ => player_anchor,
    };
    // A lock looks through its own camera, so the free focus restarts on the player. A snap starts
    // the focus at the feet with the lead already on the anchor, so the focus rises at the focus
    // stage's rate. The reference's first frame after a zone-in shows that rise two ticks in.
    // A rig that seats with no history (a snap, or each frame of a zone-in) seats on the seed the
    // body dropped from, not on the floor it landed on. On a seed above the floor the focus starts at
    // the seed's feet and rises for SEAT_HOLD_TICKS before it follows the body down. The eye rides
    // that short rise and then holds its height. A zone-in frame seats the same way but does not
    // start the rise, because the drop arrives while the zone is still loading.
    // A placement inside the zone, and the position it asked for, which the body may have slid from.
    // Reference observation (docs/camera-low-furniture-rule-implement-084c-w212-20261224.json): the
    // eye and look point seat on that position, the look point PLACEMENT_LOOK_RISE over it. Both then
    // run one whole frame of the rise before the first terrain test, so the ray clears low geometry
    // that a zone-in's test from the low look point meets.
    let in_zone = std::mem::take(&mut chase.snap_in_zone) && chase.snap_to_anchor;
    let seat = Vec3::Y * placement_seat_rise(chase, in_zone);
    let shift = std::mem::take(&mut chase.seat_shift);
    let requested = player_pos + seat + Vec3::new(shift.x, 0.0, shift.y);
    let placed_look = requested + Vec3::Y * PLACEMENT_LOOK_RISE;
    let ticks = dt * super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let mut seat_hold = 0.0;
    let (mut lead_focus, followed_focus) = match (leash_state.lead_focus, leash_state.focus) {
        // The placement comes before the lock: the reference moves its one camera to the seat, and a
        // lock then carries on from there.
        _ if in_zone => {
            let least = if seat.y > 0.0 {
                PLACEMENT_DROP_TICKS
            } else {
                REFERENCE_FRAME_TICKS
            };
            follow_focus(
                requested + anchor_y,
                placed_look,
                player_anchor,
                dt.max(least / super::input::RETAIL_MOVE_TICKS_PER_SEC),
            )
        }
        _ if lock_on.held_target().is_some() => (player_anchor, player_anchor),
        _ if chase.snap_to_anchor => {
            seat_hold = (SEAT_HOLD_TICKS - ticks).max(0.0);
            follow_focus(
                player_anchor + seat,
                player_pos + seat,
                player_anchor + seat,
                dt,
            )
        }
        (Some(lead), Some(focus)) => {
            let held = leash_state.seat_hold.min(ticks);
            seat_hold = leash_state.seat_hold - held;
            follow_after_seat(
                (lead, focus),
                follow_goal,
                seat,
                (held, ticks - held),
                ride.is_some(),
            )
        }
        _ if chase.seat_rise > 0.0 => {
            seat_hold = SEAT_HOLD_TICKS;
            (player_anchor + seat, player_pos + seat)
        }
        _ => (player_anchor, player_anchor),
    };
    let focus = Vec2::new(followed_focus.x, followed_focus.z);
    let pivot_y = followed_focus.y;

    // Yaw something else wrote since last frame (arrows, mouse): the eye
    // branch below treats it as a manual turn, and it takes the camera back
    // from a Q/E turn it still owes.
    let manual_yaw = leash_state
        .yaw
        .map(|ly| continuous_yaw(ly, chase.yaw) - ly)
        .unwrap_or(0.0);

    let lock_target = lock_on
        .held_target()
        .and_then(|id| target_q.iter().find(|(we, ..)| we.id == id))
        .filter(|_| in_zone || !chase.snap_to_anchor);
    let locked_view = match lock_target {
        Some((target_we, target_t, target_baked, target_children, own_point)) => {
            let target_feet = target_t.translation;
            let target_rise = match leash_state.target_rise {
                Some((id, rise)) if id == target_we.id => Some(rise),
                _ => lock_rise(
                    target_children,
                    render_q,
                    own_point.and_then(|(point, root)| point.on(root)),
                    target_feet,
                )
                .map(|rise| rise * own_lock_share(&scene_state.snapshot)),
            };
            let player_rise = point_rise(self_children, render_q, PLAYER_POINT_SLOT, player_pos)
                .unwrap_or(anchor_y.y);
            let world = LockedWorld {
                player: player_pos,
                target: target_feet,
                player_point: player_pos + Vec3::Y * player_rise,
                target_point: target_feet
                    + Vec3::Y * target_rise.unwrap_or_else(|| third_person_anchor_y(target_baked)),
                focal_length: lock_focal(view_fov.focal_length, settings.fov_deg),
            };
            // A lock begins from the camera as it stands: the eye where it rendered, the look point where
            // it looked. A new target carries on from wherever the last one left the camera.
            // A placement in the zone moves the locked camera to its seat, with no turn or tilt owed.
            let held = match leash_state.locked {
                _ if in_zone => LockedCamera {
                    eye: placed_look + boom_dir(chase.yaw, chase.pitch) * chase.orbit_radius(),
                    look: placed_look,
                },
                Some(lock) => lock.view,
                None => LockedCamera {
                    eye: cam_t.translation,
                    look: leash_state
                        .look
                        .unwrap_or(Vec3::new(focus.x, pivot_y, focus.y)),
                },
            };
            // The player's own turns and tilts still move the eye (`FFXiMain.dll retail-2026-09` RVA
            // 0x1F01F..0x1F14A): a turn swings it round the look point at the orbit rate normalised by
            // its distance, which the free-run byte the lock cleared switches on, and a tilt lifts it by
            // the rise the input system priced into its pitch step.
            let last_pitch = leash_state.pitch.unwrap_or(chase.pitch);
            let orbit = manual_yaw
                * camera_orbit_yaw_rate_rad_per_sec(1.0, false, Some(held.distance()))
                / camera_orbit_yaw_rate_rad_per_sec(1.0, true, None);
            let tilt_rate = camera_height_pitch_rate_rad_per_sec(
                1.0,
                last_pitch,
                Some(ChaseCamera::orbit_radius_at(chase.distance, last_pitch)),
            );
            let rise = if tilt_rate == 0.0 {
                0.0
            } else {
                (chase.pitch - last_pitch) / tilt_rate * CAMERA_EYE_RISE_YALMS_PER_SEC
            };
            let turned = if in_zone {
                held
            } else {
                held.orbit(orbit).lift(rise)
            };
            let mut carry = leash_state.locked.map_or(0.0, |lock| lock.carry);
            let (mut view, mut drawn) = turned.advance(&world, dt, &mut carry);
            // Retail's wall test runs from just above the player's feet to the eye and keeps the eye
            // short of a hit (`FFXiMain.dll retail-2026-09` RVA 0x20651..0x20765).
            if let Some(terrain) = terrain {
                let origin = player_pos + Vec3::Y * WALL_RAY_RISE;
                for camera in [&mut view, &mut drawn] {
                    let to_eye = camera.eye - origin;
                    let reach = to_eye.length();
                    if reach > f32::EPSILON {
                        if let Some(hit) = terrain.ray_cast(origin, to_eye / reach, reach) {
                            camera.eye = short_of_wall(origin, camera.eye, hit);
                        }
                    }
                }
            }
            // The chase yaw follows the view, so whatever reads it sees where the camera faces and the rig
            // underneath stays on the locked bearing.
            let ground = Vec2::new(drawn.eye.x, drawn.eye.z) - pivot_xz;
            if ground.length_squared() > f32::EPSILON {
                chase.yaw = continuous_yaw(chase.yaw, ground.x.atan2(ground.y));
            }
            Some((
                Lock {
                    target: target_we.id,
                    view,
                    drawn,
                    carry,
                },
                target_rise,
            ))
        }
        None => None,
    };
    let locked = locked_view.is_some();

    // Q/E's turn: the rig swings round the player toward the yaw the keys gave it, at the catch rate
    // ([`catch_step`]), so it trails the player's turn a little and settles once they come up.
    if locked || chase.snap_to_anchor || manual_yaw != 0.0 {
        chase.turn_owed = 0.0;
    }
    let qe_catch = match catch_step(chase.turn_owed, dt) {
        step if (chase.turn_owed - step).abs() < TURN_OWED_SETTLED_RAD => chase.turn_owed,
        step => step,
    };
    chase.turn_owed -= qe_catch;
    chase.yaw += qe_catch;

    // The unit ground direction behind the body's facing (+x of its rotation).
    let behind = {
        let forward = self_t.rotation * Vec3::X;
        Vec2::new(-forward.x, -forward.z).normalize_or_zero()
    };
    let chase_cam = view
        .as_ref()
        .is_some_and(|view| **view == CameraView::ChaseCam);

    // Lock release: the reference's one camera keeps the locked eye, so the free eye starts there with
    // its height hold measured from it. Its yaw is the locked bearing, which the rig already holds.
    if let (true, false, Some(last)) = (leash_state.was_locked, locked, leash_state.locked) {
        if !chase.snap_to_anchor {
            let pivot = Vec3::new(focus.x, pivot_y, focus.y);
            leash_state.eye = Some(last.drawn.eye);
            leash_state.eye_height = Some(EyeHeight {
                gap: (last.drawn.eye.y - pivot.y).abs(),
                holdoff: 0.0,
            });
        }
    }

    // A turn of the yaw swings the whole rig — eye and focus together — so nothing jumps: arrows,
    // mouse drag or Q/E's catch wrote chase.yaw since last frame. Swapping that swing
    // for an orbit against the request is what made a spring-on build reverse manual and mouse yaw;
    // `manual_orbit_preserves_direction_with_each_spring_setting` fails when it creeps back.
    // The separately gated actor-facing reference channel, produced from the body facing at
    // FFXiMain.dll retail-2026-09 RVA 0xA692A..0xA6998, is left unimplemented here. Unverified
    // lead (untracked note 2026-10-07-camera-orbit-channels.md): its application to direct camera
    // actions is not established.
    let previous_focus = leash_state.focus;
    let (focus, mut eye_prev) = match (leash_state.eye, leash_state.yaw) {
        (Some(e), _) if !chase.snap_to_anchor && locked => {
            let ground = focus + yaw_dir(chase.yaw) * (Vec2::new(e.x, e.z) - focus).length();
            (focus, Some(Vec3::new(ground.x, e.y, ground.y)))
        }
        (Some(e), Some(last_yaw)) if !chase.snap_to_anchor => {
            if last_yaw == chase.yaw {
                (focus, Some(e))
            } else {
                let d = continuous_yaw(last_yaw, chase.yaw) - last_yaw;
                let ground = rotate_about(Vec2::new(e.x, e.z), pivot_xz, d);
                (
                    rotate_about(focus, pivot_xz, d),
                    Some(Vec3::new(ground.x, e.y, ground.y)),
                )
            }
        }
        _ => (focus, None),
    };
    let mut pivot = Vec3::new(focus.x, pivot_y, focus.y);
    let zoomed = std::mem::take(&mut chase.seat_pose)
        || leash_state
            .distance
            .is_some_and(|last| (last - chase.distance).abs() > 1e-5);
    let held_axis = frame.map_or(0.0, |_| chase.tilt_axis);
    let tilt_rise = tilt_rise(
        leash_state.pitch.map(|last| (last, chase.pitch)),
        chase.distance,
        held_axis,
        leash_state.tilt_held,
        dt,
    );
    let tilted = tilt_rise.is_some();
    // A seat on a sent point over the floor, or one still waiting to learn its floor, runs its
    // look point in reference frames until the player or the camera input moves on.
    let settles = chase.snap_to_anchor
        && !in_zone
        && !locked
        && chase.seat_rise >= 0.0
        && (awaiting || chase.seat_rise > 0.0);
    let kept = !(in_zone || locked || tilted || zoomed || ride.is_some())
        && manual_yaw == 0.0
        && qe_catch == 0.0
        && chase.seat_rise > 0.0;
    let seat_settle = match leash_state.seat_settle {
        _ if settles => Some(SeatSettle {
            ground: pivot_xz,
            ..Default::default()
        }),
        Some(mut settle) if kept => {
            // The body can slide off a wall as it lands.
            if settle.frames == 0 {
                settle.ground = pivot_xz;
            }
            settle.advance(dt);
            (settle.ground.distance(pivot_xz) <= PLACEMENT_LEFT_YALMS).then_some(settle)
        }
        _ => None,
    }
    .map(|mut settle| {
        let (lead, look, peak) =
            seat_look(anchor_rise - step.offset, chase.seat_rise, settle.frames);
        let seed_y = player_pos.y + chase.seat_rise;
        lead_focus.y = seed_y + lead;
        pivot.y = seed_y + look;
        // The seat itself has no eye yet. Later, the eye moves by the change of the highest look
        // point alone. That takes back the whole anchor change that `reseat` already gave it.
        if let Some(eye) = eye_prev.as_mut().filter(|_| !settles) {
            eye.y += peak - settle.peak - reseat;
            if let Some(height) = &mut leash_state.eye_height {
                height.gap = (eye.y - pivot.y).abs();
            }
        }
        settle.peak = peak;
        settle
    });
    let mut eye_holdoff = 0.0;
    let mut freeze = leash_state.freeze;
    let mut band_carry = leash_state.band_carry;
    let mut swing_gate = leash_state.swing_gate;
    // Camera input ends a recovery, as the reference's input countdown does.
    let mut trail = leash_state.trail;
    // A seat starts from no history: the reference clears its look points on a placement.
    let seating = !locked && (eye_prev.is_none() || previous_focus.is_none());
    if seating {
        trail = EyeTrail::default();
        swing_gate = SwingGate::default();
    } else if manual_yaw != 0.0 || tilted {
        swing_gate = SwingGate::closed(lead_focus);
    }
    let placement = if in_zone {
        None
    } else if seating {
        Some(Placement {
            base: player_pos + seat,
            offset: boom_dir(chase.yaw, chase.pitch) * chase.orbit_radius(),
        })
    } else {
        leash_state.placement.filter(|placement| {
            !locked
                && !tilted
                && !zoomed
                && manual_yaw == 0.0
                && qe_catch == 0.0
                && Vec2::new(placement.base.x, placement.base.z).distance(pivot_xz)
                    <= PLACEMENT_LEFT_YALMS
        })
    };
    let held_off = leash_state.eye_height.is_some_and(|h| h.holdoff > 0.0);
    if trail.recovering && (tilted || zoomed || manual_yaw != 0.0 || held_off) {
        trail.clear();
    }
    // Where the free eye starts this frame, for the settle at the end of it. A deck's carry is part
    // of the frame's move, so a ceiling over a rising deck stops the eye.
    let start = match (eye_prev, previous_focus) {
        (Some(e), Some(_)) if !zoomed && !locked => Some(e - Vec3::Y * carried),
        _ => None,
    };
    let eye = match (eye_prev, previous_focus) {
        (Some(e), Some(previous)) if !zoomed => {
            if locked {
                // The focus rides the player here, so its rise already holds the deck's.
                e + Vec3::Y * (pivot.y - previous.y - carried)
            } else if let Some(rise) = tilt_rise {
                // A tilt lifts the eye by its rise and leaves the standoff alone. Held past the 6.0
                // band the eye climbs on against the band's pull and eases back on release, as the
                // reference's does. Lowered to the ground, the eye meets it through the terrain
                // test. Without zone collision the eye floor bounds the fall.
                let tilt = Tilt {
                    pivot,
                    rise,
                    fallback: boom_dir(chase.yaw, chase.pitch),
                    height: leash_state.eye_height,
                    outer_pull,
                };
                let (eye, holdoff) =
                    tilt_free_eye(e, tilt, &mut freeze, &mut trail, terrain.as_ref());
                eye_holdoff = holdoff;
                if terrain.is_some() {
                    eye
                } else {
                    let mut ground = Vec2::new(eye.x - pivot.x, eye.z - pivot.z);
                    if eye.y - pivot.y < -EYE_FLOOR_BELOW_PIVOT && chase.pitch < 0.0 {
                        // Tilted on past the floor, the eye closes in at the floor's height.
                        ground =
                            ground.clamp_length_max(EYE_FLOOR_BELOW_PIVOT / (-chase.pitch).tan());
                    }
                    let height = (eye.y - pivot.y).max(-EYE_FLOOR_BELOW_PIVOT);
                    pivot + Vec3::new(ground.x, height, ground.y)
                }
            } else if let (true, Some(terrain)) = (trail.recovering, terrain) {
                // Recovery replaces the band for the frame. The terrain test waits until it ends.
                keep_clearance(
                    start.unwrap_or(e),
                    trail.recover(e, pivot, dt),
                    pivot,
                    &terrain,
                )
            } else {
                let (eye, height) = follow_free_eye_band(
                    e,
                    pivot,
                    band_seconds(dt, &mut band_carry),
                    boom_dir(chase.yaw, chase.pitch),
                    leash_state.eye_height,
                    FreeBand {
                        tilted: false,
                        outer_pull,
                    },
                    EyeTicks {
                        freeze: &mut freeze,
                        swing: chase_cam.then_some(ChaseSwing {
                            behind,
                            lead: lead_focus,
                            gate: &mut swing_gate,
                        }),
                    },
                );
                eye_holdoff = height.holdoff;
                match terrain {
                    Some(terrain) => meet_terrain(
                        start.unwrap_or(e),
                        eye,
                        pivot,
                        eye_holdoff,
                        freeze > 0.0,
                        &mut trail,
                        &terrain,
                    ),
                    None => eye,
                }
            }
        }
        _ if in_zone => {
            // The eye rides the look point's rise, but not its drop or its slide toward the body.
            // Until the holdoff of the spot before runs out, it does not ride the rise either.
            let seated = placed_look + boom_dir(chase.yaw, chase.pitch) * chase.orbit_radius();
            let (held, left) = holdoff_over_placement(leash_state.eye_height, dt);
            eye_holdoff = left;
            let rise = if held {
                (pivot.y - placed_look.y).max(0.0)
            } else {
                0.0
            };
            let risen = seated + Vec3::Y * rise;
            match terrain.filter(|_| !locked) {
                Some(terrain) => {
                    meet_terrain(seated, risen, pivot, left, false, &mut trail, &terrain)
                }
                None => risen,
            }
        }
        (Some(_), Some(_)) => posed_eye(
            pivot,
            boom_dir(chase.yaw, chase.pitch) * chase.orbit_radius(),
            terrain.as_ref().filter(|_| !locked),
        ),
        _ => pivot + boom_dir(chase.yaw, chase.pitch) * chase.orbit_radius(),
    };
    // A free frame that ran the terrain test ends on its last steps, and the eye they leave is the
    // view: no pull-in or minimum distance follows.
    // A body not yet placed has no placement pose to test.
    let settled = terrain.filter(|_| !locked && freeze <= 0.0 && !awaiting);
    // The placement pose meets the terrain on the first frame that has zone collision, which after
    // `!pos` comes well after the seat. Its result replaces this frame's eye.
    let placed = match (placement, settled) {
        (Some(placement), Some(terrain)) => settle_placement(
            placement,
            pivot,
            pivot.y - player_pos.y,
            &PLACEMENT_RISE_TICKS,
            outer_pull,
            &mut trail,
            &terrain,
        ),
        _ => None,
    };
    if placement.is_some() && settled.is_some() {
        // A later seat, such as an event's, has nothing to do with a seed under the floor.
        chase.seat_rise = chase.seat_rise.max(0.0);
    }
    // A placement pose that the terrain moved is the view. A settle ends once its look point rests
    // on the anchor the body really has.
    let seat_settle = seat_settle.filter(|settle| {
        placed.is_none() && !(baked.is_some() && settle.frames >= SEAT_SETTLE_FRAMES)
    });
    let eye = match (placed, settled) {
        (Some((placed, holdoff)), _) => {
            eye_holdoff = holdoff;
            placed
        }
        (None, Some(terrain)) => finish_free_eye(start, eye, pivot, &terrain),
        (None, None) => eye,
    };
    let to_eye = eye - pivot;
    // An eye on the look point has no direction. The rig keeps the one it has.
    if !locked && to_eye != Vec3::ZERO {
        let ground = Vec2::new(to_eye.x, to_eye.z);
        chase.yaw = continuous_yaw(chase.yaw, ground.x.atan2(ground.y));
        chase.pitch = to_eye.y.atan2(ground.length());
    }

    let dir = to_eye
        .try_normalize()
        .unwrap_or_else(|| boom_dir(chase.yaw, chase.pitch));
    let wanted = if settled.is_some() {
        to_eye.length()
    } else {
        to_eye.length().max(CAMERA_MIN_DISTANCE)
    };

    let mut hit_t = wanted;
    // A frozen eye skips the pull-in as well as the terrain test.
    if let Some(terrain) = terrain.filter(|_| freeze <= 0.0 && settled.is_none()) {
        if let Some(t) = terrain.ray_cast(pivot, dir, wanted) {
            hit_t = t.min(hit_t);
        }
    }

    let target = clamped_camera_distance(hit_t, wanted);

    let mut effective = if !preferences.spring || chase.snap_to_anchor {
        target
    } else {
        match *smoothed_effective {
            Some(prev) if target < prev => target * INWARD_LERP + prev * (1.0 - INWARD_LERP),
            Some(prev) => prev + (target - prev) * OUTWARD_LERP,
            None => target,
        }
    };
    // Without zone collision, shorten the boom so the eye never drops a full
    // EYE_FLOOR_BELOW_PIVOT under the pivot. With it, the terrain test keeps the eye off the ground.
    if dir.y < 0.0 && terrain.is_none() {
        effective = effective.min((EYE_FLOOR_BELOW_PIVOT / -dir.y).max(CAMERA_MIN_DISTANCE));
    }
    // The free eye already moves at the reference's rate; the cache only eases a real wall
    // pull-in and its recovery.
    *smoothed_effective = (hit_t < wanted || effective < wanted - 1e-4).then_some(effective);
    let rig_eye = pivot + dir * effective;

    let handoff = match (leash_state.was_locked, leash_state.locked) {
        _ if locked || chase.snap_to_anchor => None,
        (true, Some(last)) => Handoff {
            eye: last.drawn.eye - rig_eye,
            look: last.drawn.look - pivot,
        }
        .eased(dt),
        _ => leash_state.handoff.and_then(|h| h.eased(dt)),
    };
    let (view_eye, view_look) = match (locked_view, handoff) {
        (Some((lock, _)), _) => (lock.drawn.eye, lock.drawn.look),
        (None, Some(h)) => (rig_eye + h.eye, pivot + h.look),
        (None, None) => (rig_eye, pivot),
    };
    // While a route is pending the reference draws the route frame itself, with its roll. The free
    // step above runs underneath and is drawn from the first frame without a route.
    let seated =
        ffxi_proto::decode::animation::chair_index(scene_state.snapshot.self_server_status)
            .is_some();
    let drop_to = if seated {
        anchor_rise * SEATED_LOOK_DROP
    } else {
        0.0
    };
    let keep = SEATED_LOOK_KEEP.powf(dt * kuluu_render::frame_clock::ROUTINE_FPS);
    let seat_drop = drop_to + (leash_state.seat_drop - drop_to) * keep;
    let (drawn_eye, drawn_look, up) = match route_frame {
        Some(frame) => (frame.eye, frame.target, frame.up()),
        None => (view_eye, view_look - Vec3::Y * seat_drop, Vec3::Y),
    };
    cam_t.translation = drawn_eye;
    cam_t.look_at(drawn_look, up);
    // A render-frame solve draws its pose at once, so there is nothing to blend from.
    let older = frame.and(previous_pose).unwrap_or(*cam_t);
    rig.drawn = Some([older, *cam_t]);
    tracing::trace!(
        target: "chase_cam",
        elapsed = time.elapsed_secs_f64(),
        x = player_pos.x,
        z = player_pos.z,
        behind = behind.x.atan2(behind.y),
        yaw = chase.yaw,
        rel = continuous_yaw(0.0, chase.yaw - behind.x.atan2(behind.y)),
        hd = Vec2::new(view_eye.x - player_pos.x, view_eye.z - player_pos.z).length(),
        swing = chase_cam && swing_gate.ticks <= 0.0,
        snap = chase.snap_to_anchor,
        terrain = terrain.is_some(),
        look = ?drawn_look,
        eye = ?drawn_eye,
        "Chase camera frame"
    );

    *leash_state = LeashState {
        lead_focus: Some(lead_focus),
        focus: Some(pivot),
        eye: Some(eye),
        eye_height: Some(EyeHeight {
            gap: (eye.y - pivot.y).abs(),
            holdoff: eye_holdoff,
        }),
        anchor_rise: Some(anchor_rise),
        on_camera_point,
        distance: Some(chase.distance),
        yaw: Some(chase.yaw),
        pitch: Some(chase.pitch),
        tilt_held: held_axis != 0.0,
        look: Some(view_look),
        was_locked: locked,
        locked: locked_view.map(|(lock, _)| lock),
        target_rise: locked_view.and_then(|(lock, rise)| rise.map(|rise| (lock.target, rise))),
        handoff,
        trail,
        first_person: false,
        freeze,
        band_carry,
        swing_gate,
        seat_hold,
        seat_settle,
        feet: Some(player_pos),
        seat_drop,
        placement: placement.filter(|_| settled.is_none()),
        event_return,
    };
    chase.snap_to_anchor = false;
}

/// Re-seat the free camera on an unlocked route frame: the eye at the route eye, the focus and look
/// point at the route target, and the lead focus on the player anchor. The chase yaw and pitch are
/// recorded from that pair, so the next step does not read the seed as a turn, a tilt or a zoom.
/// The trail is camera state the override does not touch. The band's tick carry restarts, and the
/// Chase Cam gate is open, as after a placement.
fn seed_route_frame(
    state: &mut LeashState,
    chase: &mut ChaseCamera,
    frame: CameraFrame,
    anchor: Vec3,
    anchor_rise: f32,
) {
    let to_eye = frame.eye - frame.target;
    let ground = Vec2::new(to_eye.x, to_eye.z);
    if ground.length_squared() > f32::EPSILON {
        chase.yaw = continuous_yaw(chase.yaw, ground.x.atan2(ground.y));
    }
    chase.pitch = to_eye.y.atan2(ground.length());
    chase.turn_owed = 0.0;
    *state = LeashState {
        lead_focus: Some(anchor),
        focus: Some(frame.target),
        eye: Some(frame.eye),
        eye_height: Some(EyeHeight {
            gap: (frame.eye.y - frame.target.y).abs(),
            holdoff: 0.0,
        }),
        anchor_rise: Some(anchor_rise),
        distance: Some(chase.distance),
        yaw: Some(chase.yaw),
        pitch: Some(chase.pitch),
        look: Some(frame.target),
        trail: state.trail,
        seat_drop: state.seat_drop,
        feet: state.feet,
        ..Default::default()
    };
}

/// The reference's terrain test on the free eye, after its band and height steps. An eye that the
/// ray from `look` finds behind geometry moves to the first hit plus [`EYE_HIT_STANDOFF`] toward
/// `look`. While the camera is idle (`holdoff` spent) and `trail` is long enough
/// ([`EyeTrail::is_long`]), the eye instead stays put and starts recovering along the trail
/// ([`EyeTrail::recover`]). A clear line adds `look` to the trail. Held tilt past the floor
/// therefore closes the eye in along the ground. A `frozen` eye skips the ray and adds `look` to
/// the trail. [`keep_clearance`] runs last.
fn meet_terrain(
    start: Vec3,
    mut eye: Vec3,
    look: Vec3,
    holdoff: f32,
    frozen: bool,
    trail: &mut EyeTrail,
    world: &impl CameraGeometry,
) -> Vec3 {
    let to_eye = eye - look;
    let reach = to_eye.length();
    tracing::trace!(
        target: "chase_cam",
        ?look,
        ?eye,
        hit = ?world.ray_cast(look, to_eye.normalize_or_zero(), reach),
        holdoff,
        frozen,
        "Chase camera terrain test"
    );
    if frozen {
        trail.push(look);
    } else if reach > 0.0 {
        match world.ray_cast(look, to_eye / reach, reach) {
            None => trail.push(look),
            Some(_) if holdoff <= 0.0 && trail.is_long() => trail.recovering = true,
            Some(t) => eye = look + to_eye / reach * (t - EYE_HIT_STANDOFF),
        }
    }
    keep_clearance(start, eye, look, world)
}

/// The frames of the look point's rise from a placement at `base` up to `look`, each as its seconds
/// and look point. They run [`follow_focus`]'s two stages. The lead starts `rise` over `base`, as
/// high as `look` stands over the feet, and the look point [`PLACEMENT_LOOK_RISE`] over it. The lead
/// moves alone for the first count in `ticks`, then both move for each count after it. A last
/// reference frame at `look` closes the gap that is left.
fn placement_rise(
    base: Vec3,
    look: Vec3,
    rise: f32,
    ticks: &PlacementTicks,
) -> impl Iterator<Item = (f32, Vec3)> + '_ {
    let seconds = |ticks: f32| ticks / super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let low_look = base + Vec3::Y * PLACEMENT_LOOK_RISE;
    let [lead_ticks, ticks @ ..] = ticks;
    let (lead, _) = follow_focus(base + Vec3::Y * rise, low_look, look, seconds(*lead_ticks));
    ticks
        .iter()
        .scan((lead, low_look), move |stages, &ticks| {
            *stages = follow_focus(stages.0, stages.1, look, seconds(ticks));
            Some((seconds(ticks), stages.1))
        })
        .chain(std::iter::once((seconds(REFERENCE_FRAME_TICKS), look)))
}

/// The free eye, and its height holdoff, that a placement pose ends on once its look point has risen
/// to `look`, which stands `rise` over the feet, on frames of `ticks` ([`placement_rise`]). `None`
/// where no geometry moved it on the way, which leaves this frame's own eye.
///
/// Reference observation
/// (docs/camera-placement-rise-replay-implement-084c-w104-20261224.json): the reference has the zone
/// collision from its first frame. It tests the placement pose from the low look point, and the eye
/// then runs its normal frames while the look point rises. So the eye rides the rise and stays under
/// an overhang, where an eye that rose without collision is above its edge and gets pulled in.
/// Kuluu's collision can arrive after the rise, so those frames all run here in one solve.
///
/// The first frame ends on [`finish_free_eye`] as every other does. Inside a closed door box its first
/// hit carries the eye past the look point, and the last test then meets the box's other face and
/// brings the eye back (docs/charts/camera-ceiling-collision.md, "A placement inside a closed door").
/// An eye still past the look point after that leaves the camera in front of the player, as the
/// reference's does. That eye runs its frames as they are drawn, and so does one whose look point
/// stays where it is. A seed above the floor runs its frames here too, while its look point sinks.
///
/// A low look point under the floor, with the eye over it, meets the floor from below on the first
/// test, which folds the eye beside it. The reference does that and lets the eye come out again
/// (docs/camera-berth-under-floor-placement-implement-d433-w196-20261227.json). So does a seed so far
/// under the floor that the eye is under it too. There the floor cuts the ray only after the look
/// point rises through it. From about 6 yalms under, the count of [`PLACEMENT_RISE_TICKS`] leaves
/// that eye folded onto the look point, where the reference's recorded counts at such a seed, 6 to
/// 11, bring it out again. Only a folded eye starts again from the feet.
fn settle_placement(
    placement: Placement,
    look: Vec3,
    rise: f32,
    ticks: &PlacementTicks,
    outer_pull: bool,
    trail: &mut EyeTrail,
    world: &impl CameraGeometry,
) -> Option<(Vec3, f32)> {
    let feet = look.y - rise;
    let settled = settle_from_seat(placement, look, rise, ticks, outer_pull, trail, world);
    let eye_under_floor = placement.base.y + PLACEMENT_LOOK_RISE + placement.offset.y < feet;
    let folded = settled.is_some_and(|(eye, _)| {
        Vec2::new(eye.x - look.x, eye.z - look.z).length() < EYE_HIT_STANDOFF
    });
    if !(eye_under_floor && folded) {
        return settled;
    }
    let on_feet = Placement {
        base: placement.base.with_y(feet),
        ..placement
    };
    settle_from_seat(on_feet, look, rise, ticks, outer_pull, trail, world)
}

/// The frames of [`settle_placement`] from the seat over `placement`.
fn settle_from_seat(
    placement: Placement,
    look: Vec3,
    rise: f32,
    ticks: &PlacementTicks,
    outer_pull: bool,
    trail: &mut EyeTrail,
    world: &impl CameraGeometry,
) -> Option<(Vec3, f32)> {
    *trail = EyeTrail::default();
    let base = placement.base;
    let low_look = base + Vec3::Y * PLACEMENT_LOOK_RISE;
    let seat = low_look + placement.offset;
    let met = meet_terrain(seat, seat, low_look, 0.0, false, trail, world);
    let mut eye = finish_free_eye(Some(seat), met, low_look, world);
    let carried_past = (eye - low_look).dot(placement.offset) < 0.0;
    let mut touched = eye != seat;
    if carried_past || (look.y - low_look.y).abs() < STILL_LOOK_YALMS {
        return touched.then_some((eye, 0.0));
    }
    let band = FreeBand {
        tilted: false,
        outer_pull,
    };
    let mut height = EyeHeight {
        gap: (eye.y - low_look.y).abs(),
        holdoff: 0.0,
    };
    for (seconds, rising) in placement_rise(base, look, rise, ticks) {
        let start = eye;
        let (met, holdoff) = if trail.recovering {
            touched = true;
            let eased = trail.recover(start, rising, seconds);
            (keep_clearance(start, eased, rising, world), 0.0)
        } else {
            let (moved, held) = follow_free_eye_band(
                start,
                rising,
                seconds,
                placement.offset,
                Some(height),
                band,
                EyeTicks::unswung(&mut 0.0),
            );
            let met = meet_terrain(start, moved, rising, held.holdoff, false, trail, world);
            touched |= met != moved || trail.recovering;
            (met, held.holdoff)
        };
        eye = finish_free_eye(Some(start), met, rising, world);
        height = EyeHeight {
            gap: (eye.y - rising.y).abs(),
            holdoff,
        };
    }
    touched.then_some((eye, height.holdoff))
}

/// The eye's rise this solve owes a tilt, yalms, or `None` when no tilt moved it. `pitch` is last
/// solve's chase pitch and this one's.
///
/// A terrain frame inside a held tilt (`held_axis`) rises for its own `seconds`, as the reference
/// reads its input once a frame: the input frames fall unevenly on the terrain frames, and a frame
/// with none would run the untilted band, which pushes a pulled-in eye out (kuluu-next-0cy.44).
/// Otherwise the rise is the one priced into the pitch change. The first frame after a hold drops
/// that change, whose time the held frames already covered.
///
/// A pitch change from an eye near the vertical prices to a rise with no useful bound, since the
/// rate there is almost zero. The rise stops at [`TILT_MAX_RISE`] and keeps the change's sign.
fn tilt_rise(
    pitch: Option<(f32, f32)>,
    distance: f32,
    held_axis: f32,
    was_held: bool,
    seconds: f32,
) -> Option<f32> {
    if held_axis != 0.0 {
        return Some(held_axis * CAMERA_EYE_RISE_YALMS_PER_SEC * seconds);
    }
    let (last, now) = pitch.filter(|(last, now)| !was_held && (last - now).abs() > 1e-5)?;
    let rate = camera_height_pitch_rate_rad_per_sec(
        1.0,
        last,
        Some(ChaseCamera::orbit_radius_at(distance, last)),
    );
    // At a right angle the f32 cosine is negative, which would turn the rise against the change.
    let rise = (now - last) / rate.abs() * CAMERA_EYE_RISE_YALMS_PER_SEC;
    Some(rise.clamp(-TILT_MAX_RISE, TILT_MAX_RISE))
}

/// One tilted frame of the free eye.
#[derive(Clone, Copy)]
struct Tilt {
    pivot: Vec3,
    /// The eye's rise the tilt input asks for, yalms.
    rise: f32,
    fallback: Vec3,
    height: Option<EyeHeight>,
    outer_pull: bool,
}

/// Runs a tilt for the time its rise takes at the held key's rate, in steps of at most one
/// reference frame: each step rises, then runs the band and the terrain test. Returns the eye and
/// the height holdoff.
///
/// The reference reads its input once a frame, so its rise and its band always cover the same time.
/// Kuluu's pitch input can pile several ticks onto one camera step, or split a frame across two. An
/// eye pulled close to the look point then climbs steep enough for the ray to hit within
/// [`EYE_HIT_STANDOFF`], which carries it past the player (kuluu-next-0cy.37).
fn tilt_free_eye(
    mut eye: Vec3,
    tilt: Tilt,
    freeze: &mut f32,
    trail: &mut EyeTrail,
    world: Option<&impl CameraGeometry>,
) -> (Vec3, f32) {
    let frame = REFERENCE_FRAME_TICKS / super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let seconds = tilt.rise.abs() / CAMERA_EYE_RISE_YALMS_PER_SEC;
    let steps = (seconds / frame - TILT_STEP_SLACK)
        .ceil()
        .clamp(1.0, TILT_MAX_STEPS);
    let mut height = tilt.height;
    tracing::trace!(
        target: "chase_cam",
        rise = tilt.rise,
        steps,
        "Chase camera tilt"
    );
    for _ in 0..steps as usize {
        let (lifted, held) = follow_free_eye_band(
            eye + Vec3::Y * (tilt.rise / steps),
            tilt.pivot,
            seconds / steps,
            tilt.fallback,
            height,
            FreeBand {
                tilted: true,
                outer_pull: tilt.outer_pull,
            },
            EyeTicks::unswung(freeze),
        );
        height = Some(held);
        eye = match world {
            Some(world) => meet_terrain(
                eye,
                lifted,
                tilt.pivot,
                held.holdoff,
                *freeze > 0.0,
                trail,
                world,
            ),
            None => lifted,
        };
    }
    (eye, height.map_or(0.0, |height| height.holdoff))
}

/// The eye of a harness pose request, `offset` from `look`, or in front of the first surface on the
/// way. Player input never asks for a pose, so this has no reference counterpart. The eye stops
/// [`EYE_HIT_STANDOFF`] before the surface but at least half the way to it, so a surface near `look`
/// cannot carry it past and turn the requested yaw round. With `look` on a surface the eye starts on
/// `look`, and the next frame's push leaves along the requested yaw.
fn posed_eye(look: Vec3, offset: Vec3, world: Option<&impl CameraGeometry>) -> Vec3 {
    const NEAR_SURFACE_SHARE: f32 = 0.5;
    let reach = offset.length();
    let dir = offset.normalize_or_zero();
    match world.and_then(|world| world.ray_cast(look, dir, reach)) {
        Some(t) => look + dir * (t - EYE_HIT_STANDOFF).max(t * NEAR_SURFACE_SHARE),
        None => look + offset,
    }
}

/// The end of every unfrozen free frame, recovery included: [`hold_in_front`], then an eye that
/// ended nearer than [`EYE_STILL`] to `start` goes back to `start`. `start` is `None` on a frame
/// that seats the eye afresh.
fn finish_free_eye(
    start: Option<Vec3>,
    eye: Vec3,
    look: Vec3,
    world: &impl CameraGeometry,
) -> Vec3 {
    let eye = hold_in_front(eye, look, world);
    match start {
        Some(start) if eye.distance(start) < EYE_STILL => start,
        _ => eye,
    }
}

/// The reference's last terrain test on the free eye. An eye that the ray from `look` finds behind
/// geometry moves to the first hit plus [`EYE_FINAL_STANDOFF`] toward `look`. A hit nearer than
/// that carries the eye past `look`, as the reference's does.
fn hold_in_front(eye: Vec3, look: Vec3, world: &impl CameraGeometry) -> Vec3 {
    let to_eye = eye - look;
    let reach = to_eye.length();
    if reach <= 0.0 {
        return eye;
    }
    tracing::trace!(
        target: "chase_cam",
        ?look,
        ?eye,
        hit = ?world.ray_cast(look, to_eye / reach, reach),
        "Chase camera final terrain test"
    );
    match world.ray_cast(look, to_eye / reach, reach) {
        Some(t) => look + to_eye / reach * (t - EYE_FINAL_STANDOFF),
        None => eye,
    }
}

/// An eye that moved from `start` keeps [`EYE_CLEARANCE`] off the floor and ceiling straight above
/// and below it, then off geometry at its sides ([`clear_sides`]).
fn keep_clearance(start: Vec3, mut eye: Vec3, look: Vec3, world: &impl CameraGeometry) -> Vec3 {
    if eye.distance(start) > EYE_CLEARANCE_MOVED {
        if let Some(t) = world.ray_cast(eye, Vec3::NEG_Y, EYE_CLEARANCE_REACH) {
            eye.y = eye.y.max(eye.y - t + EYE_CLEARANCE);
        }
        if let Some(t) = world.ray_cast(eye, Vec3::Y, EYE_CLEARANCE_REACH) {
            eye.y = eye.y.min(eye.y + t - EYE_CLEARANCE);
        }
        eye = clear_sides(eye, look, world);
    }
    eye
}

/// The reference's side test. It spans [`EYE_CLEARANCE`] either side of the eye along the camera's
/// right, the horizontal perpendicular to the line toward `look`. A hit going left puts the eye
/// [`EYE_CLEARANCE`] right of it. A hit going right puts the eye that far left of it and wins.
/// When both find the same point, one surface crosses the span and the eye stays.
fn clear_sides(eye: Vec3, look: Vec3, world: &impl CameraGeometry) -> Vec3 {
    let Some(right) = (look - eye).cross(Vec3::Y).try_normalize() else {
        return eye;
    };
    let span = 2.0 * EYE_CLEARANCE;
    let right_end = eye + right * EYE_CLEARANCE;
    let left_end = eye - right * EYE_CLEARANCE;
    let going_left = world
        .ray_cast(right_end, -right, span)
        .map(|t| right_end - right * t);
    let going_right = world
        .ray_cast(left_end, right, span)
        .map(|t| left_end + right * t);
    if let (Some(a), Some(b)) = (going_left, going_right) {
        if a.distance(b) < EYE_SIDE_SAME_HIT {
            return eye;
        }
    }
    let shift = going_right
        .map(|hit| (hit - eye).dot(right) - EYE_CLEARANCE)
        .or(going_left.map(|hit| (hit - eye).dot(right) + EYE_CLEARANCE));
    eye + right * shift.unwrap_or(0.0)
}

/// How far above `feet` the posed skeleton reference `slot` of an entity's render actor sits; None while
/// the entity has no posed render actor or its skeleton has no such reference.
fn point_rise(
    children: Option<&Children>,
    render_q: &Query<(&FfxiRenderActor, &GlobalTransform)>,
    slot: usize,
    feet: Vec3,
) -> Option<f32> {
    children?
        .iter()
        .find_map(|child| render_q.get(child).ok())
        .and_then(|(actor, root)| {
            actor
                .standard_point(slot)
                .map(|point| root.transform_point(point).y - feet.y)
        })
        .filter(|rise| rise.is_finite())
}

/// How far above `feet` a lock on an entity aims, by its own [`LockPoint`] when it has one; None
/// where [`point_rise`] is.
fn lock_rise(
    children: Option<&Children>,
    render_q: &Query<(&FfxiRenderActor, &GlobalTransform)>,
    own: Option<usize>,
    feet: Vec3,
) -> Option<f32> {
    let (actor, _) = children?
        .iter()
        .find_map(|child| render_q.get(child).ok())?;
    let (slot, share) = lock_point(actor.movement_type(), own);
    point_rise(children, render_q, slot, feet).map(|rise| rise * share)
}

/// `point` turned about `center` by `d` radians of chase yaw (bevy xz, the
/// boom direction is `(sin yaw, cos yaw)`, so a point on the boom at yaw `y`
/// lands on the boom at `y + d`).
pub fn rotate_about(point: Vec2, center: Vec2, d: f32) -> Vec2 {
    let v = point - center;
    let (s, c) = d.sin_cos();
    center + Vec2::new(v.x * c + v.y * s, v.y * c - v.x * s)
}

fn clamped_camera_distance(hit_t: f32, wanted: f32) -> f32 {
    if hit_t >= wanted {
        return wanted;
    }
    (hit_t - WALL_PAD).max(CAMERA_MIN_DISTANCE)
}

pub fn draw_camera_collision_debug(
    draw: Res<DrawDistance>,
    mode: Res<CameraMode>,
    chase: Res<ChaseCamera>,
    self_q: Query<(&Transform, Option<&BakedActor>), (With<IsSelf>, Without<OperatorCamera>)>,
    cam_q: Query<&Transform, (With<OperatorCamera>, Without<IsSelf>)>,
    bvh_q: Query<&CollisionBvh>,
    zone_bvh: Res<ZoneCollisionBvh>,
    mut gizmos: Gizmos,
) {
    if draw.zone_geom_mode != ZoneGeomMode::Camera {
        return;
    }

    let source = draw.camera_collision_source;

    let mut draw_aabb = |mn: Vec3, mx: Vec3, color: Color| {
        gizmos.primitive_3d(
            &Cuboid::from_size(mx - mn),
            Isometry3d::from_translation((mn + mx) * 0.5),
            color,
        );
    };

    if source.uses_mzb() {
        if let Some((mn, mx)) = zone_bvh.0.as_ref().and_then(|b| b.root_aabb()) {
            draw_aabb(mn, mx, Color::srgba(0.20, 0.80, 1.0, 0.55));
        }
    }

    if source.uses_mmb() {
        for bvh in bvh_q.iter() {
            if let Some((mn, mx)) = bvh.root_aabb() {
                draw_aabb(mn, mx, Color::srgba(1.0, 0.55, 0.10, 0.55));
            }
        }
    }

    let Ok((self_t, baked)) = self_q.single() else {
        return;
    };
    let anchor = self_t.translation + Vec3::Y * third_person_anchor_y(baked);

    let cross = 0.3;
    let cross_color = Color::srgba(1.0, 1.0, 1.0, 0.90);
    gizmos.line(
        anchor - Vec3::X * cross,
        anchor + Vec3::X * cross,
        cross_color,
    );
    gizmos.line(
        anchor - Vec3::Y * cross,
        anchor + Vec3::Y * cross,
        cross_color,
    );
    gizmos.line(
        anchor - Vec3::Z * cross,
        anchor + Vec3::Z * cross,
        cross_color,
    );

    if !matches!(*mode, CameraMode::Chase) {
        return;
    }

    let cos_p = chase.pitch.cos();
    let sin_p = chase.pitch.sin();
    let dir = Vec3::new(chase.yaw.sin() * cos_p, sin_p, chase.yaw.cos() * cos_p);
    let wanted_end = anchor + dir * chase.orbit_radius();

    let effective_end = cam_q.single().map(|t| t.translation).unwrap_or(wanted_end);

    gizmos.line(anchor, effective_end, Color::srgba(1.0, 0.85, 0.15, 0.85));

    let clip_amount = (wanted_end - effective_end).length();
    if clip_amount > 0.05 {
        gizmos.line(
            effective_end,
            wanted_end,
            Color::srgba(1.0, 0.25, 0.55, 0.85),
        );
    }
}

#[cfg(test)]
mod chase_swing_tests;
#[cfg(test)]
mod event_return_tests;
#[cfg(test)]
mod lift_tests;
#[cfg(test)]
mod route_seed_tests;
#[cfg(test)]
mod tests;
