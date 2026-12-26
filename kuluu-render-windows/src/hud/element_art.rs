//! Kuluu's own two-tone art for the eight element icons of game text: a flame, a
//! sphere, a tornado, a diamond, a bolt, a droplet, a glowing orb and a
//! spiral. The reference draws each icon as a multi-tone picture of that
//! subject (docs/element-icon-text-observations.json); these shapes are drawn
//! here from scratch, not from the game's bitmaps.
//!
//! A shape is defined in a square of half-width 1, centred on the cell, with
//! `y` down.

use bevy::prelude::*;
use kuluu_render_ui::ui_font::ElementIcon;

use crate::hud::style::theme;

/// Art resolution in pixels per em. The image is drawn scaled to the cell,
/// so this only bounds how sharp a large UI scale draws the icon.
pub const ART_PX_PER_EM: f32 = 48.0;

/// Blank border around the art, as a fraction of the cell height. The
/// reference icon ink is 14 to 16 px in a 16 px cell.
pub const ART_MARGIN: f32 = 1.0 / 16.0;

/// Samples per pixel along each axis.
const SAMPLES: u32 = 3;

const FLAME: [Vec2; 13] = [
    Vec2::new(0.1, -1.0),
    Vec2::new(0.35, -0.45),
    Vec2::new(0.55, -0.6),
    Vec2::new(0.75, 0.05),
    Vec2::new(0.75, 0.45),
    Vec2::new(0.45, 0.85),
    Vec2::new(0.0, 1.0),
    Vec2::new(-0.45, 0.85),
    Vec2::new(-0.75, 0.45),
    Vec2::new(-0.7, 0.0),
    Vec2::new(-0.4, -0.35),
    Vec2::new(-0.35, 0.0),
    Vec2::new(-0.15, -0.5),
];

const BOLT: [Vec2; 7] = [
    Vec2::new(0.25, -1.0),
    Vec2::new(-0.6, 0.15),
    Vec2::new(-0.05, 0.15),
    Vec2::new(-0.3, 1.0),
    Vec2::new(0.6, -0.2),
    Vec2::new(0.1, -0.2),
    Vec2::new(0.55, -1.0),
];

/// Centre x, centre y and half-width of each tornado band, top first.
const BANDS: [(f32, f32, f32); 4] = [
    (0.0, -0.74, 1.0),
    (0.12, -0.25, 0.76),
    (-0.08, 0.24, 0.52),
    (0.14, 0.73, 0.3),
];
const BAND_HALF_HEIGHT: f32 = 0.2;

const DIAMOND_HALF_WIDTH: f32 = 0.8;
const DROP_CENTRE_Y: f32 = 0.32;
const DROP_RADIUS: f32 = 0.66;
const DROP_TIP: [Vec2; 3] = [
    Vec2::new(0.0, -1.0),
    Vec2::new(0.58, 0.0),
    Vec2::new(-0.58, 0.0),
];
const SPHERE_RADIUS: f32 = 0.92;
const ORB_CORE: f32 = 0.55;
/// Coverage of the orb's halo at its outer edge.
const HALO_EDGE: f32 = 0.35;
const SPIRAL_START: f32 = 0.1;
const SPIRAL_PITCH: f32 = 0.3;
const SPIRAL_HALF_STROKE: f32 = 0.095;
const SPIRAL_TURNS: u32 = 3;
/// Moves the spiral so that its ink is centred.
const SPIRAL_SHIFT: f32 = 0.075;

/// Even-odd point-in-polygon test.
fn inside(polygon: &[Vec2], p: Vec2) -> bool {
    let mut odd = false;
    let mut previous = polygon[polygon.len() - 1];
    for &point in polygon {
        if (point.y > p.y) != (previous.y > p.y)
            && p.x < (previous.x - point.x) * (p.y - point.y) / (previous.y - point.y) + point.x
        {
            odd = !odd;
        }
        previous = point;
    }
    odd
}

fn spiral_covers(p: Vec2) -> bool {
    let p = p + Vec2::new(SPIRAL_SHIFT, 0.0);
    let turn = p.y.atan2(p.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    (0..SPIRAL_TURNS).any(|k| {
        let arm = SPIRAL_START + SPIRAL_PITCH * (turn + k as f32);
        (p.length() - arm).abs() <= SPIRAL_HALF_STROKE
    })
}

/// The coverage and the highlight tone of `icon` at `p`, or `None` outside
/// its shape. Tone 0 is the element colour and tone 1 its highlight.
fn sample(icon: ElementIcon, p: Vec2) -> Option<(f32, f32)> {
    let r = p.length();
    let solid = |hit: bool, tone: f32| hit.then_some((1.0, tone.clamp(0.0, 1.0)));
    match icon {
        // Bright at the heart of the flame.
        ElementIcon::Fire => solid(
            inside(&FLAME, p),
            1.0 - p.distance(Vec2::new(0.0, 0.45)) / 0.8,
        ),
        // Lit from the upper left.
        ElementIcon::Ice => solid(
            r <= SPHERE_RADIUS,
            1.0 - p.distance(Vec2::splat(-0.35)) / 1.1,
        ),
        ElementIcon::Wind => BANDS
            .iter()
            .find(|(x, y, half)| {
                Vec2::new((p.x - x) / half, (p.y - y) / BAND_HALF_HEIGHT).length() <= 1.0
            })
            .map(|(_, y, _)| (1.0, (0.5 - (p.y - y) / BAND_HALF_HEIGHT).clamp(0.0, 1.0))),
        // One tone for each facet.
        ElementIcon::Earth => solid(
            p.x.abs() / DIAMOND_HALF_WIDTH + p.y.abs() <= 1.0,
            match (p.x < 0.0, p.y < 0.0) {
                (true, true) => 0.95,
                (false, true) => 0.55,
                (true, false) => 0.35,
                (false, false) => 0.05,
            },
        ),
        ElementIcon::Lightning => solid(inside(&BOLT, p), 1.0 - p.x.abs() / 0.4),
        ElementIcon::Water => solid(
            p.distance(Vec2::new(0.0, DROP_CENTRE_Y)) <= DROP_RADIUS || inside(&DROP_TIP, p),
            1.0 - p.distance(Vec2::new(-0.25, 0.25)) / 0.7,
        ),
        ElementIcon::Light => (r <= 1.0).then(|| {
            let fade = ((r - ORB_CORE) / (1.0 - ORB_CORE)).max(0.0);
            (1.0 - fade * (1.0 - HALO_EDGE), (1.0 - r).clamp(0.0, 1.0))
        }),
        ElementIcon::Dark => solid(spiral_covers(p), 1.0 - r),
    }
}

/// `icon` as straight-alpha sRGB pixels on a canvas with the aspect of
/// [`ElementIcon::cell_box_em`], `px_per_em` pixels per em.
pub fn element_art(icon: ElementIcon, px_per_em: f32) -> (UVec2, Vec<u8>) {
    let canvas = (ElementIcon::cell_box_em() * px_per_em).round().as_uvec2();
    let size = canvas.as_vec2();
    let half = size.min_element() / 2.0 - ART_MARGIN * size.y;
    let base = theme::element_icon(icon).to_srgba();
    let light = theme::element_icon_highlight(icon).to_srgba();
    let mut rgba = vec![0u8; (canvas.x * canvas.y * 4) as usize];
    for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let index = index as u32;
        let corner = UVec2::new(index % canvas.x, index / canvas.x).as_vec2();
        let (mut coverage, mut tone) = (0.0, 0.0);
        for sy in 0..SAMPLES {
            for sx in 0..SAMPLES {
                let offset = (Vec2::new(sx as f32, sy as f32) + 0.5) / SAMPLES as f32;
                let p = (corner + offset - size / 2.0) / half;
                if let Some((alpha, at)) = sample(icon, p) {
                    coverage += alpha;
                    tone += at * alpha;
                }
            }
        }
        if coverage > 0.0 {
            tone /= coverage;
        }
        let mix = |from: f32, to: f32| ((from + (to - from) * tone) * 255.0).round() as u8;
        *pixel = [
            mix(base.red, light.red),
            mix(base.green, light.green),
            mix(base.blue, light.blue),
            (coverage / (SAMPLES * SAMPLES) as f32 * 255.0).round() as u8,
        ];
    }
    (canvas, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icons() -> impl Iterator<Item = ElementIcon> {
        (0..ffxi_dat::dmsg::ELEMENT_ICON_COUNT as u8)
            .map(|index| ElementIcon::from_index(index).unwrap())
    }

    fn inked(rgba: &[u8], size: UVec2, x: u32, y: u32) -> bool {
        rgba[((y * size.x + x) * 4 + 3) as usize] > 64
    }

    #[test]
    fn each_icon_fills_the_cell_inside_its_margin_and_is_centred() {
        for icon in icons() {
            let (size, rgba) = element_art(icon, ART_PX_PER_EM);
            let cols: Vec<u32> = (0..size.x)
                .filter(|&x| (0..size.y).any(|y| inked(&rgba, size, x, y)))
                .collect();
            let rows: Vec<u32> = (0..size.y)
                .filter(|&y| (0..size.x).any(|x| inked(&rgba, size, x, y)))
                .collect();
            let width = cols[cols.len() - 1] - cols[0] + 1;
            let height = rows[rows.len() - 1] - rows[0] + 1;
            let room = size.as_vec2() * (1.0 - 2.0 * ART_MARGIN) - 6.0;
            assert!(
                width as f32 >= room.x || height as f32 >= room.y,
                "{icon:?} ink {width}x{height} in {size}"
            );
            let left = cols[0];
            let right = size.x - 1 - cols[cols.len() - 1];
            assert!(left.abs_diff(right) <= 2, "{icon:?} {left} {right}");
        }
    }

    #[test]
    fn each_icon_has_its_own_shape_and_more_than_one_tone() {
        let art: Vec<_> = icons()
            .map(|icon| element_art(icon, ART_PX_PER_EM))
            .collect();
        for (i, (size, rgba)) in art.iter().enumerate() {
            let mut tones: Vec<&[u8]> = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] == 255)
                .map(|p| &p[..3])
                .collect();
            tones.sort_unstable();
            tones.dedup();
            assert!(tones.len() > 1, "icon {i} is one flat tone");
            let shape = |rgba: &[u8]| -> Vec<bool> {
                (0..size.y)
                    .flat_map(|y| (0..size.x).map(move |x| (x, y)))
                    .map(|(x, y)| inked(rgba, *size, x, y))
                    .collect()
            };
            for (j, (_, other)) in art.iter().enumerate().skip(i + 1) {
                assert_ne!(shape(rgba), shape(other), "icons {i} and {j}");
            }
        }
    }
}
