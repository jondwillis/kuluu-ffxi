//! The local player's drawn body facing. [`SelfFacingPlugin`] owns the history that both the
//! render-frame system and the terrain-frame system turn the body with.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_core::components::{CurrRenderPos, IsSelf};
use kuluu_render_core::coords::heading_to_quat;
use kuluu_render_core::snapshot::SceneState;

use crate::scene::{sync_entities_system, SelfMotionCadence};

/// Turns the player's drawn body and publishes the facing it took.
pub struct SelfFacingPlugin;

impl Plugin for SelfFacingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelfFacingHistory>()
            .add_systems(Update, self_visual_yaw_system.after(sync_entities_system))
            .add_systems(
                FixedUpdate,
                self_terrain_facing_system.in_set(SelfTerrainFacingSystems),
            );
    }
}

/// Existing response for standing turns and movement modes without a measured facing baseline.
const SELF_VISUAL_YAW_RATE: f32 = 14.0;

#[derive(SystemParam)]
pub struct SelfFacingMode<'w> {
    intent: Option<Res<'w, crate::combat_stance::SelfMoveIntent>>,
    camera: Option<Res<'w, kuluu_render_core::view_camera::CameraMode>>,
    lock: Option<Res<'w, kuluu_render_core::lock_on::LockOn>>,
    cutscene: Option<Res<'w, kuluu_render_core::cutscene_mode::CutsceneMode>>,
    cadence: Option<Res<'w, SelfMotionCadence>>,
}

/// The one owner of the drawn body's facing state, shared by the render-frame and terrain-frame
/// facing systems.
#[derive(Resource, Default)]
pub struct SelfFacingHistory {
    owner: Option<(Entity, Option<u16>)>,
    position: Vec2,
    heading: u8,
    following_motion: bool,
    motion: crate::motion_facing::MotionFacing,
    /// Terrain frames counted when facing last read the cadence; `None` without a cadence.
    cadence_frames: Option<u64>,
}

impl SelfFacingMode<'_> {
    fn moving(&self) -> bool {
        self.intent.as_ref().is_some_and(|intent| intent.moving)
    }

    /// Whether the body's own motion may turn it.
    fn free(&self) -> bool {
        self.intent
            .as_ref()
            .is_some_and(|intent| !intent.locked && intent.scripted_speed.is_none())
            && !self.camera.as_ref().is_some_and(|camera| {
                **camera == kuluu_render_core::view_camera::CameraMode::FirstPerson
            })
            && !self
                .lock
                .as_ref()
                .is_some_and(|lock| lock.held_target().is_some())
            && !self
                .cutscene
                .as_ref()
                .is_some_and(|cutscene| cutscene.active)
    }
}

/// A displacement past this, squared, is a placement and not motion.
const SELF_FACING_TELEPORT_DISTANCE_SQ: f32 = 64.0;

/// Turns the body through the motion frames `(position, requested, seconds)`, oldest first.
fn turn_with_motion(
    motion: &mut crate::motion_facing::MotionFacing,
    body: &mut Transform,
    steps: impl IntoIterator<Item = (Vec2, Vec2, f32)>,
) {
    let forward = body.rotation * Vec3::X;
    let mut yaw = forward.z.atan2(forward.x);
    for (position, requested, dt) in steps {
        if let Some(next) = motion.step(position, requested, yaw, dt) {
            yaw = next;
            body.rotation = Quat::from_rotation_y(-yaw);
        }
    }
}

fn published_facing(
    body: &Transform,
    following: bool,
) -> crate::combat_stance::SelfPublishedFacing {
    let forward = body.rotation * Vec3::X;
    crate::combat_stance::SelfPublishedFacing(
        following.then(|| crate::combat_stance::facing_byte_for_yaw(forward.z.atan2(forward.x))),
    )
}

/// The stage that steps the body's facing on a terrain frame, for readers on the same fixed tick.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelfTerrainFacingSystems;

/// Turns the body for the terrain frames that closed by this fixed tick, so a camera solved on the
/// same tick reads this frame's body yaw. It only continues motion facing.
/// [`self_visual_yaw_system`] keeps every other case and finds these frames consumed.
pub fn self_terrain_facing_system(
    state: Res<SceneState>,
    mode: SelfFacingMode,
    mut q_self: Query<(Entity, &mut Transform, &CurrRenderPos), With<IsSelf>>,
    mut history: ResMut<SelfFacingHistory>,
    mut published: ResMut<crate::combat_stance::SelfPublishedFacing>,
) {
    let Some(cadence) = mode
        .cadence
        .as_deref()
        .filter(|cadence| cadence.enabled && cadence.advanced)
    else {
        return;
    };
    let Ok((entity, mut body, frame_position)) = q_self.single_mut() else {
        return;
    };
    let position = Vec2::new(frame_position.0.x, frame_position.0.z);
    if history.owner != Some((entity, state.snapshot.zone_id))
        || !mode.free()
        || position.distance_squared(history.position) > SELF_FACING_TELEPORT_DISTANCE_SQ
        || !(history.following_motion || mode.moving())
    {
        return;
    }
    let Some(frames) = history
        .cadence_frames
        .and_then(|last| cadence.frames_since(last))
    else {
        return;
    };
    turn_with_motion(
        &mut history.motion,
        &mut body,
        frames.map(|frame| (frame.position, frame.requested, cadence.period)),
    );
    history.following_motion = true;
    history.cadence_frames = Some(cadence.frames);
    published.set_if_neq(published_facing(&body, true));
}

pub fn self_visual_yaw_system(
    time: Res<Time>,
    state: Res<SceneState>,
    mode: SelfFacingMode,
    mut q_self: Query<(Entity, &mut Transform, Option<&CurrRenderPos>), With<IsSelf>>,
    mut history: ResMut<SelfFacingHistory>,
    mut published: ResMut<crate::combat_stance::SelfPublishedFacing>,
) {
    let Ok((entity, mut t, frame_position)) = q_self.single_mut() else {
        *history = SelfFacingHistory::default();
        published.set_if_neq(default());
        return;
    };
    let position = Vec2::new(t.translation.x, t.translation.z);
    let heading = state.snapshot.drawn_self_pos().heading;
    let owner = (entity, state.snapshot.zone_id);
    let changed_owner = history.owner != Some(owner);
    let displacement = position.distance_squared(history.position);
    let moving = mode.moving();
    let free = mode.free();
    let standing_turn = !moving && displacement < 1e-8 && heading != history.heading;
    let requested = mode
        .intent
        .as_ref()
        .map_or(Vec2::ZERO, |intent| intent.travel);
    // The reference filters the actor position of each 30 Hz terrain frame. The Transform is
    // interpolated between those frames at the render phase, so facing reads the frame position
    // and advances once per frame the terrain owner ran, with that frame's request.
    let mut steps = Vec::with_capacity(2);
    let motion_position = match mode
        .cadence
        .as_ref()
        .filter(|cadence| cadence.enabled)
        .zip(frame_position)
    {
        Some((cadence, frame)) => {
            let motion_position = Vec2::new(frame.0.x, frame.0.z);
            let last = history.cadence_frames.replace(cadence.frames);
            let recorded = last.and_then(|last| cadence.frames_since(last));
            match (last, recorded) {
                (Some(_), Some(frames)) => steps
                    .extend(frames.map(|frame| (frame.position, frame.requested, cadence.period))),
                _ => {
                    let frames = last.map_or(0, |last| cadence.frames.saturating_sub(last));
                    steps.push((motion_position, requested, frames as f32 * cadence.period));
                }
            }
            motion_position
        }
        None => {
            history.cadence_frames = None;
            steps.push((position, requested, time.delta_secs()));
            position
        }
    };
    if changed_owner || displacement > SELF_FACING_TELEPORT_DISTANCE_SQ || !free || standing_turn {
        history.motion.reset(motion_position);
        history.following_motion = false;
        steps.drain(..steps.len().saturating_sub(1));
    }
    history.owner = Some(owner);
    history.position = position;
    history.heading = heading;
    if free && moving {
        history.following_motion = true;
    }
    let frames = steps.len();
    if free && history.following_motion {
        turn_with_motion(&mut history.motion, &mut t, steps);
    } else {
        history.motion.reset(motion_position);
        let target = heading_to_quat(heading);
        let alpha = 1.0 - (-SELF_VISUAL_YAW_RATE * time.delta_secs()).exp();
        t.rotation = t.rotation.slerp(target, alpha);
    }
    let forward = t.rotation * Vec3::X;
    published.set_if_neq(published_facing(&t, free && history.following_motion));
    trace!(
        target: "kuluu_render::self_facing",
        elapsed = time.elapsed_secs_f64(),
        x = position.x,
        z = position.y,
        frame_x = motion_position.x,
        frame_z = motion_position.y,
        frames,
        yaw = forward.z.atan2(forward.x),
        travel_x = requested.x,
        travel_z = requested.y,
        heading,
        moving,
        free,
        "rendered self facing"
    );
}
