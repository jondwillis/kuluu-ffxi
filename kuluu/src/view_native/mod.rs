#![cfg_attr(not(test), deny(clippy::disallowed_methods))]

mod app_icon;
mod launch_focus;
pub mod auto_target;
pub mod config_pages;
pub mod config_submenus;
pub mod bridge;
pub mod camera_collision;
mod camera_trace;
#[cfg(feature = "change-trace")]
mod change_trace;
pub mod collision_bvh;
pub mod client_options;
pub mod command_feedback;
pub mod conquest;
pub mod command_surface;
pub mod cutscene_motion_done;
pub mod debug_heights;
mod dev_event_release;
pub mod dev_diagnostics;
pub mod diagnostics_plugins;
pub mod engage;
pub mod entity_list_hud;
pub mod equipment_status;
pub mod exit_watchdog;
pub mod fishing;
pub mod frame_capture;
mod gamepad_input;
mod menu_right_click;
mod grounding;
pub mod input;
pub mod key_drive;
pub mod currencies;
pub mod key_items;
pub mod launcher_backdrop;
pub mod launcher_ui;
pub mod locked_camera;
pub mod logout_flow;
pub mod map_ownership_notice;
pub mod model_viewer;
mod navmesh;
pub mod navmesh_overlay;
pub mod perf_hud;
pub mod qos;
pub mod screenshot;
pub mod slash_commands;
pub mod style_lock;
pub mod sub_area_report;
pub mod target_list_hud;
pub mod text_input;
pub mod walker;
pub mod widgets;
mod world_plugins;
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
    let mut settings = WgpuSettings::default();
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

pub(crate) use kuluu_render::dat_root::SharedDatRoot as DatRootRes;

/// Lets `insert_dat_roots` serve both the startup path (an `App` builder) and
/// the launcher reload path (`Commands`), so the DAT-root list exists once.
pub(crate) trait DatRootSink {
    fn put<R: Resource>(&mut self, resource: R);
}

impl DatRootSink for App {
    fn put<R: Resource>(&mut self, resource: R) {
        self.insert_resource(resource);
    }
}

impl DatRootSink for Commands<'_, '_> {
    fn put<R: Resource>(&mut self, resource: R) {
        self.insert_resource(resource);
    }
}

/// Every consumer of a `DatRoot` reads it through its own resource, and each one
/// must be re-inserted when the launcher changes the DAT path or that consumer
/// silently keeps rendering from the previous root (kuluu-1tr2, kuluu-051).
/// Adding a new `*DatRoot` means adding one line here and nowhere else.
///
/// Two consumers re-arm latched loads instead of re-opening them: the map
/// DLL latch (map calibration and the Change Map catalog) and the command
/// surface, whose slash-command list is the install's answer — a server
/// shipping a patched client renames or drops commands.
pub(crate) fn insert_dat_roots(
    sink: &mut impl DatRootSink,
    dat_root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
) {
    sink.put(kuluu_render::minimap::retail::MinimapDatRoot(
        dat_root.clone(),
    ));
    sink.put(kuluu_render::hud::status_ribbon::StatusIconDatRoot(
        dat_root.clone(),
    ));
    sink.put(kuluu_render::hud::item_dat_root::ItemDatRoot(
        dat_root.clone(),
    ));
    sink.put(kuluu_render::moon_material::MoonDatRoot(dat_root.clone()));
    sink.put(kuluu_render::ui_element_atlas::UiElementDatRoot(
        dat_root.clone(),
    ));
    sink.put(kuluu_render::cutscene::CutsceneFadeDatRoot(
        dat_root.clone(),
    ));
    sink.put(kuluu_render::scheduler_runtime::ActionDatRoot(
        dat_root.clone(),
    ));
    sink.put(kuluu_render::ffxi_actor_render::ActorDatRoot(
        dat_root.clone(),
    ));
    // Re-arm the latched spell-DAT load so a settings-screen DAT reload doesn't
    // serve suffixes from the previous install (kuluu-08rh).
    sink.put(kuluu_render::ffxi_actor_render::SpellSuffixCache::default());
    sink.put(kuluu_render::minimap::retail::MapCalibration::default());
    sink.put(command_surface::CommandSurface::from_dat_root(
        dat_root.as_deref(),
    ));
    sink.put(DatRootRes(dat_root));
}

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

#[cfg(unix)]
fn clear_agent_session_on_exit(agent_swap: Option<Res<AgentSessionSwap>>) {
    if let Some(swap) = agent_swap {
        if swap.0.send(None).is_err() {
            tracing::debug!("agent socket listener already gone");
        }
    }
}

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
/// after it or the deselect undoes the switch. The cutscene camera route
/// runs after `resolve_camera` so its transform and focal writes win any
/// same-frame collision push while the cutscene owns the operator camera.
/// The reference marks the selected actor with its arrow only: no ground ring
/// and no white material pulse (docs/target-status-paired-observations-20261120.json).
/// The baseline profile omits both native additions; enhanced keeps them.
fn target_presentation_for(
    viewer: bevy::app::PluginGroupBuilder,
    profile: kuluu_render::hud::command_menu::CommandMenuProfile,
) -> bevy::app::PluginGroupBuilder {
    use kuluu_render::hud::command_menu::CommandMenuProfile;
    match profile {
        CommandMenuProfile::Baseline => viewer
            .disable::<kuluu_render::target_ring::TargetRingPlugin>()
            .disable::<kuluu_render::target_strobe::TargetHighlightPlugin>(),
        CommandMenuProfile::Enhanced => viewer,
    }
}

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

    // Load persisted graphics settings up here (rather than after DefaultPlugins)
    // so the initial window mode can honour `GraphicsSettings::fullscreen`. The
    // load is disk-only and doesn't touch app state; we hand the loaded value
    // straight to insert_resource further down. FFXI_FULLSCREEN env var still
    // wins — Direct-presentation diagnostics and remote-launch scripts rely on
    // it, and it shouldn't be overridden by whatever the last session saved.
    let (mut loaded_graphics, graphics_store_obj) = crate::graphics_store::load_or_default();
    // The baseline profile hides the Chat Layout row, so a layout saved by an
    // Enhanced session must not reach it; the store writes that layout back.
    let preserved_chat_layout = (menu_profile == CommandMenuProfile::Baseline).then(|| {
        std::mem::replace(
            &mut loaded_graphics.chat_layout,
            kuluu_render::graphics_settings::ChatLayout::Unified,
        )
    });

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
        .unwrap_or((1280, 800));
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
            title: format!("kuluu — {server}"),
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
    }
    let mut plugin_group = plugins.build().disable::<LogPlugin>();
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
        .add_systems(Update, drive_feathers_cursor);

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
    let zone_names =
        ZoneNameResolver::from_dat(dat_root.as_deref(), ffxi_zone::zone_name);
    insert_dat_roots(&mut app, dat_root);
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

    app.add_systems(OnEnter(AppPhase::Connecting), bridge_connecting);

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
    #[cfg(unix)]
    app.add_systems(OnExit(AppPhase::InGame), clear_agent_session_on_exit);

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
            kuluu_render::cutscene::release_cutscene_control,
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
    app.insert_resource(crate::marker_store::load_or_default());
    app.add_plugins(crate::item_order_store::ItemOrderStorePlugin);
    app.add_plugins((
        crate::option_store::OptionStorePlugin,
        crate::style_lock_store::StyleLockStorePlugin,
    ));
    app.add_plugins((
        crate::macro_store::MacroStorePlugin,
        kuluu_render::hud::macro_bar::MacroBarPlugin,
        kuluu_render::hud::macro_editor::MacroEditorPlugin,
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
            slash_commands::ActionShorthandPlugin,
            slash_commands::ItemActionDispatchPlugin,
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
    app.add_plugins(client_options::OptionCommandsPlugin)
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
        text_input::ChatInputPlugin,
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
        text_input::StatusSelectionPlugin,
        text_input::StatusMenuPlugin,
        text_input::KeyItemsMenuPlugin,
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
        app.add_plugins((
            kuluu_render::hud::HudArtPlugins,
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
    }
    .build();
    app.add_plugins(target_presentation_for(viewer, menu_profile));
    app.add_plugins((
        kuluu_render::npc_presentation_adapter::RemoteNpcMotionPlugins,
        kuluu_render::source_receipts::SourceReceiptPlugin::<NativeSource>::default(),
        HudPlugin,
        MousePlugin,
        menu_right_click::MenuRightClickCancelPlugin,
        launcher_backdrop::LauncherBackdropPlugin,
        zone_transition::ZoneTransitionOverlayPlugin,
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

    app.init_resource::<input::TabCycleStack>();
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
        kuluu_render::hud::equipment_screen::EquipmentOrderSet.before(text_input::text_input_system),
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
            text_input::bazaar_mode_sync_system,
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
            input::tab_cycle_invalidate_system,
            sub_area_report::report_sub_area_system,
            cutscene_motion_done::report_cutscene_motion_done_system,
        )
            .chain()
            .after(kuluu_render::chase_camera_system)
            .run_if(in_state(AppPhase::InGame)),
    );

    app.add_plugins(kuluu_render::first_person_aim::FirstPersonAimPlugin);
    app.add_systems(
        Update,
        input::camera_polish_system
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
        input::reset_interaction_flags_on_zone_change.run_if(in_state(AppPhase::InGame)),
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
        auto_target::auto_attack_retarget_system
            .after(cutscene_motion_done::report_cutscene_motion_done_system)
            .run_if(in_state(AppPhase::InGame)),
    );

    app.add_systems(Update, crate::graphics_store::persist_graphics_on_change);
    app.add_systems(Update, crate::audio_store::persist_audio_on_change);
    app.add_systems(Update, crate::marker_store::sync_markers);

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
            .before(kuluu_render::nameplate_billboard::update_nameplate_billboards_system)
            .run_if(in_state(AppPhase::InGame)),
    );

    app.add_systems(
        Update,
        kuluu_render::cutscene_camera::advance_cutscene_camera_task
            .after(camera_collision::resolve_camera)
            .run_if(in_state(AppPhase::InGame)),
    );

    // The Layout view writes its pose after the chase, collision and cutscene
    // writers.
    app.add_plugins(kuluu_render::mog_layout_view::MogLayoutViewPlugin)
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

    app.add_plugins(logout_flow::LogoutFlowPlugin);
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
) {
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

    /// Baseline keeps the reference arrow and drops the native ring and
    /// highlight pulse; enhanced keeps all three.
    #[test]
    fn baseline_target_presentation_is_the_arrow_alone() {
        use bevy::app::PluginGroup;
        use kuluu_render::hud::command_menu::CommandMenuProfile;
        use kuluu_render::target_cursor::TargetCursorPlugin;
        use kuluu_render::target_ring::TargetRingPlugin;
        use kuluu_render::target_strobe::TargetHighlightPlugin;
        let viewer = || kuluu_render::ViewerPlugins::<super::NativeSource>::default().build();
        let baseline = super::target_presentation_for(viewer(), CommandMenuProfile::Baseline);
        assert!(baseline.enabled::<TargetCursorPlugin>());
        assert!(!baseline.enabled::<TargetRingPlugin>());
        assert!(!baseline.enabled::<TargetHighlightPlugin>());
        let enhanced = super::target_presentation_for(viewer(), CommandMenuProfile::Enhanced);
        assert!(enhanced.enabled::<TargetRingPlugin>());
        assert!(enhanced.enabled::<TargetHighlightPlugin>());
    }

    #[test]
    fn insert_dat_roots_hands_the_scheduler_runtime_the_shared_root() {
        let mut app = App::new();
        insert_dat_roots(&mut app, None);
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
        insert_dat_roots(&mut app, Some(root.clone()));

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
        insert_dat_roots(&mut app, None);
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
        insert_dat_roots(&mut app, Some(root.clone()));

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
            center: Vec3::ZERO,
            half_extent: Vec2::ONE,
            haze_offset: 0.02,
            started_at: Instant::now(),
            duration_secs: 60.0,
            envelope: None,
            follow: None,
            owned_by: None,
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

/// Spawns the session for the launcher's pending selection and hands the
/// window to the in-game phase. The debug-control handle and the
/// stair-capture drive channel are inserted whether or not their listeners
/// run, so the focus-less GUI driving and the input path can depend on them
/// with no socket or env var present. Viewer screenshot commands land on the
/// shared debug-control handle, not the session. A relogin in the same
/// window hands the live agent socket the new session's channels.
fn bridge_connecting(
    mut commands: Commands,
    mut pending: ResMut<PendingConnect>,
    runtime: Res<launcher_ui::RuntimeHandle>,
    server: Res<launcher_ui::ServerInfo>,
    ports: Res<SessionPorts>,
    relay: Res<RelayListen>,
    #[cfg(unix)] agent: Res<AgentListen>,
    #[cfg(unix)] mut agent_swap: Option<ResMut<AgentSessionSwap>>,
    dat_root_res: Res<DatRootRes>,
    dev_event_release: Option<Res<DevEventRelease>>,
    mut next_phase: ResMut<NextState<AppPhase>>,
    mut err: ResMut<LoginErrorMsg>,
) {
    let Some(selection) = pending.0.take() else {
        err.0 = "internal: AppPhase::Connecting entered without PendingConnect".into();
        next_phase.set(AppPhase::Launcher);
        return;
    };

    let playonline_session = selection
        .initial_state
        .auth
        .is_playonline()
        .then(|| selection.initial_state.auth.clone());
    let cfg = kuluu_session::session::Config {
        server: server.server.clone(),
        map_host_override: ports.map_host_override.clone(),
        auth_port: ports.auth_port,
        data_port: ports.data_port,
        view_port: ports.view_port,
        search_port: ports.search_port,
        user: selection.user,
        password: selection.password,
        char_selection: kuluu_session::session::CharSelection::Id(selection.char_id),
        initial_state: Some(selection.initial_state),
        playonline_session,

        event_end: event_end_policy(dev_event_release.is_some()),
        dat_root: dat_root_res.0.clone(),
    };

    let _guard = runtime.0.enter();
    let (
        SessionHandle {
            state_rx,
            cmd_tx,
            event_tx,
            entity_changes_rx,
            session_task: _,
            folder_task: _,
        },
        action_receipts,
    ) = spawn_session_with_reactor_and_action_receipts(cfg, ReactorConfig::player());

    let debug_ctrl = kuluu_session::debug_control::DebugControl::new_shared();
    commands.insert_resource(DebugControlHandle(debug_ctrl.clone()));

    #[cfg(feature = "relay")]
    if let Some(addr) = relay.0 {
        let state_rx_relay = state_rx.clone();
        let event_tx_relay = event_tx.clone();
        let cmd_tx_relay = cmd_tx.clone();
        let debug_ctrl_relay = Some(debug_ctrl.clone());
        runtime.0.spawn(async move {
            if let Err(err) = kuluu_session::relay::serve(
                addr,
                state_rx_relay,
                event_tx_relay,
                cmd_tx_relay,
                debug_ctrl_relay,
            )
            .await
            {
                tracing::warn!(error = %err, "relay listener exited");
            }
        });
    }
    #[cfg(not(feature = "relay"))]
    let _ = relay;

    let stair_drive = std::sync::Arc::new(std::sync::Mutex::new(
        crate::view_native::input::StairDrive::default(),
    ));
    commands.insert_resource(crate::view_native::input::StairDriveHandle(
        stair_drive.clone(),
    ));
    if let Ok(spec) = std::env::var("FFXI_STAIR_DRIVE") {
        let addr: std::net::SocketAddr = spec.parse().unwrap_or_else(|_| {
            let port: u16 = spec.trim_start_matches(':').parse().unwrap_or(9537);
            std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port))
        });
        let drive = stair_drive.clone();
        runtime.0.spawn(async move {
            crate::view_native::input::serve_stair_drive(addr, drive).await;
        });
    }

    #[cfg(unix)]
    if let Some(arg) = agent.0.clone() {
        let pause = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        commands.insert_resource(crate::view_native::AgentPaused(pause.clone()));
        let channels = kuluu_session::agent_socket::SessionChannels {
            cmd_tx: cmd_tx.clone(),
            event_tx: event_tx.clone(),
            pause: Some(pause),
            debug_ctrl: Some(debug_ctrl.clone()),
        };
        match agent_swap.as_mut() {
            Some(swap) => {
                if swap.0.send(Some(channels)).is_err() {
                    tracing::warn!("agent socket listener gone; new session not served");
                }
            }
            None => {
                let listen = kuluu_session::agent_socket::resolve_listen(&arg);
                let (swap_tx, swap_rx) = tokio::sync::watch::channel(Some(channels));
                commands.insert_resource(AgentSessionSwap(swap_tx));
                runtime.0.spawn(async move {
                    if let Err(err) =
                        kuluu_session::agent_socket::serve_dynamic(listen, swap_rx).await
                    {
                        tracing::warn!(error = %err, "agent socket listener exited");
                    }
                });
            }
        }
    }

    commands.insert_resource(NativeSource::with_action_receipts(
        &runtime.0,
        state_rx,
        action_receipts,
        entity_changes_rx,
    ));
    commands.insert_resource(CommandTx(cmd_tx));

    commands.insert_resource(SessionEventTx(event_tx));

    next_phase.set(AppPhase::InGame);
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
