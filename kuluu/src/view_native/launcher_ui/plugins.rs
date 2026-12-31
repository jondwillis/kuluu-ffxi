//! The launcher's plugins, in the order they register.
//!
//! Plugin order does not order systems: Bevy runs systems with no ordering between them in any
//! order. A system that must run before another declares it with `.before` or `.after`.

use bevy::app::{PluginGroup, PluginGroupBuilder};
use bevy::prelude::*;

use super::super::{gamepad_input, AppPhase};
use super::client_era_check::ClientEraStatus;
use super::composition::{
    assert_every_step, provide_step, LauncherStep, LauncherWorkflow, LauncherWorkflows,
};
use super::server_version_check::ServerVersionStatus;
use super::*;

/// Every launcher workflow except the screens after sign-in, which the profile's group adds. The
/// caller inserts the session adapters first; see [`super::register`].
pub(crate) struct LauncherPlugins;

impl PluginGroup for LauncherPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(LauncherSessionPlugin)
            .add(agreement::AgreementPlugin)
            .add(lobby_dialog::LobbyDialogPlugin)
            .add(settings_mgmt::SettingsManagementPlugin)
            .add(LauncherShellPlugin)
            .add(SignInPlugin)
            .add(ServerProfilesPlugin)
            .add(dat_setup::InstallSetupPlugin)
            .add(LauncherSettingsPlugin)
            .add(change_password::PasswordChangePlugin)
            .add(RosterModelsPlugin)
            .add(CharacterSelectPlugin)
            .add(WorldHandoffPlugin)
            .add(ErrorBoxPlugin)
            .add(brand::BrandPlugin)
            .add(footer::FooterPlugin)
            .add(updater::UpdaterPlugin)
            .add(server_version_check::ServerVersionCheckPlugin)
            .add(client_era_check::ClientEraCheckPlugin)
            .add(char_create::CharacterCreationRequestsPlugin)
            .add(char_list::CharacterDeletionPlugin)
            .add(account_create::AccountCreationPlugin)
    }
}

/// The state machine and the state the workflows share. The version, era and brand resources are
/// here with neutral values because the sign-in form reads them whether or not their plugins run.
pub(crate) struct LauncherSessionPlugin;

impl Plugin for LauncherSessionPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<LauncherState>();
        app.init_resource::<LauncherFlow>()
            .init_resource::<LoginErrorMsg>()
            .init_resource::<LoginErrorHeading>()
            .init_resource::<LoginErrorReturn>()
            .init_resource::<OpenedLobby>()
            .init_resource::<Credentials>()
            .init_resource::<CharListData>()
            .init_resource::<SelectedChar>()
            .init_resource::<PendingConnect>()
            .init_resource::<ServerSelectForm>()
            .init_resource::<LauncherWorkflows>()
            .init_resource::<brand::BrandMark>()
            .init_resource::<ServerVersionStatus>()
            .init_resource::<ClientEraStatus>();
    }

    fn finish(&self, app: &mut App) {
        assert_every_step(app);
        let creates = app
            .world()
            .resource::<LauncherWorkflows>()
            .offers(LauncherWorkflow::CreateCharacter);
        assert!(
            !creates || app.is_plugin_added::<char_create::CharacterCreationRequestsPlugin>(),
            "the character creation screens need CharacterCreationRequestsPlugin"
        );
    }
}

/// The camera, the window title, the shared panel widgets and the focus model.
///
/// One pad-driven focus model serves every launcher screen: the producer in `gamepad_input` writes
/// `LauncherNav` earlier in the same `Update`, so the ring moves on the frame the pad was read.
pub(crate) struct LauncherShellPlugin;

impl Plugin for LauncherShellPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::Shell);

        app.add_systems(OnEnter(AppPhase::Launcher), spawn_launcher_camera)
            .add_systems(OnExit(AppPhase::Launcher), despawn_launcher_camera);

        app.add_systems(
            Update,
            (
                sync_window_title,
                common::update_server_chips,
                common::scroll_region_wheel_system,
                common::update_panel_scrollbar_visibility,
            )
                .run_if(in_state(AppPhase::Launcher)),
        );

        app.add_observer(common::on_pointer_press);

        app.add_message::<gamepad_input::LauncherNav>()
            .add_message::<steam_keyboard::OskRequest>()
            .init_resource::<gamepad_input::LauncherNavRepeat>()
            .init_resource::<common::LauncherFocusMode>()
            .add_systems(
                Update,
                (
                    common::reconcile_focus_system,
                    common::focus_default_target_system,
                    common::launcher_focus_nav_system,
                    common::armed_delete_cue_system,
                    steam_keyboard::osk_system,
                    common::launcher_page_scroll_system,
                    common::scroll_focus_into_view_system,
                    common::log_focus_changes_system,
                )
                    .chain()
                    .after(gamepad_input::gamepad_launcher_nav_system)
                    .run_if(in_state(AppPhase::Launcher)),
            )
            .add_systems(
                First,
                common::drop_keys_leaving_screen_system.run_if(in_state(AppPhase::Launcher)),
            )
            .add_systems(
                OnExit(AppPhase::Launcher),
                (common::drain_focus_mode, gamepad_input::drain_launcher_nav),
            );
    }
}

/// The sign-in form, its stored credentials and the sign-in itself.
pub(crate) struct SignInPlugin;

impl Plugin for SignInPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::SignIn);
        app.init_resource::<LoginForm>()
            .init_resource::<login::LoginUiDirty>();

        app.add_systems(
            OnEnter(AppPhase::Launcher),
            (restore_login_error_on_reentry, resume_sign_in).chain(),
        );

        app.add_systems(
            OnEnter(LauncherState::Login),
            (begin_sign_in_flow, decide_initial_screen)
                .chain()
                .before(login::spawn_login_ui),
        );
        app.add_systems(
            Update,
            async_work::poll_keyring_prefill.run_if(in_state(LauncherState::Login)),
        );
        app.add_systems(
            OnExit(LauncherState::Login),
            async_work::drop_keyring_prefill,
        );

        app.add_systems(OnEnter(LauncherState::Login), login::spawn_login_ui)
            .add_systems(OnExit(LauncherState::Login), login::despawn_login_ui)
            .add_systems(
                Update,
                (
                    direct_mode_login_autostart,
                    login::keyboard_input_system,
                    login::redraw_login_form_system,
                    login::mark_dirty_on_version_change.before(login::rebuild_login_ui_system),
                    login::rebuild_login_ui_system,
                )
                    .run_if(in_state(LauncherState::Login)),
            );

        app.add_systems(
            Update,
            login::arrow_nav_system.run_if(in_state(LauncherState::Login)),
        );

        app.add_systems(
            OnEnter(LauncherState::AuthInFlight),
            (async_work::spawn_auth_task, async_work::spawn_auth_ui),
        )
        .add_systems(
            OnExit(LauncherState::AuthInFlight),
            async_work::despawn_auth_ui,
        )
        .add_systems(
            Update,
            (async_work::drive_auth_ui, async_work::poll_auth_system)
                .run_if(in_state(LauncherState::AuthInFlight)),
        );
    }
}

/// The saved server list and its editor.
pub(crate) struct ServerProfilesPlugin;

impl Plugin for ServerProfilesPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::ServerProfiles);
        app.init_resource::<ServerSelectCursor>()
            .init_resource::<server_select::PendingServerDelete>()
            .init_resource::<ServerEditForm>();

        app.add_systems(
            OnEnter(LauncherState::ServerSelect),
            server_select::spawn_ui,
        )
        .add_systems(
            OnExit(LauncherState::ServerSelect),
            server_select::despawn_ui,
        )
        .add_systems(
            Update,
            server_select::keyboard_input_system.run_if(in_state(LauncherState::ServerSelect)),
        );

        app.insert_resource(server_edit::ServerEditUiDirty(false))
            .add_systems(OnEnter(LauncherState::ServerEdit), server_edit::spawn_ui)
            .add_systems(OnExit(LauncherState::ServerEdit), server_edit::despawn_ui)
            .add_systems(
                Update,
                (
                    server_edit::keyboard_input_system,
                    server_edit::rebuild_ui_system,
                    server_edit::redraw_system,
                )
                    .chain()
                    .run_if(in_state(LauncherState::ServerEdit)),
            );
    }
}

/// The launcher Settings screen with its Graphics and Config pages.
pub(crate) struct LauncherSettingsPlugin;

impl Plugin for LauncherSettingsPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::Settings);
        app.init_resource::<settings::SettingsForm>()
            .init_resource::<settings::SettingsUiDirty>()
            .init_resource::<GraphicsReturn>();

        app.add_systems(
            OnEnter(LauncherState::Settings),
            (settings::load_settings_form, settings::spawn_ui).chain(),
        )
        .add_systems(OnExit(LauncherState::Settings), settings::despawn_ui)
        .add_systems(
            Update,
            (
                settings::keyboard_input_system,
                settings::rebuild_settings_ui_system,
            )
                .run_if(in_state(LauncherState::Settings)),
        );

        app.init_resource::<graphics::GraphicsAdvancedOpen>()
            .init_resource::<graphics::GraphicsDlssOpen>()
            .add_systems(OnEnter(LauncherState::Graphics), graphics::spawn_ui)
            .add_systems(OnExit(LauncherState::Graphics), graphics::despawn_ui)
            .add_systems(
                Update,
                (
                    graphics::keyboard_input_system,
                    graphics::redraw_graphics_system,
                    graphics::redraw_advanced_visibility,
                    graphics::redraw_dlss_visibility,
                    graphics::update_scrollbar_visibility,
                )
                    .run_if(in_state(LauncherState::Graphics)),
            );

        app.add_systems(OnEnter(LauncherState::Config), graphics::spawn_config_ui)
            .add_systems(OnExit(LauncherState::Config), graphics::despawn_ui)
            .add_systems(
                Update,
                (
                    graphics::keyboard_input_system,
                    graphics::redraw_graphics_system,
                )
                    .run_if(in_state(LauncherState::Config)),
            );
    }
}

/// The character models behind the character list.
pub(crate) struct RosterModelsPlugin;

impl Plugin for RosterModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(LauncherState::CharList),
            char_preview::spawn_preview,
        )
        .add_systems(
            OnExit(LauncherState::CharList),
            char_preview::despawn_preview_unless_prompting,
        )
        // A deletion's notice stands over the roster scene and its models.
        .add_systems(
            OnEnter(LauncherState::LobbyNotice),
            char_preview::spawn_preview.run_if(resource_exists::<char_list::DeleteReturn>),
        )
        .add_systems(
            OnExit(LauncherState::CharDeleteConfirm),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            OnExit(LauncherState::SettingsSlots),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            OnExit(LauncherState::SettingsConfirm),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            OnExit(LauncherState::SettingsNotice),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            Update,
            (
                char_preview::poll_pending_preview,
                char_preview::drive_preview_pose,
                kuluu_render::ffxi_actor_render::tick_ffxi_render_actors,
                char_preview::seat_actors,
            )
                .chain()
                .run_if(char_preview::roster_scene_shown),
        );
    }
}

/// What every character list shares: the sign-in landing, the end of a deletion and the pick of a
/// `--character` launch.
pub(crate) struct CharacterSelectPlugin;

impl Plugin for CharacterSelectPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::CharacterSelect);
        app.init_resource::<SignInLanding>()
            .add_systems(
                OnEnter(LauncherState::CharList),
                char_list::end_delete_return,
            )
            .add_systems(
                OnEnter(LauncherState::LoginError),
                char_list::end_delete_return,
            )
            .add_systems(OnEnter(LauncherState::Login), char_list::end_delete_return)
            .add_systems(
                OnEnter(LauncherState::TitleMenu),
                char_list::end_delete_return,
            )
            .add_systems(
                Update,
                direct_mode_charlist_autoselect.run_if(in_state(LauncherState::CharList)),
            );
    }
}

/// The select request, the sign-in that reopens a lost lobby and the one handoff to the game.
pub(crate) struct WorldHandoffPlugin;

impl Plugin for WorldHandoffPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::WorldHandoff);
        app.add_systems(
            OnEnter(LauncherState::ConnectInFlight),
            (
                populate_self_appearance,
                async_work::spawn_connect_task,
                async_work::spawn_connect_ui.run_if(plain_connect_panel),
            ),
        )
        .add_systems(
            OnExit(LauncherState::ConnectInFlight),
            async_work::despawn_connect_ui,
        )
        .add_systems(
            Update,
            async_work::poll_connect_system.run_if(in_state(LauncherState::ConnectInFlight)),
        );
        app.add_systems(Update, (lobby_reopen::start, lobby_reopen::poll));
        app.add_systems(OnEnter(LauncherState::Done), advance_to_connecting);
    }
}

/// The box that reports a failed sign-in, select or request.
pub(crate) struct ErrorBoxPlugin;

impl Plugin for ErrorBoxPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::ErrorBox);
        app.add_systems(
            OnEnter(LauncherState::LoginError),
            (login::spawn_error_ui, clear_direct_mode_on_error),
        )
        .add_systems(
            OnExit(LauncherState::LoginError),
            (login::despawn_error_ui, reset_login_error_return),
        )
        .add_systems(
            Update,
            (
                login::error_keyboard_system,
                async_work::show_following_refusal,
            )
                .chain()
                .run_if(in_state(LauncherState::LoginError)),
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::keyboard::KeyboardInput;
    use bevy::input_focus::{InputFocus, InputFocusVisible};
    use kuluu_session::lobby_client::CharSlot;

    use super::super::lobby::{CharacterCreationPlugin, LobbyPlugins};
    use super::*;

    /// Stands in for the window, the pad and the cameras.
    struct HeadlessShellPlugin;

    impl Plugin for HeadlessShellPlugin {
        fn build(&self, app: &mut App) {
            provide_step(app, LauncherStep::Shell);
            app.add_message::<gamepad_input::LauncherNav>();
        }
    }

    #[derive(Resource, Default)]
    struct Handoffs(Vec<u32>);

    fn headless(launcher: PluginGroupBuilder, screens: PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::scene::ScenePlugin,
        ))
        .init_asset::<Mesh>()
        .init_state::<AppPhase>()
        .add_message::<KeyboardInput>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<InputFocus>()
        .init_resource::<InputFocusVisible>()
        .init_resource::<kuluu_render::scene::SelfAppearance>()
        .init_resource::<crate::platform::PlatformProfile>()
        .add_plugins((
            launcher
                .disable::<LauncherShellPlugin>()
                .add(HeadlessShellPlugin),
            screens,
        ));
        app
    }

    fn without_creation() -> PluginGroupBuilder {
        LauncherPlugins
            .build()
            .disable::<updater::UpdaterPlugin>()
            .disable::<account_create::AccountCreationPlugin>()
            .disable::<char_create::CharacterCreationRequestsPlugin>()
    }

    fn compact_list_only() -> PluginGroupBuilder {
        CompactLauncherPlugins
            .build()
            .disable::<char_create::CompactCharCreatePlugin>()
    }

    fn workflows(app: &App) -> LauncherWorkflows {
        app.world().resource::<LauncherWorkflows>().clone()
    }

    #[test]
    fn both_profiles_offer_every_workflow() {
        for screens in [LobbyPlugins.build(), CompactLauncherPlugins.build()] {
            let mut app = headless(LauncherPlugins.build(), screens);
            app.finish();
            for workflow in [
                LauncherWorkflow::CreateAccount,
                LauncherWorkflow::ChangePassword,
                LauncherWorkflow::CreateCharacter,
            ] {
                assert!(workflows(&app).offers(workflow), "{workflow:?}");
            }
        }
    }

    #[test]
    fn an_omitted_workflow_is_not_offered_and_every_step_remains() {
        for screens in [
            LobbyPlugins.build().disable::<CharacterCreationPlugin>(),
            compact_list_only(),
        ] {
            let mut app = headless(without_creation(), screens);
            app.finish();
            let workflows = workflows(&app);
            assert!(!workflows.offers(LauncherWorkflow::CreateAccount));
            assert!(!workflows.offers(LauncherWorkflow::CreateCharacter));
            assert!(workflows.offers(LauncherWorkflow::ChangePassword));
        }
    }

    #[test]
    #[should_panic(expected = "need CharacterCreationRequestsPlugin")]
    fn creation_screens_without_their_requests_are_rejected() {
        headless(without_creation(), LobbyPlugins.build()).finish();
    }

    #[test]
    #[should_panic(expected = "no launcher plugin provides [CharacterDeletion]")]
    fn a_launcher_without_a_required_step_is_rejected() {
        let launcher = LauncherPlugins
            .build()
            .disable::<char_list::CharacterDeletionPlugin>();
        headless(launcher, LobbyPlugins.build()).finish();
    }

    fn update_until(app: &mut App, wanted: LauncherState) {
        for _ in 0..8 {
            app.update();
            let state = app.world().get_resource::<State<LauncherState>>();
            if state.is_some_and(|state| *state.get() == wanted) {
                return;
            }
        }
        panic!("the launcher never reached {wanted:?}");
    }

    /// A `--character` launch with no updater, account creation or character creation signs in,
    /// picks the named character and hands over to the game once.
    #[test]
    fn a_launcher_without_optional_workflows_enters_the_world_once() {
        // Nothing drives the runtime, so the real requests never leave it.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        // The disabled checks read the launcher store and the install of this machine. The models
        // need the renderer.
        let launcher = without_creation()
            .disable::<server_version_check::ServerVersionCheckPlugin>()
            .disable::<client_era_check::ClientEraCheckPlugin>()
            .disable::<RosterModelsPlugin>()
            .disable::<footer::FooterPlugin>();
        let mut app = headless(launcher, compact_list_only());
        insert_session_adapters(
            &mut app,
            "127.0.0.1",
            Arc::new(AuthClient::new(
                "127.0.0.1",
                ffxi_proto::login::LOGIN_AUTH_PORT,
            )),
            Arc::new(LobbyClient::new(
                "127.0.0.1",
                ffxi_proto::login::LOGIN_DATA_PORT,
                ffxi_proto::login::LOGIN_VIEW_PORT,
            )),
            Defaults {
                user: Some("player".into()),
                password: Some("x".into()),
                char_name: Some("Second".into()),
            },
            runtime.handle().clone(),
        );
        app.insert_resource(agreement::AgreementAccepted(true))
            .insert_resource(CliOverridesPresent)
            .insert_resource(DirectModeAutostart)
            .init_resource::<Handoffs>()
            .add_systems(
                OnEnter(AppPhase::Connecting),
                |pending: Res<PendingConnect>, mut handoffs: ResMut<Handoffs>| {
                    let selection = pending.0.as_ref().expect("a selected character");
                    handoffs.0.push(selection.char_id);
                },
            );
        app.finish();
        app.cleanup();

        let chars: Vec<CharSlot> = [(1, "First"), (2, "Second")]
            .map(|(char_id, name)| CharSlot {
                char_id,
                name: name.into(),
                ..default()
            })
            .into();
        update_until(&mut app, LauncherState::AuthInFlight);
        let flow = *app.world().resource::<LauncherFlow>();
        app.insert_resource(async_work::mock_replies::sign_in(flow, chars.clone()));
        update_until(&mut app, LauncherState::ConnectInFlight);
        let selected = app.world().resource::<SelectedChar>().0.clone();
        assert_eq!(selected, Some(chars[1].clone()));
        let flow = *app.world().resource::<LauncherFlow>();
        app.insert_resource(async_work::mock_replies::select(flow, &chars[1]));
        for _ in 0..8 {
            app.update();
        }

        assert_eq!(
            *app.world().resource::<State<AppPhase>>().get(),
            AppPhase::Connecting
        );
        assert_eq!(app.world().resource::<Handoffs>().0, [2]);
    }
}
