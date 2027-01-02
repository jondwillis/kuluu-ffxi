//! Wide Scan keys on the full map: the list, the chosen row's actions and the
//! Track request. `WideScanTrackingPlugin` owns this input through
//! `WideScanInputOwner`. `handle_map_key` routes here only while that
//! resource exists, so omitting the plugin leaves the Wide Scan row inert and
//! every other map command working.

use super::map_screen::{nav_dir, page_cursor, page_dir, return_to_command, wrap_cursor};
use super::*;
use std::time::Instant;

/// The map's Wide Scan row asks the server for a fresh list (0x0F4).
fn begin(
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    cmd_tx: &Sender<AgentCommand>,
) {
    super::map_screen::enter_submode(
        kuluu_render::hud::map_screen::MapSubMode::WideScan,
        map_state,
    );
    let _ = cmd_tx.try_send(AgentCommand::WidescanRequest);
}

/// The Wide Scan row was chosen. While a target is tracked the reference first
/// asks whether to stop tracking, with No selected; otherwise the list opens.
pub(super) fn choose(
    scene_state: &SceneState,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    cmd_tx: &Sender<AgentCommand>,
) {
    if scene_state.snapshot.widescan.tracked.is_some() {
        map_state.stop_tracking_prompt = Some(kuluu_render::hud::map_screen::STOP_TRACKING_DEFAULT);
    } else {
        begin(map_state, cmd_tx);
    }
}

/// One key on the stop-tracking prompt. Yes ends tracking (0x0F6) and opens a
/// new list; No and Cancel return to the command menu with tracking kept.
pub(super) fn handle_stop_prompt_key(
    key: &Key,
    bindings: &Bindings,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    cmd_tx: &Sender<AgentCommand>,
) {
    let Some(cursor) = map_state.stop_tracking_prompt else {
        return;
    };
    if bindings.matches_logical(Action::NavConfirm, key) {
        map_state.stop_tracking_prompt = None;
        if cursor == 0 {
            let _ = cmd_tx.try_send(AgentCommand::WidescanEnd);
            begin(map_state, cmd_tx);
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        map_state.stop_tracking_prompt = None;
    } else {
        map_state.stop_tracking_prompt =
            Some(ConfirmShape::SideBySide.after_key(cursor, bindings, key));
    }
}

/// One key in the Wide Scan submode. A Track that leaves closes the map to the world.
pub(super) fn handle_widescan_key(
    key: &Key,
    bindings: &Bindings,
    scene_state: &mut SceneState,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    use kuluu_render::hud::map_screen::{widescan_entry_focus, widescan_rows};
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
        // The list stops at both ends (docs/charts/ui-menus-cursor-ends.md).
        map_state.cursor = page_cursor(map_state.cursor, rows.len(), dir, 1);
        return None;
    }
    if let Some(dir) = page_dir(bindings, key) {
        let page = map_state.page_rows();
        map_state.list_view.page_by(dir > 0, rows.len(), page);
        map_state.cursor = page_cursor(map_state.cursor, rows.len(), dir, page);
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
        return_to_command(map_state);
    }
    None
}

/// Keys for the chosen Wide Scan row's action menu. Cancel returns to the
/// list and keeps the map where the choice panned it.
// A Track that leaves reports `true` so the caller closes the map. One that the send interval
// refuses closes this menu alone; the session refuses the request itself and its report plays the
// error sound (docs/charts/packet-request-bytes.md, Send interval). Remote Scan was not observed
// and does nothing.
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
                push_debug_chat_line(scene_state, format!("[widescan] track dropped: {e}"));
            }
        }
        let now = Instant::now();
        if !kuluu_session::session::interval_passed(map_state.last_track, now) {
            map_state.widescan_action = None;
            return false;
        }
        map_state.last_track = Some(now);
        return true;
    } else if bindings.matches_logical(Action::NavCancel, key) {
        map_state.widescan_action = None;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::map_screen::{MapScreenState, MapSubMode, STOP_TRACKING_DEFAULT};

    fn tracking(on: bool) -> SceneState {
        let mut scene = SceneState::default();
        if on {
            scene.snapshot.widescan.tracked = Some(kuluu_snapshot::WidescanTracked {
                act_index: 60,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            });
        }
        scene
    }

    fn drain(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn a_dropped_track_request_goes_to_the_debug_channel() {
        let bindings = Bindings::default();
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        drop(rx);
        let mut scene = tracking(false);
        scene
            .snapshot
            .widescan
            .entries
            .push(kuluu_snapshot::WidescanEntry {
                act_index: 60,
                level: 0,
                kind: 2,
                rel_x: 1,
                rel_z: 1,
                name: "Mob".into(),
            });
        let mut map = MapScreenState {
            widescan_action: Some(0),
            ..Default::default()
        };
        let next = handle_widescan_key(&Key::Enter, &bindings, &mut scene, &mut map, &tx);
        assert!(matches!(next, Some(InputMode::World)));
        let toasts: Vec<_> = scene
            .local_toasts
            .iter()
            .map(|l| (l.text.as_str(), l.channel))
            .collect();
        assert_eq!(toasts.len(), 1);
        assert!(toasts[0].0.starts_with("[widescan] track dropped: "));
        assert_eq!(toasts[0].1, kuluu_snapshot::ChatChannel::Debug);
    }

    #[test]
    fn a_track_inside_the_send_interval_keeps_the_map_open() {
        use std::time::Duration;
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut scene = tracking(false);
        scene
            .snapshot
            .widescan
            .entries
            .push(kuluu_snapshot::WidescanEntry {
                act_index: 60,
                level: 0,
                kind: 2,
                rel_x: 1,
                rel_z: 1,
                name: "Mob".into(),
            });
        let mut press = |last_track| {
            let mut map = MapScreenState {
                mode: MapSubMode::WideScan,
                widescan_action: Some(0),
                last_track,
                ..Default::default()
            };
            let next = handle_widescan_key(&Key::Enter, &bindings, &mut scene, &mut map, &tx);
            assert!(matches!(
                drain(&mut rx).as_slice(),
                [AgentCommand::WidescanTrack { act_index: 60 }]
            ));
            assert_eq!(map.widescan_action, None);
            (next.is_some(), map.mode, map.last_track)
        };
        let (closed, mode, first) = press(None);
        assert!(closed);
        assert_eq!(mode, MapSubMode::Command);
        assert!(first.is_some(), "the closed map keeps the time");

        let (closed, mode, second) = press(first);
        assert!(!closed);
        assert_eq!(mode, MapSubMode::WideScan, "the list has the keys again");
        assert_eq!(second, first, "a refusal does not restart the interval");

        let old = Instant::now().checked_sub(Duration::from_millis(1100));
        assert!(old.is_some());
        assert!(press(old).0);
    }

    #[test]
    fn choosing_wide_scan_while_tracking_asks_with_no_selected() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut map = MapScreenState::default();
        choose(&tracking(true), &mut map, &tx);
        assert_eq!(map.stop_tracking_prompt, Some(STOP_TRACKING_DEFAULT));
        assert_eq!(STOP_TRACKING_DEFAULT, 1);
        assert_eq!(map.mode, MapSubMode::Command);
        assert!(drain(&mut rx).is_empty());
    }

    #[test]
    fn choosing_wide_scan_without_tracking_opens_the_list() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut map = MapScreenState::default();
        choose(&tracking(false), &mut map, &tx);
        assert_eq!(map.mode, MapSubMode::WideScan);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::WidescanRequest]
        ));
    }

    #[test]
    fn the_list_cursor_stops_at_both_ends() {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let bindings = Bindings::default();
        let mut scene = tracking(false);
        scene.snapshot.widescan.entries = (1..=3)
            .map(|act_index| kuluu_snapshot::WidescanEntry {
                act_index,
                level: 1,
                kind: ffxi_proto::map::tracking::kind::MOB,
                rel_x: 1,
                rel_z: 1,
                name: "Goblin Pathfinder".into(),
            })
            .collect();
        let rows = kuluu_render::hud::map_screen::widescan_rows(&scene.snapshot);
        let last = rows.len() - 1;
        assert_eq!(last, 2);
        for (start, key) in [(0, Key::ArrowUp), (last, Key::ArrowDown)] {
            let mut map = MapScreenState {
                mode: MapSubMode::WideScan,
                cursor: start,
                ..Default::default()
            };
            handle_widescan_key(&key, &bindings, &mut scene, &mut map, &tx);
            assert_eq!(map.cursor, start, "{key:?}");
        }
    }

    /// The reference sends c2s 0x0F6 only for Yes on the stop question and for an unfinished list.
    #[test]
    fn leaving_the_list_sends_nothing() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut map = MapScreenState {
            mode: MapSubMode::WideScan,
            ..Default::default()
        };
        let mut scene = tracking(false);
        let bindings = Bindings::default();
        let next = handle_widescan_key(&Key::Escape, &bindings, &mut scene, &mut map, &tx);
        assert!(next.is_none());
        assert_eq!(map.mode, MapSubMode::Command);
        assert!(drain(&mut rx).is_empty());
    }

    #[test]
    fn the_stop_tracking_question_moves_with_left_and_right_only() {
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut map = MapScreenState {
            stop_tracking_prompt: Some(STOP_TRACKING_DEFAULT),
            ..Default::default()
        };
        for (key, want) in [
            (Key::ArrowUp, 1),
            (Key::ArrowDown, 1),
            (Key::ArrowLeft, 0),
            (Key::ArrowUp, 0),
            (Key::ArrowDown, 0),
            (Key::ArrowLeft, 1),
            (Key::ArrowRight, 0),
            (Key::ArrowRight, 1),
        ] {
            handle_stop_prompt_key(&key, &bindings, &mut map, &tx);
            assert_eq!(map.stop_tracking_prompt, Some(want), "{key:?}");
        }
        assert!(drain(&mut rx).is_empty());
    }

    #[test]
    fn no_keeps_tracking_and_yes_ends_it_before_the_list() {
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut map = MapScreenState {
            stop_tracking_prompt: Some(STOP_TRACKING_DEFAULT),
            ..Default::default()
        };
        handle_stop_prompt_key(&Key::Enter, &bindings, &mut map, &tx);
        assert_eq!(map.stop_tracking_prompt, None);
        assert_eq!(map.mode, MapSubMode::Command);
        assert!(drain(&mut rx).is_empty());

        map.stop_tracking_prompt = Some(0);
        handle_stop_prompt_key(&Key::Enter, &bindings, &mut map, &tx);
        assert_eq!(map.mode, MapSubMode::WideScan);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::WidescanEnd, AgentCommand::WidescanRequest]
        ));
    }
}
