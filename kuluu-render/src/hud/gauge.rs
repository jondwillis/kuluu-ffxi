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

use super::style::{self, bar::row_bands, Length};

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
}

impl GaugePaint {
    /// Background colours of the body and the fill. The row shading draws
    /// in child nodes, so these stay clear in the reference paint.
    pub fn backgrounds(self) -> (Color, Color) {
        match self {
            Self::Reference => (Color::NONE, Color::NONE),
            Self::Flat { fill, track } => (track, fill),
        }
    }

    pub fn bands_display(self) -> Display {
        match self {
            Self::Reference => Display::Flex,
            Self::Flat { .. } => Display::None,
        }
    }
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
}

impl Gauge {
    pub fn new(kind: GaugeKind, scale: f32, percent: f32) -> Self {
        Self {
            kind,
            scale,
            percent,
            paint: GaugePaint::Reference,
            margin: UiRect::default(),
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
        } = self;
        let art = kind.art();
        let (track_bg, fill_bg) = paint.backgrounds();
        let mut track = Entity::PLACEHOLDER;
        let mut fill = Entity::PLACEHOLDER;
        let mut bands = [Entity::PLACEHOLDER; 2];
        let root = parent
            .spawn(Node {
                width: art.width.times(scale).val(),
                height: Length::points(art.rows as f32).times(scale).val(),
                margin,
                flex_direction: FlexDirection::Row,
                flex_shrink: 0.0,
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
                        bands[0] = spawn_bands(body, art.track, paint);
                        fill = body
                            .spawn((
                                GaugeFill,
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(0.0),
                                    top: Val::Px(0.0),
                                    bottom: Val::Px(0.0),
                                    width: Val::Percent(percent.clamp(0.0, 100.0)),
                                    ..default()
                                },
                                BackgroundColor(fill_bg),
                            ))
                            .with_children(|f| {
                                bands[1] = spawn_bands(f, art.fill, paint);
                            })
                            .id();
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
        }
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
    rows: &'static [[u8; 3]],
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
            row_bands(rows),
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
