mod context;
pub use context::{
    PreparedUiBindingsContext, PreparedUiContext, PreparedUiElement, PreparedUiSampling,
    PreparedUiTextureSource,
};

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::ui_element::BlendFactor;

use super::{find_texture, find_ui_element_group, quad_layout, UiElementAtlas, UiElementDatRoot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedUiMaterial {
    pub alpha_blend_enabled: bool,
    pub source_blend_factor: BlendFactor,
    pub dest_blend_factor: BlendFactor,
    pub blend_operation: BlendFactor,
}

#[derive(Clone, Debug)]
pub struct PreparedUiQuad {
    pub image: Handle<Image>,
    pub rect: Rect,
    pub rotation: Rot2,
    /// Normalized full-texture UVs in top-left, top-right, bottom-left, bottom-right order.
    pub uvs: [Vec2; 4],
    /// Adjusted RGBA bytes, before per-draw tint or texture-stage operations.
    pub loaded_colors: [[u8; 4]; 4],
    /// Parsed shape metadata; direct semantic quads have no authored material.
    pub material: Option<PreparedUiMaterial>,
}

/// Applies the observed shape-loader byte adjustment once, before draw tinting.
pub fn load_corner_rgba(raw: [u8; 4]) -> [u8; 4] {
    let mut loaded = raw;
    for channel in &mut loaded[..3] {
        *channel = channel.saturating_add(1);
    }
    loaded[3] = match raw[3] {
        0 | 255 => raw[3],
        alpha => ((u16::from(alpha) + 1) * 3 / 2).min(255) as u8,
    };
    loaded
}

/// Packed ARGB tint operates on loaded bytes, with truncation before interpolation.
pub fn tint_loaded_rgba(loaded: [u8; 4], tint_argb: u32) -> [u8; 4] {
    [16, 8, 0, 24].map(|shift| {
        let index = match shift {
            16 => 0,
            8 => 1,
            0 => 2,
            _ => 3,
        };
        (u32::from(loaded[index]) * ((tint_argb >> shift) & 255) / 128).min(255) as u8
    })
}

impl UiElementAtlas {
    /// Returns full UNORM textures and loaded corners without choosing a material interpretation.
    pub fn ensure_prepared_element(
        &mut self,
        group: &str,
        index: usize,
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<PreparedUiQuad>> {
        #[cfg(any(test, feature = "test-support"))]
        self.record_access(group, None);
        self.sync_source(root);
        let key = (group.to_owned(), index);
        if let Some(cached) = self.prepared.get(&key) {
            return cached.clone();
        }
        root.0.as_ref()?;
        let dats = self.ensure_dats(root).to_vec();
        let result = (|| {
            let (bytes, element) = dats.iter().find_map(|bytes| {
                let resource = find_ui_element_group(bytes, group)?;
                Some((bytes, resource.elements.get(index)?.clone()))
            })?;
            element
                .components
                .iter()
                .map(|component| {
                    let texture = find_texture(bytes, &component.texture_ref).or_else(|| {
                        dats.iter()
                            .find_map(|other| find_texture(other, &component.texture_ref))
                    })?;
                    let size = UVec2::new(texture.width, texture.height);
                    let uvs = source_uvs(
                        size,
                        [
                            component.uv_offset_x,
                            component.uv_offset_y,
                            component.uv_width,
                            component.uv_height,
                        ],
                        component.flip_mode,
                    )?;
                    let image =
                        if let Some(image) = self.prepared_textures.get(&component.texture_ref) {
                            image.clone()?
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
                            image.sampler = ImageSampler::linear();
                            let handle = images.add(image);
                            self.prepared_textures
                                .insert(component.texture_ref.clone(), Some(handle.clone()));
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
        self.prepared.insert(key, result.clone());
        result
    }
}

fn source_uvs(size: UVec2, rect: [u16; 4], flip: u8) -> Option<[Vec2; 4]> {
    let [x, y, width, height] = rect.map(u32::from);
    if size.x == 0 || size.y == 0 || x + width > size.x || y + height > size.y || flip > 3 {
        return None;
    }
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

    #[test]
    fn canonical_loaded_corners_and_tints_preserve_exact_byte_order() {
        for (raw, loaded, mp, low) in [
            (
                [96, 32, 32, 112],
                [97, 33, 33, 169],
                [97, 57, 33, 169],
                [0, 24, 45, 169],
            ),
            (
                [96, 24, 24, 96],
                [97, 25, 25, 145],
                [97, 43, 25, 145],
                [0, 18, 34, 145],
            ),
        ] {
            assert_eq!(load_corner_rgba(raw), loaded);
            assert_eq!(tint_loaded_rgba(loaded, 0x8080_8080), loaded);
            assert_eq!(tint_loaded_rgba(loaded, 0x8080_e080), mp);
            assert_eq!(tint_loaded_rgba(loaded, 0x8000_60b0), low);
            assert_eq!(loaded, load_corner_rgba(raw));
        }
    }

    #[test]
    fn loader_boundaries_and_zero_tint_are_not_applied_in_reverse_order() {
        for (alpha, expected) in [(0, 0), (1, 3), (169, 255), (255, 255)] {
            assert_eq!(
                load_corner_rgba([0, 255, 127, alpha]),
                [1, 255, 128, expected]
            );
        }
        let raw = [96, 32, 32, 112];
        let loaded = load_corner_rgba(raw);
        assert_eq!(tint_loaded_rgba(loaded, 0), [0; 4]);
        assert_eq!(tint_loaded_rgba(loaded, 0xffff_ffff), [193, 65, 65, 255]);
        assert_ne!(
            tint_loaded_rgba(loaded, 0x8000_60b0),
            load_corner_rgba(tint_loaded_rgba(raw, 0x8000_60b0))
        );
    }
    #[test]
    fn normalized_uvs_preserve_neighboring_sheet_texels_and_all_flips() {
        let uvs = source_uvs(UVec2::splat(64), [0, 1, 64, 6], 0).unwrap();
        assert_eq!(
            uvs,
            [
                Vec2::new(0.0, 1.0 / 64.0),
                Vec2::new(1.0, 1.0 / 64.0),
                Vec2::new(0.0, 7.0 / 64.0),
                Vec2::new(1.0, 7.0 / 64.0)
            ]
        );
        for (flip, indices) in [(1, [1, 0, 3, 2]), (2, [2, 3, 0, 1]), (3, [3, 2, 1, 0])] {
            assert_eq!(
                source_uvs(UVec2::splat(64), [0, 1, 64, 6], flip).unwrap(),
                indices.map(|i| uvs[i])
            );
        }
        assert!(source_uvs(UVec2::splat(64), [1, 1, 64, 6], 0).is_none());
        assert!(source_uvs(UVec2::ZERO, [0, 0, 1, 1], 0).is_none());
    }

    #[test]
    fn prepared_caches_follow_source_identity_without_erasing_same_source_entries() {
        use std::sync::Arc;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "kuluu-prepared-ui-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let root = Arc::new(
            ffxi_dat::DatRoot::open(&path)
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let mut atlas = UiElementAtlas::default();
        atlas.sync_source(&UiElementDatRoot(Some(root.clone())));
        atlas.prepared.insert(("test".into(), 0), Some(Vec::new()));
        atlas
            .prepared_textures
            .insert("test texture".into(), Some(Handle::default()));
        atlas
            .elements
            .insert(("legacy".into(), 0), Some(Vec::new()));
        atlas.sync_source(&UiElementDatRoot(Some(root)));
        assert_eq!(atlas.prepared.len(), 1);
        assert_eq!(atlas.prepared_textures.len(), 1);
        assert_eq!(atlas.elements.len(), 1);
        let replacement = Arc::new(
            ffxi_dat::DatRoot::open(&path)
                .unwrap()
                .with_overlays(Vec::new()),
        );
        atlas.sync_source(&UiElementDatRoot(Some(replacement)));
        assert!(atlas.prepared.is_empty());
        assert!(atlas.prepared_textures.is_empty());
        atlas.prepared.insert(("test".into(), 0), Some(Vec::new()));
        atlas.sync_source(&UiElementDatRoot(None));
        assert!(atlas.prepared.is_empty());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn installed_gauge_preparation_uses_one_full_unorm_sheet_when_configured() {
        let Some(path) = std::env::var_os("FFXI_DAT_PATH") else {
            return;
        };
        let root = UiElementDatRoot(Some(std::sync::Arc::new(
            ffxi_dat::DatRoot::open(path)
                .unwrap()
                .with_overlays(Vec::new()),
        )));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let quads = atlas
            .ensure_prepared_element("menu    windowps", 97, &root, &mut images)
            .expect("configured install must provide canonical gauge art");
        assert_eq!(quads.len(), 1);
        assert_eq!(quads[0].rect.size(), Vec2::new(64.0, 6.0));
        let image = images.get(&quads[0].image).unwrap();
        assert_eq!(image.size(), UVec2::splat(64));
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(
            quads[0].uvs,
            source_uvs(UVec2::splat(64), [0, 1, 64, 6], 0).unwrap()
        );
        let count = images.len();
        let again = atlas
            .ensure_prepared_element("menu    windowps", 97, &root, &mut images)
            .unwrap();
        assert_eq!(again[0].image, quads[0].image);
        assert_eq!(images.len(), count);
        let labels = atlas
            .ensure_prepared_element("menu    framesus", 8, &root, &mut images)
            .expect("configured English install must provide labels and tracks");
        assert!(!labels.is_empty());
        let mut unique: std::collections::HashSet<_> =
            labels.iter().map(|quad| quad.image.id()).collect();
        assert!(
            unique.len() < labels.len(),
            "components must share full-sheet handles"
        );
        unique.insert(quads[0].image.id());
        assert_eq!(images.len(), unique.len());
    }
}
