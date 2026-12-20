//! The shot dissolve of event camera routines.
//!
//! A scheduler stage [`ffxi_dat::scheduler::StageKind::ShotDissolve`] holds the frame on
//! screen and draws it over the frames that follow, its alpha falling linearly from 1 to 0
//! over the stage's duration. Every camera routine of the event camera DAT opens its shot
//! with one, so the reference dissolves from one shot to the next instead of cutting.
//!
//! Reference rule, from FFXiMain.dll 30261102_0: the stage handler (VA 0x10058C72) replaces
//! a running dissolve and starts with progress 1. Each frame the task subtracts the frame
//! step from its remaining life and ends at zero, else sets progress to remaining over total
//! (VA 0x1005FFD0). The draw (VA 0x100131CE) gives the held frame a vertex alpha of
//! `progress * 255`. The paired csid 758 trial showed both shots and two copies of the
//! player's name in one frame, with one chat log over them. So the held frame includes the
//! names and excludes the interface.
//!
//! Kuluu holds the previous frame while an event runs: the pass copies each finished frame
//! until a dissolve starts. The copy is frozen while the dissolve draws, so the held frame is
//! the last frame of the outgoing shot whichever frame the camera cut lands on. Retail holds
//! a half-size copy; Kuluu holds a full-size one.
//!
//! Events and launcher scenes select their own camera and clock. The pass holds frames
//! only for the selected camera while one of those owners is active.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::cutscene::{CutsceneMode, CutsceneSet};
use ffxi_dat::scheduler::{Scheduler, StageKind};
use ffxi_event::{FourCc, SCHEDULER_FADE_DAT_ID};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_effects::cutscene_camera::CutsceneCameraTasks;
use kuluu_render_effects::scheduler_runtime::{SchedulerStageEvent, ROUTINE_FPS};
use kuluu_snapshot::{CutsceneCue, ViewerEvent};

/// A scene camera supplies dissolve progress from its scheduler clock.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SceneCameraDissolve {
    pub camera: Entity,
    pub alpha: f32,
    pub feedback_alpha: f32,
}

/// The running dissolve, in seconds of the routine clock.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct ShotDissolve {
    run: Option<DissolveRun>,
    /// Seconds left in which the pass keeps its held frame instead of copying new ones.
    freeze_secs: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DissolveRun {
    remaining_secs: f32,
    total_secs: f32,
}

impl ShotDissolve {
    /// Starts a dissolve of `duration_frames` routine frames, replacing a running one.
    /// A zero-frame dissolve draws nothing.
    pub fn start(&mut self, duration_frames: u16) {
        if duration_frames == 0 {
            self.run = None;
            return;
        }
        let total_secs = duration_frames as f32 / ROUTINE_FPS;
        self.run = Some(DissolveRun {
            remaining_secs: total_secs,
            total_secs,
        });
    }

    /// Keeps the held frame as it is for the next `secs` seconds. A camera cut calls it, so
    /// the frames the new shot draws before its dissolve stage arrives never replace the
    /// outgoing shot's last frame.
    pub fn freeze(&mut self, secs: f32) {
        self.freeze_secs = self.freeze_secs.max(secs);
    }

    /// Whether the pass keeps its held frame this frame.
    pub fn is_frozen(&self) -> bool {
        self.freeze_secs > 0.0
    }

    pub fn tick(&mut self, dt: f32) {
        self.freeze_secs = (self.freeze_secs - dt).max(0.0);
        let Some(run) = self.run.as_mut() else {
            return;
        };
        run.remaining_secs -= dt;
        if run.remaining_secs <= 0.0 {
            self.run = None;
        }
    }

    pub fn clear(&mut self) {
        self.run = None;
        self.freeze_secs = 0.0;
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// The held frame's alpha over the current frame: 1 when the dissolve starts, 0 when
    /// none runs.
    pub fn alpha(&self) -> f32 {
        self.run.map_or(0.0, |run| {
            (run.remaining_secs / run.total_secs).clamp(0.0, 1.0)
        })
    }
}

/// Ticks before it starts, so a dissolve draws its first frame at alpha 1.
fn tick_shot_dissolve(
    time: Res<Time>,
    mode: Option<Res<CutsceneMode>>,
    mut dissolve: ResMut<ShotDissolve>,
) {
    if !mode.is_some_and(|mode| mode.active) {
        if dissolve.is_running() || dissolve.is_frozen() {
            dissolve.clear();
        }
        return;
    }
    if dissolve.is_running() || dissolve.is_frozen() {
        dissolve.tick(time.delta_secs());
    }
}

/// How long a camera cut holds the outgoing frame while it waits for its dissolve stage. The
/// stage of a cs 15 cut starts in the cut's own event pass, a few frames at most after the route.
const CUT_FREEZE_SECS: f32 = 0.5;

/// Freezes the held frame when a camera route starts. The route and the dissolve stage of one
/// cut start in the same event pass, and the shot they cut to can draw before the stage
/// arrives. Without the freeze the pass would copy that frame and dissolve from the new shot.
/// Runs in `Last`, after the cut's camera and cue systems and before the frame is extracted.
fn freeze_on_camera_cut(
    mode: Option<Res<CutsceneMode>>,
    tasks: Option<Res<CutsceneCameraTasks>>,
    mut seen: Local<u32>,
    mut dissolve: ResMut<ShotDissolve>,
) {
    let Some(tasks) = tasks else {
        return;
    };
    let serial = tasks.route_serial();
    if std::mem::replace(&mut *seen, serial) != serial && mode.is_some_and(|mode| mode.active) {
        dissolve.freeze(CUT_FREEZE_SECS);
    }
}

/// The `ShotDissolve` stage of each routine of the event scheduler DAT (`SCHEDULER_FADE_DAT_ID`).
/// The routine `ovl1` of the cs 15 close is one: an event starts it by a 0x45 cue, which names no
/// camera route, so no stage event comes from a running scheduler.
#[derive(Resource, Debug, Default)]
pub struct ShotDissolvePrograms {
    by_tag: HashMap<FourCc, (u32, u16)>,
}

impl ShotDissolvePrograms {
    /// The start frame and duration in frames of the routine's dissolve.
    pub fn get(&self, tag: FourCc) -> Option<(u32, u16)> {
        self.by_tag.get(&tag).copied()
    }
}

/// Every routine of an already-read event scheduler DAT body that stages a shot dissolve.
pub fn shot_dissolves_in(dat: &[u8]) -> Vec<(FourCc, (u32, u16))> {
    ffxi_dat::walk(dat)
        .flatten()
        .filter(|chunk| chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8)
        .filter_map(|chunk| {
            let routine = Scheduler::parse(chunk.name, chunk.data).ok()?;
            let timed = routine
                .stages
                .iter()
                .find(|t| t.stage.kind == StageKind::ShotDissolve)?;
            Some((chunk.name, (timed.frame, timed.stage.duration_u16())))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn load_shot_dissolve_programs(
    root: Res<kuluu_render_effects::cutscene_control::CutsceneFadeDatRoot>,
    mut programs: ResMut<ShotDissolvePrograms>,
) {
    *programs = ShotDissolvePrograms::default();
    let Some(root) = root.0.as_ref() else {
        return;
    };
    let bytes = root
        .resolve(SCHEDULER_FADE_DAT_ID)
        .ok()
        .and_then(|location| std::fs::read(location.path_under(root)).ok());
    let Some(bytes) = bytes else {
        warn!("shot dissolve: event scheduler DAT {SCHEDULER_FADE_DAT_ID} is unreadable");
        return;
    };
    programs.by_tag.extend(shot_dissolves_in(&bytes));
}

/// Starts the dissolve of an event cue that names a routine of the event scheduler DAT. A
/// dissolve at frame 0 starts with the cue; the cs 15 close cues `ovl1` in the pass that cues
/// the camera route of its next shot.
fn start_cued_shot_dissolves(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    programs: Res<ShotDissolvePrograms>,
    mode: Option<Res<CutsceneMode>>,
    mut dissolve: ResMut<ShotDissolve>,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let active = mode.is_some_and(|mode| mode.active);
    for g in (*cursor).max(first)..total {
        let ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler { dat_id, tag, .. },
        } = events.recent[(g - first) as usize]
        else {
            continue;
        };
        if dat_id != SCHEDULER_FADE_DAT_ID || !active {
            continue;
        }
        if let Some((0, frames)) = programs.get(tag) {
            dissolve.start(frames);
        }
    }
    *cursor = total;
}

fn start_shot_dissolves(
    mut stages: MessageReader<SchedulerStageEvent>,
    mode: Option<Res<CutsceneMode>>,
    mut dissolve: ResMut<ShotDissolve>,
) {
    let active = mode.is_some_and(|mode| mode.active);
    for event in stages.read() {
        if event.stage.stage.kind != StageKind::ShotDissolve {
            continue;
        }
        if !active {
            // Only an event holds frames, so there is nothing to dissolve from.
            debug!(
                routine = %String::from_utf8_lossy(&event.scheduler),
                "shot dissolve outside an event; ignored"
            );
            continue;
        }
        dissolve.start(event.stage.stage.duration_u16());
    }
}

/// Starts dissolves from scheduler stages and draws them over the processed frame, below
/// the interface. Event completion does not depend on it.
pub struct ShotDissolvePlugin;

impl Plugin for ShotDissolvePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShotDissolve>()
            .init_resource::<ShotDissolvePrograms>()
            .add_message::<SchedulerStageEvent>()
            .add_systems(
                Update,
                (
                    tick_shot_dissolve,
                    start_shot_dissolves,
                    start_cued_shot_dissolves.run_if(resource_exists::<EventLog>),
                )
                    .chain()
                    .in_set(CutsceneSet::Presentation),
            )
            .add_systems(Last, freeze_on_camera_cut);
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.add_systems(
                Update,
                load_shot_dissolve_programs.run_if(
                    resource_exists_and_changed::<
                        kuluu_render_effects::cutscene_control::CutsceneFadeDatRoot,
                    >,
                ),
            );
            render::build(app);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod render {
    use bevy::asset::{embedded_asset, AssetServer};
    use bevy::core_pipeline::Core3d;
    use bevy::prelude::*;
    use bevy::render::render_resource::{
        binding_types::{texture_2d, uniform_buffer},
        BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent,
        BlendFactor, BlendOperation, BlendState, CachedRenderPipelineId, ColorTargetState,
        ColorWrites, Extent3d, FragmentState, LoadOp, MultisampleState, Operations, PipelineCache,
        PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
        ShaderStages, ShaderType, StoreOp, Texture, TextureDescriptor, TextureDimension,
        TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
        UniformBuffer, VertexState,
    };
    use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
    use bevy::render::view::{ExtractedView, ViewTarget};
    use bevy::render::{Extract, RenderApp, RenderStartup};

    use super::{SceneCameraDissolve, ShotDissolve};
    use crate::camera::OperatorCamera;
    use crate::cutscene::CutsceneMode;
    use kuluu_render_core::processed_frame_order::{
        configure_processed_frame_order, ProcessedFramePass,
    };

    /// Headless apps have no render app, and no asset registry for the shader either.
    pub(super) fn build(app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "shot_dissolve.wesl");
        let render_app = app.sub_app_mut(RenderApp);
        render_app
            .init_resource::<DissolvePassData>()
            .add_systems(ExtractSchedule, extract_shot_dissolve)
            .add_systems(RenderStartup, init_shot_dissolve_gpu)
            .add_systems(
                Core3d,
                draw_shot_dissolve.in_set(ProcessedFramePass::ShotDissolve),
            );
        configure_processed_frame_order(render_app);
    }

    #[derive(Clone, Copy, Default, ShaderType)]
    struct DissolveUniform {
        alpha: Vec4,
    }

    /// Render-world copy of this frame's dissolve state.
    #[derive(Resource, Default)]
    struct DissolvePassData {
        operator_cam: Option<Entity>,
        /// An event runs, so finished frames are held for a dissolve.
        hold_frames: bool,
        alpha: f32,
        feedback_alpha: f32,
        /// A camera cut keeps the held frame: no copy of the new shot replaces it.
        freeze_copy: bool,
    }

    fn extract_shot_dissolve(
        mut data: ResMut<DissolvePassData>,
        dissolve: Extract<Option<Res<ShotDissolve>>>,
        mode: Extract<Option<Res<CutsceneMode>>>,
        operator_cameras: Extract<Query<Entity, With<OperatorCamera>>>,
        scene: Extract<Option<Res<SceneCameraDissolve>>>,
    ) {
        if let Some(scene) = scene.as_ref() {
            data.operator_cam = Some(scene.camera);
            data.hold_frames = true;
            data.alpha = scene.alpha;
            data.feedback_alpha = scene.feedback_alpha;
            data.freeze_copy = false;
            return;
        }
        data.feedback_alpha = 0.0;
        data.operator_cam = operator_cameras.iter().next();
        data.hold_frames = mode.as_ref().is_some_and(|mode| mode.active);
        data.alpha = dissolve.as_ref().map_or(0.0, |dissolve| dissolve.alpha());
        data.freeze_copy = dissolve
            .as_ref()
            .is_some_and(|dissolve| dissolve.is_frozen());
    }

    #[derive(Resource)]
    struct DissolvePassGpu {
        shader: Handle<Shader>,
        bgl: BindGroupLayoutDescriptor,
        uniform: UniformBuffer<DissolveUniform>,
        feedback_uniform: UniformBuffer<DissolveUniform>,
        feedback: Option<TextureView>,
        held: Option<(Texture, TextureView)>,
        held_key: Option<(Entity, u32, u32, TextureFormat)>,
        /// The held texture contains a finished frame of the current view size.
        held_valid: bool,
        /// The copy and blend pipelines for the view format they were queued for.
        pipelines: Option<(
            TextureFormat,
            (CachedRenderPipelineId, CachedRenderPipelineId),
        )>,
    }

    impl DissolvePassGpu {
        /// Keeps the held texture at the view's size and format. A rebuilt texture holds
        /// no frame yet.
        fn ensure_held(
            &mut self,
            device: &RenderDevice,
            camera: Entity,
            size: Extent3d,
            format: TextureFormat,
        ) {
            let key = (camera, size.width, size.height, format);
            if self.held_key == Some(key) && self.held.is_some() {
                return;
            }
            if let Some((old, _)) = self.held.take() {
                old.destroy();
            }
            self.feedback = None;
            let texture = history_texture(device, size, format);
            let view = texture.create_view(&TextureViewDescriptor::default());
            self.held = Some((texture, view));
            self.held_key = Some(key);
            self.held_valid = false;
        }

        fn release_held(&mut self) {
            self.feedback = None;
            if let Some((old, _)) = self.held.take() {
                old.destroy();
            }
            self.held_key = None;
            self.held_valid = false;
        }
    }

    fn history_texture(device: &RenderDevice, size: Extent3d, format: TextureFormat) -> Texture {
        device.create_texture(&TextureDescriptor {
            label: Some("shot_dissolve_held"),
            size: Extent3d {
                width: size.width.max(1),
                height: size.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    }

    fn init_shot_dissolve_gpu(mut commands: Commands, asset_server: Res<AssetServer>) {
        commands.insert_resource(DissolvePassGpu {
            shader: asset_server.load("embedded://kuluu_render_world/shot_dissolve.wesl"),
            bgl: BindGroupLayoutDescriptor::new(
                "shot_dissolve_bgl",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (
                        texture_2d(TextureSampleType::Float { filterable: false }),
                        uniform_buffer::<DissolveUniform>(false),
                    ),
                ),
            ),
            uniform: UniformBuffer::default(),
            feedback_uniform: UniformBuffer::default(),
            feedback: None,
            held: None,
            held_key: None,
            held_valid: false,
            pipelines: None,
        });
    }

    fn pipeline_descriptor(
        gpu: &DissolvePassGpu,
        format: TextureFormat,
        blend: bool,
    ) -> RenderPipelineDescriptor {
        let (label, entry_point, blend) = if blend {
            (
                "shot_dissolve_blend",
                "fs_blend",
                Some(BlendState {
                    color: BlendComponent {
                        operation: BlendOperation::Add,
                        src_factor: BlendFactor::SrcAlpha,
                        dst_factor: BlendFactor::OneMinusSrcAlpha,
                    },
                    alpha: BlendComponent {
                        operation: BlendOperation::Add,
                        src_factor: BlendFactor::Zero,
                        dst_factor: BlendFactor::One,
                    },
                }),
            )
        } else {
            ("shot_dissolve_copy", "fs_copy", None)
        };
        RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![gpu.bgl.clone()],
            vertex: VertexState {
                shader: gpu.shader.clone(),
                entry_point: Some("vs".into()),
                ..Default::default()
            },
            fragment: Some(FragmentState {
                constants: Default::default(),
                shader: gpu.shader.clone(),
                entry_point: Some(entry_point.into()),
                shader_defs: Vec::new(),
                targets: vec![Some(ColorTargetState {
                    format,
                    blend,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            immediate_size: 0,
            zero_initialize_workgroup_memory: true,
        }
    }

    /// Core3d sub-schedule (per camera run), gated to the operator camera's primary view.
    /// While a dissolve runs it draws the held frame over this one and leaves the held
    /// frame alone; otherwise, during an event, it copies this frame into the held texture.
    fn draw_shot_dissolve(
        view: ViewQuery<(&ExtractedView, &ViewTarget)>,
        data: Res<DissolvePassData>,
        mut gpu: ResMut<DissolvePassGpu>,
        device: Res<RenderDevice>,
        queue: Res<RenderQueue>,
        pipeline_cache: Res<PipelineCache>,
        mut ctx: RenderContext,
    ) {
        let (ev, target) = view.into_inner();
        let Some(operator_cam) = data.operator_cam else {
            gpu.release_held();
            return;
        };
        if ev.retained_view_entity.main_entity.id() != operator_cam
            || ev.retained_view_entity.subview_index != 0
        {
            return;
        }
        let blending = data.alpha > 0.0;
        if !data.hold_frames && !blending {
            gpu.release_held();
            return;
        }

        let format = target.main_texture_format();
        gpu.ensure_held(&device, operator_cam, target.main_texture().size(), format);
        if gpu.pipelines.is_none_or(|(f, _)| f != format) {
            let copy_id =
                pipeline_cache.queue_render_pipeline(pipeline_descriptor(&gpu, format, false));
            let blend_id =
                pipeline_cache.queue_render_pipeline(pipeline_descriptor(&gpu, format, true));
            gpu.pipelines = Some((format, (copy_id, blend_id)));
        }
        let (_, (copy_id, blend_id)) = gpu.pipelines.expect("set above");
        let (Some(copy_pipeline), Some(blend_pipeline)) = (
            pipeline_cache.get_render_pipeline(copy_id),
            pipeline_cache.get_render_pipeline(blend_id),
        ) else {
            return;
        };

        let feedback_active = data.feedback_alpha > 0.0;
        let previous_feedback = gpu.feedback.clone();
        if feedback_active {
            if previous_feedback.is_none() {
                let texture = history_texture(&device, target.main_texture().size(), format);
                gpu.feedback = Some(texture.create_view(&TextureViewDescriptor::default()));
            }
        } else {
            gpu.feedback = None;
        }
        gpu.uniform.set(DissolveUniform {
            alpha: Vec4::splat(data.alpha),
        });
        gpu.uniform.write_buffer(&device, &queue);
        if feedback_active {
            gpu.feedback_uniform.set(DissolveUniform {
                alpha: Vec4::splat(data.feedback_alpha),
            });
            gpu.feedback_uniform.write_buffer(&device, &queue);
        }
        let Some(uniform) = gpu.uniform.binding() else {
            return;
        };
        let Some((_, held)) = &gpu.held else {
            return;
        };
        let bgl = pipeline_cache.get_bind_group_layout(&gpu.bgl);
        let mut draw = |source: &TextureView, dest, bind, pipeline, label| {
            let group = device.create_bind_group(
                label,
                &bgl,
                &BindGroupEntries::sequential((source, bind)),
            );
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(dest)],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_render_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        };
        let attachment = |view| RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(Default::default()),
                store: StoreOp::Store,
            },
        };
        if blending && gpu.held_valid {
            draw(
                held,
                target.get_unsampled_color_attachment(),
                uniform.clone(),
                blend_pipeline,
                "shot_dissolve_blend",
            );
        }
        if let Some(feedback) = &gpu.feedback {
            if let (Some(previous), Some(binding)) =
                (&previous_feedback, gpu.feedback_uniform.binding())
            {
                draw(
                    previous,
                    target.get_unsampled_color_attachment(),
                    binding,
                    blend_pipeline,
                    "title_feedback_blend",
                );
            }
            // Feedback retains the composite every frame, including frames inside a shot dissolve.
            draw(
                target.main_texture_view(),
                attachment(feedback),
                uniform.clone(),
                copy_pipeline,
                "title_feedback_copy",
            );
        }
        if !blending && !data.freeze_copy {
            draw(
                target.main_texture_view(),
                attachment(held),
                uniform,
                copy_pipeline,
                "shot_dissolve_copy",
            );
            gpu.held_valid = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutscene::CutsceneMode;
    use bevy::ecs::entity::Entity;
    use ffxi_dat::scheduler::{SchedulerStage, TimedStage};
    use std::time::Duration;

    fn dissolve_stage(duration_frames: u16) -> SchedulerStageEvent {
        let stage = SchedulerStage {
            hand_off_to: None,
            animation_mode: None,
            hand: None,
            stage_words: 2,
            kind: StageKind::ShotDissolve,
            raw_type: ffxi_dat::scheduler::SHOT_DISSOLVE_OPCODE,
            delay_frames: 0,
            duration_frames: duration_frames as i16,
            id: [0; 4],
            max_loops: 0,
            transition_in: 0,
            transition_out: 0,
            random_group: None,
            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
            model_transform: None,
            follow_points: None,
            screen_color: None,
            afterimage: None,
            actor_fade: None,
            idle_transition_time: None,
            flinch_duration: None,
            defend_pose: None,
            model_visibility: None,
            look: None,
            death_motion_file_scope: None,
            actor_rotation: None,
            turn_toward_step_degrees: None,
            spell_effect: None,
            sound_range: None,
            control_flow: None,
            motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            random_gate_bit: None,
        };
        SchedulerStageEvent {
            identity: Default::default(),
            actor: Entity::PLACEHOLDER,
            target: None,
            stage: TimedStage { frame: 0, stage },
            scheduler: *b"lc06",
        }
    }

    fn app(active: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(CutsceneMode {
                active,
                camera_locked: active,
                ..Default::default()
            })
            .add_plugins(ShotDissolvePlugin);
        app.update();
        app
    }

    fn step(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn alpha(app: &App) -> f32 {
        app.world().resource::<ShotDissolve>().alpha()
    }

    #[test]
    fn the_held_frame_fades_out_linearly_over_the_stage_duration() {
        let mut dissolve = ShotDissolve::default();
        dissolve.start(30);
        assert_eq!(dissolve.alpha(), 1.0);
        dissolve.tick(0.125);
        assert!((dissolve.alpha() - 0.75).abs() < 1e-5);
        dissolve.tick(0.25);
        assert!((dissolve.alpha() - 0.25).abs() < 1e-5);
        dissolve.tick(0.125);
        assert!(!dissolve.is_running());
        assert_eq!(dissolve.alpha(), 0.0);
    }

    #[test]
    fn a_new_dissolve_replaces_the_running_one_and_zero_frames_draw_nothing() {
        let mut dissolve = ShotDissolve::default();
        dissolve.start(60);
        dissolve.tick(0.5);
        dissolve.start(15);
        assert_eq!(dissolve.alpha(), 1.0);
        dissolve.start(0);
        assert!(!dissolve.is_running());
    }

    #[test]
    fn a_stage_in_an_event_starts_the_dissolve_at_full_alpha() {
        let mut app = app(true);
        app.world_mut().write_message(dissolve_stage(15));
        step(&mut app, 0.0);
        assert_eq!(alpha(&app), 1.0);
        step(&mut app, 0.125);
        assert!((alpha(&app) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_stage_outside_an_event_starts_nothing() {
        let mut app = app(false);
        app.world_mut().write_message(dissolve_stage(15));
        step(&mut app, 0.0);
        assert!(!app.world().resource::<ShotDissolve>().is_running());
    }

    #[test]
    fn the_event_end_clears_a_running_dissolve() {
        let mut app = app(true);
        app.world_mut().write_message(dissolve_stage(60));
        step(&mut app, 0.0);
        assert!(app.world().resource::<ShotDissolve>().is_running());
        app.world_mut().resource_mut::<CutsceneMode>().active = false;
        step(&mut app, 0.0);
        assert!(!app.world().resource::<ShotDissolve>().is_running());
    }
    fn frozen(app: &App) -> bool {
        app.world().resource::<ShotDissolve>().is_frozen()
    }

    /// cs 15 'Goodbye': the camera route of s038 and the dissolve stage of ovl1 start in one
    /// event pass, and the new shot can draw before the stage arrives. The cut freezes the
    /// held frame, so the stage that arrives a frame later still dissolves from the old shot.
    #[test]
    fn a_camera_cut_freezes_the_held_frame_until_its_dissolve_arrives() {
        let mut app = app(true);
        app.init_resource::<CutsceneCameraTasks>();
        step(&mut app, 0.016);
        assert!(!frozen(&app));

        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .mark_route_started();
        step(&mut app, 0.016);
        assert!(frozen(&app), "the cut's frame never replaces the held one");

        app.world_mut().write_message(dissolve_stage(60));
        step(&mut app, 0.016);
        assert!(frozen(&app));
        assert_eq!(alpha(&app), 1.0);
        step(&mut app, 0.5);
        assert!(!frozen(&app), "the freeze ends after the cut window");
        assert!((alpha(&app) - 0.5).abs() < 0.05);
    }

    #[test]
    fn a_camera_cut_outside_an_event_freezes_nothing() {
        let mut app = app(false);
        app.init_resource::<CutsceneCameraTasks>();
        step(&mut app, 0.016);
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .mark_route_started();
        step(&mut app, 0.016);
        assert!(!frozen(&app));
    }
    fn scheduler_cue(dat_id: u32, tag: FourCc) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id,
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag,
                duration: 0,
            },
        }
    }

    fn cue_app(active: bool) -> App {
        let mut app = app(active);
        app.init_resource::<EventLog>();
        app.world_mut()
            .resource_mut::<ShotDissolvePrograms>()
            .by_tag
            .insert(*b"ovl1", (0, 60));
        app
    }

    /// cs 15 'Goodbye': the 0x45 cue of `ovl1` names the event scheduler DAT, so no scheduler
    /// runs and no stage event arrives. The cue itself starts the dissolve.
    #[test]
    fn an_event_dat_cue_starts_the_dissolve_of_its_routine() {
        let mut app = cue_app(true);
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(scheduler_cue(SCHEDULER_FADE_DAT_ID, *b"ovl1"));
        step(&mut app, 0.0);
        assert_eq!(alpha(&app), 1.0);
        step(&mut app, 1.0);
        assert!(alpha(&app) < 0.05, "the held frame is gone after 1.0 s");
    }

    #[test]
    fn a_cue_of_another_dat_or_outside_an_event_starts_nothing() {
        let mut app = cue_app(true);
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(scheduler_cue(SCHEDULER_FADE_DAT_ID + 1, *b"ovl1"));
        step(&mut app, 0.0);
        assert!(!app.world().resource::<ShotDissolve>().is_running());
        let mut app = cue_app(false);
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(scheduler_cue(SCHEDULER_FADE_DAT_ID, *b"ovl1"));
        step(&mut app, 0.0);
        assert!(!app.world().resource::<ShotDissolve>().is_running());
    }

    /// The event scheduler DAT 30904 routine `ovl1` carries one 60 frame dissolve at frame 0.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with event DAT 30904"]
    fn event_dat_30904_ovl1_is_a_sixty_frame_dissolve() {
        let root =
            ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .expect("open DAT root");
        let location = root.resolve(SCHEDULER_FADE_DAT_ID).expect("resolve 30904");
        let bytes = std::fs::read(location.path_under(&root)).expect("read 30904");
        let programs: HashMap<FourCc, (u32, u16)> = shot_dissolves_in(&bytes).into_iter().collect();
        assert_eq!(programs.get(b"ovl1"), Some(&(0, 60)));
    }
}
