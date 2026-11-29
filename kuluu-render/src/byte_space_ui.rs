//! Local UNORM gauge draws interleaved with ordinary UI over the current destination bytes.

use std::collections::{HashMap, HashSet};

use bevy::asset::{embedded_asset, AssetId};
use bevy::camera::{visibility::InheritedVisibility, CameraMainTextureUsages, CompositingSpace};
use bevy::core_pipeline::{upscaling::upscaling, Core2d, Core2dSystems, Core3d, Core3dSystems};
#[cfg(test)]
use bevy::ecs::schedule::Schedules;
use bevy::ecs::schedule::{IntoSystemSet, ScheduleCleanupPolicy};
use bevy::ecs::system::SystemParamItem;
use bevy::math::{Affine2, FloatOrd};
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::{
    AddRenderCommand, DrawFunctions, PhaseItemExtraIndex, RenderCommand, RenderCommandResult,
    TrackedRenderPass, ViewSortedRenderPhases,
};
use bevy::render::render_resource::{
    binding_types::{sampler, texture_2d, uniform_buffer_sized},
    *,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ResolvedCompositingSpace, ViewTarget};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::ui::{
    CalculatedClip, ComputedStackIndex, ComputedUiTargetCamera, LayoutConfig, UiGlobalTransform,
    UiSystems,
};
use bevy::ui_render::{TransparentUi, UiCameraMap, UiCameraView, UiViewTarget};

use crate::ui_element_atlas::{tint_loaded_rgba, PreparedUiQuad};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ByteSpaceUiBlend {
    Opaque,
    /// Adds source and destination RGBA without weighting by source alpha.
    Additive,
    SourceAlphaAdditive,
    SourceAlphaOver,
    /// Applies clamp(D - S * As) to RGBA, including Ad - As * As.
    SourceAlphaReverseSubtract,
    /// Replaces written channels with S * As, including zero-alpha source texels.
    SourceAlphaReplace,
}

/// Selects the qualified post-MODULATE2X alpha comparison for one quad.
/// Omission preserves drawing without an alpha test. Component changes apply at the next extraction.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ByteSpaceUiAlphaTest {
    /// Rejects fragments whose post-stage alpha rounds to zero after multiplication by 255.
    /// Exact half-step precision is outside this contract.
    GreaterZeroRoundedByte,
}

/// Attach to a layout Node without an ImageNode; the ordinary UI stack supplies its draw order.
/// Fractional layout is required. An explicit LayoutConfig overrides this default and must preserve the intended geometry.
#[derive(Component, Clone)]
#[require(LayoutConfig = LayoutConfig { use_rounding: false })]
pub struct ByteSpaceUiQuad {
    pub prepared: PreparedUiQuad,
    pub tint_argb: u32,
    pub blend: ByteSpaceUiBlend,
}

/// Installed runner capabilities. Individual draws still require supported assets and target formats.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteSpaceUiAvailable {
    pub core_2d: bool,
    pub core_3d: bool,
}

pub struct ByteSpaceUiPlugin;

/// Render systems that precede either UI owner must order before this boundary and the stock UI pass.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteSpaceUiPassSet;

/// Target scratch is ready after this boundary, before any UI batching starts.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteSpaceUiPreparationSet;

#[derive(Resource, Default)]
struct UsageLease(HashSet<Entity>);

impl Plugin for ByteSpaceUiPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "byte_space_ui.wesl");
        embedded_asset!(app, "byte_space_ui_convert.wesl");
        app.init_resource::<UsageLease>()
            .add_systems(PostUpdate, sync_camera_usage.after(UiSystems::Prepare));
        let render = app.sub_app_mut(RenderApp);
        render
            .init_resource::<ExtractedQuads>()
            .init_resource::<PreparedPatches>()
            .configure_sets(
                Render,
                ByteSpaceUiPreparationSet
                    .after(RenderSystems::PhaseSort)
                    .before(RenderSystems::Prepare),
            )
            .add_render_command::<TransparentUi, SkipByteSpace>()
            .add_systems(
                ExtractSchedule,
                extract_quads.after(bevy::ui_render::RenderUiSystems::ExtractCameraViews),
            )
            .add_systems(RenderStartup, init_gpu)
            .add_systems(Render, queue_quads.in_set(RenderSystems::Queue))
            .add_systems(Render, prepare_scratch.in_set(ByteSpaceUiPreparationSet))
            .add_systems(
                Render,
                prepare_patches.in_set(RenderSystems::PrepareBindGroups),
            );
    }

    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let core_2d = render
            .world_mut()
            .try_schedule_scope(Core2d, |world, schedule| {
                replace_owner(
                    schedule,
                    world,
                    bevy::ui_render::ui_pass.into_system_set(),
                    |schedule| {
                        schedule.add_systems(
                            byte_space_ui_pass
                                .in_set(ByteSpaceUiPassSet)
                                .after(Core2dSystems::PostProcess)
                                .before(upscaling),
                        );
                    },
                )
            })
            .unwrap_or(false);
        let core_3d = render
            .world_mut()
            .try_schedule_scope(Core3d, |world, schedule| {
                replace_owner(
                    schedule,
                    world,
                    bevy::ui_render::ui_pass.into_system_set(),
                    |schedule| {
                        schedule.add_systems(
                            byte_space_ui_pass
                                .in_set(ByteSpaceUiPassSet)
                                .after(Core3dSystems::PostProcess)
                                .before(upscaling),
                        );
                    },
                )
            })
            .unwrap_or(false);
        if core_2d || core_3d {
            tracing::info!(core_2d, core_3d, "Byte-space UI runners installed");
            if !core_2d || !core_3d {
                tracing::warn!(
                    core_2d,
                    core_3d,
                    "Byte-space UI runner installation is partial"
                );
            }
            app.insert_resource(ByteSpaceUiAvailable { core_2d, core_3d });
        } else {
            tracing::warn!("Byte-space UI unavailable: no stock UI runner could be replaced");
        }
    }
}

fn replace_owner<S: SystemSet>(
    schedule: &mut Schedule,
    world: &mut World,
    stock: S,
    install: impl FnOnce(&mut Schedule),
) -> bool {
    // Scope the schedule, not Schedules: system initialization can register additional schedules.
    if schedule.initialize(world).is_err() {
        return false;
    }
    if !schedule
        .graph()
        .systems_in_set(stock.intern())
        .is_ok_and(|owners| owners.len() == 1)
    {
        return false;
    }
    match schedule.remove_systems_in_set(stock, world, ScheduleCleanupPolicy::RemoveSystemsOnly) {
        Ok(1) => {
            install(schedule);
            true
        }
        _ => false,
    }
}

fn sync_camera_usage(
    nodes: Query<&ComputedUiTargetCamera, With<ByteSpaceUiQuad>>,
    mut cameras: Query<&mut CameraMainTextureUsages>,
    mut lease: ResMut<UsageLease>,
) {
    let active: HashSet<_> = nodes
        .iter()
        .filter_map(ComputedUiTargetCamera::get)
        .collect();
    lease.0.retain(|camera| {
        if active.contains(camera) {
            return true;
        }
        if let Ok(mut usage) = cameras.get_mut(*camera) {
            usage.0.remove(TextureUsages::COPY_DST);
        }
        false
    });
    for camera in active {
        if let Ok(mut usage) = cameras.get_mut(camera) {
            if !usage.0.contains(TextureUsages::COPY_DST) {
                usage.0.insert(TextureUsages::COPY_DST);
                lease.0.insert(camera);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Vertex {
    position: Vec2,
    uv: Vec2,
    color: Vec4,
}

#[derive(Clone)]
struct ExtractedQuad {
    camera: Entity,
    main: MainEntity,
    order: f32,
    image: AssetId<Image>,
    blend: ByteSpaceUiBlend,
    alpha_test: Option<ByteSpaceUiAlphaTest>,
    vertices: Vec<Vertex>,
}

#[derive(Resource, Default)]
struct ExtractedQuads(HashMap<Entity, ExtractedQuad>);

fn extract_quads(
    mut commands: Commands,
    mut extracted: ResMut<ExtractedQuads>,
    nodes: Extract<
        Query<(
            Entity,
            &ByteSpaceUiQuad,
            &ComputedNode,
            &ComputedStackIndex,
            &UiGlobalTransform,
            &InheritedVisibility,
            &ComputedUiTargetCamera,
            Option<&CalculatedClip>,
            Option<&ByteSpaceUiAlphaTest>,
        )>,
    >,
    map: Extract<UiCameraMap>,
) {
    for entity in extracted.0.keys() {
        commands.entity(*entity).try_despawn();
    }
    extracted.0.clear();
    let mut mapper = map.get_mapper();
    for (entity, quad, node, order, transform, visibility, camera, clip, alpha_test) in &nodes {
        if !visibility.get() || node.size.cmple(Vec2::ZERO).any() {
            continue;
        }
        let Some(camera) = mapper.map(camera) else {
            continue;
        };
        let vertices = clipped_vertices(
            node.size,
            Affine2::from(transform),
            quad.prepared.uvs,
            quad.prepared.loaded_colors,
            quad.tint_argb,
            clip,
        );
        if vertices.is_empty() {
            continue;
        }
        extracted.0.insert(
            commands.spawn_empty().id(),
            ExtractedQuad {
                camera,
                main: entity.into(),
                order: order.0 as f32 + bevy::ui_render::stack_z_offsets::IMAGE,
                image: quad.prepared.image.id(),
                blend: quad.blend,
                alpha_test: alpha_test.copied(),
                vertices,
            },
        );
    }
}

fn clipped_vertices(
    size: Vec2,
    transform: Affine2,
    texture_uvs: [Vec2; 4],
    colors: [[u8; 4]; 4],
    tint: u32,
    clip: Option<&CalculatedClip>,
) -> Vec<Vertex> {
    if clip.is_some_and(CalculatedClip::is_fully_clipped) {
        return Vec::new();
    }
    let uv = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];
    let corners: [Vertex; 4] = std::array::from_fn(|i| Vertex {
        position: transform.transform_point2((uv[i] - Vec2::splat(0.5)) * size),
        uv: texture_uvs[i],
        color: Vec4::from_array(tint_loaded_rgba(colors[i], tint).map(|v| f32::from(v) / 255.0)),
    });
    let mut result = Vec::new();
    for indices in [[0, 2, 1], [1, 2, 3]] {
        let mut polygon = indices.map(|i| corners[i]).to_vec();
        for rect in clip.and_then(CalculatedClip::rects).unwrap_or_default() {
            for (axis, bound, lower) in [
                (0, rect.rect.min.x, true),
                (0, rect.rect.max.x, false),
                (1, rect.rect.min.y, true),
                (1, rect.rect.max.y, false),
            ] {
                polygon = clip_plane(&polygon, |v| {
                    let p = rect.world_to_clip_local.transform_point2(v.position)[axis];
                    if lower {
                        p - bound
                    } else {
                        bound - p
                    }
                });
            }
        }
        for i in 1..polygon.len().saturating_sub(1) {
            result.extend([polygon[0], polygon[i], polygon[i + 1]]);
        }
    }
    result
}

fn clip_plane(vertices: &[Vertex], distance: impl Fn(Vertex) -> f32) -> Vec<Vertex> {
    let mut output = Vec::new();
    let Some(mut previous) = vertices.last().copied() else {
        return output;
    };
    let mut previous_distance = distance(previous);
    for &current in vertices {
        let current_distance = distance(current);
        if (previous_distance >= 0.0) != (current_distance >= 0.0) {
            let t = previous_distance / (previous_distance - current_distance);
            output.push(Vertex {
                position: previous.position.lerp(current.position, t),
                uv: previous.uv.lerp(current.uv, t),
                color: previous.color.lerp(current.color, t),
            });
        }
        if current_distance >= 0.0 {
            output.push(current);
        }
        previous = current;
        previous_distance = current_distance;
    }
    output
}

struct SkipByteSpace;
impl RenderCommand<TransparentUi> for SkipByteSpace {
    type Param = ();
    type ViewQuery = ();
    type ItemQuery = ();
    fn render<'w>(
        _: &TransparentUi,
        _: (),
        _: Option<()>,
        _: SystemParamItem<'w, '_, ()>,
        _: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        RenderCommandResult::Success
    }
}

#[derive(Resource)]
struct ByteSpaceGpu {
    shader: Handle<Shader>,
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    pipelines: HashMap<
        (
            TextureFormat,
            ByteSpaceUiBlend,
            Option<ByteSpaceUiAlphaTest>,
        ),
        CachedRenderPipelineId,
    >,
    scratch: HashMap<Entity, Scratch>,
    conversion_shader: Handle<Shader>,
    conversion_layout: BindGroupLayoutDescriptor,
    conversions: Option<(CachedRenderPipelineId, CachedRenderPipelineId)>,
}

struct Scratch {
    texture: Texture,
    view: TextureView,
    size: UVec2,
    format: TextureFormat,
    target_format: TextureFormat,
    srgb_view: Option<TextureView>,
}

fn gauge_sampler_descriptor() -> SamplerDescriptor<'static> {
    SamplerDescriptor {
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Linear,
        ..default()
    }
}

fn init_gpu(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>) {
    commands.insert_resource(ByteSpaceGpu {
        shader: assets.load("embedded://kuluu_render/byte_space_ui.wesl"),
        layout: BindGroupLayoutDescriptor::new(
            "byte_space_ui",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        ),
        sampler: device.create_sampler(&gauge_sampler_descriptor()),
        pipelines: HashMap::new(),
        scratch: HashMap::new(),
        conversion_shader: assets.load("embedded://kuluu_render/byte_space_ui_convert.wesl"),
        conversion_layout: BindGroupLayoutDescriptor::new(
            "byte_space_ui_conversion",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    uniform_buffer_sized(false, BufferSize::new(16)),
                ),
            ),
        ),
        conversions: None,
    });
}

fn supported_format(format: TextureFormat) -> Option<TextureFormat> {
    match format {
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => {
            Some(TextureFormat::Rgba8Unorm)
        }
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => {
            Some(TextureFormat::Bgra8Unorm)
        }
        _ => None,
    }
}

fn patch_format(
    format: TextureFormat,
    space: Option<&ResolvedCompositingSpace>,
) -> Option<TextureFormat> {
    if format == TextureFormat::Rgba16Float {
        match ResolvedCompositingSpace::space(space) {
            None | Some(CompositingSpace::Linear) => Some(TextureFormat::Rgba8Unorm),
            _ => None,
        }
    } else {
        supported_format(format)
    }
}

fn conversion_pipeline(
    shader: Handle<Shader>,
    layout: BindGroupLayoutDescriptor,
    restore: bool,
) -> RenderPipelineDescriptor {
    let mut descriptor = pipeline_descriptor(
        shader.clone(),
        layout,
        if restore {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba8UnormSrgb
        },
        ByteSpaceUiBlend::Opaque,
    );
    descriptor.vertex.entry_point = Some(if restore { "vs_restore" } else { "vs_seed" }.into());
    if !restore {
        descriptor.vertex.buffers.clear();
    }
    descriptor.fragment.as_mut().unwrap().entry_point = Some("fs_copy".into());
    descriptor
}

fn pipeline_descriptor(
    shader: Handle<Shader>,
    layout: BindGroupLayoutDescriptor,
    format: TextureFormat,
    blend: ByteSpaceUiBlend,
) -> RenderPipelineDescriptor {
    pipeline_descriptor_alpha_test(shader, layout, format, blend, None)
}

fn pipeline_descriptor_alpha_test(
    shader: Handle<Shader>,
    layout: BindGroupLayoutDescriptor,
    format: TextureFormat,
    blend: ByteSpaceUiBlend,
    alpha_test: Option<ByteSpaceUiAlphaTest>,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some("byte_space_ui".into()),
        layout: vec![layout],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some("vs".into()),
            buffers: vec![VertexBufferLayout::from_vertex_formats(
                VertexStepMode::Vertex,
                [
                    VertexFormat::Float32x2,
                    VertexFormat::Float32x2,
                    VertexFormat::Float32x4,
                ],
            )],
            ..default()
        },
        fragment: Some(FragmentState {
            shader,
            entry_point: Some(
                match alpha_test {
                    None => "fs",
                    Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte) => {
                        "fs_greater_zero_rounded_byte"
                    }
                }
                .into(),
            ),
            targets: vec![Some(ColorTargetState {
                format,
                blend: match blend {
                    ByteSpaceUiBlend::Opaque => None,
                    ByteSpaceUiBlend::SourceAlphaOver => Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::OneMinusSrcAlpha,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::OneMinusSrcAlpha,
                            operation: BlendOperation::Add,
                        },
                    }),
                    ByteSpaceUiBlend::Additive => Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                    }),
                    ByteSpaceUiBlend::SourceAlphaAdditive => Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                    }),
                    ByteSpaceUiBlend::SourceAlphaReverseSubtract => Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::ReverseSubtract,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::ReverseSubtract,
                        },
                    }),
                    ByteSpaceUiBlend::SourceAlphaReplace => Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::Zero,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::SrcAlpha,
                            dst_factor: BlendFactor::Zero,
                            operation: BlendOperation::Add,
                        },
                    }),
                },
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        primitive: PrimitiveState {
            cull_mode: None,
            ..default()
        },
        ..default()
    }
}

fn queue_quads(
    quads: Res<ExtractedQuads>,
    mut gpu: Option<ResMut<ByteSpaceGpu>>,
    cameras: Query<&UiCameraView>,
    views: Query<(&ExtractedView, &UiViewTarget)>,
    targets: Query<(&ViewTarget, Option<&ResolvedCompositingSpace>)>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
    draws: Res<DrawFunctions<TransparentUi>>,
    cache: Res<PipelineCache>,
) {
    let Some(gpu) = gpu.as_deref_mut() else {
        return;
    };
    let draw = draws.read().id::<SkipByteSpace>();
    for (&entity, quad) in &quads.0 {
        let Ok(ui) = cameras.get(quad.camera) else {
            continue;
        };
        let Ok((view, target_entity)) = views.get(ui.0) else {
            continue;
        };
        let Ok((target, space)) = targets.get(target_entity.0) else {
            continue;
        };
        let Some(format) = patch_format(target.main_texture_format(), space) else {
            continue;
        };
        if target.main_texture_format() == TextureFormat::Rgba16Float && gpu.conversions.is_none() {
            gpu.conversions = Some((
                cache.queue_render_pipeline(conversion_pipeline(
                    gpu.conversion_shader.clone(),
                    gpu.conversion_layout.clone(),
                    false,
                )),
                cache.queue_render_pipeline(conversion_pipeline(
                    gpu.conversion_shader.clone(),
                    gpu.conversion_layout.clone(),
                    true,
                )),
            ));
        }
        let key = (format, quad.blend, quad.alpha_test);
        let pipeline = if let Some(id) = gpu.pipelines.get(&key) {
            *id
        } else {
            let id = cache.queue_render_pipeline(pipeline_descriptor_alpha_test(
                gpu.shader.clone(),
                gpu.layout.clone(),
                format,
                quad.blend,
                quad.alpha_test,
            ));
            gpu.pipelines.insert(key, id);
            id
        };
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else {
            continue;
        };
        // A marker absent from stock image/material extraction terminates both batching runs.
        phase.add_transient(TransparentUi {
            sort_key: FloatOrd(quad.order),
            entity: (entity, quad.main),
            pipeline,
            draw_function: draw,
            batch_range: 0..1,
            extra_index: PhaseItemExtraIndex::None,
            indexed: false,
        });
    }
}

fn prepare_scratch(
    quads: Res<ExtractedQuads>,
    mut gpu: Option<ResMut<ByteSpaceGpu>>,
    views: Query<(&ViewTarget, Option<&ResolvedCompositingSpace>)>,
    device: Res<RenderDevice>,
) {
    let Some(gpu) = gpu.as_deref_mut() else {
        return;
    };
    let active: HashSet<_> = quads.0.values().map(|q| q.camera).collect();
    gpu.scratch.retain(|entity, scratch| {
        let keep = active.contains(entity)
            && views.get(*entity).is_ok_and(|(target, space)| {
                scratch.size
                    == UVec2::new(
                        target.main_texture().width(),
                        target.main_texture().height(),
                    )
                    && patch_format(target.main_texture_format(), space) == Some(scratch.format)
                    && scratch.target_format == target.main_texture_format()
            });
        if !keep {
            scratch.texture.destroy();
        }
        keep
    });
    for entity in active {
        if gpu.scratch.contains_key(&entity) {
            continue;
        }
        let Ok((target, space)) = views.get(entity) else {
            continue;
        };
        let Some(format) = patch_format(target.main_texture_format(), space) else {
            continue;
        };
        let hdr = target.main_texture_format() == TextureFormat::Rgba16Float;
        let size = UVec2::new(
            target.main_texture().width(),
            target.main_texture().height(),
        );
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("byte_space_ui_scratch"),
            size: Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::COPY_SRC
                | TextureUsages::COPY_DST
                | TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING,
            view_formats: if hdr {
                &[TextureFormat::Rgba8UnormSrgb]
            } else {
                &[]
            },
        });
        let texture_view = texture.create_view(&TextureViewDescriptor::default());
        let srgb_view = hdr.then(|| {
            texture.create_view(&TextureViewDescriptor {
                format: Some(TextureFormat::Rgba8UnormSrgb),
                ..default()
            })
        });
        gpu.scratch.insert(
            entity,
            Scratch {
                texture,
                view: texture_view,
                size,
                format,
                target_format: target.main_texture_format(),
                srgb_view,
            },
        );
    }
}

/// Checks current render dependencies without drawing or consuming queued candidates.
pub(crate) fn required_quads_ready(world: &World, camera: Entity, required: &[MainEntity]) -> bool {
    let Some(ui) = world.get::<UiCameraView>(camera) else {
        return false;
    };
    if world.get::<UiViewTarget>(ui.0).map(|target| target.0) != Some(camera) {
        return false;
    }
    let (Some(target), Some(_camera)) = (
        world.get::<ViewTarget>(camera),
        world.get::<ExtractedCamera>(camera),
    ) else {
        return false;
    };
    let Some(format) = patch_format(
        target.main_texture_format(),
        world.get::<ResolvedCompositingSpace>(camera),
    ) else {
        return false;
    };
    if required.is_empty() {
        return true;
    }
    let hdr = target.main_texture_format() == TextureFormat::Rgba16Float;
    let usage = if hdr {
        TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT
    } else {
        TextureUsages::COPY_SRC | TextureUsages::COPY_DST
    };
    if !target.main_texture().usage().contains(usage) {
        return false;
    }
    let (Some(gpu), Some(cache), Some(quads), Some(images)) = (
        world.get_resource::<ByteSpaceGpu>(),
        world.get_resource::<PipelineCache>(),
        world.get_resource::<ExtractedQuads>(),
        world.get_resource::<RenderAssets<GpuImage>>(),
    ) else {
        return false;
    };
    let size = UVec2::new(
        target.main_texture().width(),
        target.main_texture().height(),
    );
    let Some(scratch) = gpu.scratch.get(&camera).filter(|scratch| {
        scratch.size == size
            && scratch.format == format
            && scratch.target_format == target.main_texture_format()
    }) else {
        return false;
    };
    if hdr
        && !gpu.conversions.is_some_and(|(seed, restore)| {
            scratch.srgb_view.is_some()
                && cache.get_render_pipeline(seed).is_some()
                && cache.get_render_pipeline(restore).is_some()
        })
    {
        return false;
    }
    required.iter().all(|main| {
        let Some(quad) = quads.0.values().find(|quad| quad.main == *main) else {
            return false;
        };
        quad.camera == camera
            && images
                .get(quad.image)
                .is_some_and(|image| image.texture_descriptor.format == TextureFormat::Rgba8Unorm)
            && gpu
                .pipelines
                .get(&(format, quad.blend, quad.alpha_test))
                .is_some_and(|id| cache.get_render_pipeline(*id).is_some())
    })
}

/// Grow-only GPU buffer that keeps its allocation across frames.
struct ReusedBuffer {
    label: &'static str,
    usage: BufferUsages,
    buffer: Option<Buffer>,
}

impl ReusedBuffer {
    fn new(label: &'static str, usage: BufferUsages) -> Self {
        Self {
            label,
            usage,
            buffer: None,
        }
    }

    fn write(&mut self, device: &RenderDevice, queue: &RenderQueue, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let needed = bytes.len() as u64;
        if self.buffer.as_ref().is_none_or(|b| b.size() < needed) {
            self.buffer = Some(device.create_buffer(&BufferDescriptor {
                label: Some(self.label),
                size: needed.next_power_of_two().max(256),
                usage: self.usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.buffer.as_ref().unwrap(), 0, bytes);
    }
}

/// One draw call inside a patch: consecutive quads with the same pipeline and image.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PatchDraw {
    pipeline: CachedRenderPipelineId,
    image: AssetId<Image>,
    vertices: std::ops::Range<u32>,
}

/// Appends a quad's vertex range, extending the previous draw only when it is compatible and contiguous.
fn push_draw(
    draws: &mut Vec<PatchDraw>,
    pipeline: CachedRenderPipelineId,
    image: AssetId<Image>,
    vertices: std::ops::Range<u32>,
) {
    if let Some(last) = draws.last_mut() {
        if last.pipeline == pipeline && last.image == image && last.vertices.end == vertices.start {
            last.vertices.end = vertices.end;
            return;
        }
    }
    draws.push(PatchDraw {
        pipeline,
        image,
        vertices,
    });
}

/// One scratch round trip for a run of adjacent byte-space phase items.
/// No ordinary item draws inside the run, so one copy of the union rectangle,
/// in-order draws into scratch and one copy back produce the bytes of one round trip per quad.
struct PatchRun {
    items: std::ops::Range<usize>,
    rect: URect,
    draws: Vec<PatchDraw>,
    /// Byte offsets of the HDR seed and restore offset uniforms.
    offsets: (u64, u64),
}

struct ViewPatches {
    vertices: ReusedBuffer,
    offsets: ReusedBuffer,
    runs: Vec<PatchRun>,
}

/// Per-camera patch plans and image bind groups, rebuilt each frame into retained GPU storage.
#[derive(Resource, Default)]
struct PreparedPatches {
    views: HashMap<Entity, ViewPatches>,
    bind_groups: HashMap<AssetId<Image>, (TextureViewId, BindGroup)>,
}

fn prepare_patches(
    quads: Res<ExtractedQuads>,
    gpu: Option<Res<ByteSpaceGpu>>,
    ui_views: Query<(&ExtractedView, &UiViewTarget)>,
    targets: Query<(
        &ViewTarget,
        &ExtractedCamera,
        Option<&ResolvedCompositingSpace>,
    )>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    mut prepared: ResMut<PreparedPatches>,
) {
    let prepared = &mut *prepared;
    for view in prepared.views.values_mut() {
        view.runs.clear();
    }
    let Some(gpu) = gpu.as_deref() else {
        prepared.views.clear();
        prepared.bind_groups.clear();
        return;
    };
    let stride = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(16);
    let layout = cache.get_bind_group_layout(&gpu.layout);
    let mut used_views = HashSet::new();
    let mut used_images = HashSet::new();
    for (extracted, target_entity) in &ui_views {
        let camera_entity = target_entity.0;
        let Ok((target, camera, space)) = targets.get(camera_entity) else {
            continue;
        };
        // Buffers stay allocated while the camera exists, so reopening a menu reuses them.
        used_views.insert(camera_entity);
        let Some(phase) = phases.get(&extracted.retained_view_entity) else {
            continue;
        };
        let Some(format) = patch_format(target.main_texture_format(), space) else {
            continue;
        };
        let hdr = target.main_texture_format() == TextureFormat::Rgba16Float;
        let size = UVec2::new(
            target.main_texture().width(),
            target.main_texture().height(),
        );
        if !gpu
            .scratch
            .get(&camera_entity)
            .is_some_and(|s| s.size == size && s.format == format)
        {
            continue;
        }
        let (origin, viewport_size) = camera
            .viewport
            .as_ref()
            .map(|v| (v.physical_position.as_vec2(), v.physical_size.as_vec2()))
            .unwrap_or((Vec2::ZERO, size.as_vec2()));
        let markers =
            phase.items.iter().enumerate().filter_map(|(index, item)| {
                quads.0.contains_key(&item.1.entity.0).then_some(index)
            });
        let mut runs = Vec::new();
        let mut vertex_bytes = Vec::new();
        let mut offset_bytes = Vec::new();
        let mut vertex_count = 0u32;
        for step in phase_steps(phase.items.len(), markers) {
            let PhaseStep::ByteSpace(items) = step else {
                continue;
            };
            // Quads whose pipeline is still compiling stay in the plan; the pass skips their draws.
            let members: Vec<_> = items
                .clone()
                .filter_map(|index| {
                    let quad = &quads.0[&phase.items[index].entity.0];
                    let pipeline = *gpu.pipelines.get(&(format, quad.blend, quad.alpha_test))?;
                    let image = images.get(quad.image)?;
                    if image.texture_descriptor.format != TextureFormat::Rgba8Unorm {
                        return None;
                    }
                    let rect = patch_rect(&quad.vertices, origin, viewport_size, size)?;
                    Some((quad, pipeline, image, rect))
                })
                .collect();
            let Some(rect) = members
                .iter()
                .map(|member| member.3)
                .reduce(|a, b| a.union(b))
            else {
                continue;
            };
            let mut draws = Vec::new();
            for (quad, pipeline, image, _) in members {
                let entry = prepared.bind_groups.entry(quad.image).or_insert_with(|| {
                    (
                        image.texture_view.id(),
                        image_bind_group(&device, &layout, gpu, image),
                    )
                });
                if entry.0 != image.texture_view.id() {
                    *entry = (
                        image.texture_view.id(),
                        image_bind_group(&device, &layout, gpu, image),
                    );
                }
                used_images.insert(quad.image);
                let start = vertex_count;
                push_patch_vertices(&mut vertex_bytes, &quad.vertices, origin, rect);
                vertex_count += quad.vertices.len() as u32;
                push_draw(&mut draws, pipeline, quad.image, start..vertex_count);
            }
            let offsets = if hdr {
                let seed = offset_bytes.len() as u64;
                push_offset(&mut offset_bytes, rect.min.as_ivec2(), stride);
                let restore = offset_bytes.len() as u64;
                push_offset(&mut offset_bytes, -rect.min.as_ivec2(), stride);
                (seed, restore)
            } else {
                (0, 0)
            };
            runs.push(PatchRun {
                items,
                rect,
                draws,
                offsets,
            });
        }
        if runs.is_empty() {
            continue;
        }
        let view = prepared
            .views
            .entry(camera_entity)
            .or_insert_with(|| ViewPatches {
                vertices: ReusedBuffer::new("byte_space_ui_vertices", BufferUsages::VERTEX),
                offsets: ReusedBuffer::new("byte_space_ui_offsets", BufferUsages::UNIFORM),
                runs: Vec::new(),
            });
        view.vertices.write(&device, &queue, &vertex_bytes);
        view.offsets.write(&device, &queue, &offset_bytes);
        view.runs = runs;
    }
    prepared
        .views
        .retain(|entity, _| used_views.contains(entity));
    prepared
        .bind_groups
        .retain(|image, _| used_images.contains(image));
}

fn image_bind_group(
    device: &RenderDevice,
    layout: &BindGroupLayout,
    gpu: &ByteSpaceGpu,
    image: &GpuImage,
) -> BindGroup {
    device.create_bind_group(
        "byte_space_ui",
        layout,
        &BindGroupEntries::sequential((&image.texture_view, &gpu.sampler)),
    )
}

/// Writes clip-space positions relative to the patch rectangle, which maps to the scratch origin.
fn push_patch_vertices(bytes: &mut Vec<u8>, vertices: &[Vertex], origin: Vec2, rect: URect) {
    for vertex in vertices {
        let position = (vertex.position + origin - rect.min.as_vec2()) / rect.size().as_vec2();
        for value in [
            position.x * 2.0 - 1.0,
            1.0 - position.y * 2.0,
            vertex.uv.x,
            vertex.uv.y,
            vertex.color.x,
            vertex.color.y,
            vertex.color.z,
            vertex.color.w,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
}

fn push_offset(bytes: &mut Vec<u8>, offset: IVec2, stride: u64) {
    for value in [offset.x, offset.y, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.resize(bytes.len() + stride as usize - 16, 0);
}

fn byte_space_ui_pass(
    view: ViewQuery<&UiCameraView>,
    world: &World,
    ui_views: Query<(&ExtractedView, &UiViewTarget)>,
    targets: Query<(&ViewTarget, &ExtractedCamera)>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    quads: Res<ExtractedQuads>,
    gpu: Option<Res<ByteSpaceGpu>>,
    prepared: Res<PreparedPatches>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let ui_entity = view.into_inner().0;
    let Ok((extracted, target_entity)) = ui_views.get(ui_entity) else {
        return;
    };
    let Ok((target, camera)) = targets.get(target_entity.0) else {
        return;
    };
    let Some(phase) = phases.get(&extracted.retained_view_entity) else {
        return;
    };
    let patches = prepared.views.get(&target_entity.0);
    let markers = phase
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| quads.0.contains_key(&item.1.entity.0).then_some(index));
    for step in phase_steps(phase.items.len(), markers) {
        match step {
            PhaseStep::Ordinary(range) => {
                render_ordinary(phase, range, world, ui_entity, target, camera, &mut ctx)
            }
            PhaseStep::ByteSpace(items) => {
                let (Some(gpu), Some(patches)) = (gpu.as_deref(), patches) else {
                    continue;
                };
                let Ok(index) = patches
                    .runs
                    .binary_search_by_key(&items.start, |run| run.items.start)
                else {
                    continue;
                };
                let run = &patches.runs[index];
                if run.items == items {
                    draw_patch(
                        run,
                        patches,
                        &prepared.bind_groups,
                        target_entity.0,
                        target,
                        gpu,
                        &device,
                        &cache,
                        &mut ctx,
                    );
                }
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PhaseStep {
    Ordinary(std::ops::Range<usize>),
    /// Adjacent byte-space items share one scratch round trip.
    ByteSpace(std::ops::Range<usize>),
}

/// Splits `count` sorted phase items into ordered runs. `markers` lists the byte-space
/// item indices in ascending order; byte_space_particles.rs shares this split.
pub(crate) fn phase_steps(count: usize, markers: impl Iterator<Item = usize>) -> Vec<PhaseStep> {
    let mut start = 0;
    let mut steps = Vec::new();
    for index in markers {
        if let Some(PhaseStep::ByteSpace(run)) = steps.last_mut() {
            if run.end == index {
                run.end = index + 1;
                start = index + 1;
                continue;
            }
        }
        if start < index {
            steps.push(PhaseStep::Ordinary(start..index));
        }
        steps.push(PhaseStep::ByteSpace(index..index + 1));
        start = index + 1;
    }
    if start < count {
        steps.push(PhaseStep::Ordinary(start..count));
    }
    steps
}

fn render_ordinary(
    phase: &bevy::render::render_phase::SortedRenderPhase<TransparentUi>,
    range: std::ops::Range<usize>,
    world: &World,
    ui: Entity,
    target: &ViewTarget,
    camera: &ExtractedCamera,
    ctx: &mut RenderContext,
) {
    if range.is_empty() {
        return;
    }
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("ui_byte_space_ordinary"),
        color_attachments: &[Some(target.get_unsampled_color_attachment())],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some(viewport) = &camera.viewport {
        pass.set_camera_viewport(viewport);
    }
    if let Err(error) = phase.render_range(&mut pass, world, ui, range) {
        tracing::error!(?error, "UI range failed");
    }
}

fn patch_rect(
    vertices: &[Vertex],
    viewport_origin: Vec2,
    viewport_size: Vec2,
    target_size: UVec2,
) -> Option<URect> {
    let min = vertices
        .iter()
        .fold(Vec2::splat(f32::INFINITY), |p, v| p.min(v.position));
    let max = vertices
        .iter()
        .fold(Vec2::splat(f32::NEG_INFINITY), |p, v| p.max(v.position));
    let min = min.max(Vec2::ZERO) + viewport_origin;
    let max = max.min(viewport_size) + viewport_origin;
    let min = min
        .floor()
        .max(Vec2::ZERO)
        .min(target_size.as_vec2())
        .as_uvec2();
    let max = max
        .ceil()
        .max(Vec2::ZERO)
        .min(target_size.as_vec2())
        .as_uvec2();
    (max.cmpgt(min).all()).then_some(URect::from_corners(min, max))
}

fn draw_patch(
    run: &PatchRun,
    patches: &ViewPatches,
    bind_groups: &HashMap<AssetId<Image>, (TextureViewId, BindGroup)>,
    view: Entity,
    target: &ViewTarget,
    gpu: &ByteSpaceGpu,
    device: &RenderDevice,
    cache: &PipelineCache,
    ctx: &mut RenderContext,
) {
    let hdr = target.main_texture_format() == TextureFormat::Rgba16Float;
    let required = if hdr {
        TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT
    } else {
        TextureUsages::COPY_SRC | TextureUsages::COPY_DST
    };
    if !target.main_texture().usage().contains(required) {
        return;
    }
    let Some(vertices) = patches.vertices.buffer.as_ref() else {
        return;
    };
    let size = UVec2::new(
        target.main_texture().width(),
        target.main_texture().height(),
    );
    let Some(scratch) = gpu.scratch.get(&view).filter(|s| s.size == size) else {
        return;
    };
    // Pipelines can finish compiling after preparation; draws still waiting are skipped this frame.
    let draws: Vec<_> = run
        .draws
        .iter()
        .filter_map(|draw| {
            Some((
                draw,
                cache.get_render_pipeline(draw.pipeline)?,
                &bind_groups.get(&draw.image)?.1,
            ))
        })
        .collect();
    if draws.is_empty() {
        return;
    }
    let rect = run.rect;
    let extent = Extent3d {
        width: rect.width(),
        height: rect.height(),
        depth_or_array_layers: 1,
    };
    let conversions = if hdr {
        let Some((seed_id, restore_id)) = gpu.conversions else {
            return;
        };
        let (Some(seed), Some(restore), Some(srgb), Some(offsets)) = (
            cache.get_render_pipeline(seed_id),
            cache.get_render_pipeline(restore_id),
            scratch.srgb_view.as_ref(),
            patches.offsets.buffer.as_ref(),
        ) else {
            return;
        };
        let layout = cache.get_bind_group_layout(&gpu.conversion_layout);
        let offset = |at: u64| {
            BindingResource::Buffer(BufferBinding {
                buffer: offsets,
                offset: at,
                size: BufferSize::new(16),
            })
        };
        let seed_bind = device.create_bind_group(
            "byte_space_ui_seed",
            &layout,
            &BindGroupEntries::sequential((target.main_texture_view(), offset(run.offsets.0))),
        );
        let restore_bind = device.create_bind_group(
            "byte_space_ui_restore",
            &layout,
            &BindGroupEntries::sequential((srgb, offset(run.offsets.1))),
        );
        Some((seed, restore, srgb, seed_bind, restore_bind))
    } else {
        None
    };
    let main_copy = TexelCopyTextureInfo {
        texture: target.main_texture(),
        mip_level: 0,
        origin: Origin3d {
            x: rect.min.x,
            y: rect.min.y,
            z: 0,
        },
        aspect: TextureAspect::All,
    };
    let scratch_copy = TexelCopyTextureInfo {
        texture: &scratch.texture,
        mip_level: 0,
        origin: Origin3d::ZERO,
        aspect: TextureAspect::All,
    };
    if let Some((seed, _, srgb, seed_bind, _)) = &conversions {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("ui_byte_space_hdr_seed"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: srgb,
                depth_slice: None,
                resolve_target: None,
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
        pass.set_render_pipeline(seed);
        pass.set_bind_group(0, seed_bind, &[]);
        pass.set_viewport(
            0.0,
            0.0,
            rect.width() as f32,
            rect.height() as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(0, 0, rect.width(), rect.height());
        pass.draw(0..3, 0..1);
    } else {
        ctx.command_encoder()
            .copy_texture_to_texture(main_copy, scratch_copy, extent);
    }
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("ui_byte_space_patch"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &scratch.view,
                depth_slice: None,
                resolve_target: None,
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
        pass.set_viewport(
            0.0,
            0.0,
            rect.width() as f32,
            rect.height() as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(0, 0, rect.width(), rect.height());
        pass.set_vertex_buffer(0, vertices.slice(..));
        for (draw, pipeline, bind) in &draws {
            pass.set_render_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(draw.vertices.clone(), 0..1);
        }
    }
    if let Some((_, restore, _, _, restore_bind)) = &conversions {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("ui_byte_space_hdr_restore"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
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
        pass.set_render_pipeline(restore);
        pass.set_bind_group(0, restore_bind, &[]);
        pass.set_viewport(
            rect.min.x as f32,
            rect.min.y as f32,
            rect.width() as f32,
            rect.height() as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
        // Restore only drawn gauge triangles; rounded bounds may include untouched HDR texels.
        pass.set_vertex_buffer(0, vertices.slice(..));
        for (draw, _, _) in &draws {
            pass.draw(draw.vertices.clone(), 0..1);
        }
    } else {
        ctx.command_encoder()
            .copy_texture_to_texture(scratch_copy, main_copy, extent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_boundaries_preserve_prefix_middle_suffix_and_adjacent_draw_order() {
        assert_eq!(
            phase_steps(5, [1, 3].into_iter()),
            vec![
                PhaseStep::Ordinary(0..1),
                PhaseStep::ByteSpace(1..2),
                PhaseStep::Ordinary(2..3),
                PhaseStep::ByteSpace(3..4),
                PhaseStep::Ordinary(4..5),
            ]
        );
        assert_eq!(
            phase_steps(3, [0, 1, 2].into_iter()),
            vec![PhaseStep::ByteSpace(0..3)]
        );
        assert_eq!(
            phase_steps(6, [0, 1, 3, 4].into_iter()),
            vec![
                PhaseStep::ByteSpace(0..2),
                PhaseStep::Ordinary(2..3),
                PhaseStep::ByteSpace(3..5),
                PhaseStep::Ordinary(5..6),
            ]
        );
        assert_eq!(
            phase_steps(3, [].into_iter()),
            vec![PhaseStep::Ordinary(0..3)]
        );
        assert!(phase_steps(0, [].into_iter()).is_empty());
    }

    #[test]
    fn draws_merge_only_contiguous_neighbours_with_the_same_pipeline_and_image() {
        let image = |n: u128| AssetId::<Image>::Uuid {
            uuid: bevy::asset::uuid::Uuid::from_u128(n),
        };
        let pipeline = CachedRenderPipelineId::new;
        let mut draws = Vec::new();
        push_draw(&mut draws, pipeline(1), image(1), 0..6);
        push_draw(&mut draws, pipeline(1), image(1), 6..12);
        push_draw(&mut draws, pipeline(2), image(1), 12..18);
        push_draw(&mut draws, pipeline(1), image(1), 18..24);
        push_draw(&mut draws, pipeline(1), image(2), 24..30);
        push_draw(&mut draws, pipeline(1), image(2), 33..36);
        let draw = |p, i, vertices| PatchDraw {
            pipeline: pipeline(p),
            image: image(i),
            vertices,
        };
        // A different blend or alpha test selects a different pipeline, so it splits the draw.
        assert_eq!(
            draws,
            vec![
                draw(1, 1, 0..12),
                draw(2, 1, 12..18),
                draw(1, 1, 18..24),
                draw(1, 2, 24..30),
                draw(1, 2, 33..36),
            ]
        );
    }

    #[test]
    fn patch_vertices_map_the_patch_rectangle_to_clip_space_and_offsets_keep_alignment() {
        let vertex = |x, y| Vertex {
            position: Vec2::new(x, y),
            uv: Vec2::new(0.25, 0.5),
            color: Vec4::new(0.1, 0.2, 0.3, 0.4),
        };
        let mut bytes = Vec::new();
        push_patch_vertices(
            &mut bytes,
            &[vertex(2.0, 4.0), vertex(12.0, 24.0)],
            Vec2::new(8.0, 6.0),
            URect::new(10, 10, 20, 30),
        );
        let floats: Vec<f32> = bytes
            .chunks(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(
            floats,
            [-1.0, 1.0, 0.25, 0.5, 0.1, 0.2, 0.3, 0.4, 1.0, -1.0, 0.25, 0.5, 0.1, 0.2, 0.3, 0.4]
        );
        let mut offsets = Vec::new();
        push_offset(&mut offsets, IVec2::new(3, -4), 256);
        push_offset(&mut offsets, IVec2::new(-3, 4), 256);
        assert_eq!(offsets.len(), 512);
        assert_eq!(&offsets[256..264], &[253, 255, 255, 255, 4, 0, 0, 0]);
    }

    #[test]
    fn clipping_keeps_full_sheet_uvs_and_tinted_corner_interpolation() {
        let uv = [
            Vec2::new(0.0, 1.0 / 64.0),
            Vec2::new(1.0, 1.0 / 64.0),
            Vec2::new(0.0, 7.0 / 64.0),
            Vec2::new(1.0, 7.0 / 64.0),
        ];
        let colors = [
            [0, 20, 30, 128],
            [128, 20, 30, 128],
            [0, 20, 30, 128],
            [128, 20, 30, 128],
        ];
        let clip = CalculatedClip::default().with_rect(
            Rect::new(-3.0, -2.0, 3.0, 2.0),
            &UiGlobalTransform::default(),
        );
        let vertices = clipped_vertices(
            Vec2::new(10.0, 6.0),
            Affine2::IDENTITY,
            uv,
            colors,
            0x8080_8080,
            Some(&clip),
        );
        assert!(!vertices.is_empty());
        for vertex in vertices {
            assert!(clip.contains_point(vertex.position));
            let local = vertex.position / Vec2::new(10.0, 6.0) + Vec2::splat(0.5);
            assert!(
                (vertex.uv - Vec2::new(local.x, (1.0 + local.y * 6.0) / 64.0)).length() < 0.00001
            );
            assert!((vertex.color.x - local.x * 128.0 / 255.0).abs() < 0.00001);
        }
        assert!(clipped_vertices(
            Vec2::ONE,
            Affine2::IDENTITY,
            uv,
            colors,
            0x8080_8080,
            Some(&CalculatedClip::FullyClipped)
        )
        .is_empty());
    }

    #[test]
    fn patch_rect_rounds_outward_and_respects_viewport_and_target_bounds() {
        let vertex = |x, y| Vertex {
            position: Vec2::new(x, y),
            uv: Vec2::ZERO,
            color: Vec4::ONE,
        };
        assert_eq!(
            patch_rect(
                &[vertex(-1.2, 2.3), vertex(5.2, 7.8)],
                Vec2::new(10.0, 20.0),
                Vec2::new(5.0, 6.0),
                UVec2::new(100, 100)
            ),
            Some(URect::from_corners(UVec2::new(10, 22), UVec2::new(15, 26)))
        );
        assert_eq!(
            patch_rect(
                &[vertex(7.0, 0.0), vertex(8.0, 1.0)],
                Vec2::ZERO,
                Vec2::splat(6.0),
                UVec2::splat(6)
            ),
            None
        );
        assert_eq!(
            patch_rect(&[], Vec2::ZERO, Vec2::splat(6.0), UVec2::splat(6)),
            None
        );
    }

    #[test]
    fn material_variants_preserve_exact_blend_semantics_and_reject_hdr_targets() {
        let layout = BindGroupLayoutDescriptor::new("test", &[]);
        let opaque = pipeline_descriptor(
            Handle::default(),
            layout.clone(),
            TextureFormat::Rgba8Unorm,
            ByteSpaceUiBlend::Opaque,
        );
        assert!(opaque.fragment.unwrap().targets[0]
            .as_ref()
            .unwrap()
            .blend
            .is_none());
        let over = pipeline_descriptor(
            Handle::default(),
            layout.clone(),
            TextureFormat::Rgba8Unorm,
            ByteSpaceUiBlend::SourceAlphaOver,
        );
        let over = over.fragment.unwrap().targets[0]
            .as_ref()
            .unwrap()
            .blend
            .unwrap();
        assert_eq!(over.color.src_factor, BlendFactor::SrcAlpha);
        assert_eq!(over.color.dst_factor, BlendFactor::OneMinusSrcAlpha);
        assert_eq!(over.color.operation, BlendOperation::Add);
        let additive = pipeline_descriptor(
            Handle::default(),
            layout,
            TextureFormat::Rgba8Unorm,
            ByteSpaceUiBlend::SourceAlphaAdditive,
        );
        let blend = additive.fragment.unwrap().targets[0]
            .as_ref()
            .unwrap()
            .blend
            .unwrap();
        assert_eq!(blend.color.src_factor, BlendFactor::SrcAlpha);
        assert_eq!(blend.color.dst_factor, BlendFactor::One);
        assert_eq!(blend.color.operation, BlendOperation::Add);
        assert_eq!(
            supported_format(TextureFormat::Rgba8UnormSrgb),
            Some(TextureFormat::Rgba8Unorm)
        );
        assert_eq!(
            supported_format(TextureFormat::Bgra8UnormSrgb),
            Some(TextureFormat::Bgra8Unorm)
        );
        assert_eq!(supported_format(TextureFormat::Rgba16Float), None);
    }

    #[test]
    fn optional_alpha_test_specializes_only_the_fragment_and_preserves_conversion_paths() {
        for blend in [
            ByteSpaceUiBlend::Opaque,
            ByteSpaceUiBlend::Additive,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            ByteSpaceUiBlend::SourceAlphaOver,
            ByteSpaceUiBlend::SourceAlphaReverseSubtract,
            ByteSpaceUiBlend::SourceAlphaReplace,
        ] {
            let layout = BindGroupLayoutDescriptor::new("test", &[]);
            let ordinary = pipeline_descriptor(
                Handle::default(),
                layout.clone(),
                TextureFormat::Rgba8Unorm,
                blend,
            );
            let tested = pipeline_descriptor_alpha_test(
                Handle::default(),
                layout,
                TextureFormat::Rgba8Unorm,
                blend,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
            );
            assert_eq!(ordinary.vertex.entry_point, tested.vertex.entry_point);
            let ordinary = ordinary.fragment.unwrap();
            let tested = tested.fragment.unwrap();
            assert_eq!(ordinary.entry_point.as_deref(), Some("fs"));
            assert_eq!(
                tested.entry_point.as_deref(),
                Some("fs_greater_zero_rounded_byte")
            );
            assert_eq!(ordinary.targets, tested.targets);
        }
        for restore in [false, true] {
            let conversion = conversion_pipeline(
                Handle::default(),
                BindGroupLayoutDescriptor::new("test", &[]),
                restore,
            );
            assert_ne!(
                conversion.fragment.unwrap().entry_point.as_deref(),
                Some("fs_greater_zero_rounded_byte")
            );
        }
    }

    #[test]
    fn additive_maps_unweighted_rgba_sums_and_keeps_all_channel_writes() {
        for format in [
            TextureFormat::Rgba8Unorm,
            TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8Unorm,
            TextureFormat::Bgra8UnormSrgb,
        ] {
            let descriptor = pipeline_descriptor(
                Handle::default(),
                BindGroupLayoutDescriptor::new("test", &[]),
                supported_format(format).unwrap(),
                ByteSpaceUiBlend::Additive,
            );
            let target = descriptor.fragment.unwrap().targets[0].clone().unwrap();
            assert_eq!(target.format, supported_format(format).unwrap());
            assert_eq!(target.write_mask, ColorWrites::ALL);
            let blend = target.blend.unwrap();
            for component in [blend.color, blend.alpha] {
                assert_eq!(component.src_factor, BlendFactor::One);
                assert_eq!(component.dst_factor, BlendFactor::One);
                assert_eq!(component.operation, BlendOperation::Add);
            }
        }
    }

    #[test]
    fn reverse_subtract_maps_both_channels_and_keeps_native_all_channel_writes() {
        for format in [
            TextureFormat::Rgba8Unorm,
            TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8Unorm,
            TextureFormat::Bgra8UnormSrgb,
        ] {
            let raw_format = supported_format(format).unwrap();
            let descriptor = pipeline_descriptor(
                Handle::default(),
                BindGroupLayoutDescriptor::new("test", &[]),
                raw_format,
                ByteSpaceUiBlend::SourceAlphaReverseSubtract,
            );
            let target = descriptor.fragment.unwrap().targets[0].clone().unwrap();
            assert_eq!(target.format, raw_format);
            assert_eq!(target.write_mask, ColorWrites::ALL);
            let blend = target.blend.unwrap();
            for component in [blend.color, blend.alpha] {
                assert_eq!(component.src_factor, BlendFactor::SrcAlpha);
                assert_eq!(component.dst_factor, BlendFactor::One);
                assert_eq!(component.operation, BlendOperation::ReverseSubtract);
            }
        }
        assert!(supported_format(TextureFormat::Rgba16Float).is_none());
    }

    #[test]
    fn source_alpha_replace_maps_rgb_and_squared_alpha_without_destination_weight() {
        for format in [
            TextureFormat::Rgba8Unorm,
            TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8Unorm,
            TextureFormat::Bgra8UnormSrgb,
        ] {
            let descriptor = pipeline_descriptor(
                Handle::default(),
                BindGroupLayoutDescriptor::new("test", &[]),
                supported_format(format).unwrap(),
                ByteSpaceUiBlend::SourceAlphaReplace,
            );
            let target = descriptor.fragment.unwrap().targets[0].clone().unwrap();
            assert_eq!(target.write_mask, ColorWrites::ALL);
            let blend = target.blend.unwrap();
            for component in [blend.color, blend.alpha] {
                assert_eq!(component.src_factor, BlendFactor::SrcAlpha);
                assert_eq!(component.dst_factor, BlendFactor::Zero);
                assert_eq!(component.operation, BlendOperation::Add);
            }
        }
    }

    #[test]
    fn named_ui_boundary_preserves_explicit_dependencies_and_one_selected_owner() {
        #[derive(Resource, Default)]
        struct Trace(Vec<&'static str>);
        fn before(mut trace: ResMut<Trace>) {
            trace.0.push("before");
        }
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, bevy::ecs::schedule::ScheduleLabel)]
        struct RegisteredDuringInit;
        struct RegistersSchedule;
        impl FromWorld for RegistersSchedule {
            fn from_world(world: &mut World) -> Self {
                world.add_schedule(Schedule::new(RegisteredDuringInit));
                Self
            }
        }
        fn stock(_init: Local<RegistersSchedule>, mut trace: ResMut<Trace>) {
            trace.0.push("stock");
        }
        fn replacement(mut trace: ResMut<Trace>) {
            trace.0.push("replacement");
        }
        fn after(mut trace: ResMut<Trace>) {
            trace.0.push("after");
        }
        for selected in [false, true] {
            for use_2d in [false, true] {
                let mut world = World::new();
                world.init_resource::<Trace>();
                let configure = |schedule: &mut Schedule| {
                    schedule.add_systems((
                        before.before(stock).before(ByteSpaceUiPassSet),
                        stock,
                        after.after(stock).after(ByteSpaceUiPassSet),
                    ));
                };
                let scope = |world: &mut World, schedule: &mut Schedule| {
                    configure(schedule);
                    if selected {
                        assert!(replace_owner(
                            schedule,
                            world,
                            stock.into_system_set(),
                            |schedule| {
                                schedule.add_systems(replacement.in_set(ByteSpaceUiPassSet));
                            }
                        ));
                    }
                };
                if use_2d {
                    world.add_schedule(Schedule::new(Core2d));
                    world.schedule_scope(Core2d, scope);
                    world.run_schedule(Core2d);
                } else {
                    world.add_schedule(Schedule::new(Core3d));
                    world.schedule_scope(Core3d, scope);
                    world.run_schedule(Core3d);
                }
                assert!(world.resource::<Schedules>().contains(RegisteredDuringInit));
                assert_eq!(
                    world.resource::<Trace>().0,
                    [
                        "before",
                        if selected { "replacement" } else { "stock" },
                        "after"
                    ]
                );
            }
        }
    }

    #[test]
    fn unsupported_owner_counts_leave_the_existing_schedule_unchanged() {
        #[derive(Resource, Default)]
        struct Calls(usize);
        fn stock(mut calls: ResMut<Calls>) {
            calls.0 += 1;
        }
        for owners in [0, 2] {
            let mut world = World::new();
            world.init_resource::<Calls>();
            let mut schedule = Schedule::default();
            for _ in 0..owners {
                schedule.add_systems(stock);
            }
            assert!(!replace_owner(
                &mut schedule,
                &mut world,
                stock.into_system_set(),
                |_| panic!("unsupported ownership must not install a replacement")
            ));
            schedule.run(&mut world);
            assert_eq!(world.resource::<Calls>().0, owners);
        }
    }

    #[test]
    fn hdr_conversion_is_limited_to_linear_targets_and_keeps_no_blend_pipelines() {
        for space in [
            None,
            Some(ResolvedCompositingSpace(None)),
            Some(ResolvedCompositingSpace(Some(CompositingSpace::Linear))),
        ] {
            assert_eq!(
                patch_format(TextureFormat::Rgba16Float, space.as_ref()),
                Some(TextureFormat::Rgba8Unorm)
            );
        }
        for space in [CompositingSpace::Srgb, CompositingSpace::Oklab] {
            assert_eq!(
                patch_format(
                    TextureFormat::Rgba16Float,
                    Some(&ResolvedCompositingSpace(Some(space)))
                ),
                None
            );
        }
        assert_eq!(patch_format(TextureFormat::Rgba32Float, None), None);
        for restore in [false, true] {
            let descriptor = conversion_pipeline(
                Handle::default(),
                BindGroupLayoutDescriptor::new("test", &[]),
                restore,
            );
            let target = descriptor.fragment.unwrap().targets[0].clone().unwrap();
            assert_eq!(
                target.format,
                if restore {
                    TextureFormat::Rgba16Float
                } else {
                    TextureFormat::Rgba8UnormSrgb
                }
            );
            assert!(target.blend.is_none());
            assert_eq!(descriptor.vertex.buffers.is_empty(), !restore);
        }
        let sampler = gauge_sampler_descriptor();
        assert_eq!(sampler.mag_filter, FilterMode::Nearest);
        assert_eq!(sampler.min_filter, FilterMode::Linear);
    }

    #[test]
    fn byte_space_quads_require_fractional_layout_without_changing_ordinary_nodes() {
        use crate::ui_element_atlas::PreparedUiMaterial;
        use ffxi_dat::ui_element::BlendFactor as ShapeBlend;
        let quad = ByteSpaceUiQuad {
            prepared: PreparedUiQuad {
                image: Handle::default(),
                rect: Rect::new(0.0, 0.0, 64.0, 6.0),
                rotation: Rot2::IDENTITY,
                uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
                loaded_colors: [[128; 4]; 4],
                material: Some(PreparedUiMaterial {
                    alpha_blend_enabled: false,
                    source_blend_factor: ShapeBlend::Texture,
                    dest_blend_factor: ShapeBlend::Frame,
                    blend_operation: ShapeBlend::Frame,
                }),
            },
            tint_argb: 0x8080_8080,
            blend: ByteSpaceUiBlend::Opaque,
        };
        let mut world = World::new();
        let exact = world.spawn((Node::default(), quad.clone())).id();
        let ordinary = world.spawn(Node::default()).id();
        assert!(!world.get::<LayoutConfig>(exact).unwrap().use_rounding);
        let mut direct = quad.clone();
        direct.prepared.material = None;
        let direct_entity = world.spawn((Node::default(), direct)).id();
        assert!(
            !world
                .get::<LayoutConfig>(direct_entity)
                .unwrap()
                .use_rounding
        );
        assert!(world.get::<LayoutConfig>(ordinary).is_none());
        assert!(LayoutConfig::default().use_rounding);
        let explicit = world
            .spawn((Node::default(), quad, LayoutConfig::default()))
            .id();
        assert!(world.get::<LayoutConfig>(explicit).unwrap().use_rounding);
    }

    #[test]
    fn absent_render_subapp_does_not_claim_availability_or_change_unrelated_state() {
        let mut app = App::new();
        app.insert_resource(crate::input_mode::InputMode::World);
        app.add_plugins(ByteSpaceUiPlugin);
        app.finish();
        app.update();
        assert!(!app.world().contains_resource::<ByteSpaceUiAvailable>());
        assert!(matches!(
            app.world().resource::<crate::input_mode::InputMode>(),
            crate::input_mode::InputMode::World
        ));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod metal_oracle;

#[cfg(all(test, target_os = "macos"))]
mod bevy_phase_oracle;
