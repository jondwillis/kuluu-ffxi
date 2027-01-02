use super::*;
use crate::view_native::{gamepad_input::PadStickIntent, input::key_or_stick};

/// Zoom the open map while a camera-zoom or page key is held, as the chase
/// camera reads the same keys. The reference zooms its map with PgUp/PgDn and
/// Period/Comma at one rate, and with the right stick, up to zoom in, at a rate
/// that follows its deflection. A held key wins over the stick.
pub fn map_zoom_hold_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    mode: Res<InputMode>,
    mut map_state: ResMut<kuluu_render::hud::map_screen::MapScreenState>,
    stick: Option<Res<PadStickIntent>>,
) {
    // A route chart always shows whole.
    if !kuluu_render::hud::map_screen::map_open(&mode)
        || map_state.marker_entry.is_some()
        || map_state.route_chart
    {
        return;
    }
    let zoom_in =
        bindings.pressed(Action::CameraZoomIn, &keys) || bindings.pressed(Action::PageUp, &keys);
    let zoom_out =
        bindings.pressed(Action::CameraZoomOut, &keys) || bindings.pressed(Action::PageDown, &keys);
    let key = f32::from(zoom_in) - f32::from(zoom_out);
    let direction = key_or_stick(key, stick.map_or(0.0, |stick| stick.camera.y));
    if direction != 0.0 {
        map_state
            .zoom
            .hold(direction, time.delta_secs() * direction.abs());
    }
}

/// The pan direction the held keys ask for, x right and y up. The reference
/// pans the map with the numpad cross and with W/A/S/D at the Full keyboard
/// layout; the bound walk actions follow a rebind or the compact layout, and the
/// fixed keys keep the reference pair live on every layout. A held Ctrl, Alt or
/// Super is a chord, so it pans nothing.
fn map_pan_direction(bindings: &Bindings, keys: &ButtonInput<KeyCode>) -> bevy::math::Vec2 {
    let chord = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let held = |action: Action, fixed: [KeyCode; 2]| {
        bindings.pressed(action, keys) || (!chord && keys.any_pressed(fixed))
    };
    let axis = |positive: bool, negative: bool| f32::from(positive) - f32::from(negative);
    bevy::math::Vec2::new(
        axis(
            held(Action::TurnRight, [KeyCode::Numpad6, KeyCode::KeyD]),
            held(Action::TurnLeft, [KeyCode::Numpad4, KeyCode::KeyA]),
        ),
        axis(
            held(Action::MoveForward, [KeyCode::Numpad8, KeyCode::KeyW]),
            held(Action::MoveBackward, [KeyCode::Numpad2, KeyCode::KeyS]),
        ),
    )
}

/// Pan the open map while a pan key is held, or move the placement cursor with the same keys
/// during marker placement, where with no key held a moved pointer drags the cursor to itself.
/// A held Alt in placement leaves the cursor where it is and the keys pan the map at twice the
/// cursor's speed (`FFXiMain.dll` 30261102_0 VA 0x101EF0C0).
/// The left stick does what the keys do, at a rate that follows its deflection, and a held key
/// wins on its axis. In placement it moves the cursor in the steps of [`map_cursor_stick_dir`];
/// with Alt held it does nothing there, as the reference is unobserved.
///
/// [`map_cursor_stick_dir`]: kuluu_render::hud::map_screen::map_cursor_stick_dir
/// The map owns these keys and both pad sticks while it is open:
/// the movement dispatcher reads neither then, so the character stays put. Panning moves the
/// focus the view update clamps to the image.
pub fn map_pan_hold_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    mode: Res<InputMode>,
    map_view: Res<kuluu_render::hud::map_screen::MapView>,
    mut map_state: ResMut<kuluu_render::hud::map_screen::MapScreenState>,
    surface: Query<
        &bevy::ui::RelativeCursorPosition,
        With<kuluu_render::hud::map_screen::MapScreenOverlayLayer>,
    >,
    mut pointer_seen: Local<Option<bevy::math::Vec2>>,
    stick: Option<Res<PadStickIntent>>,
) {
    use kuluu_render::hud::map_screen::{
        map_cursor_drag, map_cursor_move, map_cursor_stick_dir, map_open, map_pan_offset,
        MAP_CURSOR_WINDOW_PER_FRAME, MAP_FOCUS_ANCHOR, MAP_PAN_WINDOW_PER_FRAME,
    };
    // The pointer as a share of the map window from its top left, followed only in placement.
    let pointer = map_state.map_cursor.and(
        surface
            .single()
            .ok()
            .and_then(|surface| surface.normalized)
            .map(|from_centre| from_centre + bevy::math::Vec2::splat(0.5)),
    );
    let dragged = std::mem::replace(&mut *pointer_seen, pointer)
        .zip(pointer)
        .filter(|(before, now)| before != now)
        .map(|(_, now)| now);
    // A Change Map preview and a route chart show their whole map, which has
    // nothing to pan.
    let whole = map_state.viewed.is_some();
    if !map_open(&mode)
        || map_state.marker_entry.is_some()
        || (whole && map_state.map_cursor.is_none())
        || map_state.route_chart
    {
        return;
    }
    let alt = [KeyCode::AltLeft, KeyCode::AltRight];
    let fast = map_state.map_cursor.is_some() && keys.any_pressed(alt);
    let dir = if fast {
        let mut without_alt = (*keys).clone();
        alt.into_iter().for_each(|key| without_alt.release(key));
        map_pan_direction(&bindings, &without_alt)
    } else {
        map_pan_direction(&bindings, &keys)
    };
    let stick = stick.map_or(bevy::math::Vec2::ZERO, |stick| stick.movement);
    let stick = match map_state.map_cursor {
        None => stick,
        Some(_) if fast => bevy::math::Vec2::ZERO,
        Some(_) => map_cursor_stick_dir(stick),
    };
    let dir = bevy::math::Vec2::new(key_or_stick(dir.x, stick.x), key_or_stick(dir.y, stick.y));
    let dragged = dragged.filter(|_| !fast && dir == bevy::math::Vec2::ZERO);
    let Some(window) = map_view
        .visible_aabb
        .filter(|_| dir != bevy::math::Vec2::ZERO || dragged.is_some())
    else {
        return;
    };
    let size = window.max - window.min;
    let offset = match map_state.map_cursor {
        Some(_) if fast => {
            if whole {
                return;
            }
            // The pan's rate restated as twice the cursor's.
            let rate = 2.0 * MAP_CURSOR_WINDOW_PER_FRAME / MAP_PAN_WINDOW_PER_FRAME;
            map_pan_offset(dir, rate * time.delta_secs(), size.x)
        }
        Some(cursor) => {
            let (cursor, scroll) = match dragged {
                Some(pointer) => map_cursor_drag(pointer, size),
                None => map_cursor_move(cursor, dir, time.delta_secs(), size),
            };
            map_state.map_cursor = Some(cursor);
            if whole || scroll == bevy::math::Vec2::ZERO {
                return;
            }
            scroll
        }
        None => map_pan_offset(dir, time.delta_secs(), size.x),
    };
    let focus = map_state
        .focus
        .unwrap_or(window.min + MAP_FOCUS_ANCHOR * size);
    map_state.focus = Some(focus + offset);
}

/// Route one keypress on the Map screen. While an event's SAY frame is
/// pending over the Map (the beat after MAP_TUTORIAL), confirm/cancel advance
/// the event instead of navigating; the Map stays open until CLOSE_MAP
/// arrives.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_map_key(
    key: &Key,
    key_code: KeyCode,
    bindings: &Bindings,
    stack: &mut MenuStack,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    map_markers: Mut<kuluu_render::hud::map_screen::MapMarkers>,
    map_view: &kuluu_render::hud::map_screen::MapView,
    change_map_catalog: &kuluu_render::hud::map_screen::ChangeMapCatalog,
    widescan_input: bool,
) -> Option<InputMode> {
    use kuluu_render::hud::map_screen::{
        change_map_rows, MapSubMode, COMMAND_ROWS, MARKER_SLOT_ROWS,
    };

    if scene_state.snapshot.dialog.is_some() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            super::confirm_dialog_choice(0, scene_state, cmd_tx);
            return None;
        }
        if bindings.matches_logical(Action::NavCancel, key) {
            let _ = cmd_tx.try_send(AgentCommand::EndEvent);
            return None;
        }
    }

    // The camera-zoom keys zoom the map while held (`map_zoom_hold_system`), so
    // their key events stop here. A marker label takes them as text: the
    // default binds are Period/Comma. Matched on the raw keycode because the
    // logical-key path never resolves symbol keys (kuluu-kzxp).
    if map_state.marker_entry.is_none()
        && (bindings.matches_keycode(Action::CameraZoomIn, key_code)
            || bindings.matches_keycode(Action::CameraZoomOut, key_code))
    {
        return None;
    }

    match map_state.mode {
        // A route chart draws no command menu, so only Cancel acts.
        MapSubMode::Command if map_state.route_chart => {
            if bindings.matches_logical(Action::NavCancel, key) {
                return close_map_screen(stack, map_state);
            }
            None
        }
        MapSubMode::Command => {
            if map_state.stop_tracking_prompt.is_some() {
                super::widescan_input::handle_stop_prompt_key(key, bindings, map_state, cmd_tx);
                return None;
            }
            if let Some(dir) = nav_dir(bindings, key) {
                map_state.cursor = wrap_cursor(map_state.cursor, COMMAND_ROWS.len(), dir);
                return None;
            }
            if bindings.matches_logical(Action::NavConfirm, key) {
                if let Some((_, sub)) = COMMAND_ROWS.get(map_state.cursor) {
                    // Without a Wide Scan provider the row stays inert.
                    if *sub == MapSubMode::WideScan {
                        if widescan_input {
                            super::widescan_input::choose(scene_state, map_state, cmd_tx);
                        }
                    } else {
                        enter_submode(*sub, map_state);
                    }
                }
                return None;
            }
            if bindings.matches_logical(Action::NavCancel, key) {
                return close_map_screen(stack, map_state);
            }
            None
        }
        MapSubMode::WideScan if widescan_input => super::widescan_input::handle_widescan_key(
            key,
            bindings,
            scene_state,
            map_state,
            cmd_tx,
        ),
        MapSubMode::WideScan => {
            return_to_command(map_state);
            None
        }
        // An event's landmark list is read-only: confirm belongs to the
        // dialogue, and no slot menu, placement or naming opens.
        MapSubMode::Markers if map_state.event_view => {
            if let Some(dir) = nav_dir(bindings, key) {
                map_state.cursor = wrap_cursor(map_state.cursor, MARKER_SLOT_ROWS, dir);
            }
            None
        }
        MapSubMode::Markers => handle_markers_key(
            key,
            bindings,
            scene_state,
            cmd_tx,
            map_state,
            map_markers,
            map_view.visible_aabb,
        ),
        MapSubMode::ChangeMap => {
            let snap = &scene_state.snapshot;
            let rows = change_map_rows(map_state.change_page, change_map_catalog, &snap.key_items);
            // The reference stops at both ends here, unlike the Markers list
            // (docs/paired-readings-implement-d433-w229-20261227.json).
            if let Some(dir) = nav_dir(bindings, key) {
                map_state.cursor = page_cursor(map_state.cursor, rows.len(), dir, 1);
                return None;
            }
            if let Some(dir) = page_dir(bindings, key) {
                page_change_map(map_state, rows.len(), dir > 0);
                return None;
            }
            if bindings.matches_logical(Action::NavConfirm, key) {
                map_state.confirm_change_map(
                    change_map_catalog,
                    &snap.key_items,
                    snap.zone_id.unwrap_or(0),
                );
                return None;
            }
            if bindings.matches_logical(Action::NavCancel, key) {
                map_state.back_change_map();
            }
            None
        }
    }
}

/// Markers submode, in the reference's steps. The slot list holds the
/// arrows: up and down move the slot cursor and wrap, left and right turn the
/// marker page. Confirm opens the slot menu beside the cursor slot. Its rows
/// depend on whether the slot holds a marker: Mark (dim), Markers and Change
/// Name, or Check, Delete and Change Name. Markers starts placement: the
/// movement keys move the placement cursor (`map_pan_hold_system`), the arrows
/// do nothing, and Confirm fixes it and opens naming in
/// the slot row. Change Name opens naming on the slot's current name. Cancel
/// closes the slot menu or placement, and the list returns to the command
/// menu.
fn handle_markers_key(
    key: &Key,
    bindings: &Bindings,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    // `Mut` so change detection (which triggers the markers.json rewrite in
    // marker_store::persist_markers) fires only on the branch that actually
    // mutates a marker, not on every keypress routed through here (kuluu-df0x).
    mut map_markers: Mut<kuluu_render::hud::map_screen::MapMarkers>,
    visible_aabb: Option<kuluu_render::minimap::MinimapAabb>,
) -> Option<InputMode> {
    use kuluu_render::hud::map_screen::{slot_menu, MapMarker, SlotMenuAction, MARKER_SLOT_ROWS};

    let zone = scene_state.snapshot.zone_id;
    let slot = map_state.marker_slot();
    let held = zone.and_then(|zone| map_markers.listed(zone, map_state.event_view)[slot].cloned());

    // Naming step: the name is typed into the cursor slot's row.
    if let Some(entry) = map_state.marker_entry.as_mut() {
        // The reference keeps the typed name on Escape as well as on Enter.
        if bindings.matches_logical(Action::ChatSubmit, key)
            || bindings.matches_logical(Action::NavConfirm, key)
            || bindings.matches_logical(Action::ChatExit, key)
            || bindings.matches_logical_outside_text(Action::NavCancel, key)
        {
            let label = std::mem::take(entry).trim().to_string();
            map_state.marker_entry = None;
            let placed = map_state
                .map_cursor
                .take()
                .zip(visible_aabb)
                .map(|(uv, aabb)| aabb.uv_to_world(uv))
                .map(|xz| kuluu_snapshot::Vec3 {
                    x: xz.x,
                    y: 0.0,
                    z: xz.y,
                });
            if let Some(zone) = zone {
                let world = placed.or(held.as_ref().and_then(|m| m.world));
                map_markers.set_listed(
                    zone,
                    slot,
                    MapMarker {
                        world,
                        label,
                        slot: None,
                    },
                );
            }
            return None;
        }
        if bindings.matches_logical(Action::ChatBackspace, key) {
            entry.pop();
            return None;
        }
        match key {
            Key::Space => entry.push(' '),
            Key::Character(s) => {
                for c in s.chars() {
                    if !c.is_control() {
                        entry.push(c);
                    }
                }
            }
            _ => {}
        }
        return None;
    }

    // Placement step: the held movement keys drive the cursor, so only Confirm and
    // Cancel act on a key press.
    if map_state.map_cursor.is_some() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            // Naming starts on the slot's current name.
            map_state.marker_entry = Some(held.map(|m| m.label).unwrap_or_default());
        } else if bindings.matches_logical(Action::NavCancel, key) {
            map_state.map_cursor = None;
        }
        return None;
    }

    // Slot menu step.
    if map_state.marker_menu_open {
        let placed = held.as_ref().is_some_and(|m| m.world.is_some());
        if let Some(dir) = nav_dir(bindings, key) {
            map_state.marker_menu_cursor =
                wrap_cursor(map_state.marker_menu_cursor, slot_menu(placed).len(), dir);
            return None;
        }
        if bindings.matches_logical(Action::NavCancel, key) {
            map_state.marker_menu_open = false;
            return None;
        }
        if !bindings.matches_logical(Action::NavConfirm, key) {
            return None;
        }
        let world = held.as_ref().and_then(|m| m.world);
        let (_, action) = slot_menu(placed).get(map_state.marker_menu_cursor)?;
        match action {
            SlotMenuAction::Mark => return None,
            SlotMenuAction::Place => {
                // The reference starts placement at the focus anchor, where the player
                // stands on a map that was not panned
                // (`FFXiMain.dll` 30261102_0 VA 0x101FA010).
                map_state.map_cursor = Some(kuluu_render::hud::map_screen::MAP_FOCUS_ANCHOR);
            }
            SlotMenuAction::ChangeName => {
                map_state.marker_entry = Some(held.map(|m| m.label).unwrap_or_default());
            }
            SlotMenuAction::Check => {
                map_state.focus = world.map(|w| bevy::math::Vec2::new(w.x, w.z));
            }
            SlotMenuAction::Delete => {
                if let (Some(zone), Some(held)) = (zone, held) {
                    let named = MapMarker {
                        world: None,
                        ..held
                    };
                    map_markers.set_listed(zone, slot, named);
                }
            }
        }
        map_state.marker_menu_open = false;
        return None;
    }

    // Slot list step.
    if let Some(dir) = nav_dir(bindings, key) {
        map_state.cursor = wrap_cursor(map_state.cursor, MARKER_SLOT_ROWS, dir);
        return None;
    }
    if let Some(dir) = page_dir(bindings, key) {
        map_state.turn_marker_page(dir);
        // The reference asks on the first page turn, once for each Map open
        // (docs/map-member-pins-cause-implement-084c-w593-20261226.json).
        if !map_state.member_request_sent {
            map_state.member_request_sent = cmd_tx.try_send(AgentCommand::RequestMapGroup).is_ok();
        }
        return None;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        // A party row has no slot menu.
        map_state.marker_menu_open = map_state.party_page.is_none();
        return None;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        return_to_command(map_state);
    }
    None
}

/// A single up/down navigation step, or `None` if the key isn't up/down.
pub(super) fn nav_dir(bindings: &Bindings, key: &Key) -> Option<i32> {
    if bindings.matches_logical(Action::NavUp, key) {
        Some(-1)
    } else if bindings.matches_logical(Action::NavDown, key) {
        Some(1)
    } else {
        None
    }
}

/// A single left/right page step, or `None` if the key isn't left/right.
pub(super) fn page_dir(bindings: &Bindings, key: &Key) -> Option<i32> {
    if bindings.matches_logical(Action::NavLeft, key) {
        Some(-1)
    } else if bindings.matches_logical(Action::NavRight, key) {
        Some(1)
    } else {
        None
    }
}

/// Page a clamped list cursor by `page` rows (retail Wide Scan left/right);
/// the ends clamp rather than wrap.
/// The retail paging is unverified.
pub(super) fn page_cursor(cursor: usize, len: usize, dir: i32, page: usize) -> usize {
    if len == 0 {
        return 0;
    }
    if dir < 0 {
        cursor.saturating_sub(page)
    } else {
        (cursor + page).min(len - 1)
    }
}

/// Left/Right in the Change Map list moves the scroll offset by a page, so the
/// cursor keeps its screen row (docs/charts/map-list-held-arrow.md).
fn page_change_map(
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
    total: usize,
    forward: bool,
) {
    use kuluu_render::hud::map_screen::{visible_rows, MapSubMode};
    let rows = visible_rows(MapSubMode::ChangeMap);
    let mut view = map_state.list_view;
    view.follow_rows(map_state.cursor, total, rows);
    map_state.cursor = view.page_rows_keeping_row(map_state.cursor, total, rows, forward);
    map_state.list_view = view;
}

/// Move a wrapping list cursor by `dir` (±1); empty lists park at 0.
pub(super) fn wrap_cursor(cursor: usize, len: usize, dir: i32) -> usize {
    if len == 0 {
        return 0;
    }
    let n = len as i32;
    (((cursor as i32 + dir) % n + n) % n) as usize
}

/// Drill from the command submenu into a submode, initializing its cursor.
/// The Wide Scan request (0x0F4) belongs to `widescan_input`.
pub(super) fn enter_submode(
    sub: kuluu_render::hud::map_screen::MapSubMode,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
) {
    use kuluu_render::hud::map_screen::MapSubMode;
    map_state.mode = sub;
    map_state.command_cursor = map_state.cursor;
    map_state.cursor = 0;
    if sub == MapSubMode::Markers {
        // The reference keeps the slot cursor from the last visit.
        map_state.cursor = map_state.marker_cursor;
        map_state.marker_page = 0;
        map_state.party_page = (map_state.party_rows > 0).then_some(0);
    }
}

/// Return from a submode to the command submenu, restoring the command cursor
/// so backing out of Wide Scan lands on the Wide Scan row, not Markers.
pub(super) fn return_to_command(map_state: &mut kuluu_render::hud::map_screen::MapScreenState) {
    // The reference map does not keep a pan made while placing markers.
    if map_state.mode == kuluu_render::hud::map_screen::MapSubMode::Markers {
        map_state.focus = None;
        map_state.marker_cursor = map_state.cursor;
    }
    map_state.mode = kuluu_render::hud::map_screen::MapSubMode::Command;
    map_state.cursor = map_state.command_cursor;
    map_state.map_cursor = None;
    map_state.marker_entry = None;
    map_state.marker_menu_open = false;
    map_state.widescan_action = None;
    map_state.stop_tracking_prompt = None;
}

/// Close the Map screen: reset the submode and pop back to the menu it opened
/// from, or to the world if it was the only level.
// No WidescanEnd here: a track outlives the Map and keeps driving the compass
// pointer, and reopening Wide Scan asks whether to stop it
// (docs/wide-scan-tracking-observations-20261120.json).
// Unverified: that no c2s 0x0F6 TRACKING_END leaves when the Map closes. Check:
// capture the reference's packets while Escape closes the Map during a track.
fn close_map_screen(
    stack: &mut MenuStack,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
) -> Option<InputMode> {
    map_state.reset();
    if stack.pop() {
        None
    } else {
        Some(InputMode::World)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::world::World;
    use kuluu_render::hud::map_screen::{
        ChangeMapCatalog, MapMarkers, MapScreenState, MapView, PANEL_ROWS,
    };

    fn map_key_harness(
        dialog: Option<kuluu_snapshot::DialogState>,
    ) -> (
        SceneState,
        MenuStack,
        tokio::sync::mpsc::Sender<AgentCommand>,
        tokio::sync::mpsc::Receiver<AgentCommand>,
        World,
    ) {
        let mut world = World::new();
        world.insert_resource(MapMarkers::default());
        world.clear_trackers();

        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel(8);
        let mut scene_state = SceneState::default();
        scene_state.snapshot.dialog = dialog;

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        (scene_state, stack, cmd_tx, cmd_rx, world)
    }

    fn press(
        key: &Key,
        key_code: KeyCode,
        scene_state: &mut SceneState,
        stack: &mut MenuStack,
        cmd_tx: &tokio::sync::mpsc::Sender<AgentCommand>,
        world: &mut World,
    ) -> Option<InputMode> {
        handle_map_key(
            key,
            key_code,
            &Bindings::default(),
            stack,
            scene_state,
            cmd_tx,
            &mut MapScreenState::default(),
            world.resource_mut::<MapMarkers>(),
            &MapView::default(),
            &ChangeMapCatalog::default(),
            true,
        )
    }

    #[test]
    fn confirm_over_a_pending_event_frame_advances_the_event() {
        let dialog = kuluu_snapshot::DialogState {
            npc_id: 0x010E6001,
            act_index: 7,
            event_para: 230,
            ..Default::default()
        };
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world) =
            map_key_harness(Some(dialog));

        let next = press(
            &Key::Enter,
            KeyCode::Enter,
            &mut scene_state,
            &mut stack,
            &cmd_tx,
            &mut world,
        );

        assert!(next.is_none(), "the map stays open until CLOSE_MAP arrives");
        let cmd = cmd_rx.try_recv().expect("an event command was sent");
        assert!(matches!(
            cmd,
            AgentCommand::EndEventChoice {
                event_id: 0x010E6001,
                act_index: 7,
                event_num: 230,
                choice: 0
            }
        ));
    }

    #[test]
    fn confirm_in_the_event_landmark_list_opens_no_slot_editor() {
        let (mut scene_state, mut stack, cmd_tx, _cmd_rx, mut world) = map_key_harness(None);
        let mut map_state = MapScreenState {
            mode: kuluu_render::hud::map_screen::MapSubMode::Markers,
            event_view: true,
            ..Default::default()
        };
        let next = handle_map_key(
            &Key::Enter,
            KeyCode::Enter,
            &Bindings::default(),
            &mut stack,
            &mut scene_state,
            &cmd_tx,
            &mut map_state,
            world.resource_mut::<MapMarkers>(),
            &MapView::default(),
            &ChangeMapCatalog::default(),
            true,
        );
        assert!(next.is_none());
        assert!(!map_state.marker_menu_open);
        assert!(map_state.marker_entry.is_none());
    }

    fn track_menu_harness() -> (
        SceneState,
        MenuStack,
        tokio::sync::mpsc::Sender<AgentCommand>,
        tokio::sync::mpsc::Receiver<AgentCommand>,
        World,
        MapScreenState,
    ) {
        let (mut scene_state, stack, cmd_tx, cmd_rx, world) = map_key_harness(None);
        scene_state
            .snapshot
            .widescan
            .entries
            .push(kuluu_snapshot::WidescanEntry {
                act_index: 60,
                level: 3,
                kind: 2,
                rel_x: 1,
                rel_z: 1,
                name: "Forest Hare".to_string(),
            });
        let map_state = MapScreenState {
            mode: kuluu_render::hud::map_screen::MapSubMode::WideScan,
            widescan_action: Some(0),
            ..Default::default()
        };
        (scene_state, stack, cmd_tx, cmd_rx, world, map_state)
    }

    fn press_with(
        key: &Key,
        key_code: KeyCode,
        scene_state: &mut SceneState,
        stack: &mut MenuStack,
        cmd_tx: &tokio::sync::mpsc::Sender<AgentCommand>,
        world: &mut World,
        map_state: &mut MapScreenState,
    ) -> Option<InputMode> {
        handle_map_key(
            key,
            key_code,
            &Bindings::default(),
            stack,
            scene_state,
            cmd_tx,
            map_state,
            world.resource_mut::<MapMarkers>(),
            &MapView::default(),
            &ChangeMapCatalog::default(),
            true,
        )
    }

    #[test]
    fn choosing_track_sends_the_request_and_closes_the_map_to_the_world() {
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world, mut map_state) =
            track_menu_harness();
        let next = press_with(
            &Key::Enter,
            KeyCode::Enter,
            &mut scene_state,
            &mut stack,
            &cmd_tx,
            &mut world,
            &mut map_state,
        );
        assert!(matches!(next, Some(InputMode::World)));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(AgentCommand::WidescanTrack { act_index: 60 })
        ));
        assert_eq!(map_state.widescan_action, None);
        assert_eq!(map_state.mode, MapScreenState::default().mode);
    }

    #[test]
    fn cancelling_the_track_menu_keeps_the_map_and_sends_nothing() {
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world, mut map_state) =
            track_menu_harness();
        let next = press_with(
            &Key::Escape,
            KeyCode::Escape,
            &mut scene_state,
            &mut stack,
            &cmd_tx,
            &mut world,
            &mut map_state,
        );
        assert!(next.is_none());
        assert!(cmd_rx.try_recv().is_err());
        assert_eq!(map_state.widescan_action, None);
    }

    fn command_row_press(
        row: &str,
        widescan_input: bool,
    ) -> (Option<InputMode>, MapScreenState, Vec<AgentCommand>) {
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world) = map_key_harness(None);
        let cursor = kuluu_render::hud::map_screen::COMMAND_ROWS
            .iter()
            .position(|(label, _)| *label == row)
            .unwrap();
        let mut map_state = MapScreenState {
            cursor,
            ..Default::default()
        };
        let next = handle_map_key(
            &Key::Enter,
            KeyCode::Enter,
            &Bindings::default(),
            &mut stack,
            &mut scene_state,
            &cmd_tx,
            &mut map_state,
            world.resource_mut::<MapMarkers>(),
            &MapView::default(),
            &ChangeMapCatalog::default(),
            widescan_input,
        );
        let mut sent = Vec::new();
        while let Ok(cmd) = cmd_rx.try_recv() {
            sent.push(cmd);
        }
        (next, map_state, sent)
    }

    #[test]
    fn the_wide_scan_row_requests_a_list_only_with_an_owner() {
        let (_, state, sent) = command_row_press("Wide Scan", true);
        assert_eq!(
            state.mode,
            kuluu_render::hud::map_screen::MapSubMode::WideScan
        );
        assert!(matches!(sent.as_slice(), [AgentCommand::WidescanRequest]));
    }

    #[test]
    fn without_a_wide_scan_owner_the_row_is_inert_and_markers_still_open() {
        let (_, state, sent) = command_row_press("Wide Scan", false);
        assert_eq!(
            state.mode,
            kuluu_render::hud::map_screen::MapSubMode::Command
        );
        assert!(sent.is_empty());
        let (_, state, sent) = command_row_press("Markers", false);
        assert_eq!(
            state.mode,
            kuluu_render::hud::map_screen::MapSubMode::Markers
        );
        assert!(sent.is_empty());
    }

    #[test]
    fn a_route_chart_ignores_the_command_keys_and_closes_on_cancel() {
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world) = map_key_harness(None);
        let mut map_state = MapScreenState {
            route_chart: true,
            ..Default::default()
        };
        let mut press = |key: Key, code: KeyCode, map_state: &mut MapScreenState| {
            handle_map_key(
                &key,
                code,
                &Bindings::default(),
                &mut stack,
                &mut scene_state,
                &cmd_tx,
                map_state,
                world.resource_mut::<MapMarkers>(),
                &MapView::default(),
                &ChangeMapCatalog::default(),
                true,
            )
        };
        assert!(press(Key::ArrowDown, KeyCode::ArrowDown, &mut map_state).is_none());
        assert!(press(Key::Enter, KeyCode::Enter, &mut map_state).is_none());
        assert_eq!(map_state.cursor, 0);
        assert_eq!(
            map_state.mode,
            kuluu_render::hud::map_screen::MapSubMode::Command
        );
        assert!(cmd_rx.try_recv().is_err());
        assert!(press(Key::Escape, KeyCode::Escape, &mut map_state).is_none());
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Root,
            "the Map closed"
        );
    }

    fn held(keys: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        for key in keys {
            input.press(*key);
        }
        input
    }

    #[test]
    fn the_numpad_cross_and_wasd_pan_the_same_way_on_every_layout() {
        use bevy::math::Vec2;
        for bindings in [
            Bindings::default(),
            kuluu_render::keybinds::presets::Preset::Standard.bindings(),
        ] {
            for (keys, want) in [
                ([KeyCode::Numpad8, KeyCode::KeyW], Vec2::Y),
                ([KeyCode::Numpad2, KeyCode::KeyS], -Vec2::Y),
                ([KeyCode::Numpad4, KeyCode::KeyA], -Vec2::X),
                ([KeyCode::Numpad6, KeyCode::KeyD], Vec2::X),
            ] {
                for key in keys {
                    assert_eq!(map_pan_direction(&bindings, &held(&[key])), want, "{key:?}");
                }
            }
            let diagonal = held(&[KeyCode::KeyW, KeyCode::Numpad6]);
            assert_eq!(map_pan_direction(&bindings, &diagonal), Vec2::ONE);
            let opposed = held(&[KeyCode::KeyA, KeyCode::KeyD]);
            assert_eq!(map_pan_direction(&bindings, &opposed), Vec2::ZERO);
            let chord = held(&[KeyCode::ControlLeft, KeyCode::KeyW]);
            assert_eq!(map_pan_direction(&bindings, &chord), Vec2::ZERO);
            let cursor = held(&[KeyCode::ArrowUp, KeyCode::PageUp]);
            assert_eq!(map_pan_direction(&bindings, &cursor), Vec2::ZERO);
        }
    }

    fn pan_app(map_open: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.insert_resource(held(&[KeyCode::KeyD]));
        app.insert_resource(Bindings::default());
        app.insert_resource(MapView {
            visible_aabb: Some(kuluu_render::minimap::MinimapAabb {
                min: bevy::math::Vec2::new(0.0, 0.0),
                max: bevy::math::Vec2::new(256.0, 144.0),
            }),
            full_aabb: None,
        });
        app.insert_resource(MapScreenState {
            focus: Some(bevy::math::Vec2::new(100.0, 70.0)),
            ..Default::default()
        });
        let mut stack = MenuStack::root();
        if map_open {
            stack.push(MenuKind::Map);
        }
        app.insert_resource(InputMode::Menu(stack));
        app.add_systems(Update, map_pan_hold_system);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        app
    }

    fn focus_after_update(mut app: App) -> bevy::math::Vec2 {
        app.update();
        app.world()
            .resource::<MapScreenState>()
            .focus
            .expect("focus kept")
    }

    #[test]
    fn a_moved_pointer_drags_the_placement_cursor() {
        let mut app = pan_app(true);
        app.insert_resource(held(&[]));
        app.world_mut().resource_mut::<MapScreenState>().map_cursor =
            Some(bevy::math::Vec2::splat(0.5));
        let surface = app
            .world_mut()
            .spawn((
                kuluu_render::hud::map_screen::MapScreenOverlayLayer,
                bevy::ui::RelativeCursorPosition {
                    cursor_over: true,
                    normalized: Some(bevy::math::Vec2::ZERO),
                },
            ))
            .id();
        let cursor = |app: &App| app.world().resource::<MapScreenState>().map_cursor;
        app.update();
        assert_eq!(
            cursor(&app),
            Some(bevy::math::Vec2::splat(0.5)),
            "a resting pointer"
        );
        app.world_mut()
            .get_mut::<bevy::ui::RelativeCursorPosition>(surface)
            .expect("surface")
            .normalized = Some(bevy::math::Vec2::new(0.125, -0.125));
        app.update();
        assert_eq!(cursor(&app), Some(bevy::math::Vec2::new(0.625, 0.375)));
    }

    #[test]
    fn a_held_pan_key_moves_the_focus_only_while_the_map_is_open() {
        let moved = focus_after_update(pan_app(true));
        assert!(moved.x > 100.0 && moved.y == 70.0, "{moved:?}");
        let still = focus_after_update(pan_app(false));
        assert_eq!(still, bevy::math::Vec2::new(100.0, 70.0));
    }

    fn stick_app(movement: bevy::math::Vec2, keys: &[KeyCode]) -> App {
        let mut app = pan_app(true);
        app.insert_resource(held(keys));
        app.insert_resource(PadStickIntent {
            movement,
            ..Default::default()
        });
        app
    }

    #[test]
    fn the_left_stick_pans_as_the_keys_do_at_a_rate_that_follows_the_deflection() {
        use bevy::math::Vec2;
        let start = Vec2::new(100.0, 70.0);
        let travel = |app: App| focus_after_update(app) - start;
        let key = travel(pan_app(true));
        assert!((travel(stick_app(Vec2::X, &[])) - key).length() < 1e-4);
        assert!((travel(stick_app(Vec2::X * 0.5, &[])) - key * 0.5).length() < 1e-4);
        let up = travel(stick_app(Vec2::Y, &[]));
        assert!(up.x == 0.0 && up.y < 0.0, "{up:?}");
        assert!((travel(stick_app(Vec2::NEG_X, &[KeyCode::KeyD])) - key).length() < 1e-4);
    }

    #[test]
    fn the_right_stick_zooms_the_open_map_up_in_and_down_out() {
        use bevy::math::Vec2;
        let zoom_after = |open: bool, camera: Vec2| {
            let mut app = pan_app(open);
            app.insert_resource(held(&[]));
            app.insert_resource(PadStickIntent {
                camera,
                ..Default::default()
            });
            app.add_systems(Update, map_zoom_hold_system);
            app.update();
            app.world().resource::<MapScreenState>().zoom.get()
        };
        let rest = zoom_after(true, Vec2::ZERO);
        assert!(zoom_after(true, Vec2::Y) > rest);
        assert!(zoom_after(true, Vec2::NEG_Y) < rest);
        assert_eq!(zoom_after(true, Vec2::X), rest);
        assert_eq!(zoom_after(false, Vec2::Y), rest);
    }

    fn placing_app(cursor: bevy::math::Vec2, key: KeyCode) -> App {
        let mut app = pan_app(true);
        app.insert_resource(held(&[key]));
        app.world_mut().resource_mut::<MapScreenState>().map_cursor = Some(cursor);
        app
    }

    fn cursor_and_focus(mut app: App) -> (bevy::math::Vec2, bevy::math::Vec2) {
        app.update();
        let state = app.world().resource::<MapScreenState>();
        (
            state.map_cursor.expect("still placing"),
            state.focus.expect("focus kept"),
        )
    }

    #[test]
    fn a_held_movement_key_moves_the_placement_cursor_and_not_the_map() {
        use bevy::math::Vec2;
        let start = kuluu_render::hud::map_screen::MAP_FOCUS_ANCHOR;
        // Three reference frames: 24 px right on a 1280x720 window.
        let (cursor, focus) = cursor_and_focus(placing_app(start, KeyCode::KeyD));
        assert!((cursor - start - Vec2::new(24.0 / 1280.0, 0.0)).length() < 1e-5);
        assert_eq!(focus, Vec2::new(100.0, 70.0));
        let (cursor, _) = cursor_and_focus(placing_app(start, KeyCode::Numpad2));
        assert!((cursor - start - Vec2::new(0.0, 24.0 / 720.0)).length() < 1e-5);
    }

    /// The placement cursor's travel in one update under a stick pushed to `raw` of its range, x
    /// right and y up, as whole reference pixels per 30 Hz frame with y up. Three such frames pass.
    fn stick_cursor_px(raw: bevy::math::Vec2, keys: &[KeyCode]) -> bevy::math::Vec2 {
        use bevy::math::Vec2;
        let start = kuluu_render::hud::map_screen::MAP_FOCUS_ANCHOR;
        let movement = kuluu_render::keybinds::pad::apply_axial_stick_deadzone(raw, 0.0);
        let mut app = stick_app(movement, keys);
        app.world_mut().resource_mut::<MapScreenState>().map_cursor = Some(start);
        let (cursor, focus) = cursor_and_focus(app);
        assert_eq!(focus, Vec2::new(100.0, 70.0));
        (cursor - start) * Vec2::new(1280.0, -720.0) / 3.0
    }

    /// Each deflection was held on the reference over counted frames
    /// (`docs/map-pad-placement-stick-rule-implement-ae58-w64-20270102.json`).
    #[test]
    fn the_left_stick_moves_the_placement_cursor_whole_reference_pixels() {
        use bevy::math::Vec2;
        let quarter = 8192.0 / 32767.0;
        let two_fifths = 13107.0 / 32767.0;
        let three_quarters = 24575.0 / 32767.0;
        let measured = [
            (Vec2::new(quarter, 0.0), Vec2::ZERO),
            (Vec2::new(two_fifths, 0.0), Vec2::new(3.0, 0.0)),
            (Vec2::new(0.5, 0.0), Vec2::new(3.0, 0.0)),
            (Vec2::new(three_quarters, 0.0), Vec2::new(5.0, 0.0)),
            (Vec2::new(1.0, 0.0), Vec2::new(7.0, 0.0)),
            (Vec2::new(-0.5, 0.0), Vec2::new(-4.0, 0.0)),
            (Vec2::new(-1.0, 0.0), Vec2::new(-8.0, 0.0)),
            (Vec2::new(0.0, 0.5), Vec2::new(0.0, 4.0)),
            (Vec2::new(0.0, -three_quarters), Vec2::new(0.0, -5.0)),
            (Vec2::new(three_quarters, 0.5), Vec2::new(5.0, 4.0)),
            (Vec2::new(-0.5, -three_quarters), Vec2::new(-4.0, -5.0)),
        ];
        for (raw, px) in measured {
            let travel = stick_cursor_px(raw, &[]);
            assert!((travel - px).length() < 1e-2, "{raw:?} {travel:?}");
        }
    }

    #[test]
    fn a_held_key_wins_its_axis_over_the_stick_and_alt_stops_the_stick() {
        use bevy::math::Vec2;
        let with_key = stick_cursor_px(Vec2::new(-1.0, 0.5), &[KeyCode::KeyD]);
        assert!(
            (with_key - Vec2::new(8.0, 4.0)).length() < 1e-2,
            "{with_key:?}"
        );
        assert_eq!(stick_cursor_px(Vec2::X, &[KeyCode::AltLeft]), Vec2::ZERO);
    }

    #[test]
    fn the_placement_cursor_scrolls_the_map_at_the_edge_of_its_box() {
        use bevy::math::Vec2;
        let edge = Vec2::new(kuluu_render::hud::map_screen::MAP_CURSOR_MAX_UV.x, 0.5);
        let (cursor, focus) = cursor_and_focus(placing_app(edge, KeyCode::KeyD));
        assert_eq!(cursor, edge);
        assert!(
            (focus - Vec2::new(104.8, 70.0)).length() < 1e-3,
            "{focus:?}"
        );
    }

    #[test]
    fn a_held_alt_pans_the_map_and_holds_the_placement_cursor() {
        use bevy::math::Vec2;
        let start = kuluu_render::hud::map_screen::MAP_FOCUS_ANCHOR;
        for alt in [KeyCode::AltLeft, KeyCode::AltRight] {
            let mut app = placing_app(start, KeyCode::Numpad6);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(alt);
            let (cursor, focus) = cursor_and_focus(app);
            assert_eq!(cursor, start, "{alt:?}");
            // Twice the cursor's 24 px, in a 256-wide view of a 1280-wide window.
            assert!(
                (focus - Vec2::new(109.6, 70.0)).length() < 1e-3,
                "{focus:?}"
            );
        }
    }

    #[test]
    fn a_held_alt_stops_the_pointer_drag() {
        use bevy::math::Vec2;
        let mut app = pan_app(true);
        app.insert_resource(held(&[KeyCode::AltLeft]));
        app.world_mut().resource_mut::<MapScreenState>().map_cursor = Some(Vec2::splat(0.5));
        let surface = app
            .world_mut()
            .spawn((
                kuluu_render::hud::map_screen::MapScreenOverlayLayer,
                bevy::ui::RelativeCursorPosition {
                    cursor_over: true,
                    normalized: Some(Vec2::ZERO),
                },
            ))
            .id();
        app.update();
        app.world_mut()
            .get_mut::<bevy::ui::RelativeCursorPosition>(surface)
            .expect("surface")
            .normalized = Some(Vec2::new(0.125, -0.125));
        let (cursor, focus) = cursor_and_focus(app);
        assert_eq!(cursor, Vec2::splat(0.5));
        assert_eq!(focus, Vec2::new(100.0, 70.0));
    }

    #[test]
    fn a_marker_label_takes_the_pan_keys_as_text() {
        let mut app = pan_app(true);
        app.world_mut()
            .resource_mut::<MapScreenState>()
            .marker_entry = Some(String::new());
        assert_eq!(focus_after_update(app), bevy::math::Vec2::new(100.0, 70.0));
    }

    #[test]
    fn cancel_over_a_pending_event_frame_ends_the_event() {
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world) =
            map_key_harness(Some(kuluu_snapshot::DialogState::default()));

        let next = press(
            &Key::Escape,
            KeyCode::Escape,
            &mut scene_state,
            &mut stack,
            &cmd_tx,
            &mut world,
        );

        assert!(next.is_none());
        assert!(matches!(
            cmd_rx.try_recv().expect("an event command was sent"),
            AgentCommand::EndEvent
        ));
    }

    /// A player-opened /map pops to the menu it opened from, not the world.
    #[test]
    fn cancel_without_a_pending_frame_still_closes_the_map() {
        let (mut scene_state, mut stack, cmd_tx, _cmd_rx, mut world) = map_key_harness(None);

        let next = press(
            &Key::Escape,
            KeyCode::Escape,
            &mut scene_state,
            &mut stack,
            &cmd_tx,
            &mut world,
        );

        assert!(next.is_none());
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
    }

    const ALLY: u32 = 13;

    fn party_member(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            name: Some(format!("m{id}")),
            party_no: 1,
            zone_no: 230,
            act_index: 0,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    /// The reset on open and the party pins, with the Map opened by a system
    /// that runs between them, as key input can.
    fn party_map_app(ally_loaded: bool) -> App {
        use kuluu_render::hud::map_screen::reset_map_screen_on_open;
        use kuluu_render::map_state::SelfFloorMapNumberSet;

        fn open_map(mut mode: ResMut<InputMode>) {
            if matches!(*mode, InputMode::World) {
                let mut stack = MenuStack::root();
                stack.push(MenuKind::Map);
                *mode = InputMode::Menu(stack);
            }
        }
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.zone_id = Some(230);
        scene.snapshot.self_char_id = Some(14);
        scene.snapshot.party = vec![party_member(14), party_member(ALLY)];
        app.insert_resource(scene)
            .insert_resource(InputMode::World)
            .init_resource::<MapScreenState>()
            .init_resource::<MapView>()
            .init_resource::<kuluu_render::snapshot::EventLog>()
            .add_plugins(kuluu_render::hud::map_party_markers::MapPartyMarkerPlugin)
            .add_systems(
                Update,
                (
                    reset_map_screen_on_open,
                    open_map,
                    (|| {}).in_set(SelfFloorMapNumberSet),
                )
                    .chain(),
            );
        if ally_loaded {
            app.world_mut().spawn((
                Transform::from_xyz(1.0, 0.0, 2.0),
                kuluu_render::components::WorldEntity {
                    id: ALLY,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
            ));
        }
        for _ in 0..3 {
            app.update();
        }
        app
    }

    /// Turns the Markers list one page and returns the page and the commands
    /// sent: `(party page, own marker page)`.
    fn turn_page(app: &mut App) -> ((Option<usize>, usize), Vec<AgentCommand>) {
        let (mut scene_state, mut stack, cmd_tx, mut cmd_rx, mut world) = map_key_harness(None);
        let mut state = app.world_mut().resource_mut::<MapScreenState>();
        press_with(
            &Key::ArrowRight,
            KeyCode::ArrowRight,
            &mut scene_state,
            &mut stack,
            &cmd_tx,
            &mut world,
            &mut state,
        );
        let page = (state.party_page, state.marker_page);
        let sent = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
        app.update();
        (page, sent)
    }

    #[test]
    fn the_markers_list_has_a_party_page_for_a_loaded_and_a_reported_member() {
        use kuluu_render::hud::map_party_markers::{party_page_rows, MapPartySnapshot};

        for loaded in [true, false] {
            let mut app = party_map_app(loaded);
            enter_submode(
                kuluu_render::hud::map_screen::MapSubMode::Markers,
                &mut app.world_mut().resource_mut::<MapScreenState>(),
            );
            let state = app.world().resource::<MapScreenState>();
            assert_eq!(state.party_page, loaded.then_some(0), "loaded: {loaded}");

            let (first, sent) = turn_page(&mut app);
            assert!(matches!(sent.as_slice(), [AgentCommand::RequestMapGroup]));
            // The list opened on the party page, or on the first own page.
            assert_eq!(first, (None, usize::from(!loaded)));

            app.world_mut()
                .resource_mut::<kuluu_render::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::MapGroupMember {
                    id: ALLY,
                    zone: 230,
                    pos: kuluu_snapshot::Vec3 {
                        x: -2.7,
                        y: -20.0,
                        z: 2.0,
                    },
                });
            app.update();

            let mut pages = Vec::new();
            for _ in 0..3 {
                let (page, sent) = turn_page(&mut app);
                assert!(sent.is_empty(), "one request for each Map open");
                pages.push(page);
            }
            let (red, green, party) = ((None, 0), (None, 1), Some(0));
            let want: [(Option<usize>, usize); 3] = if loaded {
                [green, (party, 1), red]
            } else {
                [(party, 1), red, green]
            };
            assert_eq!(pages, want, "loaded: {loaded}");

            let pins = &app.world().resource::<MapPartySnapshot>().pins;
            assert_eq!(pins.len(), 1, "one pin for one member");
            let at = if loaded { (1.0, 2.0) } else { (-2.7, 20.0) };
            assert_eq!((pins[0].position.x, pins[0].position.z), at);
            let on_party_page = MapScreenState {
                party_page: Some(0),
                ..Default::default()
            };
            assert_eq!(party_page_rows(pins, &on_party_page)[0].name, "m13");
        }
    }

    #[test]
    fn a_change_map_page_step_keeps_the_cursor_screen_row() {
        let step = |start: usize, cursor: usize, total: usize, forward: bool| {
            let mut state = kuluu_render::hud::map_screen::MapScreenState {
                cursor,
                ..Default::default()
            };
            state.list_view.start = start;
            page_change_map(&mut state, total, forward);
            (state.list_view.start, state.cursor)
        };
        // First offset: Right keeps the second row, Left goes to the top row.
        assert_eq!(step(0, 1, 7, true), (2, 3));
        assert_eq!(step(0, 3, 7, false), (0, 0));
        // Middle offset.
        assert_eq!(step(6, 8, 20, true), (11, 13));
        assert_eq!(step(6, 8, 20, false), (1, 3));
        // Last offset: Right goes to the fifth row, Left keeps the row.
        assert_eq!(step(2, 3, 7, true), (2, 6));
        assert_eq!(step(2, 3, 7, false), (0, 1));
        // A short list keeps the cursor on an entry.
        assert_eq!(step(0, 1, 3, true), (0, 2));
        assert_eq!(step(0, 1, 3, false), (0, 0));
        assert_eq!(step(0, 0, 0, true), (0, 0));
    }

    #[test]
    fn page_cursor_steps_by_a_panel_and_clamps_at_the_ends() {
        let len = PANEL_ROWS * 2 + 5;
        assert_eq!(page_cursor(0, len, 1, PANEL_ROWS), PANEL_ROWS);
        assert_eq!(
            page_cursor(PANEL_ROWS * 2, len, 1, PANEL_ROWS),
            len - 1,
            "clamps at end"
        );
        assert_eq!(page_cursor(PANEL_ROWS + 3, len, -1, PANEL_ROWS), 3);
        assert_eq!(page_cursor(3, len, -1, PANEL_ROWS), 0, "clamps at start");
        assert_eq!(page_cursor(0, 0, 1, PANEL_ROWS), 0, "empty list parks at 0");
    }

    #[test]
    fn wrap_cursor_wraps_where_page_cursor_clamps() {
        assert_eq!(wrap_cursor(0, 5, -1), 4);
        assert_eq!(page_cursor(0, 5, -1, PANEL_ROWS), 0);
        assert_eq!(page_cursor(0, 5, -1, 1), 0);
        assert_eq!(page_cursor(4, 5, 1, 1), 4);
        assert_eq!(page_cursor(2, 5, 1, 1), 3);
    }

    /// Presses `keys` in order on the Markers submode of `map_state`.
    fn markers_press(map_state: &mut MapScreenState, world: &mut World, keys: &[Key]) {
        let (mut scene_state, mut stack, cmd_tx, _cmd_rx, _) = map_key_harness(None);
        scene_state.snapshot.zone_id = Some(100);
        let map_view = MapView {
            visible_aabb: Some(kuluu_render::minimap::MinimapAabb {
                min: bevy::math::Vec2::splat(-100.0),
                max: bevy::math::Vec2::splat(100.0),
            }),
            ..Default::default()
        };
        for key in keys {
            let code = match key {
                Key::ArrowUp => KeyCode::ArrowUp,
                Key::ArrowDown => KeyCode::ArrowDown,
                Key::ArrowLeft => KeyCode::ArrowLeft,
                Key::ArrowRight => KeyCode::ArrowRight,
                Key::Escape => KeyCode::Escape,
                _ => KeyCode::Enter,
            };
            handle_map_key(
                key,
                code,
                &Bindings::default(),
                &mut stack,
                &mut scene_state,
                &cmd_tx,
                map_state,
                world.resource_mut::<MapMarkers>(),
                &map_view,
                &ChangeMapCatalog::default(),
                true,
            );
        }
    }

    fn markers_state() -> MapScreenState {
        let mut state = MapScreenState::default();
        enter_submode(
            kuluu_render::hud::map_screen::MapSubMode::Markers,
            &mut state,
        );
        state
    }

    #[test]
    fn the_markers_list_arrows_move_the_slot_cursor_and_wrap_without_a_placement_cursor() {
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        assert_eq!(state.map_cursor, None);
        markers_press(
            &mut state,
            &mut world,
            &[Key::ArrowDown, Key::ArrowDown, Key::ArrowDown],
        );
        assert_eq!(state.cursor, 3);
        assert_eq!(state.map_cursor, None);
        markers_press(
            &mut state,
            &mut world,
            &[Key::ArrowUp, Key::ArrowUp, Key::ArrowUp, Key::ArrowUp],
        );
        assert_eq!(state.cursor, 9, "up from the first slot wraps to the tenth");
        assert_eq!(state.map_cursor, None);
        assert_eq!(state.focus, None, "the arrows do not pan the map");
    }

    #[test]
    fn left_and_right_turn_the_marker_page_and_keep_the_slot() {
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        state.cursor = 9;
        markers_press(&mut state, &mut world, &[Key::ArrowLeft]);
        assert_eq!(state.marker_page, 1);
        markers_press(&mut state, &mut world, &[Key::ArrowRight]);
        assert_eq!(state.marker_page, 0);
        markers_press(&mut state, &mut world, &[Key::ArrowRight]);
        assert_eq!(state.marker_page, 1);
        assert_eq!(state.cursor, 9);
        assert_eq!(state.map_cursor, None);
        // Leaving and reopening Markers starts on the first page.
        markers_press(&mut state, &mut world, &[Key::Escape]);
        enter_submode(
            kuluu_render::hud::map_screen::MapSubMode::Markers,
            &mut state,
        );
        assert_eq!(state.marker_page, 0);
    }

    #[test]
    fn confirm_opens_the_slot_menu_and_markers_places_and_names_the_cursor_slot() {
        use kuluu_render::hud::map_screen::MapSubMode;
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        markers_press(
            &mut state,
            &mut world,
            &[Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::Enter],
        );
        assert!(state.marker_menu_open);
        assert_eq!((state.marker_menu_cursor, state.map_cursor), (0, None));
        markers_press(&mut state, &mut world, &[Key::Enter]);
        assert!(state.marker_menu_open, "Mark is dim on an empty slot");
        markers_press(&mut state, &mut world, &[Key::ArrowDown, Key::Enter]);
        assert!(!state.marker_menu_open);
        let start = Some(kuluu_render::hud::map_screen::MAP_FOCUS_ANCHOR);
        assert_eq!(state.map_cursor, start);
        markers_press(&mut state, &mut world, &[Key::ArrowRight, Key::ArrowDown]);
        assert_eq!(state.cursor, 3, "placement keeps the slot cursor still");
        assert_eq!(state.map_cursor, start, "the arrows do not move the cursor");
        markers_press(&mut state, &mut world, &[Key::Enter]);
        assert_eq!(state.marker_entry.as_deref(), Some(""));
        markers_press(
            &mut state,
            &mut world,
            &[Key::Character("Home".into()), Key::Enter],
        );
        assert_eq!(
            (state.marker_entry.as_deref(), state.map_cursor),
            (None, None)
        );
        assert_eq!(state.mode, MapSubMode::Markers);
        let markers = world.resource::<MapMarkers>();
        let slots = markers.slots(100);
        let home = slots[3].expect("the marker goes into the cursor slot");
        assert_eq!(home.label, "Home");
        assert!(home.world.is_some());
        assert_eq!(slots.iter().flatten().count(), 1);
        assert_eq!(
            state.marker_menu_cursor, 1,
            "the slot menu keeps its cursor"
        );
    }

    #[test]
    fn escape_leaves_placement_for_the_slot_list() {
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        markers_press(
            &mut state,
            &mut world,
            &[Key::Enter, Key::ArrowDown, Key::Enter],
        );
        assert!(state.map_cursor.is_some());
        markers_press(&mut state, &mut world, &[Key::Escape]);
        assert_eq!(state.map_cursor, None);
        assert!(!state.marker_menu_open, "Escape returns to the slot list");
        assert_eq!(
            state.mode,
            kuluu_render::hud::map_screen::MapSubMode::Markers
        );
    }

    fn seed_marker(world: &mut World, slot: u8, label: &str) -> kuluu_snapshot::Vec3 {
        let at = kuluu_snapshot::Vec3 {
            x: 12.0,
            y: 0.0,
            z: -30.0,
        };
        world.resource_mut::<MapMarkers>().by_zone.insert(
            100,
            vec![kuluu_render::hud::map_screen::MapMarker {
                slot: Some(slot),
                ..kuluu_render::hud::map_screen::MapMarker::at(at, label)
            }],
        );
        at
    }

    #[test]
    fn a_placed_slot_menu_checks_deletes_and_renames() {
        let (.., mut world) = map_key_harness(None);
        let at = seed_marker(&mut world, 2, "Camp");
        let mut state = markers_state();
        state.cursor = 2;
        markers_press(&mut state, &mut world, &[Key::Enter, Key::Enter]);
        assert!(!state.marker_menu_open);
        assert_eq!(state.focus, Some(bevy::math::Vec2::new(at.x, at.z)));
        // Delete removes the marker at once and keeps the name.
        markers_press(
            &mut state,
            &mut world,
            &[Key::Enter, Key::ArrowDown, Key::Enter],
        );
        let camp = world.resource::<MapMarkers>().slots(100)[2]
            .cloned()
            .unwrap();
        assert_eq!((camp.label.as_str(), camp.world), ("Camp", None));
        // The slot is empty now. Down from the remembered row reaches Change
        // Name, which starts on the old name.
        markers_press(
            &mut state,
            &mut world,
            &[Key::Enter, Key::ArrowDown, Key::Enter],
        );
        assert_eq!(state.marker_entry.as_deref(), Some("Camp"));
        assert_eq!(state.map_cursor, None);
        markers_press(
            &mut state,
            &mut world,
            &[Key::Character("X".into()), Key::Escape],
        );
        assert_eq!(state.marker_entry, None, "Escape keeps the typed name");
        let camp = world.resource::<MapMarkers>().slots(100)[2]
            .cloned()
            .unwrap();
        assert_eq!((camp.label.as_str(), camp.world), ("CampX", None));
    }

    #[test]
    fn change_name_on_an_empty_slot_names_it_without_a_marker() {
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        markers_press(
            &mut state,
            &mut world,
            &[Key::Enter, Key::ArrowUp, Key::Enter],
        );
        assert_eq!(state.marker_entry.as_deref(), Some(""));
        markers_press(
            &mut state,
            &mut world,
            &[Key::Character("Ab".into()), Key::Enter],
        );
        let ab = world.resource::<MapMarkers>().slots(100)[0]
            .cloned()
            .unwrap();
        assert_eq!((ab.label.as_str(), ab.world), ("Ab", None));
    }

    #[test]
    fn cancel_steps_back_from_each_marker_step_to_the_command_menu() {
        use kuluu_render::hud::map_screen::MapSubMode;
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        markers_press(&mut state, &mut world, &[Key::Enter, Key::Escape]);
        assert!(!state.marker_menu_open);
        assert_eq!(state.mode, MapSubMode::Markers);
        markers_press(
            &mut state,
            &mut world,
            &[Key::Enter, Key::ArrowDown, Key::Enter, Key::Escape],
        );
        assert_eq!(state.map_cursor, None);
        assert_eq!(state.mode, MapSubMode::Markers);
        markers_press(&mut state, &mut world, &[Key::Escape]);
        assert_eq!(state.mode, MapSubMode::Command);
        assert!(world.resource::<MapMarkers>().for_zone(100).is_empty());
    }

    #[test]
    fn the_slot_cursor_is_kept_when_markers_closes_and_reopens() {
        let (.., mut world) = map_key_harness(None);
        let mut state = markers_state();
        markers_press(&mut state, &mut world, &[Key::ArrowDown, Key::ArrowDown]);
        markers_press(&mut state, &mut world, &[Key::Escape]);
        enter_submode(
            kuluu_render::hud::map_screen::MapSubMode::Markers,
            &mut state,
        );
        assert_eq!(state.cursor, 2);
    }
}
