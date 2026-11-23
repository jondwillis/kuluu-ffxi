//! Wide Scan keys on the full map: the list, the chosen row's actions and the
//! Track request. `WideScanTrackingPlugin` owns this input through
//! `WideScanInputOwner`. `handle_map_key` routes here only while that
//! resource exists, so omitting the plugin leaves the Wide Scan row inert and
//! every other map command working.

use super::map_screen::{nav_dir, page_cursor, page_dir, return_to_command, wrap_cursor};
use super::*;

/// The map's Wide Scan row asks the server for a fresh list (0x0F4).
pub(super) fn begin(cmd_tx: &Sender<AgentCommand>) {
    let _ = cmd_tx.try_send(AgentCommand::WidescanRequest);
}

/// One key in the Wide Scan submode. Track closes the map to the world.
pub(super) fn handle_widescan_key(
    key: &Key,
    bindings: &Bindings,
    scene_state: &mut SceneState,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    use kuluu_render::hud::map_screen::{
        visible_rows, widescan_entry_focus, widescan_rows, MapSubMode,
    };
    if map_state.widescan_action.is_some() {
        if handle_action_key(key, bindings, scene_state, map_state, cmd_tx) {
            // The compass and clock take over after the map closes.
            map_state.reset();
            return Some(InputMode::World);
        }
        return None;
    }
    let rows = widescan_rows(&scene_state.snapshot);
    if let Some(dir) = nav_dir(bindings, key) {
        map_state.cursor = wrap_cursor(map_state.cursor, rows.len(), dir);
        return None;
    }
    if let Some(dir) = page_dir(bindings, key) {
        map_state.cursor = page_cursor(
            map_state.cursor,
            rows.len(),
            dir,
            visible_rows(MapSubMode::WideScan),
        );
        return None;
    }
    // Choosing a row centres the map on its entity and offers its actions;
    // the list keeps its cursor for the return.
    if bindings.matches_logical(Action::NavConfirm, key) {
        if let Some(row) = rows.get(map_state.cursor) {
            if let Some(focus) = widescan_entry_focus(&scene_state.snapshot, row.act_index) {
                map_state.focus = Some(focus);
            }
            map_state.widescan_action = Some(0);
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        let _ = cmd_tx.try_send(AgentCommand::WidescanEnd);
        return_to_command(map_state);
    }
    None
}

/// Keys for the chosen Wide Scan row's action menu. Cancel returns to the
/// list and keeps the map where the choice panned it.
// Track sends the track request and reports `true` so the caller closes the
// map, as the reference does. Remote Scan was not observed and does nothing.
fn handle_action_key(
    key: &Key,
    bindings: &Bindings,
    scene_state: &mut SceneState,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    cmd_tx: &Sender<AgentCommand>,
) -> bool {
    use kuluu_render::hud::map_screen::{widescan_rows, WIDESCAN_ACTIONS};
    let Some(action) = map_state.widescan_action else {
        return false;
    };
    if let Some(dir) = nav_dir(bindings, key) {
        map_state.widescan_action = Some(wrap_cursor(action, WIDESCAN_ACTIONS.len(), dir));
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        if action != 0 {
            return false;
        }
        let rows = widescan_rows(&scene_state.snapshot);
        if let Some(row) = rows.get(map_state.cursor) {
            if let Err(e) = cmd_tx.try_send(AgentCommand::WidescanTrack {
                act_index: row.act_index,
            }) {
                push_system_chat_line(scene_state, format!("[widescan] track dropped: {e}"));
            }
        }
        return true;
    } else if bindings.matches_logical(Action::NavCancel, key) {
        map_state.widescan_action = None;
    }
    false
}
