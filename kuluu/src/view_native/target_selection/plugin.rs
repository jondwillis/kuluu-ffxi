//! The target selection plugin and its scheduling contract.

use bevy::prelude::*;

use crate::view_native::input;
use crate::view_native::text_input;
use crate::view_native::AppPhase;

use super::actor_order::{self, ActorOrder};
use super::model::TargetRequest;
use super::{
    by_id, command_range, ground_target, input as selection_input, party_cursor, sub_target,
};

/// The target selection stages, ordered after world input mapping and before
/// text input, command dispatch, and the target HUD. Text input reads the
/// target this set picks, so the press that selects a target does not also
/// open the Commands list.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetSelectionSet;

/// The sub-target start step, ordered after text input, which requests it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubTargetStartSet;

/// Owns the baseline target selection systems: Tab/Shift-Tab cycle, F8 and
/// other nearest keys, Enter with no target, the control surface's select by id,
/// the sub-target start step, and the
/// [`ActorOrder`] that breaks a first pick's tie.
///
/// An enhanced selector replaces this plugin as the single selection owner;
/// omitting it leaves chat, menus, camera, and the rest of world input working.
pub struct TargetSelectionPlugin;

impl Plugin for TargetSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActorOrder>()
            .init_resource::<by_id::SelectByIdQueue>()
            .add_systems(
                Update,
                party_cursor::party_cursor_rows_system
                    .after(input::handle_input_system)
                    .before(text_input::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_message::<TargetRequest>()
            .add_message::<kuluu_render::hud::chat_panel::DismissLogRow>()
            .configure_sets(
                Update,
                TargetSelectionSet
                    .after(input::handle_input_system)
                    .before(text_input::text_input_system)
                    .before(text_input::mouse_nav_dispatch_system)
                    .before(input::dispatch_target_change_system)
                    .before(kuluu_render::hud::target_panel::TargetPanelSet)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                (
                    actor_order::update_actor_order_system,
                    sub_target::publish_undrawn_actors_system,
                    selection_input::map_target_input_system,
                    by_id::select_by_id_system,
                    selection_input::apply_target_request_system,
                )
                    .chain()
                    .in_set(TargetSelectionSet),
            )
            .configure_sets(
                Update,
                SubTargetStartSet
                    .after(text_input::text_input_system)
                    .after(TargetSelectionSet)
                    .before(text_input::mouse_nav_dispatch_system)
                    .before(input::dispatch_target_change_system)
                    .before(kuluu_render::hud::target_panel::TargetPanelSet)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                (
                    selection_input::apply_sub_target_start_system,
                    sub_target::sub_target_open_system,
                    ground_target::ground_target_system,
                    command_range::pick_range_system,
                )
                    .chain()
                    .in_set(SubTargetStartSet),
            )
            .add_systems(
                Update,
                sub_target::lock_follows_sub_cursor_system
                    .after(text_input::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                OnExit(AppPhase::InGame),
                selection_input::cleanup_target_selection_on_exit,
            );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use kuluu_render::keybinds::Preset;
    use kuluu_render::{
        CameraMode, CameraTransition, ChaseCamera, CursorLockRequest, InputMode, LockOn,
        SceneState, Target,
    };

    use super::*;
    use crate::view_native::gamepad_input::PadPressed;
    use crate::view_native::input::{handle_input_system, AutoRun, CommandTx, WorldInputClaim};

    pub(crate) fn input_app(with_selection: bool) -> App {
        let (tx, _rx) = tokio::sync::mpsc::channel(1);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f32(1.0 / 30.0),
            ))
            .insert_resource(Preset::Standard.bindings())
            .insert_resource(CommandTx(tx))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<PadPressed>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<AutoRun>()
            .init_resource::<CameraMode>()
            .init_resource::<ChaseCamera>()
            .init_resource::<CursorLockRequest>()
            .init_resource::<LockOn>()
            .init_resource::<CameraTransition>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .init_resource::<WorldInputClaim>()
            .init_state::<AppPhase>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_message::<AppExit>()
            .add_systems(
                Update,
                handle_input_system.run_if(in_state(AppPhase::InGame)),
            );
        if with_selection {
            app.add_plugins(TargetSelectionPlugin);
        }
        app.insert_state(AppPhase::InGame);
        app
    }

    fn tap(app: &mut App, key: KeyCode) {
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(key);
        }
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    #[test]
    fn baseline_profile_has_one_selection_owner() {
        let mut app = input_app(true);
        assert!(app.is_plugin_added::<TargetSelectionPlugin>());
        assert!(TargetSelectionPlugin.is_unique());
        assert!(app.world().contains_resource::<Messages<TargetRequest>>());
        app.update();
    }

    #[test]
    fn plugin_owns_selection_for_the_current_target() {
        const SELF_ID: u32 = 0xE111_0007;
        let mut app = input_app(true);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(SELF_ID);
        tap(&mut app, KeyCode::F1);
        assert_eq!(app.world().resource::<Target>().id, Some(SELF_ID));
    }

    #[test]
    fn confirm_after_a_talk_asks_for_the_nearest_actor() {
        const TALKED: u32 = 0x0110_1001;
        let mut app = input_app(true);
        app.insert_resource(kuluu_render::LastTalkTarget(Some(TALKED)));
        tap(&mut app, KeyCode::Enter);
        let requests: Vec<_> = app
            .world()
            .resource::<Messages<TargetRequest>>()
            .iter_current_update_messages()
            .cloned()
            .collect();
        assert!(
            matches!(
                requests[..],
                [TargetRequest::Nearest(
                    super::super::model::NearestPick::Enter
                )]
            ),
            "{requests:?}"
        );
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn omitting_the_plugin_leaves_chat_menu_camera_and_world_input_working() {
        let mut app = input_app(false);
        app.update();
        assert!(!app.is_plugin_added::<TargetSelectionPlugin>());

        tap(&mut app, KeyCode::Slash);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;

        tap(&mut app, KeyCode::NumpadSubtract);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 128;
        let yaw_before = app.world().resource::<ChaseCamera>().yaw;
        tap(&mut app, KeyCode::Numpad5);
        assert_ne!(app.world().resource::<ChaseCamera>().yaw, yaw_before);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(0xE111_0008);
        tap(&mut app, KeyCode::F1);
        assert_eq!(app.world().resource::<Target>().id, None);
    }
}
