//! Byte-space compositing for source-alpha, additive and reverse-subtract particle elements.
//!
//! The reference draws into an 8-bit, non-sRGB target, so its fixed-function blend mixes
//! stored bytes: `dst' = src * a + dst * (1 - a)` per byte, `dst' = src * a + dst` for
//! SRCALPHA / ONE, or `dst' = dst - src * a` with BLENDOP REVSUBTRACT. Kuluu's operator
//! camera renders into an HDR linear target, where the same blend mixes linear light. A
//! light veil over a dark object then lifts it much more than the reference does: the
//! Beaucedine Blizzards sheet fitted 1.4-1.8x the reference alpha for the same authored
//! alpha (kuluu-next-fk50.72). An additive halo over a dark wall also reads
//! brighter and wider (kuluu-next-fk50.98).
//!
//! Owner and contract:
//! - [`FfxiParticleMaterial`] elements that `byte_space_eligible` accepts get a byte-space
//!   pipeline: an [`SCRATCH_FORMAT`] colour target, stored-byte fragment output, and
//!   an alpha channel that accumulates coverage ([`retarget_to_byte_space`]). Only HDR,
//!   single-sample, non-OIT views get it; other views keep linear blending.
//! - This plugin owns the `Transparent3d` phase of every non-OIT view during the render
//!   stage. [`ByteSpaceParticleSet::Hold`] moves those phases out of Bevy's resource, so the
//!   stock `main_transparent_pass_3d` finds nothing to draw, and [`ByteSpaceParticleSet::Draw`]
//!   draws them in sort order. [`ByteSpaceParticleSet::Return`] puts them back before cleanup,
//!   so the retained phase items survive into the next frame. OIT views stay with the stock pass.
//! - Linear items draw into the view target as before. Each run of adjacent byte-space items
//!   seeds a per-view scratch texture from the scene, draws into it against the scene depth,
//!   and restores the pixels it touched into the HDR target. All of this happens inside the
//!   main pass, so bloom, tone mapping and the interface passes see the composited result.
//! - Queued [`kuluu_render_core::scene_copy`] draws (the distortion fans) run between the
//!   items at their own depth, so each one copies only the effects drawn behind it.
//!
//! Profiles: `ViewerPlugins` adds this plugin to both its Reference and Enhanced
//! compositions. Omit it (`ViewerPlugins::with_linear_particle_blending`) to keep linear
//! blending; materials then never request the byte-space target.

use std::collections::{HashMap, HashSet};

use bevy::asset::{embedded_asset, AssetServer};
use bevy::camera::{MainPassResolutionOverride, Viewport};
use bevy::core_pipeline::core_3d::{main_transparent_pass_3d, Transparent3d};
use bevy::core_pipeline::oit::OrderIndependentTransparencySettings;
use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::pbr::MeshPipelineKey;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_phase::{
    CachedRenderPipelinePhaseItem, SortedRenderPhase, ViewSortedRenderPhases,
};
use bevy::render::render_resource::{
    binding_types::texture_2d, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor,
    BindGroupLayoutEntries, BlendComponent, BlendFactor, BlendOperation, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, Extent3d, FragmentState, LoadOp, MultisampleState, Operations,
    PipelineCache, PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor,
    RenderPipelineDescriptor, ShaderStages, StoreOp, Texture, TextureDescriptor, TextureDimension,
    TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
    VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::ffxi_particle_material::FfxiParticleMaterial;
use kuluu_render_core::phase_steps::{phase_steps, PhaseStep};
use kuluu_render_core::scene_copy::{
    insertion_points, interleave, InterleavedStep, PhaseSlot, SceneCopyDrawers, SceneCopyQueue,
    SceneCopySet,
};

/// The colour format a byte-space particle pipeline draws into. UNORM without sRGB: the
/// blend unit mixes the stored bytes themselves.
pub const SCRATCH_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// The scratch texture's second view. Writes through it encode and reads decode, so the
/// seed and restore passes convert between linear light and stored bytes in hardware.
const SCRATCH_SRGB_FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;
/// Bevy's main texture format for an `Hdr` camera.
const HDR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const BYTE_SPACE_SHADER_DEF: &str = "BYTE_SPACE_TARGET";
const BYTE_SPACE_PIPELINE_LABEL: &str = "ffxi_particle_byte_space";

/// The alpha channel of the scratch accumulates coverage, `a' = a + a_dst * (1 - a)`. The
/// seed writes zero, so a restore reads zero only where no particle fragment had alpha.
const COVERAGE_ALPHA: BlendComponent = BlendComponent {
    src_factor: BlendFactor::One,
    dst_factor: BlendFactor::OneMinusSrcAlpha,
    operation: BlendOperation::Add,
};

/// The colour blend of an additive element on the scratch: SRCALPHA / ONE, as the reference
/// stores it. The fragment premultiplies, so the factors are ONE / ONE.
const ADDITIVE_COLOR: BlendComponent = BlendComponent {
    src_factor: BlendFactor::One,
    dst_factor: BlendFactor::One,
    operation: BlendOperation::Add,
};

/// Converts a particle material pipeline to the byte-space target. Returns false, and leaves
/// the descriptor unchanged, unless the view is HDR, single-sample and without OIT, and the
/// element blends. The runner draws a converted pipeline only into the scratch texture.
///
/// Bevy draws `AlphaMode::Add` with its premultiplied blend key: ONE / ONE_MINUS_SRC_ALPHA,
/// with the fragment alpha written as zero. On the scratch, the alpha channel carries
/// coverage instead, so an additive pipeline gets [`ADDITIVE_COLOR`] and the coverage alpha.
pub fn retarget_to_byte_space(
    descriptor: &mut RenderPipelineDescriptor,
    mesh_key: MeshPipelineKey,
) -> bool {
    if mesh_key.msaa_samples() != 1 || mesh_key.contains(MeshPipelineKey::OIT_ENABLED) {
        return false;
    }
    let Some(fragment) = descriptor.fragment.as_mut() else {
        return false;
    };
    let Some(Some(target)) = fragment.targets.first_mut() else {
        return false;
    };
    if target.format != HDR_FORMAT {
        return false;
    }
    let Some(blend) = target.blend.as_mut() else {
        return false;
    };
    blend.alpha = COVERAGE_ALPHA;
    if mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS)
        == MeshPipelineKey::BLEND_PREMULTIPLIED_ALPHA
    {
        blend.color = ADDITIVE_COLOR;
    }
    target.format = SCRATCH_FORMAT;
    fragment.shader_defs.push(BYTE_SPACE_SHADER_DEF.into());
    descriptor.label = Some(BYTE_SPACE_PIPELINE_LABEL.into());
    true
}

/// Selects byte-space compositing for source-alpha particle elements. See the module docs.
pub struct ByteSpaceParticlePlugin;

/// Ordering boundaries of the byte-space particle path.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ByteSpaceParticleSet {
    /// `PostUpdate`: flags eligible materials, before extraction reads them.
    Mark,
    /// `Render`: after bind groups are prepared and before the camera schedules run.
    Hold,
    /// `Core3d`: after the stock transparent pass, inside the main pass.
    Draw,
    /// `Render`: after the camera schedules and before cleanup.
    Return,
}

impl Plugin for ByteSpaceParticlePlugin {
    fn build(&self, app: &mut App) {
        // Without a renderer no runner exists, and a flagged pipeline would have no owner.
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "byte_space_particles.wesl");
        app.add_systems(
            PostUpdate,
            mark_byte_space_materials.in_set(ByteSpaceParticleSet::Mark),
        );
        app.sub_app_mut(RenderApp)
            .init_resource::<HeldTransparentPhases>()
            .init_resource::<ByteSpaceScratch>()
            .configure_sets(
                Render,
                (
                    ByteSpaceParticleSet::Hold
                        .after(RenderSystems::PrepareBindGroups)
                        .before(RenderSystems::Render),
                    ByteSpaceParticleSet::Return
                        .after(RenderSystems::Render)
                        .before(RenderSystems::Cleanup),
                ),
            )
            .configure_sets(
                Core3d,
                ByteSpaceParticleSet::Draw
                    .after(main_transparent_pass_3d)
                    .before(SceneCopySet::Fallback)
                    .in_set(Core3dSystems::MainPass),
            )
            .add_systems(RenderStartup, init_gpu)
            .add_systems(
                Render,
                (
                    prepare_scratch.in_set(RenderSystems::PrepareResources),
                    hold_transparent_phases.in_set(ByteSpaceParticleSet::Hold),
                    return_transparent_phases.in_set(ByteSpaceParticleSet::Return),
                ),
            )
            .add_systems(
                Core3d,
                byte_space_transparent_pass.in_set(ByteSpaceParticleSet::Draw),
            );
    }
}

/// Keeps every eligible material on the byte-space target, including materials created
/// after startup, and clears the flag from a material that stops being eligible.
fn mark_byte_space_materials(materials: Option<ResMut<Assets<FfxiParticleMaterial>>>) {
    let Some(mut materials) = materials else {
        return;
    };
    let changes: Vec<_> = materials
        .iter()
        .filter(|(_, material)| material.byte_space_target() != material.byte_space_eligible())
        .map(|(id, _)| id)
        .collect();
    for id in changes {
        if let Some(mut material) = materials.get_mut(id) {
            material.set_byte_space_target(true);
        }
    }
}

/// The `Transparent3d` phases this plugin draws during the current render stage.
#[derive(Resource, Default)]
struct HeldTransparentPhases(ViewSortedRenderPhases<Transparent3d>);

fn hold_transparent_phases(
    mut stock: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut held: ResMut<HeldTransparentPhases>,
    oit_views: Query<&ExtractedView, With<OrderIndependentTransparencySettings>>,
) {
    let oit: HashSet<_> = oit_views.iter().map(|v| v.retained_view_entity).collect();
    let keys: Vec<_> = stock.keys().filter(|k| !oit.contains(k)).copied().collect();
    for key in keys {
        if let Some(phase) = stock.remove(&key) {
            held.0.insert(key, phase);
        }
    }
}

fn return_transparent_phases(
    mut stock: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut held: ResMut<HeldTransparentPhases>,
) {
    stock.extend(held.0.drain());
}

struct Scratch {
    size: UVec2,
    view: TextureView,
    srgb_view: TextureView,
    // Owns the allocation the two views address.
    _texture: Texture,
}

/// One scratch texture per HDR single-sample view, sized to its main texture.
#[derive(Resource, Default)]
struct ByteSpaceScratch(HashMap<Entity, Scratch>);

fn prepare_scratch(
    views: Query<(Entity, &ViewTarget, Option<&Msaa>), With<ExtractedView>>,
    device: Res<RenderDevice>,
    mut scratch: ResMut<ByteSpaceScratch>,
) {
    let mut live = HashSet::new();
    for (entity, target, msaa) in &views {
        if !byte_space_view(target, msaa) {
            continue;
        }
        live.insert(entity);
        let size = target.main_texture().size();
        let size = UVec2::new(size.width, size.height);
        if scratch.0.get(&entity).is_some_and(|s| s.size == size) {
            continue;
        }
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("byte_space_particle_scratch"),
            size: Extent3d {
                width: size.x.max(1),
                height: size.y.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: SCRATCH_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[SCRATCH_SRGB_FORMAT],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        let srgb_view = texture.create_view(&TextureViewDescriptor {
            label: Some("byte_space_particle_scratch_srgb"),
            format: Some(SCRATCH_SRGB_FORMAT),
            ..default()
        });
        scratch.0.insert(
            entity,
            Scratch {
                size,
                view,
                srgb_view,
                _texture: texture,
            },
        );
    }
    scratch.0.retain(|entity, _| live.contains(entity));
}

fn byte_space_view(target: &ViewTarget, msaa: Option<&Msaa>) -> bool {
    target.main_texture_format() == HDR_FORMAT && msaa.is_none_or(|m| m.samples() == 1)
}

#[derive(Resource)]
struct ByteSpaceParticleGpu {
    layout: BindGroupLayoutDescriptor,
    seed: CachedRenderPipelineId,
    restore: CachedRenderPipelineId,
}

fn init_gpu(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let shader: Handle<Shader> =
        assets.load("embedded://kuluu_render_effects/byte_space_particles.wesl");
    let layout = BindGroupLayoutDescriptor::new(
        "byte_space_particle_copy",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_2d(TextureSampleType::Float { filterable: false }),),
        ),
    );
    let pipeline = |label: &'static str, entry: &'static str, format, write_mask| {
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
                    write_mask,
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
    let seed = pipeline(
        "byte_space_particle_seed",
        "fs_seed",
        SCRATCH_SRGB_FORMAT,
        ColorWrites::ALL,
    );
    // The scene alpha is left as it was; only colour returns from the scratch.
    let restore = pipeline(
        "byte_space_particle_restore",
        "fs_restore",
        HDR_FORMAT,
        ColorWrites::COLOR,
    );
    commands.insert_resource(ByteSpaceParticleGpu {
        layout,
        seed,
        restore,
    });
}

/// True when a phase item's pipeline was converted by [`retarget_to_byte_space`]. A pipeline
/// that is not ready reads false; the draw skips it in either pass.
fn draws_in_byte_space(cache: &PipelineCache, id: CachedRenderPipelineId) -> bool {
    cache.get_render_pipeline(id).is_some()
        && cache
            .get_render_pipeline_descriptor(id)
            .fragment
            .as_ref()
            .and_then(|fragment| fragment.targets.first())
            .and_then(Option::as_ref)
            .is_some_and(|target| target.format == SCRATCH_FORMAT)
}

/// Draws a held `Transparent3d` phase in sort order: linear runs into the view target,
/// byte-space runs through the scratch texture.
fn byte_space_transparent_pass(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
        Option<&MainPassResolutionOverride>,
        Option<&Msaa>,
    )>,
    held: Res<HeldTransparentPhases>,
    scratch: Res<ByteSpaceScratch>,
    gpu: Option<Res<ByteSpaceParticleGpu>>,
    scene_copies: Option<Res<SceneCopyQueue>>,
    scene_copy_drawers: Option<Res<SceneCopyDrawers>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let view_entity = view.entity();
    let (camera, extracted, target, depth, resolution_override, msaa) = view.into_inner();
    let Some(phase) = held.0.get(&extracted.retained_view_entity) else {
        return;
    };
    let copy_draws = match (&scene_copies, &scene_copy_drawers) {
        (Some(queue), Some(_)) => queue.draws(view_entity),
        _ => &[],
    };
    if phase.items.is_empty() && copy_draws.is_empty() {
        return;
    }
    let viewport =
        Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution_override);
    let byte_space = byte_space_view(target, msaa);
    let held_view = HeldView {
        phase,
        world,
        view_entity,
        depth,
        viewport,
    };
    let markers = phase
        .items
        .values()
        .enumerate()
        .filter_map(|(index, item)| {
            (byte_space && draws_in_byte_space(&cache, item.cached_pipeline())).then_some(index)
        });
    let item_count = phase.items.len();
    let steps = phase_steps(item_count, markers);
    let distances: Vec<f32> = phase.items.values().map(|item| item.distance).collect();
    let points = insertion_points(&distances, copy_draws);
    if let Some(queue) = scene_copies.as_deref().filter(|_| !copy_draws.is_empty()) {
        queue.mark_placed(view_entity);
    }
    let mut copies = None;
    for step in interleave(steps, &points) {
        let step = match step {
            InterleavedStep::Phase(step) => step,
            InterleavedStep::SceneCopy(n) => {
                if let Some(drawers) = scene_copy_drawers.as_deref() {
                    let before = points
                        .iter()
                        .find(|(_, draw)| *draw == n)
                        .map_or(item_count, |(at, _)| *at);
                    let slot = PhaseSlot {
                        before,
                        items: item_count,
                    };
                    drawers.draw(world, view_entity, &copy_draws[n], slot, &mut ctx);
                }
                continue;
            }
        };
        match step {
            PhaseStep::Ordinary(range) => {
                let color = target.get_color_attachment();
                held_view.draw(range, color, "main_transparent_pass_3d", &mut ctx);
            }
            PhaseStep::ByteSpace(range) => {
                let ready = gpu.as_deref().and_then(|gpu| {
                    Some((
                        gpu,
                        scratch.0.get(&view_entity)?,
                        cache.get_render_pipeline(gpu.seed)?,
                        cache.get_render_pipeline(gpu.restore)?,
                    ))
                });
                // A byte-space pipeline cannot draw into the HDR target, so its items wait
                // for the copy pipelines and the scratch texture.
                let Some((gpu, scratch, seed, restore)) = ready else {
                    warn_once!("byte-space particles skipped: copy pipelines or scratch not ready");
                    continue;
                };
                let (seed_bind, restore_bind) = copies.get_or_insert_with(|| {
                    let layout = cache.get_bind_group_layout(&gpu.layout);
                    let bind = |label, source: &TextureView| -> BindGroup {
                        device.create_bind_group(
                            label,
                            &layout,
                            &BindGroupEntries::sequential((source,)),
                        )
                    };
                    (
                        bind("byte_space_particle_seed", target.main_texture_view()),
                        bind("byte_space_particle_restore", &scratch.srgb_view),
                    )
                });
                full_screen_copy(
                    &mut ctx,
                    "byte_space_particle_seed",
                    RenderPassColorAttachment {
                        view: &scratch.srgb_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Default::default()),
                            store: StoreOp::Store,
                        },
                    },
                    seed,
                    seed_bind,
                );
                let color = RenderPassColorAttachment {
                    view: &scratch.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                };
                held_view.draw(range, color, "byte_space_particle_pass", &mut ctx);
                full_screen_copy(
                    &mut ctx,
                    "byte_space_particle_restore",
                    target.get_unsampled_color_attachment(),
                    restore,
                    restore_bind,
                );
            }
        }
    }
}

/// One view's held phase and the attachments every range of it shares.
struct HeldView<'w> {
    phase: &'w SortedRenderPhase<Transparent3d>,
    world: &'w World,
    view_entity: Entity,
    depth: &'w ViewDepthStencilTexture,
    viewport: Option<Viewport>,
}

impl HeldView<'_> {
    fn draw(
        &self,
        range: std::ops::Range<usize>,
        color: RenderPassColorAttachment,
        label: &'static str,
        ctx: &mut RenderContext,
    ) {
        let HeldView {
            phase,
            world,
            view_entity,
            depth,
            ref viewport,
        } = *self;
        let diagnostics = ctx.diagnostic_recorder();
        let diagnostics = diagnostics.as_deref();
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(color)],
            // Transparent draws test against the opaque depth; a depth-writing element still
            // writes, as in the stock pass.
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let span = diagnostics.pass_span(&mut pass, label);
        if let Some(viewport) = viewport {
            pass.set_camera_viewport(viewport);
        }
        if let Err(error) = phase.render_range(&mut pass, world, view_entity, range) {
            error!("Error encountered while rendering the transparent phase {error:?}");
        }
        span.end(&mut pass);
    }
}

fn full_screen_copy(
    ctx: &mut RenderContext,
    label: &'static str,
    color: RenderPassColorAttachment,
    pipeline: &bevy::render::render_resource::RenderPipeline,
    bind: &BindGroup,
) {
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(color)],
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
    use bevy::render::render_resource::BlendState;

    fn hdr_descriptor(blend: Option<BlendState>) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("ffxi_particle".into()),
            fragment: Some(FragmentState {
                targets: vec![Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }

    fn single_sample() -> MeshPipelineKey {
        MeshPipelineKey::from_msaa_samples(1)
    }

    #[test]
    fn a_blended_hdr_pipeline_moves_to_the_scratch_format_with_coverage_alpha() {
        let mut descriptor = hdr_descriptor(Some(BlendState::ALPHA_BLENDING));
        assert!(retarget_to_byte_space(&mut descriptor, single_sample()));
        let fragment = descriptor.fragment.as_ref().unwrap();
        let target = fragment.targets[0].as_ref().unwrap();
        assert_eq!(target.format, SCRATCH_FORMAT);
        let blend = target.blend.unwrap();
        assert_eq!(blend.color, BlendState::ALPHA_BLENDING.color);
        assert_eq!(blend.alpha, COVERAGE_ALPHA);
        assert!(fragment.shader_defs.contains(&BYTE_SPACE_SHADER_DEF.into()));
    }

    #[test]
    fn other_views_and_unblended_pipelines_stay_linear() {
        let unchanged = |mut descriptor: RenderPipelineDescriptor, key| {
            let before = format!("{descriptor:?}");
            assert!(!retarget_to_byte_space(&mut descriptor, key));
            assert_eq!(format!("{descriptor:?}"), before);
        };
        let blended = || hdr_descriptor(Some(BlendState::ALPHA_BLENDING));
        unchanged(blended(), MeshPipelineKey::from_msaa_samples(4));
        unchanged(blended(), single_sample() | MeshPipelineKey::OIT_ENABLED);
        unchanged(hdr_descriptor(None), single_sample());
        let mut ldr = blended();
        ldr.fragment.as_mut().unwrap().targets[0]
            .as_mut()
            .unwrap()
            .format = TextureFormat::Rgba8UnormSrgb;
        unchanged(ldr, single_sample());
    }

    #[test]
    fn an_additive_pipeline_adds_one_to_one_on_the_scratch() {
        let mut descriptor = hdr_descriptor(Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let additive = single_sample() | MeshPipelineKey::BLEND_PREMULTIPLIED_ALPHA;
        assert!(retarget_to_byte_space(&mut descriptor, additive));
        let target = descriptor.fragment.as_ref().unwrap().targets[0]
            .as_ref()
            .unwrap();
        assert_eq!(target.format, SCRATCH_FORMAT);
        let blend = target.blend.unwrap();
        assert_eq!(blend.color, ADDITIVE_COLOR);
        assert_eq!(blend.alpha, COVERAGE_ALPHA);
    }

    #[test]
    fn source_alpha_and_additive_elements_take_the_byte_space_target() {
        use crate::ffxi_particle_material::ParticleFog;
        use crate::particle_sim::D3mDrawPath;
        use kuluu_render_gfx::dat_d3m::D3mBlendMode;
        let mut app = App::new();
        app.init_resource::<Assets<FfxiParticleMaterial>>()
            .add_systems(Update, mark_byte_space_materials);
        let material = |blend| {
            FfxiParticleMaterial::new(
                blend,
                None,
                ParticleFog::Off,
                0.0,
                false,
                D3mDrawPath::MmbUntextured,
                false,
            )
        };
        let textured = |blend, path| {
            FfxiParticleMaterial::new(
                blend,
                Some(Handle::default()),
                ParticleFog::Off,
                0.0,
                false,
                path,
                false,
            )
        };
        let mut sky = textured(D3mBlendMode::Additive, D3mDrawPath::D3m);
        sky.set_sky_layer(&default());
        let projected = FfxiParticleMaterial::for_def(
            &ffxi_dat::particle_gen::ParticleGeneratorDef {
                blend: ffxi_dat::particle_gen::ParticleBlend::Additive,
                zone_projected: true,
                ..Default::default()
            },
            Some(Handle::default()),
            0,
            D3mDrawPath::D3m,
        );
        let dest_color = FfxiParticleMaterial::for_def(
            &ffxi_dat::particle_gen::ParticleGeneratorDef {
                blend: ffxi_dat::particle_gen::ParticleBlend::Blend,
                blend_byte: 0x49,
                ..Default::default()
            },
            None,
            0,
            D3mDrawPath::D3m,
        );
        let reverse_subtract = |blend_byte, texture| {
            FfxiParticleMaterial::for_def(
                &ffxi_dat::particle_gen::ParticleGeneratorDef {
                    blend: ffxi_dat::particle_gen::ParticleBlend::Subtract,
                    blend_byte,
                    ..Default::default()
                },
                texture,
                0,
                D3mDrawPath::D3m,
            )
        };
        let handles = {
            let mut materials = app
                .world_mut()
                .resource_mut::<Assets<FfxiParticleMaterial>>();
            [
                materials.add(material(D3mBlendMode::Blended)),
                materials.add(material(D3mBlendMode::Additive)),
                materials.add(material(D3mBlendMode::Subtractive)),
                materials.add(dest_color),
                materials.add(textured(D3mBlendMode::Additive, D3mDrawPath::D3m)),
                materials.add(textured(D3mBlendMode::Additive, D3mDrawPath::Mmb)),
                materials.add(textured(D3mBlendMode::Subtractive, D3mDrawPath::D3m)),
                materials.add(sky),
                materials.add(projected),
                materials.add(reverse_subtract(0x42, Some(Handle::default()))),
                materials.add(reverse_subtract(0x42, None)),
                materials.add(reverse_subtract(0x41, Some(Handle::default()))),
                materials.add(FfxiParticleMaterial::for_def(
                    &ffxi_dat::particle_gen::ParticleGeneratorDef {
                        blend: ffxi_dat::particle_gen::ParticleBlend::Subtract,
                        blend_byte: 0x42,
                        ..Default::default()
                    },
                    None,
                    0,
                    D3mDrawPath::MmbUntextured,
                )),
            ]
        };
        app.update();
        let materials = app.world().resource::<Assets<FfxiParticleMaterial>>();
        let flags: Vec<_> = handles
            .iter()
            .map(|h| materials.get(h).unwrap().byte_space_target())
            .collect();
        assert_eq!(
            flags,
            [true, true, false, false, true, true, false, true, true, true, false, false, true],
            "blended, untextured additive, subtractive, DESTCOLOR, additive D3m sheet, \
             additive MMB, textured subtractive, sky layer, projected, reverse-subtract D3m \
             sheet, textureless D3m reverse subtract, subtract byte 0x41, untextured MMB \
             reverse subtract"
        );
    }

    #[test]
    fn held_phases_return_intact_and_oit_views_stay_with_the_stock_pass() {
        use bevy::render::view::RetainedViewEntity;
        let mut world = World::new();
        let view = |n| RetainedViewEntity::new(Entity::from_raw_u32(n).unwrap().into(), None, 0);
        let mut stock = ViewSortedRenderPhases::<Transparent3d>::default();
        stock.insert(view(1), SortedRenderPhase::default());
        stock.insert(view(2), SortedRenderPhase::default());
        world.insert_resource(stock);
        world.init_resource::<HeldTransparentPhases>();
        world.spawn((
            ExtractedView {
                retained_view_entity: view(2),
                ..test_view()
            },
            OrderIndependentTransparencySettings::default(),
        ));
        world.run_system_cached(hold_transparent_phases).unwrap();
        let stock = world.resource::<ViewSortedRenderPhases<Transparent3d>>();
        assert!(!stock.contains_key(&view(1)), "the runner owns view 1");
        assert!(
            stock.contains_key(&view(2)),
            "the OIT view stays with the stock pass"
        );
        assert!(world
            .resource::<HeldTransparentPhases>()
            .0
            .contains_key(&view(1)));
        world.run_system_cached(return_transparent_phases).unwrap();
        let stock = world.resource::<ViewSortedRenderPhases<Transparent3d>>();
        assert!(stock.contains_key(&view(1)) && stock.contains_key(&view(2)));
        assert!(world.resource::<HeldTransparentPhases>().0.is_empty());
    }

    /// Byte value of the 230-grey sheet at alpha 0.3 over the 40-grey backdrop when the blend
    /// mixes stored bytes: `230 * 0.3 + 40 * 0.7`.
    const BYTE_SPACE_SHEET: f32 = 97.0;
    /// The same sheet mixed in linear light and encoded: `encode(0.3 * 0.791 + 0.7 * 0.0212)`.
    const LINEAR_SHEET: f32 = 137.0;
    const BACKDROP: u8 = 40;
    /// The stored texel of the additive test sheet.
    const ADDITIVE_TEXEL: u8 = 200;
    /// Byte value of the additive sheet over the backdrop when the blend adds stored bytes:
    /// the NonZeroTwoTSS table gives rgb 200/255 at alpha 0.3, so `40 + 200 * 0.3`.
    const BYTE_SPACE_ADDITIVE_SHEET: f32 = 100.0;
    /// The same sheet staged on the linear texel and added in linear light, then encoded:
    /// `encode(0.3 * decode(200/255) + decode(40/255))`.
    const LINEAR_ADDITIVE_SHEET: f32 = 122.0;
    /// The untextured additive sheet's stored colour, 2 * D * F with D = 0.5.
    const UNTEXTURED_ADDITIVE_RGB: u8 = 200;
    /// The untextured additive sheet over the backdrop when the blend adds stored bytes:
    /// DoD3mDraw's table gives rgb 200/255 at alpha 4 * Da * Fa = 0.3, so `40 + 200 * 0.3`.
    const BYTE_SPACE_UNTEXTURED_ADDITIVE_SHEET: f32 = 100.0;
    /// The stored texel of the reverse-subtract test sheet.
    const REVERSE_SUBTRACT_TEXEL: u8 = 100;
    /// Byte value of the reverse-subtract sheet over the backdrop when the blend subtracts
    /// stored bytes: rgb 100/255 at alpha 0.3, so `40 - 100 * 0.3`.
    const BYTE_SPACE_REVERSE_SUBTRACT_SHEET: f32 = 10.0;

    /// The projected test sheet's stored factor channel and alpha.
    const PROJECTED_FACTOR: u8 = 102;
    const PROJECTED_FACTOR_ALPHA: f32 = 0.15;
    /// Byte value of the projected sheet over the backdrop: rgb is `255 * 0.8^2` and the element alpha is
    /// `2 * 2 * 0.15`, so `40 + 163.2 * 0.6 * 2 * 0.6^2`.
    const BYTE_SPACE_PROJECTED_SHEET: f32 = 110.5;

    #[derive(Clone, Copy)]
    enum Sheet {
        /// DoD3mDraw's untextured table with a source-alpha blend.
        Blended,
        /// A textured D3m sheet with SRCALPHA / ONE, as a lamp halo draws.
        AdditiveTextured,
        /// DoD3mDraw's untextured table with SRCALPHA / ONE, as a gate wash volume draws.
        AdditiveUntextured,
        /// A textured D3m sheet at blend byte 0x42: SRCALPHA / ONE with BLENDOP REVSUBTRACT.
        ReverseSubtractTextured,
        /// DoD3mDraw's untextured table at blend byte 0x42, as Selbina's water band draws.
        ReverseSubtractUntextured,
        /// A white D3m sheet of the projected class: the frame gains `(2 * F)^2 * T * a * min(2 * a^2, 1)`.
        Projected,
    }

    /// Renders one sheet over a flat backdrop through the production particle material and
    /// returns the sRGB bytes at the sheet centre and at a corner outside it.
    fn capture_sheet(byte_space: bool, sheet: Sheet) -> ([f32; 3], [f32; 3]) {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::asset::RenderAssetUsages;
        use bevy::camera::{Hdr, RenderTarget};
        use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
        use bevy::mesh::{Indices, PrimitiveTopology};
        use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
        use std::sync::{Arc, Mutex};

        use crate::ffxi_particle_material::ParticleFog;
        use crate::particle_sim::D3mDrawPath;
        use kuluu_render_gfx::dat_d3m::D3mBlendMode;

        const SIZE: u32 = 64;
        const CAPTURE_FRAME: u32 = 20;
        const EXIT_FRAME: u32 = 60;

        #[derive(Resource, Clone, Default)]
        struct Captured(Arc<Mutex<Option<([f32; 3], [f32; 3])>>>);
        #[derive(Resource)]
        struct Target(Handle<Image>);
        #[derive(Resource, Clone, Copy)]
        struct Kind(Sheet);

        fn setup(
            kind: Res<Kind>,
            mut commands: Commands,
            mut images: ResMut<Assets<Image>>,
            mut meshes: ResMut<Assets<Mesh>>,
            mut materials: ResMut<Assets<FfxiParticleMaterial>>,
        ) {
            let mut image = Image::new_fill(
                Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC
                | TextureUsages::RENDER_ATTACHMENT;
            let target = images.add(image);
            commands.spawn((
                Camera3d::default(),
                Camera {
                    clear_color: ClearColorConfig::Custom(Color::srgb_u8(
                        BACKDROP, BACKDROP, BACKDROP,
                    )),
                    ..default()
                },
                Hdr,
                Tonemapping::None,
                DebandDither::Disabled,
                Msaa::Off,
                RenderTarget::Image(target.clone().into()),
                Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
            ));
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            );
            let corners = [
                [-0.5, -0.5, 0.0],
                [0.5, -0.5, 0.0],
                [0.5, 0.5, 0.0],
                [-0.5, 0.5, 0.0],
            ];
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, corners.to_vec());
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; 4]);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.5f32; 4]; 4]);
            let (factor, material) = match kind.0 {
                // DoD3mDraw's untextured table: rgb 2 * D * F = 230/255, alpha 4 * Da * Fa = 0.3.
                Sheet::Blended => {
                    let grey = 230.0 / 255.0;
                    let material = FfxiParticleMaterial::new(
                        D3mBlendMode::Blended,
                        None,
                        ParticleFog::Off,
                        0.0,
                        false,
                        D3mDrawPath::MmbUntextured,
                        false,
                    );
                    ([grey, grey, grey, 0.15f32], material)
                }
                // NonZeroTwoTSS: rgb 2 * (2 * D * T) * F = T, alpha 4 * (2 * Da * Ta) * Fa = 0.3.
                Sheet::AdditiveTextured | Sheet::ReverseSubtractTextured => {
                    let stored = match kind.0 {
                        Sheet::AdditiveTextured => ADDITIVE_TEXEL,
                        _ => REVERSE_SUBTRACT_TEXEL,
                    };
                    let texel = images.add(Image::new_fill(
                        Extent3d {
                            width: 1,
                            height: 1,
                            depth_or_array_layers: 1,
                        },
                        TextureDimension::D2,
                        &[stored, stored, stored, 255],
                        TextureFormat::Rgba8UnormSrgb,
                        RenderAssetUsages::default(),
                    ));
                    let material = match kind.0 {
                        Sheet::AdditiveTextured => FfxiParticleMaterial::new(
                            D3mBlendMode::Additive,
                            Some(texel),
                            ParticleFog::Off,
                            0.0,
                            false,
                            D3mDrawPath::D3m,
                            false,
                        ),
                        _ => FfxiParticleMaterial::for_def(
                            &ffxi_dat::particle_gen::ParticleGeneratorDef {
                                blend: ffxi_dat::particle_gen::ParticleBlend::Subtract,
                                blend_byte: 0x42,
                                fog_enabled: false,
                                ..Default::default()
                            },
                            Some(texel),
                            0,
                            D3mDrawPath::D3m,
                        ),
                    };
                    ([0.5, 0.5, 0.5, 0.075f32], material)
                }
                Sheet::ReverseSubtractUntextured => {
                    let material = FfxiParticleMaterial::for_def(
                        &ffxi_dat::particle_gen::ParticleGeneratorDef {
                            blend: ffxi_dat::particle_gen::ParticleBlend::Subtract,
                            blend_byte: 0x42,
                            fog_enabled: false,
                            ..Default::default()
                        },
                        None,
                        0,
                        D3mDrawPath::MmbUntextured,
                    );
                    let rgb = f32::from(REVERSE_SUBTRACT_TEXEL) / 255.0;
                    ([rgb, rgb, rgb, 0.15f32], material)
                }
                Sheet::Projected => {
                    let texel = images.add(Image::new_fill(
                        Extent3d {
                            width: 1,
                            height: 1,
                            depth_or_array_layers: 1,
                        },
                        TextureDimension::D2,
                        &[255; 4],
                        TextureFormat::Rgba8UnormSrgb,
                        RenderAssetUsages::default(),
                    ));
                    let material = FfxiParticleMaterial::for_def(
                        &ffxi_dat::particle_gen::ParticleGeneratorDef {
                            blend: ffxi_dat::particle_gen::ParticleBlend::Additive,
                            zone_projected: true,
                            fog_enabled: false,
                            ..Default::default()
                        },
                        Some(texel),
                        0,
                        D3mDrawPath::D3m,
                    );
                    let f = f32::from(PROJECTED_FACTOR) / 255.0;
                    ([f, f, f, PROJECTED_FACTOR_ALPHA], material)
                }
                Sheet::AdditiveUntextured => {
                    let rgb = f32::from(UNTEXTURED_ADDITIVE_RGB) / 255.0;
                    let material = FfxiParticleMaterial::new(
                        D3mBlendMode::Additive,
                        None,
                        ParticleFog::Off,
                        0.0,
                        false,
                        D3mDrawPath::MmbUntextured,
                        false,
                    );
                    ([rgb, rgb, rgb, 0.15f32], material)
                }
            };
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![factor; 4]);
            mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(materials.add(material)),
                Transform::IDENTITY,
                bevy::light::NotShadowCaster,
            ));
            commands.insert_resource(Target(target));
        }

        fn capture(
            mut commands: Commands,
            mut frame: Local<u32>,
            target: Res<Target>,
            captured: Res<Captured>,
            mut exit: MessageWriter<bevy::app::AppExit>,
        ) {
            *frame += 1;
            if *frame == CAPTURE_FRAME {
                let sink = captured.clone();
                commands.spawn(Screenshot::image(target.0.clone())).observe(
                    move |shot: On<ScreenshotCaptured>| {
                        let at = |x, y| {
                            let c = shot.image.get_color_at(x, y).unwrap().to_srgba();
                            [c.red * 255.0, c.green * 255.0, c.blue * 255.0]
                        };
                        *sink.0.lock().unwrap() = Some((at(SIZE / 2, SIZE / 2), at(1, 1)));
                    },
                );
            }
            let done = captured.0.lock().unwrap().is_some();
            if *frame >= EXIT_FRAME || (*frame > CAPTURE_FRAME && done) {
                exit.write(bevy::app::AppExit::Success);
            }
        }

        let captured = Captured::default();
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(bevy::window::WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ))
        .add_plugins(crate::ffxi_particle_material::FfxiParticleMaterialPlugin)
        .insert_resource(captured.clone())
        .insert_resource(Kind(sheet))
        .add_systems(Startup, setup)
        .add_systems(Update, capture);
        if byte_space {
            app.add_plugins(ByteSpaceParticlePlugin);
        }
        app.run();
        let result = captured.0.lock().unwrap().take();
        result.expect("the screenshot was captured")
    }

    fn assert_grey(rgb: [f32; 3], expected: f32, what: &str) {
        for channel in rgb {
            assert!(
                (channel - expected).abs() <= 2.0,
                "{what}: {rgb:?}, expected {expected}"
            );
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_blended_sheet_mixes_stored_bytes_with_the_plugin() {
        let (centre, corner) = capture_sheet(true, Sheet::Blended);
        assert_grey(centre, BYTE_SPACE_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_blended_sheet_mixes_linear_light_without_the_plugin() {
        let (centre, corner) = capture_sheet(false, Sheet::Blended);
        assert_grey(centre, LINEAR_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_textured_additive_sheet_adds_stored_bytes_with_the_plugin() {
        let (centre, corner) = capture_sheet(true, Sheet::AdditiveTextured);
        assert_grey(centre, BYTE_SPACE_ADDITIVE_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_projected_sheet_adds_stored_bytes_with_the_plugin() {
        let (centre, corner) = capture_sheet(true, Sheet::Projected);
        assert_grey(centre, BYTE_SPACE_PROJECTED_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn an_untextured_additive_sheet_adds_stored_bytes_with_the_plugin() {
        let (centre, corner) = capture_sheet(true, Sheet::AdditiveUntextured);
        assert_grey(centre, BYTE_SPACE_UNTEXTURED_ADDITIVE_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_textured_additive_sheet_adds_linear_light_without_the_plugin() {
        let (centre, corner) = capture_sheet(false, Sheet::AdditiveTextured);
        assert_grey(centre, LINEAR_ADDITIVE_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_textured_reverse_subtract_sheet_subtracts_stored_bytes_with_the_plugin() {
        let (centre, corner) = capture_sheet(true, Sheet::ReverseSubtractTextured);
        assert_grey(centre, BYTE_SPACE_REVERSE_SUBTRACT_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn an_untextured_reverse_subtract_sheet_subtracts_stored_bytes_with_the_plugin() {
        let (centre, corner) = capture_sheet(true, Sheet::ReverseSubtractUntextured);
        assert_grey(centre, BYTE_SPACE_REVERSE_SUBTRACT_SHEET, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    // In linear light the sheet removes more than the dark backdrop holds:
    // decode(40/255) - 0.3 * decode(100/255) is below zero, so the blend clamps it to black.
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn a_textured_reverse_subtract_sheet_clamps_at_black_without_the_plugin() {
        let (centre, corner) = capture_sheet(false, Sheet::ReverseSubtractTextured);
        assert_grey(centre, 0.0, "sheet centre");
        assert_grey(corner, f32::from(BACKDROP), "untouched corner");
    }

    #[test]
    fn a_reverse_subtract_pipeline_keeps_its_colour_blend_on_the_scratch() {
        let reverse_subtract = BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::ReverseSubtract,
            },
            alpha: BlendComponent::REPLACE,
        };
        let mut descriptor = hdr_descriptor(Some(reverse_subtract));
        let multiply = single_sample() | MeshPipelineKey::BLEND_MULTIPLY;
        assert!(retarget_to_byte_space(&mut descriptor, multiply));
        let target = descriptor.fragment.as_ref().unwrap().targets[0]
            .as_ref()
            .unwrap();
        let blend = target.blend.unwrap();
        assert_eq!(blend.color, reverse_subtract.color);
        assert_eq!(blend.alpha, COVERAGE_ALPHA);
    }

    fn test_view() -> ExtractedView {
        ExtractedView {
            retained_view_entity: bevy::render::view::RetainedViewEntity::new(
                Entity::PLACEHOLDER.into(),
                None,
                0,
            ),
            clip_from_view: Mat4::IDENTITY,
            world_from_view: GlobalTransform::IDENTITY,
            clip_from_world: None,
            viewport: UVec4::ZERO,
            color_grading: default(),
            invert_culling: false,
            target_format: HDR_FORMAT,
        }
    }
}
