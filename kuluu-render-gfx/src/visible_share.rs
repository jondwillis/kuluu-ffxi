//! Measures how much of a small box in the world the solid scene leaves visible.
//!
//! A user calls [`VisibleShares::request`] in each frame and reads the answers with
//! [`VisibleShares::share`]. After the opaque pass, one draw compares the requested boxes with
//! the scene depth and writes the counts into a small texture. That texture comes back to the
//! main world 1 to 3 frames later. The reference reads its depth buffer in the same frame
//! (docs/charts/effects-stages-and-commands-ignored.md, "Hidden share of a glow").
//!
//! A frame without requests draws nothing and reads nothing back. WebGL2 cannot load a depth
//! texture, so the wasm viewer does not add [`VisibleSharePlugin`] and has no [`VisibleShares`].

use std::collections::{HashMap, VecDeque};

use bevy::asset::{embedded_asset, AssetServer};
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer,
};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, FragmentState, MultisampleState, Operations, PipelineCache,
    PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
    ShaderStages, ShaderType, TextureFormat, TextureUsages, UniformBuffer, VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, Msaa, ViewDepthStencilTexture};
use bevy::render::{RenderApp, RenderStartup};

use crate::weather::ZoneViewCamera;

/// A row of 64 texels of 4 bytes is 256 bytes, the row alignment of a texture copy, so the
/// bytes that come back hold no padding.
const TARGET_WIDTH: u32 = 64;
const TARGET_HEIGHT: u32 = 16;
/// Texel 0 holds the batch number.
pub const MAX_BOXES: usize = (TARGET_WIDTH * TARGET_HEIGHT) as usize - 1;
const TEXEL_BYTES: usize = 4;
const TARGET_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// The reference tests every second pixel of a 16 by 16 copy of the rectangle.
const SAMPLES_PER_AXIS: u32 = 8;
const SAMPLES: f32 = (SAMPLES_PER_AXIS * SAMPLES_PER_AXIS) as f32;
/// How far a rectangle can reach beyond the screen, in pixels.
const OFF_SCREEN_REACH: f32 = 256.0;
/// Batches that still wait for their answer. More frames than a readback takes.
const WAITING_BATCHES: usize = 16;
/// Frames of requests without an answer after which the measurement counts as absent.
const SILENT_FRAMES: u32 = 60;

/// Names one element: the entity that draws it and its number within that entity.
pub type ShareKey = (Entity, u64);

/// A cube with its faces parallel to the axes of the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShareBox {
    pub centre: Vec3,
    pub half_size: f32,
}

/// The requests of this frame and the latest answers.
#[derive(Resource, Default)]
pub struct VisibleShares {
    boxes: Vec<ShareBox>,
    batch: u32,
    waiting: VecDeque<(u32, Vec<ShareKey>)>,
    answers: HashMap<ShareKey, f32>,
    silent_frames: u32,
}

impl VisibleShares {
    /// Replaces the requests. Call it once in each frame, also with no request. Requests after
    /// the first [`MAX_BOXES`] get no answer.
    pub fn request(&mut self, requests: impl IntoIterator<Item = (ShareKey, ShareBox)>) {
        let (keys, boxes): (Vec<_>, Vec<_>) = requests.into_iter().take(MAX_BOXES).unzip();
        self.boxes = boxes;
        if keys.is_empty() {
            self.waiting.clear();
            self.answers.clear();
            self.silent_frames = 0;
            return;
        }
        self.batch = self.batch.wrapping_add(1);
        self.waiting.push_back((self.batch, keys));
        if self.waiting.len() > WAITING_BATCHES {
            self.waiting.pop_front();
        }
        self.silent_frames = self.silent_frames.saturating_add(1);
    }

    /// The visible share of a box, 0 to 1, from the latest answer that holds it.
    pub fn share(&self, key: ShareKey) -> Option<f32> {
        self.answers.get(&key).copied()
    }

    /// Whether answers arrive. False when no view measures the boxes, such as before the
    /// pipeline is built.
    pub fn answering(&self) -> bool {
        self.silent_frames < SILENT_FRAMES
    }

    /// Takes the bytes of the target texture.
    fn answer(&mut self, bytes: &[u8]) {
        let mut texels = bytes.as_chunks::<TEXEL_BYTES>().0.iter();
        let Some(batch) = texels.next().map(|texel| u32::from_le_bytes(*texel)) else {
            return;
        };
        let Some(at) = self.waiting.iter().position(|(sent, _)| *sent == batch) else {
            return;
        };
        self.waiting.drain(..at);
        self.answers = self.waiting[0]
            .1
            .iter()
            .zip(texels)
            .map(|(&key, texel)| (key, f32::from(texel[0]) / SAMPLES))
            .collect();
        self.silent_frames = 0;
    }
}

/// The part of the screen that a box covers.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ScreenBox {
    corner: Vec2,
    size: Vec2,
    /// The stored depth of the corner nearest to the camera.
    depth: f32,
}

/// The whole pixels around the eight corners of `cube`. `None` when a corner lies before the near
/// plane or no pixel is left: such a box counts as hidden.
fn screen_box(
    cube: ShareBox,
    view_from_world: Mat4,
    clip_from_view: Mat4,
    screen: Vec2,
) -> Option<ScreenBox> {
    let centre = view_from_world.transform_point3(cube.centre);
    let near = clip_from_view.col(3).z;
    if -(centre.z + cube.half_size) <= near {
        return None;
    }
    let mut low = Vec2::INFINITY;
    let mut high = Vec2::NEG_INFINITY;
    let mut depth = 0.0f32;
    for corner in 0..8u8 {
        let side = |bit: u8| {
            if corner & bit == 0 {
                -cube.half_size
            } else {
                cube.half_size
            }
        };
        let ndc = clip_from_view.project_point3(centre + Vec3::new(side(1), side(2), side(4)));
        let pixel = (Vec2::new(ndc.x, -ndc.y) * 0.5 + 0.5) * screen;
        low = low.min(pixel);
        high = high.max(pixel);
        depth = depth.max(ndc.z);
    }
    let reach = |at: Vec2| {
        at.floor().clamp(
            Vec2::splat(-OFF_SCREEN_REACH),
            screen + Vec2::splat(OFF_SCREEN_REACH),
        )
    };
    let (low, high) = (reach(low), reach(high));
    let size = high - low;
    (size.min_element() > 0.0).then_some(ScreenBox {
        corner: low,
        size,
        depth,
    })
}

/// What the render world needs for one batch.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct ShareBatch {
    number: u32,
    boxes: Vec<ShareBox>,
    camera: Option<Entity>,
    target: Handle<Image>,
    /// Holds the [`Readback`] while there are requests.
    reader: Entity,
}

/// Measures the boxes of [`VisibleShares`] in the zone view.
pub struct VisibleSharePlugin;

impl Plugin for VisibleSharePlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "visible_share.wesl");
        app.init_resource::<VisibleShares>()
            .add_plugins(ExtractResourcePlugin::<ShareBatch>::default())
            .add_systems(Startup, create_target)
            .add_systems(PostUpdate, publish_batch);
        app.sub_app_mut(RenderApp)
            .add_systems(RenderStartup, init_gpu)
            .add_systems(
                Core3d,
                measure
                    .after(main_opaque_pass_3d)
                    .before(main_transparent_pass_3d)
                    .in_set(Core3dSystems::MainPass),
            );
    }
}

fn create_target(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new_target_texture(TARGET_WIDTH, TARGET_HEIGHT, TARGET_FORMAT, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(image);
    let reader = commands
        .spawn(Name::new("visible share readback"))
        .observe(
            |done: On<ReadbackComplete>, mut shares: ResMut<VisibleShares>| {
                shares.answer(&done.data);
            },
        )
        .id();
    commands.insert_resource(ShareBatch {
        number: 0,
        boxes: Vec::new(),
        camera: None,
        target,
        reader,
    });
}

fn publish_batch(
    mut commands: Commands,
    shares: Res<VisibleShares>,
    mut batch: ResMut<ShareBatch>,
    cameras: Query<Entity, With<ZoneViewCamera>>,
) {
    if shares.boxes.is_empty() && batch.boxes.is_empty() {
        return;
    }
    if batch.boxes.is_empty() {
        commands
            .entity(batch.reader)
            .insert(Readback::texture(batch.target.clone()));
    } else if shares.boxes.is_empty() {
        commands.entity(batch.reader).remove::<Readback>();
    }
    batch.number = shares.batch;
    batch.boxes.clone_from(&shares.boxes);
    batch.camera = cameras.iter().next();
}

#[derive(Clone, Debug, ShaderType)]
struct BoxesUniform {
    header: Vec4,
    rects: [Vec4; 2 * MAX_BOXES],
}

impl BoxesUniform {
    fn new(batch: &ShareBatch, view_from_world: Mat4, clip_from_view: Mat4, screen: Vec2) -> Self {
        // A half number is exact in a float.
        let [low, high] = [batch.number & 0xFFFF, batch.number >> 16].map(|half| half as f32);
        let mut rects = [Vec4::ZERO; 2 * MAX_BOXES];
        for (rect, &cube) in rects.as_chunks_mut::<2>().0.iter_mut().zip(&batch.boxes) {
            if let Some(on_screen) = screen_box(cube, view_from_world, clip_from_view, screen) {
                rect[0] = Vec4::new(
                    on_screen.corner.x,
                    on_screen.corner.y,
                    on_screen.size.x,
                    on_screen.size.y,
                );
                rect[1] = Vec4::new(on_screen.depth, 1.0, 0.0, 0.0);
            }
        }
        BoxesUniform {
            header: Vec4::new(low, high, screen.x, screen.y),
            rects,
        }
    }
}

/// The depth binding of a view without and with multisampling.
#[derive(Resource)]
struct ShareGpu {
    layouts: [BindGroupLayoutDescriptor; 2],
    pipelines: [CachedRenderPipelineId; 2],
}

fn init_gpu(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let shader: Handle<Shader> = assets.load("embedded://kuluu_render_gfx/visible_share.wesl");
    let layouts = [
        BindGroupLayoutDescriptor::new(
            "visible_share",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (uniform_buffer::<BoxesUniform>(false), texture_depth_2d()),
            ),
        ),
        BindGroupLayoutDescriptor::new(
            "visible_share_msaa",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<BoxesUniform>(false),
                    texture_depth_2d_multisampled(),
                ),
            ),
        ),
    ];
    let pipelines = [false, true].map(|multisampled| {
        let shader_defs = if multisampled {
            vec!["MULTISAMPLED_DEPTH".into()]
        } else {
            Vec::new()
        };
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("visible_share".into()),
            layout: vec![layouts[usize::from(multisampled)].clone()],
            vertex: VertexState {
                shader: shader.clone(),
                entry_point: Some("vs".into()),
                shader_defs: shader_defs.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some("fs".into()),
                shader_defs,
                targets: vec![Some(ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            immediate_size: 0,
            zero_initialize_workgroup_memory: true,
        })
    });
    commands.insert_resource(ShareGpu { layouts, pipelines });
}

type MeasuredView = (
    &'static ExtractedView,
    &'static ViewDepthStencilTexture,
    Option<&'static Msaa>,
    Option<&'static MainPassResolutionOverride>,
);

#[derive(SystemParam)]
struct Device<'w> {
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    cache: Res<'w, PipelineCache>,
    images: Res<'w, RenderAssets<GpuImage>>,
}

fn measure(
    view: ViewQuery<MeasuredView>,
    batch: Option<Res<ShareBatch>>,
    gpu: Option<Res<ShareGpu>>,
    device: Device,
    mut ctx: RenderContext,
) {
    let (Some(batch), Some(gpu)) = (batch, gpu) else {
        return;
    };
    let Device {
        device,
        queue,
        cache,
        images,
    } = device;
    let (view, depth, msaa, resolution_override) = view.into_inner();
    if batch.boxes.is_empty()
        || batch.camera != Some(view.retained_view_entity.main_entity.id())
        || view.retained_view_entity.subview_index != 0
    {
        return;
    }
    let mode = usize::from(msaa.is_some_and(|m| m.samples() > 1));
    let (Some(depth_view), Some(target), Some(pipeline)) = (
        depth.attachment.depth_stencil_views().depth_only_view(),
        images.get(&batch.target),
        cache.get_render_pipeline(gpu.pipelines[mode]),
    ) else {
        return;
    };
    // An upscaler draws the scene into the top-left part of the depth texture.
    let screen = resolution_override.map_or_else(
        || {
            let size = depth.texture().size();
            UVec2::new(size.width, size.height)
        },
        |render| render.0,
    );
    let mut uniform = UniformBuffer::from(BoxesUniform::new(
        &batch,
        view.world_from_view.to_matrix().inverse(),
        view.clip_from_view,
        screen.as_vec2(),
    ));
    uniform.write_buffer(&device, &queue);
    let Some(boxes) = uniform.binding() else {
        return;
    };
    let bind_group = device.create_bind_group(
        "visible_share",
        &cache.get_bind_group_layout(&gpu.layouts[mode]),
        &BindGroupEntries::sequential((boxes, depth_view)),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("visible_share"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &target.texture_view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &bind_group, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;

    const SCREEN: Vec2 = Vec2::new(800.0, 600.0);
    const NEAR: f32 = 0.1;
    const TOLERANCE: f32 = 1e-4;

    fn lens() -> Mat4 {
        PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            aspect_ratio: SCREEN.x / SCREEN.y,
            near: NEAR,
            ..default()
        }
        .get_clip_from_view()
    }

    fn cube(x: f32, z: f32, half_size: f32) -> ShareBox {
        ShareBox {
            centre: Vec3::new(x, 0.0, z),
            half_size,
        }
    }

    fn on_screen(cube: ShareBox) -> Option<ScreenBox> {
        screen_box(cube, Mat4::IDENTITY, lens(), SCREEN)
    }

    fn key(number: u64) -> ShareKey {
        (Entity::PLACEHOLDER, number)
    }

    /// The target texture for a batch whose first boxes got these counts.
    fn texture(batch: u32, counts: &[u8]) -> Vec<u8> {
        let mut bytes = batch.to_le_bytes().to_vec();
        for &count in counts {
            bytes.extend([count, 0, 0, u8::MAX]);
        }
        bytes.resize((MAX_BOXES + 1) * TEXEL_BYTES, 0);
        bytes
    }

    #[test]
    fn the_box_covers_the_corners_and_takes_the_depth_of_the_nearest() {
        // The nearest face is 9 away. At 90 degrees one unit there is 300 / 9 pixels.
        let seen = on_screen(cube(0.0, -10.0, 1.0)).unwrap();
        assert_eq!(seen.corner, Vec2::new(366.0, 266.0));
        assert_eq!(seen.size, Vec2::splat(67.0));
        assert!((seen.depth - NEAR / 9.0).abs() < TOLERANCE);
    }

    #[test]
    fn a_box_before_the_near_plane_is_hidden() {
        assert_eq!(on_screen(cube(0.0, -1.0, 1.0)), None);
        assert_eq!(on_screen(cube(0.0, 5.0, 1.0)), None);
    }

    #[test]
    fn a_box_reaches_at_most_256_pixels_beyond_the_screen() {
        let partly = on_screen(cube(10.0, -10.0, 4.0)).unwrap();
        assert_eq!(partly.corner.x + partly.size.x, SCREEN.x + OFF_SCREEN_REACH);
        assert_eq!(on_screen(cube(100.0, -10.0, 1.0)), None);
    }

    #[test]
    fn an_answer_belongs_to_the_batch_whose_number_it_holds() {
        let mut shares = VisibleShares::default();
        shares.request([
            (key(1), cube(0.0, -5.0, 1.0)),
            (key(2), cube(1.0, -5.0, 1.0)),
        ]);
        shares.request([(key(2), cube(0.0, -5.0, 1.0))]);
        shares.answer(&texture(1, &[64, 16]));
        assert_eq!(shares.share(key(1)), Some(1.0));
        assert_eq!(shares.share(key(2)), Some(0.25));
        shares.answer(&texture(2, &[32]));
        assert_eq!(shares.share(key(1)), None);
        assert_eq!(shares.share(key(2)), Some(0.5));
        shares.answer(&texture(1, &[64, 64]));
        assert_eq!(shares.share(key(2)), Some(0.5), "an old batch is ignored");
    }

    #[test]
    fn without_answers_the_measurement_counts_as_absent() {
        let mut shares = VisibleShares::default();
        let ask = |shares: &mut VisibleShares| shares.request([(key(1), cube(0.0, -5.0, 1.0))]);
        for _ in 1..SILENT_FRAMES {
            ask(&mut shares);
            assert!(shares.answering());
        }
        ask(&mut shares);
        assert!(!shares.answering());
        let latest = shares.batch;
        shares.answer(&texture(latest, &[64]));
        assert!(shares.answering());
    }

    #[test]
    fn the_shader_holds_the_same_sizes() {
        let source = include_str!("visible_share.wesl");
        for line in [
            format!("const TARGET_WIDTH: u32 = {TARGET_WIDTH}u;"),
            format!("const MAX_BOXES: u32 = {MAX_BOXES}u;"),
            format!("const SAMPLES_PER_AXIS: u32 = {SAMPLES_PER_AXIS}u;"),
            format!("rects: array<vec4<f32>, {}>", 2 * MAX_BOXES),
        ] {
            assert!(source.contains(&line), "{line}");
        }
    }
}
