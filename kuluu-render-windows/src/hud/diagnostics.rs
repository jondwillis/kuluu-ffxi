use crate::hud::style::pt;
use bevy::diagnostic::{
    Diagnostic, DiagnosticPath, Diagnostics, DiagnosticsStore, FrameTimeDiagnosticsPlugin,
    RegisterDiagnostic,
};
use bevy::prelude::*;
use kuluu_snapshot::BlowfishStatus;

use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;

const STALE_THRESHOLD_MS: u64 = 5_000;

pub const VISIBLE_MESHES: DiagnosticPath = DiagnosticPath::const_new("ffxi/visible_meshes");

/// Owns the developer HUD: the diagnostics bar with its stage cluster, and
/// the mesh, stair, graphics and nameplate debug readouts, plus the
/// visible-mesh count and surface-size probe that only they read.
///
/// The debug state resources and [`crate::hud::HudVerbosity`] stay with the
/// HUD's shared state, because the walker, render scale and slash commands
/// write them whether or not this plugin draws. The frame-time diagnostic
/// also stays there, because the performance HUD reads it.
pub struct HudDiagnosticsPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl HudDiagnosticsPlugin {
    /// `schedule` spawns the readouts; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for HudDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        use crate::hud::{
            apply_dev_hud_visibility, dev_hud_shown, graphics_debug, mesh_debug, stage_bar,
            stair_debug, HudVerbosity,
        };
        if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(FrameTimeDiagnosticsPlugin::default());
        }
        app.init_resource::<HudVerbosity>()
            .init_resource::<mesh_debug::MeshHoverDebug>()
            .init_resource::<stair_debug::StairDebugSnapshot>()
            .init_resource::<graphics_debug::GraphicsDebugState>();
        register_visible_meshes_diagnostic(app);
        if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render_app.add_systems(
                bevy::render::Render,
                graphics_debug::record_surface_size
                    .in_set(bevy::render::RenderSystems::PrepareViews),
            );
        }
        app.add_systems(
            self.spawn_schedule,
            (
                spawn_diagnostics,
                mesh_debug::spawn_mesh_debug_hud,
                stair_debug::spawn_stair_debug_hud,
                graphics_debug::spawn_graphics_debug_hud,
                graphics_debug::spawn_nameplate_debug_hud,
            ),
        )
        .add_systems(
            Update,
            (
                stage_bar::update_stage_bar,
                (update_diagnostics, update_fps_system, update_draws_system).run_if(dev_hud_shown),
                apply_dev_hud_visibility,
                (
                    mesh_debug::update_hover_state,
                    mesh_debug::update_mesh_debug_hud,
                    stair_debug::update_stair_debug_hud,
                    graphics_debug::graphics_debug_metrics_system,
                    graphics_debug::update_graphics_debug_hud,
                    graphics_debug::update_nameplate_debug_hud,
                )
                    .chain(),
            ),
        )
        .add_systems(PostUpdate, count_visible_meshes_system);
    }
}

#[derive(Component)]
pub struct DiagnosticsBar;

#[derive(Component)]
pub struct DiagBfValue;

#[derive(Component)]
pub struct DiagSyncValue;

#[derive(Component)]
pub struct DiagLastValue;

#[derive(Component)]
pub struct DiagMapValue;

#[derive(Component)]
pub struct DiagFpsValue;

#[derive(Component)]
pub struct DiagDrawValue;

pub fn spawn_diagnostics(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            crate::hud::DevHud,
            DiagnosticsBar,
            Node {
                position_type: PositionType::Absolute,
                bottom: pt(0.0),
                left: pt(0.0),
                right: pt(0.0),
                height: pt(28.0),
                padding: UiRect::axes(pt(8.0), pt(2.0)),
                border: UiRect::all(pt(1.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: pt(0.0),
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            crate::hud::stage_bar::spawn_stage_cluster_as_child(p);
            spawn_separator(p);
            spawn_label_value(p, "bf=", DiagBfValue, "—");
            spawn_separator(p);
            spawn_label_value(p, "sync=", DiagSyncValue, "—");
            spawn_separator(p);
            spawn_label_value(p, "last=", DiagLastValue, "—");
            spawn_separator(p);
            spawn_label_value(p, "map=", DiagMapValue, "—");
            spawn_separator(p);
            spawn_label_value(p, "fps=", DiagFpsValue, "—");
            spawn_separator(p);
            spawn_label_value(p, "meshes=", DiagDrawValue, "—");

            p.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
        });
}

fn spawn_label_value<M: Component>(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    marker: M,
    initial: &str,
) {
    parent.spawn((
        Text::new(label.to_string()),
        style::text_font(13.0),
        TextColor(theme::MUTED),
    ));
    parent.spawn((
        marker,
        Text::new(initial.to_string()),
        style::text_font(13.0),
        TextColor(theme::TEXT),
    ));
}

fn spawn_separator(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Text::new("   "),
        style::text_font(13.0),
        TextColor(theme::MUTED),
    ));
}

pub fn update_diagnostics(
    state: Res<SceneState>,
    mut bf_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<DiagBfValue>,
            Without<DiagSyncValue>,
            Without<DiagLastValue>,
            Without<DiagMapValue>,
        ),
    >,
    mut sync_q: Query<
        &mut Text,
        (
            With<DiagSyncValue>,
            Without<DiagBfValue>,
            Without<DiagLastValue>,
            Without<DiagMapValue>,
        ),
    >,
    mut last_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<DiagLastValue>,
            Without<DiagBfValue>,
            Without<DiagSyncValue>,
            Without<DiagMapValue>,
        ),
    >,
    mut map_q: Query<
        &mut Text,
        (
            With<DiagMapValue>,
            Without<DiagBfValue>,
            Without<DiagSyncValue>,
            Without<DiagLastValue>,
        ),
    >,
) {
    if !state.dirty {
        return;
    }
    let d = &state.snapshot.diagnostics;

    if let Ok((mut text, mut tc)) = bf_q.single_mut() {
        let (s, color) = match d.blowfish_status {
            Some(BlowfishStatus::Accepted) => ("ok".into(), theme::GOOD),
            Some(BlowfishStatus::Sent) => ("sent".into(), theme::WARN),
            Some(BlowfishStatus::Waiting) => ("waiting".into(), theme::WARN),
            Some(BlowfishStatus::PendingZone) => ("pending".into(), theme::WARN),
            None => ("—".into(), theme::MUTED),
        };
        **text = s;
        tc.0 = color;
    }

    if let Ok(mut text) = sync_q.single_mut() {
        **text = match (d.sync_in, d.sync_out) {
            (Some(i), Some(o)) => format!("{i}/{o}"),
            _ => "—".into(),
        };
    }

    if let Ok((mut text, mut tc)) = last_q.single_mut() {
        match d.last_server_packet_age_ms {
            Some(ms) if ms < STALE_THRESHOLD_MS => {
                **text = format!("{ms}ms");
                tc.0 = theme::TEXT;
            }
            Some(ms) => {
                **text = format!("{ms}ms");
                tc.0 = theme::DANGER;
            }
            None => {
                **text = "—".into();
                tc.0 = theme::MUTED;
            }
        }
    }

    if let Ok(mut text) = map_q.single_mut() {
        **text = d.map_server_addr.clone().unwrap_or_else(|| "—".into());
    }
}

pub fn update_fps_system(
    diagnostics: Res<DiagnosticsStore>,
    mut fps_q: Query<&mut Text, With<DiagFpsValue>>,
) {
    let Ok(mut text) = fps_q.single_mut() else {
        return;
    };
    let want = match diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
    {
        Some(fps) => format!("{:.0}", fps),
        None => "—".into(),
    };
    if **text != want {
        **text = want;
    }
}

pub fn count_visible_meshes_system(
    q: Query<&ViewVisibility, With<Mesh3d>>,
    mut diagnostics: Diagnostics,
) {
    let n = q.iter().filter(|v| v.get()).count();
    diagnostics.add_measurement(&VISIBLE_MESHES, || n as f64);
}

pub fn update_draws_system(
    diagnostics: Res<DiagnosticsStore>,
    mut draw_q: Query<&mut Text, With<DiagDrawValue>>,
) {
    let Ok(mut text) = draw_q.single_mut() else {
        return;
    };
    let want = match diagnostics.get(&VISIBLE_MESHES).and_then(|d| d.smoothed()) {
        Some(n) => format!("{:.0}", n),
        None => "—".into(),
    };
    if **text != want {
        **text = want;
    }
}

pub fn register_visible_meshes_diagnostic(app: &mut App) {
    app.register_diagnostic(Diagnostic::new(VISIBLE_MESHES).with_max_history_length(60));
}
