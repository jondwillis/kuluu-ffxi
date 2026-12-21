//! The owned texture of one popup: its text in the popup face, a dark outline and a continuous
//! top-to-bottom fill gradient, with premultiplied texels for the nameplate pass.

use ab_glyph::{point, Font, FontArc, GlyphId, PxScale, ScaleFont};
use bevy::color::Mix;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::Color;

use kuluu_render_gfx::zone_texture::{image_with_mips, linear_to_srgb, TextureQuality};

/// Raster pixels per em. A full-size popup numeral spans about 25 px of a 720-line frame, so
/// this stays sharp on a doubled display and minifies through mips with distance.
pub(super) const EM_PX: f32 = 96.0;
/// Height of the text line box in ems. [`GLYPH_TOP`] and [`GLYPH_BASELINE`] are fractions of it.
const LINE_HEIGHT_EM: f32 = 1.2;
/// Where the numerals' tops and baseline fall in the line box, as fractions of its height
/// (the face's cap height and ascent over its line height). The gradient runs between them, so
/// the glyphs, not the empty line space, span the measured top and bottom colours.
pub(super) const GLYPH_TOP: f32 = 0.17;
pub(super) const GLYPH_BASELINE: f32 = 0.8;

/// One rastered popup and its size in ems, outline padding included. The line box sits at
/// the centre of the texture.
pub(super) struct PopupRaster {
    pub image: Image,
    pub width_em: f32,
    pub height_em: f32,
}

/// The fill colour at `fraction` of the line box height from its top.
pub(super) fn fill_at((top, bottom): (Color, Color), fraction: f32) -> Color {
    let t = ((fraction - GLYPH_TOP) / (GLYPH_BASELINE - GLYPH_TOP)).clamp(0.0, 1.0);
    Color::from(top.to_srgba().mix(&bottom.to_srgba(), t))
}

/// Rasters `text` with an outline `outline_em` thick: eight copies of the text, offset to the
/// corners and edge midpoints of a square, behind the fill.
pub(super) fn raster_popup(
    font: &FontArc,
    text: &str,
    fill: (Color, Color),
    outline: Color,
    outline_em: f32,
) -> PopupRaster {
    // PxScale is the face's ascent-to-descent height; the popup's size is a font size (an em).
    let height_em = font.height_unscaled() / font.units_per_em().unwrap_or(1.0);
    let scale = PxScale::from(EM_PX * height_em);
    let scaled = font.as_scaled(scale);
    let mut pen = 0.0;
    let mut previous: Option<GlyphId> = None;
    let mut glyphs = Vec::new();
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(prev) = previous {
            pen += scaled.kern(prev, id);
        }
        glyphs.push((id, pen));
        pen += scaled.h_advance(id);
        previous = Some(id);
    }
    let radius = outline_em * EM_PX;
    let pad = radius.ceil() + 1.0;
    let line = LINE_HEIGHT_EM * EM_PX;
    let width = (pen + 2.0 * pad).ceil().max(1.0) as usize;
    let height = (line + 2.0 * pad).ceil() as usize;
    let baseline = pad + (line - (scaled.ascent() - scaled.descent())) / 2.0 + scaled.ascent();

    let mut body = vec![0.0f32; width * height];
    let mut rim = vec![0.0f32; width * height];
    for (id, x) in &glyphs {
        for dx in [-radius, 0.0, radius] {
            for dy in [-radius, 0.0, radius] {
                let target = if dx == 0.0 && dy == 0.0 {
                    &mut body
                } else {
                    &mut rim
                };
                let glyph = id.with_scale_and_position(scale, point(pad + x + dx, baseline + dy));
                let Some(outlined) = font.outline_glyph(glyph) else {
                    continue;
                };
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    let px = bounds.min.x as i64 + gx as i64;
                    let py = bounds.min.y as i64 + gy as i64;
                    if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                        let cell = &mut target[py as usize * width + px as usize];
                        *cell = cell.max(coverage);
                    }
                });
            }
        }
    }

    let edge = outline.to_linear();
    let mut pixels = vec![0u8; width * height * 4];
    for y in 0..height {
        let tone = fill_at(fill, (y as f32 + 0.5 - pad) / line).to_linear();
        for x in 0..width {
            let i = y * width + x;
            let a_body = body[i].clamp(0.0, 1.0);
            let a_rim = rim[i].clamp(0.0, 1.0) * (1.0 - a_body);
            let alpha = a_body + a_rim;
            let out = &mut pixels[i * 4..i * 4 + 4];
            if alpha <= 0.0 {
                continue;
            }
            // Premultiplied in linear light, stored sRGB-encoded, as the plates' texels are.
            for (c, (body_c, rim_c)) in out[..3].iter_mut().zip([
                (tone.red, edge.red),
                (tone.green, edge.green),
                (tone.blue, edge.blue),
            ]) {
                *c = linear_to_srgb(body_c * a_body + rim_c * a_rim);
            }
            out[3] = (alpha * 255.0).round() as u8;
        }
    }
    let mut image = image_with_mips(
        pixels,
        width as u32,
        height as u32,
        TextureQuality {
            mipmaps: true,
            anisotropy: 1,
        },
        false,
    );
    image.sampler = ImageSampler::linear();
    PopupRaster {
        image,
        width_em: width as f32 / EM_PX,
        height_em: height as f32 / EM_PX,
    }
}

/// Straight linear value of a premultiplied texel channel, for checks.
#[cfg(test)]
pub(super) fn unpremultiply(c: u8, alpha: u8) -> f32 {
    if alpha == 0 {
        return 0.0;
    }
    kuluu_render_gfx::zone_texture::srgb_to_linear(c) / (alpha as f32 / 255.0)
}
