//! Cache of retail menu UI-element sprites, keyed by (group-name, index).
//! Backed by ffxi_dat::ui_element; mirrors the item/status icon caches
//! (hud/item_dat_root.rs, hud/status_ribbon.rs).

mod alpha;
mod layered;
mod prepared;
pub use alpha::UiAlphaMaterial;
pub use layered::UiLayeredAdditiveMaterial;
pub use prepared::{
    load_corner_rgba, tint_loaded_rgba, PreparedUiBindingsContext, PreparedUiContext,
    PreparedUiElement, PreparedUiMaterial, PreparedUiQuad, PreparedUiSampling,
    PreparedUiTextureSource,
};

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, Extent3d,
    RenderPipelineDescriptor, TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{UiMaterial, UiMaterialKey, UiMaterialPlugin};
use ffxi_dat::ui_element::{
    crop_sprite, find_texture, find_ui_element_group, ui_sprite, UiQuadBlend, UiSprite,
    UI_SHEET_FILE_ID,
};
use ffxi_dat::DatRoot;

// The four "static resource" menu UI DATs. XIM hardcodes their ROM paths
// (research/xim/src/jsMain/kotlin/xim/poc/UiResourceManager.kt UiResourceManager uiDats — ROM/0/13, ROM/119/51,
// ROM/280/15, ROM/324/95); these are those paths reverse-mapped through
// VTABLE/FTABLE to file ids, the version-stable handle, so an install whose
// patch level shuffles the physical ROM layout still resolves. The
// day-of-week orbs and weather element icons live in id 39542 (ROM/119/51).
pub const UI_DAT_FILE_IDS: [u32; 4] = [13, UI_SHEET_FILE_ID, 39551, 39560];

pub fn read_ui_dats(root: &DatRoot) -> Vec<(u32, Vec<u8>)> {
    UI_DAT_FILE_IDS
        .into_iter()
        .filter_map(|id| {
            let loc = root.resolve(id).ok()?;
            let bytes = std::fs::read(loc.path_under(root)).ok()?;
            Some((id, bytes))
        })
        .collect()
}

const FRAMES_JP: &str = "menu    frames  ";
const FRAMES_US: &str = "menu    framesus";

// research/XIClient/src/XIClient/source/UI/UIManager.cpp UIManager::InitDraw.
const UI_ALPHA_MODULATE_2X: f32 = 2.0;

/// An absent root defers loading without caching lookup failures.
/// Replace the Arc when install, build, or overlay identity changes, including replacements at the same path.
#[derive(Resource, Default, Clone)]
pub struct UiElementDatRoot(pub Option<Arc<DatRoot>>);

#[derive(Resource, Default)]
pub struct UiElementAtlas {
    source: Option<Arc<DatRoot>>,
    dats: Vec<Arc<Vec<u8>>>,
    loaded: bool,
    unavailable: bool,
    sprites: HashMap<(String, usize), Option<Handle<Image>>>,
    elements: HashMap<(String, usize), Option<Vec<UiElementQuad>>>,
    regions: HashMap<(String, [u16; 4], u32), Option<Handle<Image>>>,
    prepared: HashMap<(String, usize), Option<Vec<PreparedUiQuad>>>,
    prepared_textures: HashMap<String, Option<Handle<Image>>>,
    prepared_context_elements:
        HashMap<(PreparedUiContext, String, usize), Option<Vec<PreparedUiQuad>>>,
    prepared_context_textures: HashMap<(PreparedUiContext, String), Option<Handle<Image>>>,
    prepared_supplemental_dats: HashMap<u32, Option<Arc<Vec<u8>>>>,
    prepared_bindings_elements:
        HashMap<(PreparedUiBindingsContext, String, usize), Option<Vec<PreparedUiQuad>>>,
    // Element lookup identity preserves own-file precedence when static texture names collide.
    prepared_bindings_textures:
        HashMap<(PreparedUiBindingsContext, String, usize, String), Option<Handle<Image>>>,
    /// Every lookup the atlas received, kept so tests can audit which HUD roles read client art.
    #[cfg(any(test, feature = "test-support"))]
    pub accesses: Vec<AtlasAccess>,
}

/// One atlas lookup: the element group or texture name, with the texture filter when given.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasAccess {
    pub name: String,
    pub texture: Option<String>,
}

#[derive(Clone)]
pub struct UiElementQuad {
    pub image: Handle<Image>,
    pub rect: Rect,
    pub color: Color,
    /// The shape's blend bytes. An `Opaque` quad's image already has alpha 0
    /// or 255, so an ordinary `ImageNode` draws it.
    pub blend: UiQuadBlend,
    /// Clockwise turn of a quad whose corners are not axis-aligned; `rect`
    /// is then the unturned quad around its centre. Spawn it with
    /// [`UiElementQuad::transform`].
    pub rotation: Rot2,
}

impl UiElementQuad {
    pub fn additive(&self) -> bool {
        self.blend == UiQuadBlend::SourceAlphaAdditive
    }

    pub fn transform(&self) -> UiTransform {
        UiTransform {
            rotation: self.rotation,
            ..default()
        }
    }
}

/// Layout of a shape quad from its corners (top-left, top-right,
/// bottom-left, bottom-right). Axis-aligned quads keep their bounds; a turned
/// quad, such as the `anc_equi` cursor arrow, keeps its edge lengths and
/// turns about its centre.
fn quad_layout(points: [Vec2; 4]) -> (Rect, Rot2) {
    let (u, v) = (points[1] - points[0], points[2] - points[0]);
    if u.y == 0.0 && v.x == 0.0 {
        let min = points
            .into_iter()
            .fold(Vec2::splat(f32::INFINITY), Vec2::min);
        let max = points
            .into_iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
        return (Rect::from_corners(min, max), Rot2::IDENTITY);
    }
    let centre = points.into_iter().sum::<Vec2>() / 4.0;
    (
        Rect::from_center_size(centre, Vec2::new(u.length(), v.length())),
        Rot2::radians(u.y.atan2(u.x)),
    )
}

/// A shape quad added over the frame: destination plus texel times colour,
/// scaled by alpha. Shape blend bytes `01 00 02 01` (destination factor 2,
/// which XIClient's MenuShapeFormat.h names `Zero`) render this way in the
/// reference: Trade cells over the blue frame read as lavender, and the
/// rose gil field as pink (kuluu-next-zdd.14, 2026-11-01 measurements).
/// The reference adds gamma-encoded values; the shader reproduces that over
/// the menu window body (kuluu-next-swr).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct UiAdditiveMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
    /// Gamma-encoded mean body behind the quad. The chrome owner sets it
    /// from the window's fill at the quad's height.
    #[uniform(3)]
    pub body: Vec4,
}

/// Mean reference menu body under the Trade cells, gamma-encoded: bright and
/// dark scanline rows averaged.
pub const ADDITIVE_BODY: Vec4 = Vec4::new(24.0 / 255.0, 21.0 / 255.0, 56.0 / 255.0, 1.0);

impl UiAdditiveMaterial {
    pub fn for_quad(quad: &UiElementQuad) -> Self {
        Self {
            color: quad.color.into(),
            texture: quad.image.clone(),
            body: ADDITIVE_BODY,
        }
    }
}

impl UiMaterial for UiAdditiveMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_ui/ui_additive.wesl".into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _key: UiMaterialKey<Self>) {
        specialize_additive(descriptor);
    }
}

fn specialize_additive(descriptor: &mut RenderPipelineDescriptor) {
    let Some(fragment) = descriptor.fragment.as_mut() else {
        return;
    };
    for target in fragment.targets.iter_mut().flatten() {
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

impl UiElementAtlas {
    #[cfg(any(test, feature = "test-support"))]
    fn record_access(&mut self, name: &str, texture: Option<&str>) {
        self.accesses.push(AtlasAccess {
            name: name.to_string(),
            texture: texture.map(str::to_string),
        });
    }

    pub fn ensure_element(
        &mut self,
        group: &str,
        index: usize,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<UiElementQuad>> {
        self.load_element(group, index, None, false, dat_root, images)
    }

    /// Only the element's quads drawn from `texture`. Some elements also
    /// carry a window quad whose texture no UI DAT holds; the reference
    /// draws `menu    comwin` bars without it.
    pub fn ensure_element_texture(
        &mut self,
        group: &str,
        index: usize,
        texture: &str,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<UiElementQuad>> {
        self.load_element(group, index, Some(texture), false, dat_root, images)
    }

    /// Bake the element's corner modulation into cached sprites, preserving
    /// gradients when the resulting quads stretch with their containers.
    pub fn ensure_element_texture_gradient(
        &mut self,
        group: &str,
        index: usize,
        texture: &str,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<UiElementQuad>> {
        self.load_element(group, index, Some(texture), true, dat_root, images)
    }

    /// Preserve alpha-test-only quads: discard zero alpha and draw surviving
    /// texels opaquely, after applying the element's corner modulation.
    pub fn ensure_element_texture_cutout(
        &mut self,
        group: &str,
        index: usize,
        texture: &str,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<UiElementQuad>> {
        self.sync_source(dat_root);
        let key = (format!("{group}/{texture}/cutout"), index);
        if let Some(slot) = self.elements.get(&key) {
            return slot.clone();
        }
        dat_root.0.as_ref()?;
        let quads = self
            .ensure_element_texture_gradient(group, index, texture, dat_root, images)
            .and_then(|mut quads| {
                for quad in &mut quads {
                    let mut image = images.get(&quad.image)?.clone();
                    opaque_nonzero_alpha(&mut image);
                    quad.image = images.add(image);
                }
                Some(quads)
            });
        self.elements.insert(key, quads.clone());
        quads
    }

    fn load_element(
        &mut self,
        group: &str,
        index: usize,
        texture: Option<&str>,
        gradient: bool,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<UiElementQuad>> {
        #[cfg(any(test, feature = "test-support"))]
        self.record_access(group, texture);
        self.sync_source(dat_root);
        let mut key = match texture {
            Some(texture) => (format!("{group}/{texture}"), index),
            None => (group.to_string(), index),
        };
        if gradient {
            key.0.push_str("/gradient");
        }
        if let Some(slot) = self.elements.get(&key) {
            return slot.clone();
        }
        dat_root.0.as_ref()?;
        let dats = self.ensure_dats(dat_root);
        let quads = dats.iter().find_map(|bytes| {
            let resource = find_ui_element_group(bytes, group)?;
            resource
                .elements
                .get(index)?
                .components
                .iter()
                .filter(|component| texture.is_none_or(|t| component.texture_ref == t))
                .map(|component| {
                    // An element may name a texture stored in another UI DAT
                    // ("menu    keytops3" in 39542 draws "menu    ustats" from 13).
                    let texture = find_texture(bytes, &component.texture_ref)
                        .or_else(|| {
                            dats.iter()
                                .find_map(|other| find_texture(other, &component.texture_ref))
                        })?
                        .into_stored();
                    let mut sprite = crop_sprite(
                        &texture,
                        component.uv_offset_x,
                        component.uv_offset_y,
                        component.uv_width,
                        component.uv_height,
                        component.flip_mode,
                    )?;
                    let blend = component.blend().unwrap_or(UiQuadBlend::SourceAlphaOver);
                    let mut color = crate::nameplate_color::quad_color(component.colors[0]);
                    if gradient {
                        modulate_corner_gradient(&mut sprite, component.colors);
                        color = Color::WHITE;
                    } else {
                        modulate_ui_alpha(&mut sprite, color.alpha());
                        color.set_alpha(1.0);
                    }
                    if blend == UiQuadBlend::Opaque {
                        make_opaque(&mut sprite);
                        color.set_alpha(1.0);
                    }
                    let (rect, rotation) = quad_layout(
                        component
                            .positions
                            .map(|(x, y)| Vec2::new(f32::from(x), f32::from(y))),
                    );
                    Some(UiElementQuad {
                        image: upload_sprite(sprite, images),
                        rect,
                        color,
                        blend,
                        rotation,
                    })
                })
                .collect::<Option<Vec<_>>>()
        });
        self.elements.insert(key, quads.clone());
        quads
    }

    /// A texel rectangle `[x, y, width, height]` of a UI DAT texture, for
    /// quads the reference builds from a texture without a stored element.
    /// DXT alpha is modulated by `vertex_alpha` as element quads are.
    /// The result of an earlier [`Self::ensure_texture_region`] for the same
    /// region, or `None` when it must still decode. Per-frame callers that hold
    /// `ResMut<Assets<Image>>` check this first, so a cached frame leaves the
    /// image assets unmarked.
    pub fn cached_texture_region(
        &mut self,
        texture: &str,
        region: [u16; 4],
        vertex_alpha: f32,
        dat_root: &UiElementDatRoot,
    ) -> Option<Option<Handle<Image>>> {
        self.sync_source(dat_root);
        self.regions
            .get(&(texture.to_string(), region, vertex_alpha.to_bits()))
            .cloned()
    }

    pub fn ensure_texture_region(
        &mut self,
        texture: &str,
        region: [u16; 4],
        vertex_alpha: f32,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        #[cfg(any(test, feature = "test-support"))]
        self.record_access(texture, None);
        if let Some(slot) = self.cached_texture_region(texture, region, vertex_alpha, dat_root) {
            return slot;
        }
        let key = (texture.to_string(), region, vertex_alpha.to_bits());
        dat_root.0.as_ref()?;
        let [x, y, w, h] = region;
        let handle = self
            .ensure_dats(dat_root)
            .iter()
            .find_map(|bytes| find_texture(bytes, texture))
            .and_then(|decoded| {
                let mut sprite = crop_sprite(&decoded.into_stored(), x, y, w, h, 0)?;
                modulate_ui_alpha(&mut sprite, vertex_alpha);
                Some(upload_sprite(sprite, images))
            });
        self.regions.insert(key, handle.clone());
        handle
    }

    pub fn ensure(
        &mut self,
        group: &str,
        index: usize,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        #[cfg(any(test, feature = "test-support"))]
        self.record_access(group, None);
        self.sync_source(dat_root);
        let key = (group.to_string(), index);
        if let Some(slot) = self.sprites.get(&key) {
            return slot.clone();
        }
        dat_root.0.as_ref()?;
        let handle = self
            .ensure_dats(dat_root)
            .iter()
            .find_map(|bytes| resolve_sprite(bytes, group, index))
            .map(|sprite| upload_sprite(sprite, images));
        self.sprites.insert(key, handle.clone());
        handle
    }

    fn ensure_dats(&mut self, dat_root: &UiElementDatRoot) -> &[Arc<Vec<u8>>] {
        self.sync_source(dat_root);
        if self.loaded || self.unavailable {
            return &self.dats;
        }
        let Some(root) = dat_root.0.as_ref() else {
            return &self.dats;
        };
        self.dats = read_ui_dats(root)
            .into_iter()
            .map(|(_, bytes)| Arc::new(bytes))
            .collect();
        self.loaded = true;
        self.unavailable = self.dats.is_empty();
        &self.dats
    }

    fn sync_source(&mut self, root: &UiElementDatRoot) {
        let unchanged = match (self.source.as_ref(), root.0.as_ref()) {
            (None, None) => true,
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        };
        if unchanged {
            return;
        }
        self.source = root.0.clone();
        self.dats.clear();
        self.loaded = false;
        self.unavailable = false;
        self.sprites.clear();
        self.elements.clear();
        self.regions.clear();
        self.prepared.clear();
        self.prepared_textures.clear();
        self.prepared_context_elements.clear();
        self.prepared_context_textures.clear();
        self.prepared_supplemental_dats.clear();
        self.prepared_bindings_elements.clear();
        self.prepared_bindings_textures.clear();
    }
}

fn opaque_nonzero_alpha(image: &mut Image) {
    if let Some(data) = image.data.as_mut() {
        for pixel in data.as_chunks_mut::<4>().0 {
            if pixel[3] != 0 {
                pixel[3] = u8::MAX;
            }
        }
    }
}

fn modulate_corner_gradient(sprite: &mut UiSprite, colors: [[u8; 4]; 4]) {
    let corners = colors.map(|raw| {
        let c = crate::nameplate_color::quad_color(raw).to_srgba();
        Vec4::new(c.red, c.green, c.blue, c.alpha)
    });
    for (index, pixel) in sprite.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (index as u32 % sprite.width) as f32 / sprite.width.saturating_sub(1).max(1) as f32;
        let y =
            (index as u32 / sprite.width) as f32 / sprite.height.saturating_sub(1).max(1) as f32;
        let mut color = corners[0]
            .lerp(corners[1], x)
            .lerp(corners[2].lerp(corners[3], x), y);
        color.w *= UI_ALPHA_MODULATE_2X;
        for (channel, factor) in pixel.iter_mut().zip(color.to_array()) {
            *channel = (f32::from(*channel) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// The game draws UI quads with alpha MODULATE2X (texture x diffuse x 2;
/// reference draw log, kuluu-next-754). The sprite holds stored texel alpha for
/// every format, as the reference uploads it (kuluu-next-y6mp.2), so the 2x is
/// applied here. Clamp after modulation so partially transparent vertices
/// retain bright texels.
fn modulate_ui_alpha(sprite: &mut UiSprite, vertex_alpha: f32) {
    for pixel in sprite.rgba.as_chunks_mut::<4>().0 {
        pixel[3] = (f32::from(pixel[3]) * vertex_alpha * UI_ALPHA_MODULATE_2X)
            .round()
            .min(f32::from(u8::MAX)) as u8;
    }
}

// The US sheet names the group "menu    framesus" (measured on KNOWN_CLIENTS
// horizonxi-2023 and retail-2026-09); research/xim UiResourceManager.kt
// register aliases the JP "menu    frames  ".
fn resolve_sprite(bytes: &[u8], group: &str, index: usize) -> Option<UiSprite> {
    ui_sprite(bytes, group, index).or_else(|| {
        if group == FRAMES_JP {
            ui_sprite(bytes, FRAMES_US, index)
        } else {
            None
        }
    })
}

fn upload_sprite(sprite: UiSprite, images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: sprite.width,
            height: sprite.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        sprite.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    images.add(image)
}

/// Composites each run of flush, non-overlapping quads that share a colour
/// and blend into one image. Laid out separately, pieces that meet on a
/// fractional physical pixel round apart and leave a 1 px seam; the
/// reference draws the 8-piece `numctrl` gil field as one smooth bar
/// (kuluu-next-zdd.14). Quads scaled from their source stay separate.
pub fn merge_flush_quads(
    quads: Vec<UiElementQuad>,
    images: &mut Assets<Image>,
) -> Vec<UiElementQuad> {
    let unscaled = |q: &UiElementQuad| {
        images
            .get(&q.image)
            .is_some_and(|image| image.data.is_some() && image.size().as_vec2() == q.rect.size())
    };
    let mut runs: Vec<Vec<UiElementQuad>> = Vec::new();
    for quad in quads {
        let joins = runs.last().is_some_and(|run| {
            let last = &run[0];
            unscaled(&quad)
                && unscaled(last)
                && last.color == quad.color
                && last.blend == quad.blend
                && last.rotation == Rot2::IDENTITY
                && quad.rotation == Rot2::IDENTITY
                && run.iter().all(|q| q.rect.intersect(quad.rect).is_empty())
        });
        match runs.last_mut() {
            Some(run) if joins => run.push(quad),
            _ => runs.push(vec![quad]),
        }
    }
    runs.into_iter()
        .map(|run| {
            if run.len() == 1 {
                return run.into_iter().next().expect("one quad");
            }
            let bounds = run.iter().fold(run[0].rect, |b, q| b.union(q.rect));
            let (width, height) = (bounds.width() as u32, bounds.height() as u32);
            let mut rgba = vec![0u8; (width * height * 4) as usize];
            for quad in &run {
                let image = images.get(&quad.image).expect("checked above");
                let data = image.data.as_ref().expect("checked above");
                let (w, h) = (quad.rect.width() as usize, quad.rect.height() as usize);
                let (ox, oy) = (
                    (quad.rect.min.x - bounds.min.x) as usize,
                    (quad.rect.min.y - bounds.min.y) as usize,
                );
                for y in 0..h {
                    let src = &data[y * w * 4..(y + 1) * w * 4];
                    let at = ((oy + y) * width as usize + ox) * 4;
                    rgba[at..at + w * 4].copy_from_slice(src);
                }
            }
            UiElementQuad {
                image: upload_sprite(
                    UiSprite {
                        width,
                        height,
                        rgba,
                    },
                    images,
                ),
                rect: bounds,
                color: run[0].color,
                blend: run[0].blend,
                rotation: Rot2::IDENTITY,
            }
        })
        .collect()
}

/// Discard texels the alpha test discards and write the others opaque: the UI
/// pass tests alpha greater than zero (docs/combat-vitals-observations.json).
fn make_opaque(sprite: &mut UiSprite) {
    for pixel in sprite.rgba.as_chunks_mut::<4>().0 {
        pixel[3] = if pixel[3] == 0 { 0 } else { u8::MAX };
    }
}

/// Marks an `ImageNode` whose quad needs a blend an `ImageNode` cannot draw.
/// [`UiElementAtlasPlugin`] swaps it for a [`UiBlendMaterial`], so consumers
/// need no material store of their own.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiBlendedQuad(UiQuadBlend);

impl UiBlendedQuad {
    pub fn of(blend: UiQuadBlend) -> Option<Self> {
        matches!(
            blend,
            UiQuadBlend::SourceAlphaReverseSubtract | UiQuadBlend::SourceAlphaReplace
        )
        .then_some(Self(blend))
    }
}

/// Reverse subtract (`destination - source * alpha`) or replace
/// (`source * alpha`) of one shape quad. Like [`UiAdditiveMaterial`] it forms
/// the reference's gamma-space result against the menu body.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
#[bind_group_data(UiBlendKey)]
pub struct UiBlendMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
    #[uniform(3)]
    pub body: Vec4,
    /// A nonzero `x` selects the replace equation. A full vector, because WebGL2 refuses a
    /// uniform binding whose size is not a multiple of 16 bytes.
    #[uniform(4)]
    pub replace: UVec4,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiBlendKey {
    replace: bool,
}

impl From<&UiBlendMaterial> for UiBlendKey {
    fn from(material: &UiBlendMaterial) -> Self {
        Self {
            replace: material.replace.x != 0,
        }
    }
}

impl UiMaterial for UiBlendMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_ui/ui_blend.wesl".into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, key: UiMaterialKey<Self>) {
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return;
        };
        let (dst_factor, operation) = if key.bind_group_data.replace {
            (BlendFactor::Zero, BlendOperation::Add)
        } else {
            (BlendFactor::One, BlendOperation::ReverseSubtract)
        };
        for target in fragment.targets.iter_mut().flatten() {
            target.blend = Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor,
                    operation,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            });
        }
    }
}

fn draw_blended_quads(
    mut commands: Commands,
    materials: Option<ResMut<Assets<UiBlendMaterial>>>,
    quads: Query<(Entity, &UiBlendedQuad, &ImageNode), Added<UiBlendedQuad>>,
) {
    let Some(mut materials) = materials else {
        return;
    };
    for (entity, blend, image) in &quads {
        let material = materials.add(UiBlendMaterial {
            color: image.color.into(),
            texture: image.image.clone(),
            body: ADDITIVE_BODY,
            replace: UVec4::new(
                u32::from(blend.0 == UiQuadBlend::SourceAlphaReplace),
                0,
                0,
                0,
            ),
        });
        commands
            .entity(entity)
            .remove::<ImageNode>()
            .insert(MaterialNode(material));
    }
}

/// Spawns an element's quads as absolute children: additive ones through
/// [`UiAdditiveMaterial`], the rest as tinted `ImageNode`s, marked with
/// [`UiBlendedQuad`] where the blend needs a material.
pub fn spawn_element_quads(
    parent: &mut ChildSpawnerCommands,
    quads: Vec<UiElementQuad>,
    mut additive: Option<&mut Assets<UiAdditiveMaterial>>,
) {
    for quad in quads {
        let node = (
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(quad.rect.min.x),
                top: Val::Px(quad.rect.min.y),
                width: Val::Px(quad.rect.width()),
                height: Val::Px(quad.rect.height()),
                ..default()
            },
            quad.transform(),
        );
        match additive.as_deref_mut() {
            Some(materials) if quad.additive() => {
                let material = materials.add(UiAdditiveMaterial::for_quad(&quad));
                parent.spawn((node, MaterialNode(material)));
            }
            _ => {
                let blend = UiBlendedQuad::of(quad.blend);
                let mut drawn = parent.spawn((
                    node,
                    ImageNode {
                        color: quad.color,
                        ..ImageNode::new(quad.image)
                    },
                ));
                if let Some(blend) = blend {
                    drawn.insert(blend);
                }
            }
        }
    }
}

pub struct UiElementAtlasPlugin;

impl Plugin for UiElementAtlasPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ui_additive.wesl");
        embedded_asset!(app, "ui_layered_additive.wesl");
        embedded_asset!(app, "ui_alpha.wesl");
        embedded_asset!(app, "ui_blend.wesl");
        app.add_systems(
            PostUpdate,
            draw_blended_quads.before(bevy::ui::UiSystems::Layout),
        );
        app.init_resource::<UiElementDatRoot>()
            .init_resource::<UiElementAtlas>();
        if !app.is_plugin_added::<UiMaterialPlugin<UiAlphaMaterial>>() {
            app.add_plugins(UiMaterialPlugin::<UiAlphaMaterial>::default());
        }
        if !app.is_plugin_added::<UiMaterialPlugin<UiBlendMaterial>>() {
            app.add_plugins(UiMaterialPlugin::<UiBlendMaterial>::default());
        }
        if !app.is_plugin_added::<UiMaterialPlugin<UiAdditiveMaterial>>() {
            app.add_plugins(UiMaterialPlugin::<UiAdditiveMaterial>::default());
        }
        if !app.is_plugin_added::<UiMaterialPlugin<UiLayeredAdditiveMaterial>>() {
            app.add_plugins(UiMaterialPlugin::<UiLayeredAdditiveMaterial>::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::texture::{DecodedTexture, TexFormat};

    const TEST_GROUP: &str = "test    element ";
    const TEST_TEXTURE: &str = "test    texture ";
    const TEST_REGION: [u16; 4] = [0, 0, 1, 1];

    struct SyntheticRoot(std::path::PathBuf);

    impl SyntheticRoot {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-ui-atlas-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
            std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
            Self(path)
        }

        fn open(&self) -> Arc<DatRoot> {
            Arc::new(DatRoot::open(&self.0).unwrap().with_overlays(Vec::new()))
        }
    }

    impl Drop for SyntheticRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn seeded_atlas(
        source: Arc<DatRoot>,
        images: &mut Assets<Image>,
    ) -> (UiElementAtlas, Handle<Image>) {
        let handle = images.add(Image::default());
        let quad = UiElementQuad {
            image: handle.clone(),
            rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            color: Color::WHITE,
            blend: UiQuadBlend::SourceAlphaOver,
            rotation: Rot2::IDENTITY,
        };
        let mut elements = HashMap::new();
        for key in [
            TEST_GROUP.to_string(),
            format!("{TEST_GROUP}/{TEST_TEXTURE}"),
            format!("{TEST_GROUP}/{TEST_TEXTURE}/gradient"),
            format!("{TEST_GROUP}/{TEST_TEXTURE}/cutout"),
            format!("{TEST_GROUP}/emission/{TEST_TEXTURE}"),
        ] {
            elements.insert((key, 0), Some(vec![quad.clone()]));
        }
        (
            UiElementAtlas {
                source: Some(source),
                dats: vec![Arc::new(b"synthetic cached DAT".to_vec())],
                loaded: true,
                unavailable: false,
                sprites: HashMap::from([((TEST_GROUP.to_string(), 0), Some(handle.clone()))]),
                elements,
                regions: HashMap::from([(
                    (TEST_TEXTURE.to_string(), TEST_REGION, 1.0_f32.to_bits()),
                    Some(handle.clone()),
                )]),
                prepared: HashMap::new(),
                prepared_textures: HashMap::new(),
                prepared_context_elements: HashMap::new(),
                prepared_context_textures: HashMap::new(),
                prepared_supplemental_dats: HashMap::new(),
                prepared_bindings_elements: HashMap::new(),
                prepared_bindings_textures: HashMap::new(),
                accesses: Vec::new(),
            },
            handle,
        )
    }

    fn lookup(
        family: usize,
        atlas: &mut UiElementAtlas,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let first = |quads: Vec<UiElementQuad>| quads.first().map(|quad| quad.image.clone());
        match family {
            0 => atlas.ensure(TEST_GROUP, 0, root, images),
            1 => atlas
                .ensure_element(TEST_GROUP, 0, root, images)
                .and_then(first),
            2 => atlas
                .ensure_element_texture(TEST_GROUP, 0, TEST_TEXTURE, root, images)
                .and_then(first),
            3 => atlas
                .ensure_element_texture_gradient(TEST_GROUP, 0, TEST_TEXTURE, root, images)
                .and_then(first),
            4 => atlas
                .ensure_element_texture_cutout(TEST_GROUP, 0, TEST_TEXTURE, root, images)
                .and_then(first),
            5 => atlas.ensure_texture_region(TEST_TEXTURE, TEST_REGION, 1.0, root, images),
            6 => atlas
                .ensure_additive_emission(TEST_GROUP, 0, &[TEST_TEXTURE], root, images)
                .and_then(first),
            _ => unreachable!(),
        }
    }

    #[test]
    fn every_lookup_family_rejects_seeded_art_after_source_removal() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let mut images = Assets::<Image>::default();
        for family in 0..7 {
            let (mut atlas, _) = seeded_atlas(source.clone(), &mut images);
            assert!(lookup(family, &mut atlas, &UiElementDatRoot(None), &mut images).is_none());
            assert!(atlas.source.is_none());
            assert!(
                atlas.dats.is_empty()
                    && atlas.sprites.is_empty()
                    && atlas.elements.is_empty()
                    && atlas.regions.is_empty()
            );
            assert!(!atlas.loaded && !atlas.unavailable);
        }
    }

    #[test]
    fn same_arc_preserves_all_lookup_families_and_loaded_dats() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let root = UiElementDatRoot(Some(source.clone()));
        let mut images = Assets::<Image>::default();
        let (mut atlas, handle) = seeded_atlas(source, &mut images);
        let dat = atlas.dats[0].clone();
        for family in 0..7 {
            assert_eq!(
                lookup(family, &mut atlas, &root, &mut images),
                Some(handle.clone())
            );
        }
        assert!(Arc::ptr_eq(&atlas.ensure_dats(&root)[0], &dat));
        assert_eq!(images.len(), 1);
        assert_eq!(
            (
                atlas.sprites.len(),
                atlas.elements.len(),
                atlas.regions.len()
            ),
            (1, 5, 1)
        );
    }

    #[test]
    fn every_lookup_family_invalidates_art_on_new_arc_at_the_same_path() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let replacement = fixture.open();
        let root = UiElementDatRoot(Some(replacement.clone()));
        let mut images = Assets::<Image>::default();
        for family in 0..7 {
            let (mut atlas, _) = seeded_atlas(source.clone(), &mut images);
            assert!(lookup(family, &mut atlas, &root, &mut images).is_none());
            assert!(Arc::ptr_eq(atlas.source.as_ref().unwrap(), &replacement));
            assert!(atlas.dats.is_empty());
            assert!(atlas.loaded && atlas.unavailable);
            assert!(atlas.sprites.values().all(Option::is_none));
            assert!(atlas.elements.values().all(Option::is_none));
            assert!(atlas.regions.values().all(Option::is_none));
        }
    }

    #[test]
    fn dat_loading_also_invalidates_before_loaded_or_unavailable_latches() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let mut images = Assets::<Image>::default();
        let (mut atlas, _) = seeded_atlas(source.clone(), &mut images);
        assert!(atlas.ensure_dats(&UiElementDatRoot(None)).is_empty());
        assert!(!atlas.loaded && !atlas.unavailable);
        let mut atlas = UiElementAtlas {
            source: Some(source.clone()),
            unavailable: true,
            ..Default::default()
        };
        assert!(atlas
            .ensure_dats(&UiElementDatRoot(Some(source)))
            .is_empty());
        assert!(!atlas.loaded && atlas.unavailable);
        assert!(atlas
            .ensure_dats(&UiElementDatRoot(Some(fixture.open())))
            .is_empty());
        assert!(atlas.loaded && atlas.unavailable);
    }

    #[test]
    fn cutout_keeps_transparency_and_black_ink_without_partial_blending() {
        let mut image = Image::new(
            Extent3d {
                width: 4,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![0, 0, 0, 0, 0, 0, 0, 1, 80, 20, 20, 128, 255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        opaque_nonzero_alpha(&mut image);
        assert_eq!(
            image.data.unwrap(),
            [0, 0, 0, 0, 0, 0, 0, 255, 80, 20, 20, 255, 255, 255, 255, 255]
        );
    }

    fn solid(images: &mut Assets<Image>, rect: Rect, value: u8, color: Color) -> UiElementQuad {
        let (w, h) = (rect.width() as u32, rect.height() as u32);
        UiElementQuad {
            image: upload_sprite(
                UiSprite {
                    width: w,
                    height: h,
                    rgba: vec![value; (w * h * 4) as usize],
                },
                images,
            ),
            rect,
            color,
            blend: UiQuadBlend::SourceAlphaAdditive,
            rotation: Rot2::IDENTITY,
        }
    }

    #[test]
    fn corner_gradient_preserves_horizontal_and_vertical_modulation() {
        let mut sprite = UiSprite {
            width: 3,
            height: 3,
            rgba: vec![255; 36],
        };
        modulate_corner_gradient(
            &mut sprite,
            [
                [127, 127, 127, 32],
                [127, 64, 64, 16],
                [127, 127, 127, 32],
                [127, 64, 64, 16],
            ],
        );
        assert_eq!(&sprite.rgba[0..4], &[255, 255, 255, 98]);
        assert_eq!(&sprite.rgba[8..12], &[255, 130, 130, 50]);
        assert_eq!(&sprite.rgba[4..8], &[255, 193, 193, 74]);
        assert_eq!(&sprite.rgba[0..12], &sprite.rgba[24..36]);
        let mut dxt = UiSprite {
            width: 1,
            height: 2,
            rgba: vec![255; 8],
        };
        modulate_corner_gradient(
            &mut dxt,
            [
                [127, 127, 127, 32],
                [127, 127, 127, 32],
                [127, 127, 127, 16],
                [127, 127, 127, 16],
            ],
        );
        assert_eq!(dxt.rgba[3], 98);
        assert_eq!(dxt.rgba[7], 50);
    }

    #[test]
    fn turned_quads_keep_their_edge_lengths_about_the_centre() {
        // `anc_equi` g0 q4: the cursor arrow at a cell's lower right.
        let corners = [(38.0, 45.0), (27.0, 34.0), (45.0, 38.0), (34.0, 27.0)].map(Vec2::from);
        let (rect, rotation) = quad_layout(corners);
        assert_eq!(rect.center(), Vec2::new(36.0, 36.0));
        assert!((rect.width() - 11.0 * 2f32.sqrt()).abs() < 1e-4);
        assert!((rect.height() - 7.0 * 2f32.sqrt()).abs() < 1e-4);
        // The source arrow points right; turned, it points up and left.
        let tip = rotation * Vec2::X;
        assert!(tip.x < 0.0 && tip.y < 0.0);
        let square = [(0.0, 0.0), (8.0, 0.0), (0.0, 4.0), (8.0, 4.0)].map(Vec2::from);
        assert_eq!(
            quad_layout(square),
            (Rect::new(0.0, 0.0, 8.0, 4.0), Rot2::IDENTITY)
        );
    }

    #[test]
    fn flush_quads_of_one_colour_merge_into_one_image() {
        let mut images = Assets::<Image>::default();
        let quads = vec![
            solid(&mut images, Rect::new(0.0, 0.0, 2.0, 1.0), 10, Color::WHITE),
            solid(&mut images, Rect::new(2.0, 0.0, 3.0, 1.0), 20, Color::WHITE),
            solid(&mut images, Rect::new(0.0, 1.0, 3.0, 2.0), 30, Color::WHITE),
            // Overlaps the bar: stays its own quad.
            solid(&mut images, Rect::new(1.0, 1.0, 2.0, 2.0), 40, Color::WHITE),
            // Another colour: stays its own quad.
            solid(&mut images, Rect::new(3.0, 0.0, 4.0, 1.0), 50, Color::BLACK),
        ];
        let merged = merge_flush_quads(quads, &mut images);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].rect, Rect::new(0.0, 0.0, 3.0, 2.0));
        let data = images.get(&merged[0].image).unwrap().data.clone().unwrap();
        let reds: Vec<u8> = data.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        assert_eq!(reds, [10, 10, 20, 30, 30, 30]);
        assert_eq!(merged[1].rect, Rect::new(1.0, 1.0, 2.0, 2.0));
        assert_eq!(merged[2].color, Color::BLACK);
    }

    /// MODULATE2X reads the stored texel alpha, so a palettized and a DXT3 sprite at equal
    /// stored alpha draw alike under a half-alpha vertex, above 0x7F too.
    #[test]
    fn ui_palettized_and_dxt3_sprites_share_one_alpha_at_equal_stored_alpha() {
        let stored = [0x40u8, 0x80, 0xC0, 0xFF];
        let rgba: Vec<u8> = stored.iter().flat_map(|&a| [20, 40, 60, a]).collect();
        let dxt3 = DecodedTexture {
            width: 4,
            height: 1,
            format_tag: TexFormat::Dxt3,
            alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
            rgba: rgba.clone(),
        };
        let palettized = DecodedTexture::palettized(4, 1, rgba);
        let vertex_alpha = 0.5;
        let drawn = |texture: DecodedTexture| {
            let mut sprite = crop_sprite(&texture.into_stored(), 0, 0, 4, 1, 0).unwrap();
            modulate_ui_alpha(&mut sprite, vertex_alpha);
            sprite.rgba
        };
        let palettized = drawn(palettized);
        assert_eq!(palettized, drawn(dxt3));
        assert_eq!(palettized[11], 0xC0, "sat(2 x 0xC0 x 0.5) keeps 0xC0");
    }

    #[test]
    fn dxt_ui_alpha_modulates_before_saturating() {
        let mut sprite = UiSprite {
            width: 4,
            height: 1,
            rgba: vec![
                20, 40, 60, 0, 20, 40, 60, 85, 20, 40, 60, 136, 20, 40, 60, 255,
            ],
        };
        let vertex_alpha = crate::nameplate_color::quad_color([127; 4]).alpha();
        modulate_ui_alpha(&mut sprite, vertex_alpha);
        assert_eq!(
            sprite.rgba,
            [20, 40, 60, 0, 20, 40, 60, 128, 20, 40, 60, 205, 20, 40, 60, 255],
            "transparent texels stay clear, RGB is untouched, and alpha saturates after modulation"
        );
    }

    fn test_dat_root() -> Option<UiElementDatRoot> {
        let root = ffxi_dat::archive::open_test_install()?;
        Some(UiElementDatRoot(Some(Arc::new(root))))
    }

    #[test]
    fn real_dat_texture_region_keeps_distinct_baked_alpha_in_either_order() {
        let Some(root) = test_dat_root() else {
            return;
        };
        let texture = "anc     anc";
        let region = [0, 1, 32, 20];
        let mut dats = UiElementAtlas::default();
        let decoded = dats
            .ensure_dats(&root)
            .iter()
            .find_map(|bytes| find_texture(bytes, texture))
            .unwrap();
        assert_eq!(decoded.format_tag, TexFormat::Dxt3);
        let original = crop_sprite(&decoded, 0, 1, 32, 20, 0).unwrap();
        assert!(original
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] > 0));
        for alphas in [[1.0, 0.25], [0.25, 1.0]] {
            let mut atlas = UiElementAtlas::default();
            let mut images = Assets::<Image>::default();
            let mut handles = Vec::new();
            for alpha in alphas {
                let handle = atlas
                    .ensure_texture_region(texture, region, alpha, &root, &mut images)
                    .unwrap();
                let mut expected = original.clone();
                modulate_ui_alpha(&mut expected, alpha);
                assert_eq!(
                    images.get(&handle).unwrap().data.as_ref().unwrap(),
                    &expected.rgba,
                    "uploaded pixels must use the requested alpha {alpha}"
                );
                assert_eq!(
                    atlas.ensure_texture_region(texture, region, alpha, &root, &mut images),
                    Some(handle.clone())
                );
                handles.push(handle);
            }
            assert_ne!(handles[0], handles[1]);
            assert_eq!(images.len(), 2);
            let source = root.0.as_ref().unwrap();
            let replacement = UiElementDatRoot(Some(Arc::new(
                DatRoot::open(source.root())
                    .unwrap()
                    .with_overlays(source.overlays()),
            )));
            for current_root in [&replacement, &UiElementDatRoot(None), &root] {
                for (index, alpha) in alphas.into_iter().enumerate() {
                    let result = atlas.ensure_texture_region(
                        texture,
                        region,
                        alpha,
                        current_root,
                        &mut images,
                    );
                    if current_root.0.is_none() {
                        assert!(result.is_none());
                        assert!(atlas.regions.is_empty());
                        continue;
                    }
                    let handle = result.unwrap();
                    assert_ne!(handle, handles[index]);
                    let mut expected = original.clone();
                    modulate_ui_alpha(&mut expected, alpha);
                    assert_eq!(
                        images.get(&handle).unwrap().data.as_ref().unwrap(),
                        &expected.rgba
                    );
                    handles[index] = handle;
                }
            }
        }
    }

    #[test]
    fn real_dat_late_root_retries_all_lookup_families_without_poisoned_entries() {
        let Some(root) = test_dat_root() else {
            return;
        };
        let mut images = Assets::<Image>::default();
        let mut atlas = UiElementAtlas::default();
        let absent = UiElementDatRoot::default();
        for _ in 0..2 {
            assert!(atlas.ensure(FRAMES_JP, 106, &absent, &mut images).is_none());
            assert!(atlas
                .ensure_element_texture(FRAMES_US, 40, "menu    menu2fon", &absent, &mut images)
                .is_none());
            assert!(atlas
                .ensure_element_texture_gradient(
                    FRAMES_US,
                    40,
                    "menu    menu2fon",
                    &absent,
                    &mut images
                )
                .is_none());
            assert!(atlas
                .ensure_element_texture_cutout(
                    FRAMES_US,
                    40,
                    "menu    menu2fon",
                    &absent,
                    &mut images
                )
                .is_none());
            assert!(atlas
                .ensure_texture_region(
                    "menu    menu2fon",
                    [124, 162, 11, 8],
                    1.0,
                    &absent,
                    &mut images
                )
                .is_none());
        }
        assert!(atlas.sprites.is_empty() && atlas.elements.is_empty() && atlas.regions.is_empty());
        assert!(!atlas.loaded && !atlas.unavailable && images.is_empty());
        let orb = atlas.ensure(FRAMES_JP, 106, &root, &mut images).unwrap();
        atlas
            .ensure_element_texture(FRAMES_US, 40, "menu    menu2fon", &root, &mut images)
            .unwrap();
        atlas
            .ensure_element_texture_gradient(FRAMES_US, 40, "menu    menu2fon", &root, &mut images)
            .unwrap();
        atlas
            .ensure_element_texture_cutout(FRAMES_US, 40, "menu    menu2fon", &root, &mut images)
            .unwrap();
        let region = atlas
            .ensure_texture_region(
                "menu    menu2fon",
                [124, 162, 11, 8],
                1.0,
                &root,
                &mut images,
            )
            .unwrap();
        let count = images.len();
        assert_eq!(atlas.ensure(FRAMES_JP, 106, &root, &mut images), Some(orb));
        assert_eq!(
            atlas.ensure_texture_region(
                "menu    menu2fon",
                [124, 162, 11, 8],
                1.0,
                &root,
                &mut images
            ),
            Some(region)
        );
        assert_eq!(images.len(), count);
        assert!(atlas.ensure(FRAMES_JP, 106, &absent, &mut images).is_none());
        assert!(atlas
            .ensure_texture_region(
                "menu    menu2fon",
                [124, 162, 11, 8],
                1.0,
                &absent,
                &mut images
            )
            .is_none());
        assert!(
            atlas.dats.is_empty()
                && atlas.sprites.is_empty()
                && atlas.elements.is_empty()
                && atlas.regions.is_empty()
        );
        assert!(!atlas.loaded && !atlas.unavailable);
    }

    #[test]
    fn explicit_installed_source_recovers_all_lookup_families_after_unavailability() {
        let Some(path) = std::env::var_os(ffxi_dat::archive::DAT_PATH_ENV) else {
            eprintln!("SKIP UI atlas installed-source recovery: set FFXI_DAT_PATH");
            return;
        };
        let fixture = SyntheticRoot::new();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        assert!(atlas
            .ensure(
                FRAMES_JP,
                106,
                &UiElementDatRoot(Some(fixture.open())),
                &mut images
            )
            .is_none());
        assert!(atlas.loaded && atlas.unavailable);
        let root = UiElementDatRoot(Some(Arc::new(
            DatRoot::open(std::path::PathBuf::from(path)).expect("explicit installed source opens"),
        )));
        let orb = atlas
            .ensure(FRAMES_JP, 106, &root, &mut images)
            .expect("current-source orb loads after unavailable source");
        atlas
            .ensure_element("menu    keytops3", 69, &root, &mut images)
            .expect("element loads");
        atlas
            .ensure_element_texture(FRAMES_US, 40, "menu    menu2fon", &root, &mut images)
            .expect("texture-filtered element loads");
        atlas
            .ensure_element_texture_gradient(FRAMES_US, 40, "menu    menu2fon", &root, &mut images)
            .expect("gradient element loads");
        atlas
            .ensure_element_texture_cutout(FRAMES_US, 40, "menu    menu2fon", &root, &mut images)
            .expect("cutout element loads");
        atlas
            .ensure_texture_region(
                "menu    menu2fon",
                [124, 162, 11, 8],
                1.0,
                &root,
                &mut images,
            )
            .expect("texture region loads");
        atlas
            .ensure_additive_emission(
                FRAMES_US,
                40,
                &["menu    menu2fon", "font    font"],
                &root,
                &mut images,
            )
            .expect("additive emission loads");
        assert!(atlas.loaded && !atlas.unavailable);
        let count = images.len();
        assert_eq!(
            atlas.ensure(FRAMES_JP, 106, &root, &mut images),
            Some(orb.clone())
        );
        assert_eq!(images.len(), count);
        assert!(atlas
            .ensure(FRAMES_JP, 106, &UiElementDatRoot(None), &mut images)
            .is_none());
        let restored = atlas
            .ensure(FRAMES_JP, 106, &root, &mut images)
            .expect("returning source reloads");
        assert_ne!(restored, orb);
    }

    // Gated on a retail install (self-skips). Exercises the whole viewer-side
    // path against real data: load the UI DATs, resolve the frames->framesus
    // alias, decode + crop, and upload a 14x14 day-orb image into Assets.
    #[test]
    fn real_dat_day_orb_uploads_14x14() {
        let Some(dat_root) = test_dat_root() else {
            return;
        };
        let mut images = Assets::<Image>::default();
        let mut atlas = UiElementAtlas::default();

        let handle = atlas
            .ensure(FRAMES_JP, 106, &dat_root, &mut images)
            .expect("Firesday orb resolves via the frames->framesus alias");
        let image = images.get(&handle).expect("uploaded image present");
        assert_eq!(image.width(), 14);
        assert_eq!(image.height(), 14);

        // Second lookup is served from the cache (same handle).
        let again = atlas.ensure(FRAMES_JP, 106, &dat_root, &mut images);
        assert_eq!(again.as_ref(), Some(&handle));
    }

    // Gated on a retail install (self-skips). The party invitation icon is
    // "menu    keytops3" 69 (DAT 39542), whose texture "menu    ustats" lives
    // in DAT 13; pin the cross-DAT texture lookup and its 12x12 placement.
    #[test]
    fn real_dat_invite_icon_resolves_its_texture_from_another_dat() {
        let Some(dat_root) = test_dat_root() else {
            return;
        };
        let mut images = Assets::<Image>::default();
        let mut atlas = UiElementAtlas::default();

        let quads = atlas
            .ensure_element("menu    keytops3", 69, &dat_root, &mut images)
            .expect("keytops3 69 resolves through the ustats texture");
        assert_eq!(quads.len(), 1);
        assert_eq!(
            quads[0].rect,
            Rect::from_corners(Vec2::new(2.0, 0.0), Vec2::new(14.0, 12.0))
        );
        let image = images.get(&quads[0].image).expect("uploaded image present");
        assert_eq!((image.width(), image.height()), (16, 16));
    }

    // Gated on a retail install (self-skips). The weather-icon widget resolves
    // "font    usgaiji " 0-7 (the eight element icons, ROM/119/51.DAT); pin
    // that every index uploads as a 16x16 sprite.
    #[test]
    fn real_dat_usgaiji_weather_icons_upload_16x16() {
        let Some(dat_root) = test_dat_root() else {
            return;
        };
        let mut images = Assets::<Image>::default();
        let mut atlas = UiElementAtlas::default();

        for index in 0..8 {
            let handle = atlas
                .ensure("font    usgaiji ", index, &dat_root, &mut images)
                .unwrap_or_else(|| panic!("usgaiji element {index} resolves"));
            let image = images.get(&handle).expect("uploaded image present");
            assert_eq!((image.width(), image.height()), (16, 16), "index {index}");
        }
    }
}
