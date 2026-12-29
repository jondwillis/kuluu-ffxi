//! Screen-space pass for a distortion-model ring element (link kind 0x24 with the distortion
//! render-state bit), such as the expanding ring of a Blizzaga cast (eis3/ge34), and for a
//! distortion-model mesh element (link kinds 0x0B and 0x1D), such as the lenses of a Barfire cast
//! (docs/distortion-mesh-barfire-contract-implement-b978-w41-20261223.md).
//!
//! The reference copies the whole frame into a 256x256 texture, then draws the ring's triangles
//! with that copy as their texture. Each vertex samples the copy at its own screen position, so
//! the ring does not displace the scene. It adds `min(1, 2 * diffuse.rgb * copy) * alpha` to the
//! frame, where `alpha = min(1, 4 * diffuse.a * 0x80 / 255)`, in stored 8-bit bytes. The effect
//! is a bright, slightly blurred band over whatever lies behind the ring
//! (docs/distortion-ring-ge34-contract-implement-6f5f-w49-20261214.json).
//!
//! `particle_sim` writes the ring and mesh triangles of each frame into [`DistortionRingDraws`]
//! in world space, grouped by element. A ring adds the modulated copy to the frame; a mesh
//! blends it over the frame, sampling the copy at the screen position of its unshifted vertex. Each element queues one
//! [`SceneCopyClass::Ring`] draw at its view depth plus its generator's sort bias among the
//! transparent items
//! (`kuluu_render_core::scene_copy`, `element_sort`). The draw takes an exact copy of the scene drawn so far and a
//! 256x256 linear downsample, then draws the ring over the view with a depth test and no depth
//! write. Effects drawn later are not in the copy, as in the reference Chakra draw log
//! (docs/screen-distortion-paired-observations-20261221.json, ring_class). The add is done on
//! sRGB-encoded values, because the reference blends stored bytes and the Kuluu target is linear.

use std::ops::Range;
use std::sync::{Arc, Mutex};

use bevy::asset::{embedded_asset, AssetServer};
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_resource::{
    binding_types::{sampler as smp_entry, texture_2d},
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendComponent,
    BlendFactor, BlendOperation, BlendState, Buffer, BufferDescriptor, BufferUsages,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, CompareFunction, DepthBiasState,
    DepthStencilState, Extent3d, FilterMode, FragmentState, LoadOp, MultisampleState, Operations,
    PipelineCache, PrimitiveState, PrimitiveTopology, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor,
    ShaderStages, StencilState, StoreOp, Texture, TextureDescriptor, TextureDimension,
    TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
    VertexFormat, VertexState, VertexStepMode,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue};
use bevy::render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Extract, Render, RenderApp, RenderStartup, RenderSystems};

use kuluu_render_core::element_sort::near_plane_scale;
use kuluu_render_core::scene_copy::{
    PhaseSlot, SceneCopyClass, SceneCopyDraw, SceneCopyDrawers, SceneCopyPlugin, SceneCopyQueue,
};

/// The edge of the square texture that the reference copies the frame into.
pub const RING_COPY_EDGE: u32 = 256;

/// One vertex in world space.
///
/// A ring vertex carries the reference vertex colour in `diffuse` as byte/255, samples the copy
/// at its own place (`sample == world`) and ignores `factor`. A mesh vertex carries the particle
/// shader's two arguments: the doubled vertex colour in `diffuse` and the generator's texture
/// factor in `factor`. It samples the copy at the screen position of `sample`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingVertex {
    pub world: Vec3,
    pub sample: Vec3,
    pub diffuse: [f32; 4],
    pub factor: [f32; 4],
}

/// How one element's triangles combine with the scene copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RingElementKind {
    /// Adds the modulated copy to the frame.
    #[default]
    Ring,
    /// Blends the modulated copy over the frame by its alpha.
    Mesh,
}

/// The vertex range of one element and how it draws.
#[derive(Clone, Debug, PartialEq)]
pub struct RingElement {
    pub range: Range<u32>,
    pub kind: RingElementKind,
    /// The generator's `element_sort::transparent_sort_bias`, added to the element's view depth.
    pub sort_bias: f32,
    /// The element's near-plane shift ([`near_plane_scale`]). A lens at a caster's centre then
    /// passes the depth test against the caster's near side. 0 keeps the true depth.
    pub near_shift: f32,
}

/// The ring triangles of the current frame, three vertices each, and the vertex range of each
/// element. `particle_sim` clears and refills it every frame.
#[derive(Resource, Clone, Default, Debug)]
pub struct DistortionRingDraws {
    pub vertices: Vec<RingVertex>,
    /// One entry per element. Each element takes its own scene copy.
    pub elements: Vec<RingElement>,
}

impl DistortionRingDraws {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.elements.clear();
    }

    /// Adds one element's triangles. An element with no triangles adds nothing.
    pub fn push_element(
        &mut self,
        kind: RingElementKind,
        sort_bias: f32,
        near_shift: f32,
        triangles: impl IntoIterator<Item = RingVertex>,
    ) {
        let start = self.vertices.len() as u32;
        self.vertices.extend(triangles);
        let end = self.vertices.len() as u32;
        if end > start {
            self.elements.push(RingElement {
                range: start..end,
                kind,
                sort_bias,
                near_shift,
            });
        }
    }
}

#[derive(Resource, Default)]
struct DistortionRingData {
    draws: DistortionRingDraws,
    operator_cam: Option<Entity>,
}

fn extract_rings(
    mut data: ResMut<DistortionRingData>,
    src: Extract<Option<Res<DistortionRingDraws>>>,
    operator_cameras: Extract<Query<Entity, With<kuluu_render_core::view_camera::OperatorCamera>>>,
) {
    data.draws.clear();
    if let Some(src) = src.as_ref() {
        data.draws.vertices.extend_from_slice(&src.vertices);
        data.draws.elements.extend_from_slice(&src.elements);
    }
    data.operator_cam = operator_cameras.iter().next();
}

/// What one ring element drew in the last frame that drew any. Harness readout only.
#[derive(Clone, Debug, PartialEq)]
pub struct RingDrawRecord {
    pub kind: RingElementKind,
    pub vertices: u32,
    /// The key the element sorts by among the transparent items: the view-space z of its vertex
    /// centroid plus `sort_bias`.
    pub distance: f32,
    pub sort_bias: f32,
    /// Screen box of the vertices in front of the eye, in viewport pixels from the top left:
    /// `[x0, y0, x1, y1]`. `None` when every vertex is behind the eye.
    pub box_px: Option<[f32; 4]>,
    /// Where the ring drew among the transparent phase items. `None` until its draw ran.
    pub phase_slot: Option<PhaseSlot>,
}

/// The ring elements of the last frame that drew any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RingDrawFrame {
    /// Counts frames that queued at least one ring.
    pub draw_seq: u64,
    pub elements: Vec<RingDrawRecord>,
}

/// Shared handle to the latest [`RingDrawFrame`]. The same value is a resource in both worlds.
#[derive(Resource, Clone, Default)]
pub struct RingDrawLog(Arc<Mutex<RingDrawFrame>>);

impl RingDrawLog {
    /// The latest frame, or `None` when the lock is poisoned.
    pub fn snapshot(&self) -> Option<RingDrawFrame> {
        self.0.lock().ok().map(|frame| frame.clone())
    }

    fn record_frame(&self, elements: Vec<RingDrawRecord>) {
        if let Ok(mut frame) = self.0.lock() {
            frame.draw_seq += 1;
            frame.elements = elements;
        }
    }

    fn record_slot(&self, element: usize, slot: PhaseSlot) {
        if let Ok(mut frame) = self.0.lock() {
            if let Some(record) = frame.elements.get_mut(element) {
                record.phase_slot = Some(slot);
            }
        }
    }
}

/// The sort distance of each element (the view-space z of its vertex centroid plus its sort bias)
/// and its screen box, for the draw queue and the draw log.
pub fn ring_element_records(
    draws: &DistortionRingDraws,
    view_from_world: Mat4,
    clip_from_view: Mat4,
    viewport_px: Vec2,
) -> Vec<RingDrawRecord> {
    draws
        .elements
        .iter()
        .map(|element| {
            let RingElement {
                range,
                kind,
                sort_bias,
                ..
            } = element;
            let verts = &draws.vertices[range.start as usize..range.end as usize];
            let centroid = verts.iter().map(|v| v.world).sum::<Vec3>() / verts.len().max(1) as f32;
            let mut box_px: Option<[f32; 4]> = None;
            for v in verts {
                let clip = clip_from_view * view_from_world * v.world.extend(1.0);
                if clip.w <= 0.0 {
                    continue;
                }
                let ndc = clip.truncate().truncate() / clip.w;
                let px = Vec2::new(
                    (ndc.x * 0.5 + 0.5) * viewport_px.x,
                    (0.5 - ndc.y * 0.5) * viewport_px.y,
                );
                box_px = Some(box_px.map_or([px.x, px.y, px.x, px.y], |b| {
                    [
                        b[0].min(px.x),
                        b[1].min(px.y),
                        b[2].max(px.x),
                        b[3].max(px.y),
                    ]
                }));
            }
            RingDrawRecord {
                kind: *kind,
                vertices: range.end - range.start,
                distance: view_from_world.transform_point3(centroid).z + sort_bias,
                sort_bias: *sort_bias,
                box_px,
                phase_slot: None,
            }
        })
        .collect()
}

/// Floats per GPU vertex: the clip position, the diffuse colour, the clip position of the copy
/// sample, then the texture factor.
const GPU_VERTEX_FLOATS: usize = 16;
const GPU_VERTEX_BYTES: usize = GPU_VERTEX_FLOATS * std::mem::size_of::<f32>();

/// Projects the vertices of every element to clip space, moves their depth by the element's
/// near-plane shift, and packs them for `distortion_ring.wesl` in element order.
pub fn pack_ring_vertices(clip_from_world: Mat4, draws: &DistortionRingDraws, out: &mut Vec<u8>) {
    out.clear();
    for element in &draws.elements {
        let range = element.range.start as usize..element.range.end as usize;
        for v in &draws.vertices[range] {
            let mut clip = clip_from_world * v.world.extend(1.0);
            clip.z *= near_plane_scale(element.near_shift, clip.w);
            let sample = clip_from_world * v.sample.extend(1.0);
            for f in clip
                .to_array()
                .into_iter()
                .chain(v.diffuse)
                .chain(sample.to_array())
                .chain(v.factor)
            {
                out.extend_from_slice(&f.to_le_bytes());
            }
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
    VertexBufferLayout::from_vertex_formats(VertexStepMode::Vertex, [VertexFormat::Float32x4; 4])
}

#[derive(Clone, Copy)]
struct RingPipelines {
    copy: CachedRenderPipelineId,
    down: CachedRenderPipelineId,
    ring: CachedRenderPipelineId,
    mesh: CachedRenderPipelineId,
}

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

/// The mesh shader returns the blended colour and its alpha. The frame's alpha stays as drawn.
const MESH_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::SrcAlpha,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// The ring draw states the reference uses: depth tested, no depth write. Bevy's depth is
/// reversed.
fn ring_pipeline_descriptor(
    gpu: &DistortionRingGpu,
    format: TextureFormat,
    samples: u32,
    kind: RingElementKind,
) -> RenderPipelineDescriptor {
    let (label, fragment, blend) = match kind {
        RingElementKind::Ring => ("distortion_ring_draw", "fs_ring", RING_BLEND),
        RingElementKind::Mesh => ("distortion_mesh_draw", "fs_mesh", MESH_BLEND),
    };
    let mut descriptor = pipeline_descriptor(
        label,
        &gpu.shader,
        &gpu.ring_bgl,
        format,
        ("vs_ring", fragment),
        vec![ring_vertex_layout()],
        Some(blend),
    );
    descriptor.depth_stencil = Some(DepthStencilState {
        format: CORE_3D_DEPTH_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(CompareFunction::GreaterEqual),
        stencil: StencilState::default(),
        bias: DepthBiasState::default(),
    });
    descriptor.multisample.count = samples;
    descriptor
}

/// This frame's rings of the operator view, uploaded and queued in [`SceneCopyQueue`].
#[derive(Resource, Default)]
struct RingBatch {
    /// Render-world entity of the view the rings belong to.
    view: Option<Entity>,
    pipelines: Option<RingPipelines>,
    /// Each queued element's range in the uploaded buffer.
    elements: Vec<RingElement>,
}

/// Pipelines by view colour format and sample count.
#[derive(Resource, Default)]
struct RingPipelineCache(Vec<(TextureFormat, u32, RingPipelines)>);

/// Projects the operator view's rings, uploads them, sizes the copy targets, and queues one
/// scene-copy draw per ring element. Only the operator camera's primary view draws, as in the
/// 0x22 fan pass.
fn prepare_distortion_rings(
    views: Query<(Entity, &ExtractedView, &ViewTarget, Option<&Msaa>)>,
    (data, log): (Res<DistortionRingData>, Res<RingDrawLog>),
    (mut gpu, mut pipelines, mut batch): (
        ResMut<DistortionRingGpu>,
        ResMut<RingPipelineCache>,
        ResMut<RingBatch>,
    ),
    mut queue_draws: ResMut<SceneCopyQueue>,
    (device, queue, pipeline_cache): (Res<RenderDevice>, Res<RenderQueue>, Res<PipelineCache>),
    mut packed: Local<Vec<u8>>,
) {
    *batch = RingBatch::default();
    let Some(operator_cam) = data.operator_cam else {
        return;
    };
    let Some((view_entity, ev, target, msaa)) = views.iter().find(|(_, ev, ..)| {
        ev.retained_view_entity.main_entity.id() == operator_cam
            && ev.retained_view_entity.subview_index == 0
    }) else {
        return;
    };
    // The pipelines queue before the empty check, so the first effect does not compile them.
    let format = target.main_texture_format();
    let samples = msaa.map_or(1, Msaa::samples);
    let ids = match pipelines
        .0
        .iter()
        .find(|(f, s, _)| *f == format && *s == samples)
    {
        Some(&(.., ids)) => ids,
        None => {
            let ids = RingPipelines {
                copy: pipeline_cache.queue_render_pipeline(pipeline_descriptor(
                    "distortion_ring_copy",
                    &gpu.shader,
                    &gpu.copy_bgl,
                    format,
                    ("vs_full", "fs_copy"),
                    Vec::new(),
                    None,
                )),
                down: pipeline_cache.queue_render_pipeline(pipeline_descriptor(
                    "distortion_ring_down",
                    &gpu.shader,
                    &gpu.down_bgl,
                    format,
                    ("vs_full", "fs_down"),
                    Vec::new(),
                    None,
                )),
                ring: pipeline_cache.queue_render_pipeline(ring_pipeline_descriptor(
                    &gpu,
                    format,
                    samples,
                    RingElementKind::Ring,
                )),
                mesh: pipeline_cache.queue_render_pipeline(ring_pipeline_descriptor(
                    &gpu,
                    format,
                    samples,
                    RingElementKind::Mesh,
                )),
            };
            pipelines.0.push((format, samples, ids));
            ids
        }
    };
    if data.draws.elements.is_empty() {
        return;
    }

    let size = target.main_texture().size();
    let viewport_px = Vec2::new(size.width as f32, size.height as f32);
    let view_from_world = ev.world_from_view.to_matrix().inverse();
    let records =
        ring_element_records(&data.draws, view_from_world, ev.clip_from_view, viewport_px);
    for (index, record) in records.iter().enumerate() {
        queue_draws.push(
            view_entity,
            SceneCopyDraw {
                distance: record.distance,
                class: SceneCopyClass::Ring,
                index: index as u32,
            },
        );
    }
    log.record_frame(records);

    pack_ring_vertices(
        ev.clip_from_view * view_from_world,
        &data.draws,
        &mut packed,
    );
    let buffer = gpu.vertex_buffer(&device, packed.len());
    queue.write_buffer(&buffer, 0, &packed);
    ensure_target(
        &mut gpu.frame_copy,
        &device,
        "distortion_ring_frame_copy",
        (size.width, size.height, format),
    );
    ensure_target(
        &mut gpu.small_copy,
        &device,
        "distortion_ring_small_copy",
        (RING_COPY_EDGE, RING_COPY_EDGE, format),
    );
    batch.view = Some(view_entity);
    batch.pipelines = Some(ids);
    batch.elements = data.draws.elements.clone();
}

/// The [`SceneCopyClass::Ring`] drawer: copies the scene drawn so far, downsamples the copy to
/// 256x256, then draws ring element `index` over the view sampling it. The three run at the
/// element's place among the transparent items, so effects drawn later are not in its copy.
fn draw_ring(world: &World, view: Entity, index: u32, slot: PhaseSlot, ctx: &mut RenderContext) {
    let batch = world.resource::<RingBatch>();
    let gpu = world.resource::<DistortionRingGpu>();
    let cache = world.resource::<PipelineCache>();
    let device = world.resource::<RenderDevice>();
    if batch.view != Some(view) {
        return;
    }
    let (Some(target), Some(depth), Some(element)) = (
        world.get::<ViewTarget>(view),
        world.get::<ViewDepthStencilTexture>(view),
        batch.elements.get(index as usize),
    ) else {
        return;
    };
    let Some(ids) = batch.pipelines else {
        return;
    };
    let (
        Some(copy_pipeline),
        Some(down_pipeline),
        Some(ring_pipeline),
        Some(frame_copy),
        Some(small_copy),
        Some((buffer, _)),
    ) = (
        cache.get_render_pipeline(ids.copy),
        cache.get_render_pipeline(ids.down),
        cache.get_render_pipeline(match element.kind {
            RingElementKind::Ring => ids.ring,
            RingElementKind::Mesh => ids.mesh,
        }),
        gpu.frame_copy.as_ref(),
        gpu.small_copy.as_ref(),
        gpu.vertices.as_ref(),
    )
    else {
        return;
    };

    let copy_bg = device.create_bind_group(
        "distortion_ring_copy",
        &cache.get_bind_group_layout(&gpu.copy_bgl),
        &BindGroupEntries::sequential((target.main_texture_view(),)),
    );
    fullscreen_pass(
        ctx,
        "distortion_ring_copy",
        &frame_copy.view,
        copy_pipeline,
        &copy_bg,
    );
    let down_bg = device.create_bind_group(
        "distortion_ring_down",
        &cache.get_bind_group_layout(&gpu.down_bgl),
        &BindGroupEntries::with_indices(((0, &frame_copy.view), (2, &gpu.sampler))),
    );
    fullscreen_pass(
        ctx,
        "distortion_ring_down",
        &small_copy.view,
        down_pipeline,
        &down_bg,
    );

    let ring_bg = device.create_bind_group(
        "distortion_ring_draw",
        &cache.get_bind_group_layout(&gpu.ring_bgl),
        &BindGroupEntries::sequential((&frame_copy.view, &small_copy.view, &gpu.sampler)),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("distortion_ring_draw"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(ring_pipeline);
    pass.set_bind_group(0, &ring_bg, &[]);
    let range = &element.range;
    let bytes = GPU_VERTEX_BYTES as u64;
    pass.set_vertex_buffer(
        0,
        buffer.slice(u64::from(range.start) * bytes..u64::from(range.end) * bytes),
    );
    pass.draw(0..range.end - range.start, 0..1);
    world
        .resource::<RingDrawLog>()
        .record_slot(index as usize, slot);
}

fn init_distortion_ring_gpu(
    mut commands: Commands,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    mut drawers: ResMut<SceneCopyDrawers>,
) {
    commands.insert_resource(DistortionRingGpu::new(&device, &asset_server));
    drawers.register(SceneCopyClass::Ring, draw_ring);
}

/// Draws distortion-model rings among the transparent effect draws. Without it, `particle_sim`
/// still simulates them and draws nothing for them.
pub struct DistortionRingPlugin;

impl Plugin for DistortionRingPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "distortion_ring.wesl");
        if !app.is_plugin_added::<SceneCopyPlugin>() {
            app.add_plugins(SceneCopyPlugin);
        }
        app.init_resource::<DistortionRingDraws>()
            .init_resource::<RingDrawLog>();
        let log = app.world().resource::<RingDrawLog>().clone();
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<DistortionRingData>()
                .init_resource::<RingBatch>()
                .init_resource::<RingPipelineCache>()
                .insert_resource(log)
                .add_systems(ExtractSchedule, extract_rings)
                .add_systems(RenderStartup, init_distortion_ring_gpu)
                .add_systems(
                    Render,
                    prepare_distortion_rings.in_set(RenderSystems::PrepareResources),
                );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;

    fn vertex(world: Vec3) -> RingVertex {
        RingVertex {
            world,
            sample: world,
            diffuse: [0.5; 4],
            factor: [0.0; 4],
        }
    }

    #[test]
    fn each_element_keeps_its_own_vertex_range() {
        let mut draws = DistortionRingDraws::default();
        draws.push_element(RingElementKind::Ring, 0.0, 0.0, [vertex(Vec3::X); 6]);
        draws.push_element(RingElementKind::Ring, 0.0, 0.0, []);
        draws.push_element(RingElementKind::Ring, 0.0, 0.0, [vertex(Vec3::Y); 3]);
        assert_eq!(
            draws
                .elements
                .iter()
                .map(|e| e.range.clone())
                .collect::<Vec<_>>(),
            [0..6, 6..9]
        );
        draws.clear();
        assert!(draws.vertices.is_empty() && draws.elements.is_empty());
    }

    /// An element sorts by the view z of its vertex centroid plus its sort bias, and its box covers
    /// the projected vertices in pixels from the top left.
    #[test]
    fn element_records_carry_view_depth_and_screen_box() {
        let mut draws = DistortionRingDraws::default();
        draws.push_element(
            RingElementKind::Ring,
            0.0,
            0.0,
            [
                vertex(Vec3::new(-1.0, -1.0, -4.0)),
                vertex(Vec3::new(1.0, 1.0, -4.0)),
                vertex(Vec3::new(0.0, 0.0, -4.0)),
            ],
        );
        draws.push_element(
            RingElementKind::Ring,
            0.5,
            0.0,
            [vertex(Vec3::new(0.0, 0.0, -10.0)); 3],
        );
        // An orthographic-like clip that keeps x and y and puts w at 1.
        let clip = Mat4::from_cols(Vec4::X * 0.25, Vec4::Y * 0.25, Vec4::ZERO, Vec4::W);
        let records = ring_element_records(&draws, Mat4::IDENTITY, clip, Vec2::new(800.0, 600.0));
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].distance, -4.0);
        assert_eq!(records[1].distance, -9.5);
        assert_eq!(records[0].vertices, 3);
        assert_eq!(records[0].box_px, Some([300.0, 225.0, 500.0, 375.0]));
        assert_eq!(records[0].phase_slot, None);
    }

    /// Every vertex behind the eye leaves the element without a screen box.
    #[test]
    fn element_behind_the_eye_has_no_box() {
        let mut draws = DistortionRingDraws::default();
        draws.push_element(
            RingElementKind::Ring,
            0.0,
            0.0,
            [vertex(Vec3::new(0.0, 0.0, 2.0)); 3],
        );
        let clip = Mat4::from_cols(Vec4::X, Vec4::Y, -Vec4::W, Vec4::ZERO);
        let records = ring_element_records(&draws, Mat4::IDENTITY, clip, Vec2::splat(100.0));
        assert_eq!(records[0].box_px, None);
    }

    #[test]
    fn packed_vertices_carry_position_diffuse_sample_and_factor() {
        let v = RingVertex {
            world: Vec3::new(1.0, 2.0, 3.0),
            sample: Vec3::new(3.0, 2.0, 1.0),
            diffuse: [0.5, 0.25, 0.125, 1.0],
            factor: [1.0, 0.5, 0.25, 0.125],
        };
        let mut draws = DistortionRingDraws::default();
        draws.push_element(RingElementKind::Mesh, 0.0, 0.0, [v, v]);
        let mut out = Vec::new();
        pack_ring_vertices(Mat4::from_scale(Vec3::splat(2.0)), &draws, &mut out);
        assert_eq!(out.len(), 2 * GPU_VERTEX_BYTES);
        let floats: Vec<f32> = out
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let depth = 6.0 * near_plane_scale(0.0, 1.0);
        assert_eq!(
            floats[..GPU_VERTEX_FLOATS],
            [
                2.0, 4.0, depth, 1.0, 0.5, 0.25, 0.125, 1.0, 6.0, 4.0, 2.0, 1.0, 1.0, 0.5, 0.25,
                0.125
            ]
        );
    }

    /// Barblizzard's `dis0` (offset -0.6) at the reference draw's view depth: the lens passes the
    /// depth test against the caster's back 0.3 yalms in front of it, and its screen position and
    /// its sample position do not move.
    #[test]
    fn a_near_shift_draws_the_lens_over_the_near_side_of_the_caster() {
        const LENS_DEPTH: f32 = 4.443;
        const BACK_DEPTH: f32 = LENS_DEPTH - 0.3;
        const NEAR: f32 = 0.1;
        let clip_from_view = PerspectiveProjection {
            fov: 1.0,
            aspect_ratio: 16.0 / 9.0,
            near: NEAR,
            ..default()
        }
        .get_clip_from_view();
        let lens = vertex(Vec3::new(0.5, 0.25, -LENS_DEPTH));
        let packed = |near_shift: f32| {
            let mut draws = DistortionRingDraws::default();
            draws.push_element(RingElementKind::Mesh, 0.6, near_shift, [lens; 3]);
            let mut out = Vec::new();
            pack_ring_vertices(clip_from_view, &draws, &mut out);
            out.as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect::<Vec<_>>()
        };
        let (still, shifted) = (packed(0.0), packed(0.6));
        let depth = |v: &[f32]| v[2] / v[3];
        let back = NEAR / BACK_DEPTH;
        assert!(depth(&still) < back, "{} {back}", depth(&still));
        assert!(depth(&shifted) > back, "{} {back}", depth(&shifted));
        for n in (0..GPU_VERTEX_FLOATS).filter(|n| *n != 2) {
            assert_eq!(still[n], shifted[n], "float {n}");
        }
    }
}
