//! The owned rose face: a translucent grey disc with darker spokes, one mask.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub(super) const FACE_SIDE: u32 = 64;
const SAMPLES: u32 = 4;
const SPOKE_COUNT: u32 = 8;
/// Half the width of a spoke, in disc radii.
const SPOKE_HALF_WIDTH: f32 = 0.03;

/// The disc alpha and the sRGB bytes of its parts. Spoke 0 points north.
pub(super) struct FacePalette {
    pub(super) alpha: f32,
    pub(super) face: [u8; 3],
    pub(super) spoke: [u8; 3],
    pub(super) north: [u8; 3],
}

/// For the byte-space pass, which blends in display bytes as the reference does. Over white
/// snow and over dark ground the disc mean is the reference's (paired frames at zones 112
/// and 101, 2026-12-28).
pub(super) const BYTE_FACE: FacePalette = FacePalette {
    alpha: 0.35,
    face: [133, 136, 148],
    spoke: [85, 87, 102],
    north: [170, 90, 85],
};

/// For the ordinary UI, which blends in linear light: the closest match to [`BYTE_FACE`] over
/// both grounds, within 1 percent of its disc mean.
pub(super) const LINEAR_FACE: FacePalette = FacePalette {
    alpha: 0.435,
    face: [130, 132, 139],
    spoke: [77, 80, 98],
    north: [160, 84, 78],
};

/// The RGBA bytes of the face, [`FACE_SIDE`] square, straight alpha.
pub(super) fn face_texels(palette: &FacePalette) -> Vec<u8> {
    let side = FACE_SIDE * SAMPLES;
    let radius = side as f32 * 0.5;
    let spokes: Vec<Vec2> = (0..SPOKE_COUNT)
        .map(|k| {
            let angle = k as f32 * std::f32::consts::TAU / SPOKE_COUNT as f32;
            Vec2::new(angle.sin(), -angle.cos())
        })
        .collect();
    let mut data = Vec::with_capacity((FACE_SIDE * FACE_SIDE * 4) as usize);
    for y in 0..FACE_SIDE {
        for x in 0..FACE_SIDE {
            let mut covered = 0;
            let mut sum = [0u32; 3];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let sample =
                        UVec2::new(x * SAMPLES + sx, y * SAMPLES + sy).as_vec2() + Vec2::splat(0.5);
                    let at = sample / radius - Vec2::ONE;
                    if at.length() > 1.0 {
                        continue;
                    }
                    let spoke = spokes.iter().position(|direction| {
                        at.dot(*direction) >= 0.0
                            && at.perp_dot(*direction).abs() <= SPOKE_HALF_WIDTH
                    });
                    let color = match spoke {
                        Some(0) => palette.north,
                        Some(_) => palette.spoke,
                        None => palette.face,
                    };
                    covered += 1;
                    for (total, channel) in sum.iter_mut().zip(color) {
                        *total += u32::from(channel);
                    }
                }
            }
            let rgb = sum.map(|total| (total / covered.max(1)) as u8);
            let alpha = palette.alpha * covered as f32 / (SAMPLES * SAMPLES) as f32;
            data.extend_from_slice(&[rgb[0], rgb[1], rgb[2], (alpha * 255.0).round() as u8]);
        }
    }
    data
}

pub(super) fn face_image(palette: &FacePalette, format: TextureFormat) -> Image {
    Image::new(
        Extent3d {
            width: FACE_SIDE,
            height: FACE_SIDE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        face_texels(palette),
        format,
        RenderAssetUsages::default(),
    )
}
