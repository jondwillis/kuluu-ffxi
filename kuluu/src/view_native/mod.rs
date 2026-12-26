#![cfg_attr(not(test), deny(clippy::disallowed_methods))]

mod app_icon;
mod app_nap;
pub mod auto_target;
pub mod battle_status_report;
pub mod bridge;
pub mod camera_collision;
mod camera_trace;
#[cfg(feature = "change-trace")]
mod change_trace;
mod chocobo_race_data;
mod chord_nav;
pub mod client_options;
pub mod collision_bvh;
pub mod command_feedback;
pub mod command_surface;
pub mod config_pages;
pub mod config_submenus;
pub mod connection_lost;
pub mod conquest;
pub mod conquest_area_notice;
pub mod currencies;
pub mod cutscene_session;
mod dat_roots;
pub mod debug_heights;
pub mod dev_diagnostics;
mod dev_event_release;
pub mod diagnostics_plugins;
pub mod dig_gate;
pub mod dpad_target;
pub mod engage;
pub mod entity_list_hud;
pub mod equipment_status;
mod event_ground;
pub mod exit_watchdog;
pub mod fishing;
pub mod focus_target;
pub mod frame_capture;
mod gamepad_input;
mod gfx_backend;
mod grounding;
pub mod idle_disconnect;
pub mod input;
pub mod key_drive;
pub mod key_items;
mod launch_focus;
pub mod launcher_backdrop;
pub mod launcher_ui;
mod local_settings;
pub mod locked_camera;
pub mod logout_flow;
mod map_group_request;
pub mod map_marker_request;
pub mod map_ownership_notice;
mod menu_right_click;
pub mod model_viewer;
mod motion_trace;
mod navmesh;
pub mod navmesh_overlay;
mod particle_census;
pub mod party_slots;
pub mod perf_hud;
pub mod player_screenshot;
pub mod qos;
pub mod screenshot;
pub mod screenshot_album;
mod session_bridge;
pub mod slash_commands;
mod spell_permission;
pub mod style_lock;
pub mod sub_area_report;
pub mod target_list_hud;
pub mod target_selection;
pub mod text_input;
pub mod walker;
pub mod widgets;
mod world_plugins;
pub mod zone_streaming_bar;
pub mod zone_transition;

use std::sync::Arc;

use dev_event_release::event_end_policy;
pub use dev_event_release::{DevEventRelease, DevEventReleasePlugin};

use anyhow::Result;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use kuluu_render::{
    add_hud_spawners,
    atmosphere::LastAtmosphereZone,
    audio::BgmSlots,
    configure_gizmo_render_layer,
    dat_mzb::{LastAutoLoadedZone, MzbCollisionGeometry, ZoneAreaMap, ZoneChunkLightMap},
    hud::zone_flash::ZoneNameResolver,
    scene::TrackedEntities,
    setup_world, setup_zone_line_assets, spawn_camera, system_cursor_icon, CursorStyle, EventLog,
    HudPlugin, InGameEntity, MousePlugin, SceneState, ViewerPlugins, ZoneLineDescriptor,
    ZoneLineResolver,
};
use kuluu_session::auth_client::AuthClient;
use kuluu_session::lobby_client::LobbyClient;
use kuluu_session::reactor::ReactorConfig;
use kuluu_session::{spawn_session_with_reactor_and_action_receipts, SessionHandle};
use tokio::runtime::Handle as RtHandle;

use crate::launcher::Defaults;

use self::bridge::NativeSource;
use self::input::{AutoRun, CommandTx, HeadingTurnAccum, LocalPlayerPrediction};
use self::launcher_ui::{LoginErrorMsg, PendingConnect};

fn drive_feathers_cursor(
    style: Res<CursorStyle>,
    mut default_cursor: ResMut<bevy::picking::cursor::DefaultCursor>,
) {
    let want = bevy::picking::cursor::EntityCursor::System(system_cursor_icon(*style));
    if default_cursor.0 != want {
        default_cursor.0 = want;
    }
}

fn apply_fps_cap_system(
    settings: Res<kuluu_render::graphics_settings::GraphicsSettings>,
    mut framepace: ResMut<bevy_framepace::FramepaceSettings>,
) {
    use bevy_framepace::Limiter;
    framepace.limiter = match settings.fps_cap {
        0 => Limiter::Auto,
        n => Limiter::from_framerate(f64::from(n)),
    };
}

fn gpu_timing_render_plugin() -> bevy::render::RenderPlugin {
    use bevy::render::settings::{RenderCreation, WgpuFeatures, WgpuSettings};
    let mut settings = WgpuSettings {
        backends: Some(gfx_backend::configured_backends()),
        ..default()
    };
    settings.features |=
        WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    // Pass-level GPU spans (main_opaque_pass_3d etc.) require INSIDE_PASSES;
    // bevy_render's recorder silently skips them otherwise. Apple GPUs may not
    // expose this (no at-draw-boundary counter sampling) — requesting it on an
    // adapter that lacks it aborts device creation, so keep it opt-in.
    if std::env::var_os("FFXI_GPU_TIMING_PASSES").is_some() {
        settings.features |= WgpuFeatures::TIMESTAMP_QUERY_INSIDE_PASSES;
    }
    bevy::render::RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(settings)),
        ..default()
    }
}

#[derive(States, Default, Debug, Clone, Eq, PartialEq, Hash)]
pub enum AppPhase {
    #[default]
    Launcher,

    Connecting,

    InGame,
}

#[derive(Resource, Clone)]
pub struct SessionPorts {
    pub auth_port: u16,
    pub data_port: u16,
    pub view_port: u16,
    pub search_port: u16,
    pub map_host_override: Option<String>,
}

impl SessionPorts {
    /// The ports of a launcher server profile. A session must use the
    /// selected profile's ports, not the command line's, or it reaches the
    /// right host on the wrong ports. `map_host_override` stays a
    /// command-line setting.
    pub(crate) fn for_profile(
        profile: &crate::launcher_store::ServerProfile,
        map_host_override: Option<String>,
    ) -> Self {
        Self {
            auth_port: profile.auth_port,
            data_port: profile.data_port,
            view_port: profile.view_port,
            search_port: profile.search_port(),
            map_host_override,
        }
    }
}

#[derive(Resource, Default, Clone)]
pub(crate) struct RelayListen(
    #[allow(dead_code, reason = "read only when feature = \"relay\"")]
    pub  Option<std::net::SocketAddr>,
);

#[cfg(unix)]
#[derive(Resource, Default, Clone)]
pub(crate) struct AgentListen(pub Option<String>);

use dat_roots::insert_dat_roots;
pub(crate) use kuluu_render::dat_root::SharedDatRoot as DatRootRes;

#[cfg(unix)]
#[derive(Resource, Clone)]
pub(crate) struct AgentPaused(pub std::sync::Arc<std::sync::atomic::AtomicBool>);

/// Window-lifetime agent socket: the listener is spawned on the first connect
/// and each subsequent connect swaps in the new session's channels through
/// this sender (`None` while sitting at the launcher).
#[cfg(unix)]
#[derive(Resource)]
pub(crate) struct AgentSessionSwap(
    pub tokio::sync::watch::Sender<Option<kuluu_session::agent_socket::SessionChannels>>,
);

/// Focus-less GUI driving (kuluu-0pof): shared with the agent socket decoder so
/// remote `debug_drive`/`debug_heights` commands reach the Bevy input path.
#[derive(Resource, Clone)]
pub(crate) struct DebugControlHandle(pub kuluu_session::debug_control::SharedDebugControl);

pub struct NativeRunArgs {
    pub server: String,
    pub ports: SessionPorts,
    pub auth: Arc<AuthClient>,
    pub lobby: Arc<LobbyClient>,
    pub defaults: Defaults,
    pub direct_mode_autostart: bool,
    pub runtime: RtHandle,
    pub relay_listen: Option<std::net::SocketAddr>,

    #[cfg(unix)]
    pub agent_listen: Option<String>,

    pub dat_root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,

    /// Open without taking focus (`play --unfocused`).
    pub unfocused: bool,

    /// Start muted (`play --mute`).
    pub mute: bool,
}

/// Appends the trial harness's `KULUU_TRIAL_TITLE_TAG`, the hands-off cue of
/// `scripts/run-client.py --focus`, to a window title.
fn window_title(base: String) -> String {
    tagged_title(base, std::env::var("KULUU_TRIAL_TITLE_TAG").ok().as_deref())
}

fn tagged_title(base: String, tag: Option<&str>) -> String {
    match tag.map(str::trim).filter(|tag| !tag.is_empty()) {
        Some(tag) => format!("{base} [{tag}]"),
        None => base,
    }
}

/// The reference marks the selected actor with its arrow only: no ground ring
/// and no white material pulse (docs/target-status-paired-observations-20261120.json).
/// The baseline keeps the full retail map and compass. The minimap widget and top-down map are enhancements.
fn viewer_presentation_for(
    viewer: bevy::app::PluginGroupBuilder,
    profile: kuluu_render::hud::command_menu::CommandMenuProfile,
) -> bevy::app::PluginGroupBuilder {
    use kuluu_render::hud::command_menu::CommandMenuProfile;
    match profile {
        CommandMenuProfile::Baseline => viewer
            .disable::<kuluu_render::minimap::MinimapPlugin>()
            .disable::<kuluu_render::minimap_bake::TopdownBackendPlugin>()
            .disable::<kuluu_render::target_ring::TargetRingPlugin>()
            .disable::<kuluu_render::target_strobe::TargetHighlightPlugin>(),
        CommandMenuProfile::Enhanced => viewer,
    }
}

/// Chooses the actor motion producer. The baseline profile composes frames through the prepared
/// queue; the enhanced profile keeps the native chooser. `KULUU_MOTION_PRODUCER` overrides either.
fn select_motion_producer(
    over: Option<&str>,
    profile: kuluu_render::hud::command_menu::CommandMenuProfile,
) -> Result<kuluu_render::actor_pose::MotionProducer, String> {
    use kuluu_render::actor_pose::MotionProducer;
    use kuluu_render::hud::command_menu::CommandMenuProfile;
    match over {
        Some(value) => value.parse(),
        None => Ok(match profile {
            CommandMenuProfile::Baseline => MotionProducer::Baseline,
            CommandMenuProfile::Enhanced => MotionProducer::Native,
        }),
    }
}

/// Builds and runs the native app.
///
/// The DLSS project-id resource is inserted before DefaultPlugins: Bevy's
/// DefaultPlugins add DlssInitPlugin themselves under `dlss` (ahead of
/// RenderPlugin, whose build consumes its raw-Vulkan callbacks), but it
/// panics without the project id resource. Runtime support is reported via
/// DlssSuperResolutionSupported, which kuluu-render's availability probe
/// folds into the graphics menu.
///
/// System order: `recover_self_ground_system` runs right after
/// `dispatch_movement_system` so it sees this tick's held height before the
/// render smoother follows prediction, breaking a persistent wire-z wedge.
/// `auto_attack_retarget_system` queues behind the input chain: on the frame
/// auto_clear drops a dead target, `dispatch_target_change_system` has
/// already queued the deselect command, and the auto-retarget must land
/// after it or the deselect undoes the switch. `auto_target_attacker_system`
/// runs after auto-clear and before the entity sync and target panel, so an
/// inbound action targeting self selects its actor on the same frame. The
/// cutscene camera route runs after `resolve_camera` so its transform and focal writes win any
/// same-frame collision push while the cutscene owns the operator camera.
pub fn run(args: NativeRunArgs) -> Result<()> {
    use kuluu_render::hud::command_menu::{CommandMenuModelPlugin, CommandMenuProfile};
    // Preserve native settings access by default. Baseline omits host menu extensions.
    let menu_profile = std::env::var("KULUU_MENU_PROFILE")
        .unwrap_or_else(|_| "enhanced".into())
        .parse::<CommandMenuProfile>()
        .map_err(anyhow::Error::msg)?;
    // The Enhanced composition carries every graphics enhancement plugin.
    // Reference omits them, so each enhancement lever acts at its reference value.
    let reference_graphics = match std::env::var("KULUU_GRAPHICS_PLUGINS").as_deref() {
        Err(_) | Ok("enhanced") => false,
        Ok("reference") => true,
        Ok(other) => {
            anyhow::bail!("KULUU_GRAPHICS_PLUGINS must be enhanced or reference, not {other:?}")
        }
    };
    let motion_producer = select_motion_producer(
        std::env::var("KULUU_MOTION_PRODUCER").ok().as_deref(),
        menu_profile,
    )
    .map_err(anyhow::Error::msg)?;
    // Comparison selection: KULUU_HUD_ART=client-dat draws supported chrome from client art.
    let client_dat_art = match std::env::var("KULUU_HUD_ART").as_deref() {
        Err(_) | Ok("owned") => false,
        Ok("client-dat") => true,
        Ok(other) => anyhow::bail!("KULUU_HUD_ART must be owned or client-dat, not {other:?}"),
    };
    let NativeRunArgs {
        server,
        ports,
        auth,
        lobby,
        defaults,
        direct_mode_autostart,
        runtime,
        relay_listen,
        unfocused,
        mute,
        #[cfg(unix)]
        agent_listen,
        dat_root,
    } = args;

    let mut app = App::new();
    let platform = crate::platform::PlatformPlugin::default();
    let profile = platform.profile.clone();

    // Load persisted graphics settings up here (rather than after DefaultPlugins)
    // so the initial window mode can honour `GraphicsSettings::fullscreen`. The
    // load is disk-only and doesn't touch app state; we hand the loaded value
    // straight to insert_resource further down. FFXI_FULLSCREEN env var still
    // wins — Direct-presentation diagnostics and remote-launch scripts rely on
    // it, and it shouldn't be overridden by whatever the last session saved.
    let (mut loaded_graphics, graphics_store_obj) = crate::graphics_store::load_or_default();
    crate::platform::defaults::apply_form_factor_defaults(
        &profile,
        graphics_store_obj.path().exists(),
        &mut loaded_graphics,
    );
    let preserved_chat_layout = (menu_profile == CommandMenuProfile::Baseline)
        .then(|| crate::graphics_store::hide_enhanced_chat_layout(&mut loaded_graphics.chat_layout))
        .flatten();

    // FFXI_FULLSCREEN forces exclusive fullscreen so macOS presents Direct instead of Composited
    // (native ⌃⌘F stays Composited); the Metal HUD's Composited/Direct flag then isolates whether
    // the periodic frame spikes are WindowServer compositor pacing.
    let force_exclusive = std::env::var_os("FFXI_FULLSCREEN").is_some();
    app.insert_resource(kuluu_render::graphics_settings::FullscreenOverride(
        force_exclusive,
    ));
    let want_fullscreen = force_exclusive || loaded_graphics.fullscreen;
    let window_mode = if !want_fullscreen {
        bevy::window::WindowMode::Windowed
    } else if loaded_graphics.windowed_fullscreen && !force_exclusive {
        // Saved preference is borderless windowed-fullscreen. The env-var
        // override always means exclusive, so it wins over this.
        bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Primary)
    } else {
        bevy::window::WindowMode::Fullscreen(
            bevy::window::MonitorSelection::Primary,
            bevy::window::VideoModeSelection::Current,
        )
    };
    // FFXI_WINDOW_SIZE=WxH overrides the initial window size — lets scripted
    // verification exercise responsive layouts without OS-level window control.
    let resolution = std::env::var("FFXI_WINDOW_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        })
        .unwrap_or_else(|| crate::platform::defaults::default_window_size(&profile));
    // Before DefaultPlugins so these pools win get_or_init and TaskPoolPlugin's
    // create_default_pools no-ops (kuluu-3q8t).
    qos::init_task_pools_with_qos();
    #[cfg(feature = "dlss")]
    app.insert_resource(kuluu_render::graphics::dlss::project_id());
    if unfocused {
        launch_focus::suppress_launch_activation();
    }
    let mut plugins = DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: window_title(format!("kuluu — {server}")),
            name: Some(app_icon::APP_ID.into()),
            resolution: resolution.into(),
            mode: window_mode,
            // Lets gamescope surface the Steam Deck's on-screen keyboard when a
            // text field gains focus (off by default, so it never appeared).
            ime_enabled: true,
            // winit `with_active`: an agent-launched session opens behind
            // whatever the user is doing instead of yanking them out of a
            // full-screen app.
            focused: !unfocused,
            // KULUU_WINDOW_HIDDEN=1 — verification runs: created hidden so nothing flashes on a
            // monitor or takes focus before park_hidden_window_offscreen moves it offscreen.
            visible: !window_hidden_requested(),
            ..default()
        }),
        ..default()
    });
    if std::env::var_os("FFXI_GPU_TIMING").is_some() {
        plugins = plugins.set(gpu_timing_render_plugin());
    } else {
        plugins = plugins.set(bevy::render::RenderPlugin {
            render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(
                bevy::render::settings::WgpuSettings {
                    backends: Some(gfx_backend::configured_backends()),
                    ..default()
                },
            )),
            ..default()
        });
    }
    // The platform profile joins this group so it is present before the
    // launcher and view plugins build.
    let mut plugin_group = plugins.build().disable::<LogPlugin>().add(platform);
    // Pipelined rendering (Bevy's macOS default) overlaps the render sub-app with the next
    // frame's main-world update. The render sub-app's rprep+rgraph is ~21ms here (rgraph alone
    // ~16ms of CPU command-encode/submit that is resolution- and vsync-independent — not
    // fill-bound); serially that caps the frame near 38fps. Measured 2026-07 in Bastok Mines:
    // enabling pipelining restores a stable 60fps (native res, vsync on), vs ~38fps serial.
    // Rendering is correct across zone-in/steady-state/exit. Kept default-on;
    // FFXI_NO_PIPELINED_RENDER disables it to bisect any main-thread-path issue that surfaces.
    if std::env::var_os("FFXI_NO_PIPELINED_RENDER").is_some() {
        plugin_group =
            plugin_group.disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>();
    }
    app.add_plugins(plugin_group);
    qos::configure_schedule_executors(&mut app);
    app_icon::install(&mut app);
    app_nap::install(&mut app);
    gfx_backend::install(&mut app);
    app.add_plugins(world_plugins::WorldPlugins);
    app.add_systems(
        Update,
        walker::debug::sync_field_debug_enabled.run_if(in_state(AppPhase::InGame)),
    );

    // Persisted audio settings: /debug Sound off (or /sound off) writes to
    // audio.json alongside graphics.json; restarts read it back here. CLI
    // `--mute` still wins — if the flag was passed, force both muted
    // regardless of what was on disk (a user asking for silence on launch
    // shouldn't get music because their last session left it on).
    let (loaded_audio_raw, audio_store_obj) = crate::audio_store::load_or_default();
    let loaded_audio = if mute {
        kuluu_render::audio::AudioMuteState {
            bgm: true,
            sfx: true,
            // Keep whatever master volume was persisted; --mute only forces the
            // category mutes, it isn't a volume reset.
            ..loaded_audio_raw
        }
    } else {
        loaded_audio_raw
    };
    app.insert_resource(loaded_audio);
    app.insert_resource(crate::audio_store::AudioStateRes {
        store: audio_store_obj,
    });

    // Bevy 0.19's GPU-driven mesh preprocessing is a large regression on Apple integrated GPUs
    // (measured 2026-07: 12.8fps GPU path vs 34.3fps CPU path in the same scene; the GPU-path
    // cost is resolution-independent — prp 53ms / rgraph 43ms stall on swapchain acquire and
    // submit). Default to the CPU mesh-batching path (Bevy 0.18-style) on macOS;
    // FFXI_GPU_PREPROCESS=1 opts back in. Two prongs are required to force the CPU path:
    // (1) insert before dependent plugins' finish() bake their CPU-vs-GPU choice
    //     (the mesh renderer reads it in finish), and
    // (2) re-assert in RenderStartup because bevy_render's BatchingPlugin re-creates the
    //     resource there via init_gpu_resource.
    if cfg!(target_os = "macos") && std::env::var_os("FFXI_GPU_PREPROCESS").is_none() {
        use bevy::render::batching::gpu_preprocessing::{
            GpuPreprocessingMode, GpuPreprocessingSupport,
        };
        if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render_app.insert_resource(GpuPreprocessingSupport {
                max_supported_mode: GpuPreprocessingMode::None,
            });
            render_app.add_systems(
                bevy::render::RenderStartup,
                (|mut support: bevy::prelude::ResMut<GpuPreprocessingSupport>| {
                    support.max_supported_mode = GpuPreprocessingMode::None;
                })
                .after(bevy::render::init_gpu_resource::<GpuPreprocessingSupport>),
            );
        }
    }

    if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render_app.add_systems(bevy::render::Render, qos::promote_render_thread);
    }

    app.add_systems(Startup, configure_gizmo_render_layer);
    // KULUU_WINDOW_HIDDEN=1 — verification runs: park the window past every monitor and show it
    // through winit (SW_SHOWNOACTIVATE; no focus, never on a display). A WS_VISIBLE-less HWND
    // gets no presented frames on this render stack, so cap-window.ps1's PrintWindow readback
    // comes back all black; shown offscreen the swapchain is live and the capture works.
    app.add_systems(Startup, park_hidden_window_offscreen);

    // FFXI_NO_FRAMEPACE bisects pacing-induced stutter: if a periodic hitch vanishes without the
    // limiter, the cause is framepace's sleep interacting with vsync, not render work.
    if std::env::var_os("FFXI_NO_FRAMEPACE").is_none() {
        app.add_plugins(bevy_framepace::FramepacePlugin);
        // Lives client-side (not the viewer-core apply_* set) because
        // bevy_framepace is a client dependency. /fps stays a session override
        // on top; this re-asserts the persisted cap on any settings change.
        app.add_systems(
            Update,
            apply_fps_cap_system.run_if(
                bevy::ecs::schedule::common_conditions::resource_changed::<
                    kuluu_render::graphics_settings::GraphicsSettings,
                >,
            ),
        );
    }

    app.add_plugins(bevy::feathers::FeathersPlugins)
        .insert_resource(bevy::feathers::theme::UiTheme(
            bevy::feathers::dark_theme::create_dark_theme(),
        ))
        .add_plugins(widgets::WidgetsPlugin)
        // The game pointer sprite replaces the OS icon, which then stays the plain arrow.
        .add_systems(
            Update,
            drive_feathers_cursor.run_if(not(resource_exists::<
                kuluu_render::game_pointer::GamePointerSpriteActive,
            >)),
        );

    if std::env::var_os("FFXI_WIDGET_DEMO").is_some() {
        app.add_systems(Startup, widgets::spawn_widget_demo);
    }

    app.init_state::<AppPhase>();

    app.insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<AutoRun>()
        .init_resource::<HeadingTurnAccum>()
        .init_resource::<LocalPlayerPrediction>()
        .init_resource::<input::DispatchLocals>()
        .init_resource::<text_input::CaptureMode>()
        .insert_resource(ports)
        .insert_resource(RelayListen(relay_listen));
    let zone_names = ZoneNameResolver::from_dat(dat_root.as_deref(), ffxi_zone::zone_name);
    insert_dat_roots(app.world_mut(), dat_root);
    if let Some(store) = crate::overlay_store::default_store() {
        app.insert_resource(crate::overlay_store::OverlayStoreRes { store });
    }
    #[cfg(unix)]
    app.insert_resource(AgentListen(agent_listen));

    if direct_mode_autostart {
        app.insert_resource(launcher_ui::DirectModeAutostart);
    }

    if defaults.user.is_some() {
        app.insert_resource(launcher_ui::CliOverridesPresent);
    }

    launcher_ui::register(&mut app, &server, auth, lobby, defaults, runtime);
    launcher_ui::add_lobby_screens(&mut app, menu_profile == CommandMenuProfile::Baseline);

    app.add_plugins((
        session_bridge::SessionBridgePlugin,
        chocobo_race_data::ChocoboRaceDataPlugin,
        cutscene_session::CutsceneSessionPlugin,
        text_input::frozen::FrozenMenusPlugin,
    ));

    // World-click targeting must not run during the launcher / character-select
    // phases: a UI-button click there resolves to an empty world hit and would
    // open the Commands list, which then leaks into the game on zone-in.
    app.insert_resource(kuluu_render::WorldPickingEnabled(false));
    app.add_systems(
        OnEnter(AppPhase::InGame),
        |mut e: ResMut<kuluu_render::WorldPickingEnabled>| e.0 = true,
    );
    app.add_systems(
        OnExit(AppPhase::InGame),
        |mut e: ResMut<kuluu_render::WorldPickingEnabled>| e.0 = false,
    );

    app.add_systems(
        OnEnter(AppPhase::InGame),
        (setup_world, spawn_camera, setup_zone_line_assets),
    );
    add_hud_spawners(&mut app, OnEnter(AppPhase::InGame));
    app.add_systems(
        Update,
        discard_distortion_on_zone_change.run_if(in_state(AppPhase::InGame)),
    );

    app.add_systems(
        OnExit(AppPhase::InGame),
        (
            despawn_ingame_entities,
            kuluu_render::hud::chat_panel::reset_chat_session,
            drain_entity_prediction,
            drain_motion_probe,
            drain_entity_table,
            input::reset_local_movement,
            kuluu_render::camera::reset_camera_follow,
            drain_mzb_load_state,
            drain_mmb_load_state,
            drain_particle_simulator,
            drain_zone_sfx,
            drain_weather_particles,
            kuluu_render::hud::item_detail::drain_inventory_arrivals,
        ),
    );

    let (loaded_bindings, persisted) = crate::keybinds_store::load_or_default();
    let store = match crate::keybinds_store::KeybindsStore::default_path() {
        Ok(p) => crate::keybinds_store::KeybindsStore::new(p),

        Err(_) => crate::keybinds_store::KeybindsStore::new(
            std::env::temp_dir().join("ffxi-keybinds.json"),
        ),
    };
    app.insert_resource(loaded_bindings);
    app.insert_resource(crate::keybinds_store::KeybindsStateRes { store, persisted });

    // (graphics settings were loaded above so the initial window mode could honour `fullscreen`.)
    app.insert_resource(loaded_graphics);
    app.insert_resource(crate::graphics_store::GraphicsStateRes {
        store: graphics_store_obj,
        preserved_chat_layout,
    });
    app.add_plugins((
        crate::marker_store::MarkerStorePlugin,
        crate::item_order_store::ItemOrderStorePlugin,
        crate::emote_order_store::EmoteOrderStorePlugin,
    ));
    app.add_plugins((
        crate::keybinds_store::KeyAssignmentBindingsPlugin,
        crate::option_store::OptionStorePlugin,
        crate::ability_order_store::AbilityOrderStorePlugin,
        crate::spell_order_store::SpellOrderStorePlugin,
        crate::style_lock_store::StyleLockStorePlugin,
        crate::view_zoom_store::ViewZoomStorePlugin,
    ));
    app.add_plugins((
        crate::macro_store::MacroStorePlugin,
        crate::equip_set_store::EquipmentSetStorePlugin,
        kuluu_render::hud::macro_bar::MacroBarPlugin,
        kuluu_render::hud::macro_editor::MacroEditorPlugin::new(OnEnter(AppPhase::InGame)),
    ));
    app.configure_sets(
        Update,
        kuluu_render::hud::macro_editor::MacroEditorSyncSet.after(text_input::text_input_system),
    );

    // The dispatcher's plugin command groups; party input is selectable
    // (kuluu-next-5te.2) and present in every native profile.
    app.init_resource::<slash_commands::SlashCommandRegistry>()
        .add_plugins(slash_commands::PartyInteractionPlugin)
        .add_plugins(slash_commands::SocialStatusPlugin)
        .add_plugins(slash_commands::StorageCommandsPlugin)
        .add_plugins((
            slash_commands::EmoteCommandsPlugin,
            slash_commands::ConflictCommandsPlugin,
            slash_commands::DeliveryBoxCommandsPlugin,
            slash_commands::MogHouseCommandsPlugin,
            slash_commands::ChatCommandsPlugin,
            slash_commands::MovementCommandsPlugin,
            slash_commands::CombatCommandsPlugin,
            slash_commands::StatusMenuCommandsPlugin,
            slash_commands::ActionShorthandPlugin,
            slash_commands::ItemActionDispatchPlugin,
            player_screenshot::PlayerScreenshotPlugin,
            map_group_request::MapGroupRequestPlugin,
        ));
    // Feedback is presented in the frame its command ran, before the chat
    // panel reads the log.
    app.add_plugins(command_feedback::CommandFeedbackPlugin)
        .configure_sets(
            Update,
            command_feedback::CommandFeedbackSet
                .after(text_input::text_input_system)
                .before(kuluu_render::hud::chat_panel::update_chat_panel),
        );
    // The dispatcher writes these whether or not their plugins are selected.
    app.add_message::<command_feedback::CommandFeedbackEmitted>()
        .add_message::<client_options::OptionCommandIssued>()
        .add_message::<slash_commands::StorageCommandIssued>();
    app.add_plugins((
        client_options::OptionCommandsPlugin,
        text_input::MenuKeyRepeatPlugin,
    ))
    .configure_sets(
        Update,
        client_options::OptionCommandSet.after(text_input::text_input_system),
    );
    app.add_plugins((
        key_items::KeyItemsUiPlugin,
        currencies::CurrenciesUiPlugin,
        config_pages::ConfigPagesPlugin,
        config_submenus::ConfigSubmenusPlugin,
        equipment_status::EquipmentStatusPlugin,
        text_input::DialogUiPlugin,
        (
            text_input::ChatInputPlugin,
            text_input::ItemNameCachePlugin,
            text_input::PhrasePickerPlugin,
            text_input::SoftwareKeyboardPlugin,
        ),
        text_input::DeathUiPlugin,
        text_input::DeliveryUiPlugin,
        text_input::MacroPlugins,
        text_input::TextTokenPlugin,
        text_input::ShopUiPlugin,
        text_input::AuctionUiPlugin,
        text_input::TradeUiPlugin,
        fishing::FishingInputPlugin,
    ));
    app.add_plugins((
        map_marker_request::MapMarkerRequestPlugin,
        text_input::CheckBazaarInputPlugin,
        focus_target::FocusTargetPlugin,
        target_selection::TargetSelectionPlugin,
        text_input::StatusSelectionPlugin,
        text_input::StatusMenuPlugin,
        text_input::KeyItemsMenuPlugin,
        text_input::EquipmentSetPlugin,
        text_input::GmTellUiPlugin,
    ));
    app.add_plugins(
        text_input::provider_menu::NativeCommandMenuPlugins
            .build()
            .set(CommandMenuModelPlugin {
                profile: menu_profile,
            }),
    );
    text_input::add_event_dialog_presentation(&mut app, menu_profile);
    if menu_profile == CommandMenuProfile::Baseline {
        let art = kuluu_render::hud::HudArtPlugins.build();
        let art = if client_dat_art {
            art.disable::<kuluu_render::hud::OwnedVectorArtPlugin>()
                .add(kuluu_render::hud::ClientDatArtPlugin)
        } else {
            art
        };
        app.add_plugins((
            art,
            kuluu_render::nameplate_billboard::NameplateLetteringPlugins,
            kuluu_render::cutscene::BaselineEventHudPlugin,
        ));
    } else {
        app.add_plugins((
            kuluu_render::hud::zone_flash::ZoneFlashPlugin::new(OnEnter(AppPhase::InGame)),
            DevEventReleasePlugin,
        ));
    }
    app.configure_sets(
        Update,
        kuluu_render::hud::command_menu::CommandMenuContextSet.before(input::handle_input_system),
    );
    app.configure_sets(
        Update,
        kuluu_render::hud::command_menu::CommandMenuMemorySet
            .after(input::handle_input_system)
            .before(text_input::text_input_system),
    );
    let viewer = if reference_graphics {
        ViewerPlugins::<NativeSource>::reference()
    } else {
        ViewerPlugins::<NativeSource>::default()
    };
    // Port addition: opt in with KULUU_POSITION_SUB_AREA=1. Neither profile selects it.
    let viewer = if std::env::var("KULUU_POSITION_SUB_AREA").as_deref() == Ok("1") {
        viewer.with_position_derived_sub_area_fallback()
    } else {
        viewer
    }
    .with_motion_producer(motion_producer)
    .build();
    app.add_plugins(viewer_presentation_for(viewer, menu_profile));
    app.add_plugins((
        kuluu_render::npc_presentation_adapter::RemoteNpcMotionPlugins,
        kuluu_render::source_receipts::SourceReceiptPlugin::<NativeSource>::default(),
        kuluu_render::hud::casting_time::CastingTimePlugins,
        HudPlugin,
        MousePlugin,
        menu_right_click::MenuRightClickCancelPlugin,
        chord_nav::ChordNavPlugin,
        launcher_backdrop::LauncherBackdropPlugin,
        kuluu_render::hud::downloading_indicator::DownloadingIndicatorPlugin,
        zone_transition::ZoneTransitionOverlayPlugin,
        zone_streaming_bar::ZoneStreamingBarPlugin,
        camera_collision::CameraTerrainFramePlugin,
    ))
    .insert_resource(zone_names)
    .insert_resource(ZoneLineResolver::new(|zone_id| {
        ffxi_zone::zone_lines_for(zone_id)
            .iter()
            .map(|z| ZoneLineDescriptor {
                line_id: z.line_id,
                from_pos: z.from_pos,
                to_zone: z.to_zone,
                scale_x: z.scale_x,
                scale_z: z.scale_z,
                rotation: z.rotation,
            })
            .collect()
    }));

    // When GPU timing is enabled we're in a perf-capture session: show the perf HUD by
    // default instead of requiring a manual toggle through the debug menu ("Perf" entry).
    if std::env::var_os("FFXI_GPU_TIMING").is_some() {
        app.insert_resource(kuluu_render::hud::HudPanels {
            perf: true,
            ..Default::default()
        });
    }

    app.init_resource::<input::WorldInputClaim>();
    app.init_resource::<text_input::WorldKeyClaims>();
    app.init_resource::<auto_target::AutoAttack>();

    app.insert_resource(crate::padbinds_store::load_or_default());
    // Pad intent contracts stay registered so keyboard and menu consumers
    // work when GamepadInputPlugin is omitted.
    app.init_resource::<gamepad_input::PadStickIntent>()
        .init_resource::<gamepad_input::PadPressed>()
        .add_message::<gamepad_input::PadKeyEvent>();
    app.add_plugins(gamepad_input::GamepadInputPlugin);

    app.configure_sets(
        Update,
        kuluu_render::hud::equipment_screen::EquipmentInputSet.after(text_input::text_input_system),
    );
    app.configure_sets(
        Update,
        kuluu_render::hud::equipment_screen::EquipmentOrderSet
            .before(text_input::text_input_system),
    );
    app.configure_sets(
        Update,
        kuluu_render::hud::equipment_screen::EquipmentResetSet
            .before(text_input::text_input_system),
    );
    app.add_systems(
        Update,
        (
            text_input::publish_camera_heading_system,
            text_input::event_map_sync_system,
            text_input::map_zoom_hold_system,
            text_input::map_pan_hold_system,
            input::handle_input_system,
            text_input::text_input_system
                .in_set(text_input::provider_menu::NativeProviderMenuSet::Dispatch),
            text_input::mouse_nav_dispatch_system
                .in_set(text_input::provider_menu::NativeProviderMenuSet::Dispatch)
                .after(kuluu_render::hud::menu::refresh_dynamic_menu_rows)
                .before(kuluu_render::hud::equipment_screen::EquipmentListSet),
            input::dispatch_target_change_system,
            input::engage_locks_target_system,
            input::sync_target_lock_system,
            input::publish_self_facing_system,
            sub_area_report::report_sub_area_system,
            battle_status_report::report_battle_status_system
                .after(kuluu_render::self_battle_status::SelfBattleStatusSet),
        )
            .chain()
            .after(kuluu_render::chase_camera_system)
            .run_if(in_state(AppPhase::InGame)),
    );

    app.add_plugins((
        kuluu_render::first_person_aim::FirstPersonAimPlugin,
        kuluu_render::lock_target_anchor::LockTargetAnchorPlugin,
    ));
    app.add_systems(
        Update,
        input::camera_polish_system
            .after(kuluu_render::lock_target_anchor::LockTargetAnchorSet)
            .after(kuluu_render::npc_presentation_motion::NpcPresentationMotionSet::Apply)
            .before(kuluu_render::first_person_aim::FirstPersonAimSet)
            .before(kuluu_render::chase_camera_system)
            .before(kuluu_render::firstperson_camera_system)
            .run_if(in_state(AppPhase::InGame))
            .run_if(kuluu_render::cutscene::player_camera_allowed),
    );
    app.add_systems(
        FixedUpdate,
        (
            input::note_server_reposition_system,
            input::note_event_walk_system,
            input::dispatch_movement_system,
            input::recover_self_ground_system,
            input::apply_self_prediction_system,
            input::stair_capture_system,
        )
            .chain()
            .run_if(in_state(AppPhase::InGame)),
    );
    app.add_systems(
        Update,
        (
            input::reset_interaction_flags_on_zone_change,
            input::follow_break_autorun_system,
            input::automove_latch_system,
        )
            .run_if(in_state(AppPhase::InGame)),
    );
    app.add_systems(
        Update,
        input::seed_self_render_pos_system
            .after(kuluu_render::scene::ensure_self_render_pos_system)
            .before(camera_collision::resolve_camera)
            .run_if(in_state(AppPhase::InGame)),
    );

    app.add_systems(
        Update,
        (
            auto_target::auto_attack_retarget_system
                .after(cutscene_session::report_cutscene_motion_done_system)
                .run_if(in_state(AppPhase::InGame)),
            auto_target::auto_target_attacker_system
                .after(kuluu_render::scene::auto_clear_target_system)
                .before(kuluu_render::scene::sync_entities_system)
                .before(kuluu_render::hud::target_panel::TargetPanelSet)
                .run_if(in_state(AppPhase::InGame)),
        ),
    );

    app.add_systems(Update, crate::graphics_store::persist_graphics_on_change);
    app.add_systems(Update, crate::audio_store::persist_audio_on_change);

    app.add_systems(
        PostUpdate,
        collision_bvh::build_collision_bvh_system
            .after(bevy::transform::TransformSystems::Propagate)
            .run_if(in_state(AppPhase::InGame)),
    );

    app.add_systems(
        Update,
        camera_collision::resolve_camera
            .after(collision_bvh::ZoneCollisionBvhSystems::Rebuild)
            .after(kuluu_render::camera::camera_transition_system)
            // The chase follows the event's placement of the player, not the server pose.
            .after(kuluu_render::cutscene_self_placement::hold_cutscene_self_placement)
            .before(kuluu_render::nameplate_billboard::update_nameplate_billboards_system)
            .before(kuluu_render::near_camera_fade::NearCameraFadeSet)
            // Scene map framing and the Mog views replace the free camera's pose.
            .before(kuluu_render::scene_map_camera::frame_scene_map_camera)
            .before(kuluu_render::mog_layout_view::MogLayoutCameraSet)
            .run_if(in_state(AppPhase::InGame)),
    );

    // The route runs first: a locked route writes the camera and resolve_camera stays off it, and
    // an unlocked route only seeds resolve_camera's free step through CutsceneCameraOverride.
    // The route's focal is written after the zoom's, so it is the fov that draws.
    app.add_systems(
        Update,
        kuluu_render::cutscene_camera::advance_cutscene_camera_task
            .before(camera_collision::resolve_camera)
            .after(kuluu_render::camera::camera_transition_system)
            .after(kuluu_render::camera::apply_view_fov_system)
            .after(kuluu_render::cutscene_self_placement::hold_cutscene_self_placement)
            .before(kuluu_render::near_camera_fade::NearCameraFadeSet)
            .run_if(in_state(AppPhase::InGame)),
    );

    // The Layout and Gardening views write their pose after the chase,
    // collision and cutscene writers.
    app.add_plugins((
        kuluu_render::mog_layout_view::MogLayoutViewPlugin,
        kuluu_render::mog_gardening_view::MogGardeningViewPlugin,
    ))
    .configure_sets(
        Update,
        kuluu_render::mog_layout_view::MogLayoutCameraSet
            .after(kuluu_render::cutscene_camera::advance_cutscene_camera_task)
            .before(kuluu_render::nameplate_billboard::update_nameplate_billboards_system),
    );

    app.add_systems(
        Update,
        camera_collision::draw_camera_collision_debug
            .after(camera_collision::resolve_camera)
            .run_if(in_state(AppPhase::InGame)),
    );

    // Request contracts stay registered so input, slash, and key-drive writers
    // work when CaptureFacilitiesPlugin is omitted.
    app.add_message::<debug_heights::DebugHeightsRequest>()
        .add_message::<screenshot::ScreenshotRequest>();
    app.add_plugins(diagnostics_plugins::ClientDiagnosticsPlugins);

    app.init_resource::<kuluu_render::hud_hide::HudHidden>()
        .init_resource::<kuluu_render::hud_hide::HudHideStash>()
        .add_systems(
            PostUpdate,
            (
                kuluu_render::hud_hide::apply_hud_hidden
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
                input::publish_cursor_target_system,
            )
                .run_if(in_state(AppPhase::InGame)),
        );

    app.add_plugins((
        logout_flow::LogoutFlowPlugin,
        connection_lost::ConnectionLostPlugin,
        idle_disconnect::IdleDisconnectPlugin,
    ));
    #[cfg(feature = "enhanced-shutdown-counter")]
    app.add_plugins(kuluu_render::hud::logout_countdown::LogoutCountdownPlugin {
        spawn_schedule: OnEnter(AppPhase::InGame),
    });

    app.add_systems(Update, arm_exit_watchdog_on_appexit);

    app.run();
    exit_watchdog::mark(exit_watchdog::Stage::AppRunReturned);
    Ok(())
}

fn arm_exit_watchdog_on_appexit(mut exits: MessageReader<AppExit>) {
    if exits.read().next().is_some() {
        exit_watchdog::arm();
    }
}

// A zone change keeps AppPhase::InGame, so despawn_ingame_entities never runs there. The
// generators that anchored haze fields leave with the old zone's actors, so the fields go too.
fn discard_distortion_on_zone_change(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    distortion: Option<ResMut<kuluu_render::distortion_pass::ActiveDistortion>>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let zone_changed = ((*cursor).max(first_global)..total).any(|g| {
        matches!(
            events.recent[(g - first_global) as usize],
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
        )
    });
    *cursor = total;
    if let (true, Some(mut distortion)) = (zone_changed, distortion) {
        *distortion = kuluu_render::distortion_pass::ActiveDistortion::default();
    }
}

fn despawn_ingame_entities(
    mut commands: Commands,
    q: Query<Entity, With<InGameEntity>>,
    mut scene: ResMut<SceneState>,
    mut events: ResMut<EventLog>,
    mut tracked: ResMut<TrackedEntities>,
    // Tupled to stay inside Bevy's 16-param system limit.
    mut zone_geom: (
        ResMut<MzbCollisionGeometry>,
        ResMut<ZoneAreaMap>,
        ResMut<ZoneChunkLightMap>,
        ResMut<kuluu_render::transport::VoyageState>,
        ResMut<kuluu_render::zone_point_lights::ZonePointLights>,
        ResMut<kuluu_render::zone_point_lights::ActiveSceneLights>,
        ResMut<kuluu_render::zone_doors::ZoneDoors>,
        ResMut<kuluu_render::ffxi_actor_render::ActorLoadInFlight>,
        ResMut<kuluu_render::ffxi_zone_material::ZoneGlobalLighting>,
        ResMut<kuluu_render::elevators::ZoneElevators>,
        ResMut<kuluu_render::ffxi_actor_render::SelfKnockback>,
        ResMut<kuluu_render::scheduler_runtime::PendingKnockbacks>,
        Option<ResMut<kuluu_render::distortion_pass::ActiveDistortion>>,
        Option<ResMut<kuluu_render::rotation_drives::SelfAuthoredHeading>>,
    ),
    mut last_zone: ResMut<LastAutoLoadedZone>,
    mut last_atmo: ResMut<LastAtmosphereZone>,
    mut bgm: ResMut<BgmSlots>,
    ambient_bed: Option<ResMut<kuluu_render::audio::ZoneAmbientBed>>,
    mut combat_sfx: ResMut<kuluu_render::audio::CombatSfxState>,
    mut system_sfx_cursor: ResMut<kuluu_render::audio::SystemSfxCursor>,
    mut engagement_chat_cursor: ResMut<kuluu_render::debug_chat::EngagementChatCursor>,
    mut speed_suppression_latch: ResMut<kuluu_render::debug_chat::SpeedSuppressionLatch>,
    mut entity_motion: ResMut<kuluu_render::combat_stance::EntityMotion>,
    mut animation_blends: ResMut<kuluu_render::combat_stance::AnimationBlends>,
) {
    let mut count = 0usize;
    for entity in q.iter() {
        // try_despawn: despawn() is recursive, so a parent earlier in the query may have
        // already freed this entity; bare despawn() would flood bevy_ecs error-handler
        // WARNs for every freed child during zone teardown (kuluu-6wv3).
        commands.entity(entity).try_despawn();
        count += 1;
    }

    tracked.by_id.clear();
    // Whole-resource reset, not a field-by-field clear: the parallel per-triangle
    // arrays and `cell_index` must go together, or a stale cell index will hand
    // `visit_tri` triangle ids that no longer exist. Matches the zone-change path.
    *zone_geom.0 = MzbCollisionGeometry::default();
    *zone_geom.1 = ZoneAreaMap::default();
    *zone_geom.2 = ZoneChunkLightMap::default();
    *zone_geom.3 = kuluu_render::transport::VoyageState::default();
    *zone_geom.4 = kuluu_render::zone_point_lights::ZonePointLights::default();
    *zone_geom.5 = kuluu_render::zone_point_lights::ActiveSceneLights::default();
    *zone_geom.6 = kuluu_render::zone_doors::ZoneDoors::default();
    *zone_geom.7 = kuluu_render::ffxi_actor_render::ActorLoadInFlight::default();
    *zone_geom.8 = kuluu_render::ffxi_zone_material::ZoneGlobalLighting::default();
    *zone_geom.9 = kuluu_render::elevators::ZoneElevators::default();
    *zone_geom.10 = kuluu_render::ffxi_actor_render::SelfKnockback::default();
    *zone_geom.11 = kuluu_render::scheduler_runtime::PendingKnockbacks::default();
    if let Some(distortion) = zone_geom.12.as_mut() {
        **distortion = kuluu_render::distortion_pass::ActiveDistortion::default();
    }
    // A published authored heading is one tick's worth of facing; carrying it into the next zone would
    // re-aim the local player wherever they land.
    if let Some(authored) = zone_geom.13.as_mut() {
        **authored = kuluu_render::rotation_drives::SelfAuthoredHeading::default();
    }
    last_zone.file_id = None;
    last_atmo.file_id = None;

    bgm.active_entity = None;
    bgm.active = None;
    bgm.tracks = [None; kuluu_render::audio::SLOT_COUNT];
    bgm.event_cursor = 0;

    bgm.bgm_loop_counter = None;
    bgm.bgm_loops_reported = 0;

    if let Some(mut ambient_bed) = ambient_bed {
        ambient_bed.entity = None;
        ambient_bed.playing = None;
    }

    *combat_sfx = kuluu_render::audio::CombatSfxState::default();

    *system_sfx_cursor = kuluu_render::audio::SystemSfxCursor::default();

    *engagement_chat_cursor = kuluu_render::debug_chat::EngagementChatCursor::default();
    *speed_suppression_latch = kuluu_render::debug_chat::SpeedSuppressionLatch::default();

    *scene = SceneState::default();
    events.clear();

    entity_motion.by_id.clear();
    entity_motion.presentations.clear();
    animation_blends.by_id.clear();

    tracing::info!(count, "OnExit(InGame): despawned scoped entities");
}

fn drain_entity_table(mut table: ResMut<kuluu_render::entity_table::EntityTable>) {
    *table = default();
}

fn drain_entity_prediction(mut prediction: ResMut<kuluu_render::combat_stance::EntityPrediction>) {
    prediction.by_id.clear();
}

fn drain_motion_probe(mut probe: ResMut<kuluu_render::combat_stance::MotionProbe>) {
    probe.drain();
}

fn drain_mzb_load_state(
    mut mzb_in_flight: ResMut<kuluu_render::dat_mzb::LoadMzbInFlight>,
    mut zone_geom_cache: ResMut<kuluu_render::dat_mzb::ZoneGeomCache>,
    mut zone_dats: ResMut<kuluu_render::zone_dat::ZoneDats>,
) {
    zone_dats.clear();
    let dropped_tasks = mzb_in_flight.tasks.len();
    let dropped_cache = zone_geom_cache.entries.len();
    mzb_in_flight.tasks.clear();
    zone_geom_cache.entries.clear();
    if dropped_tasks > 0 || dropped_cache > 0 {
        tracing::info!(
            dropped_tasks,
            dropped_cache,
            "OnExit(InGame): drained MZB-load state",
        );
    }
}

fn drain_mmb_load_state(
    mut queue: ResMut<kuluu_render::dat_mmb::MmbLoadQueue>,
    mut parse_cache: ResMut<kuluu_render::dat_mmb::MmbParseCache>,
    mut tex_pools: ResMut<kuluu_render::dat_mmb::MmbTexPools>,
    mut handle_cache: ResMut<kuluu_render::dat_mmb::MmbHandleCache>,
) {
    let dropped_queued = queue.pending.len();
    queue.pending.clear();
    parse_cache.by_asset.clear();
    tex_pools.by_file.clear();
    handle_cache.mesh.clear();
    handle_cache.material.clear();
    if dropped_queued > 0 {
        tracing::info!(
            dropped_queued,
            "OnExit(InGame): drained MMB-load backlog + caches",
        );
    }
}

// Particle generators hold mesh-entity handles in a resource Vec; the entities are despawned by
// despawn_ingame_entities (they carry InGameEntity), but the Vec itself must be cleared so it
// doesn't leak stale generators across a zone change.
fn drain_particle_simulator(
    mut sim: ResMut<kuluu_render::particle_sim::ParticleSimulator>,
    mut zone_particles: ResMut<kuluu_render::zone_particles::ZoneParticles>,
) {
    *zone_particles = default();
    let dropped = sim.drain_entities().len();
    if dropped > 0 {
        tracing::info!(dropped, "OnExit(InGame): drained live particle generators");
    }
}

fn drain_zone_sfx(mut zone_sfx: ResMut<kuluu_render::zone_sfx::ZoneSfx>) {
    zone_sfx.clear();
}

fn drain_weather_particles(
    mut weather_particles: ResMut<kuluu_render::weather_particles::WeatherParticles>,
) {
    weather_particles.clear();
}

/// `insert_dat_roots` is the one place a consumer's root is wired; a consumer that is missing
/// from it silently keeps reading whatever it opened for itself. The scheduler runtime's root
/// is the load-bearing case: without it every action/emote DAT read falls back to re-opening
/// the install per cache miss.
#[cfg(test)]
mod dat_root_wiring_tests {
    use super::{insert_dat_roots, DatRootRes};
    use bevy::prelude::*;
    use std::sync::Arc;

    /// Baseline keeps the reference arrow and sub-target pulse and drops the native ring
    /// and selection pulse; enhanced keeps all of them.
    #[test]
    fn baseline_target_presentation_is_the_arrow_alone() {
        use bevy::app::PluginGroup;
        use kuluu_render::hud::command_menu::CommandMenuProfile;
        use kuluu_render::target_cursor::TargetCursorPlugin;
        use kuluu_render::target_ring::TargetRingPlugin;
        use kuluu_render::target_strobe::{SubTargetPulsePlugin, TargetHighlightPlugin};
        let viewer = || kuluu_render::ViewerPlugins::<super::NativeSource>::default().build();
        let baseline = super::viewer_presentation_for(viewer(), CommandMenuProfile::Baseline);
        assert!(baseline.enabled::<TargetCursorPlugin>());
        assert!(!baseline.enabled::<TargetRingPlugin>());
        assert!(!baseline.enabled::<TargetHighlightPlugin>());
        assert!(baseline.enabled::<SubTargetPulsePlugin>());
        let enhanced = super::viewer_presentation_for(viewer(), CommandMenuProfile::Enhanced);
        assert!(enhanced.enabled::<TargetRingPlugin>());
        assert!(enhanced.enabled::<TargetHighlightPlugin>());
    }

    #[test]
    fn profile_selects_the_motion_producer_and_the_override_wins() {
        use kuluu_render::actor_pose::MotionProducer::{Baseline, Native};
        use kuluu_render::hud::command_menu::CommandMenuProfile::{Baseline as Base, Enhanced};
        assert_eq!(super::select_motion_producer(None, Base), Ok(Baseline));
        assert_eq!(super::select_motion_producer(None, Enhanced), Ok(Native));
        assert_eq!(
            super::select_motion_producer(Some("native"), Base),
            Ok(Native)
        );
        assert_eq!(
            super::select_motion_producer(Some("baseline"), Enhanced),
            Ok(Baseline)
        );
        assert!(super::select_motion_producer(Some("x"), Base).is_err());
    }

    #[test]
    fn baseline_map_uses_retail_data_without_the_minimap_widget() {
        use bevy::app::PluginGroup;
        use kuluu_render::hud::command_menu::CommandMenuProfile;
        use kuluu_render::minimap::{retail::RetailBackendPlugin, MapDataPlugin, MinimapPlugin};
        use kuluu_render::minimap_bake::TopdownBackendPlugin;

        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            let viewer = kuluu_render::ViewerPlugins::<super::NativeSource>::default().build();
            let group = super::viewer_presentation_for(viewer, profile);
            assert!(group.enabled::<MapDataPlugin>());
            assert!(group.enabled::<RetailBackendPlugin>());
            let enhanced = profile == CommandMenuProfile::Enhanced;
            assert_eq!(group.enabled::<MinimapPlugin>(), enhanced);
            assert_eq!(group.enabled::<TopdownBackendPlugin>(), enhanced);
        }
    }

    #[test]
    fn insert_dat_roots_hands_the_scheduler_runtime_the_shared_root() {
        let mut app = App::new();
        insert_dat_roots(app.world_mut(), None);
        assert!(
            app.world()
                .get_resource::<kuluu_render::scheduler_runtime::ActionDatRoot>()
                .is_some(),
            "ActionDatRoot must be wired even when there is no install"
        );

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        insert_dat_roots(app.world_mut(), Some(root.clone()));

        let action_root = app
            .world()
            .resource::<kuluu_render::scheduler_runtime::ActionDatRoot>()
            .0
            .clone()
            .expect("the wired root reaches the scheduler runtime");
        assert!(
            Arc::ptr_eq(&action_root, &root),
            "the scheduler runtime must share the launcher's root, not open its own"
        );

        let shared = app
            .world()
            .resource::<DatRootRes>()
            .0
            .clone()
            .expect("DatRootRes is wired");
        assert!(
            Arc::ptr_eq(&action_root, &shared),
            "every consumer reads one install"
        );
    }

    #[test]
    fn insert_dat_roots_hands_the_actor_loader_the_shared_root() {
        let mut app = App::new();
        insert_dat_roots(app.world_mut(), None);
        assert!(
            app.world()
                .get_resource::<kuluu_render::ffxi_actor_render::ActorDatRoot>()
                .is_some(),
            "ActorDatRoot must be wired even when there is no install"
        );

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        insert_dat_roots(app.world_mut(), Some(root.clone()));

        let actor_root = app
            .world()
            .resource::<kuluu_render::ffxi_actor_render::ActorDatRoot>()
            .0
            .clone()
            .expect("the wired root reaches the actor loader");
        assert!(
            Arc::ptr_eq(&actor_root, &root),
            "load_pc/load_npc must share the launcher's root, not open their own"
        );
    }
}

#[cfg(test)]
mod window_title_tests {
    use super::tagged_title;

    #[test]
    fn window_title_takes_the_trial_tag_only_when_one_is_set() {
        let base = || "kuluu — 127.0.0.1".to_owned();
        for tag in [None, Some(""), Some("  ")] {
            assert_eq!(tagged_title(base(), tag), base());
        }
        assert_eq!(
            tagged_title(base(), Some(" trial: hands off ")),
            "kuluu — 127.0.0.1 [trial: hands off]"
        );
    }
}

#[cfg(test)]
mod zone_teardown_tests {
    use super::{despawn_ingame_entities, InGameEntity};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // bevy_ecs's `warn` command error handler (what bare despawn() routes
    // already-freed entities through) emits via the `log` facade under a
    // `bevy_ecs`-prefixed target; count those records to detect the flood.
    static BEVY_ECS_WARN_COUNT: AtomicUsize = AtomicUsize::new(0);

    struct BevyEcsWarnCounter;

    impl log::Log for BevyEcsWarnCounter {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record) {
            if record.level() == log::Level::Warn && record.target().starts_with("bevy_ecs") {
                BEVY_ECS_WARN_COUNT.fetch_add(1, Ordering::SeqCst);
            }
        }

        fn flush(&self) {}
    }

    fn world_with_teardown_resources() -> World {
        let mut world = World::new();
        world.init_resource::<super::SceneState>();
        world.init_resource::<kuluu_render::ffxi_actor_render::SelfKnockback>();
        world.init_resource::<kuluu_render::scheduler_runtime::PendingKnockbacks>();
        world.init_resource::<super::EventLog>();
        world.init_resource::<super::TrackedEntities>();
        world.init_resource::<super::MzbCollisionGeometry>();
        world.init_resource::<super::ZoneAreaMap>();
        world.init_resource::<super::ZoneChunkLightMap>();
        world.init_resource::<kuluu_render::transport::VoyageState>();
        world.init_resource::<kuluu_render::zone_point_lights::ZonePointLights>();
        world.init_resource::<kuluu_render::zone_point_lights::ActiveSceneLights>();
        world.init_resource::<kuluu_render::zone_doors::ZoneDoors>();
        world.init_resource::<kuluu_render::elevators::ZoneElevators>();
        world.init_resource::<kuluu_render::ffxi_actor_render::ActorLoadInFlight>();
        world.init_resource::<kuluu_render::ffxi_zone_material::ZoneGlobalLighting>();
        world.init_resource::<super::LastAutoLoadedZone>();
        world.init_resource::<super::LastAtmosphereZone>();
        world.init_resource::<super::BgmSlots>();
        world.init_resource::<kuluu_render::audio::ZoneAmbientBed>();
        world.init_resource::<kuluu_render::audio::CombatSfxState>();
        world.init_resource::<kuluu_render::audio::SystemSfxCursor>();
        world.init_resource::<kuluu_render::debug_chat::EngagementChatCursor>();
        world.init_resource::<kuluu_render::debug_chat::SpeedSuppressionLatch>();
        world.init_resource::<kuluu_render::combat_stance::EntityMotion>();
        world.init_resource::<kuluu_render::combat_stance::AnimationBlends>();
        world
    }

    fn live_field_fixture() -> kuluu_render::distortion_pass::LiveField {
        use std::time::Instant;
        kuluu_render::distortion_pass::LiveField {
            center_rgb: Vec3::splat(kuluu_render::distortion_pass::FAN_RIM_VERTEX_RGB),
            center: Vec3::ZERO,
            half_extent: Vec2::ONE,
            roll: 0.0,
            haze_offset: 0.02,
            started_at: Instant::now(),
            duration_secs: 60.0,
            envelope: None,
            follow: None,
            owned_by: None,
            camera_space: false,
        }
    }

    /// A facing an authored turn published is one tick's worth: carried across a zone change it would
    /// re-aim the player wherever they land.
    #[test]
    fn teardown_discards_an_unspent_authored_heading() {
        use kuluu_render::rotation_drives::SelfAuthoredHeading;

        let mut world = world_with_teardown_resources();
        let mut authored = SelfAuthoredHeading::default();
        authored.publish(1.0);
        world.insert_resource(authored);
        world.run_system_once(despawn_ingame_entities).unwrap();

        assert!(world.resource::<SelfAuthoredHeading>().0.is_none());
    }

    #[test]
    fn teardown_discards_unexpired_distortion() {
        use kuluu_render::distortion_pass::ActiveDistortion;

        let mut world = world_with_teardown_resources();
        let mut distortion = ActiveDistortion::default();
        distortion.push(live_field_fixture());
        world.insert_resource(distortion);
        world.run_system_once(despawn_ingame_entities).unwrap();

        assert!(world.resource::<ActiveDistortion>().fields.is_empty());
    }

    #[test]
    fn zone_change_discards_unexpired_distortion() {
        use kuluu_render::distortion_pass::ActiveDistortion;

        let mut world = World::new();
        world.init_resource::<super::EventLog>();
        let mut distortion = ActiveDistortion::default();
        distortion.push(live_field_fixture());
        world.insert_resource(distortion);
        world
            .run_system_once(super::discard_distortion_on_zone_change)
            .unwrap();
        assert_eq!(world.resource::<ActiveDistortion>().fields.len(), 1);

        world
            .resource_mut::<super::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: None,
                to: Default::default(),
            });
        world
            .run_system_once(super::discard_distortion_on_zone_change)
            .unwrap();
        assert!(world.resource::<ActiveDistortion>().fields.is_empty());
    }

    #[test]
    fn teardown_discards_unconsumed_knockback() {
        use kuluu_render::ffxi_actor_render::SelfKnockback;
        use kuluu_render::scheduler_runtime::{collect_knockback_hits, PendingKnockbacks};
        let mut world = world_with_teardown_resources();
        world.init_resource::<Time>();
        world.insert_resource(SelfKnockback {
            pending: Vec2::X,
            active: true,
            face_toward: Some(Vec2::Y),
        });
        world
            .resource_mut::<super::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Knockbacks {
                actor_id: 1,
                hits: vec![(2, 1)],
            });
        world.run_system_once(collect_knockback_hits).unwrap();
        assert_ne!(
            *world.resource::<PendingKnockbacks>(),
            PendingKnockbacks::default()
        );
        world.run_system_once(despawn_ingame_entities).unwrap();
        assert_eq!(*world.resource::<SelfKnockback>(), SelfKnockback::default());
        assert_eq!(
            *world.resource::<PendingKnockbacks>(),
            PendingKnockbacks::default()
        );
    }

    #[test]
    fn teardown_clears_zone_and_interior_lights() {
        use kuluu_render::zone_point_lights::{ActiveSceneLights, ZonePointLight, ZonePointLights};
        let mut world = world_with_teardown_resources();
        let light = ZonePointLight {
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            light_id: u32::from_le_bytes(*b"l_01"),
            world_pos: Vec3::ZERO,
            color: Vec3::ONE,
            range: 10.0,
            attenuation: 1.0,
        };
        world.insert_resource(ZonePointLights {
            file_id: Some(348),
            sub_area_file_id: Some(585),
            lights: vec![light.clone()],
        });
        world.insert_resource(ActiveSceneLights {
            lights: vec![light],
        });
        world.run_system_once(despawn_ingame_entities).unwrap();
        let sources = world.resource::<ZonePointLights>();
        assert_eq!(sources.file_id, None);
        assert_eq!(sources.sub_area_file_id, None);
        assert!(sources.lights.is_empty());
        assert!(world.resource::<ActiveSceneLights>().lights.is_empty());
    }

    #[test]
    fn teardown_clears_entity_table_identity() {
        let mut world = World::new();
        world.init_resource::<kuluu_render::entity_table::EntityTable>();
        world
            .resource_mut::<kuluu_render::entity_table::EntityTable>()
            .set_self_id(Some(7));
        world.run_system_once(super::drain_entity_table).unwrap();
        let mut table = world.resource_mut::<kuluu_render::entity_table::EntityTable>();
        assert!(table.is_empty());
        assert_eq!(table.self_id(), None);
        assert!(table.changed_ids().is_empty());
    }

    #[test]
    fn teardown_tolerates_recursively_freed_children_without_warns() {
        let _ = log::set_boxed_logger(Box::new(BevyEcsWarnCounter));
        log::set_max_level(log::LevelFilter::Warn);

        let mut world = world_with_teardown_resources();

        // InGameEntity is inserted on the parent before the child so the
        // parent's archetype — hence its query position — is created first:
        // the parent's recursive despawn frees the child before the teardown
        // loop reaches it, reproducing the zone-teardown double-despawn
        // (kuluu-6wv3).
        let parent = world.spawn_empty().id();
        let child = world.spawn_empty().id();
        world.entity_mut(parent).add_child(child);
        world.entity_mut(parent).insert(InGameEntity);
        world.entity_mut(child).insert(InGameEntity);

        world
            .run_system_once(despawn_ingame_entities)
            .expect("despawn_ingame_entities runs");

        let remaining = world
            .query_filtered::<Entity, With<InGameEntity>>()
            .iter(&world)
            .count();
        assert_eq!(remaining, 0, "teardown must despawn every InGameEntity");
        assert_eq!(
            BEVY_ECS_WARN_COUNT.load(Ordering::SeqCst),
            0,
            "already-freed children must not reach the bevy_ecs error handler"
        );
    }
}

#[derive(Resource)]
pub(crate) struct SessionEventTx(#[allow(dead_code)] pub kuluu_session::event_bus::EventSender);

// scripts/cap-window.ps1 parks and captures from the same spot; keep them in step.
const HIDDEN_WINDOW_PARK: i32 = -32_000;

const WINDOW_HIDDEN_ENV: &str = "KULUU_WINDOW_HIDDEN";

fn window_hidden_requested() -> bool {
    std::env::var_os(WINDOW_HIDDEN_ENV).is_some()
}

/// KULUU_WINDOW_HIDDEN=1 — move the primary window past every monitor and show it without
/// activation (see the registration comment for why a buried HWND captures nothing). Bevy
/// applies these field changes to the winit window on its own clock, so no OS call here.
fn park_hidden_window_offscreen(mut q_win: Query<&mut Window, With<bevy::window::PrimaryWindow>>) {
    if !window_hidden_requested() {
        return;
    }
    if let Ok(mut win) = q_win.single_mut() {
        win.position =
            bevy::window::WindowPosition::At(IVec2::new(HIDDEN_WINDOW_PARK, HIDDEN_WINDOW_PARK));
        win.visible = true;
    }
}
