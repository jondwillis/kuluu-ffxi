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
//! - Event 518 (zone 51, `event_518_shot_blend` in that record), where one routine starts a
//!   drive and a camera route: the first frame of the new shot still holds the old one, whose
//!   weight then falls by about `2A / 255` per 30 Hz frame. So the seed is the frame shown
//!   before the cut.
//!
//! Kuluu choices the record leaves open:
//! - While an event runs and the pass is off, it keeps each finished frame. A drive that starts
//!   then blends from that frame, so a camera cut of the same routine blends from the outgoing
//!   shot. A drive that replaces a running one seeds from the current frame.
//! - A drive of no duration takes its target on the frame of its stage, the frame on which a
//!   camera route of the same routine first draws.
//! - The reference feeds back once per 30 Hz frame. Kuluu scales alpha, tint and zoom by the
//!   frame time, so the trail has the 30 Hz length at any frame rate.
//! - The reset trigger of the reference is unidentified, so a zone change or a disconnect
//!   clears the state.
//! - A ramp toward a target whose blue and red bytes differ starts in the reference from a
//!   swapped red/blue offset. Kuluu ramps from the current colour.
//!
//! Stages reach the drive by two routes. A routine on an actor sends each stage as a
//! [`SchedulerStageEvent`]. A cue that names the event fade DAT 30904, which holds `blon` and
//! `blof`, plays in the cutscene module instead, so [`AfterimagePrograms`] keeps that DAT's
//! stages and [`AfterimageCues`] fires them on the routine clock.

use std::collections::HashMap;

use bevy::prelude::*;

use ffxi_dat::scheduler::{Afterimage, Scheduler, StageKind};
use ffxi_event::{FourCc, SCHEDULER_FADE_DAT_ID};
use kuluu_render_actors::routine_timeline::{routine_delta_secs, RoutineClock};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_effects::cutscene_control::scheduler_speed_ratio;
use kuluu_render_effects::scheduler_runtime::{
    tick_active_schedulers, SchedulerStageEvent, ROUTINE_FPS,
};
use kuluu_snapshot::{CutsceneCue, ViewerEvent};

/// The reference renders, and so feeds the history back, at this rate.
const REFERENCE_FEEDBACK_HZ: f32 = 30.0;

#[cfg(any(not(target_arch = "wasm32"), test))]
/// The frame time that the blend compounds over. The reference feeds its history back once for
/// each rendered frame at a weight that no frame time scales, so its trail lasts longer at a low
/// frame rate (docs/charts/combat-low-frame-rate-clocks.md). On the paced routine clock each
/// frame therefore counts as one reference frame. Without that clock the trail keeps its length
/// in time.
fn feedback_secs(clock: Option<&RoutineClock>, host_secs: f32) -> f32 {
    match clock {
        Some(clock) if clock.is_paced() => 1.0 / REFERENCE_FEEDBACK_HZ,
        _ => host_secs,
    }
}

/// The routine frames of this update.
fn routine_frames(time: &Time, clock: Option<&RoutineClock>) -> f32 {
    routine_delta_secs(time, clock) * ROUTINE_FPS
}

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
    /// less writes the target at once.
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
        if total_frames == 0.0 {
            self.advance(0.0);
        }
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
            alpha: alpha.powf(steps),
            window_start: (1.0 - span) / 2.0,
            span,
        })
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
/// What the history texture holds before a frame's pass.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum History {
    #[default]
    Empty,
    /// The last frame shown with the pass off.
    Held,
    /// The last blended or seeded frame of the drive with this generation.
    Fed(u64),
}

#[cfg(any(not(target_arch = "wasm32"), test))]
/// What the pass does with one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PassPlan {
    Release,
    /// Copies the frame into the history, after blending the history over it if `blend` is set.
    Copy {
        blend: bool,
        holds: History,
    },
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl PassPlan {
    /// `drive` is the generation of the state that draws, `None` while the pass is off.
    fn of(history: History, drive: Option<u64>, event_runs: bool) -> Self {
        let Some(generation) = drive else {
            return if event_runs {
                Self::Copy {
                    blend: false,
                    holds: History::Held,
                }
            } else {
                Self::Release
            };
        };
        Self::Copy {
            blend: history == History::Held || history == History::Fed(generation),
            holds: History::Fed(generation),
        }
    }
}

/// Steps before it starts, so a ramp's first visible step lands on the frame after its stage.
fn advance_afterimage(
    time: Res<Time>,
    clock: Option<Res<RoutineClock>>,
    mut state: ResMut<AfterimageState>,
) {
    if state.is_driving() {
        state.advance(routine_frames(&time, clock.as_deref()));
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
        info!(
            target: "kuluu_render::afterimage",
            routine = %String::from_utf8_lossy(&event.scheduler),
            bgra = ?target.bgra,
            zoom = target.zoom,
            duration_frames = stage.duration_frames,
            "afterimage drive starts"
        );
        // The record's duration word is signed.
        state.start(target, stage.duration_frames);
    }
}

/// One afterimage stage of a routine: its fire frame and its drive.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AfterimageStep {
    frame: f32,
    target: Afterimage,
    duration_frames: i16,
}

/// The afterimage stages of one routine, in fire order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AfterimageProgram {
    steps: Vec<AfterimageStep>,
    end_frame: u32,
}

impl AfterimageProgram {
    pub fn from_scheduler(routine: &Scheduler) -> Self {
        let mut steps: Vec<AfterimageStep> = routine
            .stages
            .iter()
            .filter(|timed| timed.stage.kind == StageKind::AfterimageDrive)
            .filter_map(|timed| {
                Some(AfterimageStep {
                    frame: timed.frame as f32,
                    target: timed.stage.afterimage?,
                    duration_frames: timed.stage.duration_frames,
                })
            })
            .collect();
        steps.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        Self {
            steps,
            end_frame: routine.end_frame(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The steps with fire frames and durations scaled by the cue's duration operand, the
    /// same ratio that scales the routine's fade and dissolve stages.
    fn scaled(&self, duration_override: u16) -> impl Iterator<Item = AfterimageStep> + '_ {
        let ratio = scheduler_speed_ratio(duration_override, self.end_frame);
        self.steps.iter().map(move |step| AfterimageStep {
            frame: step.frame * ratio,
            duration_frames: (f32::from(step.duration_frames) * ratio)
                .round()
                .clamp(0.0, f32::from(i16::MAX)) as i16,
            ..*step
        })
    }
}

/// The afterimage routines of the event fade DAT, keyed by scheduler tag. Process-wide like
/// [`kuluu_render_effects::cutscene_control::FadePrograms`], which reads the same DAT.
#[derive(Resource, Default)]
pub struct AfterimagePrograms {
    by_tag: HashMap<FourCc, AfterimageProgram>,
}

impl AfterimagePrograms {
    pub fn get(&self, tag: FourCc) -> Option<&AfterimageProgram> {
        self.by_tag.get(&tag)
    }

    pub fn insert(&mut self, tag: FourCc, program: AfterimageProgram) {
        self.by_tag.insert(tag, program);
    }
}

/// Every routine of an already-read scheduler DAT body that stages an afterimage.
pub fn afterimage_programs_in(dat: &[u8]) -> Vec<(FourCc, AfterimageProgram)> {
    ffxi_dat::walk(dat)
        .flatten()
        .filter(|chunk| chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8)
        .filter_map(|chunk| {
            let routine = Scheduler::parse(chunk.name, chunk.data).ok()?;
            let program = AfterimageProgram::from_scheduler(&routine);
            (!program.is_empty()).then_some((chunk.name, program))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn load_afterimage_programs(
    root: Res<kuluu_render_effects::cutscene_control::CutsceneFadeDatRoot>,
    mut programs: ResMut<AfterimagePrograms>,
) {
    *programs = AfterimagePrograms::default();
    let Some(root) = root.0.as_ref() else {
        return;
    };
    let bytes = root
        .resolve(SCHEDULER_FADE_DAT_ID)
        .ok()
        .and_then(|location| std::fs::read(location.path_under(root)).ok());
    let Some(bytes) = bytes else {
        warn!("afterimage: event scheduler DAT {SCHEDULER_FADE_DAT_ID} is unreadable");
        return;
    };
    for (tag, program) in afterimage_programs_in(&bytes) {
        programs.insert(tag, program);
    }
}

/// The stages of cued fade-DAT routines that have not fired yet, on the routine clock.
#[derive(Resource, Debug, Default)]
pub struct AfterimageCues {
    elapsed_frames: f32,
    /// Each step's frame is on the `elapsed_frames` clock.
    pending: Vec<AfterimageStep>,
}

impl AfterimageCues {
    pub fn clear(&mut self) {
        self.pending.clear();
        self.elapsed_frames = 0.0;
    }
}

fn queue_afterimage_cues(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    programs: Res<AfterimagePrograms>,
    mut cues: ResMut<AfterimageCues>,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first)..total {
        let ViewerEvent::Cutscene {
            cue:
                CutsceneCue::Scheduler {
                    dat_id,
                    tag,
                    duration,
                    ..
                },
        } = events.recent[(g - first) as usize]
        else {
            continue;
        };
        if dat_id != SCHEDULER_FADE_DAT_ID {
            continue;
        }
        let Some(program) = programs.get(tag) else {
            continue;
        };
        let now = cues.elapsed_frames;
        let queued: Vec<AfterimageStep> = program
            .scaled(duration)
            .map(|step| AfterimageStep {
                frame: now + step.frame,
                ..step
            })
            .collect();
        cues.pending.extend(queued);
    }
    *cursor = total;
}

/// Fires each due step in frame order, then moves the clock on by this frame.
fn fire_afterimage_cues(
    time: Res<Time>,
    clock: Option<Res<RoutineClock>>,
    mut cues: ResMut<AfterimageCues>,
    mut state: ResMut<AfterimageState>,
) {
    if cues.pending.is_empty() {
        cues.elapsed_frames = 0.0;
        return;
    }
    let now = cues.elapsed_frames;
    let mut due: Vec<AfterimageStep> = Vec::new();
    cues.pending.retain(|step| {
        let fire = step.frame <= now;
        if fire {
            due.push(*step);
        }
        !fire
    });
    due.sort_by(|a, b| a.frame.total_cmp(&b.frame));
    for step in due {
        info!(
            target: "kuluu_render::afterimage",
            bgra = ?step.target.bgra,
            zoom = step.target.zoom,
            duration_frames = step.duration_frames,
            "afterimage drive starts from an event fade DAT cue"
        );
        state.start(step.target, step.duration_frames);
    }
    cues.elapsed_frames += routine_frames(&time, clock.as_deref());
}

/// The state outlives its routine and event. A zone change or disconnect is the reset until
/// the reference's own reset trigger is identified.
fn clear_afterimage_on_zone_exit(
    events: Option<Res<EventLog>>,
    mut cursor: Local<u64>,
    mut state: ResMut<AfterimageState>,
    mut cues: ResMut<AfterimageCues>,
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
        cues.clear();
    }
}

/// Drives the afterimage state from scheduler stages and draws the pass over the processed
/// frame, below the interface.
pub struct AfterimagePlugin;

impl Plugin for AfterimagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AfterimageState>()
            .init_resource::<AfterimagePrograms>()
            .init_resource::<AfterimageCues>()
            .add_message::<SchedulerStageEvent>()
            .add_systems(
                Update,
                (
                    clear_afterimage_on_zone_exit,
                    advance_afterimage,
                    start_afterimage_drives,
                    queue_afterimage_cues.run_if(resource_exists::<EventLog>),
                    fire_afterimage_cues,
                )
                    .chain()
                    // A stage takes effect on the frame it fires, with the routine's camera.
                    .after(tick_active_schedulers),
            );
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.add_systems(
                Update,
                load_afterimage_programs.run_if(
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

    use super::{feedback_secs, AfterimageBlend, AfterimageState, History, PassPlan};
    use crate::cutscene::CutsceneMode;
    use crate::shot_dissolve::SceneCameraDissolve;
    use kuluu_render_actors::routine_timeline::RoutineClock;
    use kuluu_render_core::processed_frame_order::{
        configure_processed_frame_order, ProcessedFramePass,
    };
    use kuluu_render_core::view_camera::OperatorCamera;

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
        event_runs: bool,
    }

    fn extract_afterimage(
        mut data: ResMut<AfterimagePassData>,
        state: Extract<Option<Res<AfterimageState>>>,
        time: Extract<Res<Time>>,
        clock: Extract<Option<Res<RoutineClock>>>,
        operator_cameras: Extract<Query<Entity, With<OperatorCamera>>>,
        scene: Extract<Option<Res<SceneCameraDissolve>>>,
        mode: Extract<Option<Res<CutsceneMode>>>,
    ) {
        data.event_runs = mode.as_ref().is_some_and(|mode| mode.active);
        data.camera = scene
            .as_ref()
            .map(|scene| scene.camera)
            .or_else(|| operator_cameras.iter().next());
        let Some(state) = state.as_ref() else {
            data.blend = None;
            return;
        };
        let dt = feedback_secs(clock.as_deref(), time.delta_secs());
        data.blend = AfterimageBlend::of(state.current(), dt);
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
        holds: History,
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
            self.holds = History::Empty;
        }
    }

    fn init_afterimage_gpu(
        mut commands: Commands,
        asset_server: Res<AssetServer>,
        device: Res<RenderDevice>,
    ) {
        commands.insert_resource(AfterimagePassGpu {
            shader: asset_server.load("embedded://kuluu_render_world/afterimage.wesl"),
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
            holds: History::Empty,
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
        let drive = data.blend.map(|_| data.generation);
        if PassPlan::of(gpu.holds, drive, data.event_runs) == PassPlan::Release {
            gpu.release_history();
            return;
        }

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

        let Some((_, history)) = &gpu.history else {
            return;
        };
        let history = history.clone();
        // Read after `ensure_history`: a rebuilt history holds no frame.
        let PassPlan::Copy {
            blend: draws,
            holds,
        } = PassPlan::of(gpu.holds, drive, data.event_runs)
        else {
            return;
        };

        if let Some(blend) = data.blend.filter(|_| draws) {
            let [red, green, blue] = blend.tint;
            gpu.uniform.set(AfterimageUniform {
                tint: Vec4::new(red, green, blue, blend.alpha),
                window: Vec4::new(blend.window_start, blend.span, 0.0, 0.0),
            });
            gpu.uniform.write_buffer(&device, &queue);
            let Some(uniform) = gpu.uniform.binding() else {
                return;
            };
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
        gpu.holds = holds;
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
    fn a_zero_duration_writes_the_target_on_its_start_frame() {
        let mut state = AfterimageState::default();
        state.start(BLON, 0);
        assert_eq!(state.current(), BLON);
        assert!(!state.is_driving());
    }

    /// The frames of event 518: off during the old shot, then a drive on the frame of the cut.
    #[test]
    fn a_drive_that_starts_from_off_blends_the_frame_before_it() {
        let off = PassPlan::of(History::Empty, None, true);
        assert_eq!(
            off,
            PassPlan::Copy {
                blend: false,
                holds: History::Held
            }
        );
        assert_eq!(
            PassPlan::of(History::Held, Some(1), true),
            PassPlan::Copy {
                blend: true,
                holds: History::Fed(1)
            }
        );
        assert_eq!(
            PassPlan::of(History::Fed(1), Some(1), true),
            PassPlan::Copy {
                blend: true,
                holds: History::Fed(1)
            }
        );
    }

    #[test]
    fn a_drive_without_a_held_or_own_frame_seeds_from_the_current_one() {
        for history in [History::Empty, History::Fed(1)] {
            assert_eq!(
                PassPlan::of(history, Some(2), true),
                PassPlan::Copy {
                    blend: false,
                    holds: History::Fed(2)
                }
            );
        }
    }

    #[test]
    fn the_pass_holds_no_frame_outside_an_event() {
        assert_eq!(PassPlan::of(History::Held, None, false), PassPlan::Release);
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

    /// Two 60 Hz frames keep as much of the history as one 30 Hz frame.
    #[test]
    fn the_blend_compounds_to_the_30_hz_trail() {
        let reference = AfterimageBlend::of(BLON, 1.0 / 30.0).unwrap();
        let half = AfterimageBlend::of(BLON, 1.0 / 60.0).unwrap();
        assert!((half.alpha.powi(2) - reference.alpha).abs() < 1e-5);
        assert!((half.span.powi(2) - reference.span).abs() < 1e-5);
        assert!((half.tint[0].powi(2) - reference.tint[0]).abs() < 1e-5);
    }

    #[test]
    fn the_paced_clock_weighs_each_rendered_frame_alike_at_any_frame_rate() {
        let clock = RoutineClock::paced();
        let blend = |host_secs| AfterimageBlend::of(BLON, feedback_secs(Some(&clock), host_secs));
        assert_eq!(blend(1.0 / 30.0), blend(1.0 / 10.0));
        assert_eq!(blend(1.0 / 10.0), AfterimageBlend::of(BLON, 1.0 / 30.0));
        assert_eq!(feedback_secs(None, 0.1), 0.1);
        assert_eq!(feedback_secs(Some(&RoutineClock::host_rate()), 0.1), 0.1);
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

    fn blon_routine(frame: u32) -> Scheduler {
        let mut routine =
            kuluu_render_effects::cutscene_control::test_support::screen_color_routine(
                *b"blon", [0; 4],
            );
        let timed = &mut routine.stages[0];
        timed.frame = frame;
        timed.stage.kind = StageKind::AfterimageDrive;
        timed.stage.raw_type = 0x0E;
        timed.stage.screen_color = None;
        timed.stage.afterimage = Some(BLON);
        timed.stage.delay_frames = BLON_FRAMES;
        timed.stage.duration_frames = BLON_FRAMES;
        routine
    }

    fn afterimage_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<EventLog>()
            .add_plugins(AfterimagePlugin);
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn scheduler_cue(dat_id: u32, tag: FourCc, duration: u16) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id,
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag,
                duration,
            },
        }
    }

    /// The fade DAT's routines never reach the actor routine path, so the cue itself starts
    /// the drive. The zone 234 event 176 trail is `blon` from DAT 30904.
    #[test]
    fn a_fade_dat_cue_starts_its_afterimage_drive() {
        let mut app = afterimage_app();
        app.world_mut().resource_mut::<AfterimagePrograms>().insert(
            *b"blon",
            AfterimageProgram::from_scheduler(&blon_routine(0)),
        );
        app.update();

        push(
            &mut app,
            scheduler_cue(SCHEDULER_FADE_DAT_ID + 1, *b"blon", 0),
        );
        app.update();
        assert!(
            !app.world().resource::<AfterimageState>().is_driving(),
            "a cue on another DAT plays as an actor routine instead"
        );

        push(&mut app, scheduler_cue(SCHEDULER_FADE_DAT_ID, *b"blon", 0));
        app.update();
        let state = app.world().resource::<AfterimageState>();
        assert!(state.is_driving());
        assert_eq!(state.generation(), 1);
        assert_eq!(state.drive.map(|d| d.target), Some(BLON));
    }

    #[test]
    fn a_cued_step_waits_for_its_frame() {
        let program = AfterimageProgram::from_scheduler(&blon_routine(30));
        let step = program.scaled(0).next().unwrap();
        assert_eq!(step.frame, 30.0);
        assert_eq!(step.duration_frames, BLON_FRAMES);

        let mut app = afterimage_app();
        app.world_mut()
            .resource_mut::<AfterimagePrograms>()
            .insert(*b"blon", program);
        app.update();
        push(&mut app, scheduler_cue(SCHEDULER_FADE_DAT_ID, *b"blon", 0));
        app.update();
        assert!(!app.world().resource::<AfterimageState>().is_driving());
        assert_eq!(app.world().resource::<AfterimageCues>().pending.len(), 1);
    }

    /// The 0x45 duration operand scales the fire frame and the drive length by
    /// operand / end frame, as it scales the routine's other timed stages.
    #[test]
    fn the_duration_operand_scales_the_steps() {
        let program = AfterimageProgram::from_scheduler(&blon_routine(10));
        let end = program.end_frame;
        assert_eq!(end, 10 + BLON_FRAMES as u32);
        let step = program.scaled((end * 2) as u16).next().unwrap();
        assert_eq!(step.frame, 20.0);
        assert_eq!(step.duration_frames, BLON_FRAMES * 2);
        assert_eq!(step.target, BLON);
    }

    #[test]
    fn a_zone_change_drops_the_cued_steps() {
        let mut app = afterimage_app();
        app.world_mut().resource_mut::<AfterimagePrograms>().insert(
            *b"blon",
            AfterimageProgram::from_scheduler(&blon_routine(30)),
        );
        app.update();
        push(&mut app, scheduler_cue(SCHEDULER_FADE_DAT_ID, *b"blon", 0));
        app.update();
        assert_eq!(app.world().resource::<AfterimageCues>().pending.len(), 1);
        push(
            &mut app,
            ViewerEvent::ZoneChanged {
                from: Some(234),
                to: 235,
            },
        );
        app.update();
        assert!(app.world().resource::<AfterimageCues>().pending.is_empty());
    }

    /// Event DAT 30904 holds the `blon` and `blof` pair that zone 234 event 176 cues.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with event DAT 30904"]
    fn event_dat_30904_holds_blon_and_blof() {
        let root =
            ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .expect("open DAT root");
        let location = root.resolve(SCHEDULER_FADE_DAT_ID).expect("resolve 30904");
        let bytes = std::fs::read(location.path_under(&root)).expect("read 30904");
        let programs: HashMap<FourCc, AfterimageProgram> =
            afterimage_programs_in(&bytes).into_iter().collect();
        let blon = programs.get(b"blon").expect("blon stages an afterimage");
        assert_eq!(blon.steps.len(), 1);
        assert_eq!(blon.steps[0].target, BLON);
        assert_eq!(blon.steps[0].duration_frames, BLON_FRAMES);
        let blof = programs.get(b"blof").expect("blof stages an afterimage");
        assert_eq!(blof.steps[0].target.strength(), 0);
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
