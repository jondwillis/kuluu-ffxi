//! The tinted outline around an actor whose model carries an outline list
//! ([`ffxi_dat::fixed_light::ModelOutline`]).
//!
//! The reference draws the actor into its own image, reduces the image to 256x256 texels, and
//! lays shifted, tinted copies of it over the scene. Then it puts the actor back on top
//! (`docs/atomos-rim-cause-implement-084c-w49-20261224.json`). The copies ignore depth, so the
//! outline can cover a nearer actor by up to its radius.
//!
//! Owner and contract:
//! - An actor-layer plugin publishes [`ActorOutlines`] each frame. It gives each outlined actor
//!   its own [`outline_tag`] and stores that tag in the actor's
//!   [`crate::skinned_ffxi_material::FfxiInstance`] records.
//! - The opaque body draw writes the tag into the scene alpha. After the opaque pass, a pixel
//!   with that alpha is a visible pixel of that actor, so no second draw of the actor is needed.
//! - The pass runs between the opaque and the transparent draws, once for each outlined actor.
//!   It ends each tag that it draws: those pixels leave with alpha one.
//! - Only HDR views with one sample per pixel get the outline. The other view formats clamp or
//!   average the tag.
//!
//! A fading actor stays solid until its alpha is zero. Only the sharp image fades; the copies
//! under it do not, and the untinted one is opaque
//! (`docs/outlined-actor-fade-rule-implement-084c-w67-20261224.json`). So an outlined actor draws
//! its body opaque and tagged at every alpha above zero, and [`ActorOutline::body_alpha`] mixes
//! the sharp body over the reduced one.
//!
//! Differences from the reference:
//! - The untinted copy also covers a few pixels outside the silhouette in the reference. Here it
//!   shows only inside the body.
//! - At the silhouette, the reference shows the scene through a fading body where the reduced
//!   image is thin. Here the sharp body stays there.

use bevy::asset::{embedded_asset, AssetServer};
use bevy::camera::{MainPassResolutionOverride, Viewport};
use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy::render::render_resource::{
    encase, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
    BufferInitDescriptor, BufferUsages, CachedRenderPipelineId, ColorTargetState, ColorWrites,
    Extent3d, FilterMode, FragmentState, LoadOp, MultisampleState, Operations, PipelineCache,
    PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline,
    RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages,
    ShaderType, StoreOp, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType,
    TextureUsages, TextureView, TextureViewDescriptor, VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::{Msaa, ViewTarget};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use ffxi_dat::fixed_light::{ModelOutline, MAX_OUTLINE_ENTRIES};
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};

/// `/localsettings blureffect`. No Config page row holds it.
pub const BLUR_EFFECT: ConfigKey = ConfigKey::new("blur_effect");
/// Blurring starts on.
pub const BLUR_EFFECT_INITIAL: u16 = 1;

/// Whether the kind 0x5E chunk of a model acts at all: its outline and its fixed ambient. That
/// one setting stops both comes from static reading of the reference, not from observation.
pub fn blur_effect_on(values: Option<&ConfigFieldValues>) -> bool {
    values.is_none_or(|v| v.get_or(BLUR_EFFECT, BLUR_EFFECT_INITIAL) != 0)
}

/// Bevy's main texture format for an `Hdr` camera.
const HDR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const REDUCED_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// Edge of the reduced body image.
const REDUCED_TEXELS: u32 = 256;
/// Entry radii are in sixteenths of a pixel.
const RADIUS_UNITS_PER_PIXEL: f32 = 16.0;
/// Height of the reference view in which one entry pixel was measured. A taller view scales
/// the ring with it.
const REFERENCE_VIEW_HEIGHT: f32 = 720.0;
/// The reference adds one degree for each 1/60 s.
const TURN_DEGREES_PER_SECOND: f32 = 60.0;
/// The reference reduces the body image with one bilinear sample, which spans two pixels.
const REFERENCE_FILTER_PIXELS: f32 = 2.0;
const MAX_COPIES: usize = MAX_OUTLINE_ENTRIES - 1;

/// Scene alpha of the first outlined actor. No other opaque draw writes an alpha this large.
const FIRST_TAG: f32 = 16.0;
/// Outlined actors in one frame, from the first in publication order. Each one costs a pass over
/// the whole view.
pub const MAX_OUTLINED_ACTORS: usize = 16;

/// The scene alpha that marks the visible pixels of the outlined actor at `index`.
pub fn outline_tag(index: usize) -> f32 {
    FIRST_TAG + index as f32
}

/// One tinted copy of the body image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingCopy {
    /// Shift in pixels of a view that is 720 pixels high, with y down.
    pub shift: Vec2,
    /// Tint and opacity as `byte / 255`.
    pub colour: Vec4,
}

/// The copies that `outline` draws `seconds` after the ring started to turn.
pub fn ring_copies(outline: &ModelOutline, seconds: f32) -> Vec<RingCopy> {
    let turn = (seconds * TURN_DEGREES_PER_SECOND) % 360.0;
    let step = 360.0 / outline.entry_count().max(1) as f32;
    outline
        .ring()
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let (sin, cos) = (i as f32 * step + turn).to_radians().sin_cos();
            RingCopy {
                shift: Vec2::new(sin, cos) * (entry.radius / RADIUS_UNITS_PER_PIXEL),
                colour: Vec4::from_array(entry.rgba.map(f32::from)) / 255.0,
            }
        })
        .collect()
}

/// The outline of one actor in one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ActorOutline {
    pub copies: Vec<RingCopy>,
    /// Alpha of the sharp body over the reduced one. One while the actor does not fade.
    pub body_alpha: f32,
}

/// The outlined actors of this frame. The actor at index `i` carries [`outline_tag`]`(i)`.
#[derive(Resource, ExtractResource, Clone, Debug, Default, PartialEq)]
#[extract_app(RenderApp)]
pub struct ActorOutlines(pub Vec<ActorOutline>);

/// Mirror of `Outline` in outline_pass.wesl.
#[derive(ShaderType, Clone, Debug)]
struct OutlineUniform {
    region: Vec4,
    tag: f32,
    copies: u32,
    filter_width: f32,
    body_alpha: f32,
    shift: [Vec4; MAX_COPIES],
    colour: [Vec4; MAX_COPIES],
}

impl OutlineUniform {
    /// `region` is the main pass rectangle in the scene texture: corner in xy, size in zw.
    fn new(region: Vec4, index: usize, outline: &ActorOutline) -> Self {
        let copies = &outline.copies;
        let scale = region.w / REFERENCE_VIEW_HEIGHT;
        let mut uniform = Self {
            region,
            tag: outline_tag(index),
            copies: copies.len().min(MAX_COPIES) as u32,
            filter_width: REFERENCE_FILTER_PIXELS * scale,
            body_alpha: outline.body_alpha,
            shift: [Vec4::ZERO; MAX_COPIES],
            colour: [Vec4::ZERO; MAX_COPIES],
        };
        for (i, copy) in copies.iter().take(MAX_COPIES).enumerate() {
            uniform.shift[i] = (copy.shift * scale).extend(0.0).extend(0.0);
            uniform.colour[i] = copy.colour;
        }
        uniform
    }

    fn bytes(&self) -> Vec<u8> {
        let mut data = encase::UniformBuffer::new(Vec::<u8>::new());
        data.write(self).expect("encode outline uniform");
        data.into_inner()
    }
}

/// Draws [`ActorOutlines`]. See the module docs.
pub struct OutlinePassPlugin;

impl Plugin for OutlinePassPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActorOutlines>();
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "outline_pass.wesl");
        app.add_plugins(ExtractResourcePlugin::<ActorOutlines>::default());
        app.sub_app_mut(RenderApp)
            .init_resource::<ReducedBody>()
            .add_systems(RenderStartup, init_gpu)
            .add_systems(
                Render,
                prepare_reduced_body.in_set(RenderSystems::PrepareResources),
            )
            .add_systems(
                Core3d,
                outline_pass
                    .after(main_opaque_pass_3d)
                    .before(main_transparent_pass_3d)
                    .in_set(Core3dSystems::MainPass),
            );
    }
}

/// The reduced body image. It exists only while an actor has an outline, and each actor's pass
/// overwrites it.
#[derive(Resource, Default)]
struct ReducedBody(Option<TextureView>);

fn prepare_reduced_body(
    outlines: Option<Res<ActorOutlines>>,
    device: Res<RenderDevice>,
    mut reduced: ResMut<ReducedBody>,
) {
    if outlines.is_none_or(|o| o.0.is_empty()) {
        reduced.0 = None;
        return;
    }
    reduced.0.get_or_insert_with(|| {
        device
            .create_texture(&TextureDescriptor {
                label: Some("actor_outline_reduced_body"),
                size: Extent3d {
                    width: REDUCED_TEXELS,
                    height: REDUCED_TEXELS,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: REDUCED_FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&TextureViewDescriptor::default())
    });
}

#[derive(Resource)]
struct OutlineGpu {
    reduce_layout: BindGroupLayoutDescriptor,
    ring_layout: BindGroupLayoutDescriptor,
    reduce: CachedRenderPipelineId,
    ring: CachedRenderPipelineId,
    sampler: Sampler,
}

fn init_gpu(
    mut commands: Commands,
    assets: Res<AssetServer>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
) {
    let shader: Handle<Shader> = assets.load("embedded://kuluu_render_gfx/outline_pass.wesl");
    let scene = texture_2d(TextureSampleType::Float { filterable: false });
    let uniform = uniform_buffer::<OutlineUniform>(false);
    let reduce_layout = BindGroupLayoutDescriptor::new(
        "actor_outline_reduce",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (scene, uniform)),
    );
    let ring_layout = BindGroupLayoutDescriptor::new(
        "actor_outline_ring",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                scene,
                uniform,
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let pipeline = |label: &'static str,
                    layout: &BindGroupLayoutDescriptor,
                    entry: &'static str,
                    format: TextureFormat| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: shader.clone(),
                entry_point: Some("vs".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState {
                    format,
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
    };
    let reduce = pipeline(
        "actor_outline_reduce",
        &reduce_layout,
        "fs_reduce",
        REDUCED_FORMAT,
    );
    let ring = pipeline("actor_outline_ring", &ring_layout, "fs_ring", HDR_FORMAT);
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("actor_outline_body"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(OutlineGpu {
        reduce_layout,
        ring_layout,
        reduce,
        ring,
        sampler,
    });
}

/// The rectangle of the scene texture that the main pass drew: corner in xy, size in zw.
fn main_pass_region(viewport: Option<&Viewport>, texture: UVec2) -> Vec4 {
    let (corner, size) = viewport.map_or((UVec2::ZERO, texture), |v| {
        (v.physical_position, v.physical_size)
    });
    let (corner, size) = (corner.as_vec2(), size.as_vec2());
    Vec4::new(corner.x, corner.y, size.x, size.y)
}

fn outline_pass(
    view: ViewQuery<(
        &ExtractedCamera,
        &ViewTarget,
        Option<&MainPassResolutionOverride>,
        Option<&Msaa>,
    )>,
    outlines: Option<Res<ActorOutlines>>,
    reduced: Res<ReducedBody>,
    gpu: Option<Res<OutlineGpu>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (camera, target, resolution_override, msaa) = view.into_inner();
    let (Some(outlines), Some(gpu), Some(reduced)) = (outlines, gpu, reduced.0.as_ref()) else {
        return;
    };
    if target.main_texture_format() != HDR_FORMAT || msaa.is_some_and(|m| m.samples() != 1) {
        return;
    }
    let (Some(reduce), Some(ring)) = (
        cache.get_render_pipeline(gpu.reduce),
        cache.get_render_pipeline(gpu.ring),
    ) else {
        return;
    };
    let size = target.main_texture().size();
    let viewport =
        Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution_override);
    let region = main_pass_region(viewport.as_ref(), UVec2::new(size.width, size.height));
    let reduce_layout = cache.get_bind_group_layout(&gpu.reduce_layout);
    let ring_layout = cache.get_bind_group_layout(&gpu.ring_layout);
    for (index, outline) in outlines.0.iter().enumerate() {
        let uniform = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("actor_outline_uniform"),
            contents: &OutlineUniform::new(region, index, outline).bytes(),
            usage: BufferUsages::UNIFORM,
        });
        let reduce_bind = device.create_bind_group(
            "actor_outline_reduce",
            &reduce_layout,
            &BindGroupEntries::sequential((
                target.main_texture_view(),
                uniform.as_entire_binding(),
            )),
        );
        full_screen_pass(
            &mut ctx,
            "actor_outline_reduce",
            reduced,
            reduce,
            &reduce_bind,
        );
        let write = target.post_process_write();
        let ring_bind = device.create_bind_group(
            "actor_outline_ring",
            &ring_layout,
            &BindGroupEntries::sequential((
                write.source,
                uniform.as_entire_binding(),
                reduced,
                &gpu.sampler,
            )),
        );
        full_screen_pass(
            &mut ctx,
            "actor_outline_ring",
            write.destination,
            ring,
            &ring_bind,
        );
    }
}

fn full_screen_pass(
    ctx: &mut RenderContext,
    label: &'static str,
    view: &TextureView,
    pipeline: &RenderPipeline,
    bind: &BindGroup,
) {
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view,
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
    pass.set_bind_group(0, bind, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload values of model 2325 in the record.
    fn atomos() -> ModelOutline {
        let mut payload = vec![0u8; 12];
        payload[1] = 8;
        for _ in 0..8 {
            payload.extend(98.0f32.to_le_bytes());
            payload.extend([0x81, 0x1a, 0xff, 0x0d]);
        }
        ModelOutline::parse(&payload).unwrap()
    }

    #[test]
    fn the_ring_matches_the_logged_reference_shifts() {
        // Draws 375 to 381 of the record.
        const LOGGED: [[f32; 2]; 7] = [
            [3.42, 5.08],
            [6.01, 1.17],
            [5.08, -3.42],
            [1.17, -6.01],
            [-3.42, -5.08],
            [-6.01, -1.17],
            [-5.08, 3.42],
        ];
        let turned = (LOGGED[0][0].atan2(LOGGED[0][1])).to_degrees();
        let copies = ring_copies(&atomos(), turned / TURN_DEGREES_PER_SECOND);
        assert_eq!(copies.len(), LOGGED.len());
        for (copy, logged) in copies.iter().zip(LOGGED) {
            let off = (copy.shift - Vec2::from(logged)).length();
            assert!(off < 0.02, "{} against {logged:?}", copy.shift);
            let bytes = (copy.colour * 255.0).round();
            assert_eq!(bytes, Vec4::new(129.0, 26.0, 255.0, 13.0));
        }
    }

    #[test]
    fn the_ring_turns_a_full_circle_in_six_seconds() {
        let (start, later) = (ring_copies(&atomos(), 0.0), ring_copies(&atomos(), 6.0));
        assert!(start[0].shift.abs_diff_eq(Vec2::new(0.0, 6.125), 1e-4));
        assert!(start[0].shift.abs_diff_eq(later[0].shift, 1e-3));
        let quarter = ring_copies(&atomos(), 1.5);
        assert!(quarter[0].shift.abs_diff_eq(Vec2::new(6.125, 0.0), 1e-3));
    }

    #[test]
    fn a_taller_view_scales_the_shift_and_each_actor_has_its_own_tag() {
        let outline = ActorOutline {
            copies: ring_copies(&atomos(), 0.0),
            body_alpha: 0.5,
        };
        let region = main_pass_region(None, UVec2::new(2560, 1440));
        let uniform = OutlineUniform::new(region, 2, &outline);
        assert_eq!(uniform.copies, 7);
        assert!((uniform.shift[0].y - 12.25).abs() < 1e-3);
        assert_eq!(uniform.filter_width, 4.0);
        assert_eq!(uniform.body_alpha, 0.5);
        assert_eq!(uniform.tag, outline_tag(2));
        assert_ne!(outline_tag(1), outline_tag(2));
    }

    #[test]
    fn the_shader_mirrors_the_reduced_size_and_copy_count() {
        let shader = include_str!("outline_pass.wesl");
        assert!(shader.contains(&format!("REDUCED_TEXELS: f32 = {REDUCED_TEXELS}.0")));
        assert_eq!(
            shader
                .matches(&format!("array<vec4<f32>, {MAX_COPIES}>"))
                .count(),
            2
        );
    }

    #[test]
    fn the_setting_starts_on() {
        assert!(blur_effect_on(None));
        let mut values = ConfigFieldValues::default();
        assert!(blur_effect_on(Some(&values)));
        values.set(BLUR_EFFECT, 0);
        assert!(!blur_effect_on(Some(&values)));
    }
}
