//! The dots of the Wide Scan submode.

use super::*;

/// The wide-scan entries that get their own dot, as `(act_index, world, kind)`.
/// An entry the client has spawned stands at its live position, and is left out
/// only when the live marker layer already holds its dot. Others stand at their
/// self-relative offset, so entries beyond the spawn range still land on the map.
fn widescan_dot_points<'a>(
    snap: &'a SceneSnapshot,
    self_world: Vec3,
    local: &'a HashMap<u16, (u32, Vec3)>,
    live_layer: &'a HashMap<u32, Entity>,
) -> impl Iterator<Item = (u16, Vec3, u8)> + 'a {
    snap.widescan.entries.iter().filter_map(move |e| {
        if widescan_entry_hidden(e, snap) {
            return None;
        }
        let world = match local.get(&e.act_index) {
            Some((id, _)) if live_layer.contains_key(id) => return None,
            Some(&(_, world)) => world,
            None => widescan_dot_world(self_world, e.rel_x, e.rel_z),
        };
        Some((e.act_index, world, e.kind))
    })
}

/// Plot the server's wide-scan hits (0x0F4 entries) as dots while the Wide Scan
/// submode is up ([`widescan_dot_points`]). The list's selected row additionally
/// gets a cursor ring over its entity (kuluu-zbve).
pub(crate) fn update_map_widescan_dots(
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    map_view: Res<MapView>,
    map_state: Res<MapScreenState>,
    live_layer: Res<MapScreenDots>,
    mut dots: ResMut<MapWidescanDots>,
    mut commands: Commands,
    q_overlay_layer: Query<Entity, With<MapScreenOverlayLayer>>,
    q_self: Query<&Transform, With<IsSelf>>,
    q_local: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    mut q_dot: Query<&mut Node, (With<MapWidescanDot>, Without<MapWidescanCursorMarker>)>,
    mut cursor_q: Query<&mut Node, (With<MapWidescanCursorMarker>, Without<MapWidescanDot>)>,
) {
    let snap = &scene_state.snapshot;
    let live_zone = snap.zone_id.unwrap_or(0);
    let active = map_open(&mode)
        && map_state.mode == MapSubMode::WideScan
        && map_state.viewed_override(live_zone).is_none();
    let inputs = map_view
        .visible_aabb
        .zip(q_self.single().ok())
        .zip(q_overlay_layer.single().ok())
        .filter(|_| active);
    let Some(((aabb, self_t), overlay_layer)) = inputs else {
        for (_, dot) in dots.by_index.drain() {
            if let Ok(mut ec) = commands.get_entity(dot) {
                ec.try_despawn();
            }
        }
        if let Ok(mut node) = cursor_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    };

    let selected_uv = {
        let rows = widescan_rows(snap);
        rows.get(map_state.cursor).and_then(|row| {
            let world = q_local
                .iter()
                .find(|(_, we)| we.act_index == row.act_index)
                .map(|(t, _)| t.translation)
                .or_else(|| {
                    snap.widescan
                        .entries
                        .iter()
                        .find(|e| e.act_index == row.act_index)
                        .map(|e| widescan_dot_world(self_t.translation, e.rel_x, e.rel_z))
                })?;
            aabb.world_to_uv_or_offscreen(world)
        })
    };
    if let Ok(mut node) = cursor_q.single_mut() {
        set_overlay_marker(&mut node, selected_uv);
    }

    let local: HashMap<u16, (u32, Vec3)> = q_local
        .iter()
        .map(|(t, we)| (we.act_index, (we.id, t.translation)))
        .collect();
    let mut seen: std::collections::HashSet<u16> =
        std::collections::HashSet::with_capacity(snap.widescan.entries.len());
    let half = WIDESCAN_DOT_PX * 0.5;
    for (act_index, world, kind) in
        widescan_dot_points(snap, self_t.translation, &local, &live_layer.by_id)
    {
        let Some(uv) = aabb.world_to_uv_or_offscreen(world) else {
            continue;
        };
        seen.insert(act_index);
        match dots.by_index.get(&act_index) {
            Some(&dot) => {
                if let Ok(mut node) = q_dot.get_mut(dot) {
                    set_overlay_marker(&mut node, Some(uv));
                }
            }
            None => {
                let dot = commands
                    .spawn((
                        InGameEntity,
                        MapWidescanDot,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(uv.x * 100.0),
                            top: Val::Percent(uv.y * 100.0),
                            width: pt(WIDESCAN_DOT_PX),
                            height: pt(WIDESCAN_DOT_PX),
                            margin: UiRect {
                                left: pt(-half),
                                top: pt(-half),
                                ..default()
                            },
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(overlay::widescan_color(kind)),
                        ChildOf(overlay_layer),
                    ))
                    .id();
                dots.by_index.insert(act_index, dot);
            }
        }
    }

    let stale: Vec<u16> = dots
        .by_index
        .keys()
        .copied()
        .filter(|idx| !seen.contains(idx))
        .collect();
    for idx in stale {
        if let Some(dot) = dots.by_index.remove(&idx) {
            if let Ok(mut ec) = commands.get_entity(dot) {
                ec.try_despawn();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{WidescanEntry, WidescanList};

    fn npc(act_index: u16, rel_x: i16, rel_z: i16) -> WidescanEntry {
        WidescanEntry {
            act_index,
            level: 1,
            kind: 1,
            rel_x,
            rel_z,
            name: String::new(),
        }
    }

    #[test]
    fn a_spawned_wide_scan_entry_takes_one_dot_at_its_live_position() {
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![npc(7, 3, 4), npc(9, 5, 6)],
                ..Default::default()
            },
            ..Default::default()
        };
        let me = bevy::math::Vec3::new(10.0, 0.0, -20.0);
        let spawned = bevy::math::Vec3::new(1.0, 2.0, 3.0);
        let local = HashMap::from([(7, (70, spawned))]);
        let points = |live: &HashMap<u32, Entity>| {
            widescan_dot_points(&snap, me, &local, live)
                .map(|(act_index, world, _)| (act_index, world))
                .collect::<Vec<_>>()
        };
        let remote = (9, widescan_dot_world(me, 5, 6));
        assert_eq!(points(&HashMap::new()), vec![(7, spawned), remote]);
        assert_eq!(
            points(&HashMap::from([(70, Entity::PLACEHOLDER)])),
            vec![remote]
        );
    }
}
