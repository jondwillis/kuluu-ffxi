//! Cutscene camera routes: the kind 0x06 camera resources a scheduler routine drives the
//! operator camera along (research/XIClient source/World/Camera/CameraTask.cpp and
//! SplinePath.cpp). A routine's stage 0x04 names one of these by four-char id and plays it for
//! the stage's scaled duration. While [`CutsceneMode::camera_locked`] holds, this module owns the
//! operator camera's transform and projection focal length. Without the lock a route frame goes
//! to the player free camera through [`CutsceneCameraOverride`]: it is the drawn view while it is
//! pending and the seed of the free step that is drawn after it
//! (docs/event-route-free-camera-cs15-observations-20261220.json).
//!
//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use bevy::prelude::*;

use ffxi_dat::camera::{CameraControlPoint, CameraPathMode, CameraResource, CameraSmoothType};

use kuluu_render_actors::scene::{BakedActor, StandingCameraLocator};
use kuluu_render_core::coords::ffxi_to_bevy_basis;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_core::graphics_settings::{GraphicsSettings, RETAIL_PROJECTION_HALF_HEIGHT};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_core::view_camera::OperatorCamera;

/// research/XIClient source/World/Camera/Spline.cpp MIN_SPINE_SEGMENT_LENGTH - the floor a zero
/// chord takes so chordal parameterization stays finite on stacked points.
const MIN_SPLINE_SEGMENT_LENGTH: f32 = 0.01;

/// research/XIClient source/World/Camera/CameraManager.cpp CalculateDefaultCameraPosition -
/// the default chase eye stands this far behind the actor along its facing.
const DEFAULT_CHASE_STANDOFF: f32 = 3.0;

/// How far ahead of the first-person eye the default chase frame looks
/// (docs/first-person-eye-trail-rule-implement-d433-w206-20261227.json).
const FIRST_PERSON_LOOK_AHEAD: f32 = 5.0;

/// research/XIClient source/World/Camera/CameraTask.cpp EvaluateProgressionCurve / Smooth -
/// the five authored curves over normalized time. A keyframe SmoothingType names a resource
/// retail resolves at load; without it the curve is linear time, which is also retail's
/// fallback when that resource fails to load.
pub fn progression_curve(smoothing: CameraSmoothType, t: f32) -> f32 {
    match smoothing {
        CameraSmoothType::Linear => t,
        CameraSmoothType::Decelerate => (t * std::f32::consts::FRAC_PI_2).sin(),
        CameraSmoothType::Accelerate => 1.0 - (t * std::f32::consts::FRAC_PI_2).cos(),
        CameraSmoothType::DecelerateToMidpointThenAccelerate => {
            let sin_term = 0.5 * (t * std::f32::consts::PI).sin();
            if t <= 0.5 {
                sin_term
            } else {
                1.0 - sin_term
            }
        }
        CameraSmoothType::AccelerateAndDecelerate => 0.5 * (1.0 - (t * std::f32::consts::PI).cos()),
        CameraSmoothType::Keyframe(_) => t,
    }
}

/// A chordal Catmull-Rom spline over three components that share one set of
/// segment lengths. Each end has one mirrored point. The parameter advances at
/// near constant speed along the path: route c002 of the Bastok opening spends
/// about two thirds of its time on its last leg in the pinned reference, and
/// that leg holds 73% of the chord length.
struct SplineTrack {
    /// The authored control values per component.
    components: [Vec<f32>; 3],

    /// Chord of every inter-point segment, [0..n-1].
    chords: Vec<f32>,

    total: f32,
}

impl SplineTrack {
    fn build(components: [Vec<f32>; 3]) -> Option<Self> {
        let n = components[0].len();
        if n < 2 || components[1].len() != n || components[2].len() != n {
            return None;
        }
        // The floor keeps a segment between stacked points from having zero length.
        let chords: Vec<f32> = (0..n - 1)
            .map(|i| {
                let dx = components[0][i + 1] - components[0][i];
                let dy = components[1][i + 1] - components[1][i];
                let dz = components[2][i + 1] - components[2][i];
                (dx * dx + dy * dy + dz * dz)
                    .sqrt()
                    .max(MIN_SPLINE_SEGMENT_LENGTH)
            })
            .collect();
        let total = chords.iter().sum();
        Some(Self {
            components,
            chords,
            total,
        })
    }

    /// The track's value at normalized time `t` for one component.
    fn evaluate(&self, component: u8, t: f32) -> f32 {
        let points = &self.components[component as usize];
        let n = points.len();
        let distance = t.clamp(0.0, 1.0) * self.total;

        let mut start = 0.0f32;
        let mut segment = 0;
        while segment + 1 < self.chords.len() && start + self.chords[segment] < distance {
            start += self.chords[segment];
            segment += 1;
        }
        let chord = self.chords[segment];
        let before = if segment == 0 {
            chord
        } else {
            self.chords[segment - 1]
        };
        let after = self.chords.get(segment + 1).copied().unwrap_or(chord);

        let p1 = points[segment];
        let p2 = points[segment + 1];
        let p0 = if segment == 0 {
            2.0 * p1 - p2
        } else {
            points[segment - 1]
        };
        let p3 = if segment + 2 < n {
            points[segment + 2]
        } else {
            2.0 * p2 - p1
        };

        // Barry-Goldman evaluation with knots at the cumulative chords.
        let (t0, t1) = (start - before, start);
        let (t2, t3) = (start + chord, start + chord + after);
        let mix = |a: f32, b: f32, ta: f32, tb: f32| {
            (a * (tb - distance) + b * (distance - ta)) / (tb - ta)
        };
        let a1 = mix(p0, p1, t0, t1);
        let a2 = mix(p1, p2, t1, t2);
        let a3 = mix(p2, p3, t2, t3);
        let b1 = mix(a1, a2, t0, t2);
        let b2 = mix(a2, a3, t1, t3);
        mix(b1, b2, t1, t2)
    }
}

/// One endpoint of a straight path, or the single point of a locked route: everything the
/// camera holds while it sits there (research/XIClient include/World/Camera/CameraFormat.h
/// SplineControlPoint; CameraTask.cpp's StraightPathEndpoints repurpose Param to carry roll and
/// focal length).
#[derive(Debug, Clone, Copy)]
pub struct Endpoint {
    eye: Vec3,
    target: Vec3,
    roll: f32,
    focal_length: f32,
}

/// The kind 0x06 points (camera.rs) are retail world coordinates (Y up); the
/// operator camera lives in Bevy space, whose up axis is -native-y like every
/// other placed asset.
impl From<&CameraControlPoint> for Endpoint {
    fn from(p: &CameraControlPoint) -> Self {
        Self {
            eye: kuluu_render_actors::scene::mzb_to_bevy(kuluu_snapshot::Vec3 {
                x: p.position[0],
                y: p.position[1],
                z: p.position[2],
            }),
            target: kuluu_render_actors::scene::mzb_to_bevy(kuluu_snapshot::Vec3 {
                x: p.target[0],
                y: p.target[1],
                z: p.target[2],
            }),
            roll: p.roll,
            focal_length: p.focal_length,
        }
    }
}

/// The operator camera's state at the moment a route starts: what START_AT_CURRENT_POS
/// substitutes in (research/XIClient source/World/Camera/CameraTask.cpp CameraTask constructor).
#[derive(Debug, Clone, Copy)]
pub struct CurrentCameraState {
    pub eye: Vec3,
    pub target: Vec3,
    pub roll: f32,
    pub focal_length: f32,
}

/// One frame of camera output from a running route.
#[derive(Debug, Clone, Copy)]
pub struct CameraFrame {
    pub eye: Vec3,
    pub target: Vec3,
    pub roll: f32,
    pub focal_length: f32,
}

impl From<CurrentCameraState> for CameraFrame {
    fn from(state: CurrentCameraState) -> Self {
        Self {
            eye: state.eye,
            target: state.target,
            roll: state.roll,
            focal_length: state.focal_length,
        }
    }
}

impl From<CameraFrame> for CurrentCameraState {
    fn from(frame: CameraFrame) -> Self {
        Self {
            eye: frame.eye,
            target: frame.target,
            roll: frame.roll,
            focal_length: frame.focal_length,
        }
    }
}

/// The attach context a route's start needs (research/XIClient source/World/Camera/
/// CameraTask.cpp constructor: the smoothed attach matrix seeds from the caster/target's
/// state at task creation, and OnMove chases the live matrix at InterpFactor/255 per frame).
#[derive(Debug, Clone, Copy)]
pub struct AttachStart {
    /// The actors and locators the attach matrix is rebuilt from each frame.
    pub frame: AttachFrame,

    /// The resource's InterpFactor scaled to 0..=1: how fast the smoothed matrix chases the
    /// live one (0 freezes the start-time matrix). A route with one effective point does not
    /// use it: it follows the live matrix.
    pub interp: f32,

    /// The attach matrix at task start, Bevy space, column-vector convention.
    pub initial_matrix: Mat4,
}

/// One EID locator on one actor's wire entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorLocator {
    pub actor: Entity,

    /// The EID locator index resolved against the actor's skeleton.
    pub locator: u32,
}

/// How an attached route's matrix is built from its actors
/// (docs/camera-route-attach-actor-frames-implement-c5c6-w20-20261212.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachFrame {
    /// Attach modes 1 and 2: origin at the locator, rotated by the actor's orientation.
    Actor(ActorLocator),
    /// Attach modes 3 and 6: origin at `origin`, local +X toward `facing`, no roll.
    Toward {
        origin: ActorLocator,
        facing: ActorLocator,
    },
}

impl AttachFrame {
    /// The attach matrix, Bevy space. `resolve` gives each locator's actor transform and
    /// model-frame point; its first error is returned.
    pub fn matrix<E>(
        &self,
        mut resolve: impl FnMut(ActorLocator) -> Result<(Transform, Vec3), E>,
    ) -> Result<Mat4, E> {
        match *self {
            AttachFrame::Actor(at) => {
                let (actor, point) = resolve(at)?;
                Ok(attach_matrix(&actor, point))
            }
            AttachFrame::Toward { origin, facing } => {
                let (origin_actor, origin_point) = resolve(origin)?;
                let (facing_actor, facing_point) = resolve(facing)?;
                Ok(toward_matrix(
                    eid_world_point(&origin_actor, origin_point),
                    eid_world_point(&facing_actor, facing_point),
                ))
            }
        }
    }
}

/// The running attach: the frame to re-resolve each frame and the smoothed matrix the
/// evaluated frame transforms out through.
struct AttachTask {
    frame: AttachFrame,

    interp: f32,

    smoothed: Mat4,
}

/// One running camera route on the renderer's clock (research/XIClient source/World/Camera/
/// CameraTask.cpp OnMove): a scaled frame duration, the path, and per-frame output of eye,
/// look-at, roll and focal length.
pub struct CutsceneCameraTask {
    resource: CameraResource,

    total_frames: f32,

    elapsed_frames: f32,

    done: bool,

    /// Spline mode only: the three chordal tracks (eye, target, focal/roll/id).
    tracks: Option<(SplineTrack, SplineTrack, SplineTrack)>,

    start_point: Endpoint,

    end_point: Endpoint,

    /// None is world space; the points are otherwise local to the attach actor.
    attach: Option<AttachTask>,
}

impl CutsceneCameraTask {
    /// research/XIClient source/World/Camera/CameraResource.cpp CreateCameraTask - a new task
    /// replaces the running one; a locked route with zero duration is a hard cut that applies
    /// its first point and runs out on the next frame. `total_frames` is already scaled by the
    /// 0x45 duration operand (scheduler_speed_ratio). An attached route carries its attach
    /// context: the points are local to the attach actor and each frame's eye/at transform
    /// out through the smoothed attach matrix (CameraTask.cpp constructor and OnMove).
    /// The straight/locked endpoints and the spline tracks all need the full point set;
    /// only the first and last are kept for the non-spline modes.
    pub fn start(
        resource: &CameraResource,
        total_frames: f32,
        current: CurrentCameraState,
        default_chase: Endpoint,
        attach: Option<AttachStart>,
    ) -> Self {
        // The START/END_AT_CURRENT_POS endpoints are expressed in the route's local space:
        // the inverse of the initial attach matrix maps the camera's world state into it
        // (CameraTask.cpp constructor).
        let to_local = attach.as_ref().map(|a| a.initial_matrix.inverse());
        let into_local = |p: Vec3| to_local.map(|m| m.transform_point3(p)).unwrap_or(p);

        // The flags add virtual endpoints from the camera's current state (start) and the
        // default chase position (end), the way CameraTask.cpp's constructor does.
        let mut points: Vec<Endpoint> = Vec::with_capacity(resource.points.len() + 2);
        if resource.flags.starts_at_current_pos() {
            points.push(Endpoint {
                eye: into_local(current.eye),
                target: into_local(current.target),
                roll: current.roll,
                focal_length: current.focal_length,
            });
        }
        for p in &resource.points {
            points.push(p.into());
        }
        if resource.flags.ends_at_current_pos() {
            points.push(Endpoint {
                eye: into_local(default_chase.eye),
                target: into_local(default_chase.target),
                roll: default_chase.roll,
                focal_length: default_chase.focal_length,
            });
        }

        // A route with no authored points and no flags applies the default chase state directly
        // (CameraResource.cpp ApplyCameraSettings' zero-count branch).
        if points.is_empty() {
            points.push(default_chase);
        }

        let mode = resource.path_mode();

        let start_point = points[0];
        let end_point = *points.last().unwrap();

        Self {
            resource: resource.clone(),
            total_frames,
            elapsed_frames: 0.0,
            done: false,
            tracks: match mode {
                CameraPathMode::Spline => Self::spline_tracks(&points),
                _ => None,
            },
            start_point,
            end_point,
            attach: attach.map(|a| AttachTask {
                frame: a.frame,
                interp: a.interp,
                smoothed: a.initial_matrix,
            }),
        }
    }

    fn spline_tracks(points: &[Endpoint]) -> Option<(SplineTrack, SplineTrack, SplineTrack)> {
        // Three splines with three components each (SplinePath.cpp): the eye position, the
        // look-at target, and focal/roll/id. Each track's chords span its own three components.
        let eye = [
            points.iter().map(|p| p.eye.x).collect(),
            points.iter().map(|p| p.eye.y).collect(),
            points.iter().map(|p| p.eye.z).collect(),
        ];
        let target = [
            points.iter().map(|p| p.target.x).collect(),
            points.iter().map(|p| p.target.y).collect(),
            points.iter().map(|p| p.target.z).collect(),
        ];
        // The third track carries focal, roll and a sequential point id (SplinePath.cpp); only
        // the first two are read back.
        let n = points.len();
        let rf = [
            points.iter().map(|p| p.focal_length).collect(),
            points.iter().map(|p| p.roll).collect(),
            (0..n).map(|i| i as f32).collect(),
        ];

        Some((
            SplineTrack::build(eye)?,
            SplineTrack::build(target)?,
            SplineTrack::build(rf)?,
        ))
    }

    /// Advance the task by `dt_secs` and output this frame's camera state; None once the scaled
    /// duration has run out. The last frame is still emitted: retail's OnMove applies the path
    /// before it checks RemainingDuration. `live_attach` is the attach matrix recomputed from
    /// the actor's current state; a world-space route ignores it. A route with one effective
    /// point applies its point through the live matrix each frame. Any other route uses the
    /// smoothed matrix, which a zero interp factor keeps at its start value (static reading,
    /// docs/camera-route-one-point-live-attach-implement-084c-w821-20261227.json).
    pub fn advance(&mut self, dt_secs: f32, live_attach: Option<Mat4>) -> Option<CameraFrame> {
        if self.done {
            return None;
        }
        self.elapsed_frames += dt_secs * crate::scheduler_runtime::ROUTINE_FPS;
        let t = if self.total_frames > 0.0 {
            (self.elapsed_frames / self.total_frames).min(1.0)
        } else {
            1.0
        };
        let curved = progression_curve(self.resource.smoothing, t);

        let frame = match &self.tracks {
            Some((eye_t, target_t, rf_t)) => CameraFrame {
                eye: Vec3::new(
                    eye_t.evaluate(0, curved),
                    eye_t.evaluate(1, curved),
                    eye_t.evaluate(2, curved),
                ),
                target: Vec3::new(
                    target_t.evaluate(0, curved),
                    target_t.evaluate(1, curved),
                    target_t.evaluate(2, curved),
                ),
                roll: rf_t.evaluate(1, curved),
                focal_length: rf_t.evaluate(0, curved),
            },
            None => {
                let eye = self.start_point.eye.lerp(self.end_point.eye, curved);
                let target = self.start_point.target.lerp(self.end_point.target, curved);
                CameraFrame {
                    eye,
                    target,
                    roll: self.start_point.roll
                        + (self.end_point.roll - self.start_point.roll) * curved,
                    focal_length: self.start_point.focal_length
                        + (self.end_point.focal_length - self.start_point.focal_length) * curved,
                }
            }
        };

        let frame = if let Some(attach) = self.attach.as_mut() {
            let one_point = self.resource.path_mode() == CameraPathMode::Locked
                && !self.resource.points.is_empty();
            match live_attach {
                Some(live) if one_point => attach.smoothed = live,
                Some(live) if attach.interp > 0.0 => {
                    attach.smoothed = lerp_matrix(attach.smoothed, live, attach.interp);
                }
                _ => {}
            }
            // The path points are local to the attach actor; the matrix carries the evaluated
            // eye/at out to world (CameraTask.cpp OnMove's VirtProcessor15 pair).
            CameraFrame {
                eye: attach.smoothed.transform_point3(frame.eye),
                target: attach.smoothed.transform_point3(frame.target),
                roll: frame.roll,
                focal_length: frame.focal_length,
            }
        } else {
            frame
        };

        if self.elapsed_frames >= self.total_frames {
            self.done = true;
        }
        Some(frame)
    }
}

/// CameraTask.cpp OnMove: each element of the smoothed matrix steps toward the live matrix by
/// the interp factor.
fn lerp_matrix(smoothed: Mat4, live: Mat4, t: f32) -> Mat4 {
    Mat4::from_cols(
        smoothed.col(0).lerp(live.col(0), t),
        smoothed.col(1).lerp(live.col(1), t),
        smoothed.col(2).lerp(live.col(2), t),
        smoothed.col(3).lerp(live.col(3), t),
    )
}

/// The one-actor attach matrix (attach modes 1 and 2): origin at the actor's EID point,
/// rotation the actor's yaw.
pub fn attach_matrix(actor: &Transform, model_point: Vec3) -> Mat4 {
    Mat4::from_translation(eid_world_point(actor, model_point)) * Mat4::from_quat(actor.rotation)
}

/// An EID point in Bevy world space. The point is authored in the model's DAT frame, so it
/// converts to Bevy with mzb_to_bevy and then rides the wire entity's transform (position +
/// yaw, scale 1).
pub fn eid_world_point(actor: &Transform, model_point: Vec3) -> Vec3 {
    actor
        .to_matrix()
        .transform_point3(kuluu_render_actors::scene::mzb_to_bevy(
            kuluu_snapshot::Vec3 {
                x: model_point.x,
                y: model_point.y,
                z: model_point.z,
            },
        ))
}

/// The two-actor attach matrix (attach modes 3 and 6): origin at `origin`, local +X toward
/// `facing`. The reference builds the rotation from a yaw and a pitch with no roll. Kuluu
/// pitches about Z and then yaws about the vertical axis, so local Z stays horizontal and
/// local +Y leans up. That order is inferred from the angles the reference passes; a paired
/// frame has not confirmed it yet. Coincident points give the unrotated frame at `origin`.
pub fn toward_matrix(origin: Vec3, facing: Vec3) -> Mat4 {
    let d = facing - origin;
    let yaw = (-d.z).atan2(d.x);
    let pitch = d.y.atan2(d.x.hypot(d.z));
    Mat4::from_translation(origin)
        * Mat4::from_quat(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch))
}

/// The locator's point in the actor's model frame, or None for the special locators
/// ([`ffxi_dat::camera::EID_NORMAL_MAX`] and up), which need collision or a nearest-actor search.
/// The above-head locator is the static table offset times the model scale: no pose moves it.
/// Every other locator is the posed skeleton reference. An actor with no loaded model, or a
/// locator its table lacks, gives the actor's position
/// (docs/camera-route-one-point-live-attach-implement-084c-w821-20261227.json).
pub fn eid_model_point(
    locator: u32,
    render: Option<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> Option<Vec3> {
    if locator >= ffxi_dat::camera::EID_NORMAL_MAX {
        return None;
    }
    let locator = locator as usize;
    let point = render.and_then(|render| {
        if locator == ffxi_dat::skel::standard_position::ABOVE_HEAD {
            ffxi_actor::skeleton_instance::nameplate_locator_offset(
                &render.skeleton,
                Vec3::splat(render.scale),
            )
        } else {
            render.standard_point(locator).filter(|p| p.is_finite())
        }
    });
    Some(point.unwrap_or(Vec3::ZERO))
}

// The skeleton references a camera actor supplies the view from, and the view that a full matrix
// element asks for (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
const ACTOR_CAMERA_EYE: usize = 23;
const ACTOR_CAMERA_LOOK_AT: usize = 24;
const ACTOR_CAMERA_LENS: usize = 28;
const ACTOR_CAMERA_FULL_ROLL_DEGREES: f32 = 60.0;
const ACTOR_CAMERA_FULL_FOCAL_LENGTH: f32 = 200.0;

/// The view a camera actor asks for. The eye and the look-at point are attachment points of the
/// model. The heading of the lens joint's X axis scales the roll, and the lift of its Y axis
/// scales the focal length. The axes keep the joint's scale, because the camera clips animate the
/// roll and the zoom as the X and Y scale of that joint
/// (docs/actor-camera-lens-scale-static-read-implement-2d89-w266-20261230.json). The reference
/// drops a look-at point that coincides with the eye, so the view then keeps turning toward
/// `last_look_at`.
///
/// None when the model has no such attachment points, or when its lens gives no focal length to
/// project with.
///
/// Unverified: what the reference draws for a lens with a Y scale of 0. Only clip `i010` of file
/// 69783 has one. Check: capture routine `i001` of that file on a camera actor.
fn actor_camera_frame(
    actor: &Transform,
    render: &kuluu_render_actors::ffxi_actor_render::FfxiRenderActor,
    last_look_at: Vec3,
) -> Option<CameraFrame> {
    let point = |slot| {
        render
            .standard_point(slot)
            .filter(|point| point.is_finite())
            .map(|point| eid_world_point(actor, point))
    };
    let eye = point(ACTOR_CAMERA_EYE)?;
    let look_at = point(ACTOR_CAMERA_LOOK_AT)?;
    let lens = render.skeleton.references.get(ACTOR_CAMERA_LENS)?;
    let lens = render.world_pose().get(lens.index)?;
    let basis = ffxi_to_bevy_basis();
    let to_dat_world = basis.inverse() * actor.rotation * basis;
    let axis = |column: Vec4| to_dat_world * column.truncate();
    let focal_length = ACTOR_CAMERA_FULL_FOCAL_LENGTH * axis(lens.y_axis).y;
    (focal_length > 0.0).then(|| CameraFrame {
        eye,
        target: if look_at == eye {
            last_look_at
        } else {
            look_at
        },
        roll: ACTOR_CAMERA_FULL_ROLL_DEGREES.to_radians() * axis(lens.x_axis).z,
        focal_length,
    })
}

/// The frame an unlocked event hands the player free camera this frame, or None.
///
/// Reference observation (docs/event-route-free-camera-cs15-observations-20261220.json): without a
/// DEFCAMERA 0x46 case 1 lock, the reference free camera keeps running during an event. A route
/// frame overrides its eye and look-at at the start of the frame. The free camera then eases the
/// look-at toward the player, holds the eye in its distance band and clips it against the active
/// map collision. A MAPLOAD re-seats it the same way. The free camera reads this resource and runs
/// its normal step from it.
///
/// While a route frame is pending, the reference draws that frame, not the free step: the view
/// matrix eye is the route eye and it looks at the route target. The free camera that reads this
/// resource is the single writer of the drawn view. It draws a route frame as is and draws its
/// own step when the resource is None. When the route ends, nothing holds its eye or look-at. A
/// MAPLOAD seat only re-seats the free step, which is drawn.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct CutsceneCameraOverride(pub Option<FreeCameraSeed>);

/// Where an unlocked event re-seats the free camera this frame.
#[derive(Debug, Clone, Copy)]
pub enum FreeCameraSeed {
    /// A pending route frame: the drawn view, and the start of the free step under it.
    Route(CameraFrame),
    /// A MAPLOAD seat: the start of the free step, which is drawn.
    Seat(CameraFrame),
}

impl FreeCameraSeed {
    /// The frame the free step starts from.
    pub fn frame(self) -> CameraFrame {
        match self {
            Self::Route(frame) | Self::Seat(frame) => frame,
        }
    }

    /// The frame drawn in place of the free step, if any.
    pub fn drawn(self) -> Option<CameraFrame> {
        match self {
            Self::Route(frame) => Some(frame),
            Self::Seat(_) => None,
        }
    }
}

/// Reference observation (docs/event-route-free-camera-cs15-observations-20261220.json, samples at
/// +6.6 s and +46.3 s): an unlocked MAPLOAD re-seats the free camera at native eye (0, -1.7, 0)
/// looking at (0, -1.7, 1). Bevy space is (x, -y, -z).
const MAPLOAD_SEAT_EYE: Vec3 = Vec3::new(0.0, 1.7, 0.0);
const MAPLOAD_SEAT_TARGET: Vec3 = Vec3::new(0.0, 1.7, -1.0);

/// The running camera route, singular: retail's CameraManager::CurrentCameraTask is one task,
/// and CreateCameraTask deletes the prior one before installing the new.
#[derive(Resource, Default)]
pub struct CutsceneCameraTasks {
    current: Option<CutsceneCameraTask>,
    /// The kind 0x06 chunk that `current` runs along, when a routine stage started it.
    current_id: Option<[u8; 4]>,
    /// The last frame applied while the scene held the camera. While locked with no active
    /// task, retail's user-control-disabled operator camera stays where the finished route
    /// left it (research/XiEvents/OpCodes/0x0046.md: case 1 disables control; only case 0
    /// kills all tasks and re-seats the chase at the player), so this frame is re-applied over
    /// resolve_camera's chase writes until the lock releases.
    held: Option<CameraFrame>,
    /// Route stages of running routines that have not reached their fire frame.
    queued: Vec<QueuedCameraRoute>,
    /// Route end stages that have not reached their fire frame.
    queued_ends: Vec<QueuedRouteEnd>,
    /// The actor whose attachment points drive the camera, over any running route.
    actor_camera: Option<Entity>,
    /// The look-at point of the last frame that a route or a camera actor drew.
    look_at: Option<Vec3>,
    /// The focal length of that frame. It outlives the route: see [`Self::route_focal`].
    route_focal: Option<f32>,
}

/// A camera route stage that fires later in its routine. Each stage starts at its own frame and
/// replaces the running route. Ferry event 200 of zone 249 plays routine `s010` of DAT 30853:
/// `c101` at frame 0, `c103` at 1260 and `c104` at 1920.
#[derive(Debug, Clone)]
pub struct QueuedCameraRoute {
    /// Seconds on the routine clock until the stage fires.
    pub wait_secs: f32,
    /// The routine that owns the stage, for logs.
    pub routine: [u8; 4],
    /// The kind 0x06 chunk the stage names, for logs.
    pub id: [u8; 4],
    pub camera: CameraResource,
    /// The stage duration in routine frames, already scaled by the cue's duration operand.
    pub total_frames: f32,
    /// The cue's actor, which a route attaches to as the caster.
    pub actor: Entity,
    /// The cue's partner, which a route attaches to as the target.
    pub target: Option<Entity>,
}

/// A camera route end stage (0xB0) that fires later in its routine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueuedRouteEnd {
    /// Seconds on the routine clock until the stage fires.
    pub wait_secs: f32,
    /// The kind 0x06 chunk whose route ends.
    pub id: [u8; 4],
}

impl CutsceneCameraTasks {
    pub fn start(&mut self, task: CutsceneCameraTask) {
        self.current = Some(task);
        self.current_id = None;
    }

    /// [`Self::start`] for the route of the kind 0x06 chunk `id`, which [`Self::end_route`] ends.
    pub fn start_route(&mut self, id: [u8; 4], task: CutsceneCameraTask) {
        self.start(task);
        self.current_id = Some(id);
    }

    /// Ends the running route if it runs along the chunk `id`. The camera then goes on as after a
    /// route that ran out. A queued start of `id` stays queued.
    ///
    /// Policy: the reference compares the resource, not its name. Two files of one event that
    /// share a route name are told apart there and not here.
    pub fn end_route(&mut self, id: [u8; 4]) {
        let ends = self.current.is_some() && self.current_id == Some(id);
        info!(
            target: "kuluu_render::scheduler_runtime",
            camera = %String::from_utf8_lossy(&id),
            ends,
            "camera route end stage"
        );
        if ends {
            self.current = None;
            self.current_id = None;
        }
    }

    /// Hold a route end stage until its fire frame.
    pub fn queue_end(&mut self, end: QueuedRouteEnd) {
        self.queued_ends.push(end);
    }

    /// [`Self::take_due`] for the route end stages.
    pub fn take_due_ends(&mut self, dt_secs: f32) -> Vec<QueuedRouteEnd> {
        for end in &mut self.queued_ends {
            end.wait_secs -= dt_secs;
        }
        let (mut due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queued_ends)
            .into_iter()
            .partition(|end| end.wait_secs <= 0.0);
        self.queued_ends = waiting;
        due.sort_by(|a, b| a.wait_secs.total_cmp(&b.wait_secs));
        due
    }

    /// Hold a route stage until its fire frame.
    pub fn queue(&mut self, route: QueuedCameraRoute) {
        self.queued.push(route);
    }

    pub fn has_queued(&self) -> bool {
        !self.queued.is_empty() || !self.queued_ends.is_empty()
    }

    /// Advance the queued stages by `dt_secs` and take the ones whose fire frame has come, in
    /// fire order.
    pub fn take_due(&mut self, dt_secs: f32) -> Vec<QueuedCameraRoute> {
        for route in &mut self.queued {
            route.wait_secs -= dt_secs;
        }
        let (mut due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queued)
            .into_iter()
            .partition(|route| route.wait_secs <= 0.0);
        self.queued = waiting;
        due.sort_by(|a, b| a.wait_secs.total_cmp(&b.wait_secs));
        due
    }

    pub fn is_active(&self) -> bool {
        self.current.is_some()
    }

    /// `actor` drives the camera from here on.
    pub fn take_actor_camera(&mut self, actor: Entity) {
        self.actor_camera = Some(actor);
    }

    /// `actor` stops driving the camera. A camera that another actor took stays with it.
    pub fn release_actor_camera(&mut self, actor: Entity) {
        if self.actor_camera == Some(actor) {
            self.actor_camera = None;
        }
    }

    /// The actor that drives the camera, if any.
    pub fn actor_camera(&self) -> Option<Entity> {
        self.actor_camera
    }

    /// The frame held while the lock outlives its route, if any.
    pub fn held(&self) -> Option<CameraFrame> {
        self.held
    }

    /// Remember a route's applied frame so the hold can keep it after the route drains.
    pub fn set_held(&mut self, frame: CameraFrame) {
        self.held = Some(frame);
    }

    /// The focal length that the event's last drawn route set, if it set one.
    ///
    /// Reference observation (docs/camera-space-haze-event-focal-reference-implement-084c-w685-20261226.json):
    /// each shot of zone 31 event 15 sets the view focal. It stays through the waits after a route
    /// ends, until the next shot. The view zoom returns after the event.
    pub fn route_focal(&self) -> Option<f32> {
        self.route_focal
    }

    pub fn set_route_focal(&mut self, focal_length: f32) {
        self.route_focal = Some(focal_length);
    }

    /// The running route's live attach matrix (CameraTask.cpp OnMove recomputes it from the
    /// actors' current state before each lerp); None for a world-space route or when the
    /// attach does not resolve. `self_attach` replaces the local player's rendered Transform,
    /// which lags its pose, as at the route's start.
    fn live_attach_matrix(
        &self,
        q_attach: &Query<
            &Transform,
            (
                With<kuluu_render_core::components::WorldEntity>,
                Without<OperatorCamera>,
            ),
        >,
        q_self: &Query<(), With<kuluu_render_core::components::IsSelf>>,
        self_attach: Option<Transform>,
        q_children: &Query<&Children>,
        q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    ) -> Option<Mat4> {
        let attach = self.current.as_ref()?.attach.as_ref()?;
        attach
            .frame
            .matrix(|at| {
                let xform = q_attach.get(at.actor).map_err(|_| ())?;
                let render = q_children
                    .get(at.actor)
                    .ok()
                    .and_then(|children| children.iter().find_map(|c| q_render.get(c).ok()));
                let point = eid_model_point(at.locator, render).ok_or(())?;
                let xform = match self_attach {
                    Some(self_attach) if q_self.contains(at.actor) => self_attach,
                    _ => *xform,
                };
                Ok::<_, ()>((xform, point))
            })
            .ok()
    }

    /// Advance the running route by `dt_secs`; None when there is no route or it has run out.
    /// `live_attach` feeds the attached route's smoothed matrix (see
    /// [`CutsceneCameraTask::advance`]).
    pub fn advance(&mut self, dt_secs: f32, live_attach: Option<Mat4>) -> Option<CameraFrame> {
        let frame = self.current.as_mut()?.advance(dt_secs, live_attach);
        if self.current.as_ref().is_some_and(|t| t.done) {
            self.current = None;
        }
        frame
    }

    /// Forget the held frame and keep any running route: an unlocked camera holds nothing.
    pub fn release_hold(&mut self) {
        self.held = None;
    }

    /// The session ended or the lock released: drop route, queued stages, camera actor and hold so
    /// the chase camera resumes on the next frame.
    pub fn clear(&mut self) {
        self.current = None;
        self.current_id = None;
        self.held = None;
        self.queued.clear();
        self.queued_ends.clear();
        self.actor_camera = None;
        self.look_at = None;
        self.route_focal = None;
    }
}

/// The default chase state that END_AT_CURRENT_POS and an invalid route substitute
/// (docs/default-chase-frame-static-read-implement-5f9d-w59-20261228.json). In third person the
/// eye stands DEFAULT_CHASE_STANDOFF behind the actor along its facing, at the height of
/// `above_head` (the actor's above-head skeleton reference in world space, else the pivot), and
/// looks at the pivot. In first person it is the first-person eye, looking ahead. The focal is the
/// default for the view mode.
pub fn default_chase_endpoint(
    self_t: &Transform,
    baked: Option<&BakedActor>,
    above_head: Option<Vec3>,
    standing: Option<&StandingCameraLocator>,
    first_person: bool,
) -> Endpoint {
    let forward = self_t.rotation * Vec3::X;
    let facing = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::NEG_Z);
    let (eye, target, focal_length) = if first_person {
        let eye = kuluu_render_actors::scene::first_person_eye(self_t, standing, 0.0);
        (
            eye,
            eye + facing * FIRST_PERSON_LOOK_AHEAD,
            ffxi_dat::camera::DEFAULT_FOCAL_LENGTH_FIRST_PERSON,
        )
    } else {
        let anchor =
            self_t.translation + Vec3::Y * kuluu_render_actors::scene::third_person_anchor_y(baked);
        let mut eye = anchor - facing * DEFAULT_CHASE_STANDOFF;
        eye.y = above_head.map_or(anchor.y, |head| head.y);
        (
            eye,
            anchor,
            ffxi_dat::camera::DEFAULT_FOCAL_LENGTH_THIRD_PERSON,
        )
    };
    Endpoint {
        eye,
        target,
        roll: 0.0,
        focal_length,
    }
}

/// The operator camera's current state in the units a route substitutes: eye and look-at from
/// its transform, roll 0 (Bevy cameras carry no roll outside routes), focal length inverted
/// out of the projection with retail's fixed half-height.
pub fn capture_current_camera(cam_t: &Transform, proj: &Projection) -> Option<CurrentCameraState> {
    let Projection::Perspective(p) = proj else {
        return None;
    };
    let focal = RETAIL_PROJECTION_HALF_HEIGHT / (p.fov * 0.5).tan();
    Some(CurrentCameraState {
        eye: cam_t.translation,
        target: cam_t.translation + cam_t.rotation * Vec3::NEG_Z,
        roll: 0.0,
        focal_length: focal,
    })
}

/// The camera route a cutscene scheduler routine started (research/XiEvents/OpCodes/0x0045.md):
/// advance it and hand its frame to whoever owns the operator camera this frame.
///
/// While [`CutsceneMode::camera_locked`] holds, the route writes the operator camera's transform
/// and projection itself, and its last frame is held over resolve_camera's chase writes until
/// the lock ends. Event 503 holds its camera from +037F7 to +04683 across all
/// its MESWAITs. A lock with no route yet captures the operator state once and freezes it.
///
/// Without the lock the frame goes to [`CutsceneCameraOverride`] and the transform is left to
/// resolve_camera, which runs after this system. It draws that frame and starts its free step from
/// it. The projection focal length is still written here. When the route ends, nothing holds its
/// eye or look-at. Only its focal stays ([`CutsceneCameraTasks::route_focal`]).
/// An unlocked MAPLOAD re-seats the free camera through the same override.
/// An app without the override resource, or a first-person view, has no free camera to seed,
/// so the route writes the transform itself.
#[cfg(not(target_arch = "wasm32"))]
pub fn advance_cutscene_camera_task(
    time: Res<Time>,
    routine_clock: Option<Res<crate::scheduler_runtime::RoutineClock>>,
    (mode, camera_mode): (
        Res<CutsceneMode>,
        Option<Res<kuluu_render_core::view_camera::CameraMode>>,
    ),
    settings: Res<GraphicsSettings>,
    events: Res<EventLog>,
    mut tasks: ResMut<CutsceneCameraTasks>,
    mut free_seed: Option<ResMut<CutsceneCameraOverride>>,
    mut scene_eye: Option<ResMut<kuluu_render_core::view_camera::SceneLoadEye>>,
    mut cursor: Local<u64>,
    mut logged_start: Local<bool>,
    mut q_cam: Query<(&mut Transform, &mut Projection), With<OperatorCamera>>,
    q_attach: Query<
        &Transform,
        (
            With<kuluu_render_core::components::WorldEntity>,
            Without<OperatorCamera>,
        ),
    >,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    (q_self, placement, state): (
        Query<(), With<kuluu_render_core::components::IsSelf>>,
        Option<Res<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
        Option<Res<kuluu_render_core::snapshot::SceneState>>,
    ),
) {
    let free_camera = !mode.camera_locked
        && camera_mode
            .as_deref()
            .is_none_or(|m| matches!(m, kuluu_render_core::view_camera::CameraMode::Chase));
    if let Some(free) = free_seed.as_deref_mut() {
        free.0 = None;
    }
    let mut seed = free_seed.as_deref_mut().filter(|_| free_camera);
    let mut set_scene_eye = |eye: Option<Vec3>| {
        if let Some(scene_eye) = scene_eye.as_deref_mut() {
            scene_eye.0 = eye;
        }
    };
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            // The camera stays where the event left it, with its focal length.
            kuluu_snapshot::ViewerEvent::CutsceneEnded if mode.camera_kept && mode.camera_locked => {
                tasks.clear();
                set_scene_eye(None);
                *logged_start = false;
            }
            kuluu_snapshot::ViewerEvent::CutsceneEnded
            | kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. }
            // DEFCAMERA case 0: retail kills every camera task
            // (research/XiEvents/OpCodes/0x0046.md); drop route and hold, hand the focal
            // back to the settings default. kuluu-render-world's
            // apply_cutscene_camera_seats owns the chase re-seat.
            | kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::CameraLock { lock: false },
            } => {
                tasks.clear();
                set_scene_eye(None);
                if let Some(seed) = seed.as_deref_mut() {
                    seed.0 = None;
                }
                *logged_start = false;
                restore_projection(&settings, &mut q_cam);
            }
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::SceneMapRestore,
            } => set_scene_eye(None),
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::SceneMapLoad { .. },
            } => {
                set_scene_eye(Some(MAPLOAD_SEAT_EYE));
                if let Some(seed) = seed.as_deref_mut() {
                    let focal_length = q_cam
                        .iter()
                        .next()
                        .and_then(|(cam_t, proj)| capture_current_camera(cam_t, proj))
                        .map_or(ffxi_dat::camera::DEFAULT_FOCAL_LENGTH_THIRD_PERSON, |c| {
                            c.focal_length
                        });
                    seed.0 = Some(FreeCameraSeed::Seat(CameraFrame {
                        eye: MAPLOAD_SEAT_EYE,
                        target: MAPLOAD_SEAT_TARGET,
                        roll: 0.0,
                        focal_length,
                    }));
                }
            }
            _ => {}
        }
    }
    *cursor = total;
    if !mode.camera_locked {
        tasks.release_hold();
        set_scene_eye(None);
    }

    // A route drives the camera without a DEFCAMERA lock too: Monarch Linn event 15 runs its
    // scene shots with no 0x46 (docs/monarch-linn-cs15-scene-camera-20261215.json). Only the
    // lock freezes a camera that no route moved.
    let self_attach = state.as_deref().map(|state| {
        crate::scheduler_runtime::self_attach_transform(
            placement.as_deref(),
            &state.snapshot.drawn_self_pos(),
        )
    });
    let live = tasks.live_attach_matrix(&q_attach, &q_self, self_attach, &q_children, &q_render);
    let dt = crate::scheduler_runtime::routine_delta_secs(&time, routine_clock.as_deref());
    let route = tasks.advance(dt, live);
    let actor_frame = tasks.actor_camera().and_then(|actor| {
        let xform = q_attach.get(actor).ok()?;
        let render = q_children
            .get(actor)
            .ok()?
            .iter()
            .find_map(|child| q_render.get(child).ok())?;
        let last_look_at = tasks
            .held()
            .map(|held| held.target)
            .or(tasks.look_at)
            .or_else(|| {
                let (cam_t, proj) = q_cam.iter().next()?;
                capture_current_camera(cam_t, proj).map(|camera| camera.target)
            })?;
        actor_camera_frame(xform, render, last_look_at)
    });
    let Some(frame) = actor_frame.or(route) else {
        tasks.look_at = None;
        let held = match tasks.held() {
            Some(held) => Some(held),
            None if mode.camera_locked => q_cam
                .iter()
                .next()
                .and_then(|(cam_t, proj)| capture_current_camera(cam_t, proj))
                .map(CameraFrame::from),
            None => None,
        };
        if let Some(held) = held {
            tasks.set_held(held);
            apply_frame(&held, &mut q_cam);
        } else if *logged_start {
            tracing::debug!(
                target: "kuluu_render::cutscene_camera",
                "cutscene camera route finished"
            );
            *logged_start = false;
        }
        return;
    };
    set_scene_eye(None);
    tasks.look_at = Some(frame.target);
    tasks.set_route_focal(frame.focal_length);
    if !*logged_start {
        tracing::debug!(
            target: "kuluu_render::cutscene_camera",
            eye = ?frame.eye,
            target = ?frame.target,
            focal_length = frame.focal_length,
            roll = frame.roll,
            locked = mode.camera_locked,
            "cutscene camera route first frame"
        );
        *logged_start = true;
    }
    match seed {
        Some(seed) => {
            seed.0 = Some(FreeCameraSeed::Route(frame));
            for (_cam_t, mut proj) in q_cam.iter_mut() {
                frame.apply_focal(&mut proj);
            }
        }
        None => {
            if mode.camera_locked {
                tasks.set_held(frame);
            }
            apply_frame(&frame, &mut q_cam);
        }
    }
}

/// One route frame onto the operator camera: eye and look-at with the roll of
/// [`CameraFrame::up`], focal length inverted into the projection with retail's fixed
/// half-height.
fn apply_frame(
    frame: &CameraFrame,
    q_cam: &mut Query<(&mut Transform, &mut Projection), With<OperatorCamera>>,
) {
    for (mut cam_t, mut proj) in q_cam.iter_mut() {
        frame.apply(&mut cam_t, &mut proj);
    }
}

impl CameraFrame {
    /// The up axis that draws this frame's roll: Bevy's look_at takes an up axis rather than a
    /// roll angle. A positive route roll raises the camera's right side
    /// (docs/cutscene-timing-specs-implement-8d80-w9-20261223.json). Every camera that draws a
    /// route frame takes its up axis from here.
    pub fn up(&self) -> Vec3 {
        let dir = (self.target - self.eye).normalize_or(Vec3::NEG_Z);
        Quat::from_axis_angle(dir, -self.roll) * Vec3::Y
    }

    pub fn apply(&self, cam_t: &mut Transform, proj: &mut Projection) {
        cam_t.translation = self.eye;
        cam_t.look_at(self.target, self.up());
        self.apply_focal(proj);
    }

    /// The frame's focal length inverted into the projection with retail's fixed half-height.
    pub fn apply_focal(&self, proj: &mut Projection) {
        if let Projection::Perspective(p) = proj {
            p.fov = 2.0 * (RETAIL_PROJECTION_HALF_HEIGHT / self.focal_length).atan();
        }
    }
}

/// Tells every actor model whether it drives the event camera, from the one owner of that state.
/// An event end, a zone change and a camera that another actor takes all clear the old driver's
/// mark, and a model that is rebuilt during the event gets it back.
pub fn mark_actor_camera_driver(
    tasks: Res<CutsceneCameraTasks>,
    mut q_actors: Query<(
        &ChildOf,
        &mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor,
    )>,
) {
    for (parent, mut actor) in &mut q_actors {
        let drives = tasks.actor_camera() == Some(parent.parent());
        if actor.drives_event_camera() != drives {
            actor.set_drives_event_camera(drives);
        }
    }
}

fn restore_projection(
    settings: &GraphicsSettings,
    q_cam: &mut Query<(&mut Transform, &mut Projection), With<OperatorCamera>>,
) {
    for (_cam_t, mut proj) in q_cam.iter_mut() {
        if let Projection::Perspective(p) = proj.as_mut() {
            p.fov = settings.fov_deg.to_radians();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::view_camera::SceneLoadEye;

    fn point(position: [f32; 3], focal: f32, target: [f32; 3], roll: f32) -> CameraControlPoint {
        CameraControlPoint {
            position,
            focal_length: focal,
            target,
            roll,
            param: [0.0; 3],
        }
    }

    fn resource(
        smoothing: CameraSmoothType,
        flags: u16,
        points: Vec<CameraControlPoint>,
    ) -> CameraResource {
        CameraResource {
            name: *b"tst1",
            attachment_info: 0,
            interp_factor: 0,
            flags: ffxi_dat::camera::CameraFlags::from_u16(flags),
            smoothing,
            points,
        }
    }

    fn current_state() -> CurrentCameraState {
        CurrentCameraState {
            eye: Vec3::new(1.0, 2.0, 3.0),
            target: Vec3::new(4.0, 5.0, 6.0),
            roll: 0.0,
            focal_length: 350.0,
        }
    }

    fn default_chase() -> Endpoint {
        Endpoint {
            eye: Vec3::new(-2.0, 1.0, 0.0),
            target: Vec3::new(1.0, 1.0, 0.0),
            roll: 0.0,
            focal_length: 350.0,
        }
    }

    /// An on-foot player body facing +X with its feet at (10, 1, 20).
    fn standing_player() -> (Transform, BakedActor) {
        let baked = BakedActor {
            min_mesh_y: 0.0,
            actor_height: 2.0,
            skeleton_span: Some(1.8),
            riding_span: None,
        };
        (Transform::from_xyz(10.0, 1.0, 20.0), baked)
    }

    #[test]
    fn the_default_chase_eye_sits_at_the_above_head_height_and_looks_at_the_pivot() {
        let (body, baked) = standing_player();
        let above_head = Vec3::new(10.0, 3.4, 20.0);
        let end = default_chase_endpoint(&body, Some(&baked), Some(above_head), None, false);
        let pivot = 1.0 + 0.6 * 1.8;
        assert!((end.eye - Vec3::new(7.0, 3.4, 20.0)).length() < 1e-5);
        assert!((end.target - Vec3::new(10.0, pivot, 20.0)).length() < 1e-5);
        assert_eq!(
            end.focal_length,
            ffxi_dat::camera::DEFAULT_FOCAL_LENGTH_THIRD_PERSON
        );

        let no_locator = default_chase_endpoint(&body, Some(&baked), None, None, false);
        assert!((no_locator.eye - Vec3::new(7.0, pivot, 20.0)).length() < 1e-5);
        assert_eq!(no_locator.target, end.target);
    }

    #[test]
    fn the_first_person_default_chase_frame_is_the_first_person_eye_looking_ahead() {
        let (body, baked) = standing_player();
        let standing = StandingCameraLocator { rise: Some(1.8) };
        let end = default_chase_endpoint(
            &body,
            Some(&baked),
            Some(Vec3::new(10.0, 3.4, 20.0)),
            Some(&standing),
            true,
        );
        let eye = kuluu_render_actors::scene::first_person_eye(&body, Some(&standing), 0.0);
        assert!((end.eye - eye).length() < 1e-5);
        assert!((end.eye - Vec3::new(9.5, 1.0 + 0.91 * 1.8, 20.0)).length() < 1e-5);
        assert!((end.target - (eye + Vec3::X * 5.0)).length() < 1e-5);
        assert_eq!(
            end.focal_length,
            ffxi_dat::camera::DEFAULT_FOCAL_LENGTH_FIRST_PERSON
        );
    }

    #[test]
    fn progression_curves_hit_their_endpoints_and_midpoint() {
        // Every curve maps 0 -> 0 and 1 -> 1 (CameraTask.cpp Smooth).
        for smoothing in [
            CameraSmoothType::Linear,
            CameraSmoothType::Decelerate,
            CameraSmoothType::Accelerate,
            CameraSmoothType::DecelerateToMidpointThenAccelerate,
            CameraSmoothType::AccelerateAndDecelerate,
        ] {
            assert!(
                (progression_curve(smoothing, 0.0)).abs() < 1e-6,
                "{smoothing:?} at 0"
            );
            assert!(
                (progression_curve(smoothing, 1.0) - 1.0).abs() < 1e-5,
                "{smoothing:?} at 1"
            );
        }

        // The midpoint shapes: decelerate leads, accelerate lags, the two compound curves sit
        // exactly on 0.5 by symmetry (CameraTask.cpp Smooth's sin/cos forms).
        assert!(progression_curve(CameraSmoothType::Decelerate, 0.5) > 0.7);
        assert!(progression_curve(CameraSmoothType::Accelerate, 0.5) < 0.3);
        assert!(
            (progression_curve(CameraSmoothType::DecelerateToMidpointThenAccelerate, 0.5) - 0.5)
                .abs()
                < 1e-6
        );
        assert!(
            (progression_curve(CameraSmoothType::AccelerateAndDecelerate, 0.5) - 0.5).abs() < 1e-6
        );

        assert_eq!(
            progression_curve(CameraSmoothType::Keyframe(0x4B), 0.25),
            0.25,
            "keyframe falls back to linear time"
        );
    }

    #[test]
    fn straight_path_interpolates_the_midpoint() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![
                    point([0.0; 3], 280.0, [0.0, 1.0, 0.0], 0.0),
                    point([4.0, 0.0, 0.0], 682.0, [4.0, 1.0, 0.0], 0.5),
                ],
            ),
            100.0,
            current_state(),
            default_chase(),
            None,
        );

        let frame = task
            .advance(50.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .unwrap();
        assert!((frame.eye - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-4);
        assert!((frame.target - Vec3::new(2.0, -1.0, 0.0)).length() < 1e-4);
        assert!((frame.focal_length - 481.0).abs() < 1e-2);
        assert!((frame.roll - 0.25).abs() < 1e-5);

        let last = task
            .advance(50.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .unwrap();
        assert!(
            (last.eye - Vec3::new(4.0, 0.0, 0.0)).length() < 1e-4,
            "last frame on the end point"
        );
        assert!(task
            .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .is_none());
    }

    fn long_route() -> CutsceneCameraTask {
        let points = vec![
            point([0.0; 3], 280.0, [0.0, 1.0, 0.0], 0.0),
            point([4.0, 0.0, 0.0], 280.0, [4.0, 1.0, 0.0], 0.0),
        ];
        CutsceneCameraTask::start(
            &resource(CameraSmoothType::Linear, 0, points),
            3600.0,
            current_state(),
            default_chase(),
            None,
        )
    }

    #[test]
    fn an_end_stage_ends_only_the_route_it_names() {
        let mut tasks = CutsceneCameraTasks::default();
        tasks.start_route(*b"rm00", long_route());
        tasks.end_route(*b"rm01");
        assert!(tasks.is_active());
        tasks.end_route(*b"rm00");
        assert!(!tasks.is_active());

        // The name of an ended route does not stay with a route that no stage started.
        tasks.start(long_route());
        tasks.end_route(*b"rm00");
        assert!(tasks.is_active());
    }

    #[test]
    fn a_later_end_stage_waits_for_its_frame_and_a_scene_end_drops_it() {
        let end = |wait_secs, id| QueuedRouteEnd { wait_secs, id };
        let mut tasks = CutsceneCameraTasks::default();
        tasks.queue_end(end(2.0, *b"rm01"));
        tasks.queue_end(end(1.0, *b"rm00"));
        assert!(tasks.has_queued());
        assert!(tasks.take_due_ends(0.5).is_empty());
        let due: Vec<_> = tasks.take_due_ends(2.0).iter().map(|e| e.id).collect();
        assert_eq!(due, [*b"rm00", *b"rm01"]);
        assert!(!tasks.has_queued());

        tasks.queue_end(end(1.0, *b"rm00"));
        tasks.clear();
        assert!(!tasks.has_queued());
    }

    #[test]
    fn start_at_current_pos_substitutes_the_camera_state() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                ffxi_dat::camera::CameraFlags::START_AT_CURRENT_POS,
                vec![point([4.0, 0.0, 0.0], 350.0, [4.0, 1.0, 0.0], 0.0)],
            ),
            60.0,
            current_state(),
            default_chase(),
            None,
        );

        let frame = task
            .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .unwrap();
        assert!(
            (frame.eye - Vec3::new(1.0, 2.0, 3.0)).length() < 0.5,
            "frame zero starts on the camera's own state"
        );
    }

    #[test]
    fn end_at_current_pos_substitutes_the_default_chase_state() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                ffxi_dat::camera::CameraFlags::END_AT_CURRENT_POS,
                vec![point([0.0; 3], 280.0, [0.0, 1.0, 0.0], 0.0)],
            ),
            60.0,
            current_state(),
            default_chase(),
            None,
        );

        let dt = 1.0 / crate::scheduler_runtime::ROUTINE_FPS;
        let mut last: Option<CameraFrame> = None;
        for _ in 0..60 {
            last = Some(
                task.advance(dt, None)
                    .expect("route runs its full duration"),
            );
        }
        assert!(task.advance(dt, None).is_none());
        let last = last.expect("the final frame was emitted");
        assert!(
            (last.eye - default_chase().eye).length() < 1e-3,
            "end eye {last:?}"
        );
    }

    fn attach_start(actor: Entity, locator: u32, interp: f32, initial_matrix: Mat4) -> AttachStart {
        AttachStart {
            frame: AttachFrame::Actor(ActorLocator { actor, locator }),
            interp,
            initial_matrix,
        }
    }

    #[test]
    fn the_toward_frame_points_local_x_at_the_facing_point() {
        let origin = Vec3::new(10.0, 1.5, -4.0);
        let facing = Vec3::new(13.0, 2.5, 0.0);
        let m = toward_matrix(origin, facing);
        let d = (facing - origin).normalize();
        assert!(m.transform_point3(Vec3::ZERO).abs_diff_eq(origin, 1e-5));
        assert!(m.transform_vector3(Vec3::X).abs_diff_eq(d, 1e-5), "{m:?}");
        // No roll: local Z stays level and local Y leans up.
        let z = m.transform_vector3(Vec3::Z);
        assert!(z.y.abs() < 1e-5, "local Z {z:?}");
        assert!(m.transform_vector3(Vec3::Y).y > 0.0);
        assert!((m.determinant() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn the_toward_frame_of_level_points_is_a_pure_yaw() {
        // Facing down Bevy -Z: a quarter turn about +Y takes +X there.
        let m = toward_matrix(Vec3::ZERO, Vec3::new(0.0, 0.0, -5.0));
        let expected = Mat4::from_quat(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        assert!(m.abs_diff_eq(expected, 1e-5), "{m:?}");
        // Coincident points keep the unrotated frame at the origin.
        let p = Vec3::new(1.0, 2.0, 3.0);
        assert!(toward_matrix(p, p).abs_diff_eq(Mat4::from_translation(p), 1e-6));
    }

    #[test]
    fn a_positive_route_roll_raises_the_camera_right_side() {
        for roll in [0.1, 0.0] {
            let frame = CameraFrame {
                eye: Vec3::ZERO,
                target: Vec3::NEG_Z,
                roll,
                focal_length: 350.0,
            };
            let mut transform = Transform::default();
            frame.apply(&mut transform, &mut Projection::default());
            let right = transform.right();
            assert!((right.y - roll.sin()).abs() < 1e-6, "{right:?} at {roll}");
        }
    }

    // The two nonzero rolls of the recorded Al Zahbi shots
    // (docs/camera-route-attach-paired-retrial-implement-846d-r50-20261221.json): the drawn
    // view's YXZ roll is the route roll, as the reference's is.
    #[test]
    fn a_pitched_and_yawed_route_frame_draws_the_recorded_roll() {
        for roll in [-0.0571, -0.0142] {
            let frame = CameraFrame {
                eye: Vec3::ZERO,
                target: Vec3::new(-10.0, 2.0, -3.0),
                roll,
                focal_length: 350.0,
            };
            let mut transform = Transform::default();
            frame.apply(&mut transform, &mut Projection::default());
            let (_, _, drawn) = transform.rotation.to_euler(EulerRot::YXZ);
            assert!((drawn - roll).abs() < 0.002, "{drawn} at {roll}");
        }
    }

    #[test]
    fn mode_six_swaps_which_actor_holds_the_origin() {
        // Event 175's menu shot: the partner (target) holds the origin and the frame faces
        // the actor (caster). Mode 3 with the same actors puts the origin on the caster.
        let caster = Entity::from_raw_u32(1).unwrap();
        let target = Entity::from_raw_u32(2).unwrap();
        let caster_xform = Transform::from_xyz(4.0, 0.0, 0.0);
        let target_xform = Transform::from_xyz(0.0, 0.0, 0.0);
        let resolve = |at: ActorLocator| -> Result<(Transform, Vec3), ()> {
            let xform = if at.actor == caster {
                caster_xform
            } else {
                target_xform
            };
            Ok((xform, Vec3::new(0.0, -1.0, 0.0)))
        };
        let at = |actor| ActorLocator { actor, locator: 3 };
        let mode6 = AttachFrame::Toward {
            origin: at(target),
            facing: at(caster),
        }
        .matrix(resolve)
        .unwrap();
        // The model point (0, -1, 0) is 1 up in Bevy.
        assert!(mode6
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::Y, 1e-5));
        assert!(mode6.transform_vector3(Vec3::X).abs_diff_eq(Vec3::X, 1e-5));
        let mode3 = AttachFrame::Toward {
            origin: at(caster),
            facing: at(target),
        }
        .matrix(resolve)
        .unwrap();
        assert!(mode3
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::new(4.0, 1.0, 0.0), 1e-5));
        assert!(mode3
            .transform_vector3(Vec3::X)
            .abs_diff_eq(Vec3::NEG_X, 1e-5));
        // A route point 2 ahead in the attach frame lands between the actors in both modes.
        assert!(mode6
            .transform_point3(Vec3::new(2.0, 0.0, 0.0))
            .abs_diff_eq(Vec3::new(2.0, 1.0, 0.0), 1e-5));
    }

    #[test]
    fn a_missing_actor_fails_the_toward_frame() {
        let a = ActorLocator {
            actor: Entity::PLACEHOLDER,
            locator: 3,
        };
        let frame = AttachFrame::Toward {
            origin: a,
            facing: a,
        };
        assert_eq!(
            frame.matrix(|_| Err::<(Transform, Vec3), _>("gone")),
            Err("gone")
        );
    }

    #[test]
    fn an_attached_route_transforms_through_the_attach_matrix() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0)],
            ),
            60.0,
            current_state(),
            default_chase(),
            Some(attach_start(
                Entity::PLACEHOLDER,
                21,
                0.0,
                Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            )),
        );

        let frame = task
            .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .unwrap();
        assert!(
            (frame.eye - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-5,
            "the locked point is local to the attach actor; the frame transforms out through the attach matrix"
        );
    }

    /// The model's +X is the actor's facing; a 90-degree yaw turns it toward -Z in Bevy's
    /// right-handed Y-up space. The EID point lands at the origin plus the yaw-rotated facing
    /// offset; a local +X step keeps riding the facing.
    #[test]
    fn the_attach_matrix_carries_the_actor_origin_and_yaw() {
        let actor = Transform::from_xyz(5.0, 0.0, 0.0)
            * Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let m = attach_matrix(&actor, Vec3::new(1.0, 0.0, 0.0));
        assert!((m.transform_point3(Vec3::ZERO) - Vec3::new(5.0, 0.0, -1.0)).length() < 1e-5);
        assert!((m.transform_point3(Vec3::X) - Vec3::new(5.0, 0.0, -2.0)).length() < 1e-5);
    }

    #[test]
    fn a_zero_interp_freezes_the_start_matrix_of_a_two_point_route() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0); 2],
            ),
            60.0,
            current_state(),
            default_chase(),
            Some(attach_start(
                Entity::PLACEHOLDER,
                21,
                0.0,
                Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            )),
        );

        let live = Mat4::from_translation(Vec3::new(99.0, 0.0, 0.0));
        for _ in 0..3 {
            let frame = task
                .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, Some(live))
                .unwrap();
            assert!(
                (frame.eye - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-5,
                "the frozen start matrix wins over the live matrix"
            );
        }
    }

    /// The chocobo card scene of zone 70 event 427: camera `cho0` has one point, a zero interp
    /// factor and attach mode 3. The chocobo and the marker start on one spot, so the start
    /// matrix looks straight down; the view must recover when the chocobo walks away.
    #[test]
    fn a_one_point_route_follows_the_live_matrix_with_a_zero_interp() {
        let marker = Vec3::ZERO;
        let above_head = Vec3::new(0.0, 2.5, 0.0);
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point(
                    [-2.934, 2.788, -0.047],
                    350.266,
                    [0.0, 1.731, 0.0],
                    0.0,
                )],
            ),
            600.0,
            current_state(),
            default_chase(),
            Some(attach_start(
                Entity::PLACEHOLDER,
                2,
                0.0,
                toward_matrix(above_head, marker),
            )),
        );
        let step = 1.0 / crate::scheduler_runtime::ROUTINE_FPS;

        for walked in [Vec3::new(5.3, 0.0, 0.0), Vec3::new(-4.3, 0.0, 5.0)] {
            let live = toward_matrix(walked + above_head, marker);
            let frame = task.advance(step, Some(live)).unwrap();
            assert!(
                (frame.target - live.transform_point3(Vec3::new(0.0, -1.731, 0.0))).length() < 1e-4
            );
            assert!((frame.eye - frame.target).length() < 3.2);
            let view = (frame.target - frame.eye).normalize();
            assert!(view.y.abs() < 0.2, "the view is not level: {view:?}");
        }
    }

    #[test]
    fn the_interp_factor_steps_the_smoothed_matrix_toward_the_live_one() {
        let start = Mat4::IDENTITY;
        let live = Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0));
        let dt = 1.0 / crate::scheduler_runtime::ROUTINE_FPS;

        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0); 2],
            ),
            60.0,
            current_state(),
            default_chase(),
            Some(attach_start(Entity::PLACEHOLDER, 21, 1.0, start)),
        );
        let frame = task.advance(dt, Some(live)).unwrap();
        assert!(
            (frame.eye - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-5,
            "a full interp jumps to the live matrix in one frame"
        );

        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0); 2],
            ),
            60.0,
            current_state(),
            default_chase(),
            Some(attach_start(Entity::PLACEHOLDER, 21, 0.5, start)),
        );
        let frame = task.advance(dt, Some(live)).unwrap();
        assert!(
            (frame.eye - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-5,
            "a half interp lands halfway on the first step"
        );
    }

    #[test]
    fn a_start_at_current_pos_maps_the_camera_state_into_the_local_space() {
        let initial = Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0));
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                ffxi_dat::camera::CameraFlags::START_AT_CURRENT_POS,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0)],
            ),
            60.0,
            current_state(),
            default_chase(),
            Some(attach_start(Entity::PLACEHOLDER, 21, 0.0, initial)),
        );

        let frame = task
            .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .unwrap();
        assert!(
            (frame.eye - current_state().eye).length() < 0.5,
            "the eye round-trips to the camera's own state through the local space"
        );
    }

    #[test]
    fn a_locator_of_an_actor_without_a_model_is_the_actor_position() {
        for locator in [0, 2, 21, ffxi_dat::camera::EID_NORMAL_MAX - 1] {
            assert_eq!(eid_model_point(locator, None), Some(Vec3::ZERO));
        }
        assert_eq!(
            eid_model_point(ffxi_dat::camera::EID_NORMAL_MAX, None),
            None
        );
    }

    #[test]
    fn the_eid_point_reads_the_skeleton_reference_table() {
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_str("0000"),
            joints: vec![ffxi_dat::skel::Joint {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
                parent: None,
            }],
            references: (0..ffxi_dat::camera::EID_NORMAL_MAX)
                .map(|i| ffxi_dat::skel::JointReference {
                    index: 0,
                    rotation: [0.0; 3],
                    position_offset: [0.0, i as f32, 0.0],
                })
                .collect(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        // A pose that lifts the joint by one: the above-head locator does not follow it.
        let pose = vec![Mat4::from_translation(Vec3::NEG_Y)];
        let render = kuluu_render_actors::ffxi_actor_render::render_actor_for_test(skeleton, pose);
        for (locator, height) in [(7, 6.0), (2, 2.0)] {
            assert!(
                (eid_model_point(locator, Some(&render)).unwrap() - Vec3::new(0.0, height, 0.0))
                    .length()
                    < 1e-4
            );
        }
    }

    #[test]
    fn a_locked_route_holds_its_single_point() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([7.0, 8.0, 9.0], 500.0, [1.0, 2.0, 3.0], 0.1)],
            ),
            60.0,
            current_state(),
            default_chase(),
            None,
        );

        for _ in 0..3 {
            let frame = task
                .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
                .unwrap();
            assert!((frame.eye - Vec3::new(7.0, -8.0, -9.0)).length() < 1e-5);
            assert!((frame.focal_length - 500.0).abs() < 1e-4);
        }
    }

    #[test]
    fn a_zero_duration_locked_route_is_a_hard_cut() {
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([7.0; 3], 500.0, [1.0; 3], 0.0)],
            ),
            0.0,
            current_state(),
            default_chase(),
            None,
        );

        let frame = task
            .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .unwrap();
        assert!((frame.eye - Vec3::new(7.0, -7.0, -7.0)).length() < 1e-5);
        assert!(task
            .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
            .is_none());
    }

    /// The control points of route c002 of the Bastok opening. Its last leg is
    /// five times longer than the others; the path must not run ahead on it.
    #[test]
    fn a_spline_with_uneven_legs_advances_at_near_constant_speed() {
        let points = [
            [-43.085f32, -0.78, -24.89],
            [-53.95, -0.95, -11.29],
            [-69.64, -0.95, -9.76],
            [-157.73, -9.0, -16.04],
        ];
        let component = |i: usize| points.iter().map(|p| p[i]).collect::<Vec<f32>>();
        let track = SplineTrack::build([component(0), component(1), component(2)]).unwrap();
        let at = |t: f32| {
            Vec3::new(
                track.evaluate(0, t),
                track.evaluate(1, t),
                track.evaluate(2, t),
            )
        };
        let steps = 100;
        let mean = track.total / steps as f32;
        for i in 0..steps {
            let step = at((i + 1) as f32 / steps as f32).distance(at(i as f32 / steps as f32));
            assert!(
                step > 0.6 * mean && step < 1.5 * mean,
                "step {i} moved {step}, mean {mean}"
            );
        }
        assert!(at(1.0).distance(Vec3::from(points[3])) < 1e-3);
    }

    #[test]
    fn spline_tracks_pass_through_their_control_points() {
        // A three-point spline must sit exactly on its control points at t = 0, 0.5 and 1: the
        // Catmull-Rom basis interpolates, it does not merely approximate (Spline.cpp). The
        // chords are equal so chordal parameterization puts the middle point at t = 0.5.
        let mut task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![
                    point([0.0; 3], 280.0, [0.0; 3], 0.0),
                    point([1.0, 2.0, 3.0], 500.0, [4.0, 5.0, 6.0], 0.1),
                    point([2.0, 4.0, 6.0], 682.0, [7.0, 8.0, 9.0], 0.2),
                ],
            ),
            300.0,
            current_state(),
            default_chase(),
            None,
        );

        let dt = 1.0 / crate::scheduler_runtime::ROUTINE_FPS;
        let first = task.advance(dt, None).unwrap();
        assert!(
            (first.eye - Vec3::ZERO).length() < 0.03,
            "t~0 on the first point: {first:?}"
        );

        for _ in 0..148 {
            let _ = task.advance(dt, None);
        }
        let mid = task.advance(dt, None).unwrap();
        assert!(
            (mid.eye - Vec3::new(1.0, -2.0, -3.0)).length() < 1e-3,
            "t=0.5 on the middle point: {mid:?}"
        );

        for _ in 0..149 {
            let _ = task.advance(dt, None);
        }
        let last = task.advance(dt, None).unwrap();
        assert!(
            (last.eye - Vec3::new(2.0, -4.0, -6.0)).length() < 1e-3,
            "t=1 on the last point: {last:?}"
        );
        assert!(task.advance(dt, None).is_none());
    }

    #[test]
    fn path_mode_selection_follows_the_effective_point_count() {
        let res = resource(
            CameraSmoothType::Linear,
            ffxi_dat::camera::CameraFlags::START_AT_CURRENT_POS
                | ffxi_dat::camera::CameraFlags::END_AT_CURRENT_POS,
            vec![point([0.0; 3], 280.0, [0.0; 3], 0.0)],
        );
        assert_eq!(res.path_mode(), CameraPathMode::Spline);

        let mut task =
            CutsceneCameraTask::start(&res, 60.0, current_state(), default_chase(), None);
        for _ in 0..70 {
            if task
                .advance(1.0 / crate::scheduler_runtime::ROUTINE_FPS, None)
                .is_none()
            {
                break;
            }
        }
    }

    /// The kind 0x06 points are retail world coordinates (Y up); Bevy's up axis is
    /// -native-y, so the vertical and horizontal-z components both negate (camera.rs).
    #[test]
    fn dat_points_convert_to_bevy_space() {
        let p = point([1.0, 2.0, 3.0], 500.0, [4.0, 5.0, 6.0], 0.0);
        let e = Endpoint::from(&p);
        assert_eq!(e.eye, Vec3::new(1.0, -2.0, -3.0));
        assert_eq!(e.target, Vec3::new(4.0, -5.0, -6.0));
    }

    #[test]
    fn the_focal_to_fov_conversion_matches_retail() {
        // GameManager.cpp UpdateProjectionMatrix: fovy = 2 * atan(192 / focal), and the
        // settings default is exactly that at retail's 350 default focal.
        let fov = 2.0 * (RETAIL_PROJECTION_HALF_HEIGHT / 350.0).atan();
        assert!(
            (fov.to_degrees() - kuluu_render_core::graphics_settings::retail_default_fov_deg())
                .abs()
                < 1e-4
        );
    }

    /// Simulates resolve_camera, which rewrites the operator eye every frame in Chase mode:
    /// whatever the hold does not overwrite this frame is lost.
    fn chase_steal(mut q_cam: Query<&mut Transform, With<OperatorCamera>>) {
        for mut cam_t in q_cam.iter_mut() {
            cam_t.translation = Vec3::new(99.0, 50.0, -99.0);
            cam_t.look_at(Vec3::ZERO, Vec3::Y);
        }
    }

    fn hold_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .insert_resource(CutsceneMode {
                camera_locked: true,
                ..Default::default()
            })
            .insert_resource(GraphicsSettings::default())
            .init_resource::<CutsceneCameraTasks>();
        app.world_mut().spawn((
            OperatorCamera,
            Transform::from_xyz(0.0, 1.0, -3.0).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
            Projection::Perspective(bevy::prelude::PerspectiveProjection {
                fov: kuluu_render_core::graphics_settings::retail_default_fov_deg().to_radians(),
                ..Default::default()
            }),
        ));
        app.add_systems(Update, (chase_steal, advance_cutscene_camera_task).chain());
        app
    }

    fn hold_step(app: &mut App, frames: u32) {
        for _ in 0..frames {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(
                    1.0 / crate::scheduler_runtime::ROUTINE_FPS,
                ));
            app.update();
        }
    }

    fn hold_cam(app: &mut App) -> (Vec3, f32) {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Transform, &Projection), With<OperatorCamera>>();
        let (t, p) = q.single(app.world()).expect("one operator camera");
        let Projection::Perspective(p) = p else {
            panic!("perspective projection")
        };
        (t.translation, p.fov)
    }

    /// Event 503's shape: DEFCAMERA case 1 at +037F7, camera routes throughout, MESWAITs
    /// between them, case 0 only at +04683. A route that drains mid-MESWAIT parks on its
    /// final frame instead of handing the eye back to the chase.
    #[test]
    fn a_finished_route_holds_its_last_frame_while_the_lock_outlives_it() {
        let mut app = hold_app();
        let task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![
                    point([0.0; 3], 280.0, [0.0, 1.0, 0.0], 0.0),
                    point([4.0, 0.0, 0.0], 682.0, [4.0, 1.0, 0.0], 0.5),
                ],
            ),
            60.0,
            current_state(),
            default_chase(),
            None,
        );
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(task);

        hold_step(&mut app, 60);
        let (last_eye, last_fov) = hold_cam(&mut app);
        assert!(
            (last_eye - Vec3::new(4.0, 0.0, 0.0)).length() < 1e-3,
            "route end: {last_eye:?}"
        );

        hold_step(&mut app, 120);
        let (held_eye, held_fov) = hold_cam(&mut app);
        assert!(
            (held_eye - last_eye).length() < 1e-4,
            "hold lost to the chase: {held_eye:?}"
        );
        assert!(
            (held_fov - last_fov).abs() < 1e-5,
            "focal drifted while holding"
        );

        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::CameraLock { lock: false },
            });
        hold_step(&mut app, 2);
        let tasks = app.world().resource::<CutsceneCameraTasks>();
        assert!(
            !tasks.is_active() && tasks.held().is_none(),
            "hold survived the release"
        );
        let (_, fov) = hold_cam(&mut app);
        let default_fov =
            kuluu_render_core::graphics_settings::retail_default_fov_deg().to_radians();
        assert!(
            (fov - default_fov).abs() < 1e-5,
            "focal not restored: {fov}"
        );
    }

    #[test]
    fn a_finished_unlocked_route_keeps_its_focal_until_the_event_ends() {
        let mut app = hold_app();
        app.init_resource::<CutsceneCameraOverride>();
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(two_point_route());

        hold_step(&mut app, 180);
        let tasks = app.world().resource::<CutsceneCameraTasks>();
        assert!(!tasks.is_active());
        let focal = tasks.route_focal().expect("the route set a focal");
        assert!((focal - 682.0).abs() < 1e-2, "{focal}");

        app.world_mut()
            .resource_mut::<EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        hold_step(&mut app, 1);
        assert_eq!(
            app.world().resource::<CutsceneCameraTasks>().route_focal(),
            None
        );
    }

    fn two_point_route() -> CutsceneCameraTask {
        CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![
                    point([0.0; 3], 280.0, [0.0, 1.0, 0.0], 0.0),
                    point([4.0, 0.0, 0.0], 682.0, [4.0, 1.0, 0.0], 0.5),
                ],
            ),
            60.0,
            current_state(),
            default_chase(),
            None,
        )
    }

    /// Zone 31 event 15 runs its route shots with no DEFCAMERA
    /// (docs/event-route-free-camera-cs15-observations-20261220.json): each route frame goes to
    /// the free camera's override and the route writes no transform. When the route ends nothing
    /// holds its frame, and the free camera runs on from where it is.
    #[test]
    fn an_unlocked_route_seeds_the_free_camera_and_holds_nothing() {
        let mut app = hold_app();
        app.init_resource::<CutsceneCameraOverride>();
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(two_point_route());
        hold_step(&mut app, 30);
        let seed = app
            .world()
            .resource::<CutsceneCameraOverride>()
            .0
            .and_then(FreeCameraSeed::drawn)
            .expect("a running unlocked route is the drawn frame");
        assert!(
            (seed.eye - Vec3::new(2.0, 0.0, 0.0)).length() < 0.2,
            "seed is not the route frame: {:?}",
            seed.eye
        );
        let (eye, fov) = hold_cam(&mut app);
        assert!(
            (eye - Vec3::new(99.0, 50.0, -99.0)).length() < 1e-4,
            "the unlocked route wrote the transform: {eye:?}"
        );
        let route_fov = 2.0 * (RETAIL_PROJECTION_HALF_HEIGHT / seed.focal_length).atan();
        assert!((fov - route_fov).abs() < 1e-5, "focal not applied: {fov}");

        hold_step(&mut app, 60);
        let tasks = app.world().resource::<CutsceneCameraTasks>();
        assert!(
            !tasks.is_active() && tasks.held().is_none(),
            "the unlocked route left a hold"
        );
        assert!(
            app.world().resource::<CutsceneCameraOverride>().0.is_none(),
            "the ended route still seeds the free camera"
        );
        let (eye, _) = hold_cam(&mut app);
        assert!(
            (eye - Vec3::new(99.0, 50.0, -99.0)).length() < 1e-4,
            "the free camera lost the view after the route: {eye:?}"
        );
    }

    /// With DEFCAMERA case 1 the route plays exactly and holds after its end, override or not
    /// (cs 205, docs/event-camera-cs205-readback-implement-0012-w6-20261211.json).
    #[test]
    fn a_locked_route_writes_the_camera_and_leaves_the_override_empty() {
        let mut app = hold_app();
        app.init_resource::<CutsceneCameraOverride>();
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(two_point_route());
        hold_step(&mut app, 60);
        let (eye, _) = hold_cam(&mut app);
        assert!(
            (eye - Vec3::new(4.0, 0.0, 0.0)).length() < 1e-3,
            "locked route end: {eye:?}"
        );
        hold_step(&mut app, 30);
        let (held, _) = hold_cam(&mut app);
        assert!((held - eye).length() < 1e-4, "hold lost: {held:?}");
        assert!(app.world().resource::<CutsceneCameraOverride>().0.is_none());
    }

    /// An unlocked MAPLOAD re-seats the free camera at the scene origin looking north
    /// (docs/event-route-free-camera-cs15-observations-20261220.json, +6.6 s and +46.3 s).
    #[test]
    fn an_unlocked_map_load_reseats_the_free_camera() {
        let mut app = hold_app();
        app.init_resource::<CutsceneCameraOverride>();
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::SceneMapLoad { map: 34 },
            });
        hold_step(&mut app, 1);
        let seed = app
            .world()
            .resource::<CutsceneCameraOverride>()
            .0
            .expect("map load re-seat");
        assert!(seed.drawn().is_none(), "a map load seat is drawn as is");
        let seed = seed.frame();
        assert_eq!(seed.eye, MAPLOAD_SEAT_EYE);
        assert_eq!(seed.target, MAPLOAD_SEAT_TARGET);
        hold_step(&mut app, 1);
        assert!(app.world().resource::<CutsceneCameraOverride>().0.is_none());
    }

    #[test]
    fn a_locked_map_load_holds_the_scene_eye_until_a_route_draws() {
        let mut app = hold_app();
        app.init_resource::<SceneLoadEye>();
        let cue = |app: &mut App, cue| {
            app.world_mut()
                .resource_mut::<EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        let load = kuluu_snapshot::CutsceneCue::SceneMapLoad { map: 239 };
        let eye = |app: &App| app.world().resource::<SceneLoadEye>().0;
        hold_step(&mut app, 1);
        let (view, _) = hold_cam(&mut app);
        cue(&mut app, load);
        hold_step(&mut app, 60);
        assert_eq!(eye(&app), Some(MAPLOAD_SEAT_EYE));
        assert_eq!(hold_cam(&mut app).0, view, "the load moved the drawn view");

        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(two_point_route());
        hold_step(&mut app, 1);
        assert_eq!(eye(&app), None);

        cue(&mut app, load);
        cue(&mut app, kuluu_snapshot::CutsceneCue::SceneMapRestore);
        hold_step(&mut app, 90);
        assert_eq!(eye(&app), None);

        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        cue(&mut app, load);
        hold_step(&mut app, 1);
        assert_eq!(eye(&app), None, "an unlocked load moves the view itself");
    }

    /// A lock with no route yet (event 503's first MESWAIT at +03846 precedes its camera
    /// routines): retail's user-control-disabled camera stays put, so the operator state is
    /// captured once and held over every chase write.
    #[test]
    fn a_lock_before_any_route_freezes_the_operator_state() {
        let mut app = hold_app();
        hold_step(&mut app, 3);
        let (first_eye, _) = hold_cam(&mut app);
        hold_step(&mut app, 60);
        let (frozen_eye, _) = hold_cam(&mut app);
        assert!(
            (frozen_eye - first_eye).length() < 1e-4,
            "drifted while locked with no route: {frozen_eye:?}"
        );
    }

    /// An attached route re-resolves the attach matrix from the actor's wire transform each
    /// frame; a route with one point follows every move. The actor has no model, so its
    /// locator is its position.
    #[test]
    fn an_attached_route_tracks_the_actor_as_it_moves() {
        let mut app = hold_app();
        let actor = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::WorldEntity {
                    id: 7,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Mob,
                },
                Transform::from_xyz(10.0, 0.0, 0.0),
            ))
            .with_children(|parent| {
                parent.spawn(kuluu_render_core::components::InGameEntity);
            })
            .id();
        let task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0)],
            ),
            300.0,
            current_state(),
            default_chase(),
            Some(attach_start(
                actor,
                21,
                0.0,
                attach_matrix(&Transform::from_xyz(10.0, 0.0, 0.0), Vec3::ZERO),
            )),
        );
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(task);

        hold_step(&mut app, 2);
        let (eye, _) = hold_cam(&mut app);
        assert!(
            (eye - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-3,
            "parked: {eye:?}"
        );

        {
            let mut entity = app.world_mut().entity_mut(actor);
            let mut actor_t = entity.get_mut::<Transform>().unwrap();
            actor_t.translation = Vec3::new(30.0, 0.0, 0.0);
        }
        hold_step(&mut app, 2);
        let (eye, _) = hold_cam(&mut app);
        assert!(
            (eye - Vec3::new(30.0, 0.0, 0.0)).length() < 1e-3,
            "tracked: {eye:?}"
        );
    }

    /// Zone 261 event 36, camera actor 17846796: its model 2744 has attachment points 23, 24 and 28
    /// on the root joint. The poses are the reference's at 408 s and 411 s, after route `s044` left
    /// its look-at point behind
    /// (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
    #[test]
    fn a_camera_actor_draws_the_measured_reference_views() {
        const ROUTE_LOOK_AT: Vec3 = Vec3::new(281.792, 0.600945, 235.842);
        const REFERENCES: usize = 29;
        // The eye, the script heading in 4096ths of a turn, then the drawn forward and up axes.
        let poses = [
            (
                Vec3::new(288.001, -0.331, 240.993),
                2048.0,
                Vec3::new(-0.765, 0.115, -0.634),
                Vec3::new(0.598, 0.494, -0.631),
            ),
            (
                Vec3::new(283.64, -0.212, 277.638),
                1984.0,
                Vec3::new(-0.044, 0.019, -0.999),
                Vec3::new(0.863, 0.504, -0.028),
            ),
        ];
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_str("gold"),
            joints: vec![ffxi_dat::skel::Joint {
                rotation: [
                    0.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                    0.0,
                    -std::f32::consts::FRAC_1_SQRT_2,
                ],
                translation: [0.0; 3],
                parent: None,
            }],
            references: vec![
                ffxi_dat::skel::JointReference {
                    index: 0,
                    rotation: [0.0; 3],
                    position_offset: [0.0; 3],
                };
                REFERENCES
            ],
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        let mut app = hold_app();
        let actor = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::WorldEntity {
                    id: 17_846_796,
                    act_index: 0x20C,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
                Transform::default(),
            ))
            .with_children(|parent| {
                parent.spawn(
                    kuluu_render_actors::ffxi_actor_render::render_actor_for_test(skeleton, pose),
                );
            })
            .id();
        let mut tasks = app.world_mut().resource_mut::<CutsceneCameraTasks>();
        tasks.set_held(CameraFrame {
            eye: Vec3::ZERO,
            target: ROUTE_LOOK_AT,
            roll: 0.0,
            focal_length: 350.0,
        });
        tasks.take_actor_camera(actor);

        let camera = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<&Transform, With<OperatorCamera>>();
            *q.single(app.world()).expect("one operator camera")
        };
        for (eye, heading, forward, up) in poses {
            let yaw = -heading * std::f32::consts::TAU / 4096.0;
            *app.world_mut().get_mut::<Transform>(actor).unwrap() =
                Transform::from_translation(eye).with_rotation(Quat::from_rotation_y(yaw));
            hold_step(&mut app, 2);
            let drawn = camera(&mut app);
            assert!((drawn.translation - eye).length() < 1e-3, "{drawn:?}");
            assert!((*drawn.forward() - forward).length() < 5e-3, "{drawn:?}");
            assert!((*drawn.up() - up).length() < 5e-3, "{drawn:?}");
            let (_, fov) = hold_cam(&mut app);
            let focal = RETAIL_PROJECTION_HALF_HEIGHT / (fov * 0.5).tan();
            assert!((focal - 200.0).abs() < 0.05, "{focal}");
        }

        let last = camera(&mut app);
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .release_actor_camera(actor);
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation = Vec3::ZERO;
        hold_step(&mut app, 2);
        assert!(
            (camera(&mut app).translation - last.translation).length() < 1e-4,
            "a released actor moved the camera"
        );
    }

    /// The camera model 524 at the start of clip `i0a0`, which closes zone 291 event 9: joints 2, 3
    /// and 4 are the eye, the look-at point and the lens, and the lens scale holds the roll and
    /// the zoom.
    #[test]
    fn a_camera_clip_sets_the_roll_and_the_zoom_through_the_lens_scale() {
        const EYE: [f32; 3] = [-0.23, -1.545, -1.691];
        const LOOK_AT: [f32; 3] = [-0.23, -2.316, 0.03];
        const LENS_SCALE: [f32; 3] = [-0.039, 4.432, 1.0];
        const REFERENCES: usize = 29;
        const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
        let joint = |rotation, parent| ffxi_dat::skel::Joint {
            rotation,
            translation: [0.0; 3],
            parent,
        };
        let quarter_turn = [
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            0.0,
            -std::f32::consts::FRAC_1_SQRT_2,
        ];
        let reference = |index| ffxi_dat::skel::JointReference {
            index,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        };
        let mut references = vec![reference(0); REFERENCES];
        references[ACTOR_CAMERA_EYE] = reference(2);
        references[ACTOR_CAMERA_LOOK_AT] = reference(3);
        references[ACTOR_CAMERA_LENS] = reference(4);
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_str("acti"),
            joints: vec![
                joint(quarter_turn, None),
                joint(NO_TURN, Some(0)),
                joint(NO_TURN, Some(1)),
                joint(NO_TURN, Some(1)),
                joint(NO_TURN, Some(1)),
            ],
            references,
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let frame = |lens_scale: [f32; 3]| {
            let pose = ffxi_actor::skeleton_instance::pose_world(
                &skeleton,
                |index| {
                    let (translation, scale) = match index {
                        2 => (EYE, [1.0; 3]),
                        3 => (LOOK_AT, [1.0; 3]),
                        4 => ([0.0; 3], lens_scale),
                        _ => return None,
                    };
                    Some(ffxi_dat::skel_anim::KeyFrameTransform {
                        rotation: NO_TURN,
                        translation,
                        scale,
                    })
                },
                ffxi_actor::skeleton_instance::RootTransform::identity(),
                &[],
            );
            let render = kuluu_render_actors::ffxi_actor_render::render_actor_for_test(
                skeleton.clone(),
                pose,
            );
            actor_camera_frame(&Transform::from_xyz(780.0, 0.0, -20.0), &render, Vec3::ZERO)
        };

        let drawn = frame(LENS_SCALE).expect("the model has camera attachment points");
        assert!((drawn.focal_length - 886.4).abs() < 0.05, "{drawn:?}");
        let roll = LENS_SCALE[0] * ACTOR_CAMERA_FULL_ROLL_DEGREES.to_radians();
        assert!((drawn.roll - roll).abs() < 1e-4, "{drawn:?}");
        assert!((drawn.eye.y - 1.545).abs() < 1e-3, "{drawn:?}");
        let sight = Vec3::from_array(LOOK_AT).distance(Vec3::from_array(EYE));
        assert!((drawn.target.distance(drawn.eye) - sight).abs() < 1e-3);

        assert!(frame([0.0, 0.0, 1.0]).is_none(), "a lens with no zoom");
    }

    /// The pose rules of a camera actor end with its camera: on the event end, on a zone change,
    /// and when another actor takes the camera.
    #[test]
    fn only_the_actor_that_drives_the_camera_carries_the_mark() {
        const CAMERA_ACTOR: u32 = 17_846_796;
        const OTHER_ACTOR: u32 = 17_846_787;
        let spawn = |app: &mut App, id: u32| {
            let render =
                kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
                    id,
                    Vec::new(),
                );
            let actor = app.world_mut().spawn(Transform::default()).id();
            let child = app.world_mut().spawn((render, ChildOf(actor))).id();
            (actor, child)
        };
        let marked = |app: &App, child: Entity| {
            app.world()
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
                .expect("the render actor")
                .drives_event_camera()
        };
        for end in [
            kuluu_snapshot::ViewerEvent::CutsceneEnded,
            kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(261),
                to: 256,
            },
        ] {
            let mut app = hold_app();
            app.add_systems(
                Update,
                mark_actor_camera_driver.after(advance_cutscene_camera_task),
            );
            let (camera_actor, camera_child) = spawn(&mut app, CAMERA_ACTOR);
            let (other_actor, other_child) = spawn(&mut app, OTHER_ACTOR);
            hold_step(&mut app, 1);
            assert!(!marked(&app, camera_child));

            app.world_mut()
                .resource_mut::<CutsceneCameraTasks>()
                .take_actor_camera(other_actor);
            hold_step(&mut app, 1);
            assert!(marked(&app, other_child));

            app.world_mut()
                .resource_mut::<CutsceneCameraTasks>()
                .take_actor_camera(camera_actor);
            hold_step(&mut app, 1);
            assert!(marked(&app, camera_child));
            assert!(!marked(&app, other_child));

            app.world_mut().resource_mut::<EventLog>().push(end);
            hold_step(&mut app, 1);
            assert!(!marked(&app, camera_child));
        }
    }

    /// The local player's rendered Transform lags its pose, so the live attach follows the
    /// snapshot pose, as the route's start matrix does.
    #[test]
    fn an_attached_route_on_the_local_player_follows_the_snapshot_pose() {
        let mut app = hold_app();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>();
        let player = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::WorldEntity {
                    id: 7,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                kuluu_render_core::components::IsSelf,
                Transform::from_xyz(10.0, 0.0, 0.0),
            ))
            .id();
        let pose = kuluu_snapshot::Position {
            pos: kuluu_snapshot::Vec3 {
                x: 30.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            speed: 0,
            speed_base: 0,
        };
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .self_pos = pose;
        const BODY_CENTER: u32 = 21;
        let body = eid_model_point(BODY_CENTER, None).expect("body center");
        let task = CutsceneCameraTask::start(
            &resource(
                CameraSmoothType::Linear,
                0,
                vec![point([0.0; 3], 280.0, [0.0; 3], 0.0)],
            ),
            300.0,
            current_state(),
            default_chase(),
            Some(attach_start(
                player,
                BODY_CENTER,
                1.0,
                attach_matrix(&Transform::from_xyz(10.0, 0.0, 0.0), body),
            )),
        );
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(task);

        hold_step(&mut app, 2);
        let (eye, _) = hold_cam(&mut app);
        let expected = attach_matrix(
            &crate::scheduler_runtime::self_attach_transform(None, &pose),
            body,
        )
        .transform_point3(Vec3::ZERO);
        assert!(
            (eye - expected).length() < 1e-3,
            "eye {eye:?}, pose {expected:?}"
        );
    }
}
