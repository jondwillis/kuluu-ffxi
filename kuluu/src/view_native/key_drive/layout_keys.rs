//! The view keys in the Mog House Layout through the key driver.

use super::tests::control_handler_app;
use super::*;
use kuluu_render::keybinds::Preset;
use kuluu_render::mog_layout::MogLayoutCursor;
use kuluu_render::mog_layout_view::{LayoutViewMode, MogLayoutView};
use kuluu_snapshot::{DialogState, MogHouseMenuLevel, MOG_MENU_NPC_ID};

/// In the Layout the view keys change the Layout view, not the chase camera's
/// first person.
#[test]
fn the_view_keys_step_the_layout_view_and_leave_the_chase_camera() {
    for key in ["V", "Numpad5"] {
        let queue = Arc::new(Mutex::new(vec![KeyMsg::Press(key.to_owned())]));
        let mut app = control_handler_app(queue, Preset::Standard.bindings());
        app.init_resource::<MogLayoutView>()
            .insert_resource(MogLayoutCursor {
                object: Some((1, 1)),
                ..Default::default()
            });
        app.world_mut()
            .resource_mut::<kuluu_render::SceneState>()
            .snapshot
            .dialog = Some(DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(MogHouseMenuLevel::LayoutPlace.prompt().into()),
            ..Default::default()
        });
        app.update();
        assert_eq!(
            app.world().resource::<MogLayoutView>().mode,
            LayoutViewMode::FromSouth,
            "{key}"
        );
        assert!(
            !app.world()
                .resource::<kuluu_render::CameraTransition>()
                .active,
            "{key}"
        );
    }
}
