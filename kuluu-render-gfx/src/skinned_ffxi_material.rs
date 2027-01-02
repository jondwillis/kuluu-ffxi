#![cfg(not(target_arch = "wasm32"))]
//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::ecs::lifecycle::Remove;
use bevy::ecs::system::lifetimeless::SRes;
use bevy::ecs::system::SystemParamItem;
use bevy::mesh::{
    Indices, Mesh, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology,
    VertexAttributeDescriptor, VertexAttributeValues, VertexFormat,
};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, MeshPipelineKey};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    encase, AsBindGroup, AsBindGroupError, BindGroupBuilder, BindGroupLayout, BindGroupLayoutEntry,
    BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer,
    BufferBindingType, BufferDescriptor, BufferUsages, ColorWrites, RenderPipelineDescriptor,
    SamplerBindingType, ShaderStages, ShaderType, SpecializedMeshPipelineError, TextureSampleType,
    TextureViewDimension, UnpreparedBindingResource,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::{FallbackImage, GpuImage};
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::shader::ShaderRef;
use kuluu_render_core::view_camera::OperatorCamera;
use std::collections::{BTreeSet, HashMap};

use crate::byte_space_target::{retarget_to_byte_space, HDR_FORMAT};
pub use crate::fade_alpha::FadeAlpha;

pub const MAX_JOINTS: usize = 128;

/// Point-light slots in `FfxiLightingUniform`, shared by the zone and skinned
/// shaders. Both `zone_ffxi.wesl` and `skinned_ffxi.wesl` hard-code this as the
/// array length and loop bound; `point_light_slots_match_shader` guards the
/// mirror. The active count (how many slots the nearest-N pickers fill) is the
/// `ffxi_dat::mzb::LIGHT_REFERENCE_COUNT` (used under Lamp Shadows), capped here; empty slots
/// carry range 0 and the shaders skip them.
pub const MAX_POINT_LIGHTS: usize = 16;

const ATTR_ID_BASE: u64 = 0x4646_5849_0000_0000;

pub const ATTR_POSITION0: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Position0", ATTR_ID_BASE, VertexFormat::Float32x3);

pub const ATTR_POSITION1: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Position1", ATTR_ID_BASE + 1, VertexFormat::Float32x3);

pub const ATTR_NORMAL0: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Normal0", ATTR_ID_BASE + 2, VertexFormat::Float32x3);

pub const ATTR_NORMAL1: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Normal1", ATTR_ID_BASE + 3, VertexFormat::Float32x3);

pub const ATTR_JOINT_WEIGHT: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_JointWeight", ATTR_ID_BASE + 4, VertexFormat::Float32);

pub const ATTR_JOINT0: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Joint0", ATTR_ID_BASE + 5, VertexFormat::Uint32);

pub const ATTR_JOINT1: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Joint1", ATTR_ID_BASE + 6, VertexFormat::Uint32);

pub const ATTR_COLOR: MeshVertexAttribute =
    MeshVertexAttribute::new("Ffxi_Color", ATTR_ID_BASE + 7, VertexFormat::Float32x4);

#[derive(Clone, Debug, PartialEq, ShaderType)]
pub struct FfxiLightingUniform {
    pub ambient: Vec4,
    pub dir0_dir: Vec4,
    pub dir0_color: Vec4,
    pub dir1_dir: Vec4,
    pub dir1_color: Vec4,
    pub point_pos: [Vec4; MAX_POINT_LIGHTS],

    pub point_color: [Vec4; MAX_POINT_LIGHTS],

    pub point_atten: [Vec4; MAX_POINT_LIGHTS],

    /// Shared per-frame animation parameters, written once per frame into the
    /// single persistent lighting buffer (see `ZoneGlobalLighting`):
    /// - `x` = elapsed time in seconds (uv scroll, wind phase)
    /// - `y` = global wind strength scalar (foliage vertex blend, Phase C)
    /// - `z`, `w` = reserved
    pub time_params: Vec4,

    /// Linear fog distances of this draw's class and area: `x` = start, `y` = end.
    /// `y <= 0` leaves the view's `DistanceFog` range in force.
    pub fog_range: Vec4,

    /// Fog colour of this draw's area as stored bytes in `xyz`. `w <= 0` leaves the view's
    /// `DistanceFog` colour in force.
    pub fog_color: Vec4,
}

impl Default for FfxiLightingUniform {
    fn default() -> Self {
        Self {
            ambient: Vec4::new(0.5, 0.5, 0.5, 1.0),
            dir0_dir: Vec4::new(0.0, -1.0, 0.0, 0.0),
            dir0_color: Vec4::new(0.6, 0.6, 0.6, 1.0),
            dir1_dir: Vec4::ZERO,
            dir1_color: Vec4::ZERO,
            point_pos: [Vec4::ZERO; MAX_POINT_LIGHTS],
            point_color: [Vec4::ZERO; MAX_POINT_LIGHTS],
            point_atten: [Vec4::ZERO; MAX_POINT_LIGHTS],
            time_params: Vec4::ZERO,
            fog_range: Vec4::ZERO,
            fog_color: Vec4::ZERO,
        }
    }
}

#[derive(Clone, Debug, ShaderType)]
pub struct FfxiJointMatrices {
    pub matrices: [Mat4; MAX_JOINTS],
}

impl Default for FfxiJointMatrices {
    fn default() -> Self {
        Self {
            matrices: [Mat4::IDENTITY; MAX_JOINTS],
        }
    }
}

impl FfxiJointMatrices {
    pub fn set_from(&mut self, pose: &[Mat4]) {
        let n = pose.len().min(MAX_JOINTS);
        self.matrices[..n].copy_from_slice(&pose[..n]);
    }
}

#[derive(Clone, Debug, ShaderType)]
pub struct FfxiMaterialFlags {
    pub flags: Vec4,
}

impl Default for FfxiMaterialFlags {
    fn default() -> Self {
        Self {
            flags: Vec4::new(1.0, 0.0, 0.0, 0.0),
        }
    }
}

/// Reference alpha test: a texel survives when its composed alpha times 255 exceeds this.
pub const SKINNED_ALPHA_REF: f32 = 69.0;
/// Stage 0 alpha gain: modulate-2x with the 0x80 half-colour convention.
pub const SKINNED_STAGE0_ALPHA_GAIN: f32 = 2.0 * (128.0 / 255.0);
/// Stage 1 alpha gain: 4x with the 0x80 texture-factor alpha.
pub const SKINNED_STAGE1_ALPHA_GAIN: f32 = 4.0 * (128.0 / 255.0);
/// Raw texel alpha at which the composed alpha equals the reference test value.
/// Raw alpha above this survives. A reflecting part does not take the test
/// ([`FfxiInstance::texture_alpha_test`]).
pub const SKINNED_ALPHA_DISCARD: f32 =
    SKINNED_ALPHA_REF / 255.0 / (SKINNED_STAGE0_ALPHA_GAIN * SKINNED_STAGE1_ALPHA_GAIN);

/// True when an 8-bit decoded alpha survives the actor alpha test.
pub fn skinned_alpha_survives(raw: u8) -> bool {
    f32::from(raw) / 255.0 > SKINNED_ALPHA_DISCARD
}

// FFXI half-color convention: 0x80 is the neutral multiplier (research/xim
// ByteColor.half; GLDrawer.kt drawXimSkinned meshColor feeds the mesh t_factor as uEffectColor).
pub const T_FACTOR_NEUTRAL: f32 = 128.0;

pub fn t_factor_tint(t_factor: [u8; 4]) -> Vec4 {
    Vec4::new(
        t_factor[0] as f32 / T_FACTOR_NEUTRAL,
        t_factor[1] as f32 / T_FACTOR_NEUTRAL,
        t_factor[2] as f32 / T_FACTOR_NEUTRAL,
        t_factor[3] as f32 / T_FACTOR_NEUTRAL,
    )
}

/// One per-actor record in the shared `skins` storage buffer (binding 0),
/// indexed by `FfxiInstance::skin_slot`. Mirrored as `FfxiSkin` in both WGSL
/// modules; `storage_structs_match_shader` guards the mirror.
#[derive(Clone, Debug, Default, ShaderType)]
pub struct FfxiSkin {
    pub joints: FfxiJointMatrices,
    pub lighting: FfxiLightingUniform,
    /// World direction toward the light of the actor's ground shadow, in `xyz`. The cube
    /// reflection follows it. Zero gives no cube reflection.
    pub shadow_light: Vec4,
}

/// One per-submesh record in the shared `instances` storage buffer (binding 3),
/// indexed per draw via `MeshTag`. `flags.x` = has_texture, `.y` = realistic
/// lighting, `.z` = receive shadows, `.w` = target-strobe highlight; `tint` =
/// per-mesh t_factor modulation.
#[derive(Clone, Debug, PartialEq, ShaderType)]
pub struct FfxiInstance {
    pub flags: Vec4,
    pub tint: Vec4,
    pub skin_slot: u32,
    pub reveal: f32,
    pub opacity: f32,
    /// Zero when a reflection supplies coverage independently of base-texture alpha.
    pub texture_alpha_test: f32,
    /// Selects the ambient material source of the faithful lit term. At 1.0 the vertex
    /// colour stands in for the material diffuse only, and ambient uses the material
    /// ambient of 1.0. At 0.0 the vertex colour scales both ambient and diffuse.
    pub ambient_from_material: f32,
    /// Whole-actor composite gain, or zero outside a composite. When positive, each texel that
    /// passes the alpha test outputs `saturate(gain)` times `opacity`. Texel and TFACTOR alpha
    /// do not scale it. The gain carries the composite quad's MODULATE2X doubling of its
    /// vertex alpha.
    pub composite_gain: f32,
    pub light_multiplier: f32,
    /// Scene alpha that the opaque body draw writes in place of one, so that
    /// [`crate::outline_pass`] finds the visible pixels of the actor. Zero outside an outline.
    pub outline_tag: f32,
    /// Body overlay colour as `byte / 255`, read only by the overlay draw
    /// ([`FfxiSkinnedMaterial::overlay`]). Zero at rest.
    pub overlay_colour: Vec4,
    /// Body overlay texture offset (U, V), read only by the overlay draw. Zero at rest.
    pub overlay_offset: Vec2,
    /// What [`Self::opacity`] is for a view that blends the fade in linear light.
    pub linear_opacity: f32,
    /// What [`Self::composite_gain`] is for a view that blends the fade in linear light.
    pub linear_composite_gain: f32,
    /// Added to each channel of the lit colour before the texture stage, which then
    /// saturates. The sub-target pulse drives it. Zero at rest.
    pub select_lift: f32,
    /// [`ReflectionMode::shader_value`](crate::actor_reflection::ReflectionMode::shader_value)
    /// of the part. Zero adds no reflection colour.
    pub reflection_mode: f32,
    /// [`BlockReflection::strength`](crate::actor_reflection::BlockReflection::strength).
    pub reflection_strength: f32,
    /// Multiplier of the body ambient lighting term from a routine colour stage: RGB over 128.
    /// One at rest. It does not scale the diffuse term.
    pub ambient_tint: Vec3,
    /// How far into an area-cursor pulse the actor is, from 0 to 1. It brightens the lit
    /// colour toward the pulse gain in the shader. Zero at rest.
    pub area_pulse: f32,
    /// The scene picture that a fading body adds to its colour
    /// ([`FfxiSkinnedMaterial::scene_copy`]): the shift in yalms, then the strength from 0 to 1.
    /// Zero adds nothing.
    pub scene_shift: Vec2,
}

impl Default for FfxiInstance {
    fn default() -> Self {
        Self {
            flags: Vec4::new(1.0, 0.0, 0.0, 0.0),
            tint: Vec4::ONE,
            skin_slot: 0,
            reveal: 1.0,
            opacity: 1.0,
            texture_alpha_test: 1.0,
            ambient_from_material: 0.0,
            composite_gain: 0.0,
            light_multiplier: 1.0,
            outline_tag: 0.0,
            overlay_colour: Vec4::ZERO,
            overlay_offset: Vec2::ZERO,
            linear_opacity: 1.0,
            linear_composite_gain: 0.0,
            select_lift: 0.0,
            reflection_mode: 0.0,
            reflection_strength: 0.0,
            ambient_tint: Vec3::ONE,
            area_pulse: 0.0,
            scene_shift: Vec2::ZERO,
        }
    }
}

// Initial slot capacities cover the measured populated-Jeuno crowd (~100 PCs x
// ~8 submeshes, 2026-07-31) without a growth realloc; growth doubles and bumps
// `buffer_generation` so stale bind groups are rebuilt.
pub const INITIAL_SKIN_SLOTS: usize = 128;
pub const INITIAL_INSTANCE_SLOTS: usize = 1024;
const SLOT_GROWTH_FACTOR: usize = 2;

const SKIN_STRIDE: u64 = <FfxiSkin as encase::ShaderSize>::SHADER_SIZE.get();
const SKIN_JOINTS_BYTES: u64 = <FfxiJointMatrices as encase::ShaderSize>::SHADER_SIZE.get();
const JOINT_MATRIX_STRIDE: u64 = <Mat4 as encase::ShaderSize>::SHADER_SIZE.get();
const INSTANCE_STRIDE: u64 = <FfxiInstance as encase::ShaderSize>::SHADER_SIZE.get();

/// Merging two dirty slab ranges re-copies the clean gap between them twice
/// (encase encode, then wgpu staging) to save one wgpu staging allocation and
/// one copy command. One page is the starting balance point; re-profile to
/// retune. Raising it toward SKIN_STRIDE degenerates to one coalesced write.
const SLAB_WRITE_MERGE_GAP_BYTES: u64 = 4096;

/// Actor-root marker carrying the actor's slot in the shared skins array.
/// Freed by observer when the entity despawns.
#[derive(Component, Debug, Clone, Copy)]
pub struct FfxiSkinSlot(pub u32);

/// Submesh-child marker carrying the mesh's slot in the shared instances
/// array (also written as its `MeshTag`). Freed by observer on despawn.
#[derive(Component, Debug, Clone, Copy)]
pub struct FfxiInstanceSlot(pub u32);

/// Per-slot upload bookkeeping. The epochs advance only when a write actually
/// changed bytes, so a slot whose meta the render world has already uploaded is
/// byte-identical on the GPU. All-zero is the "not yet uploaded" sentinel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SkinSlotMeta {
    alloc_gen: u64,
    joints_epoch: u64,
    lighting_epoch: u64,
    joints_len: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct InstanceSlotMeta {
    epoch: u64,
}

/// Main-world slab of every live actor's joints/lighting and every submesh's
/// flags/tint, uploaded to two shared storage buffers by
/// [`upload_ffxi_shared_buffers`], which writes only the slots whose bytes
/// changed. Slots are recycled lowest-first so the uploaded high-water region
/// tracks the live count.
#[derive(Resource)]
pub struct FfxiSkinRegistry {
    skins: Vec<FfxiSkin>,
    instances: Vec<FfxiInstance>,
    skin_meta: Vec<SkinSlotMeta>,
    instance_meta: Vec<InstanceSlotMeta>,
    free_skins: BTreeSet<u32>,
    free_instances: BTreeSet<u32>,
    skin_high_water: u32,
    instance_high_water: u32,
    buffer_generation: u64,
    write_counter: u64,
    extracted_epoch: std::sync::atomic::AtomicU64,
}

impl Default for FfxiSkinRegistry {
    fn default() -> Self {
        Self {
            skins: vec![FfxiSkin::default(); INITIAL_SKIN_SLOTS],
            instances: vec![FfxiInstance::default(); INITIAL_INSTANCE_SLOTS],
            skin_meta: vec![SkinSlotMeta::default(); INITIAL_SKIN_SLOTS],
            instance_meta: vec![InstanceSlotMeta::default(); INITIAL_INSTANCE_SLOTS],
            free_skins: BTreeSet::new(),
            free_instances: BTreeSet::new(),
            skin_high_water: 0,
            instance_high_water: 0,
            buffer_generation: 0,
            write_counter: 0,
            extracted_epoch: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

impl FfxiSkinRegistry {
    /// Increment-then-return keeps 0 out of the live epoch space, so the
    /// all-zero sentinel the render world starts from (and resets to on a
    /// buffer realloc) cannot match a live slot and skip its first upload.
    fn next_epoch(&mut self) -> u64 {
        self.write_counter += 1;
        self.write_counter
    }

    pub fn alloc_skin(&mut self) -> u32 {
        let slot = match self.free_skins.pop_first() {
            Some(s) => s,
            None => {
                let s = self.skin_high_water;
                if s as usize >= self.skins.len() {
                    let new_len = self.skins.len() * SLOT_GROWTH_FACTOR;
                    self.skins.resize(new_len, FfxiSkin::default());
                    self.skin_meta.resize(new_len, SkinSlotMeta::default());
                    self.buffer_generation += 1;
                }
                self.skin_high_water += 1;
                s
            }
        };
        self.skins[slot as usize] = FfxiSkin::default();
        let epoch = self.next_epoch();
        self.skin_meta[slot as usize] = SkinSlotMeta {
            alloc_gen: epoch,
            joints_epoch: epoch,
            lighting_epoch: epoch,
            joints_len: MAX_JOINTS as u32,
        };
        slot
    }

    pub fn free_skin(&mut self, slot: u32) {
        if slot >= self.skin_high_water || !self.free_skins.insert(slot) {
            return;
        }
        while self.skin_high_water > 0 && self.free_skins.remove(&(self.skin_high_water - 1)) {
            self.skin_high_water -= 1;
        }
    }

    pub fn skin(&self, slot: u32) -> &FfxiSkin {
        &self.skins[slot as usize]
    }

    /// Escape hatch marking the whole slot dirty; the per-frame paths use the
    /// precise setters instead.
    pub fn skin_mut(&mut self, slot: u32) -> &mut FfxiSkin {
        let epoch = self.next_epoch();
        let meta = &mut self.skin_meta[slot as usize];
        meta.joints_epoch = epoch;
        meta.lighting_epoch = epoch;
        meta.joints_len = MAX_JOINTS as u32;
        &mut self.skins[slot as usize]
    }

    pub fn set_skin_joints(&mut self, slot: u32, pose: &[Mat4]) {
        let meta = &mut self.skin_meta[slot as usize];
        if meta.joints_epoch
            <= self
                .extracted_epoch
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            meta.joints_len = 0;
        }

        let n = pose.len().min(MAX_JOINTS);
        let matrices = &mut self.skins[slot as usize].joints.matrices;
        if matrices[..n] != pose[..n] {
            matrices[..n].copy_from_slice(&pose[..n]);
            let epoch = self.next_epoch();
            self.skin_meta[slot as usize].joints_epoch = epoch;
        }
        self.skin_meta[slot as usize].joints_len =
            self.skin_meta[slot as usize].joints_len.max(n as u32);
    }

    fn mark_skin_extract_complete(&self) {
        self.extracted_epoch
            .store(self.write_counter, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn set_skin_lighting(&mut self, slot: u32, lighting: &FfxiLightingUniform) {
        if self.skins[slot as usize].lighting == *lighting {
            return;
        }
        self.skins[slot as usize].lighting = lighting.clone();
        let epoch = self.next_epoch();
        self.skin_meta[slot as usize].lighting_epoch = epoch;
    }

    /// Sets [`FfxiSkin::shadow_light`]. The light eases a little every frame, so a turn too small
    /// to see does not upload the record again.
    pub fn set_skin_shadow_light(&mut self, slot: u32, toward_light: Vec3) {
        const STILL: f32 = 1e-4;
        let next = toward_light.extend(0.0);
        let current = &mut self.skins[slot as usize].shadow_light;
        if current.abs_diff_eq(next, STILL) {
            return;
        }
        *current = next;
        let epoch = self.next_epoch();
        self.skin_meta[slot as usize].lighting_epoch = epoch;
    }

    pub fn set_skin_point_lights(
        &mut self,
        slot: u32,
        point_pos: [Vec4; MAX_POINT_LIGHTS],
        point_color: [Vec4; MAX_POINT_LIGHTS],
        point_atten: [Vec4; MAX_POINT_LIGHTS],
    ) {
        let lighting = &mut self.skins[slot as usize].lighting;
        if lighting.point_pos == point_pos
            && lighting.point_color == point_color
            && lighting.point_atten == point_atten
        {
            return;
        }
        lighting.point_pos = point_pos;
        lighting.point_color = point_color;
        lighting.point_atten = point_atten;
        let epoch = self.next_epoch();
        self.skin_meta[slot as usize].lighting_epoch = epoch;
    }

    pub fn alloc_instance(&mut self, record: FfxiInstance) -> u32 {
        let slot = match self.free_instances.pop_first() {
            Some(s) => s,
            None => {
                let s = self.instance_high_water;
                if s as usize >= self.instances.len() {
                    let new_len = self.instances.len() * SLOT_GROWTH_FACTOR;
                    self.instances.resize(new_len, FfxiInstance::default());
                    self.instance_meta
                        .resize(new_len, InstanceSlotMeta::default());
                    self.buffer_generation += 1;
                }
                self.instance_high_water += 1;
                s
            }
        };
        self.instances[slot as usize] = record;
        let epoch = self.next_epoch();
        self.instance_meta[slot as usize] = InstanceSlotMeta { epoch };
        slot
    }

    pub fn free_instance(&mut self, slot: u32) {
        if slot >= self.instance_high_water || !self.free_instances.insert(slot) {
            return;
        }
        while self.instance_high_water > 0
            && self.free_instances.remove(&(self.instance_high_water - 1))
        {
            self.instance_high_water -= 1;
        }
    }

    /// Escape hatch marking the slot dirty unconditionally; the per-frame path
    /// uses [`Self::set_instance_lighting_flags`] instead.
    pub fn instance_mut(&mut self, slot: u32) -> &mut FfxiInstance {
        let epoch = self.next_epoch();
        self.instance_meta[slot as usize].epoch = epoch;
        &mut self.instances[slot as usize]
    }

    pub fn instance(&self, slot: u32) -> &FfxiInstance {
        &self.instances[slot as usize]
    }

    pub fn instance_opacity(&self, slot: u32) -> f32 {
        self.instances[slot as usize].opacity
    }

    pub fn set_instance_opacity(&mut self, slot: u32, opacity: FadeAlpha) {
        let inst = &mut self.instances[slot as usize];
        if inst.opacity == opacity.stored_bytes && inst.linear_opacity == opacity.linear_light {
            return;
        }
        inst.opacity = opacity.stored_bytes;
        inst.linear_opacity = opacity.linear_light;
        self.instance_meta[slot as usize].epoch = self.next_epoch();
    }

    pub fn set_instance_composite_gain(&mut self, slot: u32, gain: FadeAlpha) {
        let inst = &mut self.instances[slot as usize];
        if inst.composite_gain == gain.stored_bytes
            && inst.linear_composite_gain == gain.linear_light
        {
            return;
        }
        inst.composite_gain = gain.stored_bytes;
        inst.linear_composite_gain = gain.linear_light;
        self.instance_meta[slot as usize].epoch = self.next_epoch();
    }

    /// Sets the scene alpha of the opaque body draw; see [`FfxiInstance::outline_tag`].
    pub fn set_instance_outline_tag(&mut self, slot: u32, tag: f32) {
        if self.instances[slot as usize].outline_tag != tag {
            self.instances[slot as usize].outline_tag = tag;
            self.instance_meta[slot as usize].epoch = self.next_epoch();
        }
    }

    /// Sets the overlay colour and offset that the part's overlay draw reads.
    pub fn set_instance_overlay(&mut self, slot: u32, colour: Vec4, offset: Vec2) {
        let inst = &mut self.instances[slot as usize];
        if inst.overlay_colour == colour && inst.overlay_offset == offset {
            return;
        }
        inst.overlay_colour = colour;
        inst.overlay_offset = offset;
        self.instance_meta[slot as usize].epoch = self.next_epoch();
    }

    /// Sets the per-mesh modulation of the body draw.
    pub fn set_instance_tint(&mut self, slot: u32, tint: Vec4) {
        let inst = &mut self.instances[slot as usize];
        if inst.tint == tint {
            return;
        }
        inst.tint = tint;
        self.instance_meta[slot as usize].epoch = self.next_epoch();
    }

    /// Sets the ambient tint that scales only the ambient term of the body draw.
    pub fn set_instance_ambient_tint(&mut self, slot: u32, tint: Vec3) {
        let inst = &mut self.instances[slot as usize];
        if inst.ambient_tint == tint {
            return;
        }
        inst.ambient_tint = tint;
        self.instance_meta[slot as usize].epoch = self.next_epoch();
    }

    /// Sets [`FfxiInstance::scene_shift`].
    pub fn set_instance_scene_shift(&mut self, slot: u32, scene_shift: Vec2) {
        let inst = &mut self.instances[slot as usize];
        if inst.scene_shift == scene_shift {
            return;
        }
        inst.scene_shift = scene_shift;
        self.instance_meta[slot as usize].epoch = self.next_epoch();
    }

    pub fn set_instance_reveal(&mut self, slot: u32, reveal: f32) {
        if self.instances[slot as usize].reveal != reveal {
            self.instances[slot as usize].reveal = reveal;
            self.instance_meta[slot as usize].epoch = self.next_epoch();
        }
    }

    pub fn set_instance_lighting_flags(&mut self, slot: u32, realistic: f32, receive: f32) {
        let inst = &mut self.instances[slot as usize];
        if inst.flags.y == realistic && inst.flags.z == receive {
            return;
        }
        inst.flags.y = realistic;
        inst.flags.z = receive;
        let epoch = self.next_epoch();
        self.instance_meta[slot as usize].epoch = epoch;
    }

    pub fn for_each_instance_mut(&mut self, mut f: impl FnMut(&mut FfxiInstance)) {
        let free = &self.free_instances;
        let meta = &mut self.instance_meta;
        let counter = &mut self.write_counter;
        for (i, inst) in self.instances[..self.instance_high_water as usize]
            .iter_mut()
            .enumerate()
        {
            if !free.contains(&(i as u32)) {
                f(inst);
                *counter += 1;
                meta[i].epoch = *counter;
            }
        }
    }

    pub fn live_skins(&self) -> usize {
        self.skin_high_water as usize - self.free_skins.len()
    }

    pub fn live_instances(&self) -> usize {
        self.instance_high_water as usize - self.free_instances.len()
    }

    pub fn skin_capacity(&self) -> usize {
        self.skins.len()
    }

    pub fn instance_capacity(&self) -> usize {
        self.instances.len()
    }

    pub fn buffer_generation(&self) -> u64 {
        self.buffer_generation
    }

    fn skins_used(&self) -> &[FfxiSkin] {
        &self.skins[..self.skin_high_water as usize]
    }

    fn instances_used(&self) -> &[FfxiInstance] {
        &self.instances[..self.instance_high_water as usize]
    }
}

pub fn free_skin_slot_on_remove(
    trigger: On<Remove<FfxiSkinSlot>>,
    q: Query<&FfxiSkinSlot>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    if let Ok(slot) = q.get(trigger.event().event_target()) {
        registry.free_skin(slot.0);
    }
}

pub fn free_instance_slot_on_remove(
    trigger: On<Remove<FfxiInstanceSlot>>,
    q: Query<&FfxiInstanceSlot>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    if let Ok(slot) = q.get(trigger.event().event_target()) {
        registry.free_instance(slot.0);
    }
}

/// The textures that the body draw of a part samples. Every phase of the part keeps both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyTextures {
    pub base: Option<Handle<Image>>,
    /// See [`FfxiSkinnedMaterial::reflection_texture`].
    pub reflection: Option<Handle<Image>>,
}

type BodyTextureIds = (Option<AssetId<Image>>, Option<AssetId<Image>>);

impl BodyTextures {
    pub fn of(material: &FfxiSkinnedMaterial) -> Self {
        Self {
            base: material.base_color_texture.clone(),
            reflection: material.reflection_texture.clone(),
        }
    }

    fn ids(&self) -> BodyTextureIds {
        (
            self.base.as_ref().map(Handle::id),
            self.reflection.as_ref().map(Handle::id),
        )
    }
}

#[derive(Asset, TypePath, Clone, Debug)]
pub struct FfxiSkinnedMaterial {
    pub base_color_texture: Option<Handle<Image>>,
    /// The texture that [`FfxiInstance::reflection_mode`] looks up, in stored bytes
    /// ([`crate::actor_reflection::reflection_image`]). None for a part without a reflection.
    pub reflection_texture: Option<Handle<Image>>,
    pub fading: bool,
    /// Writes only depth from the transparent phase, with the same coverage as the colour
    /// draw. A whole-actor composite draws this before its blended parts, so each pixel
    /// blends only the nearest actor surface.
    pub depth_only: bool,
    /// Draws the body overlay of a routine overlay stage instead of the body. The draw is unlit
    /// and additive with no depth write. It samples this texture at the world-space normal plus
    /// [`FfxiInstance::overlay_offset`], scales it by [`FfxiInstance::overlay_colour`], and adds
    /// it in gamma space to the body that `base_color_texture` shades.
    pub overlay_texture: Option<Handle<Image>>,
    /// The copy of the scene that a fading part samples at the strength of
    /// [`FfxiInstance::scene_shift`] ([`crate::body_scene_copy`]). It takes the texture slot of
    /// `overlay_texture`, which no fading part has.
    pub scene_copy: Option<Handle<Image>>,
    // Set only by the byte-space particle plugin while its runner is installed.
    byte_space_target: bool,
    /// Draws a ground-shadow silhouette instead of the body: the same skinning, unlit, untextured
    /// and two-sided, with alpha 1 inside every triangle at any body opacity.
    pub silhouette_caster: bool,
}

impl FfxiSkinnedMaterial {
    /// Whether the reference blends this draw in stored bytes: the blended parts of a fading
    /// actor. Their depth-only siblings take part so that the actor stays one run of adjacent
    /// byte-space items. The overlay draw adds a linear difference and stays in linear light.
    pub fn byte_space_eligible(&self) -> bool {
        self.overlay_texture.is_none() && (self.fading || self.depth_only)
    }

    pub fn byte_space_target(&self) -> bool {
        self.byte_space_target
    }

    /// Requests the byte-space colour target. Only the byte-space particle plugin calls this,
    /// and only while its runner is installed: a pipeline built with this flag cannot draw into
    /// the HDR view target.
    pub fn set_byte_space_target(&mut self, on: bool) {
        self.byte_space_target = on && self.byte_space_eligible();
    }

    /// The solid, unlit, untextured, two-sided material that draws a ground-shadow silhouette.
    /// The reference draws every triangle as one flat colour, so cut-out texture alpha and body
    /// opacity leave no holes or thinning
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `silhouette_quality`).
    pub fn silhouette_caster() -> Self {
        Self {
            base_color_texture: None,
            reflection_texture: None,
            fading: false,
            depth_only: false,
            overlay_texture: None,
            scene_copy: None,
            byte_space_target: false,
            silhouette_caster: true,
        }
    }
}

/// Pipeline variant selected by [`FfxiSkinnedMaterial::depth_only`],
/// [`FfxiSkinnedMaterial::overlay_texture`],
/// [`FfxiSkinnedMaterial::set_byte_space_target`] and
/// [`FfxiSkinnedMaterial::silhouette_caster`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct FfxiSkinnedMaterialKey {
    pub depth_only: bool,
    pub overlay: bool,
    pub byte_space_target: bool,
    pub silhouette_caster: bool,
}

/// Fragment shader def of the overlay variant in `skinned_ffxi.wesl`.
const BODY_OVERLAY_DEF: &str = "FFXI_BODY_OVERLAY";
/// Fragment shader def of a body draw without blending, whose alpha can carry
/// [`FfxiInstance::outline_tag`].
const OPAQUE_BODY_DEF: &str = "FFXI_OPAQUE_BODY";
/// Fragment shader def of a body draw that blends in linear light, so it reads the
/// [`FadeAlpha::linear_light`] fields of its record.
const LINEAR_LIGHT_FADE_DEF: &str = "FFXI_LINEAR_LIGHT_FADE";
/// Shader def of the solid silhouette capture draw in `skinned_ffxi.wesl`.
const SILHOUETTE_CASTER_DEF: &str = "FFXI_SILHOUETTE_CASTER";

#[derive(Resource, Default)]
pub struct FfxiSkinnedMaterialCache {
    by_texture: HashMap<(BodyTextureIds, bool, bool), Handle<FfxiSkinnedMaterial>>,
    overlays: HashMap<(BodyTextureIds, AssetId<Image>), Handle<FfxiSkinnedMaterial>>,
    over_scene: HashMap<(BodyTextureIds, AssetId<Image>), Handle<FfxiSkinnedMaterial>>,
    highlight: Option<Handle<Image>>,
}

impl FfxiSkinnedMaterialCache {
    /// The shared texture of [`ReflectionMode::Cube`](crate::actor_reflection::ReflectionMode).
    /// None until its loader first runs.
    pub fn highlight(&self) -> Option<&Handle<Image>> {
        self.highlight.as_ref()
    }

    pub fn set_highlight(&mut self, highlight: Handle<Image>) {
        self.highlight = Some(highlight);
    }

    /// The opaque material of a part without a reflection.
    pub fn get_or_create(
        &mut self,
        texture: Option<Handle<Image>>,
        materials: &mut Assets<FfxiSkinnedMaterial>,
    ) -> Handle<FfxiSkinnedMaterial> {
        self.get_for_phase(
            BodyTextures {
                base: texture,
                reflection: None,
            },
            false,
            materials,
        )
    }

    pub fn get_for_phase(
        &mut self,
        textures: BodyTextures,
        fading: bool,
        materials: &mut Assets<FfxiSkinnedMaterial>,
    ) -> Handle<FfxiSkinnedMaterial> {
        self.get_variant(textures, fading, false, materials)
    }

    /// The depth-only variant drawn beneath a whole-actor composite.
    pub fn get_depth_only(
        &mut self,
        textures: BodyTextures,
        materials: &mut Assets<FfxiSkinnedMaterial>,
    ) -> Handle<FfxiSkinnedMaterial> {
        self.get_variant(textures, false, true, materials)
    }

    /// The overlay draw of `overlay` over a part with body textures `body`, shared by every part
    /// with the same ones.
    pub fn get_overlay(
        &mut self,
        body: BodyTextures,
        overlay: Handle<Image>,
        materials: &mut Assets<FfxiSkinnedMaterial>,
    ) -> Handle<FfxiSkinnedMaterial> {
        let key = (body.ids(), overlay.id());
        if let Some(h) = self.overlays.get(&key) {
            if materials.contains(h) {
                return h.clone();
            }
        }
        let h = materials.add(FfxiSkinnedMaterial {
            base_color_texture: body.base,
            reflection_texture: body.reflection,
            fading: false,
            depth_only: false,
            overlay_texture: Some(overlay),
            scene_copy: None,
            byte_space_target: false,
            silhouette_caster: false,
        });
        self.overlays.insert(key, h.clone());
        h
    }

    /// The fading draw of a part with body textures `body` that also samples `scene_copy`
    /// ([`FfxiSkinnedMaterial::scene_copy`]).
    pub fn get_fading_over_scene(
        &mut self,
        body: BodyTextures,
        scene_copy: Handle<Image>,
        materials: &mut Assets<FfxiSkinnedMaterial>,
    ) -> Handle<FfxiSkinnedMaterial> {
        let key = (body.ids(), scene_copy.id());
        if let Some(h) = self.over_scene.get(&key) {
            if materials.contains(h) {
                return h.clone();
            }
        }
        let h = materials.add(FfxiSkinnedMaterial {
            base_color_texture: body.base,
            reflection_texture: body.reflection,
            fading: true,
            depth_only: false,
            overlay_texture: None,
            scene_copy: Some(scene_copy),
            byte_space_target: false,
            silhouette_caster: false,
        });
        self.over_scene.insert(key, h.clone());
        h
    }

    fn get_variant(
        &mut self,
        textures: BodyTextures,
        fading: bool,
        depth_only: bool,
        materials: &mut Assets<FfxiSkinnedMaterial>,
    ) -> Handle<FfxiSkinnedMaterial> {
        let key = (textures.ids(), fading, depth_only);
        if let Some(h) = self.by_texture.get(&key) {
            if materials.contains(h) {
                return h.clone();
            }
        }
        let h = materials.add(FfxiSkinnedMaterial {
            base_color_texture: textures.base,
            reflection_texture: textures.reflection,
            fading,
            depth_only,
            overlay_texture: None,
            scene_copy: None,
            byte_space_target: false,
            silhouette_caster: false,
        });
        self.by_texture.insert(key, h.clone());
        h
    }

    pub fn len(&self) -> usize {
        self.by_texture.len() + self.overlays.len() + self.over_scene.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_texture.is_empty() && self.overlays.is_empty() && self.over_scene.is_empty()
    }
}

// The cache holds strong handles, so an unreferenced material (and the GpuImage
// its bind group pins) survives until pruned here after despawns.
fn prune_ffxi_material_cache(
    mut removed: RemovedComponents<MeshMaterial3d<FfxiSkinnedMaterial>>,
    q_live: Query<&MeshMaterial3d<FfxiSkinnedMaterial>>,
    mut cache: ResMut<FfxiSkinnedMaterialCache>,
    changed: Query<(), Changed<MeshMaterial3d<FfxiSkinnedMaterial>>>,
    materials: Res<Assets<FfxiSkinnedMaterial>>,
) {
    if removed.is_empty() && changed.is_empty() {
        return;
    }
    removed.clear();
    let live: Vec<&FfxiSkinnedMaterial> =
        q_live.iter().filter_map(|m| materials.get(&m.0)).collect();
    let live_bodies: std::collections::HashSet<BodyTextureIds> =
        live.iter().map(|m| BodyTextures::of(m).ids()).collect();
    let live_overlays: std::collections::HashSet<(BodyTextureIds, AssetId<Image>)> = live
        .iter()
        .filter_map(|m| {
            let overlay = m.overlay_texture.as_ref()?;
            Some((BodyTextures::of(m).ids(), overlay.id()))
        })
        .collect();
    cache
        .by_texture
        .retain(|(textures, _, _), _| live_bodies.contains(textures));
    cache.overlays.retain(|key, _| live_overlays.contains(key));
    let live_over_scene: std::collections::HashSet<(BodyTextureIds, AssetId<Image>)> = live
        .iter()
        .filter_map(|m| Some((BodyTextures::of(m).ids(), m.scene_copy.as_ref()?.id())))
        .collect();
    cache
        .over_scene
        .retain(|key, _| live_over_scene.contains(key));
}

/// Render-world owner of the two shared storage buffers every
/// `FfxiSkinnedMaterial` bind group references, plus the mirror of what it has
/// already uploaded per slot. Refreshed by [`upload_ffxi_shared_buffers`].
#[derive(Resource, Default)]
pub struct FfxiSharedBuffers {
    skins: Option<Buffer>,
    instances: Option<Buffer>,
    skin_capacity: usize,
    instance_capacity: usize,
    scratch: Vec<u8>,
    skin_uploaded: Vec<SkinSlotMeta>,
    instance_uploaded: Vec<InstanceSlotMeta>,
    writes: Vec<SlabWrite>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlabWrite {
    offset: u64,
    len: u64,
}

fn plan_skin_writes(
    meta: &[SkinSlotMeta],
    uploaded: &mut [SkinSlotMeta],
    high_water: u32,
    out: &mut Vec<SlabWrite>,
) {
    for slot in 0..high_water as usize {
        let (want, have) = (meta[slot], uploaded[slot]);
        if want == have {
            continue;
        }
        let base = slot as u64 * SKIN_STRIDE;
        if want.alloc_gen != have.alloc_gen {
            out.push(SlabWrite {
                offset: base,
                len: SKIN_STRIDE,
            });
        } else {
            if want.joints_epoch != have.joints_epoch && want.joints_len > 0 {
                out.push(SlabWrite {
                    offset: base,
                    len: want.joints_len as u64 * JOINT_MATRIX_STRIDE,
                });
            }
            if want.lighting_epoch != have.lighting_epoch {
                out.push(SlabWrite {
                    offset: base + SKIN_JOINTS_BYTES,
                    len: SKIN_STRIDE - SKIN_JOINTS_BYTES,
                });
            }
        }
        uploaded[slot] = want;
    }
}

fn plan_instance_writes(
    meta: &[InstanceSlotMeta],
    uploaded: &mut [InstanceSlotMeta],
    high_water: u32,
    out: &mut Vec<SlabWrite>,
) {
    for slot in 0..high_water as usize {
        if meta[slot] == uploaded[slot] {
            continue;
        }
        out.push(SlabWrite {
            offset: slot as u64 * INSTANCE_STRIDE,
            len: INSTANCE_STRIDE,
        });
        uploaded[slot] = meta[slot];
    }
}

fn merge_slab_writes(writes: &mut Vec<SlabWrite>, max_gap: u64) {
    let mut kept = 0usize;
    for i in 0..writes.len() {
        let next = writes[i];
        if kept > 0 {
            let prev = &mut writes[kept - 1];
            let prev_end = prev.offset + prev.len;
            if next.offset - prev_end <= max_gap {
                prev.len = next.offset + next.len - prev.offset;
                continue;
            }
        }
        writes[kept] = next;
        kept += 1;
    }
    writes.truncate(kept);
}

fn encode_append<T: ?Sized + ShaderType + encase::internal::WriteInto>(
    out: &mut Vec<u8>,
    value: &T,
) {
    let at = out.len();
    let mut writer =
        encase::internal::Writer::new(value, &mut *out, at).expect("grow ffxi slab scratch");
    value.write_into(&mut writer);
}

/// Every joint index is taken relative to the slot base, because the lighting
/// that follows the joints of each slot would shift a global index.
fn encode_skin_range(skins: &[FfxiSkin], write: SlabWrite, out: &mut Vec<u8>) {
    let end = write.offset + write.len;
    let mut off = write.offset;
    while off < end {
        let slot = (off / SKIN_STRIDE) as usize;
        let base = slot as u64 * SKIN_STRIDE;
        let rel = off - base;
        if rel < SKIN_JOINTS_BYTES {
            let first = (rel / JOINT_MATRIX_STRIDE) as usize;
            let last = ((end - base).min(SKIN_JOINTS_BYTES) / JOINT_MATRIX_STRIDE) as usize;
            assert!(last > first, "skin slab write is not joint-aligned");
            encode_append(out, &skins[slot].joints.matrices[first..last]);
            off = base + last as u64 * JOINT_MATRIX_STRIDE;
        } else {
            debug_assert_eq!(rel, SKIN_JOINTS_BYTES);
            encode_append(out, &skins[slot].lighting);
            encode_append(out, &skins[slot].shadow_light);
            off = base + SKIN_STRIDE;
        }
    }
    debug_assert_eq!(off, end);
}

fn encode_instance_range(instances: &[FfxiInstance], write: SlabWrite, out: &mut Vec<u8>) {
    let first = (write.offset / INSTANCE_STRIDE) as usize;
    let last = ((write.offset + write.len) / INSTANCE_STRIDE) as usize;
    encode_append(out, &instances[first..last]);
}

impl FfxiSharedBuffers {
    fn bind_buffers(&self) -> Option<(&Buffer, &Buffer)> {
        Some((self.skins.as_ref()?, self.instances.as_ref()?))
    }
}

impl AsBindGroup for FfxiSkinnedMaterial {
    type Data = FfxiSkinnedMaterialKey;
    type Param = (
        SRes<FfxiSharedBuffers>,
        SRes<RenderAssets<GpuImage>>,
        SRes<FallbackImage>,
    );

    fn label() -> &'static str {
        "ffxi_skinned_material"
    }

    fn bind_group_data(&self) -> Self::Data {
        FfxiSkinnedMaterialKey {
            depth_only: self.depth_only,
            overlay: self.overlay_texture.is_some(),
            byte_space_target: self.byte_space_target,
            silhouette_caster: self.silhouette_caster,
        }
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
        let (skins, instances) = buffers
            .bind_buffers()
            .ok_or(AsBindGroupError::RetryNextUpdate)?;
        let image = match &self.base_color_texture {
            Some(handle) => images
                .get(handle)
                .ok_or(AsBindGroupError::RetryNextUpdate)?,
            None => &fallback.d2,
        };
        let overlay = match self.overlay_texture.as_ref().or(self.scene_copy.as_ref()) {
            Some(handle) => images
                .get(handle)
                .ok_or(AsBindGroupError::RetryNextUpdate)?,
            None => &fallback.d2,
        };
        let reflection = match &self.reflection_texture {
            Some(handle) => images
                .get(handle)
                .ok_or(AsBindGroupError::RetryNextUpdate)?,
            None => &fallback.d2,
        };
        output.extend([
            (0, UnpreparedBindingResource::Buffer(skins.clone())),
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
            (3, UnpreparedBindingResource::Buffer(instances.clone())),
            (
                4,
                UnpreparedBindingResource::TextureView(
                    TextureViewDimension::D2,
                    overlay.texture_view.clone(),
                ),
            ),
            (
                5,
                UnpreparedBindingResource::Sampler(
                    SamplerBindingType::Filtering,
                    overlay.sampler.clone(),
                ),
            ),
            (
                6,
                UnpreparedBindingResource::TextureView(
                    TextureViewDimension::D2,
                    reflection.texture_view.clone(),
                ),
            ),
        ]);
        Ok(())
    }

    fn bind_group_layout_entries(
        _render_device: &RenderDevice,
        _force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let storage = |binding: u32, min: std::num::NonZeroU64| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: Some(min),
            },
            count: None,
        };
        let texture = |binding: u32| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler = |binding: u32| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Sampler(SamplerBindingType::Filtering),
            count: None,
        };
        vec![
            storage(0, FfxiSkin::min_size()),
            texture(1),
            sampler(2),
            storage(3, FfxiInstance::min_size()),
            texture(4),
            sampler(5),
            texture(6),
        ]
    }
}

impl Material for FfxiSkinnedMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/skinned_ffxi.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/skinned_ffxi.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.silhouette_caster {
            AlphaMode::Opaque
        } else if self.overlay_texture.is_some() {
            AlphaMode::Add
        } else if self.fading || self.depth_only {
            AlphaMode::Blend
        } else {
            AlphaMode::Mask(SKINNED_ALPHA_DISCARD)
        }
    }

    fn enable_prepass() -> bool {
        true
    }

    fn enable_shadows() -> bool {
        true
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/skinned_ffxi_prepass.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/skinned_ffxi_prepass.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout.0.get_layout(&skinned_vertex_attributes())?;
        descriptor.vertex.buffers = vec![vertex_layout];

        descriptor.primitive.cull_mode = None;

        mark_silhouette_caster(descriptor, key.bind_group_data);
        mark_opaque_body(descriptor);
        select_fade_blend_space(descriptor, key.bind_group_data, key.mesh_key);
        // The byte-space conversion reads the blend state that this call removes.
        if key.bind_group_data.depth_only {
            make_depth_only_main_pass(descriptor);
        }
        if key.bind_group_data.overlay {
            make_overlay_main_pass(descriptor);
        }

        Ok(())
    }
}

/// The vertex attributes of a skinned part mesh, in shader location order.
fn skinned_vertex_attributes() -> [VertexAttributeDescriptor; 9] {
    [
        ATTR_POSITION0.at_shader_location(0),
        ATTR_POSITION1.at_shader_location(1),
        ATTR_NORMAL0.at_shader_location(2),
        ATTR_NORMAL1.at_shader_location(3),
        Mesh::ATTRIBUTE_UV_0.at_shader_location(4),
        ATTR_JOINT_WEIGHT.at_shader_location(5),
        ATTR_JOINT0.at_shader_location(6),
        ATTR_JOINT1.at_shader_location(7),
        ATTR_COLOR.at_shader_location(8),
    ]
}

/// Selects the solid silhouette capture draw of `skinned_ffxi.wesl`.
fn mark_silhouette_caster(descriptor: &mut RenderPipelineDescriptor, key: FfxiSkinnedMaterialKey) {
    if !key.silhouette_caster {
        return;
    }
    descriptor
        .vertex
        .shader_defs
        .push(SILHOUETTE_CASTER_DEF.into());
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader_defs.push(SILHOUETTE_CASTER_DEF.into());
    }
}

/// Lets the body draw write an outline tag into the scene alpha. A blended draw must not: its
/// alpha is the blend factor.
fn mark_opaque_body(descriptor: &mut RenderPipelineDescriptor) {
    if let Some(fragment) = descriptor.fragment.as_mut() {
        if fragment.targets.iter().flatten().all(|t| t.blend.is_none()) {
            fragment.shader_defs.push(OPAQUE_BODY_DEF.into());
        }
    }
}

/// Sends a flagged blended draw to the byte-space target. A blended body draw that stays on an
/// HDR target (multisampled or OIT view, or no byte-space runner) gets
/// [`LINEAR_LIGHT_FADE_DEF`]. An 8-bit sRGB view, such as the shadow silhouette camera, gets
/// neither and writes the alpha as it is.
fn select_fade_blend_space(
    descriptor: &mut RenderPipelineDescriptor,
    key: FfxiSkinnedMaterialKey,
    mesh_key: MeshPipelineKey,
) {
    if key.overlay {
        return;
    }
    if key.byte_space_target && retarget_to_byte_space(descriptor, mesh_key) {
        return;
    }
    let Some(fragment) = descriptor.fragment.as_mut() else {
        return;
    };
    let blends_linear_light = fragment
        .targets
        .iter()
        .flatten()
        .any(|target| target.format == HDR_FORMAT && target.blend.is_some());
    if blends_linear_light {
        fragment.shader_defs.push(LINEAR_LIGHT_FADE_DEF.into());
    }
}

/// Turns the blended main-pass pipeline into a depth-only draw. Prepass and shadow
/// pipelines use the same specializer; their targets carry no blend state and stay
/// unchanged.
fn make_depth_only_main_pass(descriptor: &mut RenderPipelineDescriptor) {
    let Some(fragment) = descriptor.fragment.as_mut() else {
        return;
    };
    let mut main_pass = false;
    for target in fragment.targets.iter_mut().flatten() {
        if target.blend.is_some() {
            main_pass = true;
            target.blend = None;
            target.write_mask = ColorWrites::empty();
        }
    }
    if !main_pass {
        return;
    }
    if let Some(depth) = descriptor.depth_stencil.as_mut() {
        depth.depth_write_enabled = Some(true);
    }
}

/// Makes the main-pass draw purely additive: the overlay shader writes its colour already
/// scaled by its alpha, and alpha 0. Prepass and shadow targets carry no blend state.
fn make_overlay_main_pass(descriptor: &mut RenderPipelineDescriptor) {
    let Some(fragment) = descriptor.fragment.as_mut() else {
        return;
    };
    let mut main_pass = false;
    for target in fragment.targets.iter_mut().flatten() {
        if target.blend.is_some() {
            main_pass = true;
            target.blend = Some(BlendState {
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
            });
        }
    }
    if main_pass {
        fragment.shader_defs.push(BODY_OVERLAY_DEF.into());
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
        }
    }
}

pub(crate) fn write_uniform<T: ShaderType + encase::internal::WriteInto>(
    queue: &RenderQueue,
    buffer: &Buffer,
    value: &T,
) {
    let mut data = encase::UniformBuffer::new(Vec::<u8>::new());
    data.write(value).expect("encode ffxi material uniform");
    queue.write_buffer(buffer, 0, &data.into_inner());
}

// wgpu keeps a replaced Buffer alive while any bind group references it, so a
// growth realloc silently freezes animation instead of crashing unless every
// material's bind group is rebuilt against the new buffer — this remark pass
// is that rebuild trigger (Modified -> re-prepare).
fn remark_materials_on_buffer_growth(
    registry: Res<FfxiSkinRegistry>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    mut last_generation: Local<u64>,
) {
    if *last_generation == registry.buffer_generation() {
        return;
    }
    *last_generation = registry.buffer_generation();
    let ids: Vec<AssetId<FfxiSkinnedMaterial>> = materials.ids().collect();
    for id in ids {
        if let Some(material) = materials.get_mut(id) {
            let _ = material.into_inner();
        }
    }
}

fn upload_ffxi_shared_buffers(
    registry: Extract<Res<FfxiSkinRegistry>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut buffers: ResMut<FfxiSharedBuffers>,
) {
    if buffers.skins.is_none() || buffers.skin_capacity != registry.skin_capacity() {
        buffers.skin_capacity = registry.skin_capacity();
        buffers.skins = Some(device.create_buffer(&BufferDescriptor {
            label: Some("ffxi_shared_skins"),
            size: SKIN_STRIDE * buffers.skin_capacity as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        let capacity = buffers.skin_capacity;
        buffers.skin_uploaded.clear();
        buffers
            .skin_uploaded
            .resize(capacity, SkinSlotMeta::default());
    }
    if buffers.instances.is_none() || buffers.instance_capacity != registry.instance_capacity() {
        buffers.instance_capacity = registry.instance_capacity();
        buffers.instances = Some(device.create_buffer(&BufferDescriptor {
            label: Some("ffxi_shared_instances"),
            size: INSTANCE_STRIDE * buffers.instance_capacity as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        let capacity = buffers.instance_capacity;
        buffers.instance_uploaded.clear();
        buffers
            .instance_uploaded
            .resize(capacity, InstanceSlotMeta::default());
    }

    let FfxiSharedBuffers {
        skins: skin_buffer,
        instances: instance_buffer,
        scratch,
        skin_uploaded,
        instance_uploaded,
        writes,
        ..
    } = &mut *buffers;

    if let Some(buffer) = skin_buffer.as_ref() {
        writes.clear();
        plan_skin_writes(
            &registry.skin_meta,
            skin_uploaded,
            registry.skin_high_water,
            writes,
        );
        merge_slab_writes(writes, SLAB_WRITE_MERGE_GAP_BYTES);
        let skins = registry.skins_used();
        for write in writes.iter() {
            scratch.clear();
            encode_skin_range(skins, *write, scratch);
            debug_assert_eq!(scratch.len() as u64, write.len);
            queue.write_buffer(buffer, write.offset, scratch);
        }
    }

    if let Some(buffer) = instance_buffer.as_ref() {
        writes.clear();
        plan_instance_writes(
            &registry.instance_meta,
            instance_uploaded,
            registry.instance_high_water,
            writes,
        );
        merge_slab_writes(writes, SLAB_WRITE_MERGE_GAP_BYTES);
        let instances = registry.instances_used();
        for write in writes.iter() {
            scratch.clear();
            encode_instance_range(instances, *write, scratch);
            debug_assert_eq!(scratch.len() as u64, write.len);
            queue.write_buffer(buffer, write.offset, scratch);
        }
    }
    registry.mark_skin_extract_complete();
}

/// A skinned draw of an actor part: opaque, fading, depth-only or routine overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WarmVariant {
    fading: bool,
    depth_only: bool,
    overlay: bool,
}

const WARM_VARIANTS: [WarmVariant; 4] = [
    WarmVariant {
        fading: false,
        depth_only: false,
        overlay: false,
    },
    WarmVariant {
        fading: true,
        depth_only: false,
        overlay: false,
    },
    WarmVariant {
        fading: false,
        depth_only: true,
        overlay: false,
    },
    WarmVariant {
        fading: false,
        depth_only: false,
        overlay: true,
    },
];

/// Actor part buffers come as strips or lists, and the topology is part of the pipeline key.
const WARM_TOPOLOGIES: [PrimitiveTopology; 2] = [
    PrimitiveTopology::TriangleList,
    PrimitiveTopology::TriangleStrip,
];

/// Frames a warm-up proxy stays, enough for its material to prepare and its pipeline to build.
const WARM_FRAMES: u32 = 90;

/// A draw of one [`WarmVariant`] with a zero-area triangle, so it covers no pixel. It exists only
/// so that the pipeline builds during zone-in: macOS compiles a pipeline inside the frame that
/// first asks for it, so a first fade or overlay would stall that frame.
#[derive(Component)]
struct SkinnedWarmProxy {
    frames_left: u32,
}

impl WarmVariant {
    fn material(self, overlay_image: &Handle<Image>) -> FfxiSkinnedMaterial {
        FfxiSkinnedMaterial {
            base_color_texture: None,
            reflection_texture: None,
            fading: self.fading,
            depth_only: self.depth_only,
            overlay_texture: self.overlay.then(|| overlay_image.clone()),
            scene_copy: None,
            byte_space_target: false,
            silhouette_caster: false,
        }
    }
}

/// A part mesh whose three vertices are all zero.
fn warm_mesh(topology: PrimitiveTopology) -> Mesh {
    let mut mesh = Mesh::new(topology, RenderAssetUsages::default());
    for attribute in [ATTR_POSITION0, ATTR_POSITION1, ATTR_NORMAL0, ATTR_NORMAL1] {
        mesh.insert_attribute(attribute, vec![[0.0f32; 3]; 3]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3]);
    mesh.insert_attribute(ATTR_JOINT_WEIGHT, vec![0.0f32; 3]);
    for attribute in [ATTR_JOINT0, ATTR_JOINT1] {
        mesh.insert_attribute(attribute, VertexAttributeValues::Uint32(vec![0; 3]));
    }
    mesh.insert_attribute(ATTR_COLOR, vec![[0.0f32; 4]; 3]);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
    mesh
}

/// Spawns the proxies once for each operator camera, as soon as an actor part exists, and removes
/// them after [`WARM_FRAMES`]. A part must exist first: it fills the shared buffers that every
/// skinned material binds.
fn warm_skinned_pipelines(
    mut commands: Commands,
    cameras: Query<Entity, With<OperatorCamera>>,
    parts: Query<
        (),
        (
            With<MeshMaterial3d<FfxiSkinnedMaterial>>,
            Without<SkinnedWarmProxy>,
        ),
    >,
    mut proxies: Query<(Entity, &mut SkinnedWarmProxy)>,
    mut warmed: Local<Option<Entity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    for (entity, mut proxy) in &mut proxies {
        proxy.frames_left -= 1;
        if proxy.frames_left == 0 {
            commands.entity(entity).despawn();
        }
    }
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    if *warmed == Some(camera) || parts.is_empty() {
        return;
    }
    *warmed = Some(camera);
    let overlay_image = images.add(Image::default());
    for topology in WARM_TOPOLOGIES {
        let mesh = meshes.add(warm_mesh(topology));
        for variant in WARM_VARIANTS {
            commands.spawn((
                SkinnedWarmProxy {
                    frames_left: WARM_FRAMES,
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials.add(variant.material(&overlay_image))),
                NoFrustumCulling,
            ));
        }
    }
}

pub struct FfxiMaterialPlugin;

impl Plugin for FfxiMaterialPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "directional_shadow.wesl");
        bevy::shader::load_shader_library!(app, "point_shadow.wesl");
        bevy::shader::load_shader_library!(app, "actor_reveal.wesl");
        bevy::shader::load_shader_library!(app, "stored_fog.wesl");
        embedded_asset!(app, "skinned_ffxi.wesl");
        embedded_asset!(app, "skinned_ffxi_prepass.wesl");
        app.add_plugins(MaterialPlugin::<FfxiSkinnedMaterial>::default());
        app.init_resource::<FfxiSkinRegistry>();
        app.init_resource::<FfxiSkinnedMaterialCache>();
        app.add_observer(free_skin_slot_on_remove);
        app.add_observer(free_instance_slot_on_remove);
        app.add_systems(
            PostUpdate,
            (
                remark_materials_on_buffer_growth,
                prune_ffxi_material_cache,
                warm_skinned_pipelines,
            ),
        );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<FfxiSharedBuffers>()
                .add_systems(ExtractSchedule, upload_ffxi_shared_buffers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byte_space_target::{BYTE_SPACE_SHADER_DEF, SCRATCH_FORMAT};
    use bevy::mesh::MeshVertexBufferLayouts;
    use bevy::render::render_resource::{
        ColorTargetState, CompareFunction, DepthStencilState, FragmentState, TextureFormat,
    };

    // The uniform's point arrays are an ABI contract: both shaders declare the
    // FfxiLighting mirror, so both must size the arrays at MAX_POINT_LIGHTS (WGSL
    // can't import the Rust const). The skinned shader still loops the custom
    // per-actor feed; the zone shader now lights via Bevy clustered forward, so
    // it declares the arrays (layout) but no longer loops them.
    #[test]
    fn point_light_slots_match_shader() {
        let want_array = format!("array<vec4<f32>, {MAX_POINT_LIGHTS}>");
        for (name, src) in [
            ("skinned_ffxi.wesl", include_str!("skinned_ffxi.wesl")),
            ("zone_ffxi.wesl", include_str!("zone_ffxi.wesl")),
        ] {
            assert!(
                src.contains(&want_array),
                "{name} must declare point arrays as {want_array} (MAX_POINT_LIGHTS)"
            );
        }
        assert!(
            include_str!("skinned_ffxi.wesl").contains(&format!("i < {MAX_POINT_LIGHTS}u")),
            "skinned_ffxi.wesl must loop `i < {MAX_POINT_LIGHTS}u` over the per-actor point slots"
        );
    }

    #[test]
    fn alpha_test_keeps_raw_35_and_discards_raw_34() {
        assert!(skinned_alpha_survives(68));
        assert!(skinned_alpha_survives(35));
        assert!(!skinned_alpha_survives(34));
        assert!(!skinned_alpha_survives(0));
    }

    #[test]
    fn shader_alpha_cutoff_matches_the_mask_cutoff() {
        let src = include_str!("skinned_ffxi.wesl");
        for want in [
            "const ALPHA_STAGE0_GAIN: f32 = 2.0 * (128.0 / 255.0);",
            "const ALPHA_STAGE1_GAIN: f32 = 4.0 * (128.0 / 255.0);",
            "(69.0 / 255.0) / (ALPHA_STAGE0_GAIN * ALPHA_STAGE1_GAIN)",
            "texel.a <= ALPHA_TEST_RAW_CUTOFF",
        ] {
            assert!(src.contains(want), "skinned_ffxi.wesl lacks `{want}`");
        }
        assert_eq!(SKINNED_ALPHA_REF, 69.0);
    }

    /// A per-actor slot knows its light only by world position, so the shared
    /// module must resolve the clusterable id by position match before it can
    /// sample the cube map; the skinned loop has to route every slot through
    /// it, gated by the same receive flag as the sun.
    #[test]
    fn point_slots_receive_shadows_through_the_shared_module() {
        let skinned = include_str!("skinned_ffxi.wesl");
        assert!(skinned.contains("import kuluu_render_gfx::point_shadow::point_shadow_factor;"));
        assert!(skinned.contains(
            "point_shadow_factor(p, n, skins[si].lighting.point_pos[i].xyz, frag_coord)"
        ));
        assert!(skinned.contains("if (point_shadows) {"));
        assert!(skinned.contains("shadow_scale, receive_shadows, in.clip_position.xy)"));

        let module = include_str!("point_shadow.wesl");
        assert!(module.contains("POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u"));
        assert!(module.contains("distance((*light).position_radius.xyz, light_pos)"));
        assert!(module.contains("return fetch_point_shadow(light_id, vec4<f32>(world_pos, 1.0)"));
    }

    // The storage structs are an ABI contract with both WGSL modules: same
    // struct names, same joint-array length, same read-only storage bindings.
    #[test]
    fn storage_structs_match_shader() {
        let want_joints = format!("array<mat4x4<f32>, {MAX_JOINTS}>");
        for (name, src) in [
            ("skinned_ffxi.wesl", include_str!("skinned_ffxi.wesl")),
            (
                "skinned_ffxi_prepass.wesl",
                include_str!("skinned_ffxi_prepass.wesl"),
            ),
        ] {
            assert!(
                src.contains(&want_joints),
                "{name} must declare joints as {want_joints} (MAX_JOINTS)"
            );
            assert!(
                src.contains("var<storage, read> skins: array<FfxiSkin>"),
                "{name} must bind the shared skins storage array"
            );
            assert!(
                src.contains("var<storage, read> instances: array<FfxiInstance>"),
                "{name} must bind the shared instances storage array"
            );
            assert!(
                src.contains("mesh_functions::get_tag"),
                "{name} must resolve its instance slot via MeshTag (get_tag)"
            );
        }
    }

    #[test]
    fn only_an_unblended_body_draw_can_write_an_outline_tag() {
        let marked = |blend| {
            let mut descriptor = RenderPipelineDescriptor {
                fragment: Some(FragmentState {
                    targets: vec![Some(ColorTargetState {
                        format: TextureFormat::Rgba16Float,
                        blend,
                        write_mask: ColorWrites::ALL,
                    })],
                    ..default()
                }),
                ..default()
            };
            mark_opaque_body(&mut descriptor);
            let defs = descriptor.fragment.unwrap().shader_defs;
            defs.contains(&OPAQUE_BODY_DEF.into())
        };
        assert!(marked(None));
        assert!(!marked(Some(BlendState::ALPHA_BLENDING)));
        assert!(include_str!("skinned_ffxi.wesl").contains(&format!("@if({OPAQUE_BODY_DEF})")));
    }

    /// The silhouette capture draw is unlit, untextured and opaque: a fully cut-out triangle
    /// and a body at opacity 0.5 both give coverage 1
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `silhouette_quality`).
    #[test]
    fn the_silhouette_caster_draw_is_solid_at_any_body_opacity_or_cut_out_texture() {
        let material = FfxiSkinnedMaterial::silhouette_caster();
        assert!(material.silhouette_caster);
        assert_eq!(material.alpha_mode(), AlphaMode::Opaque);
        assert!(material.base_color_texture.is_none());

        let mut descriptor = RenderPipelineDescriptor {
            fragment: Some(FragmentState::default()),
            ..default()
        };
        mark_silhouette_caster(&mut descriptor, material.bind_group_data());
        assert!(descriptor
            .vertex
            .shader_defs
            .contains(&SILHOUETTE_CASTER_DEF.into()));
        assert!(has_def(&descriptor, SILHOUETTE_CASTER_DEF));

        let src = include_str!("skinned_ffxi.wesl");
        let vertex = function_source(src, "fn silhouette_vertex(");
        assert!(vertex.contains("skins[si].joints[v.joint0]"), "{vertex}");
        for ignored in ["opacity", "base_tex", "textureSample", "discard"] {
            assert!(!vertex.contains(ignored), "{ignored}: {vertex}");
        }
        let fragment = function_source(src, "fn fragment(in: VertexOutput)");
        assert!(
            fragment.contains(&format!("@if({SILHOUETTE_CASTER_DEF})")),
            "{fragment}"
        );
        assert!(
            fragment.contains("return vec4<f32>(1.0, 1.0, 1.0, 1.0);"),
            "{fragment}"
        );
        assert!(
            fragment.contains(&format!("@if(!{SILHOUETTE_CASTER_DEF})")),
            "{fragment}"
        );
        // Only the body draw samples the texture, tests its alpha and discards.
        let body = function_source(src, "fn body_fragment(");
        assert!(body.contains("discard"), "{body}");
        let shade = function_source(src, "fn shade_body(");
        assert!(shade.contains("textureSample(base_tex"), "{shade}");
        assert!(shade.contains("kept = false"), "{shade}");
    }

    /// The source of the function that starts with `head`, up to its closing brace line.
    fn function_source<'a>(src: &'a str, head: &str) -> &'a str {
        let start = src.find(head).expect("function");
        let end = start + src[start..].find("\n}\n").expect("end");
        &src[start..end]
    }

    #[test]
    fn warm_variants_cover_every_pipeline_key_on_both_topologies() {
        let image = Handle::<Image>::default();
        let keys: Vec<_> = WARM_VARIANTS
            .iter()
            .map(|variant| variant.material(&image))
            .flat_map(|mut material| {
                let unflagged = material.bind_group_data();
                material.set_byte_space_target(true);
                [unflagged, material.bind_group_data()]
            })
            .collect();
        for (depth_only, overlay, byte_space_target) in [
            (false, false, false),
            (false, false, true),
            (true, false, false),
            (true, false, true),
            (false, true, false),
        ] {
            assert!(keys.contains(&FfxiSkinnedMaterialKey {
                depth_only,
                overlay,
                byte_space_target,
                silhouette_caster: false,
            }));
        }
        let mut layouts = MeshVertexBufferLayouts::default();
        for topology in WARM_TOPOLOGIES {
            let mesh = warm_mesh(topology);
            let layout = mesh.get_mesh_vertex_buffer_layout(&mut layouts);
            assert!(layout.0.get_layout(&skinned_vertex_attributes()).is_ok());
            assert_eq!(mesh.primitive_topology(), topology);
        }
    }

    fn main_pass_descriptor(
        format: TextureFormat,
        blend: Option<BlendState>,
    ) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            fragment: Some(FragmentState {
                targets: vec![Some(ColorTargetState {
                    format,
                    blend,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            ..default()
        }
    }

    fn has_def(descriptor: &RenderPipelineDescriptor, def: &'static str) -> bool {
        let fragment = descriptor.fragment.as_ref().unwrap();
        fragment.shader_defs.contains(&def.into())
    }

    fn colour_target(descriptor: &RenderPipelineDescriptor) -> &ColorTargetState {
        descriptor.fragment.as_ref().unwrap().targets[0]
            .as_ref()
            .unwrap()
    }

    const FLAGGED: FfxiSkinnedMaterialKey = FfxiSkinnedMaterialKey {
        depth_only: false,
        overlay: false,
        byte_space_target: true,
        silhouette_caster: false,
    };

    #[test]
    fn a_flagged_fading_draw_blends_on_the_byte_space_target() {
        let mut descriptor = main_pass_descriptor(HDR_FORMAT, Some(BlendState::ALPHA_BLENDING));
        select_fade_blend_space(
            &mut descriptor,
            FLAGGED,
            MeshPipelineKey::from_msaa_samples(1),
        );
        let target = colour_target(&descriptor);
        assert_eq!(target.format, SCRATCH_FORMAT);
        assert_eq!(
            target.blend.unwrap().color,
            BlendState::ALPHA_BLENDING.color
        );
        assert!(has_def(&descriptor, BYTE_SPACE_SHADER_DEF));
        assert!(!has_def(&descriptor, LINEAR_LIGHT_FADE_DEF));
    }

    #[test]
    fn a_flagged_depth_only_draw_joins_the_byte_space_run_and_writes_only_depth() {
        let mut descriptor = main_pass_descriptor(HDR_FORMAT, Some(BlendState::ALPHA_BLENDING));
        let key = FfxiSkinnedMaterialKey {
            depth_only: true,
            ..FLAGGED
        };
        select_fade_blend_space(&mut descriptor, key, MeshPipelineKey::from_msaa_samples(1));
        make_depth_only_main_pass(&mut descriptor);
        let target = colour_target(&descriptor);
        assert_eq!(target.format, SCRATCH_FORMAT);
        assert_eq!(target.blend, None);
        assert_eq!(target.write_mask, ColorWrites::empty());
        let depth = descriptor.depth_stencil.as_ref().unwrap();
        assert_eq!(depth.depth_write_enabled, Some(true));
    }

    #[test]
    fn a_fading_draw_in_linear_light_gets_the_approximated_alpha() {
        let unflagged = FfxiSkinnedMaterialKey::default();
        let single = MeshPipelineKey::from_msaa_samples(1);
        for (what, key, mesh_key) in [
            (
                "multisampled view",
                FLAGGED,
                MeshPipelineKey::from_msaa_samples(4),
            ),
            ("OIT view", FLAGGED, single | MeshPipelineKey::OIT_ENABLED),
            ("no byte-space runner", unflagged, single),
        ] {
            let mut descriptor = main_pass_descriptor(HDR_FORMAT, Some(BlendState::ALPHA_BLENDING));
            select_fade_blend_space(&mut descriptor, key, mesh_key);
            assert_eq!(colour_target(&descriptor).format, HDR_FORMAT, "{what}");
            assert!(has_def(&descriptor, LINEAR_LIGHT_FADE_DEF), "{what}");
            assert!(!has_def(&descriptor, BYTE_SPACE_SHADER_DEF), "{what}");
        }
    }

    /// Prepass, shadow, opaque, 8-bit and overlay draws must not change.
    #[test]
    fn draws_without_a_linear_light_fade_keep_their_pipeline() {
        let single = MeshPipelineKey::from_msaa_samples(1);
        let blended = Some(BlendState::ALPHA_BLENDING);
        let overlay = FfxiSkinnedMaterialKey {
            overlay: true,
            ..FLAGGED
        };
        for (what, format, blend, key) in [
            ("opaque body", HDR_FORMAT, None, FLAGGED),
            (
                "silhouette view",
                TextureFormat::Rgba8UnormSrgb,
                blended,
                FLAGGED,
            ),
            ("overlay", HDR_FORMAT, blended, overlay),
        ] {
            let mut descriptor = main_pass_descriptor(format, blend);
            let before = format!("{descriptor:?}");
            select_fade_blend_space(&mut descriptor, key, single);
            assert_eq!(format!("{descriptor:?}"), before, "{what}");
        }
        let mut shadow = RenderPipelineDescriptor::default();
        let before = format!("{shadow:?}");
        select_fade_blend_space(&mut shadow, FLAGGED, single);
        assert_eq!(format!("{shadow:?}"), before, "shadow pass");
    }

    /// The specializer's linear-light def is what selects the linear-light record fields.
    #[test]
    fn the_linear_light_def_draws_the_linear_light_alphas_of_the_record() {
        let src = include_str!("skinned_ffxi.wesl");
        let start = src.find("fn presented_alpha(").unwrap();
        let function = &src[start..start + src[start..].find("\n}\n").unwrap()];
        let linear = &function[function
            .find(&format!("@if({LINEAR_LIGHT_FADE_DEF})"))
            .unwrap()..];
        let block = &linear[..linear.find('}').unwrap()];
        assert!(
            block.contains("opacity = rec.linear_opacity;"),
            "{function}"
        );
        assert!(
            block.contains("gain = rec.linear_composite_gain;"),
            "{function}"
        );
        assert!(!function.contains("pow("), "{function}");
    }

    #[test]
    fn the_actor_shader_declares_both_fade_blend_spaces() {
        let src = include_str!("skinned_ffxi.wesl");
        for def in [BYTE_SPACE_SHADER_DEF, LINEAR_LIGHT_FADE_DEF] {
            assert!(src.contains(&format!("@if({def})")), "{def}");
        }
    }

    // min_size feeds both the bind-group layout validation and the GPU buffer
    // stride; a layout drift here would misindex every actor on the GPU.
    #[test]
    fn shared_buffer_layouts_are_stable() {
        assert_eq!(FfxiLightingUniform::min_size().get(), 896);
        assert_eq!(
            FfxiJointMatrices::min_size().get(),
            (MAX_JOINTS * 64) as u64
        );
        assert_eq!(FfxiSkin::min_size().get(), 9104);
        assert_eq!(FfxiInstance::min_size().get(), 144);

        assert_eq!(SKIN_STRIDE, 9104);
        assert_eq!(SKIN_JOINTS_BYTES, (MAX_JOINTS * 64) as u64);
        assert_eq!(JOINT_MATRIX_STRIDE, 64);
        assert_eq!(INSTANCE_STRIDE, 144);
    }

    fn reference_skin_bytes(reg: &FfxiSkinRegistry) -> Vec<u8> {
        let mut sb = encase::StorageBuffer::new(Vec::<u8>::new());
        sb.write(reg.skins_used()).expect("reference encode");
        sb.into_inner()
    }

    fn encoded(reg: &FfxiSkinRegistry, write: SlabWrite) -> Vec<u8> {
        let mut out = Vec::new();
        encode_skin_range(reg.skins_used(), write, &mut out);
        out
    }

    fn distinct_skins(n: u32) -> FfxiSkinRegistry {
        let mut reg = FfxiSkinRegistry::default();
        for slot in 0..n {
            assert_eq!(reg.alloc_skin(), slot);
            let skin = reg.skin_mut(slot);
            for (j, matrix) in skin.joints.matrices.iter_mut().enumerate().take(8) {
                *matrix = Mat4::from_translation(Vec3::splat(slot as f32 * 10.0 + j as f32));
            }
            skin.lighting.ambient = Vec4::splat(slot as f32);
            skin.shadow_light = Vec4::splat(slot as f32 + 0.5);
        }
        reg
    }

    fn drain_skin_plan(reg: &FfxiSkinRegistry, uploaded: &mut [SkinSlotMeta]) -> Vec<SlabWrite> {
        let mut writes = Vec::new();
        plan_skin_writes(&reg.skin_meta, uploaded, reg.skin_high_water, &mut writes);
        reg.mark_skin_extract_complete();
        writes
    }

    /// The partial encoder must reproduce the whole-slab encoder byte for
    /// byte, including for ranges that start mid-slot or straddle a slot
    /// boundary. The lighting between the joints of two slots makes a global
    /// rather than slot-relative index wrong.
    #[test]
    fn partial_encode_matches_reference_encoder() {
        let reg = distinct_skins(3);
        let want = reference_skin_bytes(&reg);
        assert_eq!(want.len() as u64, 3 * SKIN_STRIDE);

        let whole = SlabWrite {
            offset: 0,
            len: 3 * SKIN_STRIDE,
        };
        assert_eq!(encoded(&reg, whole), want);

        let joints_prefix = SlabWrite {
            offset: SKIN_STRIDE,
            len: 4 * JOINT_MATRIX_STRIDE,
        };
        assert_eq!(
            encoded(&reg, joints_prefix),
            want[joints_prefix.offset as usize
                ..(joints_prefix.offset + joints_prefix.len) as usize]
        );

        let lighting_only = SlabWrite {
            offset: SKIN_STRIDE + SKIN_JOINTS_BYTES,
            len: SKIN_STRIDE - SKIN_JOINTS_BYTES,
        };
        assert_eq!(
            encoded(&reg, lighting_only),
            want[lighting_only.offset as usize
                ..(lighting_only.offset + lighting_only.len) as usize]
        );

        let across_slots = SlabWrite {
            offset: SKIN_JOINTS_BYTES,
            len: SKIN_STRIDE,
        };
        assert_eq!(
            encoded(&reg, across_slots),
            want[across_slots.offset as usize..(across_slots.offset + across_slots.len) as usize]
        );
    }

    #[test]
    fn shorter_second_pose_preserves_dirty_joint_tail_until_extract() {
        let mut reg = distinct_skins(1);
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];
        drain_skin_plan(&reg, &mut uploaded);
        reg.set_skin_joints(0, &[Mat4::from_translation(Vec3::X); 20]);
        reg.set_skin_joints(0, &[Mat4::from_translation(Vec3::Y); 10]);
        let writes = drain_skin_plan(&reg, &mut uploaded);
        assert_eq!(
            writes,
            vec![SlabWrite {
                offset: 0,
                len: 20 * JOINT_MATRIX_STRIDE
            }]
        );
        let reference = reference_skin_bytes(&reg);
        assert_eq!(
            encoded(&reg, writes[0]),
            reference[..writes[0].len as usize]
        );
        reg.set_skin_joints(0, &[Mat4::from_translation(Vec3::Z); 10]);
        assert_eq!(
            drain_skin_plan(&reg, &mut uploaded),
            vec![SlabWrite {
                offset: 0,
                len: 10 * JOINT_MATRIX_STRIDE
            }]
        );
    }

    #[test]
    fn only_changed_slots_are_rewritten() {
        let mut reg = distinct_skins(3);
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];

        let first = drain_skin_plan(&reg, &mut uploaded);
        assert_eq!(
            first,
            (0..3)
                .map(|s| SlabWrite {
                    offset: s * SKIN_STRIDE,
                    len: SKIN_STRIDE,
                })
                .collect::<Vec<_>>()
        );

        assert!(drain_skin_plan(&reg, &mut uploaded).is_empty());

        let pose = vec![Mat4::from_translation(Vec3::X); 4];
        reg.set_skin_joints(1, &pose);
        assert_eq!(
            drain_skin_plan(&reg, &mut uploaded),
            vec![SlabWrite {
                offset: SKIN_STRIDE,
                len: 4 * JOINT_MATRIX_STRIDE,
            }]
        );
    }

    #[test]
    fn identical_pose_write_is_not_dirty() {
        let mut reg = FfxiSkinRegistry::default();
        let slot = reg.alloc_skin();
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];

        let pose = vec![Mat4::from_translation(Vec3::Y); 6];
        reg.set_skin_joints(slot, &pose);
        assert!(!drain_skin_plan(&reg, &mut uploaded).is_empty());

        reg.set_skin_joints(slot, &pose);
        assert!(
            drain_skin_plan(&reg, &mut uploaded).is_empty(),
            "an unchanged pose must not dirty the slot"
        );
    }

    /// A recycled slot re-uploads its whole record, or the joint tail above
    /// the new tenant's joint count would still read as a prior tenant's.
    #[test]
    fn reused_slot_uploads_the_full_record() {
        let mut reg = FfxiSkinRegistry::default();
        let a = reg.alloc_skin();
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];
        reg.set_skin_joints(a, &[Mat4::from_translation(Vec3::Z); 4]);
        drain_skin_plan(&reg, &mut uploaded);
        assert!(drain_skin_plan(&reg, &mut uploaded).is_empty());

        reg.free_skin(a);
        assert_eq!(reg.alloc_skin(), a);
        assert_eq!(
            drain_skin_plan(&reg, &mut uploaded),
            vec![SlabWrite {
                offset: a as u64 * SKIN_STRIDE,
                len: SKIN_STRIDE,
            }]
        );
    }

    #[test]
    fn buffer_growth_reuploads_every_live_slot() {
        let mut reg = distinct_skins(5);
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];
        drain_skin_plan(&reg, &mut uploaded);
        reg.set_skin_joints(2, &[Mat4::IDENTITY; 3]);
        drain_skin_plan(&reg, &mut uploaded);
        assert!(drain_skin_plan(&reg, &mut uploaded).is_empty());

        assert_ne!(
            reg.skin_meta[0],
            SkinSlotMeta::default(),
            "the all-zero sentinel must never match a live slot"
        );

        uploaded.clear();
        uploaded.resize(reg.skin_capacity(), SkinSlotMeta::default());
        let mut writes = drain_skin_plan(&reg, &mut uploaded);
        merge_slab_writes(&mut writes, 0);
        assert_eq!(
            writes,
            vec![SlabWrite {
                offset: 0,
                len: 5 * SKIN_STRIDE,
            }]
        );
    }

    /// The production path end to end: plan, merge at the shipped gap budget,
    /// encode. A merged range folds in clean bytes, so every write must still
    /// match the whole-slab encoder at its own offset.
    #[test]
    fn merged_plan_encodes_the_same_bytes_as_the_whole_slab() {
        let mut reg = distinct_skins(4);
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];
        drain_skin_plan(&reg, &mut uploaded);

        reg.set_skin_joints(0, &[Mat4::from_translation(Vec3::X); 120]);
        reg.set_skin_joints(1, &[Mat4::from_translation(Vec3::Y); 120]);
        reg.set_skin_joints(3, &[Mat4::from_translation(Vec3::Z); 120]);
        reg.set_skin_lighting(3, &FfxiLightingUniform::default());

        let mut writes = drain_skin_plan(&reg, &mut uploaded);
        let planned = writes.len();
        merge_slab_writes(&mut writes, SLAB_WRITE_MERGE_GAP_BYTES);
        assert_eq!(planned, 4);
        assert!(writes.len() < planned, "the fixture must exercise merging");

        let want = reference_skin_bytes(&reg);
        for write in &writes {
            assert_eq!(
                encoded(&reg, *write),
                want[write.offset as usize..(write.offset + write.len) as usize],
                "merged write {write:?} must match the whole-slab encoding"
            );
        }
    }

    #[test]
    fn merge_slab_writes_respects_the_gap_budget() {
        let mut empty: Vec<SlabWrite> = Vec::new();
        merge_slab_writes(&mut empty, SLAB_WRITE_MERGE_GAP_BYTES);
        assert!(empty.is_empty());

        let pair = vec![
            SlabWrite { offset: 0, len: 64 },
            SlabWrite {
                offset: 4160,
                len: 64,
            },
        ];

        let mut merged = pair.clone();
        merge_slab_writes(&mut merged, 4096);
        assert_eq!(
            merged,
            vec![SlabWrite {
                offset: 0,
                len: 4224,
            }]
        );

        let mut kept = pair;
        merge_slab_writes(&mut kept, 4095);
        assert_eq!(kept.len(), 2);

        let mut chain = vec![
            SlabWrite { offset: 0, len: 64 },
            SlabWrite {
                offset: 128,
                len: 64,
            },
            SlabWrite {
                offset: 256,
                len: 64,
            },
        ];
        merge_slab_writes(&mut chain, 64);
        assert_eq!(
            chain,
            vec![SlabWrite {
                offset: 0,
                len: 320,
            }]
        );
    }

    #[test]
    fn instance_flag_write_is_dirty_only_on_change() {
        let mut reg = FfxiSkinRegistry::default();
        for _ in 0..8 {
            reg.alloc_instance(FfxiInstance::default());
        }
        let mut uploaded = vec![InstanceSlotMeta::default(); reg.instance_capacity()];
        let mut writes = Vec::new();
        plan_instance_writes(
            &reg.instance_meta,
            &mut uploaded,
            reg.instance_high_water,
            &mut writes,
        );
        assert_eq!(writes.len(), 8);

        let flags = FfxiInstance::default().flags;
        writes.clear();
        reg.set_instance_lighting_flags(5, flags.y, flags.z);
        plan_instance_writes(
            &reg.instance_meta,
            &mut uploaded,
            reg.instance_high_water,
            &mut writes,
        );
        assert!(writes.is_empty(), "rewriting the same flags is not dirty");

        reg.set_instance_lighting_flags(5, 1.0, 1.0);
        plan_instance_writes(
            &reg.instance_meta,
            &mut uploaded,
            reg.instance_high_water,
            &mut writes,
        );
        assert_eq!(
            writes,
            vec![SlabWrite {
                offset: 5 * INSTANCE_STRIDE,
                len: INSTANCE_STRIDE,
            }]
        );
    }

    // CPU mirror of skinned_ffxi.wesl `faithful_lit`; `faithful_lit_mirror_matches_shader` pins it.
    fn faithful_lit(
        ambient: Vec3,
        light: Vec3,
        color: Vec3,
        ambient_from_material: bool,
        light_multiplier: f32,
        ambient_tint: Vec3,
    ) -> Vec3 {
        let ambient_material = if ambient_from_material {
            Vec3::ONE
        } else {
            color
        } * ambient_tint;
        ((ambient * light_multiplier).clamp(Vec3::ZERO, Vec3::ONE) * ambient_material
            + light * light_multiplier * color)
            .clamp(Vec3::ZERO, Vec3::ONE)
    }

    #[test]
    fn faithful_lit_mirror_matches_shader() {
        let src = include_str!("skinned_ffxi.wesl");
        assert!(src.contains(
            "let ambient_material = select(color, vec3<f32>(1.0), ambient_from_material > 0.5) * ambient_tint;"
        ));
        assert!(src.contains("return saturate(saturate(ambient * light_multiplier) * ambient_material + light * light_multiplier * color);"));
        // Both faithful paths (vertex and shadow receive) route through the helper.
        assert_eq!(src.matches("faithful_lit(\n").count(), 2);
        assert!(src.contains("instances[inst].ambient_from_material,"));
        assert!(src.contains("rec.ambient_from_material,"));
        assert!(src.contains("instances[inst].ambient_tint,"));
        assert!(src.contains("rec.ambient_tint,"));
    }

    // Reference actor draws without a vertex colour take material diffuse 0.5 and ambient
    // 1.0. Inputs are the Selbina suny 16:56 ambient and model light.
    #[test]
    fn colourless_actor_ops_light_ambient_at_full_and_diffuse_at_half() {
        let stand_in = Vec3::splat(128.0 / 255.0);
        let ambient = Vec3::new(0.443, 0.404, 0.388);
        let sun = Vec3::new(1.065, 0.935, 0.700);

        let backlit = faithful_lit(ambient, Vec3::ZERO, stand_in, true, 1.0, Vec3::ONE);
        assert!(backlit.abs_diff_eq(ambient, 1e-6), "{backlit}");

        let n_dot_l = 0.217;
        let lit = faithful_lit(ambient, sun * n_dot_l, stand_in, true, 1.0, Vec3::ONE);
        let want = ambient + sun * n_dot_l * 0.5;
        assert!(lit.abs_diff_eq(want, 2e-3), "{lit} vs {want}");

        assert_eq!(
            faithful_lit(Vec3::ONE, sun, stand_in, true, 1.0, Vec3::ONE),
            Vec3::ONE,
            "the lit colour saturates before the texture stage"
        );
    }

    #[test]
    fn vertex_coloured_ops_keep_colour_on_ambient_and_diffuse() {
        let color = Vec3::new(0.8, 0.4, 0.2);
        let ambient = Vec3::splat(0.5);
        let light = Vec3::splat(0.25);
        let lit = faithful_lit(ambient, light, color, false, 1.0, Vec3::ONE);
        assert!(lit.abs_diff_eq((ambient + light) * color, 1e-6), "{lit}");
    }

    #[test]
    fn section_gain_clamps_ambient_before_material_modulation() {
        let lit = faithful_lit(
            Vec3::splat(0.75),
            Vec3::splat(0.25),
            Vec3::splat(0.5),
            false,
            1.6,
            Vec3::ONE,
        );
        assert!(lit.abs_diff_eq(Vec3::splat(0.7), 1e-6));
    }

    #[test]
    fn instances_default_to_vertex_colour_ambient() {
        assert_eq!(FfxiInstance::default().ambient_from_material, 0.0);
        assert_eq!(FfxiInstance::default().light_multiplier, 1.0);
        assert_eq!(FfxiInstance::default().ambient_tint, Vec3::ONE);
    }

    #[test]
    fn ambient_tint_scales_only_the_ambient_term() {
        let stand_in = Vec3::splat(128.0 / 255.0);
        let ambient = Vec3::new(0.443, 0.404, 0.388);
        let sun = Vec3::new(1.065, 0.935, 0.700);
        let tint = Vec3::new(1.875, 1.0, 1.0);
        let lit = faithful_lit(ambient, sun * 0.217, stand_in, true, 1.0, tint);
        let want = ambient * tint + sun * 0.217 * 0.5;
        assert!(lit.abs_diff_eq(want, 2e-3), "{lit} vs {want}");
        assert_eq!(
            faithful_lit(ambient, Vec3::ZERO, stand_in, true, 1.0, Vec3::ZERO),
            Vec3::ZERO
        );
    }

    #[test]
    fn t_factor_half_color_is_neutral() {
        assert_eq!(t_factor_tint([0x80, 0x80, 0x80, 0x80]), Vec4::ONE);
        assert_eq!(
            t_factor_tint([0x00, 0x40, 0x80, 0xFF]),
            Vec4::new(0.0, 0.5, 1.0, 255.0 / T_FACTOR_NEUTRAL)
        );
    }

    #[test]
    fn slot_allocator_reuses_lowest_and_tracks_high_water() {
        let mut reg = FfxiSkinRegistry::default();
        let a = reg.alloc_skin();
        let b = reg.alloc_skin();
        let c = reg.alloc_skin();
        assert_eq!((a, b, c), (0, 1, 2));
        assert_eq!(reg.live_skins(), 3);

        reg.free_skin(a);
        reg.free_skin(b);
        assert_eq!(reg.live_skins(), 1);
        assert_eq!(reg.alloc_skin(), a, "lowest freed slot is reused first");
        assert_eq!(reg.alloc_skin(), b);

        reg.free_skin(c);
        reg.free_skin(b);
        reg.free_skin(a);
        assert_eq!(reg.live_skins(), 0);
        assert_eq!(
            reg.skin_high_water, 0,
            "trailing frees shrink the uploaded high-water region"
        );

        reg.free_skin(a);
        assert_eq!(reg.live_skins(), 0, "double free is a no-op");
    }

    #[test]
    fn growth_bumps_buffer_generation() {
        let mut reg = FfxiSkinRegistry::default();
        let gen0 = reg.buffer_generation();
        for _ in 0..INITIAL_SKIN_SLOTS {
            reg.alloc_skin();
        }
        assert_eq!(reg.buffer_generation(), gen0);
        reg.alloc_skin();
        assert_eq!(reg.buffer_generation(), gen0 + 1);
        assert_eq!(reg.skin_capacity(), INITIAL_SKIN_SLOTS * SLOT_GROWTH_FACTOR);

        for _ in 0..INITIAL_INSTANCE_SLOTS + 1 {
            reg.alloc_instance(FfxiInstance::default());
        }
        assert_eq!(reg.buffer_generation(), gen0 + 2);
    }

    #[test]
    fn buffer_growth_marks_every_material_variant_for_rebinding() {
        use bevy::asset::{AssetApp, AssetPlugin};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<FfxiSkinnedMaterial>()
            .init_resource::<FfxiSkinRegistry>()
            .add_systems(Update, remark_materials_on_buffer_growth);
        let handles: Vec<_> = [false, true]
            .into_iter()
            .map(|fading| {
                app.world_mut()
                    .resource_mut::<Assets<FfxiSkinnedMaterial>>()
                    .add(FfxiSkinnedMaterial {
                        base_color_texture: None,
                        reflection_texture: None,
                        fading,
                        depth_only: false,
                        overlay_texture: None,
                        scene_copy: None,
                        byte_space_target: false,
                        silhouette_caster: false,
                    })
            })
            .collect();
        app.update();
        app.world_mut()
            .resource_mut::<Messages<AssetEvent<FfxiSkinnedMaterial>>>()
            .clear();
        {
            let mut registry = app.world_mut().resource_mut::<FfxiSkinRegistry>();
            for _ in 0..=INITIAL_INSTANCE_SLOTS {
                registry.alloc_instance(FfxiInstance::default());
            }
        }
        app.update();
        let modified: std::collections::HashSet<_> = app
            .world_mut()
            .resource_mut::<Messages<AssetEvent<FfxiSkinnedMaterial>>>()
            .drain()
            .filter_map(|event| match event {
                AssetEvent::Modified { id } => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(
            modified,
            handles
                .iter()
                .map(Handle::id)
                .collect::<std::collections::HashSet<_>>()
        );
        app.update();
        assert!(app
            .world_mut()
            .resource_mut::<Messages<AssetEvent<FfxiSkinnedMaterial>>>()
            .drain()
            .all(|event| !matches!(event, AssetEvent::Modified { .. })));
    }

    #[test]
    fn the_scene_copy_variant_is_shared_per_copy_and_only_fading_draws_have_it() {
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        let (first, second) = (images.add(Image::default()), images.add(Image::default()));
        let body = BodyTextures::default();
        let a = cache.get_fading_over_scene(body.clone(), first.clone(), &mut materials);
        let again = cache.get_fading_over_scene(body.clone(), first.clone(), &mut materials);
        let other = cache.get_fading_over_scene(body, second, &mut materials);
        assert_eq!(a, again);
        assert_ne!(a, other);
        let drawn = materials.get(&a).unwrap();
        assert!(drawn.fading && !drawn.depth_only);
        assert_eq!(drawn.scene_copy.as_ref(), Some(&first));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn material_cache_dedupes_by_texture() {
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut images = Assets::<Image>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        let tex_a = images.add(Image::default());
        let tex_b = images.add(Image::default());

        let a1 = cache.get_or_create(Some(tex_a.clone()), &mut materials);
        let a2 = cache.get_or_create(Some(tex_a.clone()), &mut materials);
        let b = cache.get_or_create(Some(tex_b), &mut materials);
        let untextured1 = cache.get_or_create(None, &mut materials);
        let untextured2 = cache.get_or_create(None, &mut materials);

        assert_eq!(a1, a2, "same texture must share one material");
        assert_ne!(a1, b, "distinct textures get distinct materials");
        assert_eq!(untextured1, untextured2, "one shared untextured material");
        assert_eq!(cache.len(), 3);
        assert_eq!(materials.len(), 3);
        let fade = cache.get_for_phase(body(&tex_a, None), true, &mut materials);
        let fade_again = cache.get_for_phase(body(&tex_a, None), true, &mut materials);
        assert_ne!(fade, a1);
        assert_eq!(fade, fade_again);
        assert_eq!(materials.get(&fade).unwrap().alpha_mode(), AlphaMode::Blend);
        assert_eq!(
            materials.get(&a1).unwrap().alpha_mode(),
            AlphaMode::Mask(SKINNED_ALPHA_DISCARD)
        );
    }

    fn body(base: &Handle<Image>, reflection: Option<&Handle<Image>>) -> BodyTextures {
        BodyTextures {
            base: Some(base.clone()),
            reflection: reflection.cloned(),
        }
    }

    #[test]
    fn a_reflecting_part_has_its_own_material_and_the_same_pipeline() {
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut images = Assets::<Image>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        let base = images.add(Image::default());
        let shine = images.add(Image::default());

        let plain = cache.get_or_create(Some(base.clone()), &mut materials);
        let lit = cache.get_for_phase(body(&base, Some(&shine)), false, &mut materials);
        assert_ne!(plain, lit);
        let plain = materials.get(&plain).unwrap();
        let lit = materials.get(&lit).unwrap();
        assert_eq!(plain.reflection_texture, None);
        assert_eq!(BodyTextures::of(lit), body(&base, Some(&shine)));
        assert!(plain.bind_group_data() == lit.bind_group_data());

        let restored = cache.get_for_phase(BodyTextures::of(lit), true, &mut materials);
        assert_eq!(
            materials.get(&restored).unwrap().reflection_texture,
            Some(shine),
            "a phase change keeps the reflection"
        );
    }

    #[test]
    fn a_shadow_light_turn_reuploads_the_lighting_tail() {
        let mut reg = FfxiSkinRegistry::default();
        let slot = reg.alloc_skin();
        let mut uploaded = vec![SkinSlotMeta::default(); reg.skin_capacity()];
        drain_skin_plan(&reg, &mut uploaded);

        reg.set_skin_shadow_light(slot, Vec3::Y);
        let writes = drain_skin_plan(&reg, &mut uploaded);
        assert_eq!(
            writes,
            vec![SlabWrite {
                offset: SKIN_JOINTS_BYTES,
                len: SKIN_STRIDE - SKIN_JOINTS_BYTES,
            }]
        );
        assert_eq!(encoded(&reg, writes[0]).len() as u64, writes[0].len);

        reg.set_skin_shadow_light(slot, Vec3::new(1e-5, 1.0, 0.0));
        assert!(drain_skin_plan(&reg, &mut uploaded).is_empty());
    }

    #[test]
    fn slots_are_freed_on_despawn() {
        let mut app = App::new();
        app.init_resource::<FfxiSkinRegistry>();
        app.add_observer(free_skin_slot_on_remove);
        app.add_observer(free_instance_slot_on_remove);

        let (skin, inst) = {
            let mut reg = app.world_mut().resource_mut::<FfxiSkinRegistry>();
            (
                reg.alloc_skin(),
                reg.alloc_instance(FfxiInstance::default()),
            )
        };
        let e = app
            .world_mut()
            .spawn((FfxiSkinSlot(skin), FfxiInstanceSlot(inst)))
            .id();
        {
            let reg = app.world().resource::<FfxiSkinRegistry>();
            assert_eq!((reg.live_skins(), reg.live_instances()), (1, 1));
        }

        app.world_mut().entity_mut(e).despawn();

        let mut reg = app.world_mut().resource_mut::<FfxiSkinRegistry>();
        assert_eq!(
            (reg.live_skins(), reg.live_instances()),
            (0, 0),
            "despawn must return both slots to the registry"
        );
        assert_eq!(reg.alloc_skin(), skin, "freed slot is reusable");
    }
}
