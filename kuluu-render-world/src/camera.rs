use bevy::prelude::*;

pub use kuluu_render_actors::scene::third_person_anchor_y;
use kuluu_render_actors::scene::{BakedActor, StandingCameraLocator};
use kuluu_render_core::components::IsSelf;
pub use kuluu_render_core::coords::{heading_for_yaw, yaw_for_heading, yaw_for_server_heading};
use kuluu_render_core::graphics_settings::GraphicsSettings;
pub use kuluu_render_core::nameplate_locator::{
    anchor_bias_y, nameplate_anchor, plate_anchor, ANCHOR_MAX_SPAN, ANCHOR_SPAN_SCALE,
    FALLBACK_ACTOR_HEIGHT, MOUNTED_ANCHOR_RISE,
};
pub use kuluu_render_core::schedule_sets::CameraSet;
pub use kuluu_render_core::view_camera::{
    in_game, reference_projection_aspect, self_body_fade_system, CameraMode, OperatorCamera,
    SelfBodyFade, REFERENCE_ASPECT_FACTOR, WORLD_GIZMO_LAYER,
};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_effects::cutscene_camera::CutsceneCameraTasks;
pub use kuluu_render_gfx::graphics::operator_camera::build_operator_camera;

/// Vertical offset that the camera systems and the client's collision clamp subtract from the
/// anchor Y. Nothing sets it, so it stays 0. The first-person eye eases through
/// [`FirstPersonEyeFollow`] instead.
#[derive(Resource, Default)]
pub struct CameraStepSmoothing {
    pub offset: f32,
}

/// Rate-limited follow of the player position, used as the chase-camera anchor
/// instead of the raw player Transform. When the player starts moving the
/// anchor lags briefly (hesitates); each tick it moves toward the player at a
/// speed proportional to the gap (up to a cap). When the player stops, the
/// gap shrinks and the speed goes to zero — the anchor coasts in and stops
/// exactly on the player. No overshoot, no oscillation.
///
/// Not a spring: a spring's restoring force keeps momentum after target is
/// reached and produces bounce. Here velocity is DERIVED from the current
/// gap every tick, so hitting the target is a fixed point.
#[derive(Resource, Default)]
pub struct AnchorFollow {
    /// The smoothed anchor position (world space). None until first sample,
    /// then set to the player's position and updated each tick.
    pub pos: Option<Vec3>,
}

pub fn reset_camera_follow(
    mut follow: ResMut<AnchorFollow>,
    mut step: ResMut<CameraStepSmoothing>,
) {
    *follow = AnchorFollow::default();
    *step = CameraStepSmoothing::default();
}

const FIRST_PERSON_EYE_SCALE: f32 = 0.91;
// Preserve the previous loading fallback until missing-locator behavior is observed.
const FIRST_PERSON_FALLBACK_EYE_Y: f32 = 2.116;

pub fn first_person_default_pitch() -> f32 {
    -0.25_f32.atan2(5.0)
}

/// How far ahead of the first-person eye its look point sits along the view.
pub const FIRST_PERSON_LOOK_AHEAD: f32 = 5.0;

/// The share of its gap that each first-person follow stage keeps per 60 Hz tick
/// (docs/first-person-eye-trail-rule-implement-d433-w206-20261227.json).
const FIRST_PERSON_FOLLOW_KEEP: f32 = 0.875;
const FIRST_PERSON_TICKS_PER_SEC: f32 = 60.0;
/// The eye and the look point hold while this close to their targets.
const FIRST_PERSON_HOLD: f32 = 0.01;
/// The longest step the follow takes as one. A longer frame is split, so a slow client trails the
/// same path as one at this rate.
const FIRST_PERSON_STEPS_PER_SEC: f32 = 30.0;
/// How far a frame may run past one step before it is split, in steps.
const FIRST_PERSON_STEP_SLACK: f32 = 0.1;
const FIRST_PERSON_MAX_FRAME: f32 = 0.25;
/// A player this far from the drawn body was placed there, and the view lands at once.
const FIRST_PERSON_PLACEMENT_JUMP: f32 = 4.0;

/// Where the first-person look point is headed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FirstPersonLookGoal {
    /// This offset from where the eye is headed.
    Toward(Vec3),
    /// A world point.
    At(Vec3),
    /// The view turns by this much about the eye on this frame and follows nothing.
    Turn(Quat),
}

/// One ease step of a first-person follow point.
pub(crate) fn ease_first_person_point(point: Vec3, goal: Vec3, keep: f32) -> Vec3 {
    if point.distance(goal) > FIRST_PERSON_HOLD {
        goal + (point - goal) * keep
    } else {
        point
    }
}

/// The reference's two follow stages in first person: the drawn body trails the player, and the eye
/// and the look point each trail their targets on that body.
#[derive(Resource, Default, Debug, Clone)]
pub struct FirstPersonEyeFollow {
    /// The self actor, zone and zone generation the state belongs to.
    owner: Option<(Entity, Option<u16>, u64)>,
    /// [`ChaseCamera::snap_to_anchor`] on the last frame. First person leaves it set, so only its
    /// rise is a placement.
    snapped: bool,
    /// The player position on the last frame.
    player: Vec3,
    /// The first stage. It runs in third person too, as the reference's drawn body does.
    body: Option<Vec3>,
    /// The second stage's eye and look point, while first person owns the view.
    view: Option<(Vec3, Vec3)>,
    /// The first-person aim's goal for this frame. `None` looks along the chase angles.
    pub aim: Option<FirstPersonLookGoal>,
}

impl FirstPersonEyeFollow {
    /// The eye and the point it looks at, while first person owns the view.
    pub fn view(&self) -> Option<(Vec3, Vec3)> {
        self.view
    }

    fn place(&mut self) {
        self.body = None;
        self.view = None;
    }

    /// Steps both stages over `dt` seconds. `eye_offset` is the eye's place on the body. `riding`
    /// turns the first stage off, as the reference's ride flag does.
    fn advance(
        &mut self,
        player: Vec3,
        riding: bool,
        eye_offset: Vec3,
        goal: FirstPersonLookGoal,
        dt: f32,
    ) {
        let from = std::mem::replace(&mut self.player, player);
        let mut body = match self.body {
            Some(body) if player.distance(body) <= FIRST_PERSON_PLACEMENT_JUMP => body,
            _ => {
                self.body = Some(player);
                self.view = None;
                return;
            }
        };
        let dt = dt.min(FIRST_PERSON_MAX_FRAME);
        let steps = (dt * FIRST_PERSON_STEPS_PER_SEC - FIRST_PERSON_STEP_SLACK)
            .ceil()
            .max(1.0) as u32;
        let keep = FIRST_PERSON_FOLLOW_KEEP.powf(dt / steps as f32 * FIRST_PERSON_TICKS_PER_SEC);
        for step in 1..=steps {
            let sample = from.lerp(player, step as f32 / steps as f32);
            body = if riding {
                sample
            } else {
                sample + (body - sample) * keep
            };
            if let Some((eye, look)) = &mut self.view {
                let target = body + eye_offset;
                let next = ease_first_person_point(*eye, target, keep);
                *look = match goal {
                    FirstPersonLookGoal::Toward(offset) => {
                        ease_first_person_point(*look, target + offset, keep)
                    }
                    FirstPersonLookGoal::At(point) => ease_first_person_point(*look, point, keep),
                    FirstPersonLookGoal::Turn(_) => next + (*look - *eye),
                };
                *eye = next;
            }
        }
        if let (Some((eye, look)), FirstPersonLookGoal::Turn(turn)) = (&mut self.view, goal) {
            *look = *eye + turn * (*look - *eye);
        }
        self.body = Some(body);
    }
}

/// Whether the first-person view is still arriving from the view the switch inherited.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub enum FirstPersonEntry {
    /// First person has not rendered since the switch.
    #[default]
    Pending,
    /// The eye has not yet reached its target.
    Easing,
    /// The eye has arrived once.
    Done,
}

#[inline]
pub fn first_person_eye_y(locator: Option<&StandingCameraLocator>) -> f32 {
    locator
        .and_then(|locator| locator.rise)
        .map(|rise| rise * FIRST_PERSON_EYE_SCALE)
        .unwrap_or(FIRST_PERSON_FALLBACK_EYE_Y)
}

/// Eye placement follows the rendered body, independently of the viewing direction.
pub fn first_person_eye(
    body: &Transform,
    locator: Option<&StandingCameraLocator>,
    step_offset: f32,
) -> Vec3 {
    body.translation - body.rotation * Vec3::X * 0.5
        + Vec3::Y * (first_person_eye_y(locator) * body.scale.y - step_offset)
}

pub fn first_person_pose(
    body: &Transform,
    locator: Option<&StandingCameraLocator>,
    step_offset: f32,
    yaw: f32,
    pitch: f32,
) -> Transform {
    let eye = first_person_eye(body, locator, step_offset);
    let look = Vec3::new(
        -yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    Transform::from_translation(eye).looking_to(look, Vec3::Y)
}

pub fn configure_gizmo_render_layer(mut store: ResMut<bevy::gizmos::config::GizmoConfigStore>) {
    let (config, _) = store.config_mut::<bevy::gizmos::config::DefaultGizmoConfigGroup>();
    config.render_layers = bevy::camera::visibility::RenderLayers::layer(WORLD_GIZMO_LAYER);
}

#[derive(Resource)]
pub struct ChaseCamera {
    pub yaw: f32,

    pub pitch: f32,

    /// The eye's horizontal standoff from the anchor. Tilting keeps it and moves the eye's
    /// height instead, until [`Self::orbit_radius`] meets a limit.
    pub distance: f32,

    pub smoothing: f32,

    pub synced_initial: bool,

    /// Set on zone-in: the player teleported, so the next chase update places
    /// the eye directly behind them instead of smoothing across zones.
    pub snap_to_anchor: bool,

    /// Set with [`Self::snap_to_anchor`] when the server placed the player inside the loaded zone.
    /// The look point then rises for a frame before the camera meets any geometry, where a
    /// zone-in tests its pose first.
    pub snap_in_zone: bool,

    /// The horizontal step from the body back to the position the server gave, in Bevy x and z,
    /// after geometry there pushed the body aside. A [`Self::snap_in_zone`] seats on that position.
    pub seat_shift: Vec2,

    /// How far the body dropped from its placement seed onto the floor, in yalms. Negative after a
    /// zone-in seed under the floor, until the camera has tested that placement. A rig that
    /// seats with no history, on a [`Self::snap_to_anchor`] or during a zone-in, seats this far
    /// up, on the seed, as the reference does. The free eye then holds its height while the
    /// focus follows the body down. A new placement or leaving the zone clears it, and an arrival
    /// inside a zone-line box leaves it at zero (docs/charts/zone-arrival-floor.md).
    pub seat_rise: f32,

    /// A zone-in has seated the camera and its ground seed has not resolved: the body still stands
    /// on the sent point while the zone's collision loads. Every solve seats again meanwhile, so
    /// the load time does not move the rest (docs/charts/zone-arrival-floor.md).
    pub awaiting_floor: bool,

    /// Yaw a Q/E turn has given the camera that it has yet to swing through:
    /// the chase update pays it round the player at the lock-release catch,
    /// so the camera trails the turn a little and settles once the keys come
    /// up. A lock, a zone snap or a manual camera turn drops it.
    pub turn_owed: f32,

    /// The signed height axis the tilt keys or stick held on the latest input frame, positive
    /// raising the eye; zero when none moved the pitch. The terrain frames read it, so each one
    /// rises for its own time whichever input frames fell between them.
    pub tilt_axis: f32,

    /// Set by a harness camera request that names a pitch: the next chase update seats the eye on
    /// that pose instead of pricing the pitch change as a tilt, which lands a large jump short.
    /// Player input never sets it.
    pub seat_pose: bool,
}

impl ChaseCamera {
    /// The reference lowers its eye no further than this below the anchor on Selbina's flat ground.
    /// The floor is the terrain, not a constant: with zone collision, Kuluu's free eye meets the
    /// ground as the reference's does. This height bounds the orbit rig and a zone without collision.
    pub const EYE_FLOOR_BELOW_ANCHOR: f32 = 0.978;

    /// `-atan(EYE_FLOOR_BELOW_ANCHOR / MIN_XZ_STANDOFF)`: the eye on its floor at the minimum
    /// standoff, 18.05 degrees below level. Re-entering the chase view starts no lower.
    pub const FLOOR_PITCH: f32 = -0.3151;

    /// Retail's tilt has no lower bound either. Held past the floor, the eye meets the ground through
    /// the zone collision's terrain test and closes in along it. This bound only keeps the chase pitch
    /// short of vertical, as [`Self::PITCH_MAX`] does.
    pub const PITCH_MIN: f32 = -(std::f32::consts::FRAC_PI_2 - 0.05);

    /// Retail has no pitch clamp, because retail has no pitch: a tilt adds to the eye's height and the
    /// free eye's distance band pulls it back. Held up past the band's 6.0, the eye settles where the
    /// pull matches the tilt, about 67 degrees up at Selbina. This bound only keeps the chase pitch
    /// short of vertical, as [`Self::FP_PITCH_MAX`] does.
    pub const PITCH_MAX: f32 = std::f32::consts::FRAC_PI_2 - 0.05;

    pub const FP_PITCH_MIN: f32 = -std::f32::consts::FRAC_PI_2 + 0.05;

    pub const FP_PITCH_MAX: f32 = std::f32::consts::FRAC_PI_2 - 0.05;

    /// CameraManager.cpp CameraManager::UpdatePlayerFollowingCamera pushes an unobstructed eye back out whenever
    /// the 3D eye→target distance drops below 3.
    pub const DIST_MIN: f32 = 3.0;

    /// The same file:837-846 applies a second, independent floor to the
    /// *horizontal* separation — `(eye - target).MagnitudeXZ() < 3` is pushed
    /// straight back out in XZ, leaving the eye's Y untouched. It shares
    /// retail's literal with [`Self::DIST_MIN`] but is a different constraint:
    /// this one is what makes a tilted retail camera swing wide rather than
    /// climb over its target.
    pub const MIN_XZ_STANDOFF: f32 = 3.0;

    /// Retail's chase camera works in a much tighter band than a modern MMO's.
    /// Two references put the nominal radius at 6, and neither admits anything
    /// like a 20-yalm pull-back:
    ///
    /// - research/XIClient/src/XIClient/source/World/Camera/CameraManager.cpp CameraManager::UpdatePlayerFollowingCamera normalises the
    ///   orbit rate against it — `angle = 6.0f / eyeToTargetDistance * angle`.
    /// - Same file:822, the camera-follow easing changes regime above 6.
    ///
    /// The resting eye is nearer still: see [`Self::RESTING_STANDOFF`].
    ///
    /// This is load-bearing for camera collision, not just feel. Zone collision
    /// is authored coarsely — Lower Jeuno has ceiling over x=15.7 and none over
    /// x=17.7 — so a camera allowed 20 yalms out and ~19 up exits the building
    /// through gaps retail's camera never reaches (kuluu-64fh).
    pub const DIST_MAX: f32 = kuluu_render_core::view_camera::CHASE_DIST_MAX;

    pub const KEYBOARD_ZOOM_RATE: f32 = 10.0;

    /// The eye's distance from the anchor at the current pitch. The reference tilts by moving the
    /// eye's height at a fixed horizontal standoff, so a polar eye grows its radius with the tilt.
    /// Looking down, the radius stops at [`Self::DIST_MAX`] and the standoff then shrinks toward
    /// [`Self::MIN_XZ_STANDOFF`], past which the radius grows instead. Looking up, the eye stops at
    /// [`Self::EYE_FLOOR_BELOW_ANCHOR`] and the standoff shrinks instead, below
    /// [`Self::MIN_XZ_STANDOFF`] once past [`Self::FLOOR_PITCH`].
    pub fn orbit_radius(&self) -> f32 {
        Self::orbit_radius_at(self.distance, self.pitch)
    }

    /// [`Self::orbit_radius`] for an eye at `standoff` horizontally and `pitch`.
    pub fn orbit_radius_at(standoff: f32, pitch: f32) -> f32 {
        let cos_p = pitch.cos().abs().max(f32::EPSILON);
        let mut standoff = standoff;
        if pitch < 0.0 {
            standoff = standoff.min(Self::EYE_FLOOR_BELOW_ANCHOR / (-pitch).tan());
        }
        (standoff / cos_p)
            .max(Self::MIN_XZ_STANDOFF / cos_p)
            .clamp(Self::DIST_MIN, Self::DIST_MAX)
            .max(Self::MIN_XZ_STANDOFF / cos_p)
            .min(Self::floor_radius(pitch))
    }

    /// Up past [`Self::FLOOR_PITCH`], the radius that keeps the eye on its floor while it closes in.
    fn floor_radius(pitch: f32) -> f32 {
        if pitch < Self::FLOOR_PITCH {
            Self::EYE_FLOOR_BELOW_ANCHOR / (-pitch).sin()
        } else {
            f32::INFINITY
        }
    }
}

/// One camera axis's Config > Mouse/Cam. choice. `Normal` keeps the control's own direction;
/// `Inverted` reverses it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AxisSense {
    #[default]
    Normal,
    Inverted,
}

impl AxisSense {
    pub fn sign(self) -> f32 {
        match self {
            Self::Normal => 1.0,
            Self::Inverted => -1.0,
        }
    }
}

/// The Mouse/Cam. camera axis choices, read by the keyboard camera keys, the pad right stick and
/// the mouse drag in each view. Under third-person `Normal`, the left key turns the view right and
/// the up key tilts it down; a drag right or down does the same. The stick acts as the keys: right
/// as the right key, up as the up key. The reference reverses an axis's keys, stick and drag
/// together when it is inverted. A fresh reference character starts with both third-person
/// axes inverted and both first-person axes normal.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraAxes {
    pub third_person_x: AxisSense,
    pub third_person_y: AxisSense,
    pub first_person_x: AxisSense,
    pub first_person_y: AxisSense,
}

impl Default for CameraAxes {
    fn default() -> Self {
        Self {
            third_person_x: AxisSense::Inverted,
            third_person_y: AxisSense::Inverted,
            first_person_x: AxisSense::Normal,
            first_person_y: AxisSense::Normal,
        }
    }
}

/// The Config > Mouse/Cam. Camera View choice. Under `Normal` only manual input and the eye's
/// distance band move the chase yaw. Under `ChaseCam`, the eye also swings toward the point behind
/// the character's facing ([`chase_swing_step`]).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraView {
    #[default]
    Normal,
    ChaseCam,
}

/// The share of its way to the point behind the character that the Chase Cam swing moves the eye
/// each 60 Hz tick (docs/chase-cam-follow-law-implement-d433-w16-20261225.json).
pub const CHASE_SWING_SHARE_PER_TICK: f32 = 0.025;

/// The swing does not act while the cosine between the eye's direction from the look point and the
/// direction behind the body is this or more: within `acos(0.99)` of behind.
pub const CHASE_SWING_BEHIND_DOT: f32 = 0.99;

/// The swing does not act while that cosine is this or less: more than `acos(-0.5)` from behind,
/// that is while the character faces the camera.
pub const CHASE_SWING_FACING_DOT: f32 = -0.5;

/// The horizontal move (x, z) that the Chase Cam swing gives the eye over `ticks` of at most one
/// 60 Hz tick: a share of the way to the point `reach` behind the body from the look point.
/// `behind` is the unit horizontal direction behind the body, and `reach` is the 3D distance from
/// the eye to `look` before the swing. Returns `None` outside the angle window. The eye's height
/// does not move, and nothing holds the eye at the window's edge.
pub fn chase_swing_step(
    eye: Vec3,
    look: Vec3,
    behind: Vec2,
    reach: f32,
    ticks: f32,
) -> Option<Vec2> {
    let ground = Vec2::new(eye.x, eye.z);
    let center = Vec2::new(look.x, look.z);
    let dot = behind.dot((ground - center).try_normalize()?);
    if dot <= CHASE_SWING_FACING_DOT || dot >= CHASE_SWING_BEHIND_DOT {
        return None;
    }
    Some((center + behind * reach - ground) * CHASE_SWING_SHARE_PER_TICK * ticks)
}

impl ChaseCamera {
    /// The reference seats its zone-in eye this far behind the anchor, horizontally.
    pub const RESTING_STANDOFF: f32 = 4.0;

    /// The same eye's height above the anchor: 20.56 degrees down at the standoff.
    pub const RESTING_RISE: f32 = 1.5;

    /// The polar pitch of the reference's zone-in eye.
    pub fn resting_pitch() -> f32 {
        Self::RESTING_RISE.atan2(Self::RESTING_STANDOFF)
    }

    /// The reference seats the zone-in eye this far behind the anchor after a room login.
    /// Measured in the own 1F Mog House and in the Feretory with five monster models.
    pub const ROOM_STANDOFF: f32 = 3.0;

    /// The room zone-in eye's height above the anchor: 18.43 degrees down at the standoff.
    pub const ROOM_RISE: f32 = 1.0;

    /// Seat the eye at the resting standoff and pitch with the bearing `yaw`, snapped: the pose
    /// of a server reposition and of an event's camera seat.
    pub fn seat_behind(&mut self, yaw: f32) {
        self.yaw = yaw;
        (self.distance, self.pitch) = Self::zone_in_seat(false);
        self.snap_to_anchor = true;
    }

    /// The zone-in eye's horizontal standoff and polar pitch. The login state of the zone-in
    /// packet selects it, not the zone id, model, race or job
    /// (docs/chase-camera-room-seat-rule-implement-084c-w172-20261224.json).
    pub fn zone_in_seat(room_login: bool) -> (f32, f32) {
        if room_login {
            (
                Self::ROOM_STANDOFF,
                Self::ROOM_RISE.atan2(Self::ROOM_STANDOFF),
            )
        } else {
            (Self::RESTING_STANDOFF, Self::resting_pitch())
        }
    }
}

impl Default for ChaseCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,

            pitch: Self::resting_pitch(),
            distance: Self::RESTING_STANDOFF,
            smoothing: 0.18,
            synced_initial: false,
            snap_to_anchor: false,
            snap_in_zone: false,
            seat_shift: Vec2::ZERO,
            seat_rise: 0.0,
            awaiting_floor: false,
            turn_owed: 0.0,
            tilt_axis: 0.0,
            seat_pose: false,
        }
    }
}

/// The operator camera's projection focal length — the live value the view zoom
/// (mouse wheel, PgUp/PgDn, `.`, `,`) integrates and [`apply_view_fov_system`] turns into the
/// vertical FOV it pushes each frame. Runtime-only: `GraphicsSettings::fov_deg` is the base it
/// re-seats from (in focal units), so a menu FOV change wins over a held zoom. Zooming the window (not the chase
/// distance) keeps world-space nameplate billboards constant on screen — their size derives from
/// `tan(fov/2)` (nameplate_billboard.rs), which is how retail's focal-driven projection behaves.
#[derive(Resource)]
pub struct ViewFov {
    /// Retail's camera-manager field of the same role (`cam+0x2F4`, read by its zoom integrator
    /// and by the projection build).
    pub focal_length: f32,
}

impl Default for ViewFov {
    fn default() -> Self {
        Self {
            focal_length: kuluu_render_core::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
        }
    }
}

/// Which way [`ViewFov::step`] moves the focal length, named after the two retail zoom-key slots
/// it comes from (device `0x3F` actions `0x4F` / `0x50`, `FFXiMain.dll retail-2026-09`
/// RVA `0x1F812` / `0x1F86A`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomArm {
    /// Lengthens the focal toward [`ViewFov::MAX_FOCAL`] — narrower fov, closer view.
    In,
    /// Shortens it toward [`ViewFov::MIN_FOCAL`] — wider fov, further view.
    Out,
}

impl ViewFov {
    /// The one rate retail's zoom has: focal units per `1/60 s` frame tick (`FFXiMain.dll
    /// retail-2026-09` `.rdata` RVA `0x32A3E8` = `6.0f`). Keys (RVA `0x1F82F`, `0x1F87F`) and both
    /// mouse-wheel arms (RVA `0x1F8D5`, `0x1F91D`) all apply exactly this same product — there is
    /// no separate wheel sensitivity, only a longer or shorter *duration* it runs for (M34).
    /// Because the tick counts elapsed frames, multiplying by it keeps the focal moving at
    /// 6 × 60 = **360 focal per second** at any refresh rate (`tick` is `delta_secs × 60`, M29).
    pub const FOCAL_STEP_PER_TICK: f32 = 6.0;

    /// `1/60 s` ticks the mouse-wheel accumulator owes per notch. Retail owes 2 game frames per
    /// notch (`FFXiMain.dll retail-2026-09` RVA `0x25E210`: `acc += notches * 2`, fed by the raw
    /// zDelta/120 at RVA `0x1DD8`), draining one per rendered frame (RVA `0x25E240`), and each frame
    /// moves the focal by `tick × 6`. Kuluu drains once per 60 Hz step, so a notch owes
    /// `2 frames × 2 ticks`, the length of a frame at the baseline reference's 30 FPS pacing. The
    /// paired trial at that pacing moved 24 focal per notch (kuluu-next-lg9.14). A 60 FPS retail
    /// frame would move 12; that pacing was not observed.
    pub const WHEEL_TICKS_PER_NOTCH: i32 = 4;

    /// Zoomed fully out (wide): focal clamp `242.0f` (`FFXiMain.dll retail-2026-09` `.rdata
    /// 0x32A3D4`, M17) ≈ 76.9°.
    pub const MIN_FOCAL: f32 = 242.0;

    /// Zoomed fully in (tight): focal clamp `900.0f` (`FFXiMain.dll retail-2026-09` `.rdata
    /// 0x32A3D8`, M17) ≈ 24.1°.
    pub const MAX_FOCAL: f32 = 900.0;

    /// The focal first person projects with, about 68.88°. The reference switches to it on the
    /// frame first person starts, before the eye moves, and goes back to the third-person zoom on
    /// the frame first person ends. Neither change eases.
    pub const FIRST_PERSON_FOCAL: f32 = 280.0;

    /// The projection's vertical fov, in degrees, for a focal length over retail's fixed
    /// projection half-height: `FOV = 2·atan(192/focal)` (M17/Q7 pass of the disassembly docs; the
    /// formula itself is [web]-tier — XIClient `CMoElem::VirtOt1`, and it is what
    /// `graphics_settings`' derived default already ships on).
    pub fn deg_for_focal(focal_length: f32) -> f32 {
        (2.0 * (kuluu_render_core::graphics_settings::RETAIL_PROJECTION_HALF_HEIGHT / focal_length)
            .atan())
        .to_degrees()
    }

    /// Inverse of [`Self::deg_for_focal`]: the focal length that gives `deg`, for re-seating the
    /// zoom on a menu FOV. Not clamped to the band — retail's clamps live in the key integration,
    /// and the menu row is product freedom beyond them.
    pub fn focal_for_deg(deg: f32) -> f32 {
        kuluu_render_core::graphics_settings::RETAIL_PROJECTION_HALF_HEIGHT
            / (deg.to_radians() * 0.5).tan()
    }

    /// The single zoom rate applied for one frame: `focal ± tick × 6.0` toward the arm's band end,
    /// returning the new focal and whether this frame hit that end (retail tests each bound with an
    /// x87 compare immediately after adding — `FFXiMain.dll retail-2026-09` RVA `0x1F83E` against
    /// `900.0`, `0x1F88E`/`0x1F92C` against `242.0` — and clamping the stored value, M34). Passing
    /// the elapsed frame count (M29: `delta_secs × 60`) reproduces retail's step exactly; one notch
    /// of the wheel is just this same call running for [`Self::WHEEL_TICKS_PER_NOTCH`] frames.
    pub fn step(focal_length: f32, tick_frames: f32, arm: ZoomArm) -> (f32, bool) {
        let step = Self::FOCAL_STEP_PER_TICK * tick_frames;
        match arm {
            ZoomArm::In => {
                let next = focal_length + step;
                if next >= Self::MAX_FOCAL {
                    (Self::MAX_FOCAL, true)
                } else {
                    (next, false)
                }
            }
            ZoomArm::Out => {
                let next = focal_length - step;
                if next <= Self::MIN_FOCAL {
                    (Self::MIN_FOCAL, true)
                } else {
                    (next, false)
                }
            }
        }
    }

    /// One frame of the both-zoom-keys-held path. Retail flags the pair (`[0x10456D84] = 1`, RVA
    /// `0x1F806`) and from then on, while the flag stands, eases toward neutral by a quarter of the
    /// remaining difference — `ease = (350 − focal) × 0.25` (`.rdata` RVAs `0x32A3DC`, `0x329CE4`) —
    /// unless that step has fallen inside one focal unit (`−1.0 < ease < 1.0`, `.rdata` RVAs
    /// `0x32A3F0`, `0x32961C`), when it stores exactly `350.0` and clears the flag (RVA
    /// `0x1F76E..0x1F7C1`). Returns the new focal and whether it settled, i.e. whether retail
    /// cleared its flag (`FFXiMain.dll retail-2026-09`, M34; this replaces the "unreachable ease"
    /// reading in the earlier M17 pass — the ease is ordinary behaviour for any real gap).
    pub fn ease_to_neutral(focal_length: f32) -> (f32, bool) {
        let neutral = kuluu_render_core::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH;
        let ease = (neutral - focal_length) * Self::NEUTRAL_EASE_FRACTION;
        if ease.abs() < Self::NEUTRAL_SNAP_BELOW_FOCAL {
            (neutral, true)
        } else {
            (focal_length + ease, false)
        }
    }

    /// Ease fraction of the remaining difference toward neutral, applied per frame on retail's
    /// both-keys path (`FFXiMain.dll retail-2026-09` `.rdata` RVA `0x329CE4`).
    const NEUTRAL_EASE_FRACTION: f32 = 0.25;

    /// The step below which retail stops easing and stores neutral exactly, in focal units — its two
    /// convergence compares bracket the ease at `.rdata` RVAs `0x32A3F0` and `0x32961C`
    /// (`FFXiMain.dll retail-2026-09`).
    const NEUTRAL_SNAP_BELOW_FOCAL: f32 = 1.0;

    /// The vertical fov in degrees that `focal_length` projects to.
    pub fn deg(&self) -> f32 {
        Self::deg_for_focal(self.focal_length)
    }
}

/// Retail's mouse-wheel zoom backlog: one signed tick count, `+= WHEEL_TICKS_PER_NOTCH × notches` as each
/// `WM_MOUSEWHEEL` arrives (`FFXiMain.dll retail-2026-09` RVA `0x1DD8` divides raw zDelta by 120 and
/// RVA `0x25E210` stores `acc += notches × 2` into `[0x1067A298]`), drained toward zero by one per
/// frame (RVA `0x25E240`, called once from the frame function at RVA `0x1295A` via thunk RVA
/// `0x25E0E0`), and cleared outright when a zoom arm hits a band end or a zoom key runs (RVA
/// `0x25E230`, called from RVAs `0x1F8A7`, `0x1F8FF`, `0x1F945`). Holding a wheel therefore buys
/// [`ViewFov::WHEEL_TICKS_PER_NOTCH`] frames of the same focal rate the keys use — retail has one
/// rate and two durations (M34).
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WheelZoom {
    /// Retail's `[0x1067A298]`: frames of zoom still owed, sign = direction.
    frames_owed: i32,
}

impl WheelZoom {
    /// Notches in — retail's wheel adder (`FFXiMain.dll retail-2026-09` RVA `0x25E210`).
    pub fn add_notches(&mut self, notches: i32) {
        self.frames_owed += ViewFov::WHEEL_TICKS_PER_NOTCH * notches;
    }

    /// The arm the owed frames drive — positive owes zoom-in (retail's `acc > 0` arm adds to the
    /// focal at RVA `0x1F8D5`), negative owes zoom-out (`acc < 0`, RVA `0x1F91D`).
    pub fn armed(&self) -> Option<ZoomArm> {
        match self.frames_owed {
            n if n > 0 => Some(ZoomArm::In),
            n if n < 0 => Some(ZoomArm::Out),
            _ => None,
        }
    }

    /// One frame's drain toward zero, exactly as retail's per-frame decrement does it (RVA
    /// `0x25E240`: `acc < 0 → acc + 1`, `acc > 0 → acc - 1`).
    pub fn drain_one(&mut self) {
        if self.frames_owed > 0 {
            self.frames_owed -= 1;
        } else if self.frames_owed < 0 {
            self.frames_owed += 1;
        }
    }

    /// Retail's clear (`acc = 0`, RVA `0x25E230`): a zoom key frame, or any arm reaching its band
    /// end, discards whatever the wheel still owed.
    pub fn clear(&mut self) {
        self.frames_owed = 0;
    }

    /// Frames still owed — for tests and for anything that wants to know a scroll is in flight.
    pub fn frames_owed(&self) -> i32 {
        self.frames_owed
    }
}

/// Pushes [`ViewFov`] into the operator camera's projection, or [`ViewFov::FIRST_PERSON_FOCAL`]
/// in first person; the third-person zoom stays stored for the return. Skipped while a running
/// event holds the camera: `cutscene_camera::apply_frame` owns that fov per frame (focal-driven)
/// and restores `settings.fov_deg` on release, so a zoom write would fight it mid-cutscene.
///
/// An event without that lock keeps the focal of its last route shot
/// ([`CutsceneCameraTasks::route_focal`]); the zoom stays stored for the event's end. The web
/// viewer plays no camera routes.
pub fn apply_view_fov_system(
    mut view_fov: ResMut<ViewFov>,
    settings: Res<GraphicsSettings>,
    mode: Res<CameraMode>,
    cutscene: Res<crate::cutscene::CutsceneMode>,
    #[cfg(not(target_arch = "wasm32"))] routes: Option<Res<CutsceneCameraTasks>>,
    mut last_base: Local<Option<f32>>,
    mut cam_q: Query<&mut Projection, With<OperatorCamera>>,
) {
    // First frame and any menu change of the base FOV re-seat the zoom on it (degrees to focal).
    if *last_base != Some(settings.fov_deg) {
        view_fov.focal_length = ViewFov::focal_for_deg(settings.fov_deg);
        *last_base = Some(settings.fov_deg);
    }
    if cutscene.camera_locked {
        return;
    }
    let Ok(mut proj) = cam_q.single_mut() else {
        return;
    };
    #[cfg(not(target_arch = "wasm32"))]
    let event_focal = routes
        .and_then(|routes| routes.route_focal())
        .filter(|_| cutscene.active);
    #[cfg(target_arch = "wasm32")]
    let event_focal = None;
    let focal = event_focal.unwrap_or(match *mode {
        CameraMode::FirstPerson => ViewFov::FIRST_PERSON_FOCAL,
        CameraMode::Chase => view_fov.focal_length,
    });
    if let Projection::Perspective(p) = &mut *proj {
        p.fov = ViewFov::deg_for_focal(focal).to_radians();
    }
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct CameraTransition {
    pub active: bool,

    pub t: f32,

    pub to_dist: f32,

    pub target_mode: CameraMode,

    pub saved_chase_dist: f32,
}

impl Default for CameraTransition {
    fn default() -> Self {
        Self {
            active: false,
            t: 0.0,
            to_dist: 0.0,
            target_mode: CameraMode::Chase,
            // What a first-person toggle restores to before the player has zoomed;
            // same value as the resting chase distance.
            saved_chase_dist: ChaseCamera::RESTING_STANDOFF,
        }
    }
}

impl CameraTransition {
    pub fn begin(&mut self, current_mode: CameraMode, current_dist: f32) {
        match current_mode {
            CameraMode::Chase => {
                self.saved_chase_dist = current_dist;
                self.to_dist = 0.0;
                self.target_mode = CameraMode::FirstPerson;
            }
            CameraMode::FirstPerson => {
                self.to_dist = self.saved_chase_dist;
                self.target_mode = CameraMode::Chase;
            }
        }
        self.active = true;
        self.t = 0.0;
    }
}

pub fn camera_transition_system(
    cutscene: Res<crate::cutscene::CutsceneMode>,
    mut transition: ResMut<CameraTransition>,
    mut mode: ResMut<CameraMode>,
    mut chase: ResMut<ChaseCamera>,
) {
    if cutscene.camera_locked || !transition.active {
        return;
    }

    // The switch is immediate both ways. Each camera eases in from the view it inherits: first
    // person through FirstPersonEntry, the free camera through its own follow.
    *mode = transition.target_mode;
    chase.distance = transition.to_dist;
    chase.pitch = match transition.target_mode {
        CameraMode::FirstPerson => first_person_default_pitch(),
        CameraMode::Chase => chase
            .pitch
            .clamp(ChaseCamera::FLOOR_PITCH, ChaseCamera::PITCH_MAX),
    };
    transition.t = 1.0;
    transition.active = false;
}

pub fn spawn_camera(
    mut commands: Commands,
    levers: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
) {
    build_operator_camera(&mut commands, &levers.effective(), None);

    commands.insert_resource(ChaseCamera::default());
    commands.init_resource::<CameraAxes>();
}

/// The one ordering of [`CameraSet`].
pub fn configure_camera_sets(app: &mut App) {
    app.configure_sets(
        Update,
        (
            CameraSet::Intent.before(CameraSet::Follow),
            CameraSet::Solve.before(CameraSet::FinalView),
        ),
    );
}

/// Owns the view state behind the camera policies, the [`CameraSet`] order, and what a view
/// change does to the lens and the player's own body. A host that omits it must provide the
/// state the camera systems read.
pub struct CameraViewPlugin;

impl Plugin for CameraViewPlugin {
    fn build(&self, app: &mut App) {
        configure_camera_sets(app);
        app.init_resource::<CameraStepSmoothing>()
            .init_resource::<AnchorFollow>()
            .init_resource::<FirstPersonEntry>()
            .init_resource::<SelfBodyFade>()
            .init_resource::<ViewFov>()
            // After the view switch, so the projection and the fade change on the switch frame
            // itself.
            .add_systems(
                Update,
                (
                    apply_view_fov_system,
                    self_body_fade_system.before(self_visibility_for_camera_mode_system),
                )
                    .after(camera_transition_system),
            )
            .add_systems(
                Update,
                self_visibility_for_camera_mode_system
                    .after(kuluu_render_actors::scene::sync_entities_system),
            );
    }
}

/// Places the viewer camera each frame: the chase view (on native, the
/// scheduling anchor that camera collision orders against), then the first
/// person view, after camera transitions and the self actor's visual yaw.
pub struct CameraPresentationPlugin;

impl Plugin for CameraPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FirstPersonEyeFollow>().add_systems(
            Update,
            (chase_camera_system, firstperson_camera_system)
                .chain()
                .in_set(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera)
                .in_set(CameraSet::Follow)
                .after(camera_transition_system)
                .after(kuluu_render_actors::scene::self_visual_yaw_system)
                .run_if(resource_exists::<kuluu_render_actors::scene::EntityMesh>),
        );
    }
}

/// Projects the operator camera with the reference horizontal aspect.
///
/// The [`Projection`] component keeps the window aspect, so its frustum stays a conservative
/// superset of the drawn view. Only the camera's computed `clip_from_view` changes. Bevy rewrites
/// that matrix whenever the projection or the target size changes, so this runs after it each
/// frame. Disable this plugin to draw with square pixels.
pub struct ReferenceProjectionAspectPlugin;

impl Plugin for ReferenceProjectionAspectPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            reference_projection_aspect_system.after(bevy::camera::CameraUpdateSystems),
        );
    }
}

/// The reference clip matrix for a perspective projection that Bevy has already sized to its
/// target.
pub fn reference_clip_from_view(
    perspective: &PerspectiveProjection,
    sub_view: Option<&bevy::camera::SubCameraView>,
) -> Mat4 {
    use bevy::camera::CameraProjection;
    let mut drawn = perspective.clone();
    drawn.aspect_ratio = reference_projection_aspect(perspective.aspect_ratio);
    match sub_view {
        Some(sub_view) => drawn.get_clip_from_view_for_sub(sub_view),
        None => drawn.get_clip_from_view(),
    }
}

/// Writes the reference clip matrix only when it differs, so `Camera` change ticks stay quiet on
/// frames where Bevy left the matrix alone.
pub fn reference_projection_aspect_system(
    mut cameras: Query<(&mut Camera, &Projection), With<OperatorCamera>>,
) {
    for (mut camera, projection) in &mut cameras {
        let Projection::Perspective(perspective) = projection else {
            continue;
        };
        let clip = reference_clip_from_view(perspective, camera.sub_camera_view.as_ref());
        if camera.computed.clip_from_view != clip {
            camera.computed.clip_from_view = clip;
        }
    }
}

/// Native camera collision owns the transform; this retains its shared
/// scheduling anchor.
#[cfg(not(target_arch = "wasm32"))]
pub fn chase_camera_system() {}

#[cfg(any(target_arch = "wasm32", test))]
pub fn snapshot_chase_camera_system(
    mode: Res<CameraMode>,
    mut chase: ResMut<ChaseCamera>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    q_self: Query<(&Transform, Option<&BakedActor>), (With<IsSelf>, Without<OperatorCamera>)>,
    mut q_cam: Query<&mut Transform, (With<OperatorCamera>, Without<IsSelf>)>,
) {
    if !matches!(*mode, CameraMode::Chase) {
        return;
    }

    let Ok((self_t, baked)) = q_self.single() else {
        return;
    };
    let Ok(mut cam_t) = q_cam.single_mut() else {
        return;
    };

    if !chase.synced_initial {
        chase.yaw = yaw_for_server_heading(state.snapshot.self_pos.heading);
        chase.synced_initial = true;
    }

    let cos_p = chase.pitch.cos();
    let sin_p = chase.pitch.sin();
    let yaw_dir = Vec3::new(chase.yaw.sin(), 0.0, chase.yaw.cos());

    let anchor_y = third_person_anchor_y(baked);
    let anchor = self_t.translation + Vec3::Y * anchor_y;
    let radius = chase.orbit_radius();
    let desired = anchor + yaw_dir * (radius * cos_p) + Vec3::Y * (radius * sin_p);

    if chase.snap_to_anchor {
        cam_t.translation = desired;
        chase.snap_to_anchor = false;
    } else {
        cam_t.translation = cam_t.translation.lerp(desired, chase.smoothing);
    }
    cam_t.look_at(anchor, Vec3::Y);
}

#[cfg(target_arch = "wasm32")]
pub use snapshot_chase_camera_system as chase_camera_system;

/// Places the first-person camera on [`FirstPersonEyeFollow`], the one owner of its eye and look
/// point. A switch seeds them from the inherited view, which the first first-person frame keeps.
/// With an aim goal it writes the eased view's angles back to [`ChaseCamera`].
pub fn firstperson_camera_system(
    mode: Res<CameraMode>,
    cutscene: Res<crate::cutscene::CutsceneMode>,
    mut chase: ResMut<ChaseCamera>,
    step: Res<CameraStepSmoothing>,
    time: Res<Time>,
    mut entry: ResMut<FirstPersonEntry>,
    mut follow: ResMut<FirstPersonEyeFollow>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    #[cfg(not(target_arch = "wasm32"))] lifts: Option<Res<crate::elevators::ZoneElevators>>,
    q_self: Query<
        (
            Entity,
            &Transform,
            Option<&StandingCameraLocator>,
            Option<&BakedActor>,
        ),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
    mut q_cam: Query<&mut Transform, (With<OperatorCamera>, Without<IsSelf>)>,
) {
    let first_person = matches!(*mode, CameraMode::FirstPerson);
    // An event camera owns the view, and first person resumes on its own pose afterwards.
    let owns = first_person && !cutscene.camera_locked;
    if !first_person {
        *entry = FirstPersonEntry::Pending;
    } else if !owns {
        *entry = FirstPersonEntry::Done;
    }
    if !owns {
        follow.view = None;
    }
    let Ok((entity, self_t, locator, baked)) = q_self.single() else {
        return;
    };
    let owner = (
        entity,
        scene.as_ref().and_then(|scene| scene.snapshot.zone_id),
        scene
            .as_ref()
            .map_or(0, |scene| scene.snapshot.zone_generation),
    );
    let placed = chase.snap_to_anchor && !follow.snapped;
    follow.snapped = chase.snap_to_anchor;
    if placed || follow.owner != Some(owner) {
        follow.owner = Some(owner);
        follow.place();
    }
    let player = self_t.translation;
    // The lift lookup takes wire coordinates, where z grows down.
    // The web viewer draws no lifts.
    #[cfg(target_arch = "wasm32")]
    let riding = false;
    #[cfg(not(target_arch = "wasm32"))]
    let riding = lifts
        .as_ref()
        .is_some_and(|lifts| lifts.in_shaft([player.x, -player.z, -player.y]));
    let on_body = Transform {
        translation: Vec3::ZERO,
        ..*self_t
    };
    let eye_offset = first_person_eye(&on_body, locator, step.offset);
    let along = first_person_pose(&on_body, locator, step.offset, chase.yaw, chase.pitch);
    let ahead = along.forward() * FIRST_PERSON_LOOK_AHEAD;
    let aim = follow.aim.filter(|_| owns);
    let goal = aim.unwrap_or(FirstPersonLookGoal::Toward(ahead));
    follow.advance(player, riding, eye_offset, goal, time.delta_secs());
    if !owns {
        return;
    }
    let Ok(mut cam_t) = q_cam.single_mut() else {
        return;
    };
    let target = follow.body.unwrap_or(player) + eye_offset;
    let (eye, look) = match follow.view {
        Some(view) => view,
        None if *entry == FirstPersonEntry::Pending && !chase.snap_to_anchor => {
            // The inherited view looked at the chase focus, which sits on the player's anchor at
            // rest: its look point is where the view ray passes the anchor.
            let eye = cam_t.translation;
            let forward = cam_t.forward();
            let anchor = player + Vec3::Y * (third_person_anchor_y(baked) - step.offset);
            let reach = (anchor - eye).dot(*forward);
            let reach = if reach > 0.0 {
                reach
            } else {
                FIRST_PERSON_LOOK_AHEAD
            };
            follow.view = Some((eye, eye + forward * reach));
            *entry = FirstPersonEntry::Easing;
            return;
        }
        None => {
            let look = match goal {
                FirstPersonLookGoal::Toward(offset) => target + offset,
                FirstPersonLookGoal::At(point) => point,
                FirstPersonLookGoal::Turn(turn) => target + turn * ahead,
            };
            follow.view = Some((target, look));
            *entry = FirstPersonEntry::Done;
            (target, look)
        }
    };
    if *entry != FirstPersonEntry::Done && eye.distance(target) <= FIRST_PERSON_HOLD {
        *entry = FirstPersonEntry::Done;
    }
    cam_t.translation = eye;
    if aim.is_some() {
        let direction = (look - eye).normalize_or_zero();
        if direction != Vec3::ZERO {
            chase.yaw = (-direction.x).atan2(-direction.z);
            chase.pitch = direction.y.clamp(-1.0, 1.0).asin();
            cam_t.look_to(direction, Vec3::Y);
        }
    } else if *entry == FirstPersonEntry::Done {
        cam_t.rotation = along.rotation;
    } else {
        cam_t.look_at(look, Vec3::Y);
    }
}

/// Hides the self body once its fade reaches zero, or while a running event's
/// ActorHide holds it (docs/monarch-linn-cs15-scene-camera-20261215.json).
pub fn self_visibility_for_camera_mode_system(
    fade: Res<SelfBodyFade>,
    mut q_self: Query<
        (
            &mut Visibility,
            Has<kuluu_render_effects::scheduler_runtime::CutsceneHidden>,
        ),
        With<IsSelf>,
    >,
) {
    for (mut vis, event_hidden) in q_self.iter_mut() {
        let want = if event_hidden || fade.opacity <= 0.0 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *vis != want {
            *vis = want;
        }
    }
}

pub fn toggle_camera_mode(mode: &mut CameraMode, chase: &mut ChaseCamera) {
    *mode = match *mode {
        CameraMode::Chase => {
            chase.pitch = first_person_default_pitch();
            CameraMode::FirstPerson
        }
        CameraMode::FirstPerson => {
            chase.pitch = chase
                .pitch
                .clamp(ChaseCamera::FLOOR_PITCH, ChaseCamera::PITCH_MAX);
            CameraMode::Chase
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::nameplate_locator::NameplateLocator;

    /// Reference eye rise after a 0.5 curb riser, per 30 Hz frame from the frame before the riser.
    /// The body rises 0.4183 then 0.0817 over the first two frames.
    const CURB_EYE_REFERENCE: [f32; 21] = [
        0.0, 0.0030, 0.0270, 0.0670, 0.1150, 0.1640, 0.2110, 0.2550, 0.2940, 0.3280, 0.3580,
        0.3830, 0.4040, 0.4220, 0.4370, 0.4490, 0.4590, 0.4670, 0.4730, 0.4790, 0.4830,
    ];

    /// Reference body rise on a 231 flight of 0.5 risers at run speed, per 30 Hz frame.
    const STAIR_FEET_REFERENCE: [f32; 136] = [
        0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000,
        0.4183, 0.5000, 0.5000, 0.5000, 0.5000, 0.5000, 0.9183, 1.0000, 1.0000, 1.0000, 1.0000,
        1.0000, 1.4183, 1.5000, 1.5000, 1.5000, 1.5000, 1.9183, 2.0000, 2.0000, 2.0000, 2.0000,
        2.0000, 2.4183, 2.5000, 2.5000, 2.5000, 2.5000, 2.5000, 2.9183, 3.0000, 3.0000, 3.0000,
        3.0000, 3.0000, 3.4183, 3.5000, 3.5000, 3.5000, 3.5000, 3.5000, 3.9183, 4.0000, 4.0000,
        4.0000, 4.0000, 4.0000, 4.4183, 4.5000, 4.5000, 4.5000, 4.5000, 4.5000, 4.9183, 5.0000,
        5.0000, 5.0000, 5.0000, 5.4183, 5.5000, 5.5000, 5.5000, 5.5000, 5.5000, 5.9183, 6.0000,
        6.0000, 6.0000, 6.0000, 6.0000, 6.4183, 6.5000, 6.5000, 6.5000, 6.5000, 6.5000, 6.9183,
        7.0000, 7.0000, 7.0000, 7.0000, 7.0000, 7.4183, 7.5000, 7.5000, 7.5000, 7.5000, 7.5000,
        7.9183, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000,
        8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000,
        8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000, 8.0000,
        8.0000, 8.0000, 8.0000, 8.0000,
    ];

    /// Reference first-person eye rise for [`STAIR_FEET_REFERENCE`].
    const STAIR_EYE_REFERENCE: [f32; 136] = [
        0.0000, 0.0002, 0.0004, 0.0005, 0.0006, 0.0007, 0.0007, 0.0008, 0.0008, 0.0008, 0.0008,
        0.0029, 0.0274, 0.0678, 0.1152, 0.1642, 0.2115, 0.2571, 0.3206, 0.3952, 0.4722, 0.5464,
        0.6149, 0.6783, 0.7565, 0.8433, 0.9303, 1.0126, 1.0898, 1.1810, 1.2795, 1.3768, 1.4682,
        1.5510, 1.6263, 1.7144, 1.8093, 1.9029, 1.9906, 2.0700, 2.1423, 2.2278, 2.3204, 2.4120,
        2.4981, 2.5762, 2.6473, 2.7318, 2.8236, 2.9146, 3.0002, 3.0778, 3.1487, 3.2329, 3.3245,
        3.4153, 3.5007, 3.5783, 3.6490, 3.7332, 3.8247, 3.9155, 4.0009, 4.0784, 4.1491, 4.2333,
        4.3248, 4.4155, 4.5009, 4.5805, 4.6736, 4.7736, 4.8722, 4.9645, 5.0481, 5.1241, 5.2127,
        5.3079, 5.4018, 5.4897, 5.5694, 5.6418, 5.7274, 5.8200, 5.9118, 5.9979, 6.0760, 6.1472,
        6.2317, 6.3236, 6.4146, 6.5001, 6.5778, 6.6486, 6.7329, 6.8245, 6.9153, 7.0007, 7.0783,
        7.1490, 7.2332, 7.3247, 7.4155, 7.5009, 7.5784, 7.6470, 7.7067, 7.7579, 7.8012, 7.8376,
        7.8678, 7.8929, 7.9135, 7.9304, 7.9442, 7.9554, 7.9644, 7.9718, 7.9776, 7.9824, 7.9862,
        7.9892, 7.9916, 7.9935, 7.9951, 7.9963, 7.9973, 7.9980, 7.9980, 7.9980, 7.9980, 7.9980,
        7.9980, 7.9980, 7.9980, 7.9980,
    ];

    /// The eye heights over `feet`, which reach the follow one 30 Hz frame after the trace
    /// recorded them.
    fn replay(feet: &[f32]) -> Vec<f32> {
        let at = |rise: f32| Vec3::Y * rise;
        let goal = FirstPersonLookGoal::Toward(Vec3::X);
        let mut follow = FirstPersonEyeFollow::default();
        follow.advance(at(feet[0]), false, Vec3::ZERO, goal, 0.0);
        follow.view = Some((at(feet[0]), at(feet[0]) + Vec3::X));
        (0..feet.len())
            .map(|frame| {
                let fed = at(feet[frame.saturating_sub(1)]);
                follow.advance(fed, false, Vec3::ZERO, goal, 1.0 / 30.0);
                follow.view.unwrap().0.y
            })
            .collect()
    }

    fn assert_replays(feet: &[f32], reference: &[f32]) {
        for (n, (got, want)) in replay(feet).iter().zip(reference).enumerate() {
            assert!(
                (got - want).abs() < 0.02,
                "frame {n}: eye {got} reference {want}"
            );
        }
    }

    #[test]
    fn first_person_eye_eases_a_curb_rise_like_the_reference() {
        let mut feet = vec![0.0, 0.4183];
        feet.resize(CURB_EYE_REFERENCE.len(), 0.5);
        assert_replays(&feet, &CURB_EYE_REFERENCE);
    }

    #[test]
    fn first_person_eye_climbs_a_stair_flight_like_the_reference() {
        assert_replays(&STAIR_FEET_REFERENCE, &STAIR_EYE_REFERENCE);
    }

    /// A settled first-person view over the body of [`entry_app`], facing +X.
    fn settled_app() -> (App, Entity, Entity) {
        let (mut app, body, cam) = entry_app(1.14, 1.65, Transform::default());
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        app.insert_resource(FirstPersonEntry::Done);
        step_frame(&mut app, 0.0);
        (app, body, cam)
    }

    /// Moves the body `speed` along its facing for one frame and returns how far the eye trails.
    fn run_frame(app: &mut App, body: Entity, cam: Entity, speed: f32, fps: f32) -> f32 {
        app.world_mut()
            .get_mut::<Transform>(body)
            .unwrap()
            .translation
            .x += speed / fps;
        step_frame(app, 1.0 / fps);
        trail(app, body, cam)
    }

    fn trail(app: &App, body: Entity, cam: Entity) -> f32 {
        app.world().get::<Transform>(body).unwrap().translation.x
            - app.world().get::<Transform>(cam).unwrap().translation.x
    }

    #[test]
    fn first_person_eye_trails_a_run_and_closes_on_release() {
        let (mut app, body, cam) = settled_app();
        assert!((trail(&app, body, cam) - 0.5).abs() < 0.01);
        let run: Vec<f32> = (0..90)
            .map(|_| run_frame(&mut app, body, cam, 5.0, 30.0))
            .collect();
        for (frame, want) in [
            (3, 0.928),
            (6, 1.215),
            (9, 1.387),
            (15, 1.534),
            (30, 1.587),
            (90, 1.589),
        ] {
            let got = run[frame - 1];
            assert!((got - want).abs() < 0.005, "frame {frame}: {got}");
        }
        let release: Vec<f32> = (0..36)
            .map(|_| run_frame(&mut app, body, cam, 0.0, 30.0))
            .collect();
        for (frame, want) in [(3, 1.160), (6, 0.874), (9, 0.702), (15, 0.555), (24, 0.509)] {
            let got = release[frame - 1];
            assert!((got - want).abs() < 0.005, "release {frame}: {got}");
        }
        assert!((0.5..=0.51).contains(&release[35]), "{}", release[35]);

        let walk = (0..90)
            .map(|_| run_frame(&mut app, body, cam, 2.5, 30.0))
            .last()
            .unwrap();
        assert!((walk - 1.044).abs() < 0.005, "{walk}");
    }

    #[test]
    fn first_person_trail_does_not_depend_on_the_frame_rate() {
        let path = |fps: f32| {
            let (mut app, body, cam) = settled_app();
            (1..=(fps * 2.0) as usize)
                .filter_map(|frame| {
                    let trail = run_frame(&mut app, body, cam, 5.0, fps);
                    (frame % (fps / 15.0) as usize == 0).then_some(trail)
                })
                .collect::<Vec<f32>>()
        };
        let base = path(30.0);
        for (slow, fast, want) in path(15.0)
            .into_iter()
            .zip(path(60.0))
            .zip(&base)
            .map(|((slow, fast), want)| (slow, fast, *want))
        {
            assert!((slow - want).abs() < 0.02, "15 FPS {slow} against {want}");
            assert!((fast - want).abs() < 0.085, "60 FPS {fast} against {want}");
        }
    }

    #[test]
    fn first_person_entry_on_the_run_joins_the_settled_trail() {
        let camera = Transform::from_xyz(-3.0, 2.2, 0.0).looking_at(Vec3::Y * 1.14, Vec3::Y);
        let (mut app, body, cam) = entry_app(1.14, 1.65, camera);
        for _ in 0..30 {
            run_frame(&mut app, body, cam, 5.0, 30.0);
        }
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        let mut last = 0.0;
        for _ in 0..60 {
            last = run_frame(&mut app, body, cam, 5.0, 30.0);
        }
        assert!((last - 1.589).abs() < 0.005, "{last}");
    }

    #[test]
    fn an_event_camera_gives_way_to_the_first_person_pose() {
        let (mut app, body, cam) = settled_app();
        app.world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .camera_locked = true;
        let shot = Transform::from_xyz(40.0, 9.0, 3.0);
        *app.world_mut().get_mut::<Transform>(cam).unwrap() = shot;
        step_frame(&mut app, 1.0 / 30.0);
        assert_eq!(*app.world().get::<Transform>(cam).unwrap(), shot);
        app.world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .camera_locked = false;
        step_frame(&mut app, 1.0 / 30.0);
        assert!((trail(&app, body, cam) - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_placement_lands_the_first_person_eye_at_once() {
        let (mut app, body, cam) = settled_app();
        for _ in 0..30 {
            run_frame(&mut app, body, cam, 5.0, 30.0);
        }
        app.world_mut()
            .get_mut::<Transform>(body)
            .unwrap()
            .translation
            .x += 20.0;
        step_frame(&mut app, 1.0 / 30.0);
        assert!((trail(&app, body, cam) - 0.5).abs() < 0.01);

        for _ in 0..30 {
            run_frame(&mut app, body, cam, 5.0, 30.0);
        }
        app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
        step_frame(&mut app, 1.0 / 30.0);
        assert!((trail(&app, body, cam) - 0.5).abs() < 0.01);
        // First person leaves the flag set, and the trail still forms under it.
        let run = (0..60)
            .map(|_| run_frame(&mut app, body, cam, 5.0, 30.0))
            .last()
            .unwrap();
        assert!((run - 1.589).abs() < 0.005, "{run}");
    }

    #[test]
    fn a_ride_turns_off_the_first_person_body_stage() {
        let mut follow = FirstPersonEyeFollow::default();
        let goal = FirstPersonLookGoal::Toward(Vec3::X);
        follow.advance(Vec3::ZERO, true, Vec3::ZERO, goal, 0.0);
        follow.view = Some((Vec3::ZERO, Vec3::X));
        for frame in 1..=60 {
            follow.advance(
                Vec3::Y * frame as f32 / 6.0,
                true,
                Vec3::ZERO,
                goal,
                1.0 / 30.0,
            );
        }
        let lag = 10.0 - follow.view.unwrap().0.y;
        assert!((lag - 0.544).abs() < 0.005, "{lag}");
    }

    #[test]
    fn first_person_pose_uses_body_facing_and_authored_rise() {
        let locator = StandingCameraLocator { rise: Some(1.81) };
        for heading in [0, 64, 128, 192] {
            let body = Transform::from_xyz(3.0, 4.0, 5.0)
                .with_rotation(kuluu_render_actors::scene::heading_to_quat(heading));
            let yaw = yaw_for_heading(heading);
            let pose = first_person_pose(
                &body,
                Some(&locator),
                0.1,
                yaw,
                first_person_default_pitch(),
            );
            let expected_eye = body.translation - body.rotation * Vec3::X * 0.5 + Vec3::Y * 1.5471;
            assert!((pose.translation - expected_eye).length() < 1e-5);
            let forward = *pose.forward();
            assert!((forward.y + 0.049937617).abs() < 1e-6);
            assert!(
                Vec3::new(forward.x, 0.0, forward.z)
                    .normalize()
                    .dot(body.rotation * Vec3::X)
                    > 0.99999
            );
            let turned = first_person_pose(&body, Some(&locator), 0.1, yaw + 0.7, 0.2);
            assert_eq!(turned.translation, pose.translation);
            assert!((turned.forward().y - 0.2_f32.sin()).abs() < 1e-6);
        }
    }

    #[test]
    fn first_person_height_uses_locator_scale_without_mesh_bounds() {
        let locator = StandingCameraLocator { rise: Some(1.68) };
        let body = Transform::from_scale(Vec3::splat(1.2));
        let eye = first_person_eye(&body, Some(&locator), 0.0);
        assert!((eye.y - 1.68 * 0.91 * 1.2).abs() < 1e-6);
        assert_eq!(first_person_eye_y(None), FIRST_PERSON_FALLBACK_EYE_Y);
        assert_eq!(
            first_person_eye_y(Some(&StandingCameraLocator::default())),
            FIRST_PERSON_FALLBACK_EYE_Y
        );
    }

    #[test]
    fn locked_cutscene_preserves_pose_in_first_person() {
        let mut app = App::new();
        app.insert_resource(CameraMode::FirstPerson)
            .init_resource::<ChaseCamera>()
            .init_resource::<CameraStepSmoothing>()
            .init_resource::<Time>()
            .init_resource::<FirstPersonEntry>()
            .init_resource::<FirstPersonEyeFollow>()
            .insert_resource(crate::cutscene::CutsceneMode::active_locked())
            .add_systems(Update, firstperson_camera_system);
        app.world_mut().spawn((IsSelf, Transform::default()));
        let authored_pose = Transform::from_translation(Vec3::X).looking_at(Vec3::ZERO, Vec3::Y);
        let camera = app.world_mut().spawn((OperatorCamera, authored_pose)).id();

        app.update();
        assert_eq!(
            *app.world().get::<Transform>(camera).unwrap(),
            authored_pose
        );

        app.world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .camera_locked = false;
        app.update();
        assert_ne!(
            *app.world().get::<Transform>(camera).unwrap(),
            authored_pose
        );
    }

    #[test]
    fn locked_cutscene_pauses_active_camera_transition() {
        let mut app = App::new();
        let chase = ChaseCamera::default();
        let distance = chase.distance;
        let mut transition = CameraTransition::default();
        transition.begin(CameraMode::Chase, distance);
        app.insert_resource(CameraMode::Chase)
            .insert_resource(chase)
            .insert_resource(transition)
            .insert_resource(crate::cutscene::CutsceneMode::active_locked())
            .add_systems(Update, camera_transition_system);

        app.update();
        assert_eq!(*app.world().resource::<CameraMode>(), CameraMode::Chase);
        assert_eq!(app.world().resource::<ChaseCamera>().distance, distance);
        assert_eq!(app.world().resource::<CameraTransition>().t, 0.0);
        assert!(app.world().resource::<CameraTransition>().active);

        app.world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .camera_locked = false;
        app.update();
        assert_eq!(
            *app.world().resource::<CameraMode>(),
            CameraMode::FirstPerson
        );
        assert!(!app.world().resource::<CameraTransition>().active);
    }

    #[test]
    fn leaving_first_person_restores_the_chase_at_once() {
        let mut app = App::new();
        let mut transition = CameraTransition {
            saved_chase_dist: 7.0,
            ..Default::default()
        };
        transition.begin(CameraMode::FirstPerson, 0.0);
        app.insert_resource(CameraMode::FirstPerson)
            .insert_resource(ChaseCamera {
                distance: 0.0,
                ..Default::default()
            })
            .insert_resource(transition)
            .init_resource::<crate::cutscene::CutsceneMode>()
            .add_systems(Update, camera_transition_system);

        app.update();
        assert_eq!(*app.world().resource::<CameraMode>(), CameraMode::Chase);
        assert_eq!(app.world().resource::<ChaseCamera>().distance, 7.0);
        assert!(!app.world().resource::<CameraTransition>().active);
    }

    /// A camera app with the self body at the origin facing +X, its anchor `anchor_rise` above the
    /// feet and its first-person eye `eye_rise` above them, and the camera at `camera`.
    fn entry_app(anchor_rise: f32, eye_rise: f32, camera: Transform) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.insert_resource(CameraMode::Chase)
            .insert_resource(ChaseCamera {
                yaw: yaw_for_heading(0),
                pitch: first_person_default_pitch(),
                ..Default::default()
            })
            .init_resource::<CameraStepSmoothing>()
            .init_resource::<Time>()
            .init_resource::<FirstPersonEntry>()
            .init_resource::<FirstPersonEyeFollow>()
            .init_resource::<SelfBodyFade>()
            .init_resource::<crate::cutscene::CutsceneMode>()
            .add_systems(
                Update,
                (
                    firstperson_camera_system,
                    self_body_fade_system,
                    self_visibility_for_camera_mode_system,
                )
                    .chain(),
            );
        let body = app
            .world_mut()
            .spawn((
                IsSelf,
                Transform::from_rotation(kuluu_render_actors::scene::heading_to_quat(0)),
                Visibility::Inherited,
                StandingCameraLocator {
                    rise: Some(eye_rise / FIRST_PERSON_EYE_SCALE),
                },
                BakedActor {
                    min_mesh_y: 0.0,
                    actor_height: anchor_rise / ANCHOR_SPAN_SCALE,
                    skeleton_span: Some(anchor_rise / ANCHOR_SPAN_SCALE),
                    riding_span: None,
                },
            ))
            .id();
        let cam = app.world_mut().spawn((OperatorCamera, camera)).id();
        (app, body, cam)
    }

    #[test]
    fn an_event_hide_keeps_the_self_body_hidden_until_released() {
        let (mut app, body, _) = entry_app(1.0, 1.5, Transform::from_xyz(0.0, 1.0, -3.0));
        app.world_mut()
            .entity_mut(body)
            .insert(kuluu_render_effects::scheduler_runtime::CutsceneHidden);
        step_frame(&mut app, 1.0 / 60.0);
        assert_eq!(
            app.world().get::<Visibility>(body),
            Some(&Visibility::Hidden)
        );
        app.world_mut()
            .entity_mut(body)
            .remove::<kuluu_render_effects::scheduler_runtime::CutsceneHidden>();
        step_frame(&mut app, 1.0 / 60.0);
        assert_eq!(
            app.world().get::<Visibility>(body),
            Some(&Visibility::Inherited)
        );
    }

    fn step_frame(app: &mut App, dt: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(dt));
        app.update();
    }

    #[test]
    fn first_person_entry_matches_the_reference_ease() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("testdata/reference_first_person_entry.json"))
                .unwrap();
        let rows = fixture["samples"].as_array().unwrap();
        let channel = |row: &serde_json::Value, key: &str| row[key].as_f64().unwrap() as f32;
        let anchor_rise = fixture["anchor_rise"].as_f64().unwrap() as f32;
        let last = rows.last().unwrap();
        // The chase view behind the body, looking at its anchor, as the capture starts.
        let facing = kuluu_render_actors::scene::heading_to_quat(0) * Vec3::X;
        let start = -facing * channel(&rows[0], "offset") + Vec3::Y * channel(&rows[0], "height");
        let camera = Transform::from_translation(start).looking_at(Vec3::Y * anchor_rise, Vec3::Y);
        let (mut app, body, cam) = entry_app(anchor_rise, channel(last, "height"), camera);
        step_frame(&mut app, 1.0 / 30.0);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;

        for (frame, row) in rows.iter().enumerate() {
            step_frame(&mut app, 1.0 / 30.0);
            let t = *app.world().get::<Transform>(cam).unwrap();
            let offset = Vec2::new(t.translation.x, t.translation.z).length();
            let pitch = t.forward().y.asin();
            assert!(
                (offset - channel(row, "offset")).abs() < 0.03
                    && (t.translation.y - channel(row, "height")).abs() < 0.03
                    && (pitch - channel(row, "pitch")).abs() < 0.005,
                "frame {frame}: offset {offset} height {} pitch {pitch} against {row}",
                t.translation.y
            );
            let shown = *app.world().get::<Visibility>(body).unwrap() == Visibility::Inherited;
            assert_eq!(shown, frame < 15, "frame {frame}");
        }
        assert_eq!(
            *app.world().resource::<FirstPersonEntry>(),
            FirstPersonEntry::Done
        );
    }

    #[test]
    fn self_body_fades_out_and_in_on_the_reference_curve() {
        let mut app = App::new();
        app.insert_resource(CameraMode::Chase)
            .init_resource::<Time>()
            .init_resource::<SelfBodyFade>()
            .add_systems(Update, self_body_fade_system);
        let curve = |app: &mut App, mode: CameraMode| {
            *app.world_mut().resource_mut::<CameraMode>() = mode;
            (0..18)
                .map(|_| {
                    step_frame(app, 1.0 / 30.0);
                    app.world().resource::<SelfBodyFade>().opacity
                })
                .collect::<Vec<f32>>()
        };
        step_frame(&mut app, 1.0 / 30.0);
        assert_eq!(app.world().resource::<SelfBodyFade>().opacity, 1.0);

        let out = curve(&mut app, CameraMode::FirstPerson);
        let back = curve(&mut app, CameraMode::Chase);
        for frame in 0..18 {
            let sixteenths = |n: usize| n.min(16) as f32 / 16.0;
            let want_out = if frame == 0 {
                1.0
            } else {
                1.0 - sixteenths(frame + 1)
            };
            assert!(
                (out[frame] - want_out).abs() < 1e-5,
                "out {frame}: {}",
                out[frame]
            );
            assert!(
                (back[frame] - sixteenths(frame)).abs() < 1e-5,
                "in {frame}: {}",
                back[frame]
            );
        }
    }

    #[test]
    fn first_person_entry_restarts_from_the_view_it_interrupts() {
        let camera = Transform::from_xyz(-3.0, 2.2, 0.0).looking_at(Vec3::Y * 1.14, Vec3::Y);
        let (mut app, _body, cam) = entry_app(1.14, 1.65, camera);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        step_frame(&mut app, 1.0 / 30.0);
        step_frame(&mut app, 1.0 / 30.0);
        let midway = app.world().get::<Transform>(cam).unwrap().translation;

        // Leaving first person mid-entry and coming back eases again from wherever the view is.
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        step_frame(&mut app, 1.0 / 30.0);
        assert_eq!(
            *app.world().resource::<FirstPersonEntry>(),
            FirstPersonEntry::Pending
        );
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        step_frame(&mut app, 1.0 / 30.0);
        assert_eq!(
            app.world().get::<Transform>(cam).unwrap().translation,
            midway
        );
        step_frame(&mut app, 1.0 / 30.0);
        let eased = app.world().get::<Transform>(cam).unwrap().translation;
        assert!(eased.distance(midway) > 0.1 && eased.x > midway.x);
    }

    fn locator_skeleton(bone: usize) -> ffxi_dat::skel::Skeleton {
        use ffxi_dat::{
            datid::DatId,
            skel::{standard_position::ABOVE_HEAD, JointReference, Skeleton},
        };
        Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: vec![
                JointReference {
                    index: bone,
                    rotation: [0.0; 3],
                    position_offset: [1.0, -3.5, 2.0]
                };
                ABOVE_HEAD + 1
            ],
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        }
    }

    #[test]
    fn nameplate_anchor_converts_dat_axes_and_ignores_facing() {
        let locator = NameplateLocator::from_skeleton(&locator_skeleton(0), 2.0);
        let model = Transform {
            translation: Vec3::new(10.0, 20.0, 30.0),
            rotation: Quat::from_rotation_y(1.0),
            scale: Vec3::new(2.0, 3.0, 4.0),
        };
        assert_eq!(
            nameplate_anchor(&model, Some(&locator), false),
            Some(Vec3::new(14.0, 41.0, 14.0))
        );
        let mounted = nameplate_anchor(&model, Some(&locator), true).unwrap();
        assert!((mounted.y - 48.8).abs() < 1e-5);
        let nonroot = NameplateLocator::from_skeleton(&locator_skeleton(1), 2.0);
        assert_eq!(
            nameplate_anchor(&model, Some(&nonroot), true),
            nameplate_anchor(&model, Some(&nonroot), false)
        );
    }

    #[test]
    fn joint_anchored_nameplate_turns_with_the_actor_heading() {
        let locator = NameplateLocator {
            offset: Some(Vec3::new(0.0, 2.0, 1.0)),
            root_attached: false,
            anchor_joint: Some(41),
            plate_reference: None,
            model_scale: 1.0,
            seat_shift: Vec3::ZERO,
            name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
        };
        let model = Transform {
            translation: Vec3::new(1.0, 0.0, 1.0),
            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            scale: Vec3::ONE,
        };
        let anchor = nameplate_anchor(&model, Some(&locator), false).unwrap();
        assert!(
            (anchor - Vec3::new(2.0, 2.0, 1.0)).length() < 1e-5,
            "{anchor:?}"
        );
    }

    #[test]
    fn snapshot_viewer_camera_follows_player_movement() {
        let mut app = App::new();
        app.init_resource::<CameraMode>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .insert_resource(ChaseCamera {
                smoothing: 1.0,
                ..default()
            })
            .add_systems(Update, snapshot_chase_camera_system);
        let player = app.world_mut().spawn((IsSelf, Transform::default())).id();
        let camera = app
            .world_mut()
            .spawn((OperatorCamera, Transform::default()))
            .id();
        app.update();
        let first = app.world().get::<Transform>(camera).unwrap().translation;
        let displacement = Vec3::new(1.0, 2.0, 3.0);
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = displacement;
        app.update();
        let second = app.world().get::<Transform>(camera).unwrap().translation;
        assert!((second - first - displacement).length() < 1e-5);
    }

    #[test]
    fn yaw_heading_roundtrip_cardinals() {
        for &h in &[0u8, 64, 128, 192] {
            let y = yaw_for_heading(h);
            let back = heading_for_yaw(y);
            assert_eq!(back, h, "roundtrip for heading {h}");
        }
    }

    #[test]
    fn toggle_camera_mode_mediates_pitch_at_boundaries() {
        let mut mode = CameraMode::Chase;
        let mut chase = ChaseCamera {
            pitch: 0.55,
            ..Default::default()
        };
        toggle_camera_mode(&mut mode, &mut chase);
        assert_eq!(mode, CameraMode::FirstPerson);
        assert_eq!(chase.pitch, first_person_default_pitch());

        chase.pitch = -0.7;
        toggle_camera_mode(&mut mode, &mut chase);
        assert_eq!(mode, CameraMode::Chase);
        assert_eq!(
            chase.pitch,
            ChaseCamera::FLOOR_PITCH,
            "Chase re-entry clamps pitch up to the floor"
        );

        toggle_camera_mode(&mut mode, &mut chase);
        assert_eq!(chase.pitch, first_person_default_pitch());
        chase.pitch = 1.6;
        toggle_camera_mode(&mut mode, &mut chase);
        assert_eq!(chase.pitch, ChaseCamera::PITCH_MAX);
    }

    /// The own Mog House and the Feretory zone-in eyes read 3.0 behind and 1.0 above the anchor
    /// (docs/mog-house-camera-framing-observations-20261215.json,
    /// docs/monstrosity-species-faculties-camera-reference-implement-084c-w137-20261224.json).
    #[test]
    fn room_login_zone_in_seat_is_nearer_and_lower() {
        let (standoff, pitch) = ChaseCamera::zone_in_seat(true);
        assert_eq!(standoff, 3.0);
        assert!((standoff * pitch.tan() - 1.0).abs() < 1e-5);
        assert_eq!(
            ChaseCamera::zone_in_seat(false),
            (ChaseCamera::RESTING_STANDOFF, ChaseCamera::resting_pitch())
        );
    }

    /// The reference's tilt envelope from the resting eye (Selbina, 2026-11-06): the standoff
    /// holds 4.0 while the eye moves, the radius stops at 6.0 looking down, and the eye stops
    /// 0.978 below the anchor looking up, closing to a 3.0 standoff at the floor pitch.
    #[test]
    fn tilting_moves_the_eye_height_at_the_resting_standoff() {
        let eye = |pitch: f32| {
            let chase = ChaseCamera {
                pitch,
                ..Default::default()
            };
            let r = chase.orbit_radius();
            (r * pitch.cos(), r * pitch.sin())
        };
        let (h, v) = eye(ChaseCamera::resting_pitch());
        assert!((h - 4.0).abs() < 1e-4 && (v - 1.5).abs() < 1e-4, "{h} {v}");
        for degrees in [-13.0_f32, 0.0, 20.0, 45.0] {
            let (h, _) = eye(degrees.to_radians());
            assert!((h - 4.0).abs() < 1e-4, "standoff {h} at {degrees}");
        }
        // Past 48.19 degrees the radius holds 6.0: the reference eye read (3.683, +4.762) at 52.3.
        let (h, v) = eye(52.3_f32.to_radians());
        assert!(
            (h - 3.67).abs() < 0.02 && (v - 4.75).abs() < 0.02,
            "{h} {v}"
        );
        let (h, v) = eye(60_f32.to_radians());
        assert!(
            (h - 3.0).abs() < 1e-3 && (v - 5.196).abs() < 1e-3,
            "{h} {v}"
        );
        let (h, v) = eye(67_f32.to_radians());
        assert!((h - 3.0).abs() < 1e-3 && v > 7.0, "{h} {v}");
        // Up past the floor the eye stays 0.978 below the anchor and closes in.
        let (h, v) = eye(-16.0_f32.to_radians());
        assert!((v + 0.978).abs() < 1e-3 && h < 4.0 && h > 3.0, "{h} {v}");
        let (h, v) = eye(ChaseCamera::FLOOR_PITCH);
        assert!(
            (h - 3.0).abs() < 2e-3 && (v + 0.978).abs() < 2e-3,
            "{h} {v}"
        );
        // On past the floor pitch the eye keeps that height and closes in under the standoff.
        let (h, v) = eye(-60_f32.to_radians());
        assert!(
            (v + 0.978).abs() < 1e-3 && (h - 0.565).abs() < 1e-3,
            "{h} {v}"
        );
        let (_, v) = eye(ChaseCamera::PITCH_MIN);
        assert!((v + 0.978).abs() < 1e-3, "{v}");
    }

    #[test]
    fn orbit_never_trades_retails_horizontal_standoff_for_height() {
        let mut worst = f32::INFINITY;
        for d in 0..=30 {
            for p in 0..=30 {
                let chase = ChaseCamera {
                    distance: ChaseCamera::DIST_MIN
                        + (ChaseCamera::DIST_MAX - ChaseCamera::DIST_MIN) * d as f32 / 30.0,
                    pitch: ChaseCamera::FLOOR_PITCH
                        + (ChaseCamera::PITCH_MAX - ChaseCamera::FLOOR_PITCH) * p as f32 / 30.0,
                    ..Default::default()
                };
                let r = chase.orbit_radius();
                assert!(
                    r <= ChaseCamera::DIST_MAX + 1e-5 || r * chase.pitch.cos() <= 3.0 + 1e-4,
                    "radius {r} escaped DIST_MAX at pitch {} with standoff to spare",
                    chase.pitch
                );
                worst = worst.min(r * chase.pitch.cos());
            }
        }
        assert!(
            worst >= ChaseCamera::MIN_XZ_STANDOFF - 1e-5,
            "closest horizontal approach {worst} broke retail's {} standoff — \
             this is what let the camera thread the Lower Jeuno ceiling gap",
            ChaseCamera::MIN_XZ_STANDOFF
        );
    }

    #[test]
    fn firstperson_look_dir_matches_player_forward_at_default_yaw() {
        let yaw = 0.0_f32;
        let pitch = 0.0_f32;
        let cos_p = pitch.cos();
        let look = Vec3::new(-yaw.sin() * cos_p, pitch.sin(), -yaw.cos() * cos_p);

        let expected = Vec3::new(0.0, 0.0, -1.0);
        assert!(
            (look - expected).length() < 1e-6,
            "look {look:?} != expected {expected:?}"
        );
    }

    #[test]
    fn operator_camera_renders_world_and_gizmo_layers() {
        use bevy::camera::visibility::RenderLayers;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(GraphicsSettings::default());
        app.add_systems(
            Startup,
            |mut commands: Commands, settings: Res<GraphicsSettings>| {
                build_operator_camera(&mut commands, &settings, None);
            },
        );
        app.update();

        let mut q = app
            .world_mut()
            .query_filtered::<&RenderLayers, With<OperatorCamera>>();
        let layers = q.single(app.world()).expect("operator camera spawned");
        assert!(
            layers.intersects(&RenderLayers::layer(0)),
            "operator camera must still see world layer 0"
        );
        assert!(
            layers.intersects(&RenderLayers::layer(WORLD_GIZMO_LAYER)),
            "operator camera must see the gizmo overlay layer so debug \
             overlays still show in the live 3D view"
        );
    }

    #[test]
    fn view_fov_defaults_to_the_retail_derived_value() {
        assert_eq!(
            ViewFov::default().focal_length,
            kuluu_render_core::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH
        );
        // The shipped default degree value is pinned by settings.rs's own guard test
        // (`default_fov_derives_from_retail_focal_length`); this one pins that the resource and
        // that constant agree through the focal conversion.
        assert!(
            (ViewFov::default().deg() - kuluu_render_core::graphics_settings::DEFAULT_FOV_DEG)
                .abs()
                < 1e-4,
            "the live zoom's default must be the retail-derived FOV"
        );
    }

    #[test]
    fn zoom_step_is_the_one_rate_and_clamps_at_both_band_ends() {
        // Two frame ticks — retail's default cap — move the focal twice its per-tick step.
        let (near, hit) = ViewFov::step(500.0, 2.0, ZoomArm::In);
        assert_eq!((near, hit), (512.0, false));
        let (far, hit) = ViewFov::step(500.0, 2.0, ZoomArm::Out);
        assert_eq!((far, hit), (488.0, false));
        let (top, hit) = ViewFov::step(ViewFov::MAX_FOCAL - 1.0, 2.0, ZoomArm::In);
        assert_eq!((top, hit), (ViewFov::MAX_FOCAL, true));
        let (bottom, hit) = ViewFov::step(ViewFov::MIN_FOCAL + 1.0, 2.0, ZoomArm::Out);
        assert_eq!((bottom, hit), (ViewFov::MIN_FOCAL, true));
    }

    #[test]
    fn one_wheel_notch_is_two_game_frames_of_the_same_rate_as_a_held_key() {
        // The wheel buys duration, not a different step: 2 game frames per notch, each running the
        // same `tick × 6.0` (`FFXiMain.dll retail-2026-09` RVAs 0x25E210 / 0x25E240 / 0x1F8D5). At
        // the 30 FPS baseline pacing a frame is two 60 Hz ticks, so three notches spend twelve ticks.
        let mut wheel = WheelZoom::default();
        wheel.add_notches(3);
        assert_eq!(wheel.frames_owed(), 12);

        let mut focal = 400.0;
        let mut frames_zooming = 0;
        for _ in 0..24 {
            if let Some(arm) = wheel.armed() {
                let (next, hit_clamp) = ViewFov::step(focal, 1.0, arm);
                focal = next;
                frames_zooming += 1;
                if hit_clamp {
                    wheel.clear();
                }
            }
            wheel.drain_one();
        }
        assert_eq!(frames_zooming, 12);
        // 24 focal per notch, as measured on the reference at 30 FPS pacing.
        assert_eq!(focal, 400.0 + 3.0 * 24.0);

        // A zoom-key frame discards whatever the wheel still owed, so the two never stack up.
        wheel.add_notches(2);
        wheel.clear();
        assert_eq!(wheel.armed(), None);
    }

    #[test]
    fn paired_trial_sequences_hit_the_reference_steps_and_limits() {
        // Reference at 30 FPS pacing (kuluu-next-lg9.14): 30 notches out reach focal 242, each notch
        // in adds 24 (12 notches: 530), and 30 more notches in clamp at 900.
        fn spin(focal: &mut f32, notches: i32) {
            let mut wheel = WheelZoom::default();
            wheel.add_notches(notches);
            while let Some(arm) = wheel.armed() {
                let (next, hit) = ViewFov::step(*focal, 1.0, arm);
                *focal = next;
                if hit {
                    wheel.clear();
                } else {
                    wheel.drain_one();
                }
            }
        }
        let mut focal = 350.0;
        spin(&mut focal, -30);
        assert_eq!(focal, ViewFov::MIN_FOCAL);
        let mut steps = Vec::new();
        for _ in 0..12 {
            spin(&mut focal, 1);
            steps.push(focal);
        }
        assert_eq!(steps[0], 266.0);
        assert_eq!(focal, 530.0);
        spin(&mut focal, 30);
        assert_eq!(focal, ViewFov::MAX_FOCAL);
    }

    #[test]
    fn the_wheel_counter_drains_toward_zero_from_either_sign() {
        let mut wheel = WheelZoom::default();
        wheel.add_notches(-1);
        assert_eq!(wheel.armed(), Some(ZoomArm::Out));
        for _ in 0..5 {
            wheel.drain_one();
        }
        assert_eq!(wheel.frames_owed(), 0);
        assert_eq!(wheel.armed(), None);
    }

    #[test]
    fn both_zoom_keys_ease_to_neutral_and_then_settle_on_it() {
        // `FFXiMain.dll retail-2026-09` RVA 0x1F76E: the ease keeps running until its own step falls
        // inside one focal unit, and only then does it settle on neutral.
        assert_eq!(ViewFov::ease_to_neutral(500.0), (462.5, false));
        let mut focal = ViewFov::MIN_FOCAL;
        let mut settled = false;
        for _ in 0..40 {
            (focal, settled) = ViewFov::ease_to_neutral(focal);
            if settled {
                break;
            }
        }
        assert!(settled, "the ease must settle within a few dozen frames");
        assert_eq!(
            focal,
            kuluu_render_core::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH
        );
    }

    /// The reference camera at 1280x720 and focal 350 reads x 1.08145 and y 1.82292
    /// (docs/reference-camera-focal-research-20261201.md). The drawn matrix must match it while
    /// the projection component keeps the window aspect.
    #[test]
    fn operator_camera_draws_with_the_reference_aspect() {
        let mut app = App::new();
        app.add_systems(Update, reference_projection_aspect_system);
        let window_aspect = 1280.0 / 720.0;
        let cam = app
            .world_mut()
            .spawn((
                OperatorCamera,
                Camera::default(),
                Projection::from(PerspectiveProjection {
                    fov: ViewFov::deg_for_focal(350.0).to_radians(),
                    aspect_ratio: window_aspect,
                    ..default()
                }),
            ))
            .id();
        app.update();
        let clip = app
            .world()
            .get::<Camera>(cam)
            .unwrap()
            .computed
            .clip_from_view;
        assert!(
            (clip.x_axis.x - 1.08145).abs() < 1e-4,
            "x scale {}",
            clip.x_axis.x
        );
        assert!(
            (clip.y_axis.y - 1.82292).abs() < 1e-4,
            "y scale {}",
            clip.y_axis.y
        );
        let Projection::Perspective(p) = app.world().get::<Projection>(cam).unwrap() else {
            panic!("perspective projection expected")
        };
        assert_eq!(p.aspect_ratio, window_aspect);
    }

    #[test]
    fn the_scene_projection_follows_the_window_shape() {
        let mut app = App::new();
        app.add_systems(Update, reference_projection_aspect_system);
        let fov = ViewFov::deg_for_focal(350.0).to_radians();
        let cam = app
            .world_mut()
            .spawn((
                OperatorCamera,
                Camera::default(),
                Projection::from(PerspectiveProjection { fov, ..default() }),
            ))
            .id();
        for (width, height) in [(960.0, 720.0), (1280.0, 720.0), (1680.0, 720.0)] {
            let window_aspect: f32 = width / height;
            let mut projection = app.world_mut().get_mut::<Projection>(cam).unwrap();
            let Projection::Perspective(p) = &mut *projection else {
                panic!("perspective projection expected")
            };
            p.aspect_ratio = window_aspect;
            app.update();
            let clip = app
                .world()
                .get::<Camera>(cam)
                .unwrap()
                .computed
                .clip_from_view;
            let drawn = clip.y_axis.y / clip.x_axis.x;
            let want = reference_projection_aspect(window_aspect);
            assert!((drawn - want).abs() < 1e-4, "{drawn} != {want}");
        }
    }

    #[test]
    fn focal_band_maps_to_the_documented_retail_fov_ends() {
        // 242 ≈ 76.9° wide, 350 ≈ 57.5°, 900 ≈ 24.1° tight (M17) — the web-tier formula's
        // published values, pinned so a change here cannot silently drift.
        for &(focal, deg) in &[(242.0, 76.9), (350.0, 57.5), (900.0, 24.1)] {
            let got = ViewFov::deg_for_focal(focal);
            assert!(
                (got - deg).abs() < 0.1,
                "{focal} focal should project to ≈{deg}°, got {got:.2}"
            );
        }
        let round_trip = ViewFov::focal_for_deg(ViewFov::deg_for_focal(437.0));
        assert!((round_trip - 437.0).abs() < 1e-3);
    }

    /// The reference's V toggle (leash-parity-20261029 free-v-in, zoomed-v-out): the projection
    /// jumps to focal 280 on the frame first person starts, while the view is still unchanged, and
    /// back to the stored third-person zoom (350 or 422) on the frame it ends.
    #[test]
    fn first_person_projects_at_its_own_focal_and_returns_to_the_zoom() {
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .init_resource::<ViewFov>()
            .init_resource::<CameraMode>()
            .init_resource::<CameraTransition>()
            .init_resource::<ChaseCamera>()
            .init_resource::<crate::cutscene::CutsceneMode>()
            .add_systems(
                Update,
                apply_view_fov_system.after(camera_transition_system),
            )
            .add_systems(Update, camera_transition_system);
        let cam = app
            .world_mut()
            .spawn((
                OperatorCamera,
                Projection::from(PerspectiveProjection::default()),
            ))
            .id();
        let fov_now = |app: &App| {
            let Projection::Perspective(p) = app.world().get::<Projection>(cam).unwrap() else {
                panic!("perspective projection expected")
            };
            p.fov.to_degrees()
        };
        let toggle = |app: &mut App| {
            let mode = *app.world().resource::<CameraMode>();
            app.world_mut()
                .resource_mut::<CameraTransition>()
                .begin(mode, ChaseCamera::RESTING_STANDOFF);
            app.update();
        };
        app.update();
        app.world_mut().resource_mut::<ViewFov>().focal_length = 422.0;
        app.update();
        assert!((fov_now(&app) - ViewFov::deg_for_focal(422.0)).abs() < 1e-4);

        toggle(&mut app);
        assert_eq!(
            *app.world().resource::<CameraMode>(),
            CameraMode::FirstPerson
        );
        assert!(
            (fov_now(&app) - 68.8781).abs() < 1e-3,
            "first person on its switch frame, got {}",
            fov_now(&app)
        );
        assert_eq!(app.world().resource::<ViewFov>().focal_length, 422.0);

        toggle(&mut app);
        assert_eq!(*app.world().resource::<CameraMode>(), CameraMode::Chase);
        assert!((fov_now(&app) - ViewFov::deg_for_focal(422.0)).abs() < 1e-4);
    }

    #[test]
    fn an_event_keeps_its_route_focal_over_the_view_zoom() {
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .init_resource::<ViewFov>()
            .init_resource::<CameraMode>()
            .init_resource::<CutsceneCameraTasks>()
            .insert_resource(crate::cutscene::CutsceneMode {
                active: true,
                ..Default::default()
            })
            .add_systems(Update, apply_view_fov_system);
        let cam = app
            .world_mut()
            .spawn((
                OperatorCamera,
                Projection::from(PerspectiveProjection::default()),
            ))
            .id();
        let fov_now = |app: &App| {
            let Projection::Perspective(p) = app.world().get::<Projection>(cam).unwrap() else {
                panic!("perspective projection expected")
            };
            p.fov.to_degrees()
        };
        app.update();
        let zoom = app.world().resource::<ViewFov>().focal_length;
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .set_route_focal(386.74);
        app.update();
        assert!((fov_now(&app) - ViewFov::deg_for_focal(386.74)).abs() < 1e-4);

        app.world_mut()
            .resource_mut::<crate::cutscene::CutsceneMode>()
            .active = false;
        app.update();
        assert!((fov_now(&app) - ViewFov::deg_for_focal(zoom)).abs() < 1e-4);
    }

    /// An unrelated `GraphicsSettings` change must not stomp a live view zoom
    /// (the blink seen while walking with the Commands UI open): only a real
    /// `fov_deg` change re-seats, so the menu FOV row still wins. The app runs
    /// the two systems unordered, so the zoom has to survive either order.
    #[test]
    fn unrelated_settings_changes_cannot_stomp_a_view_zoom() {
        use kuluu_render_core::graphics_settings::GraphicsSettings;
        use kuluu_render_gfx::graphics::settings::apply_projection_system;
        for projection_last in [false, true] {
            let mut app = App::new();
            app.init_resource::<GraphicsSettings>()
                .init_resource::<ViewFov>()
                .init_resource::<CameraMode>()
                .init_resource::<crate::cutscene::CutsceneMode>();
            let cam = app
                .world_mut()
                .spawn((
                    OperatorCamera,
                    Projection::from(PerspectiveProjection {
                        fov: kuluu_render_core::graphics_settings::DEFAULT_FOV_DEG.to_radians(),
                        ..default()
                    }),
                ))
                .id();
            if projection_last {
                app.add_systems(
                    Update,
                    (apply_view_fov_system, apply_projection_system).chain(),
                );
            } else {
                app.add_systems(
                    Update,
                    (apply_projection_system, apply_view_fov_system).chain(),
                );
            }
            let fov_now = |app: &App| {
                let Projection::Perspective(p) = app.world().get::<Projection>(cam).unwrap() else {
                    panic!("perspective projection expected")
                };
                p.fov.to_degrees()
            };
            // Frame 1 establishes the re-seat baseline.
            app.update();
            app.world_mut().resource_mut::<ViewFov>().focal_length = ViewFov::focal_for_deg(80.0);
            // A settings write that leaves fov_deg alone: what every menu key
            // does on its way through handle_menu_key's deref-mut handoffs.
            app.world_mut()
                .resource_mut::<GraphicsSettings>()
                .bloom_intensity += 0.01;
            app.update();
            assert!(
                (fov_now(&app) - 80.0).abs() < 1e-3,
                "a held zoom must survive unrelated settings changes (projection last: \
                 {projection_last}), got {}",
                fov_now(&app)
            );
            app.world_mut().resource_mut::<GraphicsSettings>().fov_deg = 45.0;
            app.update();
            assert!(
                (fov_now(&app) - 45.0).abs() < 1e-3,
                "a base fov_deg change must re-seat the zoom (projection last: {projection_last})"
            );
        }
    }

    #[test]
    fn anchor_bias_is_six_tenths_of_the_span_capped_at_retails_limit() {
        let bias = |span: f32| span * ANCHOR_SPAN_SCALE;
        for span in [0.1, FALLBACK_ACTOR_HEIGHT, ANCHOR_MAX_SPAN] {
            assert!(
                (anchor_bias_y(span) - bias(span)).abs() < 1e-6,
                "span {span}"
            );
        }
        for span in [ANCHOR_MAX_SPAN + 0.01, 2.0 * ANCHOR_MAX_SPAN] {
            assert!(
                (anchor_bias_y(span) - bias(ANCHOR_MAX_SPAN)).abs() < 1e-6,
                "span {span} sits at the cap"
            );
        }
        assert!(
            anchor_bias_y(FALLBACK_ACTOR_HEIGHT) < FALLBACK_ACTOR_HEIGHT,
            "a hume-sized pivot sits inside the body, not above the head"
        );
    }

    #[test]
    fn the_pivot_reads_the_skeleton_span_before_the_mesh_extent() {
        const MESH_EXTENT: f32 = 2.3;
        const SKELETON_SPAN: f32 = 1.9;
        let baked = |skeleton_span| BakedActor {
            min_mesh_y: 0.0,
            actor_height: MESH_EXTENT,
            skeleton_span,
            riding_span: None,
        };
        assert_eq!(
            third_person_anchor_y(Some(&baked(Some(SKELETON_SPAN)))),
            anchor_bias_y(SKELETON_SPAN)
        );
        assert_eq!(
            third_person_anchor_y(Some(&baked(None))),
            anchor_bias_y(MESH_EXTENT)
        );
    }

    /// Hume male and Galka spans: the reference eye stood 1.14 and 1.26 yalms over the feet of the
    /// first on foot and riding, less the 1.5 its pitch adds.
    #[test]
    fn a_rider_pivot_reads_the_riding_span_without_the_cap() {
        const EYE_TOLERANCE: f32 = 0.02;
        for (span, riding, on_foot, mounted) in [(1.9, 2.1, 1.14, 1.26), (2.5, 3.0, 1.5, 1.8)] {
            let baked = |riding_span| BakedActor {
                min_mesh_y: 0.0,
                actor_height: span,
                skeleton_span: Some(span),
                riding_span,
            };
            let foot = third_person_anchor_y(Some(&baked(None)));
            let seat = third_person_anchor_y(Some(&baked(Some(riding))));
            assert!((foot - on_foot).abs() < EYE_TOLERANCE, "{foot}");
            assert!((seat - mounted).abs() < EYE_TOLERANCE, "{seat}");
        }
    }

    /// The unit horizontal direction behind a body at reference heading `heading`, in Bevy axes.
    fn behind(heading: f32) -> Vec2 {
        -Vec2::from_angle(heading)
    }

    /// Runs the swing for `ticks` steps of `share` ticks each, taking the reach anew each step.
    /// Returns the eye and whether the last step still moved it.
    fn swung(mut eye: Vec3, look: Vec3, heading: f32, ticks: usize, share: f32) -> (Vec3, bool) {
        let mut moved = false;
        for _ in 0..ticks {
            let reach = eye.distance(look);
            let step = chase_swing_step(eye, look, behind(heading), reach, share);
            moved = step.is_some();
            if let Some(step) = step {
                eye.x += step.x;
                eye.z += step.y;
            }
        }
        (eye, moved)
    }

    /// The angle of `eye` round from behind the body, seen from `look`.
    fn off_behind(eye: Vec3, look: Vec3, heading: f32) -> f32 {
        behind(heading)
            .angle_to(Vec2::new(eye.x - look.x, eye.z - look.z))
            .abs()
    }

    /// Frames of the stored reference backward walk: one frame is two ticks.
    #[test]
    fn chase_swing_moves_the_eye_as_the_reference_walking_back() {
        let first = Vec3::new(-430.0, 52.7815, -375.0);
        let second = Vec3::new(-429.9588, 52.7815, -375.1407);
        for (eye, look, heading, expected) in [
            (
                first,
                Vec3::new(-426.0174, 51.2803, -374.9999),
                0.7358,
                second,
            ),
            (
                second,
                Vec3::new(-426.0578, 51.2767, -375.0005),
                1.3036,
                Vec3::new(-429.8203, 52.7815, -375.3316),
            ),
        ] {
            let (moved, _) = swung(eye, look, heading, 2, 1.0);
            assert!(moved.distance(expected) < 0.001, "{moved} != {expected}");
        }
        let eye = Vec3::new(-429.9993, 52.7819, -375.0751);
        let (moved, _) = swung(eye, Vec3::new(-426.0005, 51.2832, -374.942), 0.6537, 2, 1.0);
        let expected = Vec3::new(-429.9691, 52.7819, -375.1966);
        assert!(moved.distance(expected) < 0.001, "{moved} != {expected}");
    }

    #[test]
    fn chase_swing_holds_off_outside_its_window() {
        // The stored reference backward walk: its eye stops once the body faces too far round.
        let eye = Vec3::new(-429.3455, 52.7815, -375.6419);
        let look = Vec3::new(-426.3087, 51.2539, -375.0161);
        let step = chase_swing_step(eye, look, behind(2.3615), eye.distance(look), 1.0);
        assert_eq!(step, None);
        let look = Vec3::ZERO;
        let at = |angle: f32| Vec3::new(angle.cos(), 0.0, angle.sin()) * 4.0;
        let steps = |angle: f32| chase_swing_step(at(angle), look, Vec2::X, 4.0, 1.0);
        let (near, far) = (CHASE_SWING_BEHIND_DOT.acos(), CHASE_SWING_FACING_DOT.acos());
        assert_eq!(steps(near - 0.001), None);
        assert!(steps(near + 0.001).is_some());
        assert!(steps(-far + 0.001).is_some());
        assert_eq!(steps(far + 0.001), None);
    }

    /// Stored reference traces with the player standing. A sidestep ran its last swing frame 25
    /// frames after frame 54 and stayed 0.1402 round. A tap ran 4 and stayed 0.1407 round.
    #[test]
    fn chase_swing_ends_where_the_reference_did_while_standing() {
        for (eye, look, heading, frames, rel) in [
            (
                Vec3::new(-425.9021, 52.7915, -373.3194),
                Vec3::new(-429.2904, 51.0892, -373.115),
                -2.65334,
                25,
                0.1402,
            ),
            (
                Vec3::new(-426.3488, 52.7957, -377.3391),
                Vec3::new(-426.1025, 51.2961, -373.9838),
                1.67288,
                4,
                0.1407,
            ),
        ] {
            let (end, moved) = swung(eye, look, heading, 2 * frames + 2, 1.0);
            assert!(!moved, "still swinging after {frames} frames");
            assert!(swung(eye, look, heading, 2 * frames - 1, 1.0).1);
            let off = off_behind(end, look, heading);
            assert!((off - rel).abs() < 0.0015, "{off} != {rel}");
        }
    }

    #[test]
    fn chase_swing_keeps_its_rate_in_split_ticks() {
        let look = Vec3::ZERO;
        let eye = Vec3::new(-4.0, 1.5, 0.0);
        let (whole, _) = swung(eye, look, 1.0, 10, 1.0);
        let (split, _) = swung(eye, look, 1.0, 20, 0.5);
        assert!(whole.distance(split) < 0.01, "{whole} vs {split}");
    }
}
