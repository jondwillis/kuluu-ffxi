//! Baseline near-camera actor fade: an actor whose vertical axis is close to the camera eye
//! draws translucent, and invisible when the eye is inside it. The rule comes from the recorded
//! reference observation in `docs/near-camera-actor-fade-reference-impl-hide-w60-20261205.json`.
//! The factor multiplies the actor's other opacity ramps and lives only in its component.
//! The large-model variant (far = radius) is not implemented: no model radius source exists yet.

use bevy::prelude::*;

use crate::scene::StandingCameraLocator;
use kuluu_render_core::components::{ActorVisualPosition, WorldEntity};
use kuluu_render_core::view_camera::OperatorCamera;

/// Horizontal eye distance at or below which an actor is invisible.
pub const NEAR_CAMERA_FADE_NEAR: f32 = 0.2;
/// Horizontal eye distance at and above which an actor is opaque.
pub const NEAR_CAMERA_FADE_FAR: f32 = 0.5;
/// Axis point height over the feet when the actor has no standing-camera rise. Inferred from a Hume.
pub const NEAR_CAMERA_AXIS_HEIGHT: f32 = 1.25;

/// The per-frame opacity factor of an actor from its distance to the camera eye.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct NearCameraFade(pub f32);

impl Default for NearCameraFade {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Orders the fade after every writer of the final camera pose.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NearCameraFadeSet;

/// Linear ramp from invisible at `near` to opaque at `far`, from the horizontal eye distance.
pub fn near_camera_factor(horizontal: f32, near: f32, far: f32) -> f32 {
    if horizontal <= near {
        0.0
    } else if horizontal >= far {
        1.0
    } else {
        (horizontal - near) / (far - near)
    }
}

/// The factor for an eye and an actor's feet. The fade applies only while the axis point is not
/// more than `far` below the eye.
pub fn near_camera_fade_factor(eye: Vec3, feet: Vec3, axis_height: f32) -> f32 {
    let (near, far) = (NEAR_CAMERA_FADE_NEAR, NEAR_CAMERA_FADE_FAR);
    let below_eye = eye.y - (feet.y + axis_height);
    if below_eye > far {
        return 1.0;
    }
    let horizontal = Vec2::new(eye.x - feet.x, eye.z - feet.z).length();
    near_camera_factor(horizontal, near, far)
}

/// Updates [`NearCameraFade`] for every visible actor from the current eye.
/// A hidden actor keeps its last factor.
pub fn near_camera_fade_system(
    mut commands: Commands,
    q_cam: Query<&Transform, With<OperatorCamera>>,
    mut q_actors: Query<
        (
            Entity,
            &Transform,
            Option<&ActorVisualPosition>,
            Option<&StandingCameraLocator>,
            &Visibility,
            Option<&mut NearCameraFade>,
        ),
        (With<WorldEntity>, Without<OperatorCamera>),
    >,
) {
    let Ok(cam) = q_cam.single() else {
        return;
    };
    let eye = cam.translation;
    for (entity, transform, visual, locator, visibility, fade) in &mut q_actors {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let feet = visual.map_or(transform.translation, |v| v.0);
        let axis = locator
            .and_then(|l| l.rise)
            .unwrap_or(NEAR_CAMERA_AXIS_HEIGHT);
        let factor = near_camera_fade_factor(eye, feet, axis);
        match fade {
            Some(mut fade) => {
                if fade.0 != factor {
                    fade.0 = factor;
                }
            }
            None => {
                commands.entity(entity).insert(NearCameraFade(factor));
            }
        }
    }
}

pub struct NearCameraFadePlugin;

impl Plugin for NearCameraFadePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            near_camera_fade_system
                .in_set(NearCameraFadeSet)
                .after(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factor_follows_the_recorded_linear_curve() {
        let f = |h| near_camera_factor(h, 0.2, 0.5);
        assert_eq!(f(0.105), 0.0);
        assert_eq!(f(0.2), 0.0);
        assert!((f(0.3527) - 0.509).abs() < 1e-3);
        assert!((f(0.4562) - 0.854).abs() < 1e-3);
        assert_eq!(f(0.5), 1.0);
        assert_eq!(f(1.17), 1.0);
    }

    #[test]
    fn a_high_eye_over_the_axis_point_does_not_fade() {
        let feet = Vec3::ZERO;
        let close = |eye_y| near_camera_fade_factor(Vec3::new(0.3, eye_y, 0.0), feet, 1.25);
        let partial = 0.1 / 0.3;
        assert!((close(1.14) - partial).abs() < 1e-5);
        assert!((close(1.25 + 0.4) - partial).abs() < 1e-5);
        assert_eq!(close(1.25 + 0.51), 1.0);
        // An eye below the axis point is always inside the gate.
        assert!((close(0.2) - partial).abs() < 1e-5);
    }

    #[test]
    fn the_system_skips_hidden_actors() {
        let mut app = App::new();
        app.add_systems(Update, near_camera_fade_system);
        app.world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(0.1, 1.0, 0.0)));
        let entity = |id| WorldEntity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
        };
        let shown = app
            .world_mut()
            .spawn((entity(1), Transform::IDENTITY, Visibility::Inherited))
            .id();
        let hidden = app
            .world_mut()
            .spawn((entity(2), Transform::IDENTITY, Visibility::Hidden))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<NearCameraFade>(shown),
            Some(&NearCameraFade(0.0))
        );
        assert!(app.world().get::<NearCameraFade>(hidden).is_none());
    }
}
