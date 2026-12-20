//! Screen-space pass for a distortion-model ring element (link kind 0x24 with the distortion
//! render-state bit), such as the expanding ring of a Blizzaga cast (eis3/ge34).
//!
//! The reference copies the whole frame into a 256x256 texture, then draws the ring's triangles
//! with that copy as their texture. Each vertex samples the copy at its own screen position, so
//! the ring does not displace the scene. It adds `min(1, 2 * diffuse.rgb * copy) * alpha` to the
//! frame, where `alpha = min(1, 4 * diffuse.a * 0x80 / 255)`, in stored 8-bit bytes. The effect
//! is a bright, slightly blurred band over whatever lies behind the ring
//! (docs/distortion-ring-ge34-contract-implement-6f5f-w49-20261214.json).
//!
//! `particle_sim` writes the ring triangles of each frame into [`DistortionRingDraws`] in world
//! space with the reference diffuse colour. This pass runs after post-processing in its place in
//! [`kuluu_render_core::processed_frame_order`]. It takes an exact copy of the frame and a 256x256 linear
//! downsample, then draws every ring over the frame. The add is done on sRGB-encoded values,
//! because the reference blends stored bytes and the Kuluu target is linear.
//!
//! The pass has no depth test, as it runs after post-processing like the 0x22 field pass.
//! Rings that overlap in one frame read the same copy, so they do not compound.

use bevy::asset::{embedded_asset, AssetServer};
use bevy::core_pipeline::Core3d;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_resource::{
    binding_types::{sampler as smp_entry, texture_2d},
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent,
    BlendFactor, BlendOperation, BlendState, Buffer, BufferDescriptor, BufferUsages,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, Extent3d, FilterMode, FragmentState,
    LoadOp, MultisampleState, Operations, PipelineCache, PrimitiveState, PrimitiveTopology,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, StoreOp, Texture, TextureDescriptor,
    TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView,
    TextureViewDescriptor, VertexFormat, VertexState, VertexStepMode,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{Extract, RenderApp, RenderStartup};

use kuluu_render_core::processed_frame_order::ProcessedFramePass;

/// The edge of the square texture that the reference copies the frame into.
pub const RING_COPY_EDGE: u32 = 256;

/// One ring vertex in world space. `diffuse` is the reference vertex colour as byte/255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingVertex {
    pub world: Vec3,
    pub diffuse: [f32; 4],
}

/// The ring triangles of the current frame, three vertices each. `particle_sim` clears and
/// refills it every frame.
#[derive(Resource, Clone, Default, Debug)]
pub struct DistortionRingDraws {
    pub vertices: Vec<RingVertex>,
}

#[derive(Resource, Default)]
struct DistortionRingData {
    vertices: Vec<RingVertex>,
    operator_cam: Option<Entity>,
}

fn extract_rings(
    mut data: ResMut<DistortionRingData>,
    src: Extract<Option<Res<DistortionRingDraws>>>,
    operator_cameras: Extract<Query<Entity, With<kuluu_render_core::view_camera::OperatorCamera>>>,
) {
    data.vertices.clear();
    if let Some(src) = src.as_ref() {
        data.vertices.extend_from_slice(&src.vertices);
    }
    data.operator_cam = operator_cameras.iter().next();
}

/// Floats per GPU vertex: the clip position, then the diffuse colour.
const GPU_VERTEX_FLOATS: usize = 8;
const GPU_VERTEX_BYTES: usize = GPU_VERTEX_FLOATS * std::mem::size_of::<f32>();

/// Projects the ring vertices to clip space and packs them for `distortion_ring.wesl`.
pub fn pack_ring_vertices(clip_from_world: Mat4, vertices: &[RingVertex], out: &mut Vec<u8>) {
    out.clear();
    for v in vertices {
        let clip = clip_from_world * v.world.extend(1.0);
        for f in clip.to_array().into_iter().chain(v.diffuse) {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
}

fn copy_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "distortion_ring_copy_bgl",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_2d(TextureSampleType::Float { filterable: false }),),
        ),
    )
}

// The downsample shares the ring pass's binding numbers: the frame at 0, the sampler at 2.
fn down_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "distortion_ring_down_bgl",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            (
                (0, texture_2d(TextureSampleType::Float { filterable: true })),
                (2, smp_entry(SamplerBindingType::Filtering)),
            ),
        ),
    )
}

fn ring_bgl_descriptor() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "distortion_ring_draw_bgl",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                smp_entry(SamplerBindingType::Filtering),
            ),
        ),
    )
}

struct OwnedTarget {
    texture: Texture,
    view: TextureView,
    key: (u32, u32, TextureFormat),
}

impl OwnedTarget {
    fn new(device: &RenderDevice, label: &'static str, w: u32, h: u32, f: TextureFormat) -> Self {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: f,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        Self {
            texture,
            view,
            key: (w, h, f),
        }
    }
}

/// Replaces the target when its size or format changes. The old texture is destroyed at once.
fn ensure_target(
    slot: &mut Option<OwnedTarget>,
    device: &RenderDevice,
    label: &'static str,
    key: (u32, u32, TextureFormat),
) -> TextureView {
    if slot.as_ref().is_none_or(|t| t.key != key) {
        if let Some(old) = slot.take() {
            old.texture.destroy();
        }
        *slot = Some(OwnedTarget::new(device, label, key.0, key.1, key.2));
    }
    slot.as_ref().expect("set above").view.clone()
}

#[derive(Resource)]
struct DistortionRingGpu {
    shader: Handle<Shader>,
    copy_bgl: BindGroupLayoutDescriptor,
    down_bgl: BindGroupLayoutDescriptor,
    ring_bgl: BindGroupLayoutDescriptor,
    sampler: Sampler,
    frame_copy: Option<OwnedTarget>,
    small_copy: Option<OwnedTarget>,
    vertices: Option<(Buffer, usize)>,
}

impl DistortionRingGpu {
    fn new(device: &RenderDevice, asset_server: &AssetServer) -> Self {
        // The reference copies with linear filtering and samples the copy with linear filtering.
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("distortion_ring_sampler"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        Self {
            shader: asset_server.load("embedded://kuluu_render_gfx/distortion_ring.wesl"),
            copy_bgl: copy_bgl_descriptor(),
            down_bgl: down_bgl_descriptor(),
            ring_bgl: ring_bgl_descriptor(),
            sampler,
            frame_copy: None,
            small_copy: None,
            vertices: None,
        }
    }

    /// Grows the vertex buffer when the frame needs more room. It never shrinks.
    fn vertex_buffer(&mut self, device: &RenderDevice, bytes: usize) -> Buffer {
        if self.vertices.as_ref().is_none_or(|(_, cap)| *cap < bytes) {
            if let Some((old, _)) = self.vertices.take() {
                old.destroy();
            }
            let cap = bytes.next_power_of_two();
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some("distortion_ring_vertices"),
                size: cap as u64,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vertices = Some((buffer, cap));
        }
        self.vertices.as_ref().expect("set above").0.clone()
    }
}

fn pipeline_descriptor(
    label: &'static str,
    shader: &Handle<Shader>,
    bgl: &BindGroupLayoutDescriptor,
    format: TextureFormat,
    (vs, fs): (&'static str, &'static str),
    buffers: Vec<VertexBufferLayout>,
    blend: Option<BlendState>,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some(label.into()),
        layout: vec![bgl.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some(vs.into()),
            buffers,
            ..Default::default()
        },
        fragment: Some(FragmentState {
            constants: Default::default(),
            shader: shader.clone(),
            entry_point: Some(fs.into()),
            shader_defs: Vec::new(),
            targets: vec![Some(ColorTargetState {
                format,
                blend,
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            // The reference draws the ring with culling off.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: MultisampleState::default(),
        immediate_size: 0,
        zero_initialize_workgroup_memory: true,
    }
}

/// The ring shader returns the change to each pixel, so the frame keeps any value the add
/// leaves alone, including HDR values above 1. Alpha stays as drawn.
const RING_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

fn ring_vertex_layout() -> VertexBufferLayout {
    VertexBufferLayout::from_vertex_formats(
        VertexStepMode::Vertex,
        [VertexFormat::Float32x4, VertexFormat::Float32x4],
    )
}

type RingPipelines = (
    CachedRenderPipelineId,
    CachedRenderPipelineId,
    CachedRenderPipelineId,
);

fn fullscreen_pass(
    ctx: &mut RenderContext,
    label: &'static str,
    target: &TextureView,
    pipeline: &bevy::render::render_resource::RenderPipeline,
    bind_group: &bevy::render::render_resource::BindGroup,
) {
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            // The full-screen triangle writes every texel, so the old contents never show.
            ops: Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

/// Core3d sub-schedule: copy the frame, downsample it to 256x256, then draw every ring over the
/// frame. Only the operator camera's primary view draws, as in the 0x22 field pass.
fn draw_distortion_rings(
    view: ViewQuery<(&ExtractedView, &ViewTarget)>,
    data: Res<DistortionRingData>,
    mut gpu: ResMut<DistortionRingGpu>,
    device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
    queue: Res<RenderQueue>,
    mut ctx: RenderContext,
    mut pipe_state: Local<Option<(TextureFormat, RingPipelines)>>,
    mut packed: Local<Vec<u8>>,
) {
    if data.vertices.is_empty() {
        return;
    }
    let (ev, target) = view.into_inner();
    let Some(operator_cam) = data.operator_cam else {
        return;
    };
    if ev.retained_view_entity.main_entity.id() != operator_cam
        || ev.retained_view_entity.subview_index != 0
    {
        return;
    }

    let format = target.main_texture_format();
    let size = target.main_texture().size();
    if pipe_state.as_ref().is_none_or(|(f, _)| *f != format) {
        let full = Vec::new;
        let ids = (
            pipeline_cache.queue_render_pipeline(pipeline_descriptor(
                "distortion_ring_copy",
                &gpu.shader,
                &gpu.copy_bgl,
                format,
                ("vs_full", "fs_copy"),
                full(),
                None,
            )),
            pipeline_cache.queue_render_pipeline(pipeline_descriptor(
                "distortion_ring_down",
                &gpu.shader,
                &gpu.down_bgl,
                format,
                ("vs_full", "fs_down"),
                full(),
                None,
            )),
            pipeline_cache.queue_render_pipeline(pipeline_descriptor(
                "distortion_ring_draw",
                &gpu.shader,
                &gpu.ring_bgl,
                format,
                ("vs_ring", "fs_ring"),
                vec![ring_vertex_layout()],
                Some(RING_BLEND),
            )),
        );
        *pipe_state = Some((format, ids));
    }
    let (_, (copy_id, down_id, ring_id)) = pipe_state.expect("set above");
    let (Some(copy_pipeline), Some(down_pipeline), Some(ring_pipeline)) = (
        pipeline_cache.get_render_pipeline(copy_id),
        pipeline_cache.get_render_pipeline(down_id),
        pipeline_cache.get_render_pipeline(ring_id),
    ) else {
        return;
    };

    let clip_from_world = ev.clip_from_view * ev.world_from_view.to_matrix().inverse();
    pack_ring_vertices(clip_from_world, &data.vertices, &mut packed);
    let vertex_count = (packed.len() / GPU_VERTEX_BYTES) as u32;
    let buffer = gpu.vertex_buffer(&device, packed.len());
    queue.write_buffer(&buffer, 0, &packed);

    let frame_copy = ensure_target(
        &mut gpu.frame_copy,
        &device,
        "distortion_ring_frame_copy",
        (size.width, size.height, format),
    );
    let small_copy = ensure_target(
        &mut gpu.small_copy,
        &device,
        "distortion_ring_small_copy",
        (RING_COPY_EDGE, RING_COPY_EDGE, format),
    );

    let copy_bg = device.create_bind_group(
        "distortion_ring_copy",
        &pipeline_cache.get_bind_group_layout(&gpu.copy_bgl),
        &BindGroupEntries::sequential((target.main_texture_view(),)),
    );
    fullscreen_pass(
        &mut ctx,
        "distortion_ring_copy",
        &frame_copy,
        copy_pipeline,
        &copy_bg,
    );
    let down_bg = device.create_bind_group(
        "distortion_ring_down",
        &pipeline_cache.get_bind_group_layout(&gpu.down_bgl),
        &BindGroupEntries::with_indices(((0, &frame_copy), (2, &gpu.sampler))),
    );
    fullscreen_pass(
        &mut ctx,
        "distortion_ring_down",
        &small_copy,
        down_pipeline,
        &down_bg,
    );

    let ring_bg = device.create_bind_group(
        "distortion_ring_draw",
        &pipeline_cache.get_bind_group_layout(&gpu.ring_bgl),
        &BindGroupEntries::sequential((&frame_copy, &small_copy, &gpu.sampler)),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("distortion_ring_draw"),
        color_attachments: &[Some(target.get_unsampled_color_attachment())],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(ring_pipeline);
    pass.set_bind_group(0, &ring_bg, &[]);
    pass.set_vertex_buffer(0, buffer.slice(..));
    pass.draw(0..vertex_count, 0..1);
}

fn init_distortion_ring_gpu(
    mut commands: Commands,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(DistortionRingGpu::new(&device, &asset_server));
}

/// Draws distortion-model rings. Without it, `particle_sim` still simulates them and draws
/// nothing for them.
pub struct DistortionRingPlugin;

impl Plugin for DistortionRingPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "distortion_ring.wesl");
        app.init_resource::<DistortionRingDraws>();
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<DistortionRingData>()
                .add_systems(ExtractSchedule, extract_rings)
                .add_systems(RenderStartup, init_distortion_ring_gpu)
                .add_systems(
                    Core3d,
                    draw_distortion_rings.in_set(ProcessedFramePass::DistortionRing),
                );
            kuluu_render_core::processed_frame_order::configure_processed_frame_order(render_app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_vertices_carry_the_clip_position_then_the_diffuse() {
        let v = RingVertex {
            world: Vec3::new(1.0, 2.0, 3.0),
            diffuse: [0.5, 0.25, 0.125, 1.0],
        };
        let mut out = Vec::new();
        pack_ring_vertices(Mat4::from_scale(Vec3::splat(2.0)), &[v, v], &mut out);
        assert_eq!(out.len(), 2 * GPU_VERTEX_BYTES);
        let floats: Vec<f32> = out
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert_eq!(
            floats[..GPU_VERTEX_FLOATS],
            [2.0, 4.0, 6.0, 1.0, 0.5, 0.25, 0.125, 1.0]
        );
    }
}
