//! Placed markers on the Map screen: the pale bead that stands where a marker
//! was set, with its name beside it, and the pink bead that is the placement
//! cursor.

use bevy::prelude::*;

use super::{MapPlaceCursor, MapPlacedLabel, MapPlacedMarker};

/// Marker placement cursor: a pink bead with a dark rim, drawn the size of the
/// own-position bead (Markers submode).
const PLACE_CURSOR_PX: f32 = 12.0;
const PLACE_CURSOR_RIM: Color = Color::srgb_u8(120, 20, 70);
const PLACE_CURSOR_TOP: Color = Color::srgb_u8(214, 70, 132);
const PLACE_CURSOR_BOTTOM: Color = Color::srgb_u8(248, 150, 190);

/// Placed-marker dot size and pool cap (per-zone user markers drawn on the map).
const PLACED_MARKER_PX: f32 = 12.0;
const PLACED_MARKER_POOL: usize = 32;
const PLACED_MARKER_RIM_PX: f32 = 1.0;
/// Gap between a placed marker's dot and its name.
const PLACED_LABEL_GAP_PX: f32 = 3.0;
const PLACED_MARKER_GLINT_PX: f32 = 4.0;

/// Placed-marker bead: pale pink body with a purple rim and a white glint,
/// distinct from entity dots and the tracked-target color.
const PLACED_MARKER_RIM: Color = Color::srgb_u8(112, 56, 124);
const PLACED_MARKER_TOP: Color = Color::srgb_u8(226, 188, 232);
const PLACED_MARKER_BOTTOM: Color = Color::srgb_u8(250, 226, 250);
const PLACED_MARKER_GLINT: Color = Color::WHITE;
/// Placed-marker name: white, as the reference draws it.
const PLACED_LABEL_COLOR: Color = Color::srgb_u8(236, 234, 240);

/// A vertical two-stop body gradient for a bead.
fn bead_body(top: Color, bottom: Color) -> BackgroundGradient {
    LinearGradient::to_bottom(vec![
        ColorStop::percent(top, 0.0),
        ColorStop::percent(bottom, 100.0),
    ])
    .into()
}

/// Spawns the placement cursor and the placed-marker pool, hidden until the
/// map view positions them. Each bead is centred on its position.
pub(super) fn spawn_placed_markers(overlay_layer: &mut ChildSpawnerCommands) {
    let phalf = PLACE_CURSOR_PX * 0.5;
    overlay_layer.spawn((
        MapPlaceCursor,
        Node {
            position_type: PositionType::Absolute,
            width: px(PLACE_CURSOR_PX),
            height: px(PLACE_CURSOR_PX),
            margin: UiRect {
                left: px(-phalf),
                top: px(-phalf),
                ..default()
            },
            border: UiRect::all(px(1.0)),
            display: Display::None,
            border_radius: BorderRadius::MAX,
            ..default()
        },
        bead_body(PLACE_CURSOR_TOP, PLACE_CURSOR_BOTTOM),
        BorderColor::all(PLACE_CURSOR_RIM),
    ));
    let mhalf = PLACED_MARKER_PX * 0.5;
    for slot in 0..PLACED_MARKER_POOL {
        overlay_layer
            .spawn((
                MapPlacedMarker { slot },
                Node {
                    position_type: PositionType::Absolute,
                    width: px(PLACED_MARKER_PX),
                    height: px(PLACED_MARKER_PX),
                    margin: UiRect {
                        left: px(-mhalf),
                        top: px(-mhalf),
                        ..default()
                    },
                    border: UiRect::all(px(PLACED_MARKER_RIM_PX)),
                    flex_direction: FlexDirection::Column,
                    display: Display::None,
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                bead_body(PLACED_MARKER_TOP, PLACED_MARKER_BOTTOM),
                BorderColor::all(PLACED_MARKER_RIM),
            ))
            .with_children(|dot| {
                let glint = PLACED_MARKER_GLINT_PX;
                dot.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50.0),
                        top: percent(50.0),
                        width: px(glint),
                        height: px(glint),
                        margin: UiRect {
                            left: px(-glint * 0.5 - 1.0),
                            top: px(-glint * 0.5 - 1.0),
                            ..default()
                        },
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(PLACED_MARKER_GLINT),
                ));
                dot.spawn((
                    MapPlacedLabel { slot },
                    Text::new(""),
                    crate::hud::style::text_font(11.0),
                    TextColor(PLACED_LABEL_COLOR),
                    crate::hud::style::text_outline(),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(
                            PLACED_MARKER_PX - 2.0 * PLACED_MARKER_RIM_PX + PLACED_LABEL_GAP_PX
                        ),
                        top: px(-2.0),
                        ..default()
                    },
                ));
            });
    }
}
