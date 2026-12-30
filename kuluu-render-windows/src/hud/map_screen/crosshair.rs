//! The orange crosshair of the Wide Scan cursor and of the tracked target.

use super::*;

/// The reference marks the Wide Scan list's selected entry, and the tracked
/// target, with an orange crosshair centred on the entity. Each arm is about 16%
/// of the viewport height long (114 px on a 720-line frame) and darkens toward
/// its end.
const WIDESCAN_CURSOR_CROSS_SPAN_PX: f32 = 114.0;
const WIDESCAN_CURSOR_CROSS_THICKNESS_PX: f32 = 2.0;
const WIDESCAN_CURSOR_COLOR: Color = Color::srgb_u8(223, 93, 24);
const WIDESCAN_CURSOR_END_COLOR: Color = Color::srgb_u8(86, 44, 15);

/// The scan dot in the middle of the [`MapTrackedMarker`]'s crosshair.
#[derive(Component)]
pub(crate) struct MapTrackedDot;

/// The hidden mark of the tracked target: its scan dot under the crosshair.
pub(super) fn spawn_tracked_marker(overlay_layer: &mut ChildSpawnerCommands) {
    spawn_crosshair(overlay_layer, MapTrackedMarker).with_child((
        MapTrackedDot,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            top: Val::Percent(50.0),
            width: pt(WIDESCAN_DOT_PX),
            height: pt(WIDESCAN_DOT_PX),
            margin: UiRect {
                left: pt(-WIDESCAN_DOT_PX * 0.5),
                top: pt(-WIDESCAN_DOT_PX * 0.5),
                ..default()
            },
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(overlay::widescan_color(
            ffxi_proto::map::tracking::kind::MOB,
        )),
    ));
}

/// The scan type of the entry at `act_index` in the last reply.
pub(super) fn scan_kind(snap: &SceneSnapshot, act_index: u16) -> Option<u8> {
    let entry = |e: &&kuluu_snapshot::WidescanEntry| e.act_index == act_index;
    snap.widescan.entries.iter().find(entry).map(|e| e.kind)
}

/// The hidden crosshair of `marker`, centred on the scan dot it stands over.
pub(super) fn spawn_crosshair<'a>(
    overlay_layer: &'a mut ChildSpawnerCommands,
    marker: impl Component,
) -> EntityCommands<'a> {
    let whalf = WIDESCAN_CURSOR_CROSS_SPAN_PX * 0.5;
    let thalf = WIDESCAN_CURSOR_CROSS_THICKNESS_PX * 0.5;
    let mut cross = overlay_layer.spawn((
        marker,
        Node {
            position_type: PositionType::Absolute,
            width: pt(WIDESCAN_CURSOR_CROSS_SPAN_PX),
            height: pt(WIDESCAN_CURSOR_CROSS_SPAN_PX),
            margin: UiRect {
                left: pt(widescan_dots::DOT_ART_OFFSET_PX - whalf),
                top: pt(widescan_dots::DOT_ART_OFFSET_PX - whalf),
                ..default()
            },
            display: Display::None,
            ..default()
        },
    ));
    cross.with_children(|cross| {
        cross.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                top: Val::Percent(50.0),
                width: Val::Percent(100.0),
                height: pt(WIDESCAN_CURSOR_CROSS_THICKNESS_PX),
                margin: UiRect {
                    top: pt(-thalf),
                    ..default()
                },
                ..default()
            },
            widescan_cursor_arm(LinearGradient::TO_RIGHT),
        ));
        cross.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::ZERO,
                left: Val::Percent(50.0),
                height: Val::Percent(100.0),
                width: pt(WIDESCAN_CURSOR_CROSS_THICKNESS_PX),
                margin: UiRect {
                    left: pt(-thalf),
                    ..default()
                },
                ..default()
            },
            widescan_cursor_arm(LinearGradient::TO_BOTTOM),
        ));
    });
    cross
}

/// One Wide Scan cursor arm: brightest at the crossing, darker at both ends.
fn widescan_cursor_arm(angle: f32) -> BackgroundGradient {
    LinearGradient {
        angle,
        stops: vec![
            ColorStop::percent(WIDESCAN_CURSOR_END_COLOR, 0.0),
            ColorStop::percent(WIDESCAN_CURSOR_COLOR, 50.0),
            ColorStop::percent(WIDESCAN_CURSOR_END_COLOR, 100.0),
        ],
        ..default()
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{WidescanEntry, WidescanList};

    fn entry(act_index: u16, kind: u8) -> WidescanEntry {
        WidescanEntry {
            act_index,
            level: 1,
            kind,
            rel_x: 0,
            rel_z: 0,
            name: format!("E{act_index}"),
        }
    }

    #[test]
    fn a_tracked_target_takes_the_dot_colour_of_its_scan_entry() {
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![entry(4, 1), entry(5, 2)],
                tracked: None,
            },
            ..Default::default()
        };
        assert_eq!(scan_kind(&snap, 4), Some(1));
        assert_eq!(scan_kind(&snap, 5), Some(2));
        assert_eq!(scan_kind(&snap, 6), None);
    }
}
