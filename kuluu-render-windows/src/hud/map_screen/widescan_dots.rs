//! The dots of the Wide Scan submode.

use super::*;

/// The side of the map sheet in its own pixels.
const SHEET_PX: f32 = 512.0;

/// The reference draws its map picture one sheet pixel above its markers, at
/// both measured zooms
/// (docs/wide-scan-dot-projection-implement-084c-w593-20261226.json).
const PICTURE_ROW_LEAD: f32 = 1.0;

/// The visible centre of the reference's dot, right of and below the marked
/// point on a 720-line frame. It does not change with the zoom.
pub(super) const DOT_ART_OFFSET_PX: f32 = 2.0;

/// Where the map shows a Wide Scan entry. The reference drops the fraction of
/// the player's position, adds the whole-yalm offsets of the reply and rounds
/// the sum to a pixel of the map sheet. `full` is the area of the whole sheet.
fn widescan_sheet_point(
    origin: Vec3,
    rel_x: i16,
    rel_z: i16,
    full: &crate::minimap::MinimapAabb,
) -> Vec3 {
    let yalms = (full.max.x - full.min.x) / SHEET_PX;
    let whole = Vec3::new(origin.x.trunc(), origin.y, origin.z.trunc());
    let world = widescan_dot_world(whole, rel_x, rel_z);
    // Half a pixel is added and the fraction dropped toward zero, so a
    // coordinate below zero rounds up. North is the negative Bevy z axis.
    let step = |yalm: f32| (yalm / yalms + 0.5).trunc();
    Vec3::new(
        (step(world.x) - 0.5) * yalms,
        world.y,
        (0.5 + PICTURE_ROW_LEAD - step(-world.z)) * yalms,
    )
}

/// The wide-scan entries that get their own dot, as `(act_index, world, kind)`.
/// The reference places every entry from the reply, also one it has spawned, so
/// entries beyond the spawn range land on the map too. An entry whose dot the
/// live marker layer already holds is left out.
fn widescan_dot_points<'a>(
    snap: &'a SceneSnapshot,
    origin: Vec3,
    full: &'a crate::minimap::MinimapAabb,
    local: &'a HashMap<u16, u32>,
    live_layer: &'a HashMap<u32, Entity>,
) -> impl Iterator<Item = (u16, Vec3, u8)> + 'a {
    snap.widescan.entries.iter().filter_map(move |e| {
        let live = local
            .get(&e.act_index)
            .is_some_and(|id| live_layer.contains_key(id));
        if live || widescan_entry_hidden(e, snap) {
            return None;
        }
        let world = widescan_sheet_point(origin, e.rel_x, e.rel_z, full);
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
    q_local: Query<&WorldEntity, Without<IsSelf>>,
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
        .zip(map_view.full_aabb)
        .zip(q_self.single().ok())
        .zip(q_overlay_layer.single().ok())
        .filter(|_| active);
    let Some((((aabb, full), self_t), overlay_layer)) = inputs else {
        dots.origin = None;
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

    // The offsets count from where the player stood when the scan opened.
    let origin = *dots.origin.get_or_insert(self_t.translation);

    let selected_uv = {
        let rows = widescan_rows(snap);
        rows.get(map_state.cursor).and_then(|row| {
            let entry = snap
                .widescan
                .entries
                .iter()
                .find(|e| e.act_index == row.act_index)?;
            let world = widescan_sheet_point(origin, entry.rel_x, entry.rel_z, &full);
            aabb.world_to_uv_or_offscreen(world)
        })
    };
    if let Ok(mut node) = cursor_q.single_mut() {
        set_overlay_marker(&mut node, selected_uv);
    }

    let local: HashMap<u16, u32> = q_local.iter().map(|we| (we.act_index, we.id)).collect();
    let mut seen: std::collections::HashSet<u16> =
        std::collections::HashSet::with_capacity(snap.widescan.entries.len());
    let half = WIDESCAN_DOT_PX * 0.5;
    for (act_index, world, kind) in
        widescan_dot_points(snap, origin, &full, &local, &live_layer.by_id)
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
                                left: pt(DOT_ART_OFFSET_PX - half),
                                top: pt(DOT_ART_OFFSET_PX - half),
                                ..default()
                            },
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(overlay::widescan_color(kind)),
                        ChildOf(overlay_layer),
                    ))
                    .id();
                if let Some(highlight) = overlay::widescan_highlight(kind) {
                    commands.spawn((
                        Node {
                            margin: UiRect {
                                left: pt(WIDESCAN_HIGHLIGHT_PX),
                                top: pt(WIDESCAN_HIGHLIGHT_PX),
                                ..default()
                            },
                            width: pt(WIDESCAN_HIGHLIGHT_PX),
                            height: pt(WIDESCAN_HIGHLIGHT_PX),
                            ..default()
                        },
                        BackgroundColor(highlight),
                        ChildOf(dot),
                    ));
                }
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
            name: format!("E{act_index}"),
        }
    }

    /// The sheet of the Selbina map: 640 yalms wide, offsets (-256, -288).
    fn selbina() -> crate::minimap::MinimapAabb {
        let min = Vec2::new(-256.5, -287.5) * 1.25;
        crate::minimap::MinimapAabb {
            min,
            max: min + Vec2::splat(640.0),
        }
    }

    #[test]
    fn a_spawned_wide_scan_entry_takes_one_dot_from_its_reply() {
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![npc(7, 3, 4), npc(9, 5, 6)],
                ..Default::default()
            },
            ..Default::default()
        };
        let me = Vec3::new(10.0, 0.0, -20.0);
        let full = selbina();
        let local = HashMap::from([(7, 70)]);
        let points = |live: &HashMap<u32, Entity>| {
            widescan_dot_points(&snap, me, &full, &local, live)
                .map(|(act_index, world, _)| (act_index, world))
                .collect::<Vec<_>>()
        };
        let spawned = (7, widescan_sheet_point(me, 3, 4, &full));
        let remote = (9, widescan_sheet_point(me, 5, 6, &full));
        assert_eq!(points(&HashMap::new()), vec![spawned, remote]);
        assert_eq!(
            points(&HashMap::from([(70, Entity::PLACEHOLDER)])),
            vec![remote]
        );
    }

    /// Dot centres measured in the reference's Selbina frame at the fit zoom,
    /// 1280x720 (docs/wide-scan-dot-projection-implement-084c-w593-20261226.json).
    #[test]
    fn wide_scan_dots_land_on_the_measured_reference_pixels() {
        const FRAME: Vec2 = Vec2::new(1280.0, 720.0);
        let me = Vec3::new(46.0, 1.04, 47.5);
        let full = selbina();
        let window = map_visible_window(full, Vec2::new(me.x, me.z), MapZoom::MIN, 9.0 / 16.0);
        for (rel_x, rel_z, x, y) in [
            (1, 55, 736.9, 256.0),
            (-20, 51, 695.0, 263.0),
            (-82, 42, 571.9, 278.0),
            (20, 42, 774.9, 278.0),
            (-114, 37, 509.9, 288.0),
            (-39, 34, 656.9, 293.0),
            (-60, 27, 617.0, 308.0),
            (-15, 17, 705.0, 328.0),
            // Explorer Moogle, read to the whole pixel.
            (-35, 110, 665.5, 146.5),
        ] {
            let world = widescan_sheet_point(me, rel_x, rel_z, &full);
            let uv = window.world_to_uv_or_offscreen(world).unwrap();
            let miss = uv * FRAME + Vec2::splat(DOT_ART_OFFSET_PX) - Vec2::new(x, y);
            assert!(
                miss.abs().max_element() <= 1.1,
                "({rel_x}, {rel_z}) misses by {miss}"
            );
        }
    }
}
