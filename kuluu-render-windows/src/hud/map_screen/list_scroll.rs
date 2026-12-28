//! The Wide Scan rows, and the scroll bar and grip the Wide Scan and Change
//! Map lists share.

use super::*;

/// One wide-scan list row for display, in the server's reply order. Shared by the
/// renderer and the client's confirm handler so the cursor index and the
/// `WidescanTrack(act_index)` it fires stay in lockstep.
#[derive(Debug, Clone, PartialEq)]
pub struct WidescanRow {
    pub act_index: u16,
    pub label: String,
    pub color: Color,
}

/// Build the wide-scan rows from the snapshot in the order the server sent
/// them, colored by kind. The reference lists the entries in that order, which
/// for the server's NPC list is ascending target index: Northern San d'Oria
/// starts Nonterene (1), Guilerme (5), Bacherume (6). Names come from the entry itself
/// (server `sName` or the session's zone NPC-name DAT enrichment), then the
/// local entity keyed on `act_index`, then a generic kind label — except unnamed
/// CHAR entries, which get no row (see `widescan_entry_hidden`).
pub fn widescan_rows(snap: &SceneSnapshot) -> Vec<WidescanRow> {
    let mut entries: Vec<_> = snap
        .widescan
        .entries
        .iter()
        .filter(|e| !widescan_entry_hidden(e, snap))
        .collect();
    // The reference lists the creatures first and every other entry after them,
    // each group in reply order.
    entries.sort_by_key(|e| e.kind != ffxi_proto::map::tracking::kind::MOB);
    entries
        .into_iter()
        .map(|e| {
            let name = if !e.name.is_empty() {
                e.name.clone()
            } else {
                snap.entities
                    .iter()
                    .find(|ent| ent.act_index == e.act_index)
                    .and_then(|ent| ent.name.clone())
                    .unwrap_or_else(|| widescan_kind_label(e.kind).to_string())
            };
            WidescanRow {
                act_index: e.act_index,
                // The reference rows carry no level.
                label: name,
                // The reference lists NPC and mob rows in the ordinary list white.
                color: theme::TEXT,
            }
        })
        .collect()
}

#[derive(Component)]
pub struct MapScrollTrack;

#[derive(Component)]
pub struct MapScrollThumb;

/// Rows of the open list that scrolls. `None` while no such list is open.
fn scrolling_rows(
    mode: &InputMode,
    state: &MapScreenState,
    snap: &SceneSnapshot,
    catalog: &ChangeMapCatalog,
) -> Option<usize> {
    if !map_open(mode) {
        return None;
    }
    match state.mode {
        MapSubMode::WideScan => Some(widescan_rows(snap).len()),
        MapSubMode::ChangeMap => {
            Some(change_map_rows(state.change_page, catalog, &snap.key_items).len())
        }
        _ => None,
    }
}

/// Pages the open list while its scroll grip is held.
pub(super) fn drag_list_grip(
    mode: Res<InputMode>,
    mut drag: ResMut<crate::hud::list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<MapScrollThumb>>,
    scene_state: Res<SceneState>,
    catalog: Res<ChangeMapCatalog>,
    mut map_state: ResMut<MapScreenState>,
) {
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    if map_state.widescan_action.is_some() {
        return;
    }
    let Some(total) = scrolling_rows(&mode, &map_state, &scene_state.snapshot, &catalog) else {
        return;
    };
    let page = visible_rows(map_state.mode);
    let (start, cursor) = (map_state.list_view.start, map_state.cursor);
    if let Some((start, cursor)) = drag.page_for(thumb, start, cursor, total, page) {
        map_state.list_view.start = start;
        map_state.cursor = cursor;
    }
}

/// Scrolls the open list to its cursor and draws its scroll bar, which a list
/// of one page does not have.
pub(super) fn update_list_scrollbar(
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    catalog: Res<ChangeMapCatalog>,
    mut map_state: ResMut<MapScreenState>,
    mut tracks: Query<&mut Node, (With<MapScrollTrack>, Without<MapScrollThumb>)>,
    mut thumbs: Query<&mut Node, (With<MapScrollThumb>, Without<MapScrollTrack>)>,
) {
    let total = scrolling_rows(&mode, &map_state, &scene_state.snapshot, &catalog);
    let page = visible_rows(map_state.mode);
    if let Some(total) = total {
        let mut view = map_state.list_view;
        view.follow_rows(map_state.cursor, total, page);
        if view != map_state.list_view {
            map_state.list_view = view;
        }
    }
    if let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) {
        crate::hud::list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            map_state.list_view.start,
            total.unwrap_or(0),
            page,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_snapshot::WidescanEntry;

    fn scroll_bar(world: &mut World, entries: u16, cursor: usize) -> (Display, Val) {
        world.resource_mut::<SceneState>().snapshot.widescan.entries = (1..=entries)
            .map(|act_index| WidescanEntry {
                act_index,
                level: 1,
                kind: 2,
                rel_x: 1,
                rel_z: 1,
                name: format!("E{act_index}"),
            })
            .collect();
        world.resource_mut::<MapScreenState>().cursor = cursor;
        world.run_system_once(update_list_scrollbar).unwrap();
        let display = world
            .query_filtered::<&Node, With<MapScrollTrack>>()
            .single(world)
            .expect("track")
            .display;
        let top = world
            .query_filtered::<&Node, With<MapScrollThumb>>()
            .single(world)
            .expect("thumb")
            .top;
        (display, top)
    }

    #[test]
    fn a_wide_scan_list_of_more_than_one_page_has_a_scroll_bar() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        let mut world = World::new();
        world.init_resource::<SceneState>();
        world.init_resource::<ChangeMapCatalog>();
        world.insert_resource(InputMode::Menu(stack));
        world.insert_resource(MapScreenState {
            mode: MapSubMode::WideScan,
            ..Default::default()
        });
        world.spawn((MapScrollTrack, Node::default()));
        world.spawn((MapScrollThumb, Node::default()));

        assert_eq!(scroll_bar(&mut world, 10, 9).0, Display::None);
        assert_eq!(
            scroll_bar(&mut world, 20, 9),
            (Display::Flex, Val::Percent(0.0))
        );
        // The list scrolls only past the last drawn row, and the grip follows
        // its first row.
        assert_eq!(scroll_bar(&mut world, 20, 14).1, Val::Percent(25.0));
        assert_eq!(scroll_bar(&mut world, 20, 6).1, Val::Percent(25.0));
        assert_eq!(scroll_bar(&mut world, 20, 0).1, Val::Percent(0.0));
    }

    #[test]
    fn the_change_map_page_stays_full_at_the_end_of_the_list() {
        let page = visible_rows(MapSubMode::ChangeMap);
        assert_eq!(page, 5);
        let mut view = ListViewport::default();
        let mut starts = Vec::new();
        for cursor in [0, 4, 5, 6, 5, 2, 1, 0] {
            view.follow_rows(cursor, 7, page);
            starts.push(view.start);
        }
        assert_eq!(starts, [0, 0, 1, 2, 2, 2, 1, 0]);
    }
}
