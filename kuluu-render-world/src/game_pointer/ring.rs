//! Kuluu-owned art for the pointer ring: a solid centre dot inside four double arcs, which pulses
//! in size and adds light to the frame.
//!
//! The measured values come from the game's `anc     anc_m2` sprite in UI DAT 39542: the arrow's
//! cell, then a 20x20 `menu    photobut` quad on the pointer. The quad steps with the arrow's
//! cell, draws over it and blends by source alpha, additively.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use kuluu_render_ui::byte_space_ui::{ByteSpaceUiBlend, ByteSpaceUiQuad};
use kuluu_render_ui::ui_element_atlas::{load_corner_rgba, PreparedUiQuad};

use super::arrow::FRAMES;

/// The quad's half side and vertex alpha on each frame.
const HALF_EXTENTS: [f32; FRAMES] = [10.0, 9.0, 8.0, 7.0, 8.0, 9.0];
const VERTEX_ALPHAS: [u8; FRAMES] = [96, 88, 80, 72, 80, 88];
/// The largest half side, which the node takes; smaller frames scale it down.
pub(super) const HALF_EXTENT: f32 = HALF_EXTENTS[0];

/// Radii as fractions of the half side.
const DOT_RADIUS: f32 = 0.35;
/// Each arc's inner and outer radius and its brightness: two strokes and the dim seam.
const ARCS: [(f32, f32, f32); 3] = [(0.6, 0.76, 0.65), (0.76, 0.8, 0.35), (0.8, 0.96, 0.8)];
/// Half the width of the straight cuts along both axes, which part the four arcs.
const HALF_GAP: f32 = 0.1;
/// Texture pixels per point, so the art stays sharp at large UI scales.
const TEXELS: f32 = 8.0;

/// The vertex bytes that leave a white texel as it is.
const NEUTRAL: u8 = 128;
const NEUTRAL_TINT: u32 = 0x8080_8080;

/// The ring's scale of the node on `frame`.
pub(super) fn scale(frame: usize) -> f32 {
    HALF_EXTENTS[frame] / HALF_EXTENT
}

/// The frame's alpha byte: the vertex alpha as the shape loader adjusts it, held where the
/// texture stage's doubling saturates.
fn alpha_byte(frame: usize) -> u8 {
    load_corner_rgba([127, 127, 127, VERTEX_ALPHAS[frame]])[3].min(NEUTRAL)
}

/// The share of the art's light that `frame` adds.
pub(super) fn opacity(frame: usize) -> f32 {
    (f32::from(alpha_byte(frame)) * 2.0 / 255.0).min(1.0)
}

/// The brightness at `p`, in half sides from the centre.
fn brightness(p: Vec2) -> f32 {
    let radius = p.length();
    if radius <= DOT_RADIUS {
        return 1.0;
    }
    if p.x.abs() < HALF_GAP || p.y.abs() < HALF_GAP {
        return 0.0;
    }
    ARCS.iter()
        .find(|(inner, outer, _)| radius >= *inner && radius < *outer)
        .map_or(0.0, |arc| arc.2)
}

/// The white art, its brightness in alpha, supersampled.
pub(super) fn image() -> Image {
    const SAMPLES: u32 = 4;
    let side = (2.0 * HALF_EXTENT * TEXELS) as u32;
    let half = side as f32 / 2.0;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let mut sum = 0.0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let texel = Vec2::new(
                        x as f32 + (sx as f32 + 0.5) / SAMPLES as f32,
                        y as f32 + (sy as f32 + 0.5) / SAMPLES as f32,
                    );
                    sum += brightness((texel - Vec2::splat(half)) / half);
                }
            }
            let alpha = (sum * 255.0 / (SAMPLES * SAMPLES) as f32).round() as u8;
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        // White texels read the same as sRGB, and the byte-space pass takes them as stored.
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

/// The additive draw of `frame` on the byte-space path.
pub(super) fn quad(image: Handle<Image>, frame: usize) -> ByteSpaceUiQuad {
    ByteSpaceUiQuad {
        prepared: PreparedUiQuad {
            image,
            rect: Rect::default(),
            rotation: Rot2::IDENTITY,
            uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
            loaded_colors: loaded_colors(frame),
            material: None,
        },
        tint_argb: NEUTRAL_TINT,
        blend: ByteSpaceUiBlend::SourceAlphaAdditive,
    }
}

pub(super) fn loaded_colors(frame: usize) -> [[u8; 4]; 4] {
    [[NEUTRAL, NEUTRAL, NEUTRAL, alpha_byte(frame)]; 4]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_pulses_in_size_and_strength_with_the_frame() {
        let half: Vec<f32> = (0..FRAMES).map(|f| scale(f) * HALF_EXTENT).collect();
        assert_eq!(half, HALF_EXTENTS);
        assert_eq!(opacity(0), 1.0);
        assert!(opacity(3) < opacity(2) && opacity(2) < opacity(1));
        assert_eq!(opacity(2), opacity(4));
    }

    #[test]
    fn a_dot_sits_inside_four_arcs_cut_along_both_axes() {
        assert_eq!(brightness(Vec2::ZERO), 1.0);
        assert_eq!(
            brightness(Vec2::new(0.45, 0.2)),
            0.0,
            "clear around the dot"
        );
        let diagonal = |r: f32| Vec2::splat(r / std::f32::consts::SQRT_2);
        for (radius, want) in [(0.68, 0.65), (0.78, 0.35), (0.88, 0.8), (0.99, 0.0)] {
            for turn in [Vec2::ONE, Vec2::new(-1.0, 1.0), Vec2::NEG_ONE] {
                assert_eq!(brightness(diagonal(radius) * turn), want, "{radius}");
            }
        }
        for axis in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
            assert_eq!(brightness(axis * 0.88), 0.0, "gap");
        }
    }
}
