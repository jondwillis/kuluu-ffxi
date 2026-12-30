//! Kuluu-owned art for the pointer arrow: a notched head whose tip is on the pointer, a gap, and
//! a small square behind it on the same diagonal, under a light that moves over both.
//!
//! The measured values come from the game's `anc     anc_m1` sprite in UI DAT 39542: six 32x20
//! cells on one quad, turned to point up-left. Shapes are drawn in cell units (`u` toward the
//! tip, `v` across) and colours are the mean of each region.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use kuluu_render_core::frame_clock::ROUTINE_FPS;

pub(super) const FRAMES: usize = 6;
/// The reference steps one cell each drawn frame of its 30 Hz loop (`FFXiMain.dll` 30261102_0
/// VA 0x10126340).
pub(super) const FRAME_SECS: f32 = 2.0 / ROUTINE_FPS;

/// Drawn frames in one cycle. The draw that finds the end of the cell list goes back to the first
/// cell and does not advance, so the first cell shows for two frames.
const CYCLE_STEPS: usize = FRAMES + 1;

/// The cell on screen after `elapsed_secs`.
pub(super) fn frame_at(elapsed_secs: f32) -> usize {
    ((elapsed_secs / FRAME_SECS) as usize % CYCLE_STEPS).saturating_sub(1)
}

const CELL: Vec2 = Vec2::new(32.0, 20.0);
/// The quad's corner at cell (0, 0) and its two sides, in points from the tip, y down.
const CORNER: Vec2 = Vec2::new(7.5, 14.5);
const ALONG_U: Vec2 = Vec2::new(-11.0, -11.0);
const ALONG_V: Vec2 = Vec2::new(7.0, -7.0);

/// The head, clockwise from the tip, with the notch last but one.
const HEAD: [Vec2; 4] = [
    Vec2::new(32.0, 10.0),
    Vec2::new(10.0, 20.0),
    Vec2::new(14.5, 10.0),
    Vec2::new(10.0, 0.0),
];
const SQUARE: [Vec2; 4] = [
    Vec2::new(0.0, 10.0),
    Vec2::new(5.0, 4.0),
    Vec2::new(12.0, 10.0),
    Vec2::new(5.0, 16.0),
];
/// The `u` that splits the head into the part by the notch and the part by the tip.
const HEAD_SPLIT: f32 = 21.0;
/// Width of the dark rim around both shapes, in cell units.
const RIM_WIDTH: f32 = 1.4;

/// The colours of one frame: the square's two halves, then the head's four quarters, each as
/// `[v < 10, v >= 10]`, by the notch and by the tip.
struct Light {
    square: [[u8; 3]; 2],
    base: [[u8; 3]; 2],
    tip: [[u8; 3]; 2],
}

const LIGHT: [Light; FRAMES] = [
    Light {
        square: [[203, 161, 120], [201, 154, 108]],
        base: [[189, 133, 85], [218, 173, 134]],
        tip: [[212, 159, 113], [188, 127, 75]],
    },
    Light {
        square: [[209, 174, 140], [207, 168, 136]],
        base: [[196, 141, 93], [222, 191, 165]],
        tip: [[218, 179, 144], [190, 137, 83]],
    },
    Light {
        square: [[210, 182, 158], [211, 181, 154]],
        base: [[205, 162, 124], [223, 193, 169]],
        tip: [[218, 187, 162], [207, 154, 110]],
    },
    Light {
        square: [[216, 183, 153], [208, 175, 146]],
        base: [[216, 184, 157], [222, 190, 163]],
        tip: [[222, 187, 159], [212, 185, 157]],
    },
    Light {
        square: [[179, 128, 81], [181, 129, 85]],
        base: [[206, 143, 87], [177, 124, 79]],
        tip: [[181, 123, 82], [203, 139, 78]],
    },
    Light {
        square: [[214, 178, 150], [199, 144, 98]],
        base: [[221, 194, 170], [196, 133, 81]],
        tip: [[214, 177, 146], [173, 115, 63]],
    },
];
const RIM: [u8; 3] = [88, 61, 43];
/// Bevy UI blends in linear light, so the fill takes an alpha under the sheet's 0.75 to give
/// about the reference's mix over dark and mid backgrounds. It is computed, not fitted on a
/// frame pair.
const FILL_ALPHA: f32 = 0.6;
const RIM_ALPHA: f32 = 0.4;

/// The image's top left corner from the tip, and its side, in points.
pub(super) const ART_ORIGIN: f32 = -2.0;
pub(super) const ART_SPAN: f32 = 16.0;
/// Texture pixels per point, so the art stays sharp at large UI scales.
const TEXELS: f32 = 8.0;

fn to_cell(point: Vec2) -> Vec2 {
    let from_corner = point - CORNER;
    Vec2::new(
        from_corner.dot(ALONG_U) / ALONG_U.length_squared(),
        from_corner.dot(ALONG_V) / ALONG_V.length_squared(),
    ) * CELL
}

fn inside(p: Vec2, poly: &[Vec2]) -> bool {
    let mut odd = false;
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            odd = !odd;
        }
    }
    odd
}

fn edge_distance(p: Vec2, poly: &[Vec2]) -> f32 {
    (0..poly.len())
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            p.distance(a.lerp(b, t))
        })
        .fold(f32::MAX, f32::min)
}

/// The colour and alpha of `frame` at `point`, in points from the tip.
fn sample(frame: usize, point: Vec2) -> Option<([u8; 3], f32)> {
    let p = to_cell(point);
    let light = &LIGHT[frame];
    let side = usize::from(p.y >= CELL.y / 2.0);
    if inside(p, &HEAD) {
        let quarters = if p.x < HEAD_SPLIT {
            light.base
        } else {
            light.tip
        };
        Some((quarters[side], FILL_ALPHA))
    } else if inside(p, &SQUARE) {
        Some((light.square[side], FILL_ALPHA))
    } else {
        [&HEAD, &SQUARE]
            .into_iter()
            .any(|poly| edge_distance(p, poly) <= RIM_WIDTH)
            .then_some((RIM, RIM_ALPHA))
    }
}

/// The image of one frame, supersampled.
fn frame_image(frame: usize) -> Image {
    const SAMPLES: u32 = 4;
    let side = (ART_SPAN * TEXELS) as u32;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let mut colour = Vec3::ZERO;
            let mut alpha = 0.0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let texel = Vec2::new(
                        x as f32 + (sx as f32 + 0.5) / SAMPLES as f32,
                        y as f32 + (sy as f32 + 0.5) / SAMPLES as f32,
                    );
                    if let Some(([r, g, b], a)) =
                        sample(frame, texel / TEXELS + Vec2::splat(ART_ORIGIN))
                    {
                        colour += Vec3::new(f32::from(r), f32::from(g), f32::from(b)) * a;
                        alpha += a;
                    }
                }
            }
            if alpha > 0.0 {
                colour /= alpha;
            }
            let alpha = alpha / (SAMPLES * SAMPLES) as f32;
            data.extend_from_slice(&[
                colour.x.round() as u8,
                colour.y.round() as u8,
                colour.z.round() as u8,
                (alpha * 255.0).round() as u8,
            ]);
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
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// The images of the arrow's frames, made once.
#[derive(Resource, Debug, Clone)]
pub(super) struct ArrowFrames(pub(super) [Handle<Image>; FRAMES]);

impl ArrowFrames {
    pub(super) fn new(images: &mut Assets<Image>) -> Self {
        Self(std::array::from_fn(|frame| images.add(frame_image(frame))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(point: Vec2) -> bool {
        sample(0, point).is_some_and(|(_, alpha)| alpha == FILL_ALPHA)
    }

    #[test]
    fn the_cell_steps_at_thirty_hertz_and_the_first_shows_twice_a_cycle() {
        let cells: Vec<usize> = (0..=CYCLE_STEPS)
            .map(|step| frame_at(FRAME_SECS * (step as f32 + 0.5)))
            .collect();
        assert_eq!(cells, [0, 0, 1, 2, 3, 4, 5, 0]);
    }

    #[test]
    fn the_tip_is_on_the_pointer_and_a_gap_parts_the_head_from_the_square() {
        let diagonal = |d: f32| Vec2::splat(d);
        assert!(to_cell(Vec2::ZERO).distance(Vec2::new(32.0, 10.0)) < 1e-3);
        assert!(filled(diagonal(1.0)), "head behind the tip");
        assert!(!filled(diagonal(-0.5)), "nothing ahead of the tip");
        assert!(!filled(diagonal(6.4)), "gap");
        assert!(filled(diagonal(9.0)), "square");
        assert!(!filled(diagonal(11.5)), "past the square");
    }

    #[test]
    fn the_art_box_holds_both_shapes_and_their_rim() {
        for x in 0..=32 {
            let at = ART_ORIGIN + x as f32 * 0.5;
            for edge in [ART_ORIGIN, ART_ORIGIN + ART_SPAN] {
                assert!(sample(0, Vec2::new(at, edge)).is_none());
                assert!(sample(0, Vec2::new(edge, at)).is_none());
            }
        }
    }
}
