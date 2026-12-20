use super::{load_corner_rgba, source_uvs, PreparedUiMaterial, PreparedUiQuad};
use crate::ui_element_atlas::{
    find_texture, find_ui_element_group, quad_layout, UiElementAtlas, UiElementDatRoot,
};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreparedUiSampling {
    BoundedLinearClamp,
    /// Only U/V and mag/min are qualified here; remaining sampler fields use Bevy defaults.
    RepeatNearestMagLinearMin,
    /// Mag/min follow the observed direct font draw; clamp addressing is a host choice.
    ClampNearestMagLinearMin,
}
impl PreparedUiSampling {
    pub fn image_sampler(self) -> ImageSampler {
        match self {
            Self::BoundedLinearClamp => ImageSampler::linear(),
            Self::RepeatNearestMagLinearMin | Self::ClampNearestMagLinearMin => {
                ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: if self == Self::RepeatNearestMagLinearMin {
                        ImageAddressMode::Repeat
                    } else {
                        ImageAddressMode::ClampToEdge
                    },
                    address_mode_v: if self == Self::RepeatNearestMagLinearMin {
                        ImageAddressMode::Repeat
                    } else {
                        ImageAddressMode::ClampToEdge
                    },
                    mag_filter: ImageFilterMode::Nearest,
                    min_filter: ImageFilterMode::Linear,
                    ..Default::default()
                })
            }
        }
    }
}
/// The caller qualifies resource bytes; this identity selects lookup without assigning build compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PreparedUiTextureSource {
    pub file_id: u32,
    pub name: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PreparedUiContext {
    pub supplemental_texture: Option<PreparedUiTextureSource>,
    pub sampling: PreparedUiSampling,
}
/// Scoped host lookup bindings. Names use the component parser's normalized texture namespace.
/// The caller owns resource qualification; an explicit source never receives a fallback.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PreparedUiBindingsContext {
    pub element_file_id: Option<u32>,
    pub texture_sources: Vec<PreparedUiTextureSource>,
    pub sampling: PreparedUiSampling,
}

#[derive(Debug, Clone)]
pub struct PreparedUiElement {
    pub quads: Vec<PreparedUiQuad>,
    pub sampling: PreparedUiSampling,
}

impl UiElementAtlas {
    /// Returns the full image from one explicit resource without registering a legacy texture fallback.
    /// The caller qualifies resource content. Source Arc replacement clears shared prepared caches.
    pub fn ensure_prepared_texture_with_source(
        &mut self,
        selected: &PreparedUiTextureSource,
        sampling: PreparedUiSampling,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.sync_source(root);
        let source = root.0.as_ref()?;
        let context = PreparedUiContext {
            supplemental_texture: Some(selected.clone()),
            sampling,
        };
        let key = (context, selected.name.clone());
        if let Some(cached) = self.prepared_context_textures.get(&key) {
            return cached.clone();
        }
        let result = (|| {
            let bytes = self.load_prepared_file(selected.file_id, source)?;
            let texture = find_texture(&bytes, &selected.name)?;
            let mut image = Image::new(
                Extent3d {
                    width: texture.width,
                    height: texture.height,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                texture.rgba,
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::default(),
            );
            image.sampler = sampling.image_sampler();
            Some(images.add(image))
        })();
        self.prepared_context_textures.insert(key, result.clone());
        result
    }

    /// Explicit context never adds its texture source to legacy or ordinary prepared lookups.
    /// Replace the root Arc after resource changes. The same Arc retains cached results, including failures.
    pub fn ensure_prepared_element_with_context(
        &mut self,
        group: &str,
        index: usize,
        root: &UiElementDatRoot,
        context: &PreparedUiContext,
        images: &mut Assets<Image>,
    ) -> Option<PreparedUiElement> {
        self.sync_source(root);
        let key = (context.clone(), group.to_owned(), index);
        if let Some(cached) = self.prepared_context_elements.get(&key) {
            return cached.clone().map(|quads| PreparedUiElement {
                quads,
                sampling: context.sampling,
            });
        }
        let source = root.0.as_ref()?;
        let dats = self.ensure_dats(root).to_vec();
        let supplement = context.supplemental_texture.as_ref().and_then(|texture| {
            self.prepared_supplemental_dats
                .entry(texture.file_id)
                .or_insert_with(|| {
                    let location = source.resolve(texture.file_id).ok()?;
                    std::fs::read(location.path_under(source))
                        .ok()
                        .map(Arc::new)
                })
                .clone()
        });
        let result = (|| {
            let (bytes, element) = dats.iter().find_map(|bytes| {
                let resource = find_ui_element_group(bytes, group)?;
                Some((bytes, resource.elements.get(index)?.clone()))
            })?;
            element
                .components
                .iter()
                .map(|component| {
                    let texture = if context
                        .supplemental_texture
                        .as_ref()
                        .is_some_and(|texture| texture.name == component.texture_ref)
                    {
                        // A selected supplemental name must not fall back to a different static texture.
                        find_texture(supplement.as_ref()?, &component.texture_ref)?
                    } else {
                        find_texture(bytes, &component.texture_ref).or_else(|| {
                            dats.iter()
                                .find_map(|other| find_texture(other, &component.texture_ref))
                        })?
                    };
                    let uvs = context_uvs(
                        UVec2::new(texture.width, texture.height),
                        [
                            component.uv_offset_x,
                            component.uv_offset_y,
                            component.uv_width,
                            component.uv_height,
                        ],
                        component.flip_mode,
                        context.sampling,
                    )?;
                    let texture_key = (context.clone(), component.texture_ref.clone());
                    let image =
                        if let Some(cached) = self.prepared_context_textures.get(&texture_key) {
                            cached.clone()?
                        } else {
                            let mut image = Image::new(
                                Extent3d {
                                    width: texture.width,
                                    height: texture.height,
                                    depth_or_array_layers: 1,
                                },
                                TextureDimension::D2,
                                texture.rgba,
                                TextureFormat::Rgba8Unorm,
                                RenderAssetUsages::default(),
                            );
                            image.sampler = context.sampling.image_sampler();
                            let handle = images.add(image);
                            self.prepared_context_textures
                                .insert(texture_key, Some(handle.clone()));
                            handle
                        };
                    let (rect, rotation) = quad_layout(
                        component
                            .positions
                            .map(|(x, y)| Vec2::new(f32::from(x), f32::from(y))),
                    );
                    Some(PreparedUiQuad {
                        image,
                        rect,
                        rotation,
                        uvs,
                        loaded_colors: component.colors.map(load_corner_rgba),
                        material: Some(PreparedUiMaterial {
                            alpha_blend_enabled: component.alpha_blend_enabled,
                            source_blend_factor: component.source_blend_factor,
                            dest_blend_factor: component.dest_blend_factor,
                            blend_operation: component.blend_operation,
                        }),
                    })
                })
                .collect::<Option<Vec<_>>>()
        })();
        self.prepared_context_elements.insert(key, result.clone());
        result.map(|quads| PreparedUiElement {
            quads,
            sampling: context.sampling,
        })
    }
    /// Duplicate names fail before loading. Unused bindings are not resolved.
    /// Explicit element and texture sources never fall back to the static resource set.
    /// Unbound textures retain ordinary own-file and static-resource lookup.
    pub fn ensure_prepared_element_with_bindings(
        &mut self,
        group: &str,
        index: usize,
        root: &UiElementDatRoot,
        context: &PreparedUiBindingsContext,
        images: &mut Assets<Image>,
    ) -> Option<PreparedUiElement> {
        let mut names = std::collections::HashSet::new();
        if context
            .texture_sources
            .iter()
            .any(|binding| !names.insert(binding.name.as_str()))
        {
            return None;
        }
        self.sync_source(root);
        let key = (context.clone(), group.to_owned(), index);
        if let Some(cached) = self.prepared_bindings_elements.get(&key) {
            return cached.clone().map(|quads| PreparedUiElement {
                quads,
                sampling: context.sampling,
            });
        }
        let source = root.0.as_ref()?;
        let dats = self.ensure_dats(root).to_vec();
        let result = (|| {
            let (bytes, element) = if let Some(file_id) = context.element_file_id {
                let bytes = self.load_prepared_file(file_id, source)?;
                let resource = find_ui_element_group(&bytes, group)?;
                (bytes, resource.elements.get(index)?.clone())
            } else {
                dats.iter().find_map(|bytes| {
                    let resource = find_ui_element_group(bytes, group)?;
                    Some((bytes.clone(), resource.elements.get(index)?.clone()))
                })?
            };
            element
                .components
                .iter()
                .map(|component| {
                    let texture = if let Some(binding) = context
                        .texture_sources
                        .iter()
                        .find(|binding| binding.name == component.texture_ref)
                    {
                        let selected = self.load_prepared_file(binding.file_id, source)?;
                        find_texture(&selected, &component.texture_ref)?
                    } else {
                        find_texture(&bytes, &component.texture_ref).or_else(|| {
                            dats.iter()
                                .find_map(|other| find_texture(other, &component.texture_ref))
                        })?
                    };
                    let uvs = context_uvs(
                        UVec2::new(texture.width, texture.height),
                        [
                            component.uv_offset_x,
                            component.uv_offset_y,
                            component.uv_width,
                            component.uv_height,
                        ],
                        component.flip_mode,
                        context.sampling,
                    )?;
                    let texture_key = (
                        context.clone(),
                        group.to_owned(),
                        index,
                        component.texture_ref.clone(),
                    );
                    let image =
                        if let Some(cached) = self.prepared_bindings_textures.get(&texture_key) {
                            cached.clone()?
                        } else {
                            let mut image = Image::new(
                                Extent3d {
                                    width: texture.width,
                                    height: texture.height,
                                    depth_or_array_layers: 1,
                                },
                                TextureDimension::D2,
                                texture.rgba,
                                TextureFormat::Rgba8Unorm,
                                RenderAssetUsages::default(),
                            );
                            image.sampler = context.sampling.image_sampler();
                            let handle = images.add(image);
                            self.prepared_bindings_textures
                                .insert(texture_key, Some(handle.clone()));
                            handle
                        };
                    let (rect, rotation) = quad_layout(
                        component
                            .positions
                            .map(|(x, y)| Vec2::new(f32::from(x), f32::from(y))),
                    );
                    Some(PreparedUiQuad {
                        image,
                        rect,
                        rotation,
                        uvs,
                        loaded_colors: component.colors.map(load_corner_rgba),
                        material: Some(PreparedUiMaterial {
                            alpha_blend_enabled: component.alpha_blend_enabled,
                            source_blend_factor: component.source_blend_factor,
                            dest_blend_factor: component.dest_blend_factor,
                            blend_operation: component.blend_operation,
                        }),
                    })
                })
                .collect::<Option<Vec<_>>>()
        })();
        self.prepared_bindings_elements.insert(key, result.clone());
        result.map(|quads| PreparedUiElement {
            quads,
            sampling: context.sampling,
        })
    }

    fn load_prepared_file(
        &mut self,
        file_id: u32,
        source: &ffxi_dat::DatRoot,
    ) -> Option<Arc<Vec<u8>>> {
        self.prepared_supplemental_dats
            .entry(file_id)
            .or_insert_with(|| {
                let location = source.resolve(file_id).ok()?;
                std::fs::read(location.path_under(source))
                    .ok()
                    .map(Arc::new)
            })
            .clone()
    }
}

fn context_uvs(
    size: UVec2,
    rect: [u16; 4],
    flip: u8,
    sampling: PreparedUiSampling,
) -> Option<[Vec2; 4]> {
    if matches!(
        sampling,
        PreparedUiSampling::BoundedLinearClamp | PreparedUiSampling::ClampNearestMagLinearMin
    ) {
        return source_uvs(size, rect, flip);
    }
    if size.x == 0 || size.y == 0 || flip > 3 {
        return None;
    }
    let [x, y, width, height] = rect.map(u32::from);
    let (mut left, mut right) = (x as f32 / size.x as f32, (x + width) as f32 / size.x as f32);
    let (mut top, mut bottom) = (
        y as f32 / size.y as f32,
        (y + height) as f32 / size.y as f32,
    );
    if flip & 1 != 0 {
        std::mem::swap(&mut left, &mut right);
    }
    if flip & 2 != 0 {
        std::mem::swap(&mut top, &mut bottom);
    }
    Some([
        Vec2::new(left, top),
        Vec2::new(right, top),
        Vec2::new(left, bottom),
        Vec2::new(right, bottom),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    mod comp {
        pub const UV_WIDTH: usize = 16;
        pub const UV_HEIGHT: usize = 18;
        pub const COLORS: usize = 25;
        pub const ALPHA_BLEND_ENABLED: usize = 41;
        pub const DEST_BLEND_FACTOR: usize = 43;
        pub const BLEND_OPERATION: usize = 44;
        pub const REF: usize = 45;
        pub const LEN: usize = 61;
    }
    use std::path::PathBuf;
    const GROUP: &str = "menu    uv-test";
    const THEME: &str = "menu    newtex";
    const STATIC: &str = "menu    buttonto";
    fn name(value: &str) -> [u8; 16] {
        let mut out = [b' '; 16];
        out[..value.len()].copy_from_slice(value.as_bytes());
        out
    }
    fn chunk(kind: u8, body: &[u8]) -> Vec<u8> {
        let size = (16 + body.len()).div_ceil(16) * 16;
        let mut bytes = vec![0; size];
        bytes[..4].copy_from_slice(b"test");
        bytes[4..8].copy_from_slice(&((((size / 16) as u32) << 7) | u32::from(kind)).to_le_bytes());
        bytes[16..16 + body.len()].copy_from_slice(body);
        bytes
    }
    fn texture(texture_name: &str, offset: u8) -> Vec<u8> {
        let mut body = vec![0; 0x439 + 128 * 128];
        body[0] = 0x91;
        body[1..17].copy_from_slice(&name(texture_name));
        body[0x15..0x19].copy_from_slice(&128i32.to_le_bytes());
        body[0x19..0x1d].copy_from_slice(&128i32.to_le_bytes());
        for row in 0..128usize {
            let p = 0x39 + (row + 1) * 4;
            body[p..p + 4].copy_from_slice(&[7, offset, row as u8, 64]);
            body[0x439 + row * 128..0x439 + (row + 1) * 128].fill((row + 1) as u8);
        }
        chunk(0x20, &body)
    }
    fn component(texture_name: &str, height: u16) -> Vec<u8> {
        let mut bytes = vec![0; comp::LEN];
        for (i, (x, y)) in [
            (0i16, 0i16),
            (112, 0),
            (0, height as i16),
            (112, height as i16),
        ]
        .into_iter()
        .enumerate()
        {
            bytes[i * 4..i * 4 + 2].copy_from_slice(&x.to_le_bytes());
            bytes[i * 4 + 2..i * 4 + 4].copy_from_slice(&y.to_le_bytes());
        }
        for i in 0..4 {
            bytes[comp::COLORS + i * 4..comp::COLORS + i * 4 + 4].copy_from_slice(&[4, 17, 31, 90]);
        }
        bytes[comp::UV_WIDTH..comp::UV_WIDTH + 2].copy_from_slice(&112u16.to_le_bytes());
        bytes[comp::UV_HEIGHT..comp::UV_HEIGHT + 2].copy_from_slice(&height.to_le_bytes());
        bytes[comp::ALPHA_BLEND_ENABLED] = 1;
        bytes[comp::DEST_BLEND_FACTOR] = 1;
        bytes[comp::BLEND_OPERATION] = 1;
        bytes[comp::REF..comp::REF + 16].copy_from_slice(&name(texture_name));
        bytes
    }
    fn static_sheet() -> Vec<u8> {
        let mut body = name(GROUP).to_vec();
        body.push(2);
        body.extend(name(THEME));
        body.extend(name(STATIC));
        body.extend(2u16.to_le_bytes());
        for height in [138, 16] {
            body.push(2);
            body.extend(component(THEME, height));
            body.extend(component(STATIC, 16));
        }
        let mut bytes = chunk(0x31, &body);
        bytes.extend(texture(THEME, 1));
        bytes.extend(texture(STATIC, 2));
        bytes
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-prepared-context-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(path.join("ROM/0")).unwrap();
            std::fs::write(path.join("VTABLE.DAT"), vec![1; 17]).unwrap();
            std::fs::write(
                path.join("FTABLE.DAT"),
                (0..17u16).flat_map(u16::to_le_bytes).collect::<Vec<_>>(),
            )
            .unwrap();
            let fixture = Self(path);
            fixture.write(13, &static_sheet());
            fixture.write(14, &texture(THEME, 40));
            fixture.write(15, &texture(THEME, 80));
            fixture
        }
        fn write(&self, id: u32, bytes: &[u8]) {
            std::fs::write(self.0.join(format!("ROM/0/{id}.DAT")), bytes).unwrap();
        }
        fn root(&self) -> UiElementDatRoot {
            UiElementDatRoot(Some(Arc::new(
                ffxi_dat::DatRoot::open(&self.0)
                    .unwrap()
                    .with_overlays(Vec::new()),
            )))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn context(id: u32, sampling: PreparedUiSampling) -> PreparedUiContext {
        PreparedUiContext {
            supplemental_texture: Some(PreparedUiTextureSource {
                file_id: id,
                name: THEME.into(),
            }),
            sampling,
        }
    }
    #[test]
    fn repeat_preserves_full_uvs_flips_and_all_ten_wrapped_rows() {
        let repeat = PreparedUiSampling::RepeatNearestMagLinearMin;
        let uv = context_uvs(UVec2::splat(128), [0, 0, 112, 138], 0, repeat).unwrap();
        assert_eq!(uv[2].y, 138.0 / 128.0);
        assert!(source_uvs(UVec2::splat(128), [0, 0, 112, 138], 0).is_none());
        for (flip, indices) in [(1, [1, 0, 3, 2]), (2, [2, 3, 0, 1]), (3, [3, 2, 1, 0])] {
            assert_eq!(
                context_uvs(UVec2::splat(128), [0, 0, 112, 138], flip, repeat).unwrap(),
                indices.map(|i| uv[i])
            );
        }
        for row in 128..138 {
            let v = uv[0].y + (row as f32 + 0.5) / 138.0 * (uv[2].y - uv[0].y);
            let source_row = (v.fract() * 128.0).floor() as usize;
            assert_eq!(source_row, row - 128);
        }
        assert!(context_uvs(UVec2::ZERO, [0, 0, 1, 1], 0, repeat).is_none());
        assert!(context_uvs(UVec2::splat(128), [0, 0, 1, 1], 4, repeat).is_none());
    }
    #[test]
    fn explicit_full_texture_reuses_source_sampling_and_arc_scoped_cache_without_fallback() {
        let fixture = Fixture::new();
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let legacy = atlas
            .ensure_prepared_element(GROUP, 1, &root, &mut images)
            .unwrap();
        let selected = PreparedUiTextureSource {
            file_id: 14,
            name: THEME.into(),
        };
        let sampling = PreparedUiSampling::ClampNearestMagLinearMin;
        let image = atlas
            .ensure_prepared_texture_with_source(&selected, sampling, &root, &mut images)
            .unwrap();
        assert_ne!(image, legacy[0].image);
        assert_eq!(images.get(&image).unwrap().size(), UVec2::splat(128));
        assert_eq!(
            atlas.ensure_prepared_texture_with_source(&selected, sampling, &root, &mut images),
            Some(image.clone())
        );
        let repeat = atlas
            .ensure_prepared_texture_with_source(
                &selected,
                PreparedUiSampling::RepeatNearestMagLinearMin,
                &root,
                &mut images,
            )
            .unwrap();
        assert_ne!(repeat, image);
        let alternate = atlas
            .ensure_prepared_texture_with_source(
                &PreparedUiTextureSource {
                    file_id: 15,
                    name: THEME.into(),
                },
                sampling,
                &root,
                &mut images,
            )
            .unwrap();
        assert_ne!(alternate, image);
        assert_ne!(
            images.get(&alternate).unwrap().data,
            images.get(&image).unwrap().data
        );
        let ImageSampler::Descriptor(sampler) = &images.get(&image).unwrap().sampler else {
            panic!("explicit sampler required");
        };
        assert_eq!(sampler.address_mode_u, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.mag_filter, ImageFilterMode::Nearest);
        assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
        assert!(context_uvs(UVec2::splat(128), [0, 0, 112, 138], 0, sampling).is_none());
        let missing = PreparedUiTextureSource {
            file_id: 16,
            name: THEME.into(),
        };
        assert!(atlas
            .ensure_prepared_texture_with_source(&missing, sampling, &root, &mut images)
            .is_none());
        fixture.write(16, &texture(THEME, 120));
        assert!(atlas
            .ensure_prepared_texture_with_source(&missing, sampling, &root, &mut images)
            .is_none());
        let replacement = fixture.root();
        assert!(atlas
            .ensure_prepared_texture_with_source(&missing, sampling, &replacement, &mut images)
            .is_some());
        assert!(atlas
            .ensure_prepared_texture_with_source(
                &selected,
                sampling,
                &UiElementDatRoot(None),
                &mut images
            )
            .is_none());
        assert!(atlas.prepared_context_textures.is_empty());
    }

    #[test]
    fn supplemental_identity_sampling_and_full_sheet_handles_do_not_poison_legacy_caches() {
        let fixture = Fixture::new();
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let old = atlas
            .ensure_prepared_element(GROUP, 1, &root, &mut images)
            .unwrap();
        let old_legacy = atlas.ensure_element(GROUP, 1, &root, &mut images).unwrap();
        assert!(atlas
            .ensure_prepared_element(GROUP, 0, &root, &mut images)
            .is_none());
        assert!(atlas.ensure_element(GROUP, 0, &root, &mut images).is_none());
        let repeat = context(14, PreparedUiSampling::RepeatNearestMagLinearMin);
        let body = atlas
            .ensure_prepared_element_with_context(GROUP, 0, &root, &repeat, &mut images)
            .unwrap();
        assert_eq!(body.quads.len(), 2);
        assert_eq!(body.sampling, repeat.sampling);
        assert_eq!(body.quads[0].uvs[2].y, 138.0 / 128.0);
        assert_eq!(body.quads[0].loaded_colors, [[5, 18, 32, 136]; 4]);
        assert_eq!(body.quads[0].material, old[0].material);
        assert_eq!(body.quads[0].rect.size(), Vec2::new(112.0, 138.0));
        let image = images.get(&body.quads[0].image).unwrap();
        assert_eq!(image.size(), UVec2::splat(128));
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        let ImageSampler::Descriptor(sampler) = &image.sampler else {
            panic!("missing explicit sampler");
        };
        assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::Repeat);
        assert_eq!(sampler.mag_filter, ImageFilterMode::Nearest);
        assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
        let pixels = image.data.as_ref().unwrap();
        assert_eq!(pixels[1], 40);
        for row in 128..138usize {
            let v = (row as f32 + 0.5) / 138.0 * body.quads[0].uvs[2].y;
            let wrapped = (v.fract() * 128.0).floor() as usize;
            let actual = &pixels[wrapped * 128 * 4..wrapped * 128 * 4 + 4];
            let expected = &pixels[(row - 128) * 128 * 4..(row - 128) * 128 * 4 + 4];
            assert_eq!(actual, expected, "body row {row}");
            assert_ne!(actual, &pixels[127 * 128 * 4..127 * 128 * 4 + 4]);
        }

        let again = atlas
            .ensure_prepared_element_with_context(GROUP, 1, &root, &repeat, &mut images)
            .unwrap();
        assert_eq!(again.quads[0].image, body.quads[0].image);
        assert_eq!(again.quads[1].image, body.quads[1].image);
        let alternate = atlas
            .ensure_prepared_element_with_context(
                GROUP,
                0,
                &root,
                &context(15, repeat.sampling),
                &mut images,
            )
            .unwrap();
        assert_ne!(alternate.quads[0].image, body.quads[0].image);
        assert_ne!(
            images.get(&alternate.quads[0].image).unwrap().data,
            images.get(&body.quads[0].image).unwrap().data
        );
        let bounded = context(14, PreparedUiSampling::BoundedLinearClamp);
        assert!(atlas
            .ensure_prepared_element_with_context(GROUP, 0, &root, &bounded, &mut images)
            .is_none());
        let short = atlas
            .ensure_prepared_element_with_context(GROUP, 1, &root, &bounded, &mut images)
            .unwrap();
        assert_ne!(short.quads[0].image, body.quads[0].image);
        assert_eq!(
            images.get(&short.quads[0].image).unwrap().sampler,
            images.get(&old[0].image).unwrap().sampler
        );
        assert!(atlas
            .ensure_prepared_element(GROUP, 0, &root, &mut images)
            .is_none());
        assert!(atlas.ensure_element(GROUP, 0, &root, &mut images).is_none());
        let old_after = atlas
            .ensure_prepared_element(GROUP, 1, &root, &mut images)
            .unwrap();
        assert_eq!(old_after[0].image, old[0].image);
        assert_eq!(old_after[0].uvs, old[0].uvs);
        assert_eq!(old_after[0].loaded_colors, old[0].loaded_colors);
        assert_eq!(old_after[0].material, old[0].material);
        assert_eq!(
            atlas.ensure_element(GROUP, 1, &root, &mut images).unwrap()[0].image,
            old_legacy[0].image
        );
        assert_eq!(
            crate::ui_element_atlas::UI_DAT_FILE_IDS,
            [13, 39542, 39551, 39560]
        );
    }
    #[test]
    fn missing_selected_texture_has_no_static_fallback_and_retries_only_on_new_source_arc() {
        let fixture = Fixture::new();
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let context = context(16, PreparedUiSampling::RepeatNearestMagLinearMin);
        assert!(atlas
            .ensure_prepared_element_with_context(GROUP, 0, &root, &context, &mut images)
            .is_none());
        fixture.write(16, &texture(THEME, 120));
        assert!(atlas
            .ensure_prepared_element_with_context(GROUP, 0, &root, &context, &mut images)
            .is_none());
        let replacement = fixture.root();
        let body = atlas
            .ensure_prepared_element_with_context(GROUP, 0, &replacement, &context, &mut images)
            .unwrap();
        assert_eq!(body.quads.len(), 2);
        atlas.ensure_prepared_element_with_context(
            GROUP,
            0,
            &UiElementDatRoot(None),
            &context,
            &mut images,
        );
        assert!(atlas.prepared_context_elements.is_empty());
        assert!(atlas.prepared_context_textures.is_empty());
        assert!(atlas.prepared_supplemental_dats.is_empty());
        let restored = atlas
            .ensure_prepared_element_with_context(GROUP, 0, &replacement, &context, &mut images)
            .unwrap();
        assert_ne!(body.quads[0].image, restored.quads[0].image);
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH and FFXI_TEST_THEME_FILE_ID for qualified October resources"]
    fn canonical_bodies_preserve_complete_components_full_texture_and_over_unit_magic_v() {
        let file_id = std::env::var("FFXI_TEST_THEME_FILE_ID")
            .expect("set explicit selected theme file ID")
            .parse::<u32>()
            .unwrap();
        assert!((14..=21).contains(&file_id));
        let root = UiElementDatRoot(Some(Arc::new(
            ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        )));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let context = context(file_id, PreparedUiSampling::RepeatNearestMagLinearMin);
        for (frame, parts, height) in [(5, 13, 106.0), (7, 17, 138.0)] {
            let body = atlas
                .ensure_prepared_element_with_context(
                    "menu    comwin",
                    frame,
                    &root,
                    &context,
                    &mut images,
                )
                .unwrap();
            assert_eq!(body.quads.len(), parts);
            assert_eq!(body.quads[0].rect.size(), Vec2::new(112.0, height));
            assert_eq!(body.quads[0].uvs[2].y, height / 128.0);
            assert_eq!(
                images.get(&body.quads[0].image).unwrap().size(),
                UVec2::splat(128)
            );
        }
    }

    fn bindings_sheet(frames: &[Vec<(&str, u16)>]) -> Vec<u8> {
        bindings_sheet_named(GROUP, frames)
    }
    fn bindings_sheet_named(group: &str, frames: &[Vec<(&str, u16)>]) -> Vec<u8> {
        let names = frames
            .iter()
            .flatten()
            .map(|(name, _)| *name)
            .collect::<std::collections::BTreeSet<_>>();
        let mut body = name(group).to_vec();
        body.push(names.len() as u8);
        for entry in names {
            body.extend(name(entry));
        }
        body.extend((frames.len() as u16).to_le_bytes());
        for frame in frames {
            body.push(frame.len() as u8);
            for (texture_name, height) in frame {
                body.extend(component(texture_name, *height));
            }
        }
        chunk(0x31, &body)
    }
    fn bindings(sources: &[(u32, &str)]) -> PreparedUiBindingsContext {
        PreparedUiBindingsContext {
            element_file_id: None,
            texture_sources: sources
                .iter()
                .map(|(file_id, name)| PreparedUiTextureSource {
                    file_id: *file_id,
                    name: (*name).into(),
                })
                .collect(),
            sampling: PreparedUiSampling::RepeatNearestMagLinearMin,
        }
    }
    fn pixel_tag(images: &Assets<Image>, quad: &PreparedUiQuad) -> u8 {
        images.get(&quad.image).unwrap().data.as_ref().unwrap()[1]
    }

    #[test]
    fn multiple_bindings_keep_static_components_and_ignore_unused_missing_sources() {
        const SECOND: &str = "menu    hfr1";
        const FONT: &str = "font    font";
        const MENU: &str = "menu    menu2fon";
        let fixture = Fixture::new();
        let mut sheet = bindings_sheet(&[
            vec![
                (THEME, 138),
                (SECOND, 16),
                (STATIC, 16),
                (FONT, 16),
                (MENU, 16),
            ],
            vec![(STATIC, 16)],
        ]);
        for (texture_name, tag) in [(THEME, 1), (SECOND, 2), (STATIC, 3), (FONT, 4), (MENU, 5)] {
            sheet.extend(texture(texture_name, tag));
        }
        fixture.write(13, &sheet);
        fixture.write(15, &texture(SECOND, 80));
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let context = bindings(&[(14, THEME), (15, SECOND), (16, "menu    unused")]);
        let body = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &context, &mut images)
            .unwrap();
        assert_eq!(body.quads.len(), 5);
        assert_eq!(body.sampling, PreparedUiSampling::RepeatNearestMagLinearMin);
        assert_eq!(
            body.quads
                .iter()
                .map(|quad| pixel_tag(&images, quad))
                .collect::<Vec<_>>(),
            [40, 80, 3, 4, 5]
        );
        assert_eq!(body.quads[0].uvs[3].y, 138.0 / 128.0);
        assert_eq!(
            images.get(&body.quads[0].image).unwrap().sampler,
            context.sampling.image_sampler()
        );
        assert!(!atlas.prepared_supplemental_dats.contains_key(&16));
        let repeated = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &context, &mut images)
            .unwrap();
        assert_eq!(repeated.quads[0].image, body.quads[0].image);
        let legacy = atlas
            .ensure_prepared_element(GROUP, 1, &root, &mut images)
            .unwrap();
        assert_eq!(pixel_tag(&images, &legacy[0]), 3);
        let old = atlas
            .ensure_prepared_element_with_context(
                GROUP,
                0,
                &root,
                &PreparedUiContext {
                    supplemental_texture: Some(PreparedUiTextureSource {
                        file_id: 14,
                        name: THEME.into(),
                    }),
                    sampling: context.sampling,
                },
                &mut images,
            )
            .unwrap();
        assert_eq!(pixel_tag(&images, &old.quads[1]), 2);
        let legacy_again = atlas
            .ensure_prepared_element(GROUP, 1, &root, &mut images)
            .unwrap();
        assert_eq!(legacy[0].image, legacy_again[0].image);
        let bounded = PreparedUiBindingsContext {
            sampling: PreparedUiSampling::BoundedLinearClamp,
            ..context.clone()
        };
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &bounded, &mut images)
            .is_none());
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 1, &root, &bounded, &mut images)
            .is_some());
    }

    #[test]
    fn explicit_element_source_wins_collisions_and_never_falls_back_for_missing_groups() {
        let fixture = Fixture::new();
        let mut selected = bindings_sheet(&[vec![(THEME, 32), (STATIC, 16)]]);
        selected.extend(texture(THEME, 40));
        fixture.write(14, &selected);
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let mut context = bindings(&[(15, THEME)]);
        context.element_file_id = Some(14);
        let chosen = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &context, &mut images)
            .unwrap();
        assert_eq!(chosen.quads[0].rect.height(), 32.0);
        assert_eq!(pixel_tag(&images, &chosen.quads[0]), 80);
        assert_eq!(pixel_tag(&images, &chosen.quads[1]), 2);
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 1, &root, &context, &mut images)
            .is_none());
        let own_binding = PreparedUiBindingsContext {
            texture_sources: vec![PreparedUiTextureSource {
                file_id: 14,
                name: THEME.into(),
            }],
            ..context.clone()
        };
        let own_selected = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &own_binding, &mut images)
            .unwrap();
        assert_eq!(pixel_tag(&images, &own_selected.quads[0]), 40);
        assert_ne!(own_selected.quads[0].image, chosen.quads[0].image);
        let absent_group = PreparedUiBindingsContext {
            element_file_id: Some(15),
            ..context.clone()
        };
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &absent_group, &mut images)
            .is_none());
        let absent_file = PreparedUiBindingsContext {
            element_file_id: Some(16),
            ..context.clone()
        };
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &absent_file, &mut images)
            .is_none());
        let static_context = PreparedUiBindingsContext {
            element_file_id: None,
            ..context.clone()
        };
        let ordinary = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &static_context, &mut images)
            .unwrap();
        assert_eq!(ordinary.quads[0].rect.height(), 138.0);
        assert_ne!(ordinary.quads[0].image, chosen.quads[0].image);
        let no_selected_texture = PreparedUiBindingsContext {
            texture_sources: Vec::new(),
            ..context
        };
        let own_texture = atlas
            .ensure_prepared_element_with_bindings(
                GROUP,
                0,
                &root,
                &no_selected_texture,
                &mut images,
            )
            .unwrap();
        assert_eq!(pixel_tag(&images, &own_texture.quads[0]), 40);
    }

    #[test]
    fn duplicate_binding_names_reject_before_source_cache_or_image_mutation() {
        let fixture = Fixture::new();
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        for sources in [
            vec![(14, THEME), (15, THEME)],
            vec![(14, THEME), (14, THEME)],
        ] {
            assert!(atlas
                .ensure_prepared_element_with_bindings(
                    GROUP,
                    0,
                    &root,
                    &bindings(&sources),
                    &mut images
                )
                .is_none());
            assert!(atlas.source.is_none());
            assert!(atlas.prepared_bindings_elements.is_empty());
            assert!(atlas.prepared_bindings_textures.is_empty());
            assert!(atlas.prepared_supplemental_dats.is_empty());
            assert!(images.is_empty());
        }
        assert!(atlas
            .ensure_prepared_element_with_bindings(
                GROUP,
                0,
                &root,
                &bindings(&[(14, THEME)]),
                &mut images
            )
            .is_some());
    }

    #[test]
    fn missing_used_binding_is_scoped_and_replacement_resets_all_binding_caches() {
        let fixture = Fixture::new();
        let mut sheet = bindings_sheet(&[vec![(THEME, 138)], vec![(STATIC, 16)]]);
        sheet.extend(texture(THEME, 1));
        sheet.extend(texture(STATIC, 2));
        fixture.write(13, &sheet);
        fixture.write(14, &texture("menu    other", 40));
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let context = bindings(&[(14, THEME)]);
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &context, &mut images)
            .is_none());
        let unrelated = atlas
            .ensure_prepared_element_with_bindings(GROUP, 1, &root, &context, &mut images)
            .unwrap();
        assert_eq!(pixel_tag(&images, &unrelated.quads[0]), 2);
        fixture.write(14, &texture(THEME, 120));
        assert!(atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &context, &mut images)
            .is_none());
        let replacement = fixture.root();
        let restored = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &replacement, &context, &mut images)
            .unwrap();
        assert_eq!(pixel_tag(&images, &restored.quads[0]), 120);
        assert!(atlas
            .ensure_prepared_element_with_bindings(
                GROUP,
                0,
                &UiElementDatRoot(None),
                &context,
                &mut images
            )
            .is_none());
        assert!(atlas.prepared_bindings_elements.is_empty());
        assert!(atlas.prepared_bindings_textures.is_empty());
        assert!(atlas.prepared_supplemental_dats.is_empty());
        let again = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &replacement, &context, &mut images)
            .unwrap();
        assert_ne!(again.quads[0].image, restored.quads[0].image);
    }

    #[test]
    fn binding_texture_cache_preserves_each_groups_own_file_and_explicit_source_changes() {
        const OTHER_GROUP: &str = "menu    other";
        let fixture = Fixture::new();
        let count = 39543;
        std::fs::write(fixture.0.join("VTABLE.DAT"), vec![1; count]).unwrap();
        let mut files = vec![0; count * 2];
        for (id, location) in [(13, 13u16), (14, 14), (15, 15), (39542, 16)] {
            files[id * 2..id * 2 + 2].copy_from_slice(&location.to_le_bytes());
        }
        std::fs::write(fixture.0.join("FTABLE.DAT"), files).unwrap();
        let mut first = bindings_sheet_named(GROUP, &[vec![(THEME, 16)]]);
        first.extend(texture(THEME, 11));
        fixture.write(13, &first);
        let mut second = bindings_sheet_named(OTHER_GROUP, &[vec![(THEME, 16)]]);
        second.extend(texture(THEME, 99));
        second.extend(bindings_sheet_named(
            GROUP,
            &[vec![(THEME, 16)], vec![(THEME, 32)]],
        ));
        fixture.write(16, &second);
        let root = fixture.root();
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let ordinary = bindings(&[]);
        let first = atlas
            .ensure_prepared_element_with_bindings(GROUP, 0, &root, &ordinary, &mut images)
            .unwrap();
        let second = atlas
            .ensure_prepared_element_with_bindings(OTHER_GROUP, 0, &root, &ordinary, &mut images)
            .unwrap();
        assert_eq!(pixel_tag(&images, &first.quads[0]), 11);
        assert_eq!(pixel_tag(&images, &second.quads[0]), 99);
        assert_ne!(first.quads[0].image, second.quads[0].image);
        let later_frame = atlas
            .ensure_prepared_element_with_bindings(GROUP, 1, &root, &ordinary, &mut images)
            .unwrap();
        assert_eq!(pixel_tag(&images, &later_frame.quads[0]), 99);
        assert_eq!(later_frame.quads[0].rect.height(), 32.0);
        assert_ne!(later_frame.quads[0].image, first.quads[0].image);
        let again = atlas
            .ensure_prepared_element_with_bindings(OTHER_GROUP, 0, &root, &ordinary, &mut images)
            .unwrap();
        assert_eq!(again.quads[0].image, second.quads[0].image);
        for (file, tag) in [(14, 40), (15, 80)] {
            let selected = bindings(&[(file, THEME)]);
            for group in [GROUP, OTHER_GROUP] {
                let output = atlas
                    .ensure_prepared_element_with_bindings(group, 0, &root, &selected, &mut images)
                    .unwrap();
                assert_eq!(pixel_tag(&images, &output.quads[0]), tag);
                assert_ne!(output.quads[0].image, first.quads[0].image);
                assert_ne!(output.quads[0].image, second.quads[0].image);
            }
        }
        let retained = atlas
            .ensure_prepared_element_with_bindings(OTHER_GROUP, 0, &root, &ordinary, &mut images)
            .unwrap();
        assert_eq!(retained.quads[0].image, second.quads[0].image);
    }
}
