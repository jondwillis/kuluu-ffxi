#![cfg(not(target_arch = "wasm32"))]

use bevy::asset::embedded_asset;
use bevy::ecs::system::lifetimeless::SRes;
use bevy::ecs::system::SystemParamItem;
use bevy::mesh::{Mesh, MeshVertexBufferLayoutRef};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, MeshPipelineKey};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    AsBindGroup, AsBindGroupError, BindGroupBuilder, BindGroupLayout, BindGroupLayoutEntry,
    BindingType, Buffer, BufferBindingType, BufferDescriptor, BufferUsages, DepthBiasState, Face,
    FrontFace, RenderPipelineDescriptor, SamplerBindingType, ShaderStages, ShaderType,
    SpecializedMeshPipelineError, TextureSampleType, TextureViewDimension,
    UnpreparedBindingResource,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::{FallbackImage, GpuImage};
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::shader::ShaderRef;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::skinned_ffxi_material::{write_uniform, FfxiLightingUniform, FfxiMaterialFlags};

static NEXT_ZONE_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

/// `FfxiMaterialFlags::flags.z` as `zone_ffxi.wesl` reads it: whether this mesh takes the
/// camera's `DistanceFog`. Retail gates fog per generator on the CMoElem render-state word
/// (research/XIClient CMoElem.cpp CMoElem::PrepDX, bit 0x2000000 -> `D3DRS_FOGENABLE` false), which
/// the weat/ sky canopies mostly set — and must, since they sit thousands of units past every
/// 0x2F fog distance, where fog would replace their colour outright.
pub const ZONE_FLAG_FOGGED: f32 = 0.0;
pub const ZONE_FLAG_UNFOGGED: f32 = 1.0;

pub fn zone_fog_flag(fog_enabled: bool) -> f32 {
    if fog_enabled {
        ZONE_FLAG_FOGGED
    } else {
        ZONE_FLAG_UNFOGGED
    }
}

#[derive(Resource, Clone, Default)]
pub struct ZoneGlobalLighting(
    pub FfxiLightingUniform,
    pub HashMap<u32, FfxiLightingUniform>,
);

/// Pipeline-key half of the MMB/MZB render-state word (ffxi-dat
/// `MmbRenderState`, decoded from the u16 at subrecord offset 18).
///
/// xim references:
/// - ZoneMeshSection.kt parseMesh — blended zone meshes render at
///   `ZBiasLevel.High` (1), opaque at `Normal` (0).
/// - XIClient ZoneRenderer.cpp ZoneRenderer::RenderChunk2 — blended meshes disable depth write and use
///   the integer `TransparentZBias` layer to pull decals over the base terrain.
/// - Bit `0x2000` CLEAR enables back-face culling.
/// - Front face is `CW` (D3D-era winding), flipped to `CCW` for a placement with
///   `scale.x * scale.z < 0` (docs/zone-render-lod-stage-static-research-20261202.md AC2).
///
/// These flow into `specialize` via `AsBindGroup::Data`, so each distinct
/// combination gets its own specialized render pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct FfxiZoneMaterialKey {
    /// Cull back faces (`Face::Back`). FFXI winding is **clockwise** (D3D
    /// convention, xim GLDrawer.kt drawXim face), not Bevy's CCW default.
    pub back_face_culling: bool,
    /// Mirrored placement (`ffxi_dat::mzb::MmbPlacement::mirrored_winding`). Flips the
    /// effective winding, so `specialize` flips `front_face` back to CCW.
    /// Zone tiles are routinely placed mirrored in alternating checkerboard
    /// patterns, so this must be per-placement, not per-chunk.
    pub mirrored: bool,
    /// Legacy D3D8 integer Z-bias layer; 0 for opaque and 8 for blended terrain.
    pub z_bias_level: u8,
    /// `false` for blended decals (they must not occlude later layers).
    pub depth_write: bool,
    /// Selects the generator (`CMoD3m`) texture-stage chain over the terrain
    /// (`ZoneRenderer`) one. Retail runs the same MMB vertex data through two
    /// different stage setups: zone placements take a single
    /// `MODULATE2X(TEXTURE, CURRENT)` (ZoneRenderer.cpp ZoneRenderer::ApplyDefaultRenderState), while a mesh
    /// hung off a generator takes `MODULATE2X(DIFFUSE, TEXTURE)` and then
    /// `MODULATE2X(CURRENT, TFACTOR)` (CMoD3m.cpp ZeroOneTSS `NonZeroTwoTSS`, reached
    /// for MMB links via CMoD3mElem.cpp CMoD3mElem::OnDraw `DoMMBDraw`) — twice the gain, and
    /// its TFACTOR is this material's `tint`.
    pub generator_stage_chain: bool,
    /// The weather cloud canopies' unlit MMB table, which replaces both chains.
    pub sky_canopy: SkyCanopyChain,
    /// The mesh carries `ZONE_BLEND_DELTA`; `uv_offset.z` scales it onto the position.
    pub vertex_blend: bool,
}

/// Whether a material runs the cloud canopy's stage table, and how it blends.
/// The reference draws `clod` canopies alpha-blended and the `fine` haze sheet
/// additively, per each generator's blend byte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SkyCanopyChain {
    #[default]
    Off,
    Blend,
    Add,
    /// An alpha-blended sky sheet that is not a named canopy, drawn through the
    /// generator stage table instead (Mount Zhayolm's `ring`, `wlt1`, `bkc1`, `bkc2`).
    BlendGenerator,
    /// A named canopy drawn with a reverse subtract.
    Subtract,
    /// A reverse-subtract sheet through the generator stage table, such as `map1` in the
    /// Riverne night sky.
    SubtractGenerator,
}

impl FfxiZoneMaterialKey {
    /// Key for meshes that predate render-state plumbing: no culling, no
    /// bias, normal depth write — exactly the old hardcoded pipeline.
    pub const LEGACY: Self = Self {
        back_face_culling: false,
        mirrored: false,
        z_bias_level: 0,
        depth_write: true,
        generator_stage_chain: false,
        sky_canopy: SkyCanopyChain::Off,
        vertex_blend: false,
    };
}

/// Shader def `specialize` pushes for [`FfxiZoneMaterialKey::generator_stage_chain`];
/// `zone_ffxi.wesl` matches on it.
pub const GENERATOR_STAGE_CHAIN_DEF: &str = "FFXI_GENERATOR_STAGE_CHAIN";
/// Shader defs `specialize` pushes for [`FfxiZoneMaterialKey::sky_canopy`].
pub const SKY_CANOPY_CHAIN_DEF: &str = "FFXI_SKY_CANOPY_CHAIN";
pub const SKY_CANOPY_ADD_DEF: &str = "FFXI_SKY_CANOPY_ADD";
pub const SKY_CANOPY_SUBTRACT_DEF: &str = "FFXI_SKY_CANOPY_SUBTRACT";
pub const SKY_SHEET_GENERATOR_DEF: &str = "FFXI_SKY_SHEET_GENERATOR";
/// Shader def for [`FfxiZoneMaterialKey::vertex_blend`], on both vertex stages.
pub const VERTEX_BLEND_DEF: &str = "FFXI_VERTEX_BLEND";
/// Shader def that compiles the alpha tests out of [`AlphaMode::Opaque`] pipelines. An opaque
/// material must therefore keep `FfxiMaterialFlags::flags.w` at zero.
pub const NO_ALPHA_TEST_DEF: &str = "FFXI_NO_ALPHA_TEST";

/// Whether the mesh key belongs to an [`AlphaMode::Opaque`] material.
fn is_opaque_key(mesh_key: MeshPipelineKey) -> bool {
    mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS) == MeshPipelineKey::BLEND_OPAQUE
        && !mesh_key.contains(MeshPipelineKey::MAY_DISCARD)
}

const WGPU_FORWARD_DECAL_BIAS: i32 = 1;
const WGPU_FORWARD_DECAL_SLOPE_SCALE: f32 = 1.0;

fn d3d8_z_bias(level: u8) -> DepthBiasState {
    DepthBiasState {
        constant: if level == 0 {
            0
        } else {
            WGPU_FORWARD_DECAL_BIAS
        },
        slope_scale: if level == 0 {
            0.0
        } else {
            WGPU_FORWARD_DECAL_SLOPE_SCALE
        },
        clamp: 0.0,
    }
}

pub type ZoneLightBindings = [Option<ffxi_dat::mzb::LightId>; ffxi_dat::mzb::LIGHT_REFERENCE_COUNT];

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ZonePointLighting {
    pub positions: [Vec4; ffxi_dat::mzb::LIGHT_REFERENCE_COUNT],
    pub colors: [Vec4; ffxi_dat::mzb::LIGHT_REFERENCE_COUNT],
    pub attenuation: [Vec4; ffxi_dat::mzb::LIGHT_REFERENCE_COUNT],
}

impl ZonePointLighting {
    fn from_authored(
        lights: &[crate::zone_point_lights::ZonePointLight],
        bindings: &ZoneLightBindings,
    ) -> Self {
        const ACTOR_ONLY_PREFIX: u8 = b'c';
        let selected = bindings
            .iter()
            .flatten()
            .filter(|id| id.to_le_bytes()[0] != ACTOR_ONLY_PREFIX)
            .filter_map(|id| lights.iter().find(|light| light.light_id == *id));
        let (positions, colors, attenuation) =
            crate::zone_point_lights::pack_point_light_arrays(selected);
        Self {
            positions: std::array::from_fn(|i| positions[i]),
            colors: std::array::from_fn(|i| colors[i]),
            attenuation: std::array::from_fn(|i| attenuation[i]),
        }
    }
}

#[derive(Asset, TypePath, Clone, Debug)]
pub struct FfxiZoneMaterial {
    pub area_id: u32,
    pub light_bindings: ZoneLightBindings,
    pub point_lighting: ZonePointLighting,
    pub base_color_texture: Option<Handle<Image>>,
    pub material_flags: FfxiMaterialFlags,

    // research/xim ParticleGeneratorParser.kt sec3Handler ToD color: a per-mesh RGB(setter) +
    // alpha(multiplier) the weat/<type>/ ClockValueUpdaters drive over the Vana day. Folded
    // as a final modulate in the fragment shader. White (1,1,1,1) is the no-op default for
    // every other zone mesh — only the cloud/sun layers (zone_clouds.rs) write a live tint.
    pub tint: Vec4,

    // research/xim ParticleUpdaters.kt TextureCoordinateUpdater: animated UV scroll
    // (xy) that drifts the cloud canopy texture for wind. Zero (the default for every
    // other zone mesh) is a no-op. A sky sheet's `w` scales its view depth for fog.
    pub uv_offset: Vec4,

    pub alpha_mode: AlphaMode,

    /// Overrides where this mesh ranks in the transparent-phase depth sort.
    /// The camera-anchored sky layers take [`crate::skybox::SKY_SORT_DEPTH_CLOUDS`] and its
    /// neighbours, and blended zone tiles take
    /// [`kuluu_render_core::element_sort::ZONE_TILE_SORT_BIAS`].
    pub sort_depth_bias: f32,

    /// Render-state bits that must specialize the pipeline (cull / bias /
    /// depth write). See [`FfxiZoneMaterialKey`].
    pub render_key: FfxiZoneMaterialKey,

    // Keys this material's persistent flags/tint/uv buffers in ZoneMaterialBuffers.
    // Per-frame data flows through those buffers via write_buffer, so mutating
    // tint/uv (with get_mut_untracked) never marks the asset Modified and the bind
    // group is built once instead of recreated on every lighting/animation step.
    pub instance_id: u64,
}

impl FfxiZoneMaterial {
    pub fn new(
        base_color_texture: Option<Handle<Image>>,
        material_flags: FfxiMaterialFlags,
        tint: Vec4,
        uv_offset: Vec4,
        alpha_mode: AlphaMode,
        render_key: FfxiZoneMaterialKey,
    ) -> Self {
        Self {
            area_id: 0,
            light_bindings: Default::default(),
            point_lighting: Default::default(),
            base_color_texture,
            material_flags,
            tint,
            uv_offset,
            alpha_mode,
            sort_depth_bias: 0.0,
            render_key,
            instance_id: NEXT_ZONE_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    pub fn with_area(mut self, area_id: u32) -> Self {
        self.area_id = area_id;
        self
    }

    pub fn with_light_bindings(mut self, bindings: ZoneLightBindings) -> Self {
        self.light_bindings = bindings;
        self
    }

    pub fn with_sort_depth_bias(mut self, bias: f32) -> Self {
        self.sort_depth_bias = bias;
        self
    }

    /// A copy with its own instance buffers, so its tint and flags can
    /// change without changing this material.
    pub fn duplicate(&self) -> Self {
        Self {
            instance_id: NEXT_ZONE_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
            ..self.clone()
        }
    }
}

struct ZoneInstanceBuffers {
    area_id: u32,
    points: Buffer,
    last_points: ZonePointLighting,
    flags: Buffer,
    tint: Buffer,
    uv: Buffer,
    last_flags: Vec4,
    last_tint: Vec4,
    last_uv: Vec4,
}

/// Zone materials whose instance buffers need (re)writing, gathered per frame
/// in the main world: the tracked asset events plus the untracked tint/uv
/// writers (`drive_zone_clouds`) that
/// skip `Assets::get_mut` to keep their bind groups. The extract-side upload
/// visits only these instead of every material in the zone.
#[derive(Resource, Default)]
pub struct ZoneMaterialTouched {
    marks: Vec<AssetId<FfxiZoneMaterial>>,
    pending: Vec<AssetId<FfxiZoneMaterial>>,
    dropped: Vec<u64>,
    instance_of: HashMap<AssetId<FfxiZoneMaterial>, u64>,
}

impl ZoneMaterialTouched {
    pub fn mark(&mut self, id: AssetId<FfxiZoneMaterial>) {
        self.marks.push(id);
    }
}

/// Folds this frame's marks and asset events into the list the next extract
/// uploads; runs after `AssetEventSystems` so a material added this frame has
/// its buffers before its bind group is prepared.
fn collect_zone_material_touched(
    mut events: MessageReader<AssetEvent<FfxiZoneMaterial>>,
    materials: Res<Assets<FfxiZoneMaterial>>,
    mut touched: ResMut<ZoneMaterialTouched>,
) {
    let touched = &mut *touched;
    touched.dropped.clear();
    touched.pending.clear();
    touched.pending.append(&mut touched.marks);
    for ev in events.read() {
        match ev {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                let Some(mat) = materials.get(*id) else {
                    continue;
                };
                if let Some(previous) = touched.instance_of.insert(*id, mat.instance_id) {
                    if previous != mat.instance_id {
                        touched.dropped.push(previous);
                    }
                }
                touched.pending.push(*id);
            }
            AssetEvent::Removed { id } | AssetEvent::Unused { id } => {
                if let Some(instance) = touched.instance_of.remove(id) {
                    touched.dropped.push(instance);
                }
            }
            AssetEvent::LoadedWithDependencies { .. } => {}
        }
    }
}

#[derive(Resource)]
pub struct ZoneMaterialBuffers {
    lighting: Buffer,
    // crate::skybox::SkyBackdrop, shared by every zone material like `lighting`.
    sky: Buffer,
    areas: HashMap<u32, Buffer>,
    instances: HashMap<u64, ZoneInstanceBuffers>,
}

impl FromWorld for ZoneMaterialBuffers {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        Self {
            lighting: device.create_buffer(&BufferDescriptor {
                label: Some("ffxi_zone_lighting"),
                size: FfxiLightingUniform::min_size().get(),
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sky: device.create_buffer(&BufferDescriptor {
                label: Some("ffxi_zone_sky_backdrop"),
                size: crate::skybox::SkyBackdrop::min_size().get(),
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            areas: HashMap::new(),
            instances: HashMap::new(),
        }
    }
}

fn upload_zone_material_buffers(
    lighting: Extract<Res<ZoneGlobalLighting>>,
    sky: Extract<Option<Res<crate::skybox::SkyBackdrop>>>,
    materials: Extract<Res<Assets<FfxiZoneMaterial>>>,
    touched: Extract<Res<ZoneMaterialTouched>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut cache: ResMut<ZoneMaterialBuffers>,
) {
    write_uniform(&queue, &cache.lighting, &lighting.0);
    if let Some(sky) = sky.as_deref() {
        write_uniform(&queue, &cache.sky, sky);
    }
    for instance in &touched.dropped {
        cache.instances.remove(instance);
    }

    let uniform_buffer = |label: &'static str, size: std::num::NonZeroU64| {
        device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: size.get(),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };

    for id in &touched.pending {
        let Some(mat) = materials.get(*id) else {
            continue;
        };
        if mat.area_id != 0 {
            cache.areas.entry(mat.area_id).or_insert_with(|| {
                uniform_buffer("ffxi_area_lighting", FfxiLightingUniform::min_size())
            });
        }
        match cache.instances.entry(mat.instance_id) {
            std::collections::hash_map::Entry::Occupied(mut e) => {
                let inst = e.get_mut();
                if inst.last_points != mat.point_lighting {
                    write_uniform(&queue, &inst.points, &mat.point_lighting);
                    inst.last_points = mat.point_lighting;
                }
                if inst.last_flags != mat.material_flags.flags {
                    write_uniform(&queue, &inst.flags, &mat.material_flags);
                    inst.last_flags = mat.material_flags.flags;
                }
                if inst.last_tint != mat.tint {
                    write_uniform(&queue, &inst.tint, &mat.tint);
                    inst.last_tint = mat.tint;
                }
                if inst.last_uv != mat.uv_offset {
                    write_uniform(&queue, &inst.uv, &mat.uv_offset);
                    inst.last_uv = mat.uv_offset;
                }
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                let points = uniform_buffer("ffxi_zone_points", ZonePointLighting::min_size());
                write_uniform(&queue, &points, &mat.point_lighting);
                let flags = uniform_buffer("ffxi_zone_flags", FfxiMaterialFlags::min_size());
                let tint = uniform_buffer("ffxi_zone_tint", Vec4::min_size());
                let uv = uniform_buffer("ffxi_zone_uv", Vec4::min_size());
                write_uniform(&queue, &flags, &mat.material_flags);
                write_uniform(&queue, &tint, &mat.tint);
                write_uniform(&queue, &uv, &mat.uv_offset);
                e.insert(ZoneInstanceBuffers {
                    area_id: mat.area_id,
                    points,
                    last_points: mat.point_lighting,
                    flags,
                    tint,
                    uv,
                    last_flags: mat.material_flags.flags,
                    last_tint: mat.tint,
                    last_uv: mat.uv_offset,
                });
            }
        }
    }
    if !touched.dropped.is_empty() {
        let live: std::collections::HashSet<_> = cache
            .instances
            .values()
            .map(|instance| instance.area_id)
            .collect();
        cache.areas.retain(|id, _| live.contains(id));
    }
    for (area, buffer) in &cache.areas {
        let mut value = lighting
            .1
            .get(area)
            .cloned()
            .unwrap_or_else(|| lighting.0.clone());
        value.time_params = lighting.0.time_params;
        write_uniform(&queue, buffer, &value);
    }
}

impl AsBindGroup for FfxiZoneMaterial {
    type Data = FfxiZoneMaterialKey;
    type Param = (
        SRes<ZoneMaterialBuffers>,
        SRes<RenderAssets<GpuImage>>,
        SRes<FallbackImage>,
    );

    fn label() -> &'static str {
        "ffxi_zone_material"
    }

    fn bind_group_data(&self) -> Self::Data {
        self.render_key
    }

    fn build_bind_group(
        &self,
        _layout: &BindGroupLayout,
        _render_device: &RenderDevice,
        param: &mut SystemParamItem<'_, '_, Self::Param>,
        _force_no_bindless: bool,
        output: &mut BindGroupBuilder,
    ) -> Result<(), AsBindGroupError> {
        let (buffers, images, fallback) = param;
        let inst = buffers
            .instances
            .get(&self.instance_id)
            .ok_or(AsBindGroupError::RetryNextUpdate)?;
        let image = match &self.base_color_texture {
            Some(handle) => images
                .get(handle)
                .ok_or(AsBindGroupError::RetryNextUpdate)?,
            None => &fallback.d2,
        };
        output.extend([
            (
                0,
                UnpreparedBindingResource::Buffer(if self.area_id == 0 {
                    buffers.lighting.clone()
                } else {
                    buffers
                        .areas
                        .get(&self.area_id)
                        .ok_or(AsBindGroupError::RetryNextUpdate)?
                        .clone()
                }),
            ),
            (
                1,
                UnpreparedBindingResource::TextureView(
                    TextureViewDimension::D2,
                    image.texture_view.clone(),
                ),
            ),
            (
                2,
                UnpreparedBindingResource::Sampler(
                    SamplerBindingType::Filtering,
                    image.sampler.clone(),
                ),
            ),
            (3, UnpreparedBindingResource::Buffer(inst.flags.clone())),
            (4, UnpreparedBindingResource::Buffer(inst.tint.clone())),
            (5, UnpreparedBindingResource::Buffer(inst.uv.clone())),
            (6, UnpreparedBindingResource::Buffer(inst.points.clone())),
            (7, UnpreparedBindingResource::Buffer(buffers.sky.clone())),
        ]);
        Ok(())
    }

    fn bind_group_layout_entries(
        _render_device: &RenderDevice,
        _force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let uniform = |binding: u32, min: std::num::NonZeroU64| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: Some(min),
            },
            count: None,
        };
        vec![
            uniform(0, FfxiLightingUniform::min_size()),
            BindGroupLayoutEntry {
                binding: 1,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            BindGroupLayoutEntry {
                binding: 2,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Sampler(SamplerBindingType::Filtering),
                count: None,
            },
            uniform(3, FfxiMaterialFlags::min_size()),
            uniform(4, Vec4::min_size()),
            uniform(5, Vec4::min_size()),
            uniform(6, ZonePointLighting::min_size()),
            uniform(7, crate::skybox::SkyBackdrop::min_size()),
        ]
    }
}

impl Material for FfxiZoneMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/zone_ffxi.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/zone_ffxi.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    fn depth_bias(&self) -> f32 {
        self.sort_depth_bias
    }

    fn enable_prepass() -> bool {
        true
    }

    fn enable_shadows() -> bool {
        true
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/zone_ffxi_prepass.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/zone_ffxi_prepass.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let rk = key.bind_group_data;
        let mut attributes = vec![
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(3),
        ];
        if rk.vertex_blend {
            attributes.push(crate::zone_vegetation_sway::ZONE_BLEND_DELTA.at_shader_location(4));
            descriptor.vertex.shader_defs.push(VERTEX_BLEND_DEF.into());
        }
        let vertex_layout = layout.0.get_layout(&attributes)?;
        descriptor.vertex.buffers = vec![vertex_layout];

        if is_opaque_key(key.mesh_key) {
            if let Ok(fragment) = descriptor.fragment_mut() {
                fragment.shader_defs.push(NO_ALPHA_TEST_DEF.into());
            }
        }
        if rk.generator_stage_chain {
            if let Ok(fragment) = descriptor.fragment_mut() {
                fragment.shader_defs.push(GENERATOR_STAGE_CHAIN_DEF.into());
            }
        }
        if rk.sky_canopy != SkyCanopyChain::Off {
            if let Ok(fragment) = descriptor.fragment_mut() {
                fragment.shader_defs.push(SKY_CANOPY_CHAIN_DEF.into());
                match rk.sky_canopy {
                    SkyCanopyChain::Add => fragment.shader_defs.push(SKY_CANOPY_ADD_DEF.into()),
                    SkyCanopyChain::BlendGenerator => {
                        fragment.shader_defs.push(SKY_SHEET_GENERATOR_DEF.into())
                    }
                    SkyCanopyChain::Subtract => {
                        fragment.shader_defs.push(SKY_CANOPY_SUBTRACT_DEF.into())
                    }
                    SkyCanopyChain::SubtractGenerator => {
                        fragment.shader_defs.push(SKY_CANOPY_SUBTRACT_DEF.into());
                        fragment.shader_defs.push(SKY_SHEET_GENERATOR_DEF.into());
                    }
                    SkyCanopyChain::Off | SkyCanopyChain::Blend => {}
                }
            }
        }

        // xim renders FFXI zone geometry with back-face culling unless the
        // render-state word sets bit 0x2000 (two-sided decals, fences, foliage
        // cards). FFXI winding is CLOCKWISE (D3D convention) — GLDrawer.kt drawXim face
        // sets frontFace(CW), flipping to CCW for mirrored instances
        // (scale.x * scale.y * scale.z < 0). Using Bevy's CCW default here
        // culled every non-mirrored tile: inverted-checkerboard zone geometry.
        // Directional shadow views (UNCLIPPED_DEPTH_ORTHO is set only there —
        // bevy_pbr::render::light::check_views_lights_need_specialization) render single-sided walls
        // unculled: from the sun's viewpoint a wall's one sheet of triangles is
        // back-facing, so Face::Back culling writes no shadow-map depth — walls
        // cast nothing and sunlight leaks indoors (kuluu-lchx).
        let shadow_view = key
            .mesh_key
            .contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO);
        descriptor.primitive.cull_mode = if rk.back_face_culling && !shadow_view {
            Some(Face::Back)
        } else {
            None
        };
        descriptor.primitive.front_face = if rk.mirrored {
            FrontFace::Ccw
        } else {
            FrontFace::Cw
        };

        if let Some(ds) = descriptor.depth_stencil.as_mut() {
            // GLDrawer.kt drawXim — blended decals never write depth. Bevy's
            // transparent pass already disables depth write, but the prepass
            // (enable_prepass = true) would otherwise still write it; AND the
            // flag in rather than overwrite whatever the pass chose.
            ds.depth_write_enabled =
                Some(ds.depth_write_enabled.unwrap_or(false) && rk.depth_write);

            // D3D8 ZBIAS is a driver-defined ordering level, not a portable WGPU
            // depth-unit magnitude. Preserve its forward ordering with the minimum
            // reversed-Z constant and slope terms; applying the raw level pulls
            // decals through neighboring terrain.
            if rk.z_bias_level > 0 {
                ds.bias = d3d8_z_bias(rk.z_bias_level);
            }
        }

        Ok(())
    }
}

fn update_zone_material_lighting(
    ambient: Res<GlobalAmbientLight>,
    // Optional: minimal apps (e.g. the zone-render-headless example) use
    // FfxiZoneMaterialPlugin without the weather plugin, so the resource may
    // not exist. Absent == not valid -> take the GlobalAmbientLight fallback.
    zone_lighting: Option<Res<crate::weather::ZoneDirectionalLighting>>,
    q_sun: Query<
        (&DirectionalLight, &GlobalTransform),
        (
            With<crate::sun_moon::IsSun>,
            Without<crate::sun_moon::IsMoon>,
        ),
    >,
    q_moon: Query<
        (&DirectionalLight, &GlobalTransform),
        (
            With<crate::sun_moon::IsMoon>,
            Without<crate::sun_moon::IsSun>,
        ),
    >,
    mut global: ResMut<ZoneGlobalLighting>,
    weather: Option<Res<crate::weather::ZoneWeather>>,
    clock: Option<Res<kuluu_render_core::vana_time::VanaClock>>,
    settings: Option<Res<kuluu_render_core::graphics_settings::GraphicsSettings>>,
    clipping: Option<Res<crate::dat_mzb::ClippingPlane>>,
) {
    const AMBIENT_REF_LUX: f32 = 1000.0;
    const DIR_REF_LUX: f32 = 12000.0;
    const COLOR_BIAS: Vec3 = Vec3::new(1.4, 1.36, 1.45);
    const AMBIENT_BIAS_BELOW: f32 = 0.5;

    // Terrain ambient floor, matched to the actor path so ground and models darken
    // together at night. Both now run the same stage chain — a neutral vertex times
    // this floor, through one MODULATE2X — so the two land on the same value without
    // a per-path correction.
    const AMBIENT_FLOOR: f32 = 0.12;

    // research/xim EnvironmentSection.kt getTerrainLightingParams,168: the 0x2F landscape ambient is
    // the authoritative per-hour base (dark at night). Use it directly when the
    // zone ships records; the GlobalAmbientLight amb_k/COLOR_BIAS path is the
    // no-DAT fallback (it re-derives from the atmosphere seed and inflates).
    let zone_lighting = zone_lighting.filter(|z| z.valid);
    let mut amb_rgb = if let Some(zl) = zone_lighting.as_deref() {
        zl.ambient_landscape
    } else {
        let amb = ambient.color.to_linear();
        let amb_k = (ambient.brightness / AMBIENT_REF_LUX).clamp(0.0, 1.5);
        let mut a = Vec3::new(amb.red, amb.green, amb.blue) * amb_k;
        if a.max_element() < AMBIENT_BIAS_BELOW {
            a *= COLOR_BIAS;
        }
        a
    };
    amb_rgb = amb_rgb.max(Vec3::splat(AMBIENT_FLOOR));
    let ambient_v = amb_rgb.extend(1.0);

    let extract = |opt: Option<(&DirectionalLight, &GlobalTransform)>| -> (Vec4, Vec4) {
        match opt {
            Some((dl, gt)) if dl.illuminance > 0.0 => {
                let f = gt.forward();
                let c = dl.color.to_linear();
                let k = (dl.illuminance / DIR_REF_LUX).clamp(0.0, 1.0);
                (
                    Vec4::new(f.x, f.y, f.z, 0.0),
                    Vec4::new(c.red, c.green, c.blue, k),
                )
            }
            _ => (Vec4::ZERO, Vec4::ZERO),
        }
    };
    // research/xim EnvironmentSection.kt getLightingParams: zone geometry takes both terrain
    // sun(dir0)+moon(dir1) diffuse lights. The DirectionalLight's `forward` is the
    // -to-celestial direction, so negate the stored to-sun/to-moon vectors to match.
    let (dir0_dir, dir0_color, dir1_dir, dir1_color) =
        if let Some(zone_lighting) = zone_lighting.as_deref() {
            let pack = |to_dir: Vec3, color: Vec3, k: f32| -> (Vec4, Vec4) {
                if k <= 0.0 || to_dir == Vec3::ZERO {
                    return (Vec4::ZERO, Vec4::ZERO);
                }
                let f = (-to_dir).normalize_or_zero();
                (
                    Vec4::new(f.x, f.y, f.z, 0.0),
                    Vec4::new(color.x, color.y, color.z, k),
                )
            };
            let (d0d, d0c) = pack(
                zone_lighting.sun_dir,
                zone_lighting.sun_color,
                zone_lighting.sun_k,
            );
            let (d1d, d1c) = pack(
                zone_lighting.moon_dir,
                zone_lighting.moon_color,
                zone_lighting.moon_k,
            );
            (d0d, d0c, d1d, d1c)
        } else {
            let (d0d, d0c) = extract(q_sun.single().ok());
            let (d1d, d1c) = extract(q_moon.single().ok());
            (d0d, d0c, d1d, d1c)
        };

    global.0.ambient = ambient_v;
    global.0.dir0_dir = dir0_dir;
    global.0.dir0_color = dir0_color;
    global.0.dir1_dir = dir1_dir;
    global.0.dir1_color = dir1_color;
    global.1.clear();
    // Each terrain block fogs through its own area's landscape range and colour, and a block
    // without an area through the zone's (docs/charts/world-render-area-fog-colour.md).
    let settings_scale = settings.map_or(1.0, |s| s.draw_distance_scale);
    let clipping = clipping.as_deref().copied().unwrap_or_default();
    let landscape_fog = |record: &ffxi_dat::weather::WeatherRecord| {
        let fog_scale = settings_scale * clipping.in_zone(Some(record)).world;
        crate::weather::fog_range(record, crate::weather::FogClass::Landscape, fog_scale).uniform()
    };
    let zone_record = weather.as_deref().and_then(|w| w.current);
    global.0.fog_range = zone_record.map_or(Vec4::ZERO, |rec| landscape_fog(&rec));
    global.0.fog_color =
        zone_record.map_or(Vec4::ZERO, |rec| crate::weather::landscape_fog_color(&rec));
    if let (Some(weather), Some(clock), Some(zone)) = (weather, clock, zone_lighting) {
        let sky = crate::sun_moon::vana_sky_from_clock(&clock);
        const MINUTES_PER_HOUR: f32 = 60.0;
        let minutes = (sky.hour * MINUTES_PER_HOUR) as u32;
        for &area in weather.sets.by_area.keys() {
            let Some(record) = weather.sample_for_area(area, minutes) else {
                continue;
            };
            let land =
                crate::sun_moon::landscape_lighting(&record, zone.sky_sun_dir, zone.sky_moon_dir);
            let mut uniform = global.0.clone();
            uniform.ambient = land.ambient.extend(1.0);
            uniform.dir0_dir = (-land.sun_dir).normalize_or_zero().extend(0.0);
            uniform.dir0_color = land.sun_color.extend(land.sun_k);
            uniform.dir1_dir = (-land.moon_dir).normalize_or_zero().extend(0.0);
            uniform.dir1_color = land.moon_color.extend(land.moon_k);
            uniform.fog_range = landscape_fog(&record);
            uniform.fog_color = crate::weather::landscape_fog_color(&record);
            global.1.insert(area, uniform);
        }
    }
}

/// The sorted ids whose light came, went or changed since `last`, which then takes the new
/// lights. A pulsing light thus costs only the materials that bind it.
fn changed_light_ids(
    lights: &[crate::zone_point_lights::ZonePointLight],
    last: &mut HashMap<ffxi_dat::mzb::LightId, ZonePointLighting>,
) -> Vec<ffxi_dat::mzb::LightId> {
    let mut now = HashMap::with_capacity(lights.len());
    for light in lights {
        now.entry(light.light_id).or_insert_with(|| {
            let (positions, colors, attenuation) =
                crate::zone_point_lights::pack_point_light_arrays(std::iter::once(light));
            ZonePointLighting {
                positions: std::array::from_fn(|i| positions[i]),
                colors: std::array::from_fn(|i| colors[i]),
                attenuation: std::array::from_fn(|i| attenuation[i]),
            }
        });
    }
    let mut changed: Vec<_> = now
        .iter()
        .filter(|(id, light)| last.get(*id) != Some(*light))
        .map(|(id, _)| *id)
        .chain(last.keys().filter(|id| !now.contains_key(*id)).copied())
        .collect();
    changed.sort_unstable();
    *last = now;
    changed
}

fn update_zone_point_lighting(
    active: Option<Res<crate::zone_point_lights::ActiveSceneLights>>,
    mut materials: ResMut<Assets<FfxiZoneMaterial>>,
    mut touched: ResMut<ZoneMaterialTouched>,
    mut events: MessageReader<AssetEvent<FfxiZoneMaterial>>,
    mut last: Local<HashMap<ffxi_dat::mzb::LightId, ZonePointLighting>>,
) {
    let mut added = false;
    for event in events.read() {
        added |= matches!(event, AssetEvent::Added { .. });
    }
    if !added && !active.as_ref().is_some_and(|active| active.is_changed()) {
        return;
    }
    let lights = active
        .as_deref()
        .map(|a| a.lights.as_slice())
        .unwrap_or_default();
    let changed = changed_light_ids(lights, &mut last);
    let changes: Vec<_> = materials
        .iter()
        .filter(|(_, mat)| {
            added
                || mat
                    .light_bindings
                    .iter()
                    .flatten()
                    .any(|id| changed.binary_search(id).is_ok())
        })
        .filter_map(|(id, mat)| {
            let points = ZonePointLighting::from_authored(lights, &mat.light_bindings);
            (points != mat.point_lighting).then_some((id, points))
        })
        .collect();
    for (id, points) in changes {
        if let Some(mat) = materials.get_mut_untracked(id) {
            mat.point_lighting = points;
            touched.mark(id);
        }
    }
}

/// Writes the shared per-frame animation params (`FfxiLightingUniform::
/// time_params`) into the single persistent lighting buffer: `x` = elapsed
/// seconds (uv scroll / wind phase), `y` = global wind strength. Consumers:
/// scrolling water (Phase A), foliage vertex blend (Phase C).
fn update_zone_material_time(
    time: Res<bevy::time::Time>,
    settings: Option<Res<kuluu_render_core::graphics_settings::GraphicsSettings>>,
    owners: Option<Res<crate::graphics::enhanced::EnhancedGraphicsOwners>>,
    mut global: ResMut<ZoneGlobalLighting>,
) {
    let owners = crate::graphics::enhanced::EnhancedGraphicsOwners::of(owners.as_deref());
    global.0.time_params.x = time.elapsed_secs_wrapped();
    global.0.time_params.z = if settings.is_some_and(|s| owners.point_shadows(&s)) {
        1.0
    } else {
        0.0
    };
}

/// Registers the sky backdrop and stored fog shader libraries that zone and
/// particle shaders import. Each library is embedded from this module, so its
/// import path names the crate that owns this file.
pub fn load_sky_and_fog_libraries(app: &mut App) {
    bevy::shader::load_shader_library!(app, "sky_backdrop.wesl");
    bevy::shader::load_shader_library!(app, "stored_fog.wesl");
}

pub struct FfxiZoneMaterialPlugin;

impl Plugin for FfxiZoneMaterialPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "directional_shadow.wesl");
        bevy::shader::load_shader_library!(app, "point_shadow.wesl");
        load_sky_and_fog_libraries(app);
        embedded_asset!(app, "zone_ffxi.wesl");
        embedded_asset!(app, "zone_ffxi_prepass.wesl");
        app.add_plugins(MaterialPlugin::<FfxiZoneMaterial>::default())
            .init_resource::<ZoneGlobalLighting>()
            // Idempotent: the full viewer also inits this (lib.rs). Minimal apps
            // (zone-render-headless) add only this plugin, and
            // update_zone_material_lighting reads the resource unconditionally.
            .init_resource::<crate::weather::ZoneDirectionalLighting>()
            .init_resource::<ZoneMaterialTouched>()
            .add_systems(
                Update,
                update_zone_material_lighting.after(crate::sun_moon::sun_moon_system),
            )
            .add_systems(
                Update,
                update_zone_point_lighting
                    .after(crate::zone_point_lights::build_active_scene_lights)
                    .after(crate::zone_point_lights::LampModulation),
            )
            .add_systems(Update, update_zone_material_time)
            .add_systems(
                PostUpdate,
                collect_zone_material_touched.after(bevy::asset::AssetEventSystems),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(ExtractSchedule, upload_zone_material_buffers);
        }
    }

    fn finish(&self, app: &mut App) {
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.init_resource::<ZoneMaterialBuffers>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_uniform_contains_only_its_authored_terrain_lights() {
        use crate::zone_point_lights::ZonePointLight;
        let light = ZonePointLight {
            light_id: u32::from_le_bytes(*b"pl00"),
            world_pos: Vec3::ONE,
            color: Vec3::ONE,
            range: 6.0,
            attenuation: 0.125,
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            fade: Default::default(),
            life: None,
            weather: None,
            element: Default::default(),
        };
        let ids = [Some(light.light_id), None, None, None];
        let packed = ZonePointLighting::from_authored(std::slice::from_ref(&light), &ids);
        assert_eq!(packed.positions[0], Vec3::ONE.extend(0.0));
        assert_eq!(packed.colors[0], Vec3::ONE.extend(6.0));
        assert_eq!(packed.attenuation[0], Vec4::new(0.0, 0.0, 0.125, 0.0));
        assert_eq!(packed.colors[1], Vec4::ZERO);
        assert_eq!(
            ZonePointLighting::from_authored(&[light], &[None; 4]),
            ZonePointLighting::default()
        );
    }

    #[test]
    fn only_a_light_that_came_went_or_changed_is_reported() {
        use crate::zone_point_lights::ZonePointLight;
        let lamp = |id: &[u8; 4], attenuation| ZonePointLight {
            light_id: u32::from_le_bytes(*id),
            world_pos: Vec3::ONE,
            color: Vec3::ONE,
            range: 6.0,
            attenuation,
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            fade: Default::default(),
            life: None,
            weather: None,
            element: Default::default(),
        };
        let ids = |names: &[&[u8; 4]]| {
            let mut ids: Vec<_> = names.iter().map(|n| u32::from_le_bytes(**n)).collect();
            ids.sort_unstable();
            ids
        };
        let mut last = HashMap::new();
        let (still, pulse) = (lamp(b"pl00", 0.1), lamp(b"pl01", 0.1));
        let start = changed_light_ids(&[still.clone(), pulse.clone()], &mut last);
        assert_eq!(start, ids(&[b"pl00", b"pl01"]));
        assert!(changed_light_ids(&[still.clone(), pulse], &mut last).is_empty());
        let brighter = lamp(b"pl01", 0.05);
        let changed = changed_light_ids(&[still.clone(), brighter], &mut last);
        assert_eq!(changed, ids(&[b"pl01"]));
        assert_eq!(changed_light_ids(&[still], &mut last), ids(&[b"pl01"]));
    }

    #[test]
    fn area_buffers_keep_distinct_lighting_when_the_player_crosses() {
        use crate::weather::{sample_zone_weather, ZoneDirectionalLighting, ZoneWeather};
        use ffxi_dat::weather::{WeatherRecord, WeatherSet};
        const AREA: u32 = u32::from_le_bytes(*b"ev01");
        const NOON: f32 = 12.0;
        const ZONE_AMBIENT: Vec3 = Vec3::splat(0.7);
        const AREA_AMBIENT: [f32; 4] = [0.1, 0.2, 0.3, 1.0];
        let mut weather = ZoneWeather::default();
        weather.sets.by_type.insert(
            *b"suny",
            WeatherSet {
                outdoor: vec![WeatherRecord::default()],
                ..default()
            },
        );
        weather.sets.by_area.insert(
            AREA,
            [(
                *b"suny",
                WeatherSet {
                    outdoor: vec![WeatherRecord {
                        ambient_landscape: AREA_AMBIENT,
                        ..default()
                    }],
                    ..default()
                },
            )]
            .into_iter()
            .collect(),
        );
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(weather)
            .init_resource::<crate::weather_fx::CurrentWeather>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                NOON,
            ))
            .init_resource::<GlobalAmbientLight>()
            .insert_resource(ZoneDirectionalLighting {
                valid: true,
                ambient_landscape: ZONE_AMBIENT,
                ..default()
            })
            .init_resource::<ZoneGlobalLighting>()
            .add_systems(
                Update,
                (sample_zone_weather, update_zone_material_lighting).chain(),
            );
        app.update();
        let before = app.world().resource::<ZoneGlobalLighting>().clone();
        assert_eq!(before.0.ambient, ZONE_AMBIENT.extend(1.0));
        assert_eq!(before.1[&AREA].ambient, Vec4::from_array(AREA_AMBIENT));
        app.world_mut().resource_mut::<ZoneWeather>().area = AREA;
        app.update();
        let after = app.world().resource::<ZoneGlobalLighting>();
        assert_eq!(after.0.ambient, before.0.ambient);
        assert_eq!(after.1[&AREA].ambient, before.1[&AREA].ambient);
        *app.world_mut().resource_mut::<ZoneWeather>() = ZoneWeather::default();
        app.update();
        assert!(app.world().resource::<ZoneGlobalLighting>().1.is_empty());
    }

    /// The inside of the Southern San d'Oria gate arch is area `ev01`, and the wall around it
    /// has no area. So the two fog towards different colours
    /// (docs/charts/world-render-area-fog-colour.md).
    #[test]
    fn the_gate_arch_fogs_to_its_area_colour_and_the_wall_to_the_zone_colour() {
        use crate::weather::{sample_zone_weather, ZoneDirectionalLighting, ZoneWeather};
        const SOUTHERN_SAN_DORIA: u16 = 230;
        const AREA: u32 = u32::from_le_bytes(*b"ev01");
        const NOON: f32 = 12.0;
        // View depth of the tunnel surfaces in the measured box, and the levels Kuluu showed
        // above the reference there while it fogged them to the zone colour.
        const ARCH_DEPTH: f32 = 57.9;
        const MEASURED_EXCESS: Vec3 = Vec3::new(15.8, 17.5, 19.0);
        // The measured frames are at Vana 12:44, so the noon records differ by a few levels.
        const EXCESS_TOLERANCE: f32 = 2.5;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file =
            ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(SOUTHERN_SAN_DORIA), None).unwrap();
        let bytes = std::fs::read(root.resolve(file).unwrap().path_under(&root)).unwrap();

        let chunk = ffxi_dat::vehicle::collision_mzb_index(&bytes)
            .and_then(|i| ffxi_dat::walk(&bytes).filter_map(Result::ok).nth(i))
            .unwrap();
        let plain = ffxi_dat::mzb::decrypt(chunk.data).unwrap();
        let header = ffxi_dat::mzb::MzbHeader::parse(&plain).unwrap();
        let placements = ffxi_dat::mzb::parse_mmb_placements(&plain, &header).unwrap();
        for (name, area) in [("mid_03", AREA), ("mid_03s", 0), ("mid_04", 0)] {
            let areas: Vec<u32> = placements
                .iter()
                .filter(|p| p.id_str().trim_end() == name)
                .map(|p| p.effective_area_resource_id())
                .collect();
            assert!(!areas.is_empty(), "{name}");
            assert!(areas.iter().all(|&a| a == area), "{name}: {areas:?}");
        }

        let mut weather = ZoneWeather::default();
        let sets = ffxi_dat::weather::collect_zone_weather_sets(&bytes);
        weather.sets.by_type = sets.by_type;
        weather.sets.by_area = sets.by_area;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(weather)
            .insert_resource(crate::weather_fx::CurrentWeather(Some(
                kuluu_snapshot::Weather::None,
            )))
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                NOON,
            ))
            .init_resource::<GlobalAmbientLight>()
            .insert_resource(ZoneDirectionalLighting {
                valid: true,
                ..default()
            })
            .init_resource::<ZoneGlobalLighting>()
            .add_systems(
                Update,
                (sample_zone_weather, update_zone_material_lighting).chain(),
            );
        app.update();

        let lighting = app.world().resource::<ZoneGlobalLighting>();
        let (wall, arch) = (&lighting.0, &lighting.1[&AREA]);
        let levels = |colour: Vec4| (colour.truncate() * 255.0).round();
        assert_eq!(levels(wall.fog_color), Vec3::new(111.0, 126.0, 145.0));
        assert_eq!(levels(arch.fog_color), Vec3::new(28.0, 29.0, 36.0));

        let fog = (ARCH_DEPTH - arch.fog_range.x) / (arch.fog_range.y - arch.fog_range.x);
        let excess = (levels(wall.fog_color) - levels(arch.fog_color)) * fog;
        assert!(
            excess.abs_diff_eq(MEASURED_EXCESS, EXCESS_TOLERANCE),
            "{excess}"
        );
    }

    fn bare_material() -> FfxiZoneMaterial {
        FfxiZoneMaterial::new(
            None,
            FfxiMaterialFlags { flags: Vec4::ZERO },
            Vec4::ONE,
            Vec4::ZERO,
            AlphaMode::Opaque,
            FfxiZoneMaterialKey::default(),
        )
    }

    fn touched_app() -> App {
        bevy::tasks::IoTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<FfxiZoneMaterial>()
            .init_resource::<ZoneMaterialTouched>()
            .add_systems(
                PostUpdate,
                collect_zone_material_touched.after(bevy::asset::AssetEventSystems),
            );
        app
    }

    #[test]
    fn touched_list_carries_asset_events_and_untracked_marks_for_one_frame() {
        let mut app = touched_app();
        let handle = app
            .world_mut()
            .resource_mut::<Assets<FfxiZoneMaterial>>()
            .add(bare_material());
        let instance = app
            .world()
            .resource::<Assets<FfxiZoneMaterial>>()
            .get(&handle)
            .unwrap()
            .instance_id;

        app.update();
        let touched = app.world().resource::<ZoneMaterialTouched>();
        assert_eq!(
            touched.pending,
            vec![handle.id()],
            "Added lands on the list"
        );
        assert!(touched.dropped.is_empty());

        app.update();
        assert!(
            app.world()
                .resource::<ZoneMaterialTouched>()
                .pending
                .is_empty(),
            "a quiet frame uploads nothing"
        );

        app.world_mut()
            .resource_mut::<ZoneMaterialTouched>()
            .mark(handle.id());
        app.update();
        assert_eq!(
            app.world().resource::<ZoneMaterialTouched>().pending,
            vec![handle.id()],
            "an untracked writer's mark lands on the list"
        );

        drop(handle);
        let mut dropped_seen = false;
        for _ in 0..3 {
            app.update();
            dropped_seen |= app
                .world()
                .resource::<ZoneMaterialTouched>()
                .dropped
                .contains(&instance);
        }
        assert!(dropped_seen, "the last handle drop retires the instance");
    }

    #[test]
    fn fog_flag_maps_the_generator_bit() {
        assert_eq!(zone_fog_flag(true), ZONE_FLAG_FOGGED);
        assert_eq!(zone_fog_flag(false), ZONE_FLAG_UNFOGGED);
    }

    #[test]
    fn d3d8_transparent_bias_moves_forward_by_one_portable_step() {
        let bias = d3d8_z_bias(ffxi_dat::mmb::TRANSPARENT_Z_BIAS_LEVEL);
        assert_eq!(bias.constant, WGPU_FORWARD_DECAL_BIAS);
        assert_eq!(bias.slope_scale, WGPU_FORWARD_DECAL_SLOPE_SCALE);
        assert_eq!(bias.clamp, 0.0);
    }

    // The reference logs tss1 alpha MODULATE4X on Mount Zhayolm's ring, wlt1 and bkc1.
    // With MODULATE2X there, bkc1 darkened the 04:59 top band by 5.7 levels against the
    // reference's 11.7.
    #[test]
    fn sky_sheet_generator_alpha_takes_stage_one_modulate_4x() {
        let src = include_str!("zone_ffxi.wesl");
        let start = src
            .find("@if(FFXI_SKY_SHEET_GENERATOR)\nfn sky_canopy_stages")
            .expect("zone_ffxi.wesl no longer has the sky sheet generator stages");
        let end = start + src[start..].find("\n}").expect("unterminated function");
        let body = &src[start..end];
        assert!(body.contains("D3D_MODULATE_2X * stage1.rgb"), "{body}");
        assert!(body.contains("D3D_MODULATE_4X * stage1.a"), "{body}");
    }

    // The reference draws the untextured star mesh with one stage. Through the textured
    // canopy's two stages its points came out up to four times too bright.
    #[test]
    fn an_untextured_canopy_mesh_takes_one_stage() {
        let src = include_str!("zone_ffxi.wesl");
        let start = src
            .find("@if(!FFXI_SKY_SHEET_GENERATOR)\nfn sky_canopy_stages")
            .expect("zone_ffxi.wesl no longer has the canopy stages");
        let end = start + src[start..].find("\n}").expect("unterminated function");
        let body = &src[start..end];
        let plain = body
            .find("if (material_flags.flags.x < 0.5) {")
            .expect("no untextured branch");
        assert!(plain < body.find("let stage0").expect("no first stage"));
        assert!(body.contains("D3D_MODULATE_2X * plain.rgb"), "{body}");
        assert!(body.contains("D3D_MODULATE_4X * plain.a"), "{body}");
    }

    // The lane crosses into WGSL, where no type holds the two sides together: if the
    // shader stops testing flags.z the emitters keep setting a flag nothing reads and
    // every sky layer silently goes back to being fogged flat.
    #[test]
    fn shader_gates_distance_fog_on_the_lane() {
        let lines: Vec<&str> = include_str!("zone_ffxi.wesl")
            .lines()
            .map(str::trim)
            .collect();
        let call = lines
            .iter()
            .position(|l| l.starts_with("out_color = apply_distance_fog("))
            .expect("zone_ffxi.wesl no longer applies distance fog");
        let guard = lines[..call]
            .iter()
            .rev()
            .find(|l| !l.is_empty() && !l.starts_with("//"))
            .copied()
            .unwrap_or_default();
        assert!(
            guard.contains("material_flags.flags.z"),
            "distance fog is not gated on the fog lane; the statement before it is `{guard}`"
        );
    }

    // Only a sky sheet writes `uv_offset.w`; terrain leaves it at zero, so a scale that
    // reached the terrain build would remove its fog.
    #[test]
    fn only_a_sky_sheet_scales_its_fog_distance() {
        let lines: Vec<&str> = include_str!("zone_ffxi.wesl")
            .lines()
            .map(str::trim)
            .collect();
        let scaled: Vec<usize> = (1..lines.len())
            .filter(|&i| !lines[i].starts_with("//") && lines[i].contains("uv_offset.w"))
            .collect();
        assert_eq!(scaled.len(), 1);
        assert_eq!(
            lines[scaled[0] - 1],
            "@if(DISTANCE_FOG && FFXI_SKY_CANOPY_CHAIN)"
        );
    }

    // Reisenjima's additive haze sheet lies past the fog end, so the zone fog colour there
    // replaced its own colour and brightened the sky behind it.
    #[test]
    fn an_additive_sky_sheet_fogs_to_black() {
        let src = include_str!("zone_ffxi.wesl");
        let body = |gate: String| {
            let start = src
                .find(&format!("{gate}\nfn blend_fog"))
                .unwrap_or_else(|| panic!("no blend_fog under {gate}"));
            let len = src[start..].find("\n}").expect("unterminated function");
            &src[start..start + len]
        };
        let additive = body(format!("@if(DISTANCE_FOG && {SKY_CANOPY_ADD_DEF})"));
        assert!(
            additive.contains("fog.base_color = vec4<f32>(0.0, 0.0, 0.0, zone.base_color.a);"),
            "{additive}"
        );
        let other = body(format!("@if(DISTANCE_FOG && !{SKY_CANOPY_ADD_DEF})"));
        assert!(other.contains("return zone;"), "{other}");
        assert!(src.contains("let fog_params = blend_fog("));
    }

    // The reference's table fog mixes stored bytes. Bevy's fog functions mix whatever
    // they are given, so each shader that fogs must hand them encoded colours and decode
    // the result; one raw call puts that material back on a linear mix, which lifts dark
    // surfaces under a bright fog (Port San d'Oria water) by tens of levels.
    #[test]
    fn every_distance_fog_call_mixes_stored_bytes() {
        let module = include_str!("stored_fog.wesl");
        assert!(module.contains("fn stored_fog_params(fog: Fog) -> Fog"));
        assert!(
            module.contains("stored.base_color = vec4<f32>(linear_to_stored(fog.base_color.rgb)")
        );
        for (name, src) in [
            ("zone_ffxi.wesl", include_str!("zone_ffxi.wesl")),
            ("skinned_ffxi.wesl", include_str!("skinned_ffxi.wesl")),
            (
                "ffxi_particle.wesl",
                include_str!("../../kuluu-render-effects/src/ffxi_particle.wesl"),
            ),
        ] {
            assert!(
                src.contains("linear_rgba, stored_fog_params, stored_rgba};"),
                "{name} does not import the stored-byte fog helpers"
            );
            assert!(
                src.contains("stored_fog_params(view_bindings::fog)"),
                "{name} reads the linear view fog colour"
            );
            assert!(
                src.contains(
                    "let dist = fog_view_depth(view_bindings::view.view_from_world, world_pos);"
                ),
                "{name} does not measure fog in view depth"
            );
            let calls: Vec<&str> = src
                .lines()
                .map(str::trim)
                .filter(|l| l.contains("fog_fns::"))
                .filter(|l| !l.starts_with("import") && !l.starts_with("//"))
                .collect();
            assert_eq!(
                calls.len(),
                4,
                "{name}: expected one call per Bevy fog mode"
            );
            for call in calls {
                assert!(
                    call.starts_with("return linear_rgba(fog_fns::")
                        && call.contains("(fog_params, stored, dist, scattering))"),
                    "{name} mixes fog outside stored bytes: `{call}`"
                );
            }
        }
    }

    /// The `fog_view_depth` expression of `stored_fog.wesl` on the CPU.
    #[test]
    fn fog_depth_ignores_the_offset_across_the_screen_and_the_radial_distance() {
        assert!(include_str!("stored_fog.wesl")
            .contains("return abs((view_from_world * vec4<f32>(world_pos, 1.0)).z);"));
        let camera =
            Transform::from_xyz(480.0, -69.0, 235.0).looking_to(Vec3::new(1.0, -0.2, 0.4), Vec3::Y);
        let view_from_world = camera.to_matrix().inverse();
        let depth = |p: Vec3| (view_from_world * p.extend(1.0)).z.abs();
        let centre = camera.translation + camera.forward() * 200.0;
        let edge = centre + camera.right() * 200.0;
        assert!((depth(centre) - 200.0).abs() < 1e-2);
        assert!((depth(edge) - 200.0).abs() < 1e-2);
        assert!(edge.distance(camera.translation) > 280.0);
    }

    // WGSL cannot import a Rust const, so the two sides are pinned by reading the
    // shader's own declaration. `d3d_stage_chain` below then models retail's stage
    // math against the SAME number the GPU runs.
    fn wgsl_const(src: &str, name: &str) -> f32 {
        let needle = format!("const {name}: f32 =");
        let (_, rest) = src.split_once(&needle).unwrap_or_else(|| {
            panic!("shader no longer declares `{name}`");
        });
        rest.split(';')
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap_or_else(|e| panic!("`{name}` is not a plain literal: {e}"))
    }

    const ZONE_WGSL: &str = include_str!("zone_ffxi.wesl");
    const ACTOR_WGSL: &str = include_str!("skinned_ffxi.wesl");

    // The stage chain runs on gamma-encoded texels and its result is decoded for
    // the linear target, as D3D's non-sRGB target does.
    #[test]
    fn stage_chains_run_in_gamma_space() {
        for (name, src) in [("zone", ZONE_WGSL), ("actor", ACTOR_WGSL)] {
            assert!(
                src.contains("encode_srgb(texel.rgb)") && src.contains("decode_srgb(saturate("),
                "{name} shader no longer runs its stage chain on encoded texels"
            );
        }
    }

    // A D3D8 point light stops at its range with no fade, and retail lights terrain per
    // vertex. Lamp Shadows adds only the cube shadow: Bevy's smooth range
    // falloff left lamp-lit interior walls as dark as with the lamps off, and a
    // per-pixel term drew the range as a hard circle on the walls.
    #[test]
    fn shadowed_point_lights_only_add_the_shadow() {
        for (name, src) in [("zone", ZONE_WGSL), ("actor", ACTOR_WGSL)] {
            assert!(
                !src.contains("getRangeFalloff"),
                "{name} shader fades point lights towards their range"
            );
        }
        assert!(
            ZONE_WGSL.contains("point_light *= point_shadow_share("),
            "zone shader no longer keeps the per-vertex lamp term under Enhanced lights"
        );
    }

    // research/XIClient Rendering/ZoneRenderer.cpp ZoneRenderer::ApplyDefaultRenderState over the saturated
    // fixed-function T&L diffuse of Direct3D8Manager.cpp Direct3D8Manager::InitializeRenderStateBlocks,390,393,395.
    fn d3d_zone_stage_chain(vertex_rgb: Vec3, irradiance: Vec3, texel: Vec3) -> Vec3 {
        let gain = wgsl_const(ZONE_WGSL, "D3D_MODULATE_2X");
        ((vertex_rgb * irradiance).min(Vec3::ONE) * texel * gain).min(Vec3::ONE)
    }

    // The reference's fixed-function light runs per vertex, over one directional light
    // and the ambient term.
    fn d3d_zone_vertex_light(
        vertex_rgb: Vec3,
        normal: Vec3,
        toward: Vec3,
        sun: Vec3,
        ambient: Vec3,
    ) -> Vec3 {
        (vertex_rgb * (ambient + sun * normal.dot(toward).max(0.0))).clamp(Vec3::ZERO, Vec3::ONE)
    }

    // Kamihr Drifts stalagmite base edge (hyoujun02, zone 267): the colour falls from 255
    // to 128 while the normal turns from horizontal to up.
    #[test]
    fn the_lit_colour_interpolates_between_vertices() {
        let toward = Vec3::Y;
        let sun = Vec3::new(0.573, 0.688, 0.855);
        let ambient = Vec3::new(0.1345, 0.136, 0.162);
        let a = (Vec3::X, Vec3::ONE);
        let b = (Vec3::Y, Vec3::splat(128.0 / 255.0));
        let lit =
            |(normal, rgb): (Vec3, Vec3)| d3d_zone_vertex_light(rgb, normal, toward, sun, ambient);
        let midpoint = lit(a).lerp(lit(b), 0.5);
        assert!(
            midpoint.abs_diff_eq(Vec3::new(0.2448, 0.2748, 0.3363), 1e-3),
            "{midpoint}"
        );
        // Lighting the interpolated normal and colour instead peaks between the two.
        let per_fragment = lit(((a.0 + b.0).normalize(), a.1.lerp(b.1, 0.5)));
        assert!(
            per_fragment.abs_diff_eq(Vec3::new(0.4053, 0.4675, 0.5757), 1e-3),
            "{per_fragment}"
        );
    }

    #[test]
    fn zone_light_is_taken_per_vertex() {
        let body = |name: &str| {
            let start = ZONE_WGSL.find(name).expect("entry point moved");
            let end = start
                + ZONE_WGSL[start..]
                    .find("\n}")
                    .expect("unterminated function");
            &ZONE_WGSL[start..end]
        };
        assert!(body("fn vertex(v: Vertex)")
            .contains("out.lit_color = saturate(irradiance * v.color.rgb);"));
        let fragment = body("fn fragment(in: VertexOutput)");
        assert!(fragment.contains("in.lit_color"));
        assert!(!fragment.contains("* in.color.rgb"), "{fragment}");
    }

    #[test]
    fn neutral_vertex_under_full_light_lands_on_retails_ceiling() {
        let neutral = Vec3::from_slice(&ffxi_dat::mmb::vertex_color_neutral()[..3]);
        // One MODULATE2X over the half-scale neutral is unity, not the doubled value a
        // second (D3m) stage would give.
        let lit = d3d_zone_stage_chain(neutral, Vec3::ONE, Vec3::ONE);
        assert!((lit.x - 1.0).abs() < 0.01, "lit was {}", lit.x);
    }

    #[test]
    fn the_lit_vertex_term_saturates_before_the_texture_stage() {
        let neutral = Vec3::from_slice(&ffxi_dat::mmb::vertex_color_neutral()[..3]);
        // D3D8 fixed-function T&L emits a D3DCOLOR, so irradiance past the point where
        // vertexColour x light reaches 1.0 cannot brighten the fragment any further.
        let at_ceiling = d3d_zone_stage_chain(neutral, Vec3::splat(2.0), Vec3::splat(0.4));
        let far_past = d3d_zone_stage_chain(neutral, Vec3::splat(6.0), Vec3::splat(0.4));
        assert_eq!(at_ceiling, far_past);
        assert!((far_past.x - 0.8).abs() < 1e-5, "was {}", far_past.x);
    }

    #[test]
    fn overbright_lamp_glass_keeps_retails_night_headroom() {
        // A fully authored 255 vertex at a night ambient still reads brighter than the
        // neutral terrain around it, which is what makes lamp glass glow with no light.
        let glass = Vec3::from_slice(&ffxi_dat::mmb::vertex_color_to_linear([255; 4])[..3]);
        let neutral = Vec3::from_slice(&ffxi_dat::mmb::vertex_color_neutral()[..3]);
        let night = Vec3::splat(0.21);
        let lit = d3d_zone_stage_chain(glass, night, Vec3::ONE);
        assert!((lit.x - 0.42).abs() < 0.01, "was {}", lit.x);
        assert!(lit.x > d3d_zone_stage_chain(neutral, night, Vec3::ONE).x);
    }

    // Both shaders composite through one MODULATE2X; a change to either alone would
    // put terrain and the characters standing on it on different exposures.
    #[test]
    fn both_shaders_share_the_modulate_gain() {
        assert_eq!(
            wgsl_const(ZONE_WGSL, "D3D_MODULATE_2X"),
            wgsl_const(ACTOR_WGSL, "D3D_MODULATE_2X"),
        );
    }

    #[test]
    fn shadow_floor_matches_the_actor_shader() {
        assert_eq!(
            wgsl_const(ZONE_WGSL, "FFXI_SHADOW_FLOOR"),
            wgsl_const(ACTOR_WGSL, "FFXI_SHADOW_FLOOR"),
        );
    }

    // The per-stage saturate is the whole point of the fix: without it the lit vertex
    // term is no longer a D3DCOLOR and the terrain's tonal range doubles. Every
    // composite that feeds the fragment output has to carry one.
    #[test]
    fn both_shaders_saturate_every_composite() {
        for (name, src) in [("zone_ffxi", ZONE_WGSL), ("skinned_ffxi", ACTOR_WGSL)] {
            let composites: Vec<&str> = src
                .lines()
                .map(str::trim)
                .filter(|l| l.starts_with("let ") && l.contains("D3D_MODULATE_2X *"))
                .collect();
            assert!(!composites.is_empty(), "{name}.wesl composites nothing");
            for l in composites {
                assert!(
                    l.contains("saturate("),
                    "{name}.wesl has an unsaturated texture stage: `{l}`"
                );
            }
        }
    }

    // Direct3D8Manager.cpp Direct3D8Manager::InitializeRenderStateBlocks,393,395 makes the lit vertex term a D3DCOLOR whichever stage
    // chain consumes it, so BOTH branches clamp it before the first texel — the outer
    // saturate the sweep above checks does not, on its own, catch a chain that feeds an
    // over-1.0 vertex colour straight into MODULATE2X.
    #[test]
    fn every_branch_clamps_the_vertex_term_before_the_texel() {
        let first_stages: Vec<&str> = ZONE_WGSL
            .lines()
            .map(str::trim)
            .filter(|l| {
                (l.starts_with("let rgb = ") || l.starts_with("let stage0 = ")) && l.contains("lit")
            })
            .collect();
        assert_eq!(
            first_stages.len(),
            2,
            "expected one terrain and one generator composite: {first_stages:?}"
        );
        for stage in first_stages {
            assert!(
                stage.contains("saturate(lit)"),
                "composite does not saturate the lit vertex term: `{stage}`"
            );
        }
    }

    fn wgsl_body<'a>(src: &'a str, signature: &str) -> &'a str {
        let start = src
            .find(signature)
            .unwrap_or_else(|| panic!("shader no longer declares `{signature}`"));
        let end = src[start..].find("\n}").expect("unterminated function");
        &src[start..start + end]
    }

    #[test]
    fn only_an_opaque_key_drops_the_alpha_tests() {
        use bevy::pbr::alpha_mode_pipeline_key;
        for msaa in [Msaa::Off, Msaa::Sample4] {
            let opaque = |mode| {
                let view = MeshPipelineKey::from_msaa_samples(msaa.samples());
                is_opaque_key(view | alpha_mode_pipeline_key(mode, &msaa))
            };
            assert!(opaque(AlphaMode::Opaque));
            for mode in [
                AlphaMode::Mask(0.375),
                AlphaMode::Blend,
                AlphaMode::Premultiplied,
                AlphaMode::Add,
                AlphaMode::AlphaToCoverage,
            ] {
                assert!(!opaque(mode), "{mode:?}");
            }
        }
    }

    #[test]
    fn every_zone_discard_compiles_out_of_opaque_pipelines() {
        let lines: Vec<&str> = ZONE_WGSL.lines().map(str::trim).collect();
        let discards: Vec<usize> = (0..lines.len())
            .filter(|&i| lines[i] == "discard;")
            .collect();
        assert_eq!(discards.len(), 2);
        for i in discards {
            assert!(
                lines[i - 2].starts_with(&format!("@if(!{NO_ALPHA_TEST_DEF}")),
                "ungated discard after `{}`",
                lines[i - 1]
            );
        }
    }

    // Reisenjima's leaf sections author vertex alpha 0xFF: the reference keeps a filtered edge
    // at 0.19 of an opaque texel, and an opaque vertex (0x80) needs 0.375.
    #[test]
    fn zone_alpha_saturates_only_the_product() {
        const RULE: &str = "saturate(D3D_MODULATE_2X * in.color.a * texel.a)";
        let fragment = wgsl_body(ZONE_WGSL, "fn fragment(in: VertexOutput)");
        let gated = format!(
            "@if(!{GENERATOR_STAGE_CHAIN_DEF} && !{SKY_CANOPY_CHAIN_DEF})\n    \
             let combined_a = {RULE};"
        );
        assert!(fragment.contains(&gated), "{fragment}");
        let prepass = wgsl_body(
            include_str!("zone_ffxi_prepass.wesl"),
            "fn prepass_alpha_discard(",
        );
        assert!(
            prepass.contains(
                "saturate(D3D_MODULATE_2X * vertex_alpha * texel.a) < material_flags.flags.w"
            ),
            "{prepass}"
        );
    }

    #[test]
    fn blended_zero_alpha_is_dropped_before_the_shadow_lookups() {
        let fragment = wgsl_body(ZONE_WGSL, "fn fragment(in: VertexOutput)");
        let at = |needle: &str| {
            fragment
                .find(needle)
                .unwrap_or_else(|| panic!("fragment lacks `{needle}`"))
        };
        let test = at(&format!(
            "@if(!{NO_ALPHA_TEST_DEF} && !{SKY_CANOPY_CHAIN_DEF})\n    \
             if (material_flags.flags.y > 0.5 && combined_a * tint.w <= 0.0) {{"
        ));
        assert!(at("textureSample(") < test);
        assert!(test < at("light_shadow("));
    }

    #[test]
    fn shadow_lookups_go_through_the_light_guard() {
        for (name, src, threshold) in [
            ("zone", ZONE_WGSL, "<= 0.0"),
            ("actor", ACTOR_WGSL, "<= -wrap"),
        ] {
            assert_eq!(src.matches("directional_shadow_factor(").count(), 1);
            assert_eq!(src.matches(" light_shadow(").count(), 3, "{name}");
            let guard = wgsl_body(src, "fn light_shadow(");
            let skip = guard
                .find(&format!(
                    "if (dot(n, to_light) {threshold} || color.w <= 0.0 \
                     || !any(color.rgb > vec3<f32>(0.0))) {{"
                ))
                .unwrap_or_else(|| panic!("{name} guard changed: {guard}"));
            assert!(skip < guard.find("directional_shadow_factor(").unwrap());
        }
        assert!(ACTOR_WGSL.contains("select(0.0, REALISTIC_LIGHT_WRAP, realistic)"));
        assert!(ACTOR_WGSL.contains("in.world_position, REALISTIC_LIGHT_WRAP, shadow_scale"));
    }

    // CPU mirror of one directional term of `scene_irradiance` (wrap 0) and `scene_light`,
    // and of the condition under which `light_shadow` skips its lookup.
    #[test]
    fn a_skipped_shadow_lookup_never_changes_the_light() {
        let term = |factor: f32, n_dot_l: f32, wrap: f32, color: Vec4| {
            let nl = ((n_dot_l + wrap) / (1.0 + wrap)).max(0.0);
            factor * nl * color.truncate() * color.w
        };
        let skips = |n_dot_l: f32, wrap: f32, color: Vec4| {
            n_dot_l <= -wrap || color.w <= 0.0 || color.truncate().max_element() <= 0.0
        };
        let sun = Vec4::new(1.0, 0.8, 0.6, 0.9);
        for wrap in [0.0, wgsl_const(ACTOR_WGSL, "REALISTIC_LIGHT_WRAP")] {
            for step in -20..=20 {
                let n_dot_l = step as f32 / 20.0;
                for color in [sun, sun.truncate().extend(0.0), Vec4::W] {
                    let unchanged = term(0.0, n_dot_l, wrap, color)
                        .abs_diff_eq(term(1.0, n_dot_l, wrap, color), 1e-6);
                    if skips(n_dot_l, wrap, color) {
                        assert!(unchanged, "{n_dot_l} {wrap} {color}");
                    }
                }
            }
            assert!(!skips(0.05 - wrap, wrap, sun));
        }
    }

    // `specialize` pushes this def; the shader has to be the thing that matches on it,
    // otherwise the two chains silently collapse into whichever one the shader hardcodes.
    #[test]
    fn the_shader_branches_on_the_stage_chain_def() {
        assert!(ZONE_WGSL.contains(&format!(
            "@if({GENERATOR_STAGE_CHAIN_DEF} && !{SKY_CANOPY_CHAIN_DEF})"
        )));
        assert_eq!(
            FfxiZoneMaterialKey::LEGACY.generator_stage_chain,
            FfxiZoneMaterialKey::default().generator_stage_chain,
            "the terrain chain must stay the default for every un-annotated mesh"
        );
    }
}
