//! The view of the Mog House room from above that the Layout row opens
//! (docs/mog-house-services-observations.json).
//!
//! While a Layout level of the Mog House menu is the snapshot's frame, this
//! module owns the operator camera's transform and hides the player's body.
//! The chase camera takes the transform back on the first frame without such
//! a level, which covers Back, Escape, a zone change and a disconnect.

use bevy::prelude::*;

use kuluu_render_core::components::IsSelf;
pub use kuluu_render_core::mog_view_state::MogLayoutView;
pub use kuluu_render_core::schedule_sets::MogLayoutCameraSet;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;

/// Height of the eye above the floor point it looks at. The reference pose
/// was not read out; this height and [`LAYOUT_FOV_DEG`] are solved from two
/// sizes in paired 1280x720 Layout frames: the rug on the floor and the
/// hanging lamp box, about 5.5 units above it.
const EYE_HEIGHT: f32 = 7.3;

/// The second floor's eye height: the reference keeps the eye 9 yalms from
/// its target there and 7 on the ground floor (`FFXiMain.dll` 30261102_0 VA
/// 0x101D5650, table 0x1037FC90).
const UPPER_EYE_HEIGHT: f32 = EYE_HEIGHT + 2.0;

/// How far south of the floor point the eye sits. The reference frames show a
/// slight tilt: cells near the top of the frame measured smaller than cells
/// near the bottom, and the lamp box sat north of the rug centre by the
/// amount an eye this far south gives.
const EYE_SOUTH: f32 = 0.15;

/// The vertical field of view of the Layout view, wider than the chase
/// camera's. It is the angle that drew the rug and the lamp box at the
/// reference sizes in Kuluu frames, solved with [`EYE_HEIGHT`].
pub const LAYOUT_FOV_DEG: f32 = 75.0;

/// The floor centre of the observed room, the first floor of the San d'Oria
/// Mog House. Other rooms were not observed.
const ROOM_CENTRE: Vec3 = Vec3::ZERO;

/// The world direction at the top of the frame. The reference compass showed
/// north there.
const FRAME_UP: Vec3 = Vec3::NEG_Z;

/// Shows the room from above while a Layout level is open.
pub struct MogLayoutViewPlugin;

impl Plugin for MogLayoutViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MogLayoutView>().add_systems(
            Update,
            (
                track_layout_view,
                place_layout_camera.in_set(MogLayoutCameraSet),
                widen_layout_fov.after(crate::camera::apply_view_fov_system),
                hide_self_in_layout_view
                    .after(crate::camera::self_visibility_for_camera_mode_system),
            )
                .chain(),
        );
    }
}

fn track_layout_view(state: Res<SceneState>, mut view: ResMut<MogLayoutView>) {
    let active = state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mog_house_menu_level())
        .is_some_and(|level| level.is_layout_view());
    if view.active != active {
        view.active = active;
    }
}

/// The pose that looks down at `centre`, an offset from the room's floor
/// centre, from slightly south of it.
pub fn layout_camera_pose(centre: Vec3, upper_floor: bool) -> Transform {
    let target = ROOM_CENTRE + centre;
    let height = if upper_floor {
        UPPER_EYE_HEIGHT
    } else {
        EYE_HEIGHT
    };
    // Bevy south is +Z.
    let eye = target + Vec3::new(0.0, height, EYE_SOUTH);
    Transform::from_translation(eye).looking_at(target, FRAME_UP)
}

/// The share of the remaining way the reference view moves toward the selection
/// each frame, at its [`REFERENCE_FPS`].
const EASE_PER_REFERENCE_FRAME: f32 = 0.3;
const REFERENCE_FPS: f32 = 30.0;

/// `from` moved toward `to` by the reference's ease over `seconds`, the same
/// path at any frame rate.
fn eased(from: Vec3, to: Vec3, seconds: f32) -> Vec3 {
    let left = (1.0 - EASE_PER_REFERENCE_FRAME).powf(seconds * REFERENCE_FPS);
    to + (from - to) * left
}

fn place_layout_camera(
    view: Res<MogLayoutView>,
    time: Res<Time>,
    mut shown: Local<Option<Vec3>>,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    if !view.active {
        *shown = None;
        return;
    }
    // The view opens on its target and eases only between selections.
    let centre = shown.map_or(view.centre, |from| {
        eased(from, view.centre, time.delta_secs())
    });
    *shown = Some(centre);
    let pose = layout_camera_pose(centre, view.upper_floor);
    for mut transform in &mut cameras {
        transform.translation = pose.translation;
        transform.rotation = pose.rotation;
    }
}

/// Sets the Layout field of view. The camera owner writes its own field of
/// view every frame, so it restores the view when Layout closes.
fn widen_layout_fov(
    view: Res<MogLayoutView>,
    mut cameras: Query<&mut Projection, With<OperatorCamera>>,
) {
    if !view.active {
        return;
    }
    let fov = LAYOUT_FOV_DEG.to_radians();
    for mut projection in &mut cameras {
        if let Projection::Perspective(perspective) = &mut *projection {
            if perspective.fov != fov {
                perspective.fov = fov;
            }
        }
    }
}

fn hide_self_in_layout_view(
    view: Res<MogLayoutView>,
    mut bodies: Query<&mut Visibility, With<IsSelf>>,
) {
    if !view.active {
        return;
    }
    for mut visibility in &mut bodies {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{DialogState, MogHouseMenuLevel, MOG_MENU_NPC_ID};

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Time>()
            .add_plugins(MogLayoutViewPlugin);
        app
    }

    fn show(app: &mut App, level: Option<MogHouseMenuLevel>) {
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            level.map(|level| DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                ..Default::default()
            });
        app.update();
    }

    #[test]
    fn the_view_eases_by_time_not_by_frame_count() {
        let (from, to) = (Vec3::ZERO, Vec3::new(4.0, 0.0, -2.0));
        let step = 1.0 / REFERENCE_FPS;
        let one = eased(from, to, step);
        assert!(one.distance(to * EASE_PER_REFERENCE_FRAME) < 1e-5);
        // Two reference frames, taken as two steps, one step or four.
        let two = eased(one, to, step);
        assert!(eased(from, to, 2.0 * step).distance(two) < 1e-5);
        let quarters = (0..4).fold(from, |at, _| eased(at, to, step / 2.0));
        assert!(quarters.distance(two) < 1e-5);
    }

    #[test]
    fn the_layout_levels_own_the_camera_and_hide_the_player() {
        let mut app = app();
        let start = Transform::from_xyz(3.0, 2.0, 1.0);
        let camera = app
            .world_mut()
            .spawn((OperatorCamera, start, Projection::default()))
            .id();
        let fov = |app: &App| match app.world().get::<Projection>(camera).unwrap() {
            Projection::Perspective(perspective) => perspective.fov,
            _ => unreachable!(),
        };
        let chase_fov = fov(&app);
        let body = app.world_mut().spawn((IsSelf, Visibility::Inherited)).id();

        for level in [MogHouseMenuLevel::Root, MogHouseMenuLevel::GardeningSafe] {
            show(&mut app, Some(level));
            assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
            assert_eq!(fov(&app), chase_fov);
            assert_eq!(
                *app.world().get::<Visibility>(body).unwrap(),
                Visibility::Inherited
            );
        }
        for level in [
            MogHouseMenuLevel::Layout,
            MogHouseMenuLevel::LayoutSafe,
            MogHouseMenuLevel::LayoutPlace,
        ] {
            show(&mut app, Some(level));
            let pose = app.world().get::<Transform>(camera).unwrap();
            assert_eq!(
                pose.translation,
                layout_camera_pose(Vec3::ZERO, false).translation
            );
            assert!(pose.forward().dot(Vec3::NEG_Y) > 0.999);
            assert!(pose.forward().z < 0.0, "the eye looks slightly north");
            assert!((fov(&app) - LAYOUT_FOV_DEG.to_radians()).abs() < 1e-6);
            assert_eq!(
                *app.world().get::<Visibility>(body).unwrap(),
                Visibility::Hidden
            );
        }

        // Without a Layout level the module writes nothing more.
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = start;
        show(&mut app, None);
        assert!(!app.world().resource::<MogLayoutView>().active);
        assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
    }
}
