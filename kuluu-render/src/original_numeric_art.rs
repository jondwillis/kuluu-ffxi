//! Original battle numerals provide prepared art without creating a surface or choosing update cadence.

use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::ui_element::BlendFactor;
use ffxi_dat::DatRoot;

use crate::byte_space_ui::{ByteSpaceUiBlend, ByteSpaceUiQuad};
use crate::ui_element_atlas::{PreparedUiQuad, UiElementAtlas, UiElementDatRoot};

pub const NUMERIC_GROUP: &str = "font    fontshp ";
pub const NUMERIC_TINT: u32 = 0xc080_8080;

/// Runs before feature presenters consume source-coherent numeral art.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OriginalNumericArtSet;

pub struct OriginalNumericArtPlugin;

impl Plugin for OriginalNumericArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OriginalNumericArt>().add_systems(
            Update,
            prepare_art
                .run_if(crate::ui_font::client_dat_lettering)
                .in_set(OriginalNumericArtSet),
        );
    }
}

/// Structural asset readiness only. The panel gate separately validates emitted GPU draws.
#[derive(Resource, Default)]
pub struct OriginalNumericArt {
    source: Option<Arc<DatRoot>>,
    glyphs: Option<Vec<PreparedUiQuad>>,
    revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumericGlyphPlacement {
    pub element: usize,
    pub offset: Vec2,
}

#[derive(Clone)]
pub struct NumericArtDraw {
    pub element: usize,
    pub rect: Rect,
    pub quad: ByteSpaceUiQuad,
}

/// Returns units-first draws. Spaces retain their original advance and transparent coverage.
pub fn numeric_placements(value: u32) -> Vec<NumericGlyphPlacement> {
    let text = format!("{value:4}");
    let mut x = 0.0;
    text.bytes()
        .rev()
        .map(|character| {
            let (element, advance) = if character == b' ' {
                (0, 3.0)
            } else {
                (16 + usize::from(character - b'0'), 8.0)
            };
            x -= advance;
            NumericGlyphPlacement {
                element,
                offset: Vec2::new(x, 0.0),
            }
        })
        .collect()
}

impl OriginalNumericArt {
    pub fn is_ready(&self) -> bool {
        self.glyphs.is_some()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Rejects cached art when the selected source changed after asset preparation.
    pub fn matches_source(&self, root: &UiElementDatRoot) -> bool {
        match (self.source.as_ref(), root.0.as_ref()) {
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        }
    }

    /// Emits no fallback. Each returned quad belongs in the complete panel's required draw list.
    pub fn emit(&self, value: u32, right_anchor: Vec2) -> Option<Vec<NumericArtDraw>> {
        self.emit_placements(numeric_placements(value), right_anchor, NUMERIC_TINT)
    }

    /// Emits only decimal digits, with caller-selected modulation and the shared original advances.
    pub fn emit_unpadded(
        &self,
        value: u32,
        right_anchor: Vec2,
        tint_argb: u32,
    ) -> Option<Vec<NumericArtDraw>> {
        let placements = value
            .to_string()
            .bytes()
            .rev()
            .enumerate()
            .map(|(index, ch)| NumericGlyphPlacement {
                element: 16 + usize::from(ch - b'0'),
                offset: Vec2::new(-8.0 * (index + 1) as f32, 0.0),
            })
            .collect::<Vec<_>>();
        self.emit_placements(placements, right_anchor, tint_argb)
    }

    fn emit_placements(
        &self,
        placements: Vec<NumericGlyphPlacement>,
        right_anchor: Vec2,
        tint_argb: u32,
    ) -> Option<Vec<NumericArtDraw>> {
        let glyphs = self.glyphs.as_ref()?;
        Some(
            placements
                .into_iter()
                .map(|placement| {
                    let slot = if placement.element == 0 {
                        0
                    } else {
                        placement.element - 15
                    };
                    let prepared = glyphs[slot].clone();
                    let origin = right_anchor + placement.offset;
                    NumericArtDraw {
                        element: placement.element,
                        rect: Rect::from_corners(
                            origin + prepared.rect.min,
                            origin + prepared.rect.max,
                        ),
                        quad: ByteSpaceUiQuad {
                            prepared,
                            tint_argb,
                            blend: if placement.element == 0 {
                                ByteSpaceUiBlend::SourceAlphaAdditive
                            } else {
                                ByteSpaceUiBlend::SourceAlphaOver
                            },
                        },
                    }
                })
                .collect(),
        )
    }

    fn sync_source(&mut self, source: Option<&Arc<DatRoot>>) {
        let unchanged = match (self.source.as_ref(), source) {
            (None, None) => true,
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        };
        if !unchanged {
            self.source = source.cloned();
            self.glyphs = None;
            self.revision = self
                .revision
                .checked_add(1)
                .expect("numeric art revision exhausted");
        }
    }
}

// Legacy selector names identify accepted font tuples. Draw roles carry the observed blend equations.
fn supported_glyph(quad: &PreparedUiQuad, space: bool) -> bool {
    let Some(material) = quad.material else {
        return false;
    };
    quad.rect.min.is_finite()
        && quad.rect.max.is_finite()
        && quad.rect.size().cmpgt(Vec2::ZERO).all()
        && quad.rotation == Rot2::IDENTITY
        && quad.uvs.iter().all(|uv| uv.is_finite())
        && material.alpha_blend_enabled
        && material.source_blend_factor == BlendFactor::Texture
        && material.dest_blend_factor
            == if space {
                BlendFactor::Zero
            } else {
                BlendFactor::Frame
            }
        && material.blend_operation == BlendFactor::Frame
}

fn prepare_art(
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut art: ResMut<OriginalNumericArt>,
) {
    art.sync_source(root.as_ref().and_then(|root| root.0.as_ref()));
    let (Some(root), Some(mut atlas), Some(mut images)) = (root, atlas, images) else {
        art.glyphs = None;
        return;
    };
    if art.glyphs.as_ref().is_some_and(|glyphs| {
        glyphs
            .iter()
            .any(|glyph| !images.contains(glyph.image.id()))
    }) {
        art.glyphs = None;
    }
    if art.glyphs.is_some() || root.0.is_none() {
        return;
    }
    art.glyphs = std::iter::once(0)
        .chain(16..26)
        .map(|element| {
            let mut quads =
                atlas.ensure_prepared_element(NUMERIC_GROUP, element, &root, &mut images)?;
            if quads.len() != 1 || !supported_glyph(&quads[0], element == 0) {
                return None;
            }
            quads.pop()
        })
        .collect::<Option<Vec<_>>>()
        .filter(|glyphs| glyphs.iter().all(|glyph| images.contains(glyph.image.id())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_element_atlas::{tint_loaded_rgba, PreparedUiMaterial};

    fn glyph(space: bool) -> PreparedUiQuad {
        PreparedUiQuad {
            image: Handle::default(),
            rect: Rect::from_corners(
                Vec2::ZERO,
                if space {
                    Vec2::new(4.0, 8.0)
                } else {
                    Vec2::new(9.0, 11.0)
                },
            ),
            rotation: Rot2::IDENTITY,
            uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
            loaded_colors: [[128, 128, 128, 192]; 4],
            material: Some(PreparedUiMaterial {
                alpha_blend_enabled: true,
                source_blend_factor: BlendFactor::Texture,
                dest_blend_factor: if space {
                    BlendFactor::Zero
                } else {
                    BlendFactor::Frame
                },
                blend_operation: BlendFactor::Frame,
            }),
        }
    }

    #[test]
    fn original_fields_keep_units_first_order_overlap_spaces_and_unbounded_hp_mp_digits() {
        for (value, elements, lefts) in [
            (30, vec![16, 19, 0, 0], vec![131.0, 123.0, 120.0, 117.0]),
            (12, vec![18, 17, 0, 0], vec![131.0, 123.0, 120.0, 117.0]),
            (134, vec![20, 19, 17, 0], vec![131.0, 123.0, 115.0, 112.0]),
            (0, vec![16, 0, 0, 0], vec![131.0, 128.0, 125.0, 122.0]),
            (
                12345,
                vec![21, 20, 19, 18, 17],
                vec![131.0, 123.0, 115.0, 107.0, 99.0],
            ),
        ] {
            let art = OriginalNumericArt {
                glyphs: Some(
                    std::iter::once(glyph(true))
                        .chain((0..10).map(|_| glyph(false)))
                        .collect(),
                ),
                ..Default::default()
            };
            let draws = art.emit(value, Vec2::new(139.0, 55.0)).unwrap();
            assert_eq!(
                draws.iter().map(|draw| draw.element).collect::<Vec<_>>(),
                elements
            );
            assert_eq!(
                draws.iter().map(|draw| draw.rect.min.x).collect::<Vec<_>>(),
                lefts
            );
            assert!(draws.iter().all(|draw| draw.rect.min.y == 55.0));
            for draw in draws {
                let space = draw.element == 0;
                assert_eq!(
                    draw.quad.blend,
                    if space {
                        ByteSpaceUiBlend::SourceAlphaAdditive
                    } else {
                        ByteSpaceUiBlend::SourceAlphaOver
                    }
                );
                assert_eq!(
                    draw.rect.size(),
                    if space {
                        Vec2::new(4.0, 8.0)
                    } else {
                        Vec2::new(9.0, 11.0)
                    }
                );
                assert_eq!(
                    tint_loaded_rgba(draw.quad.prepared.loaded_colors[0], draw.quad.tint_argb),
                    [128, 128, 128, 255]
                );
            }
        }
    }

    #[test]
    fn baseline_lettering_reads_no_glyph_bitmap_while_comparison_does() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let ready = |lettering: crate::ui_font::HudLettering| {
            let mut app = App::new();
            app.add_plugins(OriginalNumericArtPlugin)
                .insert_resource(lettering)
                .init_resource::<UiElementAtlas>()
                .init_resource::<Assets<Image>>()
                .insert_resource(UiElementDatRoot(Some(root.clone())));
            app.update();
            let images = app.world().resource::<Assets<Image>>().len();
            (
                app.world().resource::<OriginalNumericArt>().is_ready(),
                images,
            )
        };
        assert_eq!(ready(crate::ui_font::HudLettering::Owned), (false, 0));
        assert!(ready(crate::ui_font::HudLettering::ClientDat).0);
    }

    #[test]
    fn omission_and_missing_providers_never_claim_art_or_emit_fallback() {
        let mut omitted = App::new();
        omitted.update();
        assert!(!omitted.world().contains_resource::<OriginalNumericArt>());
        let mut app = App::new();
        app.add_plugins(OriginalNumericArtPlugin);
        app.update();
        let art = app.world().resource::<OriginalNumericArt>();
        assert!(!art.is_ready());
        assert!(art.emit(30, Vec2::ZERO).is_none());
    }

    #[test]
    fn same_path_source_replacement_and_provider_loss_clear_seeded_art() {
        let path = std::env::temp_dir().join(format!(
            "kuluu-numeral-source-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let source = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let replacement = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let mut art = OriginalNumericArt::default();
        art.sync_source(Some(&source));
        let revision = art.revision();
        assert!(art.matches_source(&UiElementDatRoot(Some(source.clone()))));
        assert!(!art.matches_source(&UiElementDatRoot(Some(replacement.clone()))));
        assert!(!art.matches_source(&UiElementDatRoot(None)));
        art.glyphs = Some(vec![glyph(true)]);
        art.sync_source(Some(&source));
        assert!(art.is_ready());
        assert_eq!(art.revision(), revision);
        art.sync_source(Some(&replacement));
        assert!(!art.is_ready());
        assert_eq!(art.revision(), revision + 1);
        art.glyphs = Some(vec![glyph(true)]);
        art.sync_source(None);
        assert!(!art.is_ready());
        assert!(!art.matches_source(&UiElementDatRoot(Some(source.clone()))));
        assert_eq!(art.revision(), revision + 2);
        let mut app = App::new();
        app.add_plugins(OriginalNumericArtPlugin);
        app.world_mut().resource_mut::<OriginalNumericArt>().glyphs = Some(vec![glyph(true)]);
        app.update();
        assert!(!app.world().resource::<OriginalNumericArt>().is_ready());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    #[ignore = "Requires explicit FFXI_DAT_PATH to the observed original resources"]
    fn installed_original_art_preserves_all_selectors_uvs_corners_and_materials() {
        let source = Arc::new(
            DatRoot::open(
                std::env::var_os("FFXI_DAT_PATH").expect("original resource path required"),
            )
            .unwrap()
            .with_overlays(Vec::new()),
        );
        let mut app = App::new();
        app.add_plugins(OriginalNumericArtPlugin)
            .insert_resource(UiElementDatRoot(Some(source)))
            .init_resource::<UiElementAtlas>()
            .init_resource::<Assets<Image>>();
        app.update();
        app.world_mut().resource_scope(|world, mut atlas: Mut<UiElementAtlas>| {
            let root = world.resource::<UiElementDatRoot>().clone();
            for (file_id, bytes) in crate::ui_element_atlas::read_ui_dats(root.0.as_ref().unwrap()) {
                if let Some(group) = ffxi_dat::ui_element::find_ui_element_group(&bytes, NUMERIC_GROUP) {
                    eprintln!("numeric group source file_id={file_id} elements={}", group.elements.len());
                    for element in std::iter::once(0).chain(16..26) {
                        eprintln!("source file_id={file_id} element={element} authored={:?}", group.elements.get(element));
                    }
                }
            }
            let mut images = world.resource_mut::<Assets<Image>>();
            for element in std::iter::once(0).chain(16..26) {
                let resolved = atlas.ensure_prepared_element(NUMERIC_GROUP, element, &root, &mut images);
                eprintln!("prepared element={element} quads={resolved:?}");
                if let Some(quads) = resolved {
                    for (index, quad) in quads.iter().enumerate() {
                        eprintln!("element={element} component={index} supported={} finite_min={} finite_max={} positive_size={} identity_rotation={} finite_uv={} alpha_blend={:?} source={:?} destination={:?} operation={:?}",
                            supported_glyph(quad, element == 0), quad.rect.min.is_finite(), quad.rect.max.is_finite(),
                            quad.rect.size().cmpgt(Vec2::ZERO).all(), quad.rotation == Rot2::IDENTITY,
                            quad.uvs.iter().all(|uv| uv.is_finite()), quad.material.map(|material| material.alpha_blend_enabled),
                            quad.material.map(|material| material.source_blend_factor), quad.material.map(|material| material.dest_blend_factor), quad.material.map(|material| material.blend_operation));
                    }
                }
            }
        });
        let art = app.world().resource::<OriginalNumericArt>();
        assert!(
            art.is_ready(),
            "all eleven required original glyphs must resolve"
        );
        let glyphs = art.glyphs.as_ref().unwrap();
        assert_eq!(glyphs.len(), 11);
        let images = app.world().resource::<Assets<Image>>();
        for (index, glyph) in glyphs.iter().enumerate() {
            let space = index == 0;
            assert!(supported_glyph(glyph, space));
            assert_eq!(
                glyph.rect.size(),
                if space {
                    Vec2::new(4.0, 8.0)
                } else {
                    Vec2::new(9.0, 11.0)
                }
            );
            assert_eq!(glyph.loaded_colors, [[128, 128, 128, 192]; 4]);
            let image = images.get(&glyph.image).unwrap();
            assert_eq!(image.texture_descriptor.size.width, 256);
            assert_eq!(image.texture_descriptor.size.height, 256);
            assert_eq!(
                image.texture_descriptor.format,
                bevy::render::render_resource::TextureFormat::Rgba8Unorm
            );
            let source_size = (glyph.uvs[3] - glyph.uvs[0]) * Vec2::splat(256.0);
            assert_eq!(
                source_size,
                if space {
                    Vec2::new(4.0, 8.0)
                } else {
                    Vec2::new(19.0, 23.0)
                }
            );
            assert_eq!(glyph.image, glyphs[0].image);
        }
        for value in 0..10 {
            let draw = art.emit(value, Vec2::ZERO).unwrap();
            assert_eq!(draw[0].element, 16 + value as usize);
            assert_eq!(draw[0].quad.blend, ByteSpaceUiBlend::SourceAlphaOver);
            assert_eq!(draw.len(), 4);
        }
    }

    #[test]
    fn unsupported_material_or_geometry_cannot_claim_readiness() {
        assert!(supported_glyph(&glyph(false), false));
        assert!(supported_glyph(&glyph(true), true));
        for space in [false, true] {
            let mut direct = glyph(space);
            direct.material = None;
            assert!(!supported_glyph(&direct, space));
        }
        let mut invalid = glyph(false);
        invalid.material.as_mut().unwrap().dest_blend_factor = BlendFactor::Texture;
        assert!(!supported_glyph(&invalid, false));
        invalid.material.as_mut().unwrap().dest_blend_factor = BlendFactor::Zero;
        assert!(!supported_glyph(&invalid, false));
        invalid = glyph(false);
        invalid.rect.max.x = f32::NAN;
        assert!(!supported_glyph(&invalid, false));
    }
    #[test]
    fn unpadded_fields_reuse_digit_art_without_spaces_or_battle_tint() {
        let art = OriginalNumericArt {
            glyphs: Some(
                std::iter::once(glyph(true))
                    .chain((0..10).map(|_| glyph(false)))
                    .collect(),
            ),
            ..default()
        };
        let draws = art
            .emit_unpadded(26, Vec2::new(122.0, 54.0), 0x8080_8080)
            .unwrap();
        assert_eq!(
            draws.iter().map(|draw| draw.element).collect::<Vec<_>>(),
            vec![22, 18]
        );
        assert_eq!(
            draws.iter().map(|draw| draw.rect.min.x).collect::<Vec<_>>(),
            vec![114.0, 106.0]
        );
        assert!(draws.iter().all(|draw| draw.quad.tint_argb == 0x8080_8080));
        assert_eq!(
            art.emit_unpadded(0, Vec2::ZERO, 0x8080_8080).unwrap().len(),
            1
        );
        assert_eq!(art.emit(26, Vec2::ZERO).unwrap().len(), 4);
    }
}
