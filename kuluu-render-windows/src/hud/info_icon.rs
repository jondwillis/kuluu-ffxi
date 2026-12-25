//! The information icon in front of a chat line the Term Filter replaced: an
//! owned blue disc with a white "i". The reference draws a round blue "i" there
//! (docs/term-filter-paired-observations-implement-0e8f-w66-20261224.json);
//! the shade and proportions are not measured. It is laid out in a line like
//! an element icon ([`crate::hud::icon_cell`]).

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::RemSize;

use kuluu_render_ui::ui_font::ElementIcon;

/// The run segment that stands for the icon. The chat log adds it when it
/// draws a replaced line; no stored line text holds it.
pub const INFO_SEGMENT: &str = "\u{E200}";

/// The info icon in a text block. [`fit_info_cells`] keeps its `InlineImage`
/// at the icon cell size of the entity's `TextFont`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(InlineImage)]
pub struct InfoIconCell;

#[derive(Resource)]
pub struct InfoIconImage(Handle<Image>);

/// The disc colour, also reported for the icon by
/// [`crate::hud::icon_cell::drawn_runs`].
pub const INFO_COLOR: Color = Color::srgb_u8(DISC[0], DISC[1], DISC[2]);

const DISC: [u8; 4] = [70, 120, 235, 255];
const LETTER: [u8; 4] = [255, 255, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// Image resolution in pixels per em.
const MASK_PX_PER_EM: f32 = 48.0;
/// Layout in units of the disc radius, from the disc centre, y downward.
const DOT_CENTER_Y: f32 = -0.48;
const DOT_RADIUS: f32 = 0.17;
const STEM_HALF_WIDTH: f32 = 0.15;
const STEM: (f32, f32) = (-0.18, 0.62);
/// Disc diameter as a fraction of the shorter canvas side.
const DISC_FILL: f32 = 0.92;
/// Samples per pixel side, for smooth edges.
const SAMPLES: u32 = 4;

/// The colour of the icon at `at`, in disc radii from its centre.
fn sample(at: Vec2) -> [u8; 4] {
    let dot = at.distance(Vec2::new(0.0, DOT_CENTER_Y)) <= DOT_RADIUS;
    let stem = at.x.abs() <= STEM_HALF_WIDTH && (STEM.0..STEM.1).contains(&at.y);
    if at.length() > 1.0 {
        CLEAR
    } else if dot || stem {
        LETTER
    } else {
        DISC
    }
}

/// The RGBA pixels of the icon on a canvas with the aspect of
/// [`ElementIcon::cell_box_em`], `px_per_em` pixels per em.
fn info_pixels(px_per_em: f32) -> (UVec2, Vec<u8>) {
    let canvas = (ElementIcon::cell_box_em() * px_per_em).round().as_uvec2();
    let centre = canvas.as_vec2() / 2.0;
    let radius = canvas.min_element() as f32 * DISC_FILL / 2.0;
    let mut rgba = Vec::with_capacity((canvas.x * canvas.y * 4) as usize);
    for y in 0..canvas.y {
        for x in 0..canvas.x {
            let mut color = [0u32; 3];
            let mut alpha = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let step = Vec2::new(sx as f32 + 0.5, sy as f32 + 0.5) / SAMPLES as f32;
                    let pixel = Vec2::new(x as f32, y as f32) + step;
                    let [r, g, b, a] = sample((pixel - centre) / radius);
                    if a > 0 {
                        color = [
                            color[0] + u32::from(r),
                            color[1] + u32::from(g),
                            color[2] + u32::from(b),
                        ];
                        alpha += 1;
                    }
                }
            }
            let inside = color.map(|c| (c / alpha.max(1)) as u8);
            let coverage = (alpha * 255 / (SAMPLES * SAMPLES)) as u8;
            rgba.extend([inside[0], inside[1], inside[2], coverage]);
        }
    }
    (canvas, rgba)
}

pub(crate) fn build_info_image(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    let (size, rgba) = info_pixels(MASK_PX_PER_EM);
    let handle = images.add(Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    commands.insert_resource(InfoIconImage(handle));
}

/// Keeps each info icon's image and box size in step with its `TextFont`.
pub fn fit_info_cells(
    rem: Option<Res<RemSize>>,
    icon: Option<Res<InfoIconImage>>,
    mut cells: Query<(&TextFont, &mut InlineImage), With<InfoIconCell>>,
) {
    let rem = rem.map_or_else(RemSize::default, |rem| *rem);
    for (font, mut image) in &mut cells {
        let size = crate::hud::icon_cell::cell_size_px(font.font_size.eval(Vec2::ZERO, rem));
        let want = InlineImage {
            color: Color::WHITE,
            image: icon
                .as_ref()
                .map_or_else(|| image.image.clone(), |icon| icon.0.clone()),
            width: Some(size.x),
            height: Some(size.y),
            ..*image
        };
        image.set_if_neq(want);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_blue_disc_with_a_white_i() {
        let (size, rgba) = info_pixels(MASK_PX_PER_EM);
        let at = |x: f32, y: f32| {
            let (x, y) = ((x * size.x as f32) as u32, (y * size.y as f32) as u32);
            let i = ((y * size.x + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        assert_eq!(at(0.01, 0.01)[3], 0);
        assert_eq!(at(0.3, 0.5), DISC);
        assert_eq!(at(0.5, 0.6), LETTER);
    }
}
