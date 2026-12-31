//! The copy of the scene that a fading body samples while it bends the picture behind it
//! (docs/charts/effects-stages-and-commands-ignored.md, "Bent picture").
//!
//! The reference copies the scene once for each such body, before the body draws, so the copy
//! holds the zone and the bodies drawn before it and never the body itself.
//!
//! Owner and contract:
//! - `kuluu_render_actors::body_scene_shift` clears [`BodySceneCopies::bodies`] each frame and
//!   adds one [`BodySceneCopyBody`] for each body that needs a copy. It gives the parts of the
//!   body the material that samples [`BodySceneCopies::target`].
//! - This plugin queues one [`SceneCopyClass::Body`] draw per body for the operator view. The
//!   draw only fills the target. The parts are ordinary transparent items that sort after it.
//! - All bodies share one target, because each body draws before the next copy.
//! - With no such body there is no target, no queued draw and no pass.
//!
//! Another view that draws the same parts samples the copy of the operator view.

use bevy::asset::{embedded_asset, AssetServer};
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::ViewRangefinder3d;
use bevy::render::render_resource::{
    binding_types::{sampler as smp_entry, texture_2d},
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, FilterMode, FragmentState, LoadOp, MultisampleState, Operations,
    PipelineCache, PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor,
    RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages,
    StoreOp, TextureFormat, TextureSampleType, VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};

use kuluu_render_core::scene_copy::{
    PhaseSlot, SceneCopyClass, SceneCopyDraw, SceneCopyDrawers, SceneCopyPlugin, SceneCopyQueue,
};
use kuluu_render_core::view_camera::OperatorCamera;

/// 8-bit like the reference copy, so a value above 1 clamps.
const COPY_FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;

/// A body that samples a copy of the scene in this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySceneCopyBody {
    /// The entity whose position sorts the parts of the body.
    pub anchor: Entity,
    /// Added to the view depth of the anchor. It puts the copy before every colour draw of the
    /// body.
    pub sort_bias: f32,
}

/// The bodies that need a copy this frame, and the image that receives it.
#[derive(Resource, Default, Debug)]
pub struct BodySceneCopies {
    pub bodies: Vec<BodySceneCopyBody>,
    target: Option<(UVec2, Handle<Image>)>,
}

impl BodySceneCopies {
    /// The image that receives the copies of a view of `size` pixels. A new size makes a new
    /// image, so that the materials of the old one are replaced and not left on a stale texture.
    pub fn target(&mut self, size: UVec2, images: &mut Assets<Image>) -> Handle<Image> {
        let size = size.max(UVec2::ONE);
        if let Some((_, image)) = self.target.as_ref().filter(|(held, _)| *held == size) {
            return image.clone();
        }
        let mut image = Image::new_target_texture(size.x, size.y, COPY_FORMAT, None);
        // The reference samples with linear filtering and wraps past the edge of the scene.
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        let image = images.add(image);
        self.target = Some((size, image.clone()));
        image
    }

    /// Drops the image when no body needs a copy.
    pub fn release_unused(&mut self) {
        if self.bodies.is_empty() {
            self.target = None;
        }
    }
}

/// The bodies of this frame in the render world, each with the position of its anchor.
#[derive(Resource, Default)]
struct BodyCopyFrame {
    bodies: Vec<(Vec3, f32)>,
    target: Option<AssetId<Image>>,
    operator_cam: Option<Entity>,
}

fn extract_body_copies(
    mut frame: ResMut<BodyCopyFrame>,
    copies: Extract<Option<Res<BodySceneCopies>>>,
    anchors: Extract<Query<&GlobalTransform>>,
    operator_cameras: Extract<Query<Entity, With<OperatorCamera>>>,
) {
    frame.bodies.clear();
    frame.target = None;
    let Some(copies) = copies.as_deref().filter(|copies| !copies.bodies.is_empty()) else {
        return;
    };
    frame.bodies.extend(copies.bodies.iter().filter_map(|body| {
        let anchor = anchors.get(body.anchor).ok()?;
        Some((anchor.translation(), body.sort_bias))
    }));
    frame.target = copies.target.as_ref().map(|(_, image)| image.id());
    frame.operator_cam = operator_cameras.iter().next();
}

/// Queues one copy per body, at the depth of its anchor plus its bias.
fn queue_body_copies(
    frame: Res<BodyCopyFrame>,
    views: Query<(Entity, &ExtractedView), With<ViewTarget>>,
    mut queue: ResMut<SceneCopyQueue>,
) {
    let (false, Some(operator_cam)) = (frame.bodies.is_empty(), frame.operator_cam) else {
        return;
    };
    let Some((view_entity, view)) = views.iter().find(|(_, view)| {
        view.retained_view_entity.main_entity.id() == operator_cam
            && view.retained_view_entity.subview_index == 0
    }) else {
        return;
    };
    let rangefinder = ViewRangefinder3d::from_world_from_view(&view.world_from_view.affine());
    for (index, (anchor, sort_bias)) in frame.bodies.iter().enumerate() {
        queue.push(
            view_entity,
            SceneCopyDraw {
                distance: rangefinder.distance(anchor) + sort_bias,
                class: SceneCopyClass::Body,
                index: index as u32,
            },
        );
    }
}

#[derive(Resource)]
struct BodyCopyGpu {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    pipeline: CachedRenderPipelineId,
}

fn init_body_copy_gpu(
    mut commands: Commands,
    device: Res<RenderDevice>,
    assets: Res<AssetServer>,
    cache: Res<PipelineCache>,
    mut drawers: ResMut<SceneCopyDrawers>,
) {
    let shader: Handle<Shader> = assets.load("embedded://kuluu_render_gfx/body_scene_copy.wesl");
    let layout = BindGroupLayoutDescriptor::new(
        "body_scene_copy_bgl",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                smp_entry(SamplerBindingType::Filtering),
            ),
        ),
    );
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("body_scene_copy".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some("vs".into()),
            ..default()
        },
        fragment: Some(FragmentState {
            shader,
            entry_point: Some("fs".into()),
            targets: vec![Some(ColorTargetState {
                format: COPY_FORMAT,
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
    });
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("body_scene_copy_sampler"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..Default::default()
    });
    commands.insert_resource(BodyCopyGpu {
        layout,
        sampler,
        pipeline,
    });
    drawers.register(SceneCopyClass::Body, copy_scene);
}

/// The [`SceneCopyClass::Body`] drawer: fills the shared target with the scene drawn so far.
fn copy_scene(world: &World, view: Entity, _: u32, _: PhaseSlot, ctx: &mut RenderContext) {
    let gpu = world.resource::<BodyCopyGpu>();
    let cache = world.resource::<PipelineCache>();
    let images = world.resource::<RenderAssets<GpuImage>>();
    let (Some(scene), Some(pipeline), Some(target)) = (
        world.get::<ViewTarget>(view),
        cache.get_render_pipeline(gpu.pipeline),
        world
            .resource::<BodyCopyFrame>()
            .target
            .and_then(|target| images.get(target)),
    ) else {
        return;
    };
    let bind_group = world.resource::<RenderDevice>().create_bind_group(
        "body_scene_copy",
        &cache.get_bind_group_layout(&gpu.layout),
        &BindGroupEntries::sequential((scene.main_texture_view(), &gpu.sampler)),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("body_scene_copy"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &target.texture_view,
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
    pass.set_bind_group(0, &bind_group, &[]);
    pass.draw(0..3, 0..1);
}

/// Copies the scene before each body in [`BodySceneCopies`]. Without it, a body that samples the
/// copy adds an empty picture.
pub struct BodySceneCopyPlugin;

impl Plugin for BodySceneCopyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BodySceneCopies>();
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "body_scene_copy.wesl");
        if !app.is_plugin_added::<SceneCopyPlugin>() {
            app.add_plugins(SceneCopyPlugin);
        }
        app.sub_app_mut(RenderApp)
            .init_resource::<BodyCopyFrame>()
            .add_systems(ExtractSchedule, extract_body_copies)
            .add_systems(RenderStartup, init_body_copy_gpu)
            .add_systems(
                Render,
                queue_body_copies.in_set(RenderSystems::PrepareResources),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::TextureUsages;

    #[test]
    fn one_image_serves_every_body_until_the_size_changes_or_no_body_needs_it() {
        let mut images = Assets::<Image>::default();
        let mut copies = BodySceneCopies::default();
        let first = copies.target(UVec2::new(640, 480), &mut images);
        assert_eq!(copies.target(UVec2::new(640, 480), &mut images), first);
        let image = images.get(&first).unwrap();
        assert_eq!(image.texture_descriptor.format, COPY_FORMAT);
        assert!(image
            .texture_descriptor
            .usage
            .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING));

        let resized = copies.target(UVec2::new(800, 600), &mut images);
        assert_ne!(resized, first);

        copies.bodies.push(BodySceneCopyBody {
            anchor: Entity::PLACEHOLDER,
            sort_bias: 0.0,
        });
        copies.release_unused();
        assert!(copies.target.is_some());
        copies.bodies.clear();
        copies.release_unused();
        assert!(copies.target.is_none());
    }
}
