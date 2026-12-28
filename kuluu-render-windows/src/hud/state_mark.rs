//! Kuluu's own art for the ON and OFF marks of game text: a disc with the word
//! in slanted, outlined strokes. The reference draws a light blue disc with a
//! white ON and a dark brown disc with a white-grey OFF
//! (docs/dialog-symbol-observations.json nvjp6_ef29_ef2a); these shapes are
//! drawn here from scratch. A mark is laid out in a line like an element icon
//! ([`crate::hud::icon_cell`]).
//!
//! Lengths are reference pixels from the centre of the box, `y` down, with a
//! digit 9 px wide.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::RemSize;

use kuluu_render_ui::ui_font::StateMark;

/// Art resolution in pixels per em.
const ART_PX_PER_EM: f32 = 48.0;
/// Samples per pixel side.
const SAMPLES: u32 = 4;
const DIGIT_PX: f32 = 9.0;

const DISC_RADIUS: f32 = 6.75;
const HALF_STROKE: f32 = 0.9;
const OUTLINE: f32 = 0.8;
/// Half the height of the letters' stroke centres.
const HALF_CAP: f32 = 3.0;
/// Rightward lean per pixel above the middle of the word.
const SLANT: f32 = 0.22;
const O_HALF_WIDTH: f32 = 2.6;
const O_SEGMENTS: usize = 16;
const LETTER_WIDTH: f32 = 4.2;
/// The F's middle bar as a fraction of the letter width.
const F_BAR: f32 = 0.8;

struct Palette {
    disc: [u8; 3],
    letter: [u8; 3],
    outline: [u8; 3],
}

const ON: Palette = Palette {
    disc: [170, 208, 255],
    letter: [228, 236, 250],
    outline: [58, 72, 108],
};
const OFF: Palette = Palette {
    disc: [88, 72, 58],
    letter: [204, 200, 200],
    outline: [30, 24, 28],
};

fn palette(mark: StateMark) -> &'static Palette {
    match mark {
        StateMark::On => &ON,
        StateMark::Off => &OFF,
    }
}

#[derive(Clone, Copy)]
enum Letter {
    /// Centre x.
    O(f32),
    /// Left x.
    N(f32),
    /// Left x.
    F(f32),
}

fn letters(mark: StateMark) -> &'static [Letter] {
    match mark {
        StateMark::On => &[Letter::O(-3.6), Letter::N(1.3)],
        StateMark::Off => &[Letter::O(-6.5), Letter::F(-1.6), Letter::F(4.6)],
    }
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    p.distance(a + along * t)
}

/// The distance from `p` to the stroke centres of `letter`.
fn letter_distance(letter: Letter, p: Vec2) -> f32 {
    let path = |points: &[Vec2]| {
        points
            .windows(2)
            .map(|ends| segment_distance(p, ends[0], ends[1]))
            .fold(f32::INFINITY, f32::min)
    };
    match letter {
        Letter::O(x) => {
            let ring: [Vec2; O_SEGMENTS + 1] = std::array::from_fn(|index| {
                let angle = std::f32::consts::TAU * index as f32 / O_SEGMENTS as f32;
                Vec2::new(x + O_HALF_WIDTH * angle.cos(), HALF_CAP * angle.sin())
            });
            path(&ring)
        }
        Letter::N(left) => path(&[
            Vec2::new(left, HALF_CAP),
            Vec2::new(left, -HALF_CAP),
            Vec2::new(left + LETTER_WIDTH, HALF_CAP),
            Vec2::new(left + LETTER_WIDTH, -HALF_CAP),
        ]),
        Letter::F(left) => path(&[
            Vec2::new(left, HALF_CAP),
            Vec2::new(left, -HALF_CAP),
            Vec2::new(left + LETTER_WIDTH, -HALF_CAP),
        ])
        .min(path(&[
            Vec2::new(left, 0.0),
            Vec2::new(left + LETTER_WIDTH * F_BAR, 0.0),
        ])),
    }
}

/// The colour of `mark` at `p`, or `None` where it is clear.
fn sample(mark: StateMark, p: Vec2) -> Option<[u8; 3]> {
    let colors = palette(mark);
    let upright = Vec2::new(p.x + SLANT * p.y, p.y);
    let stroke = letters(mark)
        .iter()
        .map(|&letter| letter_distance(letter, upright))
        .fold(f32::INFINITY, f32::min);
    if stroke <= HALF_STROKE {
        Some(colors.letter)
    } else if stroke <= HALF_STROKE + OUTLINE {
        Some(colors.outline)
    } else {
        (p.length() <= DISC_RADIUS).then_some(colors.disc)
    }
}

/// `mark` as straight-alpha sRGB pixels on a canvas with the aspect of
/// [`StateMark::cell_box_em`], `px_per_em` pixels per em.
fn state_mark_art(mark: StateMark, px_per_em: f32) -> (UVec2, Vec<u8>) {
    let canvas = (mark.cell_box_em() * px_per_em).round().as_uvec2();
    let size = canvas.as_vec2();
    let scale = size.x / (mark.cell_digits() * DIGIT_PX);
    let mut rgba = Vec::with_capacity((canvas.x * canvas.y * 4) as usize);
    for y in 0..canvas.y {
        for x in 0..canvas.x {
            let mut color = [0u32; 3];
            let mut hits = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let step = Vec2::new(sx as f32 + 0.5, sy as f32 + 0.5) / SAMPLES as f32;
                    let p = (Vec2::new(x as f32, y as f32) + step - size / 2.0) / scale;
                    if let Some(at) = sample(mark, p) {
                        color = std::array::from_fn(|i| color[i] + u32::from(at[i]));
                        hits += 1;
                    }
                }
            }
            let inside = color.map(|c| (c / hits.max(1)) as u8);
            let coverage = (hits * 255 / (SAMPLES * SAMPLES)) as u8;
            rgba.extend([inside[0], inside[1], inside[2], coverage]);
        }
    }
    (canvas, rgba)
}

/// An ON or OFF mark in a text block. `None` takes no room, for a text block
/// that keeps the child between rewrites. [`fit_state_mark_cells`] keeps its
/// `InlineImage` at the mark's box size for the entity's `TextFont`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(InlineImage)]
pub struct StateMarkCell(pub Option<StateMark>);

/// The art of each mark, in [`StateMark::ALL`] order.
#[derive(Resource)]
pub struct StateMarkImages([Handle<Image>; StateMark::ALL.len()]);

pub(crate) fn build_state_mark_images(
    mut commands: Commands,
    images: Option<ResMut<Assets<Image>>>,
) {
    let Some(mut images) = images else {
        return;
    };
    let handles = StateMark::ALL.map(|mark| {
        let (size, rgba) = state_mark_art(mark, ART_PX_PER_EM);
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
    commands.insert_resource(StateMarkImages(handles));
}

/// Keeps each mark's image, tint and box size in step with its
/// [`StateMarkCell`] and `TextFont`.
pub fn fit_state_mark_cells(
    rem: Option<Res<RemSize>>,
    images: Option<Res<StateMarkImages>>,
    mut cells: Query<(
        &StateMarkCell,
        Has<crate::hud::icon_cell::IconShadow>,
        &TextFont,
        &mut InlineImage,
    )>,
) {
    let rem = rem.map_or_else(RemSize::default, |rem| *rem);
    for (cell, shadow, font, mut image) in &mut cells {
        let size = cell.0.map_or(Vec2::ZERO, |mark| {
            mark.cell_box_em() * font.font_size.eval(Vec2::ZERO, rem)
        });
        let color = match cell.0 {
            None => Color::NONE,
            Some(_) if shadow => kuluu_render_ui::ui_style::OUTLINE_STROKE,
            Some(_) => Color::WHITE,
        };
        let want = InlineImage {
            color,
            image: images.as_ref().zip(cell.0).map_or_else(
                || image.image.clone(),
                |(images, mark)| images.0[mark as usize].clone(),
            ),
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

    /// The pixel of `mark`'s art at `at`, in reference pixels from the centre.
    fn pixel(mark: StateMark, at: Vec2) -> [u8; 4] {
        let (size, rgba) = state_mark_art(mark, ART_PX_PER_EM);
        let scale = size.x as f32 / (mark.cell_digits() * DIGIT_PX);
        let p = (at * scale + size.as_vec2() / 2.0).as_uvec2();
        let i = ((p.y * size.x + p.x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn opaque(rgb: [u8; 3]) -> [u8; 4] {
        [rgb[0], rgb[1], rgb[2], 255]
    }

    #[test]
    fn each_mark_is_its_disc_with_its_word_on_it() {
        // Above the letters, then on the N's diagonal and the first F's bar.
        let above = Vec2::new(0.0, -5.9);
        assert_eq!(pixel(StateMark::On, above), opaque(ON.disc));
        assert_eq!(pixel(StateMark::Off, above), opaque(OFF.disc));
        assert_eq!(pixel(StateMark::On, Vec2::new(3.4, 0.0)), opaque(ON.letter));
        assert_eq!(
            pixel(StateMark::Off, Vec2::new(0.0, 0.0)),
            opaque(OFF.letter)
        );
        for mark in StateMark::ALL {
            let (size, rgba) = state_mark_art(mark, ART_PX_PER_EM);
            assert_eq!(rgba[3], 0, "{mark:?} corner");
            assert_eq!(rgba.len() as u32, size.x * size.y * 4);
        }
    }

    #[test]
    fn the_off_word_is_wider_than_the_on_word() {
        let width = |mark| state_mark_art(mark, ART_PX_PER_EM).0.x;
        assert!(width(StateMark::Off) > width(StateMark::On));
    }
}
