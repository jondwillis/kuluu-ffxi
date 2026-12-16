//! The view of the Mog House room from above that the Layout row opens
//! (docs/mog-house-services-observations.json).
//!
//! While a Layout level of the Mog House menu is the snapshot's frame, this
//! module owns the operator camera's transform and hides the player's body.
//! The chase camera takes the transform back on the first frame without such
//! a level, which covers Back, Escape, a zone change and a disconnect.

use bevy::prelude::*;

use crate::camera::OperatorCamera;
use crate::components::IsSelf;
use crate::snapshot::SceneState;

/// Height of the eye above the room's floor centre. The reference pose was
/// not read out. At the default field of view this height gives the rug the
/// width it has in the reference frame, a quarter of a 16:9 frame.
const EYE_HEIGHT: f32 = 10.0;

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

/// The pose that looks straight down at `centre`, an offset from the room's
/// floor centre.
pub fn layout_camera_pose(centre: Vec3) -> Transform {
    let target = ROOM_CENTRE + centre;
    Transform::from_translation(target + Vec3::Y * EYE_HEIGHT).looking_at(target, FRAME_UP)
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
        let camera = app.world_mut().spawn((OperatorCamera, start)).id();
        let body = app.world_mut().spawn((IsSelf, Visibility::Inherited)).id();

        for level in [MogHouseMenuLevel::Root, MogHouseMenuLevel::GardeningSafe] {
            show(&mut app, Some(level));
            assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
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
