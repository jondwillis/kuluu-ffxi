#![cfg(not(target_arch = "wasm32"))]

use std::collections::{BTreeSet, HashMap};

use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{DistanceFog, Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_phase::{sort_phase_system, ViewSortedRenderPhases};
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, CompareFunction,
    DepthBiasState, DepthStencilState, RenderPipelineDescriptor, ShaderType,
    SpecializedMeshPipelineError, StencilFaceState, StencilState, TextureFormat,
};
use bevy::render::sync_world::MainEntity;
use bevy::render::view::ExtractedView;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::shader::ShaderRef;

use ffxi_dat::particle_gen::{DrawPriority, ParticleBlend, ParticleGeneratorDef};

use crate::particle_sim::{ignores_texture_alpha, D3mDrawPath};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::element_sort::{
    constant_key_distance, constant_order_key, transparent_sort_bias,
};
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_gfx::dat_d3m::D3mBlendMode;
use kuluu_render_gfx::skinned_ffxi_material::FfxiSkinnedMaterial;

const PARTICLE_SHADER: &str = "embedded://kuluu_render_effects/ffxi_particle.wesl";

// `ffxi_particle.wesl`'s `PREMULTIPLY_*`: which premultiply the blend state this alpha mode
// resolves to expects. Bevy applies these inside `pbr_functions::premultiply_alpha`, which
// only the StandardMaterial shader calls, so a custom fragment shader owes them itself.
const PREMULTIPLY_NONE: f32 = 0.0;
const PREMULTIPLY_ADD: f32 = 1.0;
const PREMULTIPLY_MULTIPLY: f32 = 2.0;
const PREMULTIPLY_REVERSE_SUBTRACT: f32 = 3.0;

// A textured D3m at blend byte 0x42 draws SRCALPHA / ONE with BLENDOP REVSUBTRACT: the stored
// destination loses `src.rgb * src.a` per channel and clamps at zero. The Attohwa Chasm dark
// smoke `effe/dark/bm01..bm20` (mesh `dkrs`, texture `dkrsmk`) is this element
// (docs/world-render-attohwa-pit-revsubtract-layer-implement-e757-w14-20261219.json,
// darkening_layer). A textured MMB at the same byte draws the Ru'Aun Gardens warp ring
// glyphs the same way (docs/zone-immediate-generator-observations-20261222.json). An untextured
// MMB at the same byte draws the Selbina water band `scol`
// (docs/selbina-water-draw-order-implement-c399-w47-20261224.json). Bytes 0x43 and 0x62 take the
// same state by static reading
// (docs/particle-mesh-blend-word-observations-implement-084c-w583-20261225.json). Byte 0x41 keeps
// the multiply approximation.
const REVERSE_SUBTRACT_BLEND_BYTES: [u8; 3] = [0x42, 0x43, 0x62];

/// Whether an element draws with the reverse-subtract state.
pub(crate) fn d3m_reverse_subtract_blend(def: &ParticleGeneratorDef, path: D3mDrawPath) -> bool {
    matches!(
        path,
        D3mDrawPath::D3m | D3mDrawPath::Mmb | D3mDrawPath::MmbUntextured
    ) && def.blend == ParticleBlend::Subtract
        && REVERSE_SUBTRACT_BLEND_BYTES.contains(&def.blend_byte)
}

/// The reverse-subtract colour blend: `dst - src`, with the fragment premultiplying `rgb * a`.
/// The colour attachment's alpha is kept.
const REVERSE_SUBTRACT_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::ReverseSubtract,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// The darkening colour blend: `dst * (1 - a)`. The source colour, and so the fog colour, adds
/// nothing. The colour attachment's alpha is kept.
const DARKEN_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// `ffxi_particle.wesl`'s `FOG_*`: params.y selects the element's distance fog.
const FOG_OFF: f32 = 0.0;
const FOG_ZONE: f32 = 1.0;
const FOG_BLACK: f32 = 2.0;

// `ffxi_particle.wesl`'s PATH_*: which fixed-function table the element rides. The tables
// differ per mesh source (CMoD3m.cpp TSS blocks vs ZoneRenderer.cpp DoD3mDraw), not per
// generator, so the selector is a property of the resolved draw path.
const PATH_D3M_TEXTURED: f32 = 0.0;
const PATH_D3M_UNTEXTURED: f32 = 1.0;
const PATH_MMB_TEXTURED: f32 = 2.0;
const PATH_MMB_UNTEXTURED: f32 = 3.0;
pub(crate) const PATH_MMB_UNTEXTURED_ADD: f32 = 4.0;
const PATH_D3M_UNTEXTURED_ALPHA_2X: f32 = 5.0;
const PATH_D3M_TEXTURED_DEST_COLOR: f32 = 6.0;

// Forward depth bias for every particle element. Wash volumes like South Gustaberg's
// ghu1 are copies of the wall geometry drawn additively on top of it; without a bias
// they tie with the stone and depth-fight per triangle. The view depth buffer is
// reversed-Z (compare GreaterEqual), so a positive bias moves toward the camera.
const PARTICLE_FORWARD_BIAS: i32 = 1;
const PARTICLE_FORWARD_SLOPE_SCALE: f32 = 1.0;

fn particle_depth_bias() -> DepthBiasState {
    DepthBiasState {
        constant: PARTICLE_FORWARD_BIAS,
        slope_scale: PARTICLE_FORWARD_SLOPE_SCALE,
        clamp: 0.0,
    }
}

/// The near-plane shift of an element: minus its offset, or 0 when the offset does not apply.
///
/// Op 0x30 and op 0x72 write the same offset. The reference draws an element with a nonzero
/// offset through its own projection, whose near plane is the camera's minus
/// `0.03 * offset * (1 - z / 32)^3` for an element at view depth `z` up to 32 yalms. A
/// pinned-draw or low-priority-draw element keeps the camera projection. The screen position
/// does not move; a negative offset draws the element nearer than its depth, so a wall or the
/// ground just in front of it does not cut it. Beyond 32 yalms the offset has no effect, so a
/// distant lamp halo stays behind its lantern glass. Reference observation:
/// `docs/particle-depth-offset-observations-20261221.json`.
pub(crate) fn halo_depth_shift(def: &ParticleGeneratorDef) -> f32 {
    if def.draw_priority == DrawPriority::Depth {
        -def.sort_offset
    } else {
        0.0
    }
}

/// The factor that the near plane, and so every reverse-Z depth of the element, takes for
/// `shift` at view depth `view_depth`. ffxi_particle.wesl applies the same rule per vertex.
#[cfg(test)]
fn near_plane_scale(shift: f32, view_depth: f32) -> f32 {
    let fade = (1.0 - view_depth / 32.0).max(0.0);
    1.0 + 0.3 * shift * fade.powi(3)
}

impl D3mDrawPath {
    fn selector(self) -> f32 {
        match self {
            Self::D3m => PATH_D3M_TEXTURED,
            Self::D3mUntextured | Self::MmbUntextured => PATH_D3M_UNTEXTURED,
            Self::Mmb => PATH_MMB_TEXTURED,
        }
    }

    /// D3D blends the untextured MMB table's output as stored gamma bytes, and the
    /// view target is linear. An alpha-blended sheet linearises its colour before
    /// blending (kuluu-next-39d: N San d'Oria canal WT00 and fountain funs). An
    /// additive sheet linearises its alpha-weighted sum, which is exact over black
    /// (kuluu-next-fk50.34: the San d'Oria Mog House hearth glow dn00 over the
    /// brick). Subtractive sheets keep the shared table, which also runs on stored
    /// bytes.
    fn stage_selector(self, blend: D3mBlendMode) -> f32 {
        match (self, blend) {
            (Self::MmbUntextured, D3mBlendMode::Blended) => PATH_MMB_UNTEXTURED,
            (Self::MmbUntextured, D3mBlendMode::Additive) => PATH_MMB_UNTEXTURED_ADD,
            _ => self.selector(),
        }
    }
}

/// Per-element distance fog: the fixed-function fog enable and fog colour.
///
/// Reference draw logs show fog colour 0 on every fogged SRCALPHA/ONE draw, whatever the
/// element's blend byte. Additive elements therefore fog to black and fade out with distance.
/// Zone fog would instead add the horizon tint over the whole quad, black texels included.
/// Blend and Subtract elements keep the zone fog colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleFog {
    Off,
    Zone,
    Black,
}

impl ParticleFog {
    pub fn for_def(def: &ffxi_dat::particle_gen::ParticleGeneratorDef) -> Self {
        if !def.fog_enabled {
            Self::Off
        } else {
            match def.blend {
                ParticleBlend::Additive => Self::Black,
                ParticleBlend::Blend | ParticleBlend::Subtract | ParticleBlend::Darken => {
                    Self::Zone
                }
            }
        }
    }

    fn selector(self) -> f32 {
        match self {
            Self::Off => FOG_OFF,
            Self::Zone => FOG_ZONE,
            Self::Black => FOG_BLACK,
        }
    }
}

#[derive(Clone, Debug, ShaderType)]
pub struct ParticleUniform {
    pub params: Vec4,
    /// `x` is the view-ray distance that the vertex shader moves the depth toward the camera.
    pub depth: Vec4,
}

/// The specular-element layer (`particle_sim::specular`). `params.x` is zero on every other
/// element, and the shader then skips the layer.
#[derive(Clone, Debug, Default, PartialEq, ShaderType)]
pub struct ParticleSpecular {
    /// The texture-matrix rotation, column form, in the reference's camera space.
    pub rotation: Mat3,
    /// The 0x55 colour, byte / 255.
    pub tint: Vec4,
    /// x = layer on, y = view rotation follows, z = tint scaled by the element colour.
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
#[bind_group_data(FfxiParticleMaterialKey)]
pub struct FfxiParticleMaterial {
    #[uniform(0)]
    pub data: ParticleUniform,

    #[texture(1)]
    #[sampler(2)]
    pub texture: Option<Handle<Image>>,

    // Read only by a sky-pass layer (`set_sky_layer`); zero elsewhere.
    #[uniform(3)]
    sky: kuluu_render_gfx::skybox::SkyBackdrop,

    // The specular-element environment texture and its uniform (`with_specular`).
    #[texture(4)]
    #[sampler(5)]
    specular_texture: Option<Handle<Image>>,
    #[uniform(6)]
    specular: ParticleSpecular,

    pub alpha_mode: AlphaMode,
    // element_sort.rs — added to the view distance in the transparent sort.
    pub sort_bias: f32,
    // The constant key and the generator chunk offset of an element that sorts at a fixed
    // distance (element_sort::constant_order_key); it replaces `sort_bias` in the phase item.
    constant_key: Option<(f32, usize)>,
    pub depth_write: bool,
    lamp_glow: bool,
    soft_glow: bool,
    sky_layer: bool,
    // The sort bias already sits in the sky band after the canopy (`set_sky_layer`).
    sky_sorted: bool,
    // Blend byte 0x49 on a textured D3m: the fragment returns a multiplier for the destination.
    dest_color: bool,
    // d3m_reverse_subtract_blend: the blend subtracts the premultiplied source.
    reverse_subtract: bool,
    // `ParticleBlend::Darken`: the blend only scales the destination down.
    darken: bool,
    // Set only by byte_space_particles.rs while its runner is installed.
    byte_space_target: bool,
    // An element of the projected class (`ParticleGeneratorDef::zone_projected`). The other blend
    // fields of its material hold the ground blend.
    zone_projected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FfxiParticleMaterialKey {
    pub depth_write: bool,
    soft_glow: bool,
    sky_layer: bool,
    dest_color: bool,
    reverse_subtract: bool,
    darken: bool,
    byte_space_target: bool,
    zone_projected: bool,
}

impl From<&FfxiParticleMaterial> for FfxiParticleMaterialKey {
    fn from(m: &FfxiParticleMaterial) -> Self {
        Self {
            depth_write: m.depth_write,
            soft_glow: m.soft_glow,
            sky_layer: m.sky_layer,
            dest_color: m.dest_color,
            reverse_subtract: m.reverse_subtract,
            darken: m.darken,
            byte_space_target: m.byte_space_target,
            zone_projected: m.zone_projected,
        }
    }
}

/// What tells one particle pipeline from another within a view: the material key, the blend
/// family and the mesh layout. Every particle mesh is a triangle list.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ParticlePipelineVariant {
    blend: D3mBlendMode,
    key: FfxiParticleMaterialKey,
    /// Only a specular element's mesh carries normals.
    normals: bool,
}

/// The variants the warm-up proxies draw.
#[cfg(test)]
pub(crate) fn warm_pipeline_variants() -> BTreeSet<ParticlePipelineVariant> {
    let texture = Handle::default();
    WARM_VARIANTS
        .iter()
        .map(|warm| ParticlePipelineVariant::of(&warm.material(&texture), warm.normals))
        .collect()
}

/// A warm-up proxy mesh.
#[cfg(test)]
pub(crate) fn warm_proxy_mesh(normals: bool) -> Mesh {
    warm_mesh(normals)
}

#[cfg(test)]
impl ParticlePipelineVariant {
    /// The variant `material` draws once the byte-space pass has marked it.
    pub(crate) fn of(material: &FfxiParticleMaterial, normals: bool) -> Self {
        let blend = match material.alpha_mode {
            AlphaMode::Add => D3mBlendMode::Additive,
            AlphaMode::Multiply => D3mBlendMode::Subtractive,
            _ => D3mBlendMode::Blended,
        };
        let mut key = FfxiParticleMaterialKey::from(material);
        key.byte_space_target = material.byte_space_eligible();
        Self {
            blend,
            key,
            normals,
        }
    }
}

// Blend byte 0x49 sets SRCALPHA / ONE on the element. Only the textured D3m draw replaces that
// state (d3m_dest_color_blend); the other draw paths stay additive.
const ADDITIVE_BLEND_BYTE_49: u8 = 0x49;

fn def_blend_mode(def: &ParticleGeneratorDef, path: D3mDrawPath) -> D3mBlendMode {
    if def.blend_byte == ADDITIVE_BLEND_BYTE_49 && path != D3mDrawPath::D3m && !def.zone_projected {
        return D3mBlendMode::Additive;
    }
    match def.blend {
        ParticleBlend::Additive => D3mBlendMode::Additive,
        ParticleBlend::Blend | ParticleBlend::Darken => D3mBlendMode::Blended,
        ParticleBlend::Subtract => D3mBlendMode::Subtractive,
    }
}

/// Added to the sort bias of a projected element for each generator before it in its file. The
/// reference draws elements of equal depth in file order, and the elements of one effect often
/// share a centre: the Planar Rift draws the light `pou4`, then the dark `pou0` over it.
const PROJECTED_CHUNK_SORT_STEP: f32 = 1e-4;

/// Added to the sort bias for each later part of one element mesh, so the parts keep their
/// draw order.
const MESH_PART_SORT_STEP: f32 = 1e-3;

impl FfxiParticleMaterial {
    /// This material, which draws part 0 of an MMB element mesh, as the material of part
    /// `index`. That part binds its own `texture` and takes the MMB table that goes with it.
    pub(crate) fn for_mmb_part(
        &self,
        def: &ParticleGeneratorDef,
        texture: Option<Handle<Image>>,
        index: usize,
    ) -> Self {
        let path = if texture.is_some() {
            D3mDrawPath::Mmb
        } else {
            D3mDrawPath::MmbUntextured
        };
        let mut part = self.clone();
        part.data.params.z = f32::from(ignores_texture_alpha(def, path));
        part.data.params.w = path.stage_selector(def_blend_mode(def, path));
        part.texture = texture;
        part.sort_bias += index as f32 * MESH_PART_SORT_STEP;
        part
    }

    pub fn for_def(
        def: &ParticleGeneratorDef,
        texture: Option<Handle<Image>>,
        dat_offset: usize,
        path: D3mDrawPath,
    ) -> Self {
        // The ground pass of a projected element composites it, so its material takes that blend.
        // The mesh pass goes into a cleared target and is folded into the fragment.
        let blended = if def.zone_projected {
            ParticleGeneratorDef {
                blend: def.ground_blend(),
                ..*def
            }
        } else {
            *def
        };
        let mut material = Self::new(
            def_blend_mode(&blended, path),
            texture,
            ParticleFog::for_def(&blended),
            transparent_sort_bias(def, dat_offset),
            def.depth_write,
            path,
            ignores_texture_alpha(def, path),
        );
        if crate::particle_sim::is_lamp_halo_def(def) {
            // The glow sheets pin in chunk order: depth-sorted, they re-sort against each other
            // frame to frame and dance under/over one another as the camera moves.
            material.sort_bias = kuluu_render_core::element_sort::pinned_order_bias(dat_offset);
        } else {
            material.constant_key = constant_order_key(def).map(|key| (key, dat_offset));
        }
        material.data.depth.x = halo_depth_shift(def);
        if crate::particle_sim::d3m_untextured_alpha_2x(def, path) {
            material.data.params.w = PATH_D3M_UNTEXTURED_ALPHA_2X;
        }
        if crate::particle_sim::d3m_dest_color_blend(def, path) {
            material.data.params.w = PATH_D3M_TEXTURED_DEST_COLOR;
            material.dest_color = true;
        }
        if d3m_reverse_subtract_blend(def, path)
            || (def.zone_projected && blended.blend == ParticleBlend::Subtract)
        {
            material.data.params.x = PREMULTIPLY_REVERSE_SUBTRACT;
            material.reverse_subtract = true;
        }
        material.darken = blended.blend == ParticleBlend::Darken;
        material.lamp_glow = crate::particle_sim::is_lamp_glow_def(def);
        if def.zone_projected {
            material.zone_projected = true;
            material.sort_bias += def.chunk_rank as f32 * PROJECTED_CHUNK_SORT_STEP;
        }
        material
    }

    pub fn new(
        blend: D3mBlendMode,
        texture: Option<Handle<Image>>,
        fog: ParticleFog,
        sort_bias: f32,
        depth_write: bool,
        path: D3mDrawPath,
        ignore_texture_alpha: bool,
    ) -> Self {
        let alpha_mode = blend.alpha_mode();
        let premultiply = match alpha_mode {
            AlphaMode::Add => PREMULTIPLY_ADD,
            AlphaMode::Multiply => PREMULTIPLY_MULTIPLY,
            _ => PREMULTIPLY_NONE,
        };
        Self {
            data: ParticleUniform {
                params: Vec4::new(
                    premultiply,
                    fog.selector(),
                    f32::from(ignore_texture_alpha),
                    path.stage_selector(blend),
                ),
                depth: Vec4::ZERO,
            },
            texture,
            alpha_mode,
            sort_bias,
            constant_key: None,
            depth_write,
            lamp_glow: false,
            soft_glow: false,
            sky_layer: false,
            sky_sorted: false,
            dest_color: false,
            reverse_subtract: false,
            darken: false,
            byte_space_target: false,
            zone_projected: false,
            sky: default(),
            specular_texture: None,
            specular: default(),
        }
    }

    /// The constant sort key and chunk offset. A sky-pass layer has none: it sorts in the sky
    /// band.
    fn constant_key(&self) -> Option<(f32, usize)> {
        self.constant_key.filter(|_| !self.sky_sorted)
    }

    /// Adds the specular-element layer: an environment texture over the base stages.
    pub(crate) fn with_specular(
        mut self,
        layer: Option<(Handle<Image>, ParticleSpecular)>,
    ) -> Self {
        let (texture, specular) = layer.unzip();
        self.specular_texture = texture;
        self.specular = specular.unwrap_or_default();
        self
    }

    /// True when the material draws the specular-element layer.
    pub fn has_specular_layer(&self) -> bool {
        self.specular_texture.is_some()
    }

    /// Marks an element as drawn in the sky pass over `sky`. The reference draws that pass with
    /// fog disabled, whatever the element's own flag, so the far sun and moon keep their colour.
    /// An additive element also sums with the dome in gamma, as the reference's non-sRGB target
    /// does (sky_backdrop.wesl). Other blend modes keep their linear output.
    pub fn set_sky_layer(&mut self, sky: &kuluu_render_gfx::skybox::SkyBackdrop) {
        self.set_sky_layer_sorted(sky, kuluu_render_gfx::skybox::celestial_sort_bias);
    }

    /// [`Self::set_sky_layer`] for a sun or moon that draws before the canopy sheets.
    pub fn set_sky_layer_under_canopy(&mut self, sky: &kuluu_render_gfx::skybox::SkyBackdrop) {
        self.set_sky_layer_sorted(sky, kuluu_render_gfx::skybox::under_canopy_sort_bias);
    }

    fn set_sky_layer_sorted(
        &mut self,
        sky: &kuluu_render_gfx::skybox::SkyBackdrop,
        bias: fn(f32) -> f32,
    ) {
        self.data.params.y = ParticleFog::Off.selector();
        self.sky_layer = self.alpha_mode == AlphaMode::Add;
        if !self.sky_sorted {
            self.sky_sorted = true;
            self.sort_bias = bias(self.sort_bias);
        }
        self.sky = sky.clone();
    }

    /// True for an element the byte-space pass can composite on stored bytes:
    /// - A source-alpha / inverse-source-alpha element. The DESTCOLOR element at blend byte
    ///   0x49 shares the Blend alpha mode but replaces the blend state, so it keeps its
    ///   analytic linear multiplier.
    /// - A textured SRCALPHA / ONE element. In linear light, a linear texel times the
    ///   stored-byte factors adds too much over a dark scene, and the faint edge reads
    ///   wider. The Lower Jeuno street-lamp halo `sw09` measured about 1.7x the reference.
    ///   It was 66.8/51.3/21.1 over the scene against the reference 39.2/29.7/13.6.
    ///   docs/impl-lamp-w79-trial-observations-20261206.json has the crops.
    /// - An untextured SRCALPHA / ONE element. Its linear sum is exact over black, as
    ///   matched on the dn00 hearth glow, but too dark over lit stone. The West Ronfaure
    ///   gate wash `gin2` left pillar M at red 74 against the reference 96.
    ///
    /// - A textured reverse-subtract element. The reference subtracts stored bytes, so a dark
    ///   wall loses the same amount as a bright floor and can reach zero. In linear light
    ///   the same subtraction removes much less from the dark wall.
    ///
    /// - Elements of the projected class: their zone pass also adds to the stored ground. The
    ///   Stone ground puff adds about a quarter of white over lit paving, and its linear value
    ///   is nearly invisible there (kuluu-next-dwfc.18).
    ///
    /// Additive sky layers take part too. The moon halo falls on the moon disc and the sun glow on
    /// the canopy, not only on the dome; added against the dome alone, the halo left the full moon
    /// at 0.85 of the reference (docs/moon-tint-cause-implement-3417-w16-20261223.json). A view
    /// without this pass keeps the dome sum of `sky_layer_add`.
    ///
    /// The enhanced soft lamp glow keeps its own analytic additive form.
    pub fn byte_space_eligible(&self) -> bool {
        if self.reverse_subtract {
            // Only the untextured MMB path reverse-subtracts from the shared untextured table.
            return self.textured_path() || self.data.params.w == PATH_D3M_UNTEXTURED;
        }
        match self.alpha_mode {
            AlphaMode::Blend => !self.dest_color,
            AlphaMode::Add => (self.textured_path() || self.untextured_path()) && !self.soft_glow,
            _ => false,
        }
    }

    fn untextured_path(&self) -> bool {
        let path = self.data.params.w;
        path == PATH_MMB_UNTEXTURED_ADD
            || path == PATH_D3M_UNTEXTURED
            || path == PATH_D3M_UNTEXTURED_ALPHA_2X
    }

    fn textured_path(&self) -> bool {
        let path = self.data.params.w;
        self.texture.is_some() && (path == PATH_D3M_TEXTURED || path == PATH_MMB_TEXTURED)
    }

    pub(crate) fn byte_space_target(&self) -> bool {
        self.byte_space_target
    }

    /// Requests byte-space output and the byte-space colour target. Only the
    /// byte-space particle plugin calls this, and only while its runner is installed:
    /// a pipeline built with this flag cannot draw into the HDR view target.
    pub(crate) fn set_byte_space_target(&mut self, on: bool) {
        self.byte_space_target = on && self.byte_space_eligible();
    }
}

impl Material for FfxiParticleMaterial {
    // A custom @vertex stage: the per-particle factor rides the TANGENT slot (location 4),
    // which the default mesh vertex function does not forward.
    fn vertex_shader() -> ShaderRef {
        PARTICLE_SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        PARTICLE_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    fn depth_bias(&self) -> f32 {
        self.sort_bias
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // CMoElem::PrepDX sets D3DRS_CULLMODE to D3DCULL_NONE for every particle element
        // (research/XIClient/src/XIClient/source/World/Generator/Effects/CMoElem.cpp CMoElem::PrepDX).
        descriptor.primitive.cull_mode = None;
        if key.bind_group_data.sky_layer {
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment.shader_defs.push("SKY_LAYER_ADD".into());
            }
        }
        if key.bind_group_data.zone_projected {
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment.shader_defs.push("ZONE_PROJECTED".into());
            }
        }
        if key.bind_group_data.dest_color {
            // The fragment returns the destination multiplier; the alpha channel is kept.
            for target in descriptor
                .fragment
                .iter_mut()
                .flat_map(|fragment| fragment.targets.iter_mut().flatten())
            {
                target.blend = Some(BlendState {
                    color: BlendComponent {
                        src_factor: BlendFactor::Dst,
                        dst_factor: BlendFactor::Zero,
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
        if key.bind_group_data.reverse_subtract {
            for target in descriptor
                .fragment
                .iter_mut()
                .flat_map(|fragment| fragment.targets.iter_mut().flatten())
            {
                target.blend = Some(REVERSE_SUBTRACT_BLEND);
            }
        }
        if key.bind_group_data.darken {
            for target in descriptor
                .fragment
                .iter_mut()
                .flat_map(|fragment| fragment.targets.iter_mut().flatten())
            {
                target.blend = Some(DARKEN_BLEND);
            }
        }
        if key.bind_group_data.soft_glow {
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment.shader_defs.push("SOFT_LAMP_GLOW".into());
                for target in fragment.targets.iter_mut().flatten() {
                    if let Some(blend) = target.blend.as_mut() {
                        blend.color = BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::OneMinusSrc,
                            operation: BlendOperation::Add,
                        };
                    }
                }
            }
        }
        // MaterialPlugin pipelines ship no depth-stencil state, and wgpu builds a pipeline with
        // none as NO depth test at all — every additive element painted over the walls. State is
        // explicit here: compare GreaterEqual matches bevy_pbr's 3D pipeline (reversed-Z view
        // buffer), write follows the element's own bit (CMoElem.cpp CMoElem::PrepDX —
        // D3DRS_ZWRITEENABLE; a depth-writing element like Lower Jeuno's `down` sea floor writes
        // from the transparent pass Bevy otherwise keeps read-only).
        descriptor.depth_stencil = Some(DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_compare: Some(CompareFunction::GreaterEqual),
            depth_write_enabled: Some(key.bind_group_data.depth_write),
            stencil: StencilState {
                front: StencilFaceState::IGNORE,
                back: StencilFaceState::IGNORE,
                read_mask: 0,
                write_mask: 0,
            },
            bias: particle_depth_bias(),
        });
        // The soft glow replaces the colour blend. It can turn on one frame before the
        // byte-space flag clears, so it wins.
        if key.bind_group_data.byte_space_target && !key.bind_group_data.soft_glow {
            kuluu_render_gfx::byte_space_target::retarget_to_byte_space(descriptor, key.mesh_key);
        }
        Ok(())
    }
}

/// What a warmed pipeline does beyond its blend family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarmEffect {
    Plain,
    Darken,
    DestColor,
    ReverseSubtract,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WarmVariant {
    blend: D3mBlendMode,
    effect: WarmEffect,
    depth_write: bool,
    normals: bool,
    zone_projected: bool,
}

const fn warm(
    blend: D3mBlendMode,
    effect: WarmEffect,
    depth_write: bool,
    normals: bool,
) -> WarmVariant {
    WarmVariant {
        blend,
        effect,
        depth_write,
        normals,
        zone_projected: false,
    }
}

/// A variant that the zone geometry under the element draws. It writes no depth and its mesh has
/// no normals.
const fn warm_projected(blend: D3mBlendMode, effect: WarmEffect) -> WarmVariant {
    WarmVariant {
        zone_projected: true,
        ..warm(blend, effect, false, false)
    }
}

/// Every variant that the effect and zone DATs of the reference install draw, apart from the
/// sky and soft-glow layers. `pipeline_variant_census` fails when a DAT needs one more.
const WARM_VARIANTS: [WarmVariant; 22] = {
    use D3mBlendMode::{Additive, Blended, Subtractive};
    use WarmEffect::{Darken, DestColor, Plain, ReverseSubtract};
    [
        warm(Additive, Plain, false, false),
        warm(Blended, Plain, false, false),
        warm(Blended, Plain, true, false),
        warm_projected(Additive, Plain),
        warm(Blended, Plain, false, true),
        warm(Additive, Plain, false, true),
        warm(Blended, Plain, true, true),
        warm(Subtractive, ReverseSubtract, false, false),
        warm(Additive, Plain, true, false),
        warm(Additive, Plain, true, true),
        warm(Blended, Darken, false, false),
        warm(Subtractive, Plain, false, false),
        warm(Blended, DestColor, false, false),
        warm(Subtractive, Plain, false, true),
        warm(Subtractive, ReverseSubtract, false, true),
        warm(Subtractive, Plain, true, false),
        warm(Blended, Darken, false, true),
        warm(Blended, Darken, true, false),
        warm(Subtractive, ReverseSubtract, true, false),
        warm_projected(Blended, Plain),
        warm_projected(Blended, Darken),
        warm_projected(Subtractive, ReverseSubtract),
    ]
};

/// Frames between two new proxies. macOS compiles a pipeline inside the frame that first asks
/// for it, so each frame asks for one at most.
const WARM_SPACING_FRAMES: u32 = 2;

/// Frames a proxy stays, enough for its material to prepare and its pipeline to build.
const WARM_FRAMES: u32 = 90;

/// A draw of one [`WarmVariant`] with a zero-area triangle, so it covers no pixel. It exists only
/// so that the pipeline builds during zone-in and not in the frame of a first effect.
#[derive(Component)]
struct ParticleWarmProxy {
    frames_left: u32,
}

impl WarmVariant {
    fn material(self, texture: &Handle<Image>) -> FfxiParticleMaterial {
        let mut material = FfxiParticleMaterial::new(
            self.blend,
            Some(texture.clone()),
            ParticleFog::Off,
            0.0,
            self.depth_write,
            D3mDrawPath::D3m,
            false,
        );
        match self.effect {
            WarmEffect::Plain => {}
            WarmEffect::Darken => material.darken = true,
            WarmEffect::DestColor => material.dest_color = true,
            WarmEffect::ReverseSubtract => material.reverse_subtract = true,
        }
        material.zone_projected = self.zone_projected;
        material
    }
}

/// A particle element mesh whose three vertices are all zero.
fn warm_mesh(normals: bool) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3]);
    if normals {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32; 3]; 3]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[0.0f32; 4]; 3]);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
    mesh
}

/// The view whose pipelines the proxies are building, and how far they are.
#[derive(Default)]
struct WarmProgress {
    /// The camera and whether it has distance fog, which is part of the view key.
    view: Option<(Entity, bool)>,
    next: usize,
    wait: u32,
}

/// The shader, and so every particle pipeline, can build. A pipeline asked for earlier waits for
/// it, and all the waiting ones then compile in one frame.
fn particle_shader_loaded(assets: Res<AssetServer>, mut shader: Local<Handle<Shader>>) -> bool {
    if *shader == Handle::default() {
        *shader = assets.load(PARTICLE_SHADER);
    }
    assets.is_loaded_with_dependencies(&*shader)
}

/// Spawns one proxy for each [`WARM_VARIANTS`] entry, spaced by [`WARM_SPACING_FRAMES`], once an
/// actor part shows that the world is in view, and removes each after [`WARM_FRAMES`].
fn warm_particle_pipelines(
    mut commands: Commands,
    cameras: Query<(Entity, Has<DistanceFog>), With<OperatorCamera>>,
    parts: Query<(), With<MeshMaterial3d<FfxiSkinnedMaterial>>>,
    mut proxies: Query<(Entity, &mut ParticleWarmProxy)>,
    mut progress: Local<WarmProgress>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    for (entity, mut proxy) in &mut proxies {
        proxy.frames_left -= 1;
        if proxy.frames_left == 0 {
            commands.entity(entity).despawn();
        }
    }
    let Some(view) = cameras.iter().next() else {
        return;
    };
    if parts.is_empty() {
        return;
    }
    if progress.view != Some(view) {
        *progress = WarmProgress {
            view: Some(view),
            ..default()
        };
    }
    if progress.wait > 0 {
        progress.wait -= 1;
        return;
    }
    let Some(variant) = WARM_VARIANTS.get(progress.next) else {
        return;
    };
    progress.next += 1;
    progress.wait = WARM_SPACING_FRAMES - 1;
    let texture = images.add(Image::default());
    commands.spawn((
        InGameEntity,
        ParticleWarmProxy {
            frames_left: WARM_FRAMES,
        },
        Mesh3d(meshes.add(warm_mesh(variant.normals))),
        MeshMaterial3d(materials.add(variant.material(&texture))),
        Transform::IDENTITY,
        Visibility::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

pub struct FfxiParticleMaterialPlugin;

fn update_lamp_glow_blending(
    settings: Option<Res<kuluu_render_core::graphics_settings::GraphicsSettings>>,
    owners: Option<Res<kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners>>,
    mut materials: ResMut<Assets<FfxiParticleMaterial>>,
) {
    let owners =
        kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners::of(owners.as_deref());
    let enhanced = settings.is_some_and(|s| owners.point_shadows(&s));
    let changes: Vec<_> = materials
        .iter()
        .filter_map(|(id, material)| {
            let soft_glow = enhanced && material.lamp_glow;
            (material.soft_glow != soft_glow).then_some((id, soft_glow))
        })
        .collect();
    for (id, soft_glow) in changes {
        if let Some(mut material) = materials.get_mut(id) {
            material.soft_glow = soft_glow;
        }
    }
}

/// Render-world sort distances of the elements that sort at a constant key.
#[derive(Resource, Default)]
struct ConstantSortKeys(HashMap<MainEntity, f32>);

fn extract_constant_sort_keys(
    mut distances: ResMut<ConstantSortKeys>,
    draws: Extract<Query<(Entity, &MeshMaterial3d<FfxiParticleMaterial>)>>,
    materials: Extract<Res<Assets<FfxiParticleMaterial>>>,
) {
    let keyed: Vec<_> = draws
        .iter()
        .filter_map(|(entity, material)| {
            Some((entity, materials.get(&material.0)?.constant_key()?))
        })
        .collect();
    let chunks: BTreeSet<usize> = keyed.iter().map(|(_, (_, chunk))| *chunk).collect();
    let ranks: HashMap<usize, usize> = chunks.into_iter().zip(0..).collect();
    distances.0.clear();
    distances
        .0
        .extend(keyed.into_iter().map(|(entity, (key, chunk))| {
            (
                MainEntity::from(entity),
                constant_key_distance(key, ranks[&chunk]),
            )
        }));
}

/// Places each constant-key element at its distance, whatever the depth of its mesh.
fn pin_constant_sort_keys(
    distances: Res<ConstantSortKeys>,
    views: Query<&ExtractedView>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
) {
    if distances.0.is_empty() {
        return;
    }
    for view in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else {
            continue;
        };
        // The view position has a view depth of zero, which leaves the bias as the whole distance.
        let eye = view.world_from_view.translation();
        for item in phase.items.values_mut() {
            if let Some(&distance) = distances.0.get(&item.entity.1) {
                item.sorting_info = TransparentSortingInfo3d::Sorted {
                    mesh_center: eye,
                    depth_bias: distance,
                };
            }
        }
    }
}

impl Plugin for FfxiParticleMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ffxi_particle.wesl");
        kuluu_render_gfx::ffxi_zone_material::load_sky_and_fog_libraries(app);
        app.add_plugins(MaterialPlugin::<FfxiParticleMaterial>::default())
            .add_systems(
                PostUpdate,
                (
                    update_lamp_glow_blending,
                    warm_particle_pipelines
                        .run_if(particle_shader_loaded)
                        .before(crate::byte_space_particles::ByteSpaceParticleSet::Mark),
                ),
            );
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render
            .init_resource::<ConstantSortKeys>()
            .add_systems(ExtractSchedule, extract_constant_sort_keys)
            .add_systems(
                Render,
                pin_constant_sort_keys
                    .in_set(RenderSystems::PhaseSort)
                    .before(sort_phase_system::<Transparent3d>),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The San d'Oria gate lamp halos carry op 0x30 -0.4.
    #[test]
    fn a_negative_op_0x30_offset_pulls_the_halo_toward_the_camera() {
        let def = ParticleGeneratorDef {
            sort_offset: -0.4,
            ..Default::default()
        };
        assert_eq!(halo_depth_shift(&def), 0.4);
        assert_eq!(halo_depth_shift(&ParticleGeneratorDef::default()), 0.0);
    }

    // The reference near planes in docs/particle-depth-offset-observations-20261221.json, less the
    // 0.0003 that every blended draw adds, over the camera near of 0.1.
    #[test]
    fn the_near_plane_scale_matches_the_reference_draws() {
        let close = |actual: f32, expected: f32| (actual - expected).abs() < 2.0e-4;
        // A gate lamp glow (-0.4) at view depth 3.05: near 0.109185.
        assert!(close(
            near_plane_scale(0.4, 3.05),
            (0.109185 - 0.0003) / 0.1
        ));
        // Selbina lt11 (-3.0) at 15.76: near 0.112058.
        assert!(close(
            near_plane_scale(3.0, 15.76),
            (0.112058 - 0.0003) / 0.1
        ));
        // Selbina lt10 (-3.0) at 35.05: near 0.1003, no offset term past 32 yalms.
        assert_eq!(near_plane_scale(3.0, 35.05), 1.0);
    }

    // Potion kir0 and kira carry sec2 0x72 projection bias -1.0, so the torso around the star's
    // origin does not hide it.
    #[test]
    fn a_negative_projection_bias_pulls_the_element_toward_the_camera() {
        let biased = ParticleGeneratorDef {
            sort_offset: -1.0,
            projection_bias: Some([-1.0, 0.5]),
            ..Default::default()
        };
        let m = FfxiParticleMaterial::for_def(&biased, None, 0, D3mDrawPath::D3m);
        assert_eq!(m.data.depth.x, 1.0);
    }

    // The Pashhow Ethereal Junction base glow pou2 is a camera billboard at ground level with
    // op 0x30 -1.5 and no op 0x72. The shift keeps the ground from cutting its lower half. A
    // positive offset moves the near plane the other way.
    #[test]
    fn any_op_0x30_offset_moves_the_near_plane() {
        let sort_only = ParticleGeneratorDef {
            sort_offset: -1.5,
            ..Default::default()
        };
        let m = FfxiParticleMaterial::for_def(&sort_only, None, 0, D3mDrawPath::D3m);
        assert_eq!(m.data.depth.x, 1.5);
        let later = ParticleGeneratorDef {
            sort_offset: 2.0,
            ..Default::default()
        };
        let m = FfxiParticleMaterial::for_def(&later, None, 0, D3mDrawPath::D3m);
        assert_eq!(m.data.depth.x, -2.0);
        let m = FfxiParticleMaterial::for_def(
            &ParticleGeneratorDef::default(),
            None,
            0,
            D3mDrawPath::D3m,
        );
        assert_eq!(m.data.depth.x, 0.0);
    }

    // A pinned-draw or low-priority-draw element keeps the camera projection.
    #[test]
    fn a_pinned_or_low_priority_element_keeps_the_camera_near_plane() {
        for draw_priority in [DrawPriority::Pinned, DrawPriority::Low] {
            let def = ParticleGeneratorDef {
                sort_offset: -3.0,
                draw_priority,
                ..Default::default()
            };
            let m = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
            assert_eq!(m.data.depth.x, 0.0);
        }
    }

    // docs/zone-projected-ground-blend-observations-implement-084c-w577-20261225.json lists the
    // shipped pairs of mesh blend and ground word.
    #[test]
    fn a_projected_element_composites_with_its_ground_blend() {
        let material = |word, blend| {
            let def = ParticleGeneratorDef {
                zone_projected: true,
                ground_blend_word: Some(word),
                blend,
                fog_enabled: true,
                ..default()
            };
            FfxiParticleMaterial::for_def(&def, Some(default()), 0, D3mDrawPath::D3m)
        };
        for blend in [ParticleBlend::Additive, ParticleBlend::Blend] {
            let add = material(0x48, blend);
            assert_eq!(add.alpha_mode, AlphaMode::Add);
            assert_eq!(add.data.params.x, PREMULTIPLY_ADD);
            assert_eq!(add.data.params.y, FOG_BLACK);
            let alpha = material(0x44, blend);
            assert_eq!(alpha.alpha_mode, AlphaMode::Blend);
            assert_eq!(alpha.data.params.x, PREMULTIPLY_NONE);
            assert_eq!(alpha.data.params.y, FOG_ZONE);
            assert!(!alpha.darken && !alpha.reverse_subtract);
            assert!(material(0x46, blend).darken);
            for word in [0x42, 0x43] {
                let subtract = material(word, blend);
                assert!(subtract.reverse_subtract && subtract.byte_space_eligible());
                assert_eq!(subtract.data.params.x, PREMULTIPLY_REVERSE_SUBTRACT);
            }
            for word in [0x42, 0x43, 0x44, 0x46, 0x48, 0x8068] {
                let key = FfxiParticleMaterialKey::from(&material(word, blend));
                assert!(key.zone_projected, "{word:#x}");
            }
        }
        let plain = ParticleGeneratorDef {
            ground_blend_word: Some(0x44),
            ..default()
        };
        let plain = FfxiParticleMaterial::for_def(&plain, None, 0, D3mDrawPath::D3m);
        assert_eq!(plain.alpha_mode, AlphaMode::Add);
        assert!(!plain.zone_projected);
    }

    #[test]
    fn projected_elements_of_one_centre_draw_in_file_order() {
        let bias = |zone_projected, chunk_rank| {
            let def = ParticleGeneratorDef {
                zone_projected,
                chunk_rank,
                ..default()
            };
            FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m).sort_bias
        };
        // Bevy draws the smallest sort distance first.
        assert!(bias(true, 3) < bias(true, 4));
        assert_eq!(bias(false, 3), bias(false, 4));
    }

    #[test]
    fn sky_layers_drop_fog_and_only_additive_ones_blend_in_gamma() {
        let sky = kuluu_render_gfx::skybox::SkyBackdrop {
            colors: [Vec4::splat(0.5); 8],
            ..default()
        };
        let layer = |blend| {
            let mut material = FfxiParticleMaterial::new(
                blend,
                None,
                ParticleFog::Zone,
                0.0,
                false,
                D3mDrawPath::MmbUntextured,
                false,
            );
            material.set_sky_layer(&sky);
            assert_eq!(material.data.params.y, FOG_OFF);
            (
                FfxiParticleMaterialKey::from(&material).sky_layer,
                material.sky,
            )
        };
        assert_eq!(layer(D3mBlendMode::Additive), (true, sky.clone()));
        assert!(!layer(D3mBlendMode::Blended).0);
        assert!(!layer(D3mBlendMode::Subtractive).0);
    }

    /// The moon halo adds to the stored disc behind it.
    #[test]
    fn an_additive_sky_layer_composites_on_stored_bytes() {
        let mut halo = FfxiParticleMaterial::new(
            D3mBlendMode::Additive,
            Some(Handle::default()),
            ParticleFog::Off,
            0.0,
            false,
            D3mDrawPath::D3m,
            false,
        );
        halo.set_sky_layer(&kuluu_render_gfx::skybox::SkyBackdrop::default());
        halo.set_byte_space_target(true);
        assert!(halo.byte_space_target());
    }

    // Bibiki Bay's sun1 authors op 0x30 offset 20000, a bias near -19342 that sorted the glow
    // behind the canopy sheets. In the sky pass it sorts after them, once however often the
    // layer is re-marked.
    #[test]
    fn a_celestial_sky_layer_sorts_after_the_cloud_canopy() {
        use kuluu_render_gfx::skybox::{SKY_SORT_DEPTH_CLOUDS, SKY_SORT_DEPTH_FOGGED_CLOUDS};
        let mut material = FfxiParticleMaterial::new(
            D3mBlendMode::Additive,
            None,
            ParticleFog::Off,
            -19342.643,
            false,
            D3mDrawPath::MmbUntextured,
            false,
        );
        let sky = kuluu_render_gfx::skybox::SkyBackdrop::default();
        material.set_sky_layer(&sky);
        let once = material.sort_bias;
        material.set_sky_layer(&sky);
        assert_eq!(material.sort_bias, once);
        // The glow centre is at most one sun distance ahead of the camera.
        let nearest_rank = once - 1000.0;
        assert!(nearest_rank > SKY_SORT_DEPTH_CLOUDS);
        assert!(nearest_rank > SKY_SORT_DEPTH_FOGGED_CLOUDS);
    }

    #[test]
    fn enhanced_glow_tracks_settings_and_new_materials() {
        use kuluu_render_core::graphics_settings::{DynamicLights, GraphicsSettings};

        let mut app = App::new();
        app.init_resource::<Assets<FfxiParticleMaterial>>()
            .init_resource::<GraphicsSettings>()
            .insert_resource(kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners::all())
            .add_systems(Update, update_lamp_glow_blending);
        let make_material = |lamp_glow| {
            let mut material = FfxiParticleMaterial::new(
                D3mBlendMode::Additive,
                None,
                ParticleFog::Off,
                0.0,
                false,
                D3mDrawPath::D3m,
                false,
            );
            material.lamp_glow = lamp_glow;
            material
        };
        let (lamp, effect) = {
            let mut materials = app
                .world_mut()
                .resource_mut::<Assets<FfxiParticleMaterial>>();
            (
                materials.add(make_material(true)),
                materials.add(make_material(false)),
            )
        };
        for mode in [
            DynamicLights::Enhanced,
            DynamicLights::Vanilla,
            DynamicLights::Off,
        ] {
            app.world_mut()
                .resource_mut::<GraphicsSettings>()
                .dynamic_lights = mode;
            let new_lamp = app
                .world_mut()
                .resource_mut::<Assets<FfxiParticleMaterial>>()
                .add(make_material(true));
            app.update();
            let materials = app.world().resource::<Assets<FfxiParticleMaterial>>();
            for handle in [&lamp, &new_lamp] {
                assert_eq!(
                    materials.get(handle).unwrap().soft_glow,
                    mode.point_shadows_enabled()
                );
            }
            assert!(!materials.get(&effect).unwrap().soft_glow);
        }
    }

    // The enhanced soft glow replaces the colour blend, so it stays off the byte-space
    // target. The reference lamp glow keeps SRCALPHA / ONE and composites on stored bytes.
    #[test]
    fn the_soft_lamp_glow_stays_off_the_byte_space_target() {
        let mut lamp = FfxiParticleMaterial::new(
            D3mBlendMode::Additive,
            Some(Handle::default()),
            ParticleFog::Off,
            0.0,
            false,
            D3mDrawPath::D3m,
            false,
        );
        lamp.lamp_glow = true;
        assert!(lamp.byte_space_eligible());
        lamp.soft_glow = true;
        assert!(!lamp.byte_space_eligible());
        lamp.set_byte_space_target(true);
        assert!(!lamp.byte_space_target());
    }

    // Bevy resolves Add and Premultiplied to one BlendState and distinguishes them only by
    // what the fragment shader emits, so the premultiply selector has to track alpha_mode.
    #[test]
    fn premultiply_selector_tracks_the_blend_mode() {
        let sel = |b| {
            FfxiParticleMaterial::new(
                b,
                None,
                ParticleFog::Zone,
                0.0,
                false,
                D3mDrawPath::D3m,
                false,
            )
            .data
            .params
            .x
        };
        assert_eq!(sel(D3mBlendMode::Additive), PREMULTIPLY_ADD);
        assert_eq!(sel(D3mBlendMode::Subtractive), PREMULTIPLY_MULTIPLY);
        assert_eq!(sel(D3mBlendMode::Blended), PREMULTIPLY_NONE);
    }

    #[test]
    fn fog_selector_follows_the_render_state_and_blend_mode() {
        let fog = |blend, blend_byte, fog_enabled| {
            ParticleFog::for_def(&ParticleGeneratorDef {
                blend,
                blend_byte,
                fog_enabled,
                ..Default::default()
            })
        };
        assert_eq!(fog(ParticleBlend::Additive, 0x00, true), ParticleFog::Black);
        assert_eq!(fog(ParticleBlend::Additive, 0x48, true), ParticleFog::Black);
        assert_eq!(fog(ParticleBlend::Blend, 0x00, true), ParticleFog::Zone);
        assert_eq!(fog(ParticleBlend::Blend, 0x48, true), ParticleFog::Zone);
        assert_eq!(fog(ParticleBlend::Subtract, 0x00, true), ParticleFog::Zone);
        for blend in [
            ParticleBlend::Additive,
            ParticleBlend::Blend,
            ParticleBlend::Subtract,
        ] {
            assert_eq!(fog(blend, 0x00, false), ParticleFog::Off);
            assert_eq!(fog(blend, 0x48, false), ParticleFog::Off);
        }
        let sel = |f: ParticleFog| {
            FfxiParticleMaterial::new(
                D3mBlendMode::Blended,
                None,
                f,
                0.0,
                false,
                D3mDrawPath::D3m,
                false,
            )
            .data
            .params
            .y
        };
        assert_eq!(sel(ParticleFog::Off), FOG_OFF);
        assert_eq!(sel(ParticleFog::Zone), FOG_ZONE);
        assert_eq!(sel(ParticleFog::Black), FOG_BLACK);
    }

    #[test]
    fn textured_d3m_at_blend_49_multiplies_the_destination() {
        let mut def = ParticleGeneratorDef {
            blend: ParticleBlend::Blend,
            blend_byte: 0x49,
            ..Default::default()
        };
        let m = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
        assert_eq!(m.data.params.w, PATH_D3M_TEXTURED_DEST_COLOR);
        assert!(FfxiParticleMaterialKey::from(&m).dest_color);
        let mmb = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::Mmb);
        assert_eq!(mmb.data.params.w, PATH_MMB_TEXTURED);
        assert!(!FfxiParticleMaterialKey::from(&mmb).dest_color);
        def.blend_byte = 0x44;
        let plain = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
        assert_eq!(plain.data.params.w, PATH_D3M_TEXTURED);
        assert!(!FfxiParticleMaterialKey::from(&plain).dest_color);
    }

    #[test]
    fn textured_d3m_and_mmb_at_blend_42_reverse_subtract_the_premultiplied_source() {
        let mut def = ParticleGeneratorDef {
            blend: ParticleBlend::Subtract,
            blend_byte: 0x42,
            fog_enabled: true,
            ..Default::default()
        };
        let m = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
        assert!(FfxiParticleMaterialKey::from(&m).reverse_subtract);
        assert_eq!(m.data.params.x, PREMULTIPLY_REVERSE_SUBTRACT);
        assert_eq!(m.data.params.w, PATH_D3M_TEXTURED);
        assert_eq!(m.data.params.y, FOG_ZONE);
        assert_eq!(
            REVERSE_SUBTRACT_BLEND.color.operation,
            BlendOperation::ReverseSubtract
        );
        let mmb = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::Mmb);
        assert!(FfxiParticleMaterialKey::from(&mmb).reverse_subtract);
        assert_eq!(mmb.data.params.x, PREMULTIPLY_REVERSE_SUBTRACT);
        def.blend_byte = 0x41;
        let other = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
        assert!(!FfxiParticleMaterialKey::from(&other).reverse_subtract);
        assert_eq!(other.data.params.x, PREMULTIPLY_MULTIPLY);
    }

    #[test]
    fn blend_byte_49_is_additive_off_the_textured_d3m_path() {
        let def = ParticleGeneratorDef {
            blend: ParticleBlend::Blend,
            blend_byte: 0x49,
            ..Default::default()
        };
        let material = |path| FfxiParticleMaterial::for_def(&def, None, 0, path);
        assert_eq!(material(D3mDrawPath::Mmb).alpha_mode, AlphaMode::Add);
        assert_eq!(material(D3mDrawPath::D3m).alpha_mode, AlphaMode::Blend);
    }

    #[test]
    fn untextured_mmb_at_blend_42_reverse_subtracts_the_premultiplied_source() {
        let material = |blend_byte| {
            FfxiParticleMaterial::for_def(
                &ParticleGeneratorDef {
                    blend: ParticleBlend::Subtract,
                    blend_byte,
                    ..Default::default()
                },
                None,
                0,
                D3mDrawPath::MmbUntextured,
            )
        };
        let band = material(0x42);
        assert!(FfxiParticleMaterialKey::from(&band).reverse_subtract);
        assert_eq!(band.data.params.x, PREMULTIPLY_REVERSE_SUBTRACT);
        assert_eq!(band.data.params.w, PATH_D3M_UNTEXTURED);
        assert!(band.byte_space_eligible());
        for listed_byte in [0x43, 0x62] {
            let listed = material(listed_byte);
            assert!(FfxiParticleMaterialKey::from(&listed).reverse_subtract);
        }
        for other_byte in [0x00, 0x41] {
            let other = material(other_byte);
            assert!(!FfxiParticleMaterialKey::from(&other).reverse_subtract);
            assert_eq!(other.data.params.x, PREMULTIPLY_MULTIPLY);
            assert!(!other.byte_space_eligible());
        }
    }

    #[test]
    fn for_def_carries_blend_fog_sort_and_depth_write() {
        let def = ParticleGeneratorDef {
            blend: ParticleBlend::Blend,
            fog_enabled: true,
            draw_priority: ffxi_dat::particle_gen::DrawPriority::Low,
            depth_write: true,
            ..Default::default()
        };
        let m = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
        assert_eq!(m.alpha_mode, D3mBlendMode::Blended.alpha_mode());
        assert_eq!(m.data.params.y, FOG_ZONE);
        assert_eq!(m.sort_bias, transparent_sort_bias(&def, 0));
        assert!(m.depth_write);
        assert!(FfxiParticleMaterialKey::from(&m).depth_write);
    }

    /// Blended and additive untextured MMB sheets select their own tables; the untextured
    /// D3m table keeps the shared selector. The shader linearises every untextured result.
    #[test]
    fn untextured_mmb_blended_and_additive_linearise() {
        let mut def = ParticleGeneratorDef {
            blend: ParticleBlend::Blend,
            ..Default::default()
        };
        let selector = |def: &ParticleGeneratorDef, path| {
            FfxiParticleMaterial::for_def(def, None, 0, path)
                .data
                .params
                .w
        };
        assert_eq!(
            selector(&def, D3mDrawPath::MmbUntextured),
            PATH_MMB_UNTEXTURED
        );
        assert_eq!(
            selector(&def, D3mDrawPath::D3mUntextured),
            PATH_D3M_UNTEXTURED
        );
        def.blend = ParticleBlend::Additive;
        assert_eq!(
            selector(&def, D3mDrawPath::MmbUntextured),
            PATH_MMB_UNTEXTURED_ADD
        );
        assert_eq!(
            selector(&def, D3mDrawPath::D3mUntextured),
            PATH_D3M_UNTEXTURED
        );
        assert_eq!(selector(&def, D3mDrawPath::Mmb), PATH_MMB_TEXTURED);
        def.blend = ParticleBlend::Subtract;
        assert_eq!(
            selector(&def, D3mDrawPath::MmbUntextured),
            PATH_D3M_UNTEXTURED
        );
        def.blend = ParticleBlend::Blend;
        def.blend_byte = 0x44;
        assert_eq!(
            selector(&def, D3mDrawPath::D3mUntextured),
            PATH_D3M_UNTEXTURED_ALPHA_2X
        );
        assert_eq!(
            selector(&def, D3mDrawPath::MmbUntextured),
            PATH_MMB_UNTEXTURED
        );
        assert_eq!(selector(&def, D3mDrawPath::D3m), PATH_D3M_TEXTURED);
    }

    #[test]
    fn lamp_sprite_keeps_authored_stage_selection() {
        let mut def = ParticleGeneratorDef {
            mesh_kind: ffxi_dat::particle_gen::ParticleMeshKind::SpriteSheet,
            blend: ParticleBlend::Additive,
            init_color: [0.0; 4],
            ..Default::default()
        };
        *def.tod_color_driven.last_mut().unwrap() = true;
        assert!(crate::particle_sim::is_lamp_halo_def(&def));
        for ignore_texture_alpha in [false, true] {
            def.ignore_texture_alpha = ignore_texture_alpha;
            let material = FfxiParticleMaterial::for_def(&def, None, 0, D3mDrawPath::D3m);
            assert_eq!(material.data.params.w, PATH_D3M_TEXTURED);
            assert_eq!(material.data.params.z, f32::from(ignore_texture_alpha));
        }
    }

    #[test]
    fn alpha_mode_matches_the_d3m_blend_mode() {
        for blend in [
            D3mBlendMode::Additive,
            D3mBlendMode::Blended,
            D3mBlendMode::Subtractive,
        ] {
            assert_eq!(
                FfxiParticleMaterial::new(
                    blend,
                    None,
                    ParticleFog::Zone,
                    0.0,
                    false,
                    D3mDrawPath::D3m,
                    false
                )
                .alpha_mode,
                blend.alpha_mode()
            );
        }
    }

    #[test]
    fn particle_elements_bias_toward_the_camera() {
        let bias = particle_depth_bias();
        assert!(bias.constant > 0);
        assert!(bias.slope_scale > 0.0);
        assert_eq!(bias.clamp, 0.0);
    }

    // The `wesl` compiler flattens a block decorated with `@if` into its enclosing scope,
    // so a `let` in that block collides with a same-named `let` beside it once the
    // feature is on. The pipeline then fails to build only for that shader-def variant.
    // This check applies one feature set the way `wesl` does: a false `@if` drops its
    // item, and a true one merges its block into the parent. It then requires unique names.
    fn wesl_tokens(src: &str) -> Vec<String> {
        let code: String = src
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        let mut tokens = Vec::new();
        let mut word = String::new();
        for c in code.chars().chain(std::iter::once(' ')) {
            if c.is_alphanumeric() || c == '_' {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            if (c == '&' || c == '|') && tokens.last().is_some_and(|t| t == &c.to_string()) {
                tokens.last_mut().unwrap().push(c);
            } else if !c.is_whitespace() {
                tokens.push(c.to_string());
            }
        }
        tokens
    }

    // Evaluates an `@if` condition of identifiers, `!`, `&&`, `||` and parentheses.
    fn wesl_condition(tokens: &[String], at: &mut usize, features: &[&str]) -> bool {
        let mut value = wesl_conjunction(tokens, at, features);
        while tokens.get(*at).is_some_and(|t| t == "||") {
            *at += 1;
            value |= wesl_conjunction(tokens, at, features);
        }
        value
    }

    fn wesl_conjunction(tokens: &[String], at: &mut usize, features: &[&str]) -> bool {
        let mut value = wesl_unary(tokens, at, features);
        while tokens.get(*at).is_some_and(|t| t == "&&") {
            *at += 1;
            value &= wesl_unary(tokens, at, features);
        }
        value
    }

    fn wesl_unary(tokens: &[String], at: &mut usize, features: &[&str]) -> bool {
        let token = tokens[*at].as_str();
        *at += 1;
        match token {
            "!" => !wesl_unary(tokens, at, features),
            "(" => {
                let value = wesl_condition(tokens, at, features);
                *at += 1;
                value
            }
            "true" => true,
            "false" => false,
            name => features.contains(&name),
        }
    }

    // Skips one item: a statement or declaration through its `;`, a struct member through
    // its `,`, or a function or block through its closing brace.
    fn wesl_skip_item(tokens: &[String], mut at: usize) -> usize {
        let mut braces = 0usize;
        let mut parens = 0usize;
        while at < tokens.len() {
            match tokens[at].as_str() {
                "(" => parens += 1,
                ")" => parens -= 1,
                "{" => braces += 1,
                "}" if braces == 0 => return at,
                "}" => {
                    braces -= 1;
                    if braces == 0 {
                        return at + 1;
                    }
                }
                ";" | "," if braces == 0 && parens == 0 => return at + 1,
                _ => {}
            }
            at += 1;
        }
        at
    }

    fn flattened_scope_redefinitions(src: &str, features: &[&str]) -> Vec<String> {
        let tokens = wesl_tokens(src);
        let mut scopes: Vec<usize> = Vec::new();
        let mut names: Vec<Vec<&str>> = Vec::new();
        let mut parens = 0usize;
        let mut flatten_next = false;
        let mut found = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let flatten = std::mem::take(&mut flatten_next);
            match tokens[i].as_str() {
                "@" if tokens.get(i + 1).is_some_and(|t| t == "if") => {
                    let mut at = i + 2;
                    if wesl_condition(&tokens, &mut at, features) {
                        flatten_next = true;
                        i = at;
                    } else {
                        i = wesl_skip_item(&tokens, at);
                    }
                    continue;
                }
                "(" => parens += 1,
                ")" => parens = parens.saturating_sub(1),
                "{" => match scopes.last() {
                    Some(&parent) if flatten => scopes.push(parent),
                    _ => {
                        names.push(Vec::new());
                        scopes.push(names.len() - 1);
                    }
                },
                "}" => {
                    scopes.pop();
                }
                "let" | "var" | "const" if parens == 0 && !scopes.is_empty() => {
                    let mut j = i + 1;
                    if tokens.get(j).is_some_and(|t| t == "<") {
                        while j < tokens.len() && tokens[j] != ">" {
                            j += 1;
                        }
                        j += 1;
                    }
                    if let Some(name) = tokens.get(j) {
                        let scope = &mut names[*scopes.last().unwrap()];
                        if scope.contains(&name.as_str()) {
                            found.push(name.clone());
                        }
                        scope.push(name);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        found
    }

    #[test]
    fn feature_gated_blocks_declare_no_name_twice() {
        for (name, src) in [
            ("ffxi_particle.wesl", include_str!("ffxi_particle.wesl")),
            (
                "zone_ffxi.wesl",
                include_str!("../../kuluu-render-gfx/src/zone_ffxi.wesl"),
            ),
            (
                "zone_ffxi_prepass.wesl",
                include_str!("../../kuluu-render-gfx/src/zone_ffxi_prepass.wesl"),
            ),
            (
                "skinned_ffxi.wesl",
                include_str!("../../kuluu-render-gfx/src/skinned_ffxi.wesl"),
            ),
            (
                "skinned_ffxi_prepass.wesl",
                include_str!("../../kuluu-render-gfx/src/skinned_ffxi_prepass.wesl"),
            ),
            (
                "nameplate_final.wesl",
                include_str!("../../kuluu-render-world/src/nameplate_final.wesl"),
            ),
            (
                "lens_flare.wesl",
                include_str!("../../kuluu-render-world/src/lens_flare.wesl"),
            ),
        ] {
            let tokens = wesl_tokens(src);
            let mut defs: Vec<&str> = Vec::new();
            for (i, token) in tokens.iter().enumerate() {
                let gated = tokens.get(i + 1).is_some_and(|t| t == "if") && token == "@";
                if !gated {
                    continue;
                }
                let mut depth = 0;
                for t in &tokens[i + 2..] {
                    match t.as_str() {
                        "(" => depth += 1,
                        ")" => depth -= 1,
                        "!" | "&&" | "||" | "true" | "false" => {}
                        def if !defs.contains(&def) => defs.push(def),
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            assert!(defs.len() <= 8, "{name} has {} shader defs", defs.len());
            for mask in 0u32..1 << defs.len() {
                let on: Vec<&str> = (0..defs.len())
                    .filter(|bit| mask & (1 << bit) != 0)
                    .map(|bit| defs[bit])
                    .collect();
                assert_eq!(
                    flattened_scope_redefinitions(src, &on),
                    Vec::<String>::new(),
                    "{name} with shader defs {on:?} declares these names twice"
                );
            }
        }
    }

    #[test]
    fn the_scope_check_follows_the_feature_set() {
        let src = "fn f() {\n    @if(A)\n    {\n        let t = 1;\n    }\n    var t = 2;\n    @if(!A) let u = 1;\n    @if(A && B) let u = 2;\n    if (x) { let v = 1; }\n    let v = 2;\n}\n";
        assert_eq!(
            flattened_scope_redefinitions(src, &[]),
            Vec::<String>::new()
        );
        assert_eq!(
            flattened_scope_redefinitions(src, &["A"]),
            vec!["t".to_string()]
        );
        assert_eq!(
            flattened_scope_redefinitions(src, &["B"]),
            Vec::<String>::new()
        );
        assert_eq!(
            flattened_scope_redefinitions(src, &["A", "B"]),
            vec!["t".to_string()]
        );
    }

    fn warm_test_app() -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<FfxiParticleMaterial>>()
            .add_systems(Update, warm_particle_pipelines);
        app.world_mut().spawn(OperatorCamera);
        app.world_mut()
            .spawn(MeshMaterial3d::<FfxiSkinnedMaterial>(Handle::default()));
        app
    }

    #[test]
    fn warm_proxies_arrive_one_at_a_time_and_then_go_away() {
        let mut app = warm_test_app();
        let mut proxies = app.world_mut().query::<(Entity, &ParticleWarmProxy)>();
        let mut seen = std::collections::HashSet::new();
        let mut last_spawn = None;
        let spawn_frames = WARM_VARIANTS.len() as u32 * WARM_SPACING_FRAMES;
        for frame in 0..spawn_frames + WARM_FRAMES {
            app.update();
            let fresh: Vec<_> = proxies
                .iter(app.world())
                .map(|(entity, _)| entity)
                .filter(|entity| !seen.contains(entity))
                .collect();
            assert!(fresh.len() <= 1, "frame {frame} spawned {}", fresh.len());
            if let Some(&entity) = fresh.first() {
                assert!(last_spawn.is_none_or(|last| frame - last >= WARM_SPACING_FRAMES));
                last_spawn = Some(frame);
                seen.insert(entity);
            }
        }
        assert_eq!(seen.len(), WARM_VARIANTS.len());
        assert_eq!(proxies.iter(app.world()).count(), 0);
    }

    #[test]
    fn no_proxy_spawns_before_an_actor_part_is_in_view() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<FfxiParticleMaterial>>()
            .add_systems(Update, warm_particle_pipelines);
        app.world_mut().spawn(OperatorCamera);
        app.update();
        let mut proxies = app.world_mut().query::<&ParticleWarmProxy>();
        assert_eq!(proxies.iter(app.world()).count(), 0);
    }

    #[test]
    fn each_warm_variant_is_a_distinct_pipeline() {
        let texture = Handle::default();
        let variants: BTreeSet<_> = WARM_VARIANTS
            .iter()
            .map(|warm| ParticlePipelineVariant::of(&warm.material(&texture), warm.normals))
            .collect();
        assert_eq!(variants.len(), WARM_VARIANTS.len());
    }
}
