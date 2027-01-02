//! The target selection plugin and its scheduling contract.

use bevy::prelude::*;

use kuluu_render::target_apply::TargetAssignPlugin;
use kuluu_render::target_request::{ServerRetargetSet, TargetAssignSet};

use crate::view_native::input;
use crate::view_native::slash_commands::SlashSystems;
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
///
/// In one frame the player's selection applies before the server retarget, so
/// the server's target wins.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetSelectionSet;

/// The sub-target start step, ordered after text input, which requests it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubTargetStartSet;

/// Owns the baseline target selection systems: Tab/Shift-Tab cycle, F8 and
/// other nearest keys, Enter with no target, the control surface's select by id,
/// the sub-target start step, and the
/// [`ActorOrder`] that breaks a first pick's tie. It also applies the targets that the pointer, the
/// party list, the Link menu and text input ask for, in [`TargetAssignSet`].
///
/// An enhanced selector replaces this plugin as the single selection owner;
/// omitting it leaves chat, menus, camera, and the rest of world input working.
pub struct TargetSelectionPlugin;

/// Adds the apply step for the inputs that choose a target themselves.
///
/// The step follows text input because text input must first read the target that
/// [`TargetSelectionSet`] picks. It precedes the sub-target start and the ChangeTarget dispatch, so
/// both read the new target in the frame of the input.
pub(crate) fn add_target_assign(app: &mut App) {
    if !app.is_plugin_added::<TargetAssignPlugin>() {
        app.add_plugins(TargetAssignPlugin);
    }
    app.configure_sets(
        Update,
        ServerRetargetSet
            .after(TargetSelectionSet)
            .after(TargetAssignSet)
            .after(SubTargetStartSet)
            .after(text_input::text_input_system)
            .after(text_input::mouse_nav_dispatch_system)
            .before(input::dispatch_target_change_system)
            .before(kuluu_render::hud::target_panel::TargetPanelSet),
    )
    .configure_sets(
        Update,
        TargetAssignSet
            .after(TargetSelectionSet)
            .after(text_input::text_input_system)
            .after(SlashSystems::Parse)
            .after(SlashSystems::Apply)
            .before(SubTargetStartSet)
            .before(text_input::mouse_nav_dispatch_system)
            .before(input::dispatch_target_change_system)
            .before(kuluu_render::hud::target_panel::TargetPanelSet),
    );
}

impl Plugin for TargetSelectionPlugin {
    fn build(&self, app: &mut App) {
        add_target_assign(app);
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
    use kuluu_render::input_mode::{SubTargetAction, SubTargetState};
    use kuluu_render::keybinds::Preset;
    use kuluu_render::target_request::{TargetAssign, TargetAssignQueue};
    use kuluu_render::{
        Action, CameraMode, CameraTransition, ChaseCamera, CursorLockRequest, InputMode, LockOn,
        SceneState, Target,
    };
    use kuluu_session::state::{ActionKind, AgentCommand};

    use super::*;
    use crate::view_native::auto_target::AutoRetargetPlugin;
    use crate::view_native::dpad_target::TargetStep;
    use crate::view_native::gamepad_input::PadPressed;
    use crate::view_native::input::{
        dispatch_target_change_system, handle_input_system, AutoRun, CommandTx, SubmittedSwitch,
        WorldInputClaim,
    };
    use crate::view_native::text_input::text_tokens::tests::named_entity;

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

    const SELF_ID: u32 = 0xE111_0009;
    const MOB_ID: u32 = 0x0110_1002;
    const ATTACKER_ID: u32 = 0x0110_1003;

    /// An engaged player with the baseline selection and the ChangeTarget dispatch.
    fn engaged_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let mut app = input_app(true);
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx))
            .init_resource::<SubmittedSwitch>()
            .add_systems(
                Update,
                dispatch_target_change_system.run_if(in_state(AppPhase::InGame)),
            );
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.self_char_id = Some(SELF_ID);
        snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
        let mut mob = named_entity(MOB_ID, "Mob");
        mob.kind = kuluu_snapshot::EntityKind::Mob;
        snapshot.entities = vec![named_entity(SELF_ID, "Self"), mob];
        (app, rx)
    }

    fn sent_targets(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<u32> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|command| match command {
                AgentCommand::Action {
                    target_id,
                    kind: ActionKind::ChangeTarget,
                    ..
                } => target_id,
                other => panic!("unexpected command {other:?}"),
            })
            .collect()
    }

    #[test]
    fn keyboard_and_pad_selection_each_send_one_change_target() {
        let (mut app, mut rx) = engaged_app();
        app.world_mut().spawn((
            Camera::default(),
            Transform::default(),
            kuluu_render::OperatorCamera,
        ));

        tap(&mut app, KeyCode::F1);
        app.update();
        assert_eq!(sent_targets(&mut rx), [SELF_ID]);

        app.world_mut().resource_mut::<Target>().id = Some(MOB_ID);
        app.update();
        assert_eq!(sent_targets(&mut rx), [MOB_ID]);

        app.world_mut()
            .resource_mut::<PadPressed>()
            .step_target(Some(TargetStep::Own));
        app.update();
        app.world_mut()
            .resource_mut::<PadPressed>()
            .step_target(None);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(SELF_ID));
        assert_eq!(sent_targets(&mut rx), [SELF_ID]);
    }

    /// The engaged target dies while another monster attacks the player.
    fn kill_the_target(app: &mut App, rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) {
        app.add_systems(
            Update,
            kuluu_render::scene::auto_clear_target_system.before(TargetSelectionSet),
        );
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        let mut attacker = named_entity(ATTACKER_ID, "Attacker");
        attacker.kind = kuluu_snapshot::EntityKind::Mob;
        attacker.bt_target_id = SELF_ID;
        snapshot.entities.push(attacker);
        snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: MOB_ID,
            attack_issued: false,
        });
        app.world_mut().resource_mut::<Target>().id = Some(MOB_ID);
        app.update();
        assert_eq!(sent_targets(rx), [MOB_ID]);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[1]
            .hp_pct = Some(0);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn an_engaged_player_keeps_a_present_main_target_through_f1() {
        let (mut app, _rx) = engaged_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: MOB_ID,
            attack_issued: false,
        });
        app.world_mut().resource_mut::<Target>().id = Some(MOB_ID);
        app.update();

        tap(&mut app, KeyCode::F1);
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_ID));
    }

    #[test]
    fn with_auto_retarget_each_kill_asks_for_the_attacker_once() {
        let (mut app, mut rx) = engaged_app();
        app.add_plugins(AutoRetargetPlugin);
        kill_the_target(&mut app, &mut rx);
        assert_eq!(sent_targets(&mut rx), [ATTACKER_ID]);
    }

    #[test]
    fn without_auto_retarget_a_target_death_leaves_manual_input_working() {
        let (mut app, mut rx) = engaged_app();
        kill_the_target(&mut app, &mut rx);
        assert!(sent_targets(&mut rx).is_empty());

        // With no main target left, the engage goal pins nothing and the keys select.
        tap(&mut app, KeyCode::F1);
        assert_eq!(app.world().resource::<Target>().id, Some(SELF_ID));
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.self_server_status = 0;
        snapshot.current_goal = None;

        tap(&mut app, KeyCode::F1);
        assert_eq!(app.world().resource::<Target>().id, Some(SELF_ID));

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Numpad8);
        app.world_mut()
            .resource_mut::<PadPressed>()
            .fire(Action::ToggleAutorun);
        app.update();
        assert!(app.world().resource::<AutoRun>().phantom_forward);
        *app.world_mut().resource_mut::<PadPressed>() = PadPressed::default();

        tap(&mut app, KeyCode::Slash);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
    }

    /// The server's 0x058 and a chosen target in one frame.
    #[test]
    fn a_server_retarget_beats_a_target_request_in_the_same_frame() {
        let (mut app, mut rx) = engaged_app();
        app.init_resource::<kuluu_render::EventLog>().add_systems(
            Update,
            kuluu_render::scene::apply_server_retarget_system.in_set(ServerRetargetSet),
        );
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::TargetChanged {
                target_id: Some(MOB_ID),
            });
        app.world_mut()
            .resource_mut::<TargetAssignQueue>()
            .0
            .push(TargetAssign::silent(Some(SELF_ID)));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_ID));
        assert_eq!(sent_targets(&mut rx), [MOB_ID]);
    }

    /// The server's 0x058 and a player's key in one frame.
    #[test]
    fn a_server_retarget_beats_the_players_selection_in_the_same_frame() {
        let (mut app, mut rx) = engaged_app();
        app.init_resource::<kuluu_render::EventLog>().add_systems(
            Update,
            kuluu_render::scene::apply_server_retarget_system.in_set(ServerRetargetSet),
        );
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::TargetChanged {
                target_id: Some(MOB_ID),
            });
        tap(&mut app, KeyCode::F1);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_ID));
        assert_eq!(sent_targets(&mut rx), [MOB_ID]);
    }

    #[test]
    fn leaving_the_game_closes_the_sub_target_cursor() {
        let mut app = input_app(true);
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::SubTarget(SubTargetState::open(
            SubTargetAction::PickSub,
            0,
            InputMode::World,
        ));
        app.update();
        assert!(app.world().resource::<SceneState>().sub_target_open);

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(!app.world().resource::<SceneState>().sub_target_open);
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
