//! The keys of an event's zone window (0xCC cases 0x10 and 0x11). The window
//! answers the event with the picked zone id, or 0 on cancel from its first
//! page; the script then decides what follows. The window key changes the first
//! page between regions and zones
//! (docs/charts/ui-menus-window-key-panes.md#search-area-list).

use super::*;

use kuluu_render::hud::player_search::{event_area_rows, AreaListView, AreaRow, SearchAreaTable};
use kuluu_render::input_mode::AreaPickCursor;

/// The area list's table and view, which the zone window shares with Search > Area.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct AreaWindow<'w> {
    pub(super) table: Option<Res<'w, SearchAreaTable>>,
    pub(super) view: Option<ResMut<'w, AreaListView>>,
}

/// What the zone window did with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AreaKey {
    /// No zone window is open, so the key is another handler's.
    Ignored,
    Used,
    /// The first page changed between regions and zones.
    Switched,
    /// The cursor went to another row.
    Moved,
    /// A region opened its zones, or a zone answered the window.
    Confirmed,
    /// The opened region closed, or cancel answered the window.
    Cancelled,
}

/// Handles one key while the frame is a zone window. Cancel answers the window,
/// so it also works while the event itself cannot be cancelled.
pub(super) fn area_picker_key(
    ev: &KeyboardInput,
    held: Option<&ButtonInput<KeyCode>>,
    bindings: &Bindings,
    cursor: &mut DialogCursor,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    window: &mut AreaWindow,
    cmd_tx: &Sender<AgentCommand>,
) -> AreaKey {
    let Some(dialog) = snapshot.dialog.as_ref() else {
        return AreaKey::Ignored;
    };
    let Some(offered) = dialog.area_picker.as_ref() else {
        return AreaKey::Ignored;
    };
    let answer = |choice: u32| {
        let _ = cmd_tx.try_send(AgentCommand::EndEventChoice {
            event_id: dialog.npc_id,
            act_index: dialog.act_index,
            event_num: dialog.event_para,
            choice,
        });
    };
    let area = &mut cursor.area;
    let shown = window.view.as_deref().copied().unwrap_or_default();
    if is_window_key(bindings, ev, held) {
        // The Belligerency list has one view, and the key is silent there.
        if offered.belligerency || ev.repeat {
            return AreaKey::Used;
        }
        *area = AreaPickCursor::default();
        if let Some(view) = window.view.as_deref_mut() {
            *view = shown.other();
        }
        return AreaKey::Switched;
    }
    let key = &ev.logical_key;
    let (region, focus) = match area.open.as_mut() {
        Some((region, focus)) => (Some(*region), focus),
        None => (None, &mut area.regions),
    };
    let table = window.table.as_deref().and_then(|table| table.0.as_ref());
    let rows = event_area_rows(table, offered, shown, region, |zone| {
        snapshot.zone_visited(zone)
    });
    let before = focus.cursor;
    if bindings.matches_logical(Action::NavUp, key) {
        *focus = focus.step(false, rows.len());
    } else if bindings.matches_logical(Action::NavDown, key) {
        *focus = focus.step(true, rows.len());
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        match rows.get(focus.cursor) {
            Some(AreaRow::Region { region, .. }) => {
                area.open = Some((*region, Default::default()));
            }
            Some(AreaRow::Zone(zone)) => {
                answer(u32::from(*zone));
                *area = AreaPickCursor::default();
            }
            _ => return AreaKey::Used,
        }
        return AreaKey::Confirmed;
    } else if bindings.matches_logical(Action::NavCancel, key) {
        if area.open.take().is_none() {
            answer(0);
            *area = AreaPickCursor::default();
        }
        return AreaKey::Cancelled;
    }
    if focus.cursor == before {
        AreaKey::Used
    } else {
        AreaKey::Moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use bevy::ecs::system::SystemState;
    use bevy::input::keyboard::Key;

    fn snapshot(belligerency: bool) -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            dialog: Some(kuluu_snapshot::DialogState {
                npc_id: 7,
                act_index: 3,
                event_para: 5,
                area_picker: Some(kuluu_snapshot::AreaPickList {
                    belligerency,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn pressed(key_code: KeyCode, logical_key: Key) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    /// With no table the window has no row to confirm, and cancel still
    /// answers it, so an install without zone names cannot hold the event.
    #[test]
    fn cancel_answers_the_window_with_zero() {
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut cursor = DialogCursor::default();
        let snapshot = snapshot(false);
        let mut window = AreaWindow {
            table: None,
            view: None,
        };
        for (key_code, key, want) in [
            (KeyCode::Enter, Key::Enter, AreaKey::Used),
            (KeyCode::Escape, Key::Escape, AreaKey::Cancelled),
        ] {
            let ev = pressed(key_code, key);
            assert_eq!(
                area_picker_key(
                    &ev,
                    None,
                    &bindings,
                    &mut cursor,
                    &snapshot,
                    &mut window,
                    &tx
                ),
                want
            );
        }
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::EndEventChoice {
                event_id: 7,
                act_index: 3,
                event_num: 5,
                choice: 0
            })
        ));
        assert!(rx.try_recv().is_err());
    }

    /// docs/charts/audio-system-sound-triggers.md, the zone window of an event.
    #[test]
    fn a_move_a_region_and_the_way_back_report_their_keys() {
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut zones = snapshot(false);
        if let Some(list) = zones.dialog.as_mut().and_then(|d| d.area_picker.as_mut()) {
            list.zones = [100, 101]
                .map(|zone| kuluu_snapshot::AreaPickZone { zone, level: 1 })
                .to_vec();
        }
        // Zones 100 and 101, one bit per zone id.
        zones.zones_visited = vec![0; 13];
        zones.zones_visited[12] = 0b0011_0000;
        let mut rows = vec![Vec::new(); 49];
        rows[4] = vec![100, 101];
        let mut world = World::new();
        world.insert_resource(SearchAreaTable(Some(
            ffxi_dat::search_regions::SearchAreas::from_rows(rows, |zone| {
                Some(ffxi_dat::search_regions::ZoneLabel {
                    name: zone.to_string(),
                    short: zone.to_string(),
                })
            }),
        )));
        let mut state = SystemState::<AreaWindow>::new(&mut world);
        let mut cursor = DialogCursor::default();
        let mut window = state.get_mut(&mut world).expect("window params");
        for (key_code, key, want) in [
            (KeyCode::Enter, Key::Enter, AreaKey::Confirmed),
            (KeyCode::ArrowDown, Key::ArrowDown, AreaKey::Moved),
            (KeyCode::Escape, Key::Escape, AreaKey::Cancelled),
            (KeyCode::Enter, Key::Enter, AreaKey::Confirmed),
            (KeyCode::Enter, Key::Enter, AreaKey::Confirmed),
        ] {
            let did = area_picker_key(
                &pressed(key_code, key),
                None,
                &bindings,
                &mut cursor,
                &zones,
                &mut window,
                &tx,
            );
            assert_eq!(did, want);
        }
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::EndEventChoice { choice: 100, .. })
        ));
    }

    #[test]
    fn the_window_key_swaps_the_first_page_except_on_the_belligerency_list() {
        let bindings = Bindings::from_pairs([(
            Action::SelectActiveWindow,
            kuluu_render::KeyBind::new(KeyCode::KeyF),
        )]);
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let ev = pressed(KeyCode::KeyF, Key::Character("f".into()));
        let mut world = World::new();
        world.init_resource::<AreaListView>();
        let mut state = SystemState::<AreaWindow>::new(&mut world);
        for (belligerency, want, view) in [
            (false, AreaKey::Switched, AreaListView::Zones),
            (false, AreaKey::Switched, AreaListView::Regions),
            (true, AreaKey::Used, AreaListView::Regions),
        ] {
            let mut cursor = DialogCursor::default();
            cursor.area.open = Some((2, Default::default()));
            let mut window = state.get_mut(&mut world).expect("window params");
            let did = area_picker_key(
                &ev,
                None,
                &bindings,
                &mut cursor,
                &snapshot(belligerency),
                &mut window,
                &tx,
            );
            assert_eq!(did, want);
            assert_eq!(cursor.area.open.is_some(), belligerency);
            assert_eq!(*world.resource::<AreaListView>(), view);
        }
        assert!(rx.try_recv().is_err());
    }
}
