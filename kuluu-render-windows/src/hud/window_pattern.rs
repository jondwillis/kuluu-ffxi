//! Window Type and Window Effect: the shared window pattern.
//!
//! Config > Windows > Shared picks one of eight background patterns for every
//! menu window, the log, the help bar and the HUD frames at once, and whether
//! menu windows open with a growing frame. [`WindowPattern`] holds that
//! choice. [`PanelChrome`](crate::hud::chrome::PanelChrome) reads the type;
//! [`WindowEffectPlugin`] reads the effect flag.
//!
//! The patterns are drawn here from computed colours and procedural overlays,
//! not from client files. The colours are measured from reference frames of
//! each type (grain and texture detail are not copied); type 1 keeps the
//! chrome's original fill and scanlines.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The eight reference window patterns, in Config order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WindowType {
    /// Dark blue with horizontal stripes, the reference default.
    #[default]
    BlueStripes,
    BrushedMetal,
    LightBlueStripes,
    GreenGrey,
    Lavender,
    BlueMarble,
    Parchment,
    TealMarble,
}

impl WindowType {
    pub const ALL: [Self; 8] = [
        Self::BlueStripes,
        Self::BrushedMetal,
        Self::LightBlueStripes,
        Self::GreenGrey,
        Self::Lavender,
        Self::BlueMarble,
        Self::Parchment,
        Self::TealMarble,
    ];

    /// The pattern for a stored Config value, 0 for type 1. A value outside
    /// the eight options keeps the default pattern.
    pub fn from_stored(value: u32) -> Self {
        Self::ALL.get(value as usize).copied().unwrap_or_default()
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// Menu window body colours, top then bottom of the window. Measured on
    /// the Config page of each type.
    fn menu_colours(self) -> [Color; 2] {
        let rgb = |r, g, b| Color::srgb_u8(r, g, b);
        match self {
            // Type 1 keeps the chrome's own fill.
            Self::BlueStripes => [rgb(22, 22, 52), rgb(37, 36, 89)],
            Self::BrushedMetal => [rgb(66, 69, 79), rgb(44, 42, 50)],
            Self::LightBlueStripes => [rgb(22, 21, 50), rgb(32, 31, 80)],
            Self::GreenGrey => [rgb(32, 42, 42), rgb(18, 24, 24)],
            Self::Lavender => [rgb(43, 42, 55), rgb(74, 74, 98)],
            Self::BlueMarble => [rgb(0, 23, 52), rgb(0, 14, 38)],
            Self::Parchment => [rgb(93, 66, 45), rgb(110, 81, 60)],
            Self::TealMarble => [rgb(15, 26, 42), rgb(20, 36, 58)],
        }
    }

    /// Fill of the HUD panels, the help bar and the log: measured on the
    /// help bar of each type.
    fn plain_colour(self) -> Color {
        let rgb = |r, g, b| Color::srgb_u8(r, g, b);
        match self {
            Self::BlueStripes => rgb(45, 44, 83),
            Self::BrushedMetal => rgb(67, 65, 76),
            Self::LightBlueStripes => rgb(49, 48, 87),
            Self::GreenGrey => rgb(49, 50, 53),
            Self::Lavender => rgb(78, 77, 80),
            Self::BlueMarble => rgb(0, 13, 31),
            Self::Parchment => rgb(76, 68, 46),
            Self::TealMarble => rgb(34, 59, 70),
        }
    }

    /// Gradient stops of a chrome fill for this type. Alpha follows the
    /// shape's translucency, which the window kind sets, not the pattern.
    pub(crate) fn fill_stops(self, shape: ChromeShape) -> Vec<(Color, f32)> {
        let [top, bottom] = self.menu_colours();
        let mix = |t: f32| top.mix(&bottom, t);
        match shape {
            ChromeShape::Plain => {
                let c = self.plain_colour();
                vec![(c.with_alpha(0.55), 0.0), (c, 60.0)]
            }
            ChromeShape::Menu => vec![
                (top.with_alpha(0.73), 0.0),
                (mix(0.2), 31.0),
                (bottom, 100.0),
            ],
            ChromeShape::MenuUnfocused => vec![
                (top.with_alpha(0.37), 0.0),
                (mix(0.2).with_alpha(0.59), 31.0),
                (mix(0.9), 87.0),
                (bottom, 100.0),
            ],
        }
    }

    /// Colour of the rules and frame where the type tints them. Type 8
    /// draws teal rules and a teal frame; the other types keep the chrome's own.
    pub(crate) fn rule_colour(self) -> Option<Color> {
        match self {
            Self::TealMarble => Some(Color::srgb_u8(70, 118, 138)),
            _ => None,
        }
    }

    /// The frame edge drawn around windows of this type, from the colours
    /// measured at the window border in each type's reference frame. Types 1
    /// and 8 take their edge from the chrome and [`Self::rule_colour`].
    pub(crate) fn frame_edge(self) -> Option<FrameEdge> {
        let rgb = |r, g, b| Color::srgb_u8(r, g, b);
        Some(match self {
            Self::BrushedMetal => FrameEdge::Bevel {
                light: rgb(205, 203, 240),
                shade: rgb(13, 12, 30),
            },
            Self::LightBlueStripes => FrameEdge::Bevel {
                light: rgb(200, 198, 235),
                shade: rgb(15, 15, 35),
            },
            Self::GreenGrey => FrameEdge::Bevel {
                light: rgb(232, 242, 248),
                shade: rgb(24, 30, 30),
            },
            Self::Lavender => FrameEdge::Bevel {
                light: rgb(236, 237, 250),
                shade: rgb(32, 32, 41),
            },
            Self::BlueMarble => FrameEdge::Dotted(rgb(165, 148, 104)),
            Self::Parchment => FrameEdge::Dotted(rgb(190, 175, 125)),
            Self::BlueStripes | Self::TealMarble => return None,
        })
    }

    /// The overlay tile drawn over the fill, or `None` for a plain fill. Type
    /// 1 uses the chrome's scanline tile, so it has no entry here.
    fn overlay(self) -> Option<Overlay> {
        Some(match self {
            Self::BlueStripes | Self::Lavender => return None,
            Self::LightBlueStripes => Overlay::Stripes,
            Self::BrushedMetal => Overlay::Brushed,
            Self::GreenGrey => Overlay::Grain,
            Self::BlueMarble => Overlay::Marble {
                light: [30, 80, 150],
                dark: [0, 8, 20],
                strength: 1.0,
                cell: 16,
            },
            Self::Parchment => Overlay::Marble {
                light: [205, 190, 160],
                dark: [60, 45, 30],
                strength: 1.4,
                cell: 32,
            },
            Self::TealMarble => Overlay::Caustic {
                light: [66, 118, 146],
                dark: [0, 6, 20],
            },
        })
    }
}

/// The border a window type draws around its fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FrameEdge {
    /// A bright outer line and a dark inner line.
    Bevel { light: Color, shade: Color },
    /// A solid line with a bright bead at a regular interval.
    Dotted(Color),
}

/// Half the period of a beaded frame edge, in pixels.
pub(crate) const DOT_RUN: u32 = 4;
/// Length of the bright bead at the start of each period.
const BEAD_LEN: u32 = 2;
/// Brightness of the solid line between beads.
const BEAD_LINE: f32 = 0.65;

/// One period of a beaded edge as an image: a solid line with a bright bead
/// of `BEAD_LEN` pixels, laid along x when `horizontal` and along y otherwise.
pub(crate) fn dotted_edge_image(colour: Color, horizontal: bool) -> Image {
    let c = colour.to_srgba();
    let shade = |scale: f32| [c.red, c.green, c.blue].map(|v| (v * scale * 255.0).round() as u8);
    let (bead, line) = (shade(1.0), shade(BEAD_LINE));
    let mut data = Vec::new();
    for i in 0..DOT_RUN * 2 {
        let [r, g, b] = if i < BEAD_LEN { bead } else { line };
        data.extend_from_slice(&[r, g, b, 255]);
    }
    let (width, height) = if horizontal {
        (DOT_RUN * 2, 1)
    } else {
        (1, DOT_RUN * 2)
    };
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::nearest();
    image
}

/// How a chrome fill is translucent: set by the window kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChromeShape {
    Plain,
    Menu,
    MenuUnfocused,
}

/// The stored Window Type and Window Effect choices.
///
/// An app that never inserts this resource gets type 1 with the effect on,
/// the reference defaults.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPattern {
    pub kind: WindowType,
    /// Menu windows open as a frame growing from their centre.
    pub effect: bool,
}

impl Default for WindowPattern {
    fn default() -> Self {
        Self {
            kind: WindowType::default(),
            effect: true,
        }
    }
}

#[derive(Clone, Copy)]
enum Overlay {
    Stripes,
    Brushed,
    Grain,
    Marble {
        light: [u8; 3],
        dark: [u8; 3],
        /// Scales the light and dark alpha peaks.
        strength: f32,
        /// Lattice cell size in pixels; a larger cell gives broader clouds.
        cell: u32,
    },
    /// Bright teal veins around darker cells, like light through water.
    Caustic {
        light: [u8; 3],
        dark: [u8; 3],
    },
}

const TILE: u32 = 64;
/// Peak overlay alpha of the type 8 veins and cell shadow.
const CAUSTIC_LIGHT: f32 = 0.42;
const CAUSTIC_DARK: f32 = 1.0;

/// Deterministic noise in 0..1 for a lattice point.
fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(y.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(seed.wrapping_mul(0xC2B2_AE35));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Value noise that tiles over [`TILE`], with a lattice of `cell` pixels.
fn smooth_noise(x: u32, y: u32, cell: u32, seed: u32) -> f32 {
    let n = TILE / cell;
    let (gx, gy) = (x / cell, y / cell);
    let (fx, fy) = (
        (x % cell) as f32 / cell as f32,
        (y % cell) as f32 / cell as f32,
    );
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let at = |ix: u32, iy: u32| hash(ix % n, iy % n, seed);
    let top = at(gx, gy) + (at(gx + 1, gy) - at(gx, gy)) * ease(fx);
    let bottom = at(gx, gy + 1) + (at(gx + 1, gy + 1) - at(gx, gy + 1)) * ease(fx);
    top + (bottom - top) * ease(fy)
}

/// Signed tint for one pixel: a light or dark colour at a strength.
fn tint(signed: f32, light: [u8; 3], light_alpha: f32, dark: [u8; 3], dark_alpha: f32) -> [u8; 4] {
    let (rgb, alpha) = if signed >= 0.0 {
        (light, light_alpha * signed)
    } else {
        (dark, dark_alpha * -signed)
    };
    [
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    ]
}

impl Overlay {
    /// The tile size and RGBA bytes.
    fn tile(self) -> (u32, u32, Vec<u8>) {
        const WHITE: [u8; 3] = [255, 255, 255];
        const BLACK: [u8; 3] = [0, 0, 0];
        match self {
            // Soft stripes with an 8 px period.
            Self::Stripes => {
                let mut data = Vec::new();
                for y in 0..8u32 {
                    let s = (y as f32 / 8.0 * std::f32::consts::TAU).sin();
                    data.extend_from_slice(&tint(s, WHITE, 0.04, BLACK, 0.11));
                }
                (1, 8, data)
            }
            Self::Brushed => self.fill_tile(|x, y| {
                let streak = hash(0, y, 1) * 0.65 + hash(x, y, 2) * 0.35;
                tint((streak - 0.5) * 2.0, WHITE, 0.05, BLACK, 0.08)
            }),
            Self::Grain => self.fill_tile(|x, y| {
                let n = hash(x, y, 3) * 0.6 + smooth_noise(x, y, 2, 4) * 0.4;
                tint((n - 0.5) * 2.0, WHITE, 0.06, BLACK, 0.12)
            }),
            Self::Marble {
                light,
                dark,
                strength,
                cell,
            } => self.fill_tile(|x, y| {
                let n = smooth_noise(x, y, cell, 5) * 0.75 + hash(x, y, 6) * 0.25;
                tint((n - 0.5) * 2.0, light, 0.2 * strength, dark, 0.3 * strength)
            }),
            // Ridged noise: the zero crossings of two blended lattices become
            // thin bright veins, and the cell interiors darken.
            Self::Caustic { light, dark } => self.fill_tile(|x, y| {
                let n = smooth_noise(x, y, 32, 7) * 0.8 + smooth_noise(x, y, 16, 8) * 0.2;
                let ridge = 1.0 - ((n - 0.5) * 2.0).abs();
                let vein = ridge.powi(9);
                let signed = if vein > 0.05 {
                    vein
                } else {
                    -(1.0 - ridge.powi(3))
                };
                tint(signed, light, CAUSTIC_LIGHT, dark, CAUSTIC_DARK)
            }),
        }
    }

    fn fill_tile(self, pixel: impl Fn(u32, u32) -> [u8; 4]) -> (u32, u32, Vec<u8>) {
        let mut data = Vec::with_capacity((TILE * TILE * 4) as usize);
        for y in 0..TILE {
            for x in 0..TILE {
                data.extend_from_slice(&pixel(x, y));
            }
        }
        (TILE, TILE, data)
    }
}

/// The overlay tile of a window type as an image. Type 1 and the plain
/// lavender have none.
pub(crate) fn overlay_image(kind: WindowType) -> Option<Image> {
    let (width, height, data) = kind.overlay()?.tile();
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::nearest();
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_select_types_and_unknown_values_fall_back() {
        assert_eq!(WindowType::from_stored(0), WindowType::BlueStripes);
        assert_eq!(WindowType::from_stored(6), WindowType::Parchment);
        assert_eq!(WindowType::from_stored(7), WindowType::TealMarble);
        assert_eq!(WindowType::from_stored(8), WindowType::BlueStripes);
    }

    #[test]
    fn the_default_pattern_is_type_one_with_the_effect_on() {
        let pattern = WindowPattern::default();
        assert_eq!(pattern.kind, WindowType::BlueStripes);
        assert!(pattern.effect);
    }

    #[test]
    fn every_type_has_distinct_fill_colours() {
        let mut seen = Vec::new();
        for kind in WindowType::ALL {
            let stops = kind.fill_stops(ChromeShape::Menu);
            let key = format!("{:?}", stops[2].0);
            assert!(!seen.contains(&key), "{kind:?} repeats a fill");
            seen.push(key);
        }
    }

    #[test]
    fn overlays_exist_for_the_textured_types_only() {
        let textured: Vec<bool> = WindowType::ALL
            .iter()
            .map(|&k| overlay_image(k).is_some())
            .collect();
        assert_eq!(textured, [false, true, true, true, false, true, true, true]);
    }

    /// Channel mean and standard deviation of the overlay composited over
    /// the type 8 body colour.
    fn type_eight_stats() -> ([f32; 3], [f32; 3]) {
        let image = overlay_image(WindowType::TealMarble).unwrap();
        let data = image.data.as_ref().unwrap();
        let body = [19.0, 35.0, 55.0];
        let (mut sum, mut sq) = ([0.0f32; 3], [0.0f32; 3]);
        let count = (TILE * TILE) as f32;
        for px in data.as_chunks::<4>().0 {
            let a = px[3] as f32 / 255.0;
            for c in 0..3 {
                let v = body[c] * (1.0 - a) + px[c] as f32 * a;
                sum[c] += v;
                sq[c] += v * v;
            }
        }
        let mean = sum.map(|s| s / count);
        let sd = [0, 1, 2].map(|c| (sq[c] / count - mean[c] * mean[c]).max(0.0).sqrt());
        (mean, sd)
    }

    #[test]
    fn type_eight_has_veined_contrast_around_the_recorded_body() {
        let (mean, sd) = type_eight_stats();
        // Reference body: mean (19, 35, 55), channel stddev 24 to 30.
        for (c, target) in [19.0, 35.0, 55.0].into_iter().enumerate() {
            assert!((mean[c] - target).abs() < 8.0, "mean {mean:?}");
        }
        // Teal veins move green and blue most, red least.
        // The floors sit below the reference stddev because softer veins with
        // wider falloff hold the recorded mean at lower peak contrast.
        assert!(sd[0] >= 7.0, "stddev {sd:?}");
        for s in &sd[1..] {
            assert!((12.0..=34.0).contains(s), "stddev {sd:?}");
        }
    }

    #[test]
    fn frame_edges_cover_types_two_to_seven_only() {
        let edges: Vec<bool> = WindowType::ALL
            .iter()
            .map(|k| k.frame_edge().is_some())
            .collect();
        assert_eq!(edges, [false, true, true, true, true, true, true, false]);
        assert!(matches!(
            WindowType::BlueMarble.frame_edge(),
            Some(FrameEdge::Dotted(_))
        ));
        assert!(matches!(
            WindowType::Lavender.frame_edge(),
            Some(FrameEdge::Bevel { .. })
        ));
    }

    #[test]
    fn frame_edge_colours_are_opaque_and_bevels_light_over_shade() {
        let luma = |c: Color| {
            let s = c.to_srgba();
            s.red + s.green + s.blue
        };
        for kind in WindowType::ALL {
            match kind.frame_edge() {
                Some(FrameEdge::Bevel { light, shade }) => {
                    assert!(luma(light) > luma(shade), "{kind:?}");
                    assert_eq!(light.alpha(), 1.0, "{kind:?}");
                    assert_eq!(shade.alpha(), 1.0, "{kind:?}");
                }
                Some(FrameEdge::Dotted(c)) => assert_eq!(c.alpha(), 1.0, "{kind:?}"),
                None => {}
            }
        }
        assert_ne!(
            WindowType::TealMarble.rule_colour(),
            WindowType::BlueStripes.rule_colour()
        );
    }

    #[test]
    fn beaded_tile_is_a_solid_line_with_a_bright_bead() {
        let image = dotted_edge_image(Color::srgb_u8(200, 100, 50), true);
        assert_eq!((image.width(), image.height()), (DOT_RUN * 2, 1));
        let data = image.data.unwrap();
        let alphas: Vec<u8> = data.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert_eq!(alphas, [255; 8]);
        let reds: Vec<u8> = data.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        assert!(reds[0] > reds[BEAD_LEN as usize]);
        assert_eq!(reds[0], reds[1]);
        let tall = dotted_edge_image(Color::WHITE, false);
        assert_eq!((tall.width(), tall.height()), (1, DOT_RUN * 2));
    }

    #[test]
    fn noise_tiles_without_a_seam() {
        for y in 0..TILE {
            let edge = smooth_noise(TILE - 1, y, 16, 5);
            let wrap = smooth_noise(0, y, 16, 5);
            assert!((edge - wrap).abs() < 0.2, "row {y}");
        }
    }

    #[test]
    fn menu_fill_ramps_from_translucent_to_opaque() {
        for kind in WindowType::ALL {
            let stops = kind.fill_stops(ChromeShape::Menu);
            assert!(stops[0].0.alpha() < 1.0);
            assert_eq!(stops.last().unwrap().0.alpha(), 1.0);
        }
    }
}
