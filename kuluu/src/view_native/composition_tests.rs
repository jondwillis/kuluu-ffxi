//! Builds the client composition with no window, then initializes every main-world schedule.
//! Bevy checks each system's parameter access at initialization, so a query conflict (B0001)
//! fails here instead of at the first client launch. No system runs.
//!
//! Every Kuluu plugin group is included: none needs a render device to build. The app is never
//! finished, which is where the renderer takes its device, and the render sub-app's schedules are
//! not initialized. A system that a plugin adds in `finish` therefore escapes this check.
//!
//! Left out, all engine or host pieces:
//! - `WinitPlugin`: its event loop must be built on the main thread.
//! - `GilrsPlugin`: it opens the host's gamepads.
//! - `LogPlugin`: it installs a process-wide subscriber; the client disables it too.
//! - `PipelinedRenderingPlugin`: it needs the render thread of a real renderer.
//! - The application icon, App Nap, graphics backend and thread priority hooks of [`super::run`],
//!   which change the host process and add no Update system.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use bevy::ecs::schedule::Schedules;
use bevy::prelude::*;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::window::ExitCondition;
use kuluu_render::actor_pose::MotionProducer;
use kuluu_render::hud::command_menu::CommandMenuProfile;
use kuluu_session::{auth_client::AuthClient, lobby_client::LobbyClient};

use super::{compose_client, ClientSelections, NativeRunArgs, SessionPorts};

/// The client as [`super::run`] composes it for `profile`, without a window or a renderer. The
/// runtime is returned because the launcher keeps a handle to it.
fn composed_client(profile: CommandMenuProfile) -> (App, tokio::runtime::Runtime) {
    let baseline = profile == CommandMenuProfile::Baseline;
    let platform = crate::platform::PlatformPlugin::default();
    let loaded_graphics =
        super::client_configuration::LoadedGraphics::load(&platform.profile, baseline);
    let mut app = App::new();
    #[cfg(feature = "dlss")]
    app.insert_resource(kuluu_render::graphics::dlss::project_id());
    app.add_plugins(
        DefaultPlugins
            .set(bevy::render::RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .build()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
            .add(platform),
    );

    let runtime = tokio::runtime::Runtime::new().expect("test runtime");
    let args = NativeRunArgs {
        server: "127.0.0.1".into(),
        ports: SessionPorts {
            auth_port: 1,
            data_port: 1,
            view_port: 1,
            search_port: 1,
            map_host_override: None,
        },
        auth: Arc::new(AuthClient::new("127.0.0.1", 1)),
        lobby: Arc::new(LobbyClient::new("127.0.0.1", 1, 1)),
        defaults: crate::launcher::Defaults {
            user: None,
            password: None,
            char_name: None,
        },
        direct_mode_autostart: false,
        runtime: runtime.handle().clone(),
        relay_listen: None,
        #[cfg(unix)]
        agent_listen: None,
        dat_root: None,
        unfocused: true,
        mute: true,
    };
    compose_client(
        &mut app,
        args,
        ClientSelections {
            menu_profile: profile,
            reference_graphics: baseline,
            motion_producer: if baseline {
                MotionProducer::Baseline
            } else {
                MotionProducer::Native
            },
            actor_limit: None,
            client_dat_art: false,
            loaded_graphics,
        },
    );
    (app, runtime)
}

fn initialize_every_schedule(app: &mut App) {
    let labels: Vec<_> = app
        .world()
        .resource::<Schedules>()
        .iter()
        .map(|(_, schedule)| schedule.label())
        .collect();
    for label in labels {
        app.world_mut().schedule_scope(label, |world, schedule| {
            if let Err(error) = schedule.initialize(world) {
                panic!("{label:?} does not initialize: {error:?}");
            }
        });
    }
}

#[test]
fn every_client_system_initializes_in_both_profiles() {
    for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
        let (mut app, _runtime) = composed_client(profile);
        initialize_every_schedule(&mut app);
    }
}

/// The baseline prints the reference's fixed "+"; the enhanced profile names the live input.
#[test]
fn only_the_enhanced_profile_names_the_input_in_hints() {
    use kuluu_render::input_hints::LiveInputHintsPlugin;
    for (profile, live) in [
        (CommandMenuProfile::Baseline, false),
        (CommandMenuProfile::Enhanced, true),
    ] {
        let (app, _runtime) = composed_client(profile);
        assert_eq!(app.is_plugin_added::<LiveInputHintsPlugin>(), live);
    }
}

/// The reference's window-change key only toggles the list and Options, so only the enhanced
/// profile lets it step through the bags.
#[test]
fn only_the_enhanced_profile_cycles_item_bags() {
    use kuluu_render::hud::item_bag_tabs::ItemBagTabsPlugin;
    use kuluu_render::hud::item_detail::SortOptions;
    for (profile, cycles) in [
        (CommandMenuProfile::Baseline, false),
        (CommandMenuProfile::Enhanced, true),
    ] {
        let (app, _runtime) = composed_client(profile);
        assert_eq!(app.is_plugin_added::<ItemBagTabsPlugin>(), cycles);
        assert_eq!(
            app.world().resource::<SortOptions>().window_key_cycles_bags,
            cycles
        );
    }
}

#[test]
fn a_conflicting_system_fails_the_initialization() {
    #[derive(Component)]
    struct Contested;
    fn conflicting(_first: Query<&mut Contested>, _second: Query<&mut Contested>) {}

    let (mut app, _runtime) = composed_client(CommandMenuProfile::Baseline);
    app.add_systems(Update, conflicting);
    let panic = catch_unwind(AssertUnwindSafe(|| initialize_every_schedule(&mut app)))
        .expect_err("two exclusive queries of one component are rejected");
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or_default();
    assert!(message.contains("B0001"), "{message}");
}
