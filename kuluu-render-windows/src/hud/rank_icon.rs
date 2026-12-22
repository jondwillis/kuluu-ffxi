//! The Assist rank icon: an owned pennant in the mentor rank's colour with the
//! mastery rank cut out of it. The reference draws one bitmap glyph per pair of
//! ranks (docs/assist-channel-research-20261202.md, Finding 3); this stands in
//! for that art. It is laid out in a line like an element icon
//! ([`crate::hud::icon_cell`]).

use ab_glyph::{point, Font as _, FontArc, PxScale};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::RemSize;

use ffxi_proto::assist_channel::RankIcon;
use kuluu_render_ui::ui_font::{ElementIcon, DEJAVU_SANS_MONO};

/// A rank icon in a text block. [`fit_rank_cells`] keeps its `InlineImage` at
/// the icon cell size of the entity's `TextFont`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(InlineImage)]
pub struct RankIconCell(pub RankIcon);

const MASTERY_RANKS: usize = 10;

/// The white mask of the pennant for each mastery rank. The `InlineImage`
/// colour tints it by mentor rank.
#[derive(Resource)]
pub struct RankIconImages([Handle<Image>; MASTERY_RANKS]);

const MENTOR_RANK_1: Color = Color::srgb_u8(235, 120, 70);
const MENTOR_RANK_2: Color = Color::srgb_u8(200, 208, 225);
const MENTOR_RANK_3: Color = Color::srgb_u8(245, 200, 70);

/// The tint of `icon`, by its mentor rank.
pub fn rank_color(icon: RankIcon) -> Color {
    match icon.mentor_rank() {
        0 | 1 => MENTOR_RANK_1,
        2 => MENTOR_RANK_2,
        _ => MENTOR_RANK_3,
    }
}

/// Mask resolution in pixels per em.
const MASK_PX_PER_EM: f32 = 48.0;
/// Pennant layout as fractions of the canvas.
const POLE: (f32, f32) = (0.06, 0.18);
const FLAG: (f32, f32, f32) = (0.18, 0.96, 0.74);
const NOTCH_DEPTH: f32 = 0.20;
const DIGIT_HEIGHT: f32 = 0.56;

/// The coverage mask of the pennant for `mastery` (1 through 10).
fn rank_mask(font: &FontArc, mastery: u8, px_per_em: f32) -> (UVec2, Vec<u8>) {
    let canvas = (ElementIcon::cell_box_em() * px_per_em).round().as_uvec2();
    let size = canvas.as_vec2();
    let mut alpha = vec![0u8; (canvas.x * canvas.y) as usize];
    let (flag_left, flag_right, flag_bottom) = FLAG;
    for y in 0..canvas.y {
        for x in 0..canvas.x {
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / size;
            let pole = (POLE.0..POLE.1).contains(&at.x);
            let notch =
                NOTCH_DEPTH * (1.0 - ((at.y / flag_bottom) * 2.0 - 1.0).abs()).clamp(0.0, 1.0);
            let flag = at.y < flag_bottom && (flag_left..flag_right - notch).contains(&at.x);
            if pole || flag {
                alpha[(y * canvas.x + x) as usize] = 255;
            }
        }
    }
    let text = mastery.to_string();
    let scale = PxScale::from(size.y * DIGIT_HEIGHT);
    let glyph_advance = size.x * (flag_right - flag_left - NOTCH_DEPTH) / text.len() as f32;
    let height = size.y * flag_bottom;
    for (index, ch) in text.chars().enumerate() {
        let id = font.glyph_id(ch);
        let Some(probe) = font.outline_glyph(id.with_scale(scale)) else {
            continue;
        };
        let ink = probe.px_bounds();
        let squeeze = (glyph_advance / ink.width()).min(1.0);
        let scale = PxScale {
            x: scale.x * squeeze,
            y: scale.y,
        };
        let Some(sized) = font.outline_glyph(id.with_scale(scale)) else {
            continue;
        };
        let ink = sized.px_bounds();
        let left =
            size.x * flag_left + glyph_advance * index as f32 + (glyph_advance - ink.width()) / 2.0;
        let top = (height - ink.height()) / 2.0;
        let Some(placed) = font.outline_glyph(
            id.with_scale_and_position(scale, point(left - ink.min.x, top - ink.min.y)),
        ) else {
            continue;
        };
        let min = placed.px_bounds().min;
        placed.draw(|x, y, coverage| {
            let (x, y) = (min.x as i64 + i64::from(x), min.y as i64 + i64::from(y));
            if (0..i64::from(canvas.x)).contains(&x) && (0..i64::from(canvas.y)).contains(&y) {
                let at = (y as u32 * canvas.x + x as u32) as usize;
                let keep = 255 - (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
                alpha[at] = alpha[at].min(keep);
            }
        });
    }
    (canvas, alpha)
}

pub(crate) fn build_rank_images(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    let font = FontArc::try_from_slice(DEJAVU_SANS_MONO)
        .expect("bundled DejaVuSansMono.ttf must parse as a valid TTF for ab_glyph");
    let handles = std::array::from_fn(|index| {
        let (size, alpha) = rank_mask(&font, index as u8 + 1, MASK_PX_PER_EM);
        let rgba = alpha.into_iter().flat_map(|a| [255, 255, 255, a]).collect();
        images.add(Image::new(
            Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ))
    });
    commands.insert_resource(RankIconImages(handles));
}

/// Keeps each rank icon's image, tint and box size in step with its
/// [`RankIconCell`] and `TextFont`.
pub fn fit_rank_cells(
    rem: Option<Res<RemSize>>,
    images: Option<Res<RankIconImages>>,
    mut cells: Query<(&RankIconCell, &TextFont, &mut InlineImage)>,
) {
    let rem = rem.map_or_else(RemSize::default, |rem| *rem);
    for (cell, font, mut image) in &mut cells {
        let size = crate::hud::icon_cell::cell_size_px(font.font_size.eval(Vec2::ZERO, rem));
        let mask = usize::from(cell.0.mastery_rank()) - 1;
        let want = InlineImage {
            color: rank_color(cell.0),
            image: images
                .as_ref()
                .map_or_else(|| image.image.clone(), |images| images.0[mask].clone()),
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
    fn each_mastery_rank_cuts_its_own_digit_out_of_the_pennant() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).unwrap();
        let masks: Vec<_> = (1..=10)
            .map(|rank| rank_mask(&font, rank, MASK_PX_PER_EM).1)
            .collect();
        for (i, mask) in masks.iter().enumerate() {
            assert!(mask.contains(&255), "rank {}", i + 1);
            assert!(masks[i + 1..].iter().all(|other| other != mask));
        }
    }

    #[test]
    fn the_mentor_rank_picks_the_colour() {
        let colors = [1, 2, 3].map(|rank| rank_color(RankIcon::new(rank, 1)));
        assert_eq!(colors, [MENTOR_RANK_1, MENTOR_RANK_2, MENTOR_RANK_3]);
    }
}
