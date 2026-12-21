//! Additive text glyphs on the byte-space patch path.
//!
//! The reference adds a log glyph to the bytes under it: each channel becomes
//! clamp(background + tint x coverage), with a tint that can exceed 255
//! (docs/font-colors-level-to-pixel-sweep-paired-check-implement-846d-w42-20261220.json).
//! Bevy text blends in linear space and clamps its colour, so tinted spans
//! draw here instead. The span's own `TextColor` should be transparent.

use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::text::{ComputedTextBlock, TextLayoutInfo};
use bevy::ui::{CalculatedClip, ComputedStackIndex, ComputedUiTargetCamera, UiGlobalTransform};
use bevy::ui_render::UiCameraMap;

use super::{clip_corners, ByteSpaceUiBlend, ExtractedQuad, ExtractedQuads, Vertex};
use bevy::render::Extract;

/// A text root whose spans with [`ByteSpaceGlyphTint`] draw additively in byte space.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ByteSpaceUiText;

/// The additive colour of one span of a [`ByteSpaceUiText`] root, in sRGB
/// byte units per channel. Values above 255 stay unclamped, so a partly
/// covered pixel can still saturate.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteSpaceGlyphTint(pub [u16; 3]);

impl ByteSpaceGlyphTint {
    fn vertex_color(self) -> Vec4 {
        let [r, g, b] = self.0.map(|v| f32::from(v) / 255.0);
        Vec4::new(r, g, b, 1.0)
    }
}

type TextRoot = (
    Entity,
    &'static ComputedNode,
    &'static ComputedStackIndex,
    &'static UiGlobalTransform,
    &'static InheritedVisibility,
    &'static ComputedUiTargetCamera,
    Option<&'static CalculatedClip>,
    &'static ComputedTextBlock,
    &'static TextLayoutInfo,
);

/// Runs after `extract_quads`, which clears the shared quad map each frame.
pub(super) fn extract_text_glyphs(
    mut commands: Commands,
    mut extracted: ResMut<ExtractedQuads>,
    roots: Extract<Query<TextRoot, With<ByteSpaceUiText>>>,
    tints: Extract<Query<&ByteSpaceGlyphTint>>,
    images: Extract<Res<Assets<Image>>>,
    map: Extract<UiCameraMap>,
) {
    let mut mapper = map.get_mapper();
    for (entity, node, order, transform, visibility, camera, clip, block, layout) in &roots {
        if !visibility.get() || node.is_empty() {
            continue;
        }
        let Some(camera) = mapper.map(camera) else {
            continue;
        };
        let transform =
            Affine2::from(transform) * Affine2::from_translation(node.content_box().min);
        let tint_of = |section: u32| {
            let span = block.entities().get(section as usize)?;
            tints.get(span.entity).ok().copied()
        };
        let mut run: Option<(AssetId<Image>, Vec<Vertex>)> = None;
        let mut flush = |run: Option<(AssetId<Image>, Vec<Vertex>)>| {
            let Some((image, vertices)) = run.filter(|(_, v)| !v.is_empty()) else {
                return;
            };
            extracted.0.insert(
                commands.spawn_empty().id(),
                ExtractedQuad {
                    camera,
                    main: entity.into(),
                    order: order.0 as f32 + bevy::ui_render::stack_z_offsets::TEXT,
                    image,
                    blend: ByteSpaceUiBlend::CoverageAdditive,
                    alpha_test: None,
                    vertices,
                },
            );
        };
        for glyph in &layout.glyphs {
            let info = &glyph.atlas_info;
            let Some(tint) = tint_of(glyph.section_index).filter(|_| info.is_alpha_mask) else {
                continue;
            };
            let Some(extent) = images.get(info.texture).map(|i| i.size().as_vec2()) else {
                continue;
            };
            if run
                .as_ref()
                .is_some_and(|(image, _)| *image != info.texture)
            {
                flush(run.take());
            }
            let vertices = &mut run.get_or_insert_with(|| (info.texture, Vec::new())).1;
            vertices.extend(glyph_vertices(
                transform,
                glyph.position,
                info.rect,
                extent,
                tint,
                clip,
            ));
        }
        flush(run);
    }
}

/// The clipped triangles of one glyph centred at `position` in the text's
/// content box, sampling `rect` of an atlas `extent` texels wide.
fn glyph_vertices(
    transform: Affine2,
    position: Vec2,
    rect: Rect,
    extent: Vec2,
    tint: ByteSpaceGlyphTint,
    clip: Option<&CalculatedClip>,
) -> Vec<Vertex> {
    let size = rect.size();
    let corner = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];
    let color = tint.vertex_color();
    let corners = corner.map(|c| Vertex {
        position: transform.transform_point2(position + (c - Vec2::splat(0.5)) * size),
        uv: (rect.min + c * size) / extent,
        color,
    });
    clip_corners(corners, clip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_quad_is_centred_on_its_position_and_samples_its_atlas_rect() {
        let tint = ByteSpaceGlyphTint([256, 504, 0]);
        let vertices = glyph_vertices(
            Affine2::from_translation(Vec2::new(100.0, 50.0)),
            Vec2::new(10.0, 6.0),
            Rect::new(4.0, 8.0, 8.0, 16.0),
            Vec2::new(64.0, 32.0),
            tint,
            None,
        );
        assert_eq!(vertices.len(), 6);
        let min = vertices.iter().fold(Vec2::MAX, |m, v| m.min(v.position));
        let max = vertices.iter().fold(Vec2::MIN, |m, v| m.max(v.position));
        assert_eq!((min, max), (Vec2::new(108.0, 52.0), Vec2::new(112.0, 60.0)));
        for v in &vertices {
            let local = (v.position - min) / Vec2::new(4.0, 8.0);
            let want = (Vec2::new(4.0, 8.0) + local * Vec2::new(4.0, 8.0)) / Vec2::new(64.0, 32.0);
            assert!((v.uv - want).length() < 1e-5);
            assert!((v.color.y - 504.0 / 255.0).abs() < 1e-6);
            assert_eq!(v.color.w, 1.0);
        }
    }

    #[test]
    fn fully_clipped_glyph_has_no_triangles() {
        assert!(glyph_vertices(
            Affine2::IDENTITY,
            Vec2::ZERO,
            Rect::new(0.0, 0.0, 2.0, 2.0),
            Vec2::splat(8.0),
            ByteSpaceGlyphTint([255; 3]),
            Some(&CalculatedClip::FullyClipped),
        )
        .is_empty());
    }
}
