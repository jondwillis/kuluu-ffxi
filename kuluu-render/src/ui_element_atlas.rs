//! Cache of retail menu UI-element sprites, keyed by (group-name, index).
//! Backed by ffxi_dat::ui_element; mirrors the item/status icon caches
//! (hud/item_dat_root.rs, hud/status_ribbon.rs).

mod alpha;
mod layered;
pub use alpha::UiAlphaMaterial;
pub use layered::UiLayeredAdditiveMaterial;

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
use ffxi_dat::texture::TexFormat;
use ffxi_dat::ui_element::{
    crop_sprite, find_texture, find_ui_element_group, ui_sprite, BlendFactor as ShapeBlend,
    UiSprite, UI_SHEET_FILE_ID,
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
#[derive(Resource, Default, Clone)]
pub struct UiElementDatRoot(pub Option<Arc<DatRoot>>);

#[derive(Resource, Default)]
pub struct UiElementAtlas {
    dats: Vec<Arc<Vec<u8>>>,
    loaded: bool,
    unavailable: bool,
    sprites: HashMap<(String, usize), Option<Handle<Image>>>,
    elements: HashMap<(String, usize), Option<Vec<UiElementQuad>>>,
    regions: HashMap<(String, [u16; 4]), Option<Handle<Image>>>,
}

#[derive(Clone)]
pub struct UiElementQuad {
    pub image: Handle<Image>,
    pub rect: Rect,
    pub color: Color,
    /// Draw with [`UiAdditiveMaterial`] instead of an alpha-blended `ImageNode`.
    pub additive: bool,
    /// Clockwise turn of a quad whose corners are not axis-aligned; `rect`
    /// is then the unturned quad around its centre. Spawn it with
    /// [`UiElementQuad::transform`].
    pub rotation: Rot2,
}

impl UiElementQuad {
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
/// dark scanline rows averaged (artifacts/kuluu-swr-20261101 r03-trade).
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
        "embedded://kuluu_render/ui_additive.wesl".into()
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
                    let texture = find_texture(bytes, &component.texture_ref).or_else(|| {
                        dats.iter()
                            .find_map(|other| find_texture(other, &component.texture_ref))
                    })?;
                    let mut sprite = crop_sprite(
                        &texture,
                        component.uv_offset_x,
                        component.uv_offset_y,
                        component.uv_width,
                        component.uv_height,
                        component.flip_mode,
                    )?;
                    let mut color = crate::nameplate_color::quad_color(component.colors[0]);
                    let dxt = matches!(texture.format_tag, TexFormat::Dxt1 | TexFormat::Dxt3);
                    if gradient {
                        modulate_corner_gradient(&mut sprite, component.colors, dxt);
                        color = Color::WHITE;
                    } else if dxt {
                        modulate_dxt_ui_alpha(&mut sprite, color.alpha());
                        color.set_alpha(1.0);
                    }
                    let additive = component.alpha_blend_enabled
                        && component.dest_blend_factor == ShapeBlend::Zero;
                    let (rect, rotation) = quad_layout(
                        component
                            .positions
                            .map(|(x, y)| Vec2::new(f32::from(x), f32::from(y))),
                    );
                    Some(UiElementQuad {
                        image: upload_sprite(sprite, images),
                        rect,
                        color,
                        additive,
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
    pub fn ensure_texture_region(
        &mut self,
        texture: &str,
        region: [u16; 4],
        vertex_alpha: f32,
        dat_root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let key = (texture.to_string(), region);
        if let Some(slot) = self.regions.get(&key) {
            return slot.clone();
        }
        dat_root.0.as_ref()?;
        let [x, y, w, h] = region;
        let handle = self
            .ensure_dats(dat_root)
            .iter()
            .find_map(|bytes| find_texture(bytes, texture))
            .and_then(|decoded| {
                let mut sprite = crop_sprite(&decoded, x, y, w, h, 0)?;
                if matches!(decoded.format_tag, TexFormat::Dxt1 | TexFormat::Dxt3) {
                    modulate_dxt_ui_alpha(&mut sprite, vertex_alpha);
                }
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
}

fn opaque_nonzero_alpha(image: &mut Image) {
    if let Some(data) = image.data.as_mut() {
        for pixel in data.chunks_exact_mut(4) {
            if pixel[3] != 0 {
                pixel[3] = u8::MAX;
            }
        }
    }
}

fn modulate_corner_gradient(sprite: &mut UiSprite, colors: [[u8; 4]; 4], dxt: bool) {
    let corners = colors.map(|raw| {
        let c = crate::nameplate_color::quad_color(raw).to_srgba();
        Vec4::new(c.red, c.green, c.blue, c.alpha)
    });
    for (index, pixel) in sprite.rgba.chunks_exact_mut(4).enumerate() {
        let x = (index as u32 % sprite.width) as f32 / sprite.width.saturating_sub(1).max(1) as f32;
        let y =
            (index as u32 / sprite.width) as f32 / sprite.height.saturating_sub(1).max(1) as f32;
        let mut color = corners[0]
            .lerp(corners[1], x)
            .lerp(corners[2].lerp(corners[3], x), y);
        if dxt {
            color.w *= UI_ALPHA_MODULATE_2X;
        }
        for (channel, factor) in pixel.iter_mut().zip(color.to_array()) {
            *channel = (f32::from(*channel) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// The game draws UI quads with alpha MODULATE2X (texture x diffuse x 2;
/// reference draw log, kuluu-next-754). DXT decoding gives full-range alpha,
/// so the 2x is applied here; palette decoding already doubles its 0x80
/// scale. Clamp after modulation so partially transparent vertices retain
/// bright texels.
fn modulate_dxt_ui_alpha(sprite: &mut UiSprite, vertex_alpha: f32) {
    for pixel in sprite.rgba.chunks_exact_mut(4) {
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
                && last.additive == quad.additive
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
                additive: run[0].additive,
                rotation: Rot2::IDENTITY,
            }
        })
        .collect()
}

/// Spawns an element's quads as absolute children: additive ones through
/// [`UiAdditiveMaterial`], the rest as tinted `ImageNode`s.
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
            Some(materials) if quad.additive => {
                let material = materials.add(UiAdditiveMaterial::for_quad(&quad));
                parent.spawn((node, MaterialNode(material)));
            }
            _ => {
                parent.spawn((
                    node,
                    ImageNode {
                        color: quad.color,
                        ..ImageNode::new(quad.image)
                    },
                ));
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
        app.init_resource::<UiElementDatRoot>()
            .init_resource::<UiElementAtlas>();
        app.add_systems(
            PostUpdate,
            crate::hud::chrome::sync_alpha_body.after(crate::hud::chrome::sync_additive_body),
        );
        if !app.is_plugin_added::<UiMaterialPlugin<UiAlphaMaterial>>() {
            app.add_plugins(UiMaterialPlugin::<UiAlphaMaterial>::default());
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
            additive: true,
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
            false,
        );
        assert_eq!(&sprite.rgba[0..4], &[255, 255, 255, 49]);
        assert_eq!(&sprite.rgba[8..12], &[255, 130, 130, 25]);
        assert_eq!(&sprite.rgba[4..8], &[255, 193, 193, 37]);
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
            true,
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
        let reds: Vec<u8> = data.chunks_exact(4).map(|p| p[0]).collect();
        assert_eq!(reds, [10, 10, 20, 30, 30, 30]);
        assert_eq!(merged[1].rect, Rect::new(1.0, 1.0, 2.0, 2.0));
        assert_eq!(merged[2].color, Color::BLACK);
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
        modulate_dxt_ui_alpha(&mut sprite, vertex_alpha);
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
        assert_eq!(
            atlas.ensure(FRAMES_JP, 106, &absent, &mut images),
            Some(orb)
        );
        assert_eq!(
            atlas.ensure_texture_region(
                "menu    menu2fon",
                [124, 162, 11, 8],
                1.0,
                &absent,
                &mut images
            ),
            Some(region)
        );
        assert_eq!(images.len(), count);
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
