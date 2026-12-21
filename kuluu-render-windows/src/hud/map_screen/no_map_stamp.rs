//! The blank NO MAP parchment that the Map window shows without the zone's
//! map key item (docs/map-ownership-observations.md).

use bevy::prelude::*;

use super::{map_open, MapNoMapStamp, MapScreenState};
use crate::hud::style;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

/// Blank parchment the Map window shows without the zone's map key item. It is
/// the plain-parchment reading of [`crate::hud::style::MAP_IMAGE_ALPHA`] over the scrim, so the
/// window keeps its tone with or without a map
/// (docs/map-ownership-observations.md).
const NO_MAP_PARCHMENT: Color = Color::srgb_u8(112, 97, 61);

/// The embossed NO MAP stamp: a darker brown, faint like the reference's.
const NO_MAP_STAMP_COLOR: Color = Color::srgba_u8(64, 48, 26, 140);

/// Spawns the NO MAP parchment, hidden, between the map image and its markers.
pub(super) fn spawn_no_map_stamp(root: &mut ChildSpawnerCommands) {
    // Kuluu-owned stamp art: a border box and live text, scaled by
    // the window rather than copied from the reference's bitmap.
    root.spawn((
        MapNoMapStamp,
        Node {
            position_type: PositionType::Absolute,
            top: Val::ZERO,
            left: Val::ZERO,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            display: Display::None,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(NO_MAP_PARCHMENT),
    ))
    .with_children(|stamp| {
        stamp
            .spawn((
                Node {
                    padding: UiRect::axes(Val::Vh(4.0), Val::Vh(1.5)),
                    border: UiRect::all(Val::Vh(0.8)),
                    border_radius: BorderRadius::all(Val::Vh(2.0)),
                    ..default()
                },
                BorderColor::all(NO_MAP_STAMP_COLOR),
            ))
            .with_children(|frame| {
                frame.spawn((
                    Text::new("NO MAP"),
                    style::text_font(bevy::text::FontSize::Vh(9.0)),
                    TextColor(NO_MAP_STAMP_COLOR),
                ));
            });
    });
}

/// Shows the blank NO MAP parchment while the player lacks the map's key item.
pub(crate) fn update_map_no_map_stamp(
    mode: Res<InputMode>,
    ownership: Option<Res<crate::minimap::retail::MapOwnership>>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    mut q: Query<&mut Node, With<MapNoMapStamp>>,
) {
    // A Change Map preview shows another zone's map, which this gate does not
    // cover; an event map is not the zone map.
    let live = map_state
        .viewed_override(scene_state.snapshot.zone_id.unwrap_or(0))
        .is_none();
    let shown =
        map_open(&mode) && ownership.is_some_and(|o| o.no_map) && live && !map_state.event_view;
    let want = if shown { Display::Flex } else { Display::None };
    for mut node in &mut q {
        if node.display != want {
            node.display = want;
        }
    }
}
