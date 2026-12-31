//! The camera pose the Mog House views share: each eases its eye and look
//! point toward its goal and hands the pose it drew to the view that takes
//! over. No close-view builder runs on leaving: the reference's next camera
//! starts from the close pose, as Kuluu's Layout view does. When no view takes
//! over, the chase camera is seated again (`hand_over_view_pose`).
//!
//! The player's body is not drawn while one of these views draws
//! (`hide_self_in_mog_views`).

use bevy::prelude::*;

use crate::camera::ChaseCamera;

use kuluu_render_core::components::IsSelf;
use kuluu_render_core::schedule_sets::MogLayoutCameraSet;
use kuluu_render_core::view_camera::OperatorCamera;

/// A camera pose as the reference eases it: the eye and the point it looks at.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct ViewPose {
    pub(crate) eye: Vec3,
    pub(crate) target: Vec3,
}

impl ViewPose {
    pub(crate) fn transform(self) -> Transform {
        Transform::from_translation(self.eye).looking_at(self.target, Vec3::Y)
    }
}

/// The share of the remaining way a reference view moves toward its goal
/// each update, at its [`REFERENCE_FPS`].
const EASE_PER_REFERENCE_FRAME: f32 = 0.3;
const REFERENCE_FPS: f32 = 30.0;
pub(crate) const REFERENCE_FRAME_SECONDS: f32 = 1.0 / REFERENCE_FPS;

/// `from` moved toward `to` by the reference's ease over `seconds`, the same
/// path at any frame rate.
pub(crate) fn eased(from: Vec3, to: Vec3, seconds: f32) -> Vec3 {
    let left = (1.0 - EASE_PER_REFERENCE_FRAME).powf(seconds * REFERENCE_FPS);
    to + (from - to) * left
}

/// The least distance along the taken-over camera's sight at which its look
/// target is placed.
const LEAST_OPENING_REACH: f32 = 1.0;

/// The pose of a camera a view takes over. A transform holds no look target, so
/// it is put on the line of sight where that line passes the player.
pub(crate) fn taken_over_pose(camera: &Transform, player: Option<Vec3>) -> ViewPose {
    let eye = camera.translation;
    let sight: Vec3 = *camera.forward();
    let across = sight.xz();
    let reach = player
        .filter(|_| across.length_squared() > f32::EPSILON)
        .map(|player| (player - eye).xz().dot(across) / across.length_squared())
        .unwrap_or(0.0)
        .max(LEAST_OPENING_REACH);
    ViewPose {
        eye,
        target: eye + sight * reach,
    }
}

/// The pose a Mog House view drew last frame, which the view that takes over
/// eases from. The chase camera has by then written its own pose again.
#[derive(Resource, Debug, Default)]
pub(crate) struct ShownViewPose {
    pose: Option<ViewPose>,
    written: bool,
}

impl ShownViewPose {
    /// The pose a view that opens this frame starts from.
    pub(crate) fn take_over(&self, camera: &Transform, player: Option<Vec3>) -> ViewPose {
        self.pose.unwrap_or_else(|| taken_over_pose(camera, player))
    }

    /// Whether a view draws. It stays true for the frame after the last one.
    pub(crate) fn drawing(&self) -> bool {
        self.pose.is_some()
    }

    pub(crate) fn show(&mut self, pose: ViewPose) {
        self.pose = Some(pose);
        self.written = true;
    }
}

/// Hides the player's body in a frame that a view drew. The camera owner's
/// system shows it again on the first frame without one.
///
/// A static reading of `FFXiMain.dll` 30261102_0: the per-frame view update
/// (VA 0x101D6360) sets the hide bit of the player's own actor for every open
/// view mode (the Layout, the flowerpot view and the dress view) and clears it
/// on leaving. The bit does not depend on the eye's distance. The paired
/// record docs/mog-house-services-observations.json saw it in the Layout; the
/// two close views were not observed with the player in front of the eye.
fn hide_self_in_mog_views(
    shown: Res<ShownViewPose>,
    mut bodies: Query<&mut Visibility, With<IsSelf>>,
) {
    if !shown.written {
        return;
    }
    for mut visibility in &mut bodies {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
    }
}

/// Forgets the pose once no view draws. While one draws, keeps the chase
/// camera seated at the reference's resting eye, 4.0 behind and 1.5 over the
/// anchor, not the nearer eye of a room login
/// (docs/mog-house-layout-live-check-implement-d433-w148-20261226.json). The
/// chase camera writes its pose before the views do, so a seat made on the
/// first frame without a view would draw one frame of the old eye. A seat that
/// is already pending, such as a zone-in's, stands.
fn hand_over_view_pose(mut shown: ResMut<ShownViewPose>, chase: Option<ResMut<ChaseCamera>>) {
    let drawing = std::mem::take(&mut shown.written);
    if !drawing {
        shown.pose = None;
        return;
    }
    let Some(mut chase) = chase.filter(|chase| !chase.snap_to_anchor) else {
        return;
    };
    let yaw = chase.yaw;
    chase.seat_behind(yaw);
}

/// The player's place, for [`taken_over_pose`].
pub(crate) type PlayerBody<'w, 's> =
    Query<'w, 's, &'static Transform, (With<IsSelf>, Without<OperatorCamera>)>;

/// Keeps [`ShownViewPose`] for the Mog House views.
pub(crate) struct ViewPosePlugin;

impl Plugin for ViewPosePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShownViewPose>().add_systems(
            Update,
            (
                hide_self_in_mog_views.after(crate::camera::self_visibility_for_camera_mode_system),
                hand_over_view_pose,
            )
                .chain()
                .after(MogLayoutCameraSet),
        );
    }
}

/// Adds [`ViewPosePlugin`] once for all the views that share it.
pub(crate) fn add_view_pose(app: &mut App) {
    if !app.is_plugin_added::<ViewPosePlugin>() {
        app.add_plugins(ViewPosePlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_taken_over_camera_looks_past_the_player() {
        let pivot = Vec3::new(1.0, 1.15, -2.0);
        let camera = Transform::from_translation(pivot + Vec3::new(0.0, 1.5, 4.0))
            .looking_at(pivot, Vec3::Y);
        let pose = taken_over_pose(&camera, Some(Vec3::new(1.0, 0.0, -2.0)));
        assert!(pose.eye.distance(camera.translation) < 1e-5, "{pose:?}");
        assert!(pose.target.distance(pivot) < 1e-5, "{pose:?}");
        let alone = taken_over_pose(&camera, None);
        let ahead = camera.translation + *camera.forward() * LEAST_OPENING_REACH;
        assert!(alone.target.distance(ahead) < 1e-5, "{alone:?}");
    }

    /// The chase camera writes before the views, so its first frame after a
    /// close view must already find the resting seat.
    #[test]
    fn the_first_frame_after_a_view_has_the_resting_eye() {
        #[derive(Resource, Default)]
        struct Drawn(Option<(f32, f32, f32)>);
        fn chase_frame(mut chase: ResMut<ChaseCamera>, mut drawn: ResMut<Drawn>) {
            chase.snap_to_anchor = false;
            drawn.0 = Some((chase.distance, chase.pitch, chase.yaw));
        }
        let (room_distance, room_pitch) = ChaseCamera::zone_in_seat(true);
        let mut app = App::new();
        add_view_pose(&mut app);
        app.init_resource::<Drawn>()
            .add_systems(Update, chase_frame.before(MogLayoutCameraSet))
            .insert_resource(ChaseCamera {
                distance: room_distance,
                pitch: room_pitch,
                yaw: 1.0,
                ..Default::default()
            });
        app.world_mut()
            .resource_mut::<ShownViewPose>()
            .show(ViewPose {
                eye: Vec3::ONE,
                target: Vec3::ZERO,
            });
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<Drawn>().0,
            Some((
                ChaseCamera::RESTING_STANDOFF,
                ChaseCamera::resting_pitch(),
                1.0
            ))
        );
    }

    #[test]
    fn a_shown_pose_is_forgotten_after_a_frame_without_a_view() {
        let mut app = App::new();
        add_view_pose(&mut app);
        let drawn = ViewPose {
            eye: Vec3::ONE,
            target: Vec3::ZERO,
        };
        app.world_mut().resource_mut::<ShownViewPose>().show(drawn);
        app.update();
        let camera = Transform::from_xyz(0.0, 0.0, 5.0);
        let held = app.world().resource::<ShownViewPose>();
        assert_eq!(held.take_over(&camera, None), drawn);
        app.update();
        let held = app.world().resource::<ShownViewPose>();
        assert_eq!(held.take_over(&camera, None).eye, camera.translation);
    }
}
