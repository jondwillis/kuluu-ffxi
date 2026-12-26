//! Optional developer diagnostics: performance instrumentation, developer
//! overlays, camera tracing, capture facilities, and native host controls.
//!
//! Host controls inject input through existing consumers; diagnostics never own gameplay commands.
//! `ScreenshotRequest` and `DebugHeightsRequest` stay registered by the client
//! bootstrap as contracts, so their writers work when a plugin is omitted.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::render::render_resource::{CachedPipeline, PipelineCache, PipelineDescriptor};
use kuluu_render::hud::diagnostics::HudDiagnosticsPlugin;
use kuluu_render::hud::dialog::RawEventFrameDiagnosticsPlugin;

use super::{
    camera_trace, debug_heights, dev_diagnostics, entity_list_hud,
    frame_capture::FrameSequenceCapturePlugin, key_drive::KeyDrivePlugin,
    motion_trace::MotionTracePlugin, particle_census, perf_hud, screenshot, target_list_hud,
    AppPhase,
};

/// Every diagnostics plugin. Disable members to omit their instrumentation.
///
/// `RawEventFrameDiagnosticsPlugin` is a member but starts disabled: its raw
/// packet view changes what the player sees. Enable it explicitly to draw
/// undecoded event frames.
pub struct ClientDiagnosticsPlugins;

impl PluginGroup for ClientDiagnosticsPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(super::slash_commands::DiagnosticsCommandsPlugin)
            .add(PerfInstrumentationPlugin)
            .add(DeveloperOverlaysPlugin)
            .add(HudDiagnosticsPlugin::new(OnEnter(AppPhase::InGame)))
            .add(CameraTracePlugin)
            .add(CaptureFacilitiesPlugin)
            .add(MotionTracePlugin)
            .add(FrameSequenceCapturePlugin::from_environment())
            .add(KeyDrivePlugin::from_environment())
            .add(RawEventFrameDiagnosticsPlugin)
            .disable::<RawEventFrameDiagnosticsPlugin>();
        #[cfg(feature = "change-trace")]
        let group = group.add(super::change_trace::ChangeTracePlugin);
        group
    }
}

/// Frame and render-span timing, render diagnostics, asset churn, and the perf HUD.
pub struct PerfInstrumentationPlugin;

impl Plugin for PerfInstrumentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<bevy::render::diagnostic::RenderDiagnosticsPlugin>() {
            app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
        }
        app.init_resource::<perf_hud::PerfMonitor>()
            .init_resource::<perf_hud::AssetChurn>()
            .add_plugins((
                bevy::diagnostic::SystemInformationDiagnosticsPlugin,
                bevy::render::diagnostic::MeshAllocatorDiagnosticPlugin,
                bevy::render::diagnostic::RenderAssetDiagnosticPlugin::<
                    bevy::render::texture::GpuImage,
                >::new(" images"),
            ));
        // Ungated: fires ~15s in regardless of app phase so the dump can't be
        // silently skipped if InGame is late (or never) entered.
        app.add_systems(Update, perf_hud::dump_render_diagnostics);
        app.add_systems(
            Update,
            perf_hud::track_asset_churn
                .before(perf_hud::update_perf_monitor)
                .run_if(in_state(AppPhase::InGame)),
        );
        app.add_systems(OnEnter(AppPhase::InGame), perf_hud::spawn_perf_hud);
        app.add_systems(OnExit(AppPhase::InGame), reset_perf_session);
        app.add_systems(
            First,
            perf_hud::mark_frame_start.run_if(in_state(AppPhase::InGame)),
        );
        app.add_systems(
            PostUpdate,
            perf_hud::mark_frame_end.run_if(in_state(AppPhase::InGame)),
        );
        app.add_systems(
            Last,
            perf_hud::mark_last_end.run_if(in_state(AppPhase::InGame)),
        );
        app.add_systems(
            Update,
            (
                perf_hud::update_perf_monitor,
                perf_hud::update_perf_graph,
                dev_diagnostics::update_summary,
            )
                .chain()
                .run_if(in_state(AppPhase::InGame)),
        );
        app.add_systems(
            Update,
            perf_hud::apply_perf_visibility.run_if(in_state(AppPhase::InGame)),
        );
        app.add_systems(
            PreUpdate,
            perf_hud::scroll_perf_panel
                .after(bevy::ui::UiSystems::Focus)
                .after(kuluu_render::mouse::collect_mouse_system)
                .before(kuluu_render::mouse::wheel_zoom_accumulate_system)
                .run_if(in_state(AppPhase::InGame)),
        );

        if std::env::var_os("FFXI_GPU_TIMING").is_some() || perf_hud::trace_frames_enabled() {
            if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
                render_app.add_systems(bevy::render::ExtractSchedule, log_pipeline_compiles);
            }
        }

        // Bevy's default holds an unfocused window to 60 Hz. This lets frame-rate
        // trials above 60 run without taking keyboard focus from the user.
        if std::env::var_os("KULUU_UNFOCUSED_CONTINUOUS").is_some() {
            use bevy::winit::{UpdateMode, WinitSettings};
            app.insert_resource(WinitSettings {
                focused_mode: UpdateMode::Continuous,
                unfocused_mode: UpdateMode::Continuous,
            });
        }

        if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
            use bevy::render::{Render, RenderSystems};
            render_app.init_resource::<RenderSpanStamp>();
            render_app.add_systems(bevy::render::ExtractSchedule, stamp_render_begin);
            render_app.add_systems(
                Render,
                (
                    // rprep sub-span fences (order confirmed by bevy_render's
                    // configure_sets chain: ExtractCommands → PrepareAssets/
                    // PrepareMeshes → CreateViews → Specialize → PrepareViews →
                    // Queue → PhaseSort → Prepare).
                    stamp_rprep_span::<0>
                        .after(RenderSystems::ExtractCommands)
                        .before(RenderSystems::PrepareAssets)
                        .before(RenderSystems::PrepareMeshes),
                    stamp_rprep_span::<1>
                        .after(RenderSystems::PrepareAssets)
                        .after(RenderSystems::PrepareMeshes)
                        .before(RenderSystems::CreateViews),
                    stamp_rprep_span::<2>
                        .after(RenderSystems::PrepareViews)
                        .before(RenderSystems::Queue),
                    stamp_rprep_span::<3>
                        .after(RenderSystems::PhaseSort)
                        .before(RenderSystems::Prepare),
                    stamp_render_prep_done
                        .after(RenderSystems::Prepare)
                        .before(RenderSystems::Render),
                    stamp_render_graph_done
                        .after(RenderSystems::Render)
                        .before(RenderSystems::Cleanup),
                    log_new_pipelines
                        .after(stamp_render_graph_done)
                        .before(RenderSystems::Cleanup),
                    stamp_render_total
                        .in_set(RenderSystems::PostCleanup)
                        .after(RenderSystems::Cleanup),
                ),
            );
        }
    }
}

/// The perf HUD entities leave with InGameEntity; the measurements must not
/// carry into the next session.
fn reset_perf_session(
    mut perf: ResMut<perf_hud::PerfMonitor>,
    mut churn: ResMut<perf_hud::AssetChurn>,
) {
    *perf = default();
    *churn = default();
}

/// Target-list and entity-list developer panels.
pub struct DeveloperOverlaysPlugin;

impl Plugin for DeveloperOverlaysPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<entity_list_hud::EntityListScroll>()
            .add_systems(
                OnEnter(AppPhase::InGame),
                (
                    target_list_hud::spawn_target_list_hud,
                    entity_list_hud::spawn_entity_list_hud,
                ),
            )
            .add_systems(
                Update,
                (
                    target_list_hud::update_target_list_hud,
                    entity_list_hud::update_entity_list_hud,
                )
                    .chain()
                    .after(dev_diagnostics::update_summary)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                (
                    target_list_hud::apply_target_list_visibility,
                    entity_list_hud::apply_entity_list_visibility,
                    entity_list_hud::entity_list_wheel_system,
                )
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// Per-frame camera trace output, enabled by its environment switch.
pub struct CameraTracePlugin;

impl Plugin for CameraTracePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Last,
            camera_trace::report
                .run_if(camera_trace::enabled)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Screenshot and height-probe request consumers.
pub struct CaptureFacilitiesPlugin;

impl Plugin for CaptureFacilitiesPlugin {
    fn build(&self, app: &mut App) {
        screenshot::configure_provenance(app);
        app.add_systems(
            Update,
            (
                debug_heights::trigger_debug_heights_from_socket,
                debug_heights::process_debug_heights,
            )
                .chain()
                .run_if(in_state(AppPhase::InGame)),
        );
        // Not gated on InGame: a census outside the game answers with no generators
        // instead of leaving the socket waiting for its timeout.
        app.add_systems(Update, particle_census::answer_particle_census_from_socket);
        app.init_resource::<screenshot::OccludedCapture>()
            .add_systems(
                Update,
                (
                    screenshot::trigger_screenshot_from_socket,
                    screenshot::track_window_occlusion,
                    screenshot::process_screenshot_requests,
                )
                    .chain(),
            );
    }
}

// RenderDiagnosticsPlugin only records elapsed_gpu render-graph spans when the
// device has wgpu timestamp queries, so without this the perf HUD can only show
// CPU encode time and a frame spike's GPU cost is invisible. Gated by env var
// because requesting a feature the adapter lacks aborts device creation.
// Metal recompiles a shader on first draw of each pipeline variant, on the render thread, invisible
// to the perf HUD's pass timings. Logging when new pipelines reach Ok lets those timestamps be
// correlated against `perf: frame spike` lines to confirm/deny first-use compilation as the cause.
fn log_pipeline_compiles(
    cache: Res<bevy::render::render_resource::PipelineCache>,
    mut logged: Local<std::collections::HashSet<usize>>,
) {
    use bevy::render::render_resource::CachedPipelineState;
    let fresh: Vec<_> = cache
        .pipelines()
        .enumerate()
        .filter(|(i, p)| matches!(p.state, CachedPipelineState::Ok(_)) && !logged.contains(i))
        .collect();
    for (i, pipeline) in &fresh {
        logged.insert(*i);
        warn!(target: "perf", "pipeline #{i} {}", describe_pipeline(&pipeline.descriptor));
    }
    if !fresh.is_empty() {
        warn!(target: "perf", "pipeline: +{} compiled (total {})", fresh.len(), logged.len());
    }
}

/// One line naming what sets a render pipeline apart: label, vertex shader,
/// shader defs, colour blend and depth state.
fn describe_pipeline(descriptor: &bevy::render::render_resource::PipelineDescriptor) -> String {
    use bevy::render::render_resource::PipelineDescriptor;
    let PipelineDescriptor::RenderPipelineDescriptor(render) = descriptor else {
        return "compute or mesh".to_string();
    };
    let shader = render
        .vertex
        .shader
        .path()
        .map(ToString::to_string)
        .unwrap_or_default();
    let fragment = render.fragment.as_ref();
    let blend: Vec<_> = fragment
        .map(|f| f.targets.iter().flatten().map(|t| t.blend).collect())
        .unwrap_or_default();
    format!(
        "{:?} [{shader}] vdefs={:?} fdefs={:?} blend={blend:?} depth={:?} cull={:?} samples={}",
        render.label.as_deref().unwrap_or(""),
        render.vertex.shader_defs,
        fragment.map(|f| &f.shader_defs),
        render
            .depth_stencil
            .as_ref()
            .map(|d| (d.depth_write_enabled, d.depth_compare)),
        render.primitive.cull_mode,
        render.multisample.count,
    )
}

// The perf HUD's cpu/late marks stop at the main app's Last schedule; these three fences split the
// remaining render-sub-app time into prep (extract→pre-graph, includes swapchain acquire), graph
// (encode+submit+present), and total (through PostCleanup; total−prep−graph ≈ framepace sleep,
// which bevy_framepace runs in RenderSystems::Cleanup).
#[derive(Resource, Default)]
struct RenderSpanStamp {
    begin: Option<std::time::Instant>,
    prep_done: Option<std::time::Instant>,
    /// Rolling mark for the rprep sub-span fences (xtr/ast/vws/que/prp).
    last: Option<std::time::Instant>,
}

fn stamp_render_begin(mut s: ResMut<RenderSpanStamp>) {
    let now = std::time::Instant::now();
    s.begin = Some(now);
    s.prep_done = None;
    s.last = Some(now);
}

/// Fence between two RenderSystems sets: attributes time since the previous
/// mark to rprep sub-span `I` (labels in `perf_probe::RPREP_SPAN_LABELS`).
fn stamp_rprep_span<const I: usize>(mut s: ResMut<RenderSpanStamp>) {
    let now = std::time::Instant::now();
    if let Some(last) = s.last {
        kuluu_render::perf_probe::note_rprep_span(I, now - last);
    }
    s.last = Some(now);
}

fn stamp_render_prep_done(mut s: ResMut<RenderSpanStamp>) {
    if let Some(begin) = s.begin {
        let now = std::time::Instant::now();
        kuluu_render::perf_probe::note_render_prep(now - begin);
        if let Some(last) = s.last {
            // Final rprep sub-span: the Prepare set itself.
            kuluu_render::perf_probe::note_rprep_span(4, now - last);
        }
        s.prep_done = Some(now);
        s.last = Some(now);
    }
}

fn stamp_render_graph_done(s: Res<RenderSpanStamp>) {
    if let Some(prep_done) = s.prep_done {
        kuluu_render::perf_probe::note_render_graph(prep_done.elapsed());
    }
}

/// Names the pipelines the cache took on this frame. Bevy creates them synchronously on macOS,
/// inside the render-graph span, so a frame spike there can be matched to the pipelines it built.
fn log_new_pipelines(cache: Option<Res<PipelineCache>>, mut seen: Local<usize>) {
    let Some(cache) = cache else {
        return;
    };
    let added: Vec<String> = cache.pipelines().skip(*seen).map(pipeline_name).collect();
    if added.is_empty() {
        return;
    }
    *seen += added.len();
    tracing::info!(
        target: "perf",
        "pipelines added {} (total {}): {}",
        added.len(),
        *seen,
        added.join(", ")
    );
}

/// The pipeline's label, and its fragment shader's asset path where it has one, which tells the
/// material families apart under the shared mesh pipeline labels.
fn pipeline_name(pipeline: &CachedPipeline) -> String {
    let (label, shader) = match &pipeline.descriptor {
        PipelineDescriptor::RenderPipelineDescriptor(d) => {
            (&d.label, d.fragment.as_ref().and_then(|f| f.shader.path()))
        }
        PipelineDescriptor::ComputePipelineDescriptor(d) => (&d.label, d.shader.path()),
        PipelineDescriptor::MeshPipelineDescriptor(d) => (&d.label, None),
    };
    let label = label.as_deref().unwrap_or("unlabelled");
    match shader {
        Some(path) => format!("{label} [{path}]"),
        None => label.to_string(),
    }
}

fn stamp_render_total(s: Res<RenderSpanStamp>) {
    if let Some(begin) = s.begin {
        kuluu_render::perf_probe::note_render_total(begin.elapsed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipeline_with_no_shader_path_is_named_by_its_label() {
        use bevy::render::render_resource::{CachedPipelineState, RenderPipelineDescriptor};
        let pipeline = CachedPipeline {
            descriptor: PipelineDescriptor::RenderPipelineDescriptor(Box::new(
                RenderPipelineDescriptor {
                    label: Some("opaque_mesh_pipeline".into()),
                    ..default()
                },
            )),
            state: CachedPipelineState::Queued,
        };
        assert_eq!(pipeline_name(&pipeline), "opaque_mesh_pipeline");
    }

    #[test]
    fn group_selects_each_diagnostic_independently() {
        let all = ClientDiagnosticsPlugins.build();
        assert!(all.enabled::<PerfInstrumentationPlugin>());
        assert!(all.enabled::<DeveloperOverlaysPlugin>());
        assert!(all.enabled::<HudDiagnosticsPlugin>());
        let without_dev_hud = ClientDiagnosticsPlugins
            .build()
            .disable::<HudDiagnosticsPlugin>();
        assert!(!without_dev_hud.enabled::<HudDiagnosticsPlugin>());
        assert!(without_dev_hud.enabled::<DeveloperOverlaysPlugin>());
        assert!(all.enabled::<CameraTracePlugin>());
        assert!(all.enabled::<CaptureFacilitiesPlugin>());
        assert!(all.enabled::<MotionTracePlugin>());
        assert!(all.enabled::<FrameSequenceCapturePlugin>());
        assert!(all.enabled::<KeyDrivePlugin>());
        assert!(!all.enabled::<RawEventFrameDiagnosticsPlugin>());
        assert!(ClientDiagnosticsPlugins
            .build()
            .enable::<RawEventFrameDiagnosticsPlugin>()
            .enabled::<RawEventFrameDiagnosticsPlugin>());

        let without_key_drive = ClientDiagnosticsPlugins.build().disable::<KeyDrivePlugin>();
        assert!(!without_key_drive.enabled::<KeyDrivePlugin>());
        assert!(without_key_drive.enabled::<CaptureFacilitiesPlugin>());

        let without_sequence = ClientDiagnosticsPlugins
            .build()
            .disable::<FrameSequenceCapturePlugin>();
        assert!(!without_sequence.enabled::<FrameSequenceCapturePlugin>());
        assert!(without_sequence.enabled::<CaptureFacilitiesPlugin>());

        let without_single_capture = ClientDiagnosticsPlugins
            .build()
            .disable::<CaptureFacilitiesPlugin>();
        assert!(!without_single_capture.enabled::<CaptureFacilitiesPlugin>());
        assert!(without_single_capture.enabled::<FrameSequenceCapturePlugin>());

        let without_capture = ClientDiagnosticsPlugins
            .build()
            .disable::<CaptureFacilitiesPlugin>()
            .disable::<FrameSequenceCapturePlugin>();
        assert!(!without_capture.enabled::<CaptureFacilitiesPlugin>());
        assert!(!without_capture.enabled::<FrameSequenceCapturePlugin>());
        assert!(without_capture.enabled::<PerfInstrumentationPlugin>());
        assert!(without_capture.enabled::<DeveloperOverlaysPlugin>());
        assert!(without_capture.enabled::<CameraTracePlugin>());
    }

    /// With every diagnostic omitted, the bootstrap request contracts still accept
    /// writes, and nothing consumes them.
    #[test]
    fn omitted_diagnostics_leave_request_writers_usable() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_message::<debug_heights::DebugHeightsRequest>()
            .add_message::<screenshot::ScreenshotRequest>()
            .add_plugins(
                ClientDiagnosticsPlugins
                    .build()
                    .disable::<PerfInstrumentationPlugin>()
                    .disable::<DeveloperOverlaysPlugin>()
                    .disable::<HudDiagnosticsPlugin>()
                    .disable::<CameraTracePlugin>()
                    .disable::<CaptureFacilitiesPlugin>()
                    .disable::<FrameSequenceCapturePlugin>()
                    .disable::<KeyDrivePlugin>(),
            )
            .add_systems(
                Update,
                |mut shots: MessageWriter<screenshot::ScreenshotRequest>,
                 mut heights: MessageWriter<debug_heights::DebugHeightsRequest>| {
                    shots.write(screenshot::ScreenshotRequest::user_requested(
                        "unused.png".into(),
                    ));
                    shots.write(screenshot::ScreenshotRequest::automation(
                        "unused-quiet.png".into(),
                    ));
                    heights.write(debug_heights::DebugHeightsRequest);
                },
            );
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        assert!(!app
            .world()
            .contains_resource::<super::super::key_drive::KeyDriveQueue>());
        assert!(app
            .world()
            .get_resource::<perf_hud::PerfMonitor>()
            .is_none());
        assert!(app
            .world()
            .get_resource::<entity_list_hud::EntityListScroll>()
            .is_none());
        assert!(app
            .world()
            .get_resource::<screenshot::OccludedCapture>()
            .is_none());
        assert_eq!(
            app.world()
                .resource::<Messages<screenshot::ScreenshotRequest>>()
                .len(),
            2
        );
        let messages = app
            .world()
            .resource::<Messages<screenshot::ScreenshotRequest>>();
        let mut cursor = messages.get_cursor();
        let policies: Vec<_> = cursor
            .read(messages)
            .map(|request| request.feedback)
            .collect();
        assert_eq!(
            policies,
            [
                screenshot::ScreenshotFeedback::NotifyUser,
                screenshot::ScreenshotFeedback::Quiet
            ]
        );
    }
}
