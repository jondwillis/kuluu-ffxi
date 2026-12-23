//! Kuluu-drawn marker icons, rasterized from vector shapes.
//!
//! The shapes follow the look in the reference frames of the away sub-values
//! (docs/lock-ak76-survey-67d9-p64-20261205.json), the Flamme holder
//! (docs/ak76-lock1-paired-observations-20261202.json) and allegiance 8 and 9
//! (docs/lock-bundle-ak76-paired-observations-20261204-w6.json). No game art is read.

use crate::nameplate_marker::glyph;

/// Side of the square icon in pixels.
pub const OWNED_MARKER_SIZE: u32 = 32;

/// Samples per pixel along each axis.
const SUPERSAMPLE: u32 = 4;

/// A shape in a 0..1 square with its origin at the top left.
enum Shape {
    /// A thick line with round ends.
    Stroke {
        a: [f32; 2],
        b: [f32; 2],
        half: f32,
    },
    Polygon(&'static [[f32; 2]]),
    /// The points of the first circle that are outside the second.
    Crescent {
        c: [f32; 2],
        r: f32,
        cut: [f32; 2],
        cut_r: f32,
    },
}

impl Shape {
    fn contains(&self, p: [f32; 2]) -> bool {
        let inside = |c: [f32; 2], r: f32| (p[0] - c[0]).hypot(p[1] - c[1]) <= r;
        match *self {
            Shape::Stroke { a, b, half } => {
                let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let len2 = ab[0] * ab[0] + ab[1] * ab[1];
                let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0);
                (ap[0] - ab[0] * t).hypot(ap[1] - ab[1] * t) <= half
            }
            Shape::Polygon(points) => {
                let mut odd = false;
                for (i, a) in points.iter().enumerate() {
                    let b = points[(i + 1) % points.len()];
                    if (a[1] > p[1]) != (b[1] > p[1])
                        && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
                    {
                        odd = !odd;
                    }
                }
                odd
            }
            Shape::Crescent { c, r, cut, cut_r } => inside(c, r) && !inside(cut, cut_r),
        }
    }
}

/// Later layers paint over earlier ones.
type Layer = (Shape, [u8; 3]);

const PETAL_PINK: [u8; 3] = [236, 166, 150];
const PETAL_LIGHT: [u8; 3] = [250, 208, 196];
const SNOW_BLUE: [u8; 3] = [150, 190, 232];
const MOON_YELLOW: [u8; 3] = [220, 214, 104];
const OUTLINE: [u8; 3] = [34, 28, 26];
const STEEL: [u8; 3] = [196, 188, 172];
const STEEL_DARK: [u8; 3] = [112, 100, 90];
const HILT_BRASS: [u8; 3] = [158, 116, 66];
const FLAME_RED: [u8; 3] = [160, 58, 36];
const FLAME_DARK: [u8; 3] = [98, 40, 30];
const FLAME_TIP: [u8; 3] = [232, 214, 200];

fn petal() -> Vec<Layer> {
    vec![
        (
            Shape::Polygon(&[
                [0.14, 0.62],
                [0.20, 0.38],
                [0.40, 0.20],
                [0.66, 0.12],
                [0.88, 0.16],
                [0.86, 0.42],
                [0.72, 0.66],
                [0.50, 0.82],
                [0.26, 0.80],
            ]),
            PETAL_PINK,
        ),
        (
            Shape::Stroke {
                a: [0.34, 0.56],
                b: [0.68, 0.28],
                half: 0.07,
            },
            PETAL_LIGHT,
        ),
    ]
}

fn snowflake() -> Vec<Layer> {
    let mut layers = Vec::new();
    let center = [0.5, 0.5];
    for arm in 0..6 {
        let angle = std::f32::consts::FRAC_PI_3 * arm as f32;
        let at = |r: f32, turn: f32| {
            [
                center[0] + r * (angle + turn).sin(),
                center[1] - r * (angle + turn).cos(),
            ]
        };
        let fork = at(0.27, 0.0);
        layers.push((
            Shape::Stroke {
                a: center,
                b: at(0.45, 0.0),
                half: 0.045,
            },
            SNOW_BLUE,
        ));
        for side in [-1.0, 1.0] {
            layers.push((
                Shape::Stroke {
                    a: fork,
                    b: at(0.41, side * 0.32),
                    half: 0.035,
                },
                SNOW_BLUE,
            ));
        }
    }
    layers
}

fn crescent() -> Vec<Layer> {
    vec![(
        Shape::Crescent {
            c: [0.48, 0.52],
            r: 0.40,
            cut: [0.68, 0.36],
            cut_r: 0.34,
        },
        MOON_YELLOW,
    )]
}

fn crossed_weapons() -> Vec<Layer> {
    let blade = |a: [f32; 2], b: [f32; 2], half: f32, color| (Shape::Stroke { a, b, half }, color);
    let mut layers = vec![
        blade([0.14, 0.86], [0.86, 0.14], 0.12, OUTLINE),
        blade([0.14, 0.14], [0.86, 0.86], 0.12, OUTLINE),
        blade([0.34, 0.66], [0.86, 0.14], 0.06, STEEL),
        blade([0.34, 0.34], [0.84, 0.84], 0.06, STEEL_DARK),
    ];
    for (a, b) in [([0.22, 0.56], [0.46, 0.80]), ([0.22, 0.44], [0.46, 0.20])] {
        layers.push(blade(a, b, 0.055, HILT_BRASS));
    }
    for (a, b) in [([0.14, 0.86], [0.32, 0.68]), ([0.14, 0.14], [0.32, 0.32])] {
        layers.push(blade(a, b, 0.065, HILT_BRASS));
    }
    layers
}

fn flame() -> Vec<Layer> {
    vec![
        (
            Shape::Polygon(&[
                [0.04, 0.80],
                [0.30, 0.46],
                [0.46, 0.20],
                [0.62, 0.12],
                [0.72, 0.36],
                [0.96, 0.78],
                [0.62, 0.88],
                [0.32, 0.88],
            ]),
            FLAME_RED,
        ),
        (
            Shape::Polygon(&[
                [0.04, 0.80],
                [0.40, 0.62],
                [0.66, 0.66],
                [0.62, 0.88],
                [0.32, 0.88],
            ]),
            FLAME_DARK,
        ),
        (
            Shape::Polygon(&[
                [0.38, 0.32],
                [0.46, 0.20],
                [0.62, 0.12],
                [0.67, 0.26],
                [0.52, 0.34],
            ]),
            FLAME_TIP,
        ),
    ]
}

fn layers(code: u8) -> Option<Vec<Layer>> {
    Some(match code {
        glyph::NPC_AWAY_5 => petal(),
        glyph::NPC_AWAY_6 => snowflake(),
        glyph::NPC_AWAY_7 => crescent(),
        glyph::BELLIGERENT => crossed_weapons(),
        glyph::FLAMME => flame(),
        _ => return None,
    })
}

/// The straight-alpha RGBA of a Kuluu-drawn marker, `OWNED_MARKER_SIZE` square, or none for a
/// code that has no owned art.
pub fn owned_marker_rgba(code: u8) -> Option<Vec<u8>> {
    let layers = layers(code)?;
    let side = OWNED_MARKER_SIZE;
    let step = 1.0 / (side * SUPERSAMPLE) as f32;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (mut sum, mut hits) = ([0u32; 3], 0u32);
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let p = [
                        ((x * SUPERSAMPLE + sx) as f32 + 0.5) * step,
                        ((y * SUPERSAMPLE + sy) as f32 + 0.5) * step,
                    ];
                    if let Some((_, color)) = layers.iter().rev().find(|(s, _)| s.contains(p)) {
                        for (total, channel) in sum.iter_mut().zip(color) {
                            *total += u32::from(*channel);
                        }
                        hits += 1;
                    }
                }
            }
            let samples = SUPERSAMPLE * SUPERSAMPLE;
            rgba.extend(sum.map(|total| (total / hits.max(1)) as u8));
            rgba.push((hits * 255 / samples) as u8);
        }
    }
    Some(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_owned_marker_paints_part_of_its_square() {
        for code in [
            glyph::NPC_AWAY_5,
            glyph::NPC_AWAY_6,
            glyph::NPC_AWAY_7,
            glyph::BELLIGERENT,
            glyph::FLAMME,
        ] {
            let rgba = owned_marker_rgba(code).expect("owned art");
            let pixels = (OWNED_MARKER_SIZE * OWNED_MARKER_SIZE) as usize;
            assert_eq!(rgba.len(), pixels * 4);
            let painted = rgba.iter().skip(3).step_by(4).filter(|a| **a > 0).count();
            assert!(painted > pixels / 10 && painted < pixels, "0x{code:02X}");
        }
        assert_eq!(owned_marker_rgba(glyph::MENTOR), None);
    }
}
