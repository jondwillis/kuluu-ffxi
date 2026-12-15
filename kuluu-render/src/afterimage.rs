//! The afterimage of scheduler stage 0x0E: a ghost trail and radial zoom blur.
//!
//! The stage drives one global state, a colour, a strength A and a zoom f. While A is above
//! zero, the pass draws the previous displayed frame over the scene, tinted by the colour and
//! zoomed about the screen centre, then keeps the result as the next frame's history. The
//! trail follows from that feedback. Event DAT 30904 `blon` turns it on and `blof` off.
//!
//! Reference observation (docs/effect-stage-0x0e-research-implement-9e1d-r18-20261215.json,
//! from FFXiMain.dll 30261102_0 and a live readback of zone 234 event 176):
//! - Drive: a new stage first ends the running drive at its target, then ramps from the
//!   current state. The colour ramps linearly forward and truncates. The zoom is interpolated
//!   in reverse: it jumps near the target, drifts back, then snaps to the target. The state
//!   then latches until the next stage.
//! - Pass: it runs after the scene and the world-space name plates and before the HUD. The
//!   history is drawn with alpha `min(2A, 255) / 255` and colour `RGB / 128`, sampled in the
//!   UV window `[1 - f, f]`. The first frame after a new drive seeds the history.
//!
//! Kuluu choices the record leaves open:
//! - The reference feeds back once per 30 Hz frame. Kuluu scales alpha, tint and zoom by the
//!   frame time, so the trail has the 30 Hz length at any frame rate.
//! - The reset trigger of the reference is unidentified, so a zone change or a disconnect
//!   clears the state.
//! - A ramp toward a target whose blue and red bytes differ starts in the reference from a
//!   swapped red/blue offset. Kuluu ramps from the current colour.

use bevy::prelude::*;

use crate::scheduler_runtime::SchedulerStageEvent;
use crate::snapshot::EventLog;
use ffxi_dat::scheduler::{Afterimage, StageKind};
use kuluu_snapshot::ViewerEvent;

/// Routine frames per second of the drive's duration and step.
const DRIVE_FPS: f32 = 60.0;

/// The reference renders, and so feeds the history back, at this rate.
const REFERENCE_FEEDBACK_HZ: f32 = 30.0;

/// The longest frame the feedback scaling accepts, in reference frames. A hitch longer than
/// this fades the trail as four reference frames would.
const MAX_FEEDBACK_STEPS: f32 = 4.0;

/// The global afterimage state and the drive that moves it.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct AfterimageState {
    current: Afterimage,
    drive: Option<AfterimageDrive>,
    /// Advances on each new drive, so the pass seeds its history on the next frame it draws.
    generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct AfterimageDrive {
    start: Afterimage,
    target: Afterimage,
    total_frames: f32,
    remaining_frames: f32,
}

impl Default for AfterimageState {
    fn default() -> Self {
        Self {
            current: Afterimage::NONE,
            drive: None,
            generation: 0,
        }
    }
}

impl AfterimageState {
    pub fn current(&self) -> Afterimage {
        self.current
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_driving(&self) -> bool {
        self.drive.is_some()
    }

    /// Starts a drive to `target` over `duration_frames` routine frames, already scaled by the
    /// routine's speed. A running drive first ends at its own target. A duration of zero or
    /// less writes the target on the next [`Self::advance`].
    pub fn start(&mut self, target: Afterimage, duration_frames: i16) {
        if let Some(running) = self.drive.take() {
            self.current = running.target;
        }
        let total_frames = f32::from(duration_frames.max(0));
        self.drive = Some(AfterimageDrive {
            start: self.current,
            target,
            total_frames,
            remaining_frames: total_frames,
        });
        self.generation = self.generation.wrapping_add(1);
    }

    /// Steps the drive by `frames` routine frames. The reference steps by 2 at 30 Hz.
    pub fn advance(&mut self, frames: f32) {
        let Some(drive) = self.drive.as_mut() else {
            return;
        };
        drive.remaining_frames -= frames;
        if drive.remaining_frames <= 0.0 {
            self.current = drive.target;
            self.drive = None;
            return;
        }
        let total = f64::from(drive.total_frames);
        let elapsed = total - f64::from(drive.remaining_frames);
        // Multiply before dividing: an exact quotient such as 48 x 10 / 15 must not truncate
        // to 31.
        let channel = |start: u8, target: u8| {
            let delta = f64::from(target) - f64::from(start);
            (f64::from(start) + delta * elapsed / total).clamp(0.0, 255.0) as u8
        };
        let (start, target) = (drive.start, drive.target);
        self.current = Afterimage {
            bgra: std::array::from_fn(|i| channel(start.bgra[i], target.bgra[i])),
            zoom: start.zoom
                + (target.zoom - start.zoom) * drive.remaining_frames / drive.total_frames,
        };
    }

    /// Returns to the state with no afterimage and no drive.
    pub fn clear(&mut self) {
        self.current = Afterimage::NONE;
        self.drive = None;
    }
}

/// The per-frame draw values of an afterimage state, in display (gamma) space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AfterimageBlend {
    /// The history's colour scale per channel, red first.
    pub tint: [f32; 3],
    /// The history's alpha over the scene.
    pub alpha: f32,
    /// The UV at the left and top screen edges. The window spans `span` from there.
    pub window_start: f32,
    pub span: f32,
}

impl AfterimageBlend {
    /// The blend for `state` over a frame of `dt` seconds, or `None` when the pass is off.
    ///
    /// Each value is compounded over the reference frames that `dt` covers. At 30 Hz this is
    /// the reference blend unchanged.
    pub fn of(state: Afterimage, dt: f32) -> Option<Self> {
        let strength = state.strength();
        if strength == 0 {
            return None;
        }
        let steps = (dt * REFERENCE_FEEDBACK_HZ).clamp(0.0, MAX_FEEDBACK_STEPS);
        let alpha = (2.0 * f32::from(strength)).min(255.0) / 255.0;
        let [blue, green, red, _] = state.bgra;
        let unit = f32::from(ffxi_dat::scheduler::SCREEN_COLOR_UNIT);
        let tint = [red, green, blue].map(|c| (f32::from(c) / unit).powf(steps));
        // The window [1 - f, f] spans 2f - 1. A span of zero or less is a fixed or mirrored
        // image, which compounding cannot express, so it is kept per frame.
        let span = 2.0 * state.zoom - 1.0;
        let span = if span > 0.0 { span.powf(steps) } else { span };
        Some(Self {
            tint,
            alpha: 1.0 - (1.0 - alpha).powf(steps),
            window_start: (1.0 - span) / 2.0,
            span,
        })
    }
}

/// Steps before it starts, so a drive's first visible step lands on the frame after its stage.
fn advance_afterimage(time: Res<Time>, mut state: ResMut<AfterimageState>) {
    if state.is_driving() {
        state.advance(time.delta_secs() * DRIVE_FPS);
    }
}

fn start_afterimage_drives(
    mut stages: MessageReader<SchedulerStageEvent>,
    mut state: ResMut<AfterimageState>,
) {
    for event in stages.read() {
        let stage = &event.stage.stage;
        if stage.kind != StageKind::AfterimageDrive {
            continue;
        }
        let Some(target) = stage.afterimage else {
            continue;
        };
        // The record's duration word is signed.
        state.start(target, stage.duration_frames as i16);
    }
}

/// The state outlives its routine and event. A zone change or disconnect is the reset until
/// the reference's own reset trigger is identified.
fn clear_afterimage_on_zone_exit(
    events: Option<Res<EventLog>>,
    mut cursor: Local<u64>,
    mut state: ResMut<AfterimageState>,
) {
    let Some(events) = events else {
        return;
    };
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let exit = ((*cursor).max(first)..total).any(|g| {
        matches!(
            events.recent[(g - first) as usize],
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. }
        )
    });
    *cursor = total;
    if exit {
        state.clear();
    }
}

/// Drives the afterimage state from scheduler stages and draws the pass over the processed
/// frame, below the interface.
pub struct AfterimagePlugin;

impl Plugin for AfterimagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AfterimageState>()
            .add_message::<SchedulerStageEvent>()
            .add_systems(
                Update,
                (
                    clear_afterimage_on_zone_exit,
                    advance_afterimage,
                    start_afterimage_drives,
                )
                    .chain(),
            );
        #[cfg(not(target_arch = "wasm32"))]
        render::build(app);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod render {
    use bevy::asset::{embedded_asset, AssetServer};
    use bevy::core_pipeline::Core3d;
    use bevy::prelude::*;
    use bevy::render::render_resource::{
        binding_types::{sampler, texture_2d, uniform_buffer},
        BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
        CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState,
        LoadOp, MultisampleState, Operations, PipelineCache, PrimitiveState,
        RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor,
        Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, StoreOp, Texture,
        TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
        TextureView, TextureViewDescriptor, UniformBuffer, VertexState,
    };
    use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
    use bevy::render::view::{ExtractedView, ViewTarget};
    use bevy::render::{Extract, RenderApp, RenderStartup};

    use super::{AfterimageBlend, AfterimageState};
    use crate::camera::OperatorCamera;
    use crate::processed_frame_order::{configure_processed_frame_order, ProcessedFramePass};
    use crate::shot_dissolve::SceneCameraDissolve;

    /// Headless apps have no render app, and no asset registry for the shader either.
    pub(super) fn build(app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "afterimage.wesl");
        let render_app = app.sub_app_mut(RenderApp);
        render_app
            .init_resource::<AfterimagePassData>()
            .add_systems(ExtractSchedule, extract_afterimage)
            .add_systems(RenderStartup, init_afterimage_gpu)
            .add_systems(
                Core3d,
                draw_afterimage.in_set(ProcessedFramePass::Afterimage),
            );
        configure_processed_frame_order(render_app);
    }

    #[derive(Clone, Copy, Default, ShaderType)]
    struct AfterimageUniform {
        tint: Vec4,
        window: Vec4,
    }

    /// Render-world copy of this frame's afterimage.
    #[derive(Resource, Default)]
    struct AfterimagePassData {
        camera: Option<Entity>,
        blend: Option<AfterimageBlend>,
        generation: u64,
    }

    fn extract_afterimage(
        mut data: ResMut<AfterimagePassData>,
        state: Extract<Option<Res<AfterimageState>>>,
        time: Extract<Res<Time>>,
        operator_cameras: Extract<Query<Entity, With<OperatorCamera>>>,
        scene: Extract<Option<Res<SceneCameraDissolve>>>,
    ) {
        data.camera = scene
            .as_ref()
            .map(|scene| scene.camera)
            .or_else(|| operator_cameras.iter().next());
        let Some(state) = state.as_ref() else {
            data.blend = None;
            return;
        };
        data.blend = AfterimageBlend::of(state.current(), time.delta_secs());
        data.generation = state.generation();
    }

    #[derive(Resource)]
    struct AfterimagePassGpu {
        shader: Handle<Shader>,
        blend_bgl: BindGroupLayoutDescriptor,
        copy_bgl: BindGroupLayoutDescriptor,
        sampler: Sampler,
        uniform: UniformBuffer<AfterimageUniform>,
        history: Option<(Texture, TextureView)>,
        history_key: Option<(Entity, u32, u32, TextureFormat)>,
        /// The drive generation the history was seeded for; `None` when it holds no frame.
        seeded_for: Option<u64>,
        /// The blend and copy pipelines for the view format they were queued for.
        pipelines: Option<(
            TextureFormat,
            (CachedRenderPipelineId, CachedRenderPipelineId),
        )>,
    }

    impl AfterimagePassGpu {
        /// Keeps the history at the view's size and format. A rebuilt history holds no frame.
        fn ensure_history(
            &mut self,
            device: &RenderDevice,
            camera: Entity,
            size: Extent3d,
            format: TextureFormat,
        ) {
            let key = (camera, size.width, size.height, format);
            if self.history_key == Some(key) && self.history.is_some() {
                return;
            }
            self.release_history();
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("afterimage_history"),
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
            });
            let view = texture.create_view(&TextureViewDescriptor::default());
            self.history = Some((texture, view));
            self.history_key = Some(key);
        }

        fn release_history(&mut self) {
            if let Some((old, _)) = self.history.take() {
                old.destroy();
            }
            self.history_key = None;
            self.seeded_for = None;
        }
    }

    fn init_afterimage_gpu(
        mut commands: Commands,
        asset_server: Res<AssetServer>,
        device: Res<RenderDevice>,
    ) {
        commands.insert_resource(AfterimagePassGpu {
            shader: asset_server.load("embedded://kuluu_render/afterimage.wesl"),
            blend_bgl: BindGroupLayoutDescriptor::new(
                "afterimage_blend_bgl",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (
                        texture_2d(TextureSampleType::Float { filterable: false }),
                        texture_2d(TextureSampleType::Float { filterable: true }),
                        sampler(SamplerBindingType::Filtering),
                        uniform_buffer::<AfterimageUniform>(false),
                    ),
                ),
            ),
            copy_bgl: BindGroupLayoutDescriptor::new(
                "afterimage_copy_bgl",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (texture_2d(TextureSampleType::Float { filterable: false }),),
                ),
            ),
            sampler: device.create_sampler(&SamplerDescriptor {
                label: Some("afterimage_history_sampler"),
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..Default::default()
            }),
            uniform: UniformBuffer::default(),
            history: None,
            history_key: None,
            seeded_for: None,
            pipelines: None,
        });
    }

    fn pipeline_descriptor(
        gpu: &AfterimagePassGpu,
        format: TextureFormat,
        blend: bool,
    ) -> RenderPipelineDescriptor {
        let (label, entry_point, layout) = if blend {
            ("afterimage_blend", "fs_blend", gpu.blend_bgl.clone())
        } else {
            ("afterimage_copy", "fs_copy", gpu.copy_bgl.clone())
        };
        RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout],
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
                // Both shaders write every pixel: the blend forms the mix itself.
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: None,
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

    fn draw_full_screen(
        ctx: &mut RenderContext,
        pipeline: &RenderPipeline,
        group: &BindGroup,
        dest: &TextureView,
        label: &'static str,
    ) {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: dest,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Default::default()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Core3d sub-schedule (per camera run), gated to the selected camera's primary view.
    ///
    /// The reference blends in its non-sRGB target, so the history and the scene mix as stored
    /// bytes. A Bevy blend would mix linear values, so the pass reads the frame, forms the mix
    /// in gamma space, and writes the flipped main texture. It then copies the result into the
    /// history for the next frame.
    fn draw_afterimage(
        view: ViewQuery<(&ExtractedView, &ViewTarget)>,
        data: Res<AfterimagePassData>,
        mut gpu: ResMut<AfterimagePassGpu>,
        device: Res<RenderDevice>,
        queue: Res<RenderQueue>,
        pipeline_cache: Res<PipelineCache>,
        mut ctx: RenderContext,
    ) {
        let (ev, target) = view.into_inner();
        let Some(camera) = data.camera else {
            gpu.release_history();
            return;
        };
        if ev.retained_view_entity.main_entity.id() != camera
            || ev.retained_view_entity.subview_index != 0
        {
            return;
        }
        let Some(blend) = data.blend else {
            gpu.release_history();
            return;
        };

        let format = target.main_texture_format();
        gpu.ensure_history(&device, camera, target.main_texture().size(), format);
        if gpu.pipelines.is_none_or(|(f, _)| f != format) {
            let blend_id =
                pipeline_cache.queue_render_pipeline(pipeline_descriptor(&gpu, format, true));
            let copy_id =
                pipeline_cache.queue_render_pipeline(pipeline_descriptor(&gpu, format, false));
            gpu.pipelines = Some((format, (blend_id, copy_id)));
        }
        let (_, (blend_id, copy_id)) = gpu.pipelines.expect("set above");
        let (Some(blend_pipeline), Some(copy_pipeline)) = (
            pipeline_cache.get_render_pipeline(blend_id),
            pipeline_cache.get_render_pipeline(copy_id),
        ) else {
            return;
        };

        let [red, green, blue] = blend.tint;
        gpu.uniform.set(AfterimageUniform {
            tint: Vec4::new(red, green, blue, blend.alpha),
            window: Vec4::new(blend.window_start, blend.span, 0.0, 0.0),
        });
        gpu.uniform.write_buffer(&device, &queue);
        let Some(uniform) = gpu.uniform.binding() else {
            return;
        };
        let Some((_, history)) = &gpu.history else {
            return;
        };
        let history = history.clone();

        // A new drive, or a history with no frame, skips the blend: the copy below seeds the
        // history from this frame.
        if gpu.seeded_for == Some(data.generation) {
            let post_process = target.post_process_write();
            crate::nameplate_final_pass::note_main_texture_flip();
            let group = device.create_bind_group(
                "afterimage_blend",
                &pipeline_cache.get_bind_group_layout(&gpu.blend_bgl),
                &BindGroupEntries::sequential((
                    post_process.source,
                    &history,
                    &gpu.sampler,
                    uniform,
                )),
            );
            draw_full_screen(
                &mut ctx,
                blend_pipeline,
                &group,
                post_process.destination,
                "afterimage_blend",
            );
        }
        let group = device.create_bind_group(
            "afterimage_copy",
            &pipeline_cache.get_bind_group_layout(&gpu.copy_bgl),
            &BindGroupEntries::sequential((target.main_texture_view(),)),
        );
        draw_full_screen(&mut ctx, copy_pipeline, &group, &history, "afterimage_copy");
        gpu.seeded_for = Some(data.generation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Event DAT 30904 `blon`: duration 15, target bytes 160,160,160,48, zoom 0.98.
    const BLON: Afterimage = Afterimage {
        bgra: [160, 160, 160, 48],
        zoom: 0.98,
    };
    const BLON_FRAMES: i16 = 15;
    /// The reference renders at 30 Hz and steps each drive by two routine frames.
    const REFERENCE_STEP: f32 = 2.0;

    /// The zone 234 event 176 readback of `blon` from the default state, frames 485 to 492.
    #[test]
    fn blon_from_defaults_follows_the_reference_readback() {
        let mut state = AfterimageState::default();
        state.start(BLON, BLON_FRAMES);
        assert_eq!(
            state.current(),
            Afterimage::NONE,
            "no step on the start frame"
        );
        let expected: [([u8; 4], f32); 8] = [
            ([0x84, 0x84, 0x84, 6], 0.982_667),
            ([0x88, 0x88, 0x88, 12], 0.985_333),
            ([0x8C, 0x8C, 0x8C, 19], 0.988),
            ([0x91, 0x91, 0x91, 25], 0.990_667),
            ([0x95, 0x95, 0x95, 32], 0.993_333),
            ([0x99, 0x99, 0x99, 38], 0.996),
            ([0x9D, 0x9D, 0x9D, 44], 0.998_667),
            ([0xA0, 0xA0, 0xA0, 48], 0.98),
        ];
        for (step, (bgra, zoom)) in expected.into_iter().enumerate() {
            state.advance(REFERENCE_STEP);
            let now = state.current();
            assert_eq!(now.bgra, bgra, "colour after step {step}");
            assert!(
                (now.zoom - zoom).abs() < 1e-5,
                "zoom after step {step}: {} vs {zoom}",
                now.zoom
            );
        }
        assert!(!state.is_driving(), "the drive ends at its target");
        state.advance(REFERENCE_STEP);
        assert_eq!(state.current(), BLON, "the target latches");
    }

    /// The readback of `blof` from the latched `blon` state, frames 735 to 742.
    #[test]
    fn blof_ramps_back_to_defaults() {
        let mut state = AfterimageState::default();
        state.start(BLON, 0);
        state.advance(REFERENCE_STEP);
        state.start(Afterimage::NONE, BLON_FRAMES);
        let alphas: Vec<u8> = (0..8)
            .map(|_| {
                state.advance(REFERENCE_STEP);
                state.current().strength()
            })
            .collect();
        assert_eq!(alphas, [0x29, 0x23, 0x1C, 0x16, 0x10, 0x09, 0x03, 0x00]);
        assert_eq!(state.current(), Afterimage::NONE);
    }

    #[test]
    fn a_new_drive_first_ends_the_running_one_at_its_target() {
        let mut state = AfterimageState::default();
        state.start(BLON, BLON_FRAMES);
        state.advance(REFERENCE_STEP);
        let generation = state.generation();
        state.start(Afterimage::NONE, BLON_FRAMES);
        assert_eq!(state.current(), BLON);
        assert_ne!(
            state.generation(),
            generation,
            "the pass reseeds its history"
        );
    }

    #[test]
    fn a_zero_duration_writes_the_target_on_the_first_step() {
        let mut state = AfterimageState::default();
        state.start(BLON, 0);
        assert_eq!(state.current(), Afterimage::NONE);
        state.advance(0.0);
        assert_eq!(state.current(), BLON);
    }

    #[test]
    fn the_blend_at_30_hz_is_the_reference_blend() {
        assert_eq!(AfterimageBlend::of(Afterimage::NONE, 1.0 / 30.0), None);
        let blend = AfterimageBlend::of(BLON, 1.0 / REFERENCE_FEEDBACK_HZ).unwrap();
        assert!((blend.alpha - 96.0 / 255.0).abs() < 1e-5);
        assert!(blend.tint.iter().all(|&t| (t - 1.25).abs() < 1e-5));
        assert!((blend.window_start - 0.02).abs() < 1e-5);
        assert!((blend.span - 0.96).abs() < 1e-5);
    }

    /// Two 60 Hz frames fade the trail as much as one 30 Hz frame.
    #[test]
    fn the_blend_compounds_to_the_30_hz_trail() {
        let reference = AfterimageBlend::of(BLON, 1.0 / 30.0).unwrap();
        let half = AfterimageBlend::of(BLON, 1.0 / 60.0).unwrap();
        let keep = |alpha: f32| 1.0 - alpha;
        assert!((keep(half.alpha).powi(2) - keep(reference.alpha)).abs() < 1e-5);
        assert!((half.span.powi(2) - reference.span).abs() < 1e-5);
        assert!((half.tint[0].powi(2) - reference.tint[0]).abs() < 1e-5);
    }

    /// Byte +8 is drawn as blue, so the tint lists it last.
    #[test]
    fn byte_8_is_the_blue_tint() {
        let blend = AfterimageBlend::of(
            Afterimage {
                bgra: [0x40, 0x80, 0xC0, 1],
                zoom: 1.0,
            },
            1.0 / 30.0,
        )
        .unwrap();
        assert_eq!(blend.tint, [1.5, 1.0, 0.5]);
    }

    #[test]
    fn a_zone_change_clears_the_latched_state() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<EventLog>()
            .add_plugins(AfterimagePlugin);
        app.world_mut()
            .resource_mut::<AfterimageState>()
            .start(BLON, 0);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<AfterimageState>().current(), BLON);
        let mut log = app.world_mut().resource_mut::<EventLog>();
        log.recent.push_back(ViewerEvent::ZoneChanged {
            from: Some(234),
            to: 235,
        });
        log.pushed_total += 1;
        app.update();
        assert_eq!(
            app.world().resource::<AfterimageState>().current(),
            Afterimage::NONE
        );
    }
}
