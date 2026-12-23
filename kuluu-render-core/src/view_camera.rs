//! The operator camera's marker, mode and projection contracts, shared by every render layer.

use bevy::prelude::*;

/// The camera that supplies the eye for zone lighting, weather and sky effects.
#[derive(Component, Default)]
pub struct ZoneViewCamera;

#[derive(Component)]
#[require(ZoneViewCamera)]
pub struct OperatorCamera;

/// viewer-core owns no phase state machine, and the launcher backdrop drives the same
/// `SceneState` the in-game path does. The operator camera is spawned `OnEnter(InGame)` and
/// reaped with the rest of the `InGameEntity` set on exit, so its presence is the in-game
/// gate for systems that must not fire behind the character-select screen.
pub fn in_game(cameras: Query<(), With<OperatorCamera>>) -> bool {
    !cameras.is_empty()
}

pub const WORLD_GIZMO_LAYER: usize = 2;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CameraMode {
    #[default]
    Chase,
    FirstPerson,
}

/// The farthest horizontal standoff of the chase camera from its anchor.
pub const CHASE_DIST_MAX: f32 = 6.0;

/// The share of full opacity the self body fade moves per 30 Hz frame.
const SELF_BODY_FADE_STEP: f32 = 1.0 / 16.0;
const SELF_BODY_FADE_FRAMES_PER_SEC: f32 = 30.0;

/// The self body's opacity across camera switches. The body fades out as first person starts and
/// fades back in as it ends. Each fade holds on the switch frame, then moves
/// [`SELF_BODY_FADE_STEP`] per 30 Hz frame. The fade out takes one extra step on its first frame,
/// so it ends 15 frames after the switch and the fade in ends after 16.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SelfBodyFade {
    pub opacity: f32,
    mode: Option<CameraMode>,
    extra_step: bool,
}

impl Default for SelfBodyFade {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            mode: None,
            extra_step: false,
        }
    }
}

pub fn self_body_fade_system(
    time: Res<Time>,
    mode: Res<CameraMode>,
    mut fade: ResMut<SelfBodyFade>,
) {
    let target = match *mode {
        CameraMode::FirstPerson => 0.0,
        CameraMode::Chase => 1.0,
    };
    if fade.mode != Some(*mode) {
        // The first frame starts settled; later switches hold for their switch frame.
        if fade.mode.is_none() {
            fade.opacity = target;
        }
        fade.extra_step = fade.mode.is_some() && *mode == CameraMode::FirstPerson;
        fade.mode = Some(*mode);
        return;
    }
    let mut step = time.delta_secs() * SELF_BODY_FADE_FRAMES_PER_SEC * SELF_BODY_FADE_STEP;
    if std::mem::take(&mut fade.extra_step) {
        step += SELF_BODY_FADE_STEP;
    }
    let opacity = fade.opacity;
    fade.opacity = if target > opacity {
        (opacity + step).min(target)
    } else {
        (opacity - step).max(target)
    };
}

/// The reference projection's horizontal aspect over the window aspect.
///
/// The reference camera divides its x scale by `(4/3) / window_aspect` and by a constant 0.791.
/// Its effective aspect is therefore `window_aspect / ((4/3) * 0.791)`, about 0.948 of the window.
/// Scene geometry is drawn about 5.5% wider than square pixels at every window size.
/// At 1280x720 and focal 350 the reference matrix reads x 1.08145, y 1.82292.
/// See docs/reference-camera-focal-research-20261201.md.
pub const REFERENCE_ASPECT_FACTOR: f32 = 1.0 / (4.0 / 3.0 * 0.791);

/// Config > Misc. 2 Background Aspect Ratio: the width over height the 3D scene is projected for,
/// or `None` while no level was chosen, which follows the window. The window and the UI are not
/// affected, so a level that differs from the window shape stretches the scene.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BackgroundAspectRatio(pub Option<f32>);

impl BackgroundAspectRatio {
    /// The aspect [`reference_projection_aspect`] takes for a window of `window_aspect`.
    pub fn scene_aspect(self, window_aspect: f32) -> f32 {
        self.0.unwrap_or(window_aspect)
    }
}

/// The aspect the operator camera projects with: the window aspect times
/// [`REFERENCE_ASPECT_FACTOR`]. Screen-space sizing of world quads uses it to match the drawn scale.
pub fn reference_projection_aspect(window_aspect: f32) -> f32 {
    window_aspect * REFERENCE_ASPECT_FACTOR
}
