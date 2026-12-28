//! Nameplates as a final in-view pass — the retired `NameplateOverlayCamera`,
//! rebuilt on top of the view pipeline instead of as a second camera.
//!
//! The reference draws a damage number behind a name and hides both behind
//! scenery (docs/combat-popup-observations.md), so names draw after the scene.
//! Unverified: that no post effect touches them. The old kuluu equivalent was
//! a second `Camera3d` sharing the operator's render target: correct pixel
//! order, but in Bevy 0.19 every camera owns its own Core3d schedule run
//! against the target's shared A/B main-texture double buffer — so plates cost
//! an extra clear/effects/upscale cycle per screen, with two cameras'
//! bookkeeping fighting over one swapchain write. The whole-frame ghost that
//! grows with movement speed (windowed AND fullscreen, MSAA off) is exactly
//! what that shared-flip machinery produces when it races itself.
//!
//! This pass draws the plates directly into the operator view's processed main
//! texture instead: scheduled in the Core3d sub-schedule AFTER all of
//! `Core3dSystems::PostProcess` (bloom/DOF/fog/TAA/tonemapping are done —
//! "ignore the effects" is structural, not opt-in) and BEFORE `upscaling`
//! writes the window, at the end of [`kuluu_render_core::processed_frame_order`]. Scene depth survives from the main pass
//! (`StoreOp::Load`, no re-clear), so walls still occlude plates; plate
//! entities keep their layer-4 marker + unit-quad mesh (core_3d skips them —
//! the operator camera's render layers exclude 4); and
//! `update_nameplate_billboards_system` is untouched, this module only reads
//! its per-frame output. One draw call per plate (~80 plates), CPU far-to-near
//! sort for blend order, no instancing needed at that count.
//!
//!
//! Occlusion: single-sample views attach the main pass's depth buffer (`StoreOp::Load`,
//! no re-clear) and test it in hardware; with MSAA on the view's multi-sample depth
//! buffer cannot sit beside the 1× processed color image, so the fragment shader reads
//! that pixel's sub-sampled scene depths instead (per-sample textureLoad over a multisample
//! `texture_depth_multisampled_2d`, same mechanism bevy's depth-prepass mesh shaders use)
//! and discards where any of them is nearer. Under an upscaler (DLSS sets
//! MainPassResolutionOverride) the main pass renders into a top-left sub-rect at render
//! resolution, so neither test above is sound against the full-size depth buffer: this
//! pass instead binds the single-sample scene depth as a texture and does one nearest
//! load per fragment at `fragment_coord * (render_res / target_size)` — every fragment
//! then lands inside the sub-rect where valid geometry lives, so walls still occlude
//! plates post-upscale. Either way the read needs the operator camera to carry
//! `TEXTURE_BINDING` on its depth texture usage, set in `build_operator_camera`
//! (camera.rs) — bevy only adds it itself for cameras with OcclusionCulling.

use std::collections::{HashMap, HashSet};

use bevy::asset::{embedded_asset, AssetServer, Handle};
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::{core_3d::CORE_3D_DEPTH_FORMAT, Core3d};
use bevy::image::Image;
use bevy::math::{FloatOrd, Mat4, Vec2, Vec3, Vec4};
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_resource::{
    binding_types::{
        sampler as smp_entry, texture_2d, texture_depth_2d, texture_depth_2d_multisampled,
        uniform_buffer,
    },
    BindGroup, BindGroupEntries, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntries, BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer,
    BufferBinding, BufferDescriptor, BufferInitDescriptor, BufferUsages, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, CompareFunction, DepthBiasState, DepthStencilState,
    FragmentState, FrontFace, IndexFormat, MultisampleState, PipelineCache, PolygonMode,
    PrimitiveState, PrimitiveTopology, RenderPassDescriptor, RenderPipelineDescriptor,
    SamplerBindingType, SamplerId, ShaderStages, ShaderType, StencilFaceState, StencilState,
    StoreOp, Texture, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType,
    TextureUsages, TextureViewDescriptor, TextureViewId, VertexFormat, VertexState, VertexStepMode,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::{
    render_asset::RenderAssets,
    texture::GpuImage,
    view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget},
    Extract, Render, RenderApp, RenderStartup, RenderSystems,
};

use crate::camera::OperatorCamera;
use crate::nameplate_billboard::{NameplateBillboard, PulseRegion};
pub use kuluu_render_core::debug_panels::{
    note_main_texture_flip, NameplateFrameSnap, NameplatePassDebug, NAMEPLATE_PASS_DEBUG,
    NAMEPLATE_SNAP_ZERO,
};
use kuluu_render_core::processed_frame_order::ProcessedFramePass;

/// Per-plate uniform. Byte layout must match nameplate_final.wesl `PlateUniform`:
/// model mat4 @ 0 (64 B), fade alpha f32 @ 64, faded region vec4 @ 80, to
/// [`PLATE_UNIFORM_SIZE`].
#[derive(ShaderType, Clone, Copy)]
pub struct PlateUniform {
    pub model: Mat4,
    pub fade_alpha: f32,
    /// Texture box `(u0, v0, u1, v1)` that takes the fade; the rest is opaque.
    pub fade_region: Vec4,
}

/// Per-view uniform for this frame's pass run: the clip matrix of the view
/// currently being drawn (the operator camera — see the gate in the draw system),
/// that projection's near plane, and the render-res/full-res scale the fragment stage
/// uses to map a full-res fragment onto the depth sub-rect under an upscaler.
#[derive(ShaderType, Clone, Copy)]
pub struct ViewUniform {
    pub clip_from_world: Mat4,
    pub near: f32,
    /// (render_res / target_size) per axis; (1.0, 1.0) when no upscaler is active.
    pub subrect_scale: Vec2,
}

/// Shader asset path. The file is embedded by the `embedded_asset!` call in
/// `NameplateFinalPassPlugin::build` (nameplate_final_pass.rs), so the path is
/// fixed to that embedded copy.
const NAMEPLATE_SHADER_PATH: &str = "embedded://kuluu_render_world/nameplate_final.wesl";

const PLATE_UNIFORM_SIZE: u32 = 96;
/// Byte layout of the view uniform (see nameplate_final.wesl `ViewUniform`):
/// clip matrix @ 0, near f32 @ 64, subrect_scale vec2 @ 72. The buffer has to be
/// at least encase's `min_size()` for ViewUniform — Mat4(64) + f32 + vec2 (align 8,
/// padded to offset 72) rounded up to the 16-byte struct alignment = 80; binding a
/// shorter slice fails wgpu validation with "Binding size ... less than minimum".
/// Same padding rule as PlateUniform.
const VIEW_UNIFORM_SIZE: u32 = 80;

/// The unit-quad geometry. Positions/uvs are the bevy_mesh `Rectangle` verbatim
/// (src/primitives/dim2.rs), so a plate projects identically to what core_3d
/// used to draw with the overlay camera. Interleaved pos(3)+uv(2) = 20 B stride.
const PLATE_VERTEX_DATA: [[f32; 5]; 4] = [
    [0.5, 0.5, 0.0, 1.0, 0.0],
    [-0.5, 0.5, 0.0, 0.0, 0.0],
    [-0.5, -0.5, 0.0, 0.0, 1.0],
    [0.5, -0.5, 0.0, 1.0, 1.0],
];

const PLATE_INDEX_DATA: [u32; 6] = [0, 1, 2, 0, 2, 3];

/// One bind-group entry set per plate: uniform @0 (this plate), view uniform @1
/// (shared buffer), texture @2 + sampler @3 — matches nameplate_final.wesl. The
/// view uniform is VERTEX_FRAGMENT: the vertex stage reads clip_from_world and
/// the MSAA manual-depth-test path in the fragment stage reads .near to turn
/// stored reversed-Z depth into a view distance — the layout has to cover every
/// stage that touches the binding or wgpu rejects the pipeline ("group 0
/// binding 1 not available … visibility flags don't include the shader stage").
fn plate_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "nameplate_final_pass_bgl",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<PlateUniform>(false).visibility(ShaderStages::VERTEX),
                uniform_buffer::<ViewUniform>(false).visibility(ShaderStages::VERTEX_FRAGMENT),
                texture_2d(TextureSampleType::Float { filterable: true }),
                smp_entry(SamplerBindingType::Filtering),
            ),
        ),
    )
}

/// Bind-group entry for group 1 — the view's scene depth, shared by every plate of a
/// tick (one bind group, rebuilt per frame while MSAA is on). The single-sample variant
/// leaves this slot unbound and tests the attached depth buffer in hardware instead.
/// The entry is multi-sample scene depth, read with per-sample textureLoad in the
/// fragment shader (see nameplate_final.wesl). textureLoad needs no sampler, so this
/// group is a lone texture binding, paired with bevy's own prepass BGL entry for the
/// same buffer. (One-element tuple keeps the same `sequential` constructor the rest
/// of the file uses.)
fn depth_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "nameplate_final_pass_depth_bgl",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_depth_2d_multisampled(),),
        ),
    )
}

/// Group-1 layout for the upscaler sub-rect test: the SAME scene depth buffer,
/// single-sample, bound as a plain texture the fragment stage loads at scaled
/// coordinates. Same lone-texture shape as [`depth_bgl_descriptor`].
fn ss_depth_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "nameplate_final_pass_ss_depth_bgl",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_depth_2d(),)),
    )
}

/// The frame copy an additive quad reads. It is the last group of that pipeline: group 1 when the
/// depth buffer is attached, group 2 behind the scene-depth group otherwise.
fn behind_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "nameplate_final_pass_behind_bgl",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_2d(TextureSampleType::Float { filterable: false }),),
        ),
    )
}

/// The copy of the processed frame behind the next additive quad. It lives only while a frame
/// draws such a quad, and follows the size and format of the target.
struct BehindCopy {
    texture: Texture,
    bind_group: BindGroup,
}

impl BehindCopy {
    fn fits(&self, target: &Texture) -> bool {
        self.texture.size() == target.size() && self.texture.format() == target.format()
    }

    fn new(device: &RenderDevice, layout: &BindGroupLayout, target: &Texture) -> Self {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("nameplate_final_pass_behind"),
            size: target.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: target.format(),
            usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(
            "nameplate_final_pass_behind_binding",
            layout,
            &BindGroupEntries::sequential((&view,)),
        );
        Self {
            texture,
            bind_group,
        }
    }
}

/// GPU handles shared by the whole pass (created once at RenderStartup).
#[derive(Resource)]
pub struct NameplatePassGpu {
    pub shader: Handle<Shader>,
    /// Shared between bind groups AND the pipeline descriptor (single source of
    /// truth for the layout shape).
    pub bgl_descriptor: BindGroupLayoutDescriptor,
    /// Group 1: this view's multi-sample scene depth (a lone texture — the
    /// per-sample textureLoad path needs no sampler).
    pub depth_bgl_descriptor: BindGroupLayoutDescriptor,
    /// Group 1 for the upscaler sub-rect test: the same buffer, single-sample.
    pub ss_depth_bgl_descriptor: BindGroupLayoutDescriptor,
    /// The last group of the additive pipeline: the frame behind the quad.
    pub behind_bgl_descriptor: BindGroupLayoutDescriptor,
    pub vertex_buffer: Buffer,
    pub index_buffer: Buffer,
    /// Written once per frame by the draw system (the current view's clip matrix);
    /// every bind group references it at offset 0.
    pub view_uniforms: Buffer,
}

impl NameplatePassGpu {
    fn new(device: &RenderDevice, asset_server: &AssetServer) -> Self {
        let bgl_descriptor = plate_bgl_descriptor();
        let depth_bgl_descriptor = depth_bgl_descriptor();
        let ss_depth_bgl_descriptor = ss_depth_bgl_descriptor();
        let behind_bgl_descriptor = behind_bgl_descriptor();

        let mut vertex_bytes: Vec<u8> = Vec::with_capacity(PLATE_VERTEX_DATA.len() * 20);
        for v in PLATE_VERTEX_DATA {
            for f in v {
                vertex_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
        let mut index_bytes: Vec<u8> = Vec::with_capacity(PLATE_INDEX_DATA.len() * 4);
        for i in PLATE_INDEX_DATA {
            index_bytes.extend_from_slice(&i.to_le_bytes());
        }

        let vertex_buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("nameplate_final_pass_vertices"),
            contents: &vertex_bytes,
            usage: BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("nameplate_final_pass_indices"),
            contents: &index_bytes,
            usage: BufferUsages::INDEX,
        });
        let view_uniforms = device.create_buffer(&BufferDescriptor {
            label: Some("nameplate_final_pass_view_uniforms"),
            size: VIEW_UNIFORM_SIZE as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shader = asset_server.load::<Shader>(NAMEPLATE_SHADER_PATH);

        Self {
            shader,
            bgl_descriptor,
            depth_bgl_descriptor,
            ss_depth_bgl_descriptor,
            behind_bgl_descriptor,
            vertex_buffer,
            index_buffer,
            view_uniforms,
        }
    }
}

/// Pipeline descriptor. Keyed on (target format, depth mode, MSAA sample count):
/// this pass draws single-sample after all effects (the current main side
/// holds the resolved, processed image) and depth is Bevy's fixed 3D format
/// everywhere. `Hardware` attaches the scene depth for a hardware GreaterEqual test;
/// `Gather` (MSAA on — the multi-sample buffer cannot sit beside a 1× color attachment
/// in one pass) compiles the MANUAL_DEPTH_TEST shader def, moving the same test into
/// the fragment stage where per-sample textureLoad reads the pixel's sub-sampled scene
/// depths; `Subrect` (an upscaler is active — MainPassResolutionOverride present)
/// binds the single-sample scene depth as a texture and tests it in the fragment stage
/// at render-res sub-rect coordinates: under SR the main pass only wrote geometry into
/// the top-left render-resolution corner of the full-size depth buffer, so every
/// full-res fragment is mapped down into that corner before the load — walls still
/// occlude plates post-upscale. Group 1 (the depth binding) is set on the Gather and
/// Subrect runs only.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum PlateDepthMode {
    /// Single-sample view: scene depth attached, hardware GreaterEqual.
    Hardware,
    /// MSAA view: no attachment, shader-side per-sample textureLoad test (group 1).
    Gather,
    /// Upscaled view: shader-side nearest load at the render-res sub-rect pixel
    /// (group 1; single-sample depth unless a future upscaler runs multisampled).
    Subrect,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct PlatePipelineKey {
    format: TextureFormat,
    depth: PlateDepthMode,
    msaa: Msaa,
    additive: bool,
}

/// Retains compiled variants across target changes without retaining target identities.
/// Finite format, depth, MSAA and blend values bound the keys; render-system teardown releases this lookup.
#[derive(Default)]
struct PlatePipelines(HashMap<PlatePipelineKey, CachedRenderPipelineId>);

impl PlatePipelines {
    fn get_or_queue(
        &mut self,
        key: PlatePipelineKey,
        queue: impl FnOnce() -> CachedRenderPipelineId,
    ) -> CachedRenderPipelineId {
        *self.0.entry(key).or_insert_with(queue)
    }
}

/// The MSAA sample count feeds the manual variants: they read exactly that many
/// sub-samples per pixel via textureLoad when > 1 (WGSL forbids textureGather on
/// multisampled depth); Subrect with samples == 1 takes the single-load path
/// instead. Bevy's Msaa is 1/2/4/8; the shader falls back to a 4-sample loop if
/// no MSAA_SAMPLES_N def is set.
///
/// Shader defs: the manual-occlusion variants compile MANUAL_DEPTH_TEST; Hardware
/// does not reference group 1. A bare def name is a Bool(name, true) — exactly
/// what #ifdef in the shader expects. Subrect adds SUBRECT_SCALE (map fragment
/// coords into the render-res sub-rect) and SINGLE_SAMPLE_DEPTH when the view is
/// single-sample (the upscaler case today: DLSS forces MSAA off). The sample-
/// count def matches the view: Bevy reports 1/2/4/8; 2 and 8 need a def, 4 is
/// the shader's fallback so no def is emitted, and any other value silently uses
/// the 4-sample fallback rather than panicking.
///
/// Blend is premultiplied (ONE / ONE_MINUS_SRC_ALPHA) over the processed scene —
/// identical to what AlphaMode::Premultiplied produced in core_3d. An additive quad
/// ([`FinalPassQuad::additive`]) adds to the stored bytes behind it, which no blend state can do
/// on a linear target. Its shader reads a copy of the frame and writes the sum, so the blend
/// replaces the colour and keeps the target alpha.
/// Group 1 (the
/// scene depth) is bound for Gather and Subrect only: Hardware leaves slot 1
/// unbound at draw time, so declaring a depth BGL in its layout makes wgpu
/// reject the draw with "the current set RenderPipeline expects a BindGroup to
/// be set at index 1". The layout has to match the actual bindings, not the
/// union across modes; Subrect picks the single-sample BGL unless a future
/// upscaler runs multisampled, and Gather runs with samples > 1.
///
/// Depth: Bevy's depth is reversed-Z (closer = LARGER), so nearer-geometry-
/// occludes tests GreaterEqual — the same convention the skybox and zone
/// materials use. No depth write: plate-vs-plate order comes from the CPU sort,
/// not the buffer.
fn plate_pipeline_descriptor(
    shader: &Handle<Shader>,
    bgl: &BindGroupLayoutDescriptor,
    depth_bgl: &BindGroupLayoutDescriptor,
    ss_depth_bgl: &BindGroupLayoutDescriptor,
    behind_bgl: &BindGroupLayoutDescriptor,
    target_format: TextureFormat,
    mode: PlateDepthMode,
    samples: u32,
    additive: bool,
) -> RenderPipelineDescriptor {
    let mut shader_defs: Vec<bevy::shader::ShaderDefVal> = match mode {
        PlateDepthMode::Hardware => Vec::new(),
        PlateDepthMode::Gather | PlateDepthMode::Subrect => vec!["MANUAL_DEPTH_TEST".into()],
    };
    if matches!(mode, PlateDepthMode::Subrect) {
        shader_defs.push("SUBRECT_SCALE".into());
        if samples == 1 {
            shader_defs.push("SINGLE_SAMPLE_DEPTH".into());
        }
    }
    if additive {
        shader_defs.push("STORED_BYTE_ADD".into());
    }
    let manual_loop = !matches!(mode, PlateDepthMode::Hardware)
        && !(matches!(mode, PlateDepthMode::Subrect) && samples == 1);
    if manual_loop {
        match samples {
            2 => shader_defs.push("MSAA_SAMPLES_2".into()),
            8 => shader_defs.push("MSAA_SAMPLES_8".into()),
            _ => {}
        }
    }
    let vertex_layout = VertexBufferLayout::from_vertex_formats(
        VertexStepMode::Vertex,
        [VertexFormat::Float32x3, VertexFormat::Float32x2],
    );

    let premult = BlendComponent {
        operation: BlendOperation::Add,
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
    };
    let blend = if additive {
        BlendState {
            color: BlendComponent {
                operation: BlendOperation::Add,
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::Zero,
            },
            alpha: BlendComponent {
                operation: BlendOperation::Add,
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::One,
            },
        }
    } else {
        BlendState {
            color: premult,
            alpha: premult,
        }
    };

    RenderPipelineDescriptor {
        label: Some("nameplate_final_pass".into()),
        layout: {
            let depth_layout = match mode {
                PlateDepthMode::Hardware => None,
                PlateDepthMode::Gather => Some(depth_bgl.clone()),
                PlateDepthMode::Subrect if samples > 1 => Some(depth_bgl.clone()),
                PlateDepthMode::Subrect => Some(ss_depth_bgl.clone()),
            };
            let behind_layout = additive.then(|| behind_bgl.clone());
            [Some(bgl.clone()), depth_layout, behind_layout]
                .into_iter()
                .flatten()
                .collect()
        },
        immediate_size: 0,
        vertex: VertexState {
            constants: Default::default(),
            shader: shader.clone(),
            shader_defs: shader_defs.clone(),
            entry_point: Some("vs".into()),
            buffers: vec![vertex_layout],
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            front_face: FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: PolygonMode::Fill,
            ..Default::default()
        },
        depth_stencil: if matches!(mode, PlateDepthMode::Hardware) {
            Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: StencilState {
                    front: StencilFaceState::IGNORE,
                    back: StencilFaceState::IGNORE,
                    read_mask: 0,
                    write_mask: 0,
                },
                bias: DepthBiasState {
                    constant: 0,
                    slope_scale: 0.0,
                    clamp: 0.0,
                },
            })
        } else {
            None
        },
        multisample: MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(FragmentState {
            constants: Default::default(),
            shader: shader.clone(),
            shader_defs,
            entry_point: Some("fs".into()),
            targets: vec![Some(ColorTargetState {
                format: target_format,
                blend: Some(blend),
                write_mask: ColorWrites::ALL,
            })],
        }),
        zero_initialize_workgroup_memory: true,
    }
}

/// A camera-facing textured quad that another owner draws in this pass, so it
/// shares the plates' depth test and far-to-near blend order. The entity's
/// GlobalTransform places and sizes the unit quad, as a plate's does; the
/// texture holds premultiplied texels.
#[derive(Component, Clone, Debug)]
pub struct FinalPassQuad {
    pub texture: Handle<Image>,
    /// Fade multiplier, 0 to 1.
    pub alpha: f32,
    /// Yalms the quad sorts behind its own position, along the view direction.
    /// A plate at the same depth then blends over it.
    pub sort_behind: f32,
    /// Adds its colour to the stored bytes behind it instead of covering them.
    pub additive: bool,
}

/// CPU description of one drawable plate for the current frame. `matrix` is the
/// billboard's GlobalTransform — the unit quad scaled to world size and rotated
/// camera-facing, the same quad core_3d drew through the overlay camera.
pub struct PlateDraw {
    entity: Entity,
    matrix: Mat4,
    /// World position of the plate center; only used for view-depth sorting.
    center: Vec3,
    alpha: f32,
    fade_region: Vec4,
    texture_handle: Handle<Image>,
    additive: bool,
    binding: Option<PlateBinding>,
}

/// GPU handles for one plate. The uniform buffer contents are rewritten every
/// frame by `prepare_nameplate_bindings` (matrix/alpha change with movement).
///
/// `texture_view` is the id of the GpuImage view the bind group was built
/// against. A billboard re-raster re-inserts its Image under the SAME asset
/// handle, and bevy's render-asset prepare answers that with a NEW GpuImage
/// (new wgpu texture + view); the prior one stays alive only because this bind
/// group holds it. Keying the cache on entity alone therefore pinned every
/// plate to its very first bake (the white spawn fallback) until the entity
/// despawned; `prepare_nameplate_bindings` compares this id against the
/// handle's current view each tick and rebuilds the bind group on mismatch.
#[derive(Clone)]
pub struct PlateBinding {
    uniforms: Buffer,
    bind_group: BindGroup,
    texture_view: TextureViewId,
    sampler: SamplerId,
}

/// Render-side description of everything drawable this frame, plus the one view
/// the pass may run under. Built by `extract_nameplates` (ExtractSchedule),
/// bindings attached in `prepare_nameplate_bindings`.
#[derive(Resource, Default)]
pub struct NameplateFinalPassData {
    pub operator_cam: Option<Entity>,
    pub plates: Vec<PlateDraw>,
}

/// Ticks between two debug log lines of the pass order counters.
const PASS_ORDER_LOG_TICKS: u64 = 120;

/// ExtractSchedule (render sub-app): snapshot the main-world billboards — pose,
/// fade, texture id, visibility — into render-side draw data. Runs after the
/// whole main schedule, so GlobalTransforms already include this frame's
/// billboard update and the fixed-loop interpolation tail. Hidden billboards
/// (culled by the depth-ramp legibility check upstream) are skipped before any
/// GPU work.
fn extract_nameplates(
    mut data: ResMut<NameplateFinalPassData>,
    operator_cameras: Extract<Query<Entity, With<OperatorCamera>>>,
    plate_q: Extract<
        Query<(
            Entity,
            &GlobalTransform,
            &NameplateBillboard,
            &MeshMaterial3d<StandardMaterial>,
            &Visibility,
            Option<&PulseRegion>,
        )>,
    >,
    quad_q: Extract<Query<(Entity, &GlobalTransform, &FinalPassQuad, &Visibility)>>,
    materials: Extract<Res<Assets<StandardMaterial>>>,
    bb_debug: Extract<Res<crate::nameplate_billboard::NameplateBillboardDebug>>,
) {
    data.operator_cam = operator_cameras.iter().next();

    let mut hidden = 0u32;
    {
        let mut dbg = NAMEPLATE_PASS_DEBUG
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        dbg.prev = dbg.cur;
        dbg.frame += 1;
        if dbg.prev.draws > 0 {
            dbg.drawn_ticks += 1;
            dbg.flip_ticks += u64::from(dbg.prev.main_flips > 0);
            dbg.flip_first_ticks += u64::from(dbg.prev.main_flips_before_draw > 0);
        }
        if dbg.frame.is_multiple_of(PASS_ORDER_LOG_TICKS) {
            tracing::debug!(
                ticks = dbg.frame,
                drawn = dbg.drawn_ticks,
                flipped = dbg.flip_ticks,
                flipped_first = dbg.flip_first_ticks,
                "nameplate pass order"
            );
        }
        dbg.cur = NameplateFrameSnap::default();
        dbg.cur.operator_cam = data.operator_cam.is_some();
    }

    let mut plates = std::mem::take(&mut data.plates);
    plates.clear();
    for (entity, gt, np, mat_ref, vis, region) in &plate_q {
        if matches!(vis, Visibility::Hidden) {
            hidden += 1;
            continue;
        }
        let Some(mat) = materials.get(&mat_ref.0) else {
            continue;
        };
        let Some(tex) = mat.base_color_texture.clone() else {
            continue;
        };
        plates.push(PlateDraw {
            entity,
            matrix: gt.to_matrix(),
            center: gt.translation(),
            alpha: np.last_alpha.clamp(0.0, 1.0),
            fade_region: region.copied().unwrap_or_default().0,
            texture_handle: tex.clone(),
            additive: false,
            binding: None,
        });
    }
    for (entity, gt, quad, vis) in &quad_q {
        if matches!(vis, Visibility::Hidden) || quad.alpha <= 0.0 {
            continue;
        }
        // The quad faces the camera, so its forward axis is the view direction.
        plates.push(PlateDraw {
            entity,
            matrix: gt.to_matrix(),
            center: gt.translation() + gt.forward() * quad.sort_behind,
            alpha: quad.alpha.min(1.0),
            fade_region: PulseRegion::default().0,
            texture_handle: quad.texture.clone(),
            additive: quad.additive,
            binding: None,
        });
    }
    data.plates = plates;
    {
        let mut dbg = NAMEPLATE_PASS_DEBUG
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        dbg.cur.plates_total = data.plates.len() as u32;
        dbg.cur.hidden = hidden;
        dbg.cur.bb_total = bb_debug.total;
        dbg.cur.bb_hide_self = bb_debug.hide_self;
        dbg.cur.bb_hidden_status = bb_debug.hidden_status;
        dbg.cur.bb_hidden_depth = bb_debug.hidden_depth;
        dbg.cur.bb_visible = bb_debug.visible;
        dbg.cur.bb_despawned = bb_debug.despawned;
    }
}

/// Render schedule (Prepare set): resolve each plate's GpuImage and build/reuse
/// its bind group, then push this frame's matrix+alpha into its uniform buffer.
///
/// The handle's CURRENT GpuImage is resolved every tick, not just on a cache
/// miss: a re-raster (colour fix, hp move, marker change) swaps the GpuImage
/// behind the same handle, and a bind group built against the prior one keeps
/// drawing the prior bake. While the replacement is still uploading
/// (None / !had_data) the existing binding stays in use, so the plate does not
/// blink during the swap. A texture/sampler swap rebuilds only the bind group;
/// the uniform buffer is texture-independent. Bindings of plates that left the
/// data are dropped (the GPU objects die with the wrappers), and this frame's
/// uniforms are rewritten for every plate that has a binding. The GpuImage
/// cache count stands in for a RenderAssets length, which bevy 0.19 does not
/// expose.
fn prepare_nameplate_bindings(
    mut data: ResMut<NameplateFinalPassData>,
    gpu: Res<NameplatePassGpu>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    mut cache: Local<HashMap<Entity, PlateBinding>>,
) {
    let bind_group_layout = pipeline_cache.get_bind_group_layout(&gpu.bgl_descriptor);

    let mut no_gpu_image = 0u32;
    let mut not_had_data = 0u32;
    let mut rebound = 0u32;
    for plate in &mut data.plates {
        let current = match gpu_images.get(plate.texture_handle.id()) {
            Some(img) if img.had_data => Some(img),
            Some(_) => {
                not_had_data += 1;
                None
            }
            None => {
                no_gpu_image += 1;
                None
            }
        };

        if let Some(img) = current {
            let view_id = img.texture_view.id();
            let sampler_id = img.sampler.id();
            match cache.get_mut(&plate.entity) {
                Some(existing)
                    if existing.texture_view == view_id && existing.sampler == sampler_id => {}
                Some(existing) => {
                    existing.bind_group = plate_bind_group(
                        &device,
                        &bind_group_layout,
                        &existing.uniforms,
                        &gpu.view_uniforms,
                        img,
                    );
                    existing.texture_view = view_id;
                    existing.sampler = sampler_id;
                    rebound += 1;
                }
                None => {
                    let uniforms = device.create_buffer(&BufferDescriptor {
                        label: Some("nameplate_plate_uniforms"),
                        size: PLATE_UNIFORM_SIZE as u64,
                        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    let bind_group = plate_bind_group(
                        &device,
                        &bind_group_layout,
                        &uniforms,
                        &gpu.view_uniforms,
                        img,
                    );
                    cache.insert(
                        plate.entity,
                        PlateBinding {
                            uniforms,
                            bind_group,
                            texture_view: view_id,
                            sampler: sampler_id,
                        },
                    );
                }
            }
        }

        if let Some(b) = cache.get(&plate.entity) {
            plate.binding = Some(b.clone());
        }
    }

    let live: HashSet<Entity> = data.plates.iter().map(|p| p.entity).collect();
    cache.retain(|e, _| live.contains(e));

    let mut bound = 0u32;
    for plate in &data.plates {
        if let Some(b) = &plate.binding {
            bound += 1;
            queue_write(
                &queue,
                &b.uniforms,
                0,
                &plate_uniform_bytes(&plate.matrix, plate.alpha, plate.fade_region),
            );
        }
    }

    {
        let mut dbg = NAMEPLATE_PASS_DEBUG
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        dbg.cur.no_gpu_image = no_gpu_image;
        dbg.cur.not_had_data = not_had_data;
        dbg.cur.bound = bound;
        dbg.cur.rebound = rebound;
        dbg.cur.gpu_images_total = gpu_images.iter().count() as u32;
    }
}

/// The per-plate bind group: [plate uniforms, view uniforms, plate texture,
/// plate sampler] in `plate_bgl_descriptor` order. Split out so a texture swap
/// can rebuild exactly this without touching the uniform buffer.
fn plate_bind_group(
    device: &RenderDevice,
    layout: &BindGroupLayout,
    uniforms: &Buffer,
    view_uniforms: &Buffer,
    img: &GpuImage,
) -> BindGroup {
    device.create_bind_group(
        "nameplate_plate_binding",
        layout,
        &BindGroupEntries::sequential((
            BufferBinding {
                buffer: uniforms,
                offset: 0,
                size: None,
            },
            BufferBinding {
                buffer: view_uniforms,
                offset: 0,
                size: None,
            },
            &img.texture_view,
            &img.sampler,
        )),
    )
}

/// [model mat4 (64 B)][fade alpha f32 @ 64][zero pad][fade region vec4 @ 80] —
/// the exact layout nameplate_final.wesl's PlateUniform reads. Factored out so a
/// unit test pins it.
fn plate_uniform_bytes(
    model: &Mat4,
    fade_alpha: f32,
    fade_region: Vec4,
) -> [u8; PLATE_UNIFORM_SIZE as usize] {
    let mut bytes = [0u8; PLATE_UNIFORM_SIZE as usize];
    for (i, c) in model.to_cols_array().iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&c.to_le_bytes());
    }
    bytes[64..68].copy_from_slice(&fade_alpha.to_le_bytes());
    for (i, c) in fade_region.to_array().iter().enumerate() {
        bytes[80 + i * 4..84 + i * 4].copy_from_slice(&c.to_le_bytes());
    }
    bytes
}

/// [clip mat4 (64 B)][near f32 @ 64][subrect_scale vec2 @ 72] — the exact
/// layout nameplate_final.wesl's ViewUniform reads. Factored out so a unit test pins it.
fn view_uniform_bytes(
    clip: Mat4,
    near: f32,
    subrect_scale: Vec2,
) -> [u8; VIEW_UNIFORM_SIZE as usize] {
    let mut bytes = [0u8; VIEW_UNIFORM_SIZE as usize];
    for (i, c) in clip.to_cols_array().iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&c.to_le_bytes());
    }
    bytes[64..68].copy_from_slice(&near.to_le_bytes());
    bytes[72..76].copy_from_slice(&subrect_scale.x.to_le_bytes());
    bytes[76..80].copy_from_slice(&subrect_scale.y.to_le_bytes());
    bytes
}

/// wgpu-queue write through Bevy's wrapped queue/buffer types. The tracked
/// encoder used by the pass is flushed to this same queue later (submit phase),
/// so a direct write here lands before the draws that reference it.
fn queue_write(queue: &RenderQueue, buffer: &Buffer, offset: u64, data: &[u8]) {
    queue.write_buffer(buffer, offset, data);
}

/// Core3d sub-schedule (per camera run): draw the plates into the CURRENT view's
/// processed main texture — after all post effects, before upscaling writes the
/// window. Gated to the operator camera; every other 3D camera (launcher,
/// minimap bake, ...) runs its own Core3d schedule and skips.
///
/// The gate: only the operator camera's PRIMARY view carries plates. Note that
/// `view.entity()` (CurrentView) is a RENDER-world view entity and does not
/// equal a main-world camera Entity — match via retained_view_entity instead.
/// subview_index 0 keeps this same camera's shadow-cascade subviews out of the
/// pass (they share the main entity but draw into depth targets, not the
/// scene).
///
/// The unsampled main texture is single-sample (MSAA resolves into it), so the
/// color attachment here is count 1 in every mode. Scene depth can only be
/// ATTACHED when the view itself is single-sample — with MSAA on, the
/// multi-sample depth buffer cannot sit beside a 1-sample color attachment in
/// one pass; that variant instead compiles the fragment's per-sample
/// textureLoad test against the same buffer (see nameplate_final.wesl). Under
/// an upscaler (DLSS sets MainPassResolutionOverride) neither of those is
/// sound: this pass runs post-upscale at full res while the depth buffer only
/// holds valid geometry in its render-res sub-rect (bevy sizes the TEXTURE
/// from physical_target_size, so no size mismatch — just stale content past
/// the sub-rect). Subrect mode instead maps every fragment down into that
/// sub-rect and loads it, so walls still occlude plates. Deliberately NO
/// viewport in any mode: this pass positions plates in the CURRENT
/// (post-upscale) target's clip space, so under DLSS a
/// MainPassResolutionOverride viewport would squish every plate into the
/// render-res corner of the full-res image. The mode check comes first because
/// it decides both pipeline and attachments; MSAA is forced off under DLSS
/// anyway, but override-first keeps this correct for any future upscaler that
/// runs multisampled. Non-upscaled views did not have an override, so the
/// viewport absence is a no-op for them.
///
/// Blend order: far-to-near in current view space — with premultiplied
/// blending the NEAREST plate must draw LAST, over everything behind it.
/// `center` is already WORLD space (GlobalTransform::translation at extract),
/// so the VIEW matrix projects it to view-space z; feeding it through
/// world_from_view double-transforms it. View-space z is negative in front of
/// the camera: most-negative = farthest, drawn first. ExtractedView only
/// carries world_from_view (a GlobalTransform), so invert once and reuse for
/// every comparison.
///
/// The clip matrix: written before the pass is recorded (same queue, earlier
/// position) so GPU order holds even though the tracked encoder's buffer is
/// submitted at the Submit phase. `ExtractedView.world_from_view` is the
/// camera frame's LOCAL-TO-WORLD matrix — Bevy inverts it before building its
/// own clip matrix (see `prepare_view_uniforms`, bevy_render 0.19:
/// `view_from_world = world_from_view.inverse(); clip = P * view_from_world`).
/// Feeding the non-inverted form projects every plate through the camera's own
/// frame instead of through the camera: plates land ~an order of magnitude off
/// NDC in every MSAA/scale/TAA configuration while still issuing green draw
/// counters. Reuse the same `view_from_world` the sort above already derives.
///
/// The near plane (manual-depth paths: fragment distances are `near /
/// depth_value`): Bevy's perspective-infinite-reverse projection stores `near`
/// at column 3, row z (bevy_render's own doc on
/// ExtractedView.clip_from_view). The sub-rect scale is render resolution over
/// the full target extent; the depth texture is sized from physical_target_size,
/// so its size is the full-res denominator, with (1, 1) when no override is
/// active.
///
/// The pipeline key includes `samples` so cycling MSAA 2x -> 4x -> 8x compiles
/// a fresh pipeline per level (each variant's sample loop is a compile-time
/// constant). Hardware ignores the sample count on the shader side, but keying
/// on it costs nothing and avoids any special-casing. While the pipeline is
/// still compiling (first frame or two) the pass returns early — plates
/// reappear next tick, and a compile failure surfaces as a RenderError and
/// quits the app.
///
/// Color: the CURRENT main side after all effects. `get_unsampled_color_attachment`
/// is the plain single-sample view with Load semantics from here on (the first
/// pass of the frame cleared it) — no MSAA resolve interference when MSAA is
/// on, and exactly the processed image when it is off. Depth: LOAD what
/// geometry wrote; storing it back keeps later passes seeing the same "already
/// used" state (no re-clear). The farthest plate's clip position is mirrored to
/// the debug snapshot: ndc xy inside [-1, 1] with w > 0 means on screen; glam
/// has no Mat4*Vec3, so project with a w=1 Vec4. Manual-depth runs (Gather,
/// Subrect) share one bind group for this view's scene depth, rebuilt each
/// tick — a single handle that tracks target/MSAA changes without cache
/// bookkeeping, living to the end of the function because the tracked pass
/// retains every binding set on it until its scope. Only Hardware attaches the
/// depth buffer; Gather and Subrect read it as a texture in the fragment stage
/// (see `PlateDepthMode`).
///
/// An additive quad reads the frame behind it, so the pass ends before each one and the frame is
/// copied. Two overlapping echoes then both add.
#[allow(clippy::type_complexity)]
fn draw_nameplate_final_pass(
    view: ViewQuery<(
        &ExtractedView,
        Option<&MainPassResolutionOverride>,
        &ViewTarget,
        &ViewDepthStencilTexture,
        Option<&Msaa>,
    )>,
    data: Res<NameplateFinalPassData>,
    gpu: Res<NameplatePassGpu>,
    device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
    queue: Res<RenderQueue>,
    mut ctx: RenderContext,
    mut pipelines: Local<PlatePipelines>,
    mut behind: Local<Option<BehindCopy>>,
) {
    let (ev, resolution_override, target, depth, msaa) = view.into_inner();
    let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else {
        return;
    };

    let Some(operator_cam) = data.operator_cam else {
        return;
    };
    if ev.retained_view_entity.main_entity.id() != operator_cam
        || ev.retained_view_entity.subview_index != 0
    {
        return;
    }

    let msaa = msaa.copied().unwrap_or(Msaa::Off);
    let samples = msaa.samples();
    let mode = if resolution_override.is_some() {
        PlateDepthMode::Subrect
    } else if samples > 1 {
        PlateDepthMode::Gather
    } else {
        PlateDepthMode::Hardware
    };

    let mut draws: Vec<&PlateDraw> = data.plates.iter().filter(|p| p.binding.is_some()).collect();
    if draws.is_empty() {
        return;
    }
    let view_from_world = ev.world_from_view.to_matrix().inverse();
    draws.sort_by(|a, b| {
        let za = (view_from_world * a.center.extend(1.0)).z;
        let zb = (view_from_world * b.center.extend(1.0)).z;
        FloatOrd(za).cmp(&FloatOrd(zb))
    });

    let clip = ev
        .clip_from_world
        .unwrap_or_else(|| ev.clip_from_view * view_from_world);
    let near = ev.clip_from_view.col(3).z;
    let subrect_scale = match resolution_override {
        Some(ovr) => {
            let ext = depth.texture().size();
            Vec2::new(
                ovr.0.x as f32 / ext.width.max(1) as f32,
                ovr.0.y as f32 / ext.height.max(1) as f32,
            )
        }
        None => Vec2::ONE,
    };
    queue_write(
        &queue,
        &gpu.view_uniforms,
        0,
        &view_uniform_bytes(clip, near, subrect_scale),
    );

    {
        let mut dbg = NAMEPLATE_PASS_DEBUG
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        dbg.cur.reached_draw = true;
        dbg.cur.main_flips_before_draw = dbg.cur.main_flips;
        dbg.cur.samples = samples;
    }

    let key = PlatePipelineKey {
        format: target.main_texture_format(),
        depth: mode,
        msaa,
        additive: false,
    };
    let mut queue_variant = |key: PlatePipelineKey| {
        pipelines.get_or_queue(key, || {
            pipeline_cache.queue_render_pipeline(plate_pipeline_descriptor(
                &gpu.shader,
                &gpu.bgl_descriptor,
                &gpu.depth_bgl_descriptor,
                &gpu.ss_depth_bgl_descriptor,
                &gpu.behind_bgl_descriptor,
                key.format,
                key.depth,
                key.msaa.samples(),
                key.additive,
            ))
        })
    };
    let pipeline_id = queue_variant(key);
    let additive_pipeline_id = queue_variant(PlatePipelineKey {
        additive: true,
        ..key
    });

    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id) else {
        {
            let mut dbg = NAMEPLATE_PASS_DEBUG
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            dbg.cur.draws = 0;
            dbg.cur.pipeline_ready = false;
            dbg.cur.pipeline_id = Some(pipeline_id.id());
            dbg.cur.target_fmt = Some(key.format);
        }
        return;
    };

    {
        let mut dbg = NAMEPLATE_PASS_DEBUG
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        dbg.cur.draws = draws.len() as u32;
        dbg.cur.pipeline_ready = true;
        dbg.cur.pipeline_id = Some(pipeline_id.id());
        dbg.cur.target_fmt = Some(key.format);
        if let Some(far) = draws.first() {
            let c = clip * far.center.extend(1.0);
            dbg.cur.far_alpha = far.alpha;
            dbg.cur.far_w = c.w;
            if c.w != 0.0 {
                dbg.cur.far_ndc_x = c.x / c.w;
                dbg.cur.far_ndc_y = c.y / c.w;
            }
        }
    }

    let depth_bg = match mode {
        PlateDepthMode::Hardware => None,
        _ => {
            let bgl_desc = if matches!(mode, PlateDepthMode::Subrect) && samples == 1 {
                &gpu.ss_depth_bgl_descriptor
            } else {
                &gpu.depth_bgl_descriptor
            };
            let bgl = pipeline_cache.get_bind_group_layout(bgl_desc);
            Some(device.create_bind_group(
                "nameplate_final_pass_depth_binding",
                &bgl,
                &BindGroupEntries::sequential((depth_view,)),
            ))
        }
    };

    let additive_pipeline = pipeline_cache.get_render_pipeline(additive_pipeline_id);
    let frame = target.main_texture();
    if !draws.iter().any(|p| p.additive) {
        *behind = None;
    } else if !behind.as_ref().is_some_and(|copy| copy.fits(frame)) {
        let layout = pipeline_cache.get_bind_group_layout(&gpu.behind_bgl_descriptor);
        *behind = Some(BehindCopy::new(&device, &layout, frame));
    }

    for run in draws.chunk_by(|a, b| !a.additive && !b.additive) {
        // An additive quad waits for its pipeline; a covering draw would be wrong.
        let copy = behind.as_ref().filter(|_| run[0].additive);
        let run_pipeline = if run[0].additive {
            additive_pipeline
        } else {
            Some(pipeline)
        };
        let Some(run_pipeline) = run_pipeline else {
            continue;
        };
        if let Some(copy) = copy {
            ctx.command_encoder().copy_texture_to_texture(
                frame.as_image_copy(),
                copy.texture.as_image_copy(),
                frame.size(),
            );
        }
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("nameplate_final_pass"),
            color_attachments: &[Some(target.get_unsampled_color_attachment())],
            depth_stencil_attachment: if matches!(mode, PlateDepthMode::Hardware) {
                Some(depth.get_attachment(StoreOp::Store))
            } else {
                None
            },
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(run_pipeline);
        if let Some(bg) = &depth_bg {
            pass.set_bind_group(1, bg, &[]);
        }
        if let Some(copy) = copy {
            let group = if depth_bg.is_some() { 2 } else { 1 };
            pass.set_bind_group(group, &copy.bind_group, &[]);
        }
        pass.set_index_buffer(gpu.index_buffer.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(0, gpu.vertex_buffer.slice(..));
        for binding in run.iter().filter_map(|plate| plate.binding.as_ref()) {
            pass.set_bind_group(0, &binding.bind_group, &[]);
            pass.draw_indexed(0..6, 0, 0..1);
        }
    }
}

/// RenderStartup: the device exists by now — build the shared GPU objects.
fn init_nameplate_pass_gpu(
    mut commands: Commands,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(NameplatePassGpu::new(&device, &asset_server));
}

/// No RenderErrorHandler override in build: any render error (validation,
/// pipeline compile failure, ...) hits bevy's default handler and quits the
/// app with full detail — failures have to crash loudly, not get swallowed.
///
/// The draw system is the last member of
/// [`kuluu_render_core::processed_frame_order::ProcessedFramePass`]: after every post
/// effect and after the passes that flip or rewrite the processed frame,
/// before the interface passes and before upscaling writes the window. It
/// runs once per Camera3d and is gated to the operator inside. The interface
/// composites over the plates, so nameplates do not overwrite menus or HUD.
pub struct NameplateFinalPassPlugin;

impl Plugin for NameplateFinalPassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "nameplate_final.wesl");

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<NameplateFinalPassData>()
                .add_systems(ExtractSchedule, extract_nameplates)
                .add_systems(RenderStartup, init_nameplate_pass_gpu)
                .add_systems(
                    Render,
                    prepare_nameplate_bindings.in_set(RenderSystems::PrepareBindGroups),
                )
                .add_systems(
                    Core3d,
                    draw_nameplate_final_pass.in_set(ProcessedFramePass::Nameplates),
                );
            kuluu_render_core::processed_frame_order::configure_processed_frame_order(render_app);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::Quat;

    use super::*;
    use crate::camera::{build_operator_camera, WORLD_GIZMO_LAYER};
    use bevy::camera::visibility::RenderLayers;
    use kuluu_render_core::graphics_settings::GraphicsSettings;

    #[test]
    fn warmed_pipeline_variants_survive_format_depth_and_sample_switches() {
        let mut pipelines = PlatePipelines::default();
        let mut queued = 0;
        let mut keys = Vec::new();
        for format in [
            TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8UnormSrgb,
            TextureFormat::Rgba16Float,
        ] {
            for depth in [
                PlateDepthMode::Hardware,
                PlateDepthMode::Gather,
                PlateDepthMode::Subrect,
            ] {
                for msaa in [Msaa::Off, Msaa::Sample2, Msaa::Sample4, Msaa::Sample8] {
                    for additive in [false, true] {
                        keys.push(PlatePipelineKey {
                            format,
                            depth,
                            msaa,
                            additive,
                        });
                    }
                }
            }
        }
        let mut expected = Vec::new();
        for key in &keys {
            expected.push(pipelines.get_or_queue(*key, || {
                queued += 1;
                CachedRenderPipelineId::new(queued)
            }));
        }
        assert_eq!(queued, keys.len());
        for _ in 0..20 {
            for (key, expected_id) in keys.iter().zip(&expected).rev() {
                assert_eq!(
                    pipelines.get_or_queue(*key, || panic!("warmed variant queued again")),
                    *expected_id
                );
            }
        }
        assert_eq!(pipelines.0.len(), keys.len());
        assert!(PlatePipelines::default().0.is_empty());
    }

    /// The operator camera must NOT include the plate layer: that exclusion is
    /// what keeps core_3d from drawing the plates (and keeps them out of every
    /// other 3D view). If this ever changes, either core_3d draws the plates AND
    /// our final pass (double-draw) or something else broke.
    #[test]
    fn operator_camera_excludes_the_plate_layer() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(GraphicsSettings::default());
        app.add_systems(
            Startup,
            |mut commands: Commands, settings: Res<GraphicsSettings>| {
                build_operator_camera(&mut commands, &settings, None);
            },
        );
        app.update();

        let mut q = app
            .world_mut()
            .query_filtered::<&RenderLayers, With<OperatorCamera>>();
        let layers = q.single(app.world()).expect("operator camera spawned");
        assert!(
            !layers.intersects(&kuluu_render_core::nameplate_overlay::nameplate_render_layers()),
            "the plate layer must stay excluded from the operator view"
        );
        assert!(layers.intersects(&RenderLayers::layer(0)));
        assert!(layers.intersects(&RenderLayers::layer(WORLD_GIZMO_LAYER)));
    }

    /// The vertex data must stay the bevy_mesh Rectangle layout: any drift flips
    /// or mirrors every plate relative to what retail draws.
    #[test]
    fn vertex_data_matches_bevy_rectangle() {
        let expected = [
            [0.5f32, 0.5, 0.0, 1.0, 0.0],
            [-0.5, 0.5, 0.0, 0.0, 0.0],
            [-0.5, -0.5, 0.0, 0.0, 1.0],
            [0.5, -0.5, 0.0, 1.0, 1.0],
        ];
        assert_eq!(PLATE_VERTEX_DATA, expected);
        assert_eq!(PLATE_INDEX_DATA, [0u32, 1, 2, 0, 2, 3]);

        let layout = VertexBufferLayout::from_vertex_formats(
            VertexStepMode::Vertex,
            [VertexFormat::Float32x3, VertexFormat::Float32x2],
        );
        assert_eq!(layout.array_stride, 20);
        assert_eq!(layout.attributes[0].offset, 0);
        assert_eq!(layout.attributes[1].offset, 12);
    }

    /// Sort: farthest plate (most-negative view-space z) first.
    ///
    /// Uses a NON-identity view on purpose: an identity matrix makes
    /// `world_from_view * center` and `view_from_world * center` agree, which is
    /// exactly why the original double-transform bug passed this test. The view
    /// here rotates +90° about Y (camera looks down −X in world terms… i.e.
    /// world +x maps to view z = −x), so any formula that transforms with the
    /// wrong matrix sign-flips every depth and sorts reversed.
    #[test]
    fn draw_order_is_farthest_first() {
        let view_from_world = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        struct P(usize, Vec3);
        let mut plates = [
            P(0, Vec3::new(1.0, 0.0, 0.0)),
            P(1, Vec3::new(50.0, 0.0, 0.0)),
            P(2, Vec3::new(20.0, 0.0, 0.0)),
        ];
        plates.sort_by(|a, b| {
            let za = view_from_world * a.1.extend(1.0);
            let zb = view_from_world * b.1.extend(1.0);
            FloatOrd(za.z).cmp(&FloatOrd(zb.z))
        });
        assert_eq!(
            plates.iter().map(|p| p.0).collect::<Vec<_>>(),
            vec![1, 2, 0]
        );
    }

    /// View uniform packing: clip @ 0, near @ 64, subrect scale @ 72 — the exact
    /// layout nameplate_final.wesl's ViewUniform reads (total stays 80).
    #[test]
    fn view_uniform_bytes_pack_clip_near_scale() {
        let m = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let bytes = view_uniform_bytes(m, 0.5, Vec2::new(0.5, 0.25));

        for (i, c) in m.to_cols_array().iter().enumerate() {
            assert_eq!(&bytes[i * 4..i * 4 + 4], &c.to_le_bytes());
        }
        assert_eq!(f32::from_le_bytes(bytes[64..68].try_into().unwrap()), 0.5);
        assert_eq!(f32::from_le_bytes(bytes[72..76].try_into().unwrap()), 0.5);
        assert_eq!(f32::from_le_bytes(bytes[76..80].try_into().unwrap()), 0.25);
    }

    /// Uniform packing: mat4 at byte 0, alpha at byte 64, region at byte 80 —
    /// the exact layout nameplate_final.wesl's PlateUniform reads.
    #[test]
    fn plate_uniform_bytes_pack_model_then_alpha() {
        let m = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 3.0, 1.0),
            Quat::IDENTITY,
            Vec3::ZERO,
        );
        let region = Vec4::new(0.25, 0.0, 1.0, 0.75);
        let bytes = plate_uniform_bytes(&m, 0.5, region);

        let mut expected_head = [0u8; 64];
        for (i, c) in m.to_cols_array().iter().enumerate() {
            expected_head[i * 4..i * 4 + 4].copy_from_slice(&c.to_le_bytes());
        }
        assert_eq!(&bytes[..64], &expected_head);
        assert_eq!(f32::from_le_bytes(bytes[64..68].try_into().unwrap()), 0.5);
        assert!(bytes[68..80].iter().all(|&b| b == 0));
        for (i, c) in region.to_array().iter().enumerate() {
            assert_eq!(&bytes[80 + i * 4..84 + i * 4], &c.to_le_bytes());
        }
    }

    #[test]
    fn an_additive_quad_writes_the_sum_its_shader_makes_from_the_frame_copy() {
        let pipeline = |mode, additive| {
            plate_pipeline_descriptor(
                &Handle::default(),
                &plate_bgl_descriptor(),
                &depth_bgl_descriptor(),
                &ss_depth_bgl_descriptor(),
                &behind_bgl_descriptor(),
                TextureFormat::Rgba8UnormSrgb,
                mode,
                1,
                additive,
            )
        };
        assert_eq!(pipeline(PlateDepthMode::Hardware, false).layout.len(), 1);
        assert_eq!(pipeline(PlateDepthMode::Hardware, true).layout.len(), 2);
        assert_eq!(pipeline(PlateDepthMode::Subrect, false).layout.len(), 2);
        assert_eq!(pipeline(PlateDepthMode::Subrect, true).layout.len(), 3);
        let descriptor = |additive| {
            pipeline(PlateDepthMode::Hardware, additive)
                .fragment
                .unwrap()
                .targets[0]
                .clone()
                .unwrap()
                .blend
                .unwrap()
        };
        assert_eq!(
            descriptor(false).color.dst_factor,
            BlendFactor::OneMinusSrcAlpha
        );
        let add = descriptor(true);
        assert_eq!(add.color.src_factor, BlendFactor::One);
        assert_eq!(add.color.dst_factor, BlendFactor::Zero);
        assert_eq!(add.alpha.src_factor, BlendFactor::Zero);
        assert_eq!(add.alpha.dst_factor, BlendFactor::One);
    }
}
