//! The full Map's labeled marker dots and placement cursor.

use bevy::prelude::*;

use super::{
    MapPlaceCursor, MapPlacedLabel, MapPlacedMarker, MARKER_LIT_MIX, MARKER_PAGES,
    MARKER_PAGE_ICONS, MARKER_SLOTS, MARKER_SLOT_ROWS,
};

/// Marker placement cursor: a pink bead with a dark rim, drawn the size of the
/// own-position bead (Markers submode).
const PLACE_CURSOR_PX: f32 = 12.0;
const PLACE_CURSOR_RIM: Color = Color::srgb_u8(120, 20, 70);
const PLACE_CURSOR_TOP: Color = Color::srgb_u8(214, 70, 132);
const PLACE_CURSOR_BOTTOM: Color = Color::srgb_u8(248, 150, 190);

const PLACED_MARKER_PX: f32 = 12.0;
const PLACED_MARKER_RIM_PX: f32 = 1.0;
/// Gap between a placed marker's dot and its name.
const PLACED_LABEL_GAP_PX: f32 = 3.0;
const PLACED_MARKER_GLINT_PX: f32 = 4.0;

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
    for slot in 0..MARKER_SLOTS + MARKER_SLOT_ROWS {
        // A slot keeps its page color wherever the marker is drawn.
        let tint = MARKER_PAGE_ICONS[(slot / MARKER_SLOT_ROWS).min(MARKER_PAGES - 1)];
        let lit = tint.mix(&Color::WHITE, MARKER_LIT_MIX);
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
                bead_body(lit, tint.mix(&Color::WHITE, 0.32)),
                BorderColor::all(tint.mix(&Color::BLACK, 0.55)),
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
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn placed_labels_lay_out_on_one_line() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn_empty().with_children(spawn_placed_markers);
            })
            .unwrap();
        let mut labels = world.query::<(&MapPlacedLabel, &TextLayout)>();
        assert!(labels.iter(&world).count() > 0);
        assert!(labels
            .iter(&world)
            .all(|(_, l)| l.linebreak == LineBreak::NoWrap));
    }

    #[test]
    fn placed_dots_keep_their_roster_page_palette() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn_empty().with_children(spawn_placed_markers);
            })
            .unwrap();
        let mut dots = world.query::<(&MapPlacedMarker, &BackgroundGradient)>();
        // The user slots, then one dot for each event landmark slot.
        assert_eq!(dots.iter(&world).count(), MARKER_SLOTS + MARKER_SLOT_ROWS);
        for (marker, body) in dots.iter(&world) {
            let Gradient::Linear(fill) = &body.0[0] else {
                panic!("expected a shaded marker body");
            };
            for stop in &fill.stops {
                let c = stop.color.to_srgba();
                if marker.slot < MARKER_SLOT_ROWS {
                    assert!(c.red > c.green && c.blue > c.green, "pink first page");
                } else {
                    assert!(c.green > c.red && c.green > c.blue, "green second page");
                }
            }
        }
    }
}
