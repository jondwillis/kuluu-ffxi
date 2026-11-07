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
}
impl PreparedUiSampling {
    pub fn image_sampler(self) -> ImageSampler {
        match self {
            Self::BoundedLinearClamp => ImageSampler::linear(),
            Self::RepeatNearestMagLinearMin => ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                mag_filter: ImageFilterMode::Nearest,
                min_filter: ImageFilterMode::Linear,
                ..Default::default()
            }),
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
#[derive(Debug, Clone)]
pub struct PreparedUiElement {
    pub quads: Vec<PreparedUiQuad>,
    pub sampling: PreparedUiSampling,
}

impl UiElementAtlas {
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
                        material: PreparedUiMaterial {
                            alpha_blend_enabled: component.alpha_blend_enabled,
                            source_blend_factor: component.source_blend_factor,
                            dest_blend_factor: component.dest_blend_factor,
                            blend_operation: component.blend_operation,
                        },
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
}

fn context_uvs(
    size: UVec2,
    rect: [u16; 4],
    flip: u8,
    sampling: PreparedUiSampling,
) -> Option<[Vec2; 4]> {
    if sampling == PreparedUiSampling::BoundedLinearClamp {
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
}
