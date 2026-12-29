#![forbid(unsafe_code)]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

mod source;

use bevy::prelude::*;
use kuluu_render::{
    add_hud_spawners, setup_world, spawn_camera, HudPlugins, MousePlugin, ViewerCorePlugin,
};
use wasm_bindgen::prelude::*;
use web_sys::UrlSearchParams;

use crate::source::WasmSource;

const DEFAULT_WS_URL: &str = "ws://localhost:7000";

fn resolve_ws_url() -> String {
    let Some(window) = web_sys::window() else {
        return DEFAULT_WS_URL.to_string();
    };
    let Ok(search) = window.location().search() else {
        return DEFAULT_WS_URL.to_string();
    };

    let trimmed = search.trim_start_matches('?');
    let Ok(params) = UrlSearchParams::new_with_str(trimmed) else {
        return DEFAULT_WS_URL.to_string();
    };
    params
        .get("ws")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_WS_URL.to_string())
}

#[wasm_bindgen(start)]
pub fn run() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);

    let ws_url = resolve_ws_url();
    log::info!("kuluu-viewer-wasm: starting, ws_url={ws_url}");

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            canvas: Some("#bevy".to_string()),
            fit_canvas_to_parent: true,
            prevent_default_event_handling: false,
            title: "kuluu-viewer".to_string(),
            ..default()
        }),
        ..default()
    }))
    .insert_resource(WasmSource::connect(&ws_url))
    .add_systems(Startup, (setup_world, spawn_camera))
    .add_plugins(kuluu_render::hud::command_menu::CommandMenuPlugins)
    .add_plugins((
        ViewerCorePlugin::<WasmSource>::default(),
        kuluu_render::remote_motion::RemoteMotionPlugins,
        kuluu_render::ActorScenePlugins,
        kuluu_render::scheduler_runtime::SchedulerPlugins,
        kuluu_render::entity_typography::EntityTypographyPlugin::default(),
        kuluu_render::WorldPresentationPlugins,
        kuluu_render::ViewerFeaturePlugins,
        kuluu_render::environment::EnvironmentPlugins,
        kuluu_render::graphics::plugins::GraphicsPlugins,
        HudPlugins,
        MousePlugin,
        kuluu_render::target_apply::TargetAssignPlugin,
    ));
    add_hud_spawners(&mut app, Startup);
    app.add_plugins(kuluu_render::hud::diagnostics::HudDiagnosticsPlugin::new(
        Startup,
    ));
    app.run();
}
