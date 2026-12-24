//! The keys of an event's zone window (0xCC cases 0x10 and 0x11). The window
//! answers the event with the picked zone id, or 0 on cancel from its region
//! page; the script then decides what follows.

use super::*;

use kuluu_render::hud::map_screen::{area_pick_rows, ChangeMapChoice};
use kuluu_render::input_mode::AreaPickCursor;

/// Handles one key while the frame is a zone window. `false` leaves the key to
/// the other dialog handlers. Cancel answers the window, so it also works
/// while the event itself cannot be cancelled.
pub(super) fn area_picker_key(
    key: &Key,
    bindings: &Bindings,
    cursor: &mut DialogCursor,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    catalog: Option<&ChangeMapCatalog>,
    cmd_tx: &Sender<AgentCommand>,
) -> bool {
    let Some(dialog) = snapshot.dialog.as_ref() else {
        return false;
    };
    let Some(offered) = dialog.area_picker.as_ref() else {
        return false;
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
    let (region, focus) = match area.open.as_mut() {
        Some((region, focus)) => (Some(*region), focus),
        None => (None, &mut area.regions),
    };
    let rows = catalog
        .map(|catalog| area_pick_rows(region, catalog, offered, |zone| snapshot.zone_visited(zone)))
        .unwrap_or_default();
    if bindings.matches_logical(Action::NavUp, key) {
        *focus = focus.step(false, rows.len());
    } else if bindings.matches_logical(Action::NavDown, key) {
        *focus = focus.step(true, rows.len());
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        match rows.get(focus.cursor).map(|row| row.choice) {
            Some(ChangeMapChoice::Region(region)) => {
                area.open = Some((region, Default::default()));
            }
            Some(ChangeMapChoice::Area(zone)) => {
                answer(u32::from(zone));
                *area = AreaPickCursor::default();
            }
            _ => {}
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        if area.open.take().is_none() {
            answer(0);
            *area = AreaPickCursor::default();
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            dialog: Some(kuluu_snapshot::DialogState {
                npc_id: 7,
                act_index: 3,
                event_para: 5,
                area_picker: Some(kuluu_snapshot::AreaPickList::default()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// With no catalog the window has no row to confirm, and cancel still
    /// answers it, so an install without map names cannot hold the event.
    #[test]
    fn cancel_answers_the_window_with_zero() {
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut cursor = DialogCursor::default();
        let snapshot = snapshot();
        for key in [Key::Enter, Key::Escape] {
            assert!(area_picker_key(
                &key,
                &bindings,
                &mut cursor,
                &snapshot,
                None,
                &tx
            ));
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
}
