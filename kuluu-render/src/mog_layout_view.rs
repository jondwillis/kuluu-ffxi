//! The view of the Mog House room from above that the Layout row opens
//! (docs/mog-house-services-observations.json).
//!
//! While a Layout level of the Mog House menu is the snapshot's frame, this
//! module owns the operator camera's transform and hides the player's body.
//! The chase camera takes the transform back on the first frame without such
//! a level, which covers Back, Escape, a zone change and a disconnect.

use bevy::prelude::*;

use crate::components::IsSelf;
use crate::snapshot::SceneState;
use crate::view_camera::OperatorCamera;

/// Height of the eye above the floor point it looks at. The reference pose
/// was not read out; this height and [`LAYOUT_FOV_DEG`] are solved from two
/// sizes in paired 1280x720 Layout frames: the rug on the floor and the
/// hanging lamp box, about 5.5 units above it.
const EYE_HEIGHT: f32 = 7.3;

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

/// Whether the Layout view is open this frame, and the floor point it looks
/// down at.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct MogLayoutView {
    pub active: bool,
    /// Offset from the room centre. The placement cursor's owner moves it so
    /// the cursor stays at the frame centre, as the reference camera did.
    pub centre: Vec3,
}

/// The system that writes the Layout view's camera pose. Hosts order it after
/// every other writer of the operator camera's transform.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MogLayoutCameraSet;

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
pub fn layout_camera_pose(centre: Vec3) -> Transform {
    let target = ROOM_CENTRE + centre;
    // Bevy south is +Z.
    let eye = target + Vec3::new(0.0, EYE_HEIGHT, EYE_SOUTH);
    Transform::from_translation(eye).looking_at(target, FRAME_UP)
}

fn place_layout_camera(
    view: Res<MogLayoutView>,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    if !view.active {
        return;
    }
    let pose = layout_camera_pose(view.centre);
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
            assert_eq!(pose.translation, layout_camera_pose(Vec3::ZERO).translation);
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
