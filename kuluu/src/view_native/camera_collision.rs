use bevy::prelude::*;

use kuluu_render::camera::{chase_swing_step, CameraView};
use kuluu_render::components::IsSelf;
use kuluu_render::dat_mzb::{CameraCollisionSource, DrawDistance, ZoneGeomMode};
use kuluu_render::scene::BakedActor;
use kuluu_render::snapshot::SceneState;
use kuluu_render::{
    third_person_anchor_y, yaw_for_heading, CameraMode, ChaseCamera, OperatorCamera,
};

use kuluu_render::ffxi_actor_render::FfxiRenderActor;
use kuluu_render::mouse::{
    camera_height_pitch_rate_rad_per_sec, camera_orbit_yaw_rate_rad_per_sec,
    CAMERA_EYE_RISE_YALMS_PER_SEC,
};

use super::collision_bvh::{CollisionBvh, ZoneCollisionBvh};
use super::locked_camera::{
    follow_share, lock_focal, short_of_wall, LockedCamera, LockedWorld, PLAYER_POINT_SLOT,
    TARGET_POINT_SLOT, WALL_RAY_RISE,
};

/// The Q/E catch: the rig turns after an owed turn at this rate
/// (framerate-independent exponential) once the gap is inside
/// super::input::LOCK_CAM_ARRIVAL_GAP_RAD; wider gaps turn at
/// super::input::LOCK_CAM_MAX_TURN_RAD_PER_SEC. A deliberate tuning — no retail
/// number fixes this rate, and retail's own spring-back
/// consumer (engage FFXiMain.dll retail-2026-09 RVA 0xA6998 orbiting by −ref ×
/// 6/max(dist, .01) at applier 0x1EBB0) is read in
/// `.agents/skills/retail-observe/references/2026-10-07-camera-orbit-channels.md`
/// as a channel gated separately from direct camera actions, which this build
/// does not apply to manual orbit input.
const LOCK_TURN_RATE: f32 = 12.0;

/// Squared ground travel in one frame above which the player counts as moving for the Chase Cam
/// swing. A walk covers about 0.17 yalm per 30 FPS frame.
const CHASE_SWING_MOVE_EPSILON_SQ: f32 = 1e-6;

// The reference's free-eye distance band, per 60 Hz tick: past the outer distance the eye moves
// toward the focus by this share per yalm of excess, and far past it by half the excess. Inside the
// inner distance it moves away by this share per yalm of shortfall. Replayed against
// testdata/reference_eye_band.json.
const FREE_INNER_DISTANCE: f32 = 3.0;
const FREE_INNER_PUSH: f32 = 0.125;
const FREE_OUTER_DISTANCE: f32 = 6.0;
const FREE_OUTER_PULL: f32 = 0.012;
const FREE_FAR_DISTANCE: f32 = 100.0;
/// Ticks after an inner push or a tilt before the eye's height gap is held again.
const FREE_HEIGHT_HOLDOFF_TICKS: f32 = 10.0;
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
fn continuous_yaw(yaw: f32, next: f32) -> f32 {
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
    /// The standoff last asked for, so a different value now is a zoom the player made.
    distance: Option<f32>,
    yaw: Option<f32>,
    /// The chase pitch at the end of last frame, so a different value now is a tilt the player made.
    pitch: Option<f32>,
    /// The point the camera looked at last frame: a lock begins from it.
    look: Option<Vec3>,
    /// The previous frame was locked on: the release frame seeds the free eye and starts the handoff.
    was_locked: bool,
    /// Retail's locked camera ([`super::locked_camera`]) and the target it is locked on, while a lock
    /// holds.
    locked: Option<Lock>,
    /// The locked target and the height of its camera point, read once per lock as retail does.
    target_rise: Option<(u32, f32)>,
    /// How far the rendered view still sits from the chase rig's after a lock released.
    handoff: Option<Handoff>,
    /// The look points the free eye last saw clearly, and whether it is walking back along them.
    trail: EyeTrail,
    /// The previous frame was first person: the return frame seeds the free camera from its view.
    first_person: bool,
    /// Ticks left before the free eye moves again after first person ends.
    freeze: f32,
    /// The player's ground position last frame, so a different one now is character movement.
    player: Option<Vec2>,
    /// A Chase Cam swing is running: movement started it and it has not yet reached its dead zone.
    swing: bool,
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

/// The free eye's height gap above the focus at the end of last frame, and the ticks left before
/// it is held again.
#[derive(Clone, Copy, Default)]
struct EyeHeight {
    gap: f32,
    holdoff: f32,
}

/// One frame of the reference's free eye. It keeps its spot while the focus moves inside the
/// distance band. Past 6.0 yalms it is drawn toward the focus in proportion to the excess. Inside
/// 3.0 it is pushed away, in 3D and then horizontally. The eye has no height follow of its own.
/// Above the focus, it is held at least as high over the focus as at the end of last frame. So it
/// rides focus rises, ignores drops, and keeps its height through an outer pull. Below the focus
/// nothing holds it, so the outer pull lifts it toward the focus. An inner push or a tilt
/// (`tilted`) suspends the hold for [`FREE_HEIGHT_HOLDOFF_TICKS`]. While `freeze` ticks remain,
/// the eye holds still and its height hold waits; each tick spends one.
fn follow_free_eye(
    mut eye: Vec3,
    focus: Vec3,
    dt: f32,
    fallback: Vec3,
    height: Option<EyeHeight>,
    tilted: bool,
    freeze: &mut f32,
) -> (Vec3, EyeHeight) {
    let ticks = dt.max(0.0) * super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let mut holdoff = height.map_or(0.0, |h| (h.holdoff - ticks).max(0.0));
    if tilted {
        holdoff = FREE_HEIGHT_HOLDOFF_TICKS;
    }
    // Whole ticks run as the reference runs them; a fractional frame splits into equal sub-steps.
    let steps = ticks.ceil().clamp(0.0, 240.0);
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
        if reach > FREE_FAR_DISTANCE {
            eye += to_focus / reach * (reach - FREE_FAR_DISTANCE) * 0.5 * share;
        } else if reach > FREE_OUTER_DISTANCE {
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

/// A lock in play: the target and the locked camera.
#[derive(Clone, Copy)]
struct Lock {
    target: u32,
    view: LockedCamera,
}

/// The rendered eye and look point minus the chase rig's. Retail runs one camera, so its free camera
/// starts wherever the lock left the eye, and the released rig starts there too. The look point eases
/// from the locked one to the focus at the share per tick retail's look point follows its goal with
/// ([`super::locked_camera::follow_share`]).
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
/// on — retail's "furniture camera collision" — because the interior is sealed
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
pub fn camera_collides_with_mmb(source: CameraCollisionSource, in_mog_house: bool) -> bool {
    source.uses_mmb() || in_mog_house
}

// An eye that hits a wall stops this far short of it, but never closer than
// CAMERA_MIN_DISTANCE to the anchor (tiny interiors like the Mog House would otherwise
// collapse it inside the character model). Both values are unverified against the
// reference; an unobstructed reference eye keeps its full distance.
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

/// A moved free eye stays this far above the floor and below the ceiling at its spot, yalms.
const EYE_CLEARANCE: f32 = 0.17;

/// How far above and below the eye the clearance looks for a floor or ceiling, yalms.
const EYE_CLEARANCE_REACH: f32 = 10.0;

/// The clearance runs only on frames that move the eye further than this, yalms.
const EYE_CLEARANCE_MOVED: f32 = 0.01;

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

/// The released view counts as back on the chase rig once both offsets are this short.
const HANDOFF_SETTLED_YALMS: f32 = 1e-3;

/// A Q/E turn the camera owes lands outright once the catch leaves less than this of it.
const TURN_OWED_SETTLED_RAD: f32 = 1e-3;

/// The single chase-camera authority: a leash with slack at both ends, the
/// camera spring that decides how fast the eye reaches the leash's goal, the
/// locked-on camera, and the wall pull-in against the zone MZB BVH, with one
/// transform write at the end.
///
/// While a running event holds the camera (CutsceneMode::camera_locked) this
/// system writes nothing: the cutscene camera route (kuluu-render's
/// advance_cutscene_camera_task, registered after this one) owns the operator
/// camera, and a chase write would pull the scripted view back behind the
/// player every frame. The leash resets while held, so on release the chase
/// re-seats behind the player from a clean state (retail's DEFCAMERA release
/// re-seats the chase the same way).
///
/// The camera is a world point (the eye) on a leash from a focus point. The
/// focus is what the camera looks at: it eases after the player's anchor
/// through the reference's two follow stages ([`follow_focus`]). The Debug
/// menu Camera_leash row, off by default, adds a dead zone the player moves in
/// without the focus reacting. The eye keeps its spot while the focus moves
/// inside the reference's distance band and is eased back into the band
/// outside it ([`follow_free_eye`]); the chase pitch and yaw then follow the
/// eye. A tilt or a zoom re-seats the eye at the current standoff.
/// `camera_spring` eases only the boom's wall pull-in, never the bearing. The yaw
/// is the direction from the focus to the eye; a frame where something else wrote
/// chase.yaw (the mouse, the yaw keys, a stair warp) swings the eye around the focus to that yaw at
/// once, whatever `camera_spring` says. A Q/E turn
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
/// block and mobs do not — the same solid world the walker sweeps (the door
/// triangles join this ray when the obstacle set lands). The nearest hit
/// shortens the boom so the camera does not clip through geometry; cast from
/// the pivot (the player), not the glide origin, so wall pull-in is measured
/// from where the camera is actually looking. The BVH rebuilds ~1 s after
/// zone geometry goes quiet; until then there is no ray and the boom runs
/// unclipped.
///
/// Boom-length easing (not position) snaps in fast when a wall appears and
/// eases out slow when it clears, so the camera does not jitter at wall
/// edges; the camera spring moves the eye, this only smooths the pull-in
/// distance. The single write places the eye along the boom from the focus
/// while the camera looks at the focus, so however the rig moves the player
/// stays centered and rotation orbits the focus; with the spring off the eye
/// sits on the leash's goal and this reduces to the plain centered behavior.
pub fn resolve_camera(
    (mode, view): (Res<CameraMode>, Option<Res<CameraView>>),
    settings: Res<kuluu_render::GraphicsSettings>,
    mut chase: ResMut<ChaseCamera>,
    step: Res<kuluu_render::camera::CameraStepSmoothing>,
    time: Res<Time>,
    scene_state: Res<SceneState>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    zone_bvh: Res<ZoneCollisionBvh>,
    self_q: Query<
        (&Transform, Option<&BakedActor>, Option<&Children>),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
    mut cam_q: Query<&mut Transform, (With<OperatorCamera>, Without<IsSelf>)>,
    lock_on: Res<kuluu_render::lock_on::LockOn>,
    target_q: Query<
        (
            &kuluu_render::components::WorldEntity,
            &Transform,
            Option<&BakedActor>,
            Option<&Children>,
        ),
        (Without<IsSelf>, Without<OperatorCamera>),
    >,
    view_fov: Res<kuluu_render::ViewFov>,
    render_q: Query<(&FfxiRenderActor, &GlobalTransform)>,
    mut smoothed_effective: Local<Option<f32>>,
    mut leash_state: Local<LeashState>,
) {
    if !matches!(*mode, CameraMode::Chase) {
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
        *leash_state = LeashState::default();
        chase.turn_owed = 0.0;
        return;
    }
    let Ok((self_t, baked, self_children)) = self_q.single() else {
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
        chase.yaw = yaw_for_heading(scene_state.snapshot.self_pos.heading);
        // The self actor can exist before the zone-in placement lands, so the
        // yaw follows the heading while the session is still entering the zone.
        chase.synced_initial = !matches!(
            scene_state.snapshot.stage,
            kuluu_snapshot::Stage::MapBootstrap | kuluu_snapshot::Stage::Zoning
        );
    }

    let player_pos = self_t.translation;
    let anchor_rise = third_person_anchor_y(baked);
    // A new anchor rise is a better estimate of the body, usually its skeleton arriving after a
    // zone-in. The reference has no such estimate. So the focus and eye move with it at once,
    // instead of the follow treating it as player motion that the eye's height hold ignores.
    if let Some(last) = leash_state.anchor_rise {
        let reseat = Vec3::Y * (anchor_rise - last);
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
            *point += reseat;
        }
    }
    let anchor_y = Vec3::Y * (anchor_rise - step.offset);
    let player_anchor = player_pos + anchor_y;
    let pivot_xz = Vec2::new(player_pos.x, player_pos.z);
    let dt = time.delta_secs().max(1e-4);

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
            distance: Some(chase.distance),
            yaw: Some(chase.yaw),
            pitch: Some(chase.pitch),
            look: Some(look),
            freeze: FIRST_PERSON_RETURN_FREEZE_TICKS,
            ..Default::default()
        };
    }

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
        Some(f) if settings.camera_leash_yalms > 0.0 => {
            let held = leash(
                Vec2::new(f.x, f.z),
                pivot_xz,
                0.0,
                settings.camera_leash_yalms,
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
    // body dropped from, not on the floor it landed on.
    let seat = Vec3::Y * chase.seat_rise;
    let (lead_focus, followed_focus) = match (leash_state.lead_focus, leash_state.focus) {
        _ if lock_on.target_id.is_some() => (player_anchor, player_anchor),
        _ if chase.snap_to_anchor => follow_focus(
            player_anchor + seat,
            player_pos + seat,
            player_anchor + seat,
            dt,
        ),
        (Some(lead), Some(focus)) => follow_focus(lead, focus, follow_goal, dt),
        _ => (player_anchor + seat, player_anchor + seat),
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
        .target_id
        .and_then(|id| target_q.iter().find(|(we, ..)| we.id == id))
        .filter(|_| !chase.snap_to_anchor);
    let locked_view = match lock_target {
        Some((target_we, target_t, target_baked, target_children)) => {
            let target_feet = target_t.translation;
            let target_rise = match leash_state.target_rise {
                Some((id, rise)) if id == target_we.id => Some(rise),
                _ => point_rise(target_children, &render_q, TARGET_POINT_SLOT, target_feet),
            };
            let player_rise = point_rise(self_children, &render_q, PLAYER_POINT_SLOT, player_pos)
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
            let held = match leash_state.locked {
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
            let turned = held.orbit(orbit).lift(rise);
            let mut view = turned.step(&world, dt);
            // Retail's wall test runs from just above the player's feet to the eye and keeps the eye
            // short of a hit (`FFXiMain.dll retail-2026-09` RVA 0x20651..0x20765).
            if let Some(bvh) = zone_bvh.0.as_ref() {
                let origin = player_pos + Vec3::Y * WALL_RAY_RISE;
                let to_eye = view.eye - origin;
                let reach = to_eye.length();
                if reach > f32::EPSILON {
                    if let Some(hit) = bvh.ray_cast(origin, to_eye / reach, reach) {
                        view.eye = short_of_wall(origin, view.eye, hit);
                    }
                }
            }
            // The chase yaw follows the view, so whatever reads it sees where the camera faces and the rig
            // underneath stays on the locked bearing.
            let ground = Vec2::new(view.eye.x, view.eye.z) - pivot_xz;
            if ground.length_squared() > f32::EPSILON {
                chase.yaw = continuous_yaw(chase.yaw, ground.x.atan2(ground.y));
            }
            Some((
                Lock {
                    target: target_we.id,
                    view,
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

    // Chase Cam: movement starts a swing round the player toward the point behind the facing, and
    // the swing runs on after the player stops until its dead zone. It turns the rig as Q/E's catch
    // does, so it adds to the band's drag rather than replacing it.
    let chase_cam = view.is_some_and(|view| *view == CameraView::ChaseCam);
    let moved = leash_state
        .player
        .is_some_and(|last| last.distance_squared(pivot_xz) > CHASE_SWING_MOVE_EPSILON_SQ);
    let mut swing = chase_cam && !locked && !chase.snap_to_anchor && (leash_state.swing || moved);
    // The yaw that puts the eye behind the body's facing (+x of its rotation).
    let behind = {
        let forward = self_t.rotation * Vec3::X;
        (-forward.x).atan2(-forward.z)
    };
    if swing {
        let rel = continuous_yaw(0.0, chase.yaw - behind);
        match chase_swing_step(rel, dt) {
            Some(step) => chase.yaw += step,
            None => swing = moved,
        }
    }

    // Lock release: the reference's one camera keeps the locked eye, so the free eye starts there with
    // its height hold measured from it. Its yaw is the locked bearing, which the rig already holds.
    if let (true, false, Some(last)) = (leash_state.was_locked, locked, leash_state.locked) {
        if !chase.snap_to_anchor {
            let pivot = Vec3::new(focus.x, pivot_y, focus.y);
            leash_state.eye = Some(last.view.eye);
            leash_state.eye_height = Some(EyeHeight {
                gap: (last.view.eye.y - pivot.y).abs(),
                holdoff: 0.0,
            });
        }
    }

    // A turn of the yaw swings the whole rig — eye and focus together — so nothing jumps: arrows,
    // mouse drag or Q/E's catch wrote chase.yaw since last frame. Swapping that swing
    // for an orbit against the request is what made a spring-on build reverse manual and mouse yaw;
    // `manual_orbit_preserves_direction_with_each_spring_setting` fails when it creeps back. Retail's
    // separately gated actor-facing reference channel — read in
    // `.agents/skills/retail-observe/references/2026-10-07-camera-orbit-channels.md` from the body-facing
    // producer at FFXiMain.dll retail-2026-09 RVA 0xA692A..0xA6998 — is left unimplemented here, because
    // that record does not establish applying it to direct camera actions.
    let previous_focus = leash_state.focus;
    let (focus, eye_prev) = match (leash_state.eye, leash_state.yaw) {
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
    let pivot = Vec3::new(focus.x, pivot_y, focus.y);
    let zoomed = leash_state
        .distance
        .is_some_and(|last| (last - chase.distance).abs() > 1e-5);
    let tilted = leash_state
        .pitch
        .is_some_and(|last| (last - chase.pitch).abs() > 1e-5);
    let mut eye_holdoff = 0.0;
    let mut freeze = leash_state.freeze;
    // Camera input ends a recovery, as the reference's input countdown does.
    let mut trail = leash_state.trail;
    let held_off = leash_state.eye_height.is_some_and(|h| h.holdoff > 0.0);
    if trail.recovering && (tilted || zoomed || manual_yaw != 0.0 || held_off) {
        trail.clear();
    }
    let eye = match (eye_prev, previous_focus) {
        (Some(e), Some(previous)) if !zoomed => {
            if locked {
                e + Vec3::Y * (pivot.y - previous.y)
            } else if tilted {
                // A tilt lifts the eye by the rise the input system priced into its pitch step and
                // leaves the standoff alone. Held past the 6.0 band the eye climbs on against the
                // band's pull and eases back on release, as the reference's does. Lowered to the
                // ground, the eye meets it through the terrain test. Without zone collision the eye
                // floor bounds the fall.
                let last_pitch = leash_state.pitch.unwrap_or(chase.pitch);
                let tilt_rate = camera_height_pitch_rate_rad_per_sec(
                    1.0,
                    last_pitch,
                    Some(ChaseCamera::orbit_radius_at(chase.distance, last_pitch)),
                );
                let rise = (chase.pitch - last_pitch) / tilt_rate * CAMERA_EYE_RISE_YALMS_PER_SEC;
                let fallback = boom_dir(chase.yaw, chase.pitch);
                let (eye, height) = follow_free_eye(
                    e + Vec3::Y * rise,
                    pivot,
                    dt,
                    fallback,
                    leash_state.eye_height,
                    true,
                    &mut freeze,
                );
                eye_holdoff = height.holdoff;
                if let Some(bvh) = zone_bvh.0.as_ref() {
                    meet_terrain(e, eye, pivot, eye_holdoff, freeze > 0.0, &mut trail, bvh)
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
            } else if let (true, Some(bvh)) = (trail.recovering, zone_bvh.0.as_ref()) {
                // Recovery replaces the band for the frame. The terrain test waits until it ends.
                keep_clearance(e, trail.recover(e, pivot, dt), bvh)
            } else {
                let (eye, height) = follow_free_eye(
                    e,
                    pivot,
                    dt,
                    boom_dir(chase.yaw, chase.pitch),
                    leash_state.eye_height,
                    false,
                    &mut freeze,
                );
                eye_holdoff = height.holdoff;
                match zone_bvh.0.as_ref() {
                    Some(bvh) => {
                        meet_terrain(e, eye, pivot, eye_holdoff, freeze > 0.0, &mut trail, bvh)
                    }
                    None => eye,
                }
            }
        }
        _ => pivot + boom_dir(chase.yaw, chase.pitch) * chase.orbit_radius(),
    };
    let eye = match zone_bvh.0.as_ref() {
        Some(bvh) if !locked && freeze <= 0.0 => hold_in_front(eye, pivot, bvh),
        _ => eye,
    };
    let to_eye = eye - pivot;
    if !locked {
        let ground = Vec2::new(to_eye.x, to_eye.z);
        chase.yaw = continuous_yaw(chase.yaw, ground.x.atan2(ground.y));
        chase.pitch = to_eye.y.atan2(ground.length());
    }

    let dir = to_eye
        .try_normalize()
        .unwrap_or_else(|| boom_dir(chase.yaw, chase.pitch));
    let wanted = to_eye.length().max(CAMERA_MIN_DISTANCE);

    let mut hit_t = wanted;
    // A frozen eye skips the pull-in as well as the terrain test.
    if let Some(bvh) = zone_bvh.0.as_ref().filter(|_| freeze <= 0.0) {
        if let Some(t) = bvh.ray_cast(pivot, dir, wanted) {
            hit_t = t.min(hit_t);
        }
    }

    let target = clamped_camera_distance(hit_t, wanted);

    let mut effective = if !settings.camera_spring || chase.snap_to_anchor {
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
    if dir.y < 0.0 && zone_bvh.0.is_none() {
        effective = effective.min((EYE_FLOOR_BELOW_PIVOT / -dir.y).max(CAMERA_MIN_DISTANCE));
    }
    // The free eye already moves at the reference's rate; the cache only eases a real wall
    // pull-in and its recovery.
    *smoothed_effective = (hit_t < wanted || effective < wanted - 1e-4).then_some(effective);
    let rig_eye = pivot + dir * effective;

    let handoff = match (leash_state.was_locked, leash_state.locked) {
        _ if locked || chase.snap_to_anchor => None,
        (true, Some(last)) => Handoff {
            eye: last.view.eye - rig_eye,
            look: last.view.look - pivot,
        }
        .eased(dt),
        _ => leash_state.handoff.and_then(|h| h.eased(dt)),
    };
    let (view_eye, view_look) = match (locked_view, handoff) {
        (Some((lock, _)), _) => (lock.view.eye, lock.view.look),
        (None, Some(h)) => (rig_eye + h.eye, pivot + h.look),
        (None, None) => (rig_eye, pivot),
    };
    cam_t.translation = view_eye;
    cam_t.look_at(view_look, Vec3::Y);
    tracing::trace!(
        target: "chase_cam",
        elapsed = time.elapsed_secs_f64(),
        x = player_pos.x,
        z = player_pos.z,
        behind,
        yaw = chase.yaw,
        rel = continuous_yaw(0.0, chase.yaw - behind),
        hd = Vec2::new(view_eye.x - player_pos.x, view_eye.z - player_pos.z).length(),
        swing,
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
        distance: Some(chase.distance),
        yaw: Some(chase.yaw),
        pitch: Some(chase.pitch),
        look: Some(view_look),
        was_locked: locked,
        locked: locked_view.map(|(lock, _)| lock),
        target_rise: locked_view.and_then(|(lock, rise)| rise.map(|rise| (lock.target, rise))),
        handoff,
        trail,
        first_person: false,
        freeze,
        player: Some(pivot_xz),
        swing,
    };
    chase.snap_to_anchor = false;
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
    bvh: &CollisionBvh,
) -> Vec3 {
    let to_eye = eye - look;
    let reach = to_eye.length();
    if frozen {
        trail.push(look);
    } else if reach > 0.0 {
        match bvh.ray_cast(look, to_eye / reach, reach) {
            None => trail.push(look),
            Some(_) if holdoff <= 0.0 && trail.is_long() => trail.recovering = true,
            Some(t) => eye = look + to_eye / reach * (t - EYE_HIT_STANDOFF),
        }
    }
    keep_clearance(start, eye, bvh)
}

/// The reference's last terrain test on the free eye, on every unfrozen frame, recovery included.
/// An eye that the ray from `look` finds behind geometry moves to the first hit plus
/// [`EYE_FINAL_STANDOFF`] toward `look`, and keeps that position.
fn hold_in_front(eye: Vec3, look: Vec3, bvh: &CollisionBvh) -> Vec3 {
    let to_eye = eye - look;
    let reach = to_eye.length();
    if reach <= 0.0 {
        return eye;
    }
    match bvh.ray_cast(look, to_eye / reach, reach) {
        Some(t) => look + to_eye / reach * (t - EYE_FINAL_STANDOFF).max(0.0),
        None => eye,
    }
}

/// An eye that moved from `start` keeps [`EYE_CLEARANCE`] off the floor and ceiling straight above
/// and below it.
fn keep_clearance(start: Vec3, mut eye: Vec3, bvh: &CollisionBvh) -> Vec3 {
    if eye.distance(start) > EYE_CLEARANCE_MOVED {
        if let Some(t) = bvh.ray_cast(eye, Vec3::NEG_Y, EYE_CLEARANCE_REACH) {
            eye.y = eye.y.max(eye.y - t + EYE_CLEARANCE);
        }
        if let Some(t) = bvh.ray_cast(eye, Vec3::Y, EYE_CLEARANCE_REACH) {
            eye.y = eye.y.min(eye.y + t - EYE_CLEARANCE);
        }
    }
    eye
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
mod tests {
    use super::*;

    fn fixture_vec(value: &serde_json::Value) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|i| value[i].as_f64().unwrap() as f32))
    }

    fn reference_eye_at(rows: &[serde_json::Value], time: f64) -> Vec3 {
        let index = rows
            .iter()
            .position(|row| row["t"].as_f64().unwrap() >= time)
            .unwrap_or(rows.len() - 1)
            .max(1);
        let before = &rows[index - 1];
        let after = &rows[index];
        let share = ((time - before["t"].as_f64().unwrap())
            / (after["t"].as_f64().unwrap() - before["t"].as_f64().unwrap()))
        .clamp(0.0, 1.0) as f32;
        fixture_vec(&before["eye"]).lerp(fixture_vec(&after["eye"]), share)
    }

    #[test]
    fn free_eye_matches_recorded_reference_distance_band() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("testdata/reference_eye_band.json")).unwrap();
        // One shared clock alignment, inside the pre-recorded 50 ms tolerance.
        // This never changes production camera timing or per-sample expectations.
        let phase = 0.0075;
        for scenario in fixture["scenarios"].as_array().unwrap() {
            let rows = scenario["samples"].as_array().unwrap();
            let mut lead = fixture_vec(&rows[0]["anchor"]);
            let mut focus = lead;
            let mut eye = fixture_vec(&rows[0]["eye"]);
            let mut height = None;
            for pair in rows.windows(2) {
                let dt = (pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap()) as f32;
                (lead, focus) = follow_focus(lead, focus, fixture_vec(&pair[0]["anchor"]), dt);
                let held;
                (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
                height = Some(held);
                let t = pair[1]["t"].as_f64().unwrap() + phase;
                let expected = reference_eye_at(rows, t);
                assert!(
                    eye.distance(expected) < 0.03,
                    "{} t={}: eye={eye:?}, reference={expected:?}, error={}",
                    scenario["name"],
                    pair[1]["t"],
                    eye.distance(expected)
                );
            }
        }
    }

    #[test]
    fn outer_band_lifts_an_eye_below_the_focus_and_keeps_one_above_it() {
        // The reference walked 5.29 yalms away from an eye 3 yalms back: from
        // 0.966 below the focus the eye rose 0.292, from 0.60 above it 0.004.
        let dt = 1.0 / 30.0;
        for (start_height, rise) in [(-0.966, 0.292), (0.598, 0.0)] {
            let mut player = Vec3::ZERO;
            let (mut lead, mut focus) = (player, player);
            let mut eye = Vec3::new(0.0, start_height, 3.0);
            let mut height = None;
            for frame in 0..90 {
                if frame < 32 {
                    player.z -= 5.29 / 32.0;
                }
                (lead, focus) = follow_focus(lead, focus, player, dt);
                let held;
                (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
                height = Some(held);
            }
            assert!(
                (eye.y - start_height - rise).abs() < 0.03,
                "start={start_height}: eye={eye:?}"
            );
            assert!(((eye - focus).length() - FREE_OUTER_DISTANCE).abs() < 0.03);
        }
    }

    #[test]
    fn free_eye_above_the_focus_rides_rises_and_ignores_drops() {
        // A 0.3-yalm curb under a focus 4.5 yalms ahead, inside the band. Below the focus nothing
        // holds the eye, so it ignores the step either way.
        let dt = 1.0 / 30.0;
        for (start_height, step, followed) in [
            (1.5, 0.3, 0.3),
            (1.5, -0.3, 0.0),
            (-0.5, 0.3, 0.0),
            (-0.5, -0.3, 0.0),
        ] {
            let mut player = Vec3::ZERO;
            let (mut lead, mut focus) = (player, player);
            let mut eye = Vec3::new(0.0, start_height, 4.5);
            let mut height = None;
            for frame in 0..90 {
                if frame == 10 {
                    player.y += step;
                }
                (lead, focus) = follow_focus(lead, focus, player, dt);
                let held;
                (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
                height = Some(held);
            }
            assert!(
                (eye.y - start_height - followed).abs() < 0.01,
                "start={start_height}, step={step}: eye={eye:?}"
            );
        }
    }

    #[test]
    fn rendered_free_eye_matches_recorded_reference_paths() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("testdata/reference_eye_band.json")).unwrap();
        for spring in [false, true] {
            for scenario in fixture["scenarios"].as_array().unwrap() {
                let rows = scenario["samples"].as_array().unwrap();
                let anchor = fixture_vec(&rows[0]["anchor"]);
                let eye = fixture_vec(&rows[0]["eye"]);
                let delta = eye - anchor;
                let (mut app, player, camera) = lock_app(
                    spring,
                    anchor - Vec3::Y * third_person_anchor_y(None),
                    Vec3::ZERO,
                );
                *app.world_mut().resource_mut::<ChaseCamera>() = ChaseCamera {
                    yaw: delta.x.atan2(delta.z),
                    pitch: delta.y.atan2(Vec2::new(delta.x, delta.z).length()),
                    distance: Vec2::new(delta.x, delta.z).length(),
                    synced_initial: true,
                    ..default()
                };
                app.update();
                for pair in rows.windows(2) {
                    let dt = pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap();
                    app.world_mut().insert_resource(
                        bevy::time::TimeUpdateStrategy::ManualDuration(
                            std::time::Duration::from_secs_f64(dt),
                        ),
                    );
                    app.world_mut()
                        .get_mut::<Transform>(player)
                        .unwrap()
                        .translation =
                        fixture_vec(&pair[0]["anchor"]) - Vec3::Y * third_person_anchor_y(None);
                    app.update();
                    let actual = camera_of(&app, camera).translation;
                    let expected = reference_eye_at(rows, pair[1]["t"].as_f64().unwrap() + 0.0075);
                    assert!(actual.distance(expected)<0.03,"spring={spring}, {} t={}: actual={actual:?}, reference={expected:?}, error={}",scenario["name"],pair[1]["t"],actual.distance(expected));
                }
            }
        }
    }

    #[test]
    fn free_eye_response_stays_stable_at_30_60_and_120_hz() {
        let run = |hz: u32| {
            let dt = 1.0 / hz as f32;
            let mut lead = Vec3::ZERO;
            let mut focus = lead;
            let mut eye = Vec3::new(0.0, 1.5, 4.0);
            let mut height = None;
            let mut trace = vec![eye];
            for frame in 1..=hz * 8 {
                let t = frame as f32 * dt;
                let z = if t < 1.0 {
                    0.0
                } else if t < 2.0 {
                    (t - 1.0) * 3.0
                } else if t < 3.0 {
                    3.0
                } else if t < 5.0 {
                    3.0 - (t - 3.0) * 3.0
                } else {
                    -3.0
                };
                (lead, focus) = follow_focus(lead, focus, Vec3::Z * z, dt);
                let held;
                (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
                height = Some(held);
                trace.push(eye);
            }
            trace
        };
        let baseline = run(60);
        for hz in [30, 120] {
            let trace = run(hz);
            // Compare whole paths under one phase, never individual point shifts.
            let error = (-25..=25)
                .map(|offset| {
                    let phase = offset as f32 * 0.002;
                    trace
                        .iter()
                        .enumerate()
                        .map(|(i, eye)| {
                            let sample = ((i as f32 / hz as f32 + phase) * 60.0)
                                .clamp(0.0, (baseline.len() - 1) as f32);
                            let j = sample.floor() as usize;
                            let expected = baseline[j]
                                .lerp(baseline[(j + 1).min(baseline.len() - 1)], sample.fract());
                            eye.distance(expected)
                        })
                        .fold(0.0_f32, f32::max)
                })
                .fold(f32::INFINITY, f32::min);
            assert!(
                error < 0.03,
                "{hz}Hz path differs by {error} yalms after the allowed 50 ms clock alignment"
            );
        }
    }

    #[test]
    fn a_body_arriving_after_zone_in_reseats_the_camera() {
        // Until the skeleton arrives the anchor stands on the fallback height. The eye is above
        // the focus, where a focus drop would otherwise leave it high.
        let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 5.0);
        for _ in 0..30 {
            app.update();
        }
        let before = camera_of(&app, camera).translation;
        let span = 1.9;
        app.world_mut().entity_mut(player).insert(BakedActor {
            min_mesh_y: 0.0,
            actor_height: span,
            skeleton_span: Some(span),
        });
        for _ in 0..30 {
            app.update();
        }
        let after = camera_of(&app, camera).translation;
        let drop = third_person_anchor_y(None)
            - third_person_anchor_y(Some(&BakedActor {
                min_mesh_y: 0.0,
                actor_height: span,
                skeleton_span: Some(span),
            }));
        assert!(drop > 0.1);
        assert!(
            (before.y - after.y - drop).abs() < 1e-3,
            "before={before:?}, after={after:?}, drop={drop}"
        );
        assert!(Vec2::new(before.x - after.x, before.z - after.z).length() < 1e-3);
    }

    #[test]
    fn a_snap_with_a_seat_rise_seats_on_the_seed_and_holds_while_the_focus_drops() {
        // Port San d'Oria seabed, seeds 3.0 and 1.5 over the floor: the reference eye ends 4.98
        // and 3.49 above the feet, 2.35 and 0.86 over its 2.63 for a seed on the floor. This rig
        // stands on the fallback anchor, so the test compares rises over its own floor seat.
        let eye_after_seed = |rise: f32| {
            let (mut app, _, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
            app.update();
            {
                let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
                chase.snap_to_anchor = true;
                chase.seat_rise = rise;
            }
            for _ in 0..90 {
                app.update();
            }
            camera_of(&app, camera).translation
        };
        let floor = eye_after_seed(0.0);
        for (rise, over_floor_seat) in [(3.0, 2.35), (1.5, 0.86)] {
            let eye = eye_after_seed(rise);
            assert!(
                (eye.y - floor.y - over_floor_seat).abs() < 0.2,
                "rise={rise}: eye={eye:?}, floor seat={floor:?}"
            );
        }
    }

    #[test]
    fn rendered_free_eye_keeps_distance_slack_with_each_spring_setting() {
        for spring in [false, true] {
            let (mut app, player, camera) = lock_app(spring, Vec3::ZERO, Vec3::Z * 5.0);
            app.update();
            let initial = camera_of(&app, camera).translation;
            let away = -Vec3::new(initial.x, 0.0, initial.z).normalize();
            app.world_mut()
                .get_mut::<Transform>(player)
                .unwrap()
                .translation += away;
            for _ in 0..180 {
                app.update();
            }
            let eye = camera_of(&app, camera).translation;
            assert!(
                eye.distance(initial) < 1e-4,
                "spring={spring}: eye drifted inside band: {initial:?} -> {eye:?}"
            );
        }
    }

    /// The reference's held tilt key (Selbina, 2026-11-07): the eye rises 0.2133 yalm per 30 FPS
    /// frame at its standoff, here 3.0 rather than the resting 4.0. Held on past the 6.0 band, it
    /// climbs ever slower against the band's pull and closes in, then settles.
    #[test]
    fn rendered_tilt_lifts_the_eye_at_the_reference_rate_and_keeps_its_standoff() {
        let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 5.0);
        app.update();
        let initial = camera_of(&app, camera).translation;
        let toward = Vec3::new(initial.x, 0.0, initial.z).normalize();
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation += toward * 1.5;
        for _ in 0..600 {
            app.update();
        }
        let feet = toward * 1.5;
        let horizontal = |eye: Vec3| Vec2::new(eye.x - feet.x, eye.z - feet.z).length();
        let mut last = camera_of(&app, camera).translation;
        assert!((horizontal(last) - 3.0).abs() < 1e-3, "{last:?}");
        let dt = TEST_FRAME.as_secs_f32();
        let mut heights = Vec::new();
        for _ in 0..120 {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            let step =
                camera_height_pitch_rate_rad_per_sec(1.0, chase.pitch, Some(chase.orbit_radius()));
            chase.pitch = (chase.pitch + step * dt).min(ChaseCamera::PITCH_MAX);
            app.update();
            let eye = camera_of(&app, camera).translation;
            let pivot = feet + Vec3::Y * third_person_anchor_y(None);
            let inside_band = eye.distance(pivot) < ChaseCamera::DIST_MAX;
            assert!(
                horizontal(eye) < 3.0 + 1e-3 && (!inside_band || horizontal(eye) > 3.0 - 1e-3),
                "{eye:?}"
            );
            heights.push(eye.y - last.y);
            last = eye;
        }
        for rise in &heights[..20] {
            assert!(
                (rise - CAMERA_EYE_RISE_YALMS_PER_SEC * dt).abs() < 1e-3,
                "{heights:?}"
            );
        }
        assert!(heights.last().unwrap().abs() < 1e-3, "{heights:?}");
        let pivot = feet + Vec3::Y * third_person_anchor_y(None);
        assert!(
            last.distance(pivot) > ChaseCamera::DIST_MAX + 0.5 && horizontal(last) < 2.9,
            "{last:?} from {pivot:?}"
        );
    }

    /// The reference's eye held up past the band for 1.8 s and released (Selbina, 2026-11-07,
    /// `artifacts/camera-tilt-20261107/tiltcurve-fix-down.txt` "hold 1.8"): height above the feet and
    /// horizontal standoff per 30 FPS frame, with its anchor 1.14 above the feet.
    #[test]
    fn a_tilt_held_past_the_band_climbs_against_its_pull_and_eases_back() {
        const ANCHOR: f32 = 1.14;
        const RELEASE_FRAME: usize = 54;
        const REFERENCE: [(usize, f32, f32); 10] = [
            (24, 5.29, 3.0),
            (30, 6.542, 2.988),
            (36, 7.277, 2.861),
            (42, 7.584, 2.77),
            (48, 7.703, 2.73),
            (54, 7.569, 2.723),
            (60, 6.95, 2.826),
            (66, 6.666, 2.903),
            (72, 6.52, 2.947),
            (78, 6.44, 2.97),
        ];
        let dt = 1.0 / 30.0;
        let focus = Vec3::Y * ANCHOR;
        let mut eye = Vec3::new(0.0, 0.17, 3.0);
        let mut height = None;
        let mut frames = Vec::new();
        for frame in 0..=REFERENCE[REFERENCE.len() - 1].0 {
            let tilted = frame > 0 && frame < RELEASE_FRAME;
            if tilted {
                eye.y += CAMERA_EYE_RISE_YALMS_PER_SEC * dt;
            }
            let (next, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, tilted, &mut 0.0);
            eye = next;
            height = Some(held);
            frames.push(eye);
        }
        for (frame, up, out) in REFERENCE {
            let at = frames[frame];
            let gap = Vec2::new(at.y - up, Vec2::new(at.x, at.z).length() - out).length();
            assert!(gap < 0.05, "frame {frame}: {at:?} against ({up}, {out})");
        }
    }

    /// Reference: Selbina, the eye's tilt held toward the ground for 1.8 s, then released (2026-11-07,
    /// 30 FPS frames). The eye stops 0.17 over the ground, closes in along it and springs back out.
    #[test]
    fn a_tilt_held_past_the_floor_closes_in_along_the_ground_and_springs_back() {
        const ANCHOR: f32 = 1.14;
        const TILT_FRAMES: std::ops::Range<usize> = 6..60;
        const REFERENCE: [(usize, f32, f32); 11] = [
            (0, 6.341, 2.999),
            (20, 3.139, 3.0),
            (34, 0.17, 3.0),
            (35, 0.183, 2.424),
            (40, 0.275, 1.308),
            (50, 0.296, 1.153),
            (59, 0.296, 1.152),
            (60, 0.254, 1.501),
            (61, 0.17, 2.209),
            (66, 0.17, 2.912),
            (75, 0.17, 2.992),
        ];
        let floor = CollisionBvh::from_world_triangles(vec![
            [
                Vec3::new(-50.0, 0.0, -50.0),
                Vec3::new(50.0, 0.0, -50.0),
                Vec3::new(-50.0, 0.0, 50.0),
            ],
            [
                Vec3::new(50.0, 0.0, -50.0),
                Vec3::new(50.0, 0.0, 50.0),
                Vec3::new(-50.0, 0.0, 50.0),
            ],
        ]);
        let dt = 1.0 / 30.0;
        let focus = Vec3::Y * ANCHOR;
        let mut eye = Vec3::new(0.0, 6.341, 2.999);
        let mut height = None;
        let mut trail = EyeTrail::default();
        let mut frames = vec![eye];
        for frame in 1..=REFERENCE[REFERENCE.len() - 1].0 {
            let tilted = TILT_FRAMES.contains(&frame);
            let start = eye;
            if tilted {
                eye.y -= CAMERA_EYE_RISE_YALMS_PER_SEC * dt;
            }
            let (next, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, tilted, &mut 0.0);
            eye = meet_terrain(start, next, focus, held.holdoff, false, &mut trail, &floor);
            height = Some(EyeHeight {
                gap: (eye.y - focus.y).abs(),
                ..held
            });
            frames.push(eye);
        }
        for (frame, up, out) in REFERENCE {
            let at = frames[frame];
            let gap = Vec2::new(at.y - up, Vec2::new(at.x, at.z).length() - out).length();
            assert!(gap < 0.05, "frame {frame}: {at:?} against ({up}, {out})");
        }
    }

    /// The reference's idle recovery (FFXiMain 30261006_0, camera loop 0x1001ee60): with four clear
    /// look points behind it, an idle eye that loses its line stays put and eases 5% per tick toward
    /// the oldest point. A held camera, a short trail, or a count wrapped past 127 snaps the eye to
    /// the wall instead.
    #[test]
    fn an_idle_eye_behind_a_wall_walks_back_along_its_trail() {
        let wall = CollisionBvh::from_world_triangles(vec![
            [
                Vec3::new(-50.0, -50.0, 1.0),
                Vec3::new(50.0, -50.0, 1.0),
                Vec3::new(-50.0, 50.0, 1.0),
            ],
            [
                Vec3::new(50.0, -50.0, 1.0),
                Vec3::new(50.0, 50.0, 1.0),
                Vec3::new(-50.0, 50.0, 1.0),
            ],
        ]);
        let look = Vec3::new(0.0, 1.0, 0.0);
        let eye = Vec3::new(0.0, 1.0, 3.0);
        let mut trail = EyeTrail::default();
        for z in [3.0, 2.9, 2.5, 2.0, 1.5] {
            trail.push(Vec3::new(0.0, 1.0, z));
        }
        assert_eq!(
            trail.count, 4,
            "a point within 0.1 of the newest is not pushed"
        );
        let oldest = trail.points[3];
        assert_eq!(oldest, Vec3::new(0.0, 1.0, 3.0));

        let mut short = EyeTrail { count: 3, ..trail };
        let snapped = meet_terrain(eye, eye, look, 0.0, false, &mut short, &wall);
        assert!(
            (snapped.z - 0.5).abs() < 1e-4 && !short.recovering,
            "{snapped}"
        );
        let mut held = trail;
        let snapped = meet_terrain(eye, eye, look, 5.0, false, &mut held, &wall);
        assert!(
            (snapped.z - 0.5).abs() < 1e-4 && !held.recovering,
            "{snapped}"
        );

        let mut idle = trail;
        let start = Vec3::new(2.0, 1.0, 3.0);
        assert_eq!(
            meet_terrain(start, start, look, 0.0, false, &mut idle, &wall),
            start
        );
        assert!(idle.recovering);
        let next = idle.recover(start, look, 1.0 / 30.0);
        let expected = start + (oldest - start) * (1.0 - 0.95 * 0.95);
        assert!(next.distance(expected) < 1e-4, "{next} against {expected}");
        assert!(idle.recovering);

        let mut wrapped = EyeTrail {
            count: 127,
            ..trail
        };
        wrapped.push(Vec3::new(0.0, 1.0, 1.0));
        assert_eq!(wrapped.count, 128);
        let snapped = meet_terrain(eye, eye, look, 0.0, false, &mut wrapped, &wall);
        assert!(
            (snapped.z - 0.5).abs() < 1e-4 && !wrapped.recovering,
            "a count past 127 reads as negative: {snapped}"
        );

        let mut far = trail;
        far.recovering = true;
        far.recover(start, look + Vec3::X * 20.0, 1.0 / 30.0);
        assert!(
            !far.recovering && far.count == 0,
            "a far look point ends recovery"
        );
    }

    /// The reference's last free-frame terrain test (FFXiMain 30261006_0, 0x10020a67): a hidden eye,
    /// such as one that just armed recovery, is kept 0.2 in front of the wall toward the look point.
    #[test]
    fn a_hidden_eye_is_held_just_in_front_of_the_wall() {
        let wall = CollisionBvh::from_world_triangles(vec![
            [
                Vec3::new(-50.0, -50.0, 1.0),
                Vec3::new(50.0, -50.0, 1.0),
                Vec3::new(-50.0, 50.0, 1.0),
            ],
            [
                Vec3::new(50.0, -50.0, 1.0),
                Vec3::new(50.0, 50.0, 1.0),
                Vec3::new(-50.0, 50.0, 1.0),
            ],
        ]);
        let look = Vec3::new(0.0, 1.0, 0.0);
        let held = hold_in_front(Vec3::new(0.0, 1.0, 3.0), look, &wall);
        assert!(held.distance(Vec3::new(0.0, 1.0, 0.8)) < 1e-4, "{held}");
        let clear = Vec3::new(0.0, 1.0, 0.5);
        assert_eq!(hold_in_front(clear, look, &wall), clear);
    }

    #[test]
    fn focus_follow_matches_recorded_reference_motion_and_settles() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("testdata/reference_focus_follow.json")).unwrap();
        let vector = |value: &serde_json::Value| {
            Vec3::new(
                value[0].as_f64().unwrap() as f32,
                0.0,
                value[1].as_f64().unwrap() as f32,
            )
        };
        for scenario in fixture["scenarios"].as_array().unwrap() {
            let samples = scenario["samples"].as_array().unwrap();
            let mut lead = vector(&samples[0]["player"]);
            let mut focus = lead;
            for pair in samples.windows(2) {
                // Reference player state is sampled one Present ahead of its matrix.
                let anchor = vector(&pair[0]["player"]);
                let dt = (pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap()) as f32;
                (lead, focus) = follow_focus(lead, focus, anchor, dt);
                let expected = vector(&pair[1]["focus"]);
                assert!(
                    focus.distance(expected) < 0.03,
                    "{} t={}: actual={focus:?}, reference={expected:?}",
                    scenario["name"],
                    pair[1]["t"]
                );
            }
            let anchor = vector(&samples.last().unwrap()["player"]);
            for _ in 0..180 {
                (lead, focus) = follow_focus(lead, focus, anchor, 1.0 / 60.0);
            }
            assert!(focus.distance(anchor) < 0.0001);
        }
    }

    #[test]
    fn focus_height_matches_reference_curb_motion() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("testdata/reference_focus_height.json")).unwrap();
        let anchor = |row: &serde_json::Value| {
            Vec3::new(
                row["anchor"][0].as_f64().unwrap() as f32,
                row["anchor"][1].as_f64().unwrap() as f32,
                row["anchor"][2].as_f64().unwrap() as f32,
            )
        };
        for scenario in fixture["scenarios"].as_array().unwrap() {
            let rows = scenario["samples"].as_array().unwrap();
            let mut lead = anchor(&rows[0]);
            let mut focus = lead;
            for pair in rows.windows(2) {
                let dt = (pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap()) as f32;
                (lead, focus) = follow_focus(lead, focus, anchor(&pair[0]), dt);
                let expected = pair[1]["focus_height"].as_f64().unwrap() as f32;
                assert!(
                    (focus.y - expected).abs() < 0.03,
                    "{} t={}: height={}, reference={expected}",
                    scenario["name"],
                    pair[1]["t"],
                    focus.y
                );
            }
            assert!((focus.y - anchor(rows.last().unwrap()).y).abs() < 0.0001);
        }
    }

    #[test]
    fn rendered_focus_eases_a_height_step_and_then_settles() {
        let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 5.0);
        for _ in 0..3 {
            app.update();
        }
        let initial = camera_of(&app, camera).translation.y;
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation
            .y = 0.3;
        app.update();
        let first_step = camera_of(&app, camera).translation.y - initial;
        assert!(
            first_step > 0.0 && first_step < 0.02,
            "camera passed through a 0.3-yalm height step: {first_step}"
        );
        for _ in 0..180 {
            app.update();
        }
        let settled = camera_of(&app, camera).translation.y - initial;
        assert!((settled - 0.3).abs() < 0.0001);
    }

    #[test]
    fn camera_distance_never_collapses_into_the_anchor() {
        // XIM PolarCamera.kt getAdjustedRadiusFromCollision collisionDistance: (distance - 0.25).coerceAtLeast(0.5) — a wall
        // right at the anchor (tiny Mog House rooms) must not pull the camera
        // inside the character model.
        assert_eq!(clamped_camera_distance(0.0, 6.0), CAMERA_MIN_DISTANCE);
        assert_eq!(clamped_camera_distance(0.3, 6.0), CAMERA_MIN_DISTANCE);
    }

    #[test]
    fn collision_sweeps_the_distance_the_camera_actually_travels() {
        let chase = ChaseCamera {
            distance: ChaseCamera::DIST_MIN,
            pitch: ChaseCamera::PITCH_MAX,
            ..Default::default()
        };
        assert!(
            chase.orbit_radius() > chase.distance + 0.5,
            "a pitched close camera swings out well past chase.distance \
             ({} vs {}) — sweeping chase.distance here would leave the far end \
             of the eye's travel unswept, which is how it left the building",
            chase.orbit_radius(),
            chase.distance
        );
    }

    #[test]
    fn camera_distance_pads_off_walls_and_caps_at_wanted() {
        assert_eq!(clamped_camera_distance(3.0, 6.0), 3.0 - WALL_PAD);
        assert_eq!(clamped_camera_distance(100.0, 6.0), 6.0);
        assert_eq!(
            clamped_camera_distance(6.0, 6.0),
            6.0,
            "an unobstructed eye keeps its full distance"
        );
    }

    #[test]
    fn mog_house_camera_always_collides_with_mmb_furniture() {
        // The MH exit door is a zone MMB static placement, not MZB wall geometry;
        // with the default Mzb source the camera would slip through the doorway
        // gap. Inside a Mog House, MMB collision must be on regardless of source.
        assert!(camera_collides_with_mmb(CameraCollisionSource::Mzb, true));
        assert!(!camera_collides_with_mmb(CameraCollisionSource::Mzb, false));
        assert!(camera_collides_with_mmb(CameraCollisionSource::Mmb, false));
        assert!(camera_collides_with_mmb(CameraCollisionSource::Both, false));
    }

    /// Zone-in snap must land on frame one — no lerp from wherever the last
    /// zone left the eye. The focus rises from the feet: two ticks in, it has
    /// covered 1 - 0.75^2 of the anchor's rise. The empty zone BVH is
    /// resolve_camera's hard requirement: it raycasts the boom against zone MZB.
    #[test]
    fn snap_to_anchor_places_eye_behind_player_without_smoothing() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(
                    2.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC,
                ),
            ))
            .insert_resource(CameraMode::Chase)
            .insert_resource(kuluu_render::GraphicsSettings {
                camera_spring: false,
                ..Default::default()
            })
            .insert_resource(SceneState::default())
            .init_resource::<ZoneCollisionBvh>()
            .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::lock_on::LockOn>()
            .init_resource::<kuluu_render::ViewFov>()
            .insert_resource(ChaseCamera {
                snap_to_anchor: true,
                ..Default::default()
            })
            .add_systems(Update, resolve_camera);

        // A first update starts the clock, so the snap frame has its two ticks.
        app.update();
        let player_pos = Vec3::new(10.0, 1.0, -4.0);
        app.world_mut()
            .spawn((IsSelf, Transform::from_translation(player_pos)));
        let cam = app
            .world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(999.0, 500.0, -999.0)))
            .id();

        app.update();

        let chase = app.world().resource::<ChaseCamera>();
        assert!(!chase.snap_to_anchor, "snap flag consumed by the update");
        let expected_yaw = yaw_for_heading(
            app.world()
                .resource::<SceneState>()
                .snapshot
                .self_pos
                .heading,
        );
        assert_eq!(
            chase.yaw, expected_yaw,
            "zone-in yaw follows player heading"
        );

        let anchor = player_pos + Vec3::Y * third_person_anchor_y(None) * (1.0 - 0.75 * 0.75);
        let expected_dist = chase.orbit_radius();
        let cos_p = chase.pitch.cos();
        let sin_p = chase.pitch.sin();
        let dir = Vec3::new(
            expected_yaw.sin() * cos_p,
            sin_p,
            expected_yaw.cos() * cos_p,
        );
        let expected_eye = anchor + dir * expected_dist;
        let cam_t = *app.world().get::<Transform>(cam).unwrap();
        assert!(
            (cam_t.translation - expected_eye).length() < 1e-4,
            "eye {:?} snapped to {expected_eye:?} behind the player, no lerp from the old zone",
            cam_t.translation
        );
        let look = *cam_t.forward();
        let want = (anchor - expected_eye).normalize();
        assert!(
            (look - want).length() < 1e-4,
            "camera faces along the player's heading: {look:?} != {want:?}"
        );
    }

    /// The camera's angle round from behind the player after `frames` 30 FPS frames. The player
    /// starts with the camera behind, turns `turn` radians and, if `step` is set, moves one walk
    /// frame along its new facing before standing still.
    fn swing_trial(view: CameraView, turn: f32, step: bool, frames: usize) -> Vec<f32> {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ))
            .insert_resource(CameraMode::Chase)
            .insert_resource(view)
            .insert_resource(kuluu_render::GraphicsSettings {
                camera_spring: false,
                ..Default::default()
            })
            .insert_resource(SceneState::default())
            .init_resource::<ZoneCollisionBvh>()
            .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::lock_on::LockOn>()
            .init_resource::<kuluu_render::ViewFov>()
            .insert_resource(ChaseCamera {
                snap_to_anchor: true,
                ..Default::default()
            })
            .add_systems(Update, resolve_camera);
        app.update();
        let player = app
            .world_mut()
            .spawn((IsSelf, Transform::from_xyz(10.0, 1.0, -4.0)))
            .id();
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        // Heading 0 faces +x, and its zone-in camera sits behind on -x.
        app.update();
        {
            let mut t = app.world_mut().get_mut::<Transform>(player).unwrap();
            t.rotation = Quat::from_rotation_y(-turn);
            if step {
                t.translation += Vec3::new(turn.cos(), 0.0, turn.sin()) * 0.17;
            }
        }
        let behind = -turn - std::f32::consts::FRAC_PI_2;
        (0..frames)
            .map(|_| {
                app.update();
                continuous_yaw(0.0, app.world().resource::<ChaseCamera>().yaw - behind)
            })
            .collect()
    }

    #[test]
    fn chase_cam_swings_behind_after_movement_and_stops_in_its_dead_zone() {
        let rels = swing_trial(CameraView::ChaseCam, 0.8, true, 60);
        let last = *rels.last().unwrap();
        assert!((0.13..0.15).contains(&last), "final rel {last}");
        // The reference keeps about 0.946 of the angle per frame and stops at its dead zone edge,
        // 32 steps from 0.8.
        let stopped = rels.iter().position(|r| (r - last).abs() < 1e-4).unwrap();
        assert!(stopped.abs_diff(32) <= 3, "stopped after {stopped} frames");
        assert!(
            rels[1] / rels[0] > 0.93 && rels[1] / rels[0] < 0.96,
            "{rels:?}"
        );
    }

    #[test]
    fn chase_cam_holds_an_offset_while_the_player_stands() {
        let rels = swing_trial(CameraView::ChaseCam, 0.8, false, 30);
        assert!(rels.iter().all(|r| (r - 0.8).abs() < 1e-4), "{rels:?}");
    }

    #[test]
    fn normal_view_never_swings() {
        let rels = swing_trial(CameraView::Normal, 0.8, true, 60);
        let last = *rels.last().unwrap();
        assert!((last - 0.8).abs() < 0.05, "Normal drifted to {last}");
    }

    #[test]
    fn chase_cam_leaves_a_camera_the_player_faces() {
        // Turned to face the camera, as the reference's backward walk left it at rel -3.07.
        let rels = swing_trial(CameraView::ChaseCam, 2.6, true, 40);
        let last = *rels.last().unwrap();
        assert!((last - 2.6).abs() < 0.05, "facing camera swung to {last}");
    }

    /// At full down-tilt the eye never drops a full EYE_FLOOR_BELOW_PIVOT
    /// under the pivot: a forced-down camera views the floor from above it,
    /// not from below it.
    #[test]
    fn full_down_tilt_keeps_the_eye_above_the_floor() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(CameraMode::Chase)
            .insert_resource(kuluu_render::GraphicsSettings {
                camera_spring: false,
                ..Default::default()
            })
            .insert_resource(SceneState::default())
            .init_resource::<ZoneCollisionBvh>()
            .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::lock_on::LockOn>()
            .init_resource::<kuluu_render::ViewFov>()
            .insert_resource(ChaseCamera {
                pitch: ChaseCamera::PITCH_MIN,
                ..Default::default()
            })
            .add_systems(Update, resolve_camera);

        let player_pos = Vec3::new(0.0, 1.0, 0.0);
        app.world_mut()
            .spawn((IsSelf, Transform::from_translation(player_pos)));
        let cam = app
            .world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(0.0, 0.0, 0.0)))
            .id();

        app.update();

        let cam_t = *app.world().get::<Transform>(cam).unwrap();
        let pivot_y = player_pos.y + third_person_anchor_y(None);
        let below = pivot_y - cam_t.translation.y;
        assert!(
            below <= EYE_FLOOR_BELOW_PIVOT + 1e-5,
            "eye {below} yalms under the pivot at full down-tilt"
        );
        assert!(below > 0.0, "a full down-tilt must still look down");
    }

    /// While a running event holds the camera, the chase writes nothing: the
    /// scripted view (frozen or routed by the cutscene camera task) is not
    /// pulled back behind the player on every frame.
    #[test]
    fn cutscene_camera_lock_holds_the_chase_off_the_camera() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(CameraMode::Chase)
            .insert_resource(kuluu_render::GraphicsSettings::default())
            .insert_resource(SceneState::default())
            .init_resource::<ZoneCollisionBvh>()
            .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
            .insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked())
            .init_resource::<kuluu_render::lock_on::LockOn>()
            .init_resource::<kuluu_render::ViewFov>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, resolve_camera);

        let player_pos = Vec3::new(10.0, 1.0, -4.0);
        app.world_mut()
            .spawn((IsSelf, Transform::from_translation(player_pos)));
        let cam = app
            .world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(999.0, 500.0, -999.0)))
            .id();

        for _ in 0..5 {
            app.update();
        }
        let cam_t = *app.world().get::<Transform>(cam).unwrap();
        assert_eq!(
            cam_t.translation,
            Vec3::new(999.0, 500.0, -999.0),
            "the event-held camera must not be touched by the chase"
        );
    }

    /// Inside the dead zone the focus does not move: a pivot wobbling 5 cm
    /// every frame never reaches the camera. This is the jitter the old
    /// follow passed straight through.
    #[test]
    fn focus_deadzone_swallows_pivot_wobble() {
        const DEAD_ZONE: f32 = 0.5;
        let mut focus = Vec2::new(10.0, -4.0);
        let start = focus;
        for i in 0..600 {
            let wobble = Vec2::new(
                if i % 2 == 0 { 0.05 } else { -0.05 },
                if i % 3 == 0 { 0.04 } else { -0.03 },
            );
            focus = leash(focus, start + wobble, 0.0, DEAD_ZONE, Vec2::ZERO);
            assert_eq!(focus, start, "frame {i}: the focus moved");
        }
    }

    /// Inside the slack band the eye does not move, and so the yaw does not
    /// either; outside it the eye is dragged to the band's edge in one step.
    #[test]
    fn eye_holds_inside_the_band_and_clamps_outside_it() {
        let focus = Vec2::ZERO;
        let fb = Vec2::Y;
        let e = Vec2::new(0.0, 4.5);
        assert_eq!(leash(e, focus, 3.0, 6.0, fb), e);
        let far = leash(Vec2::new(0.0, 9.0), focus, 3.0, 6.0, fb);
        assert!((far.length() - 6.0).abs() < 1e-5);
        let near = leash(Vec2::new(0.0, 1.0), focus, 3.0, 6.0, fb);
        assert!((near.length() - 3.0).abs() < 1e-5);
    }

    /// Held D against this camera: the player runs camera-right every step.
    /// The yaw turns one way only, by at most the step over the band's inner
    /// edge per step. It never spins, and it never reverses.
    #[test]
    fn held_d_turns_the_leash_one_way_without_spinning() {
        const MAX: f32 = 6.0;
        const MIN: f32 = 3.0;
        const STEP: f32 = 0.1;
        const DEAD_ZONE: f32 = 0.5;
        let fb = Vec2::Y;
        let mut yaw = 0.0_f32;
        let mut focus = Vec2::ZERO;
        let mut eye = focus + Vec2::new(yaw.sin(), yaw.cos()) * MAX;
        let mut pivot = focus;
        let mut first_sign = 0.0_f32;
        for i in 0..600 {
            // Camera forward is -(sin yaw, cos yaw) in bevy xz; right of a
            // forward (fx, fz) with Y up is (-fz, fx), here (cos yaw, -sin yaw).
            pivot += Vec2::new(yaw.cos(), -yaw.sin()) * STEP;
            focus = leash(focus, pivot, 0.0, DEAD_ZONE, Vec2::ZERO);
            eye = leash(eye, focus, MIN, MAX, fb);
            let v = eye - focus;
            let next = continuous_yaw(yaw, v.x.atan2(v.y));
            let d = next - yaw;
            assert!(
                d.abs() <= (STEP / MIN).atan() * 1.05,
                "step {i}: yaw jumped {d}"
            );
            if d != 0.0 {
                if first_sign == 0.0 {
                    first_sign = d.signum();
                } else {
                    assert_eq!(d.signum(), first_sign, "step {i}: the turn reversed");
                }
            }
            yaw = next;
        }
        assert!(first_sign != 0.0, "a held D must turn the camera");
    }

    /// Running straight away drags the eye straight behind: no turn.
    #[test]
    fn leash_run_away_keeps_the_yaw() {
        const DEAD_ZONE: f32 = 0.5;
        let yaw = 0.7_f32;
        let away = -Vec2::new(yaw.sin(), yaw.cos());
        let fb = Vec2::new(yaw.sin(), yaw.cos());
        let mut focus = Vec2::ZERO;
        let mut eye = focus + fb * 6.0;
        let mut pivot = focus;
        for _ in 0..300 {
            pivot += away * 0.1;
            focus = leash(focus, pivot, 0.0, DEAD_ZONE, Vec2::ZERO);
            eye = leash(eye, focus, 3.0, 6.0, fb);
        }
        let v = eye - focus;
        assert!((v.x.atan2(v.y) - yaw).abs() < 1e-4);
    }

    /// Same-zone reentry: a session that ended with a short eased boom (spring pulled in, or a
    /// Q/E catch still running) must not hand that history to the next session's fresh camera.
    #[test]
    fn same_zone_camera_respawn_discards_old_resolver_state() {
        use crate::view_native::{input, AppPhase};
        use bevy::state::app::StatesPlugin;
        use bevy::time::TimeUpdateStrategy;
        use kuluu_render::camera::{reset_camera_follow, spawn_camera, AnchorFollow};
        use kuluu_render::components::{InGameEntity, WorldEntity};
        const ZONE: u16 = 100;
        const TARGET_ID: u32 = 77;
        const TICK_HZ: f64 = 60.0;
        const EPSILON: f32 = 0.0001;
        const MANUAL_STEP: f32 = 0.04;
        const SHORT_HOLD: usize = 90;
        const LEASH_YALMS: f32 = 1.0;
        const LAUNCHER_HOLD: usize = 10;
        const SETTLE_FRAMES: usize = 60;
        const TURN_FRAMES: usize = 30;
        for spring in [false, true] {
            for lock_history in [false, true] {
                let mut app = App::new();
                app.add_plugins((MinimalPlugins, StatesPlugin))
                    .insert_resource(TimeUpdateStrategy::ManualDuration(
                        std::time::Duration::from_secs_f64(1.0 / TICK_HZ),
                    ))
                    .init_state::<AppPhase>()
                    .insert_resource(kuluu_render::GraphicsSettings {
                        camera_spring: spring,
                        camera_leash_yalms: LEASH_YALMS,
                        volumetric_fog: false,
                        ..default()
                    })
                    .insert_resource(CameraMode::Chase)
                    .init_resource::<SceneState>()
                    .init_resource::<ZoneCollisionBvh>()
                    .init_resource::<AnchorFollow>()
                    .init_resource::<kuluu_render::camera::CameraStepSmoothing>()
                    .init_resource::<kuluu_render::cutscene::CutsceneMode>()
                    .init_resource::<kuluu_render::lock_on::LockOn>()
                    .init_resource::<kuluu_render::Target>()
                    .init_resource::<kuluu_render::ViewFov>()
                    .init_resource::<kuluu_render::combat_stance::RestStance>()
                    .init_resource::<input::AutoRun>()
                    .add_systems(OnEnter(AppPhase::InGame), spawn_camera)
                    .add_systems(
                        OnExit(AppPhase::InGame),
                        (
                            |mut commands: Commands,
                             entities: Query<Entity, With<InGameEntity>>,
                             mut scene: ResMut<SceneState>,
                             mut bvh: ResMut<ZoneCollisionBvh>| {
                                for entity in &entities {
                                    commands.entity(entity).try_despawn();
                                }
                                *scene = SceneState::default();
                                *bvh = ZoneCollisionBvh::default();
                            },
                            reset_camera_follow,
                        )
                            .chain(),
                    )
                    .add_systems(
                        Update,
                        (
                            input::reset_interaction_flags_on_zone_change,
                            resolve_camera,
                        )
                            .chain()
                            .run_if(in_state(AppPhase::InGame)),
                    );
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .zone_id = Some(ZONE);
                app.world_mut()
                    .spawn((InGameEntity, IsSelf, Transform::default()));
                app.world_mut().spawn((
                    InGameEntity,
                    WorldEntity {
                        id: TARGET_ID,
                        act_index: 0,
                        kind: kuluu_snapshot::EntityKind::Mob,
                    },
                    Transform::from_xyz(3.0, 0.0, 4.0),
                ));
                app.world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(AppPhase::InGame);
                app.update();
                let mut camera_query = app
                    .world_mut()
                    .query_filtered::<(Entity, &Transform), With<OperatorCamera>>();
                let (old_camera, transform) = camera_query.single(app.world()).unwrap();
                let initial_eye = transform.translation;
                app.world_mut().resource_mut::<ChaseCamera>().distance = ChaseCamera::DIST_MIN;
                for _ in 0..SHORT_HOLD {
                    app.update();
                }
                for _ in 0..TURN_FRAMES {
                    app.world_mut().resource_mut::<ChaseCamera>().yaw += MANUAL_STEP;
                    app.update();
                }
                if lock_history {
                    app.world_mut()
                        .resource_mut::<kuluu_render::lock_on::LockOn>()
                        .target_id = Some(TARGET_ID);
                    for _ in 0..TURN_FRAMES {
                        app.update();
                    }
                    app.world_mut()
                        .resource_mut::<kuluu_render::lock_on::LockOn>()
                        .target_id = None;
                    for _ in 0..LAUNCHER_HOLD {
                        app.update();
                    }
                }
                app.world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(AppPhase::Launcher);
                app.update();
                assert!(app.world().get_entity(old_camera).is_err());
                for _ in 0..LAUNCHER_HOLD {
                    app.update();
                }
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .zone_id = Some(ZONE);
                app.world_mut()
                    .spawn((InGameEntity, IsSelf, Transform::default()));
                app.world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(AppPhase::InGame);
                app.update();
                let (new_camera, transform) = camera_query.single(app.world()).unwrap();
                assert_ne!(new_camera, old_camera);
                assert!((transform.translation - initial_eye).length() < EPSILON,
                    "spring={spring}, lock_history={lock_history}, initial={initial_eye:?}, reentry={:?}", transform.translation);
                for _ in 0..SETTLE_FRAMES {
                    app.update();
                }
                let (_, transform) = camera_query.single(app.world()).unwrap();
                assert!((transform.translation - initial_eye).length() < EPSILON);
            }
        }
    }

    /// A manual yaw request must move the camera by the requested amount under every
    /// `camera_spring` setting and then hold: a spring setting gates boom-distance easing,
    /// not the bearing (`.agents/skills/retail-observe/references/2026-10-07-camera-orbit-channels.md`).
    #[test]
    fn manual_orbit_preserves_direction_with_each_spring_setting() {
        const YAW_STEP: f32 = 0.1;
        const EPSILON: f32 = 0.0001;
        const TICK_HZ: f32 = 60.0;
        for spring in [false, true] {
            for step in [-YAW_STEP, YAW_STEP] {
                let mut app = App::new();
                app.init_resource::<Time>()
                    .insert_resource(CameraMode::Chase)
                    .insert_resource(kuluu_render::GraphicsSettings {
                        camera_spring: spring,
                        ..default()
                    })
                    .init_resource::<SceneState>()
                    .init_resource::<ZoneCollisionBvh>()
                    .init_resource::<kuluu_render::camera::CameraStepSmoothing>()
                    .init_resource::<kuluu_render::cutscene::CutsceneMode>()
                    .init_resource::<kuluu_render::lock_on::LockOn>()
                    .init_resource::<kuluu_render::ViewFov>()
                    .insert_resource(ChaseCamera {
                        yaw: 0.0,
                        synced_initial: true,
                        snap_to_anchor: true,
                        ..default()
                    })
                    .add_systems(Update, resolve_camera);
                app.world_mut().spawn((IsSelf, Transform::default()));
                let camera = app
                    .world_mut()
                    .spawn((OperatorCamera, Transform::default()))
                    .id();
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(1.0 / TICK_HZ));
                // The snapped focus rises from the feet before the camera holds.
                for _ in 0..60 {
                    app.world_mut().run_schedule(Update);
                }
                let initial_yaw = app.world().resource::<ChaseCamera>().yaw;
                app.world_mut().resource_mut::<ChaseCamera>().yaw += step;
                app.world_mut().run_schedule(Update);
                let actual = app.world().resource::<ChaseCamera>().yaw - initial_yaw;
                assert!(
                    (actual - step).abs() < EPSILON,
                    "spring={spring}, requested={step}, actual={actual}"
                );
                let eye = app.world().get::<Transform>(camera).unwrap().translation;
                for _ in 0..10 {
                    app.world_mut().run_schedule(Update);
                }
                assert!(
                    (app.world().resource::<ChaseCamera>().yaw - initial_yaw - step).abs()
                        < EPSILON
                );
                assert!(
                    (app.world().get::<Transform>(camera).unwrap().translation - eye).length()
                        < EPSILON
                );
            }
        }
    }

    /// The server can place the player after the self actor appears; the eye
    /// must start behind the placed heading.
    #[test]
    fn the_initial_yaw_follows_the_heading_until_zone_entry() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(CameraMode::Chase)
            .init_resource::<kuluu_render::GraphicsSettings>()
            .init_resource::<SceneState>()
            .init_resource::<ZoneCollisionBvh>()
            .init_resource::<kuluu_render::camera::CameraStepSmoothing>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::lock_on::LockOn>()
            .init_resource::<kuluu_render::ViewFov>()
            .init_resource::<ChaseCamera>()
            .add_systems(Update, resolve_camera);
        app.world_mut().spawn((IsSelf, Transform::default()));
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        let enter = |app: &mut App, heading: u8, stage| {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.self_pos.heading = heading;
            state.snapshot.stage = stage;
            app.world_mut().run_schedule(Update);
            app.world().resource::<ChaseCamera>().yaw
        };
        use kuluu_snapshot::Stage;
        let near = |yaw: f32, heading: u8| (yaw - yaw_for_heading(heading)).abs() < 1e-4;
        assert!(near(enter(&mut app, 0, Stage::Zoning), 0));
        assert!(near(enter(&mut app, 192, Stage::InZone), 192));
        assert!(
            near(enter(&mut app, 64, Stage::InZone), 192),
            "a later heading leaves the eye alone"
        );
    }

    /// The behind-the-target case: a wide gap turns at the constant max rate,
    /// not the exponential's small first step.
    #[test]
    fn catch_step_uses_the_max_rate_from_a_wide_gap() {
        let want = 0.4;
        let yaw = want + std::f32::consts::FRAC_PI_2;
        let got = yaw + catch_step(want - yaw, 1.0 / 60.0);
        let expected = want + std::f32::consts::FRAC_PI_2
            - super::super::input::LOCK_CAM_MAX_TURN_RAD_PER_SEC / 60.0;
        assert!(
            (got - expected).abs() < 1e-5,
            "wide gap turns at the max rate, got {got} want {expected}"
        );
    }

    #[test]
    fn catch_step_lands_exactly_with_a_long_tick() {
        let want = 0.4;
        let got = want + 0.5 + catch_step(-0.5, 1.0);
        assert!(
            (continuous_yaw(want, got) - want).abs() < 1e-5,
            "a tick longer than the gap must land on the bearing, not overshoot"
        );
    }

    #[test]
    fn catch_step_settles_through_the_exponential_inside_the_arrival_gap() {
        let want = 0.4;
        let gap = super::super::input::LOCK_CAM_ARRIVAL_GAP_RAD * 0.5;
        let got = want + gap + catch_step(-gap, 1.0 / 60.0);
        let remaining = gap * (-(LOCK_TURN_RATE / 60.0)).exp();
        assert!(
            (continuous_yaw(want, got) - want - remaining).abs() < 1e-5,
            "inside the arrival gap the exponential settles in"
        );
    }

    /// The rig turns rigidly about the player: the focus keeps its offset
    /// from the player, the eye keeps its distance from the focus, and the
    /// eye-to-focus direction lands on the new yaw.
    #[test]
    fn a_manual_turn_rotates_the_rig_about_the_player() {
        let player = Vec2::new(10.0, -3.0);
        let focus = player + Vec2::new(0.4, 0.1);
        let yaw0 = 0.3_f32;
        let eye = focus + Vec2::new(yaw0.sin(), yaw0.cos()) * 5.0;
        for d in [0.05_f32, 0.5, -1.2, 3.0] {
            let f = rotate_about(focus, player, d);
            let e = rotate_about(eye, player, d);
            assert!(((f - player).length() - (focus - player).length()).abs() < 1e-5);
            assert!(((e - f).length() - 5.0).abs() < 1e-4);
            let v = e - f;
            let got = v.x.atan2(v.y);
            let want = yaw0 + d;
            let diff = (got - want + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            assert!(
                diff.abs() < 1e-4,
                "turn {d}: eye-to-focus yaw {got}, want {want}"
            );
        }
    }

    /// Many small turns add up to one big one: holding an arrow key does not
    /// drift the rig off the player.
    #[test]
    fn held_turn_does_not_drift_off_the_player() {
        let player = Vec2::new(0.0, 0.0);
        let mut focus = player + Vec2::new(0.45, 0.0);
        let r0 = (focus - player).length();
        for _ in 0..720 {
            focus = rotate_about(focus, player, std::f32::consts::TAU / 720.0);
        }
        assert!(((focus - player).length() - r0).abs() < 1e-3);
        assert!((focus - (player + Vec2::new(0.45, 0.0))).length() < 1e-2);
    }

    /// One 60 Hz frame per update, so the lock tests step the same time on any machine.
    const TEST_FRAME: std::time::Duration = std::time::Duration::from_micros(16_667);

    /// A chase app with the camera, the player at `player` and a mob (world id 7) at `target`.
    fn lock_app(camera_spring: bool, player: Vec3, target: Vec3) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(TEST_FRAME))
            .insert_resource(CameraMode::Chase)
            .insert_resource(kuluu_render::GraphicsSettings {
                camera_spring,
                ..Default::default()
            })
            .insert_resource(SceneState::default())
            .init_resource::<ZoneCollisionBvh>()
            .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .insert_resource(kuluu_render::lock_on::LockOn::default())
            .init_resource::<kuluu_render::ViewFov>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, resolve_camera);
        let me = app
            .world_mut()
            .spawn((IsSelf, Transform::from_translation(player)))
            .id();
        let cam = app
            .world_mut()
            .spawn((OperatorCamera, Transform::from_translation(Vec3::ZERO)))
            .id();
        app.world_mut().spawn((
            kuluu_render::components::WorldEntity {
                id: 7,
                act_index: 0,
                kind: kuluu_snapshot::EntityKind::Mob,
            },
            Transform::from_translation(target),
        ));
        (app, me, cam)
    }

    fn lock(app: &mut App, on: bool) {
        app.world_mut()
            .resource_mut::<kuluu_render::lock_on::LockOn>()
            .target_id = on.then_some(7);
    }

    fn camera_of(app: &App, cam: Entity) -> Transform {
        *app.world().entity(cam).get::<Transform>().unwrap()
    }

    /// How far off the line from the target through the player the camera looks back at itself.
    fn angle_off_the_line(cam: &Transform, player: Vec3, target: Vec3) -> f32 {
        (-*cam.forward()).angle_between(player - target)
    }

    /// H with the target off to the side of the free camera: the first locked frame turns the eye in to
    /// about the lock cone's edge, on the side it was already on, and it stays off the line on that side
    /// once the look point has slid to the midpoint. Without a model the camera points fall back to the
    /// anchor height on both actors.
    #[test]
    fn a_lock_turns_the_eye_in_to_the_cone_on_its_own_side() {
        let player = Vec3::new(0.0, 1.0, 0.0);
        let (mut app, _me, cam) = lock_app(false, player, Vec3::new(0.0, 1.0, 50.0));
        for _ in 0..10 {
            app.update();
        }
        // Put the target square to the camera's side: the free eye sits a quarter turn off the line.
        let eye = camera_of(&app, cam).translation;
        let back = Vec3::new(eye.x - player.x, 0.0, eye.z - player.z).normalize();
        let target = player + Vec3::new(back.z, 0.0, -back.x) * 5.0;
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Transform, With<kuluu_render::components::WorldEntity>>();
        for mut t in q.iter_mut(app.world_mut()) {
            t.translation = target;
        }
        let half = super::super::locked_camera::lock_frame(
            (player - target).length(),
            kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
        )
        .half_angle;
        let start = angle_off_the_line(&camera_of(&app, cam), player, target);
        lock(&mut app, true);
        app.update();
        let first = angle_off_the_line(&camera_of(&app, cam), player, target);
        assert!(
            first < half + 0.1 && start > half + 0.5,
            "the first locked frame turns the eye in to the cone: {} deg from {} deg against {} deg",
            first.to_degrees(),
            start.to_degrees(),
            half.to_degrees()
        );
        for _ in 0..240 {
            app.update();
        }
        let view = camera_of(&app, cam);
        let off = angle_off_the_line(&view, player, target);
        assert!(
            off > half * 0.5 && off <= half + 1e-3,
            "settled off the line inside the cone: {} deg against {} deg",
            off.to_degrees(),
            half.to_degrees()
        );
        assert!(
            (view.translation - player).dot(back) > 0.0,
            "on the side the camera started on, not swung through the target"
        );
    }

    /// H with the free camera square behind the player and the target straight ahead, a hair to the
    /// camera's left: the eye starts inside the lock cone, so the lock leaves it behind the player
    /// instead of swinging it out to the cone's edge.
    #[test]
    fn a_lock_from_behind_stays_behind_the_player() {
        let player = Vec3::new(0.0, 1.0, 0.0);
        let (mut app, _me, cam) = lock_app(false, player, Vec3::new(0.0, 1.0, 50.0));
        for _ in 0..10 {
            app.update();
        }
        let eye = camera_of(&app, cam).translation;
        let back = Vec3::new(eye.x - player.x, 0.0, eye.z - player.z).normalize();
        let left = Vec3::new(-back.z, 0.0, back.x);
        let target = player - back * 5.0 + left * 0.1;
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Transform, With<kuluu_render::components::WorldEntity>>();
        for mut t in q.iter_mut(app.world_mut()) {
            t.translation = target;
        }
        let half = super::super::locked_camera::lock_frame(
            (player - target).length(),
            kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
        )
        .half_angle;
        lock(&mut app, true);
        for _ in 0..240 {
            app.update();
        }
        let view = camera_of(&app, cam);
        let off = angle_off_the_line(&view, player, target);
        assert!(
            off < half * 0.5,
            "settled near the line: {} deg against {} deg, {:?}",
            off.to_degrees(),
            half.to_degrees(),
            view.translation
        );
    }

    /// Circling a locked target, every frame keeps the eye inside the cone round the line from the
    /// target through the player.
    #[test]
    fn circling_a_locked_target_holds_the_cone() {
        const RADIUS: f32 = 5.0;
        let target = Vec3::new(0.0, 1.0, 0.0);
        let at = |angle: f32| target + Vec3::new(RADIUS * angle.sin(), 0.0, RADIUS * angle.cos());
        let (mut app, me, cam) = lock_app(true, at(0.0), target);
        for _ in 0..10 {
            app.update();
        }
        lock(&mut app, true);
        for _ in 0..240 {
            app.update();
        }
        let half = super::super::locked_camera::lock_frame(
            RADIUS,
            kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
        )
        .half_angle;
        // The locked side step: 3.75 y/s round the circle.
        let rate = 3.75 / RADIUS;
        let t0 = app.world().resource::<Time>().elapsed_secs();
        let mut elapsed = 0.0;
        while elapsed < 4.0 {
            app.update();
            elapsed = app.world().resource::<Time>().elapsed_secs() - t0;
            let player = at(rate * elapsed);
            app.world_mut()
                .entity_mut(me)
                .get_mut::<Transform>()
                .unwrap()
                .translation = player;
            let view = camera_of(&app, cam);
            assert!(
                angle_off_the_line(&view, player, target) <= half + 0.05,
                "{elapsed:.2}s: the eye left the cone"
            );
        }
    }

    /// A wider menu FOV widens the locked view instead of pulling the eye in to cancel it: the lock holds
    /// the eye exactly where it holds it at the menu's retail FOV, and the wider projection shows more.
    #[test]
    fn a_wider_menu_fov_widens_the_lock_instead_of_closing_in() {
        const WIDE_MENU_FOV: f32 = 80.0;
        let player = Vec3::new(0.0, 1.0, 0.0);
        let target = Vec3::new(5.0, 1.0, 2.0);
        let settled_eye = |menu_fov: Option<f32>| {
            let (mut app, _me, cam) = lock_app(true, player, target);
            if let Some(fov) = menu_fov {
                app.world_mut()
                    .resource_mut::<kuluu_render::GraphicsSettings>()
                    .fov_deg = fov;
                app.world_mut()
                    .resource_mut::<kuluu_render::ViewFov>()
                    .focal_length = kuluu_render::ViewFov::focal_for_deg(fov);
            }
            for _ in 0..10 {
                app.update();
            }
            lock(&mut app, true);
            for _ in 0..240 {
                app.update();
            }
            camera_of(&app, cam).translation
        };
        let retail = settled_eye(None);
        let wide = settled_eye(Some(WIDE_MENU_FOV));
        assert!(
            (wide - retail).length() < 1e-3,
            "the wide menu FOV moved the locked eye: {retail:?} -> {wide:?}"
        );
    }

    /// Lock release: the free eye starts at the locked eye and stays there while the player stands, and
    /// the yaw keeps the locked bearing, as the reference's one camera does.
    #[test]
    fn lock_release_keeps_the_locked_eye_and_bearing() {
        let player = Vec3::new(0.0, 1.0, 0.0);
        let (mut app, _me, cam) = lock_app(false, player, Vec3::new(5.0, 1.0, 0.0));
        // The free camera places the eye first, as it has before any lock in play.
        for _ in 0..10 {
            app.update();
        }
        let eye_free = camera_of(&app, cam).translation;
        lock(&mut app, true);
        for _ in 0..240 {
            app.update();
        }
        let eye_locked = camera_of(&app, cam).translation;
        let yaw_locked = app.world().resource::<ChaseCamera>().yaw;
        assert!(
            (eye_locked - eye_free).length() > 0.5,
            "the lock moved the eye: {eye_free:?} -> {eye_locked:?}"
        );

        lock(&mut app, false);
        for _ in 0..240 {
            app.update();
        }
        let eye_released = camera_of(&app, cam).translation;
        assert!(
            (eye_released - eye_locked).length() < 0.03,
            "the released eye stays at the locked eye: {eye_locked:?} -> {eye_released:?}"
        );
        let yaw = app.world().resource::<ChaseCamera>().yaw;
        assert!(
            (continuous_yaw(yaw_locked, yaw) - yaw_locked).abs() < 0.01,
            "the released yaw keeps the locked bearing: {yaw_locked} -> {yaw}"
        );
    }

    /// The reference's return from first person, replayed per frame. The eye holds at the
    /// first-person spot while the look point eases from 5 yalms along the view back to the
    /// player. The band then carries the eye out to its resting offset.
    #[test]
    fn first_person_return_matches_the_reference_free_camera() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("testdata/reference_first_person_return.json"))
                .unwrap();
        let rows = fixture["samples"].as_array().unwrap();
        let first_free = fixture["first_free_frame"].as_u64().unwrap() as usize;
        let rise = fixture["pivot_rise"].as_f64().unwrap() as f32;
        let channel = |row: &serde_json::Value, key: &str| row[key].as_f64().unwrap() as f32;
        let (mut app, _me, cam) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
        // The reference ran two ticks a frame.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 30.0),
        ));
        app.update();
        let anchor = third_person_anchor_y(None);
        // The player faces +Z, and first person stands the eye behind the body, looking ahead.
        let eye = Vec3::new(
            0.0,
            anchor + channel(&rows[0], "height") - rise,
            -channel(&rows[0], "offset"),
        );
        *app.world_mut().get_mut::<Transform>(cam).unwrap() = Transform::from_translation(eye)
            .looking_to(Vec3::new(0.0, channel(&rows[0], "slope"), 1.0), Vec3::Y);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        for _ in 1..first_free {
            app.update();
        }
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        for (frame, row) in rows.iter().enumerate().skip(first_free) {
            app.update();
            let view = camera_of(&app, cam);
            let offset = view.translation.xz().length();
            let height = view.translation.y - anchor + rise;
            let forward = view.forward();
            let pitch = forward.y.atan2(forward.xz().length());
            let expected_pitch = channel(row, "slope").atan();
            assert!(
                (offset - channel(row, "offset")).abs() < 0.03
                    && (height - channel(row, "height")).abs() < 0.03,
                "frame {frame}: eye offset {offset}, height {height}; reference {row}"
            );
            assert!(
                (pitch - expected_pitch).abs() < 0.005,
                "frame {frame}: view pitch {pitch}, reference {expected_pitch}"
            );
        }
    }

    /// A wall behind the player cuts the return short: the band carries the eye out from the
    /// first-person spot, and the pull-in stops it in front of the wall, where it settles. The
    /// reference did the same with its back to a shed at Selbina.
    #[test]
    fn first_person_return_settles_in_front_of_a_wall_behind_the_player() {
        const WALL_Z: f32 = -2.0;
        let rest_offset = |wall: bool| {
            let (mut app, _me, cam) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
            if wall {
                app.insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
                    vec![
                        [
                            Vec3::new(-50.0, -50.0, WALL_Z),
                            Vec3::new(50.0, -50.0, WALL_Z),
                            Vec3::new(-50.0, 50.0, WALL_Z),
                        ],
                        [
                            Vec3::new(50.0, -50.0, WALL_Z),
                            Vec3::new(50.0, 50.0, WALL_Z),
                            Vec3::new(-50.0, 50.0, WALL_Z),
                        ],
                    ],
                ))));
            }
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ));
            app.update();
            let eye = Vec3::new(0.0, third_person_anchor_y(None) + 0.5, -0.5);
            *app.world_mut().get_mut::<Transform>(cam).unwrap() =
                Transform::from_translation(eye).looking_to(Vec3::Z, Vec3::Y);
            *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
            app.update();
            *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
            let mut last = eye;
            for frame in 0..90 {
                app.update();
                last = camera_of(&app, cam).translation;
                assert!(
                    !wall || last.z > WALL_Z,
                    "frame {frame}: the eye {last} passed the wall"
                );
            }
            app.update();
            let settled = camera_of(&app, cam).translation;
            assert!(
                settled.distance(last) < 1e-3,
                "wall {wall}: the eye still moves at {settled}"
            );
            settled.xz().length()
        };
        let open = rest_offset(false);
        let walled = rest_offset(true);
        assert!(
            walled < open - 0.5 && walled < -WALL_Z,
            "the wall stops the eye at {walled}; open rest {open}"
        );
    }

    /// A zone or warp snap that arrives as first person ends drops the return: the eye lands on the
    /// boom behind the player that frame instead of holding at the first-person spot.
    #[test]
    fn a_snap_as_first_person_ends_skips_the_return() {
        let (mut app, _me, cam) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
        app.update();
        let eye = Vec3::new(0.0, third_person_anchor_y(None) + 0.5, -0.5);
        *app.world_mut().get_mut::<Transform>(cam).unwrap() =
            Transform::from_translation(eye).looking_to(Vec3::Z, Vec3::Y);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        app.update();
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
        app.update();
        let landed = camera_of(&app, cam).translation;
        let boom = app.world().resource::<ChaseCamera>().distance;
        assert!(
            landed.xz().length() > boom * 0.5,
            "the snapped eye sits on the boom, not the first-person spot: {landed}"
        );
        app.update();
        // The focus still rises from the feet, so only the eye's ground position is held.
        assert!(
            camera_of(&app, cam).translation.xz().distance(landed.xz()) < 0.05,
            "no return follows the snap"
        );
    }

    /// The input system's Q/E turn: yaw the camera now owes.
    fn owe(app: &mut App, turn: f32) {
        app.world_mut().resource_mut::<ChaseCamera>().turn_owed += turn;
    }

    /// A Q/E turn the camera owes swings the whole rig round the player, with the spring on or off: the
    /// first frame pays only part of it, so the camera trails the body, and then it lands exactly on the
    /// turn with the eye at its own distance and height.
    #[test]
    fn an_owed_rotate_turn_swings_the_rig_round_the_player_and_settles() {
        const TURN: f32 = 0.3;
        const SETTLE_FRAMES: usize = 60;
        let player = Vec3::new(0.0, 1.0, 0.0);
        let bearing =
            |t: &Transform| (t.translation.x - player.x).atan2(t.translation.z - player.z);
        let reach = |t: &Transform| {
            Vec2::new(t.translation.x - player.x, t.translation.z - player.z).length()
        };
        for spring in [true, false] {
            let (mut app, _me, cam) = lock_app(spring, player, Vec3::new(0.0, 1.0, 50.0));
            for _ in 0..10 {
                app.update();
            }
            let before = camera_of(&app, cam);
            let yaw_before = app.world().resource::<ChaseCamera>().yaw;
            owe(&mut app, TURN);
            app.update();
            let first = app.world().resource::<ChaseCamera>().yaw - yaw_before;
            assert!(
                first > 0.0 && first < TURN * 0.5,
                "spring {spring}: the first frame pays {first} rad of {TURN}"
            );
            for _ in 0..SETTLE_FRAMES {
                app.update();
            }
            let chase = app.world().resource::<ChaseCamera>();
            assert_eq!(chase.turn_owed, 0.0, "spring {spring}: the turn is paid");
            assert!(
                (chase.yaw - yaw_before - TURN).abs() < 1e-4,
                "spring {spring}: the camera turned {} rad, want {TURN}",
                chase.yaw - yaw_before
            );
            let after = camera_of(&app, cam);
            let swung = continuous_yaw(0.0, bearing(&after) - bearing(&before));
            assert!(
                (swung - TURN).abs() < 1e-4,
                "spring {spring}: the eye swung {swung} rad round the player, want {TURN}"
            );
            assert!(
                (reach(&after) - reach(&before)).abs() < 1e-4
                    && (after.translation.y - before.translation.y).abs() < 1e-4,
                "spring {spring}: the swing kept the eye's distance and height: {:?} -> {:?}",
                before.translation,
                after.translation
            );
        }
    }

    /// A lock, or the player turning the camera, takes it back from a Q/E turn it still owes.
    #[test]
    fn a_lock_or_a_manual_turn_drops_an_owed_rotate_turn() {
        const TURN: f32 = 1.0;
        const MANUAL_TURN: f32 = 0.1;
        let player = Vec3::new(0.0, 1.0, 0.0);
        let (mut app, _me, _cam) = lock_app(true, player, Vec3::new(5.0, 1.0, 2.0));
        for _ in 0..10 {
            app.update();
        }
        owe(&mut app, TURN);
        lock(&mut app, true);
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().turn_owed,
            0.0,
            "a lock takes the camera"
        );
        lock(&mut app, false);
        for _ in 0..120 {
            app.update();
        }
        owe(&mut app, TURN);
        app.world_mut().resource_mut::<ChaseCamera>().yaw += MANUAL_TURN;
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().turn_owed,
            0.0,
            "a manual turn takes the camera"
        );
    }
}
