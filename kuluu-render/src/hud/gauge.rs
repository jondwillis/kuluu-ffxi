//! The status gauge shared by the Solo, party and Target panels.
//!
//! A gauge is a flex row: a rounded left cap, a body that holds the empty
//! track and the fill, and a rounded right cap. Caps have a fixed width in
//! UI units; the fill is a percent of the body. Each part is a stack of
//! one-colour rows, so the shading is Kuluu-drawn and scales without
//! reference bitmaps.
//!
//! Colours are sampled from the reference at 1:1 UI pixels: pin `4cb22de`,
//! game `30261102_0`, baseline profile, WHM 99 in Southern San d'Oria, at
//! MP 1, 495 and 991 of 991 and Target HP 81 percent. The Solo and Target HP
//! gauges have the same art and the same 71-pixel span.

use bevy::prelude::*;

use super::style::{
    self,
    bar::{row_bands, row_bands_with_opacity},
    Length,
};

/// Which art a gauge draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaugeKind {
    /// Solo, party and Target HP.
    Hp,
    /// Solo and party MP.
    Mp,
}

/// One gauge kind's measured art. Every row list runs top to bottom and has
/// `rows` entries.
pub struct GaugeArt {
    /// Full span, caps included.
    pub width: Length,
    pub rows: usize,
    pub cap_width: Length,
    pub left_cap: &'static [[u8; 3]],
    pub right_cap: &'static [[u8; 3]],
    pub track: &'static [[u8; 3]],
    pub fill: &'static [[u8; 3]],
    /// One colour for the fill where row shading does not apply.
    pub flat_fill: Color,
}

/// HP: x 1181-1251, rows 683-690 (Solo) and 653-660 (Target).
const HP: GaugeArt = GaugeArt {
    width: Length::points(71.0),
    rows: 8,
    cap_width: Length::points(4.0),
    left_cap: &[
        [115, 129, 87],
        [115, 129, 87],
        [207, 236, 174],
        [207, 236, 174],
        [182, 163, 107],
        [145, 127, 83],
        [107, 91, 58],
        [33, 20, 8],
    ],
    right_cap: &[
        [24, 20, 8],
        [86, 99, 49],
        [86, 99, 49],
        [86, 99, 49],
        [86, 63, 41],
        [86, 63, 41],
        [86, 63, 41],
        [24, 16, 8],
    ],
    track: &style::bar::HP_TRACK_ROWS,
    fill: &style::bar::HP_FILL_ROWS,
    flat_fill: style::bar::HP_FILL,
};

/// MP: x 1203-1256, rows 693-698. The fill covers the four middle rows; the
/// top and bottom rows stay track-coloured at every MP level.
const MP: GaugeArt = GaugeArt {
    width: Length::points(54.0),
    rows: 6,
    cap_width: Length::points(3.0),
    left_cap: &[
        [131, 143, 151],
        [243, 255, 252],
        [243, 255, 253],
        [213, 194, 182],
        [121, 107, 125],
        [136, 129, 141],
    ],
    right_cap: &[
        [126, 151, 132],
        [139, 170, 146],
        [139, 170, 146],
        [148, 133, 141],
        [108, 95, 117],
        [123, 117, 133],
    ],
    track: &[
        [108, 113, 155],
        [123, 133, 170],
        [123, 133, 171],
        [118, 121, 164],
        [117, 120, 165],
        [131, 142, 181],
    ],
    fill: &[
        [108, 113, 155],
        [194, 226, 152],
        [194, 226, 148],
        [215, 244, 154],
        [215, 244, 150],
        [131, 142, 181],
    ],
    flat_fill: Color::srgb(205.0 / 255.0, 235.0 / 255.0, 152.0 / 255.0),
};

impl GaugeKind {
    pub const fn art(self) -> &'static GaugeArt {
        match self {
            Self::Hp => &HP,
            Self::Mp => &MP,
        }
    }
}

/// How the body is painted. Caps and geometry are the same in both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GaugePaint {
    /// The measured row shading of the baseline profile.
    Reference,
    /// The `hp_ramp_colors` restyle: one fill colour on a plain track.
    Flat { fill: Color, track: Color },
    /// The measured track and caps with the fill shaded from one colour, for
    /// a resource that has no measured fill rows of its own.
    Tinted { fill: Color },
}

impl GaugePaint {
    /// Background colours of the body and the fill. The row shading draws
    /// in child nodes, so these stay clear in the reference paint.
    pub fn backgrounds(self) -> (Color, Color) {
        match self {
            Self::Reference | Self::Tinted { .. } => (Color::NONE, Color::NONE),
            Self::Flat { fill, track } => (track, fill),
        }
    }

    pub fn bands_display(self) -> Display {
        match self {
            Self::Reference | Self::Tinted { .. } => Display::Flex,
            Self::Flat { .. } => Display::None,
        }
    }

    /// Row shading of the fill at full opacity.
    fn fill_bands(self, kind: GaugeKind) -> BackgroundGradient {
        match self {
            Self::Tinted { fill } => tinted_fill_bands(kind, fill, 1.0),
            Self::Reference | Self::Flat { .. } => row_bands(kind.art().fill),
        }
    }
}

/// Row shading for a fill of `kind` in another colour. The first and last
/// rows are the track-coloured edge of the measured fill and stay as they
/// are. Each row between keeps its brightness relative to the flat fill.
pub fn tinted_fill_bands(kind: GaugeKind, fill: Color, opacity: f32) -> BackgroundGradient {
    let art = kind.art();
    let peak = |[r, g, b]: [u8; 3]| f32::from(r.max(g).max(b));
    let flat = art.flat_fill.to_srgba();
    let flat_peak = (flat.red.max(flat.green).max(flat.blue) * 255.0).max(1.0);
    let tint = fill.to_srgba();
    let last = art.fill.len().saturating_sub(1);
    let rows: Vec<[u8; 3]> = art
        .fill
        .iter()
        .enumerate()
        .map(|(row, measured)| {
            if row == 0 || row == last {
                return *measured;
            }
            let shade = peak(*measured) / flat_peak;
            [tint.red, tint.green, tint.blue]
                .map(|part| (part * shade * 255.0).round().clamp(0.0, 255.0) as u8)
        })
        .collect();
    row_bands_with_opacity(&rows, opacity)
}

/// A second fill drawn over the first, for a resource shown in two layers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaugeOverlay {
    /// Filled part, 0-100.
    pub percent: f32,
    pub fill: Color,
    pub opacity: f32,
}

/// Marks the body node: the empty track, parent of the fill.
#[derive(Component)]
pub struct GaugeTrack;

/// Marks the fill node; its width is the filled percent of the body.
#[derive(Component)]
pub struct GaugeFill;

/// Marks the row-shading layers that the flat paint hides.
#[derive(Component)]
pub struct GaugeBands;

/// Entities of a spawned gauge, for panels that update it in place.
pub struct GaugeParts {
    pub root: Entity,
    pub track: Entity,
    pub fill: Entity,
    pub bands: [Entity; 2],
    /// Fill and row shading of the second layer, when the gauge has one.
    pub overlay: Option<[Entity; 2]>,
}

/// A gauge to spawn. Callers place it with `margin` inside a flex row.
#[derive(Debug, Clone, Copy)]
pub struct Gauge {
    pub kind: GaugeKind,
    /// UI scale; the art is measured at 1.0.
    pub scale: f32,
    /// Filled part, 0-100.
    pub percent: f32,
    pub paint: GaugePaint,
    pub margin: UiRect,
    /// Take the free width of the parent row instead of the measured span.
    pub stretch: bool,
    pub overlay: Option<GaugeOverlay>,
}

impl Gauge {
    pub fn new(kind: GaugeKind, scale: f32, percent: f32) -> Self {
        Self {
            kind,
            scale,
            percent,
            paint: GaugePaint::Reference,
            margin: UiRect::default(),
            stretch: false,
            overlay: None,
        }
    }

    /// Fills the free width of the parent flex row, so gauges in a column of
    /// rows share both edges.
    pub fn stretch(self) -> Self {
        Self {
            stretch: true,
            ..self
        }
    }

    pub fn overlay(self, overlay: GaugeOverlay) -> Self {
        Self {
            overlay: Some(overlay),
            ..self
        }
    }

    pub fn paint(self, paint: GaugePaint) -> Self {
        Self { paint, ..self }
    }

    pub fn margin(self, margin: UiRect) -> Self {
        Self { margin, ..self }
    }

    pub fn spawn(self, parent: &mut ChildSpawnerCommands) -> GaugeParts {
        let Self {
            kind,
            scale,
            percent,
            paint,
            margin,
            stretch,
            overlay,
        } = self;
        let art = kind.art();
        let (width, flex_grow, flex_shrink) = if stretch {
            (Val::Auto, 1.0, 1.0)
        } else {
            (art.width.times(scale).val(), 0.0, 0.0)
        };
        let mut overlay_parts = None;
        let (track_bg, fill_bg) = paint.backgrounds();
        let mut track = Entity::PLACEHOLDER;
        let mut fill = Entity::PLACEHOLDER;
        let mut bands = [Entity::PLACEHOLDER; 2];
        let root = parent
            .spawn(Node {
                width,
                min_width: Val::Px(0.0),
                height: Length::points(art.rows as f32).times(scale).val(),
                margin,
                flex_direction: FlexDirection::Row,
                flex_grow,
                flex_shrink,
                ..default()
            })
            .with_children(|gauge| {
                spawn_cap(gauge, art, scale, art.left_cap, true);
                track = gauge
                    .spawn((
                        GaugeTrack,
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(track_bg),
                    ))
                    .with_children(|body| {
                        bands[0] = spawn_bands(body, row_bands(art.track), paint);
                        fill = body
                            .spawn((GaugeFill, fill_node(percent), BackgroundColor(fill_bg)))
                            .with_children(|f| {
                                bands[1] = spawn_bands(f, paint.fill_bands(kind), paint);
                            })
                            .id();
                        if let Some(layer) = overlay {
                            let mut layer_bands = Entity::PLACEHOLDER;
                            let layer_fill = body
                                .spawn(fill_node(layer.percent))
                                .with_children(|f| {
                                    layer_bands = spawn_bands(
                                        f,
                                        tinted_fill_bands(kind, layer.fill, layer.opacity),
                                        GaugePaint::Reference,
                                    );
                                })
                                .id();
                            overlay_parts = Some([layer_fill, layer_bands]);
                        }
                    })
                    .id();
                spawn_cap(gauge, art, scale, art.right_cap, false);
            })
            .id();
        GaugeParts {
            root,
            track,
            fill,
            bands,
            overlay: overlay_parts,
        }
    }
}

fn fill_node(percent: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        bottom: Val::Px(0.0),
        width: Val::Percent(percent.clamp(0.0, 100.0)),
        ..default()
    }
}

fn spawn_cap(
    gauge: &mut ChildSpawnerCommands,
    art: &GaugeArt,
    scale: f32,
    rows: &'static [[u8; 3]],
    left: bool,
) {
    gauge.spawn((
        Node {
            width: art.cap_width.times(scale).val(),
            height: Val::Percent(100.0),
            flex_shrink: 0.0,
            border_radius: if left {
                BorderRadius::left(Val::Percent(50.0))
            } else {
                BorderRadius::right(Val::Percent(50.0))
            },
            ..default()
        },
        row_bands(rows),
    ));
}

fn spawn_bands(
    parent: &mut ChildSpawnerCommands,
    shading: BackgroundGradient,
    paint: GaugePaint,
) -> Entity {
    parent
        .spawn((
            GaugeBands,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                display: paint.bands_display(),
                ..default()
            },
            shading,
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_list_matches_its_gauge_height() {
        for kind in [GaugeKind::Hp, GaugeKind::Mp] {
            let art = kind.art();
            for rows in [art.left_cap, art.right_cap, art.track, art.fill] {
                assert_eq!(rows.len(), art.rows, "{kind:?}");
            }
        }
    }

    #[test]
    fn the_mp_fill_keeps_the_track_edge_rows() {
        let art = GaugeKind::Mp.art();
        assert_eq!(art.fill.first(), art.track.first());
        assert_eq!(art.fill.last(), art.track.last());
    }

    fn spawn(paint: GaugePaint) -> (World, GaugeParts) {
        use bevy::ecs::world::CommandQueue;
        let mut world = World::new();
        let mut queue = CommandQueue::default();
        let mut parts = None;
        Commands::new(&mut queue, &world)
            .spawn(Node::default())
            .with_children(|p| {
                parts = Some(Gauge::new(GaugeKind::Hp, 2.0, 40.0).paint(paint).spawn(p));
            });
        queue.apply(&mut world);
        (world, parts.unwrap())
    }

    #[test]
    fn a_gauge_scales_its_span_and_fills_by_percent() {
        let (world, parts) = spawn(GaugePaint::Reference);
        let root = world.get::<Node>(parts.root).unwrap();
        assert_eq!(root.width, Length::points(142.0).val());
        assert_eq!(root.height, Length::points(16.0).val());
        let fill = world.get::<Node>(parts.fill).unwrap();
        assert_eq!(fill.width, Val::Percent(40.0));
        assert!(world.get::<GaugeTrack>(parts.track).is_some());
    }

    #[test]
    fn a_stretched_gauge_takes_the_row_width_and_keeps_its_height() {
        use bevy::ecs::world::CommandQueue;
        let mut world = World::new();
        let mut queue = CommandQueue::default();
        let mut parts = None;
        Commands::new(&mut queue, &world)
            .spawn(Node::default())
            .with_children(|p| {
                let overlay = GaugeOverlay {
                    percent: 25.0,
                    fill: Color::WHITE,
                    opacity: 0.5,
                };
                parts = Some(
                    Gauge::new(GaugeKind::Hp, 1.0, 100.0)
                        .stretch()
                        .overlay(overlay)
                        .spawn(p),
                );
            });
        queue.apply(&mut world);
        let parts = parts.unwrap();
        let root = world.get::<Node>(parts.root).unwrap();
        assert_eq!((root.width, root.flex_grow), (Val::Auto, 1.0));
        assert_eq!(root.height, Length::points(8.0).val());
        let [layer, _] = parts.overlay.unwrap();
        assert_eq!(world.get::<Node>(layer).unwrap().width, Val::Percent(25.0));
        assert!(world.get::<GaugeFill>(layer).is_none());
    }

    #[test]
    fn a_tinted_fill_keeps_the_edge_rows_and_the_measured_shading() {
        let art = GaugeKind::Hp.art();
        assert_eq!(
            tinted_fill_bands(GaugeKind::Hp, art.flat_fill, 1.0),
            row_bands(&[
                [116, 129, 161],
                [178, 108, 108],
                [255, 155, 155],
                [255, 155, 155],
                [255, 155, 155],
                [255, 155, 155],
                [208, 126, 126],
                [132, 141, 181],
            ])
        );
        assert_ne!(
            tinted_fill_bands(GaugeKind::Hp, Color::WHITE, 1.0),
            tinted_fill_bands(GaugeKind::Hp, Color::WHITE, 0.5)
        );
    }

    #[test]
    fn the_flat_paint_hides_the_row_shading() {
        let paint = GaugePaint::Flat {
            fill: Color::WHITE,
            track: Color::BLACK,
        };
        let (world, parts) = spawn(paint);
        for band in parts.bands {
            assert_eq!(world.get::<Node>(band).unwrap().display, Display::None);
        }
        assert_eq!(
            world.get::<BackgroundColor>(parts.fill).unwrap().0,
            Color::WHITE
        );
    }
}
