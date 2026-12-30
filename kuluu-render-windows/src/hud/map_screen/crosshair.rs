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

/// The dot under a crosshair is twice as wide as the other scan dots.
const CROSSHAIR_DOT_PX: f32 = 2.0 * WIDESCAN_DOT_PX;

/// The scan dot in the middle of a crosshair.
#[derive(Component)]
pub(crate) struct CrosshairDot;

/// Gives each crosshair's dot the colour of the scan entry under it.
pub(super) fn color_crosshair_dots(
    scene_state: Res<SceneState>,
    map_state: Res<MapScreenState>,
    mut dots: Query<(&ChildOf, &mut BackgroundColor), With<CrosshairDot>>,
    tracked_marks: Query<(), With<MapTrackedMarker>>,
) {
    let snap = &scene_state.snapshot;
    for (mark, mut paint) in &mut dots {
        let act_index = if tracked_marks.contains(mark.parent()) {
            snap.widescan.tracked.map(|t| t.act_index)
        } else {
            let rows = widescan_rows(snap);
            rows.get(map_state.cursor).map(|row| row.act_index)
        };
        if let Some(kind) = act_index.and_then(|index| scan_kind(snap, index)) {
            let color = overlay::widescan_color(kind).with_alpha(1.0);
            paint.set_if_neq(BackgroundColor(color));
        }
    }
}

/// The scan type of the entry at `act_index` in the last reply.
fn scan_kind(snap: &SceneSnapshot, act_index: u16) -> Option<u8> {
    let entry = |e: &&kuluu_snapshot::WidescanEntry| e.act_index == act_index;
    snap.widescan.entries.iter().find(entry).map(|e| e.kind)
}

/// The hidden crosshair of `marker`, centred on the scan entry it stands over.
pub(super) fn spawn_crosshair(overlay_layer: &mut ChildSpawnerCommands, marker: impl Component) {
    let whalf = WIDESCAN_CURSOR_CROSS_SPAN_PX * 0.5;
    let thalf = WIDESCAN_CURSOR_CROSS_THICKNESS_PX * 0.5;
    let half_dot = CROSSHAIR_DOT_PX * 0.5;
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
        cross.spawn((
            CrosshairDot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                width: pt(CROSSHAIR_DOT_PX),
                height: pt(CROSSHAIR_DOT_PX),
                margin: UiRect {
                    left: pt(-half_dot),
                    top: pt(-half_dot),
                    ..default()
                },
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(Color::NONE),
        ));
    });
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
    use kuluu_snapshot::{WidescanEntry, WidescanList, WidescanTracked};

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
    fn each_crosshair_dot_takes_the_colour_of_the_scan_entry_under_it() {
        let mut scene = SceneState::default();
        scene.snapshot.widescan = WidescanList {
            entries: vec![entry(4, 1), entry(5, 2)],
            tracked: Some(WidescanTracked {
                act_index: 5,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
        };
        let mut app = App::new();
        app.insert_resource(scene)
            .init_resource::<MapScreenState>()
            .add_systems(Update, color_crosshair_dots);
        let mut dot = |marker: bool| {
            let mut mark = app.world_mut().spawn_empty();
            if marker {
                mark.insert(MapTrackedMarker);
            }
            let mark = mark.id();
            app.world_mut()
                .spawn((CrosshairDot, BackgroundColor(Color::NONE), ChildOf(mark)))
                .id()
        };
        let (cursor, tracked) = (dot(false), dot(true));
        app.update();
        let paint = |entity| app.world().get::<BackgroundColor>(entity).unwrap().0;
        let solid = |kind| overlay::widescan_color(kind).with_alpha(1.0);
        assert_eq!((paint(cursor), paint(tracked)), (solid(1), solid(2)));
    }
}
