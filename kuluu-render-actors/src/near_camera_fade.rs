//! Baseline near-camera actor fade: an actor whose vertical axis is close to the camera eye
//! draws translucent, and invisible when the eye is inside it. The rule comes from the recorded
//! reference observation in `docs/near-camera-actor-fade-reference-impl-hide-w60-20261205.json`.
//! The factor multiplies the actor's other opacity ramps and lives only in its component.
//!
//! Some large models fade over a wider range that follows their size. The rule and its fit to the
//! recorded Fenrir and Titan readings are in
//! `docs/ripple-actor-gate-and-large-fade-radius-static-implement-084c-w382-20261225.json`.

use bevy::prelude::*;

use crate::event_full_alpha::EventFullAlpha;
use crate::scene::{ContactSizeLocator, StandingCameraLocator};
use kuluu_render_core::components::{ActorVisualPosition, WorldEntity};
use kuluu_render_core::view_camera::OperatorCamera;

/// Horizontal eye distance at or below which an actor is invisible.
pub const NEAR_CAMERA_FADE_NEAR: f32 = 0.2;
/// Horizontal eye distance at and above which an actor is opaque.
pub const NEAR_CAMERA_FADE_FAR: f32 = 0.5;
/// The large-model radius over the body-contact size of the drawn model.
const LARGE_RADIUS_PER_CONTACT_SIZE: f32 = 1.2;
/// A model takes the large range only with a radius over this.
const LARGE_RADIUS_MIN: f32 = 0.5;
/// The width of the large-model ramp.
const LARGE_RAMP_WIDTH: f32 = 0.4;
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

/// The horizontal eye distances an actor fades between. The model load sets it on the wire entity;
/// an actor without it uses the default range.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct NearCameraFadeRange {
    /// Invisible at or below this distance.
    pub near: f32,
    /// Opaque at and above this distance. The height gate uses it too.
    pub far: f32,
}

impl Default for NearCameraFadeRange {
    fn default() -> Self {
        Self {
            near: NEAR_CAMERA_FADE_NEAR,
            far: NEAR_CAMERA_FADE_FAR,
        }
    }
}

impl NearCameraFadeRange {
    /// The range of a loaded model. `blur_chunk` says that the model carries a DAT chunk of kind
    /// 0x5E; only such a model can take the large range. `contact` is its size at the drawn scale.
    pub fn for_model(blur_chunk: bool, contact: ContactSizeLocator) -> Self {
        contact
            .size
            .filter(|_| blur_chunk)
            .map(|size| size * LARGE_RADIUS_PER_CONTACT_SIZE)
            .filter(|radius| *radius > LARGE_RADIUS_MIN)
            .map_or_else(Self::default, |radius| Self {
                near: radius - LARGE_RAMP_WIDTH,
                far: radius,
            })
    }
}

/// An actor the fade covers that no tracked entity owns, such as a placed mannequin.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct NearCameraFadedProp;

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
/// more than the far distance below the eye.
pub fn near_camera_fade_factor(
    eye: Vec3,
    feet: Vec3,
    axis_height: f32,
    range: NearCameraFadeRange,
) -> f32 {
    let NearCameraFadeRange { near, far } = range;
    let below_eye = eye.y - (feet.y + axis_height);
    if below_eye > far {
        return 1.0;
    }
    let horizontal = Vec2::new(eye.x - feet.x, eye.z - feet.z).length();
    near_camera_factor(horizontal, near, far)
}

/// Updates [`NearCameraFade`] for every visible actor from the current eye.
/// A hidden actor keeps its last factor. An actor that an event holds at full alpha takes 1.
pub fn near_camera_fade_system(
    mut commands: Commands,
    q_cam: Query<&Transform, With<OperatorCamera>>,
    mut q_actors: Query<
        (
            Entity,
            &Transform,
            Option<&ActorVisualPosition>,
            Option<&StandingCameraLocator>,
            Option<&NearCameraFadeRange>,
            &Visibility,
            Has<EventFullAlpha>,
            Option<&mut NearCameraFade>,
        ),
        (
            Or<(With<WorldEntity>, With<NearCameraFadedProp>)>,
            Without<OperatorCamera>,
        ),
    >,
) {
    let Ok(cam) = q_cam.single() else {
        return;
    };
    let eye = cam.translation;
    for (entity, transform, visual, locator, range, visibility, full, fade) in &mut q_actors {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let feet = visual.map_or(transform.translation, |v| v.0);
        let axis = locator
            .and_then(|l| l.rise)
            .unwrap_or(NEAR_CAMERA_AXIS_HEIGHT);
        let range = range.copied().unwrap_or_default();
        let factor = if full {
            1.0
        } else {
            near_camera_fade_factor(eye, feet, axis, range)
        };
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
        let close = |eye_y| {
            near_camera_fade_factor(
                Vec3::new(0.3, eye_y, 0.0),
                feet,
                1.25,
                NearCameraFadeRange::default(),
            )
        };
        let partial = 0.1 / 0.3;
        assert!((close(1.14) - partial).abs() < 1e-5);
        assert!((close(1.25 + 0.4) - partial).abs() < 1e-5);
        assert_eq!(close(1.25 + 0.51), 1.0);
        // An eye below the axis point is always inside the gate.
        assert!((close(0.2) - partial).abs() < 1e-5);
    }

    /// A placed mannequin beside the eye of a close view hides, as an actor does.
    #[test]
    fn a_prop_actor_at_the_eye_fades_out() {
        let mut app = App::new();
        app.add_plugins(NearCameraFadePlugin);
        app.world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(0.1, 0.4, 0.0)));
        let prop = app
            .world_mut()
            .spawn((
                NearCameraFadedProp,
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<NearCameraFade>(prop),
            Some(&NearCameraFade(0.0))
        );
    }

    fn contact(size: f32) -> ContactSizeLocator {
        ContactSizeLocator { size: Some(size) }
    }

    #[test]
    fn a_marked_model_with_a_radius_over_half_a_yalm_takes_the_large_range() {
        let default = NearCameraFadeRange::default();
        assert_eq!((default.near, default.far), (0.2, 0.5));
        let large = NearCameraFadeRange::for_model(true, contact(1.0));
        assert!((large.far - 1.2).abs() < 1e-6);
        assert!((large.near - 0.8).abs() < 1e-6);
        // The radius alone does not choose the large range, and neither does the mark.
        assert_eq!(NearCameraFadeRange::for_model(false, contact(1.0)), default);
        assert_eq!(NearCameraFadeRange::for_model(true, contact(0.4)), default);
        assert_eq!(
            NearCameraFadeRange::for_model(true, ContactSizeLocator::default()),
            default
        );
    }

    #[test]
    fn the_height_gate_of_a_large_model_uses_its_far_distance() {
        let range = NearCameraFadeRange {
            near: 0.752,
            far: 1.152,
        };
        let factor =
            |eye_y| near_camera_fade_factor(Vec3::new(0.76, eye_y, 0.0), Vec3::ZERO, 1.0, range);
        assert!((factor(1.0 + 1.1) - 0.02).abs() < 1e-3);
        assert_eq!(factor(1.0 + 1.2), 1.0);
    }

    #[test]
    fn the_system_reads_the_range_of_each_actor() {
        let mut app = App::new();
        app.add_systems(Update, near_camera_fade_system);
        app.world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(1.0, 1.0, 0.0)));
        let entity = |id| WorldEntity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Mob,
        };
        let large = app
            .world_mut()
            .spawn((
                entity(1),
                Transform::IDENTITY,
                Visibility::Inherited,
                NearCameraFadeRange {
                    near: 0.8,
                    far: 1.2,
                },
            ))
            .id();
        let plain = app
            .world_mut()
            .spawn((entity(2), Transform::IDENTITY, Visibility::Inherited))
            .id();
        app.update();
        let factor = |id| app.world().get::<NearCameraFade>(id).unwrap().0;
        assert!((factor(large) - 0.5).abs() < 1e-5);
        assert_eq!(factor(plain), 1.0);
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
